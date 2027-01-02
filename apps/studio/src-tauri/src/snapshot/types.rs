//! `StudioSnapshotDto` 附属类型：连接生命周期阶段（`ConnectionPhase`）、同轨道固件更新投影（`FirmwareUpdateStatusDto`）与 OTA 原子预占守卫（`StudioOtaGuard`）。

use std::sync::{Arc, Mutex};

use mm3a_fot::{
    FOT_BLOCKS, bundled_v2_build_revision, bundled_v2_release_tag, bundled_v2_released_at,
};
use mm3a_protocol::FirmwareTrack;
use mm3a_protocol::constants::OTA_MIN_POST_COMMIT_HOLD_MS;
use serde::{Deserialize, Serialize};

use super::model::{OtaStatusDto, SnapshotNotifier, StudioSnapshotDto, is_ota_phase_active};

/// 面向 UI 的自定义固件同轨道更新状态投影（严禁对主动使用原厂 `1.2.5` 的用户弹出红点催更）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FirmwareUpdateState {
    /// 已连接自定义 `v2` 固件，且设备构建修订号已不低于本机内置版本。
    UpToDate,
    /// 已连接自定义 `v2` 固件，且存在更高构建修订号的同轨道内置更新。
    UpdateAvailable,
    /// 已连接自定义 `v2` 固件，但当前处于纯蓝牙非蓝牙输入背景态，尚未安全核验构建修订号。
    UnverifiedInBackground,
    /// 已连接原厂 `1.2.5` 固件：可选体验自定义固件，但绝不标记为 `update_available`。
    StockOptionalUpgrade,
    /// 当前未连接设备，仍暴露本机内置固件修订摘要供固件页展示。
    #[default]
    UnknownDisconnected,
}

/// 面向前端的同轨道固件更新状态与内置版本摘要 DTO（全部内置字段直采 `mm3a_fot` SSOT）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct FirmwareUpdateStatusDto {
    pub state: FirmwareUpdateState,
    pub update_available: bool,
    pub installed_build_rev: Option<u16>,
    pub bundled_build_rev: u16,
    pub bundled_release_tag: String,
    pub bundled_released_at: String,
}

impl FirmwareUpdateStatusDto {
    /// 未连接态默认投影：依然填充本机内置 `v2` 版本标签与发布日期。
    pub fn disconnected() -> Self {
        Self::evaluate(false, FirmwareTrack::Stock125, None)
    }

    /// 按真实连接态、固件轨道与在线探测构建修订号推导同轨道更新状态。
    pub fn evaluate(
        connected: bool,
        track: FirmwareTrack,
        installed_build_rev: Option<u16>,
    ) -> Self {
        let bundled_build_rev = bundled_v2_build_revision();
        let bundled_release_tag = bundled_v2_release_tag().to_owned();
        let bundled_released_at = bundled_v2_released_at().to_owned();

        if !connected {
            return Self {
                state: FirmwareUpdateState::UnknownDisconnected,
                update_available: false,
                installed_build_rev: None,
                bundled_build_rev,
                bundled_release_tag,
                bundled_released_at,
            };
        }

        if track == FirmwareTrack::Stock125 {
            return Self {
                state: FirmwareUpdateState::StockOptionalUpgrade,
                update_available: false,
                installed_build_rev: None,
                bundled_build_rev,
                bundled_release_tag,
                bundled_released_at,
            };
        }

        // 纯 BLE 非蓝牙背景态会跳过 F23 op 0x03 以避开旧版 Guard v2 ATT 0x08 断连，
        // 此时 `installed_build_rev` 为 `None`（未核验），诚实暴露 `UnverifiedInBackground`
        // 且保持 `update_available = false`，既不误报红点骚扰已是最新 r2 的设备，也不冒充已是最新。
        let Some(rev) = installed_build_rev else {
            return Self {
                state: FirmwareUpdateState::UnverifiedInBackground,
                update_available: false,
                installed_build_rev: None,
                bundled_build_rev,
                bundled_release_tag,
                bundled_released_at,
            };
        };

        let update_available = rev < bundled_build_rev;
        let state = if update_available {
            FirmwareUpdateState::UpdateAvailable
        } else {
            FirmwareUpdateState::UpToDate
        };
        Self {
            state,
            update_available,
            installed_build_rev: Some(rev),
            bundled_build_rev,
            bundled_release_tag,
            bundled_released_at,
        }
    }
}

impl Default for FirmwareUpdateStatusDto {
    fn default() -> Self {
        Self::disconnected()
    }
}

/// 面向 UI 诚实呈现的连接生命周期阶段（冷启动与手动重试期间严禁闪现「未连接」）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ConnectionPhase {
    /// 冷启动首轮探测或手动重试已启动，正在等待快速链路握手。
    Connecting,
    /// 正在执行主动蓝牙广播扫描。
    Scanning,
    /// 已成功建立并验证至少一条真实传输链路。
    Connected,
    /// 完整探测结束仍未发现可用设备，或设备已明确断开。
    #[default]
    Disconnected,
}

/// 进程内 OTA 原子预占守卫（RAII）：
/// - 创建时已将 `ota_in_progress` 原子置为 `true`；
/// - 提前返回、取消或异常退出时释放标志，若 `snap.ota.phase` 仍为活动态则回滚至进入前快照。
pub struct StudioOtaGuard {
    pub(crate) flag: Arc<std::sync::atomic::AtomicBool>,
    pub(crate) inner: Arc<Mutex<StudioSnapshotDto>>,
    pub(crate) previous_ota: OtaStatusDto,
    pub(crate) notifier: Option<SnapshotNotifier>,
    pub(crate) rollback_on_drop: bool,
}

impl StudioOtaGuard {
    pub(crate) fn set_notifier(&mut self, notifier: Option<SnapshotNotifier>) {
        self.notifier = notifier;
    }

    pub(crate) fn mark_handshaking(&self) {
        let updated = {
            let Ok(mut guard) = self.inner.lock() else {
                return;
            };
            guard.ota = OtaStatusDto {
                phase: "handshaking".to_owned(),
                blocks_sent: 0,
                total_blocks: FOT_BLOCKS,
                min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
                hold_remaining_ms: 0,
                last_error: None,
            };
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        if let Some(cb) = &self.notifier {
            cb(&updated);
        }
    }

    pub(crate) fn disarm(&mut self) {
        self.rollback_on_drop = false;
    }
}

impl Drop for StudioOtaGuard {
    fn drop(&mut self) {
        let mut rolled_back = None;
        if self.rollback_on_drop
            && let Ok(mut guard) = self.inner.lock()
            && is_ota_phase_active(&guard.ota.phase)
        {
            guard.ota = self.previous_ota.clone();
            guard.revision = guard.revision.saturating_add(1);
            rolled_back = Some(guard.clone());
        }
        self.flag.store(false, std::sync::atomic::Ordering::Release);
        if let (Some(updated), Some(cb)) = (rolled_back, &self.notifier) {
            cb(&updated);
        }
    }
}
