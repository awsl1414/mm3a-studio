//! MOONDROP MM3A 本地单拥有者守护进程（`mm3a-daemon`）可执行入口。
//!
//! 默认以 Fail-Closed 真实设备待机模式启动（绝不自动注入 Mock 设备），
//! 仅在显式传入 `--mock-track` 时挂载确定性仿真传输层用于自动化联调与测试。

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use clap::{Parser, ValueEnum};
use mm3a_core::{Mm3aController, ReconnectCoordinator, ReconnectOutcome, ReconnectPolicy};
use mm3a_daemon::discovery::{
    DisconnectedBleBackoff, compute_next_discovery_poll_interval,
    refresh_native_transports_with_settle,
};
use mm3a_daemon::{
    DAEMON_NAME, DAEMON_VERSION, DaemonConfig, DaemonRuntime, DaemonServer, EventTopic,
    NativeDiscoverySource, default_daemon_endpoint,
};
use serde_json::json;
use tokio::sync::watch;

/// 显式离线仿真模式可选固件轨道（仅 `--mock-track` 显式指定时启用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum MockTrackArg {
    Stock125,
    V2lite,
    V2full,
    V2debug,
}

#[cfg(feature = "mock")]
impl From<MockTrackArg> for mm3a_protocol::FirmwareTrack {
    fn from(arg: MockTrackArg) -> Self {
        match arg {
            MockTrackArg::Stock125 => Self::Stock125,
            MockTrackArg::V2lite => Self::V2Lite,
            MockTrackArg::V2full => Self::V2Full,
            MockTrackArg::V2debug => Self::V2Debug,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = DAEMON_NAME,
    version = DAEMON_VERSION,
    about = "MOONDROP MM3A 本地单拥有者守护进程（Unix Domain Socket / Windows Named Pipe）"
)]
struct CliArgs {
    /// 覆盖默认的跨进程通信端点路径（Unix Domain Socket 路径或 Windows Named Pipe 名称）
    #[arg(long = "socket", alias = "endpoint")]
    socket: Option<PathBuf>,

    /// 最大并发客户端连接数（控制器层依然严格串行化硬件 I/O）
    #[arg(long, default_value_t = 16)]
    max_clients: usize,

    /// 显式启用离线仿真传输层轨道（不指定时默认 Fail-Closed 真实设备待机模式）
    #[arg(long = "mock-track", value_enum)]
    mock_track: Option<MockTrackArg>,

    /// 仅打印守护进程健康状态 JSON 并立即退出
    #[arg(long)]
    print_health: bool,
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = CliArgs::parse();
    let config = DaemonConfig {
        endpoint: args.socket.unwrap_or_else(default_daemon_endpoint),
        max_clients: args.max_clients.max(1),
    };

    let controller = match build_controller(args.mock_track).await {
        Ok(ctrl) => ctrl,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::FAILURE;
        }
    };

    let (initial_discovery_tx, runtime) = if args.mock_track.is_none() && !args.print_health {
        let (tx, rx) = watch::channel(false);
        (
            Some(tx),
            Arc::new(
                DaemonRuntime::with_controller(config, controller)
                    .with_initial_discovery_barrier(rx),
            ),
        )
    } else {
        (
            None,
            Arc::new(DaemonRuntime::with_controller(config, controller)),
        )
    };

    if args.print_health {
        match serde_json::to_string_pretty(&runtime.health()) {
            Ok(text) => {
                println!("{text}");
                return ExitCode::SUCCESS;
            }
            Err(err) => {
                eprintln!("序列化健康检查信息失败：{err}");
                return ExitCode::FAILURE;
            }
        }
    }

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let runtime_for_signal = Arc::clone(&runtime);
    tokio::spawn(async move {
        wait_for_shutdown_signal().await;
        let _ = drain_ota_before_shutdown(&runtime_for_signal, SHUTDOWN_OTA_HOLD_MAX_WAIT).await;
        let _ = shutdown_tx.send(true);
    });

    let watcher_handle = initial_discovery_tx.map(|discovery_tx| {
        spawn_native_hotplug_watcher(Arc::clone(&runtime), shutdown_rx.clone(), discovery_tx)
    });

    let server = DaemonServer::new(Arc::clone(&runtime));
    let serve_result = server.serve_until(shutdown_rx).await;

