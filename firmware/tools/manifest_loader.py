#!/usr/bin/env python3
"""MOONDROP MM3A 固件基线台账（firmware/baselines/manifest.json）统一加载与静态校验模块。

纯 Python 3 标准库实现，作为 firmware/tools/*.py 的唯一真相源（SSOT）入口。
"""
from __future__ import annotations

from dataclasses import dataclass
import json
from pathlib import Path
import re
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOLS_DIR.parent.parent
DEFAULT_MANIFEST_PATH = REPO_ROOT / "firmware" / "baselines" / "manifest.json"

# Bluetrum .fot 扇区/块粒度（字节）。
FOT_BLOCK_SIZE = 512
# Bluetrum BT8961B XCOD 运行时 XIP 基址（虚拟地址）。
XCOD_XIP_BASE_VA = 0x10000000
# Bluetrum BT8961B XCOD 净载荷长度（0x97E00 = 622,080 B）。
XCOD_PAYLOAD_SIZE = 0x97E00
# 统一固件 v2 NVRAM 记录（v2_cfg_t / v2_cfg_ext / v2_peq_ext_t）布局与校验常量。
V2_NVRAM_SIZE = 16
V2_NVRAM_MAGIC = 0x3256
V2_NVRAM_EXT_MAGIC = 0x4532
V2_NVRAM_CRC8_POLY = 0x07
V2_NVRAM_CRC_OFFSET = V2_NVRAM_SIZE - 1
V2_NVRAM_PEQ_EXT_PAGE = 8
V2_NVRAM_PEQ_EXT_START = 0x840
V2_NVRAM_PEQ_EXT_END = 0x88B
V2_NVRAM_PEQ_EXT_SIZE = 76
V2_NVRAM_PEQ_EXT_MAGIC = 0x4550
V2_NVRAM_PEQ_EXT_RAM_MIRROR = 0x00017FB4
V2_NVRAM_PEQ_EXT_CRC_OFFSET = V2_NVRAM_PEQ_EXT_SIZE - 1
# Page 8 经逆向确认的单页上限（0x800..0x83B 为原厂 8 段 PEQ，0x83C..0x8F9 空闲）。
NVRAM_PAGE8_FREE_START = 0x83C
NVRAM_PAGE8_FREE_END = 0x8F9
# NVRAM Page 0 经逆向确认的完全空闲区间（包含 v2_cfg_t 16 B 与 v2_cfg_ext 16 B）。
NVRAM_PAGE0_FREE_START = 0xB4
NVRAM_PAGE0_FREE_END = 0xE1
# 永久禁止的危险命令（E-15）。
REQUIRED_FORBIDDEN_COMMANDS: tuple[tuple[str, int], ...] = (
    ("usb_hid_0x4b", 0x3A),
    ("usb_msc_scsi", 0xF0),
)
EXPECTED_CAVE_COUNT = 32
EXPECTED_PROFILE_IDS: dict[int, str] = {
    1: "v2-lite",
    2: "v2-full",
    3: "v2-debug",
}

SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
HEX_RE = re.compile(r"^0x[0-9a-fA-F]+$")
HEX_BYTES_RE = re.compile(r"^(?:[0-9a-fA-F]{2})+$")


def parse_hex_int(value: str | int, field_name: str = "hex") -> int:
    if isinstance(value, bool):
        raise ValueError(f"{field_name} 不能为布尔值：{value!r}")
    if isinstance(value, int):
        return value
    if not isinstance(value, str) or not HEX_RE.match(value.strip()):
        raise ValueError(f"{field_name} 不是合法十六进制字符串：{value!r}")
    return int(value.strip(), 16)


def parse_hex_bytes(value: str, field_name: str = "hexBytes") -> bytes:
    if not isinstance(value, str):
        raise ValueError(f"{field_name} 必须是十六进制字符串：{value!r}")
    cleaned = value.strip()
    if cleaned.lower().startswith("0x"):
        cleaned = cleaned[2:]
    cleaned = cleaned.replace(" ", "")
    if not HEX_BYTES_RE.match(cleaned):
        raise ValueError(f"{field_name} 不是合法偶数位十六进制字节串：{value!r}")
    return bytes.fromhex(cleaned)


@dataclass(frozen=True)
class V2FirmwareRelease:
    build_revision: int
    release_tag: str
    released_at: str


@dataclass(frozen=True)
class FirmwareVersion:
    version: str
    catalog_name: str
    uuid: str
    remote_file: str
    local_file: str
    size_bytes: int
    sha256: str
    status: str
    release_notes: str
    analysis_report: str


@dataclass(frozen=True)
class RejectedFirmwareEntry:
    version: str
    catalog_name: str
    uuid: str
    remote_file: str
    size_bytes: int
    sha256: str
    reason: str


@dataclass(frozen=True)
class CodeCave:
    id: str
    label: str
    owner: str
    module: str
    xcod_start: int
    xcod_end: int
    runtime_va_start: int
    runtime_va_end: int
    size_bytes: int
    region: str
    purpose: str


@dataclass(frozen=True)
class NvramField:
    offset: int
    size_bytes: int
    field_type: str
    name: str
    default: Any


@dataclass(frozen=True)
class NvramLayout:
    struct_name: str
    nvram_page: int
    offset_start: int
    offset_end: int
    size_bytes: int
    ram_mirror_start: int
    ram_volatile_start: int
    magic: int
    magic_ascii: str
    schema_ver: int
    crc_algorithm: str
    crc_poly: int
    crc_init: int
    crc_stored_offset: int
    fields: tuple[NvramField, ...]
    flag_bits: dict[str, str]
    profile_ids: dict[int, str]


