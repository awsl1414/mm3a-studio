//! 桌面端 OS 原生休眠 / 唤醒监听与 `ActivationFence` 1000 ms 恢复协调器。
//!
//! 关键不变量：
//! 1. 全模块零 `unsafe`、零 `unwrap()/expect()`；
//! 2. 收到系统休眠（`WillSleep`）时立即推进 `ActivationFence` 代际并取消任何尚未完成的唤醒定时任务，
//!    确保在途旧 USB/BLE 请求立报 `StaleGeneration` 且不会在休眠态错误重激活；
//! 3. 收到系统唤醒（`DidWake`）后严格等待 `wake_settle_ms`（默认 `1_000 ms`）让 USB 控制器与蓝牙栈重新枚举，
//!    随后激活新代际并触发设备重连与双窗口快照刷新；
//! 4. 跨平台原生监听策略：
//!    - Linux：`org.freedesktop.login1.Manager::PrepareForSleep`（优先 `gdbus monitor`，回退 `dbus-monitor`，退出时强制 `kill + wait` 杜绝孤儿进程）；
//!    - macOS：`mm3a-macos-glass` 原生 `NSWorkspace.sharedWorkspace().notificationCenter()` 订阅
//!      `NSWorkspaceWillSleepNotification` / `NSWorkspaceDidWakeNotification`（0 子进程、0.0% 闲置 CPU、退出时完整 `removeObserver:`）；
//!    - Windows：PowerShell `.NET SystemEvents.PowerModeChanged`（退出时强制 `kill + wait` 杜绝孤儿进程）；
//!    - 全平台兜底：单调时钟与挂钟漂移检测（`>= 15 s` 跳变自动合成休眠/唤醒恢复，保障受限容器/桌面环境不漏事件）。

use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
#[cfg(any(desktop, test))]
use std::time::{Instant, SystemTime};

use mm3a_core::Mm3aController;
use mm3a_transport::ActivationFence;
use serde::{Deserialize, Serialize};

use crate::bridge::current_iso8601_utc;

/// 系统唤醒后重新激活 `ActivationFence` 并重采设备身份前的标准稳定等待时长（1000 ms）。
pub const DEFAULT_WAKE_SETTLE_MS: u64 = 1_000;
/// 兜底挂钟跳变检测阈值（秒）：当墙钟相对单调时钟前跳达到该阈值，判定发生了系统休眠唤醒。
#[cfg(any(desktop, test))]
pub const DEFAULT_WALL_CLOCK_JUMP_THRESHOLD_SEC: u64 = 15;
/// 向双窗口广播系统电源生命周期事件名。
pub const POWER_LIFECYCLE_EVENT: &str = "studio://power-event";

/// 系统电源事件类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PowerEventKind {
    WillSleep,
    DidWake,
}

/// 电源事件采集来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PowerEventSource {
    LinuxLogindDbus,
    MacOsWorkspace,
    WindowsPowerEvents,
    MobileAppLifecycle,
    WallClockJumpFallback,
    InjectedTest,
}

/// 标准化 OS 电源事件。
#[cfg(any(desktop, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerEvent {
    pub kind: PowerEventKind,
    pub source: PowerEventSource,
}

/// 对前端暴露的电源生命周期状态投影。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PowerLifecycleStatusDto {
    pub backend: String,
    pub monitoring_active: bool,
    pub is_suspended: bool,
    pub current_generation: u64,
    pub wake_settle_ms: u64,
    pub sleep_count: u64,
    pub wake_count: u64,
    pub last_event: Option<PowerEventKind>,
    pub last_event_source: Option<PowerEventSource>,
    pub last_event_at: Option<String>,
}

/// 单次唤醒恢复执行结论。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WakeRecoveryOutcome {
    Recovered {
        generation: u64,
        auto_reconnected: bool,
    },
    CancelledBySubsequentSleep,
}

/// 休眠/唤醒与 `ActivationFence` 代际恢复核心协调器。
pub struct PowerLifecycleCoordinator {
    fence: Arc<ActivationFence>,
    controller: Option<Arc<Mm3aController>>,
    wake_settle: Duration,
    wake_epoch: Arc<AtomicU64>,
    status: Arc<Mutex<PowerLifecycleStatusDto>>,
}

impl std::fmt::Debug for PowerLifecycleCoordinator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PowerLifecycleCoordinator")
            .field("wake_settle", &self.wake_settle)
            .field("status", &self.status())
            .finish_non_exhaustive()
    }
}

