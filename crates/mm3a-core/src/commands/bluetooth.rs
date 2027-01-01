//! 蓝牙进阶控制命令：LDAC 与一拖二 Labs 互斥保护、游戏模式、配对与 PDL 清除。

use mm3a_protocol::{
    DangerousActionConfirm, DeviceCapabilities, FirmwareTrack, PersistenceMode, ProtocolError,
    SwitchFeature, gaia, gaia_ops, hid, switch_persistence_policy,
};
use mm3a_transport::TransportError;

use super::require_v2_full_capability;
use super::snapshot::read_v2_snapshot_locked;
use crate::error::CoreError;
use crate::probe::ble_mandatory_read_timeout_ms;
use crate::session::{
    ControllerTiming, SessionState, ble_gaia_exchange_locked, ble_gaia_write_locked,
    hid_exchange_locked, hid_write_locked,
};

/// 原厂 `HID 0x05`（清空蓝牙配对表并立即关机，勘误 E-11）显式二次确认凭证。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearBtPairConfirmation {
    /// 未确认：控制器硬性拒绝执行 `HID 0x05`。
    Unconfirmed,
    /// 调用方已显式确认清配对并立即关机。
    Confirmed,
}

impl ClearBtPairConfirmation {
    pub const fn from_bool(confirmed: bool) -> Self {
        if confirmed {
            Self::Confirmed
        } else {
            Self::Unconfirmed
        }
    }
}

/// 重连或新会话下从硬件实查蓝牙一拖二 Labs 状态（Fail-Closed）：
/// 依次查询 USB `HID 0x3C sub 4` 与 BLE `GAIA F31 op 0x0E`，遇 Guard v2 ATT `0x08` 拒绝原样透传；
/// 均无法确认时返回 `Ok(true)`（保守视作已开启一拖二并拒绝开启 LDAC）。
async fn resolve_multipoint_enabled_fail_closed(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<bool, CoreError> {
    if state.multipoint_labs_enabled {
        return Ok(true);
    }
    if let Some(hid) = state.hid.as_deref()
        && let Ok(req) = hid::encode_bt_multipoint_labs_read()
        && let Ok(Some(rsp)) = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms).await
        && let Ok((mp_on, ldac_forced_off)) = hid::decode_bt_multipoint_labs_response(&rsp)
    {
        state.multipoint_labs_enabled = mp_on;
        state.ldac_enabled = Some(!ldac_forced_off);
        return Ok(mp_on);
    }
    if let Some(ble) = state.ble.as_deref()
        && caps.supports_ble_gaia_f31
    {
        let ble_timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
        let req = gaia::f31_get_bt_multipoint_labs();
        match ble_gaia_exchange_locked(ble, &req, ble_timeout_ms).await {
            Ok(Some(rsp)) => {
                if let Ok((mp_on, ldac_forced_off)) =
                    gaia::decode_f31_bt_multipoint_labs_response(&rsp)
                {
                    state.multipoint_labs_enabled = mp_on;
                    state.ldac_enabled = Some(!ldac_forced_off);
                    return Ok(mp_on);
                }
            }
            Err(err) if err.is_ble_guard_non_bt_rejected() => return Err(err),
            _ => {}
        }
    }
    Ok(true)
}

pub(crate) async fn set_ldac_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
) -> Result<(), CoreError> {
    if !caps.supports_ble_gaia_f16 {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "ldac",
            required: FirmwareTrack::Stock125,
            current: caps.track,
        });
    }
    if enabled && state.multipoint_labs_enabled {
        return Err(CoreError::multipoint_ldac_conflict(
            "蓝牙一拖二 Labs 处于开启状态，严禁同时开启 Sony LDAC（防止双 A2DP 缓冲溢出）；请先关闭一拖二后再开启 LDAC",
        ));
    }
    if state.ble.is_none() {
        return Err(CoreError::BleNotConnected);
    }
    if enabled
        && (caps.supports_hid_snapshot || caps.supports_ble_gaia_f31)
        && resolve_multipoint_enabled_fail_closed(state, caps, timing).await?
    {
        return Err(CoreError::multipoint_ldac_conflict(
            "无法确认蓝牙一拖二 Labs 已关闭或硬件反馈一拖二处于开启状态，严禁同时开启 Sony LDAC（防止双 A2DP 缓冲溢出）；请先确认并关闭一拖二后再开启 LDAC",
        ));
    }
    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    let pdu = gaia::f16_set_ldac(enabled);
    ble_gaia_write_locked(ble, &pdu).await?;
    state.ldac_enabled = Some(enabled);
    Ok(())
}

pub(crate) async fn clear_bt_pair_and_power_off_locked(
    state: &SessionState,
    confirm: ClearBtPairConfirmation,
) -> Result<(), CoreError> {
    if confirm != ClearBtPairConfirmation::Confirmed {
        return Err(CoreError::Protocol(
            ProtocolError::DangerousActionUnconfirmed {
                action: "HID 0x05 清空蓝牙配对表并立即关机",
            },
        ));
    }
    let hid = state.hid.as_deref().ok_or(CoreError::HidNotConnected)?;
    let frame = hid::encode_bt_clear_poweroff(DangerousActionConfirm::Confirmed);
    hid_write_locked(hid, &frame).await
}

