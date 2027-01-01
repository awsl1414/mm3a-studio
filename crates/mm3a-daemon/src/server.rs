//! 跨平台异步 NDJSON JSON-RPC 2.0 守护进程服务器：
//! - Linux / macOS：Unix Domain Socket（创建后强制 `0600` 权限，启动前清理陈旧 socket，退出时自动清理）；
//! - Windows：Named Pipe（基于 `tokio::net::windows::named_pipe`，无需额外第三方依赖）。

use std::collections::HashSet;
#[cfg(unix)]
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{Semaphore, watch};

use crate::protocol::{
    DaemonError, EventTopic, MAX_NDJSON_LINE_BYTES, RequestId, RpcErrorCode, RpcErrorObject,
    RpcMethod, RpcRequest, RpcResponse,
};
use crate::runtime::{DaemonRuntime, parse_event_topics};

/// 跨平台单拥有者守护进程异步监听服务器。
pub struct DaemonServer {
    runtime: Arc<DaemonRuntime>,
}

impl std::fmt::Debug for DaemonServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DaemonServer")
            .field("endpoint", &self.runtime.config().endpoint)
            .field("max_clients", &self.runtime.config().max_clients)
            .finish()
    }
}

impl DaemonServer {
    pub fn new(runtime: Arc<DaemonRuntime>) -> Self {
        Self { runtime }
    }

    pub fn runtime(&self) -> &Arc<DaemonRuntime> {
        &self.runtime
    }

    /// 绑定本地端点并持续服务客户端连接，直到 `shutdown_rx` 收到 `true` 或通道关闭。
    pub async fn serve_until(&self, shutdown_rx: watch::Receiver<bool>) -> Result<(), DaemonError> {
        #[cfg(unix)]
        {
            self.serve_unix(shutdown_rx).await
        }
        #[cfg(windows)]
        {
            self.serve_windows_pipe(shutdown_rx).await
        }
    }

    #[cfg(unix)]
    async fn acquire_unix_endpoint_lock(
        endpoint: PathBuf,
    ) -> Result<(std::fs::File, bool), DaemonError> {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

        let lock_path = {
            let mut name = endpoint
                .file_name()
                .map_or_else(|| "mm3a-daemon".into(), ToOwned::to_owned);
            name.push(".lock");
            endpoint.with_file_name(name)
        };
        let endpoint_for_err = endpoint.display().to_string();
        tokio::task::spawn_blocking(move || -> Result<(std::fs::File, bool), DaemonError> {
            if let Some(parent) = endpoint.parent()
                && !parent.as_os_str().is_empty()
                && !parent.exists()
            {
                // 自建父目录强制仅当前用户可访问（0700），防止多用户目录下被预占或窥探。
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(parent)?;
                std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
            }
            let lock_file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(&lock_path)?;
            std::fs::set_permissions(&lock_path, std::fs::Permissions::from_mode(0o600))?;
            // 启动检查、清理陈旧 socket 与整个监听生命周期均持有排他文件锁，杜绝双启删活 socket。
            match lock_file.try_lock() {
                Ok(()) => {}
                Err(std::fs::TryLockError::WouldBlock) => {
                    return Err(DaemonError::EndpointInUse {
                        endpoint: endpoint_for_err,
                    });
                }
                Err(std::fs::TryLockError::Error(err)) => return Err(DaemonError::Io(err)),
            }
            Ok((lock_file, endpoint.exists()))
        })
        .await
        .map_err(|err| DaemonError::Io(std::io::Error::other(err.to_string())))?
    }

