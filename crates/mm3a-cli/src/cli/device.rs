//! `device` 子命令实现：探测、快照、音量/声道/休眠/灯效/蓝牙/电源控制与 `debug` 委托。

use std::path::PathBuf;

use mm3a_core::ClearBtPairConfirmation;
use mm3a_protocol::constants::{MASTER_VOL_DELTA_MAX, MASTER_VOL_DELTA_MIN};
use mm3a_protocol::{
    LedConfig, LedMode, MuteAction, SwitchFeature, V2_FLAG_BOOT_SOURCE_OVERRIDE,
    V2_FLAG_PROMPT_TONE_MUTED, VolumeCommand,
};
use serde_json::{Value, json};

use super::args::{DefaultInputArg, DeviceCommands, LedModeArg, PersistenceFlags};
use super::debug::run_device_debug_command;
use super::output::parse_rgb;
use crate::backend::transport_helpers::clear_bt_pair_unconfirmed_error;
use crate::backend::{BackendMode, DeviceBackend, MockTrackArg, MuteArg, create_backend};
use crate::error::{CliError, CliErrorCode};

/// 将原厂 `1.2.5` 上对 `device volume` / `device mute` 的不支持错误升级为 ADR-002 Flash 磨损硬拦截。
fn map_stock_volume_flash_guard(err: CliError) -> CliError {
    if err.code != CliErrorCode::UnsupportedCapability {
        return err;
    }
    let is_stock125 = err
        .details
        .as_ref()
        .and_then(|d| d.get("currentTrack"))
        .and_then(Value::as_str)
        .is_some_and(|t| matches!(t, "Stock125" | "stock_125"));
    if is_stock125 {
        return CliError::flash_protection_blocked(
            "原厂 1.2.5 无易失硬件主音量（HID 0x24），经 HID 0x23 调音会立即擦写内置 SPI NOR Flash（ADR-002 / E-06）",
            Some(json!({
                "currentTrack": "stock_125",
                "recommendedTrack": "custom_v2_lite",
                "errataRef": "E-06",
            })),
        );
    }
    err
}

pub async fn run_device_command(
    backend: BackendMode,
    daemon_endpoint: Option<PathBuf>,
    mock_track: MockTrackArg,
    action: &DeviceCommands,
) -> Result<(Value, String), CliError> {
    if matches!(
        action,
        DeviceCommands::ClearBtPair {
            confirm_clear_and_power_off: false
        }
    ) {
        return Err(clear_bt_pair_unconfirmed_error());
    }

    let mut dev = create_backend(backend, daemon_endpoint, mock_track).await?;
    let res = dispatch_device_command(dev.as_mut(), action).await;
    dev.shutdown().await;
    res
}

async fn dispatch_device_command(
    dev: &mut dyn DeviceBackend,
    action: &DeviceCommands,
) -> Result<(Value, String), CliError> {
    match action {
        DeviceCommands::Probe
        | DeviceCommands::Status
        | DeviceCommands::Snapshot
        | DeviceCommands::Vu => handle_read_commands(dev, action).await,
        DeviceCommands::Input { .. }
        | DeviceCommands::SetSource { .. }
        | DeviceCommands::Volume { .. }
        | DeviceCommands::Mute { .. }
        | DeviceCommands::SetVolume { .. } => handle_source_and_volume_commands(dev, action).await,
        DeviceCommands::LrReverse { .. }
        | DeviceCommands::SetLr { .. }
        | DeviceCommands::LrBalance { .. }
        | DeviceCommands::MonoDownmix { .. }
        | DeviceCommands::SetPreGain { .. } => handle_channel_and_gain_commands(dev, action).await,
        DeviceCommands::Sleep { .. }
        | DeviceCommands::SetAutoSleep { .. }
        | DeviceCommands::Led { .. }
        | DeviceCommands::BootConfig { .. } => handle_system_commands(dev, action).await,
        DeviceCommands::Ldac { .. }
        | DeviceCommands::BtGameMode { .. }
        | DeviceCommands::BtPair
        | DeviceCommands::BtClearPdl
        | DeviceCommands::MultipointLabs { .. }
        | DeviceCommands::PowerOff
        | DeviceCommands::ClearBtPair { .. } => handle_bt_and_power_commands(dev, action).await,
        DeviceCommands::Debug { action } => run_device_debug_command(dev, action).await,
    }
}

