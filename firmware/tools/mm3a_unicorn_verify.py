#!/usr/bin/env python3
"""Offline Unicorn RV32IMC verification suite for MOONDROP MM3A 1.2.3/1.2.4/1.2.5 firmware.

Empirically verifies:
  Check 1: 1.2.3/1.2.4/1.2.5 FOT round-trip, 3-way diff, LED dimming, and XRES integrity
  Check 2: Dual ACM8625S crossover safety mathematical proof
  Check 3: Unicorn execution of USB HID 0x4B dispatcher (0x1000C048), PRE_GAIN unit & 0x794 flash sync
  Check 4: Unicorn execution of stock BLE GAIA live controls (0x10028176, Feature 30 & Feature 5)
  Check 5: Unicorn end-to-end PoC of macOS Native UAC Feature Unit ID=2 restoration + EP0 UAC controls

Configure the stock official firmware directory via:
  --firmware-dir /path/to/official/firmware
or environment variable:
  MM3A_OFFICIAL_FW_DIR=/path/to/official/firmware

If proprietary stock .fot files are not present (e.g. in public CI without assets), the script
exits cleanly with guidance unless --require-firmware is passed.
"""
from __future__ import annotations

import argparse
import cmath
import math
import os
from pathlib import Path
import struct
import sys

TOOLS_DIR = Path(__file__).resolve().parent
REPO_FIRMWARE_DIR = TOOLS_DIR.parent
DEFAULT_FIRMWARE_DIR = REPO_FIRMWARE_DIR / "assets" / "official"
REQUIRED_FOT_FILES = ("MM3A-1.2.3.fot", "MM3A-1.2.4.fot", "MM3A-1.2.5.fot")

if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import mm3a_fot_tool as fot_tool

try:
    from capstone import Cs, CS_ARCH_RISCV, CS_MODE_RISCV32, CS_MODE_RISCVC
    from unicorn import Uc, UC_ARCH_RISCV, UC_HOOK_CODE, UC_MODE_RISCV32
    from unicorn.riscv_const import (
        UC_RISCV_REG_A0 as A0,
        UC_RISCV_REG_A1 as A1,
        UC_RISCV_REG_A2 as A2,
        UC_RISCV_REG_A3 as A3,
        UC_RISCV_REG_A4 as A4,
        UC_RISCV_REG_A5 as A5,
        UC_RISCV_REG_PC as PC,
        UC_RISCV_REG_RA as RA,
        UC_RISCV_REG_S0 as S0,
        UC_RISCV_REG_S1 as S1,
        UC_RISCV_REG_S2 as S2,
        UC_RISCV_REG_S3 as S3,
        UC_RISCV_REG_S4 as S4,
        UC_RISCV_REG_S5 as S5,
        UC_RISCV_REG_S6 as S6,
        UC_RISCV_REG_S7 as S7,
        UC_RISCV_REG_S8 as S8,
        UC_RISCV_REG_S9 as S9,
        UC_RISCV_REG_S10 as S10,
        UC_RISCV_REG_S11 as S11,
        UC_RISCV_REG_SP as SP,
        UC_RISCV_REG_T0 as T0,
        UC_RISCV_REG_TP as TP,
    )
    _EMU_IMPORT_ERROR: Exception | None = None
except ImportError as exc:
    _EMU_IMPORT_ERROR = exc
    Cs = None  # type: ignore[assignment]
    Uc = None  # type: ignore[assignment]
    A0 = A1 = A2 = A3 = A4 = A5 = PC = RA = 0
    S0 = S1 = S2 = S3 = S4 = S5 = S6 = S7 = S8 = S9 = S10 = S11 = SP = T0 = TP = 0
    CS_ARCH_RISCV = CS_MODE_RISCV32 = CS_MODE_RISCVC = 0
    UC_ARCH_RISCV = UC_HOOK_CODE = UC_MODE_RISCV32 = 0

FLASH = 0x10000000
TP_BASE = 0x84800
STACK_TOP = 0x78000
DONE = FLASH + 0x97F00

# Bluetrum Mask ROM push/pop millicode entry points relative to tp = 0x84800.
CALLEE_SAVED = (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11)
ROM_PUSH = {
    0x847C0, 0x847F8, 0x8482A, 0x8483E, 0x84850,
    0x84860, 0x8486E, 0x8487A, 0x84884, 0x8488C,
}
ROM_POP = {
    0x84896, 0x848A6, 0x848AA, 0x848AE, 0x848B2,
    0x848B6, 0x848BA, 0x848BE, 0x848C2,
}
ROM_STUBS = {
    0x84004,  # printf
    0x84040,  # memset
    0x84044,  # memcpy
    0x84048,  # memcmp
    0x84050,  # strlen
    0x840B4,  # msg_enqueue(msg_id)
    0x840DE,  # bswap16
    0x84B64,  # ble_att_notify
    0x84CDC,  # __clzsi2 (count leading zeros, used by soft-float routines)
}


def _sext16(val: int) -> int:
    val &= 0xFFFF
    return val - 0x10000 if (val & 0x8000) else val


def _u32(val: int) -> int:
    return val & 0xFFFFFFFF


