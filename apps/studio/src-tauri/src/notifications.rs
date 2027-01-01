//! 单通道原生系统通知服务（`tauri-plugin-notification 2.8.1`）。
//!
//! 所有来自前端命令或 Rust 后台事件（设备连断、OTA 终态/保连/退出阻断、首次最小化到托盘、
//! 自动化场景切换与休眠唤醒恢复）的系统通知统一经本模块门控，确保：
//! 1. 严格遵守 `StudioPreferences.notifications` 总开关与 5 类细分开关；
//! 2. 强制执行冷却账本（连断 10 s、退出阻断 3 s、场景/唤醒 3 s）与自然日去重；
//! 3. 所有内部锁均使用中毒恢复策略，生产代码零 `unwrap()` / `expect()` / `panic!`；
//! 4. 面向用户的通知文案按当前 `StudioLocale` 生成自然双语表达，严禁泄漏底层协议术语或感叹号。

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use mm3a_core::{NotificationPreferences, StudioLocale};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::{NotificationExt, PermissionState};

use crate::commands::{broadcast_preferences, broadcast_snapshot};
use crate::dto::{
    NotificationCategoryDto, NotificationDispatchResultDto, NotificationPermissionDto,
    NotificationSkipReasonDto, SendSystemNotificationRequest,
};
use crate::error::CommandError;
use crate::state::{OtaStatusDto, StudioSnapshotDto, StudioState};

/// 设备连接/断开边沿通知冷却时间（10 秒，抑制插拔抖动连发）。
pub const DEVICE_CONNECTION_COOLDOWN_MS: u64 = 10_000;
/// OTA 退出阻断通知冷却时间（3 秒）。
pub const OTA_EXIT_BLOCKED_COOLDOWN_MS: u64 = 3_000;
/// 自动化场景、快捷键与电源唤醒通知冷却时间（3 秒）。
#[cfg(desktop)]
pub const AUTOMATION_POWER_COOLDOWN_MS: u64 = 3_000;
/// 首次最小化到托盘提示的固定去重键。
pub const TRAY_MINIMIZE_HINT_DEDUPE_KEY: &str = "tray-minimize-hint";

/// 运行期系统通知去重、冷却与边沿状态追踪器（全锁中毒安全恢复，零 panic）。
#[derive(Debug, Default)]
pub struct NotificationRuntimeState {
    cooldowns: Mutex<HashMap<String, Instant>>,
    last_connected: Mutex<Option<bool>>,
    last_ota_phase: Mutex<Option<String>>,
}

impl NotificationRuntimeState {
    /// 仅检查冷却窗口是否允许发送（不提前写入，待系统通知实际发送成功后再落账）。
    pub fn is_within_cooldown(&self, key: &str, cooldown_ms: u64, now: Instant) -> bool {
        if cooldown_ms == 0 {
            return false;
        }
        let guard = self
            .cooldowns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let window = Duration::from_millis(cooldown_ms);
        guard
            .get(key)
            .is_some_and(|prev| now.saturating_duration_since(*prev) < window)
    }

    /// 在系统通知成功送达后记录冷却时间戳。
    pub fn record_cooldown(&self, key: &str, now: Instant) {
        let mut guard = self
            .cooldowns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.insert(key.to_owned(), now);
    }

    /// 追踪设备连接状态边沿：首次观测只记基线不发通知，仅在实际 `false <-> true` 跳变时返回 `Some(next)`。
    pub fn observe_connection_edge(&self, connected: bool) -> Option<bool> {
        let mut guard = self
            .last_connected
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match *guard {
            None => {
                *guard = Some(connected);
                None
            }
            Some(prev) if prev == connected => None,
            Some(_) => {
                *guard = Some(connected);
                Some(connected)
            }
        }
    }

    /// 追踪 OTA 阶段边沿：仅在阶段首次变化时返回 `Some(next_phase)`，防止同一终态反复通知。
    pub fn observe_ota_phase_edge(&self, phase: &str) -> Option<String> {
        let mut guard = self
            .last_ota_phase
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.as_deref() == Some(phase) {
            return None;
        }
        let owned = phase.to_owned();
        *guard = Some(owned.clone());
        Some(owned)
    }
}

