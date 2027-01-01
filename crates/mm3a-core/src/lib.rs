//! 统一双轨单拥有者 MM3A 控制器：
//! 集成对象安全动态传输句柄、代际围栏、Fail-Closed 身份门控、纯 BLE 能力探测、
//! SPI NOR Flash 磨损硬防护、安全 `PEQ` 闪避恢复与异步 `BLE FF15 OTA` 驱动。

pub mod automation;
pub mod commands;
pub mod controller;
pub mod debug_guard;
pub mod discovery;
pub mod error;
pub mod ota;
pub mod prefs;
pub mod probe;
pub mod session;

#[cfg(test)]
mod tests;

pub use automation::{
    AutomationContext, AutomationEngine, DEFAULT_RULE_COOLDOWN_MS, SceneAction, SceneRule,
    apply_scene_action,
};
pub use commands::{ClearBtPairConfirmation, ImportedApoPeq, PreGainWritePurpose};
pub use controller::Mm3aController;
pub use debug_guard::{
    ACM8625S_ADDR_MASTER_RIGHT, ACM8625S_ADDR_SLAVE_LEFT, AcmI2cReadRequest, AcmI2cReadResult,
    AcmI2cWriteRequest, AcmI2cWriteResult, RamSnapshotEntry, RamSnapshotRegion, RamSnapshotResult,
    is_allowed_acm_addr, validate_acm_i2c_read, validate_acm_i2c_write,
    validate_acm_i2c_write_request,
};
pub use discovery::{
    DeviceDiscoverySource, DiscoveredDeviceInfo, DiscoveredTransports, DiscoveryEvent,
    DiscoveryTransportKind, EmptyDiscoverySource, ReconnectCoordinator, ReconnectOutcome,
    ReconnectPolicy,
};
pub use error::CoreError;
pub use ota::{
    OtaConfig, OtaError, OtaPreFlightContext, OtaProgress, OtaReceipt, OtaReport, OtaState,
    run_ble_ota, run_ble_ota_with_progress, validate_ota_preflight,
};
pub use prefs::{
    AmbientEffectIntensity, AmbientVisualEffect, AppUpdatePreferences, AppearanceMode,
    CustomThemeDefinition, CustomThemeTokens, CustomThemeVariants, GlassIntensity,
    GlassSurfaceMode, InMemoryPreferenceStore, NotificationCategoryPreferences,
    NotificationPreferences, PreferenceError, PreferenceStore, StudioLocale, StudioPreferences,
    StudioTheme, ThemeBaseScheme, default_include_prereleases_for_version,
    derive_complementary_custom_tokens, is_valid_hex_color,
};
pub use session::{ControllerTiming, STOCK_PRE_GAIN_MIN_INTERVAL_MS, SessionGeneration};
