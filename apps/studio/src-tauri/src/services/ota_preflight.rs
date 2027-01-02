use std::path::Path;
#[cfg(not(desktop))]
use std::path::PathBuf;

use mm3a_fot::inspect_fot;
use mm3a_protocol::{FirmwareTrack, InputSource};
use serde_json::json;

use super::{detect_fot_profile_from_bytes, input_source_zh_label};
use crate::bridge::read_bounded_fot_bytes;
use crate::dto::OtaPreflightCheckItemDto;
#[cfg(desktop)]
use crate::dto::OtaPreflightDto;
use crate::error::CommandError;

pub(super) struct ValidatedOtaFot {
    pub(super) bytes: Vec<u8>,
    #[cfg(desktop)]
    pub(super) sha256: String,
    #[cfg(desktop)]
    pub(super) size_bytes: usize,
    #[cfg(desktop)]
    pub(super) detected_profile: Option<String>,
}

/// 移动端强制将 IPC 传入的 `.fot` 路径约束在应用专属 `firmware_dir` 沙箱目录内，防止越权读取外部路径。
#[cfg(not(desktop))]
pub(super) fn confine_mobile_fot_path(
    raw_path: &str,
    firmware_dir: &Path,
) -> Result<PathBuf, CommandError> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err(CommandError::fot_validation_failed(
            "固件文件路径不能为空",
            Some(json!({ "reason": "fot_io_error" })),
        ));
    }
    let canon_dir = firmware_dir.canonicalize().map_err(|err| {
        CommandError::fot_validation_failed(
            format!(
                "无法解析移动端固件沙箱目录 `{}`：{err}",
                firmware_dir.display()
            ),
            Some(json!({ "reason": "fot_io_error" })),
        )
    })?;
    let canon_file = Path::new(trimmed).canonicalize().map_err(|err| {
        CommandError::fot_validation_failed(
            format!("无法解析待校验固件路径 `{trimmed}`：{err}"),
            Some(json!({ "reason": "fot_io_error" })),
        )
    })?;
    if !canon_file.starts_with(&canon_dir) {
        return Err(CommandError::fot_validation_failed(
            "移动端固件路径超出应用专属沙箱目录，已安全拦截",
            Some(json!({ "reason": "fot_path_outside_sandbox" })),
        ));
    }
    Ok(canon_file)
}

pub(super) fn build_ota_preflight_warnings(
    current_track: Option<FirmwareTrack>,
    detected_profile: Option<&str>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    if current_track == Some(FirmwareTrack::Stock125) && detected_profile == Some("stock-1.2.5") {
        warnings.push(
            "当前音箱已是官方原厂 1.2.5，重复刷写同版本原厂固件通常无必要，且原厂固件刷完偶发蓝灯需拔电源线冷启（E-17）"
                .to_owned(),
        );
    }
    warnings
}

#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
pub(super) fn build_ota_preflight_checks(
    daemon_unreachable: bool,
    ble_connected: bool,
    usb_disconnected: bool,
    gaia_core_verified: bool,
    battery_or_ac_stable: bool,
    fot_verified: bool,
    fot_detail: &str,
    current_source: Option<InputSource>,
) -> Vec<OtaPreflightCheckItemDto> {
    let ble_link_ready = ble_connected && current_source == Some(InputSource::Bluetooth);
    let item = |id: &str, passed: bool, detail: &str| OtaPreflightCheckItemDto {
        id: id.to_owned(),
        passed,
        detail: detail.to_owned(),
    };
    let ble_detail = if daemon_unreachable {
        "Local device service is unreachable; cannot verify Bluetooth upgrade link".to_owned()
    } else if ble_link_ready {
        "Wireless Bluetooth upgrade link ready".to_owned()
    } else if let Some(src) = current_source.filter(|_| ble_connected) {
        format!(
            "当前音箱处于{}输入源，无线固件升级仅支持蓝牙模式，请先切回蓝牙模式后再试",
            input_source_zh_label(src)
        )
    } else {
        "Bluetooth upgrade link not connected".to_owned()
    };
    let usb_detail = match (daemon_unreachable, usb_disconnected) {
        (true, _) => "Local device service is unreachable; cannot verify USB-C cable status",
        (false, true) => "USB-C data cable physically disconnected",
        (false, false) => "USB-C cable still connected; unplug USB-C before wireless upgrade",
    };
    let gaia_detail = match (daemon_unreachable, gaia_core_verified) {
        (true, _) => "Local device service is unreachable; cannot verify speaker identity",
        (false, true) => "Speaker identity verified over Bluetooth (MOONDROP MM3A)",
        (false, false) => "Speaker identity not yet verified over Bluetooth",
    };
    let ac_detail = if battery_or_ac_stable {
        "AC mains supply ready (manual confirmation still required in checklist)"
    } else {
        "Connect MM3A over Bluetooth and confirm stable AC mains supply"
    };
    vec![
        item("ble_link", ble_link_ready, &ble_detail),
        item("usb_unplugged", usb_disconnected, usb_detail),
        item("gaia_core", gaia_core_verified, gaia_detail),
        item("ac_power", battery_or_ac_stable, ac_detail),
        item("fot_gate", fot_verified, fot_detail),
    ]
}