class RV32Emulator:
    """Reusable Unicorn RV32IMC harness for MM3A 1.2.5 XCOD routines."""

    def __init__(self, xcod: bytes) -> None:
        self.xcod = xcod
        self.u = Uc(UC_ARCH_RISCV, UC_MODE_RISCV32)
        self.u.mem_map(0, 0x100000)
        self.u.mem_map(FLASH, 0xA0000)
        self.u.mem_write(FLASH, xcod)
        # Relocate low XCOD RAM-resident code (0x00000..0x0AFFF -> RAM 0x20C00..0x2BBFF).
        self.u.mem_write(0x20C00, xcod[:0xB000])
        for addr in ROM_PUSH | ROM_POP | ROM_STUBS | {DONE}:
            self.u.mem_write(addr, b"\x82\x80")

        self.frames: list[tuple[int, ...]] = []
        self.seen_offs: set[int] = set()
        self.messages: list[int] = []
        self.hid_replies: list[bytes] = []
        self.ble_notifications: list[bytes] = []
        self.calls: dict[str, list[tuple[int, ...]]] = {}
        self.custom_hooks: dict[int, callable] = {}

        self.u.reg_write(TP, TP_BASE)
        self.u.reg_write(SP, STACK_TOP)
        self.u.hook_add(UC_HOOK_CODE, self._on_code)

    def read_u(self, addr: int, n: int = 1) -> int:
        return int.from_bytes(self.u.mem_read(addr, n), "little")

    def read_i16(self, addr: int) -> int:
        return struct.unpack("<h", self.u.mem_read(addr, 2))[0]

    def write_u(self, addr: int, val: int, n: int = 1) -> None:
        self.u.mem_write(addr, (val & ((1 << (8 * n)) - 1)).to_bytes(n, "little"))

    def ret(self, val: int | None = None) -> None:
        if val is not None:
            self.u.reg_write(A0, _u32(val))
        self.u.reg_write(PC, self.u.reg_read(RA))

    def record(self, name: str, *args: int) -> None:
        self.calls.setdefault(name, []).append(args)

    def _on_code(self, u: Uc, addr: int, size: int, _user) -> None:
        if addr in self.custom_hooks:
            if self.custom_hooks[addr](self, addr):
                return

        if addr in ROM_PUSH:
            self.frames.append(tuple(u.reg_read(r) for r in CALLEE_SAVED))
            u.reg_write(PC, u.reg_read(T0))
            return
        if addr in ROM_POP:
            saved = self.frames.pop()
            for reg, val in zip(CALLEE_SAVED, saved):
                u.reg_write(reg, val)
            self.ret()
            return
        if addr == 0x84004:  # printf
            self.ret(0)
            return
        if addr == 0x84040:  # memset(dst, byte, n)
            dst, ch, n = u.reg_read(A0), u.reg_read(A1) & 0xFF, u.reg_read(A2)
            if n:
                u.mem_write(dst, bytes([ch]) * n)
            self.ret(dst)
            return
        if addr == 0x84044:  # memcpy(dst, src, n)
            dst, src, n = u.reg_read(A0), u.reg_read(A1), u.reg_read(A2)
            if n:
                u.mem_write(dst, bytes(u.mem_read(src, n)))
            self.ret(dst)
            return
        if addr == 0x84048:  # memcmp(a, b, n)
            a, b, n = u.reg_read(A0), u.reg_read(A1), u.reg_read(A2)
            ba, bb = bytes(u.mem_read(a, n)), bytes(u.mem_read(b, n))
            self.ret(0 if ba == bb else (-1 if ba < bb else 1))
            return
        if addr == 0x84050:  # strlen
            s = bytes(u.mem_read(u.reg_read(A0), 256))
            self.ret(s.index(0))
            return
        if addr == 0x840B4:  # msg_enqueue(msg_id)
            self.messages.append(u.reg_read(A0))
            self.ret(0)
            return
        if addr == 0x840DE:  # bswap16
            v = u.reg_read(A0)
            self.ret(((v & 0xFF) << 8) | ((v >> 8) & 0xFF))
            return
        if addr == 0x84B64:  # ble_att_notify
            data = bytes(u.mem_read(u.reg_read(A2), u.reg_read(A3)))
            self.ble_notifications.append(data)
            self.ret(0)
            return
        if addr == 0x84CDC:  # __clzsi2(a0)
            v = u.reg_read(A0) & 0xFFFFFFFF
            self.ret(32 - v.bit_length())
            return

        # Handle Bluetrum custom RV32 instructions encountered in stock XCOD/RAM.
        if size == 4 or (addr >= FLASH or 0x20C00 <= addr < 0x2BC00):
            word = int.from_bytes(u.mem_read(addr, 4), "little")
            opcode = word & 0x7F
            if opcode == 0x03 and ((word >> 12) & 0x7) == 7 and ((word >> 25) & 0x7F) == 0x10:
                rd = (word >> 7) & 0x1F
                rs1 = (word >> 15) & 0x1F
                rs2 = (word >> 20) & 0x1F
                val = self.read_u(_u32(u.reg_read(A0 - 10 + rs1) + u.reg_read(A0 - 10 + rs2)), 4)
                u.reg_write(A0 - 10 + rd, val)
                u.reg_write(PC, addr + 4)
                return
            if word in (0x10054533, 0x10054433):
                rd = (word >> 7) & 0x1F
                rs1 = (word >> 15) & 0x1F
                v = _sext16(u.reg_read(A0 - 10 + rs1))
                u.reg_write(A0 - 10 + rd, _u32(v))
                u.reg_write(PC, addr + 4)
                return
            if opcode == 0x33 and ((word >> 25) & 0x7F) == 0x02 and ((word >> 12) & 0x7) == 5:
                rd = (word >> 7) & 0x1F
                rs1 = (word >> 15) & 0x1F
                rs2 = (word >> 20) & 0x1F
                v1 = u.reg_read(A0 - 10 + rs1)
                v2 = u.reg_read(A0 - 10 + rs2)
                u.reg_write(A0 - 10 + rd, min(v1, v2))
                u.reg_write(PC, addr + 4)
                return
            if word == 0xFFE7168B:
                ptr = u.reg_read(A4)
                val = self.read_i16(ptr)
                u.reg_write(A3, _u32(val))
                u.reg_write(A4, _u32(ptr - 2))
                u.reg_write(PC, addr + 4)
                return

        if addr >= FLASH:
            self.seen_offs.add(addr - FLASH)

    def run(self, start: int, stop: int = DONE, args: tuple[int, ...] = (), max_insns: int = 200000) -> int:
        self.u.ctl_remove_cache(FLASH, FLASH + 0xA0000)
        self.u.ctl_remove_cache(0, 0x100000)
        self.u.reg_write(RA, stop)
        self.u.reg_write(SP, STACK_TOP)
        self.u.reg_write(TP, TP_BASE)
        self.frames.clear()
        for idx, val in enumerate(args):
            self.u.reg_write(A0 + idx, _u32(val))
        try:
            self.u.emu_start(start, stop, count=max_insns)
        except Exception as exc:
            pc = self.u.reg_read(PC)
            raise RuntimeError(f"Unicorn fault at PC={pc:#010x} (off={pc - FLASH:#x}) running {start:#x}") from exc
        pc = self.u.reg_read(PC)
        if pc != stop:
            raise RuntimeError(f"Did not reach stop={stop:#x}; stopped at PC={pc:#x}")
        if self.frames:
            raise RuntimeError(f"Unbalanced ROM push/pop frames remaining: {len(self.frames)}")
        if self.u.reg_read(SP) != STACK_TOP:
            raise RuntimeError(f"Unbalanced SP: {self.u.reg_read(SP):#x} != {STACK_TOP:#x}")
        return self.u.reg_read(A0)


