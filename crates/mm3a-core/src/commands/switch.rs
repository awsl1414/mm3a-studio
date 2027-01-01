//! 输入源切换（含纯 BLE 冷却与 `V2_FLAG_USB_KEEPALIVE` 自动武装）、L/R 反转、声道平衡与单声道下混。

use std::sync::atomic::Ordering;
use std::time::Duration;

use mm3a_protocol::{
    DeviceCapabilities, FirmwareTrack, HidCommand, InputSource, PersistenceMode, ProtocolError,
    SwitchFeature, V2_FLAG_USB_KEEPALIVE, gaia, hid, switch_persistence_policy,
    switch_persistence_policy_for_track,
};
use mm3a_transport::TransportError;
use tokio::time::Instant;

use super::{ble_i2c_reinit_timeout_ms, hid_i2c_reinit_timeout_ms, require_v2_full_capability};
use crate::error::{CoreError, TransportChannel};
use crate::probe::ble_mandatory_read_timeout_ms;
use crate::session::{
    ControllerTiming, DEFAULT_BT_INPUT_SWITCH_SETTLE_MS, DEFAULT_FLASH_COMMIT_SETTLE_MS,
    DEFAULT_HID_READ_TIMEOUT_MS, DEFAULT_INPUT_SWITCH_SETTLE_MS,
    DEFAULT_NON_BT_INPUT_SWITCH_SETTLE_MS, HID_VU_V21_UNKNOWN, SessionState,
    ble_gaia_exchange_locked, hid_exchange_locked, hid_write_locked, record_input_switch_op,
    record_user_control_op,
};

/// 纯 BLE 切源路径（`F31 op 0x08`/`op 0x09`/`F23 SET`）最小读超时（ms），覆盖真实固件切源主循环黑洞。
const BLE_INPUT_SWITCH_READ_TIMEOUT_MS: u64 = 1_200;
/// 纯 BLE 切源路径遇到 `BleResponseTimeout` 或 `0x07 IN_PROGRESS` 时的有界退避重试窗口（ms，最多 3 次）。
const BLE_INPUT_SWITCH_RETRY_BACKOFFS_MS: [u64; 3] = [250, 400, 600];

const fn ble_input_switch_read_timeout_ms(timing: ControllerTiming) -> u64 {
    if timing.hid_read_timeout_ms >= DEFAULT_HID_READ_TIMEOUT_MS
        && timing.hid_read_timeout_ms < BLE_INPUT_SWITCH_READ_TIMEOUT_MS
    {
        BLE_INPUT_SWITCH_READ_TIMEOUT_MS
    } else {
        timing.hid_read_timeout_ms
    }
}

fn ble_input_switch_retry_delay_ms(timing: ControllerTiming, retry_idx: usize) -> u64 {
    if timing.flash_commit_settle_ms == 0 {
        return 0;
    }
    let base_ms = BLE_INPUT_SWITCH_RETRY_BACKOFFS_MS[retry_idx];
    if timing.flash_commit_settle_ms == DEFAULT_FLASH_COMMIT_SETTLE_MS {
        base_ms
    } else {
        base_ms.saturating_mul(timing.flash_commit_settle_ms) / DEFAULT_FLASH_COMMIT_SETTLE_MS
    }
}

fn ble_input_switch_settle_ms(timing: ControllerTiming, last_target: Option<InputSource>) -> u64 {
    if timing.input_switch_settle_ms == 0 {
        return 0;
    }
    if timing.input_switch_settle_ms == DEFAULT_INPUT_SWITCH_SETTLE_MS {
        return match last_target {
            Some(InputSource::Bluetooth) => DEFAULT_BT_INPUT_SWITCH_SETTLE_MS,
            _ => DEFAULT_NON_BT_INPUT_SWITCH_SETTLE_MS,
        };
    }
    timing.input_switch_settle_ms
}

