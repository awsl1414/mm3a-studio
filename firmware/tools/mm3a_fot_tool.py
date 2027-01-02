#!/usr/bin/env python3
"""MOONDROP MM3A Bluetrum .fot 容器与 XRES.bin 工具集（纯 Python 3 标准库）。

子命令：
  inspect <fot>
  unpack <fot> <out_dir> [--force]
  repack <stock_fot> <new_xcod> [--xres <new_xres>] <out_fot>
  diff <fot_a> <fot_b>
  list-xres <xres_bin_or_fot>
"""
from __future__ import annotations

import argparse
from binascii import crc_hqx
from dataclasses import dataclass
import hashlib
from pathlib import Path
import signal
import struct
import sys

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import manifest_loader  # noqa: E402
from manifest_loader import (  # noqa: E402
    FOT_BLOCK_SIZE,
    V2_NVRAM_CRC8_POLY,
    V2_NVRAM_CRC_OFFSET,
    V2_NVRAM_EXT_MAGIC,
    V2_NVRAM_MAGIC,
    V2_NVRAM_SIZE,
    XCOD_PAYLOAD_SIZE,
    XCOD_XIP_BASE_VA,
)

MANIFEST = manifest_loader.load_manifest()

FOT_SIZE = MANIFEST.expected_fot_size_bytes  # 857,088 B = 1,674 x 512 B 块
FOT_MAGIC = MANIFEST.fot_magic  # b"FOT\x00"
BOOT_TAG = MANIFEST.boot_tag.encode("ascii")  # b"QUEN"
QUALCOMM_APPUHDR5_MAGIC = b"APPUHDR5"
FOT_ROM_PRODUCT_ID_OFFSET = 0x20
FOT_INFO_CRC_OFFSET = 0x38
FOT_HEADER_CRC_OFFSET = 0xFE
FOT_CRC_KEY_MULTIPLIER = 0x10001
FOT_TAG_HIGH_BIT = 0x80

CODE_HEADER = 0x00200
CODE_HEADER_SIZE = 0x00A00
CODE_START = 0x00C00
CODE_SIZE = XCOD_PAYLOAD_SIZE
CODE_FLASH_ADDR = 0x002000
CODE_KEY = 0xCFD86F58

XRES_HEADER = 0x98A00
XRES_HEADER_SIZE = 0x00400
XRES_START = 0x98E00
XRES_SIZE = 0x36E00
XRES_FLASH_ADDR = 0x09A800
XRES_KEY = 0x00000000
XRES_BASE_ADDR = 0x11000000
XRES_DIR_HEADER_SIZE = 0x20
XRES_ENTRY_COUNT_OFFSET = 0x1C
XRES_EXPECTED_ENTRY_COUNT = 163
XRES_ENTRY_SIZE = 32
XRES_ENTRY_NAME_LEN = 24
XRES_ENTRY_SIZE_OFFSET = 28
XRES_MAGIC_PREVIEW_LEN = 8

MIRROR_OFFSET = 0xD0200
BOOT_OFFSET = 0xD0400
BOOT_SIZE = 0x01000
BOOT_HEADER_SIZE = 64
BOOT_HEADER_CRC_OFFSET = 62
BOOT_HDR_TAG_OFFSET = 4
BOOT_HDR_CODE_OFF_OFFSET = 20
BOOT_HDR_CODE_SIZE_OFFSET = 24
BOOT_HDR_CRC_OFFSET = 28
BOOT_LOADER_OFFSET = 1024
BOOT_LOADER_SIZE = 3072
REGION_TABLE_OFFSET = 0x40
REGION_TABLE_SIZE = 0x40
REGION_TABLE_CRC_OFFSET = 0x80
REGION_ENTRY_SIZE = 16
REGION_ENTRY_CRC_OFFSET = 12
SECTION_HEADER_META_SIZE = 16
SECTION_HEADER_CRC_OFFSET = 14
INFO_BLOCK_OFFSET = 0x100
INFO_BLOCK_END = 0x23D
XRES_PAD_SIZE = MIRROR_OFFSET - (XRES_START + XRES_SIZE)  # 0x600（3 个对齐扇区）

BOOT_KEY = 0x474D564C  # "LVMG"
REGION_TABLE_KEY = 0x50504158  # "XAPP"
LFSR_POLY = 0xA3000000
ROM_PRODUCT_ID = MANIFEST.rom_product_id  # 0xC6A3A868
XRES_MAGIC = bytes(ord(c) | FOT_TAG_HIGH_BIT for c in "ENTR")  # C5 CE D4 D2

KNOWN_FOT_HASHES = MANIFEST.known_hashes()

# v2_cfg_t flags 位定义与默认/合法枚举边界（flags 位定义源自 manifest.json nvramLayout.flagBits）。
V2_CFG_FLAG_LR_REVERSE = 1 << 0
V2_CFG_FLAG_AUTO_SLEEP_ENABLED = 1 << 1
V2_CFG_FLAG_LED_CUSTOM_RGB_EN = 1 << 2
V2_CFG_FLAG_PROMPT_TONE_MUTED = 1 << 3
V2_CFG_FLAG_BOOT_SOURCE_OVERRIDE = 1 << 4
V2_CFG_FLAG_USB_KEEPALIVE_EN = 1 << 5
V2_CFG_FLAG_LED_VU_RHYTHM_EN = 1 << 6
V2_CFG_FLAG_LED_MODE_MASK = V2_CFG_FLAG_LED_CUSTOM_RGB_EN | V2_CFG_FLAG_LED_VU_RHYTHM_EN
V2_CFG_FLAG_VALID_MASK = 0x7F
V2_CFG_DEFAULT_RGB: tuple[int, int, int] = (10, 10, 10)
VALID_BOOT_SOURCES = frozenset({0, 1, 2, 3, 4, 0xFF})


