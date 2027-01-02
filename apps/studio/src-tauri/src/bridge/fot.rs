//! 离线 `.fot` 全量 E-10 门禁校验、原子落盘与补丁构建（委托 `mm3a-fot`）。

use std::fs::{self, File};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use mm3a_fot::{FOT_SIZE, detect_fot_profile_from_bytes, inspect_fot};
#[cfg(any(desktop, test))]
use mm3a_fot::{apply_patch_bundle, builtin_patch_bundle};
use serde_json::json;

#[cfg(any(desktop, test))]
use crate::dto::BuildPatchFotRequest;
use crate::dto::{DetectedFotProfile, PatchFotInspectDto};
use crate::error::CommandError;

#[cfg(any(desktop, test))]
const FORBIDDEN_WIRED_OTA_TOKENS: [&str; 7] = [
    "usb_hid_ota",
    "usb_msc_scsi_ota",
    "msc_0xf0",
    "hid_0x3a",
    "wired_ota",
    "0x3a",
    "0xf0",
];

pub(crate) fn map_detected_fot_profile(profile: Option<&str>) -> DetectedFotProfile {
    match profile {
        Some("stock-1.2.5") => DetectedFotProfile::Stock125,
        Some("v2-lite") => DetectedFotProfile::V2Lite,
        Some("v2-full") => DetectedFotProfile::V2Full,
        Some("v2-debug") => DetectedFotProfile::V2Debug,
        _ => DetectedFotProfile::Unknown,
    }
}

pub(crate) fn extract_file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map_or_else(|| path.to_owned(), str::to_owned)
}

static ATOMIC_WRITE_SEQ: AtomicU64 = AtomicU64::new(0);

/// 生成进程内单调递增的唯一临时落盘路径（`.tmp.<pid>.<seq>`），防止并发原子写碰撞。
pub(crate) fn next_atomic_temp_path(path: &Path) -> PathBuf {
    let seq = ATOMIC_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut tmp_name = path
        .file_name()
        .map_or_else(|| "patched.fot".into(), ToOwned::to_owned);
    tmp_name.push(format!(".tmp.{}.{seq}", std::process::id()));
    path.with_file_name(tmp_name)
}

pub(crate) fn write_bytes_atomically(path: &Path, data: &[u8]) -> Result<(), CommandError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            CommandError::internal(format!(
                "创建离线固件输出目录 `{}` 失败：{err}",
                parent.display()
            ))
        })?;
    }
    let tmp_path = next_atomic_temp_path(path);
    let write_res = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(data)?;
        file.sync_all()
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(CommandError::internal(format!(
            "写入离线固件临时文件 `{}` 失败：{err}",
            tmp_path.display()
        )));
    }
    if let Err(first_err) = fs::rename(&tmp_path, path) {
        let mut last_err = first_err;
        let mut replaced = false;
        // Windows 下目标已存在或被瞬时句柄占用时短重试原子替换，绝不退回 File::create 原地截断写。
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(15));
            match fs::rename(&tmp_path, path) {
                Ok(()) => {
                    replaced = true;
                    break;
                }
                Err(err) => last_err = err,
            }
        }
        if !replaced && path.exists() {
            let backup_path = next_atomic_temp_path(path);
            if fs::rename(path, &backup_path).is_ok() {
                match fs::rename(&tmp_path, path) {
                    Ok(()) => {
                        let _ = fs::remove_file(&backup_path);
                        replaced = true;
                    }
                    Err(err) => {
                        last_err = err;
                        let _ = fs::rename(&backup_path, path);
                    }
                }
            }
        }
        if !replaced {
            let _ = fs::remove_file(&tmp_path);
            return Err(CommandError::internal(format!(
                "原子替换离线固件 `{}` 失败：{last_err}",
                path.display()
            )));
        }
    }
    Ok(())
}

/// 有界 `.fot` 文件读取上限（2 MiB：覆盖合法 857 KB 镜像与 1.7 MB E-10 高通误标镜像，阻断超大文件 OOM 或设备节点挂死）。
pub(crate) const MAX_FOT_READ_BYTES: u64 = 2 * 1024 * 1024;

/// 安全读取磁盘 `.fot` 字节：先确认常规文件与大小上限，再通过 `Read::take` 防止读取期间文件膨胀。
pub(crate) fn read_bounded_fot_bytes(
    path: &Path,
    context_label: &str,
) -> Result<Vec<u8>, CommandError> {
    let file = File::open(path).map_err(|err| {
        CommandError::fot_validation_failed(
            format!("无法读取{context_label} `{}`：{err}", path.display()),
            Some(json!({ "reason": "fot_io_error" })),
        )
    })?;
    let meta = file.metadata().map_err(|err| {
        CommandError::fot_validation_failed(
            format!("无法获取{context_label}元数据 `{}`：{err}", path.display()),
            Some(json!({ "reason": "fot_io_error" })),
        )
    })?;
    if !meta.is_file() {
        return Err(CommandError::fot_validation_failed(
            format!(
                "{context_label}必须是普通文件，已拒绝非常规路径 `{}`",
                path.display()
            ),
            Some(json!({ "reason": "fot_io_error" })),
        ));
    }
    if meta.len() > MAX_FOT_READ_BYTES {
        return Err(CommandError::fot_validation_failed(
            format!(
                "{context_label}大小 {} 字节超出安全读取上限（最大 {} 字节，合法 .fot 为 {FOT_SIZE} 字节）",
                meta.len(),
                MAX_FOT_READ_BYTES
            ),
            Some(json!({
                "reason": "invalid_size",
                "actualBytes": meta.len(),
                "expectedBytes": FOT_SIZE,
            })),
        ));
    }
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(FOT_SIZE));
    file.take(MAX_FOT_READ_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|err| {
            CommandError::fot_validation_failed(
                format!("读取{context_label} `{}` 失败：{err}", path.display()),
                Some(json!({ "reason": "fot_io_error" })),
            )
        })?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_FOT_READ_BYTES {
        return Err(CommandError::fot_validation_failed(
            format!("{context_label}读取字节数超出安全上限，已中止以防内存耗尽"),
            Some(json!({
                "reason": "invalid_size",
                "actualBytes": bytes.len(),
                "expectedBytes": FOT_SIZE,
            })),
        ));
    }
    Ok(bytes)
}

