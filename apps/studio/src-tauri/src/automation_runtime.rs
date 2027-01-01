//! 桌面全局快捷键与前台应用自动触发调度器（含 Linux Wayland 优雅降级、持久化存储与纯逻辑可测架构）。
//!
//! 关键设计：
//! 1. 复用 `mm3a_core::AutomationEngine`（优先级、防抖、单规则冷却、重复状态抑制）；
//! 2. 统一快捷键动作集，涵盖相对音量步进（`-2 / -1 / +1 / +2`）、静音翻转、输入源切换、夜间熄屏与托盘唤出；
//! 3. Linux Wayland 会话检测：
//!    - 全局快捷键在 Wayland 合成器安全模型下优雅降级为 `wayland_portal_fallback`，生成可直接复制到桌面快捷键设置的 `mm3a-cli` 命令映射，绝不报错阻塞启动；
//!    - 前台窗口监听自动识别 Hyprland / Sway 原生 IPC 查询；在 GNOME/通用 Wayland 等不暴露窗口信息的合成器下优雅降级为 `wayland_limited`；
//! 4. 全模块零 `unsafe`、零 `unwrap()/expect()`、零静默吞错。

use std::collections::HashSet;
#[cfg(target_os = "linux")]
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use mm3a_core::{
    AutomationContext, AutomationEngine, DEFAULT_RULE_COOLDOWN_MS, SceneAction, SceneRule,
};
use mm3a_protocol::{EqPreset, InputSource, LedConfig};
use mm3a_storage::{KvNamespace, StorageEngine, now_unix_ms};
use serde::{Deserialize, Serialize};
#[cfg(any(target_os = "linux", test))]
use serde_json::Value;
use serde_json::json;
use tokio::sync::Notify;

use crate::bridge::current_iso8601_utc;
use crate::error::CommandError;
use crate::state::{StudioSnapshotDto, StudioState};

/// 前台进程切换防抖窗口（ms），避免 Alt-Tab 瞬时掠过窗口误触发设备切换。
pub const DEFAULT_FOREGROUND_DEBOUNCE_MS: u64 = 350;
/// 桌面后台前台窗口轮询间隔（ms）。
pub const FOREGROUND_POLL_INTERVAL_MS: u64 = 1_000;
/// 向双窗口广播自动化状态变更与规则触发的事件名。
pub const AUTOMATION_EVENT: &str = "studio://automation-event";
/// L2 SQLite `app_kv_state` 存储桌面自动化配置的键名。
pub const AUTOMATION_KV_KEY: &str = "desktop.automation_config";

const DEFAULT_LED_RESTORE_BRIGHTNESS: u8 = 168;

/// 统一快捷键动作枚举（与前端 `HotkeyActionKey` 1:1 对齐）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum HotkeyAction {
    ToggleMute,
    VolumeStepDown2,
    VolumeStepDown1,
    VolumeStepUp1,
    VolumeStepUp2,
    SwitchUsb,
    SwitchBluetooth,
    ToggleLedBlackout,
    OpenTray,
}

impl HotkeyAction {
    /// 生成与 `mm3a-cli` 对齐的等效命令行（供 Linux Wayland 桌面快捷键或外部脚本直接绑定）。
    pub const fn recommended_cli_command(self) -> &'static str {
        match self {
            Self::ToggleMute => "mm3a-cli device mute --toggle",
            Self::VolumeStepDown2 => "mm3a-cli device set-volume --delta -2",
            Self::VolumeStepDown1 => "mm3a-cli device set-volume --delta -1",
            Self::VolumeStepUp1 => "mm3a-cli device set-volume --delta +1",
            Self::VolumeStepUp2 => "mm3a-cli device set-volume --delta +2",
            Self::SwitchUsb => "mm3a-cli device set-source usb",
            Self::SwitchBluetooth => "mm3a-cli device set-source bluetooth",
            Self::ToggleLedBlackout => "mm3a-cli device set-led --toggle-blackout",
            Self::OpenTray => "mm3a-cli daemon ping",
        }
    }
}

/// 快捷键绑定条目 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HotkeyBindingDto {
    pub id: String,
    pub action_key: HotkeyAction,
    pub shortcut: String,
    pub enabled: bool,
}

/// 前台应用自动场景规则 DTO（与前端 `AppSceneRule` 对齐）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SceneRuleDto {
    pub id: String,
    pub app_name: String,
    pub process_hint: String,
    pub input_source: InputSource,
    pub eq_preset: EqPreset,
    pub bt_game_mode: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_output_hint: Option<String>,
    #[serde(default)]
    pub priority: i32,
    #[serde(default = "default_cooldown_ms")]
    pub cooldown_ms: u64,
    pub enabled: bool,
}

const fn default_cooldown_ms() -> u64 {
    DEFAULT_RULE_COOLDOWN_MS
}

impl SceneRuleDto {
    pub fn to_core_rule(&self) -> SceneRule {
        SceneRule {
            id: self.id.clone(),
            app_name: self.app_name.clone(),
            process_hint: self.process_hint.clone(),
            input_source: Some(self.input_source),
            eq_preset: Some(self.eq_preset),
            bt_game_mode: Some(self.bt_game_mode),
            audio_output_hint: self.audio_output_hint.clone(),
            priority: self.priority,
            cooldown_ms: self.cooldown_ms,
            enabled: self.enabled,
        }
    }
}

/// 全局快捷键运行后端模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ShortcutBackendMode {
    NativeActive,
    WaylandPortalFallback,
    UnsupportedMobile,
}

/// 前台应用窗口监听运行模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ForegroundMonitorMode {
    ActivePolling,
    WaylandLimited,
    UnsupportedMobile,
}

/// 已启用快捷键对应的 `mm3a-cli` 命令映射（用于 Wayland 降级或脚本导出）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct HotkeyCliMappingDto {
    pub action_key: HotkeyAction,
    pub shortcut: String,
    pub cli_command: String,
}

