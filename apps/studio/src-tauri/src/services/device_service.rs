//! 设备硬件读写、写后对账、离线预览模拟、声学计算卸载、社区桥接委托与 I2C/RAM 诊断服务。
//!
//! 关键不变量：
//! - 热路径写入经 `resolve_active_backend()` 直接读取原子 `daemon_reachable`，零串行 `daemon.ping().await`；
//! - 任一守护进程 RPC 遇连接/IO 失败立即清零 `daemon_reachable`，并在进程内 `Mm3aController` 有活跃链路时透明回退；
//! - 所有用户控制写入刷新 `mm3a_core::session::record_user_control_op()`，触发后台 3 秒轮询 1.5 秒退避让路。

#[cfg(any(desktop, test))]
use std::collections::BTreeMap;
#[cfg(any(desktop, test))]
use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mm3a_core::session::record_user_control_op;
#[cfg(any(desktop, test))]
use mm3a_core::{AcmI2cReadRequest, AcmI2cWriteRequest, RamSnapshotRegion};
use mm3a_core::{ClearBtPairConfirmation, CoreError, Mm3aController, PreGainWritePurpose};
#[cfg(desktop)]
use mm3a_daemon::RpcMethod;
#[cfg(all(desktop, not(test)))]
use mm3a_daemon::{NativeDiscoverySource, refresh_native_transports};
use mm3a_protocol::constants::{
    LED_BRIGHTNESS_MAX, LR_BALANCE_MAX_DB, LR_BALANCE_MIN_DB, LR_BALANCE_STEP_DB, MASTER_VOL_MAX,
    OFF_TIMER_MAX_MINUTES, OFF_TIMER_MIN_MINUTES, PEQ_BAND_COUNT, SLEEP_TIMEOUT_MAX_SEC,
    SLEEP_TIMEOUT_MIN_SEC,
};
#[cfg(any(desktop, test))]
use mm3a_protocol::{DebugRingLog, V2_NVRAM_CRC_OFFSET, V2NvramConfig};
use mm3a_protocol::{
    DeviceCapabilities, EqPreset, FilterType, FirmwareTrack, InputSource, LedConfig, LedMode,
    MuteAction, PeqBand, PersistenceMode, SleepConfig, V2_FLAG_BOOT_SOURCE_OVERRIDE,
    V2_FLAG_USB_KEEPALIVE, VolumeCommand, recommended_pre_gain_db,
};
use serde_json::{Value, json};

#[cfg(any(desktop, test))]
use crate::bridge::{
    current_iso8601_utc, format_acm_register_snapshot, validate_acm_single_read,
    validate_acm_single_write,
};
use crate::bridge::{export_apo_text_command, import_apo_text_command, solve_autoeq_command};
use crate::dto::{
    ApoImportResult, AutoEqSolveRequest, AutoEqSolveResult, CommunityCommentDto,
    CommunityFavoriteResultDto, CommunityLikeResultDto, CommunityLoginRequest,
    CommunityPresetPageDto, CommunityPresetRemoteDto, CommunityRegionDto, CommunityRegisterRequest,
    CommunityRegisterResultDto, CommunitySessionDto, CommunityTagDto, FrPointDto,
    OfficialFrCatalogDto, PublishPresetRequest, SwitchActionPayload, SwitchPersistenceRequest,
};
#[cfg(any(desktop, test))]
use crate::dto::{DebugRamSnapshotDto, DebugRingEventDto, I2cRegisterSnapshotDto};
use crate::error::{CommandError, ErrorCode};
use crate::services::backend_router::ActiveBackend;
#[cfg(desktop)]
use crate::services::backend_router::{
    query_daemon_transport_status, require_daemon_rpc_bool, require_daemon_rpc_f32,
    require_daemon_rpc_u8, require_daemon_rpc_u16,
};
#[cfg(feature = "dev-debug")]
use crate::snapshot::is_ota_phase_active;
use crate::snapshot::model::SAMPLE_RATE_48K_HZ;
use crate::snapshot::validators::{
    validate_and_sort_peq_bands_with_limit, validate_peq_band_with_limit, validate_pre_gain_db,
};
use crate::snapshot::{
    SnapshotNotifier, StudioSnapshotDto, StudioState, firmware_version_for_track,
    normalize_display_peq_bands, preset_gains, signed_balance_to_attenuation_pair,
    volume_step_to_db,
};
use crate::switch_policy::{SwitchPersistenceMode, resolve_switch_persistence_for_track};

const LR_BALANCE_STEPS_PER_DB: f32 = 1.0 / LR_BALANCE_STEP_DB;
/// 首帧快照遇到后台在途快速 USB 探测时的最大有界等待窗口（慢速 BLE 扫描期直接 0 ms 跳过）。
const INITIAL_USB_DISCOVERY_WAIT_MS: u64 = 250;
/// 纯 BLE 模式下允许连续 `ble_timeout` 且轻探活验证失活后才驱逐健康连接句柄的阈值。
const MAX_CONSECUTIVE_BLE_TIMEOUTS_BEFORE_EVICT: u32 = 3;
const BT_CODEC_AAC_SEID: u8 = 2;

struct BleScanFlagGuard<'a>(&'a AtomicBool);

impl Drop for BleScanFlagGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl StudioState {
    pub(crate) async fn refresh_in_process_controller_if_enabled(
        &self,
        ctrl: &Arc<Mm3aController>,
        allow_ble_scan: bool,
    ) {
        if self.native_discovery_enabled() && !self.is_ota_active() {
            let _guard = self.discovery_lock.lock().await;
            #[cfg(all(desktop, not(test)))]
            {
                let source = NativeDiscoverySource::default();
                let _ = refresh_native_transports(ctrl, &source, allow_ble_scan).await;
            }
            #[cfg(not(all(desktop, not(test))))]
            {
                let _ = (ctrl, allow_ble_scan);
            }
        }
    }