impl PowerLifecycleCoordinator {
    /// 创建协调器；当挂载真实 `Mm3aController` 时与其内部 `ActivationFence` 保持强同步。
    pub fn new(
        controller: Option<Arc<Mm3aController>>,
        wake_settle: Duration,
        backend: impl Into<String>,
    ) -> Self {
        let fence = Arc::new(ActivationFence::new());
        if controller.is_none() {
            fence.activate();
        }
        let initial_gen = controller.as_ref().map_or_else(
            || fence.state().generation,
            |ctrl| ctrl.session_generation().0,
        );
        let settle_ms = u64::try_from(wake_settle.as_millis()).unwrap_or(DEFAULT_WAKE_SETTLE_MS);

        Self {
            fence,
            controller,
            wake_settle,
            wake_epoch: Arc::new(AtomicU64::new(0)),
            status: Arc::new(Mutex::new(PowerLifecycleStatusDto {
                backend: backend.into(),
                monitoring_active: false,
                is_suspended: false,
                current_generation: initial_gen,
                wake_settle_ms: settle_ms,
                sleep_count: 0,
                wake_count: 0,
                last_event: None,
                last_event_source: None,
                last_event_at: None,
            })),
        }
    }

    pub fn with_default_settle(
        controller: Option<Arc<Mm3aController>>,
        backend: impl Into<String>,
    ) -> Self {
        Self::new(
            controller,
            Duration::from_millis(DEFAULT_WAKE_SETTLE_MS),
            backend,
        )
    }

    #[cfg(any(desktop, test))]
    pub fn set_monitoring_active(&self, active: bool) {
        if let Ok(mut st) = self.status.lock() {
            st.monitoring_active = active;
        }
    }

    pub fn status(&self) -> PowerLifecycleStatusDto {
        self.status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    #[cfg(test)]
    pub fn is_fence_active(&self) -> bool {
        self.controller.as_ref().map_or_else(
            || self.fence.state().active,
            |ctrl| ctrl.fence().state().active,
        )
    }

    /// 处理系统休眠：推进 `wake_epoch` 取消在途唤醒，并幂等失活 `ActivationFence`。
    #[cfg(any(desktop, test))]
    pub fn handle_sleep(&self, source: PowerEventSource) -> PowerLifecycleStatusDto {
        self.wake_epoch.fetch_add(1, Ordering::SeqCst);

        let next_gen = if let Some(ctrl) = &self.controller {
            if ctrl.fence().state().active {
                ctrl.invalidate_for_sleep()
            } else {
                ctrl.fence().state().generation
            }
        } else if self.fence.state().active {
            self.fence.invalidate_for_sleep()
        } else {
            self.fence.state().generation
        };

        let mut st = self
            .status
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !st.is_suspended {
            st.sleep_count = st.sleep_count.saturating_add(1);
        }
        st.is_suspended = true;
        st.current_generation = next_gen;
        st.last_event = Some(PowerEventKind::WillSleep);
        st.last_event_source = Some(source);
        st.last_event_at = Some(current_iso8601_utc());
        st.clone()
    }

    /// 处理系统唤醒：严格等待 `wake_settle`（默认 1000 ms），若期间未再次休眠则激活新代际并回调恢复钩子。
    pub async fn handle_wake_async<F, Fut>(
        &self,
        source: PowerEventSource,
        auto_reconnect: bool,
        on_recovered: F,
    ) -> WakeRecoveryOutcome
    where
        F: FnOnce(u64) -> Fut,
        Fut: Future<Output = ()>,
    {
        let epoch_at_wake = self.wake_epoch.fetch_add(1, Ordering::SeqCst) + 1;

        if !self.wake_settle.is_zero() {
            tokio::time::sleep(self.wake_settle).await;
        }

        // 若等待期间收到新的 WillSleep 或更新的 DidWake，则丢弃陈旧唤醒，绝不在休眠态错误激活围栏。
        if self.wake_epoch.load(Ordering::SeqCst) != epoch_at_wake {
            return WakeRecoveryOutcome::CancelledBySubsequentSleep;
        }

        let new_gen = if let Some(ctrl) = &self.controller {
            ctrl.reactivate().0
        } else {
            self.fence.activate()
        };

        {
            let mut st = self
                .status
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            st.is_suspended = false;
            st.wake_count = st.wake_count.saturating_add(1);
            st.current_generation = new_gen;
            st.last_event = Some(PowerEventKind::DidWake);
            st.last_event_source = Some(source);
            st.last_event_at = Some(current_iso8601_utc());
        }

        if auto_reconnect {
            on_recovered(new_gen).await;
        }

        WakeRecoveryOutcome::Recovered {
            generation: new_gen,
            auto_reconnected: auto_reconnect,
        }
    }
}

/// 检测墙钟是否相对单调时钟发生大幅前跳（覆盖挂起/合盖唤醒的通用兜底检测）。
#[cfg(any(desktop, test))]
pub fn detect_wall_clock_sleep_jump(
    prev_mono: Instant,
    now_mono: Instant,
    prev_wall: SystemTime,
    now_wall: SystemTime,
    threshold: Duration,
) -> bool {
    let mono_elapsed = now_mono.saturating_duration_since(prev_mono);
    let Ok(wall_elapsed) = now_wall.duration_since(prev_wall) else {
        return false;
    };
    wall_elapsed.saturating_sub(mono_elapsed) >= threshold
}

/// 解析 Linux `systemd-logind` `PrepareForSleep` 信号行（兼容 `gdbus monitor` / `dbus-monitor` / `busctl`）。
#[cfg(any(target_os = "linux", test))]
pub fn parse_linux_login1_line(line: &str) -> Option<PowerEvent> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    // 1. gdbus monitor 输出格式：
    // `/org/freedesktop/login1: org.freedesktop.login1.Manager.PrepareForSleep (true,)`
    if trimmed.contains("PrepareForSleep") {
        if trimmed.contains("(true") || trimmed.contains("boolean true") {
            return Some(PowerEvent {
                kind: PowerEventKind::WillSleep,
                source: PowerEventSource::LinuxLogindDbus,
            });
        }
        if trimmed.contains("(false") || trimmed.contains("boolean false") {
            return Some(PowerEvent {
                kind: PowerEventKind::DidWake,
                source: PowerEventSource::LinuxLogindDbus,
            });
        }
    }

