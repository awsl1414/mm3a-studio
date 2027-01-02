//! 蓝牙进阶控制命令：LDAC 与一拖二 Labs 互斥保护、游戏模式、配对与 PDL 清除。

use mm3a_protocol::{
    DangerousActionConfirm, DeviceCapabilities, FirmwareTrack, PersistenceMode, ProtocolError,
    SwitchFeature, gaia, gaia_ops, hid, switch_persistence_policy,
};
use mm3a_transport::{HidTransport, TransportError};

use super::snapshot::read_v2_snapshot_locked;
use super::system::read_boot_config_locked;
use super::{require_v2_full_capability, try_failover_hid_to_ble};
use crate::error::CoreError;
use crate::probe::ble_mandatory_read_timeout_ms;
use crate::session::{
    ControllerTiming, SessionState, ble_gaia_exchange_locked, ble_gaia_write_exchange_locked,
    ble_gaia_write_locked, hid_exchange_locked, hid_write_locked,
};

fn is_fatal_resolver_error(err: &CoreError) -> bool {
    matches!(
        err,
        CoreError::HidCommandCollision { .. } | CoreError::Transport(TransportError::Disconnected)
    ) || err.is_identity_rejected()
        || err.is_ble_guard_non_bt_rejected()
}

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
    {
        match hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms).await {
            Ok(Some(rsp)) => {
                if let Ok((mp_on, ldac_forced_off)) = hid::decode_bt_multipoint_labs_response(&rsp)
                {
                    state.multipoint_labs_enabled = mp_on;
                    state.ldac_enabled = Some(!ldac_forced_off);
                    return Ok(mp_on);
                }
            }
            Err(err) if is_fatal_resolver_error(&err) => return Err(err),
            _ => {}
        }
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
            Err(err) if is_fatal_resolver_error(&err) => return Err(err),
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
    // GAIA F16 SET 在原厂 1.2.5 / v2 固件中会触发 sw_reset_kick(4) 整机重启：
    // 必须清零易失 RAM 会话状态与纯 BLE 静态配置缓存，防止重连后残留脏值。
    state.usb_keepalive_ram_armed = false;
    state.multipoint_labs_enabled = false;
    state.invalidate_ble_static_cache();
    state.ldac_enabled = Some(enabled);
    Ok(())
}

/// 纯 USB 有线模式且未开启 `usb_keepalive` 时，硬件 BT 协议栈已由 `bt_off` 下电；
/// 在发出实时依赖 BT 栈的 `HID 0x3C` 前先核实硬件保活位，避免触发固件轮询超时或 `ReadbackVerificationFailed`。
async fn ensure_bt_stack_alive_on_usb_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    operation: &'static str,
) -> Result<(), CoreError> {
    let has_hid = state.hid.is_some();
    let has_ble = state.ble.as_ref().is_some_and(|ble| ble.is_connected());
    if !has_hid || has_ble {
        return Ok(());
    }
    if state.usb_keepalive_ram_armed {
        return Ok(());
    }
    let boot_cfg = read_boot_config_locked(state, caps, timing).await?;
    if boot_cfg.usb_keepalive_enabled() {
        state.usb_keepalive_ram_armed = true;
        return Ok(());
    }
    Err(CoreError::bt_stack_powered_down(operation))
}

pub(crate) async fn clear_bt_pair_and_power_off_locked(
    state: &mut SessionState,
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
    hid_write_locked(hid, &frame).await?;
    state.reset_volatile_bt_session_state();
    Ok(())
}

async fn set_bt_game_mode_hid(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
    enabled: bool,
    resolved: PersistenceMode,
) -> Result<(bool, u16), CoreError> {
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
    Ok((actual, latency_ms))
}

