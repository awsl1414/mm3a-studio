//! Unix Domain Socket 权限原子性、取消安全帧解析、慢读驱逐与父目录安全校验单元测试。

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use serde_json::json;
use tokio::sync::watch;

use super::*;
use crate::protocol::DaemonConfig;

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("{prefix}-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建测试临时目录失败");
        Self(dir)
    }

    fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn uds_socket_is_always_0600_on_first_observation() {
    const ITERATIONS: usize = 25;
    let dir = TempDirGuard::new("mm3a-u");

    for iter in 0..ITERATIONS {
        let endpoint = dir.path().join(format!("s{iter}.sock"));
        let poller_ep = endpoint.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let start_barrier = Arc::new(Barrier::new(2));
        let poller_barrier = Arc::clone(&start_barrier);

        let poller = std::thread::spawn(move || -> Option<u32> {
            poller_barrier.wait();
            loop {
                if let Ok(meta) = std::fs::metadata(&poller_ep) {
                    return Some(meta.permissions().mode() & 0o777);
                }
                if stop_flag.load(Ordering::Relaxed) {
                    return None;
                }
                std::hint::spin_loop();
            }
        });

        let runtime = Arc::new(DaemonRuntime::new(DaemonConfig {
            endpoint: endpoint.clone(),
            max_clients: 4,
        }));
        let server = DaemonServer::new(runtime);
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        start_barrier.wait();
        let server_task = tokio::spawn(async move { server.serve_until(shutdown_rx).await });

        // 验证绑定并发布后的端点可真实接收连接并返回 RPC 响应。
        let mut client = loop {
            match crate::client::DaemonClient::connect(&endpoint, "uds-perm-test").await {
                Ok(c) => break c,
                Err(_) => tokio::task::yield_now().await,
            }
        };
        let rsp = client
            .call(RpcMethod::DaemonPing, json!({}), None)
            .await
            .expect("daemon.ping 调用失败");
        assert!(rsp.ok, "ping 响应失败: {rsp:?}");
        drop(client);

        stop.store(true, Ordering::Relaxed);
        let observed_mode = poller.join().expect("权限探测线程 panic");
        let _ = shutdown_tx.send(true);
        server_task
            .await
            .expect("服务器任务 join 失败")
            .expect("服务器运行失败");

        assert_eq!(
            observed_mode,
            Some(0o600),
            "第 {iter} 轮首次观察到 socket 时权限不是 0600"
        );
    }
}

#[test]
fn bind_unix_listener_0600_fallback_handles_long_path_and_accepts_connect() {
    let dir = TempDirGuard::new("mm3a-l");
    let base_len = dir.path().as_os_str().as_encoded_bytes().len();
    // 构造一个使 endpoint 本身可容纳于 sun_path（<= 100 B），
    // 但同目录 `.mm3a-bind-<pid>-<seq>.sock` 超过 100 B 的父目录，强制走回退路径。
    let tmp_name_len = format!(".mm3a-bind-{}-0.sock", std::process::id()).len();
    let target_parent_len = UNIX_SUN_PATH_SAFE_BYTES
        .saturating_sub(tmp_name_len)
        .saturating_add(4);
    let pad_len = target_parent_len.saturating_sub(base_len + 1).max(1);
    let nested = dir.path().join("p".repeat(pad_len));
    std::fs::create_dir_all(&nested).expect("创建超长测试子目录失败");
    let endpoint = nested.join("a.sock");
    assert!(
        endpoint.as_os_str().as_encoded_bytes().len() <= UNIX_SUN_PATH_SAFE_BYTES,
        "回退测试 endpoint 超过 sun_path 上限: {}",
        endpoint.display()
    );
    assert!(
        build_atomic_bind_tmp_path(&endpoint).is_none(),
        "回退测试应触发 tmp_path > {UNIX_SUN_PATH_SAFE_BYTES} B 判定"
    );

    let listener = bind_unix_listener_0600(&endpoint).expect("回退路径绑定失败");
    let mode = std::fs::metadata(&endpoint)
        .expect("读取回退 socket 元数据失败")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "回退路径 socket 权限必须为 0600");

    let _client =
        std::os::unix::net::UnixStream::connect(&endpoint).expect("连接回退路径 socket 失败");
    let (_accepted, _) = listener.accept().expect("接受回退路径连接失败");
    let _ = std::fs::remove_file(&endpoint);
}

