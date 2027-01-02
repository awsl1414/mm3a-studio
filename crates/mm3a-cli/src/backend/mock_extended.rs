//! `MockBackend` 的扩展配置（开机配置、一拖二 Labs、PEQ 频段下发）与 `v2-debug` 诊断代理仿真实现。

use mm3a_core::{
    AcmI2cReadRequest, AcmI2cWriteRequest, RamSnapshotRegion, validate_acm_i2c_read,
    validate_acm_i2c_write_request,
};
use mm3a_protocol::{
    BootConfig, DebugRingLog, EqPreset, InputSource, PeqBand, PersistenceMode,
    V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_PROMPT_TONE_MUTED, hid, recommended_pre_gain_db,
};
use serde_json::{Value, json};

use super::DeviceBackend;
use super::mock::MockBackend;
use super::transport_helpers::{bytes_to_hex, format_debug_ring_log};
use crate::error::CliError;

impl MockBackend {
    pub(super) fn set_boot_config_sync(
        &mut self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
        persistence: PersistenceMode,
    ) -> Result<BootConfig, CliError> {
        self.require_v2_full("boot_config")?;
        let effective_source =
            if boot_default_source.is_none() && (flags_mask & V2_FLAG_BOOT_SOURCE_OVERRIDE) == 0 {
                self.snapshot.boot_default_source
            } else {
                boot_default_source
            };
        let _ = hid::encode_boot_config_write_with_persistence(
            effective_source,
            flags_mask,
            flags_val,
            persistence,
        )?;
        self.v2_flags = (self.v2_flags & !flags_mask) | (flags_val & flags_mask);
        // 对齐真机 v2_apply_boot 行为：显式写入或清除开机默认源时同步更新覆盖标志。
        if effective_source.is_none() {
            self.v2_flags &= !V2_FLAG_BOOT_SOURCE_OVERRIDE;
            self.snapshot.boot_default_source = None;
        } else if (flags_mask & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0 {
            self.snapshot.boot_default_source =
                if (self.v2_flags & V2_FLAG_BOOT_SOURCE_OVERRIDE) != 0 {
                    effective_source
                } else {
                    None
                };
        }
        let prompt_tone_muted = (self.v2_flags & V2_FLAG_PROMPT_TONE_MUTED) != 0;
        self.snapshot.prompt_tone_muted = prompt_tone_muted;
        Ok(BootConfig {
            boot_default_source: self.snapshot.boot_default_source,
            v2_flags: self.v2_flags,
            prompt_tone_muted,
        })
    }

    pub(super) fn set_multipoint_labs_sync(
        &mut self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: PersistenceMode,
    ) -> Result<Value, CliError> {
        self.require_v2_full("multipoint_labs")?;
        if enabled && !acknowledge_labs_risk {
            return Err(CliError::invalid_args(
                "启用蓝牙一拖二 Labs 实验模式必须显式传入 --acknowledge-labs-risk",
                Some(json!({ "requiredFlag": "--acknowledge-labs-risk" })),
            ));
        }
        if enabled && !disable_ldac_automatically && self.snapshot.ldac_hires {
            return Err(CliError::unsupported_capability(
                "蓝牙一拖二 Labs 与 Sony LDAC 互斥，请移除 --keep-ldac 或先关闭 LDAC",
                Some(json!({ "reason": "multipoint_ldac_conflict" })),
            ));
        }
        // 与 mm3a-core 保持一致：启用一拖二时线协议强制携带 force_disable_ldac=true。
        let force_disable_ldac = enabled;
        let frame = hid::encode_bt_multipoint_labs_write_with_persistence(
            enabled,
            force_disable_ldac,
            persistence,
        )?;
        if enabled {
            self.snapshot.ldac_hires = false;
        }
        let ldac_disabled = !self.snapshot.ldac_hires;
        self.multipoint_labs_enabled = enabled;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "enabled": enabled,
            "ldacDisabled": ldac_disabled,
            "persistence": persistence,
            "transportFrameHex": bytes_to_hex(&frame[..8]),
        }))
    }

    pub(super) fn apply_peq_bands_sync(
        &mut self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        override_pre_gain_db: Option<f32>,
        persist: bool,
    ) -> Result<Value, CliError> {
        if !sample_rate_hz.is_finite() || !(8_000.0..=384_000.0).contains(&sample_rate_hz) {
            return Err(CliError::invalid_args(
                format!("采样率必须为有限数值且位于 [8000, 384000] Hz，实际为 {sample_rate_hz}"),
                Some(json!({ "sampleRateHz": sample_rate_hz })),
            ));
        }
        let max_bands = usize::from(self.capabilities.max_peq_bands);
        if bands.is_empty() || bands.len() > max_bands {
            return Err(CliError::invalid_args(
                format!(
                    "PEQ 频段数必须在 1..={max_bands} 范围内，实际为 {}",
                    bands.len()
                ),
                Some(json!({
                    "expectedBandCount": max_bands,
                    "actualBandCount": bands.len()
                })),
            ));
        }
        let mut full_bands = Vec::with_capacity(max_bands);
        for band in bands {
            hid::validate_peq_band_with_limit(band, self.capabilities.max_peq_bands)?;
            full_bands.push(*band);
        }
        for idx in full_bands.len()..max_bands {
            #[allow(clippy::cast_possible_truncation)]
            full_bands.push(PeqBand::off(idx as u8));
        }
        let auto_headroom_db = recommended_pre_gain_db(&full_bands, sample_rate_hz);
        let headroom_db = match override_pre_gain_db {
            Some(user_pg) => auto_headroom_db.min(user_pg).clamp(-128.0, 0.0),
            None => auto_headroom_db,
        };
        self.peq_bands.clone_from(&full_bands);
        self.snapshot.pre_gain_db = headroom_db;
        self.snapshot.eq_preset = EqPreset::CustomPeq;
        Ok(json!({
            "backend": self.name(),
            "applied": true,
            "bandCount": full_bands.len(),
            "headroomDb": headroom_db,
            "persist": persist,
        }))
    }

    pub(super) fn debug_agent_status_sync(&self) -> Result<Value, CliError> {
        self.require_v2_debug("debug_agent")?;
        Ok(json!({
            "backend": self.name(),
            "armed": self.debug_armed,
            "ringHead": self.debug_ring_head,
        }))
    }

    pub(super) fn debug_agent_arm_sync(&mut self, armed: bool) -> Result<Value, CliError> {
        self.require_v2_debug("debug_agent")?;
        let frame = hid::encode_debug_agent_arm_write(armed)?;
        self.debug_armed = armed;
        Ok(json!({
            "backend": self.name(),
            "armed": self.debug_armed,
            "ringHead": self.debug_ring_head,
            "transportFrameHex": bytes_to_hex(&frame[..6]),
        }))
    }

    pub(super) fn debug_ring_log_sync(&self) -> Result<Value, CliError> {
        self.require_v2_debug("debug_agent")?;
        if !self.debug_armed {
            return Err(CliError::invalid_args(
                "HID 0x3E 调试代理未武装，请先执行 `device debug arm on`",
                Some(json!({ "reason": "debug_agent_not_armed" })),
            ));
        }
        let ring = DebugRingLog {
            head: self.debug_ring_head,
            entries: self.debug_ring_log,
        };
        Ok(format_debug_ring_log(self.name(), ring))
    }

    pub(super) fn debug_ram_peek_sync(&self, addr: u32, len: u8) -> Result<Value, CliError> {
        self.require_v2_debug("debug_agent")?;
        let _ = hid::encode_debug_agent_ram_peek(addr, len)?;
        if !self.debug_armed {
            return Err(CliError::invalid_args(
                "HID 0x3E 调试代理未武装，请先执行 `device debug arm on`",
                Some(json!({ "reason": "debug_agent_not_armed" })),
            ));
        }
        let data = vec![0_u8; usize::from(len)];
        Ok(json!({
            "backend": self.name(),
            "addr": addr,
            "addrHex": format!("0x{addr:08X}"),
            "len": data.len(),
            "data": data,
            "rawHex": bytes_to_hex(&data),
        }))
    }

    pub(super) fn debug_ram_snapshot_sync(
        &self,
        regions: &[RamSnapshotRegion],
    ) -> Result<Value, CliError> {
        self.require_v2_debug("debug_ram_snapshot")?;
        let selected: Vec<RamSnapshotRegion> = if regions.is_empty() {
            RamSnapshotRegion::ALL.to_vec()
        } else {
            regions.to_vec()
        };
        let entries: Vec<Value> = selected
            .into_iter()
            .map(|region| {
                let (base_addr, size_bytes) = region.memory_window();
                let raw = vec![0_u8; size_bytes];
                json!({
                    "region": region,
                    "baseAddr": base_addr,
                    "sizeBytes": size_bytes,
                    "summary": { "track": self.capabilities.track },
                    "rawHex": bytes_to_hex(&raw),
                })
            })
            .collect();
        Ok(json!({
            "backend": self.name(),
            "track": self.capabilities.track,
            "regions": entries,
        }))
    }

    pub(super) fn debug_acm_i2c_read_sync(
        &mut self,
        req: AcmI2cReadRequest,
    ) -> Result<Value, CliError> {
        self.require_v2_debug("acm_i2c_debug")?;
        validate_acm_i2c_read(req.chip_addr, req.page, req.reg, usize::from(req.len))?;
        self.debug_armed = true;
        let data: Vec<u8> = (0..usize::from(req.len))
            .map(|i| {
                #[allow(clippy::cast_possible_truncation)]
                let r = req.reg.wrapping_add(i as u8);
                self.acm_i2c_regs
                    .get(&(req.chip_addr, req.page, r))
                    .copied()
                    .unwrap_or(0)
            })
            .collect();
        Ok(json!({
            "backend": self.name(),
            "chipAddr": req.chip_addr,
            "page": req.page,
            "reg": req.reg,
            "data": data,
        }))
    }

    pub(super) fn debug_acm_i2c_write_sync(
        &mut self,
        req: &AcmI2cWriteRequest,
    ) -> Result<Value, CliError> {
        self.require_v2_debug("acm_i2c_debug")?;
        validate_acm_i2c_write_request(req)?;
        self.debug_armed = true;
        for (i, &byte) in req.data.iter().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            let r = req.reg.wrapping_add(i as u8);
            self.acm_i2c_regs.insert((req.chip_addr, req.page, r), byte);
        }
        Ok(json!({
            "backend": self.name(),
            "chipAddr": req.chip_addr,
            "page": req.page,
            "reg": req.reg,
            "bytesWritten": req.data.len(),
            "audited": true,
        }))
    }
}