def _build_lfsr_table() -> tuple[int, ...]:
    table = []
    for byte in range(256):
        val = byte
        for _ in range(8):
            val = (val >> 1) ^ (LFSR_POLY if (val & 1) else 0)
        table.append(val)
    return tuple(table)


LFSR_TABLE = _build_lfsr_table()


def crc16(data: bytes | bytearray | memoryview, init: int = 0xFFFF) -> int:
    return crc_hqx(data, init)


def crc8_smbus(
    data: bytes | bytearray | memoryview,
    poly: int | None = None,
    init: int | None = None,
) -> int:
    """计算 CRC-8/SMBUS（默认参数取自 manifest_loader / manifest.json nvramLayout.checksum）。"""
    p = V2_NVRAM_CRC8_POLY if poly is None else poly
    crc = MANIFEST.nvram_layout.crc_init if init is None else init
    for byte in data:
        crc ^= byte
        for _ in range(8):
            if crc & 0x80:
                crc = ((crc << 1) ^ p) & 0xFF
            else:
                crc = (crc << 1) & 0xFF
    return crc & 0xFF


@dataclass(frozen=True)
class V2Cfg:
    """统一固件 v2 NVRAM 配置结构 v2_cfg_t（Page 0 0xC0..0xCF，16 字节）。"""

    flags: int = 0
    sleep_timeout_sec: int = 0
    led_brightness: int = 0xFF
    custom_rgb: tuple[int, int, int] = V2_CFG_DEFAULT_RGB
    boot_default_source: int = 0xFF
    reserved: bytes = b"\x00\x00\x00\x00"
    magic: int = V2_NVRAM_MAGIC
    schema_ver: int = MANIFEST.nvram_layout.schema_ver


def encode_v2_cfg(cfg: V2Cfg) -> bytes:
    """编码 v2_cfg_t 为 16 字节小端镜像并附加末尾 CRC-8/SMBUS。"""
    nv = MANIFEST.nvram_layout
    if cfg.magic != V2_NVRAM_MAGIC:
        raise ValueError(
            f"v2_cfg_t magic 必须为 {V2_NVRAM_MAGIC:#06x}，实际为 {cfg.magic:#06x}"
        )
    if cfg.schema_ver != nv.schema_ver:
        raise ValueError(
            f"v2_cfg_t schema_ver 必须为 {nv.schema_ver}，实际为 {cfg.schema_ver}"
        )
    if not (0 <= cfg.flags <= 0xFF) or (cfg.flags & ~V2_CFG_FLAG_VALID_MASK):
        raise ValueError(f"v2_cfg_t flags 包含未定义位：{cfg.flags:#04x}")
    if (cfg.flags & V2_CFG_FLAG_LED_MODE_MASK) == V2_CFG_FLAG_LED_MODE_MASK:
        raise ValueError(
            f"v2_cfg_t flags 违反互斥不变式（CUSTOM_RGB 与 VU_RHYTHM 不可同时置位）：{cfg.flags:#04x}"
        )
    if not (0 <= cfg.sleep_timeout_sec <= 0xFFFF):
        raise ValueError(f"v2_cfg_t sleep_timeout_sec 越界：{cfg.sleep_timeout_sec}")
    if not (0 <= cfg.led_brightness <= 0xFF):
        raise ValueError(f"v2_cfg_t led_brightness 越界：{cfg.led_brightness}")
    if len(cfg.custom_rgb) != 3 or not all(0 <= c <= 0xFF for c in cfg.custom_rgb):
        raise ValueError(f"v2_cfg_t custom_rgb 非法：{cfg.custom_rgb!r}")
    if cfg.boot_default_source not in VALID_BOOT_SOURCES:
        raise ValueError(f"v2_cfg_t boot_default_source 非法：{cfg.boot_default_source:#04x}")
    if len(cfg.reserved) != 4:
        raise ValueError(f"v2_cfg_t reserved 必须为 4 字节，实际为 {len(cfg.reserved)}")

    r, g, b = cfg.custom_rgb
    payload = struct.pack(
        "<HBBHBBBBB4s",
        cfg.magic,
        cfg.schema_ver,
        cfg.flags,
        cfg.sleep_timeout_sec,
        cfg.led_brightness,
        r,
        g,
        b,
        cfg.boot_default_source,
        cfg.reserved,
    )
    assert len(payload) == V2_NVRAM_CRC_OFFSET
    checksum = crc8_smbus(payload)
    return payload + bytes((checksum,))