/// 严格按 E-10 与全量 CRC-16/XRES 门禁校验磁盘 `.fot` 文件；任何失败均 Fail-Closed 拒绝。
pub fn inspect_fot_file_command(path: &str) -> Result<PatchFotInspectDto, CommandError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(CommandError::fot_validation_failed(
            "固件文件路径不能为空",
            Some(json!({ "reason": "invalid_size", "actualBytes": 0, "expectedBytes": FOT_SIZE })),
        ));
    }
    let bytes = read_bounded_fot_bytes(Path::new(trimmed), "固件文件")?;
    let info = inspect_fot(&bytes)?;
    let (raw_profile, xres_silent_pack) = detect_fot_profile_from_bytes(&bytes)?;
    Ok(PatchFotInspectDto {
        path: trimmed.to_owned(),
        file_name: extract_file_name(trimmed),
        size_bytes: info.size_bytes,
        magic_valid: true,
        boot_tag: info.boot_tag,
        rom_product_id: format!("0x{:08X}", info.rom_product_id),
        crc_valid: info.integrity_ok,
        sha256: info.fot_sha256,
        detected_profile: map_detected_fot_profile(raw_profile),
        xres_silent_pack,
        valid: info.integrity_ok,
        rejection_reason: None,
    })
}

/// 基于官方 `1.2.5` 基线 `.fot` 调用 `mm3a_fot::apply_patch_bundle` 执行 6 重静态安全门禁构建离线补丁固件。
#[cfg(any(desktop, test))]
pub fn build_offline_patch_fot_command(
    req: &BuildPatchFotRequest,
    output_dir: &Path,
) -> Result<PatchFotInspectDto, CommandError> {
    let baseline_path = req.baseline_fot_path.trim();
    if baseline_path.is_empty() {
        return Err(CommandError::fot_validation_failed(
            "请先提供官方基线 MM3A-1.2.5.fot 路径",
            Some(json!({ "reason": "invalid_size", "actualBytes": 0, "expectedBytes": FOT_SIZE })),
        ));
    }
    let lower_path = baseline_path.to_ascii_lowercase();
    if let Some(tok) = FORBIDDEN_WIRED_OTA_TOKENS
        .iter()
        .copied()
        .find(|tok| lower_path.contains(tok))
    {
        return Err(CommandError::fot_validation_failed(
            format!("安全阻断：拒绝包含永久禁用有线刷机标识 `{tok}` 的参数（勘误 E-15）"),
            Some(json!({ "reason": "forbidden_command", "cmd": tok })),
        ));
    }
    let baseline_bytes = read_bounded_fot_bytes(Path::new(baseline_path), "官方基线固件")?;

    let baseline_info = inspect_fot(&baseline_bytes)?;
    if baseline_info.known_official_version.as_deref() != Some("1.2.5") {
        return Err(CommandError::fot_validation_failed(
            "离线补丁构建仅接受官方 MM3A-1.2.5.fot 基线固件（已按 manifest.json SHA-256 强制锁定）",
            Some(json!({
                "reason": "baseline_version_mismatch",
                "expectedVersion": "1.2.5",
                "detectedVersion": baseline_info.known_official_version,
                "actualSha256": baseline_info.fot_sha256,
            })),
        ));
    }

    let bundle = builtin_patch_bundle(req.profile.as_str(), req.xres_silent_pack)?;
    let artifact = apply_patch_bundle(&baseline_bytes, &bundle)?;
    let suffix = if artifact.xres_silent_pack_applied {
        "-silent"
    } else {
        ""
    };
    let file_name = format!("MM3A-1.2.5-{}{suffix}.fot", req.profile.as_str());
    let out_path = output_dir.join(&file_name);
    write_bytes_atomically(&out_path, &artifact.fot_bytes)?;

    let persisted_bytes = fs::read(&out_path).map_err(|err| {
        CommandError::internal(format!(
            "回读刚生成的离线固件 `{}` 失败：{err}",
            out_path.display()
        ))
    })?;
    let verified = inspect_fot(&persisted_bytes)?;
    let (raw_profile, xres_silent_pack) = detect_fot_profile_from_bytes(&persisted_bytes)?;
    Ok(PatchFotInspectDto {
        path: out_path.display().to_string(),
        file_name,
        size_bytes: verified.size_bytes,
        magic_valid: true,
        boot_tag: verified.boot_tag,
        rom_product_id: format!("0x{:08X}", verified.rom_product_id),
        crc_valid: verified.integrity_ok,
        sha256: verified.fot_sha256,
        detected_profile: map_detected_fot_profile(raw_profile),
        xres_silent_pack,
        valid: verified.integrity_ok,
        rejection_reason: None,
    })
}
