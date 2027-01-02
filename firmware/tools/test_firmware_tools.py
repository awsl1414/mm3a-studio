#!/usr/bin/env python3
"""MOONDROP MM3A 固件工具链纯离线单元测试套件（零官方二进制依赖）。"""
from __future__ import annotations

import copy
from concurrent.futures import ThreadPoolExecutor
import io
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from unittest import mock

TOOLS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOLS_DIR.parent.parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import build_patch  # noqa: E402
import check_upstream_firmware as upstream  # noqa: E402
import manifest_loader  # noqa: E402
import mm3a_fot_tool as fot_tool  # noqa: E402
import mm3a_unicorn_verify as unicorn_verify  # noqa: E402


def build_synthetic_fot(
    *,
    xcod: bytes | None = None,
    xres: bytes | None = None,
    boot_loader: bytes | None = None,
    boot_header_extra: bytes = b"",
    region_flags_override: int = 0,
) -> bytes:
    """构造 100% 通过 parse_fot 校验的合成 Bluetrum .fot 容器（用于纯离线回归）。"""
    xcod_plain = xcod if xcod is not None else bytes(fot_tool.CODE_SIZE)
    xres_plain = xres if xres is not None else bytes(fot_tool.XRES_SIZE)
    loader_plain = boot_loader if boot_loader is not None else bytes(3072)
    assert len(xcod_plain) == fot_tool.CODE_SIZE
    assert len(xres_plain) == fot_tool.XRES_SIZE
    assert len(loader_plain) == 3072

    out = bytearray(fot_tool.FOT_SIZE)
    out[0:4] = fot_tool.FOT_MAGIC
    struct.pack_into("<I", out, 0x20, fot_tool.ROM_PRODUCT_ID)

    # XCOD 段头 + 扇区 CRC + 加密载荷
    xcod_magic = bytes(ord(c) | 0x80 for c in "XCOD")
    xcod_hdr_body = struct.pack(
        "<4sIIH", xcod_magic, fot_tool.CODE_HEADER_SIZE, fot_tool.CODE_SIZE, 16
    )
    out[fot_tool.CODE_HEADER : fot_tool.CODE_HEADER + 14] = xcod_hdr_body
    struct.pack_into("<H", out, fot_tool.CODE_HEADER + 14, fot_tool.crc16(xcod_hdr_body))
    for i in range(fot_tool.CODE_SIZE // 512):
        sector = xcod_plain[i * 512 : (i + 1) * 512]
        sec_crc = fot_tool.crc16(sector, i + 1)
        struct.pack_into("<H", out, fot_tool.CODE_HEADER + 16 + 2 * i, sec_crc)
        pos = fot_tool.CODE_START + i * 512
        out[pos : pos + 512] = fot_tool.lfsr_crypt(sector, fot_tool.CODE_KEY ^ sec_crc)

    # XRES 段头 + 扇区 CRC + 加密载荷（含 3 个零填充对齐扇区）
    xres_magic = bytes(ord(c) | 0x80 for c in "XRES")
    xres_hdr_body = struct.pack(
        "<4sIIH", xres_magic, fot_tool.XRES_HEADER_SIZE, fot_tool.XRES_SIZE, 16
    )
    out[fot_tool.XRES_HEADER : fot_tool.XRES_HEADER + 14] = xres_hdr_body
    struct.pack_into("<H", out, fot_tool.XRES_HEADER + 14, fot_tool.crc16(xres_hdr_body))
    for i in range(fot_tool.XRES_SIZE // 512):
        sector = xres_plain[i * 512 : (i + 1) * 512]
        sec_crc = fot_tool.crc16(sector, i + 1)
        struct.pack_into("<H", out, fot_tool.XRES_HEADER + 16 + 2 * i, sec_crc)
        pos = fot_tool.XRES_START + i * 512
        out[pos : pos + 512] = fot_tool.lfsr_crypt(sector, fot_tool.XRES_KEY ^ sec_crc)
    zero_sec = b"\x00" * 512
    for pad_idx in range(fot_tool.XRES_SIZE // 512, (fot_tool.XRES_SIZE + fot_tool.XRES_PAD_SIZE) // 512):
        struct.pack_into("<H", out, fot_tool.XRES_HEADER + 16 + 2 * pad_idx, 0)
        pos = fot_tool.XRES_START + pad_idx * 512
        out[pos : pos + 512] = fot_tool.lfsr_crypt(zero_sec, fot_tool.XRES_KEY ^ 0)

    # Boot 页
    boot = bytearray(fot_tool.BOOT_SIZE)
    boot_hdr = bytearray(64)
    boot_hdr[4:8] = fot_tool.BOOT_TAG
    if boot_header_extra:
        boot_hdr[8 : 8 + len(boot_header_extra)] = boot_header_extra
    boot_crc = fot_tool.crc16(loader_plain)
    struct.pack_into("<IIH", boot_hdr, 20, 1024, 3072, boot_crc)
    struct.pack_into("<H", boot_hdr, 62, fot_tool.crc16(boot_hdr[:62]))
    boot[0:64] = fot_tool.lfsr_crypt(boot_hdr, fot_tool.BOOT_KEY)

    for off in range(1024, 4096, 512):
        sector_key = fot_tool.BOOT_KEY ^ (0x10001 * boot_crc) ^ (off // 512 - 1)
        boot[off : off + 512] = fot_tool.lfsr_crypt(loader_plain[off - 1024 : off - 512], sector_key)

    region_table = bytearray(64)
    struct.pack_into(
        "<IIIHBB",
        region_table,
        0,
        fot_tool.CODE_FLASH_ADDR,
        fot_tool.CODE_SIZE,
        region_flags_override,
        fot_tool.crc16(xcod_plain),
        0,
        1,
    )
    struct.pack_into(
        "<IIIHBB",
        region_table,
        16,
        fot_tool.XRES_FLASH_ADDR,
        fot_tool.XRES_SIZE,
        0,
        fot_tool.crc16(xres_plain + b"\x00" * fot_tool.XRES_PAD_SIZE),
        1,
        1,
    )
    table_crc = fot_tool.crc16(region_table)
    boot[0x40:0x80] = fot_tool.lfsr_crypt(
        region_table, fot_tool.REGION_TABLE_KEY ^ (0x10001 * table_crc)
    )
    struct.pack_into("<H", boot, 0x80, table_crc)

    out[fot_tool.BOOT_OFFSET : fot_tool.BOOT_OFFSET + fot_tool.BOOT_SIZE] = boot
    struct.pack_into(
        "<4H",
        out,
        0x38,
        fot_tool.crc16(boot[:512]),
        fot_tool.crc16(boot[512:1024]),
        fot_tool.crc16(out[fot_tool.CODE_HEADER : fot_tool.MIRROR_OFFSET]),
        fot_tool.crc16(boot),
    )
    struct.pack_into("<H", out, 0xFE, fot_tool.crc16(out[:0xFE]))
    out[fot_tool.MIRROR_OFFSET : fot_tool.BOOT_OFFSET] = out[:512]
    return bytes(out)


class TestManifestLoader(unittest.TestCase):
    def test_real_manifest_valid_and_m4_bounds(self) -> None:
        mf = manifest_loader.load_manifest()
        self.assertEqual(mf.schema_version, 1)
        self.assertEqual(mf.expected_fot_size_bytes, 857088)
        self.assertEqual(mf.rom_product_id, 0xC6A3A868)
        self.assertEqual(len(mf.code_caves), 32)
        for cid, exp in (
            ("R2", (0x0033B4, 0x0033FF, 76)),
            ("M4", (0x01EE80, 0x01EFEB, 364)),
            ("C16", (0x02FCD8, 0x02FDFF, 296)),
            ("C17", (0x030098, 0x0301F3, 348)),
            ("C18", (0x01A6C4, 0x01A7FF, 316)),
            ("C19", (0x02F628, 0x02F6FF, 216)),
            ("C20", (0x023CBC, 0x023DF3, 312)),
            ("C21", (0x0244BC, 0x0245F3, 312)),
            ("C22", (0x019500, 0x0195FF, 256)),
            ("C23", (0x03EE90, 0x03F027, 408)),
            ("C24", (0x048850, 0x0489BF, 368)),
            ("C9", (0x04422C, 0x0443FF, 468)),
            ("C10", (0x01BC44, 0x01BDFF, 444)),
            ("C11", (0x04194C, 0x041AFF, 436)),
            ("C12", (0x064C5C, 0x064DFF, 420)),
            ("C13", (0x063ABC, 0x063BFF, 324)),
            ("C14", (0x03EA98, 0x03EBFF, 360)),
            ("C15", (0x01C0B0, 0x01C1FF, 336)),
        ):
            cave = mf.cave_by_id(cid)
            assert cave is not None
            self.assertEqual((cave.xcod_start, cave.xcod_end, cave.size_bytes), exp)
        self.assertEqual(mf.nvram_layout.size_bytes, 16)
        self.assertEqual(mf.nvram_layout.offset_start, 0xC0)
        self.assertEqual(mf.nvram_layout.offset_end, 0xCF)
        self.assertEqual(mf.nvram_layout_ext.size_bytes, 16)
        self.assertEqual(mf.nvram_layout_ext.offset_start, 0xD0)
        self.assertEqual(mf.nvram_layout_ext.offset_end, 0xDF)
        self.assertEqual(mf.nvram_layout_ext.magic, 0x4532)
        self.assertEqual(mf.nvram_layout_peq_ext.nvram_page, 8)
        self.assertEqual(mf.nvram_layout_peq_ext.offset_start, 0x840)
        self.assertEqual(mf.nvram_layout_peq_ext.offset_end, 0x88B)
        self.assertEqual(mf.nvram_layout_peq_ext.size_bytes, 76)
        self.assertEqual(mf.nvram_layout_peq_ext.ram_mirror_start, 0x00017FB4)
        self.assertEqual(mf.nvram_layout_peq_ext.magic, 0x4550)
        self.assertIn(0x3A, mf.forbidden_bytes())
        self.assertIn(0xF0, mf.forbidden_bytes())
        self.assertEqual(mf.nvram_layout.profile_ids, {1: "v2-lite", 2: "v2-full", 3: "v2-debug"})
        self.assertGreaterEqual(mf.v2_firmware_release.build_revision, 1)
        self.assertLessEqual(mf.v2_firmware_release.build_revision, 0xFFFF)
        self.assertTrue(mf.v2_firmware_release.release_tag)
        self.assertTrue(mf.v2_firmware_release.released_at)

    def test_v2_firmware_release_validation(self) -> None:
        raw_missing = copy.deepcopy(manifest_loader.load_manifest_raw())
        raw_missing.pop("v2FirmwareRelease", None)
        self.assertTrue(any("v2FirmwareRelease" in e for e in manifest_loader.validate_manifest_dict(raw_missing)))

        for bad_rev in (0, -1, 65536, True, "2"):
            raw = copy.deepcopy(manifest_loader.load_manifest_raw())
            raw["v2FirmwareRelease"]["buildRevision"] = bad_rev
            errors = manifest_loader.validate_manifest_dict(raw)
            self.assertTrue(any("buildRevision" in e for e in errors), (bad_rev, errors))

        raw_tag = copy.deepcopy(manifest_loader.load_manifest_raw())
        raw_tag["v2FirmwareRelease"]["releaseTag"] = "   "
        self.assertTrue(any("releaseTag" in e for e in manifest_loader.validate_manifest_dict(raw_tag)))

        raw_date = copy.deepcopy(manifest_loader.load_manifest_raw())
        raw_date["v2FirmwareRelease"]["releasedAt"] = ""
        self.assertTrue(any("releasedAt" in e for e in manifest_loader.validate_manifest_dict(raw_date)))

    def test_overlapping_cave_rejected(self) -> None:
        raw = copy.deepcopy(manifest_loader.load_manifest_raw())
        raw["codeCaves"][1]["xcodStartHex"] = raw["codeCaves"][0]["xcodEndHex"]
        errors = manifest_loader.validate_manifest_dict(raw)
        self.assertTrue(any("重叠" in e for e in errors), errors)

    def test_misaligned_cave_rejected(self) -> None:
        raw = copy.deepcopy(manifest_loader.load_manifest_raw())
        raw["codeCaves"][0]["xcodStartHex"] = "0x00AF92"
        errors = manifest_loader.validate_manifest_dict(raw)
        self.assertTrue(any("4 字节对齐" in e for e in errors), errors)

    def test_nvram_out_of_free_range_rejected(self) -> None:
        raw = copy.deepcopy(manifest_loader.load_manifest_raw())
        raw["nvramLayout"]["offsetStartHex"] = "0xB0"
        raw["nvramLayout"]["offsetEndHex"] = "0xBF"
        errors = manifest_loader.validate_manifest_dict(raw)
        self.assertTrue(any("空闲区" in e for e in errors), errors)

    def test_nvram_peq_ext_invalid_rejected(self) -> None:
        raw = copy.deepcopy(manifest_loader.load_manifest_raw())
        raw["nvramLayoutPeqExt"]["offsetStartHex"] = "0x830"
        raw["nvramLayoutPeqExt"]["offsetEndHex"] = "0x87B"
        errors = manifest_loader.validate_manifest_dict(raw)
        self.assertTrue(any("Page 8 空闲区" in e for e in errors), errors)

        raw2 = copy.deepcopy(manifest_loader.load_manifest_raw())
        raw2["nvramLayoutPeqExt"]["magicHex"] = "0x4551"
        errors2 = manifest_loader.validate_manifest_dict(raw2)
        self.assertTrue(any("magicHex" in e for e in errors2), errors2)

    def test_missing_forbidden_command_rejected(self) -> None:
        raw = copy.deepcopy(manifest_loader.load_manifest_raw())
        raw["forbiddenCommands"] = [
            f for f in raw["forbiddenCommands"] if f["commandHex"] != "0x3A"
        ]
        errors = manifest_loader.validate_manifest_dict(raw)
        self.assertTrue(any("0x3a" in e.lower() for e in errors), errors)


class TestV2CfgCodec(unittest.TestCase):
    def test_crc8_smbus_standard_vector(self) -> None:
        # 标准 CRC-8/SMBUS 测试向量：b"123456789" -> 0xF4
        self.assertEqual(fot_tool.crc8_smbus(b"123456789"), 0xF4)

    def test_v2_cfg_default_roundtrip_and_golden_bytes(self) -> None:
        cfg = fot_tool.V2Cfg()
        encoded = fot_tool.encode_v2_cfg(cfg)
        self.assertEqual(len(encoded), 16)
        self.assertEqual(encoded[:15], bytes.fromhex("563201000000ff0a0a0aff00000000"))
        self.assertEqual(encoded[15], fot_tool.crc8_smbus(encoded[:15]))
        self.assertTrue(fot_tool.verify_v2_cfg_bytes(encoded))
        self.assertEqual(fot_tool.decode_v2_cfg(encoded), cfg)

    def test_v2_cfg_custom_fields_and_tamper_rejection(self) -> None:
        cfg = fot_tool.V2Cfg(
            flags=fot_tool.V2_CFG_FLAG_LR_REVERSE
            | fot_tool.V2_CFG_FLAG_AUTO_SLEEP_ENABLED
            | fot_tool.V2_CFG_FLAG_USB_KEEPALIVE_EN,
            sleep_timeout_sec=180,
            led_brightness=64,
            custom_rgb=(12, 34, 56),
            boot_default_source=1,
        )
        raw = bytearray(fot_tool.encode_v2_cfg(cfg))
        decoded = fot_tool.decode_v2_cfg(raw)
        self.assertEqual(decoded, cfg)

        # 篡改单字节必须被 CRC-8 拒绝
        raw[4] ^= 0x01
        self.assertFalse(fot_tool.verify_v2_cfg_bytes(raw))
        with self.assertRaises(ValueError):
            fot_tool.decode_v2_cfg(raw)

        # 合法 VU 律动位（bit 6 = 0x40）支持往返编解码
        vu_cfg = fot_tool.V2Cfg(flags=fot_tool.V2_CFG_FLAG_LED_VU_RHYTHM_EN)
        self.assertEqual(fot_tool.decode_v2_cfg(fot_tool.encode_v2_cfg(vu_cfg)), vu_cfg)

        # 非法 flags 保留高位（bit 7 = 0x80）与互斥组合（bit2|bit6 = 0x44）均拒绝编码与解码
        with self.assertRaises(ValueError):
            fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x80))
        with self.assertRaises(ValueError):
            fot_tool.encode_v2_cfg(
                fot_tool.V2Cfg(
                    flags=fot_tool.V2_CFG_FLAG_LED_CUSTOM_RGB_EN
                    | fot_tool.V2_CFG_FLAG_LED_VU_RHYTHM_EN
                )
            )
        bad_mutex = bytearray(fot_tool.encode_v2_cfg(vu_cfg))
        bad_mutex[3] = fot_tool.V2_CFG_FLAG_LED_MODE_MASK
        bad_mutex[15] = fot_tool.crc8_smbus(bad_mutex[:15])
        self.assertFalse(fot_tool.verify_v2_cfg_bytes(bad_mutex))
        with self.assertRaises(ValueError):
            fot_tool.decode_v2_cfg(bad_mutex)

        # 非法 magic 拒绝解码（即使 CRC 正确）
        bad_magic = bytearray(fot_tool.encode_v2_cfg(cfg))
        bad_magic[0] = 0x00
        bad_magic[15] = fot_tool.crc8_smbus(bad_magic[:15])
        with self.assertRaises(ValueError):
            fot_tool.decode_v2_cfg(bad_magic)

    def test_v2_cfg_ext_roundtrip_and_tamper_rejection(self) -> None:
        cfg_ext = fot_tool.V2CfgExt(
            ext_flags=fot_tool.V2_EXT_FLAG_MULTIPOINT_LABS | fot_tool.V2_EXT_FLAG_BT_GAME_MODE,
            left_trim_steps=30,
            right_trim_steps=480,
        )
        encoded = fot_tool.encode_v2_cfg_ext(cfg_ext)
        self.assertEqual(len(encoded), 16)
        self.assertEqual(encoded[:8], struct.pack("<HBBHH", 0x4532, 1, 0x03, 30, 480))
        self.assertEqual(encoded[8:15], b"\x00" * 7)
        self.assertEqual(encoded[15], fot_tool.crc8_smbus(encoded[:15]))
        self.assertTrue(fot_tool.verify_v2_cfg_ext_bytes(encoded))
        self.assertEqual(fot_tool.decode_v2_cfg_ext(encoded), cfg_ext)

        # 篡改单比特必须被 CRC-8 拒绝
        bad_crc = bytearray(encoded)
        bad_crc[4] ^= 0x01
        self.assertFalse(fot_tool.verify_v2_cfg_ext_bytes(bad_crc))

        # 越界平衡步数 (>480) 与非法 flags 高位均拒绝
        with self.assertRaises(ValueError):
            fot_tool.encode_v2_cfg_ext(fot_tool.V2CfgExt(left_trim_steps=481))
        with self.assertRaises(ValueError):
            fot_tool.encode_v2_cfg_ext(fot_tool.V2CfgExt(ext_flags=0x04))


class TestBuildPatchAndProfiles(unittest.TestCase):
    def setUp(self) -> None:
        self.manifest = manifest_loader.load_manifest()
        self.profiles_dir = REPO_ROOT / "firmware" / "patches" / "profiles"

    def test_validate_all_profiles(self) -> None:
        profiles = build_patch.validate_all_profiles(self.profiles_dir, self.manifest)
        by_id = {p.profile_id: p for p in profiles}
        self.assertEqual(set(by_id.keys()), {"v2-lite", "v2-full", "v2-debug"})
        self.assertEqual(by_id["v2-lite"].v2_profile_id, 1)
        self.assertEqual(by_id["v2-full"].v2_profile_id, 2)
        self.assertEqual(by_id["v2-debug"].v2_profile_id, 3)
        self.assertTrue(by_id["v2-debug"].on_demand_ram_only)
        # 三份 Profile 均继承或包含 Module A 的 10 条指令（13 字节改动）
        for pid, prof in by_id.items():
            changed = sum(
                sum(a != b for a, b in zip(item.expect_bytes, item.patch_bytes))
                for item in prof.patches
            )
            self.assertEqual(changed, 13, f"{pid} Module A 改动字节数异常")
            self.assertFalse(prof.allow_wired_ota)

    def test_unicorn_uac_patch_synced_with_v2_lite_toml(self) -> None:
        prof = build_patch.load_profile(self.profiles_dir / "v2-lite.toml", self.manifest)
        self.assertEqual(len(unicorn_verify.UAC_FU_PATCH), 10)
        for (u_off, u_old, u_new, _), p in zip(unicorn_verify.UAC_FU_PATCH, prof.patches):
            self.assertEqual((u_off, u_old, u_new), (p.xcod_offset, p.expect_bytes, p.patch_bytes))

    def test_forbidden_command_interception(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            bad_allow = Path(td) / "bad_allow.toml"
            bad_allow.write_text(
                """
[profile]
id = "v2-debug"
v2_profile_id = 3
baseline_version = "1.2.5"
allow_wired_ota = true
forbidden_commands = ["0x3A", "0xF0"]
""",
                encoding="utf-8",
            )
            with self.assertRaises(ValueError) as ctx:
                build_patch.load_profile(bad_allow, self.manifest)
            self.assertIn("allow_wired_ota", str(ctx.exception))

            bad_cmd = Path(td) / "bad_cmd.toml"
            bad_cmd.write_text(
                """
[profile]
id = "v2-debug"
v2_profile_id = 3
baseline_version = "1.2.5"
allow_wired_ota = false
forbidden_commands = ["0x3A", "0xF0"]

[enabled_commands]
enabled = ["0x3A"]
""",
                encoding="utf-8",
            )
            with self.assertRaises(ValueError) as ctx2:
                build_patch.load_profile(bad_cmd, self.manifest)
            self.assertIn("0x3a", str(ctx2.exception).lower())

            bad_drop = Path(td) / "bad_drop.toml"
            bad_drop.write_text(
                """
[profile]
id = "v2-lite"
v2_profile_id = 1
baseline_version = "1.2.5"
forbidden_commands = ["0x3A"]
""",
                encoding="utf-8",
            )
            with self.assertRaises(ValueError) as ctx3:
                build_patch.load_profile(bad_drop, self.manifest)
            self.assertIn("0xf0", str(ctx3.exception).lower())

    def _build_synthetic_xres_163(self) -> bytes:
        """构造符合 163 项目录表规范的合成 XRES.bin（含 7 提示音、en_aux_mode.mp3 与 HiFi4 DSP）。"""
        xres = bytearray(fot_tool.XRES_SIZE)
        xres[0 : len(fot_tool.XRES_MAGIC)] = fot_tool.XRES_MAGIC
        struct.pack_into("<I", xres, fot_tool.XRES_ENTRY_COUNT_OFFSET, build_patch.XRES_EXPECTED_ENTRY_COUNT)

        names = [f"res_{i:03d}.bin" for i in range(build_patch.XRES_EXPECTED_ENTRY_COUNT)]
        names[6] = build_patch.XRES_SILENT_TARGET_NAME
        prompt_indices = (15, 17, 24, 25, 37, 39, 40)
        for idx, pname in zip(prompt_indices, build_patch.XRES_SILENT_PROMPT_NAMES):
            names[idx] = pname
        names[161] = "hifi4_iram.bin"
        names[162] = "hifi4_sram.bin"

        # 填充特征载荷用于校验零位移与内容一致
        xres[0x03240 : 0x03240 + 160] = b"\xFF\xF3\x30\xC4" + bytes(156)
        xres[0x1BF60 : 0x1BF60 + 1568] = bytes((i * 7) & 0xFF for i in range(1568))
        xres[0x1C580 : 0x1C580 + 108320] = bytes((i * 13) & 0xFF for i in range(108320))

        for idx, name in enumerate(names):
            if idx == 6:
                off, sz = 0x03240, 160
            elif idx == 161:
                off, sz = 0x1BF60, 1568
            elif idx == 162:
                off, sz = 0x1C580, 108320
            else:
                off, sz = 0x01480 + idx * 16, 16
            dir_off = fot_tool.XRES_DIR_HEADER_SIZE + idx * fot_tool.XRES_ENTRY_SIZE
            raw_name = name.encode("ascii").ljust(fot_tool.XRES_ENTRY_NAME_LEN, b"\x00")
            xres[dir_off : dir_off + fot_tool.XRES_ENTRY_NAME_LEN] = raw_name
            struct.pack_into(
                "<II",
                xres,
                dir_off + fot_tool.XRES_ENTRY_NAME_LEN,
                fot_tool.XRES_BASE_ADDR + off,
                sz,
            )
        return bytes(xres)

    def test_build_patch_on_synthetic_fot_and_gates(self) -> None:
        profile = build_patch.load_profile(self.profiles_dir / "v2-lite.toml", self.manifest)
        has_llvm = build_patch.llvm_toolchain_available()
        if not has_llvm:
            self.skipTest("当前环境未安装 clang/ld.lld，跳过带 RV32IMC 编译的合成构建测试")

        exec_patches = build_patch.resolve_executable_patches(profile, self.manifest, compile_asm=True)
        xcod = bytearray(fot_tool.CODE_SIZE)
        for p in exec_patches:
            xcod[p.xcod_offset : p.xcod_offset + len(p.expect_bytes)] = p.expect_bytes
        stock_fot = build_synthetic_fot(xcod=bytes(xcod), xres=self._build_synthetic_xres_163())

        rebuilt, audit = build_patch.build_patched_fot(
            profile, stock_fot, self.manifest, verify_baseline_sha=False
        )
        self.assertGreater(audit["totalChangedBytes"], 13)
        self.assertEqual(audit["appliedPatchCount"], len(exec_patches))
        self.assertFalse(audit["xresSilentPack"]["enabled"])
        self.assertTrue(all(audit["immutableRegionsUnchanged"].values()))
        parsed = fot_tool.parse_fot(rebuilt)
        for p in exec_patches:
            self.assertEqual(
                parsed.xcod[p.xcod_offset : p.xcod_offset + len(p.patch_bytes)],
                p.patch_bytes,
            )

        # expect_bytes 不匹配必须阻断
        bad_xcod = bytearray(xcod)
        bad_xcod[0x00C58A] ^= 0xFF
        bad_fot = build_synthetic_fot(xcod=bytes(bad_xcod))
        with self.assertRaises(ValueError) as ctx:
            build_patch.build_patched_fot(
                profile, bad_fot, self.manifest, verify_baseline_sha=False
            )
        self.assertIn("原字节不匹配", str(ctx.exception))

        # 洞位非零必须阻断（C3 被占用）
        dirty_cave_xcod = bytearray(xcod)
        dirty_cave_xcod[0x01BA08] = 0xAA
        dirty_cave_fot = build_synthetic_fot(xcod=bytes(dirty_cave_xcod))
        with self.assertRaises(ValueError) as ctx2:
            build_patch.build_patched_fot(
                profile, dirty_cave_fot, self.manifest, verify_baseline_sha=False
            )
        self.assertIn("洞位冲突", str(ctx2.exception))

    def test_xres_silent_pack_in_place_and_dsp_protection(self) -> None:
        orig_xres = self._build_synthetic_xres_163()
        new_xres, report = build_patch.apply_xres_silent_pack(orig_xres)
        self.assertTrue(report["enabled"])
        self.assertEqual(report["entryCount"], 163)
        self.assertEqual(report["redirectedCount"], 7)
        self.assertTrue(all(report["protectedDspUnchanged"].values()))

        orig_entries = fot_tool.parse_xres(orig_xres)
        new_entries = fot_tool.parse_xres(new_xres)
        self.assertEqual([e.name for e in orig_entries], [e.name for e in new_entries])
        by_name = {e.name: e for e in new_entries}
        for pname in build_patch.XRES_SILENT_PROMPT_NAMES:
            self.assertEqual(
                (by_name[pname].flash_addr, by_name[pname].size),
                (build_patch.XRES_SILENT_TARGET_FLASH_ADDR, build_patch.XRES_SILENT_TARGET_SIZE),
            )
        # 破坏 hifi4_sram.bin 偏移必须 fail-closed 拒绝
        bad_xres = bytearray(orig_xres)
        dir_off = fot_tool.XRES_DIR_HEADER_SIZE + 162 * fot_tool.XRES_ENTRY_SIZE
        struct.pack_into("<I", bad_xres, dir_off + fot_tool.XRES_ENTRY_NAME_LEN, fot_tool.XRES_BASE_ADDR + 0x1C590)
        with self.assertRaises(ValueError):
            build_patch.apply_xres_silent_pack(bytes(bad_xres))

    def test_orphan_section_rejected_in_objdump_parser_and_compiler(self) -> None:
        sample_llvm_out = """
/tmp/test.elf:	file format elf32-littleriscv

Sections:
Idx Name              Size     VMA      Type
  0                   00000000 00000000
  1 .cave_c1          00000010 1000be2c TEXT
  2 .text             00000004 10065dfc TEXT
  3 .rodata           00000008 10065e00 DATA
  4 .symtab           00000060 00000000
  5 .strtab           00000032 00000000
"""
        parsed_secs = build_patch._parse_objdump_alloc_sections(sample_llvm_out)
        self.assertEqual(
            parsed_secs,
            [
                (".cave_c1", 0x10, 0x1000BE2C),
                (".text", 0x04, 0x10065DFC),
                (".rodata", 0x08, 0x10065E00),
            ],
        )

        if not build_patch.llvm_toolchain_available():
            self.skipTest("需要 LLVM/LLD RV32IMC 工具链以执行孤立段编译门禁")

        base_prof = build_patch.load_profile(self.profiles_dir / "v2-lite.toml", self.manifest)
        assert base_prof.asm is not None
        for sec_directive, body in ((".text", "ret"), (".section .rodata", ".word 0x12345678")):
            with tempfile.TemporaryDirectory() as td:
                orphan_s = Path(td) / "orphan.S"
                orphan_s.write_text(f"{sec_directive}\n{body}\n", encoding="utf-8")
                bad_asm = build_patch.AsmBuildSpec(
                    linker_script=base_prof.asm.linker_script,
                    include_dirs=base_prof.asm.include_dirs,
                    defines=base_prof.asm.defines,
                    sources=(*base_prof.asm.sources, orphan_s),
                )
                bad_prof = build_patch.ResolvedProfile(
                    path=base_prof.path,
                    profile_id=base_prof.profile_id,
                    v2_profile_id=base_prof.v2_profile_id,
                    baseline_version=base_prof.baseline_version,
                    description=base_prof.description,
                    status=base_prof.status,
                    allow_wired_ota=base_prof.allow_wired_ota,
                    on_demand_ram_only=base_prof.on_demand_ram_only,
                    declared_forbidden=base_prof.declared_forbidden,
                    enabled_modules=base_prof.enabled_modules,
                    required_caves=base_prof.required_caves,
                    planned_anchors=base_prof.planned_anchors,
                    patches=base_prof.patches,
                    inheritance_chain=base_prof.inheritance_chain,
                    asm=bad_asm,
                )
                with self.assertRaises(ValueError) as ctx:
                    build_patch.compile_asm_patches(bad_prof, self.manifest)
                self.assertIn("未识别的非空代码/数据段", str(ctx.exception))

    def test_fot_inspect_cli_validates_xres_163_entries_without_traceback(self) -> None:
        valid_xres = self._build_synthetic_xres_163()
        valid_fot = build_synthetic_fot(xres=valid_xres)
        empty_xres_fot = build_synthetic_fot()  # 全零 XRES（缺少 ENTR 魔数）

        # 构造项数为 10（非 163）的 XRES
        short_xres = bytearray(valid_xres)
        struct.pack_into("<I", short_xres, fot_tool.XRES_ENTRY_COUNT_OFFSET, 10)
        short_xres_fot = build_synthetic_fot(xres=bytes(short_xres))

        with tempfile.TemporaryDirectory() as td:
            p_ok = Path(td) / "ok.fot"
            p_empty = Path(td) / "empty_xres.fot"
            p_short = Path(td) / "short_xres.fot"
            p_qc = Path(td) / "qualcomm.bin"
            p_ok.write_bytes(valid_fot)
            p_empty.write_bytes(empty_xres_fot)
            p_short.write_bytes(short_xres_fot)
            p_qc.write_bytes(b"APPUHDR5" + b"\x00" * 64)

            out_ok, err_ok = io.StringIO(), io.StringIO()
            with redirect_stdout(out_ok), redirect_stderr(err_ok):
                rc_ok = fot_tool.main(["inspect", str(p_ok)])
            self.assertEqual(rc_ok, 0)
            self.assertIn("163 项", out_ok.getvalue())
            self.assertEqual(err_ok.getvalue(), "")

            for bad_path, expected_substr in (
                (p_empty, "无效的 XRES 魔数"),
                (p_short, "XRES 目录项数异常"),
                (p_qc, "APPUHDR5"),
            ):
                out_bad, err_bad = io.StringIO(), io.StringIO()
                with redirect_stdout(out_bad), redirect_stderr(err_bad):
                    rc_bad = fot_tool.main(["inspect", str(bad_path)])
                self.assertEqual(rc_bad, 1, f"{bad_path.name} 应优雅返回 1")
                self.assertIn(expected_substr, err_bad.getvalue())

    def test_direct_elf32_extraction_matches_llvm_objcopy(self) -> None:
        if not build_patch.llvm_toolchain_available():
            self.skipTest("需要 LLVM/LLD RV32IMC 工具链以交叉验证纯 Python ELF32 提取与 llvm-objcopy")
        clang_bin = build_patch.resolve_llvm_tool("clang") or "clang"
        lld_bin = build_patch.resolve_llvm_tool("ld.lld") or "ld.lld"

        def _extract_profile(pname: str) -> tuple[str, list, list]:
            prof = build_patch.load_profile(self.profiles_dir / f"{pname}.toml", self.manifest)
            with tempfile.TemporaryDirectory(prefix=f"mm3a_elf_ab_{pname}_") as td:
                td_path = Path(td)
                elf_path = build_patch._compile_asm_to_elf(
                    prof,
                    td_path,
                    clang_bin,
                    lld_bin,
                    build_revision=self.manifest.v2_firmware_release.build_revision,
                )
                direct_secs = build_patch._extract_elf32_alloc_sections(elf_path.read_bytes())
                objcopy_secs = build_patch._extract_elf32_sections_via_objcopy(elf_path, td_path)
            return pname, direct_secs, objcopy_secs

        profiles = ("v2-lite", "v2-full", "v2-debug")
        with ThreadPoolExecutor(max_workers=3) as pool:
            results = list(pool.map(_extract_profile, profiles))

        for pname, direct_secs, objcopy_secs in results:
            self.assertGreaterEqual(len(direct_secs), 30)
            self.assertEqual(
                [(n, sz, vma, blob) for n, sz, vma, blob in direct_secs],
                objcopy_secs,
                f"{pname} 纯 Python ELF32 段提取与 llvm-objcopy 结果逐字节不一致",
            )

    def test_export_patch_bundle_deterministic_schema(self) -> None:
        if not build_patch.llvm_toolchain_available():
            self.skipTest("当前环境未安装 clang/ld.lld，跳过 PatchBundleSpec 导出测试")

        def _export_profile_pair(item: tuple[str, int]) -> tuple[str, int, dict, dict]:
            pname, expected_id = item
            prof = build_patch.load_profile(self.profiles_dir / f"{pname}.toml", self.manifest)
            # 每次至少执行一次冷编译 (use_cache=False) 与一次缓存复用 (use_cache=True) 交叉比对；
            # v2-lite 额外执行第二次冷编译以验证并行 clang 两次冷产物 100% 确定性一致。
            b1 = build_patch.export_patch_bundle(
                prof, self.manifest, enable_xres_silent_pack=False, use_cache=False
            )
            b2 = build_patch.export_patch_bundle(
                prof,
                self.manifest,
                enable_xres_silent_pack=False,
                use_cache=(pname != "v2-lite"),
            )
            return pname, expected_id, b1, b2

        profile_specs = (("v2-lite", 1), ("v2-full", 2), ("v2-debug", 3))
        with ThreadPoolExecutor(max_workers=3) as pool:
            exported_pairs = list(pool.map(_export_profile_pair, profile_specs))

        for pname, expected_id, b1, b2 in exported_pairs:
            self.assertEqual(b1, b2, f"{pname} PatchBundleSpec 导出必须确定性一致")
            self.assertEqual(b1["profileId"], pname)
            self.assertEqual(b1["v2ProfileId"], expected_id)
            self.assertEqual(b1["buildRevision"], self.manifest.v2_firmware_release.build_revision)
            self.assertEqual(b1["releaseTag"], self.manifest.v2_firmware_release.release_tag)
            self.assertEqual(b1["releasedAt"], self.manifest.v2_firmware_release.released_at)
            self.assertEqual(b1["baselineSha256"], self.manifest.baseline_version().sha256)
            self.assertFalse(b1["enableXresSilentPack"])
            self.assertGreaterEqual(len(b1["patches"]), 41)
            anchors = {chunk["anchor"]: chunk for chunk in b1["patches"] if chunk.get("anchor")}
            self.assertIn("ota_wdt_hard_reset", anchors, f"{pname} 缺少 .hook_01b6ca 硬复位钩子")
            self.assertIn("peq_18band_biquad_safe", anchors, f"{pname} 缺少全三档共享 .hook_026918 Biquad 安全护栏")
            self.assertIn("peq_cm_save_800_safe", anchors, f"{pname} 缺少全三档共享 .hook_0269a2 Page 8 落盘清洗钩子")
            for pop_anchor in ("pop_audio_i2s_reset_sr", "pop_sr_set_safe", "pop_msg793_safe", "pop_acm_reinit_dirty", "pop_usb_enter_settle"):
                self.assertIn(pop_anchor, anchors, f"{pname} 缺少全三档共享防爆音钩子 {pop_anchor}")
            self.assertIn("C20", b1["requiredCaves"], f"{pname} 必须启用全三档共享洞位 C20")
            biquad_safe_hook = anchors["peq_18band_biquad_safe"]
            self.assertEqual(biquad_safe_hook["xcodOffset"], 0x026918)
            self.assertEqual(len(bytes.fromhex(biquad_safe_hook["patchBytesHex"])), 4)
            cm_save_safe_hook = anchors["peq_cm_save_800_safe"]
            self.assertEqual(cm_save_safe_hook["xcodOffset"], 0x0269A2)
            self.assertEqual(len(bytes.fromhex(cm_save_safe_hook["patchBytesHex"])), 4)
            c19_hex = "".join(
                chunk["patchBytesHex"] for chunk in b1["patches"] if chunk.get("cave") == "C19"
            )
            self.assertIn(
                "03e81000000000",
                c19_hex,
                f"{pname} C19 缺少全三档共享 Page 8 0x800 安全直通段模板 Peaking(1000Hz, Q=1.0, 0dB)",
            )
            if pname == "v2-lite":
                for isolated_cave in ("R2", "C16", "C17", "C23", "C7", "C10", "C15"):
                    self.assertNotIn(isolated_cave, b1["requiredCaves"])
            hard_rst = anchors["ota_wdt_hard_reset"]
            self.assertEqual(hard_rst["xcodOffset"], 0x01B6CA)
            self.assertEqual(len(bytes.fromhex(hard_rst["patchBytesHex"])), 14)
            # 必须严格以 c.li a4,1 (0547) + sw a4,0x430(zero) (2328e042) + sw zero,0x444(zero) (23220044) 开头
            self.assertTrue(
                hard_rst["patchBytesHex"].startswith("05472328e04223220044"),
                f"{pname} .hook_01b6ca 未按 PICCONCLR=1 -> PICEN=0 顺序关中断：{hard_rst['patchBytesHex']}",
            )
            c3_chunks = [chunk for chunk in b1["patches"] if chunk.get("cave") == "C3"]
            c3_total = sum(len(bytes.fromhex(chunk["patchBytesHex"])) for chunk in c3_chunks)
            expected_c3 = 36 if pname == "v2-lite" else 488
            self.assertEqual(
                c3_total,
                expected_c3,
                f"{pname} Cave C3 字节占用应为 {expected_c3}/504 B，实际 {c3_total}",
            )
            c3_hex = "".join(chunk["patchBytesHex"] for chunk in c3_chunks)
            # 12 B v2_ota_sw_reset: c.li a0,4 (1145) + lui a5,0x29 (b7970200) + jalr ra,a5,-0x78c (e7804787) + c.j . (01a0)
            self.assertIn(
                "1145b7970200e780478701a0",
                c3_hex,
                f"{pname} Cave C3 缺少 12 B RAM sw_reset_kick(4) 序列",
            )
            hex_lower = set("0123456789abcdef")
            for chunk in b1["patches"]:
                self.assertNotIn("expectBytes", chunk, f"{pname} {chunk['id']} 不得再导出冗余整数数组 expectBytes")
                self.assertNotIn("patchBytes", chunk, f"{pname} {chunk['id']} 不得再导出冗余整数数组 patchBytes")
                exp_hex = chunk["expectBytesHex"]
                pat_hex = chunk["patchBytesHex"]
                self.assertIsInstance(exp_hex, str)
                self.assertIsInstance(pat_hex, str)
                self.assertEqual(len(exp_hex) % 2, 0)
                self.assertEqual(len(pat_hex) % 2, 0)
                self.assertEqual(len(exp_hex), len(pat_hex))
                self.assertGreater(len(pat_hex), 0)
                self.assertTrue(all(ch in hex_lower for ch in exp_hex), f"expectBytesHex 必须为小写十六进制：{exp_hex!r}")
                self.assertTrue(all(ch in hex_lower for ch in pat_hex), f"patchBytesHex 必须为小写十六进制：{pat_hex!r}")

        # CLI 纯导出模式无需 --baseline，且新鲜导出 JSON 须原生通过 Biome 校验（零膨胀、零格式漂移）
        with tempfile.TemporaryDirectory() as td:
            exported_paths: list[Path] = []
            for pname in ("v2-lite", "v2-full", "v2-debug"):
                out_json = Path(td) / f"{pname}.json"
                argv = [
                    "--profile",
                    str(self.profiles_dir / f"{pname}.toml"),
                    "--export-bundle",
                    str(out_json),
                ]
                if pname == "v2-full":
                    argv.append("--xres-silent-pack")
                rc = build_patch.main(argv)
                self.assertEqual(rc, 0)
                exported_paths.append(out_json)

            loaded = json.loads((Path(td) / "v2-full.json").read_text(encoding="utf-8"))
            self.assertEqual(loaded["profileId"], "v2-full")
            self.assertTrue(loaded["enableXresSilentPack"])
            for chunk in loaded["patches"]:
                self.assertNotIn("expectBytes", chunk)
                self.assertNotIn("patchBytes", chunk)

            biome_bin = REPO_ROOT / "node_modules" / ".bin" / ("biome.exe" if sys.platform == "win32" else "biome")
            if biome_bin.is_file():
                proc = subprocess.run(
                    [
                        str(biome_bin),
                        "check",
                        "--error-on-warnings",
                        "--config-path",
                        str(REPO_ROOT),
                        *(str(p) for p in exported_paths),
                    ],
                    cwd=REPO_ROOT,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(
                    proc.returncode,
                    0,
                    f"build_patch.py 导出的 bundle JSON 未原生满足 biome check：\nstdout={proc.stdout}\nstderr={proc.stderr}",
                )


class TestUpstreamChecksAndDiff(unittest.TestCase):
    def setUp(self) -> None:
        self.manifest_path = REPO_ROOT / "firmware" / "baselines" / "manifest.json"
        self.manifest = manifest_loader.load_manifest(self.manifest_path)

    def _make_clean_xcod(self) -> bytes:
        buf = bytearray(fot_tool.CODE_SIZE)
        for anchor in self.manifest.patch_anchors:
            buf[anchor.xcod_offset : anchor.xcod_offset + len(anchor.stock_bytes)] = anchor.stock_bytes
        return bytes(buf)

    def test_diff_fot_blocks_bootloader_and_boot_header(self) -> None:
        xcod = self._make_clean_xcod()
        base_fot = build_synthetic_fot(xcod=xcod)
        changed_loader = bytearray(3072)
        changed_loader[16] = 0x42
        loader_fot = build_synthetic_fot(xcod=xcod, boot_loader=bytes(changed_loader))
        hdr_fot = build_synthetic_fot(xcod=xcod, boot_header_extra=b"\x01")
        rtable_fot = build_synthetic_fot(xcod=xcod, region_flags_override=1)

        with tempfile.TemporaryDirectory() as td:
            p_base = Path(td) / "base.fot"
            p_loader = Path(td) / "loader.fot"
            p_hdr = Path(td) / "hdr.fot"
            p_rtable = Path(td) / "rtable.fot"
            p_base.write_bytes(base_fot)
            p_loader.write_bytes(loader_fot)
            p_hdr.write_bytes(hdr_fot)
            p_rtable.write_bytes(rtable_fot)

            self.assertEqual(upstream.cmd_diff_fot(self.manifest_path, p_base, p_base), 0)
            self.assertEqual(upstream.cmd_diff_fot(self.manifest_path, p_base, p_loader), 20)
            self.assertEqual(upstream.cmd_diff_fot(self.manifest_path, p_base, p_hdr), 20)
            # region_table 布局变更（flags != 0）必须由 cmd_diff_fot 优雅捕获并返回高危阻断退出码 20
            err_buf = io.StringIO()
            with redirect_stderr(err_buf):
                self.assertEqual(upstream.cmd_diff_fot(self.manifest_path, p_base, p_rtable), 20)
            self.assertIn("region_table(layout)", err_buf.getvalue())
            with self.assertRaises(ValueError):
                fot_tool.parse_fot(rtable_fot)
            fa = fot_tool.parse_fot(base_fot)
            mutated = bytearray(fa.region_table)
            mutated[8] = 0x01
            delta, _ = fot_tool.diff_spans(
                upstream._mask_region_table_crcs(fa.region_table),
                upstream._mask_region_table_crcs(bytes(mutated)),
            )
            self.assertEqual(delta, 1)

    def test_diff_fot_detects_cave_collision_and_anchor_drift(self) -> None:
        xcod = self._make_clean_xcod()
        base_fot = build_synthetic_fot(xcod=xcod)

        dirty_m4 = bytearray(xcod)
        dirty_m4[0x01EFE0] = 0x55  # 位于修正后的 M4 (0x01EE80..0x01EFEB) 内部
        m4_fot = build_synthetic_fot(xcod=bytes(dirty_m4))

        drifted = bytearray(xcod)
        drifted[0x01B6B6] ^= 0x01  # ota_wdt_delay_250ms 锚点
        drifted_fot = build_synthetic_fot(xcod=bytes(drifted))

        drifted_rst = bytearray(xcod)
        drifted_rst[0x01B6CA] ^= 0x01  # ota_wdt_hard_reset 锚点
        drifted_rst_fot = build_synthetic_fot(xcod=bytes(drifted_rst))

        with tempfile.TemporaryDirectory() as td:
            p_base = Path(td) / "base.fot"
            p_m4 = Path(td) / "m4.fot"
            p_drift = Path(td) / "drift.fot"
            p_drift_rst = Path(td) / "drift_rst.fot"
            p_base.write_bytes(base_fot)
            p_m4.write_bytes(m4_fot)
            p_drift.write_bytes(drifted_fot)
            p_drift_rst.write_bytes(drifted_rst_fot)

            self.assertEqual(upstream.cmd_diff_fot(self.manifest_path, p_base, p_m4), 1)
            self.assertEqual(upstream.cmd_diff_fot(self.manifest_path, p_base, p_drift), 1)
            self.assertEqual(upstream.cmd_diff_fot(self.manifest_path, p_base, p_drift_rst), 1)

    def test_fetch_catalog_empty_list_not_false_green(self) -> None:
        def fake_empty(_url: str, timeout: int = 15):
            return {"data": []}

        with mock.patch.object(upstream, "fetch_json", side_effect=fake_empty):
            rc = upstream.cmd_fetch_catalog(self.manifest_path, timeout=5)
        self.assertEqual(rc, upstream.EXIT_NETWORK_OR_SCHEMA)

    def test_fetch_catalog_all_endpoints_new_and_replaced(self) -> None:
        mf = self.manifest
        known_ota = [
            {
                "uuid": item.uuid,
                "version": item.version,
                "name": item.catalog_name,
                "file": item.remote_file,
                "productUuid": mf.product_uuid,
            }
            for item in mf.firmware_versions
        ]
        known_ota += [
            {
                "uuid": item.uuid,
                "version": item.version,
                "name": item.catalog_name,
                "file": item.remote_file,
                "productUuid": mf.product_uuid,
            }
            for item in mf.rejected_entries
        ]
        products = [{"uuid": mf.product_uuid, "freqResponse": "freq-response-file/uWXLfdybbi00Q90ZTYmDL.txt"}]

        def make_fetcher(ota_list: list[dict]):
            def _fetch(url: str, timeout: int = 15):
                if url.endswith("products/all"):
                    return {"data": products}
                if url.endswith("ota-configs/all"):
                    return {"data": ota_list}
                return {"data": []}
            return _fetch

        # 全部一致 -> 0
        with mock.patch.object(upstream, "fetch_json", side_effect=make_fetcher(known_ota)):
            self.assertEqual(upstream.cmd_fetch_catalog(self.manifest_path, timeout=5), 0)

        # 新版本（模拟线上真实全零 parentUuid 仅靠 name 匹配 MM3A）+ 过滤非 MM3A 产品 -> 10
        ota_with_new = [
            {
                "uuid": item["uuid"],
                "version": item["version"],
                "name": item["name"],
                "file": item["file"],
                "parentUuid": upstream.ZERO_UUID,
                "desc": "",
                "status": 1,
            }
            for item in known_ota
        ] + [
            {
                "uuid": "00000000-0000-0000-0000-000000000099",
                "version": "1.9.0",
                "name": "EDGE2",
                "file": "ota-config-file/other-product.fot",
                "parentUuid": upstream.ZERO_UUID,
                "desc": "other model",
                "status": 1,
            },
            {
                "uuid": "00000000-0000-0000-0000-000000000001",
                "version": "1.2.6",
                "name": "MM3A 1.2.6",
                "file": "ota-config-file/new.fot",
                "parentUuid": upstream.ZERO_UUID,
                "desc": "1. fix minor bug",
                "status": 1,
            },
        ]
        with tempfile.TemporaryDirectory() as td:
            json_path = Path(td) / "report.json"
            with mock.patch.object(upstream, "fetch_json", side_effect=make_fetcher(ota_with_new)):
                rc = upstream.cmd_fetch_catalog(self.manifest_path, timeout=5, json_out=json_path)
            self.assertEqual(rc, 10)
            rep = json.loads(json_path.read_text(encoding="utf-8"))
            self.assertEqual(rep["status"], "update_detected")
            self.assertEqual(rep["exitCode"], 10)
            self.assertIsNone(rep["errorKind"])
            self.assertEqual(rep["baselineVersion"], mf.current_patch_baseline)
            self.assertTrue(rep["checkedAt"].endswith("Z"))
            self.assertEqual(rep["catalogStats"]["nonMm3aFiltered"], 1)
            self.assertEqual(rep["catalogStats"]["knownBaseline"], len(mf.firmware_versions))
            self.assertEqual(len(rep["rejectedE10"]), 1)
            self.assertEqual(rep["rejectedE10"][0]["version"], "1.2.2")
            self.assertEqual(len(rep["newReleases"]), 1)
            self.assertEqual(rep["newReleases"][0]["version"], "1.2.6")
            self.assertTrue(rep["newReleases"][0]["e10Passed"])
            self.assertEqual(rep["replacedEntries"], [])
            self.assertEqual(rep["endpointErrors"], [])

        # 原地替换 remoteFile -> 10
        ota_replaced = copy.deepcopy(known_ota)
        ota_replaced[0]["file"] = "ota-config-file/replaced.fot"
        with mock.patch.object(upstream, "fetch_json", side_effect=make_fetcher(ota_replaced)):
            self.assertEqual(upstream.cmd_fetch_catalog(self.manifest_path, timeout=5), 10)

    def test_fetch_catalog_envelope_code_error_and_json_out(self) -> None:
        def fake_nonzero_code(url: str, timeout: int = 15):
            if "products/all" in url:
                return {"code": 500, "desc": "boom", "data": []}
            return {"code": 0, "data": []}

        with tempfile.TemporaryDirectory() as td:
            json_path = Path(td) / "err.json"
            with mock.patch.object(upstream, "fetch_json", side_effect=fake_nonzero_code):
                rc = upstream.cmd_fetch_catalog(self.manifest_path, timeout=5, json_out=json_path)
            self.assertEqual(rc, upstream.EXIT_NETWORK_OR_SCHEMA)
            rep = json.loads(json_path.read_text(encoding="utf-8"))
            self.assertEqual(rep["status"], "error")
            self.assertEqual(rep["exitCode"], 2)
            self.assertEqual(rep["errorKind"], upstream.ERROR_KIND_SCHEMA)
            self.assertTrue(any(e["fatal"] and e["endpoint"] == "products" for e in rep["endpointErrors"]))

    def test_fetch_catalog_aux_http_400_non_fatal_and_waf_html_classification(self) -> None:
        mf = self.manifest
        known_ota = [
            {
                "uuid": item.uuid,
                "version": item.version,
                "name": item.catalog_name,
                "file": item.remote_file,
                "parentUuid": upstream.ZERO_UUID,
            }
            for item in (*mf.firmware_versions, *mf.rejected_entries)
        ]
        products = [{"uuid": mf.product_uuid, "freqResponse": "freq-response-file/uWXLfdybbi00Q90ZTYmDL.txt"}]

        def aux_400_fetcher(url: str, timeout: int = 15, **_kwargs):
            if "products/all" in url:
                return {"code": 0, "data": products}
            if "ota-configs/all" in url:
                return {"code": 0, "data": known_ota}
            if "ota-config-equalizers" in url or "ota-config-voices" in url:
                raise upstream.UpstreamFetchError(
                    upstream.ERROR_KIND_SCHEMA, "HTTP 400: Bad Request", http_status=400, attempts=1
                )
            return {"code": 0, "data": []}

        with tempfile.TemporaryDirectory() as td:
            out_path = Path(td) / "aux_warn.json"
            with mock.patch.object(upstream, "fetch_json", side_effect=aux_400_fetcher):
                rc = upstream.cmd_fetch_catalog(self.manifest_path, timeout=5, json_out=out_path)
            self.assertEqual(rc, upstream.EXIT_OK)
            rep = json.loads(out_path.read_text(encoding="utf-8"))
            self.assertEqual(rep["status"], "ok")
            self.assertEqual(rep["catalogStats"]["endpointsFailedAux"], 2)
            self.assertEqual(rep["auxiliarySummary"]["otaConfigEqualizers"]["errorKind"], "auxiliary_bad_request")

        def waf_fetcher(url: str, timeout: int = 15, **_kwargs):
            raise upstream.UpstreamFetchError(
                upstream.ERROR_KIND_WAF_HTML,
                "响应疑似 WAF/CDN HTML 拦截页面",
                http_status=200,
                attempts=1,
            )

        with tempfile.TemporaryDirectory() as td:
            out_path = Path(td) / "waf.json"
            with mock.patch.object(upstream, "fetch_json", side_effect=waf_fetcher):
                rc = upstream.cmd_fetch_catalog(self.manifest_path, timeout=5, json_out=out_path)
            self.assertEqual(rc, upstream.EXIT_NETWORK_OR_SCHEMA)
            rep = json.loads(out_path.read_text(encoding="utf-8"))
            self.assertEqual(rep["errorKind"], upstream.ERROR_KIND_WAF_HTML)

    def test_fetch_json_retries_transient_503_and_network_error(self) -> None:
        import urllib.error

        sleeps: list[float] = []
        calls = 0

        class FakeResp:
            status = 200
            headers = {"Content-Type": "application/json"}

            def read(self, size: int = -1) -> bytes:
                data = json.dumps({"code": 0, "data": [{"uuid": "ok"}]}).encode("utf-8")
                return data if size < 0 else data[:size]

            def __enter__(self):
                return self

            def __exit__(self, *_args):
                return False

        def flaky_urlopen(_req, timeout=25):
            nonlocal calls
            calls += 1
            if calls == 1:
                raise urllib.error.HTTPError(
                    url="https://example.invalid/api",
                    code=503,
                    msg="Service Unavailable",
                    hdrs={},  # type: ignore[arg-type]
                    fp=None,
                )
            if calls == 2:
                raise urllib.error.URLError("temporary reset")
            return FakeResp()

        with mock.patch.object(upstream.urllib.request, "urlopen", side_effect=flaky_urlopen):
            payload = upstream.fetch_json(
                "https://example.invalid/api",
                timeout=25,
                retries=3,
                backoff_sec=3.0,
                sleep_fn=sleeps.append,
            )
        self.assertEqual(calls, 3)
        self.assertEqual(sleeps, [3.0, 6.0])
        self.assertEqual(payload, {"code": 0, "data": [{"uuid": "ok"}]})

        # HTML WAF 响应应立即分类为 waf_or_html_block，不与 JSON schema 错误混淆
        class FakeHtmlResp:
            status = 200
            headers = {"Content-Type": "text/html; charset=utf-8"}

            def read(self, size: int = -1) -> bytes:
                data = b"<!doctype html><html><script>acw_sc__v2='x'</script></html>"
                return data if size < 0 else data[:size]

            def __enter__(self):
                return self

            def __exit__(self, *_args):
                return False

        with mock.patch.object(upstream.urllib.request, "urlopen", return_value=FakeHtmlResp()):
            with self.assertRaises(upstream.UpstreamFetchError) as ctx:
                upstream.fetch_json("https://example.invalid/api", retries=3, sleep_fn=sleeps.append)
        self.assertEqual(ctx.exception.error_kind, upstream.ERROR_KIND_WAF_HTML)

    def test_fetch_json_rejects_oversized_response_and_accepts_code_200(self) -> None:
        class OversizedResp:
            status = 200
            headers = {"Content-Type": "application/json"}

            def read(self, size: int = -1) -> bytes:
                return b"x" * (size if size > 0 else upstream.MAX_RESPONSE_BYTES + 1)

            def __enter__(self):
                return self

            def __exit__(self, *_args):
                return False

        with mock.patch.object(upstream.urllib.request, "urlopen", return_value=OversizedResp()):
            with self.assertRaises(upstream.UpstreamFetchError) as ctx:
                upstream.fetch_json("https://example.invalid/api", retries=1)
        self.assertEqual(ctx.exception.error_kind, upstream.ERROR_KIND_SCHEMA)
        self.assertIn("安全上限", ctx.exception.message)

        # 对齐 Rust 端：code == 200 视为成功业务码
        items = upstream.extract_items({"code": 200, "data": [{"uuid": "ok"}]}, endpoint_name="products")
        self.assertEqual(items, [{"uuid": "ok"}])

    def test_fetch_catalog_null_fields_sorting_and_e10_separation(self) -> None:
        mf = self.manifest
        known_ota = [
            {
                "uuid": item.uuid,
                "version": item.version,
                "name": item.catalog_name,
                "file": item.remote_file,
                "productUuid": mf.product_uuid,
            }
            for item in (*mf.firmware_versions, *mf.rejected_entries)
        ]
        products = [{"uuid": mf.product_uuid, "freqResponse": "freq-response-file/uWXLfdybbi00Q90ZTYmDL.txt"}]

        ota_null_and_blocked = [
            *known_ota,
            {
                "uuid": None,
                "version": None,
                "name": None,
                "file": "ota-config-file/other.fot",
                "parentUuid": upstream.ZERO_UUID,
            },
            {
                "uuid": "uuid-bad-new",
                "version": "1.9.9",
                "name": "MM3A bad bin",
                "file": "ota-config-file/bad.bin",
                "parentUuid": upstream.ZERO_UUID,
                "desc": None,
            },
        ]

        def make_fetcher(ota_list: list[dict]):
            def _fetch(url: str, timeout: int = 15):
                if url.endswith("products/all"):
                    return {"code": 200, "data": products}
                if url.endswith("ota-configs/all"):
                    return {"code": 200, "data": ota_list}
                return {"code": 200, "data": []}
            return _fetch

        # 仅未收录且被 E-10 拦截的条目：进入 newRejectedE10，不混入 newReleases，且退出码为 10
        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "blocked.json"
            with mock.patch.object(upstream, "fetch_json", side_effect=make_fetcher(ota_null_and_blocked)):
                rc = upstream.cmd_fetch_catalog(self.manifest_path, timeout=5, json_out=out)
            self.assertEqual(rc, upstream.EXIT_UPSTREAM_UPDATE)
            rep = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(rep["newReleases"], [])
            self.assertEqual(len(rep["newRejectedE10"]), 1)
            self.assertEqual(rep["newRejectedE10"][0]["uuid"], "uuid-bad-new")
            self.assertEqual(rep["newRejectedE10"][0]["desc"], "")
            self.assertEqual(rep["catalogStats"]["newReleases"], 0)
            self.assertEqual(rep["catalogStats"]["newRejectedE10"], 1)

        # 上游乱序输入必须输出完全一致的有序数组
        rel_a = {
            "uuid": "uuid-a",
            "version": "1.2.6",
            "name": "MM3A 1.2.6",
            "file": "ota-config-file/a.fot",
            "parentUuid": upstream.ZERO_UUID,
        }
        rel_b = {
            "uuid": "uuid-b",
            "version": "1.2.7",
            "name": "MM3A 1.2.7",
            "file": "ota-config-file/b.fot",
            "parentUuid": upstream.ZERO_UUID,
        }
        with tempfile.TemporaryDirectory() as td:
            out1 = Path(td) / "r1.json"
            out2 = Path(td) / "r2.json"
            with mock.patch.object(upstream, "fetch_json", side_effect=make_fetcher([*known_ota, rel_b, rel_a])):
                upstream.cmd_fetch_catalog(self.manifest_path, timeout=5, json_out=out1)
            with mock.patch.object(upstream, "fetch_json", side_effect=make_fetcher([*known_ota, rel_a, rel_b])):
                upstream.cmd_fetch_catalog(self.manifest_path, timeout=5, json_out=out2)
            r1 = json.loads(out1.read_text(encoding="utf-8"))
            r2 = json.loads(out2.read_text(encoding="utf-8"))
            self.assertEqual(r1["newReleases"], r2["newReleases"])
            self.assertEqual([x["uuid"] for x in r1["newReleases"]], ["uuid-a", "uuid-b"])

    def test_check_local_empty_dir_and_strict(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            self.assertEqual(upstream.cmd_check_local(self.manifest_path, td, strict=False), 0)
            self.assertEqual(upstream.cmd_check_local(self.manifest_path, td, strict=True), 1)

            # 参考资产 SHA-256 错误必须失败
            bad_ref = Path(td) / "MM3A-freq-response.txt"
            bad_ref.write_text("tampered", encoding="utf-8")
            self.assertEqual(upstream.cmd_check_local(self.manifest_path, td, strict=False), 1)

    def test_unicorn_require_firmware_fails_when_missing(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            rc = unicorn_verify.main(["--firmware-dir", td, "--require-firmware"])
            self.assertEqual(rc, 1)

    def test_biquad_pole_and_time_domain_probe_sensitivity(self) -> None:
        from unicorn_verify.peq18_biquad import (
            _assert_biquad_stable,
            _biquad_max_pole_radius,
            _simulate_biquad_cascade,
        )

        # 红灯探针灵敏度：原厂 1.2.5 对 0xFF 输出 [0x7FFFFFFF; 5] 必须检出极点 > 16 且 5 采样爆轨
        red_words = (0x7FFFFFFF, 0x7FFFFFFF, 0x7FFFFFFF, 0x7FFFFFFF, 0x7FFFFFFF)
        self.assertGreater(_biquad_max_pole_radius(red_words), 16.0)
        with self.assertRaises(AssertionError):
            _assert_biquad_stable(red_words, "red-probe")
        imp = [10.0 ** (-60.0 / 20.0)] + [0.0] * 15
        y_red = _simulate_biquad_cascade([red_words], imp)
        self.assertGreater(max(abs(v) for v in y_red[:5]), 1.0)

        # 绿灯探针：精确单位直通 [0x08000000, 0, 0, 0, 0] 极点为 0 且 4,096 采样点精确无失真直通
        unity_words = (0x08000000, 0, 0, 0, 0)
        self.assertEqual(_biquad_max_pole_radius(unity_words), 0.0)
        self.assertEqual(_assert_biquad_stable(unity_words, "unity-probe"), 0.0)
        imp_4096 = [10.0 ** (-60.0 / 20.0)] + [0.0] * 4095
        y_unity = _simulate_biquad_cascade([unity_words] * 18, imp_4096)
        self.assertAlmostEqual(y_unity[0], imp_4096[0], places=12)
        self.assertEqual(max(abs(v) for v in y_unity[1:]), 0.0)

    def test_ram_reloc_vma_dual_window_and_cache_key_and_dup_xres(self) -> None:
        # M-4: 低窗口 (0x00014C00..0x00017FFF, 含 R2) 与高窗口 (0x00024000..0x0002BBFF, 含 R0/R1) 双向精确映射
        self.assertEqual(build_patch._vma_to_xcod_offset(0x00014C00), 0x000000)
        self.assertEqual(build_patch._vma_to_xcod_offset(0x00017FB4), 0x0033B4)
        self.assertEqual(build_patch._vma_to_xcod_offset(0x00017FFF), 0x0033FF)
        self.assertEqual(build_patch._vma_to_xcod_offset(0x00024000), 0x003400)
        self.assertEqual(build_patch._vma_to_xcod_offset(0x0002BB90), 0x00AF90)
        self.assertEqual(build_patch._vma_to_xcod_offset(0x10019A14), 0x019A14)
        self.assertEqual(build_patch._xcod_offset_to_runtime_va(0x0033B4), 0x00017FB4)
        self.assertEqual(build_patch._xcod_offset_to_runtime_va(0x00AF90), 0x0002BB90)
        self.assertEqual(build_patch._xcod_offset_to_runtime_va(0x019A14), 0x10019A14)
        for bad_vma in (0x00014BFF, 0x00018000, 0x00023FFF, 0x0002BC00):
            with self.assertRaises(ValueError):
                build_patch._vma_to_xcod_offset(bad_vma)

        # L-4: 缓存键必须覆盖 build_patch.py 与 manifest_loader.py
        prof = build_patch.load_profile(
            Path("firmware/patches/profiles/v2-lite.toml"), self.manifest
        )
        orig_sha = build_patch._file_sha256
        loader_path = Path(manifest_loader.__file__).resolve()
        key_a = build_patch._compute_asm_cache_key(prof, self.manifest, "clang", "ld.lld")
        with mock.patch.object(
            build_patch,
            "_file_sha256",
            side_effect=lambda p: "0" * 64 if p.resolve() == loader_path else orig_sha(p),
        ):
            key_b = build_patch._compute_asm_cache_key(prof, self.manifest, "clang", "ld.lld")
        self.assertNotEqual(key_a, key_b)

        # M-2: Python parse_xres 与 Rust 同步拒绝重复目录项名称
        bad_xres = bytearray(fot_tool.XRES_SIZE)
        bad_xres[:4] = fot_tool.XRES_MAGIC
        struct.pack_into("<I", bad_xres, fot_tool.XRES_ENTRY_COUNT_OFFSET, 2)
        for idx in range(2):
            off = fot_tool.XRES_DIR_HEADER_SIZE + idx * fot_tool.XRES_ENTRY_SIZE
            bad_xres[off : off + 7] = b"dup.bin"
            struct.pack_into("<II", bad_xres, off + fot_tool.XRES_ENTRY_NAME_LEN, fot_tool.XRES_BASE_ADDR + 0x1000, 16)
        with self.assertRaises(ValueError):
            fot_tool.parse_xres(bytes(bad_xres))


if __name__ == "__main__":
    unittest.main()
