//! 跨端持久化应用偏好模型与可插拔存储抽象（供 Tauri / CLI / 守护进程共享）。

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 应用视觉主题家族标识（对齐 `docs/VISUAL_DESIGN_AND_EASTER_EGGS.md`，每个家族均含浅色/深色双变体）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum StudioTheme {
    StarlightMonitor,
    #[default]
    SakuraSky,
    VdsfOverdrive,
}

/// 应用外观极性模式（与主题风格家族完全正交：浅色 / 深色 / 跟随系统，默认 `system`）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum AppearanceMode {
    Light,
    Dark,
    #[default]
    System,
}

impl AppearanceMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    pub const fn is_system(self) -> bool {
        matches!(self, Self::System)
    }

    pub fn resolve_scheme(self, system_scheme: &str) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => {
                if system_scheme == "dark" {
                    "dark"
                } else {
                    "light"
                }
            }
        }
    }
}

/// 全屏氛围视觉特效模式（严格默认关闭，关闭时不启动动画循环）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum AmbientVisualEffect {
    #[default]
    Off,
    Snowfall,
    SakuraPetals,
    StarlightAurora,
    SoundwaveFireflies,
    FestiveSeasonal,
}

/// 全屏氛围视觉特效粒子密度与透明度档位。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum AmbientEffectIntensity {
    Subtle,
    #[default]
    Balanced,
    Vivid,
}

/// 窗口液态玻璃材质模式（供冷启首帧原生窗口同步读取）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum GlassSurfaceMode {
    Off,
    Frosted,
    #[default]
    Liquid,
}

impl GlassSurfaceMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Frosted => "frosted",
            Self::Liquid => "liquid",
        }
    }
}

/// 窗口液态玻璃材质透光强度档位（供冷启首帧原生窗口同步读取）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum GlassIntensity {
    Subtle,
    #[default]
    Balanced,
    Vivid,
}

impl GlassIntensity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Subtle => "subtle",
            Self::Balanced => "balanced",
            Self::Vivid => "vivid",
        }
    }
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

/// 用户自定义主题双极性色卡变体（同时提供浅色版与深色版，正交响应系统/手动外观切换）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CustomThemeVariants {
    pub light: CustomThemeTokens,
    pub dark: CustomThemeTokens,
}

impl CustomThemeVariants {
    pub fn validate(&self) -> Result<(), String> {
        self.light
            .validate()
            .map_err(|err| format!("浅色变体校验失败：{err}"))?;
        self.dark
            .validate()
            .map_err(|err| format!("深色变体校验失败：{err}"))
    }

    pub fn for_scheme(&self, scheme: ThemeBaseScheme) -> &CustomThemeTokens {
        match scheme {
            ThemeBaseScheme::Light => &self.light,
            ThemeBaseScheme::Dark => &self.dark,
        }
    }
}

fn default_fallback_tokens(scheme: ThemeBaseScheme) -> CustomThemeTokens {
    match scheme {
        ThemeBaseScheme::Light => CustomThemeTokens {
            bg: "#f2f2f7".to_owned(),
            surface: "#f5f6fa".to_owned(),
            panel: "#ffffff".to_owned(),
            elevated: "#e5e7ef".to_owned(),
            border: "#d5d9e4".to_owned(),
            ink: "#111318".to_owned(),
            muted: "#4a5162".to_owned(),
            accent_cyan: "#0062d1".to_owned(),
            accent_rose: "#d9305e".to_owned(),
            accent_amber: "#c83e14".to_owned(),
        },
        ThemeBaseScheme::Dark => CustomThemeTokens {
            bg: "#0e0c14".to_owned(),
            surface: "#231f30".to_owned(),
            panel: "#191622".to_owned(),
            elevated: "#2e293f".to_owned(),
            border: "#3d3652".to_owned(),
            ink: "#f7f3fa".to_owned(),
            muted: "#c4bad4".to_owned(),
            accent_cyan: "#67d5f7".to_owned(),
            accent_rose: "#f4729b".to_owned(),
            accent_amber: "#f59e4b".to_owned(),
        },
    }
}

