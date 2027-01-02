//! 同时实现 `HidTransport`、`BleTransport` 与 `GaiaTransport` 的确定性内存仿真传输层（`mock` feature）。
//!
//! 精确模拟 `Stock125` / `V2Lite` / `V2Full` / `V2Debug` 四档固件行为、实机 BLE `FF15` OTA 状态机
//! 与多种故障注入（低 MTU、错误码、错序 ACK、`WebHID` 串包、PEQ 写入中途失败、无身份拒绝）。

mod debug;
mod gaia;
mod hid;
mod ota;
mod state;
#[cfg(test)]
mod tests;

use std::sync::Mutex;
use std::time::Duration;

use mm3a_protocol::constants::{
    BLE_ATT_HEADER_LEN, GAIA_SERVICE_UUID, HID_DEBUG_AGENT_RING_LOG_LEN, HID_OP_WRITE,
    HID_REPORT_LEN, MASTER_VOL_MAX_FINE, OTA_MAX_ATT_PAYLOAD, OTA_SERVICE_UUID, USB_PID, USB_VID,
};
use mm3a_protocol::{FirmwareTrack, HidCommand, InputSource, V2NvramConfig, V2NvramExtConfig};
use tokio::time::Instant;

use self::gaia::{check_non_bt_guard_v2, handle_gaia_pdu};
use self::hid::handle_hid_frame;
use self::ota::handle_ota_packet;
use self::state::{MOCK_HID_TIMEOUT_MS, MockState};
use crate::identity::{BleDeviceIdentity, PhysicalDeviceIdentity};
use crate::traits::{BleTransport, BoxFuture, GaiaTransport, HidTransport, TransportError};

/// 模拟 MM3A `USB HID 0x4B`、`BLE GAIA` 与 `BLE FF15 OTA` 的确定性离线仿真器。
#[derive(Debug)]
pub struct InMemoryMockTransport {
    hid_identity: Option<PhysicalDeviceIdentity>,
    ble_identity: Option<BleDeviceIdentity>,
    state: Mutex<MockState>,
}

impl InMemoryMockTransport {
    pub fn new(track: FirmwareTrack) -> Self {
        Self {
            hid_identity: Some(PhysicalDeviceIdentity {
                usb_vid: Some(USB_VID),
                usb_pid: Some(USB_PID),
                hid_usb_ancestor_path: Some("/mock/usb/mm3a/port1".to_owned()),
                audio_usb_ancestor_path: Some("/mock/usb/mm3a/port1".to_owned()),
                hid_has_report_4b: true,
                usb_serial: Some("MOCK-UNIT-0001".to_owned()),
                ble_address: Some("AA:BB:CC:DD:EE:01".to_owned()),
                advertised_name: Some("MOONDROP MM3A".to_owned()),
            }),
            ble_identity: Some(BleDeviceIdentity {
                peripheral_id: Some("AA:BB:CC:DD:EE:01".to_owned()),
                service_uuids: vec![GAIA_SERVICE_UUID.to_owned(), OTA_SERVICE_UUID.to_owned()],
                advertised_name: Some("MOONDROP MM3A".to_owned()),
                reported_serial: Some("MOCK-UNIT-0001".to_owned()),
            }),
            state: Mutex::new(MockState::new(track)),
        }
    }

    #[must_use]
    pub fn with_hid_identity(mut self, identity: Option<PhysicalDeviceIdentity>) -> Self {
        self.hid_identity = identity;
        self
    }

    #[must_use]
    pub fn with_ble_identity(mut self, identity: Option<BleDeviceIdentity>) -> Self {
        self.ble_identity = identity;
        self
    }

    #[must_use]
    pub fn with_negotiated_mtu(self, mtu: usize) -> Self {
        {
            let mut st = self.lock_state();
            st.negotiated_mtu = mtu;
            #[allow(clippy::cast_possible_truncation)]
            {
                st.peer_ota_limit = mtu
                    .saturating_sub(BLE_ATT_HEADER_LEN)
                    .min(OTA_MAX_ATT_PAYLOAD) as u16;
            }
        }
        self
    }