fn ble_input_switch_cooldown_remaining(
    timing: ControllerTiming,
    last_switch_at: Option<Instant>,
    last_target: Option<InputSource>,
) -> Duration {
    let settle_ms = ble_input_switch_settle_ms(timing, last_target);
    if settle_ms == 0 {
        return Duration::ZERO;
    }
    let Some(last_switch) = last_switch_at else {
        return Duration::ZERO;
    };
    Duration::from_millis(settle_ms).saturating_sub(last_switch.elapsed())
}

async fn ble_input_switch_exchange_with_retry<T, F>(
    ble: &dyn mm3a_transport::BleTransport,
    pdu: &[u8],
    operation: &'static str,
    timing: ControllerTiming,
    mut decode: F,
) -> Result<T, CoreError>
where
    F: FnMut(&[u8]) -> Result<T, ProtocolError>,
{
    let timeout_ms = ble_input_switch_read_timeout_ms(timing);
    let max_retries = BLE_INPUT_SWITCH_RETRY_BACKOFFS_MS.len();

    for attempt in 0..=max_retries {
        if !ble.is_connected() {
            return Err(CoreError::Transport(TransportError::Disconnected));
        }
        record_user_control_op();
        let retryable_err = if let Some(rsp) = ble_gaia_exchange_locked(ble, pdu, timeout_ms)
            .await
            .map_err(|err| err.with_transport_channel(TransportChannel::Ble))?
        {
            match decode(&rsp) {
                Ok(value) => return Ok(value),
                Err(err @ ProtocolError::GaiaOperationInProgress { .. }) => CoreError::from(err),
                Err(err) => return Err(err.into()),
            }
        } else {
            if !ble.is_connected() {
                return Err(CoreError::Transport(TransportError::Disconnected));
            }
            CoreError::BleResponseTimeout {
                operation,
                timeout_ms,
            }
        };

        if attempt >= max_retries {
            return Err(retryable_err);
        }
        if !ble.is_connected() {
            return Err(CoreError::Transport(TransportError::Disconnected));
        }
        let delay_ms = ble_input_switch_retry_delay_ms(timing, attempt);
        if delay_ms > 0 {
            record_user_control_op();
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            record_user_control_op();
        }
    }

    Err(CoreError::BleResponseTimeout {
        operation,
        timeout_ms,
    })
}

pub(crate) async fn set_lr_reverse_with_persistence_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    reversed: bool,
    persistence: PersistenceMode,
) -> Result<(), CoreError> {
    let track_policy = switch_persistence_policy_for_track(SwitchFeature::LrReverse, caps.track);
    if !track_policy.supports(persistence) {
        let (feature, required) = match persistence {
            PersistenceMode::Persistent => ("lr_reverse_persistent", FirmwareTrack::V2Lite),
            PersistenceMode::Temporary => ("lr_reverse_temporary", FirmwareTrack::V2Full),
        };
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature,
            required,
            current: caps.track,
        });
    }
    let resolved = track_policy.resolve(Some(persistence))?;
    if caps.supports_hid_lr_reverse
        && let Some(hid) = state.hid.as_deref()
    {
        let frame = hid::encode_lr_reverse_write_with_persistence(reversed, resolved)?;
        hid_write_locked(hid, &frame)
            .await
            .map_err(|err| err.with_transport_channel(TransportChannel::Hid))?;
        // HID 0x30 会触发双 ACM8625S I2C 寄存器重刷，读回必须使用专用长超时（>= 1,200 ms）。
        let timeout_ms = hid_i2c_reinit_timeout_ms(timing);
        let read_req = hid::encode_hid_read(HidCommand::LrReverse, &[])?;
        let rsp = hid_exchange_locked(hid, &read_req, timeout_ms)
            .await
            .map_err(|err| err.with_transport_channel(TransportChannel::Hid))?
            .ok_or(CoreError::Transport(TransportError::Timeout { timeout_ms }))?;
        let actual = hid::decode_lr_reverse_v2_response(&rsp)?;
        if actual != reversed {
            return Err(CoreError::ReadbackVerificationFailed {
                field: "HID 0x30 LR_REVERSE",
                expected: reversed.to_string(),
                actual: actual.to_string(),
            });
        }
        return Ok(());
    }

    let ble = state.ble.as_deref().ok_or(CoreError::BleNotConnected)?;
    // 固件真相源（module_b_shared.S::v2_gaia_f30_lr_hook）：v2 纯 BLE GAIA F30 硬编码 persist=1 写 NVRAM，
    // 不存在临时 L/R 反转原语，严禁静默落入持久写盘；原厂 1.2.5 的 F30 仅写 RAM 0x4E551（Temporary）。
    if caps.track != FirmwareTrack::Stock125 && resolved == PersistenceMode::Temporary {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "lr_reverse_temporary (纯 BLE GAIA F30 仅支持持久模式，临时模式需 USB HID 0x30)",
            required: FirmwareTrack::V2Full,
            current: caps.track,
        });
    }
    let pdu = gaia::f30_set_lr_reverse(reversed);
    // F30 SET 会触发双 ACM8625S 1,845 对 I2C 寄存器重刷，物理耗时常超过 250 ms。
    let timeout_ms = ble_i2c_reinit_timeout_ms(timing);
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await
        .map_err(|err| err.with_transport_channel(TransportChannel::Ble))?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F30 LR_REVERSE",
            timeout_ms,
        })?;
    let actual = gaia::decode_f30_lr_reverse_response(&rsp)?;
    if actual != reversed {
        return Err(CoreError::ReadbackVerificationFailed {
            field: "GAIA F30 LR_REVERSE",
            expected: reversed.to_string(),
            actual: actual.to_string(),
        });
    }
    Ok(())
}