def decode_v2_cfg(data: bytes | bytearray | memoryview) -> V2Cfg:
    """严格解码并校验 16 字节 v2_cfg_t NVRAM 记录。"""
    raw = bytes(data)
    nv = MANIFEST.nvram_layout
    if len(raw) != V2_NVRAM_SIZE:
        raise ValueError(f"v2_cfg_t 长度必须为 {V2_NVRAM_SIZE} B，实际为 {len(raw)} B")
    stored_crc = raw[V2_NVRAM_CRC_OFFSET]
    calc_crc = crc8_smbus(raw[:V2_NVRAM_CRC_OFFSET])
    if stored_crc != calc_crc:
        raise ValueError(
            f"v2_cfg_t CRC-8/SMBUS 校验失败：存储值={stored_crc:#04x}，计算值={calc_crc:#04x}"
        )
    magic, schema_ver, flags, sleep_sec, led_bri, r, g, b, boot_src, reserved = struct.unpack(
        "<HBBHBBBBB4s", raw[:V2_NVRAM_CRC_OFFSET]
    )
    if magic != V2_NVRAM_MAGIC:
        raise ValueError(
            f"v2_cfg_t magic 不匹配：存储值={magic:#06x}，期望={V2_NVRAM_MAGIC:#06x}"
        )
    if schema_ver != nv.schema_ver:
        raise ValueError(
            f"v2_cfg_t schema_ver 不匹配：存储值={schema_ver}，期望={nv.schema_ver}"
        )
    if flags & ~V2_CFG_FLAG_VALID_MASK:
        raise ValueError(f"v2_cfg_t flags 包含未定义位：{flags:#04x}")
    if (flags & V2_CFG_FLAG_LED_MODE_MASK) == V2_CFG_FLAG_LED_MODE_MASK:
        raise ValueError(
            f"v2_cfg_t flags 违反互斥不变式（CUSTOM_RGB 与 VU_RHYTHM 不可同时置位）：{flags:#04x}"
        )
    if boot_src not in VALID_BOOT_SOURCES:
        raise ValueError(f"v2_cfg_t boot_default_source 非法：{boot_src:#04x}")
    return V2Cfg(
        flags=flags,
        sleep_timeout_sec=sleep_sec,
        led_brightness=led_bri,
        custom_rgb=(r, g, b),
        boot_default_source=boot_src,
        reserved=reserved,
        magic=magic,
        schema_ver=schema_ver,
    )


def verify_v2_cfg_bytes(data: bytes | bytearray | memoryview) -> bool:
    """无异常检查 16 B 数据是否为合法 v2_cfg_t 记录。"""
    try:
        decode_v2_cfg(data)
    except ValueError:
        return False
    return True


# v2_cfg_ext flags 与边界定义（Page 0 0xD0..0xDF，16 B，magic 0x4532 "2E"）。
V2_EXT_FLAG_MULTIPOINT_LABS = 1 << 0
V2_EXT_FLAG_BT_GAME_MODE = 1 << 1
V2_EXT_FLAG_VALID_MASK = 0x03
ACM_MAX_BALANCE_STEPS = 480


@dataclass(frozen=True)
class V2CfgExt:
    """统一固件 v2 扩展 NVRAM 配置结构 v2_cfg_ext（Page 0 0xD0..0xDF，16 字节）。"""

    ext_flags: int = 0
    left_trim_steps: int = 0
    right_trim_steps: int = 0
    reserved: bytes = b"\x00" * 7
    magic: int = V2_NVRAM_EXT_MAGIC
    schema_ver: int = MANIFEST.nvram_layout_ext.schema_ver


def encode_v2_cfg_ext(cfg: V2CfgExt) -> bytes:
    """编码 v2_cfg_ext 为 16 字节小端镜像并附加末尾 CRC-8/SMBUS。"""
    ext = MANIFEST.nvram_layout_ext
    if cfg.magic != V2_NVRAM_EXT_MAGIC:
        raise ValueError(
            f"v2_cfg_ext magic 必须为 {V2_NVRAM_EXT_MAGIC:#06x}，实际为 {cfg.magic:#06x}"
        )
    if cfg.schema_ver != ext.schema_ver:
        raise ValueError(
            f"v2_cfg_ext schema_ver 必须为 {ext.schema_ver}，实际为 {cfg.schema_ver}"
        )
    if not (0 <= cfg.ext_flags <= 0xFF) or (cfg.ext_flags & ~V2_EXT_FLAG_VALID_MASK):
        raise ValueError(f"v2_cfg_ext ext_flags 包含未定义位：{cfg.ext_flags:#04x}")
    if not (0 <= cfg.left_trim_steps <= ACM_MAX_BALANCE_STEPS):
        raise ValueError(f"v2_cfg_ext left_trim_steps 越界：{cfg.left_trim_steps}")
    if not (0 <= cfg.right_trim_steps <= ACM_MAX_BALANCE_STEPS):
        raise ValueError(f"v2_cfg_ext right_trim_steps 越界：{cfg.right_trim_steps}")
    if len(cfg.reserved) != 7:
        raise ValueError(f"v2_cfg_ext reserved 必须为 7 字节，实际为 {len(cfg.reserved)}")

    payload = struct.pack(
        "<HBBHH7s",
        cfg.magic,
        cfg.schema_ver,
        cfg.ext_flags,
        cfg.left_trim_steps,
        cfg.right_trim_steps,
        cfg.reserved,
    )
    assert len(payload) == V2_NVRAM_CRC_OFFSET
    checksum = crc8_smbus(payload)
    return payload + bytes((checksum,))