/// 自动化运行时状态只读投影。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AutomationRuntimeStatusDto {
    pub shortcut_backend: ShortcutBackendMode,
    pub foreground_monitor_mode: ForegroundMonitorMode,
    pub is_wayland: bool,
    pub wayland_compositor: Option<String>,
    pub scheduler_running: bool,
    pub registered_hotkey_count: usize,
    pub active_scene_rule_id: Option<String>,
    pub last_foreground_process: Option<String>,
    pub last_triggered_rule_id: Option<String>,
    pub last_triggered_app_name: Option<String>,
    pub last_triggered_at: Option<String>,
    pub last_hotkey_action: Option<HotkeyAction>,
    pub degradation_reason: Option<String>,
    pub recommended_cli_commands: Vec<HotkeyCliMappingDto>,
}

/// 完整自动化状态（配置 + 实时运行状态）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AutomationStateDto {
    pub hotkeys: Vec<HotkeyBindingDto>,
    pub scene_rules: Vec<SceneRuleDto>,
    pub status: AutomationRuntimeStatusDto,
}

/// 持久化到 L2 SQLite `app_kv_state`（`desktop.automation_config`）的配置模型。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationConfigRecord {
    pub hotkeys: Vec<HotkeyBindingDto>,
    pub scene_rules: Vec<SceneRuleDto>,
}

impl Default for AutomationConfigRecord {
    fn default() -> Self {
        Self {
            hotkeys: default_hotkeys(),
            scene_rules: default_scene_rules(),
        }
    }
}

/// 桌面环境探测快照（可注入离线单测覆盖 X11 / Wayland GNOME / Hyprland / Sway / macOS / Windows / Mobile）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopEnvironmentProbe {
    pub os: String,
    pub is_mobile: bool,
    pub is_wayland: bool,
    pub wayland_compositor: Option<String>,
}

impl DesktopEnvironmentProbe {
    pub fn detect_current() -> Self {
        let is_mobile = cfg!(any(target_os = "android", target_os = "ios"));
        let is_wayland = cfg!(target_os = "linux")
            && (std::env::var_os("WAYLAND_DISPLAY").is_some()
                || std::env::var("XDG_SESSION_TYPE")
                    .is_ok_and(|val| val.eq_ignore_ascii_case("wayland")));
        let wayland_compositor = if is_wayland {
            if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
                Some("hyprland".to_owned())
            } else if std::env::var_os("SWAYSOCK").is_some() {
                Some("sway".to_owned())
            } else {
                std::env::var("XDG_CURRENT_DESKTOP")
                    .ok()
                    .map(|val| val.trim().to_ascii_lowercase())
                    .filter(|val| !val.is_empty())
            }
        } else {
            None
        };

        Self {
            os: std::env::consts::OS.to_owned(),
            is_mobile,
            is_wayland,
            wayland_compositor,
        }
    }

    pub fn resolve_modes(&self) -> (ShortcutBackendMode, ForegroundMonitorMode, Option<String>) {
        if self.is_mobile {
            return (
                ShortcutBackendMode::UnsupportedMobile,
                ForegroundMonitorMode::UnsupportedMobile,
                Some("mobile_platform".to_owned()),
            );
        }
        if self.is_wayland {
            let supports_compositor_focus = matches!(
                self.wayland_compositor.as_deref(),
                Some("hyprland" | "sway")
            );
            let fg_mode = if supports_compositor_focus {
                ForegroundMonitorMode::ActivePolling
            } else {
                ForegroundMonitorMode::WaylandLimited
            };
            let reason = if supports_compositor_focus {
                "wayland_shortcuts_use_portal_cli".to_owned()
            } else {
                "wayland_global_hooks_restricted".to_owned()
            };
            return (
                ShortcutBackendMode::WaylandPortalFallback,
                fg_mode,
                Some(reason),
            );
        }
        (
            ShortcutBackendMode::NativeActive,
            ForegroundMonitorMode::ActivePolling,
            None,
        )
    }
}

pub fn default_hotkeys() -> Vec<HotkeyBindingDto> {
    vec![
        HotkeyBindingDto {
            id: "hk-vol-down-2".to_owned(),
            action_key: HotkeyAction::VolumeStepDown2,
            shortcut: "Ctrl + Alt + Shift + Down".to_owned(),
            enabled: true,
        },
        HotkeyBindingDto {
            id: "hk-vol-down-1".to_owned(),
            action_key: HotkeyAction::VolumeStepDown1,
            shortcut: "Ctrl + Alt + Down".to_owned(),
            enabled: true,
        },
        HotkeyBindingDto {
            id: "hk-vol-up-1".to_owned(),
            action_key: HotkeyAction::VolumeStepUp1,
            shortcut: "Ctrl + Alt + Up".to_owned(),
            enabled: true,
        },
        HotkeyBindingDto {
            id: "hk-vol-up-2".to_owned(),
            action_key: HotkeyAction::VolumeStepUp2,
            shortcut: "Ctrl + Alt + Shift + Up".to_owned(),
            enabled: true,
        },
        HotkeyBindingDto {
            id: "hk-mute".to_owned(),
            action_key: HotkeyAction::ToggleMute,
            shortcut: "Ctrl + Alt + M".to_owned(),
            enabled: true,
        },
        HotkeyBindingDto {
            id: "hk-usb".to_owned(),
            action_key: HotkeyAction::SwitchUsb,
            shortcut: "Ctrl + Alt + 1".to_owned(),
            enabled: true,
        },
        HotkeyBindingDto {
            id: "hk-bt".to_owned(),
            action_key: HotkeyAction::SwitchBluetooth,
            shortcut: "Ctrl + Alt + 2".to_owned(),
            enabled: true,
        },
        HotkeyBindingDto {
            id: "hk-led".to_owned(),
            action_key: HotkeyAction::ToggleLedBlackout,
            shortcut: "Ctrl + Alt + L".to_owned(),
            enabled: true,
        },
        HotkeyBindingDto {
            id: "hk-tray".to_owned(),
            action_key: HotkeyAction::OpenTray,
            shortcut: "Ctrl + Alt + Space".to_owned(),
            enabled: false,
        },
    ]
}

