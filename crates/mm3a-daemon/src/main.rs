//! MOONDROP MM3A 本地单拥有者守护进程（`mm3a-daemon`）可执行入口。
//!
//! 默认以 Fail-Closed 真实设备待机模式启动（绝不自动注入 Mock 设备），
//! 仅在显式传入 `--mock-track` 时挂载确定性仿真传输层用于自动化联调与测试。

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use clap::{Parser, ValueEnum};
use mm3a_core::{Mm3aController, ReconnectCoordinator, ReconnectOutcome, ReconnectPolicy};
use mm3a_daemon::{
    DAEMON_NAME, DAEMON_VERSION, DaemonConfig, DaemonRuntime, DaemonServer, EventTopic,
    NativeDiscoverySource, default_daemon_endpoint, refresh_native_transports,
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

    let controller = match build_controller(args.mock_track, args.print_health).await {
        Ok(ctrl) => ctrl,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::FAILURE;
        }
    };

    let runtime = Arc::new(DaemonRuntime::with_controller(config, controller));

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
    tokio::spawn(async move {
        wait_for_shutdown_signal().await;
        let _ = shutdown_tx.send(true);
    });

    if args.mock_track.is_none() {
        spawn_native_hotplug_watcher(Arc::clone(&runtime), shutdown_rx.clone());
    }

    let server = DaemonServer::new(runtime);
    match server.serve_until(shutdown_rx).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("守护进程运行失败：{err}");
            ExitCode::FAILURE
        }
    }
}

async fn build_controller(
    mock_track: Option<MockTrackArg>,
    skip_native_probe: bool,
) -> Result<Arc<Mm3aController>, String> {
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

    // 默认 Fail-Closed 真实设备模式：启动时主动探测一次物理 USB HID / BLE 设备，
    // 未发现或未通过两级身份校验时保持未连接态，绝不伪造已连接。
    let ctrl = Arc::new(Mm3aController::new(None, None));
    if !skip_native_probe {
        let source = Arc::new(NativeDiscoverySource::default());
        let coordinator = ReconnectCoordinator::new(
            Arc::clone(&ctrl),
            source,
            ReconnectPolicy {
                wake_settle_ms: 0,
                max_attempts: 1,
                ..ReconnectPolicy::default()
            },
        );
        match coordinator.scan_and_attach_once().await {
            Ok(Some(ReconnectOutcome::Connected {
                unit_key,
                capabilities,
                ..
            })) => {
                eprintln!(
                    "[mm3a-daemon] 已挂载真实 MM3A 设备：{unit_key}（轨道 {:?}）",
                    capabilities.track
                );
            }
            Ok(_) => {}
            Err(err) => {
                eprintln!("[mm3a-daemon] 启动原生设备探测未挂载设备（保持 Fail-Closed）：{err}");
            }
        }
    }
    Ok(ctrl)
}

/// 在真实硬件模式下周期性刷新 USB HID / BLE 连接态，确保实机插拔与 OTA 前 USB 断开及时反映到 `device.list`。
fn spawn_native_hotplug_watcher(
    runtime: Arc<DaemonRuntime>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    tokio::spawn(async move {
        const POLL_INTERVAL: Duration = Duration::from_secs(3);
        const BLE_SCAN_EVERY_TICKS: u64 = 3;

        let source = NativeDiscoverySource::default();
        let mut ticker = tokio::time::interval(POLL_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        // 首次 tick 立即返回；启动前已完成首轮探测，跳过首拍。
        ticker.tick().await;
        let mut tick_count: u64 = 0;

        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                _ = ticker.tick() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                    if runtime.is_ota_in_progress() {
                        continue;
                    }
                    let (has_hid, has_ble) = runtime.controller().transport_status().await;
                    if (has_hid || has_ble) && mm3a_core::session::should_backoff_background_poll()
                    {
                        continue;
                    }
                    tick_count = tick_count.wrapping_add(1);
                    let allow_ble_scan = tick_count.is_multiple_of(BLE_SCAN_EVERY_TICKS);
                    let changed = refresh_native_transports(
                        runtime.controller(),
                        &source,
                        allow_ble_scan,
                    )
                    .await;
                    if changed {
                        let (hid_connected, ble_connected) =
                            runtime.controller().transport_status().await;
                        let track = runtime.controller().track();
                        let rev = runtime.bump_revision();
                        runtime.publish_event(
                            EventTopic::DeviceConnectionChanged,
                            rev,
                            json!({
                                "connected": hid_connected || ble_connected,
                                "hidConnected": hid_connected,
                                "bleConnected": ble_connected,
                                "track": track,
                            }),
                        );
                    }
                }
            }
        }
    });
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