# ---------------------------------------------------------------------------
# Check 1: FOT Round-Trip, 3-Way Diff, LED Dimming & XRES Integrity
# ---------------------------------------------------------------------------
def check_1_fot_diff_xres(fw_dir: Path) -> dict:
    expected_hashes = {
        "1.2.3": "5c8d6b458c128f3de7fda964b8f91a9f4489759d2ee28ca1857d99d29c8f7d1c",
        "1.2.4": "e138a9b5a7f9aea9a79e542872b9e8f77f63ae5919195697c497720100b86402",
        "1.2.5": "e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e",
    }
    parsed: dict[str, fot_tool.FotImage] = {}
    for ver, exp_sha in expected_hashes.items():
        raw = (fw_dir / f"MM3A-{ver}.fot").read_bytes()
        assert fot_tool.sha256_hex(raw) == exp_sha, f"{ver} SHA mismatch"
        img = fot_tool.parse_fot(raw)
        rebuilt_xcod = fot_tool.repack_fot(raw, img.xcod)
        rebuilt_both = fot_tool.repack_fot(raw, img.xcod, img.xres)
        assert rebuilt_xcod == raw, f"{ver} XCOD-only repack mismatch"
        assert rebuilt_both == raw, f"{ver} XCOD+XRES repack mismatch"
        assert fot_tool.sha256_hex(rebuilt_both) == exp_sha
        parsed[ver] = img

    x123, x124, x125 = parsed["1.2.3"].xcod, parsed["1.2.4"].xcod, parsed["1.2.5"].xcod
    diffs_34 = [(i, x123[i], x124[i]) for i in range(len(x123)) if x123[i] != x124[i]]
    expected_34 = [(0x00C178, 0x30, 0x40), (0x0219A9, 0x02, 0x03), (0x0279EA, 0x30, 0x40)]
    assert diffs_34 == expected_34, f"Unexpected 1.2.3->1.2.4 diff: {diffs_34}"
    assert parsed["1.2.3"].xres == parsed["1.2.4"].xres == parsed["1.2.5"].xres

    md = Cs(CS_ARCH_RISCV, CS_MODE_RISCV32 | CS_MODE_RISCVC)

    def insn_at(img: bytes, off: int) -> str:
        ins = next(md.disasm(img[off : off + 4], FLASH + off))
        return f"{ins.mnemonic} {ins.op_str}"

    led_checks = [
        ("BT_BREATH_DIV", 0x285D2, 0x285DE, "c.li a3, 5", "c.li a3, 0xa"),
        ("BT_BREATH_MAX", 0x285FA, 0x28604, "addi a5, zero, 0x64", "c.li a5, 0x12"),
        ("USB_WHITE", 0x28630, 0x28638, "addi a5, zero, 0x64", "c.li a5, 0xa"),
        ("AUX_GREEN", 0x2865E, 0x28664, "addi a4, zero, 0x64", "c.li a4, 0x12"),
        ("OPTICAL_RED", 0x28680, 0x28684, "addi a4, zero, 0x64", "c.li a4, 0x12"),
        ("COAX_YELLOW", 0x28698, 0x2869A, "addi a5, zero, 0x64", "c.li a5, 0x12"),
        ("BT_SOLID_BLUE", 0x286CA, 0x286CA, "addi a4, zero, 0x64", "c.li a4, 0x12"),
    ]
    for label, off124, off125, exp124, exp125 in led_checks:
        got124, got125 = insn_at(x124, off124), insn_at(x125, off125)
        assert got124 == exp124 and got125 == exp125, f"LED {label}: {got124!r} vs {got125!r}"

    xres_entries = fot_tool.parse_xres(parsed["1.2.5"].xres)
    assert len(xres_entries) == 163
    by_name = {e.name: e for e in xres_entries}
    aux_mp3 = by_name["en_aux_mode.mp3"]
    assert aux_mp3.offset == 0x03240 and aux_mp3.size == 160 and aux_mp3.magic[:4] == bytes.fromhex("fff330c4")
    hifi4_sram = by_name["hifi4_sram.bin"]
    assert hifi4_sram.offset == 0x1C580 and hifi4_sram.size == 108320
    cursor = 0x1480
    for e in xres_entries:
        assert e.offset == cursor, f"Gap before {e.name}: {e.offset:#x} != {cursor:#x}"
        cursor += e.size
    assert cursor == 0x36CA0

    return {
        "roundtrip_versions": list(expected_hashes.keys()),
        "diff_123_124": diffs_34,
        "led_verified": len(led_checks),
        "xres_count": len(xres_entries),
        "en_aux_mode_mp3": (aux_mp3.offset, aux_mp3.size),
        "hifi4_sram_bin": (hifi4_sram.offset, hifi4_sram.size),
        "xcod_125": x125,
        "fot_125": parsed["1.2.5"].raw,
    }


# ---------------------------------------------------------------------------
# Check 2: Dual ACM8625S Crossover Safety Mathematical Proof
# ---------------------------------------------------------------------------
def _parse_acm_table(xcod: bytes, offset: int, n_pairs: int = 1845) -> list[tuple[int, int, int]]:
    raw = xcod[offset : offset + 2 * n_pairs]
    page = 0
    writes: list[tuple[int, int, int]] = []
    for i in range(0, len(raw), 2):
        reg, val = raw[i], raw[i + 1]
        if reg == 0x00:
            page = val
        writes.append((page, reg, val))
    return writes


def _extract_biquads(writes: list[tuple[int, int, int]]) -> list[tuple[float, float, float, float, float]]:
    regmap: dict[tuple[int, int], int] = {}
    for page, reg, val in writes:
        if 0x06 <= page <= 0x09 and reg >= 0x04:
            regmap[(page, reg)] = val

    stream = bytearray()
    page, reg = 0x06, 0xB0
    while len(stream) < 30 * 20:
        assert (page, reg) in regmap, f"Missing biquad byte at P{page:02x}:{reg:02x}"
        stream.append(regmap[(page, reg)])
        reg += 1
        if reg > 0xFF:
            page += 1
            reg = 0x04

    biquads = []
    scale = float(1 << 27)
    for i in range(30):
        words = struct.unpack_from(">5i", stream, i * 20)
        biquads.append(tuple(w / scale for w in words))
    return biquads


def _cascade_db(biquads: list[tuple[float, float, float, float, float]], freq: float, fs: float) -> float:
    w = 2.0 * math.pi * freq / fs
    z1 = cmath.exp(-1j * w)
    z2 = z1 * z1
    h = 1.0 + 0.0j
    for b0, b1, b2, a1, a2 in biquads:
        num = b0 + b1 * z1 + b2 * z2
        den = 1.0 - a1 * z1 - a2 * z2
        h *= num / den
    return 20.0 * math.log10(max(abs(h), 1e-12))


def check_2_acm8625s_crossover_safety(xcod: bytes) -> dict:
    tables = {
        "T0_96k_L": _parse_acm_table(xcod, 0x08ECCC),
        "T1_48k_L": _parse_acm_table(xcod, 0x08FB38),
        "T2_96k_R": _parse_acm_table(xcod, 0x0909A4),
        "T3_48k_R": _parse_acm_table(xcod, 0x091810),
    }

    diff_summary = {}
    for rate_label, left_key, right_key, fs in (
        ("96kHz", "T0_96k_L", "T2_96k_R", 96000.0),
        ("48kHz", "T1_48k_L", "T3_48k_R", 48000.0),
    ):
        left, right = tables[left_key], tables[right_key]
        assert len(left) == len(right) == 1845
        diffs = []
        for idx, (lw, rw) in enumerate(zip(left, right)):
            if lw != rw:
                assert lw[0] == rw[0] == 0x04 and lw[1] == rw[1] and 0x20 <= lw[1] <= 0x2F, (
                    f"Non-mixer diff at pair {idx}: {lw} vs {rw}"
                )
                diffs.append((idx, lw[0], lw[1], lw[2], rw[2]))
        assert len(diffs) == 14, f"{rate_label}: expected 14 differing mixer bytes, got {len(diffs)}"

        l_mix = {r: v for p, r, v in left if p == 0x04 and 0x20 <= r <= 0x2F}
        r_mix = {r: v for p, r, v in right if p == 0x04 and 0x20 <= r <= 0x2F}
        l_words = [struct.unpack(">I", bytes(l_mix[b + k] for k in range(4)))[0] for b in (0x20, 0x24, 0x28, 0x2C)]
        r_words = [struct.unpack(">I", bytes(r_mix[b + k] for k in range(4)))[0] for b in (0x20, 0x24, 0x28, 0x2C)]
        assert l_words == [0x00B4CE08, 0x00000000, 0xFF4B31F8, 0x00000000]
        assert r_words == [0x00000000, 0x00B4CE08, 0x00000000, 0xFF4B31F8]

        bq_l, bq_r = _extract_biquads(left), _extract_biquads(right)
        assert bq_l == bq_r and len(bq_l) == 30
        ch1_100 = _cascade_db(bq_l[:15], 100.0, fs)
        ch1_10k = _cascade_db(bq_l[:15], 10000.0, fs)
        ch2_100 = _cascade_db(bq_l[15:], 100.0, fs)
        ch2_10k = _cascade_db(bq_l[15:], 10000.0, fs)
        assert ch1_100 < -100.0 and ch1_10k > -10.0, f"Unexpected Ch1 response: {ch1_100}, {ch1_10k}"
        assert ch2_100 > 0.0 and ch2_10k < -50.0, f"Unexpected Ch2 response: {ch2_100}, {ch2_10k}"
        diff_summary[rate_label] = {
            "diff_bytes": len(diffs),
            "ch1_100Hz_dB": round(ch1_100, 2),
            "ch1_10kHz_dB": round(ch1_10k, 2),
            "ch2_100Hz_dB": round(ch2_100, 2),
            "ch2_10kHz_dB": round(ch2_10k, 2),
        }

    return diff_summary


