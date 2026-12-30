//! 跨端持久化应用偏好模型与可插拔存储抽象（供 Tauri / CLI / 守护进程共享）。

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 应用视觉主题标识（对齐 `docs/VISUAL_DESIGN_AND_EASTER_EGGS.md`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum StudioTheme {
    #[default]
    StarlightMonitor,
    SakuraSky,
    VdsfOverdrive,
}

/// 应用界面显示语言标识（与 `mm3a_community::CommunityRegion` 保持解耦）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum StudioLocale {
    #[default]
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en-US")]
    EnUs,
    // 预留：未来开放日文时追加 #[serde(rename = "ja-JP")] JaJp
}

/// 自定义主题基底明暗方案（决定滚动条、原生控件 `color-scheme` 与未覆盖 Token 基底）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum ThemeBaseScheme {
    #[default]
    Dark,
    Light,
}

/// 严格校验 `#RRGGBB` 十六进制颜色字符串，防止任意 CSS 字符串注入。
pub fn is_valid_hex_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

/// 用户自定义主题语义颜色令牌（严格白名单，全部字段须为 `#RRGGBB`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CustomThemeTokens {
    pub bg: String,
    pub surface: String,
    pub panel: String,
    pub elevated: String,
    pub border: String,
    pub ink: String,
    pub muted: String,
    pub accent_cyan: String,
    pub accent_rose: String,
    pub accent_amber: String,
}

impl CustomThemeTokens {
    /// 校验全部 10 项语义色值是否严格符合 `#RRGGBB` 格式。
    pub fn validate(&self) -> Result<(), String> {
        let fields = [
            ("bg", self.bg.as_str()),
            ("surface", self.surface.as_str()),
            ("panel", self.panel.as_str()),
            ("elevated", self.elevated.as_str()),
            ("border", self.border.as_str()),
            ("ink", self.ink.as_str()),
            ("muted", self.muted.as_str()),
            ("accentCyan", self.accent_cyan.as_str()),
            ("accentRose", self.accent_rose.as_str()),
            ("accentAmber", self.accent_amber.as_str()),
        ];
        for (name, val) in fields {
            if !is_valid_hex_color(val) {
                return Err(format!(
                    "自定义主题颜色字段 `{name}` 非法：期望 #RRGGBB，实际 `{val}`"
                ));
            }
        }
        Ok(())
    }
}

/// 用户可扩展自定义主题定义（跨双窗口同步并持久化）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CustomThemeDefinition {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub base_scheme: ThemeBaseScheme,
    pub tokens: CustomThemeTokens,
}

const RESERVED_BUILTIN_THEME_IDS: &[&str] = &["starlight-monitor", "sakura-sky", "vdsf-overdrive"];

impl CustomThemeDefinition {
    /// 校验自定义主题 ID、名称长度（1..=32 字符）及全部颜色令牌合法性。
    pub fn validate(&self) -> Result<(), String> {
        let id = self.id.trim();
        if id.is_empty()
            || id.len() > 64
            || RESERVED_BUILTIN_THEME_IDS.contains(&id)
            || !id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        {
            return Err(format!("自定义主题 ID `{}` 非法或与内置主题冲突", self.id));
        }
        let trimmed_name = self.name.trim();
        let name_len = trimmed_name.chars().count();
        if name_len == 0 || name_len > 32 {
            return Err(format!(
                "自定义主题名称长度须在 1..=32 个字符内，实际为 {name_len}"
            ));
        }
        self.tokens.validate()
    }
}

const fn default_true() -> bool {
    true
}

/// 系统通知分类开关配置（全默认开启，旧版偏好缺省字段向后兼容）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NotificationCategoryPreferences {
    #[serde(default = "default_true")]
    pub device_events: bool,
    #[serde(default = "default_true")]
    pub ota_events: bool,
    #[serde(default = "default_true")]
    pub automation_and_power: bool,
    #[serde(default = "default_true")]
    pub care_greetings: bool,
    #[serde(default = "default_true")]
    pub tray_hints: bool,
}

impl Default for NotificationCategoryPreferences {
    fn default() -> Self {
        Self {
            device_events: true,
            ota_events: true,
            automation_and_power: true,
            care_greetings: true,
            tray_hints: true,
        }
    }
}

/// 跨端持久化系统通知总控、分类开关与一次性/自然日去重记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct NotificationPreferences {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub categories: NotificationCategoryPreferences,
    #[serde(default)]
    pub tray_minimize_hint_shown: bool,
    #[serde(default)]
    pub last_greeting_notice_key: Option<String>,
}

