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

/// 跨端持久化用户偏好设置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct StudioPreferences {
    pub theme: StudioTheme,
    #[serde(default)]
    pub locale: StudioLocale,
    pub pure_monitor_mode: bool,
    pub minimize_to_tray: bool,
    pub launch_at_login: bool,
    pub auto_reconnect_on_wake: bool,
}

impl Default for StudioPreferences {
    fn default() -> Self {
        Self {
            theme: StudioTheme::StarlightMonitor,
            locale: StudioLocale::default(),
            pure_monitor_mode: false,
            minimize_to_tray: true,
            launch_at_login: false,
            auto_reconnect_on_wake: true,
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

        let en_prefs = StudioPreferences {
            locale: StudioLocale::EnUs,
            ..StudioPreferences::default()
        };
        let encoded = serde_json::to_string(&en_prefs).unwrap();
        assert!(encoded.contains("\"locale\":\"en-US\""));
        let decoded: StudioPreferences = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, en_prefs);
    }
}