# ---------------------------------------------------------------------------
# Check 3: Unicorn Execution of USB HID 0x4B Dispatcher (0x1000C048)
# ---------------------------------------------------------------------------
def check_3_hid_4b_unicorn(xcod: bytes) -> dict:
    emu = RV32Emulator(xcod)

    def on_hid_send(e: RV32Emulator, _addr: int) -> bool:
        buf, length = e.u.reg_read(A0), e.u.reg_read(A1)
        e.hid_replies.append(bytes(e.u.mem_read(buf, length)))
        e.ret(0)
        return True

    def on_acm_reinit(e: RV32Emulator, _addr: int) -> bool:
        e.record("acm_i2s_reinit")
        e.ret(0)
        return True

    emu.custom_hooks[FLASH + 0x0E46E] = on_hid_send
    emu.custom_hooks[FLASH + 0x1D6DA] = on_acm_reinit

    def send_hid(packet: bytes, length: int = 64) -> tuple[bytes | None, list[int]]:
        emu.hid_replies.clear()
        emu.messages.clear()
        emu.seen_offs.clear()
        emu.u.mem_write(0x64000, packet.ljust(64, b"\x00"))
        emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, length))
        reply = emu.hid_replies[-1] if emu.hid_replies else None
        return reply, list(emu.messages)

    pregain_results = []
    for raw_q88, exp_stored_1_60, exp_readback_q88 in (
        (-11238, -2633, -11234),
        (-11827, -2771, -11822),
        (-12518, -2933, -12514),
        (-1280, -300, -1280),
        (512, 120, 512),
    ):
        w_pkt = b"\x4B\x01\x23\x02" + struct.pack("<h", raw_q88)
        w_reply, w_msgs = send_hid(w_pkt)
        assert w_reply is None
        assert w_msgs == [0x794], f"PRE_GAIN write {raw_q88} did not post 0x794: {w_msgs}"
        stored_be = struct.unpack(">h", bytes(emu.u.mem_read(0x24FF2, 2)))[0]
        assert stored_be == exp_stored_1_60, (
            f"PRE_GAIN raw={raw_q88}: stored={stored_be} (expected {exp_stored_1_60} in 1/60 dB)"
        )
        r_reply, r_msgs = send_hid(b"\x4B\x80\x23\x00")
        assert r_reply is not None and len(r_reply) == 64 and not r_msgs
        assert r_reply[:4] == b"\x4B\x80\x23\x02"
        rb_q88 = struct.unpack("<h", r_reply[4:6])[0]
        assert rb_q88 == exp_readback_q88, f"PRE_GAIN readback {rb_q88} != {exp_readback_q88}"
        pregain_results.append((raw_q88, stored_be, rb_q88, w_msgs))

    emu794 = RV32Emulator(xcod)
    emu794.u.mem_write(0x84270, b"\x82\x80")
    emu794.u.mem_write(0x84274, b"\x82\x80")
    emu794.write_u(0x4E4F4, 0x3F, 1)
    emu794.u.mem_write(0x24FF2, struct.pack(">h", -2633))

    def on_noop_ret0(name: str):
        def _hook(e: RV32Emulator, _addr: int) -> bool:
            e.record(name, e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2))
            e.ret(0)
            return True
        return _hook

    def on_cm_page_offset(e: RV32Emulator, _addr: int) -> bool:
        key = e.u.reg_read(A0)
        e.record("cm_page_offset", key, e.u.reg_read(A1))
        e.ret(0 if key == 0x800 else 0x80)
        return True

    def on_cm_save_page(e: RV32Emulator, _addr: int) -> bool:
        e.record("cm_save_page", e.u.reg_read(A0))
        e.write_u(0x40588, 1, 1)
        e.ret(0)
        return True

    emu794.custom_hooks[0x84270] = on_noop_ret0("mutex_lock")
    emu794.custom_hooks[0x84274] = on_noop_ret0("mutex_unlock")
    emu794.custom_hooks[FLASH + 0x306E8] = on_cm_page_offset
    emu794.custom_hooks[FLASH + 0x3061E] = on_cm_save_page
    emu794.custom_hooks[FLASH + 0x215C0] = on_noop_ret0("eq_apply")

    emu794.u.reg_write(S1, 0x4E4EC)
    emu794.run(FLASH + 0x1E1E2, stop=FLASH + 0x1E204)
    assert len(emu794.calls.get("cm_save_page", [])) == 2, emu794.calls
    assert emu794.calls.get("cm_page_offset") == [(0x800, 0x3C), (0xF3, 1)]
    assert emu794.calls.get("eq_apply")[0][0] == 0x3F

    emu794.calls.clear()
    emu794.u.reg_write(S1, 0x4E4EC)
    emu794.run(FLASH + 0x1E1E2, stop=FLASH + 0x1E204)
    assert "cm_save_page" not in emu794.calls, f"Identical repeat should not commit flash: {emu794.calls}"

    emu794.calls.clear()
    emu794.u.mem_write(0x24FF2, struct.pack(">h", -2771))
    emu794.u.reg_write(S1, 0x4E4EC)
    emu794.run(FLASH + 0x1E1E2, stop=FLASH + 0x1E204)
    assert len(emu794.calls.get("cm_save_page", [])) == 1, emu794.calls

    for cmd in (0x01, 0x04):
        snap = bytes(emu.u.mem_read(0x4E400, 0x200))
        reply, msgs = send_hid(bytes([0x4B, 0x01, cmd, 0x01, 0x01]))
        assert reply is None and not msgs
        assert 0x0C098 in emu.seen_offs
        assert bytes(emu.u.mem_read(0x4E400, 0x200)) == snap

    emu.calls.clear()
    emu.write_u(0x4E551, 0, 1)
    reply, msgs = send_hid(bytes.fromhex("4b01300101"))
    assert reply is None and not msgs
    assert emu.read_u(0x4E551) == 1
    assert "acm_i2s_reinit" not in emu.calls, "Stock HID 0x30 SET unexpectedly called 0x1001D6DA"
    lr_get_reply, msgs = send_hid(bytes.fromhex("4b803000"))
    assert lr_get_reply is not None and not msgs
    assert lr_get_reply[:5] == bytes.fromhex("4b80300001")
    assert lr_get_reply[3] == 0x00

    reply, msgs = send_hid(bytes.fromhex("4b803900"))
    assert reply is None and not msgs
    assert 0x0C076 in emu.seen_offs and 0x0C098 in emu.seen_offs and 0x0C0A0 not in emu.seen_offs

    reply, msgs = send_hid(bytes.fromhex("54800c00"))
    assert reply is None and not msgs
    assert 0x0C06A in emu.seen_offs and 0x0C098 in emu.seen_offs and 0x0C06E not in emu.seen_offs

    return {
        "pregain_cases": pregain_results,
        "event_0x794_changed_commits": 1,
        "event_0x794_repeat_commits": 0,
        "noop_cmds": [0x01, 0x04],
        "lr_get_prefix": lr_get_reply[:5].hex(),
        "lr_set_called_reinit": False,
        "cmd_0x39_dropped_at": "0x1000c076",
        "report_0x54_dropped_at": "0x1000c06a",
    }