impl Default for NotificationPreferences {
    fn default() -> Self {
        Self {
            enabled: true,
            categories: NotificationCategoryPreferences::default(),
            tray_minimize_hint_shown: false,
            last_greeting_notice_key: None,
        }
    }
}

/// 跨端持久化用户偏好设置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StudioPreferences {
    pub theme: StudioTheme,
    #[serde(default)]
    pub locale: StudioLocale,
    #[serde(default)]
    pub active_theme_id: Option<String>,
    #[serde(default)]
    pub custom_themes: Vec<CustomThemeDefinition>,
    pub pure_monitor_mode: bool,
    pub minimize_to_tray: bool,
    pub launch_at_login: bool,
    pub auto_reconnect_on_wake: bool,
    #[serde(default = "default_true")]
    pub popover_pinned: bool,
    #[serde(default)]
    pub popover_auto_hide_on_blur: bool,
    #[serde(default)]
    pub notifications: NotificationPreferences,
}

impl Default for StudioPreferences {
    fn default() -> Self {
        Self {
            theme: StudioTheme::StarlightMonitor,
            locale: StudioLocale::default(),
            active_theme_id: None,
            custom_themes: Vec::new(),
            pure_monitor_mode: false,
            minimize_to_tray: true,
            launch_at_login: false,
            auto_reconnect_on_wake: true,
            popover_pinned: true,
            popover_auto_hide_on_blur: false,
            notifications: NotificationPreferences::default(),
        }
    }
}

/// 持久化偏好读写错误。
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PreferenceError {
    #[error("读取或保存应用偏好失败：{message}")]
    Io { message: String },
}

/// 对象安全的持久化偏好存储抽象。
pub trait PreferenceStore: Send + Sync {
    fn load(&self) -> Result<StudioPreferences, PreferenceError>;
    fn save(&self, prefs: &StudioPreferences) -> Result<(), PreferenceError>;
}

/// 面向测试与无盘环境的内存偏好存储实现。
#[derive(Debug, Default)]
pub struct InMemoryPreferenceStore {
    inner: Mutex<StudioPreferences>,
}

impl InMemoryPreferenceStore {
    pub fn new(initial: StudioPreferences) -> Self {
        Self {
            inner: Mutex::new(initial),
        }
    }
}

impl PreferenceStore for InMemoryPreferenceStore {
    fn load(&self) -> Result<StudioPreferences, PreferenceError> {
        Ok(self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone())
    }

    fn save(&self, prefs: &StudioPreferences) -> Result<(), PreferenceError> {
        *self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = prefs.clone();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_locale_serializes_to_bcp47_and_defaults_backward_compatibly() {
        assert_eq!(
            serde_json::to_string(&StudioLocale::ZhCn).unwrap(),
            "\"zh-CN\""
        );
        assert_eq!(
            serde_json::to_string(&StudioLocale::EnUs).unwrap(),
            "\"en-US\""
        );
        assert_eq!(
            serde_json::from_str::<StudioLocale>("\"zh-CN\"").unwrap(),
            StudioLocale::ZhCn
        );
        assert_eq!(
            serde_json::from_str::<StudioLocale>("\"en-US\"").unwrap(),
            StudioLocale::EnUs
        );

        // 旧版偏好 JSON 缺少 locale 字段时，必须向后兼容默认回落至 StudioLocale::ZhCn。
        let legacy_json = r#"{
            "theme": "sakura-sky",
            "pure_monitor_mode": true,
            "minimize_to_tray": false,
            "launch_at_login": true,
            "auto_reconnect_on_wake": true
        }"#;
        let parsed: StudioPreferences = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.locale, StudioLocale::ZhCn);
        assert_eq!(parsed.theme, StudioTheme::SakuraSky);
        assert!(parsed.pure_monitor_mode);
        assert_eq!(parsed.active_theme_id, None);
        assert_eq!(parsed.custom_themes, Vec::new());
        assert!(parsed.popover_pinned);
        assert!(!parsed.popover_auto_hide_on_blur);
        assert_eq!(parsed.notifications, NotificationPreferences::default());
        assert!(parsed.notifications.enabled);
        assert!(parsed.notifications.categories.device_events);
        assert!(parsed.notifications.categories.ota_events);
        assert!(parsed.notifications.categories.automation_and_power);
        assert!(parsed.notifications.categories.care_greetings);
        assert!(parsed.notifications.categories.tray_hints);
        assert!(!parsed.notifications.tray_minimize_hint_shown);
        assert_eq!(parsed.notifications.last_greeting_notice_key, None);