#[tokio::test]
async fn c01_split_ndjson_request_survives_interleaved_broadcast_events() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let (client_stream, server_stream) = tokio::io::duplex(4096);
    let runtime = Arc::new(DaemonRuntime::new(DaemonConfig::default()));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let rt_clone = Arc::clone(&runtime);
    let server_task =
        tokio::spawn(
            async move { serve_ndjson_stream(server_stream, rt_clone, shutdown_rx).await },
        );

    let (read_half, mut write_half) = tokio::io::split(client_stream);
    let mut reader = BufReader::new(read_half);

    // 1. 先订阅 DeviceSnapshotUpdated 事件流。
    let sub_req = r#"{"schemaVersion":"1.0.0","kind":"request","id":1,"method":"events.subscribe","clientName":"c01-test","params":{"topics":["device.snapshot_updated"]}}"#;
    write_half
        .write_all(format!("{sub_req}\n").as_bytes())
        .await
        .unwrap();
    write_half.flush().await.unwrap();
    let mut line = String::new();
    reader.read_line(&mut line).await.unwrap();
    let sub_rsp: RpcResponse = serde_json::from_str(&line).unwrap();
    assert!(sub_rsp.ok);
    assert_eq!(sub_rsp.id, RequestId::Integer(1));

    // 2. 分两段发送一条完整 JSON-RPC 请求，并在两段之间并发注入多条广播事件，
    //    强制 `event_rx.recv()` 抢先唤醒 `tokio::select!` 并取消进行中的 `read_bounded_line`。
    let full_req = r#"{"schemaVersion":"1.0.0","kind":"request","id":42,"method":"daemon.ping","clientName":"c01-test","params":{}}"#;
    let split_at = full_req.len() / 2;
    write_half
        .write_all(&full_req.as_bytes()[..split_at])
        .await
        .unwrap();
    write_half.flush().await.unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;

    for seq in 1..=5_u64 {
        let rev = runtime.bump_revision();
        runtime.publish_event(
            EventTopic::DeviceSnapshotUpdated,
            rev,
            json!({ "seq": seq }),
        );
    }

    // 读走至少一条被推送的广播事件，确保服务端确实经历过 select! 取消并重新进入循环。
    let mut received_events = 0_usize;
    let mut got_ping_rsp = false;
    line.clear();
    tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line))
        .await
        .expect("等待首个广播事件超时")
        .unwrap();
    let first_frame = crate::protocol::ServerFrame::parse_ndjson_line(line.trim()).unwrap();
    assert!(matches!(
        first_frame,
        crate::protocol::ServerFrame::Event(_)
    ));
    received_events += 1;

    // 3. 发送请求的剩余后半段 + 换行符。
    write_half
        .write_all(&full_req.as_bytes()[split_at..])
        .await
        .unwrap();
    write_half.write_all(b"\n").await.unwrap();
    write_half.flush().await.unwrap();

    while !got_ping_rsp {
        line.clear();
        tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line))
            .await
            .expect("等待分段请求响应超时")
            .unwrap();
        match crate::protocol::ServerFrame::parse_ndjson_line(line.trim()).unwrap() {
            crate::protocol::ServerFrame::Event(_) => received_events += 1,
            crate::protocol::ServerFrame::Response(rsp) => {
                assert!(rsp.ok, "分段请求不得因广播事件插队而损坏: {rsp:?}");
                assert_eq!(rsp.id, RequestId::Integer(42));
                assert_eq!(rsp.result.unwrap()["pong"], json!(true));
                got_ping_rsp = true;
            }
        }
    }
    assert!(received_events >= 1);

    let _ = shutdown_tx.send(true);
    drop(write_half);
    drop(reader);
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn h03_slow_reader_evicted_on_write_timeout() {
    use tokio::io::AsyncWriteExt;

    // 服务端慢读驱逐：64 B 微小双工缓冲，订阅端停止读取后持续广播，服务端必须在写入超时内自动断开连接。
    let (client_stream, server_stream) = tokio::io::duplex(64);
    let runtime = Arc::new(DaemonRuntime::new(DaemonConfig::default()));
    let (_shutdown_tx, shutdown_rx) = watch::channel(false);
    let rt_clone = Arc::clone(&runtime);
    let server_task = tokio::spawn(async move {
        serve_ndjson_stream_with_write_timeout(
            server_stream,
            rt_clone,
            shutdown_rx,
            Duration::from_millis(80),
        )
        .await
    });

    let (_client_rd, mut client_wr) = tokio::io::split(client_stream);
    let sub_line = r#"{"schemaVersion":"1.0.0","kind":"request","id":1,"method":"events.subscribe","params":{}}"#;
    client_wr
        .write_all(format!("{sub_line}\n").as_bytes())
        .await
        .unwrap();
    client_wr.flush().await.unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;

    // 连续推送大事件塞满 64 B 缓冲，绝不读取 `_client_rd`。
    for seq in 0..8_u64 {
        let rev = runtime.bump_revision();
        runtime.publish_event(
            EventTopic::DeviceSnapshotUpdated,
            rev,
            json!({ "seq": seq, "pad": "x".repeat(128) }),
        );
    }
    tokio::time::timeout(Duration::from_secs(2), server_task)
        .await
        .expect("慢读客户端必须在写入超时后被踢除，绝不可永久占满 max_clients")
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn h03_client_guards_timeouts_ids_and_event_buffer() {
    use tokio::io::AsyncWriteExt;

    // 1. 客户端有界调用超时：挂起对端（模拟 SIGSTOP 守护进程）必须在超时内返回 TimedOut。
    let dir = TempDirGuard::new("mm3a-hang");
    let hang_sock = dir.path().join("hang.sock");
    let listener = tokio::net::UnixListener::bind(&hang_sock).unwrap();
    let accept_task = tokio::spawn(async move {
        let (_accepted, _) = listener.accept().await.unwrap();
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let backend = crate::client::DaemonRpcBackend::new(&hang_sock, "timeout-test")
        .with_timeouts(Duration::from_millis(120), Duration::from_millis(120));
    let started = std::time::Instant::now();
    let err = backend.ping().await.unwrap_err();
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "挂起守护进程 ping 必须在有界超时内失败，实际耗时 {:?}",
        started.elapsed()
    );
    assert!(
        matches!(err, DaemonError::Io(ref io_err) if io_err.kind() == std::io::ErrorKind::TimedOut),
        "预期 TimedOut，实际为 {err:?}"
    );
    accept_task.abort();

    // 3. 客户端严格校验 rsp.id == req_id 且有界截断 buffered_events（上限 MAX_BUFFERED_EVENTS）。
    let (client_io, fake_server) = tokio::io::duplex(256 * 1024);
    let mut client = crate::client::DaemonClient::from_stream(client_io, "id-cap-test");
    client.set_call_timeout(Duration::from_secs(2));
    let server_responder = tokio::spawn(async move {
        use tokio::io::AsyncBufReadExt;
        let (rd, mut wr) = tokio::io::split(fake_server);
        let mut r = BufReader::new(rd);
        let mut req_line = String::new();
        r.read_line(&mut req_line).await.unwrap();
        // 先注入 MAX_BUFFERED_EVENTS + 20 条事件测试有界丢弃最旧。
        for rev in 1..=(crate::client::MAX_BUFFERED_EVENTS as u64 + 20) {
            let evt = crate::protocol::RpcEvent::new(
                EventTopic::DeviceSnapshotUpdated,
                rev,
                json!({ "seq": rev }),
            );
            let mut s = serde_json::to_string(&evt).unwrap();
            s.push('\n');
            wr.write_all(s.as_bytes()).await.unwrap();
        }
        // 注入一条不匹配的过期响应 id=999，随后注入真正匹配的 id=1 响应。
        let stale = RpcResponse::ok(RequestId::Integer(999), 1, json!({ "pong": false }));
        let real = RpcResponse::ok(RequestId::Integer(1), 2, json!({ "pong": true }));
        wr.write_all(format!("{}\n", serde_json::to_string(&stale).unwrap()).as_bytes())
            .await
            .unwrap();
        wr.write_all(format!("{}\n", serde_json::to_string(&real).unwrap()).as_bytes())
            .await
            .unwrap();
        wr.flush().await.unwrap();
    });

    let rsp = client
        .call(RpcMethod::DaemonPing, json!({}), None)
        .await
        .unwrap();
    assert_eq!(rsp.id, RequestId::Integer(1));
    assert_eq!(rsp.result.unwrap()["pong"], json!(true));
    assert_eq!(
        client.buffered_event_count(),
        crate::client::MAX_BUFFERED_EVENTS
    );
    let oldest = client.next_event().await.unwrap().unwrap();
    assert_eq!(
        oldest.revision, 21,
        "超出上限时应丢弃最旧的 20 条事件，首条保留 revision=21"
    );
    server_responder.await.unwrap();
}

#[test]
fn m06_unix_parent_dir_validation_rejects_world_writable_and_symlinks_and_accept_retry_classifies()
{
    let dir = TempDirGuard::new("mm3a-m06");
    let uid = crate::protocol::current_effective_uid();

    // 1. 合法 0700 目录放行。
    let safe_dir = dir.path().join("safe");
    std::fs::create_dir(&safe_dir).unwrap();
    std::fs::set_permissions(&safe_dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(validate_unix_parent_dir(&safe_dir, uid).is_ok());

    // 2. 组/全局可写目录（0777 / 0770）必须拒绝。
    let wide_dir = dir.path().join("wide");
    std::fs::create_dir(&wide_dir).unwrap();
    std::fs::set_permissions(&wide_dir, std::fs::Permissions::from_mode(0o777)).unwrap();
    let err = validate_unix_parent_dir(&wide_dir, uid).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);

    // 3. 符号链接父目录必须拒绝。
    let link_dir = dir.path().join("link");
    std::os::unix::fs::symlink(&safe_dir, &link_dir).unwrap();
    let link_err = validate_unix_parent_dir(&link_dir, uid).unwrap_err();
    assert_eq!(link_err.kind(), std::io::ErrorKind::PermissionDenied);

    // 4. H-02 瞬时 accept 错误分类验证。
    assert!(is_immediate_retry_accept_error(&std::io::Error::new(
        std::io::ErrorKind::ConnectionAborted,
        "aborted"
    )));
    assert!(is_immediate_retry_accept_error(&std::io::Error::new(
        std::io::ErrorKind::ConnectionReset,
        "reset"
    )));
    assert!(!is_immediate_retry_accept_error(&std::io::Error::other(
        "emfile"
    )));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn initial_discovery_barrier_serves_control_rpcs_immediately_and_blocks_hardware_rpc_bounded()
{
    use mm3a_core::{ControllerTiming, Mm3aController};
    use mm3a_protocol::FirmwareTrack;
    use mm3a_transport::InMemoryMockTransport;

    let dir = TempDirGuard::new("mm3a-barrier");
    let endpoint = dir.path().join("daemon.sock");
    let (discovery_tx, discovery_rx) = watch::channel(false);
    let ctrl = Arc::new(Mm3aController::with_timing(
        None,
        None,
        ControllerTiming::fast_for_tests(),
    ));
    let runtime = Arc::new(
        DaemonRuntime::with_controller(
            DaemonConfig {
                endpoint: endpoint.clone(),
                max_clients: 8,
            },
            Arc::clone(&ctrl),
        )
        .with_initial_discovery_barrier(discovery_rx)
        .with_initial_discovery_barrier_timeout(Duration::from_secs(2)),
    );
    let server = DaemonServer::new(Arc::clone(&runtime));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let server_task = tokio::spawn(async move { server.serve_until(shutdown_rx).await });

    // 1. 套接字在首轮发现尚未完成前即已就绪：daemon.ping / daemon.health / daemon.status 零阻塞秒回。
    let mut control_client = loop {
        match crate::client::DaemonClient::connect(&endpoint, "barrier-ctrl").await {
            Ok(c) => break c,
            Err(_) => tokio::task::yield_now().await,
        }
    };
    let control_started = std::time::Instant::now();
    let ping_rsp = control_client
        .call(RpcMethod::DaemonPing, json!({}), None)
        .await
        .expect("daemon.ping 失败");
    assert!(ping_rsp.ok);
    let health_rsp = control_client
        .call(RpcMethod::DaemonHealth, json!({}), None)
        .await
        .expect("daemon.health 失败");
    assert!(health_rsp.ok);
    let status_rsp = control_client
        .call(RpcMethod::DaemonStatus, json!({}), None)
        .await
        .expect("daemon.status 失败");
    assert!(status_rsp.ok);
    assert!(
        control_started.elapsed() < Duration::from_millis(500),
        "控制面 RPC 不得等待首轮硬件发现，实际耗时 {:?}",
        control_started.elapsed()
    );

    // 2. 硬件 RPC（device.snapshot）在首轮发现期间等待屏障，并在后台挂载完成后无缝成功。
    let endpoint_hw = endpoint.clone();
    let hw_task = tokio::spawn(async move {
        let mut hw_client = crate::client::DaemonClient::connect(&endpoint_hw, "barrier-hw")
            .await
            .expect("硬件客户端连接失败");
        let started = std::time::Instant::now();
        let rsp = hw_client
            .call(RpcMethod::DeviceSnapshot, json!({}), None)
            .await
            .expect("device.snapshot 调用失败");
        (rsp, started.elapsed())
    });

    tokio::time::sleep(Duration::from_millis(80)).await;
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    ctrl.attach_ble(mock).await;
    let _ = ctrl.probe_capabilities().await.expect("模拟首轮探测失败");
    let _ = discovery_tx.send(true);

    let (snap_rsp, hw_elapsed) = hw_task.await.expect("硬件 RPC 任务 join 失败");
    assert!(
        snap_rsp.ok,
        "首轮发现屏障释放后 device.snapshot 应成功而非误报 DEVICE_NOT_FOUND: {snap_rsp:?}"
    );
    assert_eq!(snap_rsp.result.unwrap()["track"], json!("V2Full"));
    assert!(
        hw_elapsed >= Duration::from_millis(50),
        "device.snapshot 应等待后台发现完成，实际耗时 {hw_elapsed:?}"
    );

    drop(control_client);
    let _ = shutdown_tx.send(true);
    server_task.await.unwrap().unwrap();
}

#[tokio::test]
async fn initial_discovery_barrier_timeout_returns_device_not_found_bounded() {
    let (_never_tx, never_rx) = watch::channel(false);
    let bounded_rt = DaemonRuntime::new(DaemonConfig::default())
        .with_initial_discovery_barrier(never_rx)
        .with_initial_discovery_barrier_timeout(Duration::from_millis(60));
    let started = std::time::Instant::now();
    let req = r#"{"schemaVersion":"1.0.0","kind":"request","id":9,"method":"device.snapshot","params":{}}"#;
    let rsp = bounded_rt.handle_ndjson_line_async(req).await;
    assert!(!rsp.ok);
    assert_eq!(
        rsp.error.expect("预期 DEVICE_NOT_FOUND").code,
        crate::protocol::RpcErrorCode::DeviceNotFound
    );
    assert!(
        started.elapsed() >= Duration::from_millis(45)
            && started.elapsed() < Duration::from_millis(500),
        "屏障超时必须有界返回，实际耗时 {:?}",
        started.elapsed()
    );
}