# ---------------------------------------------------------------------------
# Check 4: Unicorn Execution of Stock BLE GAIA Live Controls (0x10028176)
# ---------------------------------------------------------------------------
def check_4_ble_gaia_unicorn(xcod: bytes) -> dict:
    emu = RV32Emulator(xcod)
    emu.write_u(0x40428, 1, 1)
    emu.write_u(0x14281, 14, 1)

    def on_ble_send(e: RV32Emulator, _addr: int) -> bool:
        buf, length = e.u.reg_read(A1), e.u.reg_read(A2)
        e.ble_notifications.append(bytes(e.u.mem_read(buf, length)))
        e.ret(0)
        return True

    def on_acm_reinit(e: RV32Emulator, _addr: int) -> bool:
        e.record("acm_i2s_reinit", e.read_u(0x4E551))
        e.ret(0)
        return True

    def on_eq_apply(e: RV32Emulator, _addr: int) -> bool:
        e.record("eq_apply", e.u.reg_read(A0))
        e.ret(0)
        return True

    def on_eq_save_nvram(e: RV32Emulator, _addr: int) -> bool:
        e.record("eq_save_nvram", e.u.reg_read(A0))
        e.ret(0)
        return True

    def on_ble_link_ready(e: RV32Emulator, _addr: int) -> bool:
        e.ret(1)
        return True

    emu.custom_hooks[FLASH + 0x58EB4] = on_ble_send
    emu.custom_hooks[FLASH + 0x1D6DA] = on_acm_reinit
    emu.custom_hooks[FLASH + 0x215C0] = on_eq_apply
    emu.custom_hooks[FLASH + 0x249A4] = on_eq_save_nvram
    emu.custom_hooks[0x2B0D8] = on_ble_link_ready

    def send_gaia(pdu: bytes) -> list[bytes]:
        emu.ble_notifications.clear()
        emu.u.mem_write(0x38004, pdu)
        emu.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), 1))
        return list(emu.ble_notifications)

    emu.write_u(0x4E551, 0, 1)
    rsp_lr_set1 = send_gaia(bytes.fromhex("001d3c0201"))
    assert emu.read_u(0x4E551) == 1
    assert emu.calls.get("acm_i2s_reinit") == [(1,)], f"Expected acm_i2s_reinit(1), got {emu.calls}"
    assert rsp_lr_set1 == [bytes.fromhex("001d3d02ff01")], [r.hex() for r in rsp_lr_set1]

    rsp_lr_get1 = send_gaia(bytes.fromhex("001d3c01"))
    assert rsp_lr_get1 == [bytes.fromhex("001d3d01ff01")], [r.hex() for r in rsp_lr_get1]

    rsp_lr_set0 = send_gaia(bytes.fromhex("001d3c0200"))
    assert emu.read_u(0x4E551) == 0
    assert emu.calls.get("acm_i2s_reinit") == [(1,), (0,)]
    assert rsp_lr_set0 == [bytes.fromhex("001d3d02ff00")]

    emu.write_u(0x4E4F4, 0, 1)
    rsp_eq_set = send_gaia(bytes.fromhex("001d0a0301"))
    assert emu.read_u(0x4E4F4) == 1
    assert emu.calls.get("eq_apply") == [(1,)]
    assert emu.calls.get("eq_save_nvram") == [(1,)]
    assert rsp_eq_set[0] == bytes.fromhex("001d0b0301"), [r.hex() for r in rsp_eq_set]
    assert len(rsp_eq_set) == 2 and rsp_eq_set[1] == bytes.fromhex("001d0a8101")

    rsp_eq_get = send_gaia(bytes.fromhex("001d0a02"))
    assert rsp_eq_get == [bytes.fromhex("001d0b0201")], [r.hex() for r in rsp_eq_get]

    return {
        "f30_set_on_rsp": rsp_lr_set1[0].hex(),
        "f30_get_rsp": rsp_lr_get1[0].hex(),
        "f30_acm_reinit_calls": emu.calls["acm_i2s_reinit"],
        "f5_set_music_rsps": [r.hex() for r in rsp_eq_set],
        "f5_get_rsp": rsp_eq_get[0].hex(),
        "f5_eq_apply_calls": emu.calls["eq_apply"],
        "f5_eq_save_calls": emu.calls["eq_save_nvram"],
    }


# ---------------------------------------------------------------------------
# Check 5: Native macOS UAC Feature Unit ID=2 Restoration PoC + EP0 Controls
# ---------------------------------------------------------------------------
UAC_FU_PATCH: list[tuple[int, bytes, bytes, str]] = [
    (0x0C58A, bytes.fromhex("93073003"), bytes.fromhex("9307d003"), "addi a5, zero, 0x33 -> 0x3d (AC len when spk+mic)"),
    (0x0C59E, bytes.fromhex("b7c50010"), bytes.fromhex("b7f50010"), "lui a1, 0x1000c -> 0x1000f"),
    (0x0C5A2, bytes.fromhex("5546"),     bytes.fromhex("7d46"),     "c.li a2, 0x15 -> 0x1f (31B terminal chain)"),
    (0x0C5A4, bytes.fromhex("93858579"), bytes.fromhex("9385c5c9"), "addi a1, a1, 0x798 -> -0x364 (0x1000ec9c)"),
    (0x0C5BA, bytes.fromhex("13055401"), bytes.fromhex("1305f401"), "addi a0, s0, 0x15 -> 0x1f (AS copy dest)"),
    (0x0C5C4, bytes.fromhex("a30b2401"), bytes.fromhex("a3002403"), "sb s2, 0x17(s0) -> 0x21(s0) (AS Alt0 bInterfaceNumber)"),
    (0x0C5C8, bytes.fromhex("23002403"), bytes.fromhex("23052403"), "sb s2, 0x20(s0) -> 0x2a(s0) (AS Alt1 bInterfaceNumber)"),
    (0x0C5CC, bytes.fromhex("230a2405"), bytes.fromhex("230f2405"), "sb s2, 0x54(s0) -> 0x5e(s0) (AS Alt2 bInterfaceNumber)"),
    (0x0C5D4, bytes.fromhex("13046408"), bytes.fromhex("13040409"), "addi s0, s0, 0x86 -> 0x90 (+10B cursor advance)"),
    (0x0C62A, bytes.fromhex("d547"),     bytes.fromhex("fd47"),     "c.li a5, 0x15 -> 0x1f (AC wTotalLength 0x1e -> 0x28)"),
]


def apply_uac_fu_patch(xcod: bytes) -> bytes:
    patched = bytearray(xcod)
    for off, old, new, desc in UAC_FU_PATCH:
        assert len(old) == len(new)
        actual = bytes(patched[off : off + len(old)])
        assert actual == old, f"Patch mismatch at {off:#x} ({desc}): {actual.hex()} != {old.hex()}"
        patched[off : off + len(new)] = new
    return bytes(patched)