pub(crate) async fn set_lr_reverse_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    reversed: bool,
) -> Result<(), CoreError> {
    set_lr_reverse_with_persistence_locked(
        state,
        caps,
        timing,
        reversed,
        switch_persistence_policy_for_track(SwitchFeature::LrReverse, caps.track).default_mode(),
    )
    .await
}

/// 纯 BLE 首次切至 USB DAC 前，在 `v2-full+` 上以 `Temporary` 模式武装 RAM `V2_FLAG_USB_KEEPALIVE`。
async fn ensure_ble_usb_keepalive_ram_armed_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<(), CoreError> {
    if state.hid.is_some() || !caps.supports_ble_gaia_f31 || state.usb_keepalive_ram_armed {
        return Ok(());
    }
    let Some(ble) = state.ble.as_deref() else {
        return Err(CoreError::BleNotConnected);
    };
    let boot_cfg = ble_input_switch_exchange_with_retry(
        ble,
        &gaia::f31_get_boot_config(),
        "GAIA F31 op 0x08 BOOT_CONFIG",
        timing,
        gaia::decode_f31_boot_config_response,
    )
    .await?;
    if !boot_cfg.usb_keepalive_enabled() {
        let arm_pdu = gaia::f31_set_boot_config_with_persistence(
            boot_cfg.boot_default_source,
            V2_FLAG_USB_KEEPALIVE,
            V2_FLAG_USB_KEEPALIVE,
            PersistenceMode::Temporary,
        )?;
        let _ = ble_input_switch_exchange_with_retry(
            ble,
            &arm_pdu,
            "GAIA F31 op 0x09 BOOT_CONFIG",
            timing,
            gaia::decode_f31_boot_config_response,
        )
        .await?;
    }
    state.usb_keepalive_ram_armed = true;
    Ok(())
}