async fn handle_read_commands(
    dev: &mut dyn DeviceBackend,
    action: &DeviceCommands,
) -> Result<(Value, String), CliError> {
    match action {
        DeviceCommands::Probe => {
            let res = dev.probe().await?;
            let text = format!(
                "后端: {}  型号: {}  固件: {}  轨道: {:?}  flashWearBug: {}",
                res.backend,
                res.model_name.as_deref().unwrap_or("unknown"),
                res.firmware_version.as_deref().unwrap_or("unknown"),
                res.track,
                res.capabilities.has_stock_pre_gain_flash_wear_bug
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Status => {
            let st = dev.status().await?;
            let text = format!(
                "后端: {}  轨道: {:?} ({})  输入源: {:?}  主音量: {}/{}  静音: {}",
                st.backend,
                st.track,
                st.snapshot.firmware_version,
                st.snapshot.source,
                st.snapshot.master_volume,
                st.snapshot.master_volume_max,
                st.snapshot.muted,
            );
            let val = serde_json::to_value(st)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Snapshot => {
            let snap = dev.snapshot().await?;
            let text = format!(
                "轨道: {:?} ({})  输入源: {:?}  主音量: {}/{}  静音: {}  L/R 互换: {}  PRE_GAIN: {:.2} dB",
                snap.track,
                snap.firmware_version,
                snap.source,
                snap.master_volume,
                snap.master_volume_max,
                snap.muted,
                snap.lr_reverse,
                snap.pre_gain_db,
            );
            let val = serde_json::to_value(snap)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Vu => {
            let vu = dev.read_vu_telemetry().await?;
            let text = format!(
                "VU L={} R={} AVG={} clip={} sr={:?} bt_codec={:?} latency_ms={:?} game_mode={:?}",
                vu.left_peak,
                vu.right_peak,
                vu.average_peak,
                vu.clipping,
                vu.sample_rate_hz,
                vu.bt_codec,
                vu.bt_latency_ms,
                vu.bt_game_mode,
            );
            let val = serde_json::to_value(vu)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        _ => Err(CliError::internal_error("未预期的只读设备命令路由")),
    }
}

async fn handle_source_and_volume_commands(
    dev: &mut dyn DeviceBackend,
    action: &DeviceCommands,
) -> Result<(Value, String), CliError> {
    match action {
        DeviceCommands::Input { source } | DeviceCommands::SetSource { source } => {
            let res = dev.set_source((*source).into()).await?;
            let text = format!(
                "已切换输入源：{:?}（帧 {}）",
                res.snapshot.source, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Volume {
            volume,
            set,
            delta,
            keep_muted_on_up,
            mute,
            persistence,
        } => {
            handle_volume_command(
                dev,
                *volume,
                *set,
                *delta,
                *keep_muted_on_up,
                *mute,
                *persistence,
            )
            .await
        }
        DeviceCommands::Mute { state } => {
            let res = dev
                .apply_volume_command(VolumeCommand::MuteOnly(MuteAction::from(*state)))
                .await
                .map_err(map_stock_volume_flash_guard)?;
            let text = format!(
                "已设置静音：{}（帧 {}）",
                res.snapshot.muted, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::SetVolume {
            volume,
            mute,
            persistence,
        } => {
            let mode = persistence.resolve(SwitchFeature::MasterVolume)?;
            let cmd = VolumeCommand::Absolute {
                level: *volume,
                mute: MuteAction::from_opt_bool(*mute),
                persistence: mode,
            };
            let res = dev
                .apply_volume_command(cmd)
                .await
                .map_err(map_stock_volume_flash_guard)?;
            let text = format!(
                "已设置主音量：{}/{} 静音={}（帧 {}）",
                res.snapshot.master_volume,
                res.snapshot.master_volume_max,
                res.snapshot.muted,
                res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        _ => Err(CliError::internal_error("未预期的输入源或音量设备命令路由")),
    }
}

async fn handle_channel_and_gain_commands(
    dev: &mut dyn DeviceBackend,
    action: &DeviceCommands,
) -> Result<(Value, String), CliError> {
    match action {
        DeviceCommands::LrReverse { state, persistence }
        | DeviceCommands::SetLr { state, persistence } => {
            let requested = persistence.requested();
            let res = dev
                .set_lr_with_persistence(state.as_bool(), requested)
                .await?;
            let mode_text = match requested {
                Some(mode) => format!("{mode:?}"),
                None => "track_default".to_owned(),
            };
            let text = format!(
                "已设置 L/R 互换：{} persistence={mode_text}（帧 {}）",
                res.snapshot.lr_reverse, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::LrBalance {
            left_db,
            right_db,
            persistence,
        } => {
            let mode = persistence.resolve(SwitchFeature::LrBalance)?;
            let val = dev
                .set_lr_balance(*left_db, *right_db, mode.as_bool())
                .await?;
            let text = format!(
                "已设置 L/R 平衡衰减：L={left_db:.2} dB R={right_db:.2} dB persistence={mode:?}"
            );
            Ok((val, text))
        }
        DeviceCommands::MonoDownmix { state } => {
            let val = dev.set_mono_downmix(state.as_bool()).await?;
            let text = format!("已设置单声道 -3 dB 下混：{}", state.as_bool());
            Ok((val, text))
        }
        DeviceCommands::SetPreGain { db, purpose } => {
            let res = dev.set_pre_gain(*db, *purpose).await?;
            let text = format!(
                "已设置 PRE_GAIN：{:.2} dB（帧 {}）",
                res.snapshot.pre_gain_db, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        _ => Err(CliError::internal_error("未预期的声道或增益设备命令路由")),
    }
}

async fn handle_volume_command(
    dev: &mut dyn DeviceBackend,
    volume: Option<u8>,
    set: Option<u8>,
    delta: Option<i8>,
    keep_muted_on_up: bool,
    mute: Option<MuteArg>,
    persistence: PersistenceFlags,
) -> Result<(Value, String), CliError> {
    let cmd = if let Some(d) = delta {
        if !(MASTER_VOL_DELTA_MIN..=MASTER_VOL_DELTA_MAX).contains(&d) {
            return Err(CliError::invalid_args(
                format!(
                    "相对音量步进 delta 超出允许范围 {MASTER_VOL_DELTA_MIN}..={MASTER_VOL_DELTA_MAX}（实际为 {d}）"
                ),
                Some(json!({ "field": "delta", "value": d })),
            ));
        }
        VolumeCommand::RelativeStep {
            delta: d,
            unmute_on_up: !keep_muted_on_up,
        }
    } else if let Some(level) = set.or(volume) {
        let mode = persistence.resolve(SwitchFeature::MasterVolume)?;
        let mute_action = mute.map_or(MuteAction::Unchanged, MuteAction::from);
        VolumeCommand::Absolute {
            level,
            mute: mute_action,
            persistence: mode,
        }
    } else if let Some(mute_arg) = mute {
        if persistence.persist {
            return Err(CliError::invalid_args(
                "仅静音切换（--mute）为易失操作，不能同时指定 --persist；请配合 --set <0..100> 使用",
                None,
            ));
        }
        VolumeCommand::MuteOnly(MuteAction::from(mute_arg))
    } else {
        return Err(CliError::invalid_args(
            "必须指定 <0..100>、--set <0..100>、--delta <-100..100> 或 --mute <on|off|toggle> 之一",
            None,
        ));
    };
    let res = dev
        .apply_volume_command(cmd)
        .await
        .map_err(map_stock_volume_flash_guard)?;
    let text = format!(
        "已调节主音量：{}/{} 静音={}（帧 {}）",
        res.snapshot.master_volume,
        res.snapshot.master_volume_max,
        res.snapshot.muted,
        res.transport_frame_hex
    );
    let val = serde_json::to_value(res).map_err(|err| CliError::internal_error(err.to_string()))?;
    Ok((val, text))
}

async fn handle_system_commands(
    dev: &mut dyn DeviceBackend,
    action: &DeviceCommands,
) -> Result<(Value, String), CliError> {
    match action {
        DeviceCommands::Sleep {
            enabled,
            timeout_sec,
            persistence,
        } => {
            let mode = persistence.resolve(SwitchFeature::AutoSleep)?;
            let val = dev
                .set_sleep_with_persistence(*enabled, *timeout_sec, mode)
                .await?;
            let text = format!(
                "已设置自动休眠：enabled={enabled} timeout={timeout_sec}s persistence={mode:?}"
            );
            Ok((val, text))
        }
        DeviceCommands::SetAutoSleep { state, persistence } => {
            let mode = persistence.resolve(SwitchFeature::AutoSleep)?;
            let res = dev
                .set_auto_sleep_with_persistence(state.as_bool(), mode)
                .await?;
            let text = format!(
                "已设置动态自动休眠：{} persistence={mode:?}（帧 {}）",
                res.snapshot.sleep.auto_sleep_enabled, res.transport_frame_hex
            );
            let val = serde_json::to_value(res)
                .map_err(|err| CliError::internal_error(err.to_string()))?;
            Ok((val, text))
        }
        DeviceCommands::Led {
            mode,
            custom_rgb,
            brightness,
            rgb,
            persistence,
        } => handle_led_command(dev, *mode, *custom_rgb, *brightness, rgb, *persistence).await,
        DeviceCommands::BootConfig {
            default_input,
            prompt_tone_muted,
            persistence,
        } => {
            handle_boot_config_command(dev, *default_input, *prompt_tone_muted, *persistence).await
        }
        _ => Err(CliError::internal_error("未预期的系统配置设备命令路由")),
    }
}

async fn handle_bt_and_power_commands(
    dev: &mut dyn DeviceBackend,
    action: &DeviceCommands,
) -> Result<(Value, String), CliError> {
    match action {
        DeviceCommands::Ldac { state } => {
            let val = dev.set_ldac(state.as_bool()).await?;
            let text = format!("已设置 Sony LDAC：{}", state.as_bool());
            Ok((val, text))
        }
        DeviceCommands::BtGameMode { state, persistence } => {
            let mode = persistence.resolve(SwitchFeature::BtGameMode)?;
            let val = dev
                .set_bt_game_mode_with_persistence(state.as_bool(), mode)
                .await?;
            let text = format!(
                "已设置蓝牙低延迟游戏模式：{} persistence={mode:?}",
                state.as_bool()
            );
            Ok((val, text))
        }
        DeviceCommands::BtPair => {
            let val = dev.bt_enter_pairing().await?;
            Ok((val, "已触发蓝牙进入配对模式".to_owned()))
        }
        DeviceCommands::BtClearPdl => {
            let val = dev.bt_clear_pdl().await?;
            Ok((val, "已清除蓝牙配对表 PDL（不关机）".to_owned()))
        }
        DeviceCommands::MultipointLabs {
            state,
            acknowledge_labs_risk,
            keep_ldac,
            persistence,
        } => {
            let mode = persistence.resolve(SwitchFeature::MultipointLabs)?;
            let val = dev
                .set_multipoint_labs_with_persistence(
                    state.as_bool(),
                    *acknowledge_labs_risk,
                    !keep_ldac,
                    mode,
                )
                .await?;
            let text = format!(
                "已设置蓝牙一拖二 Labs：{}（keep_ldac={keep_ldac} persistence={mode:?}）",
                state.as_bool()
            );
            Ok((val, text))
        }
        DeviceCommands::PowerOff => {
            let val = dev.power_off().await?;
            Ok((val, "已发送立即关机指令".to_owned()))
        }
        DeviceCommands::ClearBtPair {
            confirm_clear_and_power_off,
        } => {
            let confirm = ClearBtPairConfirmation::from_bool(*confirm_clear_and_power_off);
            let val = dev.clear_bt_pair_and_power_off(confirm).await?;
            Ok((val, "已执行清空蓝牙配对表并关机（HID 0x05）".to_owned()))
        }
        _ => Err(CliError::internal_error("未预期的蓝牙或电源设备命令路由")),
    }
}

async fn handle_led_command(
    dev: &mut dyn DeviceBackend,
    led_mode_arg: Option<LedModeArg>,
    custom_rgb: Option<bool>,
    brightness: u8,
    rgb: &str,
    persistence: PersistenceFlags,
) -> Result<(Value, String), CliError> {
    let persist_mode = persistence.resolve(SwitchFeature::LedConfig)?;
    let [r, g, b] = parse_rgb(rgb)?;
    let led_mode = match (led_mode_arg, custom_rgb) {
        (Some(arg), _) => arg.to_led_mode(),
        (None, Some(true)) => LedMode::CustomRgb,
        (None, Some(false) | None) => LedMode::Stock,
    };
    let cfg = LedConfig::from_mode(led_mode, brightness, [r, g, b], persist_mode.as_bool());
    let val = dev.set_led_config(cfg).await?;
    let text = format!(
        "已设置 LED：mode={led_mode:?} brightness={brightness} rgb=({r},{g},{b}) persistence={persist_mode:?}"
    );
    Ok((val, text))
}

async fn handle_boot_config_command(
    dev: &mut dyn DeviceBackend,
    default_input: Option<DefaultInputArg>,
    prompt_tone_muted: Option<bool>,
    persistence: PersistenceFlags,
) -> Result<(Value, String), CliError> {
    let mode = persistence.resolve(SwitchFeature::BootConfig)?;
    let mut flags_mask = 0_u8;
    let mut flags_val = 0_u8;
    let mut boot_source = None;
    if let Some(src_arg) = default_input {
        flags_mask |= V2_FLAG_BOOT_SOURCE_OVERRIDE;
        if let Some(src) = src_arg.to_source() {
            flags_val |= V2_FLAG_BOOT_SOURCE_OVERRIDE;
            boot_source = Some(src);
        }
    }
    // 当未指定 --default-input（flags_mask 不含 V2_FLAG_BOOT_SOURCE_OVERRIDE）且仅改提示音时，
    // 禁止通过 best-effort snapshot() 读取开机源（BLE F31 op 0x08 瞬时超时会产出 None 并误写 0xFF）；
    // 交由后端 set_boot_config_with_persistence 执行 Fail-Closed 强制 read_boot_config() 保留原值。
    if let Some(muted) = prompt_tone_muted {
        flags_mask |= V2_FLAG_PROMPT_TONE_MUTED;
        if muted {
            flags_val |= V2_FLAG_PROMPT_TONE_MUTED;
        }
    }
    if flags_mask == 0 {
        return Err(CliError::invalid_args(
            "至少需要指定 --default-input 或 --prompt-tone-muted 之一",
            None,
        ));
    }
    let cfg = dev
        .set_boot_config_with_persistence(boot_source, flags_mask, flags_val, mode)
        .await?;
    let text = format!(
        "已更新开机配置：boot_default_source={:?} prompt_tone_muted={} flags=0x{:02X} persistence={mode:?}",
        cfg.boot_default_source, cfg.prompt_tone_muted, cfg.v2_flags
    );
    let val = serde_json::to_value(cfg).map_err(|err| CliError::internal_error(err.to_string()))?;
    Ok((val, text))
}
