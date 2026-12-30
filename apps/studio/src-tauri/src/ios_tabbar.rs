//! iOS 26/27 原生 `UITabBarController` 液态玻璃底栏薄桥接层（零 `unsafe`）。
//!
//! - 在 `target_os = "ios"` 下将前端命令与原生事件转发至本地 vendor 插件 `mm3a-ios-tabbar`；
//! - 在桌面端、Android 与其他非 iOS 目标下确定性返回 `available: false` 并静默放行无副作用控制调用，
//!   保障跨平台单源契约与零行为回归。

// Tauri 2 的 #[tauri::command] 要求 AppHandle 按值传入以实现 CommandArg。
#![allow(clippy::needless_pass_by_value)]

use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::AppHandle;
#[cfg(target_os = "ios")]
use tauri::{Emitter, Manager};

use crate::error::CommandError;

#[cfg(any(target_os = "ios", test))]
pub const IOS_NATIVE_TAB_SELECTED_EVENT: &str = "studio://ios-native-tab-selected";
#[cfg(any(target_os = "ios", test))]
pub const IOS_NATIVE_TAB_LOCKED_ATTEMPT_EVENT: &str = "studio://ios-native-tab-locked-attempt";

const VALID_MOBILE_TAB_IDS: [&str; 4] = ["console", "eq_community", "device_hub", "settings"];
const VALID_INTERFACE_STYLES: [&str; 3] = ["unspecified", "light", "dark"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeIosTabBarCapabilitiesDto {
    pub available: bool,
    pub active: bool,
    pub os_major_version: u32,
    pub height_pt: f64,
    pub backend: String,
}

impl NativeIosTabBarCapabilitiesDto {
    pub fn unavailable() -> Self {
        Self {
            available: false,
            active: false,
            os_major_version: 0,
            height_pt: 0.0,
            backend: "none".to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeIosTabItemDto {
    pub id: String,
    pub title: String,
    pub sf_symbol: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeIosTabBarConfigureRequest {
    pub items: Vec<NativeIosTabItemDto>,
    pub active_tab: String,
    pub user_interface_style: String,
    pub tint_hex: Option<String>,
    pub locked: bool,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeIosTabBarAppearanceRequest {
    pub user_interface_style: String,
    pub tint_hex: Option<String>,
}

#[cfg(any(target_os = "ios", test))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeTabSelectedEventDto {
    pub tab_id: String,
}

#[cfg(any(target_os = "ios", test))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeTabLockedAttemptEventDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempted_tab_id: Option<String>,
}

pub fn is_valid_mobile_tab_id(id: &str) -> bool {
    VALID_MOBILE_TAB_IDS.contains(&id)
}

fn validate_tab_id(tab_id: &str) -> Result<(), CommandError> {
    if is_valid_mobile_tab_id(tab_id) {
        return Ok(());
    }
    Err(CommandError::invalid_args(
        format!("不支持的移动端标签页标识：{tab_id}"),
        Some(json!({
            "reason": "ios_tabbar_invalid_tab_id",
            "tabId": tab_id,
        })),
    ))
}

fn validate_interface_style(style: &str) -> Result<(), CommandError> {
    if VALID_INTERFACE_STYLES.contains(&style) {
        return Ok(());
    }
    Err(CommandError::invalid_args(
        format!("不支持的 iOS 界面明暗样式：{style}"),
        Some(json!({
            "reason": "ios_tabbar_invalid_style",
            "userInterfaceStyle": style,
        })),
    ))
}

fn normalize_optional_hex(raw: Option<&str>) -> Result<Option<String>, CommandError> {
    let Some(value) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let bytes = value.as_bytes();
    let valid =
        bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit);
    if !valid {
        return Err(CommandError::invalid_args(
            format!("无效的十六进制强调色：{value}"),
            Some(json!({
                "reason": "ios_tabbar_invalid_tint_hex",
                "tintHex": value,
            })),
        ));
    }
    Ok(Some(value.to_ascii_lowercase()))
}

fn validate_tab_items(items: &[NativeIosTabItemDto]) -> Result<(), CommandError> {
    if items.is_empty() || items.len() > VALID_MOBILE_TAB_IDS.len() {
        return Err(CommandError::invalid_args(
            format!("iOS 原生底栏标签数量非法：{}", items.len()),
            Some(json!({
                "reason": "ios_tabbar_invalid_item_count",
                "count": items.len(),
            })),
        ));
    }
    let mut seen = Vec::with_capacity(items.len());
    for item in items {
        validate_tab_id(&item.id)?;
        if seen.iter().any(|existing| existing == &item.id) {
            return Err(CommandError::invalid_args(
                format!("iOS 原生底栏存在重复标签标识：{}", item.id),
                Some(json!({
                    "reason": "ios_tabbar_duplicate_tab_id",
                    "tabId": item.id,
                })),
            ));
        }
        if item.title.trim().is_empty() {
            return Err(CommandError::invalid_args(
                format!("标签 `{}` 的标题不能为空", item.id),
                Some(json!({
                    "reason": "ios_tabbar_empty_title",
                    "tabId": item.id,
                })),
            ));
        }
        if item.sf_symbol.trim().is_empty() {
            return Err(CommandError::invalid_args(
                format!("标签 `{}` 的 SF Symbol 不能为空", item.id),
                Some(json!({
                    "reason": "ios_tabbar_empty_sf_symbol",
                    "tabId": item.id,
                })),
            ));
        }
        seen.push(item.id.clone());
    }
    Ok(())
}

#[cfg(target_os = "ios")]
impl From<mm3a_ios_tabbar::models::NativeIosTabBarCapabilities> for NativeIosTabBarCapabilitiesDto {
    fn from(src: mm3a_ios_tabbar::models::NativeIosTabBarCapabilities) -> Self {
        Self {
            available: src.available,
            active: src.active,
            os_major_version: src.os_major_version,
            height_pt: src.height_pt,
            backend: src.backend,
        }
    }
}

#[cfg(target_os = "ios")]
fn to_plugin_items(
    items: &[NativeIosTabItemDto],
) -> Vec<mm3a_ios_tabbar::models::NativeIosTabItem> {
    items
        .iter()
        .map(|item| mm3a_ios_tabbar::models::NativeIosTabItem {
            id: item.id.clone(),
            title: item.title.trim().to_owned(),
            sf_symbol: item.sf_symbol.trim().to_owned(),
        })
        .collect()
}

/// 在 iOS 宿主启动阶段注册原生底栏选中与锁定拦截事件转发。
#[cfg(target_os = "ios")]
pub fn register_event_forwarders(app: &AppHandle) -> Result<(), String> {
    let Some(handle) = app.try_state::<mm3a_ios_tabbar::IosTabBarHandle<tauri::Wry>>() else {
        return Err("mm3a-ios-tabbar plugin handle is not registered".to_owned());
    };

    let app_for_select = app.clone();
    handle.on_tab_selected(move |evt| {
        if is_valid_mobile_tab_id(&evt.tab_id) {
            let _ = app_for_select.emit(
                IOS_NATIVE_TAB_SELECTED_EVENT,
                NativeTabSelectedEventDto { tab_id: evt.tab_id },
            );
        }
    })?;

    let app_for_locked = app.clone();
    handle.on_locked_attempt(move |evt| {
        let attempted_tab_id = evt.attempted_tab_id.filter(|id| is_valid_mobile_tab_id(id));
        let _ = app_for_locked.emit(
            IOS_NATIVE_TAB_LOCKED_ATTEMPT_EVENT,
            NativeTabLockedAttemptEventDto { attempted_tab_id },
        );
    })?;

    Ok(())
}

// 所有调用 iOS Swift 插件的命令均必须为 async，在 Tokio 工作线程中挂起等待主线程 UIKit 回调，
// 防止 Tauri 同步命令占用 iOS 主线程并与 Swift 侧 DispatchQueue.main.async 产生死锁。
#[tauri::command]
#[cfg_attr(not(target_os = "ios"), allow(clippy::unused_async))]
pub async fn get_ios_native_tabbar_capabilities(app: AppHandle) -> NativeIosTabBarCapabilitiesDto {
    #[cfg(target_os = "ios")]
    {
        let Some(handle) = app.try_state::<mm3a_ios_tabbar::IosTabBarHandle<tauri::Wry>>() else {
            return NativeIosTabBarCapabilitiesDto::unavailable();
        };
        match handle.get_capabilities().await {
            Ok(caps) => caps.into(),
            Err(err) => {
                eprintln!("探测 iOS 原生底栏能力失败，回退至 Web 底栏：{err}");
                NativeIosTabBarCapabilitiesDto::unavailable()
            }
        }
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = app;
        NativeIosTabBarCapabilitiesDto::unavailable()
    }
}

#[tauri::command]
#[cfg_attr(not(target_os = "ios"), allow(clippy::unused_async))]
pub async fn configure_ios_native_tabbar(
    app: AppHandle,
    req: NativeIosTabBarConfigureRequest,
) -> Result<NativeIosTabBarCapabilitiesDto, CommandError> {
    validate_tab_items(&req.items)?;
    validate_tab_id(&req.active_tab)?;
    validate_interface_style(&req.user_interface_style)?;
    let normalized_tint = normalize_optional_hex(req.tint_hex.as_deref())?;

    #[cfg(target_os = "ios")]
    {
        let Some(handle) = app.try_state::<mm3a_ios_tabbar::IosTabBarHandle<tauri::Wry>>() else {
            return Ok(NativeIosTabBarCapabilitiesDto::unavailable());
        };
        let args = mm3a_ios_tabbar::models::NativeIosTabBarConfigureArgs {
            items: to_plugin_items(&req.items),
            active_tab: req.active_tab,
            user_interface_style: req.user_interface_style,
            tint_hex: normalized_tint,
            locked: req.locked,
            hidden: req.hidden,
        };
        handle
            .configure(&args)
            .await
            .map(Into::into)
            .map_err(|err| CommandError::internal(format!("配置 iOS 原生底栏失败：{err}")))
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (app, normalized_tint);
        Ok(NativeIosTabBarCapabilitiesDto::unavailable())
    }
}

#[tauri::command]
#[cfg_attr(not(target_os = "ios"), allow(clippy::unused_async))]
pub async fn set_ios_native_tabbar_active_tab(
    app: AppHandle,
    tab_id: String,
) -> Result<(), CommandError> {
    validate_tab_id(&tab_id)?;

    #[cfg(target_os = "ios")]
    {
        if let Some(handle) = app.try_state::<mm3a_ios_tabbar::IosTabBarHandle<tauri::Wry>>() {
            handle.set_active_tab(&tab_id).await.map_err(|err| {
                CommandError::internal(format!("同步 iOS 原生底栏激活项失败：{err}"))
            })?;
        }
        Ok(())
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (app, tab_id);
        Ok(())
    }
}

#[tauri::command]
#[cfg_attr(not(target_os = "ios"), allow(clippy::unused_async))]
pub async fn update_ios_native_tabbar_tabs(
    app: AppHandle,
    items: Vec<NativeIosTabItemDto>,
) -> Result<(), CommandError> {
    validate_tab_items(&items)?;

    #[cfg(target_os = "ios")]
    {
        if let Some(handle) = app.try_state::<mm3a_ios_tabbar::IosTabBarHandle<tauri::Wry>>() {
            let plugin_items = to_plugin_items(&items);
            handle.update_tabs(&plugin_items).await.map_err(|err| {
                CommandError::internal(format!("刷新 iOS 原生底栏文案失败：{err}"))
            })?;
        }
        Ok(())
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (app, items);
        Ok(())
    }
}

#[tauri::command]
#[cfg_attr(not(target_os = "ios"), allow(clippy::unused_async))]
pub async fn set_ios_native_tabbar_appearance(
    app: AppHandle,
    req: NativeIosTabBarAppearanceRequest,
) -> Result<(), CommandError> {
    validate_interface_style(&req.user_interface_style)?;
    let normalized_tint = normalize_optional_hex(req.tint_hex.as_deref())?;

    #[cfg(target_os = "ios")]
    {
        if let Some(handle) = app.try_state::<mm3a_ios_tabbar::IosTabBarHandle<tauri::Wry>>() {
            let args = mm3a_ios_tabbar::models::NativeIosTabBarAppearanceArgs {
                user_interface_style: req.user_interface_style,
                tint_hex: normalized_tint,
            };
            handle.set_appearance(&args).await.map_err(|err| {
                CommandError::internal(format!("同步 iOS 原生底栏外观失败：{err}"))
            })?;
        }
        Ok(())
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (app, normalized_tint);
        Ok(())
    }
}

#[tauri::command]
#[cfg_attr(
    not(target_os = "ios"),
    allow(clippy::unnecessary_wraps, clippy::unused_async)
)]
pub async fn set_ios_native_tabbar_locked(
    app: AppHandle,
    locked: bool,
) -> Result<(), CommandError> {
    #[cfg(target_os = "ios")]
    {
        if let Some(handle) = app.try_state::<mm3a_ios_tabbar::IosTabBarHandle<tauri::Wry>>() {
            handle.set_locked(locked).await.map_err(|err| {
                CommandError::internal(format!("同步 iOS 原生底栏锁定态失败：{err}"))
            })?;
        }
        Ok(())
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (app, locked);
        Ok(())
    }
}

#[tauri::command]
#[cfg_attr(
    not(target_os = "ios"),
    allow(clippy::unnecessary_wraps, clippy::unused_async)
)]
pub async fn set_ios_native_tabbar_hidden(
    app: AppHandle,
    hidden: bool,
    animated: Option<bool>,
) -> Result<(), CommandError> {
    #[cfg(target_os = "ios")]
    {
        if let Some(handle) = app.try_state::<mm3a_ios_tabbar::IosTabBarHandle<tauri::Wry>>() {
            handle
                .set_hidden(hidden, animated.unwrap_or(true))
                .await
                .map_err(|err| {
                    CommandError::internal(format!("切换 iOS 原生底栏显隐失败：{err}"))
                })?;
        }
        Ok(())
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = (app, hidden, animated);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_capabilities_defaults_are_deterministic() {
        let caps = NativeIosTabBarCapabilitiesDto::unavailable();
        assert!(!caps.available);
        assert!(!caps.active);
        assert_eq!(caps.os_major_version, 0);
        assert!((caps.height_pt - 0.0).abs() < f64::EPSILON);
        assert_eq!(caps.backend, "none");
    }

    #[test]
    fn validates_tab_ids_styles_and_hex_colors_strictly() {
        for valid in VALID_MOBILE_TAB_IDS {
            assert!(validate_tab_id(valid).is_ok());
        }
        assert!(validate_tab_id("debug").is_err());
        assert!(validate_tab_id("").is_err());

        for style in VALID_INTERFACE_STYLES {
            assert!(validate_interface_style(style).is_ok());
        }
        assert!(validate_interface_style("system").is_err());

        assert_eq!(
            normalize_optional_hex(Some(" #0EA5E9 ")).ok().flatten(),
            Some("#0ea5e9".to_owned())
        );
        assert_eq!(normalize_optional_hex(Some("   ")).ok().flatten(), None);
        assert_eq!(normalize_optional_hex(None).ok().flatten(), None);
        assert!(normalize_optional_hex(Some("0ea5e9")).is_err());
        assert!(normalize_optional_hex(Some("#gggggg")).is_err());
    }

    #[test]
    fn rejects_empty_duplicate_or_incomplete_tab_items() {
        assert!(validate_tab_items(&[]).is_err());

        let valid_items = vec![
            NativeIosTabItemDto {
                id: "console".to_owned(),
                title: "主控台".to_owned(),
                sf_symbol: "dot.radiowaves.left.and.right".to_owned(),
            },
            NativeIosTabItemDto {
                id: "settings".to_owned(),
                title: "设置".to_owned(),
                sf_symbol: "gearshape".to_owned(),
            },
        ];
        assert!(validate_tab_items(&valid_items).is_ok());

        let duplicate_items = vec![valid_items[0].clone(), valid_items[0].clone()];
        assert!(validate_tab_items(&duplicate_items).is_err());

        let empty_title = vec![NativeIosTabItemDto {
            id: "console".to_owned(),
            title: "  ".to_owned(),
            sf_symbol: "cpu".to_owned(),
        }];
        assert!(validate_tab_items(&empty_title).is_err());
    }

    #[test]
    fn event_dtos_and_names_match_frontend_contract() {
        assert_eq!(
            IOS_NATIVE_TAB_SELECTED_EVENT,
            "studio://ios-native-tab-selected"
        );
        assert_eq!(
            IOS_NATIVE_TAB_LOCKED_ATTEMPT_EVENT,
            "studio://ios-native-tab-locked-attempt"
        );
        let selected_json = serde_json::to_value(NativeTabSelectedEventDto {
            tab_id: "eq_community".to_owned(),
        })
        .ok();
        assert_eq!(selected_json, Some(json!({ "tabId": "eq_community" })));

        let locked_json = serde_json::to_value(NativeTabLockedAttemptEventDto {
            attempted_tab_id: Some("settings".to_owned()),
        })
        .ok();
        assert_eq!(locked_json, Some(json!({ "attemptedTabId": "settings" })));
    }
}