/// 在持有单拥有者会话锁期间执行一次输入源切换：
/// - 返回 `Ok(None)` 表示切换已完成；
/// - 返回 `Ok(Some(remaining))` 表示 BLE 切源冷却尚未结束，调用方应先释放会话锁在锁外完成等待后再重入。
pub(crate) async fn set_input_source_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    source: InputSource,
    allow_yield_for_cooldown: bool,
) -> Result<Option<Duration>, CoreError> {
    if state.hid.is_none() && state.ble.is_none() {
        return Err(CoreError::NoTransportConnected);
    }
    if caps.supports_hid_input_switch
        && let Some(hid) = state.hid.as_deref()
    {
        let frame = hid::encode_input_source_write(source)?;
        match hid_write_locked(hid, &frame).await {
            Ok(()) => {
                // BT8961B 退出 USB（MODE 6 -> 非 USB）时 func_usbdev_exit 会立即物理断开 USB 控制器，
                // 主动卸载即将失效的 HID 句柄以防下一次快速连切继续写向死句柄。
                if source != InputSource::Usb {
                    state.hid = None;
                    state
                        .hid_vu_v21_support
                        .store(HID_VU_V21_UNKNOWN, Ordering::Release);
                }
                record_input_switch_op();
                return Ok(None);
            }
            Err(err) => {
                let recoverable_hid_err = matches!(
                    err,
                    CoreError::Transport(TransportError::Io { .. } | TransportError::Disconnected)
                );
                let has_healthy_ble = caps.supports_ble_gaia_f23
                    && state.ble.as_ref().is_some_and(|ble| ble.is_connected());
                if recoverable_hid_err && has_healthy_ble {
                    tracing::warn!(
                        ?source,
                        error = %err,
                        "USB HID 切源写入失败，仅卸载失效 HID 句柄并在当次调用内透明回落至 BLE GAIA F23"
                    );
                    state.hid = None;
                    state
                        .hid_vu_v21_support
                        .store(HID_VU_V21_UNKNOWN, Ordering::Release);
                } else {
                    return Err(err.with_transport_channel(TransportChannel::Hid));
                }
            }
        }
    }
    if caps.supports_ble_gaia_f23 && state.ble.is_some() {
        let remaining = ble_input_switch_cooldown_remaining(
            timing,
            state.last_ble_input_switch_at,
            state.last_ble_input_switch_target,
        );
        if !remaining.is_zero() {
            if allow_yield_for_cooldown {
                return Ok(Some(remaining));
            }
            record_user_control_op();
            tokio::time::sleep(remaining).await;
            record_user_control_op();
        }
        if source == InputSource::Usb {
            ensure_ble_usb_keepalive_ram_armed_locked(state, caps, timing).await?;
        }
        let Some(ble) = state.ble.as_deref() else {
            return Err(CoreError::BleNotConnected);
        };
        let pdu = gaia::f23_set_input_source(source);
        ble_input_switch_exchange_with_retry(
            ble,
            &pdu,
            "GAIA F23 INPUT_SOURCE",
            timing,
            gaia::decode_f23_set_input_source_response,
        )
        .await?;
        state.last_ble_input_switch_at = Some(Instant::now());
        state.last_ble_input_switch_target = Some(source);
        // 切源完成后激活 >= 2,000 ms 后台轮询静默保护窗，防止后台快照/VU 刷新灌满固件 4 槽 RX 队列。
        record_input_switch_op();
        return Ok(None);
    }
    Err(CoreError::UnsupportedByFirmwareTrack {
        feature: "input_source",
        required: FirmwareTrack::V2Lite,
        current: caps.track,
    })
}

pub(crate) async fn read_lr_balance_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<(f32, f32), CoreError> {
    require_v2_full_capability(caps, "lr_balance")?;
    if let Some(hid) = state.hid.as_deref() {
        let req = hid::encode_lr_balance_read()?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await
            .map_err(|err| err.with_transport_channel(TransportChannel::Hid))?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        return Ok(hid::decode_lr_balance_response(&rsp)?);
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    let timeout_ms = ble_mandatory_read_timeout_ms(timing.hid_read_timeout_ms);
    let req = gaia::f31_get_lr_balance();
    let rsp = ble_gaia_exchange_locked(ble, &req, timeout_ms)
        .await
        .map_err(|err| err.with_transport_channel(TransportChannel::Ble))?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0F LR_BALANCE",
            timeout_ms,
        })?;
    Ok(gaia::decode_f31_lr_balance_response(&rsp)?)
}

