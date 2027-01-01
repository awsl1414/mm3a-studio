//! 全 5 端（桌面 + Android + iOS）官方固件自动下载、SHA-256 门禁校验、本地缓存与合成服务。
//!
//! 所有磁盘 I/O 与 `mm3a-fot` 容器校验/补丁合成均卸载至 `tokio::task::spawn_blocking`，
//! 且绝不持有任何 `MutexGuard` 跨越 `.await` 或阻塞 I/O。

use std::fs;
use std::path::{Path, PathBuf};

use mm3a_community::{OtaReleaseEntry, select_mm3a_official_release};
use mm3a_fot::{
    apply_patch_bundle, builtin_patch_bundle, detect_fot_profile_from_bytes, inspect_fot,
};
use semver::Version;
use serde_json::json;

use crate::bridge::{extract_file_name, map_detected_fot_profile, write_bytes_atomically};
use crate::dto::{OtaTargetProfile, PatchFotInspectDto};
use crate::dto_official_firmware::{
    OfficialFirmwareCacheStatusDto, PrepareOfficialFirmwareRequest, PreparedOfficialFirmwareDto,
};
use crate::error::CommandError;
use crate::snapshot::StudioState;

pub(crate) const BASELINE_OFFICIAL_VERSION: &str = "1.2.5";

/// 最近一次探测官方 OTA 目录的内存摘要（仅在短锁内读写，绝不跨 await）。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct OfficialProbeSummary {
    pub(crate) latest_official_version: Option<String>,
    pub(crate) latest_official_desc: Option<String>,
    pub(crate) has_newer_official_version: bool,
}

/// 将官方固件版本号字符串（支持 `v1.2.5`、`1.2.5`、`1.3`）安全解析为 `semver::Version`。
pub(crate) fn parse_firmware_version(raw: &str) -> Option<Version> {
    let cleaned = raw.trim().trim_start_matches(['v', 'V']);
    if cleaned.is_empty() {
        return None;
    }
    if let Ok(ver) = Version::parse(cleaned) {
        return Some(ver);
    }
    let parts: Vec<&str> = cleaned.split('.').collect();
    if parts.len() == 2
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return Version::parse(&format!("{}.{}.0", parts[0], parts[1])).ok();
    }
    None
}

/// 判断候选固件版本是否严格高于基线版本（无法解析时保守返回 `false`）。
pub(crate) fn is_semver_greater(candidate: &str, baseline: &str) -> bool {
    match (
        parse_firmware_version(candidate),
        parse_firmware_version(baseline),
    ) {
        (Some(c), Some(b)) => c > b,
        _ => false,
    }
}

fn sanitize_version_for_filename(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        .collect();
    if cleaned.is_empty() {
        BASELINE_OFFICIAL_VERSION.to_owned()
    } else {
        cleaned
    }
}

fn official_dir(firmware_root: &Path) -> PathBuf {
    firmware_root.join("official")
}

fn imported_dir(firmware_root: &Path) -> PathBuf {
    firmware_root.join("imported")
}

fn patched_dir(firmware_root: &Path) -> PathBuf {
    firmware_root.join("patched")
}

fn sanitize_imported_display_name(raw: &str, sha256: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    let cleaned: String = base
        .chars()
        .filter(|ch| !ch.is_control() && !matches!(ch, '/' | '\\'))
        .collect();
    if cleaned.is_empty() {
        format!("{sha256}.fot")
    } else {
        cleaned
    }
}