    #[cfg(unix)]
    async fn serve_unix(&self, mut shutdown_rx: watch::Receiver<bool>) -> Result<(), DaemonError> {
        use tokio::net::{UnixListener, UnixStream};

        let endpoint = self.runtime.config().endpoint.clone();
        let (_lock_file, endpoint_exists) =
            Self::acquire_unix_endpoint_lock(endpoint.clone()).await?;

        // 启动前探测并清理陈旧 socket 文件；若已有存活实例在监听则拒绝覆盖。
        if endpoint_exists {
            if UnixStream::connect(&endpoint).await.is_ok() {
                return Err(DaemonError::EndpointInUse {
                    endpoint: endpoint.display().to_string(),
                });
            }
            let endpoint_for_remove = endpoint.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _ = std::fs::remove_file(&endpoint_for_remove);
            })
            .await;
        }

        let endpoint_for_bind = endpoint.clone();
        let std_listener =
            tokio::task::spawn_blocking(move || bind_unix_listener_0600(&endpoint_for_bind))
                .await
                .map_err(|err| DaemonError::Io(std::io::Error::other(err.to_string())))??;
        let _cleanup = UnixSocketCleanupGuard {
            path: endpoint.clone(),
        };
        let listener = UnixListener::from_std(std_listener)?;

        let permits = Arc::new(Semaphore::new(self.runtime.config().max_clients.max(1)));

        loop {
            if *shutdown_rx.borrow() {
                break;
            }
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                accept_res = listener.accept() => {
                    match accept_res {
                        Ok((stream, _addr)) => {
                            let Ok(permit) = Arc::clone(&permits).try_acquire_owned() else {
                                drop(stream);
                                continue;
                            };
                            let runtime = Arc::clone(&self.runtime);
                            let conn_shutdown = shutdown_rx.clone();
                            tokio::spawn(async move {
                                let _permit = permit;
                                let _ = serve_ndjson_stream(stream, runtime, conn_shutdown).await;
                            });
                        }
                        Err(err) => {
                            return Err(DaemonError::Io(err));
                        }
                    }
                }
            }
        }

        Ok(())
    }

    #[cfg(windows)]
    async fn serve_windows_pipe(
        &self,
        mut shutdown_rx: watch::Receiver<bool>,
    ) -> Result<(), DaemonError> {
        use tokio::net::windows::named_pipe::ServerOptions;

        let endpoint = self.runtime.config().endpoint.clone();
        let pipe_name = endpoint.to_string_lossy().to_string();
        let permits = Arc::new(Semaphore::new(self.runtime.config().max_clients.max(1)));

        let mut server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&pipe_name)?;

        loop {
            if *shutdown_rx.borrow() {
                break;
            }
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                connect_res = server.connect() => {
                    connect_res?;
                    let connected = server;
                    server = ServerOptions::new().create(&pipe_name)?;

                    let Ok(permit) = Arc::clone(&permits).try_acquire_owned() else {
                        drop(connected);
                        continue;
                    };
                    let runtime = Arc::clone(&self.runtime);
                    let conn_shutdown = shutdown_rx.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        let _ = serve_ndjson_stream(connected, runtime, conn_shutdown).await;
                    });
                }
            }
        }
        Ok(())
    }
}

#[cfg(unix)]
const UNIX_SUN_PATH_SAFE_BYTES: usize = 100;

#[cfg(unix)]
static UNIX_BIND_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(unix)]
fn build_atomic_bind_tmp_path(endpoint: &std::path::Path) -> Option<PathBuf> {
    let parent = endpoint.parent()?;
    let seq = UNIX_BIND_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp_name = format!(".mm3a-bind-{}-{seq}.sock", std::process::id());
    let tmp_path = parent.join(tmp_name);
    (tmp_path.as_os_str().as_encoded_bytes().len() <= UNIX_SUN_PATH_SAFE_BYTES).then_some(tmp_path)
}

#[cfg(unix)]
fn bind_unix_listener_0600(
    endpoint: &std::path::Path,
) -> std::io::Result<std::os::unix::net::UnixListener> {
    use std::os::unix::fs::PermissionsExt;

    let perm_0600 = std::fs::Permissions::from_mode(0o600);

    // 若同目录临时路径可容纳于 sockaddr_un.sun_path（macOS 为 104 B 含 NUL），
    // 先绑定并收紧临时 inode 至 0600，再原子 rename 发布，杜绝 bind->chmod TOCTOU。
    if let Some(tmp_path) = build_atomic_bind_tmp_path(endpoint) {
        if let Err(err) = std::fs::remove_file(&tmp_path)
            && err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(err);
        }
        let listener = std::os::unix::net::UnixListener::bind(&tmp_path)?;
        if let Err(err) = std::fs::set_permissions(&tmp_path, perm_0600) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(err);
        }
        if let Err(err) = std::fs::rename(&tmp_path, endpoint) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(err);
        }
        if let Err(err) = listener.set_nonblocking(true) {
            let _ = std::fs::remove_file(endpoint);
            return Err(err);
        }
        return Ok(listener);
    }

    // 超长路径回退：在同一阻塞调用内紧接 bind 执行 chmod，消除跨调度器空窗。
    let listener = std::os::unix::net::UnixListener::bind(endpoint)?;
    if let Err(err) = std::fs::set_permissions(endpoint, perm_0600) {
        let _ = std::fs::remove_file(endpoint);
        return Err(err);
    }
    if let Err(err) = listener.set_nonblocking(true) {
        let _ = std::fs::remove_file(endpoint);
        return Err(err);
    }
    Ok(listener)
}

#[cfg(unix)]
struct UnixSocketCleanupGuard {
    path: PathBuf,
}

