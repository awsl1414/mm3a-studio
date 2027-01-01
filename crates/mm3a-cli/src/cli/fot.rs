//! `fot` 子命令实现：`.fot` 固件容器检查、离线补丁构建、台账校验与合成测试夹具生成。

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use mm3a_fot::layout::{CODE_SIZE, XRES_ENTRY_COUNT_OFFSET, XRES_MAGIC, XRES_SIZE};
use mm3a_fot::patcher::{PatchBundleSpec, apply_patch_bundle};
use mm3a_fot::{baseline_manifest, build_synthetic_fot, inspect_fot};
use serde_json::{Value, json};

use crate::error::CliError;

pub fn cmd_fot_inspect(path: &Path) -> Result<(Value, String), CliError> {
    let bytes = fs::read(path).map_err(|err| {
        CliError::fot_validation_failed(
            format!("读取 `{}` 失败：{err}", path.display()),
            Some(json!({ "path": path.display().to_string() })),
        )
    })?;
    let report = inspect_fot(&bytes)?;
    let ver = report
        .known_official_version
        .as_deref()
        .unwrap_or("自定义/未知版本");
    let mut text = String::new();
    let _ = writeln!(text, "文件:           {}", path.display());
    let _ = writeln!(
        text,
        "大小:           {} 字节 (0x{:x}, {} x 512B 块)",
        report.size_bytes, report.size_bytes, report.block_count
    );
    let _ = writeln!(text, "FOT SHA-256:    {}  ({ver})", report.fot_sha256);
    let _ = writeln!(text, "ROM Product ID: 0x{:08x}", report.rom_product_id);
    let _ = writeln!(text, "Boot Tag:       {}", report.boot_tag);
    text.push_str("完整性校验:     通过\n");
    if let Some(count) = report.xres_entry_count {
        let _ = writeln!(text, "XRES 条目数:    {count}");
    }
    text.push_str("\n分区信息:");
    for r in &report.regions {
        let _ = write!(
            text,
            "\n  [{}] {:<4}  flash=0x{:08x}  size={:>7} (0x{:05x})  agg_crc=0x{:04x}  sha256={}",
            r.index, r.name, r.flash_addr, r.size, r.size, r.agg_crc, r.sha256
        );
    }
    let val = serde_json::to_value(&report)
        .map_err(|err| CliError::internal_error(format!("JSON 序列化失败：{err}")))?;
    Ok((val, text))
}

pub fn cmd_fot_build(
    baseline_path: &Path,
    bundle_path: &Path,
    output_path: &Path,
    xres_silent_pack: bool,
) -> Result<(Value, String), CliError> {
    let baseline_bytes = fs::read(baseline_path).map_err(|err| {
        CliError::fot_validation_failed(
            format!("读取基线镜像 `{}` 失败：{err}", baseline_path.display()),
            Some(json!({ "baseline": baseline_path.display().to_string() })),
        )
    })?;
    let bundle_raw = fs::read_to_string(bundle_path).map_err(|err| {
        CliError::invalid_args(
            format!("读取补丁规格 `{}` 失败：{err}", bundle_path.display()),
            Some(json!({ "bundle": bundle_path.display().to_string() })),
        )
    })?;
    let mut spec: PatchBundleSpec = serde_json::from_str(&bundle_raw).map_err(|err| {
        CliError::invalid_args(
            format!("解析补丁规格 JSON `{}` 失败：{err}", bundle_path.display()),
            None,
        )
    })?;
    if xres_silent_pack {
        spec.enable_xres_silent_pack = true;
    }

    let artifact = apply_patch_bundle(&baseline_bytes, &spec)?;
    let inspected = inspect_fot(&artifact.fot_bytes)?;

    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| {
            CliError::internal_error(format!("创建输出目录 `{}` 失败：{err}", parent.display()))
        })?;
    }
    fs::write(output_path, &artifact.fot_bytes).map_err(|err| {
        CliError::internal_error(format!("写入 `{}` 失败：{err}", output_path.display()))
    })?;

    let data = json!({
        "outputPath": output_path.display().to_string(),
        "profileId": artifact.profile_id,
        "baselineSha256": artifact.baseline_sha256,
        "outputSha256": artifact.output_sha256,
        "sizeBytes": inspected.size_bytes,
        "romProductId": format!("0x{:08X}", inspected.rom_product_id),
        "modifiedXcodBytes": artifact.modified_xcod_bytes,
        "xresSilentPackApplied": artifact.xres_silent_pack_applied,
        "xresEntryCount": inspected.xres_entry_count,
        "integrityOk": inspected.integrity_ok,
    });
    let text = format!(
        "已构建并通过 6 重安全门禁：{}（profile={}，改动 XCOD {} B，静音包={}，sha256={}）\n提示：自定义 v2 为社区开源非官方固件，刷写存在断电/蓝牙中断/无法启动及影响保修风险，请保持稳定交流供电并拔除 USB-C 后自行评估操作（设备可开机且蓝牙可达时可刷回官方原厂 1.2.5）。",
        output_path.display(),
        artifact.profile_id,
        artifact.modified_xcod_bytes,
        artifact.xres_silent_pack_applied,
        artifact.output_sha256
    );
    Ok((data, text))
}