    // 2. dbus-monitor 信号参数紧随下一行出现 `boolean true` / `boolean false`，由状态机外层结合调用。
    None
}

/// 有状态 Linux `dbus-monitor` 解析器（处理信号头与 `boolean true/false` 分两行输出的情况）。
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Default)]
pub struct LinuxDbusLineParser {
    awaiting_prepare_for_sleep_bool: bool,
}

#[cfg(any(target_os = "linux", test))]
impl LinuxDbusLineParser {
    pub fn feed_line(&mut self, line: &str) -> Option<PowerEvent> {
        if let Some(evt) = parse_linux_login1_line(line) {
            self.awaiting_prepare_for_sleep_bool = false;
            return Some(evt);
        }
        let trimmed = line.trim();
        if trimmed.contains("member=PrepareForSleep") {
            self.awaiting_prepare_for_sleep_bool = true;
            return None;
        }
        if self.awaiting_prepare_for_sleep_bool {
            if trimmed == "boolean true" || trimmed.starts_with("boolean true ") {
                self.awaiting_prepare_for_sleep_bool = false;
                return Some(PowerEvent {
                    kind: PowerEventKind::WillSleep,
                    source: PowerEventSource::LinuxLogindDbus,
                });
            }
            if trimmed == "boolean false" || trimmed.starts_with("boolean false ") {
                self.awaiting_prepare_for_sleep_bool = false;
                return Some(PowerEvent {
                    kind: PowerEventKind::DidWake,
                    source: PowerEventSource::LinuxLogindDbus,
                });
            }
        }
        None
    }
}

/// 将 macOS 原生 `NSWorkspace` 休眠 / 唤醒通知映射为统一 [`PowerEvent`]。
#[cfg(target_os = "macos")]
pub(crate) fn map_macos_workspace_power_event(
    event: mm3a_macos_glass::MacOsPowerEvent,
) -> PowerEvent {
    match event {
        mm3a_macos_glass::MacOsPowerEvent::WillSleep => PowerEvent {
            kind: PowerEventKind::WillSleep,
            source: PowerEventSource::MacOsWorkspace,
        },
        mm3a_macos_glass::MacOsPowerEvent::DidWake => PowerEvent {
            kind: PowerEventKind::DidWake,
            source: PowerEventSource::MacOsWorkspace,
        },
    }
}