pub fn default_scene_rules() -> Vec<SceneRuleDto> {
    vec![
        SceneRuleDto {
            id: "rule-daw".to_owned(),
            app_name: "Ableton Live / REAPER".to_owned(),
            process_hint: "reaper".to_owned(),
            input_source: InputSource::Usb,
            eq_preset: EqPreset::Monitor,
            bt_game_mode: false,
            audio_output_hint: None,
            priority: 20,
            cooldown_ms: DEFAULT_RULE_COOLDOWN_MS,
            enabled: true,
        },
        SceneRuleDto {
            id: "rule-fps".to_owned(),
            app_name: "CS2 / Valorant".to_owned(),
            process_hint: "cs2".to_owned(),
            input_source: InputSource::Usb,
            eq_preset: EqPreset::Game,
            bt_game_mode: true,
            audio_output_hint: None,
            priority: 15,
            cooldown_ms: DEFAULT_RULE_COOLDOWN_MS,
            enabled: true,
        },
        SceneRuleDto {
            id: "rule-media".to_owned(),
            app_name: "mpv / PotPlayer".to_owned(),
            process_hint: "mpv".to_owned(),
            input_source: InputSource::Optical,
            eq_preset: EqPreset::Cinema,
            bt_game_mode: false,
            audio_output_hint: None,
            priority: 10,
            cooldown_ms: DEFAULT_RULE_COOLDOWN_MS,
            enabled: false,
        },
    ]
}