pub fn cmd_fot_verify_manifest() -> Result<(Value, String), CliError> {
    let manifest = baseline_manifest()?;
    let data = json!({
        "schemaVersion": manifest.schema_version,
        "currentPatchBaseline": manifest.current_patch_baseline,
        "expectedFotSizeBytes": manifest.product.expected_fot_size_bytes,
        "romProductId": manifest.product.rom_product_id,
        "codeCaveCount": manifest.code_caves.len(),
        "firmwareVersionCount": manifest.firmware_versions.len(),
        "rejectedEntryCount": manifest.rejected_firmware_entries.len(),
        "forbiddenCommandCount": manifest.forbidden_commands.len(),
    });
    let text = format!(
        "manifest.json 校验通过：基线 {}，{} 个代码洞，{} 个已收录版本，{} 个拒收黑名单条目，{} 条永久禁用指令",
        manifest.current_patch_baseline,
        manifest.code_caves.len(),
        manifest.firmware_versions.len(),
        manifest.rejected_firmware_entries.len(),
        manifest.forbidden_commands.len(),
    );
    Ok((data, text))
}

pub fn cmd_fot_build_synthetic_test(
    out_path: &Path,
    xcod_fill: u8,
) -> Result<(Value, String), CliError> {
    let xcod = vec![xcod_fill; CODE_SIZE];
    let mut xres = vec![0_u8; XRES_SIZE];
    xres[..XRES_MAGIC.len()].copy_from_slice(&XRES_MAGIC);
    xres[XRES_ENTRY_COUNT_OFFSET..XRES_ENTRY_COUNT_OFFSET + 4]
        .copy_from_slice(&0_u32.to_le_bytes());
    let bytes = build_synthetic_fot(&xcod, &xres);
    let report = inspect_fot(&bytes)?;
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| {
            CliError::internal_error(format!("创建输出目录 `{}` 失败：{err}", parent.display()))
        })?;
    }
    fs::write(out_path, &bytes).map_err(|err| {
        CliError::internal_error(format!("写入 `{}` 失败：{err}", out_path.display()))
    })?;
    let data = json!({
        "path": out_path.display().to_string(),
        "sizeBytes": report.size_bytes,
        "xcodFillHex": format!("0x{xcod_fill:02X}"),
        "fotSha256": report.fot_sha256,
        "romProductId": format!("0x{:08X}", report.rom_product_id),
        "integrityOk": report.integrity_ok,
    });
    let text = format!(
        "已生成合成测试 .fot：{}（{} B，sha256={}）",
        out_path.display(),
        report.size_bytes,
        report.fot_sha256
    );
    Ok((data, text))
}