    #[must_use]
    pub fn with_device_model_name(self, name: impl Into<String>) -> Self {
        self.lock_state().device_model_name = name.into();
        self
    }

    /// 模拟尚未包含 18 段扩展能力位的旧版 `v2-full` 固件（`HID 0x26 page=1 p[11]==0` 且 `F31 op 0x07 bit4==0`）。
    #[must_use]
    pub fn with_legacy_8band_v2full(self, legacy: bool) -> Self {
        self.lock_state().legacy_8band_v2full = legacy;
        self
    }

    /// 模拟指定主音量上限的固件（例如 `16` 表示旧版 `v2.0`/`v2.1` 16 档固件，`100` 表示 `v2.2+` 精细主音量固件）。
    #[must_use]
    pub fn with_master_vol_max(self, max_vol: u8) -> Self {
        let clamped = max_vol.clamp(1, MASTER_VOL_MAX_FINE);
        {
            let mut st = self.lock_state();
            st.master_vol_max = clamped;
            st.master_volume = st.master_volume.min(clamped);
        }
        self
    }

    /// 模拟指定自定义固件单调构建修订号（`0` 表示尚未自报修订号的早期 `v2`，`>= 1` 表示 `v2-r{n}`）。
    #[must_use]
    pub fn with_firmware_build_rev(self, rev: u16) -> Self {
        self.lock_state().firmware_build_rev = rev;
        self
    }

    pub fn inject_ota_block_error(&self, block_index: usize, status_code: u8) {
        self.lock_state()
            .ota_error_injections
            .insert(block_index, status_code);
    }

    pub fn inject_ota_wrong_ack_seq(&self, block_index: usize, wrong_seq: u8) {
        self.lock_state()
            .ota_wrong_seq_injections
            .insert(block_index, wrong_seq);
    }

    /// 注入 `WebHID` 串包回复：当收到 `on_cmd` 读取请求时，回传非预期命令帧 `collided_frame`。
    pub fn inject_hid_collision(&self, on_cmd: u8, collided_frame: [u8; HID_REPORT_LEN]) {
        self.lock_state()
            .hid_collision_injections
            .insert(on_cmd, collided_frame);
    }

    /// 注入写入指定 PEQ 频段时的传输错误，用于验证 `apply_peq_bands` 自动恢复 `-128.0 dB`。
    pub fn fail_peq_band_write(&self, band_index: Option<u8>) {
        self.lock_state().fail_peq_band_write = band_index;
    }

    /// 令 BLE GAIA 下行读取超时返回 `Ok(None)`，用于验证调用方不静默忽略超时。
    pub fn set_ble_gaia_timeout(&self, enabled: bool) {
        self.lock_state().ble_gaia_timeout = enabled;
    }

    /// 向入站队列注入陈旧 HID 报告，用于验证最多 64 次的非阻塞排空读。
    pub fn push_stale_hid_report(&self, frame: [u8; HID_REPORT_LEN]) {
        self.lock_state().hid_rx_queue.push_back(frame);
    }

    pub fn hid_tx_log(&self) -> Vec<[u8; HID_REPORT_LEN]> {
        self.lock_state().hid_tx_log.clone()
    }

    pub fn gaia_tx_log(&self) -> Vec<Vec<u8>> {
        self.lock_state().gaia_tx_log.clone()
    }

    pub fn current_pre_gain_60th(&self) -> i16 {
        self.lock_state().pre_gain_60th
    }

    /// 返回固件发出 `90 8B FF` 至主机调用 `disconnect()` 之间的实际保持时长。
    pub fn post_commit_hold_duration(&self) -> Option<Duration> {
        let st = self.lock_state();
        match (st.ota_commit_sent_at, st.ble_disconnected_at) {
            (Some(commit), Some(disc)) => Some(disc.saturating_duration_since(commit)),
            _ => None,
        }
    }

