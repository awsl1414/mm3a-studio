//! `Mm3aController` 快照、蓝牙进阶、系统配置与 `BLE FF15 OTA` API。

use std::sync::Arc;
use std::sync::atomic::Ordering;

use mm3a_protocol::{
    BootConfig, DeviceSnapshot, HidCommand, InputSource, LedConfig, PersistenceMode,
    StereoVuTelemetry, hid,
};
use mm3a_transport::HidTransport;
use tokio::sync::watch;

use super::Mm3aController;
use crate::commands::{self, ClearBtPairConfirmation};
use crate::error::CoreError;
use crate::ota::{
    OtaConfig, OtaError, OtaPreFlightContext, OtaProgress, OtaReport,
    run_ble_ota_with_progress_and_caps,
};
use crate::session;

/// `flash_fot_ble` 取消安全 RAII 守卫：
/// 即便外层 Future 在传输或 5 s `HoldingPostCommit` 期间被 drop/取消，也确保重置保守能力、
/// 清空易失蓝牙会话状态并驱逐 `st.ble`（不主动 `disconnect()`，交由不可取消的 `hold_guard` 完成保连与断连）。
struct FlashOtaCleanupGuard<'a> {
    controller: &'a Mm3aController,
    st: Option<tokio::sync::MutexGuard<'a, crate::session::SessionState>>,
}

impl Drop for FlashOtaCleanupGuard<'_> {
    fn drop(&mut self) {
        if let Some(mut st) = self.st.take() {
            st.last_ble_input_switch_at = None;
            st.last_ble_input_switch_target = None;
            st.reset_volatile_bt_session_state();
            self.controller
                .last_input_switch_ms
                .store(0, Ordering::Release);
            self.controller.reset_capabilities_conservative();
            let _ = st.ble.take();
            self.controller.sync_transport_mirrors_locked(&st);
        }
    }
}

impl Mm3aController {
    /// 对候选 USB HID 句柄执行无锁只读探活（`HID 0x03 FirmwareVersion`），验证管道真实可响应。
    ///
    /// 物理身份拒绝（ADR-007）或 `WebHID` 串包冲突等严重错误直接透传；仅传输 `Io`/`Timeout`/`Disconnected` 返回 `Ok(false)`。
    pub async fn probe_hid_liveness(&self, hid: &dyn HidTransport) -> Result<bool, CoreError> {
        session::verify_hid_identity(hid)?;
        let fw_req = hid::encode_hid_read(HidCommand::FirmwareVersion, &[])?;
        match session::hid_exchange_locked(hid, &fw_req, self.timing.hid_read_timeout_ms).await {
            Ok(Some(buf)) => {
                let _ = hid::decode_firmware_version_response(&buf)?;
                Ok(true)
            }
            Ok(None) => Ok(false),
            Err(err) if commands::is_recoverable_hid_transport_error(&err) => Ok(false),
            Err(err) => Err(err),
        }
    }

    /// 先在会话锁外验证候选 USB HID 句柄健康可响应，再晋升挂载进控制器；
    /// 探活失败时原样保持当前会话（不挂载僵死 HID、不干扰已连接的 BLE 链路）。
    pub async fn attach_hid_if_healthy(
        &self,
        hid: Arc<dyn HidTransport>,
    ) -> Result<bool, CoreError> {
        self.session.verify_current_live()?;
        if !self.probe_hid_liveness(hid.as_ref()).await? {
            tracing::warn!("候选 USB HID 句柄探活失败，跳过挂载以保护既有会话");
            return Ok(false);
        }
        self.session.verify_current_live()?;
        self.attach_hid(hid).await;
        Ok(true)
    }

