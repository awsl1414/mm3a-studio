//! `v2-debug` 专有 ACM8625S I2C 寄存器读写、调试代理武装与 RAM 快照 DTO 组装。

#[cfg(any(desktop, test))]
use std::collections::BTreeMap;
#[cfg(any(desktop, test))]
use std::fmt::Write as _;
#[cfg(any(desktop, test))]
use std::sync::Arc;
#[cfg(any(desktop, test))]
use std::sync::atomic::Ordering;

#[cfg(any(desktop, test))]
use mm3a_core::session::record_user_control_op;
#[cfg(any(desktop, test))]
use mm3a_core::{
    AcmI2cReadRequest, AcmI2cWriteRequest, CoreError, Mm3aController, RamSnapshotEntry,
    RamSnapshotRegion,
};
#[cfg(any(desktop, test))]
use mm3a_protocol::{DebugRingLog, FirmwareTrack, V2_NVRAM_CRC_OFFSET, V2NvramConfig};
#[cfg(any(desktop, test))]
use serde_json::{Value, json};

#[cfg(any(desktop, test))]
use crate::bridge::{
    current_iso8601_utc, format_acm_register_snapshot, validate_acm_single_read,
    validate_acm_single_write,
};
#[cfg(any(desktop, test))]
use crate::dto::{DebugRamSnapshotDto, DebugRingEventDto, I2cRegisterSnapshotDto};
#[cfg(any(desktop, test))]
use crate::error::CommandError;
#[cfg(any(desktop, test))]
use crate::services::backend_router::ActiveBackend;
#[cfg(any(desktop, test))]
use crate::snapshot::{StudioSnapshotDto, StudioState};

#[cfg(any(desktop, test))]
fn summary_u8(summary: Option<&Value>, key: &str) -> Option<u8> {
    summary?
        .get(key)?
        .as_u64()
        .and_then(|v| u8::try_from(v).ok())
}

#[cfg(any(desktop, test))]
fn summary_u16(summary: Option<&Value>, key: &str) -> Option<u16> {
    summary?
        .get(key)?
        .as_u64()
        .and_then(|v| u16::try_from(v).ok())
}

#[cfg(any(desktop, test))]
fn summary_u32(summary: Option<&Value>, key: &str) -> Option<u32> {
    summary?
        .get(key)?
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
}

#[cfg(any(desktop, test))]
fn empty_i2c_read_error(addr: u8, page: u8, reg: u8) -> CommandError {
    CommandError::transport_io(
        format!(
            "读取 ACM8625S 寄存器 (chip=0x{addr:02X}, page=0x{page:02X}, reg=0x{reg:02X}) 返回空数据"
        ),
        Some(json!({
            "reason": "transport_io",
            "chipAddr": format!("0x{addr:02X}"),
            "page": format!("0x{page:02X}"),
            "reg": format!("0x{reg:02X}"),
        })),
    )
}

#[cfg(any(desktop, test))]
fn ensure_v2_debug_track(track: FirmwareTrack, feature: &'static str) -> Result<(), CommandError> {
    if track != FirmwareTrack::V2Debug {
        return Err(CommandError::unsupported_capability(
            feature,
            FirmwareTrack::V2Debug,
            track,
        ));
    }
    Ok(())
}

#[cfg(any(desktop, test))]
async fn ensure_controller_v2_debug(ctrl: &Arc<Mm3aController>) -> Result<(), CommandError> {
    let (has_hid, has_ble) = ctrl.transport_status().await;
    if !has_hid && !has_ble {
        return Err(CommandError::device_not_found(
            "未检测到已连接的 MOONDROP MM3A 设备（请连接 USB-C 或 BLE 后重试）",
            Some(json!({ "reason": "no_transport" })),
        ));
    }
    ensure_v2_debug_track(ctrl.capabilities().track, "debug_ram_snapshot")
}