/// 将 `tauri::plugin::PermissionState` 映射为前后端统一强类型权限枚举。
pub const fn map_permission_state(state: PermissionState) -> NotificationPermissionDto {
    match state {
        PermissionState::Granted => NotificationPermissionDto::Granted,
        PermissionState::Denied => NotificationPermissionDto::Denied,
        PermissionState::Prompt | PermissionState::PromptWithRationale => {
            NotificationPermissionDto::Prompt
        }
    }
}

/// 纯逻辑前置门控裁决：依次校验总开关、分类开关、自然日/一次性去重、冷却窗口与权限状态。
pub fn evaluate_dispatch_gate(
    prefs: &NotificationPreferences,
    runtime: &NotificationRuntimeState,
    req: &SendSystemNotificationRequest,
    permission: NotificationPermissionDto,
    now: Instant,
) -> Result<(), NotificationSkipReasonDto> {
    if req.category != NotificationCategoryDto::Test {
        if !prefs.enabled {
            return Err(NotificationSkipReasonDto::DisabledByUser);
        }
        let category_enabled = match req.category {
            NotificationCategoryDto::DeviceEvents => prefs.categories.device_events,
            NotificationCategoryDto::OtaEvents => prefs.categories.ota_events,
            NotificationCategoryDto::AutomationAndPower => prefs.categories.automation_and_power,
            NotificationCategoryDto::CareGreetings => prefs.categories.care_greetings,
            NotificationCategoryDto::TrayHints => prefs.categories.tray_hints,
            NotificationCategoryDto::Test => true,
        };
        if !category_enabled {
            return Err(NotificationSkipReasonDto::CategoryDisabled);
        }
    }

    if req.category == NotificationCategoryDto::CareGreetings
        && let Some(dedupe_key) = req
            .dedupe_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        && prefs.last_greeting_notice_key.as_deref() == Some(dedupe_key)
    {
        return Err(NotificationSkipReasonDto::AlreadyShownToday);
    }

    if req.category == NotificationCategoryDto::TrayHints
        && req.dedupe_key.as_deref() == Some(TRAY_MINIMIZE_HINT_DEDUPE_KEY)
        && prefs.tray_minimize_hint_shown
    {
        return Err(NotificationSkipReasonDto::AlreadyShownToday);
    }

    if let Some(cooldown_ms) = req.cooldown_ms
        && cooldown_ms > 0
    {
        let cooldown_key = req
            .dedupe_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| req.category.key());
        if runtime.is_within_cooldown(cooldown_key, cooldown_ms, now) {
            return Err(NotificationSkipReasonDto::CooldownSuppressed);
        }
    }

    match permission {
        NotificationPermissionDto::Granted => Ok(()),
        NotificationPermissionDto::Denied | NotificationPermissionDto::Prompt => {
            Err(NotificationSkipReasonDto::PermissionDenied)
        }
        NotificationPermissionDto::Unsupported => Err(NotificationSkipReasonDto::Unsupported),
    }
}

/// 查询当前操作系统的原生通知权限状态（未加载插件时安全降级为 `Unsupported`，零 panic）。
pub fn permission_state(app: &AppHandle) -> NotificationPermissionDto {
    if app
        .try_state::<tauri_plugin_notification::Notification<tauri::Wry>>()
        .is_none()
    {
        return NotificationPermissionDto::Unsupported;
    }
    match app.notification().permission_state() {
        Ok(state) => map_permission_state(state),
        Err(_) => NotificationPermissionDto::Unsupported,
    }
}

/// 请求操作系统原生通知权限（桌面端与移动端均采用 `tauri-plugin-notification 2.8.1` 同步接口）。
pub fn request_permission(app: &AppHandle) -> Result<NotificationPermissionDto, CommandError> {
    if app
        .try_state::<tauri_plugin_notification::Notification<tauri::Wry>>()
        .is_none()
    {
        return Ok(NotificationPermissionDto::Unsupported);
    }
    app.notification()
        .request_permission()
        .map(map_permission_state)
        .map_err(|err| CommandError::internal(format!("请求系统通知权限失败：{err}")))
}