pub(crate) async fn set_bt_game_mode_with_persistence_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
    persistence: PersistenceMode,
) -> Result<(bool, u16), CoreError> {
    require_v2_full_capability(caps, "bt_game_mode")?;
    let resolved =
        switch_persistence_policy(SwitchFeature::BtGameMode).resolve(Some(persistence))?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_game_mode_write_with_persistence(enabled, resolved)?;
        hid_write_locked(hid, &frame).await?;
        let req = hid::encode_bt_game_mode_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        let (actual, latency_ms) = hid::decode_bt_game_mode_response(&rsp)?;
        if actual != enabled {
            return Err(CoreError::ReadbackVerificationFailed {
                field: "HID 0x3C BT_GAME_MODE",
                expected: enabled.to_string(),
                actual: actual.to_string(),
            });
        }
        return Ok((actual, latency_ms));
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_set_bt_game_mode_with_persistence(enabled, resolved)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0B BT_GAME_MODE",
            timeout_ms,
        })?;
    let (actual, latency_ms) = gaia::decode_f31_bt_game_mode_response(&rsp)?;
    if actual != enabled {
        return Err(CoreError::ReadbackVerificationFailed {
            field: "GAIA F31 op 0x0B BT_GAME_MODE",
            expected: enabled.to_string(),
            actual: actual.to_string(),
        });
    }
    Ok((actual, latency_ms))
}

pub(crate) async fn set_bt_game_mode_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
) -> Result<(bool, u16), CoreError> {
    set_bt_game_mode_with_persistence_locked(
        state,
        caps,
        timing,
        enabled,
        switch_persistence_policy(SwitchFeature::BtGameMode).default_mode(),
    )
    .await
}

/// 远程进入蓝牙配对模式（USB `HID 0x3C sub 2` / 纯 BLE `GAIA F31 op 0x0C`）。
///
/// 注意（Guard v2 约束）：在非蓝牙输入源背景态下，纯 BLE `F31 op 0x0C` 会被固件 Guard v2
/// 拒绝（ATT `0x08`）；调用方需先切换至蓝牙输入源，或改经 USB `HID 0x3C` 执行。
pub(crate) async fn bt_enter_pairing_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<(), CoreError> {
    require_v2_full_capability(caps, "bt_advanced_ctrl")?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_enter_pairing()?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_bt_enter_pairing()?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0C BT_ENTER_PAIRING",
            timeout_ms,
        })?;
    gaia::decode_f31_ack_response(&rsp, gaia_ops::F31_BT_ENTER_PAIRING)?;
    Ok(())
}

/// 不关机清除蓝牙配对表 PDL（USB `HID 0x3C sub 3` / 纯 BLE `GAIA F31 op 0x0D`）。
///
/// 注意（Guard v2 约束）：在非蓝牙输入源背景态下，纯 BLE `F31 op 0x0D` 会被固件 Guard v2
/// 拒绝（ATT `0x08`）；调用方需先切换至蓝牙输入源，或改经 USB `HID 0x3C` 执行。
pub(crate) async fn bt_clear_pdl_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<(), CoreError> {
    require_v2_full_capability(caps, "bt_advanced_ctrl")?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_clear_pdl()?;
        return hid_write_locked(hid, &frame).await;
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_bt_clear_pdl()?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0D BT_CLEAR_PDL",
            timeout_ms,
        })?;
    gaia::decode_f31_ack_response(&rsp, gaia_ops::F31_BT_CLEAR_PDL)?;
    Ok(())
}

