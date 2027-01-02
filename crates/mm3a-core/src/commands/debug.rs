//! `v2-debug` 免拆机调试台命令：HID 调试代理武装/环日志/RAM Peek、受控 `ACM8625S` I2C 与 RAM 诊断快照。

use std::fmt::Write as _;

use mm3a_protocol::constants::{
    HID_CMD_BT_CLEAR_POWEROFF, HID_CMD_FORBIDDEN_USB_OTA, HID_DEBUG_AGENT_PEEK_MAX_LEN,
    HID_DEBUG_AGENT_RING_LOG_LEN, HID_OP_READ, HID_OP_WRITE, HID_REPORT_LEN, V2_DBG_EVT_I2C_BLOCK,
    V2_DBG_EVT_I2C_NACK, V2_DBG_EVT_I2C_WRITE,
};
use mm3a_protocol::{
    DebugAgentStatus, DebugCommand, DebugRingLog, DeviceCapabilities, DeviceSnapshot,
    FirmwareTrack, HidCommand, ProtocolError, StereoVuTelemetry, hid,
};
use mm3a_transport::{HidTransport, TransportError};
use serde_json::{Value, json};

use super::require_hid_for_debug;
use super::snapshot::{read_v2_snapshot_locked, read_vu_telemetry_locked};
use crate::debug_guard::{
    AcmI2cReadRequest, AcmI2cReadResult, AcmI2cWriteRequest, AcmI2cWriteResult,
    HID_DEBUG_SUBOP_ACM_I2C_READ, HID_DEBUG_SUBOP_ACM_I2C_WRITE, RamSnapshotEntry,
    RamSnapshotRegion, RamSnapshotResult, normalize_ram_snapshot_regions, validate_acm_i2c_read,
    validate_acm_i2c_write_request,
};
use crate::error::CoreError;
use crate::session::{ControllerTiming, SessionState, hid_exchange_locked, hid_write_locked};

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn validate_raw_hid_debug_command(
    caps: &DeviceCapabilities,
    op: u8,
    cmd: u8,
) -> Result<(), CoreError> {
    if op == HID_OP_READ {
        return Ok(());
    }
    if caps.track != FirmwareTrack::V2Debug {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature: "debug_raw_hid_write",
            required: FirmwareTrack::V2Debug,
            current: caps.track,
        });
    }
    let blocked_reason = if cmd == HID_CMD_FORBIDDEN_USB_OTA {
        Some("单 Bank XCOD 擦写期存在硬砖风险，永久禁止 HID 0x3A（勘误 E-15）")
    } else if cmd == HID_CMD_BT_CLEAR_POWEROFF {
        Some("HID 0x05 会清空蓝牙配对表并立即关机（勘误 E-11），请走专用确认入口")
    } else if cmd == HidCommand::PreGain.as_u8() {
        Some("禁止经 RawHid 写入 HID 0x23 PRE_GAIN，避免绕过 ADR-002 防磨损与 E-07 正增益禁令")
    } else if cmd == HidCommand::AcousticCalib.as_u8() {
        Some("禁止经 RawHid 写入 HID 0x3D，避免绕过 ACM8625S 分频/相位/DRC 安全护栏")
    } else if cmd == HidCommand::DebugAgent.as_u8() {
        Some("禁止经 RawHid 写入 HID 0x3E，请走强类型调试代理接口")
    } else if cmd == HidCommand::EqSaveFlash.as_u8() || cmd == HidCommand::OffsetSaveFlash.as_u8() {
        Some("禁止经 RawHid 直接触发 Flash 提交命令 0x01/0x04")
    } else if cmd == HidCommand::PeqBand.as_u8()
        || cmd == HidCommand::BootConfig.as_u8()
        || cmd == HidCommand::BtControl.as_u8()
        || cmd == HidCommand::PowerOff.as_u8()
    {
        Some("禁止经 RawHid 直接写入受控业务/电源命令，请走强类型安全入口")
    } else {
        None
    };
    if let Some(reason) = blocked_reason {
        return Err(CoreError::Protocol(ProtocolError::ForbiddenCommand {
            cmd,
            reason,
        }));
    }
    Ok(())
}