/// 异步查询当前操作系统的原生通知权限状态（`spawn_blocking` 卸载，避免阻塞主线程）。
pub async fn permission_state_async(app: AppHandle) -> NotificationPermissionDto {
    tokio::task::spawn_blocking(move || permission_state(&app))
        .await
        .unwrap_or(NotificationPermissionDto::Unsupported)
}

/// 异步请求操作系统原生通知权限（`spawn_blocking` 卸载跨平台弹窗/IPC 阻塞）。
pub async fn request_permission_async(
    app: AppHandle,
) -> Result<NotificationPermissionDto, CommandError> {
    tokio::task::spawn_blocking(move || request_permission(&app))
        .await
        .map_err(|err| CommandError::internal(format!("异步请求系统通知权限任务异常：{err}")))?
}

/// 异步统一单通道系统通知派发入口（`spawn_blocking` 卸载系统通知发送，锁外异步持久化问候去重键）。
pub async fn dispatch_async(
    app: &AppHandle,
    state: &StudioState,
    req: &SendSystemNotificationRequest,
) -> NotificationDispatchResultDto {
    let app_for_perm = app.clone();
    let permission = permission_state_async(app_for_perm).await;
    let prefs = state.notification_preferences();
    let now = Instant::now();

    let Some(runtime) = app.try_state::<NotificationRuntimeState>() else {
        return NotificationDispatchResultDto {
            sent: false,
            permission: NotificationPermissionDto::Unsupported,
            skip_reason: Some(NotificationSkipReasonDto::Unsupported),
            error_message: Some("Notification runtime state is not initialized".to_owned()),
        };
    };

    if let Err(skip_reason) = evaluate_dispatch_gate(&prefs, &runtime, req, permission, now) {
        return NotificationDispatchResultDto {
            sent: false,
            permission,
            skip_reason: Some(skip_reason),
            error_message: None,
        };
    }

    let title = req.title.trim().to_owned();
    let body = req.body.trim().to_owned();
    if title.is_empty() || body.is_empty() {
        return NotificationDispatchResultDto {
            sent: false,
            permission,
            skip_reason: Some(NotificationSkipReasonDto::PluginError),
            error_message: Some("Notification title and body must not be empty".to_owned()),
        };
    }

    let app_for_show = app.clone();
    let show_res = tokio::task::spawn_blocking(move || {
        app_for_show
            .notification()
            .builder()
            .title(&title)
            .body(&body)
            .show()
            .map_err(|err| err.to_string())
    })
    .await;

    match show_res {
        Ok(Ok(())) => {
            if let Some(cooldown_ms) = req.cooldown_ms
                && cooldown_ms > 0
            {
                let cooldown_key = req
                    .dedupe_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| req.category.key());
                runtime.record_cooldown(cooldown_key, now);
            }

            if req.category == NotificationCategoryDto::CareGreetings
                && let Some(key) = req
                    .dedupe_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                && let Ok(Some((snap, updated_prefs))) =
                    state.record_greeting_notice_key_async(key).await
            {
                broadcast_snapshot(app, &snap);
                broadcast_preferences(app, &updated_prefs);
            }

            NotificationDispatchResultDto {
                sent: true,
                permission,
                skip_reason: None,
                error_message: None,
            }
        }
        Ok(Err(err)) => NotificationDispatchResultDto {
            sent: false,
            permission,
            skip_reason: Some(NotificationSkipReasonDto::PluginError),
            error_message: Some(err),
        },
        Err(err) => NotificationDispatchResultDto {
            sent: false,
            permission,
            skip_reason: Some(NotificationSkipReasonDto::PluginError),
            error_message: Some(err.to_string()),
        },
    }
}