/// 校验本地导入的 `.fot` 原始字节（E-10 + 857,088 B + 魔数 + ROM ID + 全量 CRC-16），
/// 通过后原子落盘至 `firmware_dir/imported/<sha256>.fot` 并返回包含真实沙盒绝对路径的校验 DTO。
pub(crate) fn import_fot_bytes_sync(
    firmware_root: &Path,
    file_name: &str,
    bytes: &[u8],
) -> Result<PatchFotInspectDto, CommandError> {
    const MAX_IMPORT_BYTES: usize = 8 * 1024 * 1024;
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(CommandError::fot_validation_failed(
            "导入的固件文件过大，已拒绝写入本地沙盒",
            Some(json!({
                "reason": "invalid_size",
                "actualBytes": bytes.len(),
                "expectedBytes": mm3a_fot::FOT_SIZE,
            })),
        ));
    }
    let info = inspect_fot(bytes)?;
    if !info.integrity_ok {
        return Err(CommandError::fot_validation_failed(
            "导入的固件完整性校验未通过，已拒绝保存",
            Some(json!({ "reason": "crc_mismatch" })),
        ));
    }
    let (raw_profile, xres_silent_pack) = detect_fot_profile_from_bytes(bytes)?;
    let dest_path = imported_dir(firmware_root).join(format!("{}.fot", info.fot_sha256));
    write_bytes_atomically(&dest_path, bytes)?;
    Ok(PatchFotInspectDto {
        file_name: sanitize_imported_display_name(file_name, &info.fot_sha256),
        path: dest_path.display().to_string(),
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

fn official_baseline_path(firmware_root: &Path) -> PathBuf {
    official_dir(firmware_root).join(format!("MM3A-{BASELINE_OFFICIAL_VERSION}.fot"))
}

fn pick_latest_official_release(entries: &[OtaReleaseEntry]) -> Option<&OtaReleaseEntry> {
    entries
        .iter()
        .filter(|entry| entry.is_mm3a_release() && entry.status != Some(0))
        .filter_map(|entry| parse_firmware_version(&entry.version).map(|ver| (ver, entry)))
        .max_by(|(va, ea), (vb, eb)| {
            va.cmp(vb)
                .then_with(|| (ea.status == Some(1)).cmp(&(eb.status == Some(1))))
        })
        .map(|(_, entry)| entry)
}

fn build_probe_summary(
    entries: &[OtaReleaseEntry],
) -> (Option<OtaReleaseEntry>, OfficialProbeSummary) {
    let Some(latest) = pick_latest_official_release(entries) else {
        return (None, OfficialProbeSummary::default());
    };
    let latest_version = latest.version.trim().to_owned();
    let latest_desc = {
        let trimmed = latest.desc.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    };
    let has_newer = is_semver_greater(&latest_version, BASELINE_OFFICIAL_VERSION);
    let summary = OfficialProbeSummary {
        latest_official_version: Some(latest_version),
        latest_official_desc: latest_desc,
        has_newer_official_version: has_newer,
    };
    (Some(latest.clone()), summary)
}

fn verify_cached_baseline_sync(path: &Path) -> Option<(Vec<u8>, u64, String)> {
    let bytes = fs::read(path).ok()?;
    let info = inspect_fot(&bytes).ok()?;
    if !info.integrity_ok
        || info.known_official_version.as_deref() != Some(BASELINE_OFFICIAL_VERSION)
    {
        return None;
    }
    let size_bytes = u64::try_from(info.size_bytes).ok()?;
    Some((bytes, size_bytes, info.fot_sha256))
}

fn to_inspect_dto(path: &Path, bytes: &[u8]) -> Result<PatchFotInspectDto, CommandError> {
    let info = inspect_fot(bytes)?;
    let (raw_profile, xres_silent_pack) = detect_fot_profile_from_bytes(bytes)?;
    let path_str = path.display().to_string();
    Ok(PatchFotInspectDto {
        file_name: extract_file_name(&path_str),
        path: path_str,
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

fn persist_verified_download_sync(
    firmware_root: &Path,
    target_version: &str,
    bytes: Vec<u8>,
    require_known_125_sha: bool,
) -> Result<(PathBuf, Vec<u8>), CommandError> {
    let info = inspect_fot(&bytes)?;
    if !info.integrity_ok {
        return Err(CommandError::fot_validation_failed(
            "官方固件完整性校验未通过，已停止保存",
            Some(json!({ "reason": "crc_mismatch" })),
        ));
    }
    if require_known_125_sha
        && info.known_official_version.as_deref() != Some(BASELINE_OFFICIAL_VERSION)
    {
        return Err(CommandError::fot_validation_failed(
            "官方 1.2.5 基线校验不匹配，为保护音箱安全已暂停自动生成，请检查应用更新或导入本地 1.2.5 固件",
            Some(json!({
                "reason": "baseline_version_mismatch",
                "expectedVersion": BASELINE_OFFICIAL_VERSION,
                "detectedVersion": info.known_official_version,
                "actualSha256": info.fot_sha256,
            })),
        ));
    }
    let safe_ver = sanitize_version_for_filename(target_version);
    let dest_path = official_dir(firmware_root).join(format!("MM3A-{safe_ver}.fot"));
    write_bytes_atomically(&dest_path, &bytes)?;
    Ok((dest_path, bytes))
}

fn synthesize_target_sync(
    firmware_root: &Path,
    baseline_path: &Path,
    baseline_bytes: &[u8],
    target_profile: OtaTargetProfile,
    xres_silent_pack: bool,
) -> Result<PatchFotInspectDto, CommandError> {
    if target_profile == OtaTargetProfile::Stock125 {
        return to_inspect_dto(baseline_path, baseline_bytes);
    }
    let bundle = builtin_patch_bundle(target_profile.as_str(), xres_silent_pack)?;
    let artifact = apply_patch_bundle(baseline_bytes, &bundle)?;
    let suffix = if artifact.xres_silent_pack_applied {
        "-silent"
    } else {
        ""
    };
    let file_name = format!(
        "MM3A-{BASELINE_OFFICIAL_VERSION}-{}{suffix}.fot",
        target_profile.as_str()
    );
    let out_path = patched_dir(firmware_root).join(&file_name);
    write_bytes_atomically(&out_path, &artifact.fot_bytes)?;
    let persisted = fs::read(&out_path).map_err(|err| {
        CommandError::internal(format!(
            "回读已合成固件 `{}` 失败：{err}",
            out_path.display()
        ))
    })?;
    to_inspect_dto(&out_path, &persisted)
}

impl StudioState {
    fn read_official_probe_cache(&self) -> OfficialProbeSummary {
        self.official_probe_cache
            .lock()
            .map_or_else(|_| OfficialProbeSummary::default(), |g| g.clone())
    }

    fn write_official_probe_cache(&self, summary: OfficialProbeSummary) {
        if let Ok(mut guard) = self.official_probe_cache.lock() {
            *guard = summary;
        }
    }

    /// 异步检查本地官方 `1.2.5` 基线固件缓存状态及最近一次线上版本探测结果。
    pub async fn get_official_firmware_cache_status(
        &self,
    ) -> Result<OfficialFirmwareCacheStatusDto, CommandError> {
        let probe = self.read_official_probe_cache();
        let baseline_path = official_baseline_path(&self.firmware_dir);
        let baseline_path_for_task = baseline_path.clone();

        let cached = tokio::task::spawn_blocking(move || {
            verify_cached_baseline_sync(&baseline_path_for_task)
                .map(|(_, size_bytes, sha256)| (size_bytes, sha256))
        })
        .await
        .map_err(|err| CommandError::internal(format!("异步检查官方固件缓存状态异常：{err}")))?;

        Ok(match cached {
            Some((size_bytes, sha256)) => OfficialFirmwareCacheStatusDto {
                has_cached_baseline: true,
                baseline_version: BASELINE_OFFICIAL_VERSION.to_owned(),
                cached_baseline_path: Some(baseline_path.display().to_string()),
                cached_baseline_size_bytes: Some(size_bytes),
                cached_baseline_sha256: Some(sha256),
                latest_official_version: probe.latest_official_version,
                latest_official_desc: probe.latest_official_desc,
                has_newer_official_version: probe.has_newer_official_version,
            },
            None => OfficialFirmwareCacheStatusDto {
                has_cached_baseline: false,
                baseline_version: BASELINE_OFFICIAL_VERSION.to_owned(),
                cached_baseline_path: None,
                cached_baseline_size_bytes: None,
                cached_baseline_sha256: None,
                latest_official_version: probe.latest_official_version,
                latest_official_desc: probe.latest_official_desc,
                has_newer_official_version: probe.has_newer_official_version,
            },
        })
    }

    /// 一键自动获取官方固件（优先复验命中本地缓存）、严格校验容器与 SHA-256 并按需在本机合成目标固件。
    pub async fn prepare_official_firmware(
        &self,
        req: PrepareOfficialFirmwareRequest,
    ) -> Result<PreparedOfficialFirmwareDto, CommandError> {
        // 单飞串行互斥：覆盖缓存复验、下载、原子落盘与补丁合成，杜绝多窗/并发写盘竞态。
        let _prepare_guard = self.firmware_prepare_lock.lock().await;
        self.reset_terminal_ota_status_if_idle();
        let firmware_root = self.firmware_dir.clone();
        let want_latest_stock =
            req.target_profile == OtaTargetProfile::Stock125 && req.prefer_latest_stock;
        let baseline_path = official_baseline_path(&firmware_root);

        let cached_hit = if !req.force_redownload && !want_latest_stock {
            let path_for_read = baseline_path.clone();
            tokio::task::spawn_blocking(move || verify_cached_baseline_sync(&path_for_read))
                .await
                .map_err(|err| CommandError::internal(format!("异步读取官方基线缓存异常：{err}")))?
        } else {
            None
        };

        let (baseline_bytes, resolved_baseline_path, resolved_version, from_cache, probe) =
            if let Some((bytes, _, _)) = cached_hit {
                (
                    bytes,
                    baseline_path,
                    BASELINE_OFFICIAL_VERSION.to_owned(),
                    true,
                    self.read_official_probe_cache(),
                )
            } else {
                let client = self.community.build_anonymous_client()?;
                let report = client.fetch_mm3a_ota_releases().await?;
                let (latest_entry_opt, summary) = build_probe_summary(&report.accepted);
                self.write_official_probe_cache(summary.clone());

                let (entry, target_version, require_known_125_sha) = if want_latest_stock
                    && summary.has_newer_official_version
                    && let Some(latest_entry) = latest_entry_opt
                {
                    let ver = latest_entry.version.trim().to_owned();
                    (latest_entry, ver, false)
                } else {
                    let baseline_entry = select_mm3a_official_release(&report, BASELINE_OFFICIAL_VERSION)
                        .cloned()
                        .ok_or_else(|| {
                            CommandError::fot_validation_failed(
                                "官方固件目录中未找到合法的 MM3A 1.2.5 基线固件，请稍后重试或导入本地 1.2.5 固件",
                                Some(json!({
                                    "reason": "official_release_not_found",
                                    "expectedVersion": BASELINE_OFFICIAL_VERSION,
                                })),
                            )
                        })?;
                    (baseline_entry, BASELINE_OFFICIAL_VERSION.to_owned(), true)
                };

                let downloaded = client.download_official_ota_fot(&entry).await?;
                let root_for_save = firmware_root.clone();
                let ver_for_save = target_version.clone();
                let (saved_path, verified_bytes) = tokio::task::spawn_blocking(move || {
                    persist_verified_download_sync(
                        &root_for_save,
                        &ver_for_save,
                        downloaded,
                        require_known_125_sha,
                    )
                })
                .await
                .map_err(|err| {
                    CommandError::internal(format!("异步校验与缓存官方固件异常：{err}"))
                })??;

                (verified_bytes, saved_path, target_version, false, summary)
            };

        let root_for_build = firmware_root;
        let baseline_path_for_build = resolved_baseline_path.clone();
        let target_profile = req.target_profile;
        let xres_silent_pack = req.xres_silent_pack;
        let inspect = tokio::task::spawn_blocking(move || {
            synthesize_target_sync(
                &root_for_build,
                &baseline_path_for_build,
                &baseline_bytes,
                target_profile,
                xres_silent_pack,
            )
        })
        .await
        .map_err(|err| CommandError::internal(format!("异步合成目标固件任务异常：{err}")))??;

        Ok(PreparedOfficialFirmwareDto {
            inspect,
            from_cache,
            baseline_path: resolved_baseline_path.display().to_string(),
            baseline_version: resolved_version,
            latest_official_version: probe.latest_official_version,
            latest_official_desc: probe.latest_official_desc,
            has_newer_official_version: probe.has_newer_official_version,
        })
    }

    /// 全平台异步导入本地 `.fot` 原始字节，校验通过后原子落盘至沙盒 `firmware_dir/imported/`。
    pub async fn import_fot_bytes_async(
        &self,
        file_name: String,
        bytes: Vec<u8>,
    ) -> Result<PatchFotInspectDto, CommandError> {
        self.reset_terminal_ota_status_if_idle();
        let firmware_root = self.firmware_dir.clone();
        tokio::task::spawn_blocking(move || {
            import_fot_bytes_sync(&firmware_root, &file_name, &bytes)
        })
        .await
        .map_err(|err| CommandError::internal(format!("异步导入本地固件任务异常：{err}")))?
    }
}