def decode_v2_cfg_ext(data: bytes | bytearray | memoryview) -> V2CfgExt:
    """严格解码并校验 16 字节 v2_cfg_ext NVRAM 记录。"""
    raw = bytes(data)
    ext = MANIFEST.nvram_layout_ext
    if len(raw) != V2_NVRAM_SIZE:
        raise ValueError(f"v2_cfg_ext 长度必须为 {V2_NVRAM_SIZE} B，实际为 {len(raw)} B")
    stored_crc = raw[V2_NVRAM_CRC_OFFSET]
    calc_crc = crc8_smbus(raw[:V2_NVRAM_CRC_OFFSET])
    if stored_crc != calc_crc:
        raise ValueError(
            f"v2_cfg_ext CRC-8/SMBUS 校验失败：存储值={stored_crc:#04x}，计算值={calc_crc:#04x}"
        )
    magic, schema_ver, ext_flags, left_trim, right_trim, reserved = struct.unpack(
        "<HBBHH7s", raw[:V2_NVRAM_CRC_OFFSET]
    )
    if magic != V2_NVRAM_EXT_MAGIC:
        raise ValueError(
            f"v2_cfg_ext magic 不匹配：存储值={magic:#06x}，期望={V2_NVRAM_EXT_MAGIC:#06x}"
        )
    if schema_ver != ext.schema_ver:
        raise ValueError(
            f"v2_cfg_ext schema_ver 不匹配：存储值={schema_ver}，期望={ext.schema_ver}"
        )
    if ext_flags & ~V2_EXT_FLAG_VALID_MASK:
        raise ValueError(f"v2_cfg_ext ext_flags 包含未定义位：{ext_flags:#04x}")
    if left_trim > ACM_MAX_BALANCE_STEPS or right_trim > ACM_MAX_BALANCE_STEPS:
        raise ValueError(
            f"v2_cfg_ext 平衡步数越界：left={left_trim}, right={right_trim}（上限 {ACM_MAX_BALANCE_STEPS}）"
        )
    return V2CfgExt(
        ext_flags=ext_flags,
        left_trim_steps=left_trim,
        right_trim_steps=right_trim,
        reserved=reserved,
        magic=magic,
        schema_ver=schema_ver,
    )


def verify_v2_cfg_ext_bytes(data: bytes | bytearray | memoryview) -> bool:
    """无异常检查 16 B 数据是否为合法 v2_cfg_ext 记录。"""
    try:
        decode_v2_cfg_ext(data)
    except ValueError:
        return False
    return True


def sha256_hex(data: bytes | bytearray | memoryview) -> str:
    return hashlib.sha256(data).hexdigest()


def lfsr_crypt(data: bytes | bytearray | memoryview, key: int) -> bytes:
    """Bluetrum 对称按字节 LFSR 流密码（多项式 LFSR_POLY）。"""
    out = bytearray(data)
    state = key & 0xFFFFFFFF
    table = LFSR_TABLE
    for i in range(len(out)):
        low = state & 0xFF
        out[i] ^= low
        state = (state >> 8) ^ table[low]
    return bytes(out)


@dataclass(frozen=True)
class RegionDesc:
    name: str
    flash_addr: int
    size: int
    flags: int
    agg_crc: int
    index: int
    kind: int


@dataclass(frozen=True)
class FotImage:
    raw: bytes
    fot_sha256: str
    info_block: bytes
    boot_page: bytes
    boot_header: bytes
    boot_loader: bytes
    region_table: bytes
    regions: tuple[RegionDesc, RegionDesc]
    xcod: bytes
    xres: bytes
    xres_padded: bytes
    rom_product_id: int


@dataclass(frozen=True)
class XresEntry:
    index: int
    name: str
    flash_addr: int
    offset: int
    size: int
    magic: bytes


def decode_region_table(boot_page: bytes) -> bytes:
    table_crc = struct.unpack_from("<H", boot_page, REGION_TABLE_CRC_OFFSET)[0]
    key = REGION_TABLE_KEY ^ (FOT_CRC_KEY_MULTIPLIER * table_crc)
    table = lfsr_crypt(
        boot_page[REGION_TABLE_OFFSET : REGION_TABLE_OFFSET + REGION_TABLE_SIZE], key
    )
    if crc16(table) != table_crc:
        raise ValueError(
            f"region_table CRC 校验失败：存储值={table_crc:#06x}，计算值={crc16(table):#06x}"
        )
    return table