@dataclass(frozen=True)
class NvramExtLayout:
    struct_name: str
    nvram_page: int
    offset_start: int
    offset_end: int
    size_bytes: int
    magic: int
    magic_ascii: str
    schema_ver: int
    crc_algorithm: str
    crc_poly: int
    crc_init: int
    crc_stored_offset: int
    fields: tuple[NvramField, ...]
    flag_bits: dict[str, str]


@dataclass(frozen=True)
class NvramPeqExtLayout:
    struct_name: str
    nvram_page: int
    offset_start: int
    offset_end: int
    size_bytes: int
    ram_mirror_start: int
    magic: int
    magic_ascii: str
    schema_ver: int
    crc_algorithm: str
    crc_poly: int
    crc_init: int
    crc_stored_offset: int
    fields: tuple[NvramField, ...]


@dataclass(frozen=True)
class PatchAnchor:
    id: str
    module: str
    xcod_offset: int
    runtime_va: int
    length_bytes: int
    stock_bytes: bytes
    purpose: str


@dataclass(frozen=True)
class ForbiddenCommand:
    transport: str
    command_byte: int
    name: str
    errata_ref: str
    permanently_forbidden: bool
    reason: str


@dataclass(frozen=True)
class ReferenceAsset:
    id: str
    local_file: str
    remote_file: str | None
    sha256: str
    note: str


@dataclass(frozen=True)
class FirmwareManifest:
    raw: dict[str, Any]
    path: Path
    schema_version: int
    updated_at: str
    product_uuid: str
    product_name: str
    expected_fot_size_bytes: int
    rom_product_id: int
    fot_magic: bytes
    boot_tag: str
    catalog_api_base: str
    cdn_base: str
    endpoints: dict[str, str]
    current_patch_baseline: str
    v2_firmware_release: V2FirmwareRelease
    firmware_versions: tuple[FirmwareVersion, ...]
    rejected_entries: tuple[RejectedFirmwareEntry, ...]
    code_caves: tuple[CodeCave, ...]
    nvram_layout: NvramLayout
    nvram_layout_ext: NvramExtLayout
    nvram_layout_peq_ext: NvramPeqExtLayout
    patch_anchors: tuple[PatchAnchor, ...]
    forbidden_commands: tuple[ForbiddenCommand, ...]
    reference_assets: tuple[ReferenceAsset, ...]

    def known_hashes(self) -> dict[str, str]:
        return {item.sha256: item.version for item in self.firmware_versions}

    def version_by_id(self, version: str) -> FirmwareVersion | None:
        return next((v for v in self.firmware_versions if v.version == version), None)

    def baseline_version(self) -> FirmwareVersion:
        found = self.version_by_id(self.current_patch_baseline)
        if found is None:
            raise KeyError(f"manifest 中未找到当前基线版本：{self.current_patch_baseline}")
        return found

    def cave_by_id(self, cave_id: str) -> CodeCave | None:
        return next((c for c in self.code_caves if c.id == cave_id), None)

    def anchor_by_id(self, anchor_id: str) -> PatchAnchor | None:
        return next((a for a in self.patch_anchors if a.id == anchor_id), None)

    def forbidden_bytes(self) -> set[int]:
        return {f.command_byte for f in self.forbidden_commands}

    def forbidden_by_transport(self) -> dict[str, set[int]]:
        grouped: dict[str, set[int]] = {}
        for item in self.forbidden_commands:
            grouped.setdefault(item.transport, set()).add(item.command_byte)
        return grouped