#[cfg(any(desktop, test))]
fn resolve_nvram_page0(
    snap: &StudioSnapshotDto,
    ram_entries: Option<&[RamSnapshotEntry]>,
) -> Result<(String, u8, u8), CommandError> {
    // 存在真机实读时严检 V2CfgRam.raw_hex >= 16 B，绝不回退本地缓存伪造。
    if let Some(list) = ram_entries {
        let bytes = list
            .iter()
            .find(|e| e.region == RamSnapshotRegion::V2CfgRam)
            .and_then(|e| e.raw_hex.as_deref())
            .and_then(parse_compact_hex_bytes)
            .filter(|b| b.len() >= 16)
            .ok_or_else(|| {
                CommandError::protocol_error(
                    "固件调试 RAM 快照缺少合法的 16 字节 V2CfgRam.raw_hex，已拒绝以本地缓存替代",
                    Some(json!({
                        "reason": "protocol_error",
                        "field": "V2CfgRam.raw_hex",
                    })),
                )
            })?;
        let slice16 = &bytes[..16];
        return Ok((
            format_spaced_upper_hex(slice16),
            slice16[V2_NVRAM_CRC_OFFSET],
            slice16[3],
        ));
    }
    let nvram_cfg = V2NvramConfig {
        schema_ver: 1,
        flags: snap.boot_config.v2_flags,
        sleep_timeout_sec: snap.sleep.timeout_sec,
        led_brightness: snap.led.brightness,
        custom_rgb: [snap.led.r, snap.led.g, snap.led.b],
        boot_default_source: snap.boot_config.boot_default_source,
        reserved: [0; 4],
    };
    let encoded = nvram_cfg.encode()?;
    Ok((
        format_spaced_upper_hex(&encoded),
        encoded[V2_NVRAM_CRC_OFFSET],
        snap.boot_config.v2_flags,
    ))
}

#[cfg(any(desktop, test))]
type ParsedRingLog = (Option<u8>, Option<String>, Option<Vec<DebugRingEventDto>>);

#[cfg(any(desktop, test))]
fn parse_ring_log_section(ram_entries: Option<&[RamSnapshotEntry]>) -> ParsedRingLog {
    let ring_entry =
        ram_entries.and_then(|list| list.iter().find(|e| e.region == RamSnapshotRegion::RingLog));
    let raw_bytes = ring_entry
        .and_then(|e| e.raw_hex.as_deref())
        .and_then(parse_compact_hex_bytes);
    let head = ring_entry.and_then(|e| {
        summary_u8(Some(&e.summary), "ringHead")
            .or_else(|| raw_bytes.as_deref().and_then(|b| b.first().copied()))
    });
    let hex = raw_bytes.as_deref().map(format_spaced_upper_hex);
    let events = raw_bytes.as_deref().filter(|b| b.len() >= 6).map(|b| {
        let mut entries = [0_u8; 5];
        entries.copy_from_slice(&b[1..6]);
        DebugRingLog {
            head: head.unwrap_or(b[0]),
            entries,
        }
        .chronological_entries()
        .into_iter()
        .map(|(slot, raw_byte, evt)| DebugRingEventDto {
            slot: u8::try_from(slot).unwrap_or(0),
            raw_byte,
            raw_hex: format!("0x{raw_byte:02X}"),
            category: evt.category().to_owned(),
            name: evt.code_name().to_owned(),
        })
        .collect()
    });
    (head, hex, events)
}

#[cfg(any(desktop, test))]
fn collect_regions_raw_hex(
    ram_entries: Option<&[RamSnapshotEntry]>,
) -> Option<BTreeMap<String, String>> {
    let mut map = BTreeMap::new();
    for entry in ram_entries? {
        if let Some(raw_hex) = entry.raw_hex.as_deref()
            && let Some(bytes) = parse_compact_hex_bytes(raw_hex)
        {
            let key = match entry.region {
                RamSnapshotRegion::V2CfgRam => "v2_cfg_ram",
                RamSnapshotRegion::VuMeters => "vu_meters",
                RamSnapshotRegion::BtTelemetry => "bt_telemetry",
                RamSnapshotRegion::SysState => "sys_state",
                RamSnapshotRegion::RingLog => "ring_log",
            };
            map.insert(key.to_owned(), format_spaced_upper_hex(&bytes));
        }
    }
    (!map.is_empty()).then_some(map)
}