/// Fail-Closed 查询设备真实 LDAC 配置开关状态：
/// 严禁根据活跃音频流 `vu.bt_codec` 推断，依次优先查询 `HID 0x3C sub 4`、`GAIA F31 op 0x0E`、
/// `HID 0x26` / `GAIA F31 op 0x07` 的 `ldac_hires` 及 `GAIA F16 GET`，无法确认时 Fail-Closed 返回 `true`。
///
/// 注意（Guard v2 约束）：若纯 BLE 路径查询 `F31 op 0x0E` 收到 Guard v2 非蓝牙背景态拒绝
/// （ATT `0x08`），绝不静默吞错，直接向上透传强类型错误提示切换至蓝牙输入源或改走 USB `HID 0x3C`。
async fn resolve_ldac_enabled_fail_closed(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<bool, CoreError> {
    if let Some(known) = state.ldac_enabled {
        return Ok(known);
    }
    // 1. 优先查 USB HID 0x3C sub 4 ([0x04, multipoint_en, ldac_en])。
    if let Some(hid) = state.hid.as_deref()
        && let Ok(req) = hid::encode_bt_multipoint_labs_read()
        && let Ok(Some(rsp)) = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms).await
        && let Ok((_mp, ldac_forced_off)) = hid::decode_bt_multipoint_labs_response(&rsp)
    {
        let ldac_on = !ldac_forced_off;
        state.ldac_enabled = Some(ldac_on);
        return Ok(ldac_on);
    }
    // 2. 其次查 BLE GAIA F31 op 0x0E ([multipoint_en, ldac_forced_off])；
    //    若遇 Guard v2 非蓝牙背景态拒绝（ATT 0x08），严禁静默吞错。
    let ble_timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    if let Some(ble) = state.ble.as_deref()
        && caps.supports_ble_gaia_f31
    {
        let req = gaia::f31_get_bt_multipoint_labs();
        match ble_gaia_exchange_locked(ble, &req, ble_timeout_ms).await {
            Ok(Some(rsp)) => {
                if let Ok((_mp, ldac_forced_off)) =
                    gaia::decode_f31_bt_multipoint_labs_response(&rsp)
                {
                    let ldac_on = !ldac_forced_off;
                    state.ldac_enabled = Some(ldac_on);
                    return Ok(ldac_on);
                }
            }
            Err(err) if err.is_ble_guard_non_bt_rejected() => return Err(err),
            _ => {}
        }
    }
    // 3. 再次查 HID 0x26 / BLE F31 op 0x07 原子快照的 ldac_hires 字段。
    if let Ok(snap) = read_v2_snapshot_locked(state, caps, timing, "unknown").await {
        state.ldac_enabled = Some(snap.ldac_hires);
        return Ok(snap.ldac_hires);
    }
    // 4. 若仅 BLE 在线且支持 F16，尝试读取 F16 LDAC 配置态。
    if let Some(ble) = state.ble.as_deref()
        && caps.supports_ble_gaia_f16
    {
        let req = gaia::f16_get_ldac();
        if let Ok(Some(rsp)) = ble_gaia_exchange_locked(ble, &req, ble_timeout_ms).await
            && let Ok(on) = gaia::decode_f16_ldac_response(&rsp)
        {
            state.ldac_enabled = Some(on);
            return Ok(on);
        }
    }
    // 无法确认时按 Fail-Closed 默认视为 LDAC 已开启。
    Ok(true)
}

pub(crate) async fn set_multipoint_labs_with_persistence_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
    acknowledge_labs_risk: bool,
    disable_ldac_automatically: bool,
    persistence: PersistenceMode,
) -> Result<(bool, bool), CoreError> {
    require_v2_full_capability(caps, "bt_multipoint_labs")?;
    let resolved =
        switch_persistence_policy(SwitchFeature::MultipointLabs).resolve(Some(persistence))?;
    if state.hid.is_none() && state.ble.is_none() {
        return Err(CoreError::NoTransportConnected);
    }

    if enabled {
        if !acknowledge_labs_risk {
            return Err(CoreError::invalid_input(
                "acknowledge_labs_risk",
                "开启蓝牙一拖二 Labs 实验模式前必须显式设置 acknowledge_labs_risk=true",
            ));
        }

        if !disable_ldac_automatically {
            let ldac_on = resolve_ldac_enabled_fail_closed(state, caps, timing).await?;
            if ldac_on {
                return Err(CoreError::multipoint_ldac_conflict(
                    "当前 Sony LDAC 已开启：开启蓝牙一拖二 Labs 会导致双 A2DP 内存缓冲冲突，请先关闭 LDAC 或设置 disable_ldac_automatically=true",
                ));
            }
        }
    }

    // 线协议要求：启用一拖二时必须传 force_disable_ldac=true 守住固件侧内存保护红线。
    let force_disable_ldac = enabled;

    let result = if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_multipoint_labs_write_with_persistence(
            enabled,
            force_disable_ldac,
            resolved,
        )?;
        hid_write_locked(hid, &frame).await?;
        let req = hid::encode_bt_multipoint_labs_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        hid::decode_bt_multipoint_labs_response(&rsp)?
    } else {
        let ble = state
            .ble
            .as_deref()
            .ok_or(CoreError::NoTransportConnected)?;
        let pdu = gaia::f31_set_bt_multipoint_labs_with_persistence(
            enabled,
            force_disable_ldac,
            resolved,
        )?;
        let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
        let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
            .await?
            .ok_or(CoreError::BleResponseTimeout {
                operation: "GAIA F31 op 0x0E BT_MULTIPOINT_LABS",
                timeout_ms,
            })?;
        gaia::decode_f31_bt_multipoint_labs_response(&rsp)?
    };

    state.multipoint_labs_enabled = result.0;
    if result.0 {
        state.ldac_enabled = Some(false);
    }
    Ok(result)
}

pub(crate) async fn set_multipoint_labs_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
    acknowledge_labs_risk: bool,
    disable_ldac_automatically: bool,
) -> Result<(bool, bool), CoreError> {
    set_multipoint_labs_with_persistence_locked(
        state,
        caps,
        timing,
        enabled,
        acknowledge_labs_risk,
        disable_ldac_automatically,
        switch_persistence_policy(SwitchFeature::MultipointLabs).default_mode(),
    )
    .await
}
