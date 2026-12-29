//! Unified dual-track MM3A controller with capability probing, hard SPI NOR Flash-wear guard,
//! safe PEQ ducking sequence, and BLE `FF15` OTA engine.

pub mod ota;

use std::sync::Mutex;
use std::time::Duration;

use mm3a_protocol::constants::{
    HID_REPORT_LEN, HID_STALE_DRAIN_LIMIT, PEQ_BAND_COUNT, PRE_GAIN_MIN_DB,
};
use mm3a_protocol::{
    DeviceCapabilities, DeviceSnapshot, FirmwareTrack, HidCommand, InputSource, PeqBand,
    ProtocolError, gaia, hid, recommended_pre_gain_db,
};
use mm3a_transport::{ActivationFence, BleTransport, HidTransport, TransportError};
use thiserror::Error;
use tokio::time::Instant;

pub use ota::{
    OtaConfig, OtaError, OtaPreFlightContext, OtaReport, OtaState, run_ble_ota,
    validate_ota_preflight,
};

/// Minimum interval between `HID 0x23` (`PRE_GAIN`) writes allowed on stock `1.2.5`
/// when performing infrequent PEQ headroom commits (ADR-002).
pub const STOCK_PRE_GAIN_MIN_INTERVAL_MS: u64 = 500;

/// Intent behind a `HID 0x23` (`PRE_GAIN`) write so the Flash-wear guard can enforce ADR-002.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreGainWritePurpose {
    /// Interactive volume slider or media key step (HARD-BLOCKED on Stock 1.2.5!).
    InteractiveVolume,
    /// Low-frequency PEQ anti-clipping headroom update (rate-limited on Stock 1.2.5).
    PeqHeadroom,
}

/// Errors returned by [`Mm3aController`].
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("HID transport is not attached")]
    HidNotConnected,

    #[error("BLE transport is not attached")]
    BleNotConnected,

    #[error("transport error: {0}")]
    Transport(#[from] TransportError),

    #[error("protocol error: {0}")]
    Protocol(#[from] ProtocolError),

    #[error("OTA error: {0}")]
    Ota(#[from] OtaError),

    #[error(
        "SPI NOR Flash-wear guard blocked HID 0x23 PRE_GAIN write on Stock 1.2.5 ({reason}); upgrade to v2-lite/v2-full for zero-wear volume control (ADR-002)"
    )]
    FlashWearGuardBlocked { reason: &'static str },

    #[error(
        "feature `{feature}` requires firmware track {required:?} (current track: {current:?})"
    )]
    UnsupportedByFirmwareTrack {
        feature: &'static str,
        required: FirmwareTrack,
        current: FirmwareTrack,
    },

    #[error("PEQ write requires exactly {PEQ_BAND_COUNT} bands (got {actual})")]
    InvalidPeqBandCount { actual: usize },
}

/// Options tuning controller timing (allows 0 ms delays in deterministic unit tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControllerTiming {
    pub hid_read_timeout_ms: u64,
    pub peq_band_delay_ms: u64,
    pub stock_pre_gain_min_interval_ms: u64,
}

impl Default for ControllerTiming {
    fn default() -> Self {
        Self {
            hid_read_timeout_ms: 250,
            peq_band_delay_ms: 25,
            stock_pre_gain_min_interval_ms: STOCK_PRE_GAIN_MIN_INTERVAL_MS,
        }
    }
}

/// Unified dual-track MM3A hardware controller managing USB HID, BLE GAIA, and BLE OTA.
#[derive(Debug)]
pub struct Mm3aController<H, B> {
    hid: Option<H>,
    ble: Option<B>,
    fence: ActivationFence,
    timing: ControllerTiming,
    capabilities: Mutex<DeviceCapabilities>,
    last_stock_pre_gain_write: Mutex<Option<Instant>>,
}

impl<H: HidTransport, B: BleTransport> Mm3aController<H, B> {
    /// Creates a new controller defaulting conservatively to `FirmwareTrack::Stock125`
    /// until [`Self::probe_capabilities`] verifies v2 support.
    pub fn new(hid: Option<H>, ble: Option<B>) -> Self {
        Self::with_timing(hid, ble, ControllerTiming::default())
    }