    pub fn ota_commit_sent_at(&self) -> Option<Instant> {
        self.lock_state().ota_commit_sent_at
    }

    pub fn ble_disconnected_at(&self) -> Option<Instant> {
        self.lock_state().ble_disconnected_at
    }

    pub fn ota_blocks_acked(&self) -> usize {
        self.lock_state().ota_blocks_acked
    }

    pub fn bt_pairing_trigger_count(&self) -> u32 {
        self.lock_state().bt_pairing_trigger_count
    }

    pub fn bt_pdl_clear_count(&self) -> u32 {
        self.lock_state().bt_pdl_clear_count
    }

    pub fn nvram_cfg(&self) -> V2NvramConfig {
        self.lock_state().nvram_cfg
    }

    pub fn nvram_ext(&self) -> V2NvramExtConfig {
        self.lock_state().nvram_ext
    }

    pub fn nvram_master_vol(&self) -> Option<u8> {
        self.lock_state().nvram_master_vol
    }

    pub fn off_timer(&self) -> (bool, u8) {
        let st = self.lock_state();
        (st.off_timer_enabled, st.off_timer_minutes)
    }

    pub fn debug_ring_log(&self) -> (u8, [u8; HID_DEBUG_AGENT_RING_LOG_LEN]) {
        let st = self.lock_state();
        (st.debug_ring_head, st.debug_ring_log)
    }

    /// 供单测注入 `ACM8625S` I2C 写入 NACK（固件 `C10` 推入 `0xDE`）。
    pub fn inject_acm_i2c_nack(&self, chip: u8, page: u8, reg: u8) {
        self.lock_state()
            .acm_i2c_nack_injections
            .insert((chip, page, reg));
    }

    /// 供单测注入 `ACM8625S` 固件护栏拦截（固件 `C10` 推入 `0xDF`）。
    pub fn inject_acm_i2c_guard_block(&self, chip: u8, page: u8, reg: u8) {
        self.lock_state()
            .acm_i2c_guard_block_injections
            .insert((chip, page, reg));
    }

    /// 供单测注入指定 `(feature_req_byte, op)` 的 GAIA 错误回包（`op | 0x80`, `status_code`）。
    pub fn inject_gaia_error(&self, feature_req_byte: u8, op: u8, status_code: u8) {
        self.lock_state()
            .gaia_error_injections
            .insert((feature_req_byte, op), status_code);
    }

    /// 供单测直接设定当前输入源（同步刷新默认 `internal_mode`，用于验证 Guard v2 在蓝牙态 vs 非蓝牙背景态行为）。
    pub fn set_input_source_for_test(&self, source: InputSource) {
        let mut st = self.lock_state();
        st.source = source;
        st.internal_mode = source.internal_mode();
    }

    /// 供单测直接设定当前输入源与精确内部 `MODE`（如 USB `MODE 6` vs `MODE 19`），用于验证 `F23 SET` 同源幂等守卫。
    pub fn set_input_source_and_mode_for_test(&self, source: InputSource, internal_mode: u8) {
        let mut st = self.lock_state();
        st.source = source;
        st.internal_mode = internal_mode;
    }

    /// 返回当前模拟设备的内部 `MODE` 字节（`SYS 0x4E4C0`）。
    pub fn internal_mode(&self) -> u8 {
        self.lock_state().internal_mode
    }

    /// 供单测向 5 字节环形日志推入自定义事件码。
    pub fn push_debug_ring_event_for_test(&self, evt: u8) {
        self.lock_state().push_debug_ring_event(evt);
    }

    pub fn nvram_write_count(&self) -> u32 {
        self.lock_state().nvram_write_count
    }

    pub fn debug_agent_armed(&self) -> bool {
        self.lock_state().debug_armed
    }