#[cfg(any(desktop, test))]
impl StudioState {
    fn preview_v2_debug_snapshot(
        &self,
        feature: &'static str,
        require_hid: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let snap = self.lock()?.clone();
        ensure_v2_debug_track(snap.firmware_track, feature)?;
        self.ensure_connected_for_local_write(&snap)?;
        if require_hid && !snap.can_control_off_timer {
            return Err(CommandError::from(CoreError::UnsupportedByFirmwareTrack {
                feature: "hid_debug_only",
                required: FirmwareTrack::V2Debug,
                current: snap.firmware_track,
            }));
        }
        Ok(snap)
    }

    pub async fn read_acm_i2c_register_async(
        &self,
        bus_address: &str,
        page: u8,
        reg: u8,
    ) -> Result<I2cRegisterSnapshotDto, CommandError> {
        self.ensure_not_ota_active("read_acm_i2c_register")?;
        let addr = validate_acm_single_read(bus_address, page, reg)?;
        tracing::info!(
            chip = format_args!("0x{addr:02X}"),
            page = format_args!("0x{page:02X}"),
            reg = format_args!("0x{reg:02X}"),
            "读取 ACM8625S I2C 寄存器"
        );
        let req = AcmI2cReadRequest {
            chip_addr: addr,
            page,
            reg,
            len: 1,
        };
        let record_entry = |val: u8| {
            let entry = format_acm_register_snapshot(addr, page, reg, val, false);
            self.cache_debug_register(entry.clone());
            entry
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => match daemon.debug_acm_i2c_read(req).await {
                Ok(res) => {
                    self.set_daemon_reachable(true);
                    let val = res
                        .data
                        .first()
                        .copied()
                        .ok_or_else(|| empty_i2c_read_error(addr, page, reg))?;
                    return Ok(record_entry(val));
                }
                Err(err) => {
                    if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                        let res = ctrl.debug_acm_i2c_read(req).await?;
                        let val = res
                            .data
                            .first()
                            .copied()
                            .ok_or_else(|| empty_i2c_read_error(addr, page, reg))?;
                        return Ok(record_entry(val));
                    }
                    return Err(err.into());
                }
            },
            ActiveBackend::Controller(ctrl) => {
                let res = ctrl.debug_acm_i2c_read(req).await?;
                let val = res
                    .data
                    .first()
                    .copied()
                    .ok_or_else(|| empty_i2c_read_error(addr, page, reg))?;
                return Ok(record_entry(val));
            }
            ActiveBackend::Preview | ActiveBackend::None => {}
        }

