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
        let id = self.id.as_str();
        if id != id.trim()
            || id.is_empty()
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
#[path = "prefs_tests.rs"]
mod tests;
