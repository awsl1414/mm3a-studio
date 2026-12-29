#!/usr/bin/env python3
"""MOONDROP MM3A Bluetrum .fot container and XRES.bin toolkit (pure Python 3 stdlib).

Subcommands:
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

FOT_SIZE = 0xD1400  # 857,088 B = 1,674 x 512 B blocks
CODE_HEADER = 0x00200
CODE_HEADER_SIZE = 0x00A00
CODE_START = 0x00C00
CODE_SIZE = 0x97E00
CODE_FLASH_ADDR = 0x002000
CODE_KEY = 0xCFD86F58

XRES_HEADER = 0x98A00
XRES_HEADER_SIZE = 0x00400
XRES_START = 0x98E00
XRES_SIZE = 0x36E00
XRES_FLASH_ADDR = 0x09A800
XRES_KEY = 0x00000000
XRES_BASE_ADDR = 0x11000000

MIRROR_OFFSET = 0xD0200
BOOT_OFFSET = 0xD0400
BOOT_SIZE = 0x01000
XRES_PAD_SIZE = MIRROR_OFFSET - (XRES_START + XRES_SIZE)  # 0x600 (3 sectors)

BOOT_KEY = 0x474D564C  # "LVMG"
REGION_TABLE_KEY = 0x50504158  # "XAPP"
ROM_PRODUCT_ID = 0xC6A3A868
XRES_MAGIC = bytes(ord(c) | 0x80 for c in "ENTR")  # C5 CE D4 D2

KNOWN_FOT_HASHES = {
    "5c8d6b458c128f3de7fda964b8f91a9f4489759d2ee28ca1857d99d29c8f7d1c": "1.2.3",
    "e138a9b5a7f9aea9a79e542872b9e8f77f63ae5919195697c497720100b86402": "1.2.4",
    "e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e": "1.2.5",
}


def _build_lfsr_table() -> tuple[int, ...]:
    table = []
    for byte in range(256):
        val = byte
        for _ in range(8):
            val = (val >> 1) ^ (0xA3000000 if (val & 1) else 0)
        table.append(val)
    return tuple(table)


LFSR_TABLE = _build_lfsr_table()


def crc16(data: bytes | bytearray | memoryview, init: int = 0xFFFF) -> int:
    return crc_hqx(data, init)


def sha256_hex(data: bytes | bytearray | memoryview) -> str:
    return hashlib.sha256(data).hexdigest()


def lfsr_crypt(data: bytes | bytearray | memoryview, key: int) -> bytes:
    """Symmetric byte-wise Bluetrum LFSR stream cipher (polynomial 0xA3000000)."""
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
    table_crc = struct.unpack_from("<H", boot_page, 0x80)[0]
    key = REGION_TABLE_KEY ^ (0x10001 * table_crc)
    table = lfsr_crypt(boot_page[0x40:0x80], key)
    if crc16(table) != table_crc:
        raise ValueError(
            f"Boot region table CRC mismatch: stored={table_crc:#06x}, calc={crc16(table):#06x}"
        )
    return table


def parse_fot(container: bytes) -> FotImage:
    """Validate every header, mirror, ROM product ID, LFSR sector, and CRC inside a MM3A .fot."""
    if container[:8] == b"APPUHDR5":
        raise ValueError(
            f"Rejected mislabeled Qualcomm APPUHDR5 image ({len(container)} B; Errata E-10: NOT a Bluetrum MM3A .fot)"
        )
    if len(container) != FOT_SIZE:
        raise ValueError(f"Unexpected .fot size {len(container)} (expected {FOT_SIZE})")
    if container[:4] != b"FOT\x00":
        raise ValueError(f"Invalid FOT magic: {container[:4]!r}")

    rom_product_id = struct.unpack_from("<I", container, 0x20)[0]
    if rom_product_id != ROM_PRODUCT_ID:
        raise ValueError(
            f"Unexpected ROM Product ID {rom_product_id:#010x} (expected {ROM_PRODUCT_ID:#010x})"
        )

    if container[:512] != container[MIRROR_OFFSET:BOOT_OFFSET]:
        raise ValueError("FOT header (0x000..0x1FF) does not match mirror (0xD0200..0xD03FF)")

    hdr_crc_stored = struct.unpack_from("<H", container, 0xFE)[0]
    hdr_crc_calc = crc16(container[:0xFE])
    if hdr_crc_stored != hdr_crc_calc:
        raise ValueError(f"FOT header CRC mismatch: stored={hdr_crc_stored:#06x}, calc={hdr_crc_calc:#06x}")

    boot_page = container[BOOT_OFFSET : BOOT_OFFSET + BOOT_SIZE]
    expected_crcs = (
        crc16(boot_page[:512]),
        crc16(boot_page[512:1024]),
        crc16(container[CODE_HEADER:MIRROR_OFFSET]),
        crc16(boot_page),
    )
    stored_crcs = struct.unpack_from("<4H", container, 0x38)
    if stored_crcs != expected_crcs:
        raise ValueError(f"INFO CRC tuple mismatch: stored={stored_crcs}, calc={expected_crcs}")

    boot_header = lfsr_crypt(boot_page[:64], BOOT_KEY)
    if boot_header[4:8] != b"QUEN":
        raise ValueError(f"Unexpected boot header build tag: {boot_header[4:8]!r}")
    bh_crc_stored = struct.unpack_from("<H", boot_header, 62)[0]
    if crc16(boot_header[:62]) != bh_crc_stored:
        raise ValueError("Boot header CRC mismatch")

    code_off, code_size, boot_crc = struct.unpack_from("<IIH", boot_header, 20)
    if (code_off, code_size) != (1024, 3072):
        raise ValueError(f"Unexpected bootstrap layout: offset={code_off}, size={code_size}")

    loader = bytearray()
    for off in range(code_off, code_off + code_size, 512):
        sector_key = BOOT_KEY ^ (0x10001 * boot_crc) ^ (off // 512 - 1)
        loader.extend(lfsr_crypt(boot_page[off : off + 512], sector_key))
    if crc16(loader) != boot_crc:
        raise ValueError("Boot loader CRC mismatch")

    region_table = decode_region_table(boot_page)
    specs = (
        ("XCOD", CODE_FLASH_ADDR, CODE_SIZE, CODE_HEADER, CODE_HEADER_SIZE, CODE_KEY, CODE_SIZE),
        ("XRES", XRES_FLASH_ADDR, XRES_SIZE, XRES_HEADER, XRES_HEADER_SIZE, XRES_KEY, XRES_SIZE + XRES_PAD_SIZE),
    )

    regions: list[RegionDesc] = []
    decoded_sections: dict[str, bytes] = {}
    xres_padded = b""

    for idx, (name, flash_addr, length, hdr_off, hdr_size, key, padded_len) in enumerate(specs):
        r_addr, r_len, r_flags, r_crc, r_idx, r_kind = struct.unpack_from("<IIIHBB", region_table, idx * 16)
        if (r_addr, r_len, r_flags, r_idx, r_kind) != (flash_addr, length, 0, idx, 1):
            raise ValueError(f"Unexpected region_table entry {idx} for {name}: {(r_addr, r_len, r_flags, r_idx, r_kind)}")

        sec_hdr = container[hdr_off : hdr_off + 16]
        magic, h_size, s_size, first_crc_off, s_hdr_crc = struct.unpack("<4sIIHH", sec_hdr)
        expected_magic = bytes(ord(c) | 0x80 for c in name)
        if (
            magic != expected_magic
            or h_size != hdr_size
            or s_size != length
            or first_crc_off != 16
            or crc16(sec_hdr[:14]) != s_hdr_crc
        ):
            raise ValueError(f"Invalid {name} section header at {hdr_off:#x}")

        data_start = hdr_off + h_size
        plain = bytearray()
        for sector_idx in range(padded_len // 512):
            sec_crc = struct.unpack_from("<H", container, hdr_off + 16 + 2 * sector_idx)[0]
            pos = data_start + sector_idx * 512
            sector = lfsr_crypt(container[pos : pos + 512], key ^ sec_crc)
            # Only payload sectors carry per-sector CRCs; the 3 trailing 4 KiB alignment sectors in XRES are zero-padded.
            if sector_idx * 512 < length:
                calc_sec_crc = crc16(sector, sector_idx + 1)
                if calc_sec_crc != sec_crc:
                    raise ValueError(
                        f"{name} sector {sector_idx} CRC mismatch: stored={sec_crc:#06x}, calc={calc_sec_crc:#06x}"
                    )
            plain.extend(sector)

        agg_calc = crc16(plain)
        if agg_calc != r_crc:
            raise ValueError(f"{name} aggregate CRC mismatch: stored={r_crc:#06x}, calc={agg_calc:#06x}")

        regions.append(RegionDesc(name, r_addr, r_len, r_flags, r_crc, r_idx, r_kind))
        if name == "XRES":
            xres_padded = bytes(plain)
            decoded_sections[name] = bytes(plain[:length])
        else:
            decoded_sections[name] = bytes(plain)

    # Boot page carries the 317-byte INFO parameter block at 0x100..0x23C.
    info_block = boot_page[0x100:0x23D]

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
    """Rebuild a valid MM3A .fot container from stock_fot, replacing XCOD (and optionally XRES)."""
    parsed = parse_fot(stock_fot)
    if len(new_xcod) != CODE_SIZE:
        raise ValueError(f"new_xcod must be exactly {CODE_SIZE} bytes (got {len(new_xcod)})")
    if new_xres is not None and len(new_xres) != XRES_SIZE:
        raise ValueError(f"new_xres must be exactly {XRES_SIZE} bytes (got {len(new_xres)})")

    out = bytearray(stock_fot)

    # 1. Re-encrypt XCOD sectors and update XCOD sector CRC table.
    for i in range(CODE_SIZE // 512):
        sector = new_xcod[i * 512 : (i + 1) * 512]
        sec_crc = crc16(sector, i + 1)
        struct.pack_into("<H", out, CODE_HEADER + 16 + 2 * i, sec_crc)
        pos = CODE_START + i * 512
        out[pos : pos + 512] = lfsr_crypt(sector, CODE_KEY ^ sec_crc)

    # 2. Optionally re-encrypt XRES sectors while preserving the 3 zero-pad alignment sectors.
    table = bytearray(parsed.region_table)
    struct.pack_into("<H", table, 12, crc16(new_xcod))

    if new_xres is not None:
        for i in range(XRES_SIZE // 512):
            sector = new_xres[i * 512 : (i + 1) * 512]
            sec_crc = crc16(sector, i + 1)
            struct.pack_into("<H", out, XRES_HEADER + 16 + 2 * i, sec_crc)
            pos = XRES_START + i * 512
            out[pos : pos + 512] = lfsr_crypt(sector, XRES_KEY ^ sec_crc)
        zero_sector = b"\x00" * 512
        for pad_idx in range(XRES_SIZE // 512, (XRES_SIZE + XRES_PAD_SIZE) // 512):
            pad_crc = struct.unpack_from("<H", out, XRES_HEADER + 16 + 2 * pad_idx)[0]
            pos = XRES_START + pad_idx * 512
            out[pos : pos + 512] = lfsr_crypt(zero_sector, XRES_KEY ^ pad_crc)
        struct.pack_into("<H", table, 16 + 12, crc16(new_xres + b"\x00" * XRES_PAD_SIZE))

    # 3. Re-encrypt region table and update boot page + INFO CRCs + FOT header + mirror.
    table_crc = crc16(table)
    out[BOOT_OFFSET + 0x40 : BOOT_OFFSET + 0x80] = lfsr_crypt(
        table, REGION_TABLE_KEY ^ (0x10001 * table_crc)
    )
    struct.pack_into("<H", out, BOOT_OFFSET + 0x80, table_crc)

    boot = out[BOOT_OFFSET : BOOT_OFFSET + BOOT_SIZE]
    struct.pack_into(
        "<4H",
        out,
        0x38,
        crc16(boot[:512]),
        crc16(boot[512:1024]),
        crc16(out[CODE_HEADER:MIRROR_OFFSET]),
        crc16(boot),
    )
    struct.pack_into("<H", out, 0xFE, crc16(out[:0xFE]))
    out[MIRROR_OFFSET:BOOT_OFFSET] = out[:512]

    rebuilt = bytes(out)
    check = parse_fot(rebuilt)
    if check.xcod != new_xcod:
        raise RuntimeError("Repack self-verification failed: decoded XCOD mismatch")
    if new_xres is not None and check.xres != new_xres:
        raise RuntimeError("Repack self-verification failed: decoded XRES mismatch")
    return rebuilt


def parse_xres(xres: bytes) -> list[XresEntry]:
    """Parse all directory records from a decrypted XRES.bin image."""
    if len(xres) < 0x20 or xres[:4] != XRES_MAGIC:
        raise ValueError(f"Invalid XRES magic: {xres[:4].hex()!r} (expected {XRES_MAGIC.hex()})")
    count = struct.unpack_from("<I", xres, 0x1C)[0]
    dir_end = 0x20 + count * 32
    if dir_end > len(xres):
        raise ValueError(f"XRES directory truncated: count={count}, size={len(xres)}")

    entries: list[XresEntry] = []
    for idx in range(count):
        raw_name, flash_addr, size = struct.unpack_from("<24sII", xres, 0x20 + idx * 32)
        name = raw_name.split(b"\x00", 1)[0].decode("ascii", errors="replace")
        offset = flash_addr - XRES_BASE_ADDR
        if offset < 0 or offset + size > len(xres):
            raise ValueError(f"XRES entry {idx} ({name}) out of bounds: {flash_addr:#x} + {size}")
        magic = xres[offset : offset + min(size, 8)] if size else b""
        entries.append(XresEntry(idx, name, flash_addr, offset, size, magic))
    return entries


def _cmd_inspect(args: argparse.Namespace) -> int:
    data = args.fot.read_bytes()
    img = parse_fot(data)
    known = KNOWN_FOT_HASHES.get(img.fot_sha256, "custom/unknown")
    print(f"File:           {args.fot}")
    print(f"Size:           {len(data)} bytes ({len(data):#x}, {len(data) // 512} x 512B blocks)")
    print(f"FOT SHA-256:    {img.fot_sha256}  ({known})")
    print(f"ROM Product ID: {img.rom_product_id:#010x}")
    print(f"Boot Tag:       {img.boot_header[4:8].decode('ascii', errors='replace')}")
    print("Integrity:      OK (header, mirror, INFO 4xCRC, boot_header, boot_loader, region_table, XCOD, XRES)")
    print("\nRegions:")
    for r in img.regions:
        sec_bytes = img.xcod if r.name == "XCOD" else img.xres
        print(
            f"  [{r.index}] {r.name:<4s}  flash={r.flash_addr:#08x}  size={r.size:>7d} ({r.size:#07x})"
            f"  agg_crc={r.agg_crc:#06x}  sha256={sha256_hex(sec_bytes)}"
        )
    print("\nComponents:")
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
        raise SystemExit(f"Output directory {out_dir} is not empty (pass --force to overwrite)")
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
    print(f"Wrote {args.out_fot}  {len(rebuilt)} B  sha256={sha256_hex(rebuilt)}")
    if rebuilt == stock:
        print("Round-trip status: BYTE-FOR-BYTE IDENTICAL to stock_fot")
    return 0


def _diff_spans(a: bytes, b: bytes) -> tuple[int, list[tuple[int, int]]]:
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
    return diff_count, spans


def _cmd_diff(args: argparse.Namespace) -> int:
    fa = parse_fot(args.fot_a.read_bytes())
    fb = parse_fot(args.fot_b.read_bytes())
    print(f"A: {args.fot_a} ({fa.fot_sha256[:16]}...)")
    print(f"B: {args.fot_b} ({fb.fot_sha256[:16]}...)")

    raw_diffs, _ = _diff_spans(fa.raw, fb.raw)
    print(f"\nRaw .fot diff: {raw_diffs} bytes")
    print("\nComponent comparison:")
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
        cnt, spans = _diff_spans(ba, bb)
        status = "IDENTICAL" if cnt == 0 else f"{cnt} bytes across {len(spans)} span(s)"
        print(f"  {name:<14s} {status}")
        if 0 < cnt <= 32:
            for s, e in spans:
                for off in range(s, e):
                    xip = f" (XIP {0x10000000 + off:#010x})" if name == "XCOD" else ""
                    print(f"    +0x{off:06x}{xip}: 0x{ba[off]:02x} -> 0x{bb[off]:02x}")
        elif cnt > 32:
            for s, e in spans[:10]:
                print(f"    span 0x{s:06x}..0x{e:06x} ({e - s} B)")
            if len(spans) > 10:
                print(f"    ... ({len(spans) - 10} more spans)")
    return 0


def _cmd_list_xres(args: argparse.Namespace) -> int:
    raw = args.xres_bin.read_bytes()
    if raw[:4] == b"FOT\x00":
        raw = parse_fot(raw).xres
    entries = parse_xres(raw)
    print(f"XRES size: {len(raw)} bytes ({len(raw):#x}), entries: {len(entries)}, sha256: {sha256_hex(raw)}")
    print(f"{'#':>3s}  {'FlashAddr':<10s}  {'Offset':<8s}  {'Size':>7s}  {'Magic (8B)':<16s}  Name")
    for e in entries:
        magic_hex = e.magic.hex() if e.magic else "-"
        print(f"{e.index:3d}  0x{e.flash_addr:08x}  0x{e.offset:06x}  {e.size:7d}  {magic_hex:<16s}  {e.name}")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)

    p_ins = sub.add_parser("inspect", help="Validate and display .fot integrity and component hashes")
    p_ins.add_argument("fot", type=Path)
    p_ins.set_defaults(func=_cmd_inspect)

    p_unp = sub.add_parser("unpack", help="Decrypt and extract all .fot components to out_dir")
    p_unp.add_argument("fot", type=Path)
    p_unp.add_argument("out_dir", type=Path)
    p_unp.add_argument("--force", action="store_true", help="Allow writing into a non-empty directory")
    p_unp.set_defaults(func=_cmd_unpack)

    p_rep = sub.add_parser("repack", help="Repack modified XCOD (and optional XRES) into a valid .fot")
    p_rep.add_argument("stock_fot", type=Path)
    p_rep.add_argument("new_xcod", type=Path)
    p_rep.add_argument("--xres", type=Path, default=None, help="Optional replacement XRES.bin")
    p_rep.add_argument("out_fot", type=Path)
    p_rep.set_defaults(func=_cmd_repack)

    p_dif = sub.add_parser("diff", help="Decrypt and compare two .fot files component by component")
    p_dif.add_argument("fot_a", type=Path)
    p_dif.add_argument("fot_b", type=Path)
    p_dif.set_defaults(func=_cmd_diff)

    p_xrs = sub.add_parser("list-xres", help="List all 163 resource entries from XRES.bin (or a .fot)")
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