def parse_fot(container: bytes) -> FotImage:
    """校验 MM3A .fot 容器内的全部头、镜像备份、ROM Product ID、LFSR 扇区与 CRC。"""
    if container.startswith(QUALCOMM_APPUHDR5_MAGIC):
        raise ValueError(
            f"已拒绝误标的 Qualcomm APPUHDR5 镜像（{len(container)} B；勘误 E-10：非 Bluetrum MM3A .fot）"
        )
    if len(container) != FOT_SIZE:
        raise ValueError(f".fot 大小异常：{len(container)} 字节（必须为 {FOT_SIZE}）")
    if container[: len(FOT_MAGIC)] != FOT_MAGIC:
        raise ValueError(
            f"无效的 FOT 魔数：{container[: len(FOT_MAGIC)]!r}（期望 {FOT_MAGIC!r}）"
        )

    rom_product_id = struct.unpack_from("<I", container, FOT_ROM_PRODUCT_ID_OFFSET)[0]
    if rom_product_id != ROM_PRODUCT_ID:
        raise ValueError(
            f"非预期的 ROM Product ID：{rom_product_id:#010x}（期望 {ROM_PRODUCT_ID:#010x}）"
        )

    if container[:FOT_BLOCK_SIZE] != container[MIRROR_OFFSET:BOOT_OFFSET]:
        raise ValueError("FOT 头（0x000..0x1FF）与镜像备份（0xD0200..0xD03FF）不一致")

    hdr_crc_stored = struct.unpack_from("<H", container, FOT_HEADER_CRC_OFFSET)[0]
    hdr_crc_calc = crc16(container[:FOT_HEADER_CRC_OFFSET])
    if hdr_crc_stored != hdr_crc_calc:
        raise ValueError(f"FOT 头 CRC 校验失败：存储值={hdr_crc_stored:#06x}，计算值={hdr_crc_calc:#06x}")

    boot_page = container[BOOT_OFFSET : BOOT_OFFSET + BOOT_SIZE]
    expected_crcs = (
        crc16(boot_page[:FOT_BLOCK_SIZE]),
        crc16(boot_page[FOT_BLOCK_SIZE : FOT_BLOCK_SIZE * 2]),
        crc16(container[CODE_HEADER:MIRROR_OFFSET]),
        crc16(boot_page),
    )
    stored_crcs = struct.unpack_from("<4H", container, FOT_INFO_CRC_OFFSET)
    if stored_crcs != expected_crcs:
        raise ValueError(f"INFO 四元 CRC 校验失败：存储值={stored_crcs}，计算值={expected_crcs}")

    boot_header = lfsr_crypt(boot_page[:BOOT_HEADER_SIZE], BOOT_KEY)
    tag_slice = boot_header[BOOT_HDR_TAG_OFFSET : BOOT_HDR_TAG_OFFSET + len(BOOT_TAG)]
    if tag_slice != BOOT_TAG:
        raise ValueError(f"非预期的 Boot Header 构建标记：{tag_slice!r}（期望 {BOOT_TAG!r}）")
    bh_crc_stored = struct.unpack_from("<H", boot_header, BOOT_HEADER_CRC_OFFSET)[0]
    if crc16(boot_header[:BOOT_HEADER_CRC_OFFSET]) != bh_crc_stored:
        raise ValueError("Boot Header CRC 校验失败")

    code_off = struct.unpack_from("<I", boot_header, BOOT_HDR_CODE_OFF_OFFSET)[0]
    code_size = struct.unpack_from("<I", boot_header, BOOT_HDR_CODE_SIZE_OFFSET)[0]
    boot_crc = struct.unpack_from("<H", boot_header, BOOT_HDR_CRC_OFFSET)[0]
    if (code_off, code_size) != (BOOT_LOADER_OFFSET, BOOT_LOADER_SIZE):
        raise ValueError(f"非预期的引导布局：offset={code_off}，size={code_size}")

    loader = bytearray()
    for off in range(code_off, code_off + code_size, FOT_BLOCK_SIZE):
        sector_key = (
            BOOT_KEY ^ (FOT_CRC_KEY_MULTIPLIER * boot_crc) ^ (off // FOT_BLOCK_SIZE - 1)
        )
        loader.extend(lfsr_crypt(boot_page[off : off + FOT_BLOCK_SIZE], sector_key))
    if crc16(loader) != boot_crc:
        raise ValueError("Boot Loader CRC 校验失败")

    region_table = decode_region_table(boot_page)
    specs = (
        ("XCOD", CODE_FLASH_ADDR, CODE_SIZE, CODE_HEADER, CODE_HEADER_SIZE, CODE_KEY, CODE_SIZE),
        ("XRES", XRES_FLASH_ADDR, XRES_SIZE, XRES_HEADER, XRES_HEADER_SIZE, XRES_KEY, XRES_SIZE + XRES_PAD_SIZE),
    )

    regions: list[RegionDesc] = []
    decoded_sections: dict[str, bytes] = {}
    xres_padded = b""

    for idx, (name, flash_addr, length, hdr_off, hdr_size, key, padded_len) in enumerate(specs):
        r_addr, r_len, r_flags, r_crc, r_idx, r_kind = struct.unpack_from(
            "<IIIHBB", region_table, idx * REGION_ENTRY_SIZE
        )
        if (r_addr, r_len, r_flags, r_idx, r_kind) != (flash_addr, length, 0, idx, 1):
            raise ValueError(f"非预期的 region_table 表项 {idx}（{name}）：{(r_addr, r_len, r_flags, r_idx, r_kind)}")

        sec_hdr = container[hdr_off : hdr_off + SECTION_HEADER_META_SIZE]
        magic, h_size, s_size, first_crc_off, s_hdr_crc = struct.unpack("<4sIIHH", sec_hdr)
        expected_magic = bytes(ord(c) | FOT_TAG_HIGH_BIT for c in name)
        if (
            magic != expected_magic
            or h_size != hdr_size
            or s_size != length
            or first_crc_off != SECTION_HEADER_META_SIZE
            or crc16(sec_hdr[:SECTION_HEADER_CRC_OFFSET]) != s_hdr_crc
        ):
            raise ValueError(f"{name} 段头无效（偏移 {hdr_off:#x}）")

        data_start = hdr_off + h_size
        plain = bytearray()
        for sector_idx in range(padded_len // FOT_BLOCK_SIZE):
            sec_crc = struct.unpack_from(
                "<H", container, hdr_off + SECTION_HEADER_META_SIZE + 2 * sector_idx
            )[0]
            pos = data_start + sector_idx * FOT_BLOCK_SIZE
            sector = lfsr_crypt(container[pos : pos + FOT_BLOCK_SIZE], key ^ sec_crc)
            # 仅载荷扇区带按扇区 CRC；XRES 末尾 3 个 4 KiB 对齐扇区为零填充。
            if sector_idx * FOT_BLOCK_SIZE < length:
                calc_sec_crc = crc16(sector, sector_idx + 1)
                if calc_sec_crc != sec_crc:
                    raise ValueError(
                        f"{name} 扇区 {sector_idx} CRC 校验失败：存储值={sec_crc:#06x}，计算值={calc_sec_crc:#06x}"
                    )
            plain.extend(sector)

        agg_calc = crc16(plain)
        if agg_calc != r_crc:
            raise ValueError(f"{name} 聚合 CRC 校验失败：存储值={r_crc:#06x}，计算值={agg_calc:#06x}")

        regions.append(RegionDesc(name, r_addr, r_len, r_flags, r_crc, r_idx, r_kind))
        if name == "XRES":
            xres_padded = bytes(plain)
            decoded_sections[name] = bytes(plain[:length])
        else:
            decoded_sections[name] = bytes(plain)

    # Boot 页在 0x100..0x23C 携带 317 字节 INFO 参数块。
    info_block = boot_page[INFO_BLOCK_OFFSET:INFO_BLOCK_END]

    return FotImage(
        raw=container,
        fot_sha256=sha256_hex(container),
        info_block=info_block,
        boot_page=boot_page,
        boot_header=boot_header,
        boot_loader=bytes(loader),
        region_table=region_table,
        regions=(regions[0], regions[1]),
        xcod=decoded_sections["XCOD"],
        xres=decoded_sections["XRES"],
        xres_padded=xres_padded,
        rom_product_id=rom_product_id,
    )


def repack_fot(stock_fot: bytes, new_xcod: bytes, new_xres: bytes | None = None) -> bytes:
    """基于 stock_fot 替换 XCOD（可选替换 XRES）重建合法 MM3A .fot 容器并执行自检。"""
    parsed = parse_fot(stock_fot)
    if len(new_xcod) != CODE_SIZE:
        raise ValueError(f"new_xcod 必须精确等于 {CODE_SIZE} 字节（实际为 {len(new_xcod)}）")
    if new_xres is not None and len(new_xres) != XRES_SIZE:
        raise ValueError(f"new_xres 必须精确等于 {XRES_SIZE} 字节（实际为 {len(new_xres)}）")

    out = bytearray(stock_fot)

    # 重加密 XCOD 扇区并回写扇区 CRC 表。
    for i in range(CODE_SIZE // FOT_BLOCK_SIZE):
        sector = new_xcod[i * FOT_BLOCK_SIZE : (i + 1) * FOT_BLOCK_SIZE]
        sec_crc = crc16(sector, i + 1)
        struct.pack_into("<H", out, CODE_HEADER + SECTION_HEADER_META_SIZE + 2 * i, sec_crc)
        pos = CODE_START + i * FOT_BLOCK_SIZE
        out[pos : pos + FOT_BLOCK_SIZE] = lfsr_crypt(sector, CODE_KEY ^ sec_crc)

    # 若替换 XRES，重加密并保留末尾 3 个零填充对齐扇区。
    table = bytearray(parsed.region_table)
    struct.pack_into("<H", table, REGION_ENTRY_CRC_OFFSET, crc16(new_xcod))

    if new_xres is not None:
        for i in range(XRES_SIZE // FOT_BLOCK_SIZE):
            sector = new_xres[i * FOT_BLOCK_SIZE : (i + 1) * FOT_BLOCK_SIZE]
            sec_crc = crc16(sector, i + 1)
            struct.pack_into("<H", out, XRES_HEADER + SECTION_HEADER_META_SIZE + 2 * i, sec_crc)
            pos = XRES_START + i * FOT_BLOCK_SIZE
            out[pos : pos + FOT_BLOCK_SIZE] = lfsr_crypt(sector, XRES_KEY ^ sec_crc)
        zero_sector = b"\x00" * FOT_BLOCK_SIZE
        for pad_idx in range(
            XRES_SIZE // FOT_BLOCK_SIZE, (XRES_SIZE + XRES_PAD_SIZE) // FOT_BLOCK_SIZE
        ):
            pad_crc = struct.unpack_from(
                "<H", out, XRES_HEADER + SECTION_HEADER_META_SIZE + 2 * pad_idx
            )[0]
            pos = XRES_START + pad_idx * FOT_BLOCK_SIZE
            out[pos : pos + FOT_BLOCK_SIZE] = lfsr_crypt(zero_sector, XRES_KEY ^ pad_crc)
        struct.pack_into(
            "<H",
            table,
            REGION_ENTRY_SIZE + REGION_ENTRY_CRC_OFFSET,
            crc16(new_xres + b"\x00" * XRES_PAD_SIZE),
        )

    # 重加密 region_table 并级联更新 Boot 页、INFO 四元 CRC、头 CRC 与 0xD0200 镜像备份。
    table_crc = crc16(table)
    out[
        BOOT_OFFSET + REGION_TABLE_OFFSET : BOOT_OFFSET + REGION_TABLE_OFFSET + REGION_TABLE_SIZE
    ] = lfsr_crypt(table, REGION_TABLE_KEY ^ (FOT_CRC_KEY_MULTIPLIER * table_crc))
    struct.pack_into("<H", out, BOOT_OFFSET + REGION_TABLE_CRC_OFFSET, table_crc)

    boot = out[BOOT_OFFSET : BOOT_OFFSET + BOOT_SIZE]
    struct.pack_into(
        "<4H",
        out,
        FOT_INFO_CRC_OFFSET,
        crc16(boot[:FOT_BLOCK_SIZE]),
        crc16(boot[FOT_BLOCK_SIZE : FOT_BLOCK_SIZE * 2]),
        crc16(out[CODE_HEADER:MIRROR_OFFSET]),
        crc16(boot),
    )
    struct.pack_into("<H", out, FOT_HEADER_CRC_OFFSET, crc16(out[:FOT_HEADER_CRC_OFFSET]))
    out[MIRROR_OFFSET:BOOT_OFFSET] = out[:FOT_BLOCK_SIZE]

    rebuilt = bytes(out)
    check = parse_fot(rebuilt)
    if check.xcod != new_xcod:
        raise RuntimeError("重打包自检失败：解出的 XCOD 与输入不一致")
    if new_xres is not None and check.xres != new_xres:
        raise RuntimeError("重打包自检失败：解出的 XRES 与输入不一致")
    return rebuilt


def parse_xres(xres: bytes) -> list[XresEntry]:
    """解析已解密 XRES.bin 镜像中的全部目录项。"""
    if len(xres) < XRES_DIR_HEADER_SIZE or xres[: len(XRES_MAGIC)] != XRES_MAGIC:
        raise ValueError(
            f"无效的 XRES 魔数：{xres[: len(XRES_MAGIC)].hex()!r}（期望 {XRES_MAGIC.hex()}）"
        )
    count = struct.unpack_from("<I", xres, XRES_ENTRY_COUNT_OFFSET)[0]
    dir_end = XRES_DIR_HEADER_SIZE + count * XRES_ENTRY_SIZE
    if dir_end > len(xres):
        raise ValueError(f"XRES 目录被截断：count={count}，size={len(xres)}")

    entries: list[XresEntry] = []
    seen_names: set[str] = set()
    for idx in range(count):
        entry_off = XRES_DIR_HEADER_SIZE + idx * XRES_ENTRY_SIZE
        raw_name = xres[entry_off : entry_off + XRES_ENTRY_NAME_LEN]
        flash_addr = struct.unpack_from("<I", xres, entry_off + XRES_ENTRY_NAME_LEN)[0]
        size = struct.unpack_from("<I", xres, entry_off + XRES_ENTRY_SIZE_OFFSET)[0]
        name = raw_name.split(b"\x00", 1)[0].decode("ascii", errors="replace")
        if name in seen_names:
            raise ValueError(f"XRES 目录项 {idx} 存在重复名称：{name!r}")
        seen_names.add(name)
        offset = flash_addr - XRES_BASE_ADDR
        if offset < 0 or offset + size > len(xres):
            raise ValueError(f"XRES 目录项 {idx}（{name}）越界：{flash_addr:#x} + {size}")
        magic = xres[offset : offset + min(size, XRES_MAGIC_PREVIEW_LEN)] if size else b""
        entries.append(XresEntry(idx, name, flash_addr, offset, size, magic))
    return entries


def _cmd_inspect(args: argparse.Namespace) -> int:
    try:
        data = args.fot.read_bytes()
        img = parse_fot(data)
        xres_entries = parse_xres(img.xres)
        if len(xres_entries) != XRES_EXPECTED_ENTRY_COUNT:
            raise ValueError(
                f"XRES 目录项数异常：{len(xres_entries)}（期望 {XRES_EXPECTED_ENTRY_COUNT}）"
            )
    except (OSError, ValueError) as exc:
        print(f"✗ 校验失败（{args.fot}）：{exc}", file=sys.stderr)
        return 1

    known = KNOWN_FOT_HASHES.get(img.fot_sha256, "自定义/未知版本")
    print(f"文件:           {args.fot}")
    print(
        f"大小:           {len(data)} 字节 "
        f"({len(data):#x}, {len(data) // FOT_BLOCK_SIZE} x {FOT_BLOCK_SIZE}B 块)"
    )
    print(f"FOT SHA-256:    {img.fot_sha256}  ({known})")
    print(f"ROM Product ID: {img.rom_product_id:#010x}")
    print(
        f"Boot Tag:       "
        f"{img.boot_header[BOOT_HDR_TAG_OFFSET : BOOT_HDR_TAG_OFFSET + len(BOOT_TAG)].decode('ascii', errors='replace')}"
    )
    print(
        f"完整性校验:     通过（header、mirror、INFO 4xCRC、boot_header、boot_loader、"
        f"region_table、XCOD、XRES、XRES 目录 {len(xres_entries)} 项）"
    )
    print("\n分区信息:")
    for r in img.regions:
        sec_bytes = img.xcod if r.name == "XCOD" else img.xres
        print(
            f"  [{r.index}] {r.name:<4s}  flash={r.flash_addr:#08x}  size={r.size:>7d} ({r.size:#07x})"
            f"  agg_crc={r.agg_crc:#06x}  sha256={sha256_hex(sec_bytes)}"
        )
    print("\n组件摘要:")
    for label, blob in (
        ("boot_header.bin", img.boot_header),
        ("boot_loader.bin", img.boot_loader),
        ("info_block.bin", img.info_block),
        ("region_table.bin", img.region_table),
        ("boot_page.bin", img.boot_page),
    ):
        print(f"  {label:<18s} {len(blob):>7d} B  sha256={sha256_hex(blob)}")
    return 0


def _cmd_unpack(args: argparse.Namespace) -> int:
    img = parse_fot(args.fot.read_bytes())
    out_dir: Path = args.out_dir
    if out_dir.exists() and any(out_dir.iterdir()) and not args.force:
        raise SystemExit(f"输出目录 {out_dir} 非空（如需覆盖请传入 --force）")
    out_dir.mkdir(parents=True, exist_ok=True)
    outputs = (
        ("XCOD.bin", img.xcod),
        ("XRES.bin", img.xres),
        ("boot_page.bin", img.boot_page),
        ("boot_header.bin", img.boot_header),
        ("boot_loader.bin", img.boot_loader),
        ("region_table.bin", img.region_table),
        ("info_block.bin", img.info_block),
    )
    for filename, blob in outputs:
        path = out_dir / filename
        path.write_bytes(blob)
        print(f"{path}  {len(blob):>7d} B  sha256={sha256_hex(blob)}")
    return 0


def _cmd_repack(args: argparse.Namespace) -> int:
    stock = args.stock_fot.read_bytes()
    new_xcod = args.new_xcod.read_bytes()
    new_xres = args.xres.read_bytes() if args.xres is not None else None
    rebuilt = repack_fot(stock, new_xcod, new_xres)
    args.out_fot.parent.mkdir(parents=True, exist_ok=True)
    args.out_fot.write_bytes(rebuilt)
    print(f"已写入 {args.out_fot}  {len(rebuilt)} B  sha256={sha256_hex(rebuilt)}")
    if rebuilt == stock:
        print("往返校验状态：与 stock_fot 逐字节完全一致")
    return 0


def diff_spans(a: bytes, b: bytes) -> tuple[int, list[tuple[int, int]]]:
    n = min(len(a), len(b))
    diff_count = abs(len(a) - len(b))
    spans: list[tuple[int, int]] = []
    start = None
    for i in range(n):
        if a[i] != b[i]:
            diff_count += 1
            if start is None:
                start = i
        elif start is not None:
            spans.append((start, i))
            start = None
    if start is not None:
        spans.append((start, n))
    if len(a) != len(b):
        spans.append((n, max(len(a), len(b))))
    return diff_count, spans


def _cmd_diff(args: argparse.Namespace) -> int:
    fa = parse_fot(args.fot_a.read_bytes())
    fb = parse_fot(args.fot_b.read_bytes())
    print(f"A: {args.fot_a} ({fa.fot_sha256[:16]}...)")
    print(f"B: {args.fot_b} ({fb.fot_sha256[:16]}...)")

    raw_diffs, _ = diff_spans(fa.raw, fb.raw)
    print(f"\n原始 .fot 差异：{raw_diffs} 字节")
    print("\n组件对比:")
    components = (
        ("boot_header", fa.boot_header, fb.boot_header),
        ("boot_loader", fa.boot_loader, fb.boot_loader),
        ("info_block", fa.info_block, fb.info_block),
        ("region_table", fa.region_table, fb.region_table),
        ("boot_page", fa.boot_page, fb.boot_page),
        ("XCOD", fa.xcod, fb.xcod),
        ("XRES", fa.xres, fb.xres),
    )
    for name, ba, bb in components:
        cnt, spans = diff_spans(ba, bb)
        status = "完全一致" if cnt == 0 else f"差异 {cnt} 字节（共 {len(spans)} 个区间）"
        print(f"  {name:<14s} {status}")
        if 0 < cnt <= 32:
            for s, e in spans:
                for off in range(s, e):
                    xip = f" (XIP {XCOD_XIP_BASE_VA + off:#010x})" if name == "XCOD" else ""
                    print(f"    +0x{off:06x}{xip}: 0x{ba[off]:02x} -> 0x{bb[off]:02x}")
        elif cnt > 32:
            for s, e in spans[:10]:
                print(f"    区间 0x{s:06x}..0x{e:06x} ({e - s} B)")
            if len(spans) > 10:
                print(f"    ...（其余 {len(spans) - 10} 个区间已省略）")
    return 0


def _cmd_list_xres(args: argparse.Namespace) -> int:
    raw = args.xres_bin.read_bytes()
    if raw[: len(FOT_MAGIC)] == FOT_MAGIC:
        raw = parse_fot(raw).xres
    entries = parse_xres(raw)
    print(f"XRES 大小：{len(raw)} 字节 ({len(raw):#x})，条目数：{len(entries)}，sha256：{sha256_hex(raw)}")
    print(f"{'#':>3s}  {'FlashAddr':<10s}  {'Offset':<8s}  {'Size':>7s}  {'Magic (8B)':<16s}  名称")
    for e in entries:
        magic_hex = e.magic.hex() if e.magic else "-"
        print(f"{e.index:3d}  0x{e.flash_addr:08x}  0x{e.offset:06x}  {e.size:7d}  {magic_hex:<16s}  {e.name}")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)

    p_ins = sub.add_parser("inspect", help="校验并展示 .fot 完整性与各组件哈希")
    p_ins.add_argument("fot", type=Path)
    p_ins.set_defaults(func=_cmd_inspect)

    p_unp = sub.add_parser("unpack", help="解密并提取全部 .fot 组件到 out_dir")
    p_unp.add_argument("fot", type=Path)
    p_unp.add_argument("out_dir", type=Path)
    p_unp.add_argument("--force", action="store_true", help="允许写入非空输出目录")
    p_unp.set_defaults(func=_cmd_unpack)

    p_rep = sub.add_parser("repack", help="将修改后的 XCOD（及可选 XRES）重打包为合法 .fot")
    p_rep.add_argument("stock_fot", type=Path)
    p_rep.add_argument("new_xcod", type=Path)
    p_rep.add_argument("--xres", type=Path, default=None, help="可选的替换用 XRES.bin")
    p_rep.add_argument("out_fot", type=Path)
    p_rep.set_defaults(func=_cmd_repack)

    p_dif = sub.add_parser("diff", help="解密并逐组件比较两个 .fot 文件")
    p_dif.add_argument("fot_a", type=Path)
    p_dif.add_argument("fot_b", type=Path)
    p_dif.set_defaults(func=_cmd_diff)

    p_xrs = sub.add_parser("list-xres", help="列出 XRES.bin（或 .fot）中的全部 163 条资源")
    p_xrs.add_argument("xres_bin", type=Path)
    p_xrs.set_defaults(func=_cmd_list_xres)

    return parser


def main(argv: list[str] | None = None) -> int:
    if hasattr(signal, "SIGPIPE"):
        signal.signal(signal.SIGPIPE, signal.SIG_DFL)
    parser = build_parser()
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