    /// 异步刷新真实后端状态（优先运行中的 `mm3a-daemon`，不可达时自动回退进程内 `Mm3aController`；失败保持 Fail-Closed 离线态）。
    #[cfg(test)]
    pub async fn refresh_snapshot_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        self.refresh_snapshot_with_ble_scan(false).await
    }

    async fn probe_or_reuse_controller_capabilities(
        &self,
        ctrl: &Arc<Mm3aController>,
        allow_native_discovery: bool,
    ) -> Result<Option<DeviceCapabilities>, CommandError> {
        // 同一连接代际内已探测确认的能力轨道直接复用，并依赖控制器锁内双重检查消除并发冷启重复探测。
        match ctrl.probe_capabilities_if_needed().await {
            Ok(caps) => Ok(Some(caps)),
            Err(
                CoreError::NoTransportConnected
                | CoreError::HidNotConnected
                | CoreError::BleNotConnected,
            ) => Ok(None),
            Err(err)
                if matches!(err, CoreError::Transport(_))
                    && !err.is_identity_rejected()
                    && allow_native_discovery =>
            {
                self.release_controller_transports().await;
                Ok(None)
            }
            Err(err) => Err(err.into()),
        }
    }

    #[allow(clippy::too_many_lines)]
    async fn refresh_from_controller(
        &self,
        ctrl: &Arc<Mm3aController>,
        allow_native_discovery: bool,
        allow_ble_scan: bool,
        respect_input_switch_quiet: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        // 用户刚完成输入源切换处于固件静默保护窗内时，非强制刷新直接返回缓存快照，
        // 避免前端 150 ms 盲刷新或后台轮询插队抢锁、灌满固件 4 槽 BLE RX 队列。
        if respect_input_switch_quiet
            && !allow_ble_scan
            && !ctrl.needs_capability_probe()
            && ctrl.is_in_input_switch_quiet_window()
            && let Ok(cached) = self.snapshot()
            && cached.connected
        {
            return Ok(cached);
        }

        if allow_native_discovery && !self.is_ota_active() {
            // 仅在慢速 BLE 扫描占用发现锁时立即跳过；若仅是启动瞬间的快速 USB 探测在途，
            // 短时有界等待其完成可避免首帧快照抢跑返回假离线并在数十毫秒后触发整页重排。
            let acquired_guard =
                if !allow_ble_scan && !self.ble_scan_in_progress.load(Ordering::Acquire) {
                    tokio::time::timeout(
                        std::time::Duration::from_millis(INITIAL_USB_DISCOVERY_WAIT_MS),
                        self.discovery_lock.lock(),
                    )
                    .await
                    .ok()
                } else {
                    self.discovery_lock.try_lock().ok()
                };

            if let Some(_guard) = acquired_guard {
                let _ble_guard = if allow_ble_scan {
                    self.ble_scan_in_progress.store(true, Ordering::Release);
                    Some(BleScanFlagGuard(&self.ble_scan_in_progress))
                } else {
                    None
                };
                #[cfg(all(desktop, not(test)))]
                {
                    let source = NativeDiscoverySource::default();
                    let _ = refresh_native_transports(ctrl, &source, allow_ble_scan).await;
                }
                #[cfg(not(all(desktop, not(test))))]
                {
                    let _ = allow_ble_scan;
                }
            }
        }
        let (has_hid, has_ble) = ctrl.transport_status().await;
        if has_hid || has_ble {
            let transport_mode = match (has_hid, has_ble) {
                (true, true) => "usb_hid+ble_gaia",
                (true, false) => "usb_hid",
                (false, true) => "ble_gaia",
                (false, false) => "disconnected",
            };
            let Some(caps) = self
                .probe_or_reuse_controller_capabilities(ctrl, allow_native_discovery)
                .await?
            else {
                return self.transition_disconnected_if_needed();
            };
            let fw_ver = firmware_version_for_track(caps.track);
            let hw_snap = if caps.supports_hid_snapshot || caps.supports_ble_gaia_f31 {
                match ctrl.read_v2_snapshot(fw_ver).await {
                    Ok(snap) => Some(snap),
                    Err(err @ CoreError::HidCommandCollision { .. }) => return Err(err.into()),
                    Err(_) => None,
                }
            } else {
                None
            };
            let vu = if caps.supports_hid_snapshot || caps.supports_ble_gaia_f31 {
                match ctrl.read_vu_telemetry().await {
                    Ok(telemetry) => Some(telemetry),
                    Err(err @ CoreError::HidCommandCollision { .. }) => return Err(err.into()),
                    Err(_) => None,
                }
            } else {
                None
            };
            if hw_snap.is_some() || vu.is_some() || !caps.supports_ble_gaia_f31 {
                self.reset_consecutive_ble_timeouts();
            }
            let (prev_connected, prev_track) =
                self.lock().map_or((false, FirmwareTrack::Stock125), |s| {
                    (s.connected, s.firmware_track)
                });
            // 仅在首次连机、断线重连、固件轨变化或尚未完成水合时回读硬件真实 PEQ，
            // 正常后台/20Hz 轮询直接复用已水合缓存，避免多余 8/18 段 HID/BLE 往返。
            let should_read_peq =
                !prev_connected || prev_track != caps.track || !self.is_peq_bands_hydrated();
            let hydrated_peq = if should_read_peq {
                match ctrl.read_all_peq_bands().await {
                    Ok(raw_bands) => {
                        self.set_peq_bands_hydrated(true);
                        Some(normalize_display_peq_bands(raw_bands))
                    }
                    Err(err) => {
                        self.set_peq_bands_hydrated(false);
                        tracing::warn!(
                            error = %err,
                            transport_mode,
                            track = ?caps.track,
                            "直连控制器回读硬件 PEQ 失败，将在下次刷新重试"
                        );
                        None
                    }
                }
            } else {
                None
            };
            if prev_connected {
                tracing::debug!(
                    transport_mode,
                    track = ?caps.track,
                    "刷新直连控制器设备快照"
                );
            } else {
                tracing::info!(
                    transport_mode,
                    track = ?caps.track,
                    max_peq_bands = caps.max_peq_bands,
                    "直连控制器已连接 MM3A 设备"
                );
            }
            return self.apply_or_keep_snapshot(|snap| {
                if let Some(hw) = &hw_snap {
                    snap.apply_hardware_snapshot(hw, vu, transport_mode, has_hid);
                } else {
                    snap.connected = true;
                    transport_mode.clone_into(&mut snap.transport_mode);
                    snap.can_control_off_timer = has_hid;
                    snap.firmware_track = caps.track;
                    firmware_version_for_track(caps.track).clone_into(&mut snap.firmware_version);
                    snap.capabilities = caps.clone();
                    if let Some(t) = vu {
                        if let Some(gm) = t.bt_game_mode {
                            snap.bt_game_mode = gm;
                        }
                        snap.vu = Some(t);
                    } else {
                        snap.vu = None;
                    }
                    snap.refresh_stream();
                }
                if let Some(bands) = hydrated_peq.as_ref() {
                    snap.apply_hardware_peq_bands(bands.clone());
                }
            });
        }
        self.transition_disconnected_if_needed()
    }

    #[allow(clippy::too_many_lines)]
    pub async fn refresh_snapshot_with_ble_scan(
        &self,
        allow_ble_scan: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if self.is_preview_active() {
            return self.snapshot();
        }

        #[cfg(feature = "dev-debug")]
        if let Some(mock_ctrl) = self.dev_debug.mock_controller() {
            return self
                .refresh_from_controller(&mock_ctrl, false, allow_ble_scan, true)
                .await;
        }

        // 1. 桌面端优先尝试运行中的本地 mm3a-daemon（并刷新原子 daemon_reachable 缓存供热路径零 ping 路由）。
        #[cfg(desktop)]
        if let Some(daemon) = &self.daemon_backend {
            if self.probe_daemon_reachable(daemon).await {
                if let Ok((_rev, track, caps)) = daemon.probe().await {
                    let (prev_connected, prev_track) =
                        self.lock().map_or((false, FirmwareTrack::Stock125), |s| {
                            (s.connected, s.firmware_track)
                        });
                    let (has_hid, _has_ble) = query_daemon_transport_status(daemon).await?;
                    if prev_connected {
                        tracing::debug!(track = ?track, has_hid, "刷新 mm3a-daemon 设备快照");
                    } else {
                        tracing::info!(
                            track = ?track,
                            has_hid,
                            max_peq_bands = caps.max_peq_bands,
                            "已通过 mm3a-daemon 连接 MM3A 设备"
                        );
                    }
                    let hw_snap = daemon.snapshot().await.ok().map(|(_, s)| s);
                    let vu = daemon.read_vu_telemetry().await.ok().map(|(_, v)| v);
                    let should_read_peq =
                        !prev_connected || prev_track != track || !self.is_peq_bands_hydrated();
                    let hydrated_peq = if should_read_peq {
                        match daemon.read_peq_bands().await {
                            Ok((_rev, raw_bands)) => {
                                self.set_peq_bands_hydrated(true);
                                Some(normalize_display_peq_bands(raw_bands))
                            }
                            Err(err) => {
                                self.set_peq_bands_hydrated(false);
                                tracing::warn!(
                                    error = %err,
                                    track = ?track,
                                    "通过 mm3a-daemon 回读硬件 PEQ 失败，将在下次刷新重试"
                                );
                                None
                            }
                        }
                    } else {
                        None
                    };
                    return self.apply_or_keep_snapshot(|snap| {
                        if let Some(hw) = &hw_snap {
                            snap.apply_hardware_snapshot(hw, vu, "daemon_rpc", has_hid);
                        } else {
                            snap.connected = true;
                            "daemon_rpc".clone_into(&mut snap.transport_mode);
                            snap.can_control_off_timer = has_hid;
                            snap.firmware_track = track;
                            firmware_version_for_track(track)
                                .clone_into(&mut snap.firmware_version);
                            snap.capabilities = caps.clone();
                            if let Some(t) = vu {
                                if let Some(gm) = t.bt_game_mode {
                                    snap.bt_game_mode = gm;
                                }
                                snap.vu = Some(t);
                            }
                            snap.refresh_stream();
                        }
                        if let Some(bands) = hydrated_peq.as_ref() {
                            snap.apply_hardware_peq_bands(bands.clone());
                        }
                    });
                }
                return self.transition_disconnected_if_needed();
            }
            if self.controller.is_none() {
                return self.transition_disconnected_if_needed();
            }
        }

        // 2. daemon 不可达或未配置时，自动切换至进程内单拥有者 Mm3aController。
        if let Some(ctrl) = &self.controller {
            return self
                .refresh_from_controller(
                    ctrl,
                    self.native_discovery_enabled(),
                    allow_ble_scan,
                    true,
                )
                .await;
        }

        self.snapshot()
    }

    /// 异步刷新并在 `revision` 发生变化时触发快照广播回调（供后台事件订阅与测试共用）。
    #[cfg(all(unix, test))]
    pub async fn refresh_snapshot_with_notifier(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.refresh_snapshot_with_notifier_and_ble(on_snapshot_updated, false)
            .await
    }

    pub async fn refresh_snapshot_with_notifier_and_ble(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
        allow_ble_scan: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let prev_revision = self.lock()?.revision;
        let updated = self.refresh_snapshot_with_ble_scan(allow_ble_scan).await?;
        if updated.revision != prev_revision
            && let Some(cb) = on_snapshot_updated
        {
            cb(&updated);
        }
        Ok(updated)
    }

    /// 面向前端主动拉取或点击「立即重试连接 / 刷新设备」：
    /// 若存在真实后端，先清除手动预览覆写；仅执行快速非阻塞的 daemon/USB HID 探测并立即返回权威快照
    /// （含 `platform` 与 `preferences`），耗时的 BLE 发现交由后台异步监控任务完成后推送，绝不阻塞首屏。
    pub async fn refresh_snapshot_for_user_request(
        &self,
        on_snapshot_updated: Option<&SnapshotNotifier>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if (self.has_daemon_backend()
            || self.controller.is_some()
            || self.has_dev_mock_controller())
            && self.is_preview_active()
            && let Ok(mut flag) = self.preview_active.lock()
        {
            *flag = false;
            self.set_peq_bands_hydrated(false);
        }
        let prev_revision = self.lock()?.revision;
        let updated = self.refresh_snapshot_with_ble_scan(false).await?;
        if updated.revision != prev_revision
            && let Some(cb) = on_snapshot_updated
        {
            cb(&updated);
        }
        Ok(updated)
    }

    // ========================================================================
    // 同步状态控制与校验方法（兼顾本地单元测试与预览模式，未连接时严格 Fail-Closed）
    // ========================================================================

    pub fn set_input_source(
        &self,
        input_source: InputSource,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_input_switch
                && !snap.capabilities.supports_ble_gaia_f23
            {
                return Err(CommandError::unsupported_capability(
                    "input_source_switch",
                    FirmwareTrack::V2Lite,
                    snap.firmware_track,
                ));
            }
            snap.input_source = input_source;
            snap.refresh_stream();
            Ok(())
        })
    }

    #[cfg(test)]
    pub fn set_master_volume(&self, volume: u8) -> Result<StudioSnapshotDto, CommandError> {
        self.set_master_volume_preview(volume, false)
    }

    fn set_master_volume_preview(
        &self,
        volume: u8,
        persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if volume > MASTER_VOL_MAX {
            return Err(CommandError::invalid_args(
                format!("主音量档位必须在 0..={MASTER_VOL_MAX} 之间，实际为 {volume}"),
                Some(json!({
                    "reason": "master_volume_out_of_range",
                    "volume": volume,
                    "max": MASTER_VOL_MAX,
                })),
            ));
        }
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if snap.capabilities.has_stock_pre_gain_flash_wear_bug {
                return Err(CommandError::flash_protection_blocked(
                    "set_master_volume",
                    "原厂 1.2.5 下高频音量写入会擦写不可更换的内部 SPI NOR Flash（ADR-002）；已硬锁止，请升级至 v2-lite/v2-full",
                ));
            }
            if !snap.capabilities.supports_hid_master_vol
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "master_volume",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.master_volume = volume;
            snap.volume_db = volume_step_to_db(volume);
            if !persist && volume > 0 && snap.muted {
                snap.muted = false;
            }
            Ok(())
        })
    }

    pub fn set_mute(&self, muted: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if snap.capabilities.has_stock_pre_gain_flash_wear_bug {
                return Err(CommandError::flash_protection_blocked(
                    "set_mute",
                    "原厂 1.2.5 下通过 HID 0x23 反复静音会磨损内置 SPI NOR Flash（ADR-002）；请升级至 v2-lite/v2-full",
                ));
            }
            if !snap.capabilities.supports_hid_master_vol
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "master_volume",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.muted = muted;
            Ok(())
        })
    }

    pub fn set_lr_reverse(&self, reversed: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_lr_reverse
                && !snap.capabilities.supports_ble_gaia_f30
            {
                return Err(CommandError::unsupported_capability(
                    "lr_reverse",
                    FirmwareTrack::V2Lite,
                    snap.firmware_track,
                ));
            }
            snap.lr_reverse = reversed;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_auto_sleep(&self, sleep: SleepConfig) -> Result<StudioSnapshotDto, CommandError> {
        if sleep.timeout_sec != 0
            && !(SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&sleep.timeout_sec)
        {
            return Err(CommandError::invalid_args(
                format!(
                    "自动休眠超时秒数必须为 0（原厂默认）或 {SLEEP_TIMEOUT_MIN_SEC}..={SLEEP_TIMEOUT_MAX_SEC}，实际为 {}",
                    sleep.timeout_sec
                ),
                Some(json!({
                    "reason": "auto_sleep_timeout_out_of_range",
                    "timeoutSec": sleep.timeout_sec,
                    "minSec": SLEEP_TIMEOUT_MIN_SEC,
                    "maxSec": SLEEP_TIMEOUT_MAX_SEC,
                })),
            ));
        }
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_auto_sleep
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "auto_sleep",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.sleep.auto_sleep_enabled = sleep.auto_sleep_enabled;
            snap.sleep.timeout_sec = sleep.timeout_sec;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_off_timer(
        &self,
        enabled: bool,
        minutes: u8,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if enabled && !(OFF_TIMER_MIN_MINUTES..=OFF_TIMER_MAX_MINUTES).contains(&minutes) {
            return Err(CommandError::invalid_args(
                format!(
                    "开启倒计时关机时分钟数必须在 {OFF_TIMER_MIN_MINUTES}..={OFF_TIMER_MAX_MINUTES} 之间"
                ),
                Some(json!({
                    "reason": "off_timer_minutes_invalid",
                    "minutes": minutes,
                    "minMinutes": OFF_TIMER_MIN_MINUTES,
                    "maxMinutes": OFF_TIMER_MAX_MINUTES,
                })),
            ));
        }
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            // 倒计时关机（HID 0x2E）属于全轨道支持的 USB HID 纯 RAM 原语，不依赖 v2-full 自动休眠，
            // 仅要求当前具备有效 USB HID 链路（can_control_off_timer == true）。
            if !snap.can_control_off_timer {
                return Err(CommandError::device_not_found(
                    "倒计时关机仅支持通过 USB-C 连接设置，纯蓝牙模式下不可用",
                    Some(json!({ "reason": "hid_not_connected" })),
                ));
            }
            snap.sleep.off_timer_enabled = enabled;
            snap.sleep.off_timer_minutes = if enabled { minutes } else { 0 };
            Ok(())
        })
    }

    pub fn set_eq_preset(&self, preset: EqPreset) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.eq_preset = preset;
            if let Some(gains) = preset_gains(preset) {
                for (band, gain) in snap.peq_bands.iter_mut().zip(gains) {
                    band.gain_db = gain;
                    band.filter_type = FilterType::Peaking;
                }
                let sample_rate = f64::from(snap.stream.sample_rate_hz);
                snap.pre_gain_db = recommended_pre_gain_db(&snap.peq_bands, sample_rate);
            }
            Ok(())
        })
    }

    pub fn set_peq_band(&self, band: PeqBand) -> Result<StudioSnapshotDto, CommandError> {
        let max_bands = usize::from(self.lock()?.capabilities.max_peq_bands);
        validate_peq_band_with_limit(&band, max_bands)?;
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.eq_preset = EqPreset::CustomPeq;
            if let Some(target) = snap.peq_bands.iter_mut().find(|b| b.index == band.index) {
                *target = band;
            } else {
                let target_len = usize::from(band.index) + 1;
                while snap.peq_bands.len() < target_len {
                    #[allow(clippy::cast_possible_truncation)]
                    let next_idx = snap.peq_bands.len() as u8;
                    snap.peq_bands.push(PeqBand::off(next_idx));
                }
                snap.peq_bands[usize::from(band.index)] = band;
            }
            Ok(())
        })
    }

    pub fn apply_peq_bands(
        &self,
        bands: Vec<PeqBand>,
        pre_gain_db: f32,
        _persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let max_bands = usize::from(self.lock()?.capabilities.max_peq_bands);
        let sorted = validate_and_sort_peq_bands_with_limit(bands, max_bands)?;
        let valid_pre_gain = validate_pre_gain_db(pre_gain_db)?;
        let display_bands = normalize_display_peq_bands(sorted);
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.eq_preset = EqPreset::CustomPeq;
            snap.peq_bands = display_bands;
            snap.pre_gain_db = valid_pre_gain;
            Ok(())
        })
    }

    pub fn set_pre_gain_db(&self, pre_gain_db: f32) -> Result<StudioSnapshotDto, CommandError> {
        let valid = validate_pre_gain_db(pre_gain_db)?;
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.pre_gain_db = valid;
            Ok(())
        })
    }

    pub fn set_led_state(&self, led: LedConfig) -> Result<StudioSnapshotDto, CommandError> {
        let led = led.normalized();
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            let needs_v2_rgb = led.effective_mode() != LedMode::Stock
                || (led.brightness != 0 && led.brightness != LED_BRIGHTNESS_MAX);
            if needs_v2_rgb
                && !snap.capabilities.supports_hid_led_rgb
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "led_rgb_dimming",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.led = led;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_lr_balance(&self, balance_db: f32) -> Result<StudioSnapshotDto, CommandError> {
        if !balance_db.is_finite() || !(LR_BALANCE_MIN_DB..=LR_BALANCE_MAX_DB).contains(&balance_db)
        {
            return Err(CommandError::invalid_args(
                format!(
                    "左右精细平衡必须在 [{LR_BALANCE_MIN_DB}, +{LR_BALANCE_MAX_DB}] dB 内，实际为 {balance_db}"
                ),
                Some(json!({
                    "reason": "lr_balance_out_of_range",
                    "balanceDb": balance_db,
                    "minDb": LR_BALANCE_MIN_DB,
                    "maxDb": LR_BALANCE_MAX_DB,
                })),
            ));
        }
        let stepped = (balance_db * LR_BALANCE_STEPS_PER_DB).round() / LR_BALANCE_STEPS_PER_DB;
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_master_vol
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "lr_balance",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.lr_balance_db = stepped;
            Ok(())
        })
    }

    pub fn set_mono_downmix(&self, enabled: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_master_vol
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "mono_downmix",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.mono_downmix = enabled;
            Ok(())
        })
    }

    pub fn set_bt_game_mode(&self, enabled: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.bt_game_mode = enabled;
            if let Some(vu) = &mut snap.vu {
                vu.bt_game_mode = Some(enabled);
                vu.bt_latency_ms = Some(if enabled { 60 } else { 180 });
            }
            Ok(())
        })
    }

    pub fn set_prompt_tone_muted(&self, muted: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            snap.prompt_tone_muted = muted;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_boot_default_input(
        &self,
        boot_default_source: Option<InputSource>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_boot_config
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "boot_default_input",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            snap.boot_config.boot_default_source = boot_default_source;
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_usb_keepalive(&self, enabled: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if !snap.capabilities.supports_hid_boot_config
                && !snap.capabilities.supports_ble_gaia_f31
            {
                return Err(CommandError::unsupported_capability(
                    "boot_default_input",
                    FirmwareTrack::V2Full,
                    snap.firmware_track,
                ));
            }
            if enabled {
                snap.boot_config.v2_flags |= V2_FLAG_USB_KEEPALIVE;
            } else {
                snap.boot_config.v2_flags &= !V2_FLAG_USB_KEEPALIVE;
            }
            snap.sync_boot_flags();
            Ok(())
        })
    }

    pub fn set_ldac_enabled(&self, enabled: bool) -> Result<StudioSnapshotDto, CommandError> {
        self.mutate(|snap| {
            self.ensure_connected_for_local_write(snap)?;
            if enabled && snap.multipoint_enabled {
                return Err(CommandError::invalid_args(
                    "蓝牙一拖二 Labs 开启期间严禁启用 Sony LDAC（A2DP 缓冲互斥）",
                    Some(json!({ "reason": "multipoint_ldac_mutex" })),
                ));
            }
            snap.ldac_enabled = enabled;
            snap.refresh_stream();
            Ok(())
        })
    }

    /// 显式开发预览轨道切换：仅当 `allow_preview == true`（Debug 构建或测试显式开启）时生效，生产构建硬拒绝。
    pub fn set_firmware_track_preview(
        &self,
        track: FirmwareTrack,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if !self.allow_preview {
            return Err(CommandError::invalid_args(
                "生产构建已禁用固件轨道预览模拟（请连接真实 MM3A 硬件）",
                Some(json!({ "reason": "preview_disabled_in_production" })),
            ));
        }
        if let Ok(mut flag) = self.preview_active.lock() {
            *flag = true;
        }
        self.set_peq_bands_hydrated(false);
        self.mutate(|snap| {
            snap.connected = true;
            snap.transport_mode = if snap.platform.supports_usb_hid {
                "preview_usb_hid".to_owned()
            } else {
                "preview_ble_gatt".to_owned()
            };
            snap.can_control_off_timer = snap.platform.supports_usb_hid;
            snap.firmware_track = track;
            firmware_version_for_track(track).clone_into(&mut snap.firmware_version);
            snap.capabilities = DeviceCapabilities::for_track(track);
            snap.refresh_stream();
            Ok(())
        })
    }

    // ========================================================================
    // 异步真实后端硬件路由（零 ping 原子缓存 -> 故障透明回退进程内 Mm3aController -> Preview -> Fail-Closed）
    // ========================================================================

    async fn reconcile_ble_timeout_on_controller(
        &self,
        ctrl: &Arc<Mm3aController>,
        has_hid: bool,
        has_ble: bool,
        prev_rev: u64,
    ) -> Option<StudioSnapshotDto> {
        // 双链路下若仅 BLE 超时而 USB HID 仍在线，只驱逐 BLE 句柄不误断整机。
        if has_hid {
            if self.native_discovery_enabled() {
                ctrl.detach_ble().await;
            }
            self.reset_consecutive_ble_timeouts();
            return None;
        }
        // 纯 BLE 下底层连接原子位仍为 true：单次超时仅是切源期间固件忙，严禁主动踢断健康连接；
        // 仅当连续 >= 3 次硬超时且轻探活 F31 op 0x07 失败时才驱逐句柄并收敛离线态。
        if has_ble {
            let streak = self.consecutive_ble_timeouts.fetch_add(1, Ordering::AcqRel) + 1;
            if streak < MAX_CONSECUTIVE_BLE_TIMEOUTS_BEFORE_EVICT {
                return None;
            }
            if ctrl.is_ble_responsive().await {
                self.reset_consecutive_ble_timeouts();
                return None;
            }
            self.reset_consecutive_ble_timeouts();
            if self.native_discovery_enabled() {
                self.release_controller_transports().await;
            } else {
                ctrl.detach_ble().await;
            }
            let updated = self.transition_disconnected_if_needed().ok()?;
            return (updated.revision != prev_rev).then_some(updated);
        }
        None
    }

    /// 实时硬件控制失败后核对传输链路是否已真实断连并立刻收敛离线态，
    /// 避免缓存滞留 `connected = true` 造成前端“顶栏绿灯 + 按钮无效”僵尸态。
    pub(crate) async fn reconcile_after_control_error(
        &self,
        err: &CommandError,
    ) -> Option<StudioSnapshotDto> {
        if self.is_preview_active() || self.is_ota_active() {
            return None;
        }
        let reason = err
            .details
            .as_ref()
            .and_then(|d| d.get("reason"))
            .and_then(Value::as_str)
            .unwrap_or("");

        // 非断连类硬件/社区错误绝不误判为设备离线。
        if matches!(
            reason,
            "ble_guard_non_bt_rejected"
                | "acm8625s_i2c_nack"
                | "community_network_error"
                | "community_rate_limited"
                | "community_server_error"
        ) {
            return None;
        }

        if !matches!(
            err.code,
            ErrorCode::TransportIo | ErrorCode::DeviceNotFound | ErrorCode::DaemonUnavailable
        ) {
            return None;
        }

        let active_ctrl: Option<Arc<Mm3aController>> = {
            #[cfg(feature = "dev-debug")]
            {
                self.dev_debug
                    .mock_controller()
                    .or_else(|| self.controller.clone())
            }
            #[cfg(not(feature = "dev-debug"))]
            {
                self.controller.clone()
            }
        };

        // 仅缺单条通道时（例如纯 BLE 下误触仅 USB 指令报 hid_not_connected），另一条链路仍在线则保持在线。
        if reason == "hid_not_connected" || reason == "ble_not_connected" {
            let other_link_alive = if let Some(ref ctrl) = active_ctrl {
                let (has_hid, has_ble) = ctrl.transport_status().await;
                (reason == "hid_not_connected" && has_ble)
                    || (reason == "ble_not_connected" && has_hid)
            } else {
                self.snapshot().is_ok_and(|snap| {
                    snap.connected
                        && ((reason == "hid_not_connected" && !snap.can_control_off_timer)
                            || (reason == "ble_not_connected" && snap.can_control_off_timer))
                })
            };
            if other_link_alive {
                return None;
            }
        }

        let prev_rev = self.snapshot_revision();

        match err.code {
            ErrorCode::DaemonUnavailable | ErrorCode::DeviceNotFound => {
                if let Some(ref ctrl) = active_ctrl {
                    let _ = ctrl.prune_disconnected_ble().await;
                }
                let updated = self.transition_disconnected_if_needed().ok()?;
                return (updated.revision != prev_rev).then_some(updated);
            }
            ErrorCode::TransportIo => {
                if let Some(ref ctrl) = active_ctrl {
                    let _ = ctrl.prune_disconnected_ble().await;
                    let (has_hid, has_ble) = ctrl.transport_status().await;
                    if !has_hid && !has_ble {
                        self.reset_consecutive_ble_timeouts();
                        let updated = self.transition_disconnected_if_needed().ok()?;
                        return (updated.revision != prev_rev).then_some(updated);
                    }
                    if reason == "ble_timeout" {
                        return self
                            .reconcile_ble_timeout_on_controller(ctrl, has_hid, has_ble, prev_rev)
                            .await;
                    }
                    if self.native_discovery_enabled() {
                        self.release_controller_transports().await;
                        let updated = self.transition_disconnected_if_needed().ok()?;
                        return (updated.revision != prev_rev).then_some(updated);
                    }
                    return None;
                }

                #[cfg(desktop)]
                if self.daemon_backend.is_some() {
                    let updated = self.refresh_snapshot_with_ble_scan(false).await.ok()?;
                    return (updated.revision != prev_rev).then_some(updated);
                }
            }
            _ => {}
        }

        None
    }

    async fn finalize_control_result(
        &self,
        res: Result<StudioSnapshotDto, CommandError>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        match res {
            Ok(snap) => {
                self.reset_consecutive_ble_timeouts();
                Ok(snap)
            }
            Err(err) => {
                let _ = self.reconcile_after_control_error(&err).await;
                Err(err)
            }
        }
    }

    /// 内部切源实现（不含错误对账收敛），供 Tauri IPC 命令经 `finish_snapshot_command` 单点收敛，
    /// 彻底消除 `finalize_control_result` 与 `finish_snapshot_command` 重复对账导致连续超时误计双倍。
    pub(crate) async fn set_input_source_raw_async(
        &self,
        input_source: InputSource,
    ) -> Result<StudioSnapshotDto, CommandError> {
        tracing::info!(?input_source, "收到输入源切换请求");
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon.set_input_source(input_source, None).await {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.input_source = input_source;
                            if input_source == InputSource::Usb
                                && snap.capabilities.supports_ble_gaia_f31
                                && !snap.can_control_off_timer
                            {
                                snap.boot_config.v2_flags |= V2_FLAG_USB_KEEPALIVE;
                            }
                            snap.refresh_stream();
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let (has_hid, has_ble) = ctrl.transport_status().await;
                            match ctrl.set_input_source(input_source).await {
                                Ok(()) => self.mutate(|snap| {
                                    snap.input_source = input_source;
                                    if input_source == InputSource::Usb
                                        && !has_hid
                                        && has_ble
                                        && snap.capabilities.supports_ble_gaia_f31
                                    {
                                        snap.boot_config.v2_flags |= V2_FLAG_USB_KEEPALIVE;
                                    }
                                    snap.refresh_stream();
                                    Ok(())
                                }),
                                Err(ctrl_err) => Err(ctrl_err.into()),
                            }
                        } else {
                            Err(err.into())
                        }
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let (has_hid, has_ble) = ctrl.transport_status().await;
                match ctrl.set_input_source(input_source).await {
                    Ok(()) => self.mutate(|snap| {
                        snap.input_source = input_source;
                        if input_source == InputSource::Usb
                            && !has_hid
                            && has_ble
                            && snap.capabilities.supports_ble_gaia_f31
                        {
                            snap.boot_config.v2_flags |= V2_FLAG_USB_KEEPALIVE;
                        }
                        snap.refresh_stream();
                        Ok(())
                    }),
                    Err(err) => Err(err.into()),
                }
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_input_source(input_source),
        }
    }

    pub async fn set_input_source_async(
        &self,
        input_source: InputSource,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let res = self.set_input_source_raw_async(input_source).await;
        self.finalize_control_result(res).await
    }

    pub async fn set_master_volume_async(
        &self,
        volume: u8,
        persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if volume > MASTER_VOL_MAX {
            return Err(CommandError::invalid_args(
                format!("主音量档位必须在 0..={MASTER_VOL_MAX} 之间，实际为 {volume}"),
                Some(json!({
                    "reason": "master_volume_out_of_range",
                    "volume": volume,
                    "max": MASTER_VOL_MAX,
                })),
            ));
        }
        record_user_control_op();
        let mute_override = if volume > 0 { Some(false) } else { None };
        let persistent_cmd =
            VolumeCommand::absolute(volume, MuteAction::Unchanged, PersistenceMode::Persistent);

        let apply_on_controller = |ctrl: Arc<Mm3aController>| async move {
            if persist {
                let (level, muted) = ctrl.apply_volume_command(persistent_cmd).await?;
                self.mutate(|snap| {
                    snap.master_volume = level.min(MASTER_VOL_MAX);
                    snap.volume_db = volume_step_to_db(snap.master_volume);
                    snap.muted = muted;
                    Ok(())
                })
            } else {
                ctrl.set_master_volume(volume, mute_override).await?;
                self.mutate(|snap| {
                    snap.master_volume = volume;
                    snap.volume_db = volume_step_to_db(volume);
                    if volume > 0 {
                        snap.muted = false;
                    }
                    Ok(())
                })
            }
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                if persist {
                    match daemon.apply_volume_command(persistent_cmd, None).await {
                        Ok((_, res)) => {
                            self.set_daemon_reachable(true);
                            let applied_vol = require_daemon_rpc_u8(
                                &res,
                                "device.apply_volume_command",
                                "volume",
                            )?;
                            let applied_muted = require_daemon_rpc_bool(
                                &res,
                                "device.apply_volume_command",
                                "muted",
                            )?;
                            self.mutate(|snap| {
                                snap.connected = true;
                                snap.master_volume = applied_vol.min(MASTER_VOL_MAX);
                                snap.volume_db = volume_step_to_db(snap.master_volume);
                                snap.muted = applied_muted;
                                Ok(())
                            })
                        }
                        Err(err) => {
                            if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                                return apply_on_controller(ctrl).await;
                            }
                            Err(err.into())
                        }
                    }
                } else {
                    match daemon.set_master_volume(volume, mute_override, None).await {
                        Ok(_) => {
                            self.set_daemon_reachable(true);
                            self.mutate(|snap| {
                                snap.connected = true;
                                snap.master_volume = volume;
                                snap.volume_db = volume_step_to_db(volume);
                                if volume > 0 {
                                    snap.muted = false;
                                }
                                Ok(())
                            })
                        }
                        Err(err) => {
                            if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                                return apply_on_controller(ctrl).await;
                            }
                            Err(err.into())
                        }
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => apply_on_controller(ctrl).await,
            ActiveBackend::Preview | ActiveBackend::None => {
                self.set_master_volume_preview(volume, persist)
            }
        }
    }

    pub async fn set_mute_async(&self, muted: bool) -> Result<StudioSnapshotDto, CommandError> {
        record_user_control_op();
        let cmd = VolumeCommand::MuteOnly(MuteAction::from_opt_bool(Some(muted)));
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => match daemon.apply_volume_command(cmd, None).await {
                Ok((_, res)) => {
                    self.set_daemon_reachable(true);
                    let applied_vol =
                        require_daemon_rpc_u8(&res, "device.apply_volume_command", "volume")?;
                    let applied_muted =
                        require_daemon_rpc_bool(&res, "device.apply_volume_command", "muted")?;
                    self.mutate(|snap| {
                        snap.connected = true;
                        snap.master_volume = applied_vol.min(MASTER_VOL_MAX);
                        snap.volume_db = volume_step_to_db(snap.master_volume);
                        snap.muted = applied_muted;
                        Ok(())
                    })
                }
                Err(err) => {
                    if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                        let (level, applied_muted) = ctrl.apply_volume_command(cmd).await?;
                        return self.mutate(|snap| {
                            snap.master_volume = level;
                            snap.volume_db = volume_step_to_db(level);
                            snap.muted = applied_muted;
                            Ok(())
                        });
                    }
                    Err(err.into())
                }
            },
            ActiveBackend::Controller(ctrl) => {
                let (level, applied_muted) = ctrl.apply_volume_command(cmd).await?;
                self.mutate(|snap| {
                    snap.master_volume = level;
                    snap.volume_db = volume_step_to_db(level);
                    snap.muted = applied_muted;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_mute(muted),
        }
    }

    /// 硬件原子相对音量步进（`HID 0x24 [0xFE, delta, unmute_on_up]` / `GAIA F31 op 0x04`），
    /// 严格遵守固件规则：仅在 `delta > 0 && unmute_on_up` 时自动取消静音，`delta < 0` 绝不误解静音。
    pub async fn step_master_volume_async(
        &self,
        delta: i8,
        unmute_on_up: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let max_delta = i8::try_from(MASTER_VOL_MAX).unwrap_or(16);
        if delta == 0 || delta < -max_delta || delta > max_delta {
            return Err(CommandError::invalid_args(
                format!(
                    "相对音量步进增量必须在 -{max_delta}..=+{max_delta} 且不能为 0，实际为 {delta}"
                ),
                Some(json!({
                    "reason": "volume_step_delta_invalid",
                    "delta": delta,
                    "maxDelta": MASTER_VOL_MAX,
                })),
            ));
        }
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let cmd = VolumeCommand::relative_step(delta, unmute_on_up);
                match daemon.apply_volume_command(cmd, None).await {
                    Ok((_, res)) => {
                        self.set_daemon_reachable(true);
                        let applied_vol =
                            require_daemon_rpc_u8(&res, "device.apply_volume_command", "volume")?;
                        let applied_muted =
                            require_daemon_rpc_bool(&res, "device.apply_volume_command", "muted")?;
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.master_volume = applied_vol.min(MASTER_VOL_MAX);
                            snap.volume_db = volume_step_to_db(snap.master_volume);
                            snap.muted = applied_muted;
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let (level, muted) =
                                ctrl.step_master_volume(delta, unmute_on_up).await?;
                            return self.mutate(|snap| {
                                snap.master_volume = level;
                                snap.volume_db = volume_step_to_db(level);
                                snap.muted = muted;
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let (level, muted) = ctrl.step_master_volume(delta, unmute_on_up).await?;
                self.mutate(|snap| {
                    snap.master_volume = level;
                    snap.volume_db = volume_step_to_db(level);
                    snap.muted = muted;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate(|snap| {
                self.ensure_connected_for_local_write(snap)?;
                if snap.capabilities.has_stock_pre_gain_flash_wear_bug {
                    return Err(CommandError::flash_protection_blocked(
                        "step_master_volume",
                        "原厂 1.2.5 下高频音量步进会擦写不可更换的内置 SPI NOR Flash（ADR-002）；已硬锁止，请升级至 v2-lite/v2-full",
                    ));
                }
                if !snap.capabilities.supports_hid_master_vol
                    && !snap.capabilities.supports_ble_gaia_f31
                {
                    return Err(CommandError::unsupported_capability(
                        "master_volume",
                        FirmwareTrack::V2Full,
                        snap.firmware_track,
                    ));
                }
                let next_vol = snap
                    .master_volume
                    .saturating_add_signed(delta)
                    .min(MASTER_VOL_MAX);
                snap.master_volume = next_vol;
                snap.volume_db = volume_step_to_db(next_vol);
                if delta > 0 && unmute_on_up && snap.muted {
                    snap.muted = false;
                }
                Ok(())
            }),
        }
    }

    /// 硬件原子静音翻转（`HID 0x24 [0xFF, 2]` / `GAIA F31 op 0x04`，绝不携带宿主缓存音量覆写硬件档位）。
    pub async fn toggle_mute_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .apply_volume_command(VolumeCommand::MuteOnly(MuteAction::Toggle), None)
                    .await
                {
                    Ok((_, res)) => {
                        self.set_daemon_reachable(true);
                        let applied_vol =
                            require_daemon_rpc_u8(&res, "device.apply_volume_command", "volume")?;
                        let applied_muted =
                            require_daemon_rpc_bool(&res, "device.apply_volume_command", "muted")?;
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.master_volume = applied_vol.min(MASTER_VOL_MAX);
                            snap.volume_db = volume_step_to_db(snap.master_volume);
                            snap.muted = applied_muted;
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let (level, muted) = ctrl.toggle_mute().await?;
                            return self.mutate(|snap| {
                                snap.master_volume = level;
                                snap.volume_db = volume_step_to_db(level);
                                snap.muted = muted;
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let (level, muted) = ctrl.toggle_mute().await?;
                self.mutate(|snap| {
                    snap.master_volume = level;
                    snap.volume_db = volume_step_to_db(level);
                    snap.muted = muted;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                let next_muted = {
                    let guard = self.lock()?;
                    self.ensure_connected_for_local_write(&guard)?;
                    if guard.capabilities.has_stock_pre_gain_flash_wear_bug {
                        return Err(CommandError::flash_protection_blocked(
                            "toggle_mute",
                            "原厂 1.2.5 下反复静音会磨损内置 SPI NOR Flash（ADR-002）；请升级至 v2-lite/v2-full",
                        ));
                    }
                    !guard.muted
                };
                self.set_mute(next_muted)
            }
        }
    }

    /// 带持久化策略校验的左右声道平衡写入（`persist` 直接透传至底层 `set_lr_balance`）。
    pub async fn set_lr_balance_with_persistence_async(
        &self,
        balance_db: f32,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if !balance_db.is_finite() || !(LR_BALANCE_MIN_DB..=LR_BALANCE_MAX_DB).contains(&balance_db)
        {
            return Err(CommandError::invalid_args(
                format!(
                    "左右精细平衡必须在 [{LR_BALANCE_MIN_DB}, +{LR_BALANCE_MAX_DB}] dB 内，实际为 {balance_db}"
                ),
                Some(json!({
                    "reason": "lr_balance_out_of_range",
                    "balanceDb": balance_db,
                    "minDb": LR_BALANCE_MIN_DB,
                    "maxDb": LR_BALANCE_MAX_DB,
                })),
            ));
        }
        record_user_control_op();
        let stepped = (balance_db * LR_BALANCE_STEPS_PER_DB).round() / LR_BALANCE_STEPS_PER_DB;
        let (left_att, right_att) = signed_balance_to_attenuation_pair(stepped);
        let persist = persistence.as_persist_bool();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_lr_balance(left_att, right_att, persist, None)
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.lr_balance_db = stepped;
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_lr_balance(left_att, right_att, persist).await?;
                            return self.mutate(|snap| {
                                snap.lr_balance_db = stepped;
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_lr_balance(left_att, right_att, persist).await?;
                self.mutate(|snap| {
                    snap.lr_balance_db = stepped;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_lr_balance(stepped),
        }
    }

    /// 独立纯 RAM 定时关机写入（`HID 0x2E`），绝不借道 `set_auto_sleep` 触发无谓 NVRAM 擦写。
    pub async fn set_off_timer_async(
        &self,
        enabled: bool,
        minutes: u8,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if enabled && !(OFF_TIMER_MIN_MINUTES..=OFF_TIMER_MAX_MINUTES).contains(&minutes) {
            return Err(CommandError::invalid_args(
                format!(
                    "开启倒计时关机时分钟数必须在 {OFF_TIMER_MIN_MINUTES}..={OFF_TIMER_MAX_MINUTES} 之间"
                ),
                Some(json!({
                    "reason": "off_timer_minutes_invalid",
                    "minutes": minutes,
                    "minMinutes": OFF_TIMER_MIN_MINUTES,
                    "maxMinutes": OFF_TIMER_MAX_MINUTES,
                })),
            ));
        }
        record_user_control_op();
        let effective_minutes = if enabled { minutes } else { 0 };
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon.set_off_timer(enabled, effective_minutes, None).await {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.sleep.off_timer_enabled = enabled;
                            snap.sleep.off_timer_minutes = effective_minutes;
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_off_timer(enabled, effective_minutes).await?;
                            return self.mutate(|snap| {
                                snap.sleep.off_timer_enabled = enabled;
                                snap.sleep.off_timer_minutes = effective_minutes;
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_off_timer(enabled, effective_minutes).await?;
                self.mutate(|snap| {
                    snap.sleep.off_timer_enabled = enabled;
                    snap.sleep.off_timer_minutes = effective_minutes;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                self.set_off_timer(enabled, effective_minutes)
            }
        }
    }

    /// 策略驱动的统一开关写入入口：按当前固件轨道真实能力（`mm3a_protocol::switch_persistence_policy_for_track`）
    /// 校验临时/持久合法性，并全量透传 `PersistenceMode` 至 `Mm3aController` / `DaemonRpcBackend`。
    pub async fn set_switch_with_persistence_async(
        &self,
        req: &SwitchPersistenceRequest,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let current_track = self.lock()?.firmware_track;
        let resolved_mode = resolve_switch_persistence_for_track(
            req.action.switch_id(),
            current_track,
            req.persistence,
        )?;
        let persist = resolved_mode.as_persist_bool();

        match &req.action {
            SwitchActionPayload::LrReverse { reversed } => {
                self.set_lr_reverse_with_persistence_async(*reversed, resolved_mode)
                    .await
            }
            SwitchActionPayload::AutoSleep { sleep } => {
                self.set_auto_sleep_with_persistence_async(*sleep, resolved_mode)
                    .await
            }
            SwitchActionPayload::LedState { led } => {
                let mut next_led = *led;
                next_led.persist = persist;
                self.set_led_state_async(next_led).await
            }
            SwitchActionPayload::LrBalance { balance_db } => {
                self.set_lr_balance_with_persistence_async(*balance_db, resolved_mode)
                    .await
            }
            SwitchActionPayload::PromptToneMuted { muted } => {
                self.set_prompt_tone_muted_with_persistence_async(*muted, resolved_mode)
                    .await
            }
            SwitchActionPayload::BtGameMode { enabled } => {
                self.set_bt_game_mode_with_persistence_async(*enabled, resolved_mode)
                    .await
            }
            SwitchActionPayload::MonoDownmix { enabled } => {
                self.set_mono_downmix_async(*enabled).await
            }
            SwitchActionPayload::OffTimer { enabled, minutes } => {
                self.set_off_timer_async(*enabled, *minutes).await
            }
            SwitchActionPayload::BootDefaultInput {
                boot_default_source,
            } => {
                self.set_boot_default_input_with_persistence_async(
                    *boot_default_source,
                    resolved_mode,
                )
                .await
            }
            SwitchActionPayload::MultipointLabs {
                enabled,
                acknowledge_labs_risk,
                disable_ldac_automatically,
            } => {
                self.set_multipoint_labs_with_persistence_async(
                    *enabled,
                    *acknowledge_labs_risk,
                    *disable_ldac_automatically,
                    resolved_mode,
                )
                .await
            }
        }
    }

    pub async fn set_lr_reverse_async(
        &self,
        reversed: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_lr_reverse_with_persistence_async(reversed, SwitchPersistenceMode::Persistent)
            .await
    }

    pub async fn set_lr_reverse_with_persistence_async(
        &self,
        reversed: bool,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        record_user_control_op();
        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_lr_reverse_with_persistence(reversed, proto_mode, None)
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.lr_reverse = reversed;
                            snap.sync_boot_flags();
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_lr_reverse_with_persistence(reversed, proto_mode)
                                .await?;
                            return self.mutate(|snap| {
                                snap.lr_reverse = reversed;
                                snap.sync_boot_flags();
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_lr_reverse_with_persistence(reversed, proto_mode)
                    .await?;
                self.mutate(|snap| {
                    snap.lr_reverse = reversed;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_lr_reverse(reversed),
        }
    }

    pub async fn set_auto_sleep_async(
        &self,
        sleep: SleepConfig,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_auto_sleep_with_persistence_async(sleep, SwitchPersistenceMode::Persistent)
            .await
    }

    pub async fn set_auto_sleep_with_persistence_async(
        &self,
        sleep: SleepConfig,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if sleep.timeout_sec != 0
            && !(SLEEP_TIMEOUT_MIN_SEC..=SLEEP_TIMEOUT_MAX_SEC).contains(&sleep.timeout_sec)
        {
            return Err(CommandError::invalid_args(
                format!(
                    "自动休眠超时秒数必须为 0（原厂默认）或 {SLEEP_TIMEOUT_MIN_SEC}..={SLEEP_TIMEOUT_MAX_SEC}，实际为 {}",
                    sleep.timeout_sec
                ),
                Some(json!({
                    "reason": "auto_sleep_timeout_out_of_range",
                    "timeoutSec": sleep.timeout_sec,
                    "minSec": SLEEP_TIMEOUT_MIN_SEC,
                    "maxSec": SLEEP_TIMEOUT_MAX_SEC,
                })),
            ));
        }
        record_user_control_op();
        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_auto_sleep_with_persistence(
                        sleep.auto_sleep_enabled,
                        Some(sleep.timeout_sec),
                        proto_mode,
                        None,
                    )
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.sleep.auto_sleep_enabled = sleep.auto_sleep_enabled;
                            snap.sleep.timeout_sec = sleep.timeout_sec;
                            snap.sync_boot_flags();
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_auto_sleep_with_persistence(
                                sleep.auto_sleep_enabled,
                                proto_mode,
                            )
                            .await?;
                            ctrl.set_sleep_timeout_with_persistence(sleep.timeout_sec, proto_mode)
                                .await?;
                            return self.mutate(|snap| {
                                snap.sleep.auto_sleep_enabled = sleep.auto_sleep_enabled;
                                snap.sleep.timeout_sec = sleep.timeout_sec;
                                snap.sync_boot_flags();
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_auto_sleep_with_persistence(sleep.auto_sleep_enabled, proto_mode)
                    .await?;
                // USB HID 与纯 BLE v2.1 统一走强类型 `set_sleep_timeout_with_persistence`（绝不在纯 BLE 下静默跳过）。
                ctrl.set_sleep_timeout_with_persistence(sleep.timeout_sec, proto_mode)
                    .await?;
                self.mutate(|snap| {
                    snap.sleep.auto_sleep_enabled = sleep.auto_sleep_enabled;
                    snap.sleep.timeout_sec = sleep.timeout_sec;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_auto_sleep(sleep),
        }
    }

    pub async fn set_eq_preset_async(
        &self,
        preset: EqPreset,
    ) -> Result<StudioSnapshotDto, CommandError> {
        record_user_control_op();
        let prev_preset = self.lock().ok().map(|s| s.eq_preset);
        let should_sync_custom_peq = preset == EqPreset::CustomPeq
            && (prev_preset != Some(EqPreset::CustomPeq) || !self.is_peq_bands_hydrated());

        // 真实硬件上内置预设槽与用户自定义 PEQ 槽相互独立，切换内置预设绝不拿假曲线覆写 snap.peq_bands；
        // 仅当切回 CustomPeq 或缓存未水合时从硬件回读最新自定义 PEQ 与 pre_gain_db。
        let apply_hardware_eq_snapshot =
            |snap: &mut StudioSnapshotDto,
             connected: bool,
             synced_bands: Option<Vec<PeqBand>>,
             synced_pre_gain: Option<f32>| {
                if connected {
                    snap.connected = true;
                }
                snap.eq_preset = preset;
                if let Some(bands) = synced_bands {
                    snap.apply_hardware_peq_bands(bands);
                }
                if let Some(pg) = synced_pre_gain {
                    snap.pre_gain_db = pg;
                }
                Ok(())
            };

        let sync_custom_on_controller = |ctrl: Arc<Mm3aController>| async move {
            if !should_sync_custom_peq {
                return (None, None);
            }
            let synced_bands = match ctrl.read_all_peq_bands().await {
                Ok(raw_bands) => {
                    self.set_peq_bands_hydrated(true);
                    Some(normalize_display_peq_bands(raw_bands))
                }
                Err(err) => {
                    tracing::warn!(
                        error = %err,
                        "切回 CustomPeq 时回读硬件 PEQ 失败，保留既有缓存"
                    );
                    None
                }
            };
            let caps = ctrl.capabilities();
            let synced_pre_gain = if caps.supports_hid_snapshot || caps.supports_ble_gaia_f31 {
                ctrl.read_v2_snapshot(firmware_version_for_track(caps.track))
                    .await
                    .ok()
                    .map(|hw| hw.pre_gain_db)
            } else {
                None
            };
            (synced_bands, synced_pre_gain)
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => match daemon.set_eq_preset(preset, None).await {
                Ok(_) => {
                    self.set_daemon_reachable(true);
                    let (synced_bands, synced_pre_gain) = if should_sync_custom_peq {
                        let bands = match daemon.read_peq_bands().await {
                            Ok((_rev, raw_bands)) => {
                                self.set_peq_bands_hydrated(true);
                                Some(normalize_display_peq_bands(raw_bands))
                            }
                            Err(err) => {
                                tracing::warn!(
                                    error = %err,
                                    "通过 mm3a-daemon 切回 CustomPeq 回读 PEQ 失败，保留既有缓存"
                                );
                                None
                            }
                        };
                        let pg = daemon.snapshot().await.ok().map(|(_, hw)| hw.pre_gain_db);
                        (bands, pg)
                    } else {
                        (None, None)
                    };
                    self.mutate(|snap| {
                        apply_hardware_eq_snapshot(snap, true, synced_bands, synced_pre_gain)
                    })
                }
                Err(err) => {
                    if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                        ctrl.set_eq_preset(preset).await?;
                        let (synced_bands, synced_pre_gain) = sync_custom_on_controller(ctrl).await;
                        return self.mutate(|snap| {
                            apply_hardware_eq_snapshot(snap, false, synced_bands, synced_pre_gain)
                        });
                    }
                    Err(err.into())
                }
            },
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_eq_preset(preset).await?;
                let (synced_bands, synced_pre_gain) = sync_custom_on_controller(ctrl).await;
                self.mutate(|snap| {
                    apply_hardware_eq_snapshot(snap, false, synced_bands, synced_pre_gain)
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_eq_preset(preset),
        }
    }

    pub async fn set_peq_band_async(
        &self,
        band: PeqBand,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let max_bands = usize::from(self.lock()?.capabilities.max_peq_bands);
        validate_peq_band_with_limit(&band, max_bands)?;
        if !self.is_preview_active()
            && (self.controller.is_some()
                || self.has_daemon_backend()
                || self.has_dev_mock_controller())
        {
            let mut next_bands = self.lock()?.peq_bands.clone();
            if let Some(target) = next_bands.iter_mut().find(|b| b.index == band.index) {
                *target = band;
            } else {
                let target_len = usize::from(band.index) + 1;
                while next_bands.len() < target_len {
                    #[allow(clippy::cast_possible_truncation)]
                    let next_idx = next_bands.len() as u8;
                    next_bands.push(PeqBand::off(next_idx));
                }
                next_bands[usize::from(band.index)] = band;
            }
            let pre_gain = self.lock()?.pre_gain_db;
            return self
                .apply_peq_bands_async(next_bands, pre_gain, false)
                .await;
        }
        self.set_peq_band(band)
    }

    pub async fn apply_peq_bands_async(
        &self,
        bands: Vec<PeqBand>,
        pre_gain_db: f32,
        persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let max_bands = usize::from(self.lock()?.capabilities.max_peq_bands);
        let sorted = validate_and_sort_peq_bands_with_limit(bands, max_bands)?;
        let valid_pre_gain = validate_pre_gain_db(pre_gain_db)?;
        let sample_rate_hz = f64::from(self.lock()?.stream.sample_rate_hz.max(1));
        tracing::info!(
            band_count = sorted.len(),
            pre_gain_db = valid_pre_gain,
            persist,
            sample_rate_hz,
            "收到 PEQ 频段写入请求"
        );
        record_user_control_op();

        let apply_on_controller = |ctrl: Arc<Mm3aController>, sorted_bands: Vec<PeqBand>| async move {
            let final_pg = ctrl
                .apply_peq_bands_with_pre_gain(
                    &sorted_bands,
                    sample_rate_hz,
                    Some(valid_pre_gain),
                    persist,
                )
                .await?;
            self.set_peq_bands_hydrated(true);
            let display_bands = normalize_display_peq_bands(sorted_bands);
            self.mutate(|snap| {
                snap.eq_preset = EqPreset::CustomPeq;
                snap.peq_bands = display_bands;
                snap.pre_gain_db = final_pg;
                Ok(())
            })
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .call_value(
                        RpcMethod::PeqApplyBands,
                        json!({
                            "bands": &sorted,
                            "sampleRateHz": sample_rate_hz,
                            "preGainDb": valid_pre_gain,
                            "persist": persist,
                        }),
                        None,
                    )
                    .await
                {
                    Ok((_, result_val)) => {
                        self.set_daemon_reachable(true);
                        self.set_peq_bands_hydrated(true);
                        let final_pg =
                            require_daemon_rpc_f32(&result_val, "peq.apply_bands", "headroomDb")?;
                        let display_bands = normalize_display_peq_bands(sorted);
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.eq_preset = EqPreset::CustomPeq;
                            snap.peq_bands = display_bands;
                            snap.pre_gain_db = final_pg;
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            return apply_on_controller(ctrl, sorted).await;
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => apply_on_controller(ctrl, sorted).await,
            ActiveBackend::Preview | ActiveBackend::None => {
                self.apply_peq_bands(sorted, valid_pre_gain, persist)
            }
        }
    }

    pub async fn set_pre_gain_db_async(
        &self,
        pre_gain_db: f32,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let valid = validate_pre_gain_db(pre_gain_db)?;
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_pre_gain(valid, PreGainWritePurpose::PeqHeadroom, None)
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.pre_gain_db = valid;
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_pre_gain_db(valid, PreGainWritePurpose::PeqHeadroom)
                                .await?;
                            return self.mutate(|snap| {
                                snap.pre_gain_db = valid;
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_pre_gain_db(valid, PreGainWritePurpose::PeqHeadroom)
                    .await?;
                self.mutate(|snap| {
                    snap.pre_gain_db = valid;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_pre_gain_db(valid),
        }
    }

    pub async fn set_led_state_async(
        &self,
        led: LedConfig,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let led = led.normalized();
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => match daemon.set_led_config(&led, None).await {
                Ok(_) => {
                    self.set_daemon_reachable(true);
                    self.mutate(|snap| {
                        snap.connected = true;
                        snap.led = led;
                        snap.sync_boot_flags();
                        Ok(())
                    })
                }
                Err(err) => {
                    if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                        ctrl.set_led_config(&led).await?;
                        return self.mutate(|snap| {
                            snap.led = led;
                            snap.sync_boot_flags();
                            Ok(())
                        });
                    }
                    Err(err.into())
                }
            },
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_led_config(&led).await?;
                self.mutate(|snap| {
                    snap.led = led;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_led_state(led),
        }
    }

    pub async fn set_lr_balance_async(
        &self,
        balance_db: f32,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_lr_balance_with_persistence_async(balance_db, SwitchPersistenceMode::Persistent)
            .await
    }

    pub async fn set_mono_downmix_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => match daemon.set_mono_downmix(enabled, None).await {
                Ok(_) => {
                    self.set_daemon_reachable(true);
                    self.mutate(|snap| {
                        snap.connected = true;
                        snap.mono_downmix = enabled;
                        Ok(())
                    })
                }
                Err(err) => {
                    if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                        let applied = ctrl.set_mono_downmix(enabled).await?;
                        return self.mutate(|snap| {
                            snap.mono_downmix = applied;
                            Ok(())
                        });
                    }
                    Err(err.into())
                }
            },
            ActiveBackend::Controller(ctrl) => {
                let applied = ctrl.set_mono_downmix(enabled).await?;
                self.mutate(|snap| {
                    snap.mono_downmix = applied;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_mono_downmix(enabled),
        }
    }

    pub async fn set_bt_game_mode_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_bt_game_mode_with_persistence_async(enabled, SwitchPersistenceMode::Temporary)
            .await
    }

    pub async fn set_bt_game_mode_with_persistence_async(
        &self,
        enabled: bool,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        record_user_control_op();
        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_bt_game_mode_with_persistence(enabled, proto_mode, None)
                    .await
                {
                    Ok((_, res)) => {
                        self.set_daemon_reachable(true);
                        let applied =
                            require_daemon_rpc_bool(&res, "device.set_bt_game_mode", "enabled")?;
                        let latency_ms =
                            require_daemon_rpc_u16(&res, "device.set_bt_game_mode", "latencyMs")?;
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.bt_game_mode = applied;
                            if let Some(vu) = &mut snap.vu {
                                vu.bt_game_mode = Some(applied);
                                vu.bt_latency_ms = Some(latency_ms);
                            }
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let (applied, latency_ms) = ctrl
                                .set_bt_game_mode_with_persistence(enabled, proto_mode)
                                .await?;
                            return self.mutate(|snap| {
                                snap.bt_game_mode = applied;
                                if let Some(vu) = &mut snap.vu {
                                    vu.bt_game_mode = Some(applied);
                                    vu.bt_latency_ms = Some(latency_ms);
                                }
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let (applied, latency_ms) = ctrl
                    .set_bt_game_mode_with_persistence(enabled, proto_mode)
                    .await?;
                self.mutate(|snap| {
                    snap.bt_game_mode = applied;
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_game_mode = Some(applied);
                        vu.bt_latency_ms = Some(latency_ms);
                    }
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_bt_game_mode(enabled),
        }
    }

    pub async fn set_prompt_tone_muted_async(
        &self,
        muted: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_prompt_tone_muted_with_persistence_async(muted, SwitchPersistenceMode::Persistent)
            .await
    }

    pub async fn set_prompt_tone_muted_with_persistence_async(
        &self,
        muted: bool,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        record_user_control_op();
        let proto_mode = persistence.into_protocol();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_prompt_tone_with_persistence(muted, 0, proto_mode, None)
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.prompt_tone_muted = muted;
                            snap.sync_boot_flags();
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_prompt_tone_with_persistence(muted, 0, proto_mode)
                                .await?;
                            return self.mutate(|snap| {
                                snap.prompt_tone_muted = muted;
                                snap.sync_boot_flags();
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_prompt_tone_with_persistence(muted, 0, proto_mode)
                    .await?;
                self.mutate(|snap| {
                    snap.prompt_tone_muted = muted;
                    snap.sync_boot_flags();
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_prompt_tone_muted(muted),
        }
    }

    pub async fn set_boot_default_input_async(
        &self,
        boot_default_source: Option<InputSource>,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_boot_default_input_with_persistence_async(
            boot_default_source,
            SwitchPersistenceMode::Persistent,
        )
        .await
    }

    pub async fn set_boot_default_input_with_persistence_async(
        &self,
        boot_default_source: Option<InputSource>,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        record_user_control_op();
        let proto_mode = persistence.into_protocol();
        let flags_val = if boot_default_source.is_some() {
            V2_FLAG_BOOT_SOURCE_OVERRIDE
        } else {
            0
        };
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .call_value(
                        RpcMethod::DeviceSetBootConfig,
                        json!({
                            "bootDefaultSource": boot_default_source,
                            "flagsMask": V2_FLAG_BOOT_SOURCE_OVERRIDE,
                            "flagsVal": flags_val,
                            "persistence": proto_mode,
                        }),
                        None,
                    )
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.boot_config.boot_default_source = boot_default_source;
                            snap.sync_boot_flags();
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let cfg = ctrl
                                .set_boot_config_with_persistence(
                                    boot_default_source,
                                    V2_FLAG_BOOT_SOURCE_OVERRIDE,
                                    flags_val,
                                    proto_mode,
                                )
                                .await?;
                            return self.mutate(|snap| {
                                snap.boot_config = cfg;
                                snap.prompt_tone_muted = cfg.prompt_tone_muted;
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let cfg = ctrl
                    .set_boot_config_with_persistence(
                        boot_default_source,
                        V2_FLAG_BOOT_SOURCE_OVERRIDE,
                        flags_val,
                        proto_mode,
                    )
                    .await?;
                self.mutate(|snap| {
                    snap.boot_config = cfg;
                    snap.prompt_tone_muted = cfg.prompt_tone_muted;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => {
                self.set_boot_default_input(boot_default_source)
            }
        }
    }

    /// 显式开关 USB 模式保持蓝牙连接（同步更新 `v2_cfg_t.flags bit5 = 0x20` 经 USB `HID 0x29` 或 BLE `F31 op 0x09`）。
    pub async fn set_usb_keepalive_async(
        &self,
        enabled: bool,
        persist: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        record_user_control_op();
        let proto_mode = PersistenceMode::from_bool(persist);
        let flags_val = if enabled { V2_FLAG_USB_KEEPALIVE } else { 0 };
        let boot_default_source = self.lock()?.boot_config.boot_default_source;
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .call_value(
                        RpcMethod::DeviceSetBootConfig,
                        json!({
                            "bootDefaultSource": boot_default_source,
                            "flagsMask": V2_FLAG_USB_KEEPALIVE,
                            "flagsVal": flags_val,
                            "persistence": proto_mode,
                        }),
                        None,
                    )
                    .await
                {
                    Ok((_, val)) => {
                        self.set_daemon_reachable(true);
                        let readback =
                            serde_json::from_value::<mm3a_protocol::BootConfig>(val).ok();
                        self.mutate(|snap| {
                            snap.connected = true;
                            if let Some(cfg) = readback {
                                snap.boot_config = cfg;
                                snap.prompt_tone_muted = cfg.prompt_tone_muted;
                            } else {
                                if enabled {
                                    snap.boot_config.v2_flags |= V2_FLAG_USB_KEEPALIVE;
                                } else {
                                    snap.boot_config.v2_flags &= !V2_FLAG_USB_KEEPALIVE;
                                }
                                snap.sync_boot_flags();
                            }
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            let cfg = ctrl
                                .set_boot_config_with_persistence(
                                    boot_default_source,
                                    V2_FLAG_USB_KEEPALIVE,
                                    flags_val,
                                    proto_mode,
                                )
                                .await?;
                            return self.mutate(|snap| {
                                snap.boot_config = cfg;
                                snap.prompt_tone_muted = cfg.prompt_tone_muted;
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                let cfg = ctrl
                    .set_boot_config_with_persistence(
                        boot_default_source,
                        V2_FLAG_USB_KEEPALIVE,
                        flags_val,
                        proto_mode,
                    )
                    .await?;
                self.mutate(|snap| {
                    snap.boot_config = cfg;
                    snap.prompt_tone_muted = cfg.prompt_tone_muted;
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_usb_keepalive(enabled),
        }
    }

    pub async fn set_ldac_enabled_async(
        &self,
        enabled: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .call_value(
                        RpcMethod::DeviceSetLdac,
                        json!({ "enabled": enabled }),
                        None,
                    )
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.ldac_enabled = enabled;
                            snap.refresh_stream();
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.set_ldac(enabled).await?;
                            return self.mutate(|snap| {
                                snap.ldac_enabled = enabled;
                                snap.refresh_stream();
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.set_ldac(enabled).await?;
                self.mutate(|snap| {
                    snap.ldac_enabled = enabled;
                    snap.refresh_stream();
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.set_ldac_enabled(enabled),
        }
    }

    // ========================================================================
    // 扩展声学、社区桥接委托（重计算卸载至 `spawn_blocking`）
    // ========================================================================

    /// 异步求解 `AutoEQ`（`spawn_blocking` 卸载多段非线性迭代计算，零主线程冻结）。
    pub async fn solve_autoeq_async(
        &self,
        req: AutoEqSolveRequest,
    ) -> Result<AutoEqSolveResult, CommandError> {
        let default_rate = self
            .lock()
            .map_or(SAMPLE_RATE_48K_HZ, |g| g.stream.sample_rate_hz);
        tokio::task::spawn_blocking(move || solve_autoeq_command(&req, default_rate))
            .await
            .map_err(|err| CommandError::internal(format!("异步求解 AutoEQ 任务异常：{err}")))?
    }

    #[cfg(test)]
    pub fn solve_autoeq(
        &self,
        req: &AutoEqSolveRequest,
    ) -> Result<AutoEqSolveResult, CommandError> {
        let default_rate = self
            .lock()
            .map_or(SAMPLE_RATE_48K_HZ, |g| g.stream.sample_rate_hz);
        solve_autoeq_command(req, default_rate)
    }

    /// 异步导入 Equalizer APO / REW 文本（`spawn_blocking` 卸载大文本解析）。
    pub async fn import_apo_text_async(
        &self,
        text: String,
        max_bands: Option<usize>,
    ) -> Result<ApoImportResult, CommandError> {
        let limit = match max_bands {
            Some(n) => n,
            None => self.lock().map_or(PEQ_BAND_COUNT, |g| {
                usize::from(g.capabilities.max_peq_bands)
            }),
        };
        tokio::task::spawn_blocking(move || import_apo_text_command(&text, limit))
            .await
            .map_err(|err| CommandError::internal(format!("异步导入 APO 文本任务异常：{err}")))?
    }

    #[cfg(test)]
    pub fn import_apo_text(&self, text: &str) -> Result<ApoImportResult, CommandError> {
        let max_bands = self.lock().map_or(PEQ_BAND_COUNT, |g| {
            usize::from(g.capabilities.max_peq_bands)
        });
        import_apo_text_command(text, max_bands)
    }

    /// 异步导出 Equalizer APO / REW 文本（`spawn_blocking` 卸载序列化）。
    pub async fn export_apo_text_async(
        &self,
        bands: Vec<PeqBand>,
        pre_gain_db: f32,
    ) -> Result<String, CommandError> {
        let _ = self;
        tokio::task::spawn_blocking(move || export_apo_text_command(&bands, pre_gain_db))
            .await
            .map_err(|err| CommandError::internal(format!("异步导出 APO 文本任务异常：{err}")))?
    }

    #[cfg(test)]
    pub fn export_apo_text(
        &self,
        bands: &[PeqBand],
        pre_gain_db: f32,
    ) -> Result<String, CommandError> {
        let _ = self;
        export_apo_text_command(bands, pre_gain_db)
    }

    pub async fn get_community_session(&self) -> Result<CommunitySessionDto, CommandError> {
        self.community.get_session().await
    }

    pub async fn login_community(
        &self,
        req: CommunityLoginRequest,
    ) -> Result<CommunitySessionDto, CommandError> {
        self.community.login(req).await
    }

    pub async fn community_send_email_code(
        &self,
        region: CommunityRegionDto,
        email: &str,
    ) -> Result<(), CommandError> {
        self.community.send_email_code(region, email).await
    }

    pub async fn community_register(
        &self,
        request: CommunityRegisterRequest,
    ) -> Result<CommunityRegisterResultDto, CommandError> {
        self.community.register(request).await
    }

    pub async fn logout_community(&self) -> Result<CommunitySessionDto, CommandError> {
        self.community.logout().await
    }

    pub async fn list_community_presets(
        &self,
        query: Option<String>,
        tag_id: Option<String>,
        page: Option<u32>,
        page_size: Option<u32>,
        sort: Option<String>,
        featured_only: Option<bool>,
    ) -> Result<CommunityPresetPageDto, CommandError> {
        self.community
            .list_presets(query, tag_id, page, page_size, sort, featured_only)
            .await
    }

    pub async fn record_community_download(&self, preset_id: &str) -> Result<(), CommandError> {
        self.community.record_download(preset_id).await
    }

    pub async fn toggle_community_like(
        &self,
        preset_id: &str,
    ) -> Result<CommunityLikeResultDto, CommandError> {
        self.community.toggle_like(preset_id).await
    }

    pub async fn toggle_community_favorite(
        &self,
        preset_id: &str,
    ) -> Result<CommunityFavoriteResultDto, CommandError> {
        self.community.toggle_favorite(preset_id).await
    }

    pub async fn list_community_favorites(
        &self,
    ) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        self.community.list_favorites().await
    }

    pub async fn list_my_community_presets(
        &self,
    ) -> Result<Vec<CommunityPresetRemoteDto>, CommandError> {
        self.community.list_my_presets().await
    }

    pub async fn delete_community_preset(&self, preset_id: &str) -> Result<(), CommandError> {
        self.community.delete_preset(preset_id).await
    }

    pub async fn list_community_tags(&self) -> Result<Vec<CommunityTagDto>, CommandError> {
        self.community.list_tags().await
    }

    pub async fn list_community_comments(
        &self,
        preset_id: &str,
    ) -> Result<Vec<CommunityCommentDto>, CommandError> {
        self.community.list_comments(preset_id).await
    }

    pub async fn post_community_comment(
        &self,
        preset_id: &str,
        content: &str,
    ) -> Result<CommunityCommentDto, CommandError> {
        self.community.post_comment(preset_id, content).await
    }

    #[cfg(test)]
    pub(crate) fn cached_preset_comments_count(&self, preset_id: &str) -> Option<u32> {
        self.community.cached_preset_comments_count(preset_id)
    }

    pub async fn fetch_community_avatar(&self, path_or_url: &str) -> Result<String, CommandError> {
        self.community.fetch_avatar_data_url(path_or_url).await
    }

    pub async fn fetch_official_fr_catalog(&self) -> Result<OfficialFrCatalogDto, CommandError> {
        self.community.fetch_official_fr_catalog().await
    }

    pub async fn fetch_reference_curve_points(
        &self,
        file_path: &str,
    ) -> Result<Vec<FrPointDto>, CommandError> {
        self.community.fetch_reference_curve_points(file_path).await
    }

    pub async fn publish_community_preset(
        &self,
        req: PublishPresetRequest,
    ) -> Result<CommunityPresetRemoteDto, CommandError> {
        self.community.publish_preset(req).await
    }

    // ========================================================================
    // 蓝牙高级控制与 v2-debug I2C/RAM 诊断
    // ========================================================================

    pub async fn bt_enter_pairing_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .call_value(RpcMethod::DeviceBtEnterPairing, json!({}), None)
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(|snap| {
                            snap.connected = true;
                            if let Some(vu) = &mut snap.vu {
                                vu.bt_state = Some(0x01);
                            }
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.bt_enter_pairing().await?;
                            return self.mutate(|snap| {
                                if let Some(vu) = &mut snap.vu {
                                    vu.bt_state = Some(0x01);
                                }
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.bt_enter_pairing().await?;
                self.mutate(|snap| {
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_state = Some(0x01);
                    }
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate(|snap| {
                self.ensure_connected_for_local_write(snap)?;
                if !snap.capabilities.supports_hid_snapshot
                    && !snap.capabilities.supports_ble_gaia_f31
                {
                    return Err(CommandError::unsupported_capability(
                        "bt_advanced_ctrl",
                        FirmwareTrack::V2Full,
                        snap.firmware_track,
                    ));
                }
                if let Some(vu) = &mut snap.vu {
                    vu.bt_state = Some(0x01);
                }
                Ok(())
            }),
        }
    }

    pub async fn bt_clear_pdl_async(&self) -> Result<StudioSnapshotDto, CommandError> {
        record_user_control_op();
        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .call_value(RpcMethod::DeviceBtClearPdl, json!({}), None)
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(|snap| {
                            snap.connected = true;
                            if let Some(vu) = &mut snap.vu {
                                vu.bt_state = Some(0x01);
                                vu.bt_link_count = Some(0);
                            }
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.bt_clear_pdl().await?;
                            return self.mutate(|snap| {
                                if let Some(vu) = &mut snap.vu {
                                    vu.bt_state = Some(0x01);
                                    vu.bt_link_count = Some(0);
                                }
                                Ok(())
                            });
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.bt_clear_pdl().await?;
                self.mutate(|snap| {
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_state = Some(0x01);
                        vu.bt_link_count = Some(0);
                    }
                    Ok(())
                })
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate(|snap| {
                self.ensure_connected_for_local_write(snap)?;
                if !snap.capabilities.supports_hid_snapshot
                    && !snap.capabilities.supports_ble_gaia_f31
                {
                    return Err(CommandError::unsupported_capability(
                        "bt_advanced_ctrl",
                        FirmwareTrack::V2Full,
                        snap.firmware_track,
                    ));
                }
                if let Some(vu) = &mut snap.vu {
                    vu.bt_state = Some(0x01);
                    vu.bt_link_count = Some(0);
                }
                Ok(())
            }),
        }
    }

    pub async fn clear_bt_pair_and_power_off_async(
        &self,
        confirmed: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if !confirmed {
            return Err(CommandError::invalid_args(
                "HID 0x05 将清空蓝牙配对表并立即关机，必须显式二次确认（勘误 E-11）",
                Some(json!({
                    "reason": "dangerous_confirm_required",
                    "cmd": "0x05",
                })),
            ));
        }
        record_user_control_op();

        let apply_powered_off = |snap: &mut StudioSnapshotDto| {
            snap.connected = false;
            snap.can_control_off_timer = false;
            "powered_off".clone_into(&mut snap.transport_mode);
            if let Some(vu) = &mut snap.vu {
                vu.bt_state = Some(0);
                vu.bt_link_count = Some(0);
            }
            snap.refresh_stream();
            Ok(())
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon.clear_bt_pair_and_power_off(true, None).await {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(apply_powered_off)
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            ctrl.clear_bt_pair_and_power_off(ClearBtPairConfirmation::Confirmed)
                                .await?;
                            return self.mutate(apply_powered_off);
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => {
                ctrl.clear_bt_pair_and_power_off(ClearBtPairConfirmation::Confirmed)
                    .await?;
                self.mutate(apply_powered_off)
            }
            ActiveBackend::Preview | ActiveBackend::None => self.mutate(|snap| {
                self.ensure_connected_for_local_write(snap)?;
                apply_powered_off(snap)
            }),
        }
    }

    pub async fn set_multipoint_labs_async(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
    ) -> Result<StudioSnapshotDto, CommandError> {
        self.set_multipoint_labs_with_persistence_async(
            enabled,
            acknowledge_labs_risk,
            disable_ldac_automatically,
            SwitchPersistenceMode::Persistent,
        )
        .await
    }

    pub async fn set_multipoint_labs_with_persistence_async(
        &self,
        enabled: bool,
        acknowledge_labs_risk: bool,
        disable_ldac_automatically: bool,
        persistence: SwitchPersistenceMode,
    ) -> Result<StudioSnapshotDto, CommandError> {
        if enabled && (!acknowledge_labs_risk || !disable_ldac_automatically) {
            return Err(CommandError::invalid_args(
                "启用蓝牙一拖二 Labs 前必须确认实验风险并自动关闭 Sony LDAC 以防 A2DP 内存缓冲冲突",
                Some(json!({ "reason": "multipoint_ldac_mutex" })),
            ));
        }
        record_user_control_op();

        let proto_mode = persistence.into_protocol();
        let apply_on_controller = |ctrl: Arc<Mm3aController>| async move {
            let (applied, ldac_forced_off) = ctrl
                .set_multipoint_labs_with_persistence(
                    enabled,
                    acknowledge_labs_risk,
                    disable_ldac_automatically,
                    proto_mode,
                )
                .await?;
            self.mutate(|snap| {
                snap.multipoint_enabled = applied;
                if applied || ldac_forced_off {
                    snap.ldac_enabled = false;
                }
                if let Some(vu) = &mut snap.vu {
                    if applied {
                        vu.bt_codec = Some(BT_CODEC_AAC_SEID);
                        vu.bt_link_count = Some(2);
                    } else {
                        vu.bt_link_count = Some(1);
                    }
                }
                snap.refresh_stream();
                Ok(())
            })
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .set_multipoint_labs_with_persistence(
                        enabled,
                        acknowledge_labs_risk,
                        disable_ldac_automatically,
                        proto_mode,
                        None,
                    )
                    .await
                {
                    Ok(_) => {
                        self.set_daemon_reachable(true);
                        self.mutate(|snap| {
                            snap.connected = true;
                            snap.multipoint_enabled = enabled;
                            if enabled {
                                snap.ldac_enabled = false;
                            }
                            snap.refresh_stream();
                            Ok(())
                        })
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            return apply_on_controller(ctrl).await;
                        }
                        Err(err.into())
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => apply_on_controller(ctrl).await,
            ActiveBackend::Preview | ActiveBackend::None => self.mutate(|snap| {
                self.ensure_connected_for_local_write(snap)?;
                if !snap.capabilities.supports_hid_snapshot
                    && !snap.capabilities.supports_ble_gaia_f31
                {
                    return Err(CommandError::unsupported_capability(
                        "bt_multipoint_labs",
                        FirmwareTrack::V2Full,
                        snap.firmware_track,
                    ));
                }
                snap.multipoint_enabled = enabled;
                if enabled {
                    snap.ldac_enabled = false;
                    if let Some(vu) = &mut snap.vu {
                        vu.bt_codec = Some(BT_CODEC_AAC_SEID);
                        vu.bt_link_count = Some(2);
                    }
                } else if let Some(vu) = &mut snap.vu {
                    vu.bt_link_count = Some(1);
                }
                snap.refresh_stream();
                Ok(())
            }),
        }
    }

    #[cfg(any(desktop, test))]
    pub async fn read_acm_i2c_register_async(
        &self,
        bus_address: &str,
        page: u8,
        reg: u8,
    ) -> Result<I2cRegisterSnapshotDto, CommandError> {
        let addr = validate_acm_single_read(bus_address, page, reg)?;
        tracing::info!(
            chip = format_args!("0x{addr:02X}"),
            page = format_args!("0x{page:02X}"),
            reg = format_args!("0x{reg:02X}"),
            "读取 ACM8625S I2C 寄存器"
        );

        let read_on_controller = |ctrl: Arc<Mm3aController>| async move {
            let res = ctrl
                .debug_acm_i2c_read(AcmI2cReadRequest {
                    chip_addr: addr,
                    page,
                    reg,
                    len: 1,
                })
                .await?;
            let val = res.data.first().copied().ok_or_else(|| {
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
            })?;
            let entry = format_acm_register_snapshot(addr, page, reg, val, false);
            self.cache_debug_register(entry.clone());
            Ok(entry)
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                match daemon
                    .debug_acm_i2c_read(AcmI2cReadRequest {
                        chip_addr: addr,
                        page,
                        reg,
                        len: 1,
                    })
                    .await
                {
                    Ok(res) => {
                        self.set_daemon_reachable(true);
                        let val = res.data.first().copied().ok_or_else(|| {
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
                        })?;
                        let entry = format_acm_register_snapshot(addr, page, reg, val, false);
                        self.cache_debug_register(entry.clone());
                        return Ok(entry);
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            return read_on_controller(ctrl).await;
                        }
                        return Err(err.into());
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => return read_on_controller(ctrl).await,
            ActiveBackend::Preview | ActiveBackend::None => {}
        }

        let snap = self.lock()?.clone();
        if snap.firmware_track != FirmwareTrack::V2Debug {
            return Err(CommandError::unsupported_capability(
                "acm_i2c_debug",
                FirmwareTrack::V2Debug,
                snap.firmware_track,
            ));
        }
        self.ensure_connected_for_local_write(&snap)?;

        let page_hex = Some(format!("0x{page:02X}"));
        let reg_hex = format!("0x{reg:02X}");
        let bus_hex = format!("0x{addr:02X}");
        if let Ok(regs) = self.debug_registers.lock()
            && let Some(found) = regs.iter().find(|r| {
                r.bus_address == bus_hex && r.page_hex == page_hex && r.reg_hex == reg_hex
            })
        {
            return Ok(found.clone());
        }
        let entry = format_acm_register_snapshot(addr, page, reg, 0x00, false);
        self.cache_debug_register(entry.clone());
        Ok(entry)
    }

    #[cfg(any(desktop, test))]
    pub async fn get_debug_agent_armed_async(&self) -> Result<bool, CommandError> {
        let query_on_controller = |ctrl: Arc<Mm3aController>| async move {
            let (has_hid, has_ble) = ctrl.transport_status().await;
            if !has_hid && !has_ble {
                return Err(CommandError::device_not_found(
                    "未检测到已连接的 MOONDROP MM3A 设备（请连接 USB-C 或 BLE 后重试）",
                    Some(json!({ "reason": "no_transport" })),
                ));
            }
            let caps = ctrl.capabilities();
            if caps.track != FirmwareTrack::V2Debug {
                return Err(CommandError::unsupported_capability(
                    "debug_ram_snapshot",
                    FirmwareTrack::V2Debug,
                    caps.track,
                ));
            }
            let status = ctrl.debug_agent_status().await?;
            Ok(status.armed)
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let snap = self.lock()?.clone();
                if snap.connected && snap.firmware_track != FirmwareTrack::V2Debug {
                    return Err(CommandError::unsupported_capability(
                        "debug_ram_snapshot",
                        FirmwareTrack::V2Debug,
                        snap.firmware_track,
                    ));
                }
                match daemon.debug_agent_status().await {
                    Ok(status) => {
                        self.set_daemon_reachable(true);
                        return Ok(status.armed);
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            return query_on_controller(ctrl).await;
                        }
                        return Err(err.into());
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => return query_on_controller(ctrl).await,
            ActiveBackend::Preview | ActiveBackend::None => {}
        }

        let snap = self.lock()?.clone();
        if snap.firmware_track != FirmwareTrack::V2Debug {
            return Err(CommandError::unsupported_capability(
                "debug_ram_snapshot",
                FirmwareTrack::V2Debug,
                snap.firmware_track,
            ));
        }
        self.ensure_connected_for_local_write(&snap)?;
        if !snap.can_control_off_timer {
            return Err(CommandError::from(CoreError::UnsupportedByFirmwareTrack {
                feature: "hid_debug_only",
                required: FirmwareTrack::V2Debug,
                current: snap.firmware_track,
            }));
        }
        Ok(self.preview_debug_agent_armed.load(Ordering::Acquire))
    }

    #[cfg(any(desktop, test))]
    pub async fn set_debug_agent_armed_async(&self, armed: bool) -> Result<bool, CommandError> {
        tracing::info!(armed, "切换调试代理武装状态");
        record_user_control_op();
        let set_on_controller = |ctrl: Arc<Mm3aController>| async move {
            let (has_hid, has_ble) = ctrl.transport_status().await;
            if !has_hid && !has_ble {
                return Err(CommandError::device_not_found(
                    "未检测到已连接的 MOONDROP MM3A 设备（请连接 USB-C 或 BLE 后重试）",
                    Some(json!({ "reason": "no_transport" })),
                ));
            }
            let caps = ctrl.capabilities();
            if caps.track != FirmwareTrack::V2Debug {
                return Err(CommandError::unsupported_capability(
                    "debug_ram_snapshot",
                    FirmwareTrack::V2Debug,
                    caps.track,
                ));
            }
            let status = ctrl.debug_agent_arm(armed).await?;
            Ok(status.armed)
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let snap = self.lock()?.clone();
                if snap.connected && snap.firmware_track != FirmwareTrack::V2Debug {
                    return Err(CommandError::unsupported_capability(
                        "debug_ram_snapshot",
                        FirmwareTrack::V2Debug,
                        snap.firmware_track,
                    ));
                }
                match daemon.debug_agent_arm(armed, None).await {
                    Ok((_, status)) => {
                        self.set_daemon_reachable(true);
                        return Ok(status.armed);
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            return set_on_controller(ctrl).await;
                        }
                        return Err(err.into());
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => return set_on_controller(ctrl).await,
            ActiveBackend::Preview | ActiveBackend::None => {}
        }

        let snap = self.lock()?.clone();
        if snap.firmware_track != FirmwareTrack::V2Debug {
            return Err(CommandError::unsupported_capability(
                "debug_ram_snapshot",
                FirmwareTrack::V2Debug,
                snap.firmware_track,
            ));
        }
        self.ensure_connected_for_local_write(&snap)?;
        if !snap.can_control_off_timer {
            return Err(CommandError::from(CoreError::UnsupportedByFirmwareTrack {
                feature: "hid_debug_only",
                required: FirmwareTrack::V2Debug,
                current: snap.firmware_track,
            }));
        }
        self.preview_debug_agent_armed
            .store(armed, Ordering::Release);
        Ok(armed)
    }

    #[cfg(any(desktop, test))]
    pub async fn write_acm_i2c_register_async(
        &self,
        bus_address: &str,
        page: u8,
        reg: u8,
        value: u8,
    ) -> Result<I2cRegisterSnapshotDto, CommandError> {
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

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => match daemon.debug_acm_i2c_write(&req, None).await {
                Ok(_) => {
                    self.set_daemon_reachable(true);
                    let entry = format_acm_register_snapshot(addr, page, reg, value, true);
                    self.cache_debug_register(entry.clone());
                    return Ok(entry);
                }
                Err(err) => {
                    if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                        ctrl.debug_acm_i2c_write(&req).await?;
                        let entry = format_acm_register_snapshot(addr, page, reg, value, true);
                        self.cache_debug_register(entry.clone());
                        return Ok(entry);
                    }
                    return Err(err.into());
                }
            },
            ActiveBackend::Controller(ctrl) => {
                ctrl.debug_acm_i2c_write(&req).await?;
                let entry = format_acm_register_snapshot(addr, page, reg, value, true);
                self.cache_debug_register(entry.clone());
                return Ok(entry);
            }
            ActiveBackend::Preview | ActiveBackend::None => {}
        }

        let snap = self.lock()?.clone();
        if snap.firmware_track != FirmwareTrack::V2Debug {
            return Err(CommandError::unsupported_capability(
                "acm_i2c_debug",
                FirmwareTrack::V2Debug,
                snap.firmware_track,
            ));
        }
        self.ensure_connected_for_local_write(&snap)?;

        let entry = format_acm_register_snapshot(addr, page, reg, value, true);
        self.cache_debug_register(entry.clone());
        Ok(entry)
    }

    #[cfg(any(desktop, test))]
    pub async fn read_debug_ram_snapshot_async(&self) -> Result<DebugRamSnapshotDto, CommandError> {
        let read_on_controller = |ctrl: Arc<Mm3aController>| async move {
            let (has_hid, has_ble) = ctrl.transport_status().await;
            if !has_hid && !has_ble {
                return Err(CommandError::device_not_found(
                    "未检测到已连接的 MOONDROP MM3A 设备（请连接 USB-C 或 BLE 后重试）",
                    Some(json!({ "reason": "no_transport" })),
                ));
            }
            let caps = ctrl.capabilities();
            if caps.track != FirmwareTrack::V2Debug {
                return Err(CommandError::unsupported_capability(
                    "debug_ram_snapshot",
                    FirmwareTrack::V2Debug,
                    caps.track,
                ));
            }
            let ram = ctrl.debug_ram_snapshot(&RamSnapshotRegion::ALL).await?;
            let armed = ctrl.debug_agent_status().await.ok().map(|s| s.armed);
            let snap = self.lock()?.clone();
            self.build_debug_ram_dto_with_arm(&snap, Some(&ram.regions), armed)
        };

        match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(daemon) => {
                let snap = self.lock()?.clone();
                if snap.connected && snap.firmware_track != FirmwareTrack::V2Debug {
                    return Err(CommandError::unsupported_capability(
                        "debug_ram_snapshot",
                        FirmwareTrack::V2Debug,
                        snap.firmware_track,
                    ));
                }
                match daemon.debug_ram_snapshot(&RamSnapshotRegion::ALL).await {
                    Ok(ram) => {
                        self.set_daemon_reachable(true);
                        let armed = daemon.debug_agent_status().await.ok().map(|s| s.armed);
                        return self.build_debug_ram_dto_with_arm(&snap, Some(&ram.regions), armed);
                    }
                    Err(err) => {
                        if let Some(ctrl) = self.fallback_on_daemon_error(&err).await {
                            return read_on_controller(ctrl).await;
                        }
                        return Err(err.into());
                    }
                }
            }
            ActiveBackend::Controller(ctrl) => return read_on_controller(ctrl).await,
            ActiveBackend::Preview | ActiveBackend::None => {}
        }

        let snap = self.lock()?.clone();
        if snap.firmware_track != FirmwareTrack::V2Debug {
            return Err(CommandError::unsupported_capability(
                "debug_ram_snapshot",
                FirmwareTrack::V2Debug,
                snap.firmware_track,
            ));
        }
        self.ensure_connected_for_local_write(&snap)?;
        let preview_armed = self.preview_debug_agent_armed.load(Ordering::Acquire);
        self.build_debug_ram_dto_with_arm(&snap, None, Some(preview_armed))
    }

    #[cfg(any(desktop, test))]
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

    #[cfg(any(desktop, test))]
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn build_debug_ram_dto(
        &self,
        snap: &StudioSnapshotDto,
        ram_entries: Option<&[mm3a_core::RamSnapshotEntry]>,
    ) -> Result<DebugRamSnapshotDto, CommandError> {
        self.build_debug_ram_dto_with_arm(snap, ram_entries, None)
    }

    #[cfg(any(desktop, test))]
    #[allow(clippy::too_many_lines)]
    pub(crate) fn build_debug_ram_dto_with_arm(
        &self,
        snap: &StudioSnapshotDto,
        ram_entries: Option<&[mm3a_core::RamSnapshotEntry]>,
        debug_agent_armed: Option<bool>,
    ) -> Result<DebugRamSnapshotDto, CommandError> {
        // 当存在真机硬件实读（`ram_entries.is_some()`）时，必须严检 `V2CfgRam.raw_hex`
        // 合法且 >= 16 B，绝不允许回退到本地缓存伪造；仅在无硬件实读（预览模式 `None`）时由快照投影。
        let (nvram_page0_hex, crc8_byte, v2_flags_byte) = if let Some(list) = ram_entries {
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
            (
                format_spaced_upper_hex(slice16),
                slice16[V2_NVRAM_CRC_OFFSET],
                slice16[3],
            )
        } else {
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
            (
                format_spaced_upper_hex(&encoded),
                encoded[V2_NVRAM_CRC_OFFSET],
                snap.boot_config.v2_flags,
            )
        };

        let ring_entry = ram_entries
            .and_then(|list| list.iter().find(|e| e.region == RamSnapshotRegion::RingLog));
        let ring_raw_bytes = ring_entry
            .and_then(|e| e.raw_hex.as_deref())
            .and_then(parse_compact_hex_bytes);
        let ring_log_head = ring_entry.and_then(|e| {
            e.summary
                .get("ringHead")
                .and_then(Value::as_u64)
                .and_then(|v| u8::try_from(v).ok())
                .or_else(|| ring_raw_bytes.as_deref().and_then(|b| b.first().copied()))
        });
        let ring_log_hex = ring_raw_bytes.as_deref().map(format_spaced_upper_hex);
        let ring_log_events = ring_raw_bytes.as_deref().filter(|b| b.len() >= 6).map(|b| {
            let mut entries = [0_u8; 5];
            entries.copy_from_slice(&b[1..6]);
            let ring = DebugRingLog {
                head: ring_log_head.unwrap_or(b[0]),
                entries,
            };
            ring.chronological_entries()
                .into_iter()
                .map(|(slot, raw_byte, evt)| DebugRingEventDto {
                    slot: u8::try_from(slot).unwrap_or(0),
                    raw_byte,
                    raw_hex: format!("0x{raw_byte:02X}"),
                    category: evt.category().to_owned(),
                    name: evt.code_name().to_owned(),
                })
                .collect::<Vec<_>>()
        });

        let regions_raw_hex = ram_entries.and_then(|list| {
            let mut map = BTreeMap::new();
            for entry in list {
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
            if map.is_empty() { None } else { Some(map) }
        });

        let bt_summary = ram_entries
            .and_then(|list| {
                list.iter()
                    .find(|e| e.region == RamSnapshotRegion::BtTelemetry)
            })
            .map(|e| &e.summary);
        let sys_summary = ram_entries
            .and_then(|list| {
                list.iter()
                    .find(|e| e.region == RamSnapshotRegion::SysState)
            })
            .map(|e| &e.summary);

        let bt_state_code = bt_summary
            .and_then(|s| s.get("btState"))
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .or_else(|| snap.vu.and_then(|v| v.bt_state));
        let bt_codec_code = bt_summary
            .and_then(|s| s.get("btCodec"))
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .or_else(|| snap.vu.and_then(|v| v.bt_codec));
        let bt_latency_ms = bt_summary
            .and_then(|s| s.get("btLatencyMs"))
            .and_then(Value::as_u64)
            .and_then(|v| u16::try_from(v).ok())
            .or_else(|| snap.vu.and_then(|v| v.bt_latency_ms));
        let bt_link_count = bt_summary
            .and_then(|s| s.get("btLinkCount"))
            .and_then(Value::as_u64)
            .and_then(|v| u8::try_from(v).ok())
            .or_else(|| snap.vu.and_then(|v| v.bt_link_count));
        let sample_rate_hz = sys_summary
            .and_then(|s| s.get("sampleRateHz"))
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .or(Some(snap.stream.sample_rate_hz));

        let registers = self
            .debug_registers
            .lock()
            .map_or_else(|_| Vec::new(), |g| g.clone());

        Ok(DebugRamSnapshotDto {
            captured_at: current_iso8601_utc(),
            firmware_track: snap.firmware_track,
            nvram_page0_hex,
            v2_cfg_crc8_hex: format!("0x{crc8_byte:02X}"),
            v2_flags_hex: format!("0x{v2_flags_byte:02X}"),
            active_source_code: snap.input_source.as_u8(),
            bt_state_code,
            bt_codec_code,
            bt_latency_ms,
            bt_link_count,
            sample_rate_hz,
            registers,
            ring_log_head,
            ring_log_hex,
            ring_log_events,
            regions_raw_hex,
            debug_agent_armed,
        })
    }
}

#[cfg(feature = "dev-debug")]
impl StudioState {
    pub fn dev_debug(&self) -> &crate::dev_debug::DevDebugState {
        &self.dev_debug
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_dev_trace(
        &self,
        kind: impl Into<String>,
        name: impl Into<String>,
        ok: bool,
        duration_ms: Option<u64>,
        revision: Option<u64>,
        error_code: Option<String>,
        detail: Value,
    ) {
        self.dev_debug
            .record_trace(kind, name, ok, duration_ms, revision, error_code, detail);
    }

    /// 同步安装初始进程内 Mock 轨道（供 `lib.rs` `setup` 读取 `MM3A_MOCK_TRACK` 时使用）。
    pub fn install_dev_mock_track_sync(&self, track: FirmwareTrack) {
        let _ = self.dev_debug.install_mock_track(track);
        self.set_peq_bands_hydrated(false);
        let mut preview_guard = self
            .preview_active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *preview_guard = false;
        self.record_dev_trace(
            "dev",
            "install_dev_mock_track",
            true,
            None,
            None,
            None,
            json!({ "track": track }),
        );
    }

    /// 在进程内动态切换/启用 `InMemoryMockTransport` 到目标固件轨道，刷新真实 `Mm3aController` 并返回最新快照。
    pub async fn dev_switch_mock_track_async(
        &self,
        track: FirmwareTrack,
    ) -> Result<StudioSnapshotDto, CommandError> {
        let started = std::time::Instant::now();
        let _ = self.dev_debug.install_mock_track(track);
        self.set_peq_bands_hydrated(false);
        {
            let mut preview_guard = self
                .preview_active
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *preview_guard = false;
        }
        {
            let mut snap_guard = self
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            snap_guard.vu = None;
        }
        let refreshed = self.refresh_snapshot_with_ble_scan(false).await;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        match &refreshed {
            Ok(snap) => {
                self.record_dev_trace(
                    "dev",
                    "dev_switch_mock_track",
                    true,
                    Some(duration_ms),
                    Some(snap.revision),
                    None,
                    json!({
                        "track": track,
                        "detectedTrack": snap.firmware_track,
                        "transportMode": snap.transport_mode,
                    }),
                );
            }
            Err(err) => {
                self.record_dev_trace(
                    "dev",
                    "dev_switch_mock_track",
                    false,
                    Some(duration_ms),
                    None,
                    Some(format!("{:?}", err.code)),
                    json!({
                        "track": track,
                        "details": err.details,
                    }),
                );
            }
        }
        refreshed
    }

    /// 一次性应用复合开发测试场景（固件轨道 + 传输模式 + 在线态），返回最新脱敏快照。
    pub async fn dev_apply_scenario_async(
        &self,
        request: crate::dev_debug::DevApplyScenarioRequest,
    ) -> Result<crate::dev_debug::DevApplyScenarioResultDto, CommandError> {
        let started = std::time::Instant::now();
        let _ = self.dev_debug.install_mock_scenario(
            request.track,
            request.transport_mode,
            request.online,
        );
        self.set_peq_bands_hydrated(false);
        {
            let mut preview_guard = self
                .preview_active
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *preview_guard = false;
        }
        {
            let mut snap_guard = self
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            snap_guard.vu = None;
        }
        let refreshed = self.refresh_snapshot_with_ble_scan(false).await;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        match &refreshed {
            Ok(snap) => {
                self.record_dev_trace(
                    "dev",
                    "dev_apply_scenario",
                    true,
                    Some(duration_ms),
                    Some(snap.revision),
                    None,
                    json!({
                        "track": request.track,
                        "transportMode": request.transport_mode,
                        "online": request.online,
                        "connected": snap.connected,
                        "resolvedTransportMode": snap.transport_mode,
                    }),
                );
            }
            Err(err) => {
                self.record_dev_trace(
                    "dev",
                    "dev_apply_scenario",
                    false,
                    Some(duration_ms),
                    None,
                    Some(format!("{:?}", err.code)),
                    json!({
                        "track": request.track,
                        "transportMode": request.transport_mode,
                        "online": request.online,
                        "details": err.details,
                    }),
                );
            }
        }
        let snapshot = refreshed?;
        Ok(crate::dev_debug::DevApplyScenarioResultDto {
            track: request.track,
            transport_mode: request.transport_mode,
            online: request.online,
            snapshot,
        })
    }

    /// 返回单次全量开发诊断快照（聚合后端路由、Mock 轨道、状态快照、窗口列表、TX 计数与 trace 总数）。
    pub async fn dev_dump_diagnostics_async(
        &self,
        windows: Vec<crate::dev_debug::DevWindowStateDto>,
    ) -> Result<crate::dev_debug::DevDiagnosticsDumpDto, CommandError> {
        let active_backend = match self.resolve_active_backend().await {
            #[cfg(desktop)]
            ActiveBackend::Daemon(_) => "daemon",
            ActiveBackend::Controller(_) => "controller",
            ActiveBackend::Preview => "preview",
            ActiveBackend::None => "none",
        }
        .to_owned();
        let snapshot = self.snapshot()?;
        let preview_active = self.is_preview_active();
        let is_ota_active = is_ota_phase_active(&snapshot.ota.phase);
        #[cfg(desktop)]
        let daemon_endpoint = self
            .daemon_backend
            .as_ref()
            .map(|d| d.endpoint().display().to_string());
        #[cfg(not(desktop))]
        let daemon_endpoint: Option<String> = None;
        let controller_session_generation = self
            .dev_debug
            .mock_controller()
            .or_else(|| self.controller.clone())
            .map(|ctrl| ctrl.session_generation().0);
        let mock_track = self.dev_debug.mock_track();
        let mock_tx_counts = self.dev_debug.mock_tx_counts();
        let trace_count = self.dev_debug.trace_count();

        Ok(crate::dev_debug::DevDiagnosticsDumpDto {
            active_backend,
            mock_track,
            snapshot,
            preview_active,
            allow_preview: self.allow_preview,
            enable_native_discovery: self.native_discovery_enabled(),
            is_ota_active,
            daemon_endpoint,
            controller_session_generation,
            windows,
            mock_tx_counts,
            trace_count,
        })
    }

    /// 异步在 `offline_builds_dir` 中生成合法合成 `.fot` 容器（`spawn_blocking` 卸载 857 KB 写盘，严格防路径穿越）。
    pub async fn dev_build_synthetic_fot_async(
        &self,
        file_name: Option<String>,
    ) -> Result<crate::dev_debug::DevSyntheticFotDto, CommandError> {
        let out_dir = self.offline_builds_dir.clone();
        let res = tokio::task::spawn_blocking(move || {
            crate::dev_debug::build_synthetic_fot_in_dir(&out_dir, file_name.as_deref())
        })
        .await
        .map_err(|err| CommandError::internal(format!("异步生成合成固件任务异常：{err}")))?;
        match &res {
            Ok(dto) => {
                self.record_dev_trace(
                    "dev",
                    "dev_build_synthetic_fot",
                    true,
                    None,
                    None,
                    None,
                    json!({
                        "sizeBytes": dto.size_bytes,
                        "sha256Prefix": &dto.sha256[..dto.sha256.len().min(12)],
                    }),
                );
            }
            Err(err) => {
                self.record_dev_trace(
                    "dev",
                    "dev_build_synthetic_fot",
                    false,
                    None,
                    None,
                    Some(format!("{:?}", err.code)),
                    json!({ "details": err.details }),
                );
            }
        }
        res
    }

    /// 同步生成合法合成 `.fot` 容器（仅供单测直接断言路径穿越校验）。
    #[cfg(test)]
    pub fn dev_build_synthetic_fot(
        &self,
        file_name: Option<&str>,
    ) -> Result<crate::dev_debug::DevSyntheticFotDto, CommandError> {
        let res = crate::dev_debug::build_synthetic_fot_in_dir(&self.offline_builds_dir, file_name);
        match &res {
            Ok(dto) => {
                self.record_dev_trace(
                    "dev",
                    "dev_build_synthetic_fot",
                    true,
                    None,
                    None,
                    None,
                    json!({
                        "sizeBytes": dto.size_bytes,
                        "sha256Prefix": &dto.sha256[..dto.sha256.len().min(12)],
                    }),
                );
            }
            Err(err) => {
                self.record_dev_trace(
                    "dev",
                    "dev_build_synthetic_fot",
                    false,
                    None,
                    None,
                    Some(format!("{:?}", err.code)),
                    json!({ "details": err.details }),
                );
            }
        }
        res
    }

    /// 在进程内状态快照上设置模拟 OTA 阶段，供验证 OTA 防误退守卫与 UI 展示。
    pub fn set_dev_mock_ota_phase(&self, phase: &str, hold_remaining_ms: u64) -> StudioSnapshotDto {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        phase.clone_into(&mut guard.ota.phase);
        guard.ota.hold_remaining_ms = hold_remaining_ms;
        guard.revision = guard.revision.saturating_add(1);
        guard.clone()
    }
}

#[cfg(any(desktop, test))]
fn parse_compact_hex_bytes(hex: &str) -> Option<Vec<u8>> {
    let cleaned: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() || !cleaned.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(cleaned.len() / 2);
    for idx in (0..cleaned.len()).step_by(2) {
        let byte = u8::from_str_radix(&cleaned[idx..idx + 2], 16).ok()?;
        out.push(byte);
    }
    Some(out)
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