pub(super) async fn read_and_validate_ota_fot(
    path_for_read: String,
    expected_profile: String,
) -> Result<ValidatedOtaFot, CommandError> {
    tokio::task::spawn_blocking(move || -> Result<ValidatedOtaFot, CommandError> {
        let bytes = read_bounded_fot_bytes(Path::new(&path_for_read), "待刷写固件")?;
        let info = inspect_fot(&bytes)?;
        let (detected_profile, _) = detect_fot_profile_from_bytes(&bytes)?;
        if let Some(detected) = detected_profile
            && detected != expected_profile
        {
            return Err(CommandError::fot_validation_failed(
                format!(
                    "目标刷机档位（{expected_profile}）与实测 .fot 镜像档位（{detected}）冲突，已拦截以防误刷"
                ),
                Some(json!({
                    "reason": "ota_target_profile_mismatch",
                    "targetProfile": expected_profile,
                    "detectedProfile": detected,
                })),
            ));
        }
        #[cfg(not(desktop))]
        let _ = info;
        Ok(ValidatedOtaFot {
            bytes,
            #[cfg(desktop)]
            sha256: info.fot_sha256,
            #[cfg(desktop)]
            size_bytes: info.size_bytes,
            #[cfg(desktop)]
            detected_profile: detected_profile.map(str::to_owned),
        })
    })
    .await
    .map_err(|err| CommandError::internal(format!("异步读取与校验 OTA 固件任务异常：{err}")))?
}

pub(super) fn validate_ota_link_state(
    ble_connected: bool,
    usb_disconnected: bool,
    gaia_core_verified: bool,
    current_source: Option<InputSource>,
) -> Result<(), CommandError> {
    let (reason, msg) = if !ble_connected {
        (
            "ble_not_connected",
            "未建立 BLE 连接，无法启动 BLE FF15 OTA 刷机",
        )
    } else if !usb_disconnected {
        (
            "usb_still_connected",
            "检测到 USB-C HID 线缆仍处于连接状态，请先拔掉 USB-C 线缆后再进行 BLE FF15 OTA 刷机（ADR-005）",
        )
    } else if !gaia_core_verified || current_source.is_none() {
        (
            "gaia_core_unverified",
            "未能实时核验音箱蓝牙身份与输入源状态，已拦截无线固件升级",
        )
    } else if current_source != Some(InputSource::Bluetooth) {
        (
            "not_in_bluetooth_mode",
            "当前音箱未处于蓝牙模式，请先切回蓝牙模式后再启动无线固件升级",
        )
    } else {
        return Ok(());
    };
    Err(CommandError::ota_preflight_failed(
        msg,
        Some(json!({ "reason": reason })),
    ))
}

#[cfg(desktop)]
pub(super) fn validate_daemon_ota_preflight(
    preflight: &OtaPreflightDto,
) -> Result<(), CommandError> {
    if preflight.blocking_reason.as_deref() == Some("daemon_unavailable") {
        return Err(CommandError::daemon_unavailable(
            "本地 mm3a-daemon 守护进程不可达，无法启动 BLE FF15 OTA 刷机",
            Some(json!({ "reason": "daemon_unavailable" })),
        ));
    }
    let source = match preflight.blocking_reason.as_deref() {
        Some("not_in_bluetooth_mode") => Some(InputSource::Usb),
        Some("gaia_core_unverified") => None,
        _ => Some(InputSource::Bluetooth),
    };
    validate_ota_link_state(
        preflight.ble_connected,
        preflight.usb_disconnected,
        preflight.gaia_core_verified,
        source,
    )?;
    if !preflight.ready {
        return Err(CommandError::ota_preflight_failed(
            "BLE FF15 OTA 刷前安全预检未通过",
            Some(
                json!({ "reason": preflight.blocking_reason.as_deref().unwrap_or("ota_preflight_failed") }),
            ),
        ));
    }
    Ok(())
}