pub(crate) async fn set_lr_balance_with_persistence_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    left_db: f32,
    right_db: f32,
    persistence: PersistenceMode,
) -> Result<(f32, f32), CoreError> {
    require_v2_full_capability(caps, "lr_balance")?;
    let resolved =
        switch_persistence_policy(SwitchFeature::LrBalance).resolve(Some(persistence))?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_lr_balance_write_with_persistence(left_db, right_db, resolved)?;
        hid_write_locked(hid, &frame)
            .await
            .map_err(|err| err.with_transport_channel(TransportChannel::Hid))?;
        // HID 0x3D sub 1 会经 I2C 重写双片 ACM8625S 衰减寄存器，使用专用长超时。
        let timeout_ms = hid_i2c_reinit_timeout_ms(timing);
        let req = hid::encode_lr_balance_read()?;
        let rsp = hid_exchange_locked(hid, &req, timeout_ms)
            .await
            .map_err(|err| err.with_transport_channel(TransportChannel::Hid))?
            .ok_or(CoreError::Transport(TransportError::Timeout { timeout_ms }))?;
        return Ok(hid::decode_lr_balance_response(&rsp)?);
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    // F31 op 0x0F LR_BALANCE 写后会经 I2C 重写双片 ACM8625S 衰减寄存器，配置专用长超时。
    let timeout_ms = ble_i2c_reinit_timeout_ms(timing);
    let pdu = gaia::f31_set_lr_balance_with_persistence(left_db, right_db, resolved)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await
        .map_err(|err| err.with_transport_channel(TransportChannel::Ble))?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0F LR_BALANCE",
            timeout_ms,
        })?;
    Ok(gaia::decode_f31_lr_balance_response(&rsp)?)
}

pub(crate) async fn set_mono_downmix_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    enabled: bool,
) -> Result<bool, CoreError> {
    require_v2_full_capability(caps, "mono_downmix")?;
    if let Some(hid) = state.hid.as_deref() {
        let frame = hid::encode_mono_downmix_write(enabled)?;
        hid_write_locked(hid, &frame)
            .await
            .map_err(|err| err.with_transport_channel(TransportChannel::Hid))?;
        // HID 0x3D sub 2 会触发双 ACM8625S I2C 重初始化，读回必须使用专用长超时（>= 1,200 ms）。
        let timeout_ms = hid_i2c_reinit_timeout_ms(timing);
        let req = hid::encode_mono_downmix_read()?;
        let rsp = hid_exchange_locked(hid, &req, timeout_ms)
            .await
            .map_err(|err| err.with_transport_channel(TransportChannel::Hid))?
            .ok_or(CoreError::Transport(TransportError::Timeout { timeout_ms }))?;
        let actual = hid::decode_mono_downmix_response(&rsp)?;
        if actual != enabled {
            return Err(CoreError::ReadbackVerificationFailed {
                field: "HID 0x3D MONO_DOWNMIX",
                expected: enabled.to_string(),
                actual: actual.to_string(),
            });
        }
        return Ok(actual);
    }
    let ble = state
        .ble
        .as_deref()
        .ok_or(CoreError::NoTransportConnected)?;
    // 关闭单声道下混会触发 v2_acm_reinit_with_bal 重刷双片 ACM8625S 全部 1,845 对 I2C 寄存器。
    let timeout_ms = ble_i2c_reinit_timeout_ms(timing);
    let pdu = gaia::f31_set_mono_downmix(enabled)?;
    let rsp = ble_gaia_exchange_locked(ble, &pdu, timeout_ms)
        .await
        .map_err(|err| err.with_transport_channel(TransportChannel::Ble))?
        .ok_or(CoreError::BleResponseTimeout {
            operation: "GAIA F31 op 0x0F MONO_DOWNMIX",
            timeout_ms,
        })?;
    let actual = gaia::decode_f31_mono_downmix_response(&rsp)?;
    if actual != enabled {
        return Err(CoreError::ReadbackVerificationFailed {
            field: "GAIA F31 op 0x0F MONO_DOWNMIX",
            expected: enabled.to_string(),
            actual: actual.to_string(),
        });
    }
    Ok(actual)
}