        let _snap = self.preview_v2_debug_snapshot("acm_i2c_debug", false)?;
        let (bus_hex, page_hex, reg_hex) = (
            format!("0x{addr:02X}"),
            Some(format!("0x{page:02X}")),
            format!("0x{reg:02X}"),
        );
        if let Ok(regs) = self.debug_registers.lock()
            && let Some(found) = regs.iter().find(|r| {
                r.bus_address == bus_hex && r.page_hex == page_hex && r.reg_hex == reg_hex
            })
        {
            return Ok(found.clone());
        }
        Ok(record_entry(0x00))
    }

    pub async fn get_debug_agent_armed_async(&self) -> Result<bool, CommandError> {
        self.ensure_not_ota_active("get_debug_agent_armed")?;
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let snap = self.lock()?.clone();
                if snap.connected {
                    ensure_v2_debug_track(snap.firmware_track, "debug_ram_snapshot")?;
                }
                match daemon.debug_agent_status().await {
                    Ok(status) => {
                        self.set_daemon_reachable(true);
                        return Ok(status.armed);
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ensure_controller_v2_debug(&ctrl).await?;
                            return Ok(ctrl.debug_agent_status().await?.armed);
                        }
                        return Err(err.into());
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ensure_controller_v2_debug(&ctrl).await?;
                return Ok(ctrl.debug_agent_status().await?.armed);
            }
            ActiveBackend::Preview | ActiveBackend::None => {}
        }
        let _snap = self.preview_v2_debug_snapshot("debug_ram_snapshot", true)?;
        Ok(self.preview_debug_agent_armed.load(Ordering::Acquire))
    }

    pub async fn set_debug_agent_armed_async(&self, armed: bool) -> Result<bool, CommandError> {
        self.ensure_not_ota_active("set_debug_agent_armed")?;
        tracing::info!(armed, "切换调试代理武装状态");
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let snap = self.lock()?.clone();
                if snap.connected {
                    ensure_v2_debug_track(snap.firmware_track, "debug_ram_snapshot")?;
                }
                match daemon.debug_agent_arm(armed, None).await {
                    Ok((_, status)) => {
                        self.set_daemon_reachable(true);
                        return Ok(status.armed);
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ensure_controller_v2_debug(&ctrl).await?;
                            return Ok(ctrl.debug_agent_arm(armed).await?.armed);
                        }
                        return Err(err.into());
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ensure_controller_v2_debug(&ctrl).await?;
                return Ok(ctrl.debug_agent_arm(armed).await?.armed);
            }
            ActiveBackend::Preview | ActiveBackend::None => {}
        }
        let _snap = self.preview_v2_debug_snapshot("debug_ram_snapshot", true)?;
        self.preview_debug_agent_armed
            .store(armed, Ordering::Release);
        Ok(armed)
    }

    pub async fn write_acm_i2c_register_async(
        &self,
        bus_address: &str,
        page: u8,
        reg: u8,
        value: u8,
    ) -> Result<I2cRegisterSnapshotDto, CommandError> {
        self.ensure_not_ota_active("write_acm_i2c_register")?;
        let addr = validate_acm_single_write(bus_address, page, reg, value)?;
        tracing::info!(
            chip = format_args!("0x{addr:02X}"),
            page = format_args!("0x{page:02X}"),
            reg = format_args!("0x{reg:02X}"),
            value = format_args!("0x{value:02X}"),
            "写入 ACM8625S I2C 寄存器"
        );
        record_user_control_op();
        let req = AcmI2cWriteRequest {
            chip_addr: addr,
            page,
            reg,
            data: vec![value],
            acknowledge_crossover_guard: true,
        };
        let record_entry = || {
            let entry = format_acm_register_snapshot(addr, page, reg, value, true);
            self.cache_debug_register(entry.clone());
            entry
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => match daemon.debug_acm_i2c_write(&req, None).await {
                Ok(_) => {
                    self.set_daemon_reachable(true);
                    return Ok(record_entry());
                }
                Err(err) => {
                    if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                        ctrl.debug_acm_i2c_write(&req).await?;
                        return Ok(record_entry());
                    }
                    return Err(err.into());
                }
            },
            ActiveBackend::Controller(ctrl) => {
                ctrl.debug_acm_i2c_write(&req).await?;
                return Ok(record_entry());
            }
            ActiveBackend::Preview | ActiveBackend::None => {}
        }
        let _snap = self.preview_v2_debug_snapshot("acm_i2c_debug", false)?;
        Ok(record_entry())
    }

    pub async fn read_debug_ram_snapshot_async(&self) -> Result<DebugRamSnapshotDto, CommandError> {
        self.ensure_not_ota_active("read_debug_ram_snapshot")?;
        let read_on_ctrl = |ctrl: Arc<Mm3aController>| async move {
            ensure_controller_v2_debug(&ctrl).await?;
            let ram = ctrl.debug_ram_snapshot(&RamSnapshotRegion::ALL).await?;
            let armed = ctrl.debug_agent_status().await.ok().map(|s| s.armed);
            let snap = self.lock()?.clone();
            self.build_debug_ram_dto_with_arm(&snap, Some(&ram.regions), armed)
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let snap = self.lock()?.clone();
                if snap.connected {
                    ensure_v2_debug_track(snap.firmware_track, "debug_ram_snapshot")?;
                }
                match daemon.debug_ram_snapshot(&RamSnapshotRegion::ALL).await {
                    Ok(ram) => {
                        self.set_daemon_reachable(true);
                        let armed = daemon.debug_agent_status().await.ok().map(|s| s.armed);
                        return self.build_debug_ram_dto_with_arm(&snap, Some(&ram.regions), armed);
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            return read_on_ctrl(ctrl).await;
                        }
                        return Err(err.into());
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => return read_on_ctrl(ctrl).await,
            ActiveBackend::Preview | ActiveBackend::None => {}
        }
        let snap = self.preview_v2_debug_snapshot("debug_ram_snapshot", false)?;
        let preview_armed = self.preview_debug_agent_armed.load(Ordering::Acquire);
        self.build_debug_ram_dto_with_arm(&snap, None, Some(preview_armed))
    }

    fn cache_debug_register(&self, entry: I2cRegisterSnapshotDto) {
        if let Ok(mut regs) = self.debug_registers.lock() {
            if let Some(existing) = regs.iter_mut().find(|r| {
                r.bus_address == entry.bus_address
                    && r.page_hex == entry.page_hex
                    && r.reg_hex == entry.reg_hex
            }) {
                *existing = entry;
            } else {
                regs.insert(0, entry);
            }
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn build_debug_ram_dto(
        &self,
        snap: &StudioSnapshotDto,
        ram_entries: Option<&[RamSnapshotEntry]>,
    ) -> Result<DebugRamSnapshotDto, CommandError> {
        self.build_debug_ram_dto_with_arm(snap, ram_entries, None)
    }

    pub(crate) fn build_debug_ram_dto_with_arm(
        &self,
        snap: &StudioSnapshotDto,
        ram_entries: Option<&[RamSnapshotEntry]>,
        debug_agent_armed: Option<bool>,
    ) -> Result<DebugRamSnapshotDto, CommandError> {
        let (nvram_page0_hex, crc8_byte, v2_flags_byte) = resolve_nvram_page0(snap, ram_entries)?;
        let (ring_log_head, ring_log_hex, ring_log_events) = parse_ring_log_section(ram_entries);
        let regions_raw_hex = collect_regions_raw_hex(ram_entries);
        let bt = ram_entries
            .and_then(|l| {
                l.iter()
                    .find(|e| e.region == RamSnapshotRegion::BtTelemetry)
            })
            .map(|e| &e.summary);
        let sys = ram_entries
            .and_then(|l| l.iter().find(|e| e.region == RamSnapshotRegion::SysState))
            .map(|e| &e.summary);
        let registers = self
            .debug_registers
            .lock()
            .map_or_else(|_| Vec::new(), |g| g.clone());

        let live_source_code = sys
            .and_then(|s| s.get("source"))
            .and_then(|v| serde_json::from_value::<mm3a_protocol::InputSource>(v.clone()).ok())
            .map_or_else(
                || snap.input_source.as_u8(),
                mm3a_protocol::InputSource::as_u8,
            );

        Ok(DebugRamSnapshotDto {
            captured_at: current_iso8601_utc(),
            firmware_track: snap.firmware_track,
            nvram_page0_hex,
            v2_cfg_crc8_hex: format!("0x{crc8_byte:02X}"),
            v2_flags_hex: format!("0x{v2_flags_byte:02X}"),
            active_source_code: live_source_code,
            bt_state_code: summary_u8(bt, "btState").or_else(|| snap.vu.and_then(|v| v.bt_state)),
            bt_codec_code: summary_u8(bt, "btCodec").or_else(|| snap.vu.and_then(|v| v.bt_codec)),
            bt_latency_ms: summary_u16(bt, "btLatencyMs")
                .or_else(|| snap.vu.and_then(|v| v.bt_latency_ms)),
            bt_link_count: summary_u8(bt, "btLinkCount")
                .or_else(|| snap.vu.and_then(|v| v.bt_link_count)),
            sample_rate_hz: summary_u32(sys, "sampleRateHz").or(Some(snap.stream.sample_rate_hz)),
            registers,
            ring_log_head,
            ring_log_hex,
            ring_log_events,
            regions_raw_hex,
            debug_agent_armed,
        })
    }
}

#[cfg(any(desktop, test))]
fn parse_compact_hex_bytes(hex: &str) -> Option<Vec<u8>> {
    let cleaned: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() || !cleaned.len().is_multiple_of(2) {
        return None;
    }
    (0..cleaned.len())
        .step_by(2)
        .map(|idx| u8::from_str_radix(&cleaned[idx..idx + 2], 16).ok())
        .collect()
}

#[cfg(any(desktop, test))]
fn format_spaced_upper_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3);
    for (idx, byte) in bytes.iter().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        let _ = write!(&mut out, "{byte:02X}");
    }
    out
}
