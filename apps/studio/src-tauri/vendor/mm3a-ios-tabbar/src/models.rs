use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeIosTabBarCapabilities {
    pub available: bool,
    pub active: bool,
    pub os_major_version: u32,
    pub height_pt: f64,
    pub backend: String,
}

impl NativeIosTabBarCapabilities {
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
pub struct NativeIosTabItem {
    pub id: String,
    pub title: String,
    pub sf_symbol: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeIosTabBarConfigureArgs {
    pub items: Vec<NativeIosTabItem>,
    pub active_tab: String,
    pub user_interface_style: String,
    pub tint_hex: Option<String>,
    pub locked: bool,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeIosTabBarAppearanceArgs {
    pub user_interface_style: String,
    pub tint_hex: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeTabSelectedEvent {
    pub tab_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeTabLockedAttemptEvent {
    pub attempted_tab_id: Option<String>,
}