pub(crate) async fn execute_debug_hid_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    cmd: &DebugCommand,
) -> Result<Option<[u8; HID_REPORT_LEN]>, CoreError> {
    if let DebugCommand::RawHid {
        op, cmd: raw_cmd, ..
    } = cmd
    {
        validate_raw_hid_debug_command(caps, *op, *raw_cmd)?;
    }
    let frame = hid::encode_debug_hid_command(cmd)?;
    let hid = state.hid.as_deref().ok_or(CoreError::HidNotConnected)?;
    let rsp = hid_exchange_locked(hid, &frame, timing.hid_read_timeout_ms).await?;
    match cmd {
        DebugCommand::ClearBtPairAndPowerOff { confirmed: true } => {
            state.reset_volatile_bt_session_state();
        }
        DebugCommand::RawHid { op, .. } if *op == HID_OP_WRITE => {
            state.invalidate_ble_static_cache();
        }
        _ => {}
    }
    Ok(rsp)
}

fn require_v2_debug_capability(
    caps: &DeviceCapabilities,
    feature: &'static str,
) -> Result<(), CoreError> {
    if caps.track != FirmwareTrack::V2Debug {
        return Err(CoreError::UnsupportedByFirmwareTrack {
            feature,
            required: FirmwareTrack::V2Debug,
            current: caps.track,
        });
    }
    Ok(())
}

async fn read_debug_agent_status_hid(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
) -> Result<DebugAgentStatus, CoreError> {
    let req = hid::encode_debug_agent_arm_read()?;
    let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    Ok(hid::decode_debug_agent_arm_response(&rsp)?)
}

async fn ensure_debug_agent_armed_hid(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
) -> Result<DebugAgentStatus, CoreError> {
    let status = read_debug_agent_status_hid(hid, timing).await?;
    if status.armed {
        return Ok(status);
    }
    let arm_frame = hid::encode_debug_agent_arm_write(true)?;
    hid_write_locked(hid, &arm_frame).await?;
    let after = read_debug_agent_status_hid(hid, timing).await?;
    if !after.armed {
        return Err(CoreError::ReadbackVerificationFailed {
            field: "HID 0x3E DEBUG_AGENT_ARM",
            expected: "true".to_owned(),
            actual: "false".to_owned(),
        });
    }
    Ok(after)
}

pub(crate) async fn debug_agent_status_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<DebugAgentStatus, CoreError> {
    require_v2_debug_capability(caps, "debug_agent")?;
    let hid = require_hid_for_debug(state, caps)?;
    read_debug_agent_status_hid(hid, timing).await
}

pub(crate) async fn debug_agent_arm_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    armed: bool,
) -> Result<DebugAgentStatus, CoreError> {
    require_v2_debug_capability(caps, "debug_agent")?;
    let hid = require_hid_for_debug(state, caps)?;
    let frame = hid::encode_debug_agent_arm_write(armed)?;
    hid_write_locked(hid, &frame).await?;
    let status = read_debug_agent_status_hid(hid, timing).await?;
    if status.armed != armed {
        return Err(CoreError::ReadbackVerificationFailed {
            field: "HID 0x3E DEBUG_AGENT_ARM",
            expected: armed.to_string(),
            actual: status.armed.to_string(),
        });
    }
    Ok(status)
}

pub(crate) async fn debug_agent_ring_log_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
) -> Result<DebugRingLog, CoreError> {
    require_v2_debug_capability(caps, "debug_agent")?;
    let hid = require_hid_for_debug(state, caps)?;
    let req = hid::encode_debug_agent_ring_log_read()?;
    let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::debug_guard_violation(
            "HID 0x3E 调试代理处于休眠态（未武装）或读取环形日志无响应，请先经 HID 0x3E sub 0 武装",
        ))?;
    Ok(hid::decode_debug_agent_ring_log_response(&rsp)?)
}

pub(crate) async fn debug_agent_ram_peek_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    addr: u32,
    len: u8,
) -> Result<Vec<u8>, CoreError> {
    require_v2_debug_capability(caps, "debug_agent")?;
    let hid = require_hid_for_debug(state, caps)?;
    let req = hid::encode_debug_agent_ram_peek(addr, len)?;
    let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::debug_guard_violation(
            "HID 0x3E 调试代理处于休眠态（未武装）或地址被固件白名单拒绝",
        ))?;
    Ok(hid::decode_debug_agent_ram_peek_response(&rsp, len)?)
}