/// 基于单极性色卡派生互补极性色卡（保留用户主强调色家族，确保基础画布与文字具备安全对比度）。
pub fn derive_complementary_custom_tokens(
    source: &CustomThemeTokens,
    target_scheme: ThemeBaseScheme,
) -> CustomThemeTokens {
    let mut base = default_fallback_tokens(target_scheme);
    if is_valid_hex_color(&source.accent_cyan) {
        base.accent_cyan = source.accent_cyan.to_ascii_lowercase();
    }
    if is_valid_hex_color(&source.accent_rose) {
        base.accent_rose = source.accent_rose.to_ascii_lowercase();
    }
    if is_valid_hex_color(&source.accent_amber) {
        base.accent_amber = source.accent_amber.to_ascii_lowercase();
    }
    base
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CustomThemeDefinitionWire {
    Dual {
        id: String,
        name: String,
        variants: Box<CustomThemeVariants>,
    },
    SingleDiskMigration {
        id: String,
        name: String,
        #[serde(default, rename = "baseScheme")]
        base_scheme: ThemeBaseScheme,
        tokens: Box<CustomThemeTokens>,
    },
}

/// 用户可扩展自定义主题定义（双极性 `variants.{light, dark}`，跨双窗口同步并持久化）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CustomThemeDefinition {
    pub id: String,
    pub name: String,
    pub variants: CustomThemeVariants,
}

impl<'de> Deserialize<'de> for CustomThemeDefinition {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        match CustomThemeDefinitionWire::deserialize(deserializer)? {
            CustomThemeDefinitionWire::Dual { id, name, variants } => Ok(Self {
                id,
                name,
                variants: *variants,
            }),
            CustomThemeDefinitionWire::SingleDiskMigration {
                id,
                name,
                base_scheme,
                tokens,
            } => {
                let tokens = *tokens;
                let variants = match base_scheme {
                    ThemeBaseScheme::Light => CustomThemeVariants {
                        dark: derive_complementary_custom_tokens(&tokens, ThemeBaseScheme::Dark),
                        light: tokens,
                    },
                    ThemeBaseScheme::Dark => CustomThemeVariants {
                        light: derive_complementary_custom_tokens(&tokens, ThemeBaseScheme::Light),
                        dark: tokens,
                    },
                };
                Ok(Self { id, name, variants })
            }
        }
    }
}

const RESERVED_BUILTIN_THEME_IDS: &[&str] = &["starlight-monitor", "sakura-sky", "vdsf-overdrive"];

impl CustomThemeDefinition {
    /// 校验自定义主题 ID、名称长度（1..=32 字符）及浅色/深色两套颜色令牌合法性。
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
        self.variants.validate()
    }
}

const fn default_true() -> bool {
    true
}

/// 依据当前应用版本决定是否默认接收 Pre-release（`0.x` 预发布阶段默认 `true`，`>= 1.0.0` 正式版默认 `false`）。
pub fn default_include_prereleases_for_version(version: &str) -> bool {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    let Some(major_str) = trimmed.split('.').next() else {
        return true;
    };
    let Ok(major) = major_str.parse::<u64>() else {
        return true;
    };
    major == 0 || trimmed.contains('-')
}

fn default_include_prereleases() -> bool {
    default_include_prereleases_for_version(env!("CARGO_PKG_VERSION"))
}

/// 应用自升级偏好配置（跨端持久化，旧版偏好缺省字段向后兼容）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AppUpdatePreferences {
    #[serde(default = "default_true")]
    pub auto_check_on_startup: bool,
    #[serde(default = "default_include_prereleases")]
    pub include_prereleases: bool,
    #[serde(default)]
    pub skipped_version: Option<String>,
}

impl Default for AppUpdatePreferences {
    fn default() -> Self {
        Self {
            auto_check_on_startup: true,
            include_prereleases: default_include_prereleases(),
            skipped_version: None,
        }
    }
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
    pub appearance_mode: AppearanceMode,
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
    #[serde(default)]
    pub ambient_effect: AmbientVisualEffect,
    #[serde(default)]
    pub ambient_effect_intensity: AmbientEffectIntensity,
    #[serde(default = "default_true")]
    pub festive_easter_eggs_enabled: bool,
    #[serde(default)]
    pub glass_mode: GlassSurfaceMode,
    #[serde(default)]
    pub glass_intensity: GlassIntensity,
    #[serde(default)]
    pub app_update: AppUpdatePreferences,
}