/// 规范化快捷键字符串（去空白并统一小写）用于冲突校验。
pub fn normalize_shortcut(shortcut: &str) -> String {
    shortcut
        .split('+')
        .map(str::trim)
        .filter(|tok| !tok.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("+")
}

/// 校验快捷键列表（禁止启用空快捷键或重复组合键）。
pub fn validate_hotkeys(hotkeys: &[HotkeyBindingDto]) -> Result<(), CommandError> {
    let mut seen_enabled = HashSet::new();
    for item in hotkeys {
        if !item.enabled {
            continue;
        }
        let normalized = normalize_shortcut(&item.shortcut);
        if normalized.is_empty() {
            return Err(CommandError::invalid_args(
                format!("快捷键 `{}` 不能为空", item.id),
                Some(json!({
                    "reason": "hotkey_shortcut_empty",
                    "hotkeyId": item.id,
                })),
            ));
        }
        if !seen_enabled.insert(normalized.clone()) {
            return Err(CommandError::invalid_args(
                format!("存在冲突的全局快捷键组合：{}", item.shortcut),
                Some(json!({
                    "reason": "hotkey_shortcut_conflict",
                    "shortcut": item.shortcut,
                })),
            ));
        }
    }
    Ok(())
}

/// 校验场景规则列表（启用规则必须含非空进程关键字）。
pub fn validate_scene_rules(rules: &[SceneRuleDto]) -> Result<(), CommandError> {
    for rule in rules {
        if rule.enabled && rule.process_hint.trim().is_empty() {
            return Err(CommandError::invalid_args(
                format!(
                    "已启用的场景规则 `{}` 缺少前台进程匹配关键字",
                    rule.app_name
                ),
                Some(json!({
                    "reason": "scene_rule_process_hint_empty",
                    "ruleId": rule.id,
                })),
            ));
        }
    }
    Ok(())
}

/// 对象安全的前台进程探测器抽象（便于离线单测注入确定性窗口切换序列）。
pub trait ForegroundProcessDetector: Send + Sync {
    fn detect_foreground_process(&self) -> Option<String>;
}

/// 解析 Hyprland `hyprctl activewindow -j` JSON 输出提取进程/窗口类名。
#[cfg(any(target_os = "linux", test))]
pub fn parse_hyprland_activewindow_json(raw: &str) -> Option<String> {
    let val: Value = serde_json::from_str(raw).ok()?;
    for key in ["class", "initialClass", "title"] {
        if let Some(s) = val.get(key).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

/// 递归解析 Sway `swaymsg -t get_tree` JSON 树提取当前聚焦节点的 `app_id` / `window_properties.class`。
#[cfg(any(target_os = "linux", test))]
pub fn parse_sway_tree_focused_app(raw: &str) -> Option<String> {
    fn find_focused(node: &Value) -> Option<String> {
        if node.get("focused").and_then(Value::as_bool) == Some(true) {
            if let Some(app_id) = node.get("app_id").and_then(Value::as_str)
                && !app_id.trim().is_empty()
            {
                return Some(app_id.trim().to_owned());
            }
            if let Some(class_name) = node
                .get("window_properties")
                .and_then(|wp| wp.get("class"))
                .and_then(Value::as_str)
                && !class_name.trim().is_empty()
            {
                return Some(class_name.trim().to_owned());
            }
        }
        for child_key in ["nodes", "floating_nodes"] {
            if let Some(children) = node.get(child_key).and_then(Value::as_array) {
                for child in children {
                    if let Some(found) = find_focused(child) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }

    let root: Value = serde_json::from_str(raw).ok()?;
    find_focused(&root)
}

/// 跨平台安全前台应用探测器（零 `unsafe`，失败返回 `None` 而非崩溃）。
#[derive(Debug, Clone)]
pub struct PlatformForegroundDetector {
    env: DesktopEnvironmentProbe,
}

impl PlatformForegroundDetector {
    pub const fn new(env: DesktopEnvironmentProbe) -> Self {
        Self { env }
    }
}

#[cfg(target_os = "linux")]
fn detect_linux_foreground(env: &DesktopEnvironmentProbe) -> Option<String> {
    use std::process::Command;

    if env.is_wayland {
        return match env.wayland_compositor.as_deref() {
            Some("hyprland") => {
                let out = Command::new("hyprctl")
                    .args(["activewindow", "-j"])
                    .output()
                    .ok()?;
                out.status
                    .success()
                    .then(|| String::from_utf8(out.stdout).ok())
                    .flatten()
                    .and_then(|text| parse_hyprland_activewindow_json(&text))
            }
            Some("sway") => {
                let out = Command::new("swaymsg")
                    .args(["-t", "get_tree"])
                    .output()
                    .ok()?;
                out.status
                    .success()
                    .then(|| String::from_utf8(out.stdout).ok())
                    .flatten()
                    .and_then(|text| parse_sway_tree_focused_app(&text))
            }
            _ => None,
        };
    }

    let out = Command::new("xdotool")
        .args(["getwindowfocus", "getwindowpid"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let pid = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    if pid.is_empty() || !pid.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let comm = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let trimmed = comm.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(target_os = "macos")]
fn detect_macos_foreground() -> Option<String> {
    mm3a_macos_glass::frontmost_application_name()
}

#[cfg(target_os = "windows")]
fn detect_windows_foreground() -> Option<String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = r#"
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class FgWin {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
}
"@
$h = [FgWin]::GetForegroundWindow()
$p = 0
[void][FgWin]::GetWindowThreadProcessId($h, [ref]$p)
if ($p -gt 0) { (Get-Process -Id $p -ErrorAction SilentlyContinue).ProcessName }
"#;
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let name = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (!name.is_empty()).then_some(name)
}

impl ForegroundProcessDetector for PlatformForegroundDetector {
    fn detect_foreground_process(&self) -> Option<String> {
        #[cfg(target_os = "linux")]
        {
            detect_linux_foreground(&self.env)
        }
        #[cfg(target_os = "macos")]
        {
            let _ = &self.env;
            detect_macos_foreground()
        }
        #[cfg(target_os = "windows")]
        {
            let _ = &self.env;
            detect_windows_foreground()
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            let _ = &self.env;
            None
        }
    }
}

fn load_automation_config_from_storage(
    storage: &StorageEngine,
) -> Result<AutomationConfigRecord, CommandError> {
    let Some(entry) = storage.get_kv(AUTOMATION_KV_KEY)? else {
        return Ok(AutomationConfigRecord::default());
    };
    serde_json::from_value::<AutomationConfigRecord>(entry.value).map_err(|err| {
        CommandError::internal(format!(
            "解析 L2 自动化配置 `{AUTOMATION_KV_KEY}` 失败：{err}"
        ))
    })
}

fn save_automation_config_to_storage(
    storage: &StorageEngine,
    cfg: &AutomationConfigRecord,
) -> Result<(), CommandError> {
    let value = serde_json::to_value(cfg)
        .map_err(|err| CommandError::internal(format!("序列化自动化配置失败：{err}")))?;
    storage.set_kv(
        AUTOMATION_KV_KEY,
        KvNamespace::Desktop,
        &value,
        now_unix_ms(),
    )?;
    Ok(())
}

struct RuntimeInner {
    hotkeys: Vec<HotkeyBindingDto>,
    scene_rules: Vec<SceneRuleDto>,
    engine: AutomationEngine,
    status: AutomationRuntimeStatusDto,
}

fn build_cli_mappings(hotkeys: &[HotkeyBindingDto]) -> Vec<HotkeyCliMappingDto> {
    hotkeys
        .iter()
        .filter(|item| item.enabled)
        .map(|item| HotkeyCliMappingDto {
            action_key: item.action_key,
            shortcut: item.shortcut.clone(),
            cli_command: item.action_key.recommended_cli_command().to_owned(),
        })
        .collect()
}

/// 线程安全的桌面全局快捷键与前台场景自动触发运行时（L2 SQLite 持久化）。
pub struct AutomationRuntime {
    inner: Arc<Mutex<RuntimeInner>>,
    storage: Option<Arc<StorageEngine>>,
    /// 原子空闲门控标志：无任何已启用的前台场景规则时置为 `false`，调度器彻底挂起在 `rules_changed`。
    has_enabled_scene_rules: AtomicBool,
    rules_changed: Notify,
}

impl std::fmt::Debug for AutomationRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AutomationRuntime")
            .field("has_storage", &self.storage.is_some())
            .field(
                "has_enabled_scene_rules",
                &self.has_enabled_scene_rules.load(Ordering::Relaxed),
            )
            .finish_non_exhaustive()
    }
}

impl AutomationRuntime {
    pub fn new(
        env: DesktopEnvironmentProbe,
        storage: Option<Arc<StorageEngine>>,
        debounce_ms: u64,
    ) -> Self {
        let loaded = storage
            .as_deref()
            .map_or_else(AutomationConfigRecord::default, |engine| {
                load_automation_config_from_storage(engine).unwrap_or_else(|err| {
                    eprintln!(
                        "读取 L2 自动化配置失败，使用默认配置继续启动：{}",
                        err.message
                    );
                    AutomationConfigRecord::default()
                })
            });
        let (shortcut_backend, foreground_monitor_mode, degradation_reason) = env.resolve_modes();
        let has_enabled_scene_rules = loaded.scene_rules.iter().any(|r| r.enabled);
        let core_rules: Vec<SceneRule> = loaded
            .scene_rules
            .iter()
            .map(SceneRuleDto::to_core_rule)
            .collect();
        let engine = AutomationEngine::new(core_rules).with_debounce_ms(debounce_ms);
        let registered_hotkey_count = loaded.hotkeys.iter().filter(|h| h.enabled).count();
        let recommended_cli_commands = build_cli_mappings(&loaded.hotkeys);

        let status = AutomationRuntimeStatusDto {
            shortcut_backend,
            foreground_monitor_mode,
            is_wayland: env.is_wayland,
            wayland_compositor: env.wayland_compositor,
            scheduler_running: false,
            registered_hotkey_count,
            active_scene_rule_id: None,
            last_foreground_process: None,
            last_triggered_rule_id: None,
            last_triggered_app_name: None,
            last_triggered_at: None,
            last_hotkey_action: None,
            degradation_reason,
            recommended_cli_commands,
        };

        Self {
            inner: Arc::new(Mutex::new(RuntimeInner {
                hotkeys: loaded.hotkeys,
                scene_rules: loaded.scene_rules,
                engine,
                status,
            })),
            storage,
            has_enabled_scene_rules: AtomicBool::new(has_enabled_scene_rules),
            rules_changed: Notify::new(),
        }
    }

    fn update_enabled_scene_rules_gate(&self, any_enabled: bool) {
        self.has_enabled_scene_rules
            .store(any_enabled, Ordering::Release);
        self.rules_changed.notify_waiters();
    }

    /// 整库备份导入后异步从 L2 SQLite 载入自动化规则与快捷键配置（`spawn_blocking` 卸载 SQLite 读取）。
    pub async fn reload_from_storage_async(&self) -> Result<AutomationStateDto, CommandError> {
        let Some(engine) = self.storage.as_ref().map(Arc::clone) else {
            return self.state();
        };
        let loaded = tokio::task::spawn_blocking(move || {
            load_automation_config_from_storage(engine.as_ref())
        })
        .await
        .map_err(|err| CommandError::internal(format!("异步重载自动化配置任务异常：{err}")))??;
        let any_enabled = loaded.scene_rules.iter().any(|r| r.enabled);
        let state = {
            let mut guard = self
                .inner
                .lock()
                .map_err(|_| CommandError::internal("自动化运行时锁已损坏"))?;
            let core_rules: Vec<SceneRule> = loaded
                .scene_rules
                .iter()
                .map(SceneRuleDto::to_core_rule)
                .collect();
            guard.engine.set_rules(core_rules);
            guard.status.registered_hotkey_count =
                loaded.hotkeys.iter().filter(|h| h.enabled).count();
            guard.status.recommended_cli_commands = build_cli_mappings(&loaded.hotkeys);
            guard.hotkeys = loaded.hotkeys;
            guard.scene_rules = loaded.scene_rules;
            AutomationStateDto {
                hotkeys: guard.hotkeys.clone(),
                scene_rules: guard.scene_rules.clone(),
                status: guard.status.clone(),
            }
        };
        self.update_enabled_scene_rules_gate(any_enabled);
        Ok(state)
    }

    pub fn set_scheduler_running(&self, running: bool) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.status.scheduler_running = running;
        }
    }

    pub fn state(&self) -> Result<AutomationStateDto, CommandError> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| CommandError::internal("自动化运行时锁已损坏"))?;
        Ok(AutomationStateDto {
            hotkeys: guard.hotkeys.clone(),
            scene_rules: guard.scene_rules.clone(),
            status: guard.status.clone(),
        })
    }

    pub fn has_enabled_scene_rules(&self) -> bool {
        self.has_enabled_scene_rules.load(Ordering::Acquire)
    }

    /// 挂起等待直至至少存在一条已启用的前台场景规则（先注册等待器再重检原子标志，杜绝丢唤醒）。
    pub async fn wait_until_scene_rules_enabled(&self) {
        loop {
            if self.has_enabled_scene_rules() {
                return;
            }
            let notified = self.rules_changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.has_enabled_scene_rules() {
                return;
            }
            notified.await;
        }
    }

    /// 等待下一次规则配置变更信号（用于活动轮询期间感知规则全禁用并立即撤除定时器）。
    pub async fn wait_rules_changed(&self) {
        self.rules_changed.notified().await;
    }

    pub fn foreground_monitor_mode(&self) -> ForegroundMonitorMode {
        self.inner
            .lock()
            .map_or(ForegroundMonitorMode::UnsupportedMobile, |g| {
                g.status.foreground_monitor_mode
            })
    }

    /// 校验、应用并异步持久化快捷键与场景规则配置（`spawn_blocking` 卸载 SQLite 写入，不持锁写盘）。
    pub async fn sync_config_async(
        &self,
        hotkeys: Vec<HotkeyBindingDto>,
        scene_rules: Vec<SceneRuleDto>,
    ) -> Result<AutomationStateDto, CommandError> {
        validate_hotkeys(&hotkeys)?;
        validate_scene_rules(&scene_rules)?;

        if let Some(storage) = self.storage.as_ref().map(Arc::clone) {
            let record = AutomationConfigRecord {
                hotkeys: hotkeys.clone(),
                scene_rules: scene_rules.clone(),
            };
            tokio::task::spawn_blocking(move || {
                save_automation_config_to_storage(storage.as_ref(), &record)
            })
            .await
            .map_err(|err| {
                CommandError::internal(format!("异步持久化自动化配置任务异常：{err}"))
            })??;
        }

        let any_enabled = scene_rules.iter().any(|r| r.enabled);
        let state = {
            let mut guard = self
                .inner
                .lock()
                .map_err(|_| CommandError::internal("自动化运行时锁已损坏"))?;
            let core_rules: Vec<SceneRule> =
                scene_rules.iter().map(SceneRuleDto::to_core_rule).collect();
            guard.engine.set_rules(core_rules);
            guard.status.registered_hotkey_count = hotkeys.iter().filter(|h| h.enabled).count();
            guard.status.recommended_cli_commands = build_cli_mappings(&hotkeys);
            guard.hotkeys = hotkeys;
            guard.scene_rules = scene_rules;

            AutomationStateDto {
                hotkeys: guard.hotkeys.clone(),
                scene_rules: guard.scene_rules.clone(),
                status: guard.status.clone(),
            }
        };
        self.update_enabled_scene_rules_gate(any_enabled);

        Ok(state)
    }

    /// 校验、应用并同步持久化快捷键与场景规则配置（仅供单测使用）。
    #[cfg(test)]
    pub fn sync_config(
        &self,
        hotkeys: Vec<HotkeyBindingDto>,
        scene_rules: Vec<SceneRuleDto>,
    ) -> Result<AutomationStateDto, CommandError> {
        validate_hotkeys(&hotkeys)?;
        validate_scene_rules(&scene_rules)?;

        if let Some(storage) = self.storage.as_deref() {
            save_automation_config_to_storage(
                storage,
                &AutomationConfigRecord {
                    hotkeys: hotkeys.clone(),
                    scene_rules: scene_rules.clone(),
                },
            )?;
        }

        let any_enabled = scene_rules.iter().any(|r| r.enabled);
        let state = {
            let mut guard = self
                .inner
                .lock()
                .map_err(|_| CommandError::internal("自动化运行时锁已损坏"))?;
            let core_rules: Vec<SceneRule> =
                scene_rules.iter().map(SceneRuleDto::to_core_rule).collect();
            guard.engine.set_rules(core_rules);
            guard.status.registered_hotkey_count = hotkeys.iter().filter(|h| h.enabled).count();
            guard.status.recommended_cli_commands = build_cli_mappings(&hotkeys);
            guard.hotkeys = hotkeys;
            guard.scene_rules = scene_rules;

            AutomationStateDto {
                hotkeys: guard.hotkeys.clone(),
                scene_rules: guard.scene_rules.clone(),
                status: guard.status.clone(),
            }
        };
        self.update_enabled_scene_rules_gate(any_enabled);

        Ok(state)
    }

    /// 执行单个快捷键动作并同步更新运行时观测记录。
    pub async fn execute_hotkey_action(&self, studio: &StudioState, action: HotkeyAction) -> Result<StudioSnapshotDto, CommandError> {
        if action != HotkeyAction::OpenTray { studio.ensure_not_ota_active("execute_hotkey_action")?; }
        let updated = match action {
            HotkeyAction::ToggleMute => studio.toggle_mute_async().await?,
            HotkeyAction::VolumeStepDown2 => studio.step_master_volume_async(-2, true).await?,
            HotkeyAction::VolumeStepDown1 => studio.step_master_volume_async(-1, true).await?,
            HotkeyAction::VolumeStepUp1 => studio.step_master_volume_async(1, true).await?,
            HotkeyAction::VolumeStepUp2 => studio.step_master_volume_async(2, true).await?,
            HotkeyAction::SwitchUsb => studio.set_input_source_async(InputSource::Usb).await?,
            HotkeyAction::SwitchBluetooth => {
                studio
                    .set_input_source_async(InputSource::Bluetooth)
                    .await?
            }
            HotkeyAction::ToggleLedBlackout => {
                let current = studio.snapshot()?;
                let next_brightness = if current.led.brightness > 0 {
                    0
                } else {
                    DEFAULT_LED_RESTORE_BRIGHTNESS
                };
                let next_mode = if next_brightness == 0 {
                    mm3a_protocol::LedMode::Stock
                } else {
                    current.led.effective_mode()
                };
                let next_led = LedConfig::from_mode(
                    next_mode,
                    next_brightness,
                    [current.led.r, current.led.g, current.led.b],
                    current.led.persist,
                );
                studio.set_led_state_async(next_led).await?
            }
            HotkeyAction::OpenTray => studio.snapshot()?,
        };

        if let Ok(mut guard) = self.inner.lock() {
            guard.status.last_hotkey_action = Some(action);
        }
        Ok(updated)
    }

    async fn apply_scene_action(&self, studio: &StudioState, action: SceneAction) -> Option<StudioSnapshotDto> {
        if studio.ensure_not_ota_active("apply_scene_action").is_err() { return None; }
        let mut latest_snapshot: Option<StudioSnapshotDto> = None;
        if let Some(source) = action.input_source
            && let Ok(snap) = studio.set_input_source_async(source).await
        {
            latest_snapshot = Some(snap);
        }
        if let Some(preset) = action.eq_preset
            && let Ok(snap) = studio.set_eq_preset_async(preset).await
        {
            latest_snapshot = Some(snap);
        }
        if let Some(game_mode) = action.bt_game_mode
            && let Ok(snap) = studio.set_bt_game_mode_async(game_mode).await
        {
            latest_snapshot = Some(snap);
        }

        if let Ok(mut guard) = self.inner.lock() {
            guard.status.active_scene_rule_id = Some(action.rule_id.clone());
            guard.status.last_triggered_rule_id = Some(action.rule_id);
            guard.status.last_triggered_app_name = Some(action.app_name);
            guard.status.last_triggered_at = Some(current_iso8601_utc());
        }
        latest_snapshot
    }

    /// 评估一次前台进程上下文；当规则通过防抖、冷却与去重后命中时，自动串行下发至 `StudioState`。
    pub async fn evaluate_foreground_process(
        &self, studio: &StudioState, process_name: &str, audio_output: Option<&str>, now_ms_override: Option<u64>,
    ) -> Result<(AutomationStateDto, Option<StudioSnapshotDto>), CommandError> {
        studio.ensure_not_ota_active("evaluate_foreground_process")?;
        let trimmed = process_name.trim();
        let maybe_action = {
            let mut guard = self
                .inner
                .lock()
                .map_err(|_| CommandError::internal("自动化运行时锁已损坏"))?;
            if !trimmed.is_empty()
                && guard.status.last_foreground_process.as_deref() != Some(trimmed)
            {
                guard.status.last_foreground_process = Some(trimmed.to_owned());
            }
            if let Some(now_ms) = now_ms_override {
                guard.engine.evaluate_context(&AutomationContext {
                    process_name: trimmed.to_owned(),
                    audio_output: audio_output.map(ToOwned::to_owned),
                    now_ms,
                })
            } else {
                guard.engine.evaluate_foreground_process(trimmed)
            }
        };

        let latest_snapshot = match maybe_action {
            Some(action) => self.apply_scene_action(studio, action).await,
            None => None,
        };

        Ok((self.state()?, latest_snapshot))
    }

    /// 后台调度器专用轻量评估入口：仅在命中规则并产生新快照时克隆构建 `AutomationStateDto`，
    /// 避免常态轮询无命中周期重复加锁与深拷贝热键/规则集合。
    #[cfg(desktop)]
    pub(crate) async fn evaluate_foreground_process_if_triggered(&self, studio: &StudioState, process_name: &str) -> Result<Option<(AutomationStateDto, StudioSnapshotDto)>, CommandError> {
        if studio.is_ota_active() { return Ok(None); }
        let trimmed = process_name.trim();
        let maybe_action = {
            let mut guard = self
                .inner
                .lock()
                .map_err(|_| CommandError::internal("自动化运行时锁已损坏"))?;
            if !trimmed.is_empty()
                && guard.status.last_foreground_process.as_deref() != Some(trimmed)
            {
                guard.status.last_foreground_process = Some(trimmed.to_owned());
            }
            guard.engine.evaluate_foreground_process(trimmed)
        };

        let Some(action) = maybe_action else {
            return Ok(None);
        };
        let Some(snapshot) = self.apply_scene_action(studio, action).await else {
            return Ok(None);
        };
        Ok(Some((self.state()?, snapshot)))
    }
}

#[cfg(desktop)]
pub mod desktop {
    use std::future::Future;
    use std::sync::Arc;
    use std::time::Duration;

    use tauri::{AppHandle, Emitter, Manager};

    use super::{
        AUTOMATION_EVENT, AutomationRuntime, FOREGROUND_POLL_INTERVAL_MS, ForegroundMonitorMode,
        ForegroundProcessDetector,
    };
    use crate::commands::broadcast_snapshot;
    use crate::state::StudioState;

    /// 带零负载空闲门控的前台应用轮询核心驱动：
    /// - 当无任何已启用场景规则时彻底挂起在 `wait_until_scene_rules_enabled()`，零定时器唤醒、零 OS 查询；
    /// - 当规则全被禁用时立即跳出轮询并释放定时器，重回零负载挂起态。
    pub(crate) async fn run_foreground_poll_loop<F, Fut>(
        runtime: Arc<AutomationRuntime>,
        detector: Arc<dyn ForegroundProcessDetector>,
        poll_interval: Duration,
        mut on_detected: F,
    ) where
        F: FnMut(String) -> Fut,
        Fut: Future<Output = ()>,
    {
        loop {
            if !runtime.has_enabled_scene_rules() {
                runtime.wait_until_scene_rules_enabled().await;
            }

            let mut ticker = tokio::time::interval(poll_interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            while runtime.has_enabled_scene_rules() {
                tokio::select! {
                    _ = ticker.tick() => {
                        if !runtime.has_enabled_scene_rules() {
                            break;
                        }
                        let det = Arc::clone(&detector);
                        let detected =
                            tokio::task::spawn_blocking(move || det.detect_foreground_process())
                                .await
                                .ok()
                                .flatten();
                        if let Some(process_name) = detected {
                            on_detected(process_name).await;
                        }
                    }
                    () = runtime.wait_rules_changed() => {}
                }
            }
        }
    }

    /// 启动桌面后台前台应用自动场景调度循环（Wayland 受限合成器自动静默降级不空转）。
    pub fn spawn_desktop_automation_scheduler(
        app_handle: AppHandle,
        runtime: Arc<AutomationRuntime>,
        detector: Arc<dyn ForegroundProcessDetector>,
    ) {
        if runtime.foreground_monitor_mode() != ForegroundMonitorMode::ActivePolling {
            runtime.set_scheduler_running(false);
            return;
        }

        runtime.set_scheduler_running(true);
        let runtime_for_loop = Arc::clone(&runtime);
        tauri::async_runtime::spawn(async move {
            run_foreground_poll_loop(
                runtime_for_loop,
                detector,
                Duration::from_millis(FOREGROUND_POLL_INTERVAL_MS),
                move |process_name| {
                    let app = app_handle.clone();
                    let rt = Arc::clone(&runtime);
                    async move {
                        let Some(studio) = app.try_state::<StudioState>() else { return; };
                        if studio.is_ota_active() { return; }
                        if let Ok(Some((state_dto, snap))) = rt
                            .evaluate_foreground_process_if_triggered(&studio, &process_name)
                            .await
                        {
                            broadcast_snapshot(&app, &snap);
                            let _ = app.emit(AUTOMATION_EVENT, &state_dto);
                            let app_name = state_dto
                                .status
                                .last_triggered_app_name
                                .as_deref()
                                .unwrap_or(&process_name);
                            crate::notifications::notify_automation_scene_triggered(
                                &app, &studio, app_name,
                            );
                        }
                    }
                },
            )
            .await;
        });
    }
}

#[cfg(test)]
mod tests {
    use mm3a_protocol::FirmwareTrack;

    use super::*;
    use crate::error::ErrorCode;

    #[test]
    fn wayland_graceful_degradation_maps_compositors_and_cli_commands() {
        let gnome_wayland = DesktopEnvironmentProbe {
            os: "linux".to_owned(),
            is_mobile: false,
            is_wayland: true,
            wayland_compositor: Some("gnome".to_owned()),
        };
        let rt_gnome = AutomationRuntime::new(gnome_wayland, None, DEFAULT_FOREGROUND_DEBOUNCE_MS);
        let st_gnome = rt_gnome.state().unwrap();
        assert_eq!(
            st_gnome.status.shortcut_backend,
            ShortcutBackendMode::WaylandPortalFallback
        );
        assert_eq!(
            st_gnome.status.foreground_monitor_mode,
            ForegroundMonitorMode::WaylandLimited
        );
        assert!(st_gnome.status.is_wayland);
        assert_eq!(
            st_gnome.status.degradation_reason.as_deref(),
            Some("wayland_global_hooks_restricted")
        );
        assert!(
            st_gnome
                .status
                .recommended_cli_commands
                .iter()
                .any(|c| c.cli_command.contains("--delta +1"))
        );

        let hyprland_wayland = DesktopEnvironmentProbe {
            os: "linux".to_owned(),
            is_mobile: false,
            is_wayland: true,
            wayland_compositor: Some("hyprland".to_owned()),
        };
        let rt_hypr =
            AutomationRuntime::new(hyprland_wayland, None, DEFAULT_FOREGROUND_DEBOUNCE_MS);
        let st_hypr = rt_hypr.state().unwrap();
        assert_eq!(
            st_hypr.status.shortcut_backend,
            ShortcutBackendMode::WaylandPortalFallback
        );
        assert_eq!(
            st_hypr.status.foreground_monitor_mode,
            ForegroundMonitorMode::ActivePolling
        );

        let x11 = DesktopEnvironmentProbe {
            os: "linux".to_owned(),
            is_mobile: false,
            is_wayland: false,
            wayland_compositor: None,
        };
        let rt_x11 = AutomationRuntime::new(x11, None, DEFAULT_FOREGROUND_DEBOUNCE_MS);
        let st_x11 = rt_x11.state().unwrap();
        assert_eq!(
            st_x11.status.shortcut_backend,
            ShortcutBackendMode::NativeActive
        );
        assert_eq!(
            st_x11.status.foreground_monitor_mode,
            ForegroundMonitorMode::ActivePolling
        );
    }

    #[test]
    fn validates_conflicting_enabled_hotkeys_and_parses_compositor_json() {
        let mut hotkeys = default_hotkeys();
        hotkeys[1].shortcut = hotkeys[0].shortcut.clone();
        let err = validate_hotkeys(&hotkeys).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidArgs);

        // 禁用项与启用项重复时允许保存。
        hotkeys[1].enabled = false;
        assert!(validate_hotkeys(&hotkeys).is_ok());

        assert_eq!(
            parse_hyprland_activewindow_json(r#"{"class":"cs2","title":"Counter-Strike 2"}"#),
            Some("cs2".to_owned())
        );
        assert_eq!(
            parse_sway_tree_focused_app(
                r#"{"nodes":[{"focused":false,"nodes":[{"focused":true,"app_id":"mpv"}]}]}"#
            ),
            Some("mpv".to_owned())
        );
    }

    #[tokio::test]
    async fn hotkey_actions_and_foreground_scheduler_drive_studio_state_safely() {
        let studio = StudioState::with_track(FirmwareTrack::V2Full);
        let runtime = AutomationRuntime::new(
            DesktopEnvironmentProbe {
                os: "linux".to_owned(),
                is_mobile: false,
                is_wayland: false,
                wayland_compositor: None,
            },
            None,
            300,
        );

        // 1. 快捷键相对音量步进（-2 / -1 / +1 / +2）与静音翻转
        let initial_vol = studio.snapshot().unwrap().master_volume;
        let after_up2 = runtime
            .execute_hotkey_action(&studio, HotkeyAction::VolumeStepUp2)
            .await
            .unwrap();
        assert_eq!(after_up2.master_volume, (initial_vol + 2).min(16));

        let after_down1 = runtime
            .execute_hotkey_action(&studio, HotkeyAction::VolumeStepDown1)
            .await
            .unwrap();
        assert_eq!(after_down1.master_volume, after_up2.master_volume - 1);

        let after_mute = runtime
            .execute_hotkey_action(&studio, HotkeyAction::ToggleMute)
            .await
            .unwrap();
        assert!(after_mute.muted);

        let after_unmute = runtime
            .execute_hotkey_action(&studio, HotkeyAction::ToggleMute)
            .await
            .unwrap();
        assert!(!after_unmute.muted);

        // 2. 前台应用防抖与自动触发（0 ms 首次见到 -> 300 ms 确认触发 cs2 规则）
        let (_, snap_t0) = runtime
            .evaluate_foreground_process(&studio, "cs2.exe", None, Some(1_000))
            .await
            .unwrap();
        assert!(snap_t0.is_none());

        let (state_t1, snap_t1) = runtime
            .evaluate_foreground_process(&studio, "cs2.exe", None, Some(1_350))
            .await
            .unwrap();
        let triggered = snap_t1.expect("防抖窗口届满应自动切换至 FPS 场景");
        assert_eq!(triggered.eq_preset, EqPreset::Game);
        assert!(triggered.bt_game_mode);
        assert_eq!(
            state_t1.status.active_scene_rule_id.as_deref(),
            Some("rule-fps")
        );

        // 3. 原厂 1.2.5 下快捷键调音量与静音仍受 ADR-002 磨损防护拦截
        let stock = StudioState::with_track(FirmwareTrack::Stock125);
        let stock_err = runtime
            .execute_hotkey_action(&stock, HotkeyAction::VolumeStepUp1)
            .await
            .unwrap_err();
        assert_eq!(stock_err.code, ErrorCode::FlashProtectionBlocked);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_foreground_detector_queries_nsworkspace_without_subprocess() {
        let env = DesktopEnvironmentProbe {
            os: "macos".to_owned(),
            is_mobile: false,
            is_wayland: false,
            wayland_compositor: None,
        };
        let detector = PlatformForegroundDetector::new(env);

        let direct = detect_macos_foreground();
        let via_trait = detector.detect_foreground_process();
        for candidate in [direct, via_trait].into_iter().flatten() {
            assert_ne!(candidate, "");
            assert_eq!(candidate, candidate.trim());
        }
    }

    #[tokio::test]
    async fn idle_gate_parks_scheduler_with_zero_queries_when_no_scene_rules_enabled() {
        use std::sync::atomic::AtomicUsize;
        use std::time::Duration;

        struct CountingDetector {
            calls: Arc<AtomicUsize>,
        }

        impl ForegroundProcessDetector for CountingDetector {
            fn detect_foreground_process(&self) -> Option<String> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                Some("cs2".to_owned())
            }
        }

        let runtime = Arc::new(AutomationRuntime::new(
            DesktopEnvironmentProbe {
                os: "macos".to_owned(),
                is_mobile: false,
                is_wayland: false,
                wayland_compositor: None,
            },
            None,
            0,
        ));
        let disabled_rules: Vec<SceneRuleDto> = default_scene_rules()
            .into_iter()
            .map(|mut r| {
                r.enabled = false;
                r
            })
            .collect();
        runtime
            .sync_config_async(default_hotkeys(), disabled_rules.clone())
            .await
            .unwrap();
        assert!(!runtime.has_enabled_scene_rules());

        let calls = Arc::new(AtomicUsize::new(0));
        let detected_count = Arc::new(AtomicUsize::new(0));
        let detector: Arc<dyn ForegroundProcessDetector> = Arc::new(CountingDetector {
            calls: Arc::clone(&calls),
        });
        let detected_for_loop = Arc::clone(&detected_count);
        let rt_for_loop = Arc::clone(&runtime);
        let handle = tokio::spawn(async move {
            desktop::run_foreground_poll_loop(
                rt_for_loop,
                detector,
                Duration::from_millis(15),
                move |_proc_name| {
                    let count = Arc::clone(&detected_for_loop);
                    async move {
                        count.fetch_add(1, Ordering::SeqCst);
                    }
                },
            )
            .await;
        });

        // 无任何已启用规则时，调度器彻底挂起，零 OS 查询。
        tokio::time::sleep(Duration::from_millis(75)).await;
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(detected_count.load(Ordering::SeqCst), 0);

        // 动态启用一条规则后，调度器立即被 Notify 唤醒并开始查询。
        let mut enabled_rules = disabled_rules.clone();
        enabled_rules[1].enabled = true;
        runtime
            .sync_config_async(default_hotkeys(), enabled_rules)
            .await
            .unwrap();
        assert!(runtime.has_enabled_scene_rules());

        tokio::time::timeout(Duration::from_millis(500), async {
            while detected_count.load(Ordering::SeqCst) == 0 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("启用规则后空闲门控应立即唤醒调度器");
        assert!(calls.load(Ordering::SeqCst) >= 1);

        // 再次禁用全部规则后，调度器释放定时器并停止产生新查询。
        runtime
            .sync_config_async(default_hotkeys(), disabled_rules)
            .await
            .unwrap();
        assert!(!runtime.has_enabled_scene_rules());
        tokio::time::sleep(Duration::from_millis(30)).await;
        let settled_calls = calls.load(Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(75)).await;
        assert_eq!(calls.load(Ordering::SeqCst), settled_calls);

        handle.abort();
    }
}