/// 解析 Windows `SystemEvents.PowerModeChanged` 输出行。
#[cfg(any(target_os = "windows", test))]
pub fn parse_windows_power_line(line: &str) -> Option<PowerEvent> {
    let trimmed = line.trim();
    if trimmed.eq_ignore_ascii_case("SUSPEND") || trimmed.contains("PowerModes.Suspend") {
        return Some(PowerEvent {
            kind: PowerEventKind::WillSleep,
            source: PowerEventSource::WindowsPowerEvents,
        });
    }
    if trimmed.eq_ignore_ascii_case("RESUME") || trimmed.contains("PowerModes.Resume") {
        return Some(PowerEvent {
            kind: PowerEventKind::DidWake,
            source: PowerEventSource::WindowsPowerEvents,
        });
    }
    None
}

/// 返回当前编译平台默认电源监控后端标识。
pub const fn platform_power_backend_name() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        "linux_logind_dbus+wallclock"
    }
    #[cfg(target_os = "macos")]
    {
        "macos_nsworkspace+wallclock"
    }
    #[cfg(target_os = "windows")]
    {
        "windows_power_events+wallclock"
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        "mobile_app_lifecycle"
    }
}

#[cfg(desktop)]
pub mod desktop {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    use std::io::{BufRead, BufReader};
    #[cfg(any(target_os = "linux", target_os = "windows", test))]
    use std::process::Child;
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    use std::process::{Command, Stdio};
    use std::sync::Arc;
    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos", test))]
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant, SystemTime};

    use tauri::{AppHandle, Emitter, Manager};
    use tokio::sync::mpsc;

    use super::{
        DEFAULT_WALL_CLOCK_JUMP_THRESHOLD_SEC, POWER_LIFECYCLE_EVENT, PowerEvent, PowerEventKind,
        PowerEventSource, PowerLifecycleCoordinator,
    };
    use crate::commands::broadcast_snapshot;
    use crate::state::{SnapshotNotifier, StudioState};

    /// 受管外部电源监控子进程槽位（用于 Linux `gdbus`/`dbus-monitor` 与 Windows `powershell`）：
    /// 任何退出、通道关闭或 `Drop` 路径均强制执行 `kill() + wait()`，防止阻塞在 `read()` 的子进程泄漏为孤儿。
    #[cfg(any(target_os = "linux", target_os = "windows", test))]
    #[derive(Default)]
    pub(crate) struct ManagedChildProcess {
        child: Mutex<Option<Child>>,
    }

    #[cfg(any(target_os = "linux", target_os = "windows", test))]
    impl ManagedChildProcess {
        pub(crate) fn install(&self, child: Child) {
            let prev = self
                .child
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .replace(child);
            if let Some(mut stale) = prev {
                let _ = stale.kill();
                let _ = stale.wait();
            }
        }

        pub(crate) fn kill_and_wait(&self) {
            let taken = self
                .child
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            if let Some(mut child) = taken {
                let _ = child.kill();
                let _ = child.wait();
            }
        }

        #[cfg(all(test, unix))]
        pub(crate) fn is_tracking_child(&self) -> bool {
            self.child
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_some()
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows", test))]
    impl Drop for ManagedChildProcess {
        fn drop(&mut self) {
            self.kill_and_wait();
        }
    }

    /// 桌面端电源监听生命周期守卫：
    /// 托管在 Tauri `App` 状态中，应用退出（`ExitRequested` / `Exit`）或 `Drop` 时自动停止监听，
    /// macOS 侧完整调用 `removeObserver:`，Linux/Windows 侧强制 `kill + wait` 子进程，零泄漏。
    pub struct DesktopPowerMonitorGuard {
        shutdown: Arc<AtomicBool>,
        coordinator: Arc<PowerLifecycleCoordinator>,
        #[cfg(target_os = "macos")]
        macos_observer: Mutex<Option<mm3a_macos_glass::MacOsPowerObserver>>,
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        managed_child: Arc<ManagedChildProcess>,
    }

    impl DesktopPowerMonitorGuard {
        /// 幂等停止原生电源监听与兜底检测任务。
        pub fn stop(&self) {
            self.shutdown.store(true, Ordering::Release);
            self.coordinator.set_monitoring_active(false);
            #[cfg(target_os = "macos")]
            if let Some(observer) = self
                .macos_observer
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
            {
                observer.stop();
            }
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            self.managed_child.kill_and_wait();
        }
    }

    impl Drop for DesktopPowerMonitorGuard {
        fn drop(&mut self) {
            self.stop();
        }
    }

    /// 在独立后台线程启动 Linux / Windows 原生电源事件子进程监听（退出时强制 `kill + wait` 零孤儿）。
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn spawn_native_os_power_reader(
        tx: mpsc::UnboundedSender<PowerEvent>,
        shutdown: Arc<AtomicBool>,
        managed_child: Arc<ManagedChildProcess>,
    ) {
        let _ = std::thread::Builder::new()
            .name("mm3a-power-monitor".to_owned())
            .spawn(move || {
                #[cfg(target_os = "linux")]
                run_linux_reader(&tx, &shutdown, &managed_child);

                #[cfg(target_os = "windows")]
                run_windows_reader(&tx, &shutdown, &managed_child);

                managed_child.kill_and_wait();
            });
    }

    #[cfg(target_os = "linux")]
    fn run_linux_reader(
        tx: &mpsc::UnboundedSender<PowerEvent>,
        shutdown: &AtomicBool,
        managed_child: &ManagedChildProcess,
    ) {
        use super::LinuxDbusLineParser;

        let attempts: [(&str, &[&str]); 2] = [
            (
                "gdbus",
                &[
                    "monitor",
                    "--system",
                    "--dest",
                    "org.freedesktop.login1",
                    "--object-path",
                    "/org/freedesktop/login1",
                ],
            ),
            (
                "dbus-monitor",
                &[
                    "--system",
                    "type='signal',interface='org.freedesktop.login1.Manager',member='PrepareForSleep'",
                ],
            ),
        ];

        for (bin, args) in attempts {
            if shutdown.load(Ordering::Acquire) {
                return;
            }
            let Ok(mut child) = Command::new(bin)
                .args(args)
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            else {
                continue;
            };
            let Some(stdout) = child.stdout.take() else {
                let _ = child.kill();
                let _ = child.wait();
                continue;
            };
            managed_child.install(child);
            if shutdown.load(Ordering::Acquire) {
                managed_child.kill_and_wait();
                return;
            }
            let mut parser = LinuxDbusLineParser::default();
            let reader = BufReader::new(stdout);
            for line_res in reader.lines() {
                if shutdown.load(Ordering::Acquire) {
                    managed_child.kill_and_wait();
                    return;
                }
                let Ok(line) = line_res else {
                    break;
                };
                if let Some(evt) = parser.feed_line(&line)
                    && tx.send(evt).is_err()
                {
                    managed_child.kill_and_wait();
                    return;
                }
            }
            managed_child.kill_and_wait();
        }
    }

    #[cfg(target_os = "windows")]
    fn run_windows_reader(
        tx: &mpsc::UnboundedSender<PowerEvent>,
        shutdown: &AtomicBool,
        managed_child: &ManagedChildProcess,
    ) {
        use std::os::windows::process::CommandExt;

        use super::parse_windows_power_line;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if shutdown.load(Ordering::Acquire) {
            return;
        }
        let script = r"
Add-Type -AssemblyName System.Windows.Forms
$handler = [Microsoft.Win32.PowerModeChangedEventHandler]{
  param($s, $e)
  if ($e.Mode -eq [Microsoft.Win32.PowerModes]::Suspend) { [Console]::Out.WriteLine('SUSPEND'); [Console]::Out.Flush() }
  elseif ($e.Mode -eq [Microsoft.Win32.PowerModes]::Resume) { [Console]::Out.WriteLine('RESUME'); [Console]::Out.Flush() }
}
[Microsoft.Win32.SystemEvents]::add_PowerModeChanged($handler)
[System.Windows.Forms.Application]::Run()
";
        let Ok(mut child) = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            return;
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return;
        };
        managed_child.install(child);
        if shutdown.load(Ordering::Acquire) {
            managed_child.kill_and_wait();
            return;
        }
        let reader = BufReader::new(stdout);
        for line_res in reader.lines() {
            if shutdown.load(Ordering::Acquire) {
                managed_child.kill_and_wait();
                return;
            }
            let Ok(line) = line_res else {
                break;
            };
            if let Some(evt) = parse_windows_power_line(&line)
                && tx.send(evt).is_err()
            {
                managed_child.kill_and_wait();
                return;
            }
        }
        managed_child.kill_and_wait();
    }

    fn spawn_wall_clock_fallback_task(
        fallback_tx: mpsc::UnboundedSender<PowerEvent>,
        shutdown: Arc<AtomicBool>,
    ) {
        tauri::async_runtime::spawn(async move {
            let threshold = Duration::from_secs(DEFAULT_WALL_CLOCK_JUMP_THRESHOLD_SEC);
            let mut prev_mono = Instant::now();
            let mut prev_wall = SystemTime::now();
            let mut ticker = tokio::time::interval(Duration::from_secs(2));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            loop {
                ticker.tick().await;
                if shutdown.load(Ordering::Acquire) || fallback_tx.is_closed() {
                    break;
                }
                let now_mono = Instant::now();
                let now_wall = SystemTime::now();
                if super::detect_wall_clock_sleep_jump(
                    prev_mono, now_mono, prev_wall, now_wall, threshold,
                ) {
                    let _ = fallback_tx.send(PowerEvent {
                        kind: PowerEventKind::WillSleep,
                        source: PowerEventSource::WallClockJumpFallback,
                    });
                    let _ = fallback_tx.send(PowerEvent {
                        kind: PowerEventKind::DidWake,
                        source: PowerEventSource::WallClockJumpFallback,
                    });
                }
                prev_mono = now_mono;
                prev_wall = now_wall;
            }
        });
    }

    fn spawn_power_event_consumer_task(
        app_handle: AppHandle,
        coordinator: Arc<PowerLifecycleCoordinator>,
        mut rx: mpsc::UnboundedReceiver<PowerEvent>,
        shutdown: Arc<AtomicBool>,
    ) {
        tauri::async_runtime::spawn(async move {
            while let Some(evt) = rx.recv().await {
                if shutdown.load(Ordering::Acquire) {
                    break;
                }
                let ota_active = app_handle
                    .try_state::<StudioState>()
                    .is_some_and(|st| st.is_ota_active());
                // ADR-005 锁定免疫：BLE OTA 活动期或 5 s 保连期内忽略 NTP 挂钟跳变兜底与休眠打断，绝不使 ActivationFence 失效或覆写离线。
                if ota_active
                    && (evt.source == PowerEventSource::WallClockJumpFallback
                        || evt.kind == PowerEventKind::WillSleep)
                {
                    continue;
                }
                match evt.kind {
                    PowerEventKind::WillSleep => {
                        let status = coordinator.handle_sleep(evt.source);
                        if let Some(st) = app_handle.try_state::<StudioState>() {
                            let app_emit = app_handle.clone();
                            let notifier: SnapshotNotifier =
                                Arc::new(move |snap| broadcast_snapshot(&app_emit, snap));
                            let _ = st.transition_state_on_sleep(Some(&notifier));
                        }
                        let _ = app_handle.emit(POWER_LIFECYCLE_EVENT, &status);
                    }
                    PowerEventKind::DidWake => {
                        let (coord, app_wake, wake_shutdown) = (
                            Arc::clone(&coordinator),
                            app_handle.clone(),
                            Arc::clone(&shutdown),
                        );
                        tauri::async_runtime::spawn(async move {
                            let auto_reconnect = app_wake
                                .try_state::<StudioState>()
                                .is_none_or(|st| st.auto_reconnect_on_wake());
                            let outcome = coord
                                .handle_wake_async(evt.source, false, |_| async {})
                                .await;
                            if wake_shutdown.load(Ordering::Acquire) {
                                return;
                            }
                            if matches!(outcome, super::WakeRecoveryOutcome::Recovered { .. }) {
                                if let Some(st) = app_wake.try_state::<StudioState>() {
                                    if st.is_ota_active() {
                                        return;
                                    }
                                    let app_emit = app_wake.clone();
                                    let notifier: SnapshotNotifier =
                                        Arc::new(move |snap| broadcast_snapshot(&app_emit, snap));
                                    let _ = st
                                        .reconcile_state_on_wake(auto_reconnect, Some(&notifier))
                                        .await;
                                }
                                crate::mascot::MascotWindowManager::reclamp_after_wake(&app_wake);
                                let _ = app_wake.emit(POWER_LIFECYCLE_EVENT, &coord.status());
                                if let Some(st) = app_wake.try_state::<StudioState>()
                                    && !st.is_ota_active()
                                {
                                    let connected = st.snapshot().is_ok_and(|snap| snap.connected);
                                    crate::notifications::notify_power_wake_recovered_async(
                                        &app_wake, &st, connected,
                                    )
                                    .await;
                                }
                            }
                        });
                    }
                }
            }
        });
    }

    /// 启动桌面端休眠/唤醒监听与 `1000 ms` `ActivationFence` 恢复调度循环。
    ///
    /// 返回 [`DesktopPowerMonitorGuard`] 交由 Tauri 宿主托管，退出时显式注销原生监听并回收全部子进程。
    pub fn spawn_desktop_power_monitor(
        app_handle: AppHandle,
        coordinator: Arc<PowerLifecycleCoordinator>,
    ) -> DesktopPowerMonitorGuard {
        coordinator.set_monitoring_active(true);
        let shutdown = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::unbounded_channel::<PowerEvent>();

        // 1. OS 原生电源事件监听（macOS 走零子进程 NSWorkspace 通知中心；Linux/Windows 走受管子进程）
        #[cfg(target_os = "macos")]
        let macos_observer = {
            let native_tx = tx.clone();
            let shutdown_cb = Arc::clone(&shutdown);
            mm3a_macos_glass::register_power_observer(move |event| {
                if !shutdown_cb.load(Ordering::Acquire) {
                    let _ = native_tx.send(super::map_macos_workspace_power_event(event));
                }
            })
        };

        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let managed_child = {
            let child_slot = Arc::new(ManagedChildProcess::default());
            spawn_native_os_power_reader(
                tx.clone(),
                Arc::clone(&shutdown),
                Arc::clone(&child_slot),
            );
            child_slot
        };

        // 2. 全平台通用挂钟跳变兜底任务（防止受限环境丢失休眠唤醒信号）
        spawn_wall_clock_fallback_task(tx, Arc::clone(&shutdown));

        // 3. 异步消费电源事件并执行 1000 ms 稳定恢复与快照广播
        spawn_power_event_consumer_task(
            app_handle,
            Arc::clone(&coordinator),
            rx,
            Arc::clone(&shutdown),
        );

        DesktopPowerMonitorGuard {
            shutdown,
            coordinator,
            #[cfg(target_os = "macos")]
            macos_observer: Mutex::new(Some(macos_observer)),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            managed_child,
        }
    }
}