/// 统一单通道系统通知派发入口（供同步后台边沿事件回调共用）。
pub fn dispatch(
    app: &AppHandle,
    state: &StudioState,
    req: &SendSystemNotificationRequest,
) -> NotificationDispatchResultDto {
    let permission = permission_state(app);
    let prefs = state.notification_preferences();
    let now = Instant::now();

    let Some(runtime) = app.try_state::<NotificationRuntimeState>() else {
        return NotificationDispatchResultDto {
            sent: false,
            permission: NotificationPermissionDto::Unsupported,
            skip_reason: Some(NotificationSkipReasonDto::Unsupported),
            error_message: Some("Notification runtime state is not initialized".to_owned()),
        };
    };

    if let Err(skip_reason) = evaluate_dispatch_gate(&prefs, &runtime, req, permission, now) {
        return NotificationDispatchResultDto {
            sent: false,
            permission,
            skip_reason: Some(skip_reason),
            error_message: None,
        };
    }

    let title = req.title.trim();
    let body = req.body.trim();
    if title.is_empty() || body.is_empty() {
        return NotificationDispatchResultDto {
            sent: false,
            permission,
            skip_reason: Some(NotificationSkipReasonDto::PluginError),
            error_message: Some("Notification title and body must not be empty".to_owned()),
        };
    }

    match app.notification().builder().title(title).body(body).show() {
        Ok(()) => {
            if let Some(cooldown_ms) = req.cooldown_ms
                && cooldown_ms > 0
            {
                let cooldown_key = req
                    .dedupe_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| req.category.key());
                runtime.record_cooldown(cooldown_key, now);
            }

            // 深夜伴听 / 节日问候自然日去重异步落盘，统一使用 pref_write_lock 避免双锁竞争与主线程 fsync。
            if req.category == NotificationCategoryDto::CareGreetings
                && let Some(key) = req
                    .dedupe_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            {
                let app_for_save = app.clone();
                let key_owned = key.to_owned();
                tauri::async_runtime::spawn(async move {
                    if let Some(st) = app_for_save.try_state::<StudioState>()
                        && let Ok(Some((snap, updated_prefs))) =
                            st.record_greeting_notice_key_async(&key_owned).await
                    {
                        broadcast_snapshot(&app_for_save, &snap);
                        broadcast_preferences(&app_for_save, &updated_prefs);
                    }
                });
            }

            NotificationDispatchResultDto {
                sent: true,
                permission,
                skip_reason: None,
                error_message: None,
            }
        }
        Err(err) => NotificationDispatchResultDto {
            sent: false,
            permission,
            skip_reason: Some(NotificationSkipReasonDto::PluginError),
            error_message: Some(err.to_string()),
        },
    }
}

/// 统一监听快照广播中的设备连断边沿与 OTA 后台终态/收尾保连边沿。
pub fn observe_snapshot_transitions(app: &AppHandle, snapshot: &StudioSnapshotDto) {
    let Some(state) = app.try_state::<StudioState>() else {
        return;
    };
    let Some(runtime) = app.try_state::<NotificationRuntimeState>() else {
        return;
    };

    if snapshot.transport_mode != "preview"
        && let Some(next_connected) = runtime.observe_connection_edge(snapshot.connected)
    {
        notify_device_connection_changed(app, &state, next_connected, &snapshot.device_name);
    }

    if let Some(next_phase) = runtime.observe_ota_phase_edge(&snapshot.ota.phase) {
        notify_ota_phase_changed(app, &state, &snapshot.ota, &next_phase);
    }
}

fn is_main_window_focused(app: &AppHandle) -> bool {
    #[cfg(desktop)]
    {
        app.get_webview_window(crate::MAIN_WINDOW_LABEL)
            .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
    }
    #[cfg(not(desktop))]
    {
        let _ = app;
        false
    }
}