    if let Some(handle) = watcher_handle {
        handle.abort();
        let _ = tokio::time::timeout(Duration::from_millis(500), handle).await;
    }
    // 若服务器因非信号路径提前退出而此时仍有 OTA 刷写或 5 秒保连活跃，同样执行有界等待后再断开 BLE。
    if !runtime.is_shutting_down() && runtime.is_ota_in_progress() {
        let _ = drain_ota_before_shutdown(&runtime, SHUTDOWN_OTA_HOLD_MAX_WAIT).await;
    }
    // 优雅退出前显式断开并释放底层 BLE GATT 连接，防止进程退出遗留悬空外设连接。
    let _ = tokio::time::timeout(
        Duration::from_millis(1_500),
        runtime.controller().disconnect_ble(),
    )
    .await;

    match serve_result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("守护进程运行失败：{err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg_attr(not(feature = "mock"), allow(clippy::unused_async))]
async fn build_controller(mock_track: Option<MockTrackArg>) -> Result<Arc<Mm3aController>, String> {
    if let Some(track_arg) = mock_track {
        #[cfg(feature = "mock")]
        {
            let track: mm3a_protocol::FirmwareTrack = track_arg.into();
            let mock = Arc::new(mm3a_transport::InMemoryMockTransport::new(track));
            let ctrl = Arc::new(Mm3aController::new(Some(mock.clone()), Some(mock)));
            if let Err(err) = ctrl.probe_capabilities().await {
                return Err(format!("初始化 Mock 轨道 {track:?} 能力探测失败：{err}"));
            }
            return Ok(ctrl);
        }
        #[cfg(not(feature = "mock"))]
        {
            let _ = track_arg;
            return Err("当前 mm3a-daemon 未启用 `mock` 编译特性，禁止挂载仿真传输层".to_owned());
        }
    }

    // 默认 Fail-Closed 真实设备模式：先立即构造空控制器以允许套接字 < 10 ms 就绪，
    // 首轮原生 USB HID / BLE 探测随后在后台异步任务中执行并通过 `initial_discovery_done` 通知屏障。
    Ok(Arc::new(Mm3aController::new(None, None)))
}

/// 单链路主动切源交接期间（切源静默保护窗内且瞬时无通道）的快速复查间隔。
const HANDOFF_RECHECK_INTERVAL: Duration = Duration::from_millis(300);

/// 判定热插拔轮询是否应立即发布 `DeviceConnectionChanged` 事件，以及是否延后发布离线事件。
///
/// 在主动切源后的静默保护窗内，若单链路交接瞬时出现 `connected == false`（如 `v2-lite` 切 USB
/// 或 `usb_keepalive=OFF` 切 AUX），先延后离线广播并缩短下一次唤醒间隔，待保护窗结束后若仍离线再严格收敛。
fn resolve_hotplug_connection_event(
    changed: bool,
    connected: bool,
    in_quiet_window: bool,
    deferred_disconnect_pending: &mut bool,
) -> bool {
    if connected {
        *deferred_disconnect_pending = false;
        return changed;
    }
    if in_quiet_window {
        if changed {
            *deferred_disconnect_pending = true;
        }
        return false;
    }
    if changed || *deferred_disconnect_pending {
        *deferred_disconnect_pending = false;
        return true;
    }
    false
}

async fn run_initial_native_discovery(
    runtime: &DaemonRuntime,
    source: &Arc<NativeDiscoverySource>,
    shutdown_rx: &mut watch::Receiver<bool>,
    initial_discovery_tx: &watch::Sender<bool>,
) {
    let coordinator = ReconnectCoordinator::new(
        Arc::clone(runtime.controller()),
        Arc::clone(source) as Arc<dyn mm3a_core::DeviceDiscoverySource>,
        ReconnectPolicy {
            wake_settle_ms: 0,
            max_attempts: 1,
            ..ReconnectPolicy::default()
        },
    );
    let initial_outcome = tokio::select! {
        _ = shutdown_rx.changed() => None,
        res = coordinator.scan_and_attach_once() => Some(res),
    };
    if let Some(res) = initial_outcome {
        match res {
            Ok(Some(ReconnectOutcome::Connected {
                unit_key,
                capabilities,
                ..
            })) => {
                eprintln!(
                    "[mm3a-daemon] 已挂载真实 MM3A 设备：{unit_key}（轨道 {:?}）",
                    capabilities.track
                );
                let (hid_connected, ble_connected) = runtime.controller().transport_status().await;
                let rev = runtime.bump_revision();
                runtime.publish_event(
                    EventTopic::DeviceConnectionChanged,
                    rev,
                    json!({
                        "connected": hid_connected || ble_connected,
                        "hidConnected": hid_connected,
                        "bleConnected": ble_connected,
                        "track": capabilities.track,
                    }),
                );
            }
            Ok(_) => {}
            Err(err) => {
                eprintln!("[mm3a-daemon] 启动原生设备探测未挂载设备（保持 Fail-Closed）：{err}");
            }
        }
    }
    let _ = initial_discovery_tx.send(true);
}

/// 在真实硬件模式下先异步执行首轮启动探测并释放 `initial_discovery_tx` 屏障，
/// 随后周期性刷新 USB HID / BLE 连接态，接入 `UsbAttachSettleGate` 短唤醒、
/// 全断开 BLE 指数退避（`9 s -> 18 s -> 36 s -> 60 s`）与切源静默窗离线延后。
fn spawn_native_hotplug_watcher(
    runtime: Arc<DaemonRuntime>,
    mut shutdown_rx: watch::Receiver<bool>,
    initial_discovery_tx: watch::Sender<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        const POLL_INTERVAL: Duration = Duration::from_secs(3);

        let source = Arc::new(NativeDiscoverySource::default());
        run_initial_native_discovery(&runtime, &source, &mut shutdown_rx, &initial_discovery_tx)
            .await;
        if *shutdown_rx.borrow() {
            return;
        }

        let (init_hid, init_ble) = runtime.controller().transport_status().await;
        let mut ble_backoff = DisconnectedBleBackoff::new(Instant::now(), init_hid, init_ble);
        let mut deferred_disconnect_pending = false;
        // 后台首轮探测已完成，首轮热插拔轮询先等待一个默认周期。
        let mut next_sleep = POLL_INTERVAL;

        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                () = tokio::time::sleep(next_sleep) => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                    if runtime.is_ota_in_progress() {
                        next_sleep = POLL_INTERVAL;
                        continue;
                    }
                    let (has_hid, has_ble) = runtime.controller().transport_status().await;
                    if (has_hid || has_ble) && mm3a_core::session::should_backoff_background_poll()
                    {
                        deferred_disconnect_pending = false;
                        next_sleep = POLL_INTERVAL;
                        continue;
                    }
                    let now = Instant::now();
                    let allow_ble_scan = ble_backoff.evaluate_tick(
                        now,
                        has_hid,
                        has_ble,
                        deferred_disconnect_pending,
                    );
                    let (mut changed, next_settle_remaining) = refresh_native_transports_with_settle(
                        runtime.controller(),
                        source.as_ref(),
                        allow_ble_scan,
                        false,
                    )
                    .await;
                    let (hid_connected, ble_connected) =
                        runtime.controller().transport_status().await;
                    let connected = hid_connected || ble_connected;
                    if connected && runtime.controller().needs_capability_probe() {
                        let prev_track = runtime.controller().track();
                        let _ = runtime.controller().probe_capabilities_if_needed().await;
                        if runtime.controller().track() != prev_track {
                            changed = true;
                        }
                    }
                    ble_backoff.observe_after_refresh(
                        Instant::now(),
                        hid_connected,
                        ble_connected,
                        next_settle_remaining.is_some(),
                    );
                    let in_quiet_window = runtime.controller().is_in_input_switch_quiet_window();
                    if resolve_hotplug_connection_event(
                        changed,
                        connected,
                        in_quiet_window,
                        &mut deferred_disconnect_pending,
                    ) {
                        if !connected {
                            runtime.clear_last_snapshot();
                        }
                        let track = runtime.controller().track();
                        let rev = runtime.bump_revision();
                        runtime.publish_event(
                            EventTopic::DeviceConnectionChanged,
                            rev,
                            json!({
                                "connected": connected,
                                "hidConnected": hid_connected,
                                "bleConnected": ble_connected,
                                "track": track,
                            }),
                        );
                    }
                    let base_interval = if deferred_disconnect_pending && in_quiet_window {
                        HANDOFF_RECHECK_INTERVAL
                    } else {
                        POLL_INTERVAL
                    };
                    next_sleep =
                        compute_next_discovery_poll_interval(base_interval, next_settle_remaining);
                }
            }
        }
    })
}