    /// 供单测直接设定模拟设备的 LDAC 开关与底层状态（不触发额外帧日志）。
    pub fn set_ldac_enabled_for_test(&self, enabled: bool) {
        self.lock_state().ldac_enabled = enabled;
    }

    /// 模拟断电重启：从 `nvram_cfg` / `nvram_ext` / `nvram_master_vol`（原厂 Page 0 `0x04`）恢复持久化设置，
    /// 恒清零 `muted`、`mono_downmix`、`off_timer` 与 `debug_armed` 等易失 RAM 状态。
    pub fn simulate_reboot(&self) {
        self.lock_state().reboot();
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, MockState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl HidTransport for InMemoryMockTransport {
    fn write_report<'a>(
        &'a self,
        frame: &'a [u8; HID_REPORT_LEN],
    ) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            let mut st = self.lock_state();
            if frame[1] == HID_OP_WRITE
                && frame[2] == HidCommand::PeqBand.as_u8()
                && st.fail_peq_band_write == Some(frame[5])
            {
                return Err(TransportError::Timeout {
                    timeout_ms: MOCK_HID_TIMEOUT_MS,
                });
            }
            st.hid_tx_log.push(*frame);
            handle_hid_frame(&mut st, frame);
            Ok(())
        })
    }

    fn read_report(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
        Box::pin(async move { Ok(self.lock_state().hid_rx_queue.pop_front()) })
    }

    fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
        self.hid_identity.as_ref()
    }
}

impl GaiaTransport for InMemoryMockTransport {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            let mut st = self.lock_state();
            if !st.ble_connected {
                return Err(TransportError::Disconnected);
            }
            if let Err(err) = check_non_bt_guard_v2(&st, pdu) {
                st.gaia_tx_log.push(pdu.to_vec());
                return Err(err);
            }
            st.gaia_tx_log.push(pdu.to_vec());
            handle_gaia_pdu(&mut st, pdu);
            Ok(())
        })
    }

    fn read_gaia_notification(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async move {
            let mut st = self.lock_state();
            if !st.ble_connected {
                return Err(TransportError::Disconnected);
            }
            Ok(st.gaia_rx_queue.pop_front())
        })
    }

    fn max_rx_payload_len(&self) -> usize {
        self.lock_state().gaia_max_rx_len
    }

    fn negotiated_mtu(&self) -> usize {
        self.lock_state().negotiated_mtu
    }

    fn is_connected(&self) -> bool {
        self.lock_state().ble_connected
    }
}

impl BleTransport for InMemoryMockTransport {
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        <Self as GaiaTransport>::write_gaia(self, pdu)
    }

    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        <Self as GaiaTransport>::read_gaia_notification(self, timeout_ms)
    }

    fn write_ota<'a>(&'a self, data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>> {
        Box::pin(async move {
            let mut st = self.lock_state();
            if !st.ble_connected {
                return Err(TransportError::Disconnected);
            }
            st.ota_tx_log.push(data.to_vec());
            handle_ota_packet(&mut st, data);
            Ok(())
        })
    }

    fn read_ota_notification(
        &self,
        _timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>> {
        Box::pin(async move {
            let mut st = self.lock_state();
            if !st.ble_connected {
                return Err(TransportError::Disconnected);
            }
            Ok(st.ota_rx_queue.pop_front())
        })
    }

    fn identity(&self) -> Option<&BleDeviceIdentity> {
        self.ble_identity.as_ref()
    }

    fn negotiated_mtu(&self) -> usize {
        self.lock_state().negotiated_mtu
    }

    fn is_connected(&self) -> bool {
        self.lock_state().ble_connected
    }

    fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>> {
        Box::pin(async move {
            let mut st = self.lock_state();
            st.ble_connected = false;
            st.ble_disconnected_at = Some(Instant::now());
            Ok(())
        })
    }
}