/// 设备连接 / 断开边沿系统通知（10 秒冷却）。
pub fn notify_device_connection_changed(
    app: &AppHandle,
    state: &StudioState,
    connected: bool,
    device_name: &str,
) -> NotificationDispatchResultDto {
    let name = if device_name.trim().is_empty() {
        "MOONDROP MM3A"
    } else {
        device_name.trim()
    };
    let (title, body) = match (state.locale(), connected) {
        (StudioLocale::ZhCn, true) => (
            "MM3A 已连接".to_owned(),
            format!("已连接 {name}，音量与调音控制就绪"),
        ),
        (StudioLocale::ZhCn, false) => (
            "MM3A 已断开".to_owned(),
            format!("与 {name} 断开连接，重新接入后自动恢复"),
        ),
        (StudioLocale::EnUs, true) => (
            "MM3A Connected".to_owned(),
            format!("Connected to {name}. Volume and acoustic controls are ready"),
        ),
        (StudioLocale::EnUs, false) => (
            "MM3A Disconnected".to_owned(),
            format!("Connection to {name} ended and will restore once reconnected"),
        ),
    };
    let req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::DeviceEvents,
        title,
        body,
        dedupe_key: Some("device-connection-edge".to_owned()),
        cooldown_ms: Some(DEVICE_CONNECTION_COOLDOWN_MS),
    };
    dispatch(app, state, &req)
}

/// OTA 固件升级终态（完成 / 失败）及后台收尾保连提醒。
pub fn notify_ota_phase_changed(
    app: &AppHandle,
    state: &StudioState,
    ota: &OtaStatusDto,
    phase: &str,
) -> Option<NotificationDispatchResultDto> {
    let locale = state.locale();
    let (title, body) = match phase {
        "completed" => match locale {
            StudioLocale::ZhCn => (
                "固件升级已完成".to_owned(),
                "MM3A 无线固件升级完成，音箱将自动恢复使用".to_owned(),
            ),
            StudioLocale::EnUs => (
                "Firmware Update Complete".to_owned(),
                "MM3A wireless update finished and the speaker is ready".to_owned(),
            ),
        },
        "failed" => match locale {
            StudioLocale::ZhCn => (
                "固件升级未完成".to_owned(),
                "无线升级已中断，请保持供电并在固件升级页查看详情".to_owned(),
            ),
            StudioLocale::EnUs => (
                "Firmware Update Incomplete".to_owned(),
                "Wireless update stopped early; keep power steady and check Firmware".to_owned(),
            ),
        },
        "post_commit_hold" => {
            if is_main_window_focused(app) {
                return None;
            }
            let hold_sec = (ota.min_post_commit_hold_ms.max(5_000) / 1_000).max(5);
            match locale {
                StudioLocale::ZhCn => (
                    "正在完成固件写入收尾".to_owned(),
                    format!("请保持蓝牙连接与交流供电至少 {hold_sec} 秒，等待升级自动完成"),
                ),
                StudioLocale::EnUs => (
                    "Finalizing Firmware Update".to_owned(),
                    format!(
                        "Keep Bluetooth connected and AC power steady for at least {hold_sec} seconds until completion"
                    ),
                ),
            }
        }
        _ => return None,
    };

    let req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::OtaEvents,
        title,
        body,
        dedupe_key: Some(format!("ota-phase:{phase}")),
        cooldown_ms: Some(OTA_EXIT_BLOCKED_COOLDOWN_MS),
    };
    Some(dispatch(app, state, &req))
}

/// OTA 活动期或收尾保连期间拦截关闭/退出时的系统通知（3 秒冷却）。
#[cfg(desktop)]
pub fn notify_ota_exit_blocked(
    app: &AppHandle,
    state: &StudioState,
) -> NotificationDispatchResultDto {
    let (title, body) = match state.locale() {
        StudioLocale::ZhCn => (
            "固件升级进行中，暂不可退出".to_owned(),
            "请等待当前无线固件升级及至少 5 秒收尾连接保持完成后再关闭应用".to_owned(),
        ),
        StudioLocale::EnUs => (
            "Firmware Update in Progress".to_owned(),
            "Wait for the wireless update and the 5-second completion hold to finish before closing"
                .to_owned(),
        ),
    };
    let req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::OtaEvents,
        title,
        body,
        dedupe_key: Some("ota-exit-blocked".to_owned()),
        cooldown_ms: Some(OTA_EXIT_BLOCKED_COOLDOWN_MS),
    };
    dispatch(app, state, &req)
}