impl Default for StudioPreferences {
    fn default() -> Self {
        Self {
            theme: StudioTheme::default(),
            appearance_mode: AppearanceMode::default(),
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
            ambient_effect: AmbientVisualEffect::Off,
            ambient_effect_intensity: AmbientEffectIntensity::Balanced,
            festive_easter_eggs_enabled: true,
            glass_mode: GlassSurfaceMode::Liquid,
            glass_intensity: GlassIntensity::Balanced,
            app_update: AppUpdatePreferences::default(),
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
    fn default_theme_is_sakura_sky_with_appearance_mode_system() {
        assert_eq!(StudioTheme::default(), StudioTheme::SakuraSky);
        assert_eq!(AppearanceMode::default(), AppearanceMode::System);
        let prefs = StudioPreferences::default();
        assert_eq!(prefs.theme, StudioTheme::SakuraSky);
        assert_eq!(prefs.appearance_mode, AppearanceMode::System);
        assert_eq!(prefs.active_theme_id, None);
    }

    #[test]
    fn appearance_mode_serializes_kebab_case_and_resolves_schemes() {
        assert_eq!(
            serde_json::to_string(&AppearanceMode::Light).unwrap(),
            "\"light\""
        );
        assert_eq!(
            serde_json::to_string(&AppearanceMode::Dark).unwrap(),
            "\"dark\""
        );
        assert_eq!(
            serde_json::to_string(&AppearanceMode::System).unwrap(),
            "\"system\""
        );
        assert_eq!(AppearanceMode::Light.resolve_scheme("dark"), "light");
        assert_eq!(AppearanceMode::Dark.resolve_scheme("light"), "dark");
        assert_eq!(AppearanceMode::System.resolve_scheme("dark"), "dark");
        assert_eq!(AppearanceMode::System.resolve_scheme("light"), "light");
        assert_eq!(AppearanceMode::System.resolve_scheme(""), "light");
    }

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

        // 旧版偏好 JSON 缺少 locale / appearance_mode 字段时，必须向后兼容默认回落至 StudioLocale::ZhCn 与 AppearanceMode::System。
        let legacy_json = r#"{
            "theme": "sakura-sky",
            "follow_system": false,
            "pure_monitor_mode": true,
            "minimize_to_tray": false,
            "launch_at_login": true,
            "auto_reconnect_on_wake": true
        }"#;
        let parsed: StudioPreferences = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.locale, StudioLocale::ZhCn);
        assert_eq!(parsed.appearance_mode, AppearanceMode::System);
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
        assert_eq!(parsed.ambient_effect, AmbientVisualEffect::Off);
        assert_eq!(
            parsed.ambient_effect_intensity,
            AmbientEffectIntensity::Balanced
        );
        assert!(parsed.festive_easter_eggs_enabled);
        assert_eq!(parsed.glass_mode, GlassSurfaceMode::Liquid);
        assert_eq!(parsed.glass_intensity, GlassIntensity::Balanced);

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

    fn sample_light_tokens() -> CustomThemeTokens {
        CustomThemeTokens {
            bg: "#f1f4f9".to_owned(),
            surface: "#eef2f7".to_owned(),
            panel: "#ffffff".to_owned(),
            elevated: "#e2e8f2".to_owned(),
            border: "#cfd8e6".to_owned(),
            ink: "#0f172a".to_owned(),
            muted: "#475569".to_owned(),
            accent_cyan: "#155eef".to_owned(),
            accent_rose: "#0284c7".to_owned(),
            accent_amber: "#d97706".to_owned(),
        }
    }

    fn sample_variants() -> CustomThemeVariants {
        CustomThemeVariants {
            light: sample_light_tokens(),
            dark: sample_tokens(),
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
            variants: sample_variants(),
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

        let mut bad_token = valid.clone();
        bad_token.variants.dark.accent_cyan = "url(javascript:alert(1))".to_owned();
        assert!(bad_token.validate().is_err());

        let mut bad_light_token = valid;
        bad_light_token.variants.light.bg = "javascript:alert(1)".to_owned();
        assert!(bad_light_token.validate().is_err());
    }

    #[test]
    fn custom_themes_and_popover_prefs_roundtrip_serde_and_migrate_single_variant() {
        let prefs = StudioPreferences {
            appearance_mode: AppearanceMode::Dark,
            active_theme_id: Some("custom-nord".to_owned()),
            custom_themes: vec![CustomThemeDefinition {
                id: "custom-nord".to_owned(),
                name: "Nord Studio".to_owned(),
                variants: sample_variants(),
            }],
            popover_pinned: false,
            popover_auto_hide_on_blur: true,
            ..StudioPreferences::default()
        };
        let encoded = serde_json::to_string(&prefs).unwrap();
        assert!(encoded.contains("\"appearance_mode\":\"dark\""));
        assert!(encoded.contains("\"accentCyan\":\"#38bdf8\""));
        assert!(encoded.contains("\"variants\":{\"light\":"));
        let decoded: StudioPreferences = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, prefs);

        // 旧版单极性自定义主题磁盘数据可平滑迁移为双极性 variants.{light, dark}
        let legacy_single = r##"{
            "id": "custom-old",
            "name": "旧版暗色",
            "baseScheme": "dark",
            "tokens": {
                "bg": "#0b0e17",
                "surface": "#121726",
                "panel": "#181f33",
                "elevated": "#222b45",
                "border": "#2c3756",
                "ink": "#eef2ff",
                "muted": "#98a6c7",
                "accentCyan": "#38bdf8",
                "accentRose": "#f472b6",
                "accentAmber": "#f59e0b"
            }
        }"##;
        let migrated: CustomThemeDefinition = serde_json::from_str(legacy_single).unwrap();
        assert!(migrated.validate().is_ok());
        assert_eq!(migrated.variants.dark.bg, "#0b0e17");
        assert_eq!(migrated.variants.light.accent_cyan, "#38bdf8");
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