#[cfg(not(desktop))]
pub mod mobile {
    use std::sync::Arc;

    use tauri::{AppHandle, Emitter, Manager, RunEvent};

    use super::{POWER_LIFECYCLE_EVENT, PowerEventSource, PowerLifecycleCoordinator};
    use crate::commands::broadcast_snapshot;
    use crate::state::{SnapshotNotifier, StudioState};

    /// 移动端前后台生命周期钩子：应用从后台恢复时刷新 `ActivationFence` 并异步重连 BLE（OTA 锁定期间免疫）。
    pub fn handle_mobile_run_event(app: &AppHandle, event: &RunEvent) {
        if !matches!(event, RunEvent::Resumed) {
            return;
        }
        if app
            .try_state::<StudioState>()
            .is_some_and(|st| st.is_ota_active())
        {
            return;
        }
        let Some(coord) = app.try_state::<Arc<PowerLifecycleCoordinator>>() else {
            return;
        };
        let coord = Arc::clone(&coord);
        let auto_reconnect = app
            .try_state::<StudioState>()
            .is_none_or(|st| st.auto_reconnect_on_wake());
        let app_for_wake = app.clone();
        tauri::async_runtime::spawn(async move {
            let outcome = coord
                .handle_wake_async(
                    PowerEventSource::MobileAppLifecycle,
                    auto_reconnect,
                    |_new_gen| {
                        let app_refresh = app_for_wake.clone();
                        async move {
                            if let Some(st) = app_refresh.try_state::<StudioState>() {
                                let app_emit = app_refresh.clone();
                                let notifier: SnapshotNotifier = Arc::new(move |snap| {
                                    broadcast_snapshot(&app_emit, snap);
                                });
                                let _ = st
                                    .refresh_snapshot_with_notifier_and_ble(Some(&notifier), true)
                                    .await;
                            }
                        }
                    },
                )
                .await;
            if matches!(outcome, super::WakeRecoveryOutcome::Recovered { .. }) {
                let status = coord.status();
                let _ = app_for_wake.emit(POWER_LIFECYCLE_EVENT, &status);
            }
        });
    }
}

#[cfg(test)]
#[path = "power_events_tests.rs"]
mod tests;