pub(crate) async fn set_bt_game_mode_with_persistence_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
    persistence: PersistenceMode,
) -> Result<(bool, u16), CoreError> {
    require_v2_full_capability(caps, "bt_game_mode")?;
    let resolved =
        switch_persistence_policy(SwitchFeature::BtGameMode).resolve(Some(persistence))?;
    if resolved == PersistenceMode::Temporary {
        ensure_bt_stack_alive_on_usb_locked(state, caps, timing, "bt_game_mode").await?;
    }
    if let Some(hid) = state.hid.as_deref() {
        match set_bt_game_mode_hid(hid, timing, enabled, resolved).await {
            Ok(res) => return Ok(res),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f31,
                    &err,
                    "set_bt_game_mode",
                ) => {}
            Err(err) => return Err(err),
        }
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_set_bt_game_mode_with_persistence(enabled, resolved)?;
    let rsp = ble_gaia_write_exchange_locked(ble, &pdu, timeout_ms)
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
    state: &mut SessionState,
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
/// 拒绝（ATT `0x08`）；调用方需先切换至蓝牙输入源，或开启 USB 蓝牙保活后经 USB `HID 0x3C` 执行。
pub(crate) async fn bt_enter_pairing_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<(), CoreError> {
    require_v2_full_capability(caps, "bt_advanced_ctrl")?;
    ensure_bt_stack_alive_on_usb_locked(state, caps, timing, "bt_enter_pairing").await?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_enter_pairing()?;
        match hid_write_locked(hid, &frame).await {
            Ok(()) => return Ok(()),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f31,
                    &err,
                    "bt_enter_pairing",
                ) => {}
            Err(err) => return Err(err),
        }
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_bt_enter_pairing()?;
    let rsp = ble_gaia_write_exchange_locked(ble, &pdu, timeout_ms)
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
/// 拒绝（ATT `0x08`）；调用方需先切换至蓝牙输入源，或开启 USB 蓝牙保活后经 USB `HID 0x3C` 执行。
pub(crate) async fn bt_clear_pdl_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<(), CoreError> {
    require_v2_full_capability(caps, "bt_advanced_ctrl")?;
    ensure_bt_stack_alive_on_usb_locked(state, caps, timing, "bt_clear_pdl").await?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_bt_clear_pdl()?;
        match hid_write_locked(hid, &frame).await {
            Ok(()) => return Ok(()),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f31,
                    &err,
                    "bt_clear_pdl",
                ) => {}
            Err(err) => return Err(err),
        }
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let pdu = gaia::f31_bt_clear_pdl()?;
    let rsp = ble_gaia_write_exchange_locked(ble, &pdu, timeout_ms)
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
    {
        match hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms).await {
            Ok(Some(rsp)) => {
                if let Ok((_mp, ldac_forced_off)) = hid::decode_bt_multipoint_labs_response(&rsp) {
                    let ldac_on = !ldac_forced_off;
                    state.ldac_enabled = Some(ldac_on);
                    return Ok(ldac_on);
                }
            }
            Err(err) if is_fatal_resolver_error(&err) => return Err(err),
            _ => {}
        }
    }
    // 2. 其次查 BLE GAIA F31 op 0x0E ([multipoint_en, ldac_forced_off])；
    //    若遇 Guard v2 非蓝牙背景态拒绝（ATT 0x08）或断连/身份拒绝，严禁静默吞错。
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
            Err(err) if is_fatal_resolver_error(&err) => return Err(err),
            _ => {}
        }
    }
    // 3. 再次查 HID 0x26 / BLE F31 op 0x07 原子快照的 ldac_hires 字段。
    match read_v2_snapshot_locked(state, caps, timing, "unknown").await {
        Ok(snap) => {
            state.ldac_enabled = Some(snap.ldac_hires);
            return Ok(snap.ldac_hires);
        }
        Err(err) if is_fatal_resolver_error(&err) => return Err(err),
        _ => {}
    }
    // 4. 若仅 BLE 在线且支持 F16，尝试读取 F16 LDAC 配置态。
    if let Some(ble) = state.ble.as_deref()
        && caps.supports_ble_gaia_f16
    {
        let req = gaia::f16_get_ldac();
        match ble_gaia_exchange_locked(ble, &req, ble_timeout_ms).await {
            Ok(Some(rsp)) => {
                if let Ok(on) = gaia::decode_f16_ldac_response(&rsp) {
                    state.ldac_enabled = Some(on);
                    return Ok(on);
                }
            }
            Err(err) if is_fatal_resolver_error(&err) => return Err(err),
            _ => {}
        }
    }
    // 无法确认时按 Fail-Closed 默认视为 LDAC 已开启。
    Ok(true)
}

async fn set_multipoint_labs_hid(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
    enabled: bool,
    force_disable_ldac: bool,
    resolved: PersistenceMode,
) -> Result<(bool, bool), CoreError> {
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
    Ok(hid::decode_bt_multipoint_labs_response(&rsp)?)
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
    state.ble_static_cache.legacy_ldac_hires = None;

    let mut hid_result = None;
    if let Some(hid) = state.hid.as_deref() {
        match set_multipoint_labs_hid(hid, timing, enabled, force_disable_ldac, resolved).await {
            Ok(res) => hid_result = Some(res),
            Err(err)
                if try_failover_hid_to_ble(
                    state,
                    caps.supports_ble_gaia_f31,
                    &err,
                    "set_multipoint_labs",
                ) => {}
            Err(err) => return Err(err),
        }
    }
    let result = if let Some(res) = hid_result {
        res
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
        let rsp = ble_gaia_write_exchange_locked(ble, &pdu, timeout_ms)
            .await?
            .ok_or(CoreError::BleResponseTimeout {
                operation: "GAIA F31 op 0x0E BT_MULTIPOINT_LABS",
                timeout_ms,
            })?;
        gaia::decode_f31_bt_multipoint_labs_response(&rsp)?
    };

    if result.0 != enabled {
        return Err(CoreError::ReadbackVerificationFailed {
            field: "BT_MULTIPOINT_LABS",
            expected: enabled.to_string(),
            actual: result.0.to_string(),
        });
    }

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