def validate_manifest_dict(
    manifest: dict[str, Any],
    *,
    repo_root: Path | None = REPO_ROOT,
) -> list[str]:
    """静态校验 manifest.json 字典全部不变量，返回错误列表（为空表示通过）。"""
    errors: list[str] = []

    if manifest.get("schemaVersion") != 1:
        errors.append(f"不支持的 manifest schemaVersion：{manifest.get('schemaVersion')!r}")

    product = manifest.get("product")
    if not isinstance(product, dict):
        errors.append("缺少 product 对象")
        return errors

    expected_size = product.get("expectedFotSizeBytes")
    if (
        not isinstance(expected_size, int)
        or expected_size <= 0
        or expected_size % FOT_BLOCK_SIZE != 0
    ):
        errors.append(f"expectedFotSizeBytes 非法：{expected_size!r}")

    for field in ("romProductId", "fotMagicHex", "bootTag", "uuid"):
        if not product.get(field):
            errors.append(f"product.{field} 不能为空")

    if product.get("romProductId"):
        try:
            rom_id = parse_hex_int(product["romProductId"], "product.romProductId")
            if not (0 < rom_id <= 0xFFFFFFFF):
                errors.append(f"product.romProductId 超出 u32 范围：{rom_id:#x}")
        except ValueError as exc:
            errors.append(str(exc))

    if product.get("fotMagicHex"):
        try:
            magic = parse_hex_bytes(product["fotMagicHex"], "product.fotMagicHex")
            if len(magic) != 4:
                errors.append(f"product.fotMagicHex 必须为 4 字节，实际 {len(magic)} B")
        except ValueError as exc:
            errors.append(str(exc))

    # 上游端点检查
    upstream = manifest.get("upstream", {})
    endpoints = upstream.get("endpoints") if isinstance(upstream, dict) else None
    if not isinstance(endpoints, dict) or not endpoints:
        errors.append("upstream.endpoints 必须为非空对象")
    else:
        for req_ep in ("products", "otaConfigs"):
            if not endpoints.get(req_ep):
                errors.append(f"upstream.endpoints 缺少必需端点：{req_ep}")

    # 有效固件版本与黑名单检查
    versions = manifest.get("firmwareVersions", [])
    rejected = manifest.get("rejectedFirmwareEntries", [])
    if not isinstance(versions, list) or not versions:
        errors.append("firmwareVersions 不能为空")
        versions = []
    if not isinstance(rejected, list):
        errors.append("rejectedFirmwareEntries 必须为数组")
        rejected = []

    seen_versions: set[str] = set()
    seen_uuids: set[str] = set()
    rejected_versions = {item.get("version") for item in rejected if isinstance(item, dict)}

    for item in versions:
        if not isinstance(item, dict):
            errors.append("firmwareVersions 存在非对象元素")
            continue
        ver = item.get("version", "")
        uid = item.get("uuid", "")
        sha = item.get("sha256", "")
        report = item.get("analysisReport", "")

        if not ver or ver in seen_versions:
            errors.append(f"firmwareVersions 存在空版本或重复版本：{ver!r}")
        seen_versions.add(ver)

        if ver in rejected_versions:
            errors.append(f"版本 {ver} 同时出现在 firmwareVersions 与 rejectedFirmwareEntries")

        if not uid or uid in seen_uuids:
            errors.append(f"firmwareVersions 存在空 UUID 或重复 UUID：{uid!r}")
        seen_uuids.add(uid)

        if isinstance(expected_size, int) and item.get("sizeBytes") != expected_size:
            errors.append(f"版本 {ver} sizeBytes 必须为 {expected_size}，实际为 {item.get('sizeBytes')!r}")

        if not isinstance(sha, str) or not SHA256_RE.match(sha):
            errors.append(f"版本 {ver} sha256 格式非法：{sha!r}")

        if report and repo_root is not None:
            if not (repo_root / report).is_file():
                errors.append(f"版本 {ver} 指向的分析报告不存在：{report}")

    baseline = manifest.get("currentPatchBaseline")
    if baseline not in seen_versions:
        errors.append(f"currentPatchBaseline={baseline!r} 未出现在 firmwareVersions 中")

    v2_rel = manifest.get("v2FirmwareRelease")
    if not isinstance(v2_rel, dict):
        errors.append("缺少 v2FirmwareRelease 对象")
    else:
        build_rev = v2_rel.get("buildRevision")
        if (
            isinstance(build_rev, bool)
            or not isinstance(build_rev, int)
            or not (1 <= build_rev <= 0xFFFF)
        ):
            errors.append(
                f"v2FirmwareRelease.buildRevision 必须为 1..=65535 的整数，实际为 {build_rev!r}"
            )
        rel_tag = v2_rel.get("releaseTag")
        if not isinstance(rel_tag, str) or not rel_tag.strip():
            errors.append(f"v2FirmwareRelease.releaseTag 必须为非空字符串：{rel_tag!r}")
        rel_at = v2_rel.get("releasedAt")
        if not isinstance(rel_at, str) or not rel_at.strip():
            errors.append(f"v2FirmwareRelease.releasedAt 必须为非空字符串：{rel_at!r}")

    seen_rejected_uuids: set[str] = set()
    for item in rejected:
        if not isinstance(item, dict):
            errors.append("rejectedFirmwareEntries 存在非对象元素")
            continue
        uid = item.get("uuid", "")
        sha = item.get("sha256", "")
        if not uid or uid in seen_rejected_uuids:
            errors.append(f"rejectedFirmwareEntries 存在空或重复 UUID：{uid!r}")
        seen_rejected_uuids.add(uid)
        if not isinstance(sha, str) or not SHA256_RE.match(sha):
            errors.append(f"rejectedFirmwareEntries({item.get('version')}) sha256 格式非法：{sha!r}")

    # codeCaves 检查：与 EXPECTED_CAVE_COUNT 一致、4 字节起始对齐、尺寸一致、严格递增互不重叠
    caves_raw = manifest.get("codeCaves")
    if not isinstance(caves_raw, list) or not caves_raw:
        errors.append("codeCaves 必须为非空数组")
    else:
        if len(caves_raw) != EXPECTED_CAVE_COUNT:
            errors.append(
                f"codeCaves 数量应为 {EXPECTED_CAVE_COUNT}，实际为 {len(caves_raw)}"
            )
        seen_cave_ids: set[str] = set()
        parsed_ranges: list[tuple[int, int, str]] = []
        prev_start = -1
        for idx, cave in enumerate(caves_raw):
            if not isinstance(cave, dict):
                errors.append(f"codeCaves[{idx}] 不是对象")
                continue
            cid = cave.get("id", "")
            if not cid or cid in seen_cave_ids:
                errors.append(f"codeCaves 存在空或重复 ID：{cid!r}")
            seen_cave_ids.add(cid)
            try:
                x_start = parse_hex_int(cave["xcodStartHex"], f"codeCaves[{cid}].xcodStartHex")
                x_end = parse_hex_int(cave["xcodEndHex"], f"codeCaves[{cid}].xcodEndHex")
                va_start = parse_hex_int(cave["runtimeVaStartHex"], f"codeCaves[{cid}].runtimeVaStartHex")
                va_end = parse_hex_int(cave["runtimeVaEndHex"], f"codeCaves[{cid}].runtimeVaEndHex")
            except (KeyError, ValueError) as exc:
                errors.append(f"codeCaves[{cid}] 地址字段非法：{exc}")
                continue

            size_bytes = cave.get("sizeBytes")
            if x_start % 4 != 0:
                errors.append(f"codeCave {cid} 起始偏移未 4 字节对齐：{x_start:#x}")
            if va_start % 4 != 0:
                errors.append(f"codeCave {cid} 运行时虚拟地址未 4 字节对齐：{va_start:#x}")
            if x_end < x_start:
                errors.append(f"codeCave {cid} 结束偏移小于起始偏移：{x_start:#x}..{x_end:#x}")
            elif x_end - x_start + 1 != size_bytes:
                errors.append(
                    f"codeCave {cid} sizeBytes({size_bytes}) 与偏移区间({x_end - x_start + 1})不一致"
                )
            if va_end - va_start + 1 != size_bytes:
                errors.append(
                    f"codeCave {cid} sizeBytes({size_bytes}) 与 VA 区间({va_end - va_start + 1})不一致"
                )
            if x_end >= XCOD_PAYLOAD_SIZE:
                errors.append(f"codeCave {cid} 超出 XCOD 载荷边界：{x_end:#x} >= {XCOD_PAYLOAD_SIZE:#x}")
            if x_start <= prev_start:
                errors.append(f"codeCave {cid} 起始偏移未严格递增：{x_start:#x} <= {prev_start:#x}")
            prev_start = x_start
            parsed_ranges.append((x_start, x_end, cid))

        for i in range(1, len(parsed_ranges)):
            ps, pe, pid = parsed_ranges[i - 1]
            cs, ce, cid = parsed_ranges[i]
            if cs <= pe:
                errors.append(
                    f"codeCave {pid} ({ps:#x}..{pe:#x}) 与 {cid} ({cs:#x}..{ce:#x}) 发生重叠"
                )

    # nvramLayout 检查
    nvram = manifest.get("nvramLayout")
    if not isinstance(nvram, dict):
        errors.append("缺少 nvramLayout 对象")
    else:
        try:
            nv_start = parse_hex_int(nvram["offsetStartHex"], "nvramLayout.offsetStartHex")
            nv_end = parse_hex_int(nvram["offsetEndHex"], "nvramLayout.offsetEndHex")
            nv_size = nvram.get("sizeBytes")
            if nv_size != V2_NVRAM_SIZE:
                errors.append(f"nvramLayout.sizeBytes 必须为 {V2_NVRAM_SIZE}，实际为 {nv_size!r}")
            if nv_end - nv_start + 1 != nv_size:
                errors.append(f"nvramLayout 偏移区间长度与 sizeBytes({nv_size}) 不一致")
            if nv_start < NVRAM_PAGE0_FREE_START or nv_end > NVRAM_PAGE0_FREE_END:
                errors.append(
                    f"nvramLayout 区间 {nv_start:#x}..{nv_end:#x} 超出 Page 0 空闲区 "
                    f"{NVRAM_PAGE0_FREE_START:#x}..{NVRAM_PAGE0_FREE_END:#x}"
                )
            magic = parse_hex_int(nvram["magicHex"], "nvramLayout.magicHex")
            if magic != V2_NVRAM_MAGIC:
                errors.append(
                    f"nvramLayout.magicHex 必须为 {V2_NVRAM_MAGIC:#06x}，实际为 {magic:#x}"
                )
            checksum = nvram.get("checksum", {})
            if checksum.get("algorithm") != "CRC-8/SMBUS":
                errors.append("nvramLayout.checksum.algorithm 必须为 CRC-8/SMBUS")
            if (
                parse_hex_int(checksum.get("polyHex"), "nvramLayout.checksum.polyHex")
                != V2_NVRAM_CRC8_POLY
            ):
                errors.append(f"nvramLayout.checksum.polyHex 必须为 {V2_NVRAM_CRC8_POLY:#04x}")
            if (
                parse_hex_int(
                    checksum.get("storedAtOffsetHex"), "nvramLayout.checksum.storedAtOffsetHex"
                )
                != V2_NVRAM_CRC_OFFSET
            ):
                errors.append(
                    f"nvramLayout.checksum.storedAtOffsetHex 必须为 {V2_NVRAM_CRC_OFFSET:#04x}"
                )

            fields = nvram.get("fields", [])
            covered = [False] * V2_NVRAM_SIZE
            for f in fields:
                f_off = parse_hex_int(f["offsetHex"], f"nvramLayout.fields[{f.get('name')}].offsetHex")
                f_sz = f["sizeBytes"]
                if not isinstance(f_sz, int) or f_sz <= 0 or f_off + f_sz > V2_NVRAM_SIZE:
                    errors.append(f"nvramLayout 字段 {f.get('name')} 越界：{f_off:#x}+{f_sz}")
                    continue
                for pos in range(f_off, f_off + f_sz):
                    if covered[pos]:
                        errors.append(f"nvramLayout 字段偏移 {pos:#x} 存在重叠")
                    covered[pos] = True
            if not all(covered):
                missing = [f"{i:#x}" for i, ok in enumerate(covered) if not ok]
                errors.append(
                    f"nvramLayout.fields 未完整覆盖 {V2_NVRAM_SIZE} B，缺失偏移：{', '.join(missing)}"
                )

            profile_ids_raw = nvram.get("profileIds", {})
            parsed_pids = {int(k): str(v) for k, v in profile_ids_raw.items()}
            for pid, expected_name in EXPECTED_PROFILE_IDS.items():
                if parsed_pids.get(pid) != expected_name:
                    errors.append(
                        f"nvramLayout.profileIds[{pid}] 应为 {expected_name!r}，实际为 {parsed_pids.get(pid)!r}"
                    )
        except (KeyError, ValueError, TypeError) as exc:
            errors.append(f"nvramLayout 字段非法：{exc}")

    # nvramLayoutExt 检查（Page 0 0xD0..0xDF，16 B，magic 0x4532，与 nvramLayout 互不重叠）
    nvram_ext = manifest.get("nvramLayoutExt")
    if not isinstance(nvram_ext, dict):
        errors.append("缺少 nvramLayoutExt 对象")
    else:
        try:
            ext_start = parse_hex_int(nvram_ext["offsetStartHex"], "nvramLayoutExt.offsetStartHex")
            ext_end = parse_hex_int(nvram_ext["offsetEndHex"], "nvramLayoutExt.offsetEndHex")
            ext_size = nvram_ext.get("sizeBytes")
            if ext_size != V2_NVRAM_SIZE:
                errors.append(
                    f"nvramLayoutExt.sizeBytes 必须为 {V2_NVRAM_SIZE}，实际为 {ext_size!r}"
                )
            if ext_end - ext_start + 1 != ext_size:
                errors.append(
                    f"nvramLayoutExt 偏移区间长度与 sizeBytes({ext_size}) 不一致"
                )
            if ext_start < NVRAM_PAGE0_FREE_START or ext_end > NVRAM_PAGE0_FREE_END:
                errors.append(
                    f"nvramLayoutExt 区间 {ext_start:#x}..{ext_end:#x} 超出 Page 0 空闲区 "
                    f"{NVRAM_PAGE0_FREE_START:#x}..{NVRAM_PAGE0_FREE_END:#x}"
                )
            if isinstance(nvram, dict) and "offsetStartHex" in nvram and "offsetEndHex" in nvram:
                base_s = parse_hex_int(nvram["offsetStartHex"])
                base_e = parse_hex_int(nvram["offsetEndHex"])
                if not (ext_end < base_s or ext_start > base_e):
                    errors.append(
                        f"nvramLayoutExt ({ext_start:#x}..{ext_end:#x}) 与 nvramLayout ({base_s:#x}..{base_e:#x}) 重叠"
                    )
            ext_magic = parse_hex_int(nvram_ext["magicHex"], "nvramLayoutExt.magicHex")
            if ext_magic != V2_NVRAM_EXT_MAGIC:
                errors.append(
                    f"nvramLayoutExt.magicHex 必须为 {V2_NVRAM_EXT_MAGIC:#06x}，实际为 {ext_magic:#x}"
                )
            ext_ck = nvram_ext.get("checksum", {})
            if ext_ck.get("algorithm") != "CRC-8/SMBUS":
                errors.append("nvramLayoutExt.checksum.algorithm 必须为 CRC-8/SMBUS")
            if (
                parse_hex_int(ext_ck.get("polyHex"), "nvramLayoutExt.checksum.polyHex")
                != V2_NVRAM_CRC8_POLY
            ):
                errors.append(
                    f"nvramLayoutExt.checksum.polyHex 必须为 {V2_NVRAM_CRC8_POLY:#04x}"
                )
            if (
                parse_hex_int(
                    ext_ck.get("storedAtOffsetHex"), "nvramLayoutExt.checksum.storedAtOffsetHex"
                )
                != V2_NVRAM_CRC_OFFSET
            ):
                errors.append(
                    f"nvramLayoutExt.checksum.storedAtOffsetHex 必须为 {V2_NVRAM_CRC_OFFSET:#04x}"
                )
            ext_fields = nvram_ext.get("fields", [])
            ext_covered = [False] * V2_NVRAM_SIZE
            for f in ext_fields:
                f_off = parse_hex_int(
                    f["offsetHex"], f"nvramLayoutExt.fields[{f.get('name')}].offsetHex"
                )
                f_sz = f["sizeBytes"]
                if not isinstance(f_sz, int) or f_sz <= 0 or f_off + f_sz > V2_NVRAM_SIZE:
                    errors.append(f"nvramLayoutExt 字段 {f.get('name')} 越界：{f_off:#x}+{f_sz}")
                    continue
                for pos in range(f_off, f_off + f_sz):
                    if ext_covered[pos]:
                        errors.append(f"nvramLayoutExt 字段偏移 {pos:#x} 存在重叠")
                    ext_covered[pos] = True
            if not all(ext_covered):
                missing = [f"{i:#x}" for i, ok in enumerate(ext_covered) if not ok]
                errors.append(
                    f"nvramLayoutExt.fields 未完整覆盖 {V2_NVRAM_SIZE} B，缺失偏移：{', '.join(missing)}"
                )
        except (KeyError, ValueError, TypeError) as exc:
            errors.append(f"nvramLayoutExt 字段非法：{exc}")

    # nvramLayoutPeqExt 检查（Page 8 0x840..0x88B，76 B，magic 0x4550，CRC-8/SMBUS）
    nvram_peq = manifest.get("nvramLayoutPeqExt")
    if not isinstance(nvram_peq, dict):
        errors.append("缺少 nvramLayoutPeqExt 对象")
    else:
        try:
            peq_page = nvram_peq.get("nvramPage")
            if peq_page != V2_NVRAM_PEQ_EXT_PAGE:
                errors.append(
                    f"nvramLayoutPeqExt.nvramPage 必须为 {V2_NVRAM_PEQ_EXT_PAGE}，实际为 {peq_page!r}"
                )
            peq_start = parse_hex_int(
                nvram_peq["offsetStartHex"], "nvramLayoutPeqExt.offsetStartHex"
            )
            peq_end = parse_hex_int(nvram_peq["offsetEndHex"], "nvramLayoutPeqExt.offsetEndHex")
            peq_size = nvram_peq.get("sizeBytes")
            if peq_size != V2_NVRAM_PEQ_EXT_SIZE:
                errors.append(
                    f"nvramLayoutPeqExt.sizeBytes 必须为 {V2_NVRAM_PEQ_EXT_SIZE}，实际为 {peq_size!r}"
                )
            if peq_end - peq_start + 1 != peq_size:
                errors.append(
                    f"nvramLayoutPeqExt 偏移区间长度与 sizeBytes({peq_size}) 不一致"
                )
            if peq_start < NVRAM_PAGE8_FREE_START or peq_end > NVRAM_PAGE8_FREE_END:
                errors.append(
                    f"nvramLayoutPeqExt 区间 {peq_start:#x}..{peq_end:#x} 超出 Page 8 空闲区 "
                    f"{NVRAM_PAGE8_FREE_START:#x}..{NVRAM_PAGE8_FREE_END:#x}"
                )
            peq_ram = parse_hex_int(
                nvram_peq["ramMirrorStartHex"], "nvramLayoutPeqExt.ramMirrorStartHex"
            )
            if peq_ram != V2_NVRAM_PEQ_EXT_RAM_MIRROR:
                errors.append(
                    f"nvramLayoutPeqExt.ramMirrorStartHex 必须为 "
                    f"{V2_NVRAM_PEQ_EXT_RAM_MIRROR:#010x}，实际为 {peq_ram:#x}"
                )
            peq_magic = parse_hex_int(nvram_peq["magicHex"], "nvramLayoutPeqExt.magicHex")
            if peq_magic != V2_NVRAM_PEQ_EXT_MAGIC:
                errors.append(
                    f"nvramLayoutPeqExt.magicHex 必须为 {V2_NVRAM_PEQ_EXT_MAGIC:#06x}，"
                    f"实际为 {peq_magic:#x}"
                )
            peq_ck = nvram_peq.get("checksum", {})
            if peq_ck.get("algorithm") != "CRC-8/SMBUS":
                errors.append("nvramLayoutPeqExt.checksum.algorithm 必须为 CRC-8/SMBUS")
            if (
                parse_hex_int(peq_ck.get("polyHex"), "nvramLayoutPeqExt.checksum.polyHex")
                != V2_NVRAM_CRC8_POLY
            ):
                errors.append(
                    f"nvramLayoutPeqExt.checksum.polyHex 必须为 {V2_NVRAM_CRC8_POLY:#04x}"
                )
            if (
                parse_hex_int(
                    peq_ck.get("storedAtOffsetHex"), "nvramLayoutPeqExt.checksum.storedAtOffsetHex"
                )
                != V2_NVRAM_PEQ_EXT_CRC_OFFSET
            ):
                errors.append(
                    f"nvramLayoutPeqExt.checksum.storedAtOffsetHex 必须为 "
                    f"{V2_NVRAM_PEQ_EXT_CRC_OFFSET:#04x}"
                )
            peq_fields = nvram_peq.get("fields", [])
            peq_covered = [False] * V2_NVRAM_PEQ_EXT_SIZE
            for f in peq_fields:
                f_off = parse_hex_int(
                    f["offsetHex"], f"nvramLayoutPeqExt.fields[{f.get('name')}].offsetHex"
                )
                f_sz = f["sizeBytes"]
                if not isinstance(f_sz, int) or f_sz <= 0 or f_off + f_sz > V2_NVRAM_PEQ_EXT_SIZE:
                    errors.append(f"nvramLayoutPeqExt 字段 {f.get('name')} 越界：{f_off:#x}+{f_sz}")
                    continue
                for pos in range(f_off, f_off + f_sz):
                    if peq_covered[pos]:
                        errors.append(f"nvramLayoutPeqExt 字段偏移 {pos:#x} 存在重叠")
                    peq_covered[pos] = True
            if not all(peq_covered):
                missing = [f"{i:#x}" for i, ok in enumerate(peq_covered) if not ok]
                errors.append(
                    f"nvramLayoutPeqExt.fields 未完整覆盖 {V2_NVRAM_PEQ_EXT_SIZE} B，"
                    f"缺失偏移：{', '.join(missing)}"
                )
        except (KeyError, ValueError, TypeError) as exc:
            errors.append(f"nvramLayoutPeqExt 字段非法：{exc}")

    # patchAnchors 检查
    anchors = manifest.get("patchAnchors")
    if not isinstance(anchors, list) or not anchors:
        errors.append("patchAnchors 必须为非空数组")
    else:
        seen_anchor_ids: set[str] = set()
        for idx, anchor in enumerate(anchors):
            if not isinstance(anchor, dict):
                errors.append(f"patchAnchors[{idx}] 不是对象")
                continue
            aid = anchor.get("id", "")
            if not aid or aid in seen_anchor_ids:
                errors.append(f"patchAnchors 存在空或重复 ID：{aid!r}")
            seen_anchor_ids.add(aid)
            try:
                off = parse_hex_int(anchor["xcodOffsetHex"], f"patchAnchors[{aid}].xcodOffsetHex")
                length = anchor["lengthBytes"]
                stock = parse_hex_bytes(anchor["stockBytesHex"], f"patchAnchors[{aid}].stockBytesHex")
                if not isinstance(length, int) or length <= 0:
                    errors.append(f"patchAnchor {aid} lengthBytes 非法：{length!r}")
                elif off < 0 or off + length > XCOD_PAYLOAD_SIZE:
                    errors.append(f"patchAnchor {aid} 超出 XCOD 边界：{off:#x}+{length}")
                elif len(stock) == 0 or len(stock) > length:
                    errors.append(
                        f"patchAnchor {aid} stockBytesHex 长度({len(stock)}) 与 lengthBytes({length}) 不符"
                    )
            except (KeyError, ValueError) as exc:
                errors.append(f"patchAnchor {aid} 字段非法：{exc}")

    # forbiddenCommands 检查（必须永久封锁 0x3A 与 0xF0）
    forbidden_raw = manifest.get("forbiddenCommands")
    if not isinstance(forbidden_raw, list) or not forbidden_raw:
        errors.append("forbiddenCommands 必须为非空数组")
    else:
        found_pairs: set[tuple[str, int]] = set()
        for idx, item in enumerate(forbidden_raw):
            if not isinstance(item, dict):
                errors.append(f"forbiddenCommands[{idx}] 不是对象")
                continue
            if item.get("permanentlyForbidden") is not True:
                errors.append(
                    f"forbiddenCommands[{item.get('name', idx)}] 必须设置 permanentlyForbidden=true"
                )
            try:
                cmd = parse_hex_int(item["commandHex"], f"forbiddenCommands[{idx}].commandHex")
                transport = str(item.get("transport", ""))
                found_pairs.add((transport, cmd))
            except (KeyError, ValueError) as exc:
                errors.append(f"forbiddenCommands[{idx}] 非法：{exc}")

        for req_transport, req_cmd in REQUIRED_FORBIDDEN_COMMANDS:
            if (req_transport, req_cmd) not in found_pairs:
                errors.append(
                    f"forbiddenCommands 缺少必需的永久禁令：{req_transport} {req_cmd:#04x}"
                )

    return errors