/// 主窗口首次最小化到系统托盘的一次性异步提示（全程在异步任务执行，零主线程 fsync 阻塞）。
#[cfg(desktop)]
pub async fn notify_first_minimize_to_tray_async(app: AppHandle) {
    let Some(state) = app.try_state::<StudioState>() else {
        return;
    };
    let (title, body) = match state.locale() {
        StudioLocale::ZhCn => (
            "MM3A Studio 已最小化到托盘".to_owned(),
            "应用将继续在系统托盘后台运行，点击托盘图标可随时打开快捷控制或恢复主窗口".to_owned(),
        ),
        StudioLocale::EnUs => (
            "MM3A Studio Minimized to Tray".to_owned(),
            "The app remains active in the system tray. Click the tray icon anytime for quick controls"
                .to_owned(),
        ),
    };
    let req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::TrayHints,
        title,
        body,
        dedupe_key: Some(TRAY_MINIMIZE_HINT_DEDUPE_KEY.to_owned()),
        cooldown_ms: None,
    };
    let res = dispatch_async(&app, &state, &req).await;
    if res.sent
        && let Ok(Some((snap, prefs))) = state.mark_tray_minimize_hint_shown().await
    {
        broadcast_snapshot(&app, &snap);
        broadcast_preferences(&app, &prefs);
    }
}

/// 前台应用自动切换场景的系统通知入口（供 `automation_runtime.rs` 调用，3 秒冷却）。
#[cfg(desktop)]
pub fn notify_automation_scene_triggered(
    app: &AppHandle,
    state: &StudioState,
    app_name: &str,
) -> NotificationDispatchResultDto {
    let label = app_name.trim();
    let display = if label.is_empty() { "MM3A" } else { label };
    let (title, body) = match state.locale() {
        StudioLocale::ZhCn => (
            "已自动切换聆听场景".to_owned(),
            format!("检测到 {display}，已应用对应的输入源与调音配置"),
        ),
        StudioLocale::EnUs => (
            "Listening Scene Switched".to_owned(),
            format!("Detected {display} and applied its matching input and tuning profile"),
        ),
    };
    let req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::AutomationAndPower,
        title,
        body,
        dedupe_key: Some(format!("automation-scene:{display}")),
        cooldown_ms: Some(AUTOMATION_POWER_COOLDOWN_MS),
    };
    dispatch(app, state, &req)
}

/// 系统从休眠唤醒并完成连接恢复后的后台通知入口（供 `power_events.rs` 调用，3 秒冷却）。
#[cfg(desktop)]
pub fn notify_power_wake_recovered(
    app: &AppHandle,
    state: &StudioState,
    connected: bool,
) -> NotificationDispatchResultDto {
    let (title, body) = match (state.locale(), connected) {
        (StudioLocale::ZhCn, true) => (
            "休眠唤醒后已恢复连接".to_owned(),
            "已重新连接至 MM3A 音箱并同步最新状态".to_owned(),
        ),
        (StudioLocale::ZhCn, false) => (
            "系统唤醒恢复完成".to_owned(),
            "已完成休眠后状态刷新，等待 MM3A 音箱重新接入".to_owned(),
        ),
        (StudioLocale::EnUs, true) => (
            "Connection Restored After Wake".to_owned(),
            "Reconnected to MM3A and synced the latest device state".to_owned(),
        ),
        (StudioLocale::EnUs, false) => (
            "Wake Recovery Complete".to_owned(),
            "Refreshed device state after wake and waiting for MM3A to reconnect".to_owned(),
        ),
    };
    let req = SendSystemNotificationRequest {
        category: NotificationCategoryDto::AutomationAndPower,
        title,
        body,
        dedupe_key: Some("power-wake-recovered".to_owned()),
        cooldown_ms: Some(AUTOMATION_POWER_COOLDOWN_MS),
    };
    dispatch(app, state, &req)
}