def parse_usb_cfg_descriptor(blob: bytes) -> dict:
    assert len(blob) >= 9
    b_len, b_type, w_total, b_num_if, _b_cfg_val, _, _bm_attr, _b_max_pwr = struct.unpack_from("<BBHBBBBB", blob, 0)
    assert b_len == 9 and b_type == 0x02, f"Invalid config header: len={b_len}, type={b_type}"
    assert w_total == len(blob), f"wTotalLength={w_total} != actual len={len(blob)}"

    pos = 9
    cur_if = None
    interfaces = []
    ac_header = None
    ac_entities: dict[int, dict] = {}
    ac_cs_total = 0
    as_alts = []
    hid_desc = None
    endpoints = []

    while pos < len(blob):
        d_len = blob[pos]
        assert d_len >= 2 and pos + d_len <= len(blob), f"Malformed descriptor at +{pos:#x} len={d_len}"
        d = blob[pos : pos + d_len]
        d_type = d[1]

        if d_type == 0x04:
            assert d_len == 9
            _, _, if_num, alt, n_ep, cls, subcls, proto, _ = struct.unpack("<BBBBBBBBB", d)
            cur_if = {"if_num": if_num, "alt": alt, "n_ep": n_ep, "class": cls, "subclass": subcls, "proto": proto}
            interfaces.append(cur_if)
            if cls == 0x01 and subcls == 0x02:
                as_alts.append({"if_num": if_num, "alt": alt, "n_ep": n_ep, "rates": []})
        elif d_type == 0x24:
            assert cur_if is not None and cur_if["class"] == 0x01
            subtype = d[2]
            if cur_if["subclass"] == 0x01:
                ac_cs_total += d_len
                if subtype == 0x01:
                    bcd_adc, ac_w_total, b_in_coll = struct.unpack_from("<HHB", d, 3)
                    assert d_len == 8 + b_in_coll
                    ba_if = list(d[8 : 8 + b_in_coll])
                    ac_header = {"bcdADC": bcd_adc, "wTotalLength": ac_w_total, "interfaces": ba_if}
                elif subtype == 0x02:
                    assert d_len == 12
                    tid, ttype, _assoc, nch, chcfg = struct.unpack_from("<BHBBH", d, 3)
                    ac_entities[tid] = {"kind": "IT", "id": tid, "type": ttype, "channels": nch, "channel_config": chcfg}
                elif subtype == 0x06:
                    uid, src_id, ctrl_sz = struct.unpack_from("<BBB", d, 3)
                    controls = list(d[6 : d_len - 1])
                    ac_entities[uid] = {
                        "kind": "FU",
                        "id": uid,
                        "source_id": src_id,
                        "control_size": ctrl_sz,
                        "bmaControls": controls,
                    }
                elif subtype == 0x03:
                    assert d_len == 9
                    tid, ttype, _assoc, src_id = struct.unpack_from("<BHBB", d, 3)
                    ac_entities[tid] = {"kind": "OT", "id": tid, "type": ttype, "source_id": src_id}
                else:
                    raise AssertionError(f"Unexpected AC CS subtype {subtype:#x}")
            elif cur_if["subclass"] == 0x02:
                if subtype == 0x01:
                    assert d_len == 7
                    as_alts[-1]["terminal_link"] = d[3]
                    as_alts[-1]["format_tag"] = struct.unpack_from("<H", d, 5)[0]
                elif subtype == 0x02:
                    n_rates = d[7]
                    assert d_len == 8 + 3 * n_rates
                    rates = [d[8 + 3 * i] | (d[9 + 3 * i] << 8) | (d[10 + 3 * i] << 16) for i in range(n_rates)]
                    as_alts[-1]["channels"] = d[4]
                    as_alts[-1]["subframe_size"] = d[5]
                    as_alts[-1]["bit_resolution"] = d[6]
                    as_alts[-1]["rates"] = rates
        elif d_type == 0x21:
            assert d_len == 9 and cur_if is not None and cur_if["class"] == 0x03
            bcd_hid, _, _num_desc, rpt_type, rpt_len = struct.unpack_from("<HBBBH", d, 2)
            assert rpt_type == 0x22
            hid_desc = {"if_num": cur_if["if_num"], "bcdHID": bcd_hid, "report_len": rpt_len}
        elif d_type == 0x05:
            assert d_len in (7, 9) and cur_if is not None
            ep_addr, ep_attr, max_pkt, interval = struct.unpack_from("<BBHB", d, 2)
            endpoints.append({
                "if_num": cur_if["if_num"],
                "alt": cur_if["alt"],
                "addr": ep_addr,
                "attr": ep_attr,
                "max_pkt": max_pkt,
                "interval": interval,
            })
        elif d_type == 0x25:
            assert d_len == 7
        else:
            raise AssertionError(f"Unexpected descriptor type {d_type:#x} at +{pos:#x}")
        pos += d_len

    assert pos == len(blob)
    unique_ifs = sorted({i["if_num"] for i in interfaces})
    assert len(unique_ifs) == b_num_if and unique_ifs == list(range(b_num_if))
    assert ac_header is not None and ac_header["wTotalLength"] == ac_cs_total, (
        f"AC wTotalLength={ac_header['wTotalLength']} != actual CS bytes={ac_cs_total}"
    )
    for ent in ac_entities.values():
        if "source_id" in ent:
            assert ent["source_id"] in ac_entities, f"Dangling bSourceID={ent['source_id']} in {ent}"

    return {
        "wTotalLength": w_total,
        "bNumInterfaces": b_num_if,
        "ac_header": ac_header,
        "ac_entities": ac_entities,
        "as_alts": as_alts,
        "hid_desc": hid_desc,
        "endpoints": endpoints,
    }


def _run_get_cfg_descriptor(xcod: bytes, cfg_mask: int = 0x06) -> bytes:
    emu = RV32Emulator(xcod)
    emu.write_u(0x6204F, cfg_mask, 1)
    emu.run(FLASH + 0x0C526, stop=DONE)
    w_total = emu.read_u(0x68002, 2)
    return bytes(emu.u.mem_read(0x68000, w_total))