    /// 读取 `HID 0x26 page=0` 或 `BLE GAIA F31 op 0x07` 原子状态快照（始终实测硬件并清空一次性探测快照缓存）。
    pub async fn read_v2_snapshot(&self, fw_version: &str) -> Result<DeviceSnapshot, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::read_v2_snapshot_locked(&mut st, &caps, self.timing, fw_version).await;
        if let Ok(ref snap) = res
            && snap.usb_keepalive_enabled
        {
            st.usb_keepalive_ram_armed = true;
        }
        self.finish_ble_op(st, res).await
    }

    /// 按当前固件轨道能力读取全只读设备快照：
    /// - 紧接能力探测后的首次读取（`<= 1,500 ms` 且同代际）直接消费探测阶段顺带解码的一次性快照，消除重复启动往返；
    /// - `V2Full`/`V2Debug` 走 `HID 0x26` / `GAIA F31` 原子快照；
    /// - `Stock125`/`V2Lite` 仅发送只读查询（BLE `F0`/`F5`/`F14`/`F16`/`F30` 及 `v2-lite` `F23`/`HID 0x30`、原厂 `HID 0x23`）组合真实状态。
    pub async fn read_device_snapshot(
        &self,
        fallback_fw_version: &str,
    ) -> Result<DeviceSnapshot, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let fw_version = self
            .probed_firmware_version()
            .unwrap_or_else(|| fallback_fw_version.to_owned());
        let current_gen = self.session.current_bound_generation();
        let cached = st
            .probed_snapshot
            .take()
            .filter(|entry| entry.is_fresh(current_gen, caps.track));
        let res = if let Some(entry) = cached {
            commands::consume_probed_v2_snapshot_locked(
                &mut st,
                &caps,
                self.timing,
                &fw_version,
                entry,
            )
            .await
        } else if caps.supports_hid_snapshot || caps.supports_ble_gaia_f31 {
            commands::read_v2_snapshot_locked(&mut st, &caps, self.timing, &fw_version).await
        } else {
            commands::read_stock_or_lite_snapshot_locked(&mut st, &caps, self.timing, &fw_version)
                .await
        };
        if let Ok(ref snap) = res
            && snap.usb_keepalive_enabled
        {
            st.usb_keepalive_ram_armed = true;
        }
        self.finish_ble_op(st, res).await
    }

    /// 读取 `HID 0x3B`（`v2.1` 含蓝牙编解码/延迟/游戏模式/连接数）、`HID 0x26 page=1` 或 `BLE F31 op 0x0A` 实时立体声 VU 遥测。
    pub async fn read_vu_telemetry(&self) -> Result<StereoVuTelemetry, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let res = commands::read_vu_telemetry_locked(&mut st, &caps, self.timing).await;
        self.finish_ble_op(st, res).await
    }

    /// 读取 `HID 0x29` 开机默认输入源与标志位配置。
    pub async fn read_boot_config(&self) -> Result<BootConfig, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        let caps = self.capabilities();
        let res = commands::read_boot_config_locked(&mut st, &caps, self.timing).await;
        if let Ok(ref cfg) = res {
            st.usb_keepalive_ram_armed = cfg.usb_keepalive_enabled();
        }
        self.finish_ble_op(st, res).await
    }

    /// 写入 `v2-full` 开机默认输入源与持久化标志位（`HID 0x29` / `GAIA F31 op 0x09`）。
    pub async fn set_boot_config(
        &self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
    ) -> Result<BootConfig, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_boot_config_locked(
            &mut st,
            &caps,
            self.timing,
            boot_default_source,
            flags_mask,
            flags_val,
        )
        .await;
        if let Ok(ref cfg) = res {
            st.usb_keepalive_ram_armed = cfg.usb_keepalive_enabled();
        }
        self.finish_ble_op(st, res).await
    }

    /// 写入 `v2-full` 开机默认输入源与标志位并显式指定持久性模式（`Temporary` / `Persistent`）。
    pub async fn set_boot_config_with_persistence(
        &self,
        boot_default_source: Option<InputSource>,
        flags_mask: u8,
        flags_val: u8,
        persistence: PersistenceMode,
    ) -> Result<BootConfig, CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_boot_config_with_persistence_locked(
            &mut st,
            &caps,
            self.timing,
            boot_default_source,
            flags_mask,
            flags_val,
            persistence,
        )
        .await;
        if let Ok(ref cfg) = res {
            st.usb_keepalive_ram_armed = cfg.usb_keepalive_enabled();
        }
        self.finish_ble_op(st, res).await
    }

    /// 设置提示音静音与音量（严格处理勘误 E-12 的 HID `0x2B` 与 GAIA `F14` 极性差异）。
    pub async fn set_prompt_tone(&self, muted: bool, volume: u8) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_prompt_tone_locked(&mut st, &caps, muted, volume).await;
        self.finish_ble_op(st, res).await
    }

    /// 按固件真实能力设置提示音静音与持久性模式（`v2-full+` 经 `boot_config` + 运行时通道双模式支持）。
    pub async fn set_prompt_tone_with_persistence(
        &self,
        muted: bool,
        volume: u8,
        persistence: PersistenceMode,
    ) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_prompt_tone_with_persistence_locked(
            &mut st,
            &caps,
            self.timing,
            muted,
            volume,
            persistence,
        )
        .await;
        self.finish_ble_op(st, res).await
    }

    /// 设置倒计时关机定时器（`HID 0x2E`）。
    pub async fn set_off_timer(&self, enabled: bool, minutes: u8) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        commands::set_off_timer_locked(&st, enabled, minutes).await
    }

    /// 开关 Sony LDAC 96 kHz（`BLE GAIA F16`），受蓝牙一拖二 Labs 内存互斥护栏保护。
    pub async fn set_ldac(&self, enabled: bool) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_ldac_locked(&mut st, &caps, self.timing, enabled).await;
        self.finish_ble_op(st, res).await
    }

    /// 立即关机（USB `HID 0x2F` 或 BLE `GAIA F24`）。
    pub async fn power_off(&self) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::power_off_locked(&mut st, &caps).await;
        self.finish_ble_op(st, res).await
    }

    /// 原厂 `HID 0x05`：清空蓝牙配对表并立即关机（勘误 E-11，仅接受显式 `ClearBtPairConfirmation::Confirmed`）。
    pub async fn clear_bt_pair_and_power_off(
        &self,
        confirm: ClearBtPairConfirmation,
    ) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        commands::clear_bt_pair_and_power_off_locked(&mut st, confirm).await
    }

    /// 开关 `v2.1` 蓝牙低延迟游戏模式（返回 `(enabled, latency_ms)`）。
    pub async fn set_bt_game_mode(&self, enabled: bool) -> Result<(bool, u16), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_bt_game_mode_locked(&mut st, &caps, self.timing, enabled).await;
        self.finish_ble_op(st, res).await
    }

    /// 使用强类型 [`PersistenceMode`] 开关 `v2.1` 蓝牙低延迟游戏模式。
    pub async fn set_bt_game_mode_with_persistence(
        &self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<(bool, u16), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_bt_game_mode_with_persistence_locked(
            &mut st,
            &caps,
            self.timing,
            enabled,
            persistence,
        )
        .await;
        self.finish_ble_op(st, res).await
    }

    /// 触发 `v2.1` 远程进入蓝牙配对模式（`HID 0x3C sub_op=0x02` / `GAIA F31 op 0x0C`）。
    pub async fn bt_enter_pairing(&self) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::bt_enter_pairing_locked(&mut st, &caps, self.timing).await;
        self.finish_ble_op(st, res).await
    }

    /// 触发 `v2.1` 不关机清除蓝牙配对表 PDL（`HID 0x3C sub_op=0x03` / `GAIA F31 op 0x0D`）。
    pub async fn bt_clear_pdl(&self) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::bt_clear_pdl_locked(&mut st, &caps, self.timing).await;
        self.finish_ble_op(st, res).await
    }

    /// 开关 `v2.1` 蓝牙一拖二 Labs 实验模式（强制校验风险确认与 Sony LDAC 内存保护互斥策略）。
    pub async fn set_multipoint_labs(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
    ) -> Result<(bool, bool), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_multipoint_labs_locked(
            &mut st,
            &caps,
            self.timing,
            enabled,
            acknowledge_labs_risk,
            disable_ldac_automatically,
        )
        .await;
        self.finish_ble_op(st, res).await
    }

    /// 使用强类型 [`PersistenceMode`] 开关 `v2.1` 蓝牙一拖二 Labs 实验模式。
    pub async fn set_multipoint_labs_with_persistence(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: PersistenceMode,
    ) -> Result<(bool, bool), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_multipoint_labs_with_persistence_locked(
            &mut st,
            &caps,
            self.timing,
            enabled,
            acknowledge_labs_risk,
            disable_ldac_automatically,
            persistence,
        )
        .await;
        self.finish_ble_op(st, res).await
    }

    /// 配置 `v2-full` WS2812B 调光与自定义 24-bit RGB。
    pub async fn set_led_config(&self, cfg: &LedConfig) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_led_config_locked(&mut st, &caps, self.timing, cfg).await;
        self.finish_ble_op(st, res).await
    }

    /// 使用强类型 [`PersistenceMode`] 配置 `v2-full` WS2812B LED。
    pub async fn set_led_config_with_persistence(
        &self,
        cfg: &LedConfig,
        persistence: PersistenceMode,
    ) -> Result<(), CoreError> {
        let mut adjusted = *cfg;
        adjusted.persist = persistence.as_bool();
        self.set_led_config(&adjusted).await
    }

    /// 开关 `v2-full` 动态自动休眠。
    pub async fn set_auto_sleep(&self, enabled: bool) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_auto_sleep_locked(&mut st, &caps, self.timing, enabled).await;
        self.finish_ble_op(st, res).await
    }

    /// 使用强类型 [`PersistenceMode`] 开关 `v2-full` 动态自动休眠。
    pub async fn set_auto_sleep_with_persistence(
        &self,
        enabled: bool,
        persistence: PersistenceMode,
    ) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_auto_sleep_with_persistence_locked(
            &mut st,
            &caps,
            self.timing,
            enabled,
            persistence,
        )
        .await;
        self.finish_ble_op(st, res).await
    }

    /// 设置 `v2-full` 自动休眠超时秒数（`HID 0x2A` / `GAIA F31 op 0x02`）。
    pub async fn set_sleep_timeout(&self, timeout_sec: u16) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res =
            commands::set_sleep_timeout_locked(&mut st, &caps, self.timing, timeout_sec).await;
        self.finish_ble_op(st, res).await
    }

    /// 使用强类型 [`PersistenceMode`] 设置 `v2-full` 自动休眠超时秒数。
    pub async fn set_sleep_timeout_with_persistence(
        &self,
        timeout_sec: u16,
        persistence: PersistenceMode,
    ) -> Result<(), CoreError> {
        self.session.verify_current_live()?;
        let mut st = self.lock_session_state().await;
        self.session.verify_current_live()?;
        st.invalidate_probed_snapshot();
        let caps = self.capabilities();
        let res = commands::set_sleep_timeout_with_persistence_locked(
            &mut st,
            &caps,
            self.timing,
            timeout_sec,
            persistence,
        )
        .await;
        self.finish_ble_op(st, res).await
    }

    /// 通过 `BLE FF15` 执行安全固件刷写（独占单拥有者锁，支持实时 `watch` 进度）。
    pub async fn flash_fot_ble(
        &self,
        fot_bytes: &[u8],
        ctx: OtaPreFlightContext,
        cfg: &OtaConfig,
        progress_tx: Option<watch::Sender<OtaProgress>>,
    ) -> Result<OtaReport, CoreError> {
        self.session.verify_current_live()?;
        let st = self.session.state.lock().await;
        self.session.verify_current_live()?;
        // 物理 USB HID 句柄仍挂载时无条件拦截 BLE OTA，绝不盲信调用方声明的 usb_cable_disconnected。
        if st.hid.is_some() {
            return Err(OtaError::UsbCableStillConnected.into());
        }
        let ble = st
            .ble
            .as_ref()
            .map(Arc::clone)
            .ok_or(CoreError::BleNotConnected)?;
        let known_caps = (!self.needs_capability_probe()).then(|| self.capabilities());
        let mut cleanup = FlashOtaCleanupGuard {
            controller: self,
            st: Some(st),
        };
        let res =
            run_ble_ota_with_progress_and_caps(ble, fot_bytes, ctx, cfg, progress_tx, known_caps)
                .await;
        let evicted_ble = if let Some(mut st) = cleanup.st.take() {
            st.last_ble_input_switch_at = None;
            st.last_ble_input_switch_target = None;
            st.reset_volatile_bt_session_state();
            self.last_input_switch_ms.store(0, Ordering::Release);
            // 无论 OTA 成败均重置为保守 Stock125 并清空已探测元数据，防止回滚后残留旧轨道能力。
            self.reset_capabilities_conservative();
            if res.is_ok() {
                // 成功收尾时在持锁期内驱逐 st.ble，杜绝解锁到 disconnect_ble() 之间的抢锁窗口。
                let prev = st.ble.take();
                self.sync_transport_mirrors_locked(&st);
                prev
            } else {
                self.take_disconnected_ble_locked(&mut st)
            }
        } else {
            None
        };
        if let Some(ble) = evicted_ble {
            let _ = ble.disconnect().await;
        }
        Ok(res?)
    }
}