#[cfg(unix)]
impl Drop for UnixSocketCleanupGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// 面向任意双工字节流（Unix Socket / Windows Named Pipe / 内存测试通道）的 NDJSON 帧循环。
pub async fn serve_ndjson_stream<S>(
    stream: S,
    runtime: Arc<DaemonRuntime>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> Result<(), DaemonError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (read_half, mut write_half) = tokio::io::split(stream);
    let mut reader = BufReader::new(read_half);
    let mut event_rx = runtime.subscribe_events();
    let mut subscribed_topics: HashSet<EventTopic> = HashSet::new();
    let mut buf = Vec::with_capacity(1024);

    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        buf.clear();
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            read_res = read_bounded_line(&mut reader, &mut buf, MAX_NDJSON_LINE_BYTES) => {
                match read_res {
                    Ok(ReadLineStatus::Eof) => break,
                    Ok(ReadLineStatus::TooLarge) => {
                        let rsp = RpcResponse::err(
                            RequestId::Integer(0),
                            runtime.current_revision(),
                            RpcErrorObject {
                                code: RpcErrorCode::ProtocolError,
                                message: format!(
                                    "单行 NDJSON 请求超过最大限制 {MAX_NDJSON_LINE_BYTES} 字节"
                                ),
                                recoverable: false,
                                details: None,
                            },
                        );
                        write_json_line(&mut write_half, &rsp).await?;
                        break;
                    }
                    Ok(ReadLineStatus::Line) => {
                        let line = match std::str::from_utf8(&buf) {
                            Ok(text) => text.trim(),
                            Err(err) => {
                                let rsp = RpcResponse::err(
                                    RequestId::Integer(0),
                                    runtime.current_revision(),
                                    RpcErrorObject {
                                        code: RpcErrorCode::ProtocolError,
                                        message: format!("请求包含非法 UTF-8 字节：{err}"),
                                        recoverable: false,
                                        details: None,
                                    },
                                );
                                write_json_line(&mut write_half, &rsp).await?;
                                continue;
                            }
                        };
                        if line.is_empty() {
                            continue;
                        }
                        let rsp = handle_connection_line(
                            line,
                            &runtime,
                            &mut subscribed_topics,
                        ).await;
                        write_json_line(&mut write_half, &rsp).await?;
                    }
                    Err(err) => return Err(DaemonError::Io(err)),
                }
            }
            event_res = event_rx.recv(), if !subscribed_topics.is_empty() => {
                match event_res {
                    Ok(event) => {
                        if subscribed_topics.contains(&event.topic) {
                            write_json_line(&mut write_half, &event).await?;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        let warning = crate::protocol::RpcEvent::new(
                            EventTopic::DaemonWarning,
                            runtime.current_revision(),
                            json!({
                                "reason": "event_stream_lagged",
                                "skippedEvents": skipped,
                            }),
                        );
                        if subscribed_topics.contains(&EventTopic::DaemonWarning) {
                            write_json_line(&mut write_half, &warning).await?;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }

    Ok(())
}

async fn handle_connection_line(
    line: &str,
    runtime: &DaemonRuntime,
    subscribed_topics: &mut HashSet<EventTopic>,
) -> RpcResponse {
    // 优先检测本连接专属的 events.subscribe / events.unsubscribe，同步维护连接订阅集。
    if let Ok(req) = serde_json::from_str::<RpcRequest>(line)
        && matches!(
            req.method,
            RpcMethod::EventsSubscribe | RpcMethod::EventsUnsubscribe
        )
    {
        let rsp = runtime.dispatch_request_async(&req).await;
        if rsp.ok
            && let Ok(topics) = parse_event_topics(&req.params)
        {
            match req.method {
                RpcMethod::EventsSubscribe => {
                    for topic in topics {
                        subscribed_topics.insert(topic);
                    }
                }
                RpcMethod::EventsUnsubscribe => {
                    let raw_empty = req
                        .params
                        .get("topics")
                        .and_then(Value::as_array)
                        .is_none_or(Vec::is_empty);
                    if raw_empty {
                        subscribed_topics.clear();
                    } else {
                        for topic in topics {
                            subscribed_topics.remove(&topic);
                        }
                    }
                }
                _ => {}
            }
        }
        return rsp;
    }

    runtime.handle_ndjson_line_async(line).await
}

pub(crate) enum ReadLineStatus {
    Line,
    Eof,
    TooLarge,
}

pub(crate) async fn read_bounded_line<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    out: &mut Vec<u8>,
    max_bytes: usize,
) -> std::io::Result<ReadLineStatus> {
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return if out.is_empty() {
                Ok(ReadLineStatus::Eof)
            } else {
                Ok(ReadLineStatus::Line)
            };
        }
        if let Some(newline_pos) = available.iter().position(|&b| b == b'\n') {
            let chunk_len = newline_pos + 1;
            if out.len() + chunk_len > max_bytes {
                reader.consume(chunk_len);
                return Ok(ReadLineStatus::TooLarge);
            }
            out.extend_from_slice(&available[..chunk_len]);
            reader.consume(chunk_len);
            return Ok(ReadLineStatus::Line);
        }
        let len = available.len();
        if out.len() + len > max_bytes {
            reader.consume(len);
            return Ok(ReadLineStatus::TooLarge);
        }
        out.extend_from_slice(available);
        reader.consume(len);
    }
}

async fn write_json_line<W, T>(writer: &mut W, value: &T) -> Result<(), DaemonError>
where
    W: AsyncWrite + Unpin,
    T: serde::Serialize,
{
    let mut line = serde_json::to_string(value)?;
    line.push('\n');
    writer.write_all(line.as_bytes()).await?;
    writer.flush().await?;
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::protocol::DaemonConfig;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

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
}