def check_5_uac_fu_restoration_and_ep0(xcod: bytes, stock_fot: bytes) -> dict:
    stock_desc = _run_get_cfg_descriptor(xcod, cfg_mask=0x06)
    stock_parsed = parse_usb_cfg_descriptor(stock_desc)
    assert len(stock_desc) == 193 and stock_parsed["wTotalLength"] == 193
    assert stock_parsed["ac_header"]["wTotalLength"] == 30
    assert 2 not in stock_parsed["ac_entities"]
    assert stock_parsed["ac_entities"][3]["source_id"] == 1

    patched_xcod = apply_uac_fu_patch(xcod)
    md = Cs(CS_ARCH_RISCV, CS_MODE_RISCV32 | CS_MODE_RISCVC)
    patched_asm = []
    for off, old, new, _desc in UAC_FU_PATCH:
        ins_old = next(md.disasm(old, FLASH + off))
        ins_new = next(md.disasm(new, FLASH + off))
        assert ins_old.size == len(old) and ins_new.size == len(new)
        patched_asm.append((off, old.hex(), new.hex(), f"{ins_old.mnemonic} {ins_old.op_str}", f"{ins_new.mnemonic} {ins_new.op_str}"))
    repacked_poc = fot_tool.repack_fot(stock_fot, patched_xcod)
    assert fot_tool.parse_fot(repacked_poc).xcod == patched_xcod

    patched_desc = _run_get_cfg_descriptor(patched_xcod, cfg_mask=0x06)
    patched_parsed = parse_usb_cfg_descriptor(patched_desc)
    assert len(patched_desc) == 203 and patched_parsed["wTotalLength"] == 203
    assert patched_parsed["bNumInterfaces"] == 3
    assert patched_parsed["ac_header"] == {"bcdADC": 0x0100, "wTotalLength": 40, "interfaces": [1]}
    assert set(patched_parsed["ac_entities"].keys()) == {1, 2, 3}
    assert patched_parsed["ac_entities"][1] == {"kind": "IT", "id": 1, "type": 0x0101, "channels": 2, "channel_config": 0x0003}
    assert patched_parsed["ac_entities"][2] == {
        "kind": "FU",
        "id": 2,
        "source_id": 1,
        "control_size": 1,
        "bmaControls": [0x03, 0x00, 0x00],
    }
    assert patched_parsed["ac_entities"][3] == {"kind": "OT", "id": 3, "type": 0x0301, "source_id": 2}
    assert [(a["if_num"], a["alt"], a.get("bit_resolution")) for a in patched_parsed["as_alts"]] == [
        (1, 0, None),
        (1, 1, 16),
        (1, 2, 24),
    ]
    for alt in patched_parsed["as_alts"][1:]:
        assert alt["terminal_link"] == 1 and alt["rates"] == [44100, 48000, 96000, 88200]
    assert patched_parsed["hid_desc"] == {"if_num": 2, "bcdHID": 0x0201, "report_len": 95}
    assert [(ep["if_num"], ep["addr"], ep["max_pkt"]) for ep in patched_parsed["endpoints"]] == [
        (1, 0x03, 768),
        (1, 0x03, 768),
        (2, 0x82, 64),
        (2, 0x02, 64),
    ]

    emu = RV32Emulator(xcod)
    emu.write_u(0x402B7, 16, 1)
    emu.write_u(0x4E4F1, 8, 1)
    emu.write_u(0x62016, 16, 1)
    emu.write_u(0x6201C, FLASH + 0x0D270, 4)
    emu.write_u(0x6200D, 8, 1)
    emu.write_u(0x6200A, struct.unpack("<H", struct.pack("<h", -2792))[0], 2)
    emu.write_u(0x6200C, 0, 1)

    ep0_ctx = 0x62100
    ep0_buf = 0x62200
    usb_sie = 0x62300
    emu.write_u(ep0_ctx + 0x00, usb_sie, 4)
    emu.write_u(ep0_ctx + 0x08, ep0_buf, 4)

    def stub_ret0(name: str):
        def _hook(e: RV32Emulator, _addr: int) -> bool:
            e.record(name, e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2))
            e.ret(0)
            return True
        return _hook

    emu.custom_hooks[FLASH + 0x246E0] = stub_ret0("hw_spk_mute")
    emu.custom_hooks[FLASH + 0x24716] = stub_ret0("hw_spk_unmute")
    emu.custom_hooks[FLASH + 0x308CA] = stub_ret0("cm_write")
    emu.custom_hooks[FLASH + 0x307B8] = stub_ret0("cm_sync")
    emu.custom_hooks[0x247F0] = stub_ret0("bsp_vol_busy_check")
    emu.custom_hooks[0x25458] = stub_ret0("soft_vol_set_target")
    emu.custom_hooks[0xE0938] = stub_ret0("rom_dac_dvol")
    emu.u.mem_write(0xE0938, b"\x82\x80")
    emu.custom_hooks[FLASH + 0x0D2F6] = stub_ret0("ep0_tx_kick")
    emu.custom_hooks[FLASH + 0x22C7C] = stub_ret0("ep0_rx_ack")

    def ep0_uac_get(b_request: int, cs: int, length: int) -> bytes:
        emu.write_u(ep0_ctx + 0x22, 0xA1, 1)
        emu.write_u(ep0_ctx + 0x23, b_request, 1)
        emu.write_u(ep0_ctx + 0x24, cs << 8, 2)
        emu.write_u(ep0_ctx + 0x26, 2 << 8, 2)
        emu.write_u(ep0_ctx + 0x28, length, 2)
        emu.u.mem_write(ep0_buf, b"\xAA" * 8)
        emu.u.reg_write(S0, ep0_ctx)
        emu.u.reg_write(A5, 1)
        stop = FLASH + (0x0DA48 if cs == 1 else 0x0DA7E)
        emu.run(FLASH + 0x0DA08, stop=stop)
        return bytes(emu.u.mem_read(ep0_buf, length))

    get_min = struct.unpack("<h", ep0_uac_get(0x82, 2, 2))[0]
    get_max = struct.unpack("<h", ep0_uac_get(0x83, 2, 2))[0]
    get_res = struct.unpack("<h", ep0_uac_get(0x84, 2, 2))[0]
    get_cur_vol = struct.unpack("<h", ep0_uac_get(0x81, 2, 2))[0]
    get_cur_mute = ep0_uac_get(0x81, 1, 1)[0]
    assert (get_min, get_max, get_res) == (-11520, 0, 1)
    assert get_cur_vol == -2792 and get_cur_mute == 0

    def ep0_uac_set(cs: int, payload: bytes) -> None:
        emu.write_u(ep0_ctx + 0x18, 0, 1)
        emu.write_u(ep0_ctx + 0x22, 0x21, 1)
        emu.write_u(ep0_ctx + 0x23, 0x01, 1)
        emu.write_u(ep0_ctx + 0x24, cs << 8, 2)
        emu.write_u(ep0_ctx + 0x26, 2 << 8, 2)
        emu.write_u(ep0_ctx + 0x28, len(payload), 2)
        emu.u.reg_write(S0, ep0_ctx)
        emu.run(FLASH + 0x0DCE4, stop=FLASH + 0x0DCFE)
        assert emu.read_u(ep0_ctx + 0x18) == 2

        emu.u.mem_write(ep0_buf, payload)
        emu.write_u(usb_sie + 0x58, len(payload), 4)
        emu.u.reg_write(S0, ep0_ctx)
        emu.u.reg_write(S2, usb_sie)
        emu.u.reg_write(A3, 2)
        emu.u.reg_write(A5, ep0_buf)
        emu.run(FLASH + 0x0D6F4, stop=FLASH + 0x0D728)
        assert emu.read_u(ep0_ctx + 0x18) == 0

    uac_table = struct.unpack_from("<17h", xcod, 0x0D270)
    vol_trace = []
    emu.calls.clear()
    for exp_step, db_q88 in enumerate(uac_table):
        emu.calls.pop("soft_vol_set_target", None)
        ep0_uac_set(2, struct.pack("<h", db_q88))
        assert emu.read_u(0x4E4F1) == exp_step, f"db={db_q88}: 0x4E4F1={emu.read_u(0x4E4F1)} != {exp_step}"
        assert emu.read_u(0x6200D) == exp_step
        assert emu.read_i16(0x6200A) == db_q88
        got_q15 = emu.calls["soft_vol_set_target"][-1][0]
        assert struct.unpack("<h", ep0_uac_get(0x81, 2, 2))[0] == db_q88
        vol_trace.append((exp_step, db_q88, hex(got_q15)))

    ep0_uac_set(2, struct.pack("<h", 0))
    assert emu.read_u(0x4E4F1) == 16 and emu.calls["soft_vol_set_target"][-1][0] == 0x65AB
    assert vol_trace[0][2] == "0x0" and vol_trace[16][2] == "0x65ab"

    ep0_uac_set(2, struct.pack("<h", 256))
    assert emu.read_u(0x4E4F1) == 16 and emu.read_i16(0x6200A) == 0

    ep0_uac_set(1, b"\x01")
    assert emu.read_u(0x6200C) == 1 and ep0_uac_get(0x81, 1, 1)[0] == 1
    assert len(emu.calls.get("hw_spk_mute", [])) == 1

    ep0_uac_set(1, b"\x00")
    assert emu.read_u(0x6200C) == 0 and ep0_uac_get(0x81, 1, 1)[0] == 0
    assert len(emu.calls.get("hw_spk_unmute", [])) == 1

    assert len(emu.calls.get("cm_write", [])) == 17 and all(c == (0x4E4F1, 4, 1) for c in emu.calls["cm_write"])
    assert "cm_sync" not in emu.calls, f"Unexpected NOR flash param_sync during UAC volume/mute: {emu.calls}"

    return {
        "stock_desc": stock_desc,
        "patched_desc": patched_desc,
        "patched_asm": patched_asm,
        "stock_desc_len": len(stock_desc),
        "stock_ac_len": stock_parsed["ac_header"]["wTotalLength"],
        "patched_desc_len": len(patched_desc),
        "patched_ac_len": patched_parsed["ac_header"]["wTotalLength"],
        "patch_bytes_changed": sum(sum(a != b for a, b in zip(o, n)) for _, o, n, _ in UAC_FU_PATCH),
        "repacked_poc_sha256": fot_tool.sha256_hex(repacked_poc),
        "ep0_get_min_max_res": (get_min, get_max, get_res),
        "ep0_vol_trace": vol_trace,
        "ep0_mute_calls": (len(emu.calls["hw_spk_mute"]), len(emu.calls["hw_spk_unmute"])),
        "ep0_cm_write_count": len(emu.calls["cm_write"]),
        "ep0_cm_sync_count": len(emu.calls.get("cm_sync", [])),
    }