    #[test]
    fn ambient_visual_effect_and_intensity_roundtrip_kebab_case() {
        let cases = [
            (AmbientVisualEffect::Off, "\"off\""),
            (AmbientVisualEffect::Snowfall, "\"snowfall\""),
            (AmbientVisualEffect::SakuraPetals, "\"sakura-petals\""),
            (AmbientVisualEffect::StarlightAurora, "\"starlight-aurora\""),
            (
                AmbientVisualEffect::SoundwaveFireflies,
                "\"soundwave-fireflies\"",
            ),
            (AmbientVisualEffect::FestiveSeasonal, "\"festive-seasonal\""),
        ];
        for (variant, expected) in cases {
            assert_eq!(serde_json::to_string(&variant).unwrap(), expected);
            assert_eq!(
                serde_json::from_str::<AmbientVisualEffect>(expected).unwrap(),
                variant
            );
        }

        let intensity_cases = [
            (AmbientEffectIntensity::Subtle, "\"subtle\""),
            (AmbientEffectIntensity::Balanced, "\"balanced\""),
            (AmbientEffectIntensity::Vivid, "\"vivid\""),
        ];
        for (variant, expected) in intensity_cases {
            assert_eq!(serde_json::to_string(&variant).unwrap(), expected);
            assert_eq!(
                serde_json::from_str::<AmbientEffectIntensity>(expected).unwrap(),
                variant
            );
        }

        let prefs = StudioPreferences {
            ambient_effect: AmbientVisualEffect::SakuraPetals,
            ambient_effect_intensity: AmbientEffectIntensity::Vivid,
            festive_easter_eggs_enabled: false,
            glass_mode: GlassSurfaceMode::Frosted,
            glass_intensity: GlassIntensity::Subtle,
            ..StudioPreferences::default()
        };
        let encoded = serde_json::to_string(&prefs).unwrap();
        assert!(encoded.contains("\"glass_mode\":\"frosted\""));
        assert!(encoded.contains("\"glass_intensity\":\"subtle\""));
        let decoded: StudioPreferences = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, prefs);
    }

    #[test]
    fn app_update_preferences_defaults_serialization_and_backward_compat() {
        assert!(default_include_prereleases_for_version("0.1.0"));
        assert!(default_include_prereleases_for_version("v0.9.3"));
        assert!(default_include_prereleases_for_version("1.0.0-rc.1"));
        assert!(!default_include_prereleases_for_version("1.0.0"));
        assert!(!default_include_prereleases_for_version("v2.3.4"));

        let defaults = AppUpdatePreferences::default();
        assert!(defaults.auto_check_on_startup);
        assert_eq!(
            defaults.include_prereleases,
            default_include_prereleases_for_version(env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(defaults.skipped_version, None);

        let partial: AppUpdatePreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(partial, defaults);

        let custom = AppUpdatePreferences {
            auto_check_on_startup: false,
            include_prereleases: false,
            skipped_version: Some("0.2.0".to_owned()),
        };
        let encoded = serde_json::to_string(&custom).unwrap();
        assert!(encoded.contains("\"autoCheckOnStartup\":false"));
        assert!(encoded.contains("\"includePrereleases\":false"));
        assert!(encoded.contains("\"skippedVersion\":\"0.2.0\""));
        let decoded: AppUpdatePreferences = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, custom);

        // 旧版 StudioPreferences 缺少 app_update 时自动补全默认值
        let legacy_json = r#"{
            "theme": "sakura-sky",
            "pure_monitor_mode": false,
            "minimize_to_tray": true,
            "launch_at_login": false,
            "auto_reconnect_on_wake": true
        }"#;
        let parsed: StudioPreferences = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.app_update, AppUpdatePreferences::default());
    }
}