        let en_prefs = StudioPreferences {
            locale: StudioLocale::EnUs,
            ..StudioPreferences::default()
        };
        let encoded = serde_json::to_string(&en_prefs).unwrap();
        assert!(encoded.contains("\"locale\":\"en-US\""));
        let decoded: StudioPreferences = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, en_prefs);
    }

    fn sample_tokens() -> CustomThemeTokens {
        CustomThemeTokens {
            bg: "#0b0e17".to_owned(),
            surface: "#121726".to_owned(),
            panel: "#181f33".to_owned(),
            elevated: "#222b45".to_owned(),
            border: "#2c3756".to_owned(),
            ink: "#eef2ff".to_owned(),
            muted: "#98a6c7".to_owned(),
            accent_cyan: "#38bdf8".to_owned(),
            accent_rose: "#f472b6".to_owned(),
            accent_amber: "#f59e0b".to_owned(),
        }
    }

    #[test]
    fn hex_color_and_custom_theme_validation_rejects_css_injection() {
        assert!(is_valid_hex_color("#00ffAA"));
        assert!(is_valid_hex_color("#123456"));
        assert!(!is_valid_hex_color("123456"));
        assert!(!is_valid_hex_color("#fff"));
        assert!(!is_valid_hex_color("#123456; background: red"));
        assert!(!is_valid_hex_color("#GGGGGG"));

        let valid = CustomThemeDefinition {
            id: "custom-midnight-blue".to_owned(),
            name: "午夜蓝".to_owned(),
            base_scheme: ThemeBaseScheme::Dark,
            tokens: sample_tokens(),
        };
        assert!(valid.validate().is_ok());

        let mut reserved = valid.clone();
        reserved.id = "starlight-monitor".to_owned();
        assert!(reserved.validate().is_err());

        let mut bad_name = valid.clone();
        bad_name.name = "   ".to_owned();
        assert!(bad_name.validate().is_err());

        let mut too_long_name = valid.clone();
        too_long_name.name = "a".repeat(33);
        assert!(too_long_name.validate().is_err());

        let mut bad_token = valid;
        bad_token.tokens.accent_cyan = "url(javascript:alert(1))".to_owned();
        assert!(bad_token.validate().is_err());
    }

    #[test]
    fn custom_themes_and_popover_prefs_roundtrip_serde() {
        let prefs = StudioPreferences {
            active_theme_id: Some("custom-nord".to_owned()),
            custom_themes: vec![CustomThemeDefinition {
                id: "custom-nord".to_owned(),
                name: "Nord Studio".to_owned(),
                base_scheme: ThemeBaseScheme::Dark,
                tokens: sample_tokens(),
            }],
            popover_pinned: false,
            popover_auto_hide_on_blur: true,
            ..StudioPreferences::default()
        };
        let encoded = serde_json::to_string(&prefs).unwrap();
        assert!(encoded.contains("\"accentCyan\":\"#38bdf8\""));
        assert!(encoded.contains("\"baseScheme\":\"dark\""));
        let decoded: StudioPreferences = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, prefs);
    }

    #[test]
    fn notification_preferences_partial_json_and_roundtrip_backward_compatible() {
        let partial_json = r#"{"enabled":false,"categories":{"careGreetings":false}}"#;
        let parsed: NotificationPreferences = serde_json::from_str(partial_json).unwrap();
        assert!(!parsed.enabled);
        assert!(parsed.categories.device_events);
        assert!(parsed.categories.ota_events);
        assert!(parsed.categories.automation_and_power);
        assert!(!parsed.categories.care_greetings);
        assert!(parsed.categories.tray_hints);
        assert!(!parsed.tray_minimize_hint_shown);
        assert_eq!(parsed.last_greeting_notice_key, None);

        let full = NotificationPreferences {
            enabled: true,
            categories: NotificationCategoryPreferences {
                device_events: true,
                ota_events: true,
                automation_and_power: false,
                care_greetings: true,
                tray_hints: false,
            },
            tray_minimize_hint_shown: true,
            last_greeting_notice_key: Some("2026-12-30:late-night".to_owned()),
        };
        let encoded = serde_json::to_string(&full).unwrap();
        assert!(encoded.contains("\"trayMinimizeHintShown\":true"));
        assert!(encoded.contains("\"lastGreetingNoticeKey\":\"2026-12-30:late-night\""));
        let decoded: NotificationPreferences = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, full);
    }
}