def _resolve_firmware_dir(cli_dir: Path | None) -> Path:
    if cli_dir is not None:
        return cli_dir
    env_dir = os.environ.get("MM3A_OFFICIAL_FW_DIR")
    if env_dir:
        return Path(env_dir)
    return DEFAULT_FIRMWARE_DIR


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument(
        "--firmware-dir",
        type=Path,
        default=None,
        help=(
            "Directory containing official MM3A-{1.2.3,1.2.4,1.2.5}.fot files "
            "(overrides MM3A_OFFICIAL_FW_DIR; defaults to firmware/assets/official)"
        ),
    )
    parser.add_argument(
        "--require-firmware",
        action="store_true",
        help="Fail with non-zero exit code if stock .fot files or emulator dependencies are absent",
    )
    parser.add_argument("--verbose", action="store_true", help="Print full UAC descriptor hex dumps and patch table")
    args = parser.parse_args(argv)

    fw_dir = _resolve_firmware_dir(args.firmware_dir)
    missing = [name for name in REQUIRED_FOT_FILES if not (fw_dir / name).is_file()]
    if missing:
        msg = (
            f"[SKIP] Stock MM3A .fot files not found in `{fw_dir}` (missing: {', '.join(missing)}).\n"
            "Proprietary stock firmware is not committed to git.\n"
            "Provide official MM3A-{1.2.3,1.2.4,1.2.5}.fot via --firmware-dir <dir> or MM3A_OFFICIAL_FW_DIR=<dir>."
        )
        print(msg, file=sys.stderr if args.require_firmware else sys.stdout)
        return 1 if args.require_firmware else 0

    if _EMU_IMPORT_ERROR is not None:
        msg = (
            f"[SKIP] Missing Python emulator dependencies ({_EMU_IMPORT_ERROR}).\n"
            "Install `unicorn` and `capstone` inside a virtual environment to run the RV32IMC verification suite."
        )
        print(msg, file=sys.stderr if args.require_firmware else sys.stdout)
        return 1 if args.require_firmware else 0

    print(f"=== MOONDROP MM3A Offline Unicorn RV32IMC Verification Suite (fw_dir={fw_dir}) ===")

    r1 = check_1_fot_diff_xres(fw_dir)
    print(
        f"[PASS] Check 1 — FOT Round-Trip, 3-Way Diff & XRES: "
        f"versions={r1['roundtrip_versions']} lossless=True, "
        f"1.2.3->1.2.4_diff={len(r1['diff_123_124'])}B, "
        f"LED_sites={r1['led_verified']}/7, XRES={r1['xres_count']} entries "
        f"(en_aux_mode.mp3={r1['en_aux_mode_mp3'][1]}B @ {r1['en_aux_mode_mp3'][0]:#x}, "
        f"hifi4_sram.bin={r1['hifi4_sram_bin'][1]}B @ {r1['hifi4_sram_bin'][0]:#x})"
    )

    r2 = check_2_acm8625s_crossover_safety(r1["xcod_125"])
    print(
        f"[PASS] Check 2 — Dual ACM8625S Crossover Safety Proof: "
        f"96kHz diff={r2['96kHz']['diff_bytes']}B (P04:20..2F only, Ch1 100Hz={r2['96kHz']['ch1_100Hz_dB']}dB / "
        f"10kHz={r2['96kHz']['ch1_10kHz_dB']}dB, Ch2 100Hz={r2['96kHz']['ch2_100Hz_dB']}dB / "
        f"10kHz={r2['96kHz']['ch2_10kHz_dB']}dB); "
        f"48kHz diff={r2['48kHz']['diff_bytes']}B (P04:20..2F only, 30/30 biquads identical)"
    )

    r3 = check_3_hid_4b_unicorn(r1["xcod_125"])
    print(
        f"[PASS] Check 3 — Unicorn USB HID 0x4B Dispatcher (0x1000C048): "
        f"PRE_GAIN unit PROVEN 1/60 dB {[(a, b, c) for a, b, c, _ in r3['pregain_cases'][:3]]}, "
        f"posts 0x794 -> cm_save_page(changed={r3['event_0x794_changed_commits']}, "
        f"repeat={r3['event_0x794_repeat_commits']}); "
        f"0x01/0x04=noop; 0x30 GET={r3['lr_get_prefix']} (reply[3]==0x00) SET_reinit={r3['lr_set_called_reinit']}; "
        f"0x39 dropped@{r3['cmd_0x39_dropped_at']}; rep0x54 dropped@{r3['report_0x54_dropped_at']}"
    )

    r4 = check_4_ble_gaia_unicorn(r1["xcod_125"])
    print(
        f"[PASS] Check 4 — Unicorn Stock BLE GAIA (0x10028176): "
        f"F30 SET={r4['f30_set_on_rsp']} GET={r4['f30_get_rsp']} acm_reinit={r4['f30_acm_reinit_calls']}; "
        f"F5 SET={r4['f5_set_music_rsps']} GET={r4['f5_get_rsp']} "
        f"eq_apply={r4['f5_eq_apply_calls']} eq_save={r4['f5_eq_save_calls']}"
    )

    r5 = check_5_uac_fu_restoration_and_ep0(r1["xcod_125"], r1["fot_125"])
    print(
        f"[PASS] Check 5 — Unicorn UAC Feature Unit ID=2 Restoration PoC & EP0 Controls: "
        f"stock={r5['stock_desc_len']}B (AC={r5['stock_ac_len']}B, no FU) -> "
        f"patched={r5['patched_desc_len']}B (AC={r5['patched_ac_len']}B, IT1->FU2(0x03)->OT3, "
        f"{r5['patch_bytes_changed']}B in-place patch, PoC FOT SHA={r5['repacked_poc_sha256'][:16]}...); "
        f"EP0 MIN/MAX/RES={r5['ep0_get_min_max_res']}, 17/17 steps 0..16 verified "
        f"(step0={r5['ep0_vol_trace'][0][2]}..step16={r5['ep0_vol_trace'][16][2]}), "
        f"mute/unmute={r5['ep0_mute_calls']}, cm_write={r5['ep0_cm_write_count']}, cm_sync={r5['ep0_cm_sync_count']}"
    )
    if args.verbose:
        print("\n--- UAC Feature Unit ID=2 Restoration Patch (10 instructions, 13 changed bytes) ---")
        for off, old_h, new_h, old_a, new_a in r5["patched_asm"]:
            print(f"  0x{FLASH + off:08x} (+0x{off:05x}): {old_h:<8s} -> {new_h:<8s}  |  {old_a:<24s} -> {new_a}")
        print(f"\nStock Config Descriptor ({len(r5['stock_desc'])} B):\n  {r5['stock_desc'].hex()}")
        print(f"\nPatched Config Descriptor ({len(r5['patched_desc'])} B):\n  {r5['patched_desc'].hex()}")
        print(f"\nEP0 SET_CUR 17-step trace:\n  {r5['ep0_vol_trace']}")

    print("=== ALL 5 VERIFICATION CHECKS PASSED ===")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