    pub fn with_timing(hid: Option<H>, ble: Option<B>, timing: ControllerTiming) -> Self {
        Self {
            hid,
            ble,
            fence: ActivationFence::new(),
            timing,
            capabilities: Mutex::new(DeviceCapabilities::for_track(FirmwareTrack::Stock125)),
            last_stock_pre_gain_write: Mutex::new(None),
        }
    }

    pub fn fence(&self) -> &ActivationFence {
        &self.fence
    }

    pub fn capabilities(&self) -> DeviceCapabilities {
        self.capabilities
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn track(&self) -> FirmwareTrack {
        self.capabilities().track
    }

    pub fn hid_transport(&self) -> Option<&H> {
        self.hid.as_ref()
    }

    pub fn ble_transport(&self) -> Option<&B> {
        self.ble.as_ref()
    }

    async fn hid_exchange(
        &self,
        request: &[u8; HID_REPORT_LEN],
    ) -> Result<Option<[u8; HID_REPORT_LEN]>, CoreError> {
        let hid = self.hid.as_ref().ok_or(CoreError::HidNotConnected)?;
        if let Some(identity) = hid.identity() {
            identity
                .verify_usb_fail_closed()
                .map_err(TransportError::IdentityRejected)?;
        }
        // ADR-007: drain up to 64 stale queued reports before every request.
        let _ = hid.drain_stale_reports(HID_STALE_DRAIN_LIMIT).await?;
        hid.write_report(request).await?;
        Ok(hid.read_report(self.timing.hid_read_timeout_ms).await?)
    }

    async fn hid_write_only(&self, request: &[u8; HID_REPORT_LEN]) -> Result<(), CoreError> {
        let hid = self.hid.as_ref().ok_or(CoreError::HidNotConnected)?;
        if let Some(identity) = hid.identity() {
            identity
                .verify_usb_fail_closed()
                .map_err(TransportError::IdentityRejected)?;
        }
        hid.write_report(request).await?;
        Ok(())
    }

    /// Probes the attached MM3A device over USB HID to detect `Stock125`, `V2Lite`, or `V2Full`.
    pub async fn probe_capabilities(&self) -> Result<DeviceCapabilities, CoreError> {
        let fw_req = hid::encode_hid_read(HidCommand::FirmwareVersion, &[])?;
        let fw_version = match self.hid_exchange(&fw_req).await? {
            Some(buf) => hid::decode_firmware_version_response(&buf)?,
            None => "unknown".to_owned(),
        };

        // 1. Probe HID 0x26 atomic status snapshot (v2-full definitive signal).
        let snap_req = hid::encode_hid_read(HidCommand::StatusSnapshot, &[])?;
        if let Some(snap_buf) = self.hid_exchange(&snap_req).await?
            && let Ok(snapshot) = hid::decode_status_snapshot_response(&snap_buf, &fw_version)
        {
            let caps = DeviceCapabilities::for_track(snapshot.track);
            *self
                .capabilities
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = caps.clone();
            return Ok(caps);
        }

        // 2. Probe HID 0x39 AUTO_SLEEP (v2-full Hub Gu() signal).
        let sleep_req = hid::encode_hid_read(HidCommand::AutoSleep, &[])?;
        if let Some(sleep_buf) = self.hid_exchange(&sleep_req).await?
            && hid::decode_auto_sleep_response(&sleep_buf).is_ok()
        {
            let caps = DeviceCapabilities::for_track(FirmwareTrack::V2Full);
            *self
                .capabilities
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = caps.clone();
            return Ok(caps);
        }

        // 3. Probe HID 0x30 LR_REVERSE Hub Gu() LEN==1 fix (v2-lite signal; stock returns LEN==0).
        let lr_req = hid::encode_hid_read(HidCommand::LrReverse, &[])?;
        if let Some(lr_buf) = self.hid_exchange(&lr_req).await?
            && hid::decode_lr_reverse_v2_response(&lr_buf).is_ok()
        {
            let caps = DeviceCapabilities::for_track(FirmwareTrack::V2Lite);
            *self
                .capabilities
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = caps.clone();
            return Ok(caps);
        }

        let caps = DeviceCapabilities::for_track(FirmwareTrack::Stock125);
        *self
            .capabilities
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = caps.clone();
        Ok(caps)
    }

    /// Reads the atomic `HID 0x26` device snapshot (requires `V2Full`).
    pub async fn read_v2_snapshot(&self, fw_version: &str) -> Result<DeviceSnapshot, CoreError> {
        let caps = self.capabilities();
        if !caps.supports_hid_snapshot {
            return Err(CoreError::UnsupportedByFirmwareTrack {
                feature: "HID 0x26 atomic status snapshot",
                required: FirmwareTrack::V2Full,
                current: caps.track,
            });
        }
        let req = hid::encode_hid_read(HidCommand::StatusSnapshot, &[])?;
        let rsp = self.hid_exchange(&req).await?.ok_or(CoreError::Transport(
            TransportError::Timeout {
                timeout_ms: self.timing.hid_read_timeout_ms,
            },
        ))?;
        Ok(hid::decode_status_snapshot_response(&rsp, fw_version)?)
    }

    /// Writes `PRE_GAIN` (`HID 0x23`), enforcing:
    /// 1. Mandatory `<= 0.0 dB` anti-clipping limit (Errata E-07).
    /// 2. **Hard SPI NOR Flash-wear guard on `Stock125`** (ADR-002):
    ///    - Strictly refuses `PreGainWritePurpose::InteractiveVolume` on `Stock125`.
    ///    - Rate-limits `PreGainWritePurpose::PeqHeadroom` writes on `Stock125` to prevent rapid NOR erases.
    ///    - Permits unrestricted zero-wear RAM writes on `V2Lite` and `V2Full`.
    pub async fn set_pre_gain_db(
        &self,
        db: f32,
        purpose: PreGainWritePurpose,
    ) -> Result<(), CoreError> {
        let frame = hid::encode_pre_gain_write(db)?;
        let caps = self.capabilities();

        if caps.has_stock_pre_gain_flash_wear_bug {
            if purpose == PreGainWritePurpose::InteractiveVolume {
                return Err(CoreError::FlashWearGuardBlocked {
                    reason: "interactive volume dragging/stepping via HID 0x23 causes immediate cm_save_page SPI NOR wear on Stock 1.2.5",
                });
            }
            let min_interval = Duration::from_millis(self.timing.stock_pre_gain_min_interval_ms);
            let now = Instant::now();
            let mut last = self
                .last_stock_pre_gain_write
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(prev) = *last
                && now.saturating_duration_since(prev) < min_interval
            {
                return Err(CoreError::FlashWearGuardBlocked {
                    reason: "rapid HID 0x23 write rejected by Stock 1.2.5 SPI NOR rate limiter",
                });
            }
            *last = Some(now);
        }

        self.hid_write_only(&frame).await
    }

    /// Executes the safe PEQ ducking sequence (`duckPreGainOnEqWrite`, ADR-007):
    /// 1. Duck `PRE_GAIN` to `-128.0 dB` mute floor to prevent biquad update pops.
    /// 2. Write all 8 PEQ bands (`0..=7`) sequentially.
    /// 3. Restore safe anti-clipping headroom (`recommended_pre_gain_db <= 0.0 dB`).
    /// 4. If `persist == true` and running `v2`, send explicit `HID 0x01` + `0x04` Flash commits.
    pub async fn apply_peq_bands(
        &self,
        bands: &[PeqBand],
        sample_rate_hz: f64,
        persist: bool,
    ) -> Result<f32, CoreError> {
        if bands.len() != PEQ_BAND_COUNT {
            return Err(CoreError::InvalidPeqBandCount {
                actual: bands.len(),
            });
        }

        // Step 1: Duck to -128.0 dB mute floor.
        let duck_frame = hid::encode_pre_gain_write(PRE_GAIN_MIN_DB)?;
        self.hid_write_only(&duck_frame).await?;

        // Step 2: Write bands 0..=7 in order.
        for band in bands {
            let band_frame = hid::encode_peq_band_write(band)?;
            self.hid_write_only(&band_frame).await?;
            if self.timing.peq_band_delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(self.timing.peq_band_delay_ms)).await;
            }
        }