async fn peek_window_bytes_hid(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
    base_addr: u32,
    size_bytes: usize,
) -> Result<Vec<u8>, CoreError> {
    let mut out = Vec::with_capacity(size_bytes);
    let max_chunk = usize::from(HID_DEBUG_AGENT_PEEK_MAX_LEN);
    let mut offset = 0_usize;
    while offset < size_bytes {
        let remaining = size_bytes - offset;
        let chunk_len = remaining.min(max_chunk);
        #[allow(clippy::cast_possible_truncation)]
        let chunk_len_u8 = chunk_len as u8;
        #[allow(clippy::cast_possible_truncation)]
        let addr = base_addr.saturating_add(offset as u32);
        let req = hid::encode_debug_agent_ram_peek(addr, chunk_len_u8)?;
        let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
            .await?
            .ok_or(CoreError::Transport(TransportError::Timeout {
                timeout_ms: timing.hid_read_timeout_ms,
            }))?;
        let bytes = hid::decode_debug_agent_ram_peek_response(&rsp, chunk_len_u8)?;
        out.extend_from_slice(&bytes);
        offset += chunk_len;
    }
    Ok(out)
}

pub(crate) async fn debug_acm_i2c_read_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    req: AcmI2cReadRequest,
) -> Result<AcmI2cReadResult, CoreError> {
    require_v2_debug_capability(caps, "acm_i2c_debug")?;
    validate_acm_i2c_read(req.chip_addr, req.page, req.reg, usize::from(req.len))?;

    let hid = require_hid_for_debug(state, caps)?;
    // 先经 HID 0x3E sub 0 确认/激活调试代理武装。
    let _ = ensure_debug_agent_armed_hid(hid, timing).await?;

    let frame = hid::encode_hid_read(
        HidCommand::AcousticCalib,
        &[
            HID_DEBUG_SUBOP_ACM_I2C_READ,
            req.chip_addr,
            req.page,
            req.reg,
            req.len,
        ],
    )?;
    let rsp = hid_exchange_locked(hid, &frame, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    let expected_len = req.len.saturating_add(1);
    let parsed = hid::decode_hid_response_strict(
        &rsp,
        HID_OP_READ,
        HidCommand::AcousticCalib,
        expected_len,
    )?;
    let payload = parsed.payload();
    if payload.first().copied() != Some(HID_DEBUG_SUBOP_ACM_I2C_READ) {
        return Err(CoreError::invalid_input(
            "debug_acm_i2c_read",
            "固件返回的 ACM8625S I2C 读取子操作码不匹配",
        ));
    }
    Ok(AcmI2cReadResult {
        chip_addr: req.chip_addr,
        page: req.page,
        reg: req.reg,
        data: payload[1..].to_vec(),
    })
}

pub(crate) async fn debug_acm_i2c_write_locked(
    state: &SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    req: &AcmI2cWriteRequest,
) -> Result<AcmI2cWriteResult, CoreError> {
    require_v2_debug_capability(caps, "acm_i2c_debug")?;
    validate_acm_i2c_write_request(req)?;

    let hid = require_hid_for_debug(state, caps)?;
    // 先经 HID 0x3E sub 0 确认/激活调试代理武装，并记录写前环日志游标。
    let arm_status = ensure_debug_agent_armed_hid(hid, timing).await?;
    let head_before = arm_status.ring_head;

    let mut payload = Vec::with_capacity(5 + req.data.len());
    payload.push(HID_DEBUG_SUBOP_ACM_I2C_WRITE);
    payload.push(req.chip_addr);
    payload.push(req.page);
    payload.push(req.reg);
    #[allow(clippy::cast_possible_truncation)]
    payload.push(req.data.len() as u8);
    payload.extend_from_slice(&req.data);

    let frame = hid::encode_hid_write(HidCommand::AcousticCalib, &payload)?;
    hid_write_locked(hid, &frame).await?;

    // 写后闭环核验：读取 HID 0x3E sub 1 校验本次写入推进的环日志窗口内出现 0xD1 且无 0xDE/0xDF，
    // 兼容并发到达的 C15 EP0 事件（0xC1..0xC4/0xCE）排在 0xD1 之后，避免误报写失败。
    let ring_req = hid::encode_debug_agent_ring_log_read()?;
    let ring_rsp = hid_exchange_locked(hid, &ring_req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    let ring = hid::decode_debug_agent_ring_log_response(&ring_rsp)?;
    if ring.head == head_before {
        return Err(CoreError::debug_guard_violation(
            "ACM8625S I2C 写入未产生固件环日志记录（调试代理可能已被解除武装），拒绝上报成功",
        ));
    }
    let ring_len = HID_DEBUG_AGENT_RING_LOG_LEN;
    let start = usize::from(head_before) % ring_len;
    let end = usize::from(ring.head) % ring_len;
    let delta = (end + ring_len - start) % ring_len;
    let window_len = if delta == 0 { ring_len } else { delta };
    let mut saw_write = false;
    let mut saw_nack = false;
    let mut saw_block = false;
    for offset in 0..window_len {
        let slot = (start + offset) % ring_len;
        match ring.entries[slot] {
            V2_DBG_EVT_I2C_WRITE => saw_write = true,
            V2_DBG_EVT_I2C_NACK => saw_nack = true,
            V2_DBG_EVT_I2C_BLOCK => saw_block = true,
            _ => {}
        }
    }
    if saw_nack {
        return Err(CoreError::acm_i2c_nack(req.chip_addr, req.page, req.reg));
    }
    if saw_block {
        return Err(CoreError::debug_guard_violation(format!(
            "固件 C10 硬安全护栏拦截了 ACM8625S I2C 写入（环日志事件 0xDF，chip=0x{:02X}, page=0x{:02X}, reg=0x{:02X}）",
            req.chip_addr, req.page, req.reg
        )));
    }
    if saw_write {
        return Ok(AcmI2cWriteResult {
            chip_addr: req.chip_addr,
            page: req.page,
            reg: req.reg,
            bytes_written: req.data.len(),
            audited: true,
        });
    }
    let latest_idx = (end + ring_len - 1) % ring_len;
    Err(CoreError::ReadbackVerificationFailed {
        field: "HID 0x3E RING_LOG",
        expected: format!("0x{V2_DBG_EVT_I2C_WRITE:02X}"),
        actual: format!("0x{:02X}", ring.entries[latest_idx]),
    })
}

async fn read_ring_log_snapshot_hid(
    hid: &dyn HidTransport,
    timing: ControllerTiming,
) -> Result<(String, DebugRingLog), CoreError> {
    let req = hid::encode_debug_agent_ring_log_read()?;
    let rsp = hid_exchange_locked(hid, &req, timing.hid_read_timeout_ms)
        .await?
        .ok_or(CoreError::Transport(TransportError::Timeout {
            timeout_ms: timing.hid_read_timeout_ms,
        }))?;
    let ring = hid::decode_debug_agent_ring_log_response(&rsp)?;
    let mut raw = Vec::with_capacity(1 + ring.entries.len());
    raw.push(ring.head);
    raw.extend_from_slice(&ring.entries);
    Ok((bytes_to_hex(&raw), ring))
}

fn build_ram_snapshot_summary(
    region: RamSnapshotRegion,
    snapshot: &DeviceSnapshot,
    vu: &StereoVuTelemetry,
    multipoint_labs_enabled: bool,
    ring_log_opt: Option<DebugRingLog>,
) -> Value {
    match region {
        RamSnapshotRegion::V2CfgRam => json!({
            "autoSleepEnabled": snapshot.sleep.auto_sleep_enabled,
            "sleepTimeoutSec": snapshot.sleep.timeout_sec,
            "lrReverse": snapshot.lr_reverse,
            "ledMode": snapshot.led.effective_mode(),
            "ledBrightness": snapshot.led.brightness,
            "ledCustomRgbEnabled": snapshot.led.custom_rgb_enabled,
            "usbKeepaliveEnabled": snapshot.usb_keepalive_enabled,
        }),
        RamSnapshotRegion::SysState => json!({
            "source": snapshot.source,
            "internalMode": snapshot.internal_mode,
            "masterVolume": snapshot.master_volume,
            "muted": snapshot.muted,
            "eqPreset": snapshot.eq_preset,
            "preGainDb": snapshot.pre_gain_db,
            "sampleRateHz": snapshot.sample_rate_hz,
            "awake": snapshot.awake,
        }),
        RamSnapshotRegion::VuMeters => json!({
            "leftPeak": vu.left_peak,
            "rightPeak": vu.right_peak,
            "averagePeak": vu.average_peak,
            "clipping": vu.clipping,
            "sampleRateHz": vu.sample_rate_hz,
        }),
        RamSnapshotRegion::BtTelemetry => json!({
            "btState": vu.bt_state,
            "btCodec": vu.bt_codec,
            "btLatencyMs": vu.bt_latency_ms,
            "btGameMode": vu.bt_game_mode,
            "btLinkCount": vu.bt_link_count,
            "ldacHires": snapshot.ldac_hires,
            "multipointLabsEnabled": multipoint_labs_enabled,
        }),
        RamSnapshotRegion::RingLog => json!({
            "activeBootSlot": snapshot.active_boot_slot,
            "ledState": snapshot.led_state,
            "track": snapshot.track,
            "ringHead": ring_log_opt.map(|r| r.head),
            "ringEntriesHex": ring_log_opt.map(|r| bytes_to_hex(&r.entries)),
            "ringEvents": ring_log_opt.map(|r| {
                r.chronological_entries()
                    .into_iter()
                    .map(|(slot, raw, evt)| {
                        json!({
                            "slot": slot,
                            "rawByte": raw,
                            "rawHex": format!("0x{raw:02X}"),
                            "category": evt.category(),
                            "name": evt.code_name(),
                            "event": evt,
                        })
                    })
                    .collect::<Vec<_>>()
            }),
        }),
    }
}

pub(crate) async fn debug_ram_snapshot_locked(
    state: &mut SessionState,
    caps: &DeviceCapabilities,
    timing: ControllerTiming,
    regions: &[RamSnapshotRegion],
) -> Result<RamSnapshotResult, CoreError> {
    require_v2_debug_capability(caps, "debug_ram_snapshot")?;
    let _ = require_hid_for_debug(state, caps)?;

    let selected = normalize_ram_snapshot_regions(regions);
    let snapshot = read_v2_snapshot_locked(state, caps, timing, "v2-debug").await?;
    let vu = read_vu_telemetry_locked(state, caps, timing).await?;
    let hid = require_hid_for_debug(state, caps)?;

    let _ = ensure_debug_agent_armed_hid(hid, timing).await?;

    // 关键时序保护：若请求包含 RingLog，必须在任何 HID 0x3E sub 2 RAM peek 之前优先读取，
    // 防止 sub 2 自动推入的 0xE2 冲刷掉前序 5 B 环形日志，随后再按原请求顺序回填 entries。
    let pre_read_ring_log = if selected.contains(&RamSnapshotRegion::RingLog) {
        Some(read_ring_log_snapshot_hid(hid, timing).await?)
    } else {
        None
    };

    let mut entries = Vec::with_capacity(selected.len());
    for region in selected {
        let (base_addr, size_bytes) = region.memory_window();
        let (raw_hex, ring_log_opt) = if region == RamSnapshotRegion::RingLog {
            match pre_read_ring_log {
                Some((ref hex, ring)) => (Some(hex.clone()), Some(ring)),
                None => (None, None),
            }
        } else {
            let raw = peek_window_bytes_hid(hid, timing, base_addr, size_bytes).await?;
            (Some(bytes_to_hex(&raw)), None)
        };

        let summary = build_ram_snapshot_summary(
            region,
            &snapshot,
            &vu,
            state.multipoint_labs_enabled,
            ring_log_opt,
        );

        entries.push(RamSnapshotEntry {
            region,
            base_addr,
            size_bytes,
            summary,
            raw_hex,
        });
    }

    Ok(RamSnapshotResult {
        track: caps.track,
        regions: entries,
    })
}