def _build_manifest_object(raw: dict[str, Any], path: Path) -> FirmwareManifest:
    product = raw["product"]
    upstream = raw["upstream"]

    versions = tuple(
        FirmwareVersion(
            version=str(item["version"]),
            catalog_name=str(item.get("catalogName", "")),
            uuid=str(item["uuid"]),
            remote_file=str(item.get("remoteFile", "")),
            local_file=str(item.get("localFile", "")),
            size_bytes=int(item["sizeBytes"]),
            sha256=str(item["sha256"]),
            status=str(item.get("status", "")),
            release_notes=str(item.get("releaseNotes", "")),
            analysis_report=str(item.get("analysisReport", "")),
        )
        for item in raw["firmwareVersions"]
    )

    rejected = tuple(
        RejectedFirmwareEntry(
            version=str(item.get("version", "")),
            catalog_name=str(item.get("catalogName", "")),
            uuid=str(item["uuid"]),
            remote_file=str(item.get("remoteFile", "")),
            size_bytes=int(item.get("sizeBytes", 0)),
            sha256=str(item["sha256"]),
            reason=str(item.get("reason", "")),
        )
        for item in raw.get("rejectedFirmwareEntries", [])
    )

    caves = tuple(
        CodeCave(
            id=str(item["id"]),
            label=str(item.get("label", item["id"])),
            owner=str(item.get("owner", "")),
            module=str(item.get("module", "")),
            xcod_start=parse_hex_int(item["xcodStartHex"]),
            xcod_end=parse_hex_int(item["xcodEndHex"]),
            runtime_va_start=parse_hex_int(item["runtimeVaStartHex"]),
            runtime_va_end=parse_hex_int(item["runtimeVaEndHex"]),
            size_bytes=int(item["sizeBytes"]),
            region=str(item.get("region", "")),
            purpose=str(item.get("purpose", "")),
        )
        for item in raw["codeCaves"]
    )

    nv = raw["nvramLayout"]
    ck = nv["checksum"]
    nvram_layout = NvramLayout(
        struct_name=str(nv["structName"]),
        nvram_page=int(nv["nvramPage"]),
        offset_start=parse_hex_int(nv["offsetStartHex"]),
        offset_end=parse_hex_int(nv["offsetEndHex"]),
        size_bytes=int(nv["sizeBytes"]),
        ram_mirror_start=parse_hex_int(nv["ramMirrorStartHex"]),
        ram_volatile_start=parse_hex_int(nv["ramVolatileStartHex"]),
        magic=parse_hex_int(nv["magicHex"]),
        magic_ascii=str(nv.get("magicAscii", "V2")),
        schema_ver=int(nv["schemaVer"]),
        crc_algorithm=str(ck["algorithm"]),
        crc_poly=parse_hex_int(ck["polyHex"]),
        crc_init=parse_hex_int(ck["initHex"]),
        crc_stored_offset=parse_hex_int(ck["storedAtOffsetHex"]),
        fields=tuple(
            NvramField(
                offset=parse_hex_int(f["offsetHex"]),
                size_bytes=int(f["sizeBytes"]),
                field_type=str(f["type"]),
                name=str(f["name"]),
                default=f.get("default"),
            )
            for f in nv["fields"]
        ),
        flag_bits={str(k): str(v) for k, v in nv.get("flagBits", {}).items()},
        profile_ids={int(k): str(v) for k, v in nv.get("profileIds", {}).items()},
    )

    nv_ext = raw["nvramLayoutExt"]
    ck_ext = nv_ext["checksum"]
    nvram_layout_ext = NvramExtLayout(
        struct_name=str(nv_ext["structName"]),
        nvram_page=int(nv_ext["nvramPage"]),
        offset_start=parse_hex_int(nv_ext["offsetStartHex"]),
        offset_end=parse_hex_int(nv_ext["offsetEndHex"]),
        size_bytes=int(nv_ext["sizeBytes"]),
        magic=parse_hex_int(nv_ext["magicHex"]),
        magic_ascii=str(nv_ext.get("magicAscii", "2E")),
        schema_ver=int(nv_ext["schemaVer"]),
        crc_algorithm=str(ck_ext["algorithm"]),
        crc_poly=parse_hex_int(ck_ext["polyHex"]),
        crc_init=parse_hex_int(ck_ext["initHex"]),
        crc_stored_offset=parse_hex_int(ck_ext["storedAtOffsetHex"]),
        fields=tuple(
            NvramField(
                offset=parse_hex_int(f["offsetHex"]),
                size_bytes=int(f["sizeBytes"]),
                field_type=str(f["type"]),
                name=str(f["name"]),
                default=f.get("default"),
            )
            for f in nv_ext["fields"]
        ),
        flag_bits={str(k): str(v) for k, v in nv_ext.get("flagBits", {}).items()},
    )

    nv_peq = raw["nvramLayoutPeqExt"]
    ck_peq = nv_peq["checksum"]
    nvram_layout_peq_ext = NvramPeqExtLayout(
        struct_name=str(nv_peq["structName"]),
        nvram_page=int(nv_peq["nvramPage"]),
        offset_start=parse_hex_int(nv_peq["offsetStartHex"]),
        offset_end=parse_hex_int(nv_peq["offsetEndHex"]),
        size_bytes=int(nv_peq["sizeBytes"]),
        ram_mirror_start=parse_hex_int(nv_peq["ramMirrorStartHex"]),
        magic=parse_hex_int(nv_peq["magicHex"]),
        magic_ascii=str(nv_peq.get("magicAscii", "PE")),
        schema_ver=int(nv_peq["schemaVer"]),
        crc_algorithm=str(ck_peq["algorithm"]),
        crc_poly=parse_hex_int(ck_peq["polyHex"]),
        crc_init=parse_hex_int(ck_peq["initHex"]),
        crc_stored_offset=parse_hex_int(ck_peq["storedAtOffsetHex"]),
        fields=tuple(
            NvramField(
                offset=parse_hex_int(f["offsetHex"]),
                size_bytes=int(f["sizeBytes"]),
                field_type=str(f["type"]),
                name=str(f["name"]),
                default=f.get("default"),
            )
            for f in nv_peq["fields"]
        ),
    )

    anchors = tuple(
        PatchAnchor(
            id=str(item["id"]),
            module=str(item.get("module", "")),
            xcod_offset=parse_hex_int(item["xcodOffsetHex"]),
            runtime_va=parse_hex_int(item["runtimeVaHex"]),
            length_bytes=int(item["lengthBytes"]),
            stock_bytes=parse_hex_bytes(item["stockBytesHex"]),
            purpose=str(item.get("purpose", "")),
        )
        for item in raw["patchAnchors"]
    )

    forbidden = tuple(
        ForbiddenCommand(
            transport=str(item["transport"]),
            command_byte=parse_hex_int(item["commandHex"]),
            name=str(item["name"]),
            errata_ref=str(item.get("errataRef", "")),
            permanently_forbidden=bool(item.get("permanentlyForbidden", False)),
            reason=str(item.get("reason", "")),
        )
        for item in raw["forbiddenCommands"]
    )

    ref_assets = tuple(
        ReferenceAsset(
            id=str(item["id"]),
            local_file=str(item["localFile"]),
            remote_file=item.get("remoteFile"),
            sha256=str(item["sha256"]),
            note=str(item.get("note", "")),
        )
        for item in raw.get("referenceAssets", [])
    )

    v2_rel_raw = raw["v2FirmwareRelease"]
    v2_firmware_release = V2FirmwareRelease(
        build_revision=int(v2_rel_raw["buildRevision"]),
        release_tag=str(v2_rel_raw["releaseTag"]),
        released_at=str(v2_rel_raw["releasedAt"]),
    )

    return FirmwareManifest(
        raw=raw,
        path=path,
        schema_version=int(raw["schemaVersion"]),
        updated_at=str(raw.get("updatedAt", "")),
        product_uuid=str(product["uuid"]),
        product_name=str(product.get("name", "")),
        expected_fot_size_bytes=int(product["expectedFotSizeBytes"]),
        rom_product_id=parse_hex_int(product["romProductId"]),
        fot_magic=parse_hex_bytes(product["fotMagicHex"]),
        boot_tag=str(product["bootTag"]),
        catalog_api_base=str(upstream["catalogApiBase"]),
        cdn_base=str(upstream["cdnBase"]),
        endpoints={str(k): str(v) for k, v in upstream["endpoints"].items()},
        current_patch_baseline=str(raw["currentPatchBaseline"]),
        v2_firmware_release=v2_firmware_release,
        firmware_versions=versions,
        rejected_entries=rejected,
        code_caves=caves,
        nvram_layout=nvram_layout,
        nvram_layout_ext=nvram_layout_ext,
        nvram_layout_peq_ext=nvram_layout_peq_ext,
        patch_anchors=anchors,
        forbidden_commands=forbidden,
        reference_assets=ref_assets,
    )


def load_manifest_raw(path: Path = DEFAULT_MANIFEST_PATH) -> dict[str, Any]:
    if not path.is_file():
        raise FileNotFoundError(f"未找到固件基线台账：{path}")
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError(f"manifest.json 顶层必须为 JSON 对象：{path}")
    return data


def load_manifest(
    path: Path = DEFAULT_MANIFEST_PATH,
    *,
    repo_root: Path | None = REPO_ROOT,
) -> FirmwareManifest:
    """加载并严格校验 manifest.json，失败时抛出 ValueError。"""
    raw = load_manifest_raw(path)
    errors = validate_manifest_dict(raw, repo_root=repo_root)
    if errors:
        joined = "\n  - ".join(errors)
        raise ValueError(f"固件基线台账校验失败（{path}）：\n  - {joined}")
    return _build_manifest_object(raw, path)