/// 优雅退出时等待活跃 BLE `FF15` OTA（含 5 秒 `post_commit_hold` 保连期）安全收敛的最大有界时长。
const SHUTDOWN_OTA_HOLD_MAX_WAIT: Duration = Duration::from_secs(30);

/// 收到退出信号后先标记停机并等待进行中的 OTA 刷写 / 5 秒 `post_commit_hold` 安全收敛（有界超时），
/// 再触发服务器退出广播，避免 Ctrl-C / SIGTERM 在保连期提前切断 BLE 连接。
async fn drain_ota_before_shutdown(runtime: &DaemonRuntime, max_wait: Duration) -> bool {
    runtime.begin_shutdown();
    if !runtime.is_ota_in_progress() {
        return true;
    }
    eprintln!(
        "[mm3a-daemon] 收到退出信号，检测到 BLE FF15 OTA 刷写或 5s 保连进行中，等待安全收敛（上限 {}s）...",
        max_wait.as_secs().max(1)
    );
    let drained = runtime.wait_for_ota_idle(max_wait).await;
    if drained {
        eprintln!("[mm3a-daemon] OTA 刷写与保连已安全收敛，继续优雅退出。");
    } else {
        eprintln!(
            "[mm3a-daemon] 等待 OTA 收敛达到上限 {}s，强制继续退出流程。",
            max_wait.as_secs().max(1)
        );
    }
    drained
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let Ok(mut sigterm) = signal(SignalKind::terminate()) else {
            let _ = tokio::signal::ctrl_c().await;
            return;
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = sigterm.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotplug_connection_event_defers_disconnect_during_input_switch_quiet_window() {
        let mut deferred = false;

        // 切源静默窗内单链路交接瞬时无通道：推迟广播离线并标记待对账。
        assert!(!resolve_hotplug_connection_event(
            true,
            false,
            true,
            &mut deferred
        ));
        assert!(deferred);

        // 静默窗尚未结束但通道仍未回来：继续静默等待，不提前误报离线。
        assert!(!resolve_hotplug_connection_event(
            false,
            false,
            true,
            &mut deferred
        ));
        assert!(deferred);

        // 情况 A：静默窗结束前通道成功挂回 -> 立即恢复正常并取消待发离线。
        assert!(resolve_hotplug_connection_event(
            true,
            true,
            true,
            &mut deferred
        ));
        assert!(!deferred);

        // 情况 B：静默窗内掉线且到期仍未恢复 -> 静默窗结束后严格 Fail-Closed 广播一次离线。
        assert!(!resolve_hotplug_connection_event(
            true,
            false,
            true,
            &mut deferred
        ));
        assert!(deferred);
        assert!(resolve_hotplug_connection_event(
            false,
            false,
            false,
            &mut deferred
        ));
        assert!(!deferred);
        // 已收敛后不再重复刷屏广播。
        assert!(!resolve_hotplug_connection_event(
            false,
            false,
            false,
            &mut deferred
        ));
    }

    #[tokio::test]
    async fn drain_ota_before_shutdown_is_immediate_when_idle_and_blocks_new_ota() {
        let runtime = DaemonRuntime::new(DaemonConfig::default());
        let started = Instant::now();
        let drained = drain_ota_before_shutdown(&runtime, Duration::from_secs(5)).await;
        assert!(drained);
        assert!(started.elapsed() < Duration::from_millis(200));
        assert!(runtime.is_shutting_down());

        let req = r#"{"schemaVersion":"1.0.0","kind":"request","id":42,"method":"ota.start","params":{"fotPath":"/tmp/unused.fot","currentSource":"Bluetooth","usbCableDisconnected":true,"acPowerStable":true}}"#;
        let rsp = runtime.handle_ndjson_line_async(req).await;
        assert!(!rsp.ok);
        let err = rsp.error.expect("expected shutdown rejection error");
        assert_eq!(
            err.details.as_ref().and_then(|d| d.get("reason")),
            Some(&json!("daemon_shutting_down"))
        );
    }
}