        // Step 3: Compute and restore anti-clipping headroom (<= 0.0 dB).
        let headroom_db = recommended_pre_gain_db(bands, sample_rate_hz);
        let restore_frame = hid::encode_pre_gain_write(headroom_db)?;
        self.hid_write_only(&restore_frame).await?;

        // Step 4: Explicit v2 Flash commit when requested.
        if persist && self.capabilities().supports_explicit_flash_save {
            let save_eq = hid::encode_hid_write(HidCommand::EqSaveFlash, &[])?;
            let save_off = hid::encode_hid_write(HidCommand::OffsetSaveFlash, &[])?;
            self.hid_write_only(&save_eq).await?;
            self.hid_write_only(&save_off).await?;
        }

        Ok(headroom_db)
    }

    /// Toggles hardware-safe L/R channel reverse via USB HID (`v2`) or BLE GAIA F30 (`Stock125` + `v2`).
    pub async fn set_lr_reverse(&self, reversed: bool) -> Result<(), CoreError> {
        if self.capabilities().supports_hid_lr_reverse && self.hid.is_some() {
            let frame = hid::encode_lr_reverse_write(reversed)?;
            return self.hid_write_only(&frame).await;
        }
        let ble = self.ble.as_ref().ok_or(CoreError::BleNotConnected)?;
        let pdu = gaia::f30_set_lr_reverse(reversed);
        ble.write_gaia(&pdu).await?;
        if let Some(rsp) = ble
            .read_gaia_notification(self.timing.hid_read_timeout_ms)
            .await?
        {
            let _ = gaia::decode_f30_lr_reverse_response(&rsp)?;
        }
        Ok(())
    }

    /// Switches input source (`0..=4`) over USB HID `0x2D` (requires `v2-lite`/`v2-full`).
    pub async fn set_input_source(&self, source: InputSource) -> Result<(), CoreError> {
        let caps = self.capabilities();
        if !caps.supports_hid_input_switch {
            return Err(CoreError::UnsupportedByFirmwareTrack {
                feature: "HID 0x2D direct input source switch",
                required: FirmwareTrack::V2Lite,
                current: caps.track,
            });
        }
        let frame = hid::encode_input_source_write(source)?;
        self.hid_write_only(&frame).await
    }

    /// Runs the safe BLE `FF15` OTA state machine over the attached BLE transport.
    pub async fn flash_fot_ble(
        &self,
        fot_bytes: &[u8],
        ctx: OtaPreFlightContext,
        cfg: &OtaConfig,
    ) -> Result<OtaReport, CoreError> {
        let ble = self.ble.as_ref().ok_or(CoreError::BleNotConnected)?;
        Ok(run_ble_ota(ble, fot_bytes, ctx, cfg).await?)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use mm3a_fot::{
        BOOT_KEY, BOOT_OFFSET, BOOT_SIZE, CODE_FLASH_ADDR, CODE_HEADER, CODE_HEADER_SIZE,
        CODE_SIZE, CODE_START, CRC16_INIT, FOT_BLOCK_SIZE, FOT_SIZE, MIRROR_OFFSET,
        REGION_TABLE_KEY, ROM_PRODUCT_ID, XCOD_KEY, XRES_FLASH_ADDR, XRES_HEADER, XRES_HEADER_SIZE,
        XRES_KEY, XRES_MAGIC, XRES_PAD_SIZE, XRES_SIZE, XRES_START, crc16_ccitt_false, lfsr_crypt,
    };
    use mm3a_protocol::constants::PRE_GAIN_MUTE_Q88;
    use mm3a_protocol::{FilterType, FirmwareTrack, HidCommand, InputSource, PeqBand};
    use mm3a_transport::InMemoryMockTransport;

    use super::*;

    fn fast_timing() -> ControllerTiming {
        ControllerTiming {
            hid_read_timeout_ms: 50,
            peq_band_delay_ms: 0,
            stock_pre_gain_min_interval_ms: 500,
        }
    }

    #[allow(clippy::too_many_lines, clippy::cast_possible_truncation)]
    fn synthetic_valid_fot() -> Vec<u8> {
        let xcod = vec![0x55_u8; CODE_SIZE];
        let mut xres = vec![0x00_u8; XRES_SIZE];
        xres[..4].copy_from_slice(&XRES_MAGIC);
        let mut out = vec![0_u8; FOT_SIZE];
        out[..4].copy_from_slice(b"FOT\0");
        out[0x20..0x24].copy_from_slice(&ROM_PRODUCT_ID.to_le_bytes());

        let mut xcod_hdr = [0_u8; 16];
        xcod_hdr[0..4].copy_from_slice(&[b'X' | 0x80, b'C' | 0x80, b'O' | 0x80, b'D' | 0x80]);
        xcod_hdr[4..8].copy_from_slice(&(CODE_HEADER_SIZE as u32).to_le_bytes());
        xcod_hdr[8..12].copy_from_slice(&(CODE_SIZE as u32).to_le_bytes());
        xcod_hdr[12..14].copy_from_slice(&16_u16.to_le_bytes());
        let xcod_hdr_crc = crc16_ccitt_false(&xcod_hdr[..14], CRC16_INIT);
        xcod_hdr[14..16].copy_from_slice(&xcod_hdr_crc.to_le_bytes());
        out[CODE_HEADER..CODE_HEADER + 16].copy_from_slice(&xcod_hdr);
        for i in 0..(CODE_SIZE / FOT_BLOCK_SIZE) {
            let sec = &xcod[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
            #[allow(clippy::cast_possible_truncation)]
            let sec_crc = crc16_ccitt_false(sec, (i + 1) as u16);
            out[CODE_HEADER + 16 + 2 * i..CODE_HEADER + 18 + 2 * i]
                .copy_from_slice(&sec_crc.to_le_bytes());
            let enc = lfsr_crypt(sec, XCOD_KEY ^ u32::from(sec_crc));
            out[CODE_START + i * FOT_BLOCK_SIZE..CODE_START + (i + 1) * FOT_BLOCK_SIZE]
                .copy_from_slice(&enc);
        }

        let mut xres_hdr = [0_u8; 16];
        xres_hdr[0..4].copy_from_slice(&[b'X' | 0x80, b'R' | 0x80, b'E' | 0x80, b'S' | 0x80]);
        xres_hdr[4..8].copy_from_slice(&(XRES_HEADER_SIZE as u32).to_le_bytes());
        xres_hdr[8..12].copy_from_slice(&(XRES_SIZE as u32).to_le_bytes());
        xres_hdr[12..14].copy_from_slice(&16_u16.to_le_bytes());
        let xres_hdr_crc = crc16_ccitt_false(&xres_hdr[..14], CRC16_INIT);
        xres_hdr[14..16].copy_from_slice(&xres_hdr_crc.to_le_bytes());
        out[XRES_HEADER..XRES_HEADER + 16].copy_from_slice(&xres_hdr);
        for i in 0..(XRES_SIZE / FOT_BLOCK_SIZE) {
            let sec = &xres[i * FOT_BLOCK_SIZE..(i + 1) * FOT_BLOCK_SIZE];
            #[allow(clippy::cast_possible_truncation)]
            let sec_crc = crc16_ccitt_false(sec, (i + 1) as u16);
            out[XRES_HEADER + 16 + 2 * i..XRES_HEADER + 18 + 2 * i]
                .copy_from_slice(&sec_crc.to_le_bytes());
            let enc = lfsr_crypt(sec, XRES_KEY ^ u32::from(sec_crc));
            out[XRES_START + i * FOT_BLOCK_SIZE..XRES_START + (i + 1) * FOT_BLOCK_SIZE]
                .copy_from_slice(&enc);
        }
        let zero_sec = [0_u8; FOT_BLOCK_SIZE];
        for pad_idx in (XRES_SIZE / FOT_BLOCK_SIZE)..((XRES_SIZE + XRES_PAD_SIZE) / FOT_BLOCK_SIZE)
        {
            let enc = lfsr_crypt(&zero_sec, XRES_KEY);
            out[XRES_START + pad_idx * FOT_BLOCK_SIZE..XRES_START + (pad_idx + 1) * FOT_BLOCK_SIZE]
                .copy_from_slice(&enc);
        }

        let mut boot_page = vec![0_u8; BOOT_SIZE];
        let loader = vec![0x99_u8; 3072];
        let boot_crc = crc16_ccitt_false(&loader, CRC16_INIT);
        let mut boot_hdr = [0_u8; 64];
        boot_hdr[4..8].copy_from_slice(b"QUEN");
        boot_hdr[20..24].copy_from_slice(&1024_u32.to_le_bytes());
        boot_hdr[24..28].copy_from_slice(&3072_u32.to_le_bytes());
        boot_hdr[28..30].copy_from_slice(&boot_crc.to_le_bytes());
        let boot_hdr_crc = crc16_ccitt_false(&boot_hdr[..62], CRC16_INIT);
        boot_hdr[62..64].copy_from_slice(&boot_hdr_crc.to_le_bytes());
        boot_page[..64].copy_from_slice(&lfsr_crypt(&boot_hdr, BOOT_KEY));

        let mut xres_padded = Vec::with_capacity(XRES_SIZE + XRES_PAD_SIZE);
        xres_padded.extend_from_slice(&xres);
        xres_padded.resize(XRES_SIZE + XRES_PAD_SIZE, 0);

        let mut rt = [0_u8; 64];
        rt[0..4].copy_from_slice(&CODE_FLASH_ADDR.to_le_bytes());
        rt[4..8].copy_from_slice(&(CODE_SIZE as u32).to_le_bytes());
        rt[12..14].copy_from_slice(&crc16_ccitt_false(&xcod, CRC16_INIT).to_le_bytes());
        rt[14] = 0;
        rt[15] = 1;
        rt[16..20].copy_from_slice(&XRES_FLASH_ADDR.to_le_bytes());
        rt[20..24].copy_from_slice(&(XRES_SIZE as u32).to_le_bytes());
        rt[28..30].copy_from_slice(&crc16_ccitt_false(&xres_padded, CRC16_INIT).to_le_bytes());
        rt[30] = 1;
        rt[31] = 1;
        let rt_crc = crc16_ccitt_false(&rt, CRC16_INIT);
        let rt_key = REGION_TABLE_KEY ^ (0x0001_0001_u32.wrapping_mul(u32::from(rt_crc)));
        boot_page[0x40..0x80].copy_from_slice(&lfsr_crypt(&rt, rt_key));
        boot_page[0x80..0x82].copy_from_slice(&rt_crc.to_le_bytes());

        for idx in 0..6 {
            let off = 1024 + idx * FOT_BLOCK_SIZE;
            let key = BOOT_KEY
                ^ (0x0001_0001_u32.wrapping_mul(u32::from(boot_crc)))
                ^ ((off / 512 - 1) as u32);
            let enc = lfsr_crypt(
                &loader[idx * FOT_BLOCK_SIZE..(idx + 1) * FOT_BLOCK_SIZE],
                key,
            );
            boot_page[off..off + FOT_BLOCK_SIZE].copy_from_slice(&enc);
        }
        out[BOOT_OFFSET..BOOT_OFFSET + BOOT_SIZE].copy_from_slice(&boot_page);

        out[0x38..0x3A]
            .copy_from_slice(&crc16_ccitt_false(&boot_page[..512], CRC16_INIT).to_le_bytes());
        out[0x3A..0x3C]
            .copy_from_slice(&crc16_ccitt_false(&boot_page[512..1024], CRC16_INIT).to_le_bytes());
        let body_crc = crc16_ccitt_false(&out[CODE_HEADER..MIRROR_OFFSET], CRC16_INIT);
        out[0x3C..0x3E].copy_from_slice(&body_crc.to_le_bytes());
        out[0x3E..0x40].copy_from_slice(&crc16_ccitt_false(&boot_page, CRC16_INIT).to_le_bytes());
        let hdr_crc = crc16_ccitt_false(&out[..0xFE], CRC16_INIT);
        out[0xFE..0x100].copy_from_slice(&hdr_crc.to_le_bytes());
        let hdr = out[..512].to_vec();
        out[MIRROR_OFFSET..BOOT_OFFSET].copy_from_slice(&hdr);
        out
    }

    #[tokio::test]
    async fn probes_all_three_firmware_tracks_accurately() {
        for expected in [
            FirmwareTrack::Stock125,
            FirmwareTrack::V2Lite,
            FirmwareTrack::V2Full,
        ] {
            let hid = InMemoryMockTransport::new(expected);
            let ble = InMemoryMockTransport::new(expected);
            let ctrl = Mm3aController::with_timing(Some(hid), Some(ble), fast_timing());
            let caps = ctrl.probe_capabilities().await.unwrap();
            assert_eq!(caps.track, expected);
        }
    }

    #[tokio::test]
    async fn flash_wear_guard_blocks_rapid_0x23_on_stock125_and_allows_on_v2() {
        // Stock125: interactive volume via HID 0x23 MUST be hard-refused, and rapid PeqHeadroom rate-limited.
        let stock_hid = InMemoryMockTransport::new(FirmwareTrack::Stock125);
        let stock_ble = InMemoryMockTransport::new(FirmwareTrack::Stock125);
        let stock_ctrl =
            Mm3aController::with_timing(Some(stock_hid), Some(stock_ble), fast_timing());
        let caps = stock_ctrl.probe_capabilities().await.unwrap();
        assert_eq!(caps.track, FirmwareTrack::Stock125);

        assert!(matches!(
            stock_ctrl
                .set_pre_gain_db(-10.0, PreGainWritePurpose::InteractiveVolume)
                .await,
            Err(CoreError::FlashWearGuardBlocked { .. })
        ));

        // First infrequent PeqHeadroom write succeeds; immediate rapid second write is blocked!
        stock_ctrl
            .set_pre_gain_db(-3.0, PreGainWritePurpose::PeqHeadroom)
            .await
            .unwrap();
        assert!(matches!(
            stock_ctrl
                .set_pre_gain_db(-3.5, PreGainWritePurpose::PeqHeadroom)
                .await,
            Err(CoreError::FlashWearGuardBlocked { .. })
        ));

        // V2Lite / V2Full: rapid HID 0x23 writes are pure RAM (0 flash wear) and succeed freely!
        for track in [FirmwareTrack::V2Lite, FirmwareTrack::V2Full] {
            let v2_hid = InMemoryMockTransport::new(track);
            let v2_ble = InMemoryMockTransport::new(track);
            let v2_ctrl = Mm3aController::with_timing(Some(v2_hid), Some(v2_ble), fast_timing());
            let v2_caps = v2_ctrl.probe_capabilities().await.unwrap();
            assert_eq!(v2_caps.track, track);

            for step in 0..10_i16 {
                let db = -f32::from(step);
                v2_ctrl
                    .set_pre_gain_db(db, PreGainWritePurpose::InteractiveVolume)
                    .await
                    .unwrap();
            }
        }
    }

    #[tokio::test]
    async fn safe_peq_ducking_sequence_ducks_writes_8_bands_restores_headroom_and_commits() {
        let hid = InMemoryMockTransport::new(FirmwareTrack::V2Full);
        let ble = InMemoryMockTransport::new(FirmwareTrack::V2Full);
        let ctrl = Mm3aController::with_timing(Some(hid), Some(ble), fast_timing());
        ctrl.probe_capabilities().await.unwrap();

        let mut bands: Vec<PeqBand> = (0..8)
            .map(|i| PeqBand::flat(i, 100 * u16::from(i + 1)))
            .collect();
        bands[2] = PeqBand {
            index: 2,
            freq_hz: 1000,
            q: 1.0,
            gain_db: 4.0,
            filter_type: FilterType::Peaking,
        };

        let headroom = ctrl.apply_peq_bands(&bands, 48_000.0, true).await.unwrap();
        assert!((-4.1..=-3.95).contains(&headroom));

        let log = ctrl.hid_transport().unwrap().hid_tx_log();
        // Extract the last 12 frames (1 duck + 8 bands + 1 restore + 0x01 + 0x04)
        let seq = &log[log.len() - 12..];
        assert_eq!(seq[0][2], HidCommand::PreGain.as_u8());
        assert_eq!(
            i16::from_le_bytes([seq[0][4], seq[0][5]]),
            PRE_GAIN_MUTE_Q88
        );
        for b in 0..8_u8 {
            let idx = usize::from(b);
            assert_eq!(seq[1 + idx][2], HidCommand::PeqBand.as_u8());
            assert_eq!(seq[1 + idx][5], b);
        }
        assert_eq!(seq[9][2], HidCommand::PreGain.as_u8());
        let restored_q88 = i16::from_le_bytes([seq[9][4], seq[9][5]]);
        assert!(restored_q88 < 0);
        assert_eq!(seq[10][2], HidCommand::EqSaveFlash.as_u8());
        assert_eq!(seq[11][2], HidCommand::OffsetSaveFlash.as_u8());
    }

    #[tokio::test(start_paused = true)]
    async fn ota_engine_enforces_preflight_and_five_second_post_commit_hold() {
        let fot = synthetic_valid_fot();

        // 1. Pre-flight rejects < 5,000 ms post-commit hold!
        let short_hold_cfg = OtaConfig {
            post_commit_hold_ms: 4_999,
            packet_pacing_ms: 0,
            ..OtaConfig::default()
        };
        let bt_ctx = OtaPreFlightContext {
            current_source: InputSource::Bluetooth,
            usb_cable_disconnected: true,
        };
        assert!(matches!(
            validate_ota_preflight(&fot, bt_ctx, &short_hold_cfg),
            Err(OtaError::PostCommitHoldTooShort {
                actual_ms: 4_999,
                min_ms: 5_000
            })
        ));

        // 2. Pre-flight rejects non-Bluetooth mode and plugged-in USB cable!
        let valid_cfg = OtaConfig {
            packet_pacing_ms: 0,
            ..OtaConfig::default()
        };
        assert!(matches!(
            validate_ota_preflight(
                &fot,
                OtaPreFlightContext {
                    current_source: InputSource::Usb,
                    usb_cable_disconnected: true,
                },
                &valid_cfg
            ),
            Err(OtaError::NotInBluetoothMode {
                actual: InputSource::Usb
            })
        ));
        assert!(matches!(
            validate_ota_preflight(
                &fot,
                OtaPreFlightContext {
                    current_source: InputSource::Bluetooth,
                    usb_cable_disconnected: false,
                },
                &valid_cfg
            ),
            Err(OtaError::UsbCableStillConnected)
        ));

        // 3. Full OTA succeeds with paused virtual clock and proves >= 5,000 ms hold after 90 8B FF!
        let ble = InMemoryMockTransport::new(FirmwareTrack::Stock125);
        let report = run_ble_ota(&ble, &fot, bt_ctx, &valid_cfg).await.unwrap();
        assert_eq!(report.blocks_written, 1_674);
        assert_eq!(report.token_used, 0xFFFF_FFFF);
        assert_eq!(report.final_ack_hex, "908bff");
        assert_eq!(ble.ota_blocks_acked(), 1_674);
        let hold = ble
            .post_commit_hold_duration()
            .expect("disconnect must occur after 90 8B FF");
        assert!(
            hold >= Duration::from_millis(5_000),
            "expected >= 5000ms post-commit hold, got {hold:?}"
        );
    }
}
