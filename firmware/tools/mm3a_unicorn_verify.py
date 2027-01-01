#!/usr/bin/env python3
"""MOONDROP MM3A 1.2.3/1.2.4/1.2.5 原厂与 v2/v2.1 补丁固件离线 Unicorn RV32IMC 验证套件。

原厂实证校验项（Check 1..5）：
  Check 1: 1.2.3/1.2.4/1.2.5 FOT 往返重打包、三版本差异、LED 降亮度与 XRES 完整性
  Check 2: 双 ACM8625S 分频安全数学证明
  Check 3: Unicorn 执行 USB HID 0x4B 分发器（0x1000C048）、PRE_GAIN 单位与 0x794 Flash 同步
  Check 4: Unicorn 执行原厂 BLE GAIA 实时控制（0x10028176，Feature 30 与 Feature 5）
  Check 5: Unicorn 端到端验证 macOS 原生 UAC Feature Unit ID=2 恢复与 EP0 UAC 控制

自定义固件 v2/v2.1 实证回归套件（传入 --patched-fot 与 --profile，可选 --silent-fot）：
  Case U-01: Module A UAC1 Feature Unit ID=2（203 B 描述符 + 17/17 档 EP0 零 Flash 写入）
  Case U-02: Module B 零 Flash 磨损门控 + HID 0x01/0x04/0x24/0x26/0x2D/0x2E/0x30/0x39 + 0x3A 阻断 + Mode 19->6
  Case U-03: R0/R1 动态休眠、BT 断连超时、WS2812B LED 缩放/RGB、冷启 NVRAM 读取与默认源恢复
  Case U-04: Module C Guard v2 白名单、usb_keepalive_en 联动与 GAIA F31 (op 0x01..0x09, <=20 B)
  Case U-05: Module D 250 ms + .hook_01b6ca 关中断 + RAM sw_reset_kick(4) + power_on_check_do 正负对抗 + v2_ota_disc_guard
  Case U-06: v2.1 扩展 HID 0x3B/0x3C/0x3D（真 0x2B/0x2C 派发、真 0x10055106 非 TWS 延迟、有界同步轮询与 v2-debug 0x3E）
  Case U-RT: 1,674 块双槽 NOR Flash 往返（1.2.5 -> v2 -> 1.2.5，保 0xE037 6 B ID 与 22 B 校准）+ XRES 静音包校验

通过以下方式指定官方原厂固件目录：
  --firmware-dir /path/to/official/firmware
或环境变量：
  MM3A_OFFICIAL_FW_DIR=/path/to/official/firmware

若缺少专有原厂 .fot 文件（例如无资产的公共 CI），脚本默认打印指引并正常退出；传入 --require-firmware 时返回非零退出码。
"""
from __future__ import annotations

import argparse
import cmath
import math
import os
from pathlib import Path
import struct
import sys
import tempfile

TOOLS_DIR = Path(__file__).resolve().parent
REPO_FIRMWARE_DIR = TOOLS_DIR.parent
DEFAULT_FIRMWARE_DIR = REPO_FIRMWARE_DIR / "assets" / "official"
DEFAULT_PROFILES_DIR = REPO_FIRMWARE_DIR / "patches" / "profiles"

if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import build_patch  # noqa: E402
import manifest_loader  # noqa: E402
from manifest_loader import FOT_BLOCK_SIZE, XCOD_XIP_BASE_VA  # noqa: E402
import mm3a_fot_tool as fot_tool  # noqa: E402

MANIFEST = manifest_loader.load_manifest()
REQUIRED_FOT_FILES = tuple(item.local_file for item in MANIFEST.firmware_versions if item.local_file)

# USB 描述符类型、HID 0x4B / GAIA / ACM8625S / UAC1 协议与硬件边界常量。
USB_DESC_CONFIGURATION = 0x02
USB_DESC_INTERFACE = 0x04
USB_DESC_ENDPOINT = 0x05
USB_DESC_HID = 0x21
USB_DESC_CS_INTERFACE = 0x24
USB_DESC_CS_ENDPOINT = 0x25
HID_REPORT_ID = 0x4B
HID_OP_WRITE = 0x01
HID_OP_READ = 0x80
GAIA_VENDOR_MOONDROP = 0x001D
ACM_INIT_TABLE_PAIRS = 1845
ACM_BIQUAD_Q27_SCALE = float(1 << 27)
UAC_VOL_MIN_Q88 = -11520
UAC_VOL_STEPS = 17

try:
    from capstone import Cs, CS_ARCH_RISCV, CS_MODE_RISCV32, CS_MODE_RISCVC
    from unicorn import Uc, UC_ARCH_RISCV, UC_HOOK_CODE, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE, UC_MODE_RISCV32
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
        UC_RISCV_REG_T1 as T1,
        UC_RISCV_REG_T2 as T2,
        UC_RISCV_REG_T3 as T3,
        UC_RISCV_REG_T4 as T4,
        UC_RISCV_REG_TP as TP,
    )
    _EMU_IMPORT_ERROR: Exception | None = None
except ImportError as exc:
    _EMU_IMPORT_ERROR = exc
    Cs = None  # type: ignore[assignment]
    Uc = None  # type: ignore[assignment]
    A0 = A1 = A2 = A3 = A4 = A5 = PC = RA = 0
    S0 = S1 = S2 = S3 = S4 = S5 = S6 = S7 = S8 = S9 = S10 = S11 = SP = T0 = T1 = T2 = T3 = T4 = TP = 0
    CS_ARCH_RISCV = CS_MODE_RISCV32 = CS_MODE_RISCVC = 0
    UC_ARCH_RISCV = UC_HOOK_CODE = UC_HOOK_MEM_WRITE = UC_MODE_RISCV32 = 0

FLASH = XCOD_XIP_BASE_VA
TP_BASE = 0x84800
STACK_TOP = 0x78000
DONE = FLASH + 0x97F00

# 相对于 tp = 0x84800 的 Bluetrum Mask ROM push/pop millicode 精确寄存器集合（严格对齐实机硅片）。
CALLEE_SAVED = (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11)
S_REGS = (S0, S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11)
S_REG_NAMES = tuple(f"s{i}" for i in range(12))
ROM_PUSH_REGS: dict[int, tuple[int, ...]] = {
    0x8488C: (RA,),
    0x84884: (RA, S0),
    0x8487A: (RA, S0, S1),
    0x8486E: (RA, S0, S1, S2),
    0x84860: (RA, S0, S1, S2, S3),
    0x84850: (RA, S0, S1, S2, S3, S4),
    0x8483E: (RA, S0, S1, S2, S3, S4, S5),
    0x8482A: (RA, S0, S1, S2, S3, S4, S5, S6),
    0x84814: (RA, S0, S1, S2, S3, S4, S5, S6, S7),
    0x847FC: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8),
    0x847F8: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9, S10),
    0x847E0: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9),
    0x847DC: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9),
    0x847C0: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9, S10),
    0x847A0: CALLEE_SAVED,
}
ROM_POP_REGS: dict[int, tuple[int, ...]] = {
    0x848C2: (RA,),
    0x848BE: (RA, S0),
    0x848BA: (RA, S0, S1),
    0x848B6: (RA, S0, S1, S2),
    0x848B2: (RA, S0, S1, S2, S3),
    0x848AE: (RA, S0, S1, S2, S3, S4),
    0x848AA: (RA, S0, S1, S2, S3, S4, S5),
    0x848A6: (RA, S0, S1, S2, S3, S4, S5, S6),
    0x848A2: (RA, S0, S1, S2, S3, S4, S5, S6, S7),
    0x8489E: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8),
    0x8489A: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9),
    0x84896: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9, S10),
    0x84892: CALLEE_SAVED,
}
ROM_PUSH = set(ROM_PUSH_REGS.keys())
ROM_POP = set(ROM_POP_REGS.keys())
ROM_STUBS = {
    0x84004,  # printf
    0x84040,  # memset
    0x84044,  # memcpy
    0x84048,  # memcmp
    0x84050,  # strlen
    0x840B4,  # msg_enqueue(msg_id)
    0x840DE,  # bswap16
    0x84B64,  # ble_att_notify
    0x84CD4,  # __truncdfsf2 (IEEE-754 double -> float)
    0x84CD8,  # __extendsfdf2 (IEEE-754 float -> double)
    0x84CDC,  # __clzsi2（前导零计数，供软浮点例程调用）
}


def _sext8(val: int) -> int:
    val &= 0xFF
    return val - 0x100 if (val & 0x80) else val


def _sext16(val: int) -> int:
    val &= 0xFFFF
    return val - 0x10000 if (val & 0x8000) else val


def _u32(val: int) -> int:
    return val & 0xFFFFFFFF


class RV32Emulator:
    """面向 MM3A 1.2.5 XCOD 例程的可复用 Unicorn RV32IMC 仿真脚手架。"""

    def __init__(self, xcod: bytes) -> None:
        self.xcod = xcod
        self.u = Uc(UC_ARCH_RISCV, UC_MODE_RISCV32)
        self.u.mem_map(0, 0x100000)
        self.u.mem_map(FLASH, 0xA0000)
        self.u.mem_write(FLASH, xcod)
        # 重定位 XCOD 0x01400..0x033FF (8 KiB) -> RAM 0x00016000..0x00017FFF（由 0x10031144 拷贝）。
        self.u.mem_write(0x16000, xcod[0x1400:0x3400])
        # 重定位低地址 XCOD 中的 RAM 常驻代码（0x00000..0x0AFFF -> RAM 0x20C00..0x2BBFF）。
        self.u.mem_write(0x20C00, xcod[:0xB000])
        for addr in ROM_PUSH | ROM_POP | ROM_STUBS | {DONE}:
            self.u.mem_write(addr, b"\x82\x80")

        self.frames: list[tuple[tuple[int, ...], tuple[int, ...]]] = []
        self.seen_offs: set[int] = set()
        self.messages: list[int] = []
        self.hid_replies: list[bytes] = []
        self.ble_notifications: list[bytes] = []
        self.calls: dict[str, list[tuple[int, ...]]] = {}
        self.custom_hooks: dict[int, callable] = {}
        self.stopped_by_hook: bool = False
        self.abi_checked_calls: int = 0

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

        if addr in ROM_PUSH_REGS:
            regs = ROM_PUSH_REGS[addr]
            self.frames.append((regs, tuple(u.reg_read(r) for r in regs)))
            u.reg_write(PC, u.reg_read(T0))
            return
        if addr in ROM_POP_REGS:
            if not self.frames:
                raise RuntimeError(f"ROM pop {addr:#x} 发生空栈下溢")
            pushed_regs, saved = self.frames.pop()
            pop_regs = ROM_POP_REGS[addr]
            if len(pop_regs) != len(pushed_regs):
                raise RuntimeError(
                    f"ROM push/pop 寄存器数量不匹配：push={len(pushed_regs)}, pop={len(pop_regs)} @ {addr:#x}"
                )
            for reg, val in zip(pop_regs, saved):
                u.reg_write(reg, val)
            self.ret()
            return
        if addr == 0x84004:  # ROM 桩：printf
            self.ret(0)
            return
        if addr == 0x84040:  # ROM 桩：memset(dst, byte, n)
            dst, ch, n = u.reg_read(A0), u.reg_read(A1) & 0xFF, u.reg_read(A2)
            if n:
                u.mem_write(dst, bytes([ch]) * n)
            self.ret(dst)
            return
        if addr == 0x84044:  # ROM 桩：memcpy(dst, src, n)
            dst, src, n = u.reg_read(A0), u.reg_read(A1), u.reg_read(A2)
            if n:
                u.mem_write(dst, bytes(u.mem_read(src, n)))
            self.ret(dst)
            return
        if addr == 0x84048:  # ROM 桩：memcmp(a, b, n)
            a, b, n = u.reg_read(A0), u.reg_read(A1), u.reg_read(A2)
            ba, bb = bytes(u.mem_read(a, n)), bytes(u.mem_read(b, n))
            self.ret(0 if ba == bb else (-1 if ba < bb else 1))
            return
        if addr == 0x84050:  # ROM 桩：strlen
            s = bytes(u.mem_read(u.reg_read(A0), 256))
            self.ret(s.index(0))
            return
        if addr == 0x840B4:  # ROM 桩：msg_enqueue(msg_id)
            self.messages.append(u.reg_read(A0))
            self.ret(0)
            return
        if addr == 0x840DE:  # ROM 桩：bswap16
            v = u.reg_read(A0)
            self.ret(((v & 0xFF) << 8) | ((v >> 8) & 0xFF))
            return
        if addr == 0x84B64:  # ROM 桩：ble_att_notify
            data = bytes(u.mem_read(u.reg_read(A2), u.reg_read(A3)))
            self.ble_notifications.append(data)
            self.ret(0)
            return
        if addr == 0x84CD4:  # ROM 桩：__truncdfsf2(a0:a1 -> a0)
            d = struct.unpack("<d", struct.pack("<II", u.reg_read(A0), u.reg_read(A1)))[0]
            self.ret(struct.unpack("<I", struct.pack("<f", d))[0])
            return
        if addr == 0x84CD8:  # ROM 桩：__extendsfdf2(a0 -> a0:a1)
            f = struct.unpack("<f", struct.pack("<I", u.reg_read(A0)))[0]
            lo, hi = struct.unpack("<II", struct.pack("<d", f))
            u.reg_write(A1, hi)
            self.ret(lo)
            return
        if addr == 0x84CDC:  # ROM 桩：__clzsi2(a0)
            v = u.reg_read(A0) & 0xFFFFFFFF
            self.ret(32 - v.bit_length())
            return

        # 模拟原厂 XCOD/RAM 中出现的 Bluetrum 自定义 RV32 扩展指令。
        if size == 4 or (addr >= FLASH or 0x16000 <= addr < 0x18000 or 0x20C00 <= addr < 0x2BC00):
            word = int.from_bytes(u.mem_read(addr, 4), "little")
            opcode = word & 0x7F
            f3 = (word >> 12) & 0x7
            f7 = (word >> 25) & 0x7F
            if opcode == 0x03 and f3 == 7 and f7 in (0x10, 0x20):
                rd = (word >> 7) & 0x1F
                rs1 = (word >> 15) & 0x1F
                rs2 = (word >> 20) & 0x1F
                nbytes = 4 if f7 == 0x10 else 1
                val = self.read_u(_u32(u.reg_read(A0 - 10 + rs1) + u.reg_read(A0 - 10 + rs2)), nbytes)
                u.reg_write(A0 - 10 + rd, val)
                u.reg_write(PC, addr + 4)
                return
            if opcode == 0x33 and f7 == 0x08 and f3 in (4, 6):
                rd = (word >> 7) & 0x1F
                rs1 = (word >> 15) & 0x1F
                raw_v = u.reg_read(A0 - 10 + rs1)
                v = _sext16(raw_v) if f3 == 4 else _sext8(raw_v)
                u.reg_write(A0 - 10 + rd, _u32(v))
                u.reg_write(PC, addr + 4)
                return
            if opcode == 0x33 and f7 == 0x02 and f3 == 5:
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
            # Bluetrum 自定义位域清零/置位指令（经 1.2.5 反汇编实证：sw_reset_kick / sw_reset_source_get / power_on_check_do）：
            #   0xca873733: a4 &= ~(0x1F << 8)   [RAM 0x0002887C sw_reset_kick]
            #   0xc2c74733: a4 |= BIT(12)        [RAM 0x00028884 sw_reset_kick]
            #   0xca87b7b3: a5 &= ~(0x1F << 8)   [0x100361C2 / 0x1002514C / 0x100252EA]
            #   0xc387b7b3: a5 &= ~BIT(24)       [0x1002515C power_on_check_do RTCCON13]
            if word == 0xCA873733:
                u.reg_write(A4, _u32(u.reg_read(A4) & ~0x1F00))
                self.record("bluetrum_bitop", addr, word)
                u.reg_write(PC, addr + 4)
                return
            if word == 0xC2C74733:
                u.reg_write(A4, _u32(u.reg_read(A4) | 0x1000))
                self.record("bluetrum_bitop", addr, word)
                u.reg_write(PC, addr + 4)
                return
            if word == 0xCA87B7B3:
                u.reg_write(A5, _u32(u.reg_read(A5) & ~0x1F00))
                self.record("bluetrum_bitop", addr, word)
                u.reg_write(PC, addr + 4)
                return
            if word == 0xC387B7B3:
                u.reg_write(A5, _u32(u.reg_read(A5) & ~(1 << 24)))
                self.record("bluetrum_bitop", addr, word)
                u.reg_write(PC, addr + 4)
                return

        if addr >= FLASH:
            self.seen_offs.add(addr - FLASH)

    def run(
        self,
        start: int,
        stop: int = DONE,
        args: tuple[int, ...] = (),
        max_insns: int = 200000,
        *,
        expect_halt: bool = False,
        check_callee_saved: bool | None = None,
        seed_sentinels: bool = False,
    ) -> int:
        self.u.ctl_remove_cache(FLASH, FLASH + 0xA0000)
        self.u.ctl_remove_cache(0, 0x100000)
        self.u.reg_write(RA, stop)
        self.u.reg_write(SP, STACK_TOP)
        self.u.reg_write(TP, TP_BASE)
        self.frames.clear()
        self.stopped_by_hook = False
        if seed_sentinels:
            for idx, reg in enumerate(S_REGS):
                self.u.reg_write(reg, 0x5A10_0000 | (idx + 1))
        for idx, val in enumerate(args):
            self.u.reg_write(A0 + idx, _u32(val))
        enforce_abi = (stop == DONE and not expect_halt) if check_callee_saved is None else check_callee_saved
        entry_sp = self.u.reg_read(SP)
        entry_s = tuple(self.u.reg_read(r) for r in S_REGS)
        try:
            self.u.emu_start(start, stop, count=max_insns)
        except Exception as exc:
            pc = self.u.reg_read(PC)
            raise RuntimeError(f"Unicorn 在 PC={pc:#010x}（off={pc - FLASH:#x}）执行 {start:#x} 时发生故障") from exc
        pc = self.u.reg_read(PC)
        if pc != stop and not (expect_halt and self.stopped_by_hook):
            raise RuntimeError(f"未到达停止点 stop={stop:#x}，实际停在 PC={pc:#x}")
        if not expect_halt:
            if self.frames:
                raise RuntimeError(f"ROM push/pop 栈帧未平衡，剩余：{len(self.frames)}")
            exit_sp = self.u.reg_read(SP)
            if exit_sp != entry_sp:
                raise RuntimeError(f"SP 未平衡：{exit_sp:#x} != {entry_sp:#x} (entry={start:#x})")
            if enforce_abi:
                exit_s = tuple(self.u.reg_read(r) for r in S_REGS)
                for name, before, after in zip(S_REG_NAMES, entry_s, exit_s):
                    if before != after:
                        raise RuntimeError(
                            f"被调用者保存寄存器 {name} 遭破坏（entry={start:#x}）：{before:#010x} -> {after:#010x}"
                        )
                self.abi_checked_calls += 1
        return self.u.reg_read(A0)


# Check 1：FOT 往返重打包、三版本差异、LED 降亮度与 XRES 完整性
def check_1_fot_diff_xres(fw_dir: Path) -> dict:
    expected_hashes = {
        item.version: item.sha256 for item in MANIFEST.firmware_versions if item.local_file
    }
    parsed: dict[str, fot_tool.FotImage] = {}
    for item in MANIFEST.firmware_versions:
        if not item.local_file:
            continue
        ver = item.version
        exp_sha = item.sha256
        raw = (fw_dir / item.local_file).read_bytes()
        assert len(raw) % FOT_BLOCK_SIZE == 0, f"{ver} 大小未按 {FOT_BLOCK_SIZE} B 块对齐"
        assert fot_tool.sha256_hex(raw) == exp_sha, f"{ver} SHA-256 不匹配"
        img = fot_tool.parse_fot(raw)
        rebuilt_xcod = fot_tool.repack_fot(raw, img.xcod)
        rebuilt_both = fot_tool.repack_fot(raw, img.xcod, img.xres)
        assert rebuilt_xcod == raw, f"{ver} 仅替换 XCOD 重打包不一致"
        assert rebuilt_both == raw, f"{ver} 同时替换 XCOD+XRES 重打包不一致"
        assert fot_tool.sha256_hex(rebuilt_both) == exp_sha
        parsed[ver] = img

    x123, x124, x125 = parsed["1.2.3"].xcod, parsed["1.2.4"].xcod, parsed["1.2.5"].xcod
    diffs_34 = [(i, x123[i], x124[i]) for i in range(len(x123)) if x123[i] != x124[i]]
    expected_34 = [(0x00C178, 0x30, 0x40), (0x0219A9, 0x02, 0x03), (0x0279EA, 0x30, 0x40)]
    assert diffs_34 == expected_34, f"1.2.3->1.2.4 差异异常：{diffs_34}"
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
        assert e.offset == cursor, f"{e.name} 前出现空洞：{e.offset:#x} != {cursor:#x}"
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


# Check 2：双 ACM8625S 分频安全数学证明
def _parse_acm_table(
    xcod: bytes, offset: int, n_pairs: int = ACM_INIT_TABLE_PAIRS
) -> list[tuple[int, int, int]]:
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
        assert (page, reg) in regmap, f"缺少 P{page:02x}:{reg:02x} 处的 Biquad 字节"
        stream.append(regmap[(page, reg)])
        reg += 1
        if reg > 0xFF:
            page += 1
            reg = 0x04

    biquads = []
    for i in range(30):
        words = struct.unpack_from(">5i", stream, i * 20)
        biquads.append(tuple(w / ACM_BIQUAD_Q27_SCALE for w in words))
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
        assert len(left) == len(right) == ACM_INIT_TABLE_PAIRS
        diffs = []
        for idx, (lw, rw) in enumerate(zip(left, right)):
            if lw != rw:
                assert lw[0] == rw[0] == 0x04 and lw[1] == rw[1] and 0x20 <= lw[1] <= 0x2F, (
                    f"第 {idx} 组存在非混音器差异：{lw} vs {rw}"
                )
                diffs.append((idx, lw[0], lw[1], lw[2], rw[2]))
        assert len(diffs) == 14, f"{rate_label}：期望 14 字节混音器差异，实际为 {len(diffs)}"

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
        assert ch1_100 < -100.0 and ch1_10k > -10.0, f"Ch1 频响异常：{ch1_100}, {ch1_10k}"
        assert ch2_100 > 0.0 and ch2_10k < -50.0, f"Ch2 频响异常：{ch2_100}, {ch2_10k}"
        diff_summary[rate_label] = {
            "diff_bytes": len(diffs),
            "ch1_100Hz_dB": round(ch1_100, 2),
            "ch1_10kHz_dB": round(ch1_10k, 2),
            "ch2_100Hz_dB": round(ch2_100, 2),
            "ch2_10kHz_dB": round(ch2_10k, 2),
        }

    return diff_summary


# Check 3：Unicorn 执行 USB HID 0x4B 分发器（0x1000C048）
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
        w_pkt = bytes([HID_REPORT_ID, HID_OP_WRITE, 0x23, 0x02]) + struct.pack("<h", raw_q88)
        w_reply, w_msgs = send_hid(w_pkt)
        assert w_reply is None
        assert w_msgs == [0x794], f"PRE_GAIN 写入 {raw_q88} 未投递 0x794 事件：{w_msgs}"
        stored_be = struct.unpack(">h", bytes(emu.u.mem_read(0x24FF2, 2)))[0]
        assert stored_be == exp_stored_1_60, (
            f"PRE_GAIN raw={raw_q88}：存储值={stored_be}（期望 1/60 dB 下为 {exp_stored_1_60}）"
        )
        r_reply, r_msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x23, 0x00]))
        assert r_reply is not None and len(r_reply) == 64 and not r_msgs
        assert r_reply[:4] == bytes([HID_REPORT_ID, HID_OP_READ, 0x23, 0x02])
        rb_q88 = struct.unpack("<h", r_reply[4:6])[0]
        assert rb_q88 == exp_readback_q88, f"PRE_GAIN 读回值异常：{rb_q88} != {exp_readback_q88}"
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
    assert "cm_save_page" not in emu794.calls, f"相同值重复写入不应触发 Flash 擦写：{emu794.calls}"

    emu794.calls.clear()
    emu794.u.mem_write(0x24FF2, struct.pack(">h", -2771))
    emu794.u.reg_write(S1, 0x4E4EC)
    emu794.run(FLASH + 0x1E1E2, stop=FLASH + 0x1E204)
    assert len(emu794.calls.get("cm_save_page", [])) == 1, emu794.calls

    for cmd in (0x01, 0x04):
        snap = bytes(emu.u.mem_read(0x4E400, 0x200))
        reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, cmd, 0x01, 0x01]))
        assert reply is None and not msgs
        assert 0x0C098 in emu.seen_offs
        assert bytes(emu.u.mem_read(0x4E400, 0x200)) == snap

    emu.calls.clear()
    emu.write_u(0x4E551, 0, 1)
    reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x30, 0x01, 0x01]))
    assert reply is None and not msgs
    assert emu.read_u(0x4E551) == 1
    assert "acm_i2s_reinit" not in emu.calls, "原厂 HID 0x30 SET 意外调用了 0x1001D6DA"
    lr_get_reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x30, 0x00]))
    assert lr_get_reply is not None and not msgs
    assert lr_get_reply[:5] == bytes([HID_REPORT_ID, HID_OP_READ, 0x30, 0x00, 0x01])
    assert lr_get_reply[3] == 0x00

    reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x39, 0x00]))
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


# Check 4：Unicorn 执行原厂 BLE GAIA 实时控制（0x10028176）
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

    vendor_prefix = struct.pack(">H", GAIA_VENDOR_MOONDROP)

    emu.write_u(0x4E551, 0, 1)
    rsp_lr_set1 = send_gaia(vendor_prefix + bytes.fromhex("3c0201"))
    assert emu.read_u(0x4E551) == 1
    assert emu.calls.get("acm_i2s_reinit") == [(1,)], f"期望 acm_i2s_reinit(1)，实际为 {emu.calls}"
    assert rsp_lr_set1 == [vendor_prefix + bytes.fromhex("3d02ff01")], [r.hex() for r in rsp_lr_set1]

    rsp_lr_get1 = send_gaia(vendor_prefix + bytes.fromhex("3c01"))
    assert rsp_lr_get1 == [vendor_prefix + bytes.fromhex("3d01ff01")], [r.hex() for r in rsp_lr_get1]

    rsp_lr_set0 = send_gaia(vendor_prefix + bytes.fromhex("3c0200"))
    assert emu.read_u(0x4E551) == 0
    assert emu.calls.get("acm_i2s_reinit") == [(1,), (0,)]
    assert rsp_lr_set0 == [vendor_prefix + bytes.fromhex("3d02ff00")]

    emu.write_u(0x4E4F4, 0, 1)
    rsp_eq_set = send_gaia(vendor_prefix + bytes.fromhex("0a0301"))
    assert emu.read_u(0x4E4F4) == 1
    assert emu.calls.get("eq_apply") == [(1,)]
    assert emu.calls.get("eq_save_nvram") == [(1,)]
    assert rsp_eq_set[0] == vendor_prefix + bytes.fromhex("0b0301"), [r.hex() for r in rsp_eq_set]
    assert len(rsp_eq_set) == 2 and rsp_eq_set[1] == vendor_prefix + bytes.fromhex("0a8101")

    rsp_eq_get = send_gaia(vendor_prefix + bytes.fromhex("0a02"))
    assert rsp_eq_get == [vendor_prefix + bytes.fromhex("0b0201")], [r.hex() for r in rsp_eq_get]

    return {
        "f30_set_on_rsp": rsp_lr_set1[0].hex(),
        "f30_get_rsp": rsp_lr_get1[0].hex(),
        "f30_acm_reinit_calls": emu.calls["acm_i2s_reinit"],
        "f5_set_music_rsps": [r.hex() for r in rsp_eq_set],
        "f5_get_rsp": rsp_eq_get[0].hex(),
        "f5_eq_apply_calls": emu.calls["eq_apply"],
        "f5_eq_save_calls": emu.calls["eq_save_nvram"],
    }


# Check 5：原生 macOS UAC Feature Unit ID=2 恢复 PoC 与 EP0 控制
# 从声明式配置 firmware/patches/profiles/v2-lite.toml 动态加载，避免跨脚本维护两份补丁字节。
def load_uac_fu_patch() -> list[tuple[int, bytes, bytes, str]]:
    profile = build_patch.load_profile(DEFAULT_PROFILES_DIR / "v2-lite.toml", MANIFEST)
    return [
        (p.xcod_offset, p.expect_bytes, p.patch_bytes, p.description)
        for p in profile.patches
        if p.module == "module_a_uac1_fu2"
    ]


UAC_FU_PATCH: list[tuple[int, bytes, bytes, str]] = load_uac_fu_patch()


def apply_uac_fu_patch(xcod: bytes) -> bytes:
    patched = bytearray(xcod)
    for off, old, new, desc in UAC_FU_PATCH:
        assert len(old) == len(new)
        actual = bytes(patched[off : off + len(old)])
        assert actual == old, f"补丁偏移 {off:#x}（{desc}）不匹配：{actual.hex()} != {old.hex()}"
        patched[off : off + len(new)] = new
    return bytes(patched)


def parse_usb_cfg_descriptor(blob: bytes) -> dict:
    assert len(blob) >= 9
    b_len, b_type, w_total, b_num_if, _b_cfg_val, _, _bm_attr, _b_max_pwr = struct.unpack_from("<BBHBBBBB", blob, 0)
    assert b_len == 9 and b_type == USB_DESC_CONFIGURATION, f"配置描述符头无效：len={b_len}，type={b_type}"
    assert w_total == len(blob), f"wTotalLength={w_total} 与实际长度 {len(blob)} 不一致"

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
        assert d_len >= 2 and pos + d_len <= len(blob), f"偏移 +{pos:#x} 处描述符异常，len={d_len}"
        d = blob[pos : pos + d_len]
        d_type = d[1]

        if d_type == USB_DESC_INTERFACE:
            assert d_len == 9
            _, _, if_num, alt, n_ep, cls, subcls, proto, _ = struct.unpack("<BBBBBBBBB", d)
            cur_if = {"if_num": if_num, "alt": alt, "n_ep": n_ep, "class": cls, "subclass": subcls, "proto": proto}
            interfaces.append(cur_if)
            if cls == 0x01 and subcls == 0x02:
                as_alts.append({"if_num": if_num, "alt": alt, "n_ep": n_ep, "rates": []})
        elif d_type == USB_DESC_CS_INTERFACE:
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
                    raise AssertionError(f"非预期的 AC CS 子类型 {subtype:#x}")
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
        elif d_type == USB_DESC_HID:
            assert d_len == 9 and cur_if is not None and cur_if["class"] == 0x03
            bcd_hid, _, _num_desc, rpt_type, rpt_len = struct.unpack_from("<HBBBH", d, 2)
            assert rpt_type == 0x22
            hid_desc = {"if_num": cur_if["if_num"], "bcdHID": bcd_hid, "report_len": rpt_len}
        elif d_type == USB_DESC_ENDPOINT:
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
        elif d_type == USB_DESC_CS_ENDPOINT:
            assert d_len == 7
        else:
            raise AssertionError(f"偏移 +{pos:#x} 处遇到非预期描述符类型 {d_type:#x}")
        pos += d_len

    assert pos == len(blob)
    unique_ifs = sorted({i["if_num"] for i in interfaces})
    assert len(unique_ifs) == b_num_if and unique_ifs == list(range(b_num_if))
    assert ac_header is not None and ac_header["wTotalLength"] == ac_cs_total, (
        f"AC wTotalLength={ac_header['wTotalLength']} 与实际 CS 字节数 {ac_cs_total} 不一致"
    )
    for ent in ac_entities.values():
        if "source_id" in ent:
            assert ent["source_id"] in ac_entities, f"{ent} 中存在悬空 bSourceID={ent['source_id']}"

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


def _verify_uac_ep0_on_xcod(xcod: bytes, *, is_debug: bool = False) -> dict:
    emu = RV32Emulator(xcod)
    emu.write_u(0x402B7, 16, 1)
    emu.write_u(0x4E4F1, 8, 1)
    emu.write_u(0x62016, 16, 1)
    emu.write_u(0x6201C, FLASH + 0x0D270, 4)
    emu.write_u(0x6200D, 8, 1)
    emu.write_u(0x6200A, struct.unpack("<H", struct.pack("<h", -2792))[0], 2)
    emu.write_u(0x6200C, 0, 1)
    # 初始化 v2-debug RAM 调试块为未武装（v2_debug_armed = 0）且环日志全零
    emu.write_u(0x2BBF4, 0, 1)
    emu.write_u(0x2BBFA, 0, 1)
    emu.u.mem_write(0x2BBFB, b"\x00" * 5)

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
    assert (get_min, get_max, get_res) == (UAC_VOL_MIN_Q88, 0, 1)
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

    uac_table = struct.unpack_from(f"<{UAC_VOL_STEPS}h", xcod, 0x0D270)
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

    max_step = UAC_VOL_STEPS - 1
    ep0_uac_set(2, struct.pack("<h", 0))
    assert emu.read_u(0x4E4F1) == max_step and emu.calls["soft_vol_set_target"][-1][0] == 0x65AB
    assert vol_trace[0][2] == "0x0" and vol_trace[max_step][2] == "0x65ab"

    ep0_uac_set(2, struct.pack("<h", 256))
    assert emu.read_u(0x4E4F1) == max_step and emu.read_i16(0x6200A) == 0

    ep0_uac_set(1, b"\x01")
    assert emu.read_u(0x6200C) == 1 and ep0_uac_get(0x81, 1, 1)[0] == 1
    assert len(emu.calls.get("hw_spk_mute", [])) == 1

    ep0_uac_set(1, b"\x00")
    assert emu.read_u(0x6200C) == 0 and ep0_uac_get(0x81, 1, 1)[0] == 0
    assert len(emu.calls.get("hw_spk_unmute", [])) == 1

    assert len(emu.calls.get("cm_write", [])) == UAC_VOL_STEPS and all(c == (0x4E4F1, 4, 1) for c in emu.calls["cm_write"])
    assert "cm_sync" not in emu.calls, f"UAC 音量/静音操作意外触发了 SPI NOR Flash 同步：{emu.calls}"
    # 未武装（v2_debug_armed == 0）下全量 EP0 必须产生 0 次环形日志写入
    assert emu.read_u(0x2BBFA) == 0 and bytes(emu.u.mem_read(0x2BBFB, 5)) == b"\x00" * 5, (
        "未武装状态下 UAC1 EP0 意外写入了调试环形日志"
    )

    ep0_trace_events: list[int] = []
    if is_debug:
        # 武装（v2_debug_armed == 1）：验证全部 5 类 EP0 事件码精确入环、环形回绕与 UAC1 行为 100% 不变
        emu.write_u(0x2BBF4, 1, 1)
        emu.write_u(0x2BBFA, 0, 1)
        emu.u.mem_write(0x2BBFB, b"\x00" * 5)

        def read_ring_snapshot() -> tuple[int, bytes]:
            return emu.read_u(0x2BBFA), bytes(emu.u.mem_read(0x2BBFB, 5))

        def run_ep0_get_checked(b_req: int, cs: int, length: int, *, stop_off: int | None = None) -> bytes:
            emu.write_u(ep0_ctx + 0x22, 0xA1, 1)
            emu.write_u(ep0_ctx + 0x23, b_req, 1)
            emu.write_u(ep0_ctx + 0x24, cs << 8, 2)
            emu.write_u(ep0_ctx + 0x26, 2 << 8, 2)
            emu.write_u(ep0_ctx + 0x28, length, 2)
            emu.u.mem_write(ep0_buf, b"\xAA" * 8)
            emu.u.reg_write(S0, ep0_ctx)
            emu.u.reg_write(A5, 1)
            # 核验钩子入口 0x0DA08 -> 0x0DA0C ABI 守恒
            emu.run(FLASH + 0x0DA08, stop=FLASH + 0x0DA0C, check_callee_saved=True)
            assert emu.u.reg_read(A0) == b_req and emu.u.reg_read(A5) == 1
            if stop_off is not None:
                emu.run(FLASH + 0x0DA0C, stop=FLASH + stop_off)
            return bytes(emu.u.mem_read(ep0_buf, length))

        def run_ep0_set_checked(cs: int, payload: bytes, *, run_data_stage: bool = True) -> None:
            emu.write_u(ep0_ctx + 0x18, 0, 1)
            emu.write_u(ep0_ctx + 0x22, 0x21, 1)
            emu.write_u(ep0_ctx + 0x23, 0x01, 1)
            emu.write_u(ep0_ctx + 0x24, cs << 8, 2)
            emu.write_u(ep0_ctx + 0x26, 2 << 8, 2)
            emu.write_u(ep0_ctx + 0x28, len(payload), 2)
            emu.u.reg_write(S0, ep0_ctx)
            # 核验钩子入口 0x0DCE4 -> 0x0DCE8 ABI 守恒
            emu.run(FLASH + 0x0DCE4, stop=FLASH + 0x0DCE8, check_callee_saved=True)
            assert emu.u.reg_read(A5) == (2 << 8)
            if run_data_stage:
                emu.run(FLASH + 0x0DCE8, stop=FLASH + 0x0DCFE)
                assert emu.read_u(ep0_ctx + 0x18) == 2
                emu.u.mem_write(ep0_buf, payload)
                emu.write_u(usb_sie + 0x58, len(payload), 4)
                emu.u.reg_write(S0, ep0_ctx)
                emu.u.reg_write(S2, usb_sie)
                emu.u.reg_write(A3, 2)
                emu.u.reg_write(A5, ep0_buf)
                emu.run(FLASH + 0x0D6F4, stop=FLASH + 0x0D728)
                assert emu.read_u(ep0_ctx + 0x18) == 0

        # 1) SET_MUTE (0xC1)
        run_ep0_set_checked(1, b"\x01")
        assert emu.read_u(0x6200C) == 1
        assert read_ring_snapshot() == (1, bytes([0xC1, 0, 0, 0, 0]))
        # 2) SET_VOL (0xC2)
        run_ep0_set_checked(2, struct.pack("<h", uac_table[8]))
        assert emu.read_u(0x4E4F1) == 8
        assert read_ring_snapshot() == (2, bytes([0xC1, 0xC2, 0, 0, 0]))
        # 3) GET_CUR cs=1 (0xC3)
        assert run_ep0_get_checked(0x81, 1, 1, stop_off=0x0DA48)[0] == 1
        assert read_ring_snapshot() == (3, bytes([0xC1, 0xC2, 0xC3, 0, 0]))
        # 4) GET_MIN / GET_MAX / GET_RES (0xC4)
        assert struct.unpack("<h", run_ep0_get_checked(0x82, 2, 2, stop_off=0x0DA7E))[0] == UAC_VOL_MIN_Q88
        assert read_ring_snapshot() == (4, bytes([0xC1, 0xC2, 0xC3, 0xC4, 0]))
        # 5) OTHER: GET_CUR cs=3 -> 0xCE（填满第 5 槽并回绕 head=0）
        run_ep0_get_checked(0x81, 3, 2, stop_off=None)
        assert read_ring_snapshot() == (0, bytes([0xC1, 0xC2, 0xC3, 0xC4, 0xCE]))
        # 6..9) 环回绕覆写验证：GET_MAX(0xC4), GET_RES(0xC4), GET_CUR cs=2(0xC3), OTHER(bReq=0x85 -> 0xCE), OTHER(SET cs=3 -> 0xCE)
        assert struct.unpack("<h", run_ep0_get_checked(0x83, 2, 2, stop_off=0x0DA7E))[0] == 0
        assert struct.unpack("<h", run_ep0_get_checked(0x84, 2, 2, stop_off=0x0DA7E))[0] == 1
        assert struct.unpack("<h", run_ep0_get_checked(0x81, 2, 2, stop_off=0x0DA7E))[0] == uac_table[8]
        run_ep0_get_checked(0x85, 2, 2, stop_off=None)
        run_ep0_set_checked(3, b"\x00", run_data_stage=False)
        assert read_ring_snapshot() == (0, bytes([0xC4, 0xC4, 0xC3, 0xCE, 0xCE]))
        ep0_trace_events = [0xC1, 0xC2, 0xC3, 0xC4, 0xCE]
        assert "cm_sync" not in emu.calls

    return {
        "ep0_get_min_max_res": (get_min, get_max, get_res),
        "ep0_vol_trace": vol_trace,
        "ep0_mute_calls": (len(emu.calls["hw_spk_mute"]), len(emu.calls["hw_spk_unmute"])),
        "ep0_cm_write_count": len(emu.calls["cm_write"]),
        "ep0_cm_sync_count": len(emu.calls.get("cm_sync", [])),
        "ep0_trace_events": ep0_trace_events,
    }


def _assert_uac_fu2_descriptor(patched_xcod: bytes) -> tuple[bytes, dict]:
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
    return patched_desc, patched_parsed


def _compute_info_checksum(boot_page: bytes | bytearray) -> int:
    """Bluetrum INFO 块 1 字节校验和：(-sum(page[0x100:0x10F] + page[0x110:0x23D])) & 0xFF。"""
    total = sum(boot_page[0x100:0x10F]) + sum(boot_page[0x110:0x23D])
    return (-total) & 0xFF


def _case_u02_module_b_hid_and_flash(xcod: bytes, is_full: bool, profile_id: int) -> dict:
    """Case U-02：Module B 零 Flash 磨损、HID 0x01/0x04/0x24/0x26/0x2D/0x2E/0x30/0x39、0x3A 阻断与 Mode 19->6。"""
    # 1) msg 0x794 Flash 磨损门控验证
    emu794 = RV32Emulator(xcod)
    emu794.u.mem_write(0x84270, b"\x82\x80")
    emu794.u.mem_write(0x84274, b"\x82\x80")
    emu794.write_u(0x4E4F4, 0x3F, 1)
    emu794.u.mem_write(0x24FF2, struct.pack(">h", -2633))
    emu794.write_u(0x2BBF0, 0, 1)  # v2_flash_commit_req = 0

    def stub0(name: str):
        def _h(e: RV32Emulator, _a: int) -> bool:
            e.record(name, e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2))
            e.ret(0)
            return True
        return _h

    def on_cm_page_offset(e: RV32Emulator, _a: int) -> bool:
        key = e.u.reg_read(A0)
        e.record("cm_page_offset", key, e.u.reg_read(A1))
        e.ret(0 if key == 0x800 else 0x80)
        return True

    def on_cm_save_page(e: RV32Emulator, _a: int) -> bool:
        e.record("cm_save_page", e.u.reg_read(A0))
        e.write_u(0x40588, 1, 1)
        e.ret(0)
        return True

    emu794.custom_hooks[0x84270] = stub0("mutex_lock")
    emu794.custom_hooks[0x84274] = stub0("mutex_unlock")
    emu794.custom_hooks[FLASH + 0x306E8] = on_cm_page_offset
    emu794.custom_hooks[FLASH + 0x3061E] = on_cm_save_page
    emu794.custom_hooks[FLASH + 0x215C0] = stub0("eq_apply")

    # 连续模拟 20 次 PRE_GAIN 变更后投递 0x794：必须 0 次写 Flash，仅调 eq_apply
    for idx in range(20):
        emu794.u.mem_write(0x24FF2, struct.pack(">h", -2633 - idx * 10))
        emu794.u.reg_write(S1, 0x4E4EC)
        emu794.run(FLASH + 0x1E1E2, stop=FLASH + 0x1DF5C)
    assert "cm_save_page" not in emu794.calls, f"v2 0x794 在未请求刷盘时不应写 Flash：{emu794.calls}"
    assert len(emu794.calls.get("eq_apply", [])) == 20

    # 置位 v2_flash_commit_req=1（模拟 HID 0x01/0x04）后再跑 0x794：执行刷盘并自动清零标志
    emu794.calls.clear()
    emu794.write_u(0x2BBF0, 1, 1)
    emu794.u.reg_write(S1, 0x4E4EC)
    emu794.run(FLASH + 0x1E1E2, stop=FLASH + 0x1DF5C)
    assert len(emu794.calls.get("cm_save_page", [])) == 2, f"显式刷盘应写入 PEQ+EQ 两页：{emu794.calls}"
    assert emu794.read_u(0x2BBF0) == 0, "刷盘完成后必须自动清零 v2_flash_commit_req"

    # 2) HID 0x4B 分发器完整验证（0x01/0x04/0x30/0x3A/0x2D + v2-full 0x39/0x24/0x26/0x2E）
    emu = RV32Emulator(xcod)
    nvram_store: dict[int, bytes] = {}

    def on_hid_send(e: RV32Emulator, _a: int) -> bool:
        buf, length = e.u.reg_read(A0), e.u.reg_read(A1)
        e.hid_replies.append(bytes(e.u.mem_read(buf, length)))
        e.ret(0)
        return True

    def on_cm_write(e: RV32Emulator, _a: int) -> bool:
        ptr, key, sz = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
        nvram_store[key] = bytes(e.u.mem_read(ptr, sz))
        e.record("cm_write", key, sz)
        e.ret(0)
        return True

    def on_cm_sync(e: RV32Emulator, _a: int) -> bool:
        e.record("cm_sync")
        e.ret(0)
        return True

    def on_set_vol(e: RV32Emulator, _a: int) -> bool:
        vol = e.u.reg_read(A0) & 0xFF
        e.write_u(0x4E4F1, vol, 1)
        e.record("bsp_set_volume", vol)
        e.ret(0)
        return True

    def on_uac_mute(e: RV32Emulator, _a: int) -> bool:
        m = e.u.reg_read(A0) & 0xFF
        flags = e.read_u(0x4E575)
        if m:
            if (flags & 0x02) == 0:
                e.write_u(0x4E575, flags | 0x02, 1)
                e.write_u(0x4E56D, 1, 1)
        else:
            if (flags & 0x02) != 0:
                e.write_u(0x4E575, flags & ~0x02, 1)
                e.write_u(0x4E56D, 0, 1)
        e.record("uac_mute", m)
        e.ret(0)
        return True

    emu.custom_hooks[FLASH + 0x0E46E] = on_hid_send
    emu.custom_hooks[FLASH + 0x1D6DA] = stub0("acm_i2s_reinit")
    emu.custom_hooks[FLASH + 0x308CA] = on_cm_write
    emu.custom_hooks[FLASH + 0x307B8] = on_cm_sync
    emu.custom_hooks[FLASH + 0x21020] = on_set_vol
    emu.custom_hooks[FLASH + 0x0C014] = on_uac_mute
    emu.custom_hooks[FLASH + 0x28560] = stub0("led_update")
    emu.custom_hooks[FLASH + 0x5D9BE] = lambda e, _a: (e.ret(2), True)[1]

    # 初始化默认 v2_cfg_t 镜像
    emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg()))

    def send_hid(packet: bytes) -> tuple[bytes | None, list[int]]:
        emu.hid_replies.clear()
        emu.messages.clear()
        emu.u.mem_write(0x64000, packet.ljust(64, b"\x00"))
        emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
        return (emu.hid_replies[-1] if emu.hid_replies else None), list(emu.messages)

    # HID 0x01 / 0x04 SET 置位 v2_flash_commit_req 并投递 0x794
    for cmd in (0x01, 0x04):
        emu.write_u(0x2BBF0, 0, 1)
        reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, cmd, 0x00]))
        assert reply is None and msgs == [0x794], f"HID {cmd:#x} 应投递 0x794：{msgs}"
        assert emu.read_u(0x2BBF0) == 1

    # HID 0x30 SET + GET（修复 Hub Gu() reply[3]==0x01 且调 0x1001D6DA + 有效 NVRAM CRC-8）
    emu.calls.clear()
    emu.write_u(0x4E551, 0, 1)
    reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x30, 0x01, 0x01]))
    assert reply is None and not msgs
    assert emu.read_u(0x4E551) == 1
    assert len(emu.calls.get("acm_i2s_reinit", [])) == 1
    assert len(emu.calls.get("cm_sync", [])) == 1
    assert 0xC0 in nvram_store and fot_tool.verify_v2_cfg_bytes(nvram_store[0xC0])
    assert fot_tool.decode_v2_cfg(nvram_store[0xC0]).flags & 0x01
    lr_reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x30, 0x00]))
    assert lr_reply is not None and lr_reply[:5] == bytes([0x4B, 0x80, 0x30, 0x01, 0x01])

    # HID 0x3A（永久禁止 E-15）GET 与 SET 均严格拒绝
    emu.calls.clear()
    for op in (HID_OP_READ, HID_OP_WRITE):
        reply, msgs = send_hid(bytes([HID_REPORT_ID, op, 0x3A, 0x01, 0x01]))
        assert reply is None and not msgs and not emu.calls, f"HID 0x3A (op={op:#x}) 未被拦截"

    # HID 0x2D 5 路输入源切换（GET 与 SET 2=AUX，拒绝 5；LEN=0 载荷位于 raw[4]，与 mm3a-switch/mm3a-protocol 对齐）
    emu.write_u(0x4E557, 1, 1)  # USB
    emu.write_u(0x4E4C0, 6, 1)  # MODE=6
    r2d, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x2D, 0x00]))
    assert r2d is not None and r2d[:5] == bytes([0x4B, 0x80, 0x2D, 0x00, 0x01])
    _, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x2D, 0x01, 0x02]))
    assert emu.read_u(0x4E4C0) == 7 and not msgs
    _, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x2D, 0x01, 0x05]))
    assert emu.read_u(0x4E4C0) == 7 and not msgs

    # Mode 19 -> 6 激活钩子（0x01EE3C -> M3）
    emu_m3 = RV32Emulator(xcod)
    emu_m3.write_u(0x4E4C0, 19, 1)
    emu_m3.u.reg_write(S0, 0x4E4C0)
    emu_m3.u.reg_write(A0, 1)
    emu_m3.run(FLASH + 0x1EE3C, stop=FLASH + 0x1EE4E)
    assert emu_m3.read_u(0x4E4C0) == 6, f"M3 未将 MODE 19 激活为 6：{emu_m3.read_u(0x4E4C0)}"

    # Mode != 19（MODE == 7 AUX）负向分支：M3 不得改写非等待态模式
    emu_m3_neg = RV32Emulator(xcod)
    emu_m3_neg.write_u(0x4E4C0, 7, 1)
    emu_m3_neg.u.reg_write(S0, 0x4E4C0)
    emu_m3_neg.u.reg_write(A0, 1)
    emu_m3_neg.run(FLASH + 0x1EE3C, stop=FLASH + 0x1EE4E)
    assert emu_m3_neg.read_u(0x4E4C0) == 7, (
        f"M3 在 MODE==7 时不得误改写：{emu_m3_neg.read_u(0x4E4C0)}"
    )

    # 端到端状态转换：AUX(MODE=7) -> HID 0x2D 切 USB 写 MODE=19 -> 重复 0x2D USB 幂等 -> M3 激活为 MODE=6
    emu.calls.clear()
    assert emu.read_u(0x4E4C0) == 7
    reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x2D, 0x01, 0x01]))
    assert reply is None and not msgs and emu.read_u(0x4E4C0) == 19, (
        f"HID 0x2D 切 USB 应写入 MODE=19，实际：{emu.read_u(0x4E4C0)}"
    )
    reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x2D, 0x01, 0x01]))
    assert reply is None and not msgs and not emu.calls and emu.read_u(0x4E4C0) == 19, (
        f"MODE=19 下重复下发 HID 0x2D USB 必须保持幂等：{emu.read_u(0x4E4C0)}"
    )
    emu.u.reg_write(S0, 0x4E4C0)
    emu.u.reg_write(A0, 1)
    emu.run(FLASH + 0x1EE3C, stop=FLASH + 0x1EE4E)
    assert emu.read_u(0x4E4C0) == 6, (
        f"HID 0x2D->MODE 19 后经 M3 应激活为 MODE=6，实际：{emu.read_u(0x4E4C0)}"
    )
    reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x2D, 0x01, 0x01]))
    assert reply is None and not msgs and emu.read_u(0x4E4C0) == 6, (
        f"MODE=6 下重复下发 HID 0x2D USB 必须保持幂等：{emu.read_u(0x4E4C0)}"
    )

    extra: dict[str, object] = {}
    if is_full:
        # HID 0x39 AUTO_SLEEP（SET 1 -> GET 4B 80 39 01 01）
        emu.calls.clear()
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x39, 0x01, 0x01]))
        r39, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x39, 0x00]))
        assert r39 is not None and r39[:5] == bytes([0x4B, 0x80, 0x39, 0x01, 0x01])
        assert emu.read_u(0x4E50C, 4) == 9000

        # HID 0x2E OFF_TIMER GET 读回修复（E-08）
        emu.write_u(0x4E514, 0xFFFFFFFF, 4)
        r2e_off, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x2E, 0x00]))
        assert r2e_off is not None and r2e_off[:6] == bytes([0x4B, 0x80, 0x2E, 0x02, 0x00, 0x00])
        emu.write_u(0x4E514, 1800, 4)
        r2e_on, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x2E, 0x00]))
        assert r2e_on is not None and r2e_on[:6] == bytes([0x4B, 0x80, 0x2E, 0x02, 0x01, 30])

        # HID 0x24 易失主音量与静音（零 Flash 写盘，验证冷启 SPK_MUTE_LO=1 且 0x4E575[1]=0 时上报 muted=0）
        emu.write_u(0x4E4F1, 12, 1)
        emu.write_u(0x4E56D, 1, 1)
        emu.write_u(0x4E575, 0x00, 1)
        emu.write_u(0x6200C, 0, 1)
        r24_boot, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x24, 0x00]))
        assert r24_boot is not None and r24_boot[:7] == bytes([0x4B, 0x80, 0x24, 0x03, 12, 0, 16])
        emu.calls.clear()
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x24, 0x02, 12, 1]))
        assert emu.calls.get("bsp_set_volume") == [(12,)]
        assert len(emu.calls.get("uac_mute", [])) == 1
        assert "cm_sync" not in emu.calls
        assert (emu.read_u(0x4E575) & 0x02) == 0x02
        r24, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x24, 0x00]))
        assert r24 is not None and r24[:7] == bytes([0x4B, 0x80, 0x24, 0x03, 12, 1, 16])

        # HID 0x26 page=0 24 B 快照与 page=1 VU 遥测（SYS+0x52 96 kHz = 10）
        emu.write_u(0x4E53E, 10, 1)  # 96 kHz
        emu.write_u(0x4E53B, 1, 1)   # LDAC on
        emu.write_u(0x14366, 0x1234, 2)
        emu.write_u(0x1436A, 0xFE10, 2)
        emu.write_u(0x14368, 0x5678, 2)
        r26_p0, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x00]))
        assert r26_p0 is not None and r26_p0[:6] == bytes([0x4B, 0x80, 0x26, 24, 0x20, profile_id])
        assert r26_p0[4 + 4] == 12 and r26_p0[4 + 17] == 10 and r26_p0[4 + 18] == 1
        r26_p1, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x01, 0x01]))
        assert r26_p1 is not None and r26_p1[:6] == bytes([0x4B, 0x80, 0x26, 24, 0x21, 0x01])
        assert struct.unpack_from("<HHHBB", r26_p1, 6) == (0x1234, 0xFE10, 0x5678, 10, 0x02)
        assert r26_p1[14] == 2  # bt_conn_state
        assert r26_p1[15] == 18 and r26_p1[16] == 0x01  # max_peq_bands=18, CAP_PEQ_18BAND
        extra = {
            "hid_39_get": r39[:5].hex(),
            "hid_2e_off": r2e_off[:6].hex(),
            "hid_24_get": r24[:7].hex(),
            "hid_26_p0_hdr": r26_p0[:6].hex(),
            "hid_26_p1_clip": r26_p1[13],
            "abi_checked_calls": emu.abi_checked_calls,
        }

    return {
        "pregain_20x_cm_save": 0,
        "explicit_commit_cm_save": 2,
        "hid_30_get": lr_reply[:5].hex(),
        "hid_3a_blocked": True,
        "mode_19_to_6": True,
        **extra,
    }


def _case_u03_sleep_led_nvram(xcod: bytes, is_full: bool) -> dict:
    """Case U-03：动态休眠（R0）、BT 断连超时、WS2812B 调光/RGB 与冷启 NVRAM 恢复。"""
    # 1) RAM 重定位休眠滴答（0x000244D8）与 BT 断连超时（0x1001E92C）
    emu = RV32Emulator(xcod)
    emu.custom_hooks[FLASH + 0x1F93C] = lambda e, _a: (e.record("amp_standby"), e.ret(0), True)[2]

    def tick_digital_silence() -> None:
        emu.write_u(0x4E4C0, 8, 1)    # MODE=8 (SPDIF 数字路：8-8=0 <= 1)
        emu.write_u(0x4E558, 0x55, 2)  # SYS+0x6C = prev sample
        emu.write_u(0x17E34, 0x55, 2)  # current sample == prev -> 静音
        emu.u.reg_write(S0, 0x4E4EC)
        emu.run(0x000244D8, stop=0x00024524)

    if not is_full:
        # v2-lite 静态禁休眠：0x244DE 无条件跳 0x24524，0x1001E92C 置 a4=-1
        emu.write_u(0x4E55A, 1, 1)
        tick_digital_silence()
        assert emu.read_u(0x4E55A) == 1 and "amp_standby" not in emu.calls
        emu.run(FLASH + 0x1E92C, stop=FLASH + 0x1E930)
        assert emu.u.reg_read(A4) == 0xFFFFFFFF
        return {"mode": "v2-lite-static-no-idle", "bt_disc_a4": "0xffffffff"}

    # v2-full / v2-debug：auto_sleep=0 跑 1200 次不休眠
    emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x00, sleep_timeout_sec=60)))
    emu.write_u(0x4E55A, 1, 1)  # SYS+0x6E = awake
    emu.write_u(0x4E548, 0, 1)  # SYS+0x5C = LED_BLANK
    emu.write_u(0x14244, 0, 2)
    for _ in range(1200):
        tick_digital_silence()
    assert emu.read_u(0x4E55A) == 1 and emu.read_u(0x4E548) == 0 and emu.read_u(0x604, 4) == 0
    assert "amp_standby" not in emu.calls

    # auto_sleep=1 + timeout=60 s：第 60 tick 熄灯，第 61 tick 进入待机
    emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x02, sleep_timeout_sec=60)))
    emu.write_u(0x14244, 0, 2)
    for _ in range(60):
        tick_digital_silence()
    assert emu.read_u(0x4E548) == 1 and emu.read_u(0x4E55A) == 1 and "amp_standby" not in emu.calls
    tick_digital_silence()
    assert emu.read_u(0x4E55A) == 0 and emu.read_u(0x604, 4) == 0x200
    assert len(emu.calls.get("amp_standby", [])) == 1

    # BT 断连超时动态判定（0x1001E92C）
    emu.run(FLASH + 0x1E92C, stop=FLASH + 0x1E930)
    assert emu.u.reg_read(A4) == 180
    emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x00)))
    emu.run(FLASH + 0x1E92C, stop=FLASH + 0x1E930)
    assert emu.u.reg_read(A4) == 0xFFFFFFFF

    # 2) WS2812B 亮度缩放与 24-bit 自定义 RGB（0x100285B8 单拍 + 0x10028560 多拍零频闪回归）
    emu_led = RV32Emulator(xcod)
    committed_rgbs: list[tuple[int, int, int]] = []

    def on_led_rgb_commit(e: RV32Emulator, _a: int) -> bool:
        committed_rgbs.append((e.read_u(0x1434C), e.read_u(0x14348), e.read_u(0x14344)))
        e.record("led_rgb_commit")
        e.ret(0)
        return True

    emu_led.custom_hooks[FLASH + 0x284C0] = on_led_rgb_commit
    emu_led.u.reg_write(S0, 0x4E4EC)
    emu_led.write_u(0x4E547, 1, 1)  # LED_STATE != 0
    emu_led.write_u(0x4E548, 0, 1)  # LED_BLANK == 0
    # 熄灯 bri=0：提交值必须为 (0,0,0)，返回后必须还原原始未缩放 (0x56, 0x34, 0x12)
    emu_led.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x00, led_brightness=0)))
    emu_led.write_u(0x14344, 0x12, 1)
    emu_led.write_u(0x14348, 0x34, 1)
    emu_led.write_u(0x1434C, 0x56, 1)
    emu_led.run(FLASH + 0x285B8, stop=FLASH + 0x285BC)
    assert committed_rgbs[-1] == (0, 0, 0), f"bri=0 提交值异常：{committed_rgbs[-1]}"
    assert (emu_led.read_u(0x1434C), emu_led.read_u(0x14348), emu_led.read_u(0x14344)) == (0x56, 0x34, 0x12), (
        "v2_led_filter_commit 返回后未恢复原始 0x14344/0x14348/0x1434C"
    )
    # 自定义 RGB (0x80, 0x40, 0x20) + 50% 亮度 (bri=128)：提交缩放值且不破坏底色
    emu_led.u.mem_write(
        0x2BBE0,
        fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x04, led_brightness=128, custom_rgb=(0x80, 0x40, 0x20))),
    )
    emu_led.run(FLASH + 0x285B8, stop=FLASH + 0x285BC)
    exp_rgb = tuple((c * 129) >> 8 for c in (0x80, 0x40, 0x20))
    got_rgb = committed_rgbs[-1]
    assert got_rgb == exp_rgb, f"WS2812B 缩放结果异常：{got_rgb} != {exp_rgb}"
    assert (emu_led.read_u(0x1434C), emu_led.read_u(0x14348), emu_led.read_u(0x14344)) == (0x56, 0x34, 0x12)

    # 2a) WS2812B 音乐 VU 律动模式（mode=2, V2_FLAG_LED_VU_RHYTHM=0x40）穷尽整数矩阵与防污染验证
    vu_base_rgb = (0xF0, 0x80, 0x40)
    # bri=0 + vu=0xFFFF 必须严格输出 (0, 0, 0)，夜间全黑绝不被音乐打破
    emu_led.u.mem_write(
        0x2BBE0,
        fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x40, led_brightness=0, custom_rgb=vu_base_rgb)),
    )
    emu_led.write_u(0x14368, 0xFFFF, 2)
    emu_led.write_u(0x4E547, 1, 1)
    emu_led.write_u(0x4E548, 0, 1)
    emu_led.run(FLASH + 0x285B8, stop=FLASH + 0x285BC, check_callee_saved=True)
    assert committed_rgbs[-1] == (0, 0, 0), f"VU 律动 bri=0 未全黑：{committed_rgbs[-1]}"
    assert (emu_led.read_u(0x1434C), emu_led.read_u(0x14348), emu_led.read_u(0x14344)) == (0x56, 0x34, 0x12)

    vu_matrix_cases = 0
    for bri in (1, 128, 255):
        emu_led.u.mem_write(
            0x2BBE0,
            fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x40, led_brightness=bri, custom_rgb=vu_base_rgb)),
        )
        prev_out = (-1, -1, -1)
        for vu16 in (0x0000, 0x0100, 0x4000, 0x8000, 0xFE00, 0xFFFF):
            emu_led.write_u(0x14368, vu16, 2)
            emu_led.run(FLASH + 0x285B8, stop=FLASH + 0x285BC, check_callee_saved=True)
            vu8 = vu16 >> 8
            mod = 16 + ((vu8 * 240) >> 8)
            eff_scale = ((bri + 1) * (mod + 1)) >> 8
            exp_vu_rgb = tuple((c * eff_scale) >> 8 for c in vu_base_rgb)
            got_vu_rgb = committed_rgbs[-1]
            assert got_vu_rgb == exp_vu_rgb, (
                f"VU 律动公式偏差 bri={bri} vu=0x{vu16:04X}: got={got_vu_rgb} != exp={exp_vu_rgb}"
            )
            assert all(got_vu_rgb[i] >= prev_out[i] for i in range(3)), (
                f"VU 律动单调性违背 bri={bri} vu=0x{vu16:04X}: {got_vu_rgb} < {prev_out}"
            )
            assert (emu_led.read_u(0x1434C), emu_led.read_u(0x14348), emu_led.read_u(0x14344)) == (
                0x56,
                0x34,
                0x12,
            ), "VU 律动返回后未恢复原始 0x14344..0x1434C"
            prev_out = got_vu_rgb
            vu_matrix_cases += 1

    # 非常亮动画态（LED_BLANK != 0 或 LED_STATE == 0）：VU 律动不得覆写原厂状态色，仍按 bri 缩放原厂色
    emu_led.u.mem_write(
        0x2BBE0,
        fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x40, led_brightness=128, custom_rgb=vu_base_rgb)),
    )
    emu_led.write_u(0x14368, 0xFFFF, 2)
    exp_stock_dim = tuple((c * 129) >> 8 for c in (0x56, 0x34, 0x12))
    for led_st, led_blk in ((1, 1), (0, 0)):
        emu_led.write_u(0x4E547, led_st, 1)
        emu_led.write_u(0x4E548, led_blk, 1)
        emu_led.run(FLASH + 0x285B8, stop=FLASH + 0x285BC, check_callee_saved=True)
        assert committed_rgbs[-1] == exp_stock_dim, (
            f"非常亮态(state={led_st}, blank={led_blk}) 被 VU 律动覆写：{committed_rgbs[-1]} != {exp_stock_dim}"
        )
        assert (emu_led.read_u(0x1434C), emu_led.read_u(0x14348), emu_led.read_u(0x14344)) == (0x56, 0x34, 0x12)
    emu_led.write_u(0x4E547, 1, 1)
    emu_led.write_u(0x4E548, 0, 1)

    # 2b) 多拍零衰减/零频闪回归：完整执行原厂 stock_led_update (0x10028560) + stock_led_rgb_commit (0x100284C0)
    def run_led_multitick(
        led_state: int,
        cfg: fot_tool.V2Cfg,
        expected_rgb: tuple[int, int, int],
        expected_raw_rgb: tuple[int, int, int],
        ticks: int = 12,
    ) -> list[tuple[int, int, int]]:
        emu_mt = RV32Emulator(xcod)
        emu_mt.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(cfg))
        emu_mt.write_u(0x4E547, led_state, 1)  # LED_STATE (2=USB 白灯, 6=BT 蓝灯)
        emu_mt.write_u(0x4E548, 0, 1)          # LED_BLANK = 0
        emu_mt.write_u(0x4E546, 4, 1)          # 首拍触发每 5 拍重装，随后 4 拍走保持路径，跨 2+ 周期
        emu_mt.u.mem_write(0x14350, b"\x00" * 8)
        trace: list[tuple[int, int, int]] = []
        for tick_idx in range(ticks):
            emu_mt.seen_offs.clear()
            emu_mt.run(FLASH + 0x28560, stop=DONE)
            # stock_led_rgb_commit 按 [G, R, B] 写入 0x14354..0x14356 并同步至 0x14350..0x14352
            staged_rgb = (emu_mt.read_u(0x14355), emu_mt.read_u(0x14354), emu_mt.read_u(0x14356))
            active_rgb = (emu_mt.read_u(0x14351), emu_mt.read_u(0x14350), emu_mt.read_u(0x14352))
            raw_rgb = (emu_mt.read_u(0x1434C), emu_mt.read_u(0x14348), emu_mt.read_u(0x14344))
            assert staged_rgb == expected_rgb and active_rgb == expected_rgb, (
                f"LED state={led_state} 第 {tick_idx + 1} 拍发生衰减/频闪："
                f"staged={staged_rgb}, active={active_rgb}, expected={expected_rgb}"
            )
            assert raw_rgb == expected_raw_rgb, (
                f"LED state={led_state} 第 {tick_idx + 1} 拍原值遭污染：{raw_rgb} != {expected_raw_rgb}"
            )
            # 0x100284FA 仅在 memcmp(0x14350, 0x14354, 3) != 0（颜色变化）时执行；第 2..N 拍必须未进入该分支
            if tick_idx == 0:
                assert 0x284FA in emu_mt.seen_offs, f"LED state={led_state} 首拍未提交目标色"
            else:
                assert 0x284FA not in emu_mt.seen_offs, (
                    f"LED state={led_state} 第 {tick_idx + 1} 拍颜色变化分支被触发（存在频闪）"
                )
            trace.append(active_rgb)
        return trace

    cfg_dim_50 = fot_tool.V2Cfg(flags=0x00, led_brightness=128)
    usb_white_trace = run_led_multitick(2, cfg_dim_50, (5, 5, 5), (10, 10, 10), ticks=12)
    bt_blue_trace = run_led_multitick(6, cfg_dim_50, (0, 0, 9), (0, 0, 18), ticks=12)
    # 同样验证 custom_rgb_en=1 多拍稳定且关闭后立刻恢复原厂缩放色
    custom_trace = run_led_multitick(
        6,
        fot_tool.V2Cfg(flags=0x04, led_brightness=128, custom_rgb=(0x80, 0x40, 0x20)),
        exp_rgb,
        (0, 0, 18),
        ticks=10,
    )
    assert len(usb_white_trace) == 12 and len(bt_blue_trace) == 12 and len(custom_trace) == 10

    # 3) 冷启 NVRAM 读取（0x10024E34）与默认输入源覆盖（0x10024EDC）
    emu_boot = RV32Emulator(xcod)
    nvram_blobs: dict[int, bytes] = {0xC0: b"\xFF" * 16, 0xD0: b"\xFF" * 16}

    def on_cm_read(e: RV32Emulator, _a: int) -> bool:
        ptr, key, sz = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
        blob = nvram_blobs.get(key, b"\xFF" * sz)
        e.u.mem_write(ptr, blob[:sz])
        e.ret(0)
        return True

    emu_boot.custom_hooks[FLASH + 0x24B30] = lambda e, _a: (e.ret(0), True)[1]
    emu_boot.custom_hooks[FLASH + 0x30868] = on_cm_read
    emu_boot.custom_hooks[FLASH + 0x308CA] = lambda e, _a: (e.record("cm_write"), e.ret(0), True)[2]
    emu_boot.custom_hooks[FLASH + 0x307B8] = lambda e, _a: (e.record("cm_sync"), e.ret(0), True)[2]

    # 空 Flash -> 内存默认初始化且零写入 Flash（覆盖 v2_cfg_t 与 v2_cfg_ext）
    emu_boot.u.reg_write(S1, 0x4E4EC)
    emu_boot.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
    assert "cm_write" not in emu_boot.calls and "cm_sync" not in emu_boot.calls
    assert emu_boot.read_u(0x2BBE0, 2) == 0x3256 and emu_boot.read_u(0x2BBE6) == 0xFF
    assert emu_boot.read_u(0x4E50C, 4) == 0xFFFFFFFF  # 默认 auto_sleep=0 -> OFF_DEFAULT=-1
    assert emu_boot.read_u(0x2BBF1) == 0 and emu_boot.read_u(0x2BBF6, 2) == 0 and emu_boot.read_u(0x2BBF8, 2) == 0

    # 合法 CRC-8 NVRAM -> 恢复 lr_rev=1, auto_sleep=0, prompt_mute=1, boot_src=2
    nvram_blobs[0xC0] = fot_tool.encode_v2_cfg(
        fot_tool.V2Cfg(flags=0x01 | 0x08 | 0x10, boot_default_source=2)
    )
    emu_boot.write_u(0x4E551, 0, 1)
    emu_boot.write_u(0x4E54C, 0, 1)
    emu_boot.write_u(0x4E557, 0, 1)
    emu_boot.u.reg_write(S1, 0x4E4EC)
    emu_boot.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
    assert emu_boot.read_u(0x4E551) == 1 and emu_boot.read_u(0x4E54C) == 1
    emu_boot.u.reg_write(S1, 0x4E4EC)
    emu_boot.run(FLASH + 0x24EDC, stop=FLASH + 0x24EE0, check_callee_saved=True)
    assert emu_boot.read_u(0x4E557) == 2

    # 互斥损坏 NVRAM：(flags & 0x44) == 0x44 或保留高位 bit7 (0x80) 即使 CRC-8 合法也必须冷启安全降级且 0 次写回
    for bad_flags in (0x44, 0x45, 0x80, 0xC4):
        bad_payload = struct.pack(
            "<HBBHBBBBB4s", 0x3256, 1, bad_flags, 180, 64, 1, 2, 3, 2, b"\x00\x00\x00\x00"
        )
        nvram_blobs[0xC0] = bad_payload + bytes((fot_tool.crc8_smbus(bad_payload),))
        emu_boot.calls.clear()
        emu_boot.u.reg_write(S1, 0x4E4EC)
        emu_boot.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
        assert "cm_write" not in emu_boot.calls and "cm_sync" not in emu_boot.calls
        assert emu_boot.read_u(0x2BBE3) == 0x00 and emu_boot.read_u(0x2BBE6) == 0xFF, (
            f"非法 flags={bad_flags:#04x} 冷启未降级为默认配置"
        )

    return {
        "sleep_off_1200_ticks_standby": False,
        "sleep_60s_blank_and_standby_tick": 61,
        "bt_disc_auto_on_off": (180, "0xffffffff"),
        "led_custom_scaled_rgb": got_rgb,
        "led_vu_rhythm_matrix_cases": vu_matrix_cases,
        "led_usb_12tick_stable": usb_white_trace[0],
        "led_bt_12tick_stable": bt_blue_trace[0],
        "cold_boot_empty_flash_writes": 0,
        "cold_boot_restored_src": 2,
    }


def _case_u04_guard_v2_and_gaia_f31(xcod: bytes, is_full: bool, profile_id: int) -> dict:
    """Case U-04：Module C Guard v2 白名单、usb_keepalive_en 联动与 GAIA F31 (<=20 B)。"""
    emu = RV32Emulator(xcod)
    emu.write_u(0x14280, 0x10, 1)  # TX handle = 0x10 (CCCD = 0x11)
    emu.write_u(0x14284, 0x12, 1)  # RX handle = 0x12
    def resume_pop_ret(val: int):
        def _h(e: RV32Emulator, _a: int) -> bool:
            if e.frames:
                e.frames.pop()
            e.ret(val)
            return True
        return _h

    emu.custom_hooks[FLASH + 0x590C0] = resume_pop_ret(0)  # stock_att_write_resume -> allow(0)
    emu.custom_hooks[FLASH + 0x216BA] = resume_pop_ret(1)  # stock_ota_cb_resume -> allow(1)
    emu.custom_hooks[FLASH + 0x2264C] = resume_pop_ret(1)  # stock_classic_cb_resume -> allow(1)

    def att_write(handle: int, pdu: bytes, phase: int = 0, offset: int = 0) -> int:
        emu.u.mem_write(0x64100, pdu)
        return emu.run(FLASH + 0x590BC, stop=DONE, args=(1, handle, phase, offset, 0x64100, len(pdu)), seed_sentinels=True)

    def source_pkt_check(pdu: bytes) -> int:
        """直接调用 M1 `source_packet`（`0x1001C874` 或按符号入口）不现实，经 `queue_guard` / `attr_guard` 校验；
        同时对 `C4` `v2_bg_packet_allowlist` (`0x1001C960`) 直接校验精确返回 `t3 == 0` / `t3 == 1`。
        """
        emu.u.mem_write(0x64100, pdu)
        emu.u.reg_write(A4, 0x64100)
        emu.u.reg_write(A5, len(pdu))
        emu.u.reg_write(T1, DONE)
        emu.u.reg_write(T3, 0xDEAD)
        emu.u.reg_write(T4, 0xBEEF)
        emu.u.emu_start(FLASH + 0x1C960, DONE, count=5000)
        return emu.u.reg_read(T3) & 0xFFFFFFFF

    # 非稳定蓝牙态（AUX：MODE=7, SOURCE=2）
    emu.write_u(0x4E4C0, 7, 1)
    emu.write_u(0x4E557, 2, 1)
    assert emu.run(FLASH + 0x216B6, stop=DONE) == 0, "AUX 下 FF15 ota_guard 必须拦截"
    assert emu.run(FLASH + 0x22648, stop=DONE) == 0, "AUX 下 Classic classic_guard 必须拦截"
    assert att_write(0x11, b"\x01\x00") == 0, "TX CCCD 订阅必须放行"
    assert att_write(0x12, bytes.fromhex("001d2e01")) == 0, "F23 GET 必须放行"
    # 严格 4 字节只读 GAIA F0 CORE：op ∈ {0x01, 0x04, 0x05} 放行（v2-lite 与 v2-full+ 一致）
    f0_allowed = (
        bytes.fromhex("001d0001"),  # GET_SUPPORTED_FEATURES (ROM 23 B)
        bytes.fromhex("001d0004"),  # GET_DEVICE_NAME (xcfg_cb 0x402CA "MOONDROP MM3A")
        bytes.fromhex("001d0005"),  # GET_APPLICATION_VERSION (ROM "1.2.5")
    )
    f0_denied = (
        bytes.fromhex("001d0000"),    # GET_API_VERSION (未列入白名单)
        bytes.fromhex("001d0002"),    # no-op
        bytes.fromhex("001d0003"),    # GET_SERIAL_NUMBER
        bytes.fromhex("001d0006"),    # reserved
        bytes.fromhex("001d0007"),    # REGISTER_NOTIFICATION (读 4(s0))
        bytes.fromhex("001d000c"),    # GET_TRANSPORT_INFO (读 4(s0))
        bytes.fromhex("001d000d"),    # SET_TRANSPORT_PARAM (读 4(s0))
        bytes.fromhex("001d000f"),    # LOCAL_BD_ADDR (查 BT 栈)
        bytes.fromhex("001d000100"),  # len == 5 严禁放行
        bytes.fromhex("001d000400"),  # len == 5 严禁放行
        bytes.fromhex("001d000500"),  # len == 5 严禁放行
        bytes.fromhex("001d00"),      # len == 3 严禁放行
    )
    for pdu in f0_allowed:
        assert att_write(0x12, pdu) == 0, f"非 BT 背景态应放行 4 B 只读 F0 CORE：{pdu.hex()}"
        if is_full:
            assert source_pkt_check(pdu) == 0, f"C4 allowlist 对 {pdu.hex()} 必须返回 t3==0"
    for pdu in f0_denied:
        assert att_write(0x12, pdu) == 8, f"非 BT 背景态必须拦截 F0 CORE：{pdu.hex()}"
        if is_full:
            assert source_pkt_check(pdu) == 1, f"C4 allowlist 对 {pdu.hex()} 必须精确返回 t3==1"
    assert att_write(0x12, bytes.fromhex("001d3001")) == 8, "F24 必须拦截"
    assert att_write(0x12, bytes.fromhex("001d2001")) == 8, "F16 必须拦截"
    assert att_write(0x12, bytes.fromhex("001d1c01")) == 8, "F14 必须拦截"
    assert att_write(0x12, bytes.fromhex("001d2e01"), phase=1) == 8, "Prepared Write 必须拦截"

    # GAIA F0 CORE 只读端到端执行验证 + GAIA F23 幂等与跨源切换回归（全 3 档共有）
    emu_g = RV32Emulator(xcod)
    emu_g.write_u(0x40428, 1, 1)
    emu_g.write_u(0x14281, 14, 1)
    emu_g.u.mem_write(0x402CA, b"MOONDROP MM3A\x00")
    emu_g.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x02, sleep_timeout_sec=300, led_brightness=200)))
    emu_g.write_u(0x4E4F1, 10, 1)
    emu_g.write_u(0x4E53E, 10, 1)
    emu_g.write_u(0x4E53B, 1, 1)

    def on_ble_send(e: RV32Emulator, _a: int) -> bool:
        buf, length = e.u.reg_read(A1), e.u.reg_read(A2)
        e.ble_notifications.append(bytes(e.u.mem_read(buf, length)))
        e.ret(0)
        return True

    emu_g.custom_hooks[FLASH + 0x58EB4] = on_ble_send
    emu_g.custom_hooks[0x2B0D8] = lambda e, _a: (e.ret(1), True)[1]
    emu_g.custom_hooks[FLASH + 0x308CA] = lambda e, _a: (
        e.record("cm_write", e.u.reg_read(A1), e.u.reg_read(A2)),
        e.ret(0),
        True,
    )[2]
    emu_g.custom_hooks[FLASH + 0x307B8] = lambda e, _a: (e.record("cm_sync"), e.ret(0), True)[2]

    def send_gaia_raw(pdu: bytes) -> bytes:
        emu_g.ble_notifications.clear()
        emu_g.u.mem_write(0x38004, pdu)
        emu_g.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), 1), seed_sentinels=True)
        assert len(emu_g.ble_notifications) == 1, f"GAIA {pdu.hex()} 未返回单帧通知：{emu_g.ble_notifications}"
        return emu_g.ble_notifications[0]

    # 1) 实证 F0 op 0x01 / 0x04 / 0x05 在非 BT MODE=19 下 100% 纯只读、零 Flash 写、零 MODE/SOURCE 篡改
    emu_g.write_u(0x4E4C0, 19, 1)
    emu_g.write_u(0x4E557, 1, 1)
    emu_g.calls.clear()
    rsp_f0_01 = send_gaia_raw(bytes.fromhex("001d0001"))
    assert rsp_f0_01[:4] == bytes.fromhex("001d0101") and len(rsp_f0_01) == 27
    assert rsp_f0_01[4:] == xcod[0x932A8 : 0x932A8 + 23]
    rsp_f0_04 = send_gaia_raw(bytes.fromhex("001d0004"))
    assert rsp_f0_04 == bytes.fromhex("001d0104") + b"MOONDROP MM3A"
    rsp_f0_05 = send_gaia_raw(bytes.fromhex("001d0005"))
    assert rsp_f0_05 == bytes.fromhex("001d0105") + b"1.2.5"
    assert not emu_g.calls.get("cm_write") and not emu_g.calls.get("cm_sync")
    assert emu_g.read_u(0x4E4C0) == 19 and emu_g.read_u(0x4E557) == 1

    # 2) GAIA F23 SET 幂等护栏与跨源切换回归（对齐 HID 0x2D）
    # USB 激活态 (MODE=6, SOURCE=1) 重复下发 F23 SET USB -> 保持 MODE=6（严禁回写 MODE=19 重启 USB 控制器）
    emu_g.write_u(0x4E4C0, 6, 1)
    emu_g.write_u(0x4E557, 1, 1)
    assert send_gaia_raw(bytes.fromhex("001d2e0201")) == bytes.fromhex("001d2f02")
    assert emu_g.read_u(0x4E4C0) == 6, "USB MODE 6 下 F23 SET USB 必须幂等保持 MODE=6"
    # USB 等待态 (MODE=19, SOURCE=1) 重复下发 F23 SET USB -> 保持 MODE=19
    emu_g.write_u(0x4E4C0, 19, 1)
    emu_g.write_u(0x4E557, 1, 1)
    assert send_gaia_raw(bytes.fromhex("001d2e0201")) == bytes.fromhex("001d2f02")
    assert emu_g.read_u(0x4E4C0) == 19
    # 跨源切换：BT(4,0)->USB(19), USB(6,1)->BT(4), USB(6,1)->AUX(7)
    emu_g.write_u(0x4E4C0, 4, 1)
    emu_g.write_u(0x4E557, 0, 1)
    assert send_gaia_raw(bytes.fromhex("001d2e0201")) == bytes.fromhex("001d2f02")
    assert emu_g.read_u(0x4E4C0) == 19
    emu_g.write_u(0x4E4C0, 6, 1)
    emu_g.write_u(0x4E557, 1, 1)
    assert send_gaia_raw(bytes.fromhex("001d2e0200")) == bytes.fromhex("001d2f02")
    assert emu_g.read_u(0x4E4C0) == 4
    emu_g.write_u(0x4E4C0, 6, 1)
    emu_g.write_u(0x4E557, 1, 1)
    assert send_gaia_raw(bytes.fromhex("001d2e0202")) == bytes.fromhex("001d2f02")
    assert emu_g.read_u(0x4E4C0) == 7

    if not is_full:
        # v2-lite USB 隐私守卫：MODE 6 / MODE 19 下 F0 与 F23 必须全部拦截
        for usb_mode in (6, 19):
            emu.write_u(0x4E4C0, usb_mode, 1)
            emu.write_u(0x4E557, 1, 1)
            assert att_write(0x12, bytes.fromhex("001d2e01")) == 8, f"v2-lite USB MODE {usb_mode} 必须拦截 F23"
            for pdu in f0_allowed:
                assert att_write(0x12, pdu) == 8, f"v2-lite USB MODE {usb_mode} 必须拦截 F0 {pdu.hex()}"
        return {
            "aux_ff15_blocked": True,
            "aux_f23_allowed": True,
            "aux_f0_readonly_allowed": True,
            "usb_privacy_guard_blocked": True,
            "f23_usb_mode6_idempotent": True,
        }

    # v2-full+ Guard v2 白名单：F30/F5/F31 放行
    assert att_write(0x12, bytes.fromhex("001d3c01")) == 0, "Guard v2 应放行 F30 GET"
    assert att_write(0x12, bytes.fromhex("001d0a02")) == 0, "Guard v2 应放行 F5 GET"
    assert att_write(0x12, bytes.fromhex("001d0a060000" + "00" * 12)) == 0, "Guard v2 应放行 F5 18B PEQ"
    assert att_write(0x12, bytes.fromhex("001d3e07")) == 0, "Guard v2 应放行 F31 op 0x07"

    # USB 模式（MODE=6 与 MODE=19, SOURCE=1）联动 usb_keepalive_en (flags bit 5)
    for usb_mode in (6, 19):
        emu.write_u(0x4E4C0, usb_mode, 1)
        emu.write_u(0x4E557, 1, 1)
        emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x00)))
        assert att_write(0x12, bytes.fromhex("001d3e07")) == 8, f"usb_keepalive_en=0 时 MODE {usb_mode} 应拒 F31"
        for pdu in f0_allowed:
            assert att_write(0x12, pdu) == 8, f"usb_keepalive_en=0 时 MODE {usb_mode} 应拒 F0 {pdu.hex()}"
        emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x20)))
        assert att_write(0x12, bytes.fromhex("001d3e07")) == 0, f"usb_keepalive_en=1 时 MODE {usb_mode} 应放行 F31"
        for pdu in f0_allowed:
            assert att_write(0x12, pdu) == 0, f"usb_keepalive_en=1 时 MODE {usb_mode} 应放行 F0 {pdu.hex()}"
        for pdu in f0_denied:
            assert att_write(0x12, pdu) == 8, f"usb_keepalive_en=1 时 MODE {usb_mode} 必须拒绝 F0 {pdu.hex()}"

    # GAIA F31 (0x3E/0x3F) 端到端分发（op 0x01..0x09，确保 op 0x07 严格 ==20 B）
    emu_g.custom_hooks[FLASH + 0x21020] = lambda e, _a: (e.write_u(0x4E4F1, e.u.reg_read(A0) & 0xFF, 1), e.ret(0), True)[2]
    def on_uac_mute_g(e: RV32Emulator, _a: int) -> bool:
        m = e.u.reg_read(A0) & 0xFF
        flags = e.read_u(0x4E575)
        if m:
            if (flags & 0x02) == 0:
                e.write_u(0x4E575, flags | 0x02, 1)
                e.write_u(0x4E56D, 1, 1)
        else:
            if (flags & 0x02) != 0:
                e.write_u(0x4E575, flags & ~0x02, 1)
                e.write_u(0x4E56D, 0, 1)
        e.ret(0)
        return True

    emu_g.custom_hooks[FLASH + 0x0C014] = on_uac_mute_g
    emu_g.custom_hooks[FLASH + 0x28560] = lambda e, _a: (e.ret(0), True)[1]

    def send_f31(op: int, payload: bytes = b"") -> bytes:
        emu_g.ble_notifications.clear()
        pdu = bytes([0x00, 0x1D, 0x3E, op]) + payload
        emu_g.u.mem_write(0x38004, pdu)
        emu_g.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), 1), seed_sentinels=True)
        assert len(emu_g.ble_notifications) == 1, f"F31 op={op:#x} 未返回单帧通知：{emu_g.ble_notifications}"
        rsp = emu_g.ble_notifications[0]
        assert len(rsp) <= 20, f"F31 op={op:#x} 响应超 20 B：{len(rsp)}"
        return rsp

    r_slp = send_f31(0x01)
    assert r_slp == bytes([0x00, 0x1D, 0x3F, 0x01, 0x01]) + struct.pack("<H", 300)
    # op 0x02 带 timeout_sec + enabled (len=3) 必须合并为单次 cm_sync 刷盘（禁止 2 次写 Flash）
    emu_g.calls.clear()
    r_sslp = send_f31(0x02, bytes([1]) + struct.pack("<H", 600))
    assert r_sslp == bytes([0x00, 0x1D, 0x3F, 0x02, 0x01]) + struct.pack("<H", 600)
    assert len(emu_g.calls.get("cm_sync", [])) == 1, (
        f"GAIA F31 op 0x02 单次请求触发了 {len(emu_g.calls.get('cm_sync', []))} 次 cm_sync（必须为 1）"
    )
    assert len(emu_g.calls.get("cm_write", [])) == 1
    # op 0x02 非法超时（30 s < 60 s）必须拒绝且零写盘
    emu_g.calls.clear()
    r_sslp_bad = send_f31(0x02, bytes([1]) + struct.pack("<H", 30))
    assert r_sslp_bad == bytes([0x00, 0x1D, 0x3F, 0x82, 0x05])
    assert len(emu_g.calls.get("cm_sync", [])) == 0
    r_vol = send_f31(0x04, bytes([14, 0]))
    assert r_vol == bytes([0x00, 0x1D, 0x3F, 0x04, 14, 0])
    r_led = send_f31(0x06, bytes([1, 128, 10, 20, 30, 0]))
    assert r_led == bytes([0x00, 0x1D, 0x3F, 0x06, 1, 128, 10, 20, 30])
    r_snap = send_f31(0x07)
    assert len(r_snap) == 20 and r_snap[:6] == bytes([0x00, 0x1D, 0x3F, 0x07, 0x20, profile_id])
    assert r_snap[19] == (0x80 | 0x10 | 10)  # ldac=1, cap_peq_18band=1, sr=10 (96 kHz)
    r_boot = send_f31(0x09, bytes([2, 0x28, 0x28]))
    assert r_boot[:5] == bytes([0x00, 0x1D, 0x3F, 0x09, 2])
    r_bad = send_f31(0x04, bytes([99]))
    assert r_bad == bytes([0x00, 0x1D, 0x3F, 0x84, 0x05])

    return {
        "guard_v2_aux_pass": True,
        "usb_keepalive_toggle_pass": True,
        "f31_op02_cm_sync_count": 1,
        "f31_op07_len": len(r_snap),
        "f31_op07_sr_ldac": hex(r_snap[19]),
        "f31_err_rsp": r_bad.hex(),
    }


def _attach_real_bt_dispatch(emu: RV32Emulator, state: dict[str, object]) -> None:
    """挂接真实 BT8961B XCOD 蓝牙消息分发表（0x10095388 / 0x100952B4 -> 0x1005B69C/A2 -> 0x10054D30）。

    - 严禁 mock stock_bt_game_get (0x1005E292) 或 stock_bt_latency_get (0x10055106)：二者全程执行真实原厂指令；
    - 严禁再走已废弃的空桩 0x1005E2D4 / 0x1005E2DE（若任何代码误调即断言失败）；
    - 支持 state["bt_delay_polls"] 控制 "bts" 线程抢占延迟（0=立即完成，N>0=第 N 次 mdelay(2) 后完成，<0=模拟 bts 卡死）。
    """
    state.setdefault("bt_delay_polls", 0)
    state.setdefault("pending_bt_msg", None)
    state.setdefault("pending_bt_polls", 0)

    # 非 TWS 单机默认态（MM3A 实机开机态：0x142A2=0, 0x41328 bit20=0, 0x40ACC=280, 0x41774=280）
    emu.write_u(0x142A2, 0, 1)
    emu.write_u(0x41328, 0, 4)
    emu.write_u(0x40ACC, 280, 2)
    emu.write_u(0x41774, 280, 2)
    emu.write_u(0x4135C, 0, 1)
    emu.write_u(0x41740, 0, 2)

    def _dispatch_real_bt_msg(e: RV32Emulator, msg: int) -> bool:
        ogf = (msg >> 24) & 0xFF
        handler = e.read_u(FLASH + 0x95388 + ogf * 4, 4)
        e.record("bt_real_dispatch", msg, handler)
        e.u.reg_write(A0, msg & 0x00FFFFFF)
        e.u.reg_write(PC, handler)
        return True

    def on_bt_special_table_lookup(e: RV32Emulator, _a: int) -> bool:
        """0x1005BEE0 精确语义：扫描 XCOD 0x100950F0 (25 × 8 B)，规避 0x1005BEF0 单条 Bluetrum 私有变址加载指令。"""
        target = e.u.reg_read(A0) & 0xFFFFFFFF
        base = FLASH + 0x950F0
        for idx in range(0x19):
            key = e.read_u(base + idx * 8, 4)
            if key == target:
                e.ret(e.read_u(base + idx * 8 + 4, 1))
                return True
        e.ret(0xFF)
        return True

    def on_bt_send_msg(e: RV32Emulator, _a: int) -> bool:
        msg = e.u.reg_read(A0) & 0xFFFFFFFF
        e.record("bt_send_msg", msg)
        if msg == 0x0C:
            e.record("bt_pair", msg)
            e.ret(0)
            return True
        delay = int(state.get("bt_delay_polls", 0))
        if delay == 0:
            return _dispatch_real_bt_msg(e, msg)
        if delay > 0:
            state["pending_bt_msg"] = msg
            state["pending_bt_polls"] = delay
        e.ret(0)
        return True

    def on_rt_thread_mdelay(e: RV32Emulator, _a: int) -> bool:
        ms = e.u.reg_read(A0) & 0xFFFFFFFF
        e.record("rt_thread_mdelay", ms)
        pending = state.get("pending_bt_msg")
        rem = int(state.get("pending_bt_polls", 0))
        if pending is not None and rem > 0:
            rem -= 1
            state["pending_bt_polls"] = rem
            if rem == 0:
                state["pending_bt_msg"] = None
                return _dispatch_real_bt_msg(e, int(pending))
        e.ret(0)
        return True

    def on_dead_game_stub(_e: RV32Emulator, addr: int) -> bool:
        raise AssertionError(f"严禁再调用已失效的空桩蓝牙游戏模式函数：{addr:#x}")

    emu.custom_hooks[FLASH + 0x5BEE0] = on_bt_special_table_lookup
    emu.custom_hooks[FLASH + 0x54C7C] = lambda e, _a: (e.record("bt_a2dp_reconfig", e.u.reg_read(A0)), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x53384] = lambda e, _a: (e.record("bt_dsp_sync", e.u.reg_read(A0)), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x2F5B0] = on_bt_send_msg
    emu.custom_hooks[0x00026FE0] = on_rt_thread_mdelay
    emu.custom_hooks[FLASH + 0x5E2D4] = on_dead_game_stub
    emu.custom_hooks[FLASH + 0x5E2DE] = on_dead_game_stub


STOCK_SW_RESET_KICK_BYTES = bytes.fromhex(
    "9307003c98432205333787ca98c398433347c7c298c39843598d88c38280"
)
SW_RESET_KICK_RAM_START = 0x00028874
SW_RESET_KICK_RAM_END = SW_RESET_KICK_RAM_START + len(STOCK_SW_RESET_KICK_BYTES)


def _run_ota_reset_with_bts_hazard(
    xcod: bytes,
    *,
    flag: int,
    committed: int,
    elapsed_ms: int,
    expect_halt: bool,
    initial_lvdcon: int = 0x00001F01,
) -> dict:
    """在仿真高优先级 RT-Thread "bts" (prio 24) 抢占喂狗威胁下执行 bsp_fot_flag_do (0x1001B698)。

    完整追踪 PICCONCLR(0x430)、PICEN(0x444)、LVDCON(0x3C0)、WDTCON(0x68) 的精确写序，
    并校验进入 .hook_01b6ca 后全程零越界 XIP 取指（仅允许 lock_code_fota + RAM sw_reset_kick）。
    """
    lock_fota_start = FLASH + 0x1B200
    lock_fota_end = FLASH + 0x1BC00

    emu = RV32Emulator(xcod)
    emu.write_u(0x4018F, flag, 1)
    emu.write_u(0x14498, committed, 1)
    emu.write_u(0x430, 0, 4)              # PICCONCLR 初始 0（全局中断开启）
    emu.write_u(0x444, 0xFFFFFFFF, 4)     # PICEN 初始全 1（32 路 IRQ 全开）
    emu.write_u(0x68, 0, 4)               # WDTCON 初始 0
    emu.write_u(0x3C0, initial_lvdcon, 4) # LVDCON 哨兵初值（验证 bits[12:8] 清零 -> BIT(12) -> 4<<8）

    captured_ms: list[int] = []
    sfr_events: list[tuple[int, int, int]] = []
    halt_pcs: list[int] = []
    sw_reset_entries: list[tuple[int, int]] = []
    post_mask_bad_pcs: list[int] = []
    global_int_enabled = [True]
    picen_val = [0xFFFFFFFF]
    wdt_armed = [False]
    sw_reset_armed = [False]
    entered_reset_seq = [False]
    bts_feeds = [0]
    outcome = ["returned"]

    def on_tick_expire(e: RV32Emulator, _a: int) -> bool:
        delay_ms = e.u.reg_read(A1) & 0xFFFFFFFF
        captured_ms.append(delay_ms)
        e.ret(1 if elapsed_ms >= delay_ms else 0)
        return True

    def on_sfr_write(u: Uc, _access: int, address: int, size: int, value: int, _user) -> None:
        val = value & 0xFFFFFFFF
        assert size == 4, f"SFR 0x{address:x} 写入宽度异常：{size}"
        sfr_events.append((u.reg_read(PC), address, val))
        if address == 0x430 and (val & 1):
            global_int_enabled[0] = False
        elif address == 0x444:
            picen_val[0] = val
        elif address == 0x68 and val == 0x0A000110:
            wdt_armed[0] = True
        elif address == 0x3C0 and (val & 0x1F00) == 0x1400:
            sw_reset_armed[0] = True

    def on_trace_code(u: Uc, addr: int, size: int, _user) -> None:
        if addr == FLASH + 0x1B6CA:
            entered_reset_seq[0] = True
        if addr == SW_RESET_KICK_RAM_START:
            sw_reset_entries.append((u.reg_read(A0) & 0xFFFFFFFF, u.reg_read(RA) & 0xFFFFFFFF))
        if entered_reset_seq[0]:
            in_lock_fota = lock_fota_start <= addr < lock_fota_end
            in_sw_reset_ram = SW_RESET_KICK_RAM_START <= addr < SW_RESET_KICK_RAM_END
            if not (in_lock_fota or in_sw_reset_ram):
                post_mask_bad_pcs.append(addr)

        if not (wdt_armed[0] or sw_reset_armed[0]):
            return
        if not (lock_fota_start <= addr < lock_fota_end):
            return
        insn_bytes = bytes(u.mem_read(addr, size))
        is_self_loop = (size == 2 and insn_bytes == b"\x01\xa0") or (
            size == 4 and insn_bytes == b"\x6f\x00\x00\x00"
        )
        if not is_self_loop:
            return
        # 若未关全局中断或未屏蔽全部外设 IRQ，模拟 prio 24 "bts" 抢占 prio 26 "mai" 并执行 WDTCON = 0x0A 喂狗！
        if global_int_enabled[0] or picen_val[0] != 0:
            u.mem_write(0x68, (0x0A).to_bytes(4, "little"))
            bts_feeds[0] += 1
            if bts_feeds[0] >= 5:
                outcome[0] = "hung_by_bts_wdt_feed"
                emu.stopped_by_hook = True
                u.emu_stop()
        else:
            halt_pcs.append(addr)
            outcome[0] = "clean_sw_reset_kick" if sw_reset_armed[0] else "clean_wdt_reset"
            emu.stopped_by_hook = True
            u.emu_stop()

    emu.custom_hooks[0x00027B74] = on_tick_expire
    emu.custom_hooks[FLASH + 0x219CE] = lambda e, _a: (e.record("ota_disc_cleanup"), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x35ACA] = lambda e, _a: (e.record("fota_uninit"), e.ret(0), True)[2]
    emu.u.hook_add(UC_HOOK_MEM_WRITE, on_sfr_write, begin=0x68, end=0x6B)
    emu.u.hook_add(UC_HOOK_MEM_WRITE, on_sfr_write, begin=0x3C0, end=0x3C3)
    emu.u.hook_add(UC_HOOK_MEM_WRITE, on_sfr_write, begin=0x430, end=0x433)
    emu.u.hook_add(UC_HOOK_MEM_WRITE, on_sfr_write, begin=0x444, end=0x447)
    emu.u.hook_add(UC_HOOK_CODE, on_trace_code)

    emu.run(FLASH + 0x1B698, stop=DONE, expect_halt=expect_halt)
    return {
        "emu": emu,
        "captured_ms": captured_ms,
        "sfr_events": sfr_events,
        "halt_pcs": halt_pcs,
        "sw_reset_entries": sw_reset_entries,
        "post_mask_bad_pcs": post_mask_bad_pcs,
        "bts_feeds": bts_feeds[0],
        "outcome": outcome[0],
    }


def _verify_post_reset_power_on_check_do(
    xcod: bytes,
    info_block: bytes | None = None,
) -> dict:
    """运行真实原厂 sw_reset_source_get (0x100361A2) + power_on_check_do (0x1002510A) 复现正/负两条冷启链。

    - 负例（旧 WDT_RST(): LVDCON = BIT(16)）：证明 sw_reset_source_get() == 0，
      且在 MM3A 真实 xcfg_cb（0xBB=0x21, 0x14..17=0x80182C2C）+ wko_pwrkey_en=1 下
      power_on_check_do() 必调 sfunc_pwrdown(1) (0x1001F85C)，100% 复现 Round-2 蓝灯关机！
    - 正例（新 sw_reset_kick(4): LVDCON = BIT(24) | (4<<8)）：证明 sw_reset_source_get() == 4，
      且 power_on_check_do() 在 0x1002519A 直跳 0x100252DE 干净返回，绝不调用 sfunc_pwrdown(1)！
    """
    xcfg_cb = bytearray(0x130)
    if info_block is not None and len(info_block) >= 16 + 0xBC:
        raw_xcfg = info_block[16:]
        xcfg_cb[: min(len(xcfg_cb), len(raw_xcfg))] = raw_xcfg[: len(xcfg_cb)]
    else:
        xcfg_cb[0x01] = 0xE6
        xcfg_cb[0x14:0x18] = struct.pack("<I", 0x80182C2C)
        xcfg_cb[0xBB] = 0x21
    assert xcfg_cb[0xBB] == 0x21, f"MM3A xcfg_cb[0xBB] 必须为 0x21 (user_pwrkey_en=1)，实际 {xcfg_cb[0xBB]:#x}"
    assert struct.unpack_from("<I", xcfg_cb, 0x14)[0] == 0x80182C2C, "MM3A xcfg_cb[0x14..17] 必须为 0x80182C2C (2000ms)"

    def _run_boot_case(lvdcon_boot: int, *, expect_pwrdown: bool) -> dict:
        emu = RV32Emulator(xcod)
        # 写入真实 xcfg_cb (0x402A8) 与 sys_cb (0x4E4EC) 关键状态（对齐 0x100274D2..0x100274E2）
        emu.u.mem_write(0x402A8, bytes(xcfg_cb))
        emu.write_u(0x4E529, 1, 1)  # sys_cb.wko_pwrkey_en = 1 (xcfg_cb[0xBB] & 0x20 != 0)
        emu.write_u(0x4E52A, 0, 1)  # sys_cb.adkey_pwrkey_en = 0
        emu.write_u(0x4E571, 0, 1)  # sys_cb.poweron_flag = 0
        emu.write_u(0x3C0, lvdcon_boot, 4)
        emu.write_u(0x3C4, 0, 4)

        # 阶段 1：执行真实原厂 sw_reset_source_get() (0x100361A2)
        sw_rst_flag = emu.run(FLASH + 0x361A2, stop=DONE, seed_sentinels=True) & 0xFF
        crstpnd_after_src = emu.read_u(0x3C4, 4)
        # 按 0x100248BE 真实写入 sys_cb.sw_rst_flag (0x4E52C)
        emu.write_u(0x4E52C, sw_rst_flag, 1)

        # 阶段 2：执行真实原厂 power_on_check_do() (0x1002510A)，旋钮未按（所有按键扫描返回 0）
        reached_direct_boot = [False]
        pwrdown_args: list[int] = []
        observed_press_time_ms: list[int] = []

        def on_sfunc_pwrdown(e: RV32Emulator, _a: int) -> bool:
            arg = e.u.reg_read(A0) & 0xFFFFFFFF
            pwrdown_args.append(arg)
            e.record("sfunc_pwrdown", arg)
            e.stopped_by_hook = True
            e.u.emu_stop()
            return True

        def on_poc_trace(u: Uc, addr: int, _size: int, _user) -> None:
            if addr == FLASH + 0x252DE:
                reached_direct_boot[0] = True
            elif addr == FLASH + 0x25238:
                observed_press_time_ms.append(u.reg_read(S1) & 0xFFFFFFFF)

        emu.custom_hooks[0x000280F0] = lambda e, _a: (e.record("pwrkey_pressed"), e.ret(0), True)[2]
        emu.custom_hooks[0x00026FE0] = lambda e, _a: (e.record("rt_thread_mdelay", e.u.reg_read(A0)), e.ret(0), True)[2]
        emu.custom_hooks[0x00024A12] = lambda e, _a: (e.record("key_scan_helper"), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x234EE] = lambda e, _a: (e.record("bsp_key_pwr_scan"), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x35886] = lambda e, _a: (e.record("unlock_code_charge"), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x1DBF4] = lambda e, _a: (e.record("bsp_saradc_exit"), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x1F85C] = on_sfunc_pwrdown
        emu.u.hook_add(UC_HOOK_CODE, on_poc_trace, begin=FLASH + 0x2510A, end=FLASH + 0x252F6)

        emu.run(FLASH + 0x2510A, stop=DONE, expect_halt=expect_pwrdown, seed_sentinels=True)
        return {
            "sw_rst_flag": sw_rst_flag,
            "crstpnd_after_src": crstpnd_after_src,
            "reached_direct_boot": reached_direct_boot[0],
            "pwrdown_args": pwrdown_args,
            "press_time_ms": observed_press_time_ms,
            "calls": emu.calls,
        }

    # 负例：旧 WDT_RST() 仅置 LVDCON[16] -> sw_rst_flag=0 -> power_on_check_do 必调 sfunc_pwrdown(1)
    neg = _run_boot_case(1 << 16, expect_pwrdown=True)
    assert neg["sw_rst_flag"] == 0, f"WDT 复位下 sw_reset_source_get 应返回 0，实际 {neg['sw_rst_flag']}"
    assert not neg["reached_direct_boot"], "WDT 复位负例不得误跳 0x100252DE 免按键直开"
    assert neg["press_time_ms"] == [2000], f"MM3A PWRON_PRESS_TIME 应为 2000 ms，实际 {neg['press_time_ms']}"
    assert len(neg["calls"].get("unlock_code_charge", [])) == 1
    assert len(neg["calls"].get("bsp_saradc_exit", [])) == 1
    assert neg["pwrdown_args"] == [1], f"WDT 复位负例必须调用 sfunc_pwrdown(1)，实际 {neg['pwrdown_args']}"

    # 正例：新 sw_reset_kick(4) 置 LVDCON[24] | (4<<8) -> sw_rst_flag=4 -> 直跳 0x100252DE 免按键冷启
    pos = _run_boot_case((1 << 24) | (4 << 8), expect_pwrdown=False)
    assert pos["sw_rst_flag"] == 4, f"sw_reset_kick(4) 后 sw_reset_source_get 应返回 4，实际 {pos['sw_rst_flag']}"
    assert pos["crstpnd_after_src"] == (1 << 24), f"应清除 CRSTPND BIT(24)，实际 {pos['crstpnd_after_src']:#x}"
    assert pos["reached_direct_boot"], "sw_reset_kick(4) 正例必须直达 0x100252DE 免按键开机"
    assert pos["pwrdown_args"] == [], f"sw_reset_kick(4) 正例严禁调用 sfunc_pwrdown：{pos['pwrdown_args']}"
    assert "bsp_key_pwr_scan" not in pos["calls"]

    return {
        "wdt_neg_sw_rst_flag": neg["sw_rst_flag"],
        "wdt_neg_press_time_ms": neg["press_time_ms"][0],
        "wdt_neg_sfunc_pwrdown_arg": neg["pwrdown_args"][0],
        "sw_pos_sw_rst_flag": pos["sw_rst_flag"],
        "sw_pos_direct_boot_0x100252de": pos["reached_direct_boot"],
        "sw_pos_sfunc_pwrdown_calls": len(pos["pwrdown_args"]),
    }


def _case_u05_module_d_ota_disc_guard(
    xcod: bytes,
    stock_xcod: bytes | None = None,
    info_block: bytes | None = None,
) -> dict:
    """Case U-05：Module D 250 ms + .hook_01b6ca 关中断 + RAM sw_reset_kick(4) + power_on_check_do 正负对抗证明。"""
    lock_fota_start = FLASH + 0x1B200
    lock_fota_end = FLASH + 0x1BC00
    initial_lvdcon = 0x00001F01
    expected_sfr_seq = [
        (0x430, 1),          # PICCONCLR = 1 (关全局中断)
        (0x444, 0),          # PICEN = 0 (屏蔽全部 32 路外设 IRQ)
        (0x3C0, 0x00000001), # sw_reset_kick Write #1: LVDCON &= ~0x1F00
        (0x3C0, 0x00001001), # sw_reset_kick Write #2: LVDCON |= BIT(12)
        (0x3C0, 0x00001401), # sw_reset_kick Write #3: LVDCON |= (4 << 8)
    ]

    # 校验镜像内 XCOD 0x07C74 -> RAM 0x00028874 的原厂 sw_reset_kick 精确字节未遭篡改
    actual_sw_reset = xcod[0x07C74 : 0x07C74 + len(STOCK_SW_RESET_KICK_BYTES)]
    assert actual_sw_reset == STOCK_SW_RESET_KICK_BYTES, (
        f"XCOD 0x07C74 sw_reset_kick 字节异常：{actual_sw_reset.hex()}"
    )

    def _assert_clean_masked_sw_reset(res: dict, label: str) -> None:
        emu: RV32Emulator = res["emu"]
        seq = [(addr, val) for _pc, addr, val in res["sfr_events"]]
        assert seq == expected_sfr_seq, f"{label} SFR 写序列错误：{seq}（期望 {expected_sfr_seq}）"
        assert res["post_mask_bad_pcs"] == [], (
            f"{label} 关中断后发生越界 XIP/RAM 取指：{[hex(p) for p in res['post_mask_bad_pcs'][:8]]}"
        )
        assert len(res["sw_reset_entries"]) == 1, f"{label} 未精确调用一次 RAM sw_reset_kick：{res['sw_reset_entries']}"
        arg_a0, ret_ra = res["sw_reset_entries"][0]
        assert arg_a0 == 4, f"{label} sw_reset_kick 参数 a0 必须为 4 (SW_RST_FLAG)，实际 {arg_a0}"
        assert lock_fota_start <= ret_ra < lock_fota_end, (
            f"{label} sw_reset_kick 返回地址不在 lock_code_fota 内：{ret_ra:#x}"
        )
        # 确认真实执行了原厂 0x0002887C (0xca873733) 与 0x00028884 (0xc2c74733) 两条位操作指令
        assert emu.calls.get("bluetrum_bitop") == [
            (0x0002887C, 0xCA873733),
            (0x00028884, 0xC2C74733),
        ], f"{label} sw_reset_kick 未完整执行原厂位操作：{emu.calls.get('bluetrum_bitop')}"
        for pc, addr, _val in res["sfr_events"]:
            if addr in (0x430, 0x444):
                assert lock_fota_start <= pc < lock_fota_end, (
                    f"{label} 中断屏蔽指令 0x{addr:x} 越出 lock_code_fota：{pc:#x}"
                )
            elif addr == 0x3C0:
                assert SW_RESET_KICK_RAM_START <= pc < SW_RESET_KICK_RAM_END, (
                    f"{label} LVDCON 写指令越出 RAM sw_reset_kick：{pc:#x}"
                )
        assert res["outcome"] == "clean_sw_reset_kick" and res["bts_feeds"] == 0, (
            f"{label} 关中断软复位失败：outcome={res['outcome']} bts_feeds={res['bts_feeds']}"
        )
        assert len(res["halt_pcs"]) == 1 and lock_fota_start <= res["halt_pcs"][0] < lock_fota_end, (
            f"{label} 最终停机自旋 PC 越出 lock_code_fota：{res['halt_pcs']}"
        )
        assert emu.read_u(0x430, 4) == 1
        assert emu.read_u(0x444, 4) == 0
        assert emu.read_u(0x3C0, 4) == 0x00001401
        assert emu.read_u(0x68, 4) == 0, f"{label} 不应再触发 WDT_RST 写入 0x68"
        assert "ota_disc_cleanup" not in emu.calls and "fota_uninit" not in emu.calls

    # 0) 硅片根因复现（原厂 1.2.5 未补丁 0x1001B6CA）：未关中断写 WDTCON=0x0A000110，被 bts 持续喂狗至 0x0A 假死
    stock_reproduced = False
    if stock_xcod is not None:
        r_stock = _run_ota_reset_with_bts_hazard(
            stock_xcod, flag=0x02, committed=1, elapsed_ms=3000, expect_halt=True
        )
        assert r_stock["captured_ms"] == [3000], f"原厂 1.2.5 延迟应为 3000 ms，实际 {r_stock['captured_ms']}"
        assert [(a, v) for _pc, a, v in r_stock["sfr_events"]] == [(0x68, 0x0A000110)]
        assert r_stock["outcome"] == "hung_by_bts_wdt_feed" and r_stock["bts_feeds"] >= 5
        assert r_stock["emu"].read_u(0x68, 4) == 0x0A, "原厂 1.2.5 在 bts 抢占下 WDTCON 应被持续清为 0x0A"
        stock_reproduced = True

    # 1a) 边界：tick = 249 ms 尚未到期，绝不触发复位或写任何 SFR
    r_249 = _run_ota_reset_with_bts_hazard(
        xcod, flag=0x02, committed=1, elapsed_ms=249, expect_halt=False, initial_lvdcon=initial_lvdcon
    )
    assert r_249["captured_ms"] == [250], f"Module D 延迟应为 250 ms，实际 {r_249['captured_ms']}"
    assert r_249["sfr_events"] == [] and r_249["outcome"] == "returned"
    assert r_249["emu"].read_u(0x3C0, 4) == initial_lvdcon and r_249["emu"].read_u(0x444, 4) == 0xFFFFFFFF

    # 1b) 路径 1（250 ms 计时到期自动重启）：严格 PICCONCLR=1 -> PICEN=0 -> RAM sw_reset_kick(4) 3 次写 LVDCON
    r_250 = _run_ota_reset_with_bts_hazard(
        xcod, flag=0x02, committed=1, elapsed_ms=250, expect_halt=True, initial_lvdcon=initial_lvdcon
    )
    assert r_250["captured_ms"] == [250]
    _assert_clean_masked_sw_reset(r_250, "Path1(250ms)")

    # 2) 路径 2（已提交后提前断连，覆盖全部 3 种 OR 边界组合）：统一跳 0x1001B6CA 关中断调用 sw_reset_kick(4)
    for label, flg, cmt in (
        ("Path2(flag=0x22,committed=1)", 0x22, 1),
        ("Path2(flag=0x21,committed=1)", 0x21, 1),
        ("Path2(flag=0x22,committed=0)", 0x22, 0),
    ):
        r_disc = _run_ota_reset_with_bts_hazard(
            xcod, flag=flg, committed=cmt, elapsed_ms=10, expect_halt=True, initial_lvdcon=initial_lvdcon
        )
        _assert_clean_masked_sw_reset(r_disc, label)

    # 3) 路径 3（未提交中途断连：flag bit1=0 & committed=0）：零写 SFR、安全回退原厂 0x100219CE
    r_mid = _run_ota_reset_with_bts_hazard(
        xcod, flag=0x20, committed=0, elapsed_ms=0, expect_halt=False, initial_lvdcon=initial_lvdcon
    )
    assert r_mid["sfr_events"] == [], f"未提交中途断连严禁写 SFR：{r_mid['sfr_events']}"
    assert r_mid["emu"].read_u(0x430, 4) == 0 and r_mid["emu"].read_u(0x444, 4) == 0xFFFFFFFF
    assert r_mid["emu"].read_u(0x3C0, 4) == initial_lvdcon and r_mid["emu"].read_u(0x68, 4) == 0
    assert r_mid["sw_reset_entries"] == []
    assert len(r_mid["emu"].calls.get("ota_disc_cleanup", [])) == 1

    # 4) 复位后真实冷启门禁证明：sw_reset_source_get(0x100361A2) + power_on_check_do(0x1002510A) 负例 vs 正例
    boot_proof = _verify_post_reset_power_on_check_do(
        stock_xcod if stock_xcod is not None else xcod,
        info_block=info_block,
    )

    return {
        "wdt_delay_ms": 250,
        "stock_bts_hang_reproduced": stock_reproduced,
        "sw_reset_kick_ram_va": hex(SW_RESET_KICK_RAM_START),
        "sfr_reset_sequence": [
            "0x430=1",
            "0x444=0",
            "0x3c0&=~0x1f00",
            "0x3c0|=0x1000",
            "0x3c0|=0x0400",
        ],
        "post_commit_disc_combos_verified": 3,
        "post_commit_disc_cleanup_calls": 0,
        "mid_transfer_disc_cleanup_calls": 1,
        "power_on_check_proof": boot_proof,
    }


def _case_u06_v21_and_debug(xcod: bytes, is_debug: bool) -> dict:
    """Case U-06：v2.1 HID 0x3B/0x3C/0x3D 实证（真 0x2B/0x2C 派发与真 0x10055106 非 TWS 延迟）及 v2-debug HID 0x3E。"""
    emu = RV32Emulator(xcod)
    i2c_writes: list[tuple[int, int, int]] = []
    bt_state: dict[str, object] = {}

    def on_hid_send(e: RV32Emulator, _a: int) -> bool:
        buf, length = e.u.reg_read(A0), e.u.reg_read(A1)
        e.hid_replies.append(bytes(e.u.mem_read(buf, length)))
        e.ret(0)
        return True

    def on_acm_i2c(e: RV32Emulator, _a: int) -> bool:
        i2c_writes.append((e.u.reg_read(A0) & 0xFF, e.u.reg_read(A1) & 0xFF, e.u.reg_read(A2) & 0xFF))
        e.ret(0)
        return True

    emu.custom_hooks[FLASH + 0x0E46E] = on_hid_send
    emu.custom_hooks[FLASH + 0x1D77C] = on_acm_i2c
    emu.custom_hooks[FLASH + 0x1D6DA] = lambda e, _a: (e.record("acm_i2s_reinit"), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x1D92C] = lambda e, _a: (e.record("acm_mute"), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x1D964] = lambda e, _a: (e.record("acm_unmute"), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x308CA] = lambda e, _a: (e.record("cm_write", e.u.reg_read(A1), e.u.reg_read(A2)), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x307B8] = lambda e, _a: (e.record("cm_sync"), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x5D9BE] = lambda e, _a: (e.ret(3), True)[1]
    emu.custom_hooks[FLASH + 0x5D9D6] = lambda e, _a: (e.ret(2), True)[1]
    emu.custom_hooks[FLASH + 0x5E66C] = lambda e, _a: (e.record("bt_multipoint_apply"), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x5E1CC] = lambda e, _a: (e.record("bt_clear_pdl"), e.ret(0), True)[2]
    _attach_real_bt_dispatch(emu, bt_state)

    def send_hid(packet: bytes) -> bytes | None:
        emu.hid_replies.clear()
        emu.u.mem_write(0x64000, packet.ljust(64, b"\x00"))
        emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
        return emu.hid_replies[-1] if emu.hid_replies else None

    # 1) 非 TWS (0x142A2=0) + SBC (0x21711=0) 与 AAC (0x21711=2) 真原厂 0x2B/0x2C -> 0x10054D30 & 0x10055106 端到端证明
    emu.write_u(0x14366, 0xFF00, 2)  # L clipping
    emu.write_u(0x1436A, 0x4000, 2)  # R normal
    emu.write_u(0x14368, 0x9F80, 2)  # avg
    emu.write_u(0x4E53E, 10, 1)      # 96 kHz (SYS52_RATE_96K = 10)
    emu.write_u(0x21711, 0, 1)       # SBC codec id = 0
    assert emu.read_u(0x17EC4, 2) == 60 and emu.read_u(0x17EC6, 2) == 280
    assert emu.read_u(0x41774, 2) == 280

    # SBC 开启游戏模式 -> 投递 0x2B -> 真 0x10054D30 写 0x40ACC=60, 0x41328 bit20=1，0x41774 仍为 280
    emu.calls.clear()
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x02, 0x01, 0x01]))
    assert emu.calls.get("bt_send_msg") == [(0x2B,)]
    assert emu.read_u(0x40ACC, 2) == 60 and emu.read_u(0x41774, 2) == 280
    r3b_sbc = send_hid(bytes([0x4B, 0x80, 0x3B, 0x00]))
    assert r3b_sbc is not None and r3b_sbc[:4] == bytes([0x4B, 0x80, 0x3B, 14])
    assert struct.unpack_from("<HHHBBBBBH B".replace(" ", ""), r3b_sbc, 4) == (0xFF00, 0x4000, 0x9F80, 10, 0x01, 3, 2, 0, 60, 1)
    r3c_sbc = send_hid(bytes([0x4B, 0x80, 0x3C, 0x01, 0x01]))
    assert r3c_sbc is not None and r3c_sbc[:8] == bytes([0x4B, 0x80, 0x3C, 4, 1, 1, 60, 0])

    # 关闭游戏模式 -> 投递 0x2C -> 真 0x10054D30 恢复 0x40ACC=280, game_get=0
    emu.calls.clear()
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x02, 0x01, 0x00]))
    assert emu.calls.get("bt_send_msg") == [(0x2C,)]
    assert emu.read_u(0x40ACC, 2) == 280
    r3c_off = send_hid(bytes([0x4B, 0x80, 0x3C, 0x01, 0x01]))
    assert r3c_off is not None and r3c_off[:8] == bytes([0x4B, 0x80, 0x3C, 4, 1, 0]) + struct.pack("<H", 280)

    # AAC (0x21711=2) 开启游戏模式 + 模拟 bts 延迟 3 次 mdelay(2) 后才完成抢占 -> 精确收 80 ms (60+20)
    emu.write_u(0x21711, 2, 1)       # AAC codec id = 2
    bt_state["bt_delay_polls"] = 3
    emu.calls.clear()
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x02, 0x01, 0x01]))
    assert emu.calls.get("bt_send_msg") == [(0x2B,)]
    assert emu.calls.get("rt_thread_mdelay") == [(2,), (2,), (2,)], f"应精确轮询 3 次 mdelay(2)：{emu.calls.get('rt_thread_mdelay')}"
    assert emu.read_u(0x40ACC, 2) == 80 and emu.read_u(0x41774, 2) == 280
    r3b_aac = send_hid(bytes([0x4B, 0x80, 0x3B, 0x00]))
    assert r3b_aac is not None and struct.unpack_from("<HHHBBBBBHB", r3b_aac, 4) == (0xFF00, 0x4000, 0x9F80, 10, 0x01, 3, 2, 2, 80, 1)
    r3c_aac = send_hid(bytes([0x4B, 0x80, 0x3C, 0x01, 0x01]))
    assert r3c_aac is not None and r3c_aac[:8] == bytes([0x4B, 0x80, 0x3C, 4, 1, 1, 80, 0])

    # 模拟 bts 卡死永不更新 -> 必须在 <= 10 次 mdelay(2) 内安全收敛返回，绝不死循环
    bt_state["bt_delay_polls"] = -1
    emu.calls.clear()
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x02, 0x01, 0x00]))
    assert emu.calls.get("bt_send_msg") == [(0x2C,)]
    assert emu.calls.get("rt_thread_mdelay") == [(2,)] * 10, f"bts 卡死时必须严格上限 10 次 mdelay(2)：{emu.calls.get('rt_thread_mdelay')}"
    bt_state["bt_delay_polls"] = 0

    # HID 0x3C sub 1 非法布尔参数 (2, 0xFF) 必须拒收且零状态变更
    for bad_en, bad_p in ((2, 0), (0xFF, 0), (1, 2), (0, 0xFF)):
        emu.calls.clear()
        send_hid(bytes([0x4B, 0x01, 0x3C, 0x03, 0x01, bad_en, bad_p]))
        assert "bt_send_msg" not in emu.calls and "cm_sync" not in emu.calls

    # 2) HID 0x3C 配对、不关机清 PDL、一拖二 LDAC 互斥
    emu.calls.clear()
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x02, 0x02, 0x01]))
    assert emu.calls.get("bt_pair") == [(0x0C,)]

    emu.write_u(0x4E4C0, 4, 1)  # BT mode
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x02, 0x03, 0x01]))
    assert len(emu.calls.get("bt_clear_pdl", [])) == 1 and emu.read_u(0x4E4C0) == 4  # 不关机！

    emu.write_u(0x17E54, 1, 1)
    emu.write_u(0x4E53B, 1, 1)  # LDAC enabled
    # 未声明 force_disable_ldac=1 -> 必须拒绝
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x03, 0x04, 0x01, 0x00]))
    assert emu.read_u(0x17E54) == 1 and emu.read_u(0x4E53B) == 1
    # 声明 force_disable_ldac=1 -> 允许开启一拖二并强制清零 LDAC
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x03, 0x04, 0x01, 0x01]))
    assert emu.read_u(0x17E54) == 2 and emu.read_u(0x4E53B) == 0
    r3c_g4 = send_hid(bytes([0x4B, 0x80, 0x3C, 0x01, 0x04]))
    assert r3c_g4 is not None and r3c_g4[:7] == bytes([0x4B, 0x80, 0x3C, 3, 4, 1, 0])

    # 3) HID 0x3D 0.05 dB 平衡（拒绝正增益/越界 >480，Ch1/Ch2 同步）+ 单声道 -3 dB 下混（Ch2 180° 反相）
    i2c_writes.clear()
    send_hid(bytes([0x4B, 0x01, 0x3D, 0x05, 0x01]) + struct.pack("<HH", 481, 0))
    assert not i2c_writes, "超过 480 步必须拒绝且不写 I2C"

    send_hid(bytes([0x4B, 0x01, 0x3D, 0x05, 0x01]) + struct.pack("<HH", 30, 60))
    # 解析左右箱 Ch1 (0x7C..0x7F) 与 Ch2 (0x80..0x83)
    reg_map: dict[tuple[int, int], int] = {}
    for chip, reg, val in i2c_writes:
        if reg != 0x00:
            reg_map[(chip, reg)] = val
    l_ch1 = struct.unpack(">I", bytes(reg_map[(0x5C, 0x7C + i)] for i in range(4)))[0]
    l_ch2 = struct.unpack(">I", bytes(reg_map[(0x5C, 0x80 + i)] for i in range(4)))[0]
    r_ch1 = struct.unpack(">I", bytes(reg_map[(0x58, 0x7C + i)] for i in range(4)))[0]
    r_ch2 = struct.unpack(">I", bytes(reg_map[(0x58, 0x80 + i)] for i in range(4)))[0]
    assert l_ch1 == l_ch2 <= 0x00800000 and r_ch1 == r_ch2 <= 0x00800000
    l_db = 20.0 * math.log10(l_ch1 / float(1 << 23))
    r_db = 20.0 * math.log10(r_ch1 / float(1 << 23))
    assert abs(l_db - (-1.50)) < 0.005 and abs(r_db - (-3.00)) < 0.005, (l_db, r_db)
    r3d_b = send_hid(bytes([0x4B, 0x80, 0x3D, 0x01, 0x01]))
    assert r3d_b is not None and r3d_b[:9] == bytes([0x4B, 0x80, 0x3D, 5, 1]) + struct.pack("<HH", 30, 60)

    # 一键单声道 -3 dB 下混（0x58 & 0x5C P04:0x20..0x2F，Ch2 严格反相）
    i2c_writes.clear()
    send_hid(bytes([0x4B, 0x01, 0x3D, 0x02, 0x02, 0x01]))
    mono_regs = {(c, r): v for c, r, v in i2c_writes if r != 0x00}
    for chip in (0x58, 0x5C):
        words = [struct.unpack(">I", bytes(mono_regs[(chip, b + i)] for i in range(4)))[0] for b in (0x20, 0x24, 0x28, 0x2C)]
        assert words == [0x005A8279, 0x005A8279, 0xFFA57D87, 0xFFA57D87], f"chip {chip:#x} mono words={words}"
    send_hid(bytes([0x4B, 0x01, 0x3D, 0x02, 0x02, 0x00]))
    assert len(emu.calls.get("acm_i2s_reinit", [])) == 1

    dbg_info: dict[str, object] = {}
    if is_debug:
        # 开机默认休眠（v2_debug_armed == 0）：sub_op=2 RAM peek 必须被静默拒绝
        emu.write_u(0x2BBF4, 0, 1)
        assert send_hid(bytes([0x4B, 0x80, 0x3E, 0x06, 0x02]) + struct.pack("<IB", 0x0002BBE0, 16)) is None
        # sub_op=0 显式开启调试代理（自动入环 0xE1）-> sub_op=1 写入 0xA5（入槽 1，head=2）
        send_hid(bytes([0x4B, 0x01, 0x3E, 0x02, 0x00, 0x01]))
        send_hid(bytes([0x4B, 0x01, 0x3E, 0x02, 0x01, 0xA5]))
        r3e_ring = send_hid(bytes([0x4B, 0x80, 0x3E, 0x01, 0x01]))
        assert r3e_ring is not None and r3e_ring[:8] == bytes([0x4B, 0x80, 0x3E, 7, 1, 2, 0xE1, 0xA5])
        # 非白名单 MMIO (0x00000068) 必须严格拒绝
        assert send_hid(bytes([0x4B, 0x80, 0x3E, 0x06, 0x02]) + struct.pack("<IB", 0x00000068, 4)) is None
        # 白名单窗口 R1 (0x0002BBF0, 16 B) 必须放行并读回 v2_debug_armed == 1，同时自动入环 0xE2
        r3e_ok = send_hid(bytes([0x4B, 0x80, 0x3E, 0x06, 0x02]) + struct.pack("<IB", 0x0002BBF0, 16))
        assert r3e_ok is not None and r3e_ok[:6] == bytes([0x4B, 0x80, 0x3E, 18, 2, 16])
        assert r3e_ok[6 + 4] == 1  # 0x2BBF4 == v2_debug_armed == 1
        r3e_ring2 = send_hid(bytes([0x4B, 0x80, 0x3E, 0x01, 0x01]))
        assert r3e_ring2 is not None and r3e_ring2[:9] == bytes([0x4B, 0x80, 0x3E, 7, 1, 3, 0xE1, 0xA5, 0xE2])
        dbg_info = {
            "hid_3e_dormant_at_boot": True,
            "hid_3e_ring_log_ok": True,
            "hid_3e_mmio_rejected": True,
            "hid_3e_r1_peek_ok": True,
        }

    return {
        "hid_3b_len": 14,
        "hid_3c_multipoint_ldac_mutex": True,
        "hid_3d_bal_db": (round(l_db, 4), round(r_db, 4)),
        "hid_3d_mono_ch2_inverted": True,
        **dbg_info,
    }


def create_v2_harness(xcod: bytes) -> tuple[RV32Emulator, dict[str, object]]:
    """构造可复用的 v2-full / v2-debug Unicorn RV32IMC 硬件桩环境（含 NVRAM、I2C、HID/GAIA 钩子）。"""
    emu = RV32Emulator(xcod)
    state: dict[str, object] = {
        "nvram": {
            0xC0: fot_tool.encode_v2_cfg(fot_tool.V2Cfg()),
            0xD0: fot_tool.encode_v2_cfg_ext(fot_tool.V2CfgExt()),
            0xF7: b"\x01",
            0x04: b"\x08",
        },
        "events": [],
        "i2c_writes": [],
        "acm_regs": {0x58: {}, 0x5C: {}},
        "acm_page": {0x58: 0, 0x5C: 0},
        "i2c_bus": {
            "active": False,
            "chip": None,
            "is_read": False,
            "reg": None,
            "read_val": 0,
            "force_nack": False,
            "seq": [],
        },
    }
    emu.u.mem_write(0x2BBE0, state["nvram"][0xC0])
    emu.write_u(0x40428, 1, 1)
    emu.write_u(0x14281, 14, 1)
    emu.write_u(0x14280, 0x10, 1)
    emu.write_u(0x14284, 0x12, 1)

    def on_hid_send(e: RV32Emulator, _a: int) -> bool:
        buf, length = e.u.reg_read(A0), e.u.reg_read(A1)
        e.hid_replies.append(bytes(e.u.mem_read(buf, length)))
        e.ret(0)
        return True

    def on_ble_send(e: RV32Emulator, _a: int) -> bool:
        buf, length = e.u.reg_read(A1), e.u.reg_read(A2)
        pkt = bytes(e.u.mem_read(buf, length))
        e.ble_notifications.append(pkt)
        state["events"].append(("gaia_send", pkt))
        e.ret(0)
        return True

    def on_cm_read(e: RV32Emulator, _a: int) -> bool:
        ptr, key, sz = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
        nv = state["nvram"]
        blob = nv.get(key, b"\xFF" * sz)
        e.u.mem_write(ptr, blob[:sz].ljust(sz, b"\xFF"))
        e.record("cm_read", key, sz)
        e.ret(0)
        return True

    def on_cm_write(e: RV32Emulator, _a: int) -> bool:
        ptr, key, sz = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
        state["nvram"][key] = bytes(e.u.mem_read(ptr, sz))
        e.record("cm_write", key, sz)
        e.ret(0)
        return True

    def on_cm_sync(e: RV32Emulator, _a: int) -> bool:
        e.record("cm_sync")
        e.ret(0)
        return True

    def on_bsp_set_vol(e: RV32Emulator, _a: int) -> bool:
        vol = e.u.reg_read(A0) & 0xFF
        e.write_u(0x4E4F1, vol, 1)
        e.record("bsp_set_volume", vol)
        e.ret(0)
        return True

    def on_uac_mute(e: RV32Emulator, _a: int) -> bool:
        m = e.u.reg_read(A0) & 0xFF
        flags = e.read_u(0x4E575)
        if m:
            if (flags & 0x02) == 0:
                e.write_u(0x4E575, flags | 0x02, 1)
                e.write_u(0x4E56D, 1, 1)
        else:
            if (flags & 0x02) != 0:
                e.write_u(0x4E575, flags & ~0x02, 1)
                e.write_u(0x4E56D, 0, 1)
        e.record("uac_mute", m)
        e.ret(0)
        return True

    def on_acm_write_reg(e: RV32Emulator, _a: int) -> bool:
        chip = e.u.reg_read(A0) & 0xFF
        reg = e.u.reg_read(A1) & 0xFF
        val = e.u.reg_read(A2) & 0xFF
        bus = state["i2c_bus"]
        if bus["force_nack"]:
            e.record("acm_write_nack", chip, reg, val)
            e.ret(0)
            return True
        state["i2c_writes"].append((chip, reg, val))
        state["events"].append(("i2c_write", chip, reg, val))
        if reg == 0x00:
            state["acm_page"][chip] = val
        else:
            pg = state["acm_page"].get(chip, 0)
            state["acm_regs"].setdefault(chip, {})[(pg, reg)] = val
        e.ret(1)
        return True

    def on_acm_mute(e: RV32Emulator, _a: int) -> bool:
        state["events"].append(("acm_mute",))
        e.record("acm_mute")
        e.ret(0)
        return True

    def on_acm_unmute(e: RV32Emulator, _a: int) -> bool:
        state["events"].append(("acm_unmute",))
        e.record("acm_unmute")
        e.ret(0)
        return True

    def on_acm_reinit(e: RV32Emulator, _a: int) -> bool:
        state["events"].append(("acm_i2s_reinit",))
        e.record("acm_i2s_reinit")
        e.ret(0)
        return True

    # 真位操作 I2C 原语模拟器（供 v2-debug HID 0x3D sub 0x80 端到端实测）
    def on_i2c_start(e: RV32Emulator, _a: int) -> bool:
        bus = state["i2c_bus"]
        bus["seq"].append("RSTART" if bus["active"] else "START")
        bus["active"] = True
        bus["chip"] = None
        e.ret(0)
        return True

    def on_i2c_stop(e: RV32Emulator, _a: int) -> bool:
        bus = state["i2c_bus"]
        bus["seq"].append("STOP")
        bus["active"] = False
        bus["chip"] = None
        bus["reg"] = None
        e.ret(0)
        return True

    def on_i2c_write_byte(e: RV32Emulator, _a: int) -> bool:
        b = e.u.reg_read(A0) & 0xFF
        bus = state["i2c_bus"]
        bus["seq"].append(("W", b))
        if bus["chip"] is None:
            bus["chip"] = b & 0xFE
            bus["is_read"] = bool(b & 1)
            if bus["is_read"] and bus["reg"] is not None:
                pg = state["acm_page"].get(bus["chip"], 0)
                bus["read_val"] = state["acm_regs"].get(bus["chip"], {}).get((pg, bus["reg"]), 0xEE)
        else:
            bus["reg"] = b
        e.ret(0)
        return True

    def on_i2c_wait_ack(e: RV32Emulator, _a: int) -> bool:
        bus = state["i2c_bus"]
        ack = 0 if bus["force_nack"] else 1
        bus["seq"].append("ACK" if ack else "NACK")
        e.ret(ack)
        return True

    def on_i2c_read_byte(e: RV32Emulator, _a: int) -> bool:
        bus = state["i2c_bus"]
        val = bus["read_val"] & 0xFF
        bus["seq"].append(("R", val))
        e.ret(val)
        return True

    def on_i2c_send_nack(e: RV32Emulator, _a: int) -> bool:
        state["i2c_bus"]["seq"].append("M_NACK")
        e.ret(0)
        return True

    emu.custom_hooks[FLASH + 0x0E46E] = on_hid_send
    emu.custom_hooks[FLASH + 0x58EB4] = on_ble_send
    emu.custom_hooks[0x2B0D8] = lambda e, _a: (e.ret(1), True)[1]
    emu.custom_hooks[FLASH + 0x24B30] = lambda e, _a: (e.ret(0), True)[1]
    emu.custom_hooks[FLASH + 0x30868] = on_cm_read
    emu.custom_hooks[FLASH + 0x308CA] = on_cm_write
    emu.custom_hooks[FLASH + 0x307B8] = on_cm_sync
    emu.custom_hooks[FLASH + 0x21020] = on_bsp_set_vol
    emu.custom_hooks[FLASH + 0x0C014] = on_uac_mute
    emu.custom_hooks[FLASH + 0x28560] = lambda e, _a: (e.record("led_update"), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x1D77C] = on_acm_write_reg
    emu.custom_hooks[FLASH + 0x1D92C] = on_acm_mute
    emu.custom_hooks[FLASH + 0x1D964] = on_acm_unmute
    emu.custom_hooks[FLASH + 0x1D6DA] = on_acm_reinit
    emu.custom_hooks[FLASH + 0x1D4C4] = on_i2c_start
    emu.custom_hooks[FLASH + 0x1D53C] = on_i2c_stop
    emu.custom_hooks[FLASH + 0x1D58E] = on_i2c_write_byte
    emu.custom_hooks[FLASH + 0x1D3F8] = on_i2c_wait_ack
    emu.custom_hooks[FLASH + 0x1D61C] = on_i2c_read_byte
    emu.custom_hooks[FLASH + 0x1D462] = on_i2c_send_nack
    emu.custom_hooks[FLASH + 0x5D9BE] = lambda e, _a: (e.ret(3), True)[1]
    emu.custom_hooks[FLASH + 0x5D9D6] = lambda e, _a: (e.ret(2), True)[1]
    emu.custom_hooks[FLASH + 0x5E386] = lambda e, _a: (e.record("bt_stack_init"), e.ret(1), True)[2]
    emu.custom_hooks[FLASH + 0x5E66C] = lambda e, _a: (
        state["events"].append(("bt_multipoint_apply",)),
        e.record("bt_multipoint_apply"),
        e.ret(0),
        True,
    )[3]
    emu.custom_hooks[FLASH + 0x5E1CC] = lambda e, _a: (e.record("bt_clear_pdl"), e.ret(0), True)[2]
    _attach_real_bt_dispatch(emu, state)
    return emu, state


def _case_u07_adversarial_boundary_matrix(
    xcod: bytes, is_full: bool, is_debug: bool, profile_id: int
) -> dict:
    """Case U-07：全边界与对抗性 Unicorn 矩阵（ABI 不变量、音量、持久/临时、损坏恢复、声学防爆音、一拖二、GAIA F31 0x01..0x0F 与 v2-debug I2C 硬护栏）。"""
    if not is_full:
        # v2-lite 额外验证：未授权的新洞位/功能均不激活，仅跑核心 HID/GAIA ABI 哨兵校验
        emu_l = RV32Emulator(xcod)
        emu_l.custom_hooks[FLASH + 0x0E46E] = lambda e, _a: (
            e.hid_replies.append(bytes(e.u.mem_read(e.u.reg_read(A0), e.u.reg_read(A1)))),
            e.ret(0),
            True,
        )[2]
        emu_l.custom_hooks[FLASH + 0x1D6DA] = lambda e, _a: (e.record("acm_i2s_reinit"), e.ret(0), True)[2]
        emu_l.custom_hooks[FLASH + 0x308CA] = lambda e, _a: (e.ret(0), True)[1]
        emu_l.custom_hooks[FLASH + 0x307B8] = lambda e, _a: (e.ret(0), True)[1]
        for pkt in (
            bytes([0x4B, 0x80, 0x30, 0x00]),
            bytes([0x4B, 0x01, 0x30, 0x01, 0x01]),
            bytes([0x4B, 0x01, 0x3A, 0x01, 0x01]),
            bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x58, 0x00, 0x00, 0x01]),
            bytes([0x4B, 0x80, 0x3E, 0x01, 0x00]),
        ):
            emu_l.hid_replies.clear()
            emu_l.u.mem_write(0x64000, pkt.ljust(64, b"\x00"))
            emu_l.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
        # v2-lite 短传输长度 s2 < 4 与 s2 < 4 + in[3] 严格拒收（零回包、零状态改写、ABI 守恒）
        emu_l.write_u(0x4E551, 0, 1)
        emu_l.write_u(0x2BBF0, 0, 1)
        short_lite_cases = [
            (bytes([0x4B, 0x80, 0x30, 0x00]), 3),
            (bytes([0x4B, 0x01, 0x30, 0x01, 0x01]), 4),
            (bytes([0x4B, 0x01, 0x01, 0x00]), 3),
            (bytes([0x4B, 0x01, 0x04, 0x02, 0x00, 0x00]), 5),
            (bytes([0x4B, 0x80, 0x2D, 0x00]), 3),
            (bytes([0x4B, 0x01, 0x2D, 0x01, 0x02]), 4),
        ]
        for pkt, xfer_len in short_lite_cases:
            emu_l.hid_replies.clear()
            emu_l.calls.clear()
            emu_l.u.mem_write(0x64000, pkt.ljust(64, b"\xAA"))
            emu_l.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, xfer_len), seed_sentinels=True)
            assert not emu_l.hid_replies, f"v2-lite 短包不应回包：{pkt.hex()} s2={xfer_len}"
            assert "acm_i2s_reinit" not in emu_l.calls
            assert emu_l.read_u(0x4E551) == 0 and emu_l.read_u(0x2BBF0) == 0
        return {
            "mode": "v2-lite-isolation",
            "short_xfer_rejected": len(short_lite_cases),
            "abi_checked_calls": emu_l.abi_checked_calls,
        }

    total_abi_calls = 0

    def _make_harness() -> tuple[RV32Emulator, dict[str, object]]:
        return create_v2_harness(xcod)

    def _hid(emu: RV32Emulator, pkt: bytes, xfer_len: int = 64) -> bytes | None:
        emu.hid_replies.clear()
        emu.messages.clear()
        emu.u.mem_write(0x64000, pkt.ljust(64, b"\x00"))
        emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, xfer_len), seed_sentinels=True)
        return emu.hid_replies[-1] if emu.hid_replies else None

    def _f31_raw(emu: RV32Emulator, pdu: bytes, transport: int = 1) -> list[bytes]:
        emu.ble_notifications.clear()
        emu.u.mem_write(0x38004, pdu)
        emu.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), transport), seed_sentinels=True)
        for rsp in emu.ble_notifications:
            assert len(rsp) <= 20, f"GAIA F31 响应超 20 B：{len(rsp)} ({rsp.hex()})"
        return list(emu.ble_notifications)

    def _f31(emu: RV32Emulator, op: int, payload: bytes = b"") -> bytes:
        rsps = _f31_raw(emu, bytes([0x00, 0x1D, 0x3E, op]) + payload)
        assert len(rsps) == 1, f"F31 op={op:#x} 期望单帧响应，实际 {len(rsps)}"
        return rsps[0]

    def _cold_boot(emu: RV32Emulator, state: dict[str, object]) -> None:
        """模拟完整冷启动：清零 R1 易失区 (0x2BBF0..0x2BBFF) 并运行 0x24E34 -> 0x24E82 -> 0x21EF6..0x21F06 -> 0x21F52。"""
        emu.u.mem_write(0x2BBF0, b"\x00" * 16)
        emu.write_u(0x4E551, 0, 1)
        emu.write_u(0x4E54C, 0, 1)
        emu.write_u(0x4E557, 0, 1)
        # 真实 sys_init (0x10024BD2..0x10024BEE)：清零 0x4E575 (sys_cb.mute bit1=0) 并立即置位 SPK_MUTE_LO 0x4E56D=1
        emu.write_u(0x4E56D, 1, 1)
        emu.write_u(0x4E575, 0, 1)
        emu.write_u(0x6200C, 0, 1)
        emu.write_u(0x4E514, 0xFFFFFFFF, 4)
        emu.write_u(0x4E50C, 9000, 4)
        # 模拟 0x10024DE2 已从 NVRAM 0xF7 加载 SYS+0x4F
        emu.write_u(0x4E53B, state["nvram"].get(0xF7, b"\x01")[0], 1)
        emu.write_u(0x17E54, 1, 1)
        # 重置 BT 低延迟运行态至开机默认非 TWS 态（bit20=0, 0x40ACC=280, 0x41774=280）
        emu.write_u(0x142A2, 0, 1)
        emu.write_u(0x41328, 0, 4)
        emu.write_u(0x40ACC, 280, 2)
        emu.write_u(0x41774, 280, 2)
        state["bt_delay_polls"] = 0
        state["pending_bt_msg"] = None
        state["pending_bt_polls"] = 0
        # 1) boot_nvram_load (0x10024E34)
        emu.u.reg_write(S1, 0x4E4EC)
        emu.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
        # 2) boot_acm_i2s_reinit (0x10024E82)
        emu.run(FLASH + 0x24E82, stop=FLASH + 0x24E86, check_callee_saved=True)
        # 3) boot_default_source (0x10024EDC)
        emu.u.reg_write(S1, 0x4E4EC)
        emu.run(FLASH + 0x24EDC, stop=FLASH + 0x24EE0, check_callee_saved=True)
        # 4) bt_cfg_init_21dd2 中 0x10021EF6..0x10021F06（xcfg.bt_2acl_en=0 试图覆盖 0x17E54=1）
        emu.write_u(0x402A8 + 0x48, 0x00, 1)
        emu.u.reg_write(A4, 0x402A8)
        emu.u.reg_write(A1, 0xAA)
        emu.u.reg_write(A3, 0xBB)
        emu.run(FLASH + 0x21EF6, stop=FLASH + 0x21F06, check_callee_saved=True)
        assert emu.u.reg_read(A1) == 0xAA and emu.u.reg_read(A3) == 0xBB, "0x10021F02 钩子破坏了 a1/a3"
        # 5) bt_cfg_post_stack_init (0x10021F52)
        emu.run(FLASH + 0x21F52, stop=FLASH + 0x21F56, check_callee_saved=True)

    # =========================================================================
    # Matrix A：音量边界全矩阵（USB HID 0x24 与 BLE GAIA F31 op 0x04 双通道全覆盖）
    # =========================================================================
    emu_vol, _ = _make_harness()
    vol_cases = 0

    def _run_vol(channel: str, payload: bytes) -> tuple[bool, bytes | None]:
        nonlocal vol_cases
        vol_cases += 1
        emu_vol.calls.clear()
        if channel == "hid":
            _hid(emu_vol, bytes([0x4B, 0x01, 0x24, len(payload)]) + payload)
            return True, None
        rsp = _f31(emu_vol, 0x04, payload)
        ok = (rsp[3] & 0x80) == 0
        return ok, rsp

    for ch in ("hid", "ble"):
        # 下溢钳位：cur=0 + (-1 / -16) -> 0
        for delta in (-1, -16):
            emu_vol.write_u(0x4E4F1, 0, 1)
            ok, rsp = _run_vol(ch, bytes([0xFE, delta & 0xFF]))
            assert ok and emu_vol.read_u(0x4E4F1) == 0 and "cm_sync" not in emu_vol.calls
            if rsp:
                assert rsp == bytes([0x00, 0x1D, 0x3F, 0x04, 0, (emu_vol.read_u(0x4E575) >> 1) & 1])
        # 上溢钳位：cur=16 + (+1 / +16) -> 16
        for delta in (1, 16):
            emu_vol.write_u(0x4E4F1, 16, 1)
            ok, rsp = _run_vol(ch, bytes([0xFE, delta & 0xFF]))
            assert ok and emu_vol.read_u(0x4E4F1) == 16 and "cm_sync" not in emu_vol.calls
            if rsp:
                assert rsp == bytes([0x00, 0x1D, 0x3F, 0x04, 16, (emu_vol.read_u(0x4E575) >> 1) & 1])
        # delta=0 不改值
        emu_vol.write_u(0x4E4F1, 9, 1)
        ok, rsp = _run_vol(ch, bytes([0xFE, 0]))
        assert ok and emu_vol.read_u(0x4E4F1) == 9 and "cm_sync" not in emu_vol.calls
        # 越界 delta (+17 / -17 / -128 / +127) 全部拒绝且不改动状态
        for bad_d in (17, -17, -128, 127):
            emu_vol.write_u(0x4E4F1, 9, 1)
            ok, rsp = _run_vol(ch, bytes([0xFE, bad_d & 0xFF]))
            assert emu_vol.read_u(0x4E4F1) == 9 and "bsp_set_volume" not in emu_vol.calls and "cm_sync" not in emu_vol.calls
            if ch == "ble":
                assert not ok and rsp == bytes([0x00, 0x1D, 0x3F, 0x84, 0x05])
        # muted (0x4E575 bit1=1) + delta=+1 + unmute_on_up=1 / 省略 -> 自动解除静音（保留其它标志位 0x49）
        for payload in (bytes([0xFE, 1, 1]), bytes([0xFE, 1])):
            emu_vol.write_u(0x4E4F1, 5, 1)
            emu_vol.write_u(0x4E575, 0x4B, 1)
            emu_vol.write_u(0x4E56D, 1, 1)
            emu_vol.write_u(0x6200C, 1, 1)
            ok, rsp = _run_vol(ch, payload)
            assert ok and emu_vol.read_u(0x4E4F1) == 6 and emu_vol.read_u(0x4E575) == 0x49
            assert emu_vol.read_u(0x4E56D) == 0 and emu_vol.read_u(0x6200C) == 0
            assert emu_vol.calls.get("uac_mute") == [(0,)] and "cm_sync" not in emu_vol.calls
            if rsp:
                assert rsp == bytes([0x00, 0x1D, 0x3F, 0x04, 6, 0])
        # muted + delta=+1 + unmute_on_up=0 -> 保持静音
        emu_vol.write_u(0x4E4F1, 5, 1)
        emu_vol.write_u(0x4E575, 0x02, 1)
        emu_vol.write_u(0x4E56D, 1, 1)
        emu_vol.write_u(0x6200C, 1, 1)
        ok, rsp = _run_vol(ch, bytes([0xFE, 1, 0]))
        assert ok and emu_vol.read_u(0x4E4F1) == 6 and emu_vol.read_u(0x4E575) == 0x02 and "uac_mute" not in emu_vol.calls
        # muted + delta=-1 -> 保持静音
        emu_vol.write_u(0x4E4F1, 5, 1)
        emu_vol.write_u(0x4E575, 0x02, 1)
        emu_vol.write_u(0x4E56D, 1, 1)
        emu_vol.write_u(0x6200C, 1, 1)
        ok, rsp = _run_vol(ch, bytes([0xFE, (-1) & 0xFF]))
        assert ok and emu_vol.read_u(0x4E4F1) == 4 and emu_vol.read_u(0x4E575) == 0x02 and "uac_mute" not in emu_vol.calls
        # 0xFF mute=2 原子翻转 0 -> 1 -> 0（不改动主音量，即使初始 0x4E56D=1 如真实冷启态！）
        emu_vol.write_u(0x4E4F1, 7, 1)
        emu_vol.write_u(0x4E575, 0x00, 1)
        emu_vol.write_u(0x4E56D, 1, 1)
        emu_vol.write_u(0x6200C, 0, 1)
        ok, rsp = _run_vol(ch, bytes([0xFF, 2]))
        assert ok and emu_vol.read_u(0x4E4F1) == 7 and emu_vol.read_u(0x4E575) == 0x02 and "bsp_set_volume" not in emu_vol.calls
        if rsp:
            assert rsp == bytes([0x00, 0x1D, 0x3F, 0x04, 7, 1])
        ok, rsp = _run_vol(ch, bytes([0xFF, 2]))
        assert ok and emu_vol.read_u(0x4E4F1) == 7 and emu_vol.read_u(0x4E575) == 0x00 and emu_vol.read_u(0x4E56D) == 0 and "bsp_set_volume" not in emu_vol.calls
        if rsp:
            assert rsp == bytes([0x00, 0x1D, 0x3F, 0x04, 7, 0])
        # 0xFF mute=3 / 0xFF / 截断 len=1 与 0xFE 截断 len=1 / unmute_on_up>=2、vol=17/253、vol=10 mute=3、persist=2 全部拒绝
        for bad_payload in (
            b"",
            bytes([0xFE]),
            bytes([0xFE, 1, 2]),
            bytes([0xFE, 1, 0xFF]),
            bytes([0xFE, (-1) & 0xFF, 2]),
            bytes([0xFE, 0, 0xFF]),
            bytes([0xFF]),
            bytes([0xFF, 3]),
            bytes([0xFF, 0xFF]),
            bytes([17]),
            bytes([253]),
            bytes([10, 3]),
            bytes([10, 0xFF, 2]),
        ):
            emu_vol.write_u(0x4E4F1, 7, 1)
            emu_vol.write_u(0x4E575, 0x02, 1)
            emu_vol.write_u(0x4E56D, 1, 1)
            emu_vol.write_u(0x6200C, 1, 1)
            ok, rsp = _run_vol(ch, bad_payload)
            assert emu_vol.read_u(0x4E4F1) == 7 and emu_vol.read_u(0x4E575) == 0x02 and emu_vol.read_u(0x4E56D) == 1 and emu_vol.read_u(0x6200C) == 1
            assert "bsp_set_volume" not in emu_vol.calls and "uac_mute" not in emu_vol.calls and "cm_sync" not in emu_vol.calls
            if ch == "ble":
                assert not ok and rsp == bytes([0x00, 0x1D, 0x3F, 0x84, 0x05])
        # vol=10 mute=0xFF persist=0 -> cm_sync == 0；persist=1 -> cm_sync == 1
        ok, rsp = _run_vol(ch, bytes([10, 0xFF, 0]))
        assert ok and emu_vol.read_u(0x4E4F1) == 10 and "cm_sync" not in emu_vol.calls
        ok, rsp = _run_vol(ch, bytes([10, 0xFF, 1]))
        assert ok and emu_vol.read_u(0x4E4F1) == 10 and len(emu_vol.calls.get("cm_sync", [])) == 1
        assert (4, 1) in emu_vol.calls.get("cm_write", [])
        # vol=11 mute=2 (abs + 原子静音翻转)
        emu_vol.write_u(0x4E575, 0x00, 1)
        emu_vol.write_u(0x4E56D, 1, 1)
        emu_vol.write_u(0x6200C, 0, 1)
        ok, rsp = _run_vol(ch, bytes([11, 2]))
        assert ok and emu_vol.read_u(0x4E4F1) == 11 and emu_vol.read_u(0x4E575) == 0x02 and "cm_sync" not in emu_vol.calls
    total_abi_calls += emu_vol.abi_checked_calls

    # =========================================================================
    # Matrix A-Boot：真实 sys_init 冷启态 + 原厂 0x1000C014 / 0x100246E0 / 0x10024716 / 0x1002474A / 0x100041BA 实代码回归
    # =========================================================================
    emu_bm, _ = _make_harness()
    # 移除 0x1000C014 桩，直接执行原厂 stock_uac_mute -> hw_spk_mute (0x100246E0) / hw_spk_unmute (0x10024716)，
    # 仅桩化深层 Mask ROM DAC 静音与数字音量叶函数（0x000E08B8 / 0x000E07D6 / 0x1002DACE）。
    emu_bm.custom_hooks.pop(FLASH + 0x0C014, None)
    for rom_va, rname in ((0x000E08B8, "rom_dac_mute"), (0x000E07D6, "rom_dac_unmute")):
        emu_bm.u.mem_write(rom_va, b"\x82\x80")
        emu_bm.custom_hooks[rom_va] = lambda e, _a, _n=rname: (e.record(_n), e.ret(0), True)[2]
    emu_bm.custom_hooks[FLASH + 0x2DACE] = lambda e, _a: (
        e.record("dac_vol_apply", e.u.reg_read(A0) & 0xFF),
        e.ret(0),
        True,
    )[2]

    def _stock_mute_getter() -> int:
        emu_bm.run(FLASH + 0x041BA, stop=DONE, seed_sentinels=True)
        return emu_bm.u.reg_read(A0) & 0xFF

    boot_mute_cases = 0
    # 1) 真实 sys_init (0x10024BD2..0x10024BEE) 态：0x4E56D=1, 0x4E575=0x00 (含无关标志位 0x49), 0x6200C=0
    for init_flags in (0x00, 0x49):
        emu_bm.calls.clear()
        emu_bm.write_u(0x4E4F1, 8, 1)
        emu_bm.write_u(0x4E4FD, 8, 1)
        emu_bm.write_u(0x4E56D, 1, 1)
        emu_bm.write_u(0x4E575, init_flags, 1)
        emu_bm.write_u(0x6200C, 0, 1)
        assert _stock_mute_getter() == 0
        f31_snap = _f31(emu_bm, 0x07)
        assert len(f31_snap) == 20 and f31_snap[4 + 4] == 8 and f31_snap[4 + 5] == 0, (
            f"冷启 0x4E56D=1,0x4E575={init_flags:#04x} 下 F31 op 0x07 误报 muted={f31_snap[9]}"
        )
        hid_snap = _hid(emu_bm, bytes([0x4B, 0x80, 0x26, 0x00]))
        assert hid_snap is not None and hid_snap[4 + 4] == 8 and hid_snap[4 + 5] == 0, (
            f"冷启 0x4E56D=1,0x4E575={init_flags:#04x} 下 HID 0x26 误报 muted={hid_snap[9]}"
        )
        assert _f31(emu_bm, 0x03) == bytes([0x00, 0x1D, 0x3F, 0x03, 8, 0, 16])
        r24_g = _hid(emu_bm, bytes([0x4B, 0x80, 0x24, 0x00]))
        assert r24_g is not None and r24_g[:7] == bytes([0x4B, 0x80, 0x24, 0x03, 8, 0, 16])
        # 冷启态音量步进 (+1, unmute_on_up=1) 不应误触发 hw_spk_unmute
        r_up = _f31(emu_bm, 0x04, bytes([0xFE, 1, 1]))
        assert r_up == bytes([0x00, 0x1D, 0x3F, 0x04, 9, 0])
        assert "rom_dac_unmute" not in emu_bm.calls and emu_bm.read_u(0x4E575) == init_flags
        boot_mute_cases += 1

    # 2) 冷启态首次静音翻转 (0xFF, 2) 必须真正执行原厂 0x100246E0 将 0 -> 1（保留无关位 0x49）
    emu_bm.calls.clear()
    emu_bm.write_u(0x4E4F1, 8, 1)
    emu_bm.write_u(0x4E4FD, 8, 1)
    emu_bm.write_u(0x4E56D, 1, 1)
    emu_bm.write_u(0x4E575, 0x49, 1)
    emu_bm.write_u(0x6200C, 0, 1)
    r_tog = _f31(emu_bm, 0x04, bytes([0xFF, 2]))
    assert r_tog == bytes([0x00, 0x1D, 0x3F, 0x04, 8, 1])
    assert emu_bm.read_u(0x4E575) == 0x4B and emu_bm.read_u(0x6200C) == 1 and emu_bm.read_u(0x4E56D) == 1
    assert len(emu_bm.calls.get("rom_dac_mute", [])) == 1
    assert emu_bm.calls.get("dac_vol_apply") == [(0,)]
    assert _stock_mute_getter() == 1 and _f31(emu_bm, 0x07)[4 + 5] == 1
    hid_m = _hid(emu_bm, bytes([0x4B, 0x80, 0x26, 0x00]))
    assert hid_m is not None and hid_m[4 + 5] == 1
    boot_mute_cases += 1

    # 3) 提示音期间原厂 0x100236C2 临时清 0x4E56D=0（但 0x4E575 bit1 仍为 1）：快照必须持续报 muted == 1
    emu_bm.write_u(0x4E56D, 0, 1)
    assert _stock_mute_getter() == 1 and _f31(emu_bm, 0x07)[4 + 5] == 1
    hid_pt = _hid(emu_bm, bytes([0x4B, 0x80, 0x26, 0x00]))
    assert hid_pt is not None and hid_pt[4 + 5] == 1
    emu_bm.write_u(0x4E56D, 1, 1)
    boot_mute_cases += 1

    # 4) 执行原厂 0x1002474A（仅清 0x4E575 bit1，留 0x4E56D == 1）：F31 op 0x07 / HID 0x26 必须立即报 muted == 0
    emu_bm.calls.clear()
    emu_bm.run(FLASH + 0x2474A, stop=DONE, seed_sentinels=True)
    assert emu_bm.read_u(0x4E575) == 0x49 and emu_bm.read_u(0x4E56D) == 1
    assert emu_bm.calls.get("dac_vol_apply") == [(8,)]
    assert _stock_mute_getter() == 0 and _f31(emu_bm, 0x07)[4 + 5] == 0
    hid_clr = _hid(emu_bm, bytes([0x4B, 0x80, 0x26, 0x00]))
    assert hid_clr is not None and hid_clr[4 + 5] == 0
    boot_mute_cases += 1

    # 5) 显式 v2_apply_mute(1) / v2_apply_mute(0)（经真实 0x1000C014 -> 0x100246E0 / 0x10024716）干净置/清 0x4E575 bit1
    emu_bm.calls.clear()
    r_m1 = _f31(emu_bm, 0x04, bytes([0xFF, 1]))
    assert r_m1 == bytes([0x00, 0x1D, 0x3F, 0x04, 8, 1])
    assert emu_bm.read_u(0x4E575) == 0x4B and emu_bm.read_u(0x6200C) == 1 and emu_bm.read_u(0x4E56D) == 1
    assert len(emu_bm.calls.get("rom_dac_mute", [])) == 1
    emu_bm.calls.clear()
    r_m0 = _f31(emu_bm, 0x04, bytes([0xFF, 0]))
    assert r_m0 == bytes([0x00, 0x1D, 0x3F, 0x04, 8, 0])
    assert emu_bm.read_u(0x4E575) == 0x49 and emu_bm.read_u(0x6200C) == 0 and emu_bm.read_u(0x4E56D) == 0
    assert len(emu_bm.calls.get("rom_dac_unmute", [])) == 1
    assert emu_bm.calls.get("dac_vol_apply") == [(8,)]
    assert _stock_mute_getter() == 0
    boot_mute_cases += 1
    total_abi_calls += emu_bm.abi_checked_calls

    # =========================================================================
    # Matrix B：持久 vs 临时全矩阵 + 4 种 NVRAM 损坏冷启零写入 + 强制临时归零
    # =========================================================================
    emu_p, st_p = _make_harness()
    persist_cases = 0

    # B1) HID 0x30 LR_REVERSE: persist=0 (零写盘, 冷启回退) vs persist=1 (刷盘, 冷启保持)
    emu_p.calls.clear()
    _hid(emu_p, bytes([0x4B, 0x01, 0x30, 0x02, 0x01, 0x00]))
    assert emu_p.read_u(0x4E551) == 1 and "cm_sync" not in emu_p.calls
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x4E551) == 0
    emu_p.calls.clear()
    _hid(emu_p, bytes([0x4B, 0x01, 0x30, 0x02, 0x01, 0x01]))
    assert emu_p.read_u(0x4E551) == 1 and len(emu_p.calls.get("cm_sync", [])) == 1
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x4E551) == 1
    persist_cases += 2

    # B2) HID 0x39 AUTO_SLEEP & HID 0x2A SLEEP_TIMEOUT: persist=0 vs persist=1
    emu_p.calls.clear()
    _hid(emu_p, bytes([0x4B, 0x01, 0x39, 0x02, 0x01, 0x00]))
    assert (emu_p.read_u(0x2BBE3) & 0x02) == 0x02 and "cm_sync" not in emu_p.calls
    _cold_boot(emu_p, st_p)
    assert (emu_p.read_u(0x2BBE3) & 0x02) == 0x00
    emu_p.calls.clear()
    _hid(emu_p, bytes([0x4B, 0x01, 0x39, 0x02, 0x01, 0x01]))
    assert len(emu_p.calls.get("cm_sync", [])) == 1
    _cold_boot(emu_p, st_p)
    assert (emu_p.read_u(0x2BBE3) & 0x02) == 0x02

    emu_p.calls.clear()
    _hid(emu_p, bytes([0x4B, 0x01, 0x2A, 0x03]) + struct.pack("<H", 120) + bytes([0]))
    assert emu_p.read_u(0x2BBE4, 2) == 120 and "cm_sync" not in emu_p.calls
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x2BBE4, 2) == 0
    emu_p.calls.clear()
    _hid(emu_p, bytes([0x4B, 0x01, 0x2A, 0x03]) + struct.pack("<H", 180) + bytes([1]))
    assert len(emu_p.calls.get("cm_sync", [])) == 1
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x2BBE4, 2) == 180
    persist_cases += 4

    # B3) GAIA F31 op 0x02: [en, persist](6B) & [en, tmo_lo, tmo_hi, persist](8B)
    emu_p.calls.clear()
    r = _f31(emu_p, 0x02, bytes([0, 0]))
    assert r == bytes([0x00, 0x1D, 0x3F, 0x02, 0]) + struct.pack("<H", 180) and "cm_sync" not in emu_p.calls
    _cold_boot(emu_p, st_p)
    assert (emu_p.read_u(0x2BBE3) & 0x02) == 0x02
    emu_p.calls.clear()
    r = _f31(emu_p, 0x02, bytes([0]) + struct.pack("<H", 240) + bytes([0]))
    assert r == bytes([0x00, 0x1D, 0x3F, 0x02, 0]) + struct.pack("<H", 240) and "cm_sync" not in emu_p.calls
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x2BBE4, 2) == 180 and (emu_p.read_u(0x2BBE3) & 0x02) == 0x02
    emu_p.calls.clear()
    r = _f31(emu_p, 0x02, bytes([0]) + struct.pack("<H", 360) + bytes([1]))
    assert r == bytes([0x00, 0x1D, 0x3F, 0x02, 0]) + struct.pack("<H", 360) and len(emu_p.calls.get("cm_sync", [])) == 1
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x2BBE4, 2) == 360 and (emu_p.read_u(0x2BBE3) & 0x02) == 0x00
    persist_cases += 3

    # B4) HID 0x25 / F31 op 0x06 LED_CTRL & HID 0x29 / F31 op 0x09 BOOT_CONFIG: persist=0 vs persist=1
    emu_p.calls.clear()
    _hid(emu_p, bytes([0x4B, 0x01, 0x25, 0x06, 1, 77, 1, 2, 3, 0]))
    assert emu_p.read_u(0x2BBE6) == 77 and "cm_sync" not in emu_p.calls
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x2BBE6) == 0xFF
    emu_p.calls.clear()
    _f31(emu_p, 0x06, bytes([1, 88, 4, 5, 6, 1]))
    assert len(emu_p.calls.get("cm_sync", [])) == 1
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x2BBE6) == 88 and bytes(emu_p.u.mem_read(0x2BBE7, 3)) == bytes([4, 5, 6])

    emu_p.calls.clear()
    _hid(emu_p, bytes([0x4B, 0x01, 0x29, 0x04, 3, 0x08, 0x08, 0]))
    assert emu_p.read_u(0x2BBEA) == 3 and emu_p.read_u(0x4E54C) == 1 and "cm_sync" not in emu_p.calls
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x2BBEA) == 0xFF and emu_p.read_u(0x4E54C) == 0
    emu_p.calls.clear()
    _f31(emu_p, 0x09, bytes([3, 0x28, 0x28, 1]))
    assert len(emu_p.calls.get("cm_sync", [])) == 1
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x2BBEA) == 3 and emu_p.read_u(0x4E557) == 3 and emu_p.read_u(0x4E54C) == 1
    persist_cases += 4

    # B5) HID 0x3D sub 1 / F31 op 0x0F sub 1 LR_BALANCE: 默认 persist=0，显式 persist=1 落 v2_cfg_ext
    emu_p.calls.clear()
    _hid(emu_p, bytes([0x4B, 0x01, 0x3D, 0x05, 0x01]) + struct.pack("<HH", 20, 40))
    assert emu_p.read_u(0x2BBF6, 2) == 20 and emu_p.read_u(0x2BBF8, 2) == 40 and "cm_sync" not in emu_p.calls
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x2BBF6, 2) == 0 and emu_p.read_u(0x2BBF8, 2) == 0
    emu_p.calls.clear()
    _f31(emu_p, 0x0F, bytes([0x01]) + struct.pack("<HH", 50, 100) + bytes([1]))
    assert len(emu_p.calls.get("cm_sync", [])) == 1 and fot_tool.verify_v2_cfg_ext_bytes(st_p["nvram"][0xD0])
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x2BBF6, 2) == 50 and emu_p.read_u(0x2BBF8, 2) == 100
    persist_cases += 2

    # B6) HID 0x3C sub 1 / F31 op 0x0B BT_GAME_MODE: 默认 persist=0，显式 persist=1 落 v2_cfg_ext.ext_flags.bit1
    # 全程走真 0x2B/0x2C -> 0x1005C46C -> 0x1005B69C/A2 -> 0x10054D30 & 0x1005E292/0x10055106
    emu_p.write_u(0x21711, 2, 1)  # AAC (80 ms)
    emu_p.calls.clear()
    _hid(emu_p, bytes([0x4B, 0x01, 0x3C, 0x02, 0x01, 0x01]))
    assert ((emu_p.read_u(0x41328, 4) >> 20) & 1) == 1 and emu_p.read_u(0x40ACC, 2) == 80
    assert emu_p.calls.get("bt_send_msg") == [(0x2B,)] and "cm_sync" not in emu_p.calls
    emu_p.calls.clear()
    _cold_boot(emu_p, st_p)
    assert ((emu_p.read_u(0x41328, 4) >> 20) & 1) == 0 and emu_p.read_u(0x40ACC, 2) == 280
    assert (emu_p.read_u(0x2BBF1) & 0x02) == 0 and "bt_send_msg" not in emu_p.calls
    emu_p.calls.clear()
    _f31(emu_p, 0x0B, bytes([1, 1]))
    assert len(emu_p.calls.get("cm_sync", [])) == 1 and (emu_p.read_u(0x2BBF1) & 0x02) == 0x02
    assert emu_p.calls.get("bt_send_msg") == [(0x2B,)] and emu_p.read_u(0x40ACC, 2) == 80
    emu_p.calls.clear()
    _cold_boot(emu_p, st_p)
    assert emu_p.calls.get("bt_send_msg") == [(0x2B,)]
    assert ((emu_p.read_u(0x41328, 4) >> 20) & 1) == 1 and emu_p.read_u(0x40ACC, 2) == 80
    assert (emu_p.read_u(0x2BBF1) & 0x02) == 0x02
    persist_cases += 2

    # B7) HID 0x3C sub 4 / F31 op 0x0E BT_MULTIPOINT_LABS: 默认 persist=1，显式 persist=0 零写盘；
    # 同步校验清除 A2DP LDAC 能力位 *(u16*)0x17E4E bit6，以及 GAIA F31 op 0x0E 先发 ACK 再调 0x1005E66C
    emu_p.calls.clear()
    st_p["events"].clear()
    emu_p.write_u(0x17E4E, 0x0045, 2)  # 预置 bit6 (LDAC) 与 bit0/bit2
    _hid(emu_p, bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x01, 0x01, 0x00]))
    assert emu_p.read_u(0x17E54) == 2 and emu_p.read_u(0x4E53B) == 0 and "cm_sync" not in emu_p.calls
    assert emu_p.read_u(0x17E4E, 2) == 0x0005, f"HID 0x3C sub4 未清除 0x17E4E bit6：{emu_p.read_u(0x17E4E, 2):#x}"
    assert len(emu_p.calls.get("bt_multipoint_apply", [])) == 1
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x17E54) == 1 and emu_p.read_u(0x4E53B) == 1  # persist=0 仅写 RAM 未落盘，冷启恢复原态
    emu_p.calls.clear()
    st_p["events"].clear()
    emu_p.write_u(0x17E4E, 0x0045, 2)
    r_mp = _f31(emu_p, 0x0E, bytes([1, 1]))  # 默认 persist=1
    assert r_mp == bytes([0x00, 0x1D, 0x3F, 0x0E, 1, 1])
    assert emu_p.read_u(0x17E4E, 2) == 0x0005, f"F31 op 0x0E 未清除 0x17E4E bit6：{emu_p.read_u(0x17E4E, 2):#x}"
    assert len(emu_p.calls.get("cm_sync", [])) == 1
    assert (0xF7, 1) in emu_p.calls.get("cm_write", []) and (0xD0, 16) in emu_p.calls.get("cm_write", [])
    assert len(emu_p.calls.get("bt_multipoint_apply", [])) == 1
    # 严格断言 stock_gaia_send 先于 0x1005E66C (stock_bt_multipoint_apply)
    ev_kinds = [ev[0] for ev in st_p["events"] if ev[0] in ("gaia_send", "bt_multipoint_apply")]
    assert ev_kinds == ["gaia_send", "bt_multipoint_apply"], f"F31 op 0x0E 调用时序错误：{ev_kinds}"
    # GET op 0x0E 仅发回复，绝不调用 0x1005E66C
    st_p["events"].clear()
    assert _f31(emu_p, 0x0E) == bytes([0x00, 0x1D, 0x3F, 0x0E, 1, 1])
    assert [ev[0] for ev in st_p["events"] if ev[0] in ("gaia_send", "bt_multipoint_apply")] == ["gaia_send"]
    # 模拟持久化 multipoint=1 后官方 App 重新写 SYS+0x4F=1 再重入 bt_cfg_init (0x10021EF6..0x10021F06)
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x17E54) == 2 and emu_p.read_u(0x4E53B) == 0 and ((emu_p.read_u(0x41328, 4) >> 20) & 1) == 1
    emu_p.write_u(0x4E53B, 1, 1)
    emu_p.write_u(0x17E4E, 0x0045, 2)
    emu_p.write_u(0x402A8 + 0x48, 0x00, 1)
    emu_p.u.reg_write(A4, 0x402A8)
    emu_p.u.reg_write(A1, 0xAA)
    emu_p.u.reg_write(A3, 0xBB)
    emu_p.run(FLASH + 0x21EF6, stop=FLASH + 0x21F06, check_callee_saved=True)
    assert emu_p.read_u(0x17E54) == 2 and emu_p.read_u(0x4E53B) == 0
    assert (emu_p.read_u(0x17E4E, 2) & 0x0040) == 0 and emu_p.read_u(0x17E4E, 2) == 0x0005
    persist_cases += 2

    # B8) 强制仅临时态冷启归零：mono / off_timer / mute (0x4E575 bit1) / v2_debug_armed
    emu_p.write_u(0x2BBF5, 1, 1)
    emu_p.write_u(0x2BBF4, 1, 1)
    emu_p.write_u(0x4E575, 0x02, 1)
    emu_p.write_u(0x4E56D, 1, 1)
    emu_p.write_u(0x4E514, 1800, 4)
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x2BBF5) == 0 and emu_p.read_u(0x2BBF4) == 0
    assert (emu_p.read_u(0x4E575) & 0x02) == 0 and emu_p.read_u(0x4E56D) == 1 and emu_p.read_u(0x4E514, 4) == 0xFFFFFFFF
    assert _f31(emu_p, 0x07)[4 + 5] == 0
    r26_b8 = _hid(emu_p, bytes([0x4B, 0x80, 0x26, 0x00]))
    assert r26_b8 is not None and r26_b8[4 + 5] == 0

    # B9) v2_cfg_t 与 v2_cfg_ext 四种损坏态冷启 0 次 Flash 写入
    good_c0 = bytearray(fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x03, sleep_timeout_sec=120)))
    bad_c0_magic = bytearray(good_c0)
    bad_c0_magic[0] = 0x99
    bad_c0_magic[15] = fot_tool.crc8_smbus(bad_c0_magic[:15])
    bad_c0_ver = bytearray(good_c0)
    bad_c0_ver[2] = 9
    bad_c0_ver[15] = fot_tool.crc8_smbus(bad_c0_ver[:15])
    bad_c0_crc = bytearray(good_c0)
    bad_c0_crc[4] ^= 0x01

    good_d0 = bytearray(fot_tool.encode_v2_cfg_ext(fot_tool.V2CfgExt(ext_flags=0x03, left_trim_steps=30, right_trim_steps=60)))
    bad_d0_magic = bytearray(good_d0)
    bad_d0_magic[0] = 0x99
    bad_d0_magic[15] = fot_tool.crc8_smbus(bad_d0_magic[:15])
    bad_d0_ver = bytearray(good_d0)
    bad_d0_ver[2] = 9
    bad_d0_ver[15] = fot_tool.crc8_smbus(bad_d0_ver[:15])
    bad_d0_crc = bytearray(good_d0)
    bad_d0_crc[4] ^= 0x01
    bad_d0_bal = bytearray(good_d0)
    struct.pack_into("<H", bad_d0_bal, 4, 481)
    bad_d0_bal[15] = fot_tool.crc8_smbus(bad_d0_bal[:15])

    corruption_cases = 0
    for c0_blob, d0_blob in (
        (b"\xFF" * 16, b"\xFF" * 16),
        (bytes(bad_c0_magic), bytes(bad_d0_magic)),
        (bytes(bad_c0_ver), bytes(bad_d0_ver)),
        (bytes(bad_c0_crc), bytes(bad_d0_crc)),
        (bytes(good_c0), bytes(bad_d0_bal)),
    ):
        st_p["nvram"][0xC0] = c0_blob
        st_p["nvram"][0xD0] = d0_blob
        st_p["nvram"][0xF7] = b"\x01"
        emu_p.calls.clear()
        _cold_boot(emu_p, st_p)
        assert "cm_write" not in emu_p.calls and "cm_sync" not in emu_p.calls, f"损坏冷启意外写盘：{emu_p.calls}"
        assert emu_p.read_u(0x2BBF1) == 0 and emu_p.read_u(0x2BBF6, 2) == 0 and emu_p.read_u(0x2BBF8, 2) == 0
        assert emu_p.read_u(0x17E54) == 1 and ((emu_p.read_u(0x41328, 4) >> 20) & 1) == 0
        if c0_blob != bytes(good_c0):
            assert emu_p.read_u(0x2BBE0, 2) == 0x3256 and emu_p.read_u(0x2BBE3) == 0
        corruption_cases += 1
    total_abi_calls += emu_p.abi_checked_calls

    # =========================================================================
    # Matrix C：声学分频防爆音序列、0/1/480/481/65535 平衡边界与 reinit 后平衡重应用
    # =========================================================================
    emu_ac, st_ac = _make_harness()
    # 平衡越界 481 与 65535 必须拒绝且 0 I2C 写入
    for bad_l, bad_r in ((481, 0), (0, 481), (65535, 0), (0, 65535)):
        st_ac["i2c_writes"].clear()
        _hid(emu_ac, bytes([0x4B, 0x01, 0x3D, 0x05, 0x01]) + struct.pack("<HH", bad_l, bad_r))
        assert not st_ac["i2c_writes"], f"越界平衡 ({bad_l},{bad_r}) 不应写 I2C"
        r_bad = _f31(emu_ac, 0x0F, bytes([0x01]) + struct.pack("<HH", bad_l, bad_r))
        assert r_bad == bytes([0x00, 0x1D, 0x3F, 0x8F, 0x05]) and not st_ac["i2c_writes"]

    # 边界值 0 / 1 (-0.05 dB) / 480 (-24.00 dB) 精确数学校验
    for l_s, r_s in ((0, 0), (1, 480), (480, 1)):
        st_ac["i2c_writes"].clear()
        r_ok = _f31(emu_ac, 0x0F, bytes([0x01]) + struct.pack("<HH", l_s, r_s))
        assert r_ok == bytes([0x00, 0x1D, 0x3F, 0x0F, 0x01]) + struct.pack("<HH", l_s, r_s)
        rmap = {(c, r): v for c, r, v in st_ac["i2c_writes"] if r != 0}
        l_w = struct.unpack(">I", bytes(rmap[(0x5C, 0x7C + i)] for i in range(4)))[0]
        r_w = struct.unpack(">I", bytes(rmap[(0x58, 0x7C + i)] for i in range(4)))[0]
        l_db = 20.0 * math.log10(l_w / float(1 << 23))
        r_db = 20.0 * math.log10(r_w / float(1 << 23))
        assert abs(l_db - (-0.05 * l_s)) < 0.01 and abs(r_db - (-0.05 * r_s)) < 0.01, (l_s, l_db, r_s, r_db)

    # 设非零平衡 (30, 60)，测试单声道开（防爆音 mute -> I2C -> unmute）与关（reinit -> 重应用平衡）
    _hid(emu_ac, bytes([0x4B, 0x01, 0x3D, 0x05, 0x01]) + struct.pack("<HH", 30, 60))
    for trigger in ("hid", "ble"):
        st_ac["events"].clear()
        st_ac["i2c_writes"].clear()
        if trigger == "hid":
            _hid(emu_ac, bytes([0x4B, 0x01, 0x3D, 0x02, 0x02, 0x01]))
        else:
            r_m = _f31(emu_ac, 0x0F, bytes([0x02, 0x01]))
            assert r_m == bytes([0x00, 0x1D, 0x3F, 0x0F, 0x02, 0x01])
        evs = [ev for ev in st_ac["events"] if ev[0] != "gaia_send"]
        assert evs[0] == ("acm_mute",), f"{trigger} 单声道开首事件必须为 acm_mute：{evs[:3]}"
        assert evs[-1] == ("acm_unmute",), f"{trigger} 单声道开尾事件必须为 acm_unmute：{evs[-3:]}"
        assert all(ev[0] == "i2c_write" for ev in evs[1:-1]) and len(evs) == 1 + 34 + 1
        mono_regs = {(c, r): v for c, r, v in st_ac["i2c_writes"] if r != 0}
        for chip in (0x58, 0x5C):
            words = [struct.unpack(">I", bytes(mono_regs[(chip, b + i)] for i in range(4)))[0] for b in (0x20, 0x24, 0x28, 0x2C)]
            assert words == [0x005A8279, 0x005A8279, 0xFFA57D87, 0xFFA57D87]

        # 关闭单声道 -> 必须先 acm_i2s_reinit，再自动重应用非零平衡 (0x5C + 0x58)
        st_ac["events"].clear()
        if trigger == "hid":
            _hid(emu_ac, bytes([0x4B, 0x01, 0x3D, 0x02, 0x02, 0x00]))
        else:
            r_m0 = _f31(emu_ac, 0x0F, bytes([0x02, 0x00]))
            assert r_m0 == bytes([0x00, 0x1D, 0x3F, 0x0F, 0x02, 0x00])
        assert st_ac["events"][0] == ("acm_i2s_reinit",)
        reapplied_chips = {ev[1] for ev in st_ac["events"][1:] if ev[0] == "i2c_write" and ev[2] == 0x7C}
        assert reapplied_chips == {0x58, 0x5C}, f"{trigger} 关单声道后未重应用平衡：{st_ac['events']}"

    # 切 L/R (HID 0x30) + 采样率重初始化 (0x100237C0) + 开机功放初始化 (0x10024E82) 均重应用平衡
    for label, fn in (
        ("hid_30", lambda: _hid(emu_ac, bytes([0x4B, 0x01, 0x30, 0x02, 0x01, 0x00]))),
        ("sr_reinit", lambda: emu_ac.run(FLASH + 0x237C0, stop=FLASH + 0x237C4, check_callee_saved=True)),
        ("boot_reinit", lambda: emu_ac.run(FLASH + 0x24E82, stop=FLASH + 0x24E86, check_callee_saved=True)),
    ):
        st_ac["events"].clear()
        fn()
        assert st_ac["events"][0] == ("acm_i2s_reinit",), f"{label} 未调 acm_i2s_reinit"
        chips = {ev[1] for ev in st_ac["events"][1:] if ev[0] == "i2c_write" and ev[2] == 0x7C}
        assert chips == {0x58, 0x5C}, f"{label} 后未重应用平衡衰减"
    # 开启单声道 (0x2BBF5=1) 后，触发采样率重初始化 (0x100237C0) 与切 L/R (HID 0x30) 必须同步重应用平衡与单声道矩阵
    _hid(emu_ac, bytes([0x4B, 0x01, 0x3D, 0x02, 0x02, 0x01]))
    assert emu_ac.read_u(0x2BBF5) == 1
    for label, fn in (
        ("sr_reinit_mono", lambda: emu_ac.run(FLASH + 0x237C0, stop=FLASH + 0x237C4, check_callee_saved=True)),
        ("hid_30_mono", lambda: _hid(emu_ac, bytes([0x4B, 0x01, 0x30, 0x02, 0x00, 0x00]))),
    ):
        st_ac["events"].clear()
        st_ac["i2c_writes"].clear()
        fn()
        assert emu_ac.read_u(0x2BBF5) == 1
        assert st_ac["events"][0] == ("acm_i2s_reinit",), f"{label} 未调 acm_i2s_reinit"
        bal_chips = {ev[1] for ev in st_ac["events"] if ev[0] == "i2c_write" and ev[2] == 0x7C}
        assert bal_chips == {0x58, 0x5C}, f"{label} 未重应用平衡衰减"
        mute_idx = st_ac["events"].index(("acm_mute",))
        unmute_idx = st_ac["events"].index(("acm_unmute",))
        assert 0 < mute_idx < unmute_idx == len(st_ac["events"]) - 1, f"{label} 单声道重应用缺少 mute/unmute 包裹"
        mono_regs = {(c, r): v for c, r, v in st_ac["i2c_writes"] if 0x20 <= r <= 0x2F}
        for chip in (0x58, 0x5C):
            words = [struct.unpack(">I", bytes(mono_regs[(chip, b + i)] for i in range(4)))[0] for b in (0x20, 0x24, 0x28, 0x2C)]
            assert words == [0x005A8279, 0x005A8279, 0xFFA57D87, 0xFFA57D87], f"{label} 硬件混音器与 0x2BBF5 脱节"
    # 关闭单声道并将平衡归零 (0, 0) 后，reinit 不应发多余平衡或单声道 I2C
    _hid(emu_ac, bytes([0x4B, 0x01, 0x3D, 0x02, 0x02, 0x00]))
    assert emu_ac.read_u(0x2BBF5) == 0
    _hid(emu_ac, bytes([0x4B, 0x01, 0x3D, 0x05, 0x01]) + struct.pack("<HH", 0, 0))
    st_ac["events"].clear()
    emu_ac.run(FLASH + 0x24E82, stop=FLASH + 0x24E86, check_callee_saved=True)
    assert st_ac["events"] == [("acm_i2s_reinit",)]
    total_abi_calls += emu_ac.abi_checked_calls

    # =========================================================================
    # Matrix D & E：BLE GAIA F31 op 0x01..0x0F 全覆盖 + Guard v2 对抗矩阵
    # =========================================================================
    emu_g, st_g = _make_harness()
    emu_g.write_u(0x14366, 0xFE80, 2)
    emu_g.write_u(0x1436A, 0x3000, 2)
    emu_g.write_u(0x14368, 0x9000, 2)
    emu_g.write_u(0x4E53E, 10, 1)  # 96 kHz
    emu_g.write_u(0x21711, 0, 1)   # SBC (60 ms low-latency / 280 ms normal)
    emu_g.write_u(0x40ACC, 280, 2)
    emu_g.write_u(0x41774, 280, 2)
    emu_g.write_u(0x17E54, 1, 1)
    emu_g.write_u(0x4E53B, 1, 1)

    # op 0x0A (18 B) — 初始关闭态读 280 ms
    r_0a = _f31(emu_g, 0x0A)
    assert len(r_0a) == 18 and r_0a[:4] == bytes([0x00, 0x1D, 0x3F, 0x0A])
    assert struct.unpack_from("<HHHBBBBBHB", r_0a, 4) == (0xFE80, 0x3000, 0x9000, 10, 1, 3, 2, 0, 280, 0)
    # op 0x0B GET/SET (7 B)：SBC on -> 60 ms（0x41774 仍 280），off -> 280 ms；AAC on -> 80 ms（含延迟 3 次轮询与卡死上限 10 次）
    r_0b_s = _f31(emu_g, 0x0B, bytes([1]))
    assert len(r_0b_s) == 7 and r_0b_s == bytes([0x00, 0x1D, 0x3F, 0x0B, 1]) + struct.pack("<H", 60)
    assert emu_g.read_u(0x40ACC, 2) == 60 and emu_g.read_u(0x41774, 2) == 280
    assert struct.unpack_from("<HHHBBBBBHB", _f31(emu_g, 0x0A), 4)[8:] == (60, 1)
    assert _f31(emu_g, 0x0B) == r_0b_s
    r_0b_off = _f31(emu_g, 0x0B, bytes([0]))
    assert r_0b_off == bytes([0x00, 0x1D, 0x3F, 0x0B, 0]) + struct.pack("<H", 280)
    emu_g.write_u(0x21711, 2, 1)   # AAC (+20 ms -> 80 ms)
    st_g["bt_delay_polls"] = 3
    emu_g.calls.clear()
    r_0b_aac = _f31(emu_g, 0x0B, bytes([1]))
    assert r_0b_aac == bytes([0x00, 0x1D, 0x3F, 0x0B, 1]) + struct.pack("<H", 80)
    assert emu_g.calls.get("rt_thread_mdelay") == [(2,), (2,), (2,)]
    assert struct.unpack_from("<HHHBBBBBHB", _f31(emu_g, 0x0A), 4)[7:] == (2, 80, 1)
    assert emu_g.read_u(0x41774, 2) == 280
    # op 0x0B 非法布尔值 (2 / 0xFF) 必须回 0x8B 0x05 且零状态变更
    st_g["bt_delay_polls"] = 0
    for bad_gm in (bytes([2]), bytes([0xFF]), bytes([1, 2]), bytes([0, 0xFF])):
        emu_g.calls.clear()
        assert _f31(emu_g, 0x0B, bad_gm) == bytes([0x00, 0x1D, 0x3F, 0x8B, 0x05])
        assert "bt_send_msg" not in emu_g.calls and "cm_sync" not in emu_g.calls
    assert emu_g.read_u(0x40ACC, 2) == 80 and ((emu_g.read_u(0x41328, 4) >> 20) & 1) == 1
    # op 0x0C SET [0x01] (5 B) & 非法参数拒收
    emu_g.calls.clear()
    r_0c = _f31(emu_g, 0x0C, bytes([1]))
    assert len(r_0c) == 5 and r_0c == bytes([0x00, 0x1D, 0x3F, 0x0C, 1]) and emu_g.calls.get("bt_pair") == [(0x0C,)]
    assert _f31(emu_g, 0x0C, bytes([0])) == bytes([0x00, 0x1D, 0x3F, 0x8C, 0x05])
    assert _f31(emu_g, 0x0C) == bytes([0x00, 0x1D, 0x3F, 0x8C, 0x05])
    # op 0x0D SET [0x01] (5 B) & 非法参数拒收
    r_0d = _f31(emu_g, 0x0D, bytes([1]))
    assert len(r_0d) == 5 and r_0d == bytes([0x00, 0x1D, 0x3F, 0x0D, 1]) and len(emu_g.calls.get("bt_clear_pdl", [])) == 1
    assert _f31(emu_g, 0x0D, bytes([2])) == bytes([0x00, 0x1D, 0x3F, 0x8D, 0x05])
    # op 0x0E GET/SET (6 B) + LDAC 互斥与 en==0 非法布尔值拒收
    assert _f31(emu_g, 0x0E) == bytes([0x00, 0x1D, 0x3F, 0x0E, 0, 0])  # mp=0, ldac_forced_off=0 (LDAC=1)
    assert _f31(emu_g, 0x0E, bytes([1, 0])) == bytes([0x00, 0x1D, 0x3F, 0x8E, 0x05])  # force_disable_ldac=0 拒收!
    assert _f31(emu_g, 0x0E, bytes([1])) == bytes([0x00, 0x1D, 0x3F, 0x8E, 0x05])     # 截断帧拒收!
    emu_g.calls.clear()
    assert _f31(emu_g, 0x0E, bytes([0, 0xFF, 0])) == bytes([0x00, 0x1D, 0x3F, 0x8E, 0x05])
    assert _f31(emu_g, 0x0E, bytes([0, 2, 1])) == bytes([0x00, 0x1D, 0x3F, 0x8E, 0x05])
    assert "bt_multipoint_apply" not in emu_g.calls and "cm_sync" not in emu_g.calls
    # HID 0x3C sub 4 同样拒绝 en=0 force_disable_ldac=0xFF 且不调 0x1005E66C
    _hid(emu_g, bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x00, 0xFF, 0x00]))
    assert "bt_multipoint_apply" not in emu_g.calls
    r_0e = _f31(emu_g, 0x0E, bytes([1, 1, 0]))
    assert len(r_0e) == 6 and r_0e == bytes([0x00, 0x1D, 0x3F, 0x0E, 1, 1])

    # HID 0x26 仅允许 len=0 或 page∈{0,1}，严格拒绝 page>=2（禁止静默回退 page=0）
    r_26_0 = _hid(emu_g, bytes([0x4B, 0x80, 0x26, 0x00]))
    assert r_26_0 is not None and r_26_0[:5] == bytes([0x4B, 0x80, 0x26, 24, 0x20])
    r_26_p0 = _hid(emu_g, bytes([0x4B, 0x80, 0x26, 0x01, 0x00]))
    assert r_26_p0 is not None and r_26_p0[:5] == bytes([0x4B, 0x80, 0x26, 24, 0x20])
    r_26_p1 = _hid(emu_g, bytes([0x4B, 0x80, 0x26, 0x01, 0x01]))
    assert r_26_p1 is not None and r_26_p1[:6] == bytes([0x4B, 0x80, 0x26, 24, 0x21, 0x01])
    for bad_pg in (2, 3, 0xFF):
        assert _hid(emu_g, bytes([0x4B, 0x80, 0x26, 0x01, bad_pg])) is None, f"HID 0x26 必须拒绝 page={bad_pg}"

    # 全量 USB HID 短传输长度 s2 < 4 与 s2 < 4 + in[3] 严格拒收（零回包、零副作用、ABI 守恒）
    short_hid_cases = [
        (bytes([0x4B, 0x01, 0x01, 0x00]), 3),
        (bytes([0x4B, 0x01, 0x04, 0x01, 0x00]), 4),
        (bytes([0x4B, 0x80, 0x24, 0x00]), 3),
        (bytes([0x4B, 0x01, 0x24, 0x01, 0x08]), 4),
        (bytes([0x4B, 0x80, 0x25, 0x00]), 2),
        (bytes([0x4B, 0x80, 0x26, 0x01, 0x01]), 4),
        (bytes([0x4B, 0x80, 0x29, 0x00]), 3),
        (bytes([0x4B, 0x80, 0x2A, 0x00]), 1),
        (bytes([0x4B, 0x80, 0x2D, 0x00]), 3),
        (bytes([0x4B, 0x80, 0x2E, 0x00]), 3),
        (bytes([0x4B, 0x80, 0x30, 0x00]), 3),
        (bytes([0x4B, 0x01, 0x30, 0x01, 0x01]), 4),
        (bytes([0x4B, 0x80, 0x39, 0x00]), 3),
        (bytes([0x4B, 0x80, 0x3B, 0x00]), 3),
        (bytes([0x4B, 0x80, 0x3C, 0x01, 0x01]), 4),
        (bytes([0x4B, 0x01, 0x3C, 0x02, 0x02, 0x01]), 5),
        (bytes([0x4B, 0x80, 0x3D, 0x01, 0x01]), 4),
        (bytes([0x4B, 0x01, 0x3D, 0x02, 0x02, 0x01]), 5),
    ]
    for pkt, xfer_len in short_hid_cases:
        emu_g.calls.clear()
        st_g["i2c_writes"].clear()
        assert _hid(emu_g, pkt, xfer_len=xfer_len) is None, f"短传输 HID 不应回包：{pkt.hex()} s2={xfer_len}"
        assert not st_g["i2c_writes"] and "cm_sync" not in emu_g.calls and "bsp_set_volume" not in emu_g.calls
    # op 0x0F GET/SET (9 B / 6 B) + 非法 sub (0x00 / 0x03 / 0x80 / 0x81) 拒收
    assert len(_f31(emu_g, 0x0F, bytes([0x01]))) == 9
    assert len(_f31(emu_g, 0x0F, bytes([0x02]))) == 6
    for bad_sub in (0x00, 0x03, 0x80, 0x81):
        assert _f31(emu_g, 0x0F, bytes([bad_sub])) == bytes([0x00, 0x1D, 0x3F, 0x8F, 0x05])
    # 非法 op（0x00/0x11/0x7F -> err 0x01；0x80/0xFF -> 静默丢弃；截断短帧 0..3 B / 错 vendor / transport=2 -> 静默丢弃）
    for bad_op in (0x00, 0x11, 0x7F):
        assert _f31(emu_g, bad_op) == bytes([0x00, 0x1D, 0x3F, bad_op | 0x80, 0x01])
    for drop_op in (0x80, 0xFF):
        assert _f31_raw(emu_g, bytes([0x00, 0x1D, 0x3E, drop_op])) == []
    for bad_pdu in (b"", b"\x00", b"\x00\x1d", b"\x00\x1d\x3e", bytes([0x00, 0x1E, 0x3E, 0x01])):
        assert _f31_raw(emu_g, bad_pdu) == []
    assert _f31_raw(emu_g, bytes([0x00, 0x1D, 0x3E, 0x01]), transport=2) == []

    # Guard v2 背景态对抗矩阵（AUX 与 USB keepalive=0/1 vs 稳定 BT）
    def resume_pop_ret(val: int):
        def _h(e: RV32Emulator, _a: int) -> bool:
            if e.frames:
                e.frames.pop()
            e.ret(val)
            return True
        return _h

    emu_g.custom_hooks[FLASH + 0x590C0] = resume_pop_ret(0)
    emu_g.custom_hooks[FLASH + 0x216BA] = resume_pop_ret(1)
    emu_g.custom_hooks[FLASH + 0x2264C] = resume_pop_ret(1)

    def _att(pdu: bytes) -> int:
        emu_g.u.mem_write(0x64100, pdu)
        return emu_g.run(FLASH + 0x590BC, stop=DONE, args=(1, 0x12, 0, 0, 0x64100, len(pdu)), seed_sentinels=True)

    # AUX (MODE=7, SOURCE=2): F0 4 B op∈{0x01,0x04,0x05}、F31 op 0x01..0x0B & 0x0F..0x10 全部放行，
    # F0 其它 op/len!=4、F31 0x0C/0x0D/0x0E/0x00/0x11、F14/F16/F24 全部 ATT 0x08
    emu_g.write_u(0x4E4C0, 7, 1)
    emu_g.write_u(0x4E557, 2, 1)
    guard_cases = 0
    for f0_ok in (
        bytes([0x00, 0x1D, 0x00, 0x01]),
        bytes([0x00, 0x1D, 0x00, 0x04]),
        bytes([0x00, 0x1D, 0x00, 0x05]),
    ):
        assert _att(f0_ok) == 0, f"AUX Guard v2 应放行 4 B 只读 F0 CORE：{f0_ok.hex()}"
        guard_cases += 1
    for op in (*range(0x01, 0x0C), 0x0F, 0x10):
        assert _att(bytes([0x00, 0x1D, 0x3E, op])) == 0, f"AUX Guard v2 应放行 F31 op {op:#x}"
        guard_cases += 1
    for denied in (
        bytes([0x00, 0x1D, 0x00, 0x00]),       # F0 op=0x00 拒绝
        bytes([0x00, 0x1D, 0x00, 0x02]),       # F0 op=0x02 拒绝
        bytes([0x00, 0x1D, 0x00, 0x03]),       # F0 op=0x03 拒绝
        bytes([0x00, 0x1D, 0x00, 0x06]),       # F0 op=0x06 拒绝
        bytes([0x00, 0x1D, 0x00, 0x07]),       # F0 op=0x07 拒绝
        bytes([0x00, 0x1D, 0x00, 0x0F]),       # F0 op=0x0F 拒绝
        bytes([0x00, 0x1D, 0x00, 0x01, 0x00]), # F0 len=5 拒绝
        bytes([0x00, 0x1D, 0x00, 0x04, 0x00]), # F0 len=5 拒绝
        bytes([0x00, 0x1D, 0x00, 0x05, 0x00]), # F0 len=5 拒绝
        bytes([0x00, 0x1D, 0x0A, 0x00]),       # F5 op=0 拒绝
        bytes([0x00, 0x1D, 0x0A, 0x07]),       # F5 op=7 拒绝
        bytes([0x00, 0x1D, 0x3E, 0x00]),
        bytes([0x00, 0x1D, 0x3E, 0x0C, 0x01]),
        bytes([0x00, 0x1D, 0x3E, 0x0D, 0x01]),
        bytes([0x00, 0x1D, 0x3E, 0x0E]),
        bytes([0x00, 0x1D, 0x3E, 0x11]),
        bytes([0x00, 0x1D, 0x1C, 0x01]),       # F14
        bytes([0x00, 0x1D, 0x20, 0x01]),       # F16
        bytes([0x00, 0x1D, 0x30, 0x01]),       # F24
    ):
        assert _att(denied) == 8, f"AUX Guard v2 必须拒绝 {denied.hex()}"
        guard_cases += 1
    # 校验 F5 op=1..5 合法长度依然放行
    for f5_ok in (
        bytes([0x00, 0x1D, 0x0A, 0x01]),
        bytes([0x00, 0x1D, 0x0A, 0x02]),
        bytes([0x00, 0x1D, 0x0A, 0x03, 0x01]),
        bytes([0x00, 0x1D, 0x0A, 0x04]),
        bytes([0x00, 0x1D, 0x0A, 0x05]),
    ):
        assert _att(f5_ok) == 0, f"AUX Guard v2 应放行合法 F5：{f5_ok.hex()}"
        guard_cases += 1
    assert emu_g.run(FLASH + 0x216B6, stop=DONE, seed_sentinels=True) == 0  # FF15 拒绝
    # USB (MODE=6, SOURCE=1) 联动 usb_keepalive_en=0/1
    emu_g.write_u(0x4E4C0, 6, 1)
    emu_g.write_u(0x4E557, 1, 1)
    emu_g.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x00)))
    assert _att(bytes([0x00, 0x1D, 0x3E, 0x0A])) == 8 and _att(bytes([0x00, 0x1D, 0x3E, 0x0F, 0x01])) == 8
    emu_g.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x20)))
    assert _att(bytes([0x00, 0x1D, 0x3E, 0x0A])) == 0 and _att(bytes([0x00, 0x1D, 0x3E, 0x0F, 0x01])) == 0
    assert _att(bytes([0x00, 0x1D, 0x3E, 0x0C, 0x01])) == 8 and _att(bytes([0x00, 0x1D, 0x3E, 0x0E])) == 8
    # 稳定 BT (MODE=4, SOURCE=0): 0x0C/0x0D/0x0E/CORE/FF15 全部放行
    emu_g.write_u(0x4E4C0, 4, 1)
    emu_g.write_u(0x4E557, 0, 1)
    assert _att(bytes([0x00, 0x1D, 0x3E, 0x0C, 0x01])) == 0 and _att(bytes([0x00, 0x1D, 0x3E, 0x0E])) == 0
    assert emu_g.run(FLASH + 0x216B6, stop=DONE, seed_sentinels=True) == 1
    total_abi_calls += emu_g.abi_checked_calls

    # =========================================================================
    # Matrix F：v2-debug 真位操作 ACM8625S I2C 读写、固件硬护栏与自动环形日志对抗矩阵
    # =========================================================================
    emu_d, st_d = _make_harness()
    dbg_guard_blocks = 0
    if not is_debug:
        # 严格验证 v2-full 档位完全隔离 v2-debug：0x3D sub 0x80/0x81 与 0x3E 均 0 I2C 且无响应
        emu_d.write_u(0x2BBF4, 1, 1)
        st_d["i2c_writes"].clear()
        assert _hid(emu_d, bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x58, 0x00, 0x04, 0x01])) is None
        assert _hid(emu_d, bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x00, 0x04, 0x01, 0x12])) is None
        assert _hid(emu_d, bytes([0x4B, 0x80, 0x3E, 0x01, 0x00])) is None
        assert not st_d["i2c_writes"]
    else:
        # F1) 未武装 (0) 全部静默拒绝，0 I2C 写入且不入环
        emu_d.write_u(0x2BBF4, 0, 1)
        emu_d.write_u(0x2BBFA, 0, 1)
        st_d["i2c_writes"].clear()
        assert _hid(emu_d, bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x58, 0x00, 0x04, 0x01])) is None
        assert _hid(emu_d, bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x00, 0x04, 0x01, 0x12])) is None
        assert not st_d["i2c_writes"] and emu_d.read_u(0x2BBFA) == 0

        # F2) 武装 (0x3E sub 0 = 1) -> 自动写入事件码 0xE1
        _hid(emu_d, bytes([0x4B, 0x01, 0x3E, 0x02, 0x00, 0x01]))
        assert emu_d.read_u(0x2BBF4) == 1 and emu_d.read_u(0x2BBFA) == 1 and emu_d.read_u(0x2BBFB) == 0xE1

        # F2.5) v2-debug 0x3E 与 0x3D sub 0x80/0x81 短传输长度 s2 拒收（零 I2C/零回包/零日志）
        head_before_short = emu_d.read_u(0x2BBFA)
        for pkt, xfer_len in (
            (bytes([0x4B, 0x80, 0x3E, 0x01, 0x00]), 4),
            (bytes([0x4B, 0x01, 0x3E, 0x02, 0x00, 0x00]), 5),
            (bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x58, 0x00, 0x04, 0x01]), 8),
            (bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x00, 0x04, 0x01, 0x12]), 9),
            (bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x00, 0x04, 0x01, 0x12]), 3),
        ):
            st_d["i2c_writes"].clear()
            assert _hid(emu_d, pkt, xfer_len=xfer_len) is None and not st_d["i2c_writes"]
        assert emu_d.read_u(0x2BBFA) == head_before_short

        # F3) 全套非法参数与禁止写区对抗矩阵（每项必须 0 I2C 写入且自动入环 0xDF）
        forbidden_i2c_packets = [
            # reg == 0x00 页选择寄存器单包切页绕过攻击（全页永久封锁）
            bytes([0x4B, 0x01, 0x3D, 0x08, 0x81, 0x58, 0x00, 0x00, 0x03, 0x01, 0x00, 0x20]),  # P00 -> P01:0x02
            bytes([0x4B, 0x01, 0x3D, 0x08, 0x81, 0x58, 0x00, 0x00, 0x03, 0x05, 0xAA, 0xBB]),  # P00 -> P05 DRC
            bytes([0x4B, 0x01, 0x3D, 0x08, 0x81, 0x5C, 0x00, 0x00, 0x03, 0x06, 0x11, 0x22]),  # P00 -> P06 Xover
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x04, 0x00, 0x01, 0x05]),              # P04 reg=0x00
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x02, 0x00, 0x01, 0x01]),              # P02 reg=0x00
            # 错误芯片地址
            bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x5A, 0x00, 0x04, 0x01]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x00, 0x00, 0x04, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x59, 0x00, 0x04, 0x01, 0x00]),
            # 越界页 (>0x0F)
            bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x58, 0x10, 0x00, 0x01]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x5C, 0x10, 0x00, 0x01, 0x00]),
            # 越界长度 (0 / 17 / reg+len>256 / 截断 payload) 与错 HID OP
            bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x58, 0x00, 0x00, 0x00]),
            bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x58, 0x00, 0x00, 0x11]),
            bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x58, 0x00, 0xF8, 0x10]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x00, 0x04, 0x02, 0xAA]),
            bytes([0x4B, 0x01, 0x3D, 0x05, 0x80, 0x58, 0x00, 0x04, 0x01]),
            bytes([0x4B, 0x80, 0x3D, 0x06, 0x81, 0x58, 0x00, 0x04, 0x01, 0x00]),
            # P01:0x02 锁存（单字节与跨区）
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x01, 0x02, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x08, 0x81, 0x5C, 0x01, 0x01, 0x03, 0x00, 0x00, 0x00]),
            # P06..P09 分频区
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x06, 0xB0, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x07, 0x04, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x5C, 0x08, 0x10, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x5C, 0x09, 0x01, 0x01, 0x00]),
            # P05 保护 DRC
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x05, 0x4C, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x05, 0x74, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x5C, 0x05, 0x9C, 0x01, 0x00]),
            # P04:0x8C..0xFF (前级热保护/振幅保护 DRC/AGL，含跨界写穿)
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x04, 0x8C, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x0A, 0x81, 0x5C, 0x04, 0x88, 0x05, 0, 0, 0, 0, 0]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x04, 0xFF, 0x01, 0x00]),
            # P0A:0x00..0x77 (DRC 分频滤波尾部)
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x0A, 0x01, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x5C, 0x0A, 0x77, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x09, 0x81, 0x58, 0x0A, 0x76, 0x04, 0, 0, 0, 0]),
            # P0C:0xD4..0xFF / P0D:0x00..0xFF / P0E:0x00..0x27 (后级保护 DRC/AGL)
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x0C, 0xD4, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x0A, 0x81, 0x5C, 0x0C, 0xD0, 0x05, 0, 0, 0, 0, 0]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x0C, 0xFF, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x0D, 0x01, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x5C, 0x0D, 0x80, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x0D, 0xFF, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x0E, 0x01, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x5C, 0x0E, 0x27, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x09, 0x81, 0x58, 0x0E, 0x26, 0x04, 0, 0, 0, 0]),
            # P00:0xFC..0xFE 解锁密钥（单字节与跨区）
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x00, 0xFC, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x00, 0xFD, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x00, 0xFE, 0x01, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x08, 0x81, 0x58, 0x00, 0xFB, 0x03, 0x00, 0x00, 0x00]),
            # P00:0x0F/0x10 > 0xCF 音量天花板（单字节与多字节连写）
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x00, 0x0F, 0x01, 0xD0]),
            bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x5C, 0x00, 0x10, 0x01, 0xD0]),
            bytes([0x4B, 0x01, 0x3D, 0x08, 0x81, 0x58, 0x00, 0x0E, 0x03, 0x00, 0xD0, 0x00]),
            # P04:0x20..0x2F 局部/跨界写 + 非法 Q9.23 混音系数（反相 Ch1 / 正 Ch2 / +30 dB / 超 +3 dB / 非对称）
            bytes([0x4B, 0x01, 0x3D, 0x09, 0x81, 0x58, 0x04, 0x20, 0x04, 1, 2, 3, 4]),
            bytes([0x4B, 0x01, 0x3D, 0x0D, 0x81, 0x5C, 0x04, 0x28, 0x08]) + bytes(8),
            bytes([0x4B, 0x01, 0x3D, 0x09, 0x81, 0x58, 0x04, 0x1E, 0x04, 1, 2, 3, 4]),
            bytes([0x4B, 0x01, 0x3D, 0x07, 0x81, 0x58, 0x04, 0x2F, 0x02, 0, 0]),
            bytes([0x4B, 0x01, 0x3D, 21, 0x81, 0x58, 0x04, 0x20, 16]) + struct.pack(">iiii", -0x005A8279, 0, 0x005A8279, 0),
            bytes([0x4B, 0x01, 0x3D, 21, 0x81, 0x58, 0x04, 0x20, 16]) + struct.pack(">iiii", 0x005A8279, 0x005A8279, 0x005A8279, 0x005A8279),
            bytes([0x4B, 0x01, 0x3D, 21, 0x81, 0x58, 0x04, 0x20, 16]) + struct.pack(">iiii", 0x7FFFFFFF, 0, -0x7FFFFFFF, 0),
            bytes([0x4B, 0x01, 0x3D, 21, 0x81, 0x5C, 0x04, 0x20, 16]) + struct.pack(">iiii", 0x00B4CE09, 0, -0x00B4CE09, 0),
            bytes([0x4B, 0x01, 0x3D, 21, 0x81, 0x5C, 0x04, 0x20, 16]) + struct.pack(">iiii", 0x005A8279, 0x005A8279, -0x005A8279, -0x005A8278),
            # P04:0x7C..0x83 局部/跨界写 + 非法 Q9.23 平衡系数（负值 / >0 dB / +30 dB / 非对称）
            bytes([0x4B, 0x01, 0x3D, 0x09, 0x81, 0x58, 0x04, 0x7C, 0x04, 0x7F, 0xFF, 0xFF, 0xFF]),
            bytes([0x4B, 0x01, 0x3D, 0x09, 0x81, 0x5C, 0x04, 0x80, 0x04, 0x00, 0x80, 0x00, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x07, 0x81, 0x58, 0x04, 0x7B, 0x02, 0x00, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 0x07, 0x81, 0x58, 0x04, 0x83, 0x02, 0x00, 0x00]),
            bytes([0x4B, 0x01, 0x3D, 13, 0x81, 0x58, 0x04, 0x7C, 8]) + struct.pack(">ii", -0x005A8279, -0x005A8279),
            bytes([0x4B, 0x01, 0x3D, 13, 0x81, 0x58, 0x04, 0x7C, 8]) + struct.pack(">II", 0x80000000, 0x80000000),
            bytes([0x4B, 0x01, 0x3D, 13, 0x81, 0x58, 0x04, 0x7C, 8]) + struct.pack(">II", 0x00800001, 0x00800001),
            bytes([0x4B, 0x01, 0x3D, 13, 0x81, 0x58, 0x04, 0x7C, 8]) + struct.pack(">II", 0x7FFFFFFF, 0x7FFFFFFF),
            bytes([0x4B, 0x01, 0x3D, 13, 0x81, 0x5C, 0x04, 0x7C, 8]) + struct.pack(">II", 0x00800000, 0x005A8279),
        ]
        for pkt in forbidden_i2c_packets:
            st_d["i2c_writes"].clear()
            st_d["i2c_bus"]["seq"].clear()
            rsp = _hid(emu_d, pkt)
            assert rsp is None and not st_d["i2c_writes"] and not st_d["i2c_bus"]["seq"], (
                f"v2-debug 硬护栏漏放：{pkt.hex()} -> writes={st_d['i2c_writes']}"
            )
            prev_slot = (emu_d.read_u(0x2BBFA) - 1) % 5
            assert emu_d.read_u(0x2BBFB + prev_slot) == 0xDF
            dbg_guard_blocks += 1

        # F4) 合法写：P00:0x0F=0xCF、合法 P04:0x20 16 B 混音器（-3 dB 与 +3.00 dB 上限）、合法 P04:0x7C 8 B 平衡、安全紧邻边界，再经真位操作 I2C 读回！
        st_d["i2c_writes"].clear()
        _hid(emu_d, bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x00, 0x0F, 0x01, 0xCF]))
        assert st_d["i2c_writes"] == [(0x58, 0x00, 0x00), (0x58, 0x0F, 0xCF)]
        assert emu_d.read_u(0x2BBFB + ((emu_d.read_u(0x2BBFA) - 1) % 5)) == 0xD1

        atomic_mix = struct.pack(">iiii", 0x00B4CE08, 0x005A8279, -0x00B4CE08, -0x005A8279)
        st_d["i2c_writes"].clear()
        _hid(emu_d, bytes([0x4B, 0x01, 0x3D, 5 + 16, 0x81, 0x5C, 0x04, 0x20, 16]) + atomic_mix)
        assert len(st_d["i2c_writes"]) == 17 and st_d["i2c_writes"][0] == (0x5C, 0x00, 0x04)
        assert emu_d.read_u(0x2BBFB + ((emu_d.read_u(0x2BBFA) - 1) % 5)) == 0xD1

        atomic_bal = struct.pack(">II", 0x005A8279, 0x005A8279)
        st_d["i2c_writes"].clear()
        _hid(emu_d, bytes([0x4B, 0x01, 0x3D, 5 + 8, 0x81, 0x58, 0x04, 0x7C, 8]) + atomic_bal)
        assert len(st_d["i2c_writes"]) == 9 and st_d["i2c_writes"][0] == (0x58, 0x00, 0x04)
        assert emu_d.read_u(0x2BBFB + ((emu_d.read_u(0x2BBFA) - 1) % 5)) == 0xD1

        # 校验受保护区紧邻的合法边界写均放行 (0xD1)
        for pg, rg, dat in (
            (0x04, 0x8B, bytes([0x11])),
            (0x0A, 0x78, bytes([0x22])),
            (0x0C, 0xD0, bytes([1, 2, 3, 4])),
            (0x0E, 0x28, bytes([0x33])),
        ):
            st_d["i2c_writes"].clear()
            _hid(emu_d, bytes([0x4B, 0x01, 0x3D, 5 + len(dat), 0x81, 0x58, pg, rg, len(dat)]) + dat)
            assert len(st_d["i2c_writes"]) == 1 + len(dat)
            assert emu_d.read_u(0x2BBFB + ((emu_d.read_u(0x2BBFA) - 1) % 5)) == 0xD1

        # 用 sub 0x80 真位操作 I2C 读回 0x5C P04:0x20 (16 B)、0x58 P04:0x7C (8 B) 与 0x58 P00:0x0F (1 B)
        st_d["i2c_bus"]["seq"].clear()
        r_mix = _hid(emu_d, bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x5C, 0x04, 0x20, 16]))
        assert r_mix is not None and r_mix[:5] == bytes([0x4B, 0x80, 0x3D, 17, 0x80])
        assert r_mix[5:21] == atomic_mix, f"I2C 读回数据不匹配：{r_mix[5:21].hex()}"
        assert emu_d.read_u(0x2BBFB + ((emu_d.read_u(0x2BBFA) - 1) % 5)) == 0xD0

        r_bal = _hid(emu_d, bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x58, 0x04, 0x7C, 8]))
        assert r_bal is not None and r_bal[:5] == bytes([0x4B, 0x80, 0x3D, 9, 0x80])
        assert r_bal[5:13] == atomic_bal, f"I2C 平衡读回数据不匹配：{r_bal[5:13].hex()}"

        st_d["i2c_bus"]["seq"].clear()
        r_vol = _hid(emu_d, bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x58, 0x00, 0x0F, 1]))
        assert r_vol is not None and r_vol[:6] == bytes([0x4B, 0x80, 0x3D, 2, 0x80, 0xCF])
        assert st_d["i2c_bus"]["seq"] == [
            "START", ("W", 0x58), "ACK", ("W", 0x0F), "ACK",
            "RSTART", ("W", 0x59), "ACK", ("R", 0xCF), "M_NACK", "STOP",
        ], f"位操作 I2C 读时序异常：{st_d['i2c_bus']['seq']}"

        # F5) NACK 异常测试：读遇 NACK 必须发送 STOP、无响应且自动入环 0xDE
        st_d["i2c_bus"]["force_nack"] = True
        st_d["i2c_bus"]["seq"].clear()
        assert _hid(emu_d, bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x58, 0x00, 0x0F, 1])) is None
        assert emu_d.read_u(0x2BBFB + ((emu_d.read_u(0x2BBFA) - 1) % 5)) == 0xDE
        st_d["i2c_bus"]["force_nack"] = False
    total_abi_calls += emu_d.abi_checked_calls

    # G) LED mode=2 (VU 律动) 全协议边界：HID 0x25 / GAIA F31 op 0x05/0x06 / 0x26 快照 / 0x29 & F31 op 0x09 互斥拒收 / persist=0 vs 1
    emu_vu, st_vu = _make_harness()
    _cold_boot(emu_vu, st_vu)
    # 1) HID 0x25 SET mode=2 persist=0（仅 RAM，0 次 Flash 刷盘）
    emu_vu.calls.clear()
    _hid(emu_vu, bytes([0x4B, 0x01, 0x25, 0x06, 0x02, 0x80, 0x11, 0x22, 0x33, 0x00]))
    assert "cm_sync" not in emu_vu.calls
    assert emu_vu.read_u(0x2BBE3) & 0x44 == 0x40
    r_led = _hid(emu_vu, bytes([0x4B, 0x80, 0x25, 0x00]))
    assert r_led is not None and r_led[:9] == bytes([0x4B, 0x80, 0x25, 0x05, 0x02, 0x80, 0x11, 0x22, 0x33])
    # 冷启后 persist=0 恢复原厂默认
    _cold_boot(emu_vu, st_vu)
    assert emu_vu.read_u(0x2BBE3) & 0x44 == 0x00
    # 2) GAIA F31 op 0x06 SET mode=2 persist=1 -> 刷盘并在冷启后保持 mode=2
    emu_vu.calls.clear()
    g_led_set = _f31(emu_vu, 0x06, bytes([0x02, 0xC0, 0xAA, 0xBB, 0xCC, 0x01]))
    assert g_led_set == bytes([0x00, 0x1D, 0x3F, 0x06, 0x02, 0xC0, 0xAA, 0xBB, 0xCC])
    assert len(emu_vu.calls.get("cm_sync", [])) == 1
    _cold_boot(emu_vu, st_vu)
    assert emu_vu.read_u(0x2BBE3) & 0x44 == 0x40
    g_led_get = _f31(emu_vu, 0x05)
    assert g_led_get == bytes([0x00, 0x1D, 0x3F, 0x05, 0x02, 0xC0, 0xAA, 0xBB, 0xCC])
    # HID 0x26 page=0 与 GAIA F31 op 0x07 自动携带 flags bit6
    snap_h = _hid(emu_vu, bytes([0x4B, 0x80, 0x26, 0x00]))
    assert snap_h is not None and (snap_h[4 + 10] & 0x44) == 0x40
    snap_g = _f31(emu_vu, 0x07)
    assert snap_g is not None and (snap_g[4 + 10] & 0x44) == 0x40
    # 3) mode >= 3 (3, 0xFF) 与 persist >= 2 经 HID 0x25 与 GAIA F31 op 0x06 必须零副作用拒收
    before_flags = emu_vu.read_u(0x2BBE3)
    before_bri = emu_vu.read_u(0x2BBE6)
    emu_vu.calls.clear()
    for bad_mode, bad_persist in ((3, 1), (0xFF, 0), (2, 2)):
        _hid(emu_vu, bytes([0x4B, 0x01, 0x25, 0x06, bad_mode, 0x10, 1, 2, 3, bad_persist]))
        err_g = _f31(emu_vu, 0x06, bytes([bad_mode, 0x10, 1, 2, 3, bad_persist]))
        assert err_g == bytes([0x00, 0x1D, 0x3F, 0x86, 0x05]), f"非法 LED 参数未回 INVALID_PARAMETER：{err_g}"
    assert emu_vu.read_u(0x2BBE3) == before_flags and emu_vu.read_u(0x2BBE6) == before_bri
    assert "cm_sync" not in emu_vu.calls
    # 4) HID 0x29 / GAIA F31 op 0x09 试图构造 (flags & 0x44) == 0x44 或置位保留位 bit7 (0x80) 必须零副作用拒收
    for mask_b, val_b in (
        (0x44, 0x44),
        (0x04, 0x04),
        (0x80, 0x80),
        (0xFF, 0x80),
        (0x80, 0x00),
    ):
        _hid(emu_vu, bytes([0x4B, 0x01, 0x29, 0x04, 0x01, mask_b, val_b, 0x01]))
        err_b = _f31(emu_vu, 0x09, bytes([0x01, mask_b, val_b, 0x01]))
        assert err_b == bytes([0x00, 0x1D, 0x3F, 0x89, 0x05]), (
            f"非法 boot_config (mask={mask_b:#04x}, val={val_b:#04x}) 未拒收：{err_b}"
        )
    assert emu_vu.read_u(0x2BBE3) == before_flags and emu_vu.read_u(0x2BBEA) == 0xFF
    assert "cm_sync" not in emu_vu.calls
    total_abi_calls += emu_vu.abi_checked_calls

    return {
        "abi_sp_s0_s11_verified_calls": total_abi_calls,
        "vol_boundary_cases": vol_cases,
        "boot_mute_real_stock_cases": boot_mute_cases,
        "persist_vs_temp_cases": persist_cases,
        "nvram_corruption_zero_write_cases": corruption_cases,
        "mono_popfree_and_bal_reapply_ok": True,
        "guard_v2_matrix_cases": guard_cases,
        "debug_i2c_guard_blocks": dbg_guard_blocks,
    }


def _verify_xres_silent_pack_against_baseline(baseline_xres: bytes, silent_xres: bytes) -> dict:
    """严格校验候选 XRES 为基线 XRES 的合法原地静音包（163 项顺序与 HiFi4 DSP 零位移）。"""
    expected_silent_xres, _ = build_patch.apply_xres_silent_pack(baseline_xres)
    assert silent_xres == expected_silent_xres, (
        "XRES 静音包字节与原地重定向预期不一致（拒绝任何非授权 XRES 修改）"
    )
    orig_xres = fot_tool.parse_xres(baseline_xres)
    new_xres = fot_tool.parse_xres(silent_xres)
    assert len(new_xres) == build_patch.XRES_EXPECTED_ENTRY_COUNT
    assert [e.name for e in new_xres] == [e.name for e in orig_xres]
    by_name = {e.name: e for e in new_xres}
    for pname in build_patch.XRES_SILENT_PROMPT_NAMES:
        e = by_name[pname]
        assert (e.flash_addr, e.size) == (
            build_patch.XRES_SILENT_TARGET_FLASH_ADDR,
            build_patch.XRES_SILENT_TARGET_SIZE,
        )
    for dsp_name, exp_off, exp_sz in build_patch.XRES_PROTECTED_DSP_BINARIES:
        e0 = next(x for x in orig_xres if x.name == dsp_name)
        e1 = by_name[dsp_name]
        assert (e1.offset, e1.size) == (exp_off, exp_sz)
        assert baseline_xres[e0.offset : e0.offset + e0.size] == silent_xres[e1.offset : e1.offset + e1.size]
    return {"verified": True, "redirected_prompts": len(build_patch.XRES_SILENT_PROMPT_NAMES)}


def _case_urt_dual_slot_roundtrip(
    stock_raw: bytes,
    patched_raw: bytes,
    silent_path: Path | None = None,
    direct_silent_res: dict | None = None,
) -> dict:
    """Case U-RT：1,674 块双槽 NOR Flash 往返（stock 1.2.5 -> patched -> stock 1.2.5）+ XRES 静音包校验。"""
    total_blocks = len(stock_raw) // FOT_BLOCK_SIZE
    assert total_blocks == 1674 and len(patched_raw) == len(stock_raw)

    # 初始化 2 MB NOR Flash：Boot Slot 0 (0x0000) 装 stock 1.2.5 并注入每台机独有 ID (0x152..0x157) 与 22 B 校准 (0x227..0x23C)
    unique_id_6b = bytes([0x11, 0x22, 0x33, 0x44, 0x55, 0x66])
    unique_cal_22b = bytes(range(0xA1, 0xA1 + 22))
    nor = bytearray(b"\xFF" * 0x200000)
    init_boot = bytearray(stock_raw[fot_tool.BOOT_OFFSET : fot_tool.BOOT_OFFSET + fot_tool.BOOT_SIZE])
    init_boot[0x152:0x158] = unique_id_6b
    init_boot[0x227:0x23D] = unique_cal_22b
    init_boot[0x10F] = _compute_info_checksum(init_boot)
    nor[0x0000:0x1000] = init_boot
    nor[0x2000 : 0x2000 + 0xD0000] = stock_raw[0x200:0xD0200]
    active_slot = 0

    def flash_one_ota(target_fot: bytes, active_xcod: bytes) -> int:
        nonlocal active_slot
        # 1) 调用实机 0x10034F38 头校验路径的镜像 CRC 与魔数检查
        target_img = fot_tool.parse_fot(target_fot)
        assert target_img.rom_product_id == MANIFEST.rom_product_id

        # 2) 按 BLE FF15 线协议流式发送全部 1,674 x 512 B 块，校验序号 (blk + 2) & 0xFF 并在第 1674 块对齐 0x8B
        body_sector_erases = 0
        body_page_programs = 0
        staged_boot = bytearray(fot_tool.BOOT_SIZE)
        for blk_idx in range(total_blocks):
            blk_seq = (blk_idx + 2) & 0xFF
            blk = target_fot[blk_idx * FOT_BLOCK_SIZE : (blk_idx + 1) * FOT_BLOCK_SIZE]
            if blk_idx == total_blocks - 1:
                assert blk_seq == 0x8B, f"终块序号应为 0x8B，实际 {blk_seq:#x}"
            if 1 <= blk_idx <= 1664:  # Body 0x200..0xD01FF -> NOR 0x2000..0xD1FFF
                nor_off = 0x2000 + (blk_idx - 1) * FOT_BLOCK_SIZE
                if nor_off % 0x1000 == 0:
                    nor[nor_off : nor_off + 0x1000] = b"\xFF" * 0x1000
                    body_sector_erases += 1
                nor[nor_off : nor_off + 256] = blk[:256]
                nor[nor_off + 256 : nor_off + 512] = blk[256:]
                body_page_programs += 2
            elif 1666 <= blk_idx <= 1673:  # Boot Page 0xD0400..0xD13FF
                boot_off = (blk_idx - 1666) * FOT_BLOCK_SIZE
                staged_boot[boot_off : boot_off + FOT_BLOCK_SIZE] = blk

        assert body_sector_erases == 208 and body_page_programs == 3328
        # 3) 体部回读 CRC-16 核验（对齐 0x1001B802..0x1001B85A）
        stored_body_crc = struct.unpack_from("<H", target_fot, 0x3C)[0]
        assert fot_tool.crc16(nor[0x2000 : 0x2000 + 0xD0000]) == stored_body_crc

        # 4) 双槽迁移（对齐 0x10034FF6..0x1003525A）：保留 0xE037 6 B ID 与 22 B 校准并重算 INFO 校验和
        old_base = active_slot * 0x1000
        new_slot = active_slot ^ 1
        new_base = new_slot * 0x1000
        nor[new_base : new_base + 0x1000] = b"\xFF" * 0x1000
        staged_boot[0x152:0x158] = nor[old_base + 0x152 : old_base + 0x158]
        staged_boot[0x227:0x23D] = nor[old_base + 0x227 : old_base + 0x23D]
        staged_boot[0x10F] = _compute_info_checksum(staged_boot)
        nor[new_base : new_base + 0x1000] = staged_boot
        # 写入新槽成功后才擦除旧槽
        nor[old_base : old_base + 0x1000] = b"\xFF" * 0x1000
        active_slot = new_slot

        # 5) 核验新槽独有校准零损且可完整还原 XCOD/XRES
        live_boot = bytes(nor[new_base : new_base + 0x1000])
        assert live_boot[0x152:0x158] == unique_id_6b
        assert live_boot[0x227:0x23D] == unique_cal_22b
        assert live_boot[0x10F] == _compute_info_checksum(live_boot)
        # 用未注入独有 ID 的原始 boot 页字段比对容器可重建性，并验证 NOR 体部逐字节一致
        assert bytes(nor[0x2000 : 0x2000 + 0xD0000]) == target_fot[0x200:0xD0200]
        assert len(active_xcod) == fot_tool.CODE_SIZE
        return active_slot

    stock_img = fot_tool.parse_fot(stock_raw)
    patched_img = fot_tool.parse_fot(patched_raw)
    slot_after_up = flash_one_ota(patched_raw, stock_img.xcod)
    assert slot_after_up == 1
    slot_after_back = flash_one_ota(stock_raw, patched_img.xcod)
    assert slot_after_back == 0

    silent_res: dict[str, object] = dict(direct_silent_res) if direct_silent_res is not None else {"verified": False}
    if silent_path is not None:
        silent_img = fot_tool.parse_fot(silent_path.read_bytes())
        assert silent_img.boot_loader == patched_img.boot_loader
        assert silent_img.boot_header == patched_img.boot_header
        assert silent_img.info_block == patched_img.info_block
        assert silent_img.xcod == patched_img.xcod
        silent_res = _verify_xres_silent_pack_against_baseline(stock_img.xres, silent_img.xres)

    return {
        "blocks_per_pass": total_blocks,
        "slot_sequence": [0, slot_after_up, slot_after_back],
        "unique_id_preserved": True,
        "cal_22b_preserved": True,
        "xres_silent_pack": silent_res,
    }


def _case_u09_pop_guard_and_ble_keepalive(
    xcod: bytes,
    baseline_xcod: bytes,
    is_full: bool,
) -> dict:
    """Case U-09：切模式防杂音软静音抑制 (T-01..T-07)、PROMPT_MUTE 跳播 (T-08) 与 BLE F23 USB RAM 保活 (T-09)。"""
    # 0) 静态核验 4 张 1,845 对初始化表：前 3,689 B 零改动，仅末对 P00:04 由 0x03 改为 0x0E
    for tbl_off in (0x08ECCC, 0x08FB38, 0x0909A4, 0x091810):
        end_off = tbl_off + 2 * ACM_INIT_TABLE_PAIRS - 1
        assert xcod[tbl_off:end_off] == baseline_xcod[tbl_off:end_off], (
            f"ACM 初始化表主体在 {tbl_off:#x} 被意外修改"
        )
        assert xcod[end_off - 1] == 0x04 and xcod[end_off] == 0x0E, (
            f"ACM 初始化表末 @ {end_off:#x} 必须为 (0x04, 0x0E)"
        )

    def decode_jal_target(hook_off: int) -> int:
        w = int.from_bytes(xcod[hook_off : hook_off + 4], "little")
        assert (w & 0x7F) == 0x6F, f"预期 {hook_off:#x} 为 JAL/J 指令，实际 0x{w:08X}"
        imm = (
            (((w >> 31) & 1) << 20)
            | (((w >> 12) & 0xFF) << 12)
            | (((w >> 20) & 1) << 11)
            | (((w >> 21) & 0x3FF) << 1)
        )
        if imm & (1 << 20):
            imm -= 1 << 21
        return _u32(FLASH + hook_off + imm)

    def make_emu() -> tuple[RV32Emulator, list[tuple]]:
        emu = RV32Emulator(xcod)
        events: list[tuple] = []

        def on_i2c_write(e: RV32Emulator, _a: int) -> bool:
            chip = e.u.reg_read(A0) & 0xFF
            reg = e.u.reg_read(A1) & 0xFF
            val = e.u.reg_read(A2) & 0xFF
            events.append(("i2c", chip, reg, val))
            e.ret(0)
            return True

        def on_mdelay(e: RV32Emulator, _a: int) -> bool:
            events.append(("mdelay", e.u.reg_read(A0)))
            e.ret(0)
            return True

        def on_busy_delay(e: RV32Emulator, _a: int) -> bool:
            events.append(("busy_delay", e.u.reg_read(A0)))
            e.ret(0)
            return True

        def on_acm_table(e: RV32Emulator, _a: int) -> bool:
            chip = e.u.reg_read(A0) & 0xFF
            cnt = e.u.reg_read(A1)
            ptr = e.u.reg_read(A2)
            last_reg = e.read_u(ptr + (cnt - 1) * 2, 1)
            last_val = e.read_u(ptr + (cnt - 1) * 2 + 1, 1)
            events.append(("acm_tbl", chip, cnt, last_reg, last_val))
            e.ret(0)
            return True

        def on_bfclr_d6e8(e: RV32Emulator, addr: int) -> bool:
            e.u.reg_write(A5, e.u.reg_read(A5) & 0xFFFF8000)
            e.u.reg_write(PC, addr + 4)
            return True

        emu.custom_hooks[FLASH + 0x1D77C] = on_i2c_write
        emu.custom_hooks[0x00026FE0] = on_mdelay
        emu.custom_hooks[0x00026FFA] = on_busy_delay
        emu.custom_hooks[FLASH + 0x1D6A6] = lambda e, _a: (events.append(("acm_i2c_init",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x1D7C4] = on_acm_table
        emu.custom_hooks[FLASH + 0x1D7F0] = lambda e, _a: (events.append(("acm_set_vol", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x1D6E8] = on_bfclr_d6e8
        emu.custom_hooks[FLASH + 0x23DF4] = lambda e, _a: (events.append(("i2s_exit",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x23ECA] = lambda e, _a: (events.append(("i2s_cfg_init", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x270EC] = lambda e, _a: (events.append(("audio_i2s_reset",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x89910] = lambda e, _a: (events.append(("usb_uac_stop",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x20C28] = lambda e, _a: (events.append(("aux_get_ch",)), e.ret(0x5A), True)[2]
        emu.custom_hooks[FLASH + 0x20E74] = lambda e, _a: (
            events.append(("aux_adc_enable", e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2))),
            e.ret(0),
            True,
        )[2]
        emu.custom_hooks[FLASH + 0x34A9A] = lambda e, _a: (events.append(("spdif_exit_hw",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x345A2] = lambda e, _a: (events.append(("spdif_rx_enable",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x2DACE] = lambda e, _a: (events.append(("dac_dvol", e.u.reg_read(A0))), e.ret(0), True)[2]
        return emu, events

    total_abi = 0

    # --- T-01: v2_i2s_exit_safe (0x1001D73C) 严格序与第二次幂等跳过 ---
    emu, ev = make_emu()
    emu.write_u(0x0002BBDF, 0, 1)
    emu.run(FLASH + 0x1D73C, stop=DONE, seed_sentinels=True)
    expected_t01 = [
        ("i2c", 0x58, 0, 0),
        ("i2c", 0x58, 4, 0x0F),
        ("i2c", 0x5C, 0, 0),
        ("i2c", 0x5C, 4, 0x0F),
        ("mdelay", 15),
        ("i2c", 0x58, 0, 0),
        ("i2c", 0x58, 4, 0x0E),
        ("i2c", 0x5C, 0, 0),
        ("i2c", 0x5C, 4, 0x0E),
        ("i2s_exit",),
    ]
    assert ev == expected_t01, f"T-01 首次 i2s_exit 序列异常：{ev}"
    assert emu.read_u(0x0002BBDF, 1) == 0x02, "T-01 应置位 POP_ACM_MUTED"
    ev.clear()
    emu.run(FLASH + 0x1D73C, stop=DONE, seed_sentinels=True)
    assert ev == [("i2s_exit",)], f"T-01 第二次连续调用应幂等跳过 I2C/mdelay：{ev}"
    total_abi += emu.abi_checked_calls

    # --- T-02: v2_acm_i2s_reinit_safe (0x1001D6DA) 翻转顺序、零提前 0x03、I2S+15ms 后解静音 ---
    emu, ev = make_emu()
    emu.write_u(0x0002BBDF, 0, 1)
    emu.write_u(0x4E575, 0, 1)
    emu.write_u(0x4E53E, 0x0A, 1)  # 96 kHz 分支
    emu.write_u(0x4E4C0, 4, 1)     # BT 模式
    emu.write_u(0x1420C, 0x8000, 2)
    emu.run(FLASH + 0x1D6DA, stop=DONE, seed_sentinels=True)
    unmute_idxs = [i for i, e in enumerate(ev) if e[0] == "i2c" and e[2] == 4 and e[3] == 0x03]
    cfg_idx = next(i for i, e in enumerate(ev) if e[0] == "i2s_cfg_init")
    rst_idx = next(i for i, e in enumerate(ev) if e[0] == "audio_i2s_reset")
    tbl_1845 = [e for e in ev if e[0] == "acm_tbl" and e[2] == ACM_INIT_TABLE_PAIRS]
    assert len(tbl_1845) == 2 and all(e[3] == 0x04 and e[4] == 0x0E for e in tbl_1845), (
        f"T-02 1845 对表末必须保持 0x0E：{tbl_1845}"
    )
    assert len(unmute_idxs) == 2, f"T-02 结束时应且仅应对双片写 2 次 P00:04=0x03：{unmute_idxs}"
    assert cfg_idx < rst_idx < unmute_idxs[0], f"T-02 时序错误：cfg={cfg_idx}, rst={rst_idx}, unmute={unmute_idxs}"
    assert ("mdelay", 15) in ev[rst_idx : unmute_idxs[0]], "T-02 缺少 audio_i2s_reset 后 mdelay(15)"
    # 严禁在 reinit 期间写除 P00:00 / P00:04 外的任何 I2C 寄存器
    for e in ev:
        if e[0] == "i2c":
            assert e[2] in (0, 4), f"T-02 越界写入 ACM 寄存器：{e}"
    assert emu.read_u(0x0002BBDF, 1) == 0, f"T-02 返回后状态字节未清零：{emu.read_u(0x0002BBDF, 1):#x}"
    assert emu.read_u(0x1420C, 2) == 0x82D8, f"T-02 0x1420C 应保留 bit15 并置 0x2D8：{emu.read_u(0x1420C, 2):#x}"
    total_abi += emu.abi_checked_calls

    # --- T-03: 物理键去冗余 (0x1001E326) ---
    btn_guard_va = decode_jal_target(0x01E326)
    emu, ev = make_emu()
    init_calls: list[int] = []
    emu.custom_hooks[FLASH + 0x1D99C] = lambda e, _a: (init_calls.append(e.u.reg_read(A0)), e.ret(0), True)[2]
    emu.write_u(0x0002BBDF, 0, 1)
    emu.write_u(0x4E55A, 1, 1)  # 常态已唤醒
    emu.u.reg_write(A0, 16)
    emu.run(btn_guard_va, stop=DONE, seed_sentinels=True)
    assert init_calls == [], f"T-03 常态物理键不应调用 acm_init_all：{init_calls}"
    assert ("mdelay", 15) in ev and ("i2c", 0x5C, 4, 0x0E) in ev, f"T-03 常态应仅软静音：{ev}"
    ev.clear()
    emu.write_u(0x0002BBDF, 0, 1)
    emu.write_u(0x4E55A, 0, 1)  # 待机唤醒
    emu.u.reg_write(A0, 16)
    emu.run(btn_guard_va, stop=DONE, seed_sentinels=True)
    assert init_calls == [16], f"T-03 待机唤醒应调用 acm_init_all(16)：{init_calls}"
    total_abi += emu.abi_checked_calls

    # --- T-04: USB 6 退出 -> func_run_pre(AUX 7) -> reinit(不提前解静音) -> AUX 进入(40ms 后解静音) + 其余 3 路 ---
    usb_exit_va = decode_jal_target(0x01FCCC)
    run_pre_va = decode_jal_target(0x01E460)
    aux_enter_va = decode_jal_target(0x01E5FA)
    aux_exit_va = decode_jal_target(0x01E606)
    bt_exit_va = decode_jal_target(0x01EC50)
    spdif_exit_va = decode_jal_target(0x01FAC6)
    spdif_enter_va = decode_jal_target(0x01FAA8)
    usb_enter_va = decode_jal_target(0x01FCA8)

    emu, ev = make_emu()
    emu.write_u(0x0002BBDF, 0, 1)
    emu.write_u(0x4E575, 0, 1)
    emu.write_u(0x4E53E, 0x0A, 1)
    # 1) USB 退出
    emu.run(usb_exit_va, stop=DONE, seed_sentinels=True)
    uac_idx = next(i for i, e in enumerate(ev) if e[0] == "usb_uac_stop")
    assert ("i2c", 0x5C, 4, 0x0E) in ev[:uac_idx], f"T-04 USB 停 UAC 前必须已完成 0x0E 静音：{ev}"
    # 2) func_run_pre 切至 AUX (MODE 7)
    ev.clear()
    emu.write_u(0x4E4C0, 7, 1)
    emu.run(run_pre_va, stop=DONE, seed_sentinels=True)
    assert (emu.read_u(0x0002BBDF, 1) & 0x04) == 0x04, "T-04 AUX 进入前应置 POP_ENTER_DEFER"
    # 3) mp3_res_play 尾部执行 v2_acm_i2s_reinit_safe：因 POP_ENTER_DEFER==1 绝不提前解静音
    emu.run(FLASH + 0x1D6DA, stop=DONE, seed_sentinels=True)
    assert not any(e[0] == "i2c" and e[2] == 4 and e[3] == 0x03 for e in ev), (
        f"T-04 AUX 开启 ADC 前严禁解静音：{ev}"
    )
    # 4) AUX 开启 ADC -> mdelay(40) -> 解静音 0x03
    ev.clear()
    emu.u.reg_write(A0, 0x11)
    emu.u.reg_write(A1, 0x22)
    emu.u.reg_write(A2, 0x33)
    emu.run(aux_enter_va, stop=DONE, seed_sentinels=True)
    adc_idx = next(i for i, e in enumerate(ev) if e == ("aux_adc_enable", 0x11, 0x22, 0x33))
    d40_idx = next(i for i, e in enumerate(ev) if e == ("mdelay", 40))
    unm_idx = next(i for i, e in enumerate(ev) if e == ("i2c", 0x58, 4, 0x03))
    assert adc_idx < d40_idx < unm_idx, f"T-04 AUX 进入序错误：{ev}"
    assert emu.read_u(0x0002BBDF, 1) == 0, "T-04 AUX 进入完成后标志应归零"
    # 5) AUX 退出返回值 a0 透传 + BT 退出 dac_dvol(0) + SPDIF 退出/进入 (30 ms)
    ev.clear()
    emu.run(aux_exit_va, stop=DONE, seed_sentinels=True)
    assert emu.u.reg_read(A0) == 0x5A, "T-04 aux_exit 必须保留 stock_aux_get_ch 返回值 a0"
    emu.write_u(0x0002BBDF, 0, 1)
    ev.clear()
    emu.u.reg_write(A0, 0x99)
    emu.run(bt_exit_va, stop=DONE, seed_sentinels=True)
    assert ("dac_dvol", 0) in ev and ("i2c", 0x5C, 4, 0x0E) in ev[: ev.index(("dac_dvol", 0))]
    emu.write_u(0x0002BBDF, 0, 1)
    ev.clear()
    emu.run(spdif_exit_va, stop=DONE, seed_sentinels=True)
    assert ("i2c", 0x5C, 4, 0x0E) in ev[: ev.index(("spdif_exit_hw",))]
    ev.clear()
    emu.write_u(0x4E4C0, 9, 1)
    emu.run(run_pre_va, stop=DONE, seed_sentinels=True)
    emu.run(spdif_enter_va, stop=DONE, seed_sentinels=True)
    assert ev.index(("spdif_rx_enable",)) < ev.index(("mdelay", 30)) < ev.index(("i2c", 0x58, 4, 0x03))
    assert emu.read_u(0x0002BBDF, 1) == 0
    total_abi += emu.abi_checked_calls

    # --- T-05: MODE 19 -> MODE 6 (无 mp3_res_play 路径) ---
    emu, ev = make_emu()
    emu.write_u(0x0002BBDF, 0, 1)
    emu.write_u(0x4E575, 0, 1)
    emu.write_u(0x4E4C0, 6, 1)
    emu.run(run_pre_va, stop=DONE, seed_sentinels=True)
    assert emu.read_u(0x0002BBDF, 1) == (0x04 | 0x02), "T-05 进 MODE 6 应置 POP_ENTER_DEFER 并完成预静音"
    assert ("i2c", 0x5C, 4, 0x0E) in ev
    ev.clear()
    emu.run(usb_enter_va, stop=DONE, seed_sentinels=True)
    assert ev.index(("audio_i2s_reset",)) < ev.index(("mdelay", 25)) < ev.index(("i2c", 0x58, 4, 0x03))
    assert emu.read_u(0x0002BBDF, 1) == 0, "T-05 MODE 19->6 结束后绝不卡死静音"
    total_abi += emu.abi_checked_calls

    # --- T-06: 用户手动静音跨模式不变量保护 + hw_spk_unmute 同步解静音 ---
    emu, ev = make_emu()
    emu.custom_hooks[FLASH + 0x248EA] = lambda e, _a: (e.ret(0), True)[1]  # func_run_pre 内 cm_sync 桩
    emu.u.mem_write(0x000E07D6, b"\x82\x80")
    emu.custom_hooks[0x000E07D6] = lambda e, _a: (ev.append(("rom_dac_unmute",)), e.ret(0), True)[2]
    emu.write_u(0x0002BBDF, 0, 1)
    emu.write_u(0x4E575, 0x4B, 1)  # bit1=1 (静音), 保留 0x49
    emu.write_u(0x6200C, 1, 1)
    emu.write_u(0x4E4FD, 12, 1)    # SYS+0x11 = 12
    emu.write_u(0x4E4C0, 7, 1)     # 切 AUX
    emu.run(FLASH + 0x1E42C, stop=DONE, seed_sentinels=True)
    assert (emu.read_u(0x4E575, 1) & 0x02) == 0x02, "T-06 func_run_pre 严禁清除用户静音位 0x4E575 bit1"
    assert emu.read_u(0x6200C, 1) == 1, "T-06 严禁污染 UAC_MUTE (0x6200C)"
    emu.run(FLASH + 0x1D6DA, stop=DONE, seed_sentinels=True)
    emu.u.reg_write(A0, 1)
    emu.u.reg_write(A1, 2)
    emu.u.reg_write(A2, 3)
    emu.run(aux_enter_va, stop=DONE, seed_sentinels=True)
    assert not any(e[0] == "i2c" and e[2] == 4 and e[3] == 0x03 for e in ev), (
        f"T-06 用户静音态切模式后严禁突然解静音出声：{ev}"
    )
    assert (emu.read_u(0x0002BBDF, 1) & 0x02) == 0x02, "T-06 静音态切模式后 POP_ACM_MUTED 应保持为 1"
    # 用户显式解除静音：调用原厂 hw_spk_unmute (0x10024716) -> 同步恢复 ACM8625S 0x03
    ev.clear()
    emu.run(FLASH + 0x24716, stop=DONE, seed_sentinels=True)
    assert (emu.read_u(0x4E575, 1) & 0x02) == 0, "T-06 hw_spk_unmute 后应清零 0x4E575 bit1"
    assert ("rom_dac_unmute",) in ev and ("dac_dvol", 12) in ev
    assert ("i2c", 0x58, 4, 0x03) in ev and ("i2c", 0x5C, 4, 0x03) in ev, (
        f"T-06 用户解除静音时必须同步解除 ACM8625S 静音：{ev}"
    )
    assert emu.read_u(0x0002BBDF, 1) == 0
    total_abi += emu.abi_checked_calls

    # --- T-07: v2-full / v2-debug 平衡 + 单声道回归（含 0 触碰 P06..P09 分频与 ENTER_DEFER 协同） ---
    t07_checked = False
    if is_full:
        reinit_bal_va = decode_jal_target(0x0237C0)
        emu, ev = make_emu()
        emu.write_u(0x0002BBDF, 0, 1)
        emu.write_u(0x4E575, 0, 1)
        emu.write_u(0x4E53E, 0x0A, 1)
        emu.write_u(0x0002BBF6, 40, 2)  # left_trim_steps = 40
        emu.write_u(0x0002BBF8, 0, 2)
        emu.write_u(0x0002BBF5, 1, 1)   # mono = 1
        emu.run(reinit_bal_va, stop=DONE, seed_sentinels=True)
        # 解析页状态，校验 P04:7C..83 平衡、P04:20..2F 单声道反相与 P06..P09 零写入
        page_by_chip = {0x58: 0, 0x5C: 0}
        p04_writes: dict[tuple[int, int], int] = {}
        for e in ev:
            if e[0] == "i2c":
                _, chip, reg, val = e
                if reg == 0:
                    page_by_chip[chip] = val
                else:
                    pg = page_by_chip[chip]
                    assert pg not in (6, 7, 8, 9), f"T-07 严禁触碰分频页 P{pg:02d}：{e}"
                    if pg == 4:
                        p04_writes[(chip, reg)] = val
        assert all((0x5C, r) in p04_writes for r in range(0x7C, 0x84)), "T-07 缺少左箱 P04:7C..83 平衡写入"
        assert all((c, r) in p04_writes for c in (0x58, 0x5C) for r in range(0x20, 0x30)), (
            "T-07 缺少双箱 P04:20..2F 单声道混音矩阵写入"
        )
        # Ch2 低音必须保持 180° 反相 (-0.7071 = 0xFFA57D87)
        assert bytes(p04_writes[(0x58, r)] for r in range(0x28, 0x2C)) == bytes.fromhex("ffa57d87")
        assert ev[-1] == ("i2c", 0x5C, 4, 0x03), f"T-07 末尾应解静音：{ev[-4:]}"
        # POP_ENTER_DEFER==1 + mono==1 时，v2_acm_reinit_with_bal 严禁提前解静音
        ev.clear()
        emu.write_u(0x0002BBDF, 0x04 | 0x02, 1)
        emu.run(reinit_bal_va, stop=DONE, seed_sentinels=True)
        assert not any(e[0] == "i2c" and e[2] == 4 and e[3] == 0x03 for e in ev), (
            "T-07 POP_ENTER_DEFER==1 时 mono 下混不得提前解静音"
        )
        total_abi += emu.abi_checked_calls
        t07_checked = True

    # --- T-08: PROMPT_MUTE == 1 跳过 mp3_res_play 播放循环，保留全部状态恢复与 EQ/ACM 收尾 ---
    for muted_flag in (1, 0):
        emu, ev = make_emu()
        emu.custom_hooks[FLASH + 0x1D704] = lambda e, _a: (ev.append(("reinit_dirty",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x2DAEE] = lambda e, _a: (e.ret(0x4321), True)[1]
        emu.custom_hooks[0x00025E0C] = lambda e, _a: (e.ret(0x77), True)[1]
        emu.custom_hooks[FLASH + 0x1E802] = lambda e, _a: (ev.append(("set_s5", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x21530] = lambda e, _a: (ev.append(("eq_dis",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x215C0] = lambda e, _a: (ev.append(("eq_apply", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[0x00024DAC] = lambda e, _a: (ev.append(("tmp_unmute",)), e.ret(0), True)[2]
        emu.custom_hooks[0x00024D9C] = lambda e, _a: (ev.append(("restore_mute",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x319AC] = lambda e, _a: (e.ret(0), True)[1]
        emu.custom_hooks[FLASH + 0x319C8] = lambda e, _a: (ev.append(("audio_clr", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[0x00024648] = lambda e, _a: (ev.append(("set_prompt_vol", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x325D6] = lambda e, _a: (ev.append(("mp3_start",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x325F2] = lambda e, _a: (ev.append(("mp3_stop",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x1D6DA] = lambda e, _a: (ev.append(("acm_reinit_end",)), e.ret(0), True)[2]

        emu.write_u(0x0002BBDF, 0, 1)
        emu.write_u(0x4E500, 0, 1)        # SYS+0x14 bit0 == 0 -> 执行 eq_dis / eq_apply
        emu.write_u(0x4E4F4, 3, 1)        # EQ_ACTIVE = 3
        emu.write_u(0x4E4F1, 10, 1)       # MASTER_VOL = 10
        emu.write_u(0x4E575, 0x02, 1)     # 用户静音态
        emu.write_u(0x4E550, 1, 1)        # SYS+0x64 = 1 (提示音模块已初始化)
        emu.write_u(0x4E54C, muted_flag, 1)  # PROMPT_MUTE
        emu.write_u(0x4E54E, 14, 1)       # SYS+0x62 = 提示音音量 14
        emu.u.reg_write(A0, 0x11003240)
        emu.u.reg_write(A1, 160)
        emu.run(FLASH + 0x2364E, stop=DONE, seed_sentinels=True)

        assert emu.read_u(0x142B8, 1) == 0 and emu.read_u(0x142B9, 1) == 0, "T-08 0x142B8/B9 未清零"
        assert (emu.read_u(0x4E575, 1) & 0x02) == 0x02, "T-08 sys_cb.mute 未恢复"
        assert ("restore_mute",) in ev, "T-08 必须恢复 ROM DAC 静音"
        assert ("set_s5", 0x77) in ev, "T-08 必须恢复 s5"
        assert ("dac_dvol", 0x4321) in ev, "T-08 必须恢复 s4 (dac_dvol)"
        assert ("eq_apply", 3) in ev, "T-08 必须保留 stock_eq_apply"
        assert ("acm_reinit_end",) in ev, "T-08 必须保留结尾 acm_i2s_reinit"
        if muted_flag == 1:
            assert ("mp3_start",) not in ev and ("mp3_stop",) not in ev, (
                f"T-08 PROMPT_MUTE==1 应跳过 mp3 播放循环：{ev}"
            )
            assert not any(e[0] == "set_prompt_vol" for e in ev), f"T-08 静音态不应调 set_prompt_vol：{ev}"
        else:
            assert ("set_prompt_vol", 14) in ev and ("mp3_start",) in ev and ("mp3_stop",) in ev, (
                f"T-08 PROMPT_MUTE==0 应正常播提示音：{ev}"
            )
        total_abi += emu.abi_checked_calls

    # --- T-09: BLE F23 SET USB 自动置位易失 RAM V2_FLAG_USB_KEEPALIVE (0x0002BBE3 |= 0x20, 0 Flash 写) ---
    t09_checked = False
    if is_full:
        emu, _ = make_emu()
        ble_pkts: list[bytes] = []
        flash_ops: list[str] = []
        emu.custom_hooks[FLASH + 0x58EB4] = lambda e, _a: (
            ble_pkts.append(bytes(e.u.mem_read(e.u.reg_read(A0), e.u.reg_read(A1)))),
            e.ret(1),
            True,
        )[2]
        emu.custom_hooks[0x0002B0D8] = lambda e, _a: (e.ret(1), True)[1]
        # SPP 发送桩：返回 0 表示发送成功
        emu.custom_hooks[FLASH + 0x27850] = lambda e, _a: (
            ble_pkts.append(bytes(e.u.mem_read(e.u.reg_read(A0), e.u.reg_read(A1)))),
            e.ret(1 if e.u.reg_read(S2) == 1 else 0),
            True,
        )[2]
        emu.custom_hooks[FLASH + 0x308CA] = lambda e, _a: (flash_ops.append("cm_write"), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x307B8] = lambda e, _a: (flash_ops.append("cm_sync"), e.ret(0), True)[2]

        def send_f23_set(transport: int, target_src: int) -> None:
            pdu = bytes([0x00, 0x1D, 0x2E, 0x02, target_src])
            emu.u.mem_write(0x52000, pdu)
            emu.u.reg_write(A0, 0x52000)
            emu.u.reg_write(A1, len(pdu))
            emu.u.reg_write(A2, transport)
            emu.run(FLASH + 0x28176, stop=DONE, seed_sentinels=True)

        # (a) BLE (s2=1) F23 SET USB -> RAM 0x0002BBE3 |= 0x20, 0 Flash 写, is_background(19)==1
        emu.write_u(0x0002BBE3, 0x00, 1)
        emu.write_u(0x4E557, 0, 1)  # SOURCE = BT
        emu.write_u(0x4E4C0, 4, 1)  # MODE = 4
        send_f23_set(1, 1)
        assert emu.read_u(0x4E4C0, 1) == 19, "T-09a BLE F23 SET USB 应切 MODE 19"
        assert (emu.read_u(0x0002BBE3, 1) & 0x20) == 0x20, "T-09a BLE F23 SET USB 必须自动置位 RAM V2_FLAG_USB_KEEPALIVE"
        assert flash_ops == [], f"T-09a 仅允许易失 RAM 置位，禁止写 Flash：{flash_ops}"
        # 复验 is_background(19) 在 RAM 保活置位后返回 t1==1（绝不触发 bt_off）
        emu.u.reg_write(A5, 19)
        emu.run(FLASH + 0x242E0, stop=DONE, seed_sentinels=True)
        assert emu.u.reg_read(T1) == 1, "T-09a 置位后 is_background(19) 必须返回 1"

        # (b) BLE (s2=1) F23 SET AUX -> 不误置 USB keepalive
        emu.write_u(0x0002BBE3, 0x00, 1)
        emu.write_u(0x4E557, 0, 1)
        emu.write_u(0x4E4C0, 4, 1)
        send_f23_set(1, 2)
        assert emu.read_u(0x4E4C0, 1) == 7
        assert (emu.read_u(0x0002BBE3, 1) & 0x20) == 0, "T-09b 非 USB 目标不得误置 USB keepalive"

        # (c) SPP (s2=0) F23 SET USB -> 不置 BLE USB keepalive
        emu.write_u(0x0002BBE3, 0x00, 1)
        emu.write_u(0x4E557, 0, 1)
        emu.write_u(0x4E4C0, 4, 1)
        send_f23_set(0, 1)
        assert emu.read_u(0x4E4C0, 1) == 19
        assert (emu.read_u(0x0002BBE3, 1) & 0x20) == 0, "T-09c Classic SPP 路径不应置位 BLE USB keepalive"
        assert flash_ops == []
        total_abi += emu.abi_checked_calls
        t09_checked = True

    return {
        "t01_i2s_exit_idempotent_ok": True,
        "t02_reinit_order_and_tbl_0e_ok": True,
        "t03_btn_guard_ok": True,
        "t04_4mode_exit_enter_settle_ok": True,
        "t05_mode19_to_6_ok": True,
        "t06_user_mute_invariant_ok": True,
        "t07_bal_mono_regression_ok": t07_checked,
        "t08_mp3_prompt_mute_skip_ok": True,
        "t09_ble_f23_usb_ram_keepalive_ok": t09_checked,
        "abi_checked_calls": total_abi,
    }


def check_patched_fot_regression(
    patched_path: Path,
    baseline_fot: fot_tool.FotImage,
    profile_name: str,
    *,
    silent_path: Path | None = None,
    expect_xres_silent_pack: bool = False,
) -> dict:
    """对 build_patch.py 产出的补丁镜像执行完整 Case U-01..U-06 + U-RT 仿真回归。"""
    profile_path = DEFAULT_PROFILES_DIR / f"{profile_name}.toml"
    profile = build_patch.load_profile(profile_path, MANIFEST)
    patched_raw = patched_path.read_bytes()
    patched_img = fot_tool.parse_fot(patched_raw)

    assert patched_img.boot_loader == baseline_fot.boot_loader, "补丁镜像修改了 boot_loader.bin"
    assert patched_img.boot_header == baseline_fot.boot_header, "补丁镜像修改了 boot_header.bin"
    assert patched_img.info_block == baseline_fot.info_block, "补丁镜像修改了 INFO 块"

    direct_silent_res: dict[str, object] | None = None
    if expect_xres_silent_pack:
        direct_silent_res = _verify_xres_silent_pack_against_baseline(
            baseline_fot.xres, patched_img.xres
        )
        direct_silent_res["mode"] = "direct-patched-fot"
    elif patched_img.xres != baseline_fot.xres:
        expected_silent_xres, _ = build_patch.apply_xres_silent_pack(baseline_fot.xres)
        if patched_img.xres == expected_silent_xres:
            direct_silent_res = _verify_xres_silent_pack_against_baseline(
                baseline_fot.xres, patched_img.xres
            )
            direct_silent_res["mode"] = "direct-patched-fot-auto"
        else:
            raise AssertionError("补丁镜像修改了 XRES.bin（既非原厂 XRES，也不匹配合法 --xres-silent-pack 产物）")

    # 洞位合规：未分配给当前 Profile 的洞位（以及 R1 零初始化镜像）必须 100% 全零。
    allowed_caves = set(profile.required_caves)
    untouched_caves = 0
    for cave in MANIFEST.code_caves:
        window = patched_img.xcod[cave.xcod_start : cave.xcod_end + 1]
        nonzero = sum(1 for b in window if b != 0)
        if cave.id not in allowed_caves or cave.id == "R1":
            assert nonzero == 0, f"洞位越界：{cave.id} 必须保持全零，但存在 {nonzero} B 非零"
            if cave.id not in allowed_caves:
                untouched_caves += 1

    is_full = profile.v2_profile_id >= 2
    is_debug = profile.v2_profile_id == 3

    # 额外显式断言：v2-lite 与 v2-full 严禁污染 C7/C10/C15 且零链接 EP0 追踪钩子
    if not is_debug:
        for dbg_cave_id in ("C7", "C10", "C15"):
            cave = MANIFEST.cave_by_id(dbg_cave_id)
            assert cave is not None
            assert all(b == 0 for b in patched_img.xcod[cave.xcod_start : cave.xcod_end + 1]), (
                f"{profile.profile_id} 中 {dbg_cave_id} 必须 100% 全零"
            )
        assert patched_img.xcod[0x00DA08:0x00DA0C] == bytes.fromhex("03453402"), (
            f"{profile.profile_id} 不得修改 EP0 GET 钩子位点 0x00DA08"
        )
        assert patched_img.xcod[0x00DCE4:0x00DCE8] == bytes.fromhex("83576402"), (
            f"{profile.profile_id} 不得修改 EP0 SET 钩子位点 0x00DCE4"
        )

    # Case U-01: Module A UAC1 FU2（v2-debug 同时验证未武装 0 日志与武装 0xC1..0xC4/0xCE 全矩阵）
    patched_desc, patched_parsed = _assert_uac_fu2_descriptor(patched_img.xcod)
    ep0_res = _verify_uac_ep0_on_xcod(patched_img.xcod, is_debug=is_debug)
    # Case U-02: Module B 零磨损 + HID 扩展
    u02_res = _case_u02_module_b_hid_and_flash(patched_img.xcod, is_full, profile.v2_profile_id)
    # Case U-03: R0/R1 动态休眠、LED 与冷启 NVRAM
    u03_res = _case_u03_sleep_led_nvram(patched_img.xcod, is_full)
    # Case U-04: Guard v2 + GAIA F31
    u04_res = _case_u04_guard_v2_and_gaia_f31(patched_img.xcod, is_full, profile.v2_profile_id)
    # Case U-05: Module D 250 ms + .hook_01b6ca 关中断 + RAM sw_reset_kick(4) + power_on_check_do 正负对抗
    u05_res = _case_u05_module_d_ota_disc_guard(
        patched_img.xcod, baseline_fot.xcod, baseline_fot.info_block
    )
    # Case U-06: v2.1 (0x3B/0x3C/0x3D) + v2-debug (0x3E)
    u06_res = _case_u06_v21_and_debug(patched_img.xcod, is_debug) if is_full else {"skipped_for_lite": True}
    # Case U-07: 全边界、对抗性与 SP/s0..s11 不变量矩阵
    u07_res = _case_u07_adversarial_boundary_matrix(
        patched_img.xcod, is_full, is_debug, profile.v2_profile_id
    )
    # Case U-09: 切模式防杂音软静音抑制 + PROMPT_MUTE 跳过空等 + BLE F23 USB RAM 保活
    u09_res = _case_u09_pop_guard_and_ble_keepalive(
        patched_img.xcod, baseline_fot.xcod, is_full
    )
    # Case U-RT: 1,674 块双槽往返 + XRES 静音包校验
    urt_res = _case_urt_dual_slot_roundtrip(
        baseline_fot.raw,
        patched_raw,
        silent_path=silent_path,
        direct_silent_res=direct_silent_res,
    )

    diff_cnt, diff_spans = fot_tool.diff_spans(baseline_fot.xcod, patched_img.xcod)
    return {
        "profile": profile.profile_id,
        "v2_profile_id": profile.v2_profile_id,
        "patched_sha256": patched_img.fot_sha256,
        "xcod_diff_bytes": diff_cnt,
        "xcod_diff_span_count": len(diff_spans),
        "untouched_caves_verified": untouched_caves,
        "desc_len": len(patched_desc),
        "ac_len": patched_parsed["ac_header"]["wTotalLength"],
        **ep0_res,
        "u02": u02_res,
        "u03": u03_res,
        "u04": u04_res,
        "u05": u05_res,
        "u06": u06_res,
        "u07": u07_res,
        "u09": u09_res,
        "urt": urt_res,
    }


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

    patched_desc, patched_parsed = _assert_uac_fu2_descriptor(patched_xcod)
    ep0_res = _verify_uac_ep0_on_xcod(xcod)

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
        **ep0_res,
    }


def _rbj_biquad_fw_order(
    freq_hz: float,
    q: float,
    gain_db: float,
    type_internal: int,
    fs: float = 48000.0,
) -> tuple[float, float, float, float, float]:
    """独立 Python RBJ 双二阶公式，输出对齐固件 0x10026178 词序 (b0, b2, -b1, a1, -a2)。"""
    if type_internal == 0xFF:
        return (1.0, 0.0, 0.0, 0.0, 0.0)
    a = 10.0 ** (gain_db / 40.0)
    w0 = 2.0 * math.pi * freq_hz / fs
    cw = math.cos(w0)
    sw = math.sin(w0)
    alpha = sw / (2.0 * q)
    if type_internal == 0:  # Peaking
        b0, b1, b2 = 1.0 + alpha * a, -2.0 * cw, 1.0 - alpha * a
        a0, a1, a2 = 1.0 + alpha / a, -2.0 * cw, 1.0 - alpha / a
    elif type_internal == 1:  # LowPass
        b0, b1, b2 = (1.0 - cw) / 2.0, 1.0 - cw, (1.0 - cw) / 2.0
        a0, a1, a2 = 1.0 + alpha, -2.0 * cw, 1.0 - alpha
    elif type_internal == 2:  # HighPass
        b0, b1, b2 = (1.0 + cw) / 2.0, -(1.0 + cw), (1.0 + cw) / 2.0
        a0, a1, a2 = 1.0 + alpha, -2.0 * cw, 1.0 - alpha
    elif type_internal == 3:  # LowShelf
        s = 2.0 * math.sqrt(a) * alpha
        b0 = a * ((a + 1.0) - (a - 1.0) * cw + s)
        b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cw)
        b2 = a * ((a + 1.0) - (a - 1.0) * cw - s)
        a0 = (a + 1.0) + (a - 1.0) * cw + s
        a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cw)
        a2 = (a + 1.0) + (a - 1.0) * cw - s
    elif type_internal == 4:  # HighShelf
        s = 2.0 * math.sqrt(a) * alpha
        b0 = a * ((a + 1.0) + (a - 1.0) * cw + s)
        b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cw)
        b2 = a * ((a + 1.0) + (a - 1.0) * cw - s)
        a0 = (a + 1.0) - (a - 1.0) * cw + s
        a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cw)
        a2 = (a + 1.0) - (a - 1.0) * cw - s
    else:
        raise ValueError(f"未知内部滤波类型：{type_internal}")
    return (b0 / a0, b2 / a0, -(a1 / a0), b1 / a0, -(a2 / a0))


def _assert_biquad_stable(fw_words: tuple[int, int, int, int, int], label: str) -> None:
    """校验固件 Q5.27 Biquad (b0, b2, -a1, b1, -a2) 满足 Schur-Cohn 极点稳定条件：|a2| < 1 且 |a1| < 1 + a2。"""
    scale = float(1 << 27)
    a1 = -fw_words[2] / scale
    a2 = -fw_words[4] / scale
    assert abs(a2) < 1.0 and abs(a1) < 1.0 + a2, (
        f"IIR 极点不稳定 [{label}]: a1={a1:.6f}, a2={a2:.6f}, words={[hex(w & 0xFFFFFFFF) for w in fw_words]}"
    )


def _fw_biquad_mag_db(fw_words: tuple[int, int, int, int, int], freq: float, fs: float = 48000.0) -> float:
    """按固件 0x10026178 词序 (b0, b2, -a1, b1, -a2) 计算单段 Q5.27 Biquad 在 freq Hz 的幅频响应 (dB)。"""
    scale = float(1 << 27)
    b0 = fw_words[0] / scale
    b2 = fw_words[1] / scale
    a1 = -fw_words[2] / scale
    b1 = fw_words[3] / scale
    a2 = -fw_words[4] / scale
    w = 2.0 * math.pi * freq / fs
    z1 = cmath.exp(-1j * w)
    z2 = z1 * z1
    h = (b0 + b1 * z1 + b2 * z2) / (1.0 + a1 * z1 + a2 * z2)
    return 20.0 * math.log10(max(abs(h), 1e-12))


def check_7_peq_18band_end_to_end(xcod_125: bytes, fot_125: bytes) -> dict:
    """Check 7：对称 18 段硬件 PEQ 全边界笛卡尔积与双盲对抗验证。"""
    base_img = fot_tool.parse_fot(fot_125)
    base_xres_entries = {e.name: e for e in fot_tool.parse_xres(base_img.xres)}
    hifi4_sram_entry = base_xres_entries["hifi4_sram.bin"]
    hifi4_iram_entry = base_xres_entries["hifi4_iram.bin"]
    base_hifi4_sram_sha = fot_tool.sha256_hex(
        base_img.xres[hifi4_sram_entry.offset : hifi4_sram_entry.offset + hifi4_sram_entry.size]
    )
    base_hifi4_iram_sha = fot_tool.sha256_hex(
        base_img.xres[hifi4_iram_entry.offset : hifi4_iram_entry.offset + hifi4_iram_entry.size]
    )
    stock_flat_70b = xcod_125[0x93088 : 0x93088 + 70]
    stock_code_25198 = xcod_125[0x004598 : 0x004906]
    stock_spp_25508 = xcod_125[0x004908 : 0x004CCE]

    built: dict[str, tuple[fot_tool.FotImage, dict]] = {}
    for pname in ("v2-lite", "v2-full", "v2-debug"):
        prof = build_patch.load_profile(DEFAULT_PROFILES_DIR / f"{pname}.toml", MANIFEST)
        patched_bytes, audit = build_patch.build_patched_fot(prof, fot_125, MANIFEST)
        built[pname] = (fot_tool.parse_fot(patched_bytes), audit)

    # 1) 全镜像不变区与三档位物理隔离核验
    lite_img = built["v2-lite"][0]
    full_img = built["v2-full"][0]
    for cid in ("R2", "C16", "C17", "C7", "C10", "C15"):
        cave = MANIFEST.cave_by_id(cid)
        assert cave is not None
        assert lite_img.xcod[cave.xcod_start : cave.xcod_end + 1] == b"\x00" * cave.size_bytes, (
            f"v2-lite 不得触碰洞位 {cid}"
        )
    for cid in ("C7", "C10", "C15"):
        cave = MANIFEST.cave_by_id(cid)
        assert cave is not None
        assert full_img.xcod[cave.xcod_start : cave.xcod_end + 1] == b"\x00" * cave.size_bytes, (
            f"v2-full 必须保持调试洞位 {cid} 100% 全零"
        )
    for aid in (
        "hid09_get_18band",
        "hid09_set_18band",
        "hid09_trigger_18band",
        "peq_18band_s11_hi",
        "peq_18band_s11_lo",
        "peq_18band_biquad_safe",
        "peq_18band_boot_load",
        "gaia_f5_0a05_18band",
        "gaia_f5_0a06_18band",
    ):
        anc = MANIFEST.anchor_by_id(aid)
        assert anc is not None
        assert (
            lite_img.xcod[anc.xcod_offset : anc.xcod_offset + anc.length_bytes]
            == anc.stock_bytes
        ), f"v2-lite 不得改动 18 段 PEQ 锚点 {aid}"

    # 校验 v2-lite 绝不上报 18 段 PEQ 能力（HID 0x26 无回复，F31 0x07 无回复，F5 0x0A05 page=1 仍仅回 60 B 原厂表）
    emu_lite = RV32Emulator(lite_img.xcod)
    emu_lite.write_u(0x40428, 1, 1)
    emu_lite.write_u(0x14281, 14, 1)
    emu_lite.u.mem_write(0x24FF0, xcod_125[0x930D0 : 0x930D0 + 60])
    emu_lite.custom_hooks[FLASH + 0x0E46E] = lambda e, _a: (
        e.hid_replies.append(bytes(e.u.mem_read(e.u.reg_read(A0), e.u.reg_read(A1)))),
        e.ret(0),
        True,
    )[2]
    emu_lite.custom_hooks[FLASH + 0x58EB4] = lambda e, _a: (
        e.ble_notifications.append(bytes(e.u.mem_read(e.u.reg_read(A1), e.u.reg_read(A2)))),
        e.ret(0),
        True,
    )[2]
    emu_lite.custom_hooks[0x2B0D8] = lambda e, _a: (e.ret(1), True)[1]
    emu_lite.u.mem_write(0x64000, bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x01, 0x01]).ljust(64, b"\x00"))
    emu_lite.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
    assert emu_lite.hid_replies == [], "v2-lite 不得响应 HID 0x26 page=1"
    emu_lite.u.mem_write(0x38004, bytes([0x00, 0x1D, 0x3E, 0x07]))
    emu_lite.run(FLASH + 0x28176, stop=DONE, args=(0x38004, 4, 1), seed_sentinels=True)
    assert emu_lite.ble_notifications == [], "v2-lite 不得响应 F31 op 0x07"
    emu_lite.u.mem_write(0x38004, bytes([0x00, 0x1D, 0x0A, 0x05, 0x01]))
    emu_lite.run(FLASH + 0x28176, stop=DONE, args=(0x38004, 5, 1), seed_sentinels=True)
    assert len(emu_lite.ble_notifications) == 1 and len(emu_lite.ble_notifications[0]) == 64

    # 校验全部 3 档：hifi4_sram/iram、boot_loader/header/region_table、ACM8625S 分频表与 lock_code_fota 零非法改动
    c3_cave = MANIFEST.cave_by_id("C3")
    assert c3_cave is not None
    allowed_fota_offs = set(range(c3_cave.xcod_start, c3_cave.xcod_end + 1))
    for aid in ("ota_wdt_delay_250ms", "ota_wdt_hard_reset", "ota_disc_guard"):
        anc = MANIFEST.anchor_by_id(aid)
        assert anc is not None
        allowed_fota_offs.update(range(anc.xcod_offset, anc.xcod_offset + anc.length_bytes))

    for pname, (pimg, _audit) in built.items():
        assert pimg.boot_loader == base_img.boot_loader, f"{pname} 意外修改 boot_loader"
        assert pimg.boot_header == base_img.boot_header, f"{pname} 意外修改 boot_header"
        assert pimg.info_block == base_img.info_block, f"{pname} 意外修改 info_block"
        sram_sha = fot_tool.sha256_hex(
            pimg.xres[hifi4_sram_entry.offset : hifi4_sram_entry.offset + hifi4_sram_entry.size]
        )
        iram_sha = fot_tool.sha256_hex(
            pimg.xres[hifi4_iram_entry.offset : hifi4_iram_entry.offset + hifi4_iram_entry.size]
        )
        assert sram_sha == base_hifi4_sram_sha, f"{pname} 意外修改了 hifi4_sram.bin"
        assert iram_sha == base_hifi4_iram_sha, f"{pname} 意外修改了 hifi4_iram.bin"
        for tbl_off in (0x08ECCC, 0x08FB38, 0x0909A4, 0x091810):
            # 前 3,689 B（全部 P04 混音、P06..P09 30 段二分频 biquad 与 DRC/AGL）必须 100% 零改动；
            # 仅允许表末单字节 P00:04 由原厂 0x03 (Play) 改为 0x0E (MUTE|Hi-Z) 消除提前解静音。
            end_off = tbl_off + 2 * ACM_INIT_TABLE_PAIRS - 1
            assert pimg.xcod[tbl_off:end_off] == xcod_125[tbl_off:end_off], (
                f"{pname} 意外修改了 ACM8625S 分频表主体 @ {tbl_off:#x}"
            )
            assert pimg.xcod[end_off - 1] == 0x04 and pimg.xcod[end_off] == 0x0E, (
                f"{pname} 表末 P00:04 应为 0x0E，实际为 ({pimg.xcod[end_off - 1]:#x}, {pimg.xcod[end_off]:#x})"
            )
        for off in range(0x01B200, 0x01BC00):
            if off not in allowed_fota_offs:
                assert pimg.xcod[off] == xcod_125[off], (
                    f"{pname} 非法修改了 lock_code_fota 区间 @ {off:#x}"
                )

    # 2..5) 对 v2-full 与 v2-debug 两档执行全量笛卡尔积边界、极端声学参数、Off 证明、Page 8 故障矩阵与 ABI 守恒
    total_abi_calls = emu_lite.abi_checked_calls
    total_boundary_cases = 0

    for pname in ("v2-full", "v2-debug"):
        xcod = built[pname][0].xcod
        emu = RV32Emulator(xcod)
        nvram_store: dict[int, bytes] = {}
        ipc_captures: list[tuple[int, int, int, int, bytes]] = []
        eq_apply_calls: list[int] = []

        def on_hid_send(e: RV32Emulator, _a: int) -> bool:
            e.hid_replies.append(bytes(e.u.mem_read(e.u.reg_read(A0), e.u.reg_read(A1))))
            e.ret(0)
            return True

        def on_ble_send(e: RV32Emulator, _a: int) -> bool:
            e.ble_notifications.append(bytes(e.u.mem_read(e.u.reg_read(A1), e.u.reg_read(A2))))
            e.ret(0)
            return True

        def on_cm_read(e: RV32Emulator, _a: int) -> bool:
            dst, key, sz = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
            raw_b = nvram_store.get(key, b"\xFF" * sz)
            e.u.mem_write(dst, raw_b[:sz].ljust(sz, b"\xFF"))
            e.record("cm_read", key, sz)
            e.ret(0)
            return True

        def on_cm_write(e: RV32Emulator, _a: int) -> bool:
            src, key, sz = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
            nvram_store[key] = bytes(e.u.mem_read(src, sz))
            e.record("cm_write", key, sz)
            e.ret(0)
            return True

        def on_cm_sync(e: RV32Emulator, _a: int) -> bool:
            e.record("cm_sync")
            e.ret(0)
            return True

        def on_send_ipc(e: RV32Emulator, _a: int) -> bool:
            buf, bands, ch, sub = (
                e.u.reg_read(A0),
                e.u.reg_read(A1),
                e.u.reg_read(A2),
                e.u.reg_read(A3),
            )
            ipc_captures.append((buf, bands, ch, sub, bytes(e.u.mem_read(buf, 4 + bands * 20))))
            e.ret(0)
            return True

        def on_eq_apply(e: RV32Emulator, _a: int) -> bool:
            eq_apply_calls.append(e.u.reg_read(A0) & 0xFF)
            e.ret(0)
            return True

        emu.custom_hooks[FLASH + 0x0E46E] = on_hid_send
        emu.custom_hooks[FLASH + 0x58EB4] = on_ble_send
        emu.custom_hooks[0x2B0D8] = lambda e, _a: (e.ret(1), True)[1]
        emu.custom_hooks[FLASH + 0x30868] = on_cm_read
        emu.custom_hooks[FLASH + 0x308CA] = on_cm_write
        emu.custom_hooks[FLASH + 0x307B8] = on_cm_sync
        emu.custom_hooks[FLASH + 0x23166] = on_send_ipc
        emu.custom_hooks[FLASH + 0x215C0] = on_eq_apply
        emu.custom_hooks[FLASH + 0x5D9BE] = lambda e, _a: (e.ret(2), True)[1]

        emu.write_u(0x40428, 1, 1)
        emu.write_u(0x14281, 14, 1)
        emu.write_u(0x4E53E, 0, 1)  # 48 kHz
        emu.write_u(0x4E53B, 1, 1)  # LDAC=1
        emu.u.mem_write(0x24FF0, xcod_125[0x930D0 : 0x930D0 + 60])
        emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg()))

        def send_hid(pkt: bytes, xfer_len: int = 64) -> tuple[bytes | None, list[int]]:
            emu.hid_replies.clear()
            emu.messages.clear()
            emu.u.mem_write(0x64000, pkt.ljust(64, b"\x00")[: max(64, xfer_len)])
            emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, xfer_len), seed_sentinels=True)
            return (emu.hid_replies[-1] if emu.hid_replies else None), list(emu.messages)

        def send_gaia(pdu: bytes, transport: int = 1, pdu_len: int | None = None) -> list[bytes]:
            emu.ble_notifications.clear()
            emu.u.mem_write(0x38004, b"\x00" * max(256, len(pdu)))
            emu.u.mem_write(0x38004, pdu)
            eff_len = len(pdu) if pdu_len is None else pdu_len
            emu.run(FLASH + 0x28176, stop=DONE, args=(0x38004, eff_len, transport), seed_sentinels=True)
            return list(emu.ble_notifications)

        def make_hid09_set(
            band: int, freq_hz: int, q_float: float, gain_db: float, filter_hid: int, apply_now: int = 0, payload_len: int = 0x0B
        ) -> bytes:
            q_q88 = int(round(q_float * 256.0))
            g_q88 = int(round(gain_db * 256.0))
            return (
                bytes([HID_REPORT_ID, HID_OP_WRITE, 0x09, payload_len, 0x00, band, apply_now, 0x00])
                + struct.pack("<HhhB", freq_hz, q_q88, g_q88, filter_hid)
            )

        # (A) 全新空白闪存冷启回退 0x10093088 且 0 写盘 + ABI 守恒
        emu.calls.clear()
        emu.run(FLASH + 0x27642, stop=DONE, seed_sentinels=True)
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls
        assert bytes(emu.u.mem_read(0x17FB8, 70)) == stock_flat_70b
        assert emu.read_u(0x17FB4, 4) == 0x00014550
        assert emu.read_u(0x17FFF, 1) == fot_tool.crc8_smbus(bytes(emu.u.mem_read(0x17FB4, 75)))

        # (B) USB HID 0x09 全边界笛卡尔积 + 畸形/截短/超长帧压测
        emu.calls.clear()
        # 合法段集合：覆盖 0, 1, 7, 8, 9, 16, 17 与全部 6 种滤波器 0..5 与 apply_now ∈ {0, 1}
        for band in (0, 1, 7, 8, 9, 16, 17):
            for app in (0, 1):
                f_hid = (band + app) % 6
                freq = 60 + band * 110
                q_val = 0.75 + (band % 4) * 0.5
                g_db = -6.0 + (band % 7) * 2.0
                reply, msgs = send_hid(make_hid09_set(band, freq, q_val, g_db, f_hid, app))
                assert reply is None
                expect_trig = (band in (7, 17)) or (app == 1)
                assert msgs == ([0x794] if expect_trig else []), f"band={band} app={app} msgs={msgs}"
                r_get, g_msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x09, 0x02, 0x00, band]))
                assert not g_msgs and r_get is not None
                assert r_get[:6] == bytes([0x4B, 0x80, 0x09, 0x0B, 0x00, band])
                rb_freq, rb_q88, rb_g88, rb_filt = struct.unpack_from("<HhhB", r_get, 8)
                assert rb_freq == freq and rb_filt == f_hid
                assert abs(rb_q88 / 256.0 - q_val) <= 0.02
                assert abs(rb_g88 / 256.0 - g_db) <= 0.04
                total_boundary_cases += 1
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls

        # 全量非法 USB HID 0x09 笛卡尔积：band 越界、apply_now 越界、filter 越界、截短/超长帧
        snap_base = bytes(emu.u.mem_read(0x24FF0, 60))
        snap_ext = bytes(emu.u.mem_read(0x17FB4, 76))
        emu.calls.clear()
        for bad_band in (18, 19, 127, 128, 255):
            r_g, m_g = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x09, 0x02, 0x00, bad_band]))
            assert r_g is None and not m_g
            r_s, m_s = send_hid(make_hid09_set(bad_band, 1000, 1.0, 0.0, 2, 1))
            assert r_s is None and not m_s
            total_boundary_cases += 2
        for bad_app in (2, 0xFF):
            r_s, m_s = send_hid(make_hid09_set(8, 1000, 1.0, 0.0, 2, bad_app))
            assert r_s is None and not m_s
            total_boundary_cases += 1
        for bad_flt in (6, 0xFF):
            r_s, m_s = send_hid(make_hid09_set(8, 1000, 1.0, 0.0, bad_flt, 1))
            assert r_s is None and not m_s
            total_boundary_cases += 1
        # 非 Off 滤波器 (1..5) 注入 freq == 0 或 q == 0 必须拒收且零内存污染
        for active_flt in (1, 2, 3, 4, 5):
            for bad_band_idx in (0, 8, 17):
                r_zf, m_zf = send_hid(make_hid09_set(bad_band_idx, 0, 1.0, 3.0, active_flt, 1))
                r_zq, m_zq = send_hid(make_hid09_set(bad_band_idx, 1000, 0.0, 3.0, active_flt, 1))
                assert r_zf is None and not m_zf and r_zq is None and not m_zq
                total_boundary_cases += 2
        for trunc_len in (0, 1, 3, 5, 10):
            # 截短 USB 传输长度 s2 与截短包内 LEN 字段 in[3] 双向覆盖
            r_t1, m_t1 = send_hid(make_hid09_set(8, 1000, 1.0, 0.0, 2, 1), xfer_len=trunc_len)
            assert r_t1 is None and not m_t1
            r_t2, m_t2 = send_hid(make_hid09_set(8, 1000, 1.0, 0.0, 2, 1, payload_len=trunc_len))
            assert r_t2 is None and not m_t2
            if trunc_len < 6:
                r_tg, m_tg = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x09, 0x02, 0x00, 8]), xfer_len=trunc_len)
                assert r_tg is None and not m_tg
            total_boundary_cases += 2
        # GET 截短/超长 in[3] 与 SET 超长 in[3]=12 / xfer_len=65
        for bad_get_len in (0, 1, 3):
            r_g, m_g = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x09, bad_get_len, 0x00, 8]))
            assert r_g is None and not m_g
        r_ov1, m_ov1 = send_hid(make_hid09_set(8, 1000, 1.0, 0.0, 2, 1, payload_len=12))
        r_ov2, m_ov2 = send_hid(make_hid09_set(8, 1000, 1.0, 0.0, 2, 1), xfer_len=65)
        assert r_ov1 is None and not m_ov1 and r_ov2 is None and not m_ov2
        assert bytes(emu.u.mem_read(0x24FF0, 60)) == snap_base, "非法 HID 0x09 污染了 0x24FF0"
        assert bytes(emu.u.mem_read(0x17FB4, 76)) == snap_ext, "非法 HID 0x09 污染了 R2"
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls

        # (C) BLE GAIA F5 0x0A05 / 0x0A06 全边界 + 18 段批写 + Guard v2 背景态 + F31 op 0x10
        emu.calls.clear()
        eq_apply_calls.clear()

        # 多段批写 start=0, end=17 (134 B, Classic RFCOMM 场景) 覆盖全部 5 种滤波类型与极端参数
        extreme_curve_18 = [
            (20, 0.75, -18.0, 3),    # b0: 20 Hz LowShelf -18 dB
            (60, 0.10, 12.0, 0),     # b1: 60 Hz Peaking Q=0.10 +12 dB
            (125, 16.0, -6.0, 0),    # b2: 125 Hz Peaking Q=16.0 -6 dB
            (250, 1.0, 0.0, 0),      # b3: 0.0 dB flat
            (500, 1.4, 3.0, 0),      # b4
            (1000, 0.75, -3.5, 1),   # b5: LowPass
            (2500, 0.75, 0.0, 2),    # b6: HighPass
            (20000, 0.75, 6.0, 4),   # b7: 20 kHz HighShelf +6 dB
            (20, 0.75, 4.0, 3),      # b8 (R2[0]): 20 Hz LowShelf
            (62, 1.0, 4.5, 0),       # b9 (R2[1]): 62 Hz Peaking +4.5 dB
            (95, 16.0, -12.0, 0),    # b10: Q=16.0 -12 dB
            (155, 2.2, -3.0, 0),     # b11: 155 Hz -3.0 dB
            (220, 0.10, 2.0, 0),     # b12: Q=0.10
            (350, 1.3, 0.0, 0),      # b13: 0.0 dB
            (1000, 0.75, 0.0, 1),    # b14: LowPass
            (1800, 0.75, 0.0, 2),    # b15: HighPass
            (4500, 1.25, 2.5, 0),    # b16: +2.5 dB
            (20000, 0.75, -18.0, 4), # b17 (R2[9]): 20 kHz HighShelf -18 dB
        ]
        pregain_60 = -360  # -6.0 dB
        batch_bands = b"".join(
            struct.pack(">HHBh", f, min(65535, int(round(q * 4096.0))), t, int(round(g * 60.0)))
            for f, q, g, t in extreme_curve_18
        )
        batch_pdu = bytes([0x00, 0x1D, 0x0A, 0x06, 0, 17]) + struct.pack(">h", pregain_60) + batch_bands
        assert len(batch_pdu) == 134
        assert send_gaia(batch_pdu, transport=0) == []
        assert eq_apply_calls == [0x3F]
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls

        # 单段逐帧写 BLE RX (15 B <= 20 B)，验证 pregain=-32768 (0x8000), -7680 (-128 dB), -1 (0xFFFF), 0 与 apply_now=0/1
        eq_apply_calls.clear()
        b9_7b = struct.pack(">HHBh", 62, 4096, 0, int(round(4.5 * 60)))
        for pg_ok in (-32768, -7680, -1, 0, pregain_60):
            assert send_gaia(bytes([0x00, 0x1D, 0x0A, 0x06, 9, 9]) + struct.pack(">h", pg_ok) + b9_7b) == []
            assert bytes(emu.u.mem_read(0x24FF2, 2)) == struct.pack(">h", pg_ok)
            total_boundary_cases += 1
        assert eq_apply_calls == [], "b=9 且 apply_now=0 不得提前触发 eq_apply"
        assert send_gaia(bytes([0x00, 0x1D, 0x0A, 0x06, 9, 9]) + struct.pack(">h", pregain_60) + b9_7b + bytes([1])) == []
        assert eq_apply_calls == [0x3F]
        b17_7b = struct.pack(">HHBh", 20000, int(round(0.75 * 4096.0)), 4, int(round(-18.0 * 60.0)))
        assert send_gaia(bytes([0x00, 0x1D, 0x0A, 0x06, 17, 17]) + struct.pack(">h", pregain_60) + b17_7b) == []
        assert eq_apply_calls == [0x3F, 0x3F]

        # F5 0x0A05 全边界：len ∈ {3, 4, 5, 6}，page ∈ {0, 1, 2, 0xFF}
        assert send_gaia(bytes([0x00, 0x1D, 0x0A, 0x05]), pdu_len=3) == [bytes([0x00, 0x1D, 0x0B, 0x85, 0x05])]
        r_p0_a = send_gaia(bytes([0x00, 0x1D, 0x0A, 0x05]))
        r_p0_b = send_gaia(bytes([0x00, 0x1D, 0x0A, 0x05, 0x00]))
        assert len(r_p0_a) == 1 and len(r_p0_a[0]) == 64 and r_p0_a == r_p0_b
        assert r_p0_a[0][:8] == bytes([0x00, 0x1D, 0x0B, 0x05, 0x00, 0x07]) + struct.pack(">h", pregain_60)
        r_p1 = send_gaia(bytes([0x00, 0x1D, 0x0A, 0x05, 0x01]))
        assert len(r_p1) == 1 and len(r_p1[0]) == 78
        assert r_p1[0][:8] == bytes([0x00, 0x1D, 0x0B, 0x05, 0x08, 0x11]) + struct.pack(">h", pregain_60)
        assert r_p1[0][8:78] == bytes(emu.u.mem_read(0x17FB8, 70))
        for bad_05 in (
            bytes([0x00, 0x1D, 0x0A, 0x05, 0x02]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0xFF]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0x00, 0x00]),  # len=6
        ):
            assert send_gaia(bad_05) == [bytes([0x00, 0x1D, 0x0B, 0x85, 0x05])]
            total_boundary_cases += 1

        # F5 0x0A06 全量负向压测（0 RAM 污染，0 Flash 写）
        snap_base2 = bytes(emu.u.mem_read(0x24FF0, 60))
        snap_ext2 = bytes(emu.u.mem_read(0x17FB4, 76))
        emu.calls.clear()
        bad_f5_cases = [
            bytes([0x00, 0x1D, 0x0A, 0x06, 5, 3]) + struct.pack(">h", 0) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 17, 18]) + struct.pack(">h", 0) + b9_7b + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 18, 18]) + struct.pack(">h", 0) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 1) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 720) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0x7FFF) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + struct.pack(">HHBh", 1000, 4096, 5, 0),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + struct.pack(">HHBh", 1000, 4096, 0xFE, 0),
            # 非 Off 类型注入 q == 0 或 freq == 0（含多段批写中第 2 段坏值）必须整帧拒收、零 RAM 污染
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + struct.pack(">HHBh", 1000, 0, 0, 360),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + struct.pack(">HHBh", 1000, 0, 1, 0),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + struct.pack(">HHBh", 0, 4096, 0, 360),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + struct.pack(">HHBh", 0, 4096, 4, -180),
            bytes([0x00, 0x1D, 0x0A, 0x06, 7, 8]) + struct.pack(">h", 0) + b9_7b + struct.pack(">HHBh", 1000, 0, 2, 0),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + b9_7b + bytes([2]),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + b9_7b + bytes([0xFF]),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + b9_7b[:6],        # 少 1 B
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + b9_7b + b"\x00\x00",  # 多 2 B
            bytes([0x00, 0x1D, 0x0A, 0x06]),  # 仅 4 B 头
            bytes([0x00, 0x1D, 0x0A, 0x06, 0x00]),  # 5 B 短帧
        ]
        for bad_f5 in bad_f5_cases:
            oob_reads: list[tuple[int, int]] = []
            h_oob = None
            if len(bad_f5) < 15:
                h_oob = emu.u.hook_add(
                    UC_HOOK_MEM_READ,
                    lambda _uc, _acc, addr, size, _u: oob_reads.append((addr, size)),
                    begin=0x38004 + len(bad_f5),
                    end=0x38004 + 15,
                )
            try:
                assert send_gaia(bad_f5) == [bytes([0x00, 0x1D, 0x0B, 0x86, 0x05])], (
                    f"非法 F5 0x0A06 未返错：{bad_f5.hex()}"
                )
            finally:
                if h_oob is not None:
                    emu.u.hook_del(h_oob)
            assert oob_reads == [], f"F5 0x0A06 短帧 (len={len(bad_f5)}) 发生越界读：{oob_reads}"
            total_boundary_cases += 1
        assert bytes(emu.u.mem_read(0x24FF0, 60)) == snap_base2
        assert bytes(emu.u.mem_read(0x17FB4, 76)) == snap_ext2
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls

        # Guard v2 背景态（AUX）完整校验
        def resume_pop_ret(val: int):
            def _h(e: RV32Emulator, _a: int) -> bool:
                if e.frames:
                    e.frames.pop()
                e.ret(val)
                return True
            return _h

        emu.custom_hooks[FLASH + 0x590C0] = resume_pop_ret(0)
        emu.write_u(0x14280, 0x10, 1)  # TX handle = 0x10
        emu.write_u(0x14284, 0x12, 1)  # RX handle = 0x12
        emu.write_u(0x4E4C0, 7, 1)
        emu.write_u(0x4E557, 2, 1)

        def att_check(pdu: bytes) -> int:
            emu.u.mem_write(0x64100, pdu)
            return emu.run(FLASH + 0x590BC, stop=DONE, args=(1, 0x12, 0, 0, 0x64100, len(pdu)), seed_sentinels=True)

        for ok_pdu in (
            bytes([0x00, 0x1D, 0x00, 0x01]),
            bytes([0x00, 0x1D, 0x00, 0x04]),
            bytes([0x00, 0x1D, 0x00, 0x05]),
            bytes([0x00, 0x1D, 0x0A, 0x05]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0x00]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0x01]),
            bytes([0x00, 0x1D, 0x0A, 0x06, 0, 0]) + struct.pack(">h", 0) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 17, 17]) + struct.pack(">h", 0) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 17, 17]) + struct.pack(">h", 0) + b9_7b + bytes([1]),
            bytes([0x00, 0x1D, 0x3E, 0x10]),
        ):
            assert att_check(ok_pdu) == 0, f"Guard v2 应放行：{ok_pdu.hex()}"
            total_boundary_cases += 1
        for deny_pdu in (
            bytes([0x00, 0x1D, 0x00, 0x00]),
            bytes([0x00, 0x1D, 0x00, 0x02]),
            bytes([0x00, 0x1D, 0x00, 0x03]),
            bytes([0x00, 0x1D, 0x00, 0x06]),
            bytes([0x00, 0x1D, 0x00, 0x07]),
            bytes([0x00, 0x1D, 0x00, 0x01, 0x00]),
            bytes([0x00, 0x1D, 0x00, 0x04, 0x00]),
            bytes([0x00, 0x1D, 0x00, 0x05, 0x00]),
            bytes([0x00, 0x1D, 0x0A]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0x02]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0xFF]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0x00, 0x00]),
            bytes([0x00, 0x1D, 0x0A, 0x06, 18, 18]) + struct.pack(">h", 0) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 0, 1]) + struct.pack(">h", 0) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + b9_7b[:6],
            bytes([0x00, 0x1D, 0x3E, 0x0C, 0x01]),
            bytes([0x00, 0x1D, 0x3E, 0x0D, 0x01]),
            bytes([0x00, 0x1D, 0x3E, 0x0E]),
            bytes([0x00, 0x1D, 0x3E, 0x11]),
        ):
            assert att_check(deny_pdu) == 8, f"Guard v2 必须拦截：{deny_pdu.hex()}"
            total_boundary_cases += 1

        # (D) 极端声学参数 18 段真 HiFi4 IPC 0xE004 Biquad 验证 + 0x25198..0x25505 / 0x25508..0x258CD 零踩踏
        ipc_captures.clear()
        emu.run(FLASH + 0x26746, stop=DONE, max_insns=8000000, seed_sentinels=True)
        assert len(ipc_captures) == 2
        assert [c[:4] for c in ipc_captures] == [(0x2502C, 18, 0, 0), (0x2502C, 18, 1, 0)]
        assert ipc_captures[0][4] == ipc_captures[1][4]
        ipc_blob = ipc_captures[0][4]
        pg_q23 = struct.unpack_from("<i", ipc_blob, 0)[0] / float(1 << 23)
        assert abs(pg_q23 - 10.0 ** (-6.0 / 20.0)) < 1e-4, f"PRE_GAIN Q9.23 偏差：{pg_q23}"
        slot_order = extreme_curve_18[8:] + extreme_curve_18[:8]
        for slot_idx, (freq, q_val, g_db, t_int) in enumerate(slot_order):
            fw_words = struct.unpack_from("<5i", ipc_blob, 4 + slot_idx * 20)
            _assert_biquad_stable(fw_words, f"{pname}/48k/slot={slot_idx}")
            fw_f = tuple(w / float(1 << 27) for w in fw_words)
            q_quant = min(65535, int(round(q_val * 4096.0))) / 4096.0
            ref_f = _rbj_biquad_fw_order(float(freq), q_quant, g_db, t_int, 48000.0)
            max_err = max(abs(a - b) for a, b in zip(fw_f, ref_f))
            assert max_err < 2e-4, f"slot={slot_idx} ({freq}Hz, Q={q_val}, {g_db}dB, t={t_int}) 偏差 {max_err}: {fw_f} vs {ref_f}"
        # 紧邻活跃 RAM 代码区 (0x25198..0x25505) 与 Classic SPP 队列 (0x25508..0x258CD) 严格 0 字节被踩
        assert bytes(emu.u.mem_read(0x25198, len(stock_code_25198))) == stock_code_25198
        assert bytes(emu.u.mem_read(0x25508, len(stock_spp_25508))) == stock_spp_25508

        # (D2) 脏 RAM 兜底护栏证明：直接注入 q==0 / freq==0 / Nyquist(>=Fs/2) / 负 freq / 非法 type 至 RAM -> v2_peq_biquad_safe 恒输出单位传递
        saved_ram_base = bytes(emu.u.mem_read(0x24FF0, 60))
        saved_ram_ext = bytes(emu.u.mem_read(0x17FB4, 76))
        dirty_ext_cases = [
            (1000, 0, 0, 360),       # slot 0: Peak q==0
            (1000, 0, 1, 0),         # slot 1: LPF q==0
            (1000, 0, 2, 0),         # slot 2: HPF q==0
            (1000, 0, 3, 360),       # slot 3: LowShelf q==0
            (1000, 0, 4, -360),      # slot 4: HighShelf q==0
            (0, 4096, 0, 360),       # slot 5: Peak freq==0
            (0, 4096, 1, 0),         # slot 6: LPF freq==0
            (24000, 4096, 0, 360),   # slot 7: 48 kHz Nyquist (f_norm == 0.5)
            (30000, 4096, 0, 360),   # slot 8: > Nyquist
            (0xFFFF, 4096, 0, 360),  # slot 9: lh 有符号负频
        ]
        emu.u.mem_write(0x17FB8, b"".join(struct.pack(">HHBh", f, q, t, g) for f, q, t, g in dirty_ext_cases))
        emu.u.mem_write(0x24FF4, struct.pack(">HHBh", 1000, 0, 0, 360) + struct.pack(">HHBh", 0, 4096, 2, 0))
        ipc_captures.clear()
        emu.run(FLASH + 0x26746, stop=DONE, max_insns=8000000, seed_sentinels=True)
        dirty_blob = ipc_captures[0][4]
        for s_idx in range(12):  # R2 全部 10 槽 + base 前 2 槽
            fw_w = struct.unpack_from("<5i", dirty_blob, 4 + s_idx * 20)
            assert fw_w == (0x08000000, 0, 0, 0, 0), f"脏 RAM 槽 {s_idx} 未被 v2_peq_biquad_safe 兜底：{fw_w}"
            _assert_biquad_stable(fw_w, f"{pname}/dirty48k/slot={s_idx}")
            total_boundary_cases += 1

        # 96 kHz (SYS+0x52 == 10)：24 kHz 合法 (< 48 kHz Nyquist) 正常计算且稳定，48 kHz (Nyquist) 兜底单位传递
        emu.write_u(0x4E53E, 10, 1)
        emu.u.mem_write(0x17FB8, struct.pack(">HHBh", 24000, 4096, 0, 360) + struct.pack(">HHBh", 48000, 4096, 0, 360))
        ipc_captures.clear()
        emu.run(FLASH + 0x26746, stop=DONE, max_insns=8000000, seed_sentinels=True)
        blob_96k = ipc_captures[0][4]
        fw_24k_96 = struct.unpack_from("<5i", blob_96k, 4)
        _assert_biquad_stable(fw_24k_96, f"{pname}/96k/24kHz")
        ref_24k_96 = _rbj_biquad_fw_order(24000.0, 1.0, 6.0, 0, 96000.0)
        assert max(abs(w / float(1 << 27) - r) for w, r in zip(fw_24k_96, ref_24k_96)) < 2e-4
        assert struct.unpack_from("<5i", blob_96k, 4 + 20) == (0x08000000, 0, 0, 0, 0)
        emu.write_u(0x4E53E, 0, 1)
        emu.u.mem_write(0x24FF0, saved_ram_base)
        emu.u.mem_write(0x17FB4, saved_ram_ext)

        # (E) NVRAM Page 8 持久 + 11 项全区域逐位故障注入矩阵（每次冷启 0 写盘 + 复算 0x10026746 恒平直且极点稳定）
        emu.calls.clear()
        for bad_op10 in (
            bytes([0x00, 0x1D, 0x3E, 0x10, 0x00]),
            bytes([0x00, 0x1D, 0x3E, 0x10, 0x01, 0x02]),
        ):
            assert send_gaia(bad_op10) == [bytes([0x00, 0x1D, 0x3F, 0x90, 0x05])]
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls

        # 故意写入脏 0x24FF0[0..1] 验证 v2_peq_save_all_sync 刷盘前防御性归一化为 {0x00, 0x07}
        emu.u.mem_write(0x24FF0, b"\x55\xAA")
        rsp_save = send_gaia(bytes([0x00, 0x1D, 0x3E, 0x10]))
        assert rsp_save == [bytes([0x00, 0x1D, 0x3F, 0x10, 0x01])]
        assert len(emu.calls.get("cm_sync", [])) == 1, f"F31 op 0x10 必须仅触发 1 次 cm_sync：{emu.calls}"
        assert 0x800 in nvram_store and len(nvram_store[0x800]) == 60
        assert nvram_store[0x800][:2] == b"\x00\x07" and bytes(emu.u.mem_read(0x24FF0, 2)) == b"\x00\x07"
        assert 0x840 in nvram_store and len(nvram_store[0x840]) == 76
        assert 0xF3 in nvram_store and nvram_store[0xF3] == bytes([0x3F])
        saved_800 = nvram_store[0x800]
        saved_840 = nvram_store[0x840]
        assert saved_840[:4] == struct.pack("<HBB", 0x4550, 1, 0)
        assert saved_840[74] == 0 and saved_840[75] == fot_tool.crc8_smbus(saved_840[:75])

        # USB HID 0x01 -> msg 0x794 (v2_msg794_guard) 刷盘一致性验证
        emu.calls.clear()
        emu.write_u(0x2BBF0, 0, 1)
        _, msgs_01 = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x01, 0x00]))
        assert msgs_01 == [0x794] and emu.read_u(0x2BBF0) == 1
        emu.calls.clear()
        emu.u.reg_write(S1, 0x4E4EC)
        emu.run(FLASH + 0x1E1E2, stop=FLASH + 0x1DF5C)
        assert emu.read_u(0x2BBF0) == 0
        assert (0x800, 60) in emu.calls.get("cm_write", []) and (0x840, 76) in emu.calls.get("cm_write", [])
        assert nvram_store[0x840] == saved_840

        # 清空 RAM 后冷启加载 -> 18 段逐字节回读一致
        emu.u.mem_write(0x24FF0, b"\x00" * 60)
        emu.u.mem_write(0x17FB4, b"\x00" * 76)
        emu.calls.clear()
        emu.run(FLASH + 0x27642, stop=DONE, seed_sentinels=True)
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls
        assert bytes(emu.u.mem_read(0x24FF0, 60)) == saved_800
        assert bytes(emu.u.mem_read(0x17FB4, 76)) == saved_840

        def _tamper(base_b: bytes, mutator) -> bytes:
            ba = bytearray(base_b)
            mutator(ba)
            return bytes(ba)

        def _tamper_re_crc(base_b: bytes, mutator) -> bytes:
            ba = bytearray(base_b)
            mutator(ba)
            ba[75] = fot_tool.crc8_smbus(bytes(ba[:75]))
            return bytes(ba)

        corrupt_matrix = [
            ("all_ff", b"\xFF" * 76),
            ("all_00", b"\x00" * 76),
            ("magic_bitflip", _tamper_re_crc(saved_840, lambda b: b.__setitem__(0, b[0] ^ 0x01))),
            ("schema_ver_bad", _tamper_re_crc(saved_840, lambda b: b.__setitem__(2, 2))),
            ("flags_nonzero", _tamper_re_crc(saved_840, lambda b: b.__setitem__(3, 0x01))),
            ("reserved_nonzero", _tamper_re_crc(saved_840, lambda b: b.__setitem__(74, 0x01))),
            ("bands_tail_bitflip", _tamper(saved_840, lambda b: b.__setitem__(73, b[73] ^ 0x01))),
            ("valid_crc_bad_type", _tamper_re_crc(saved_840, lambda b: b.__setitem__(4 + 4, 5))),
            ("valid_crc_zero_freq", _tamper_re_crc(saved_840, lambda b: (b.__setitem__(4, 0), b.__setitem__(5, 0)))),
            ("valid_crc_zero_q", _tamper_re_crc(saved_840, lambda b: (b.__setitem__(4 + 2, 0), b.__setitem__(4 + 3, 0)))),
            ("crc8_bitflip", _tamper(saved_840, lambda b: b.__setitem__(75, b[75] ^ 0x80))),
        ]
        for label, bad_nv in corrupt_matrix:
            nvram_store[0x840] = bad_nv
            emu.u.mem_write(0x17FB4, b"\xAA" * 76)
            emu.calls.clear()
            emu.run(FLASH + 0x27642, stop=DONE, seed_sentinels=True)
            assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls, f"损坏场景 {label} 意外写盘"
            assert bytes(emu.u.mem_read(0x17FB8, 70)) == stock_flat_70b, f"损坏场景 {label} 未回退平直表"
            assert emu.read_u(0x17FFF, 1) == fot_tool.crc8_smbus(bytes(emu.u.mem_read(0x17FB4, 75)))
            # 重算 0x10026746 验证前 10 槽全为单位增益 (0.000 dB) 且满足极点稳定
            ipc_captures.clear()
            emu.run(FLASH + 0x26746, stop=DONE, max_insns=8000000, seed_sentinels=True)
            fb_blob = ipc_captures[0][4]
            for s_idx in range(10):
                fw_w = struct.unpack_from("<5i", fb_blob, 4 + s_idx * 20)
                _assert_biquad_stable(fw_w, f"{pname}/corrupt/{label}/slot={s_idx}")
                assert fw_w[0] == 0x08000000, f"损坏场景 {label} slot={s_idx} b0 非单位：{fw_w}"
                assert abs(_fw_biquad_mag_db(fw_w, 1000.0)) < 1e-3
            total_boundary_cases += 1

        # (E2) 真实执行原厂 cm_page_offset (0x100306E8) + cm_write + cm_sync + cm_read 路径（验证 250 B 页上限与单次刷写）
        emu_cm = RV32Emulator(xcod)
        emu_cm.u.mem_write(0x84270, b"\x82\x80")
        emu_cm.u.mem_write(0x84274, b"\x82\x80")
        emu_cm.write_u(0x40428, 1, 1)
        emu_cm.write_u(0x14281, 14, 1)
        emu_cm.write_u(0x4E4F4, 0x3F, 1)
        emu_cm.write_u(0x4E53B, 1, 1)   # LDAC=1
        emu_cm.write_u(0x40588, 0, 1)   # cm cache status = empty
        emu_cm.write_u(0x4058A, 16, 1)  # page_count = 16 (> 8)
        for pg in range(16):
            emu_cm.write_u(0x40594 + 2 * pg, pg, 2)
        flash_pages: dict[int, bytearray] = {pg: bytearray(b"\xFF" * 250) for pg in range(16)}
        flash_pages[0][0xF3] = 0x3F
        saved_page_log: list[int] = []

        def on_real_cm_load_page(e: RV32Emulator, _a: int) -> bool:
            pg_id = e.u.reg_read(A0) & 0xFFFF
            e.u.mem_write(0x405BC, bytes(flash_pages[pg_id]))
            e.write_u(0x40588, 1, 1)
            e.write_u(0x40589, pg_id & 0xFF, 1)
            e.ret(0)
            return True

        def on_real_cm_save_page(e: RV32Emulator, _a: int) -> bool:
            pg_id = e.u.reg_read(A0) & 0xFF
            saved_page_log.append(pg_id)
            flash_pages[pg_id][:] = bytes(e.u.mem_read(0x405BC, 250))
            e.write_u(0x40588, 1, 1)
            e.ret(0)
            return True

        emu_cm.custom_hooks[0x84270] = lambda e, _a: (e.ret(0), True)[1]
        emu_cm.custom_hooks[0x84274] = lambda e, _a: (e.ret(0), True)[1]
        emu_cm.custom_hooks[FLASH + 0x215C0] = lambda e, _a: (e.ret(0), True)[1]
        emu_cm.custom_hooks[FLASH + 0x30290] = on_real_cm_load_page
        emu_cm.custom_hooks[FLASH + 0x3061E] = on_real_cm_save_page
        emu_cm.custom_hooks[FLASH + 0x58EB4] = lambda e, _a: (
            e.ble_notifications.append(bytes(e.u.mem_read(e.u.reg_read(A1), e.u.reg_read(A2)))),
            e.ret(0),
            True,
        )[2]
        emu_cm.custom_hooks[0x2B0D8] = lambda e, _a: (e.ret(1), True)[1]
        emu_cm.u.mem_write(0x24FF0, b"\x99\x88" + saved_800[2:])
        emu_cm.u.mem_write(0x17FB4, saved_840)

        # 场景 1：0xF3 已为 0x3F，F31 op 0x10 仅触发 1 次 Page 8 刷写且自动归一化 0x24FF0[0..1]
        emu_cm.u.mem_write(0x38004, bytes([0x00, 0x1D, 0x3E, 0x10]))
        emu_cm.run(FLASH + 0x28176, stop=DONE, args=(0x38004, 4, 1), seed_sentinels=True)
        assert emu_cm.ble_notifications == [bytes([0x00, 0x1D, 0x3F, 0x10, 0x01])]
        assert saved_page_log == [8], f"0xF3 已为 0x3F 时必须仅刷写 Page 8 一次：{saved_page_log}"
        assert bytes(flash_pages[8][0x00:0x3C]) == saved_800
        assert bytes(flash_pages[8][0x40:0x8C]) == saved_840

        # 场景 1b：0xF3 原为 0x00（首次切自定义 PEQ），跨页切换精确各刷写 Page 0 与 Page 8 一次
        saved_page_log.clear()
        emu_cm.ble_notifications.clear()
        emu_cm.write_u(0x40588, 0, 1)
        flash_pages[0][0xF3] = 0x00
        flash_pages[8][:] = b"\xFF" * 250
        emu_cm.u.mem_write(0x38004, bytes([0x00, 0x1D, 0x3E, 0x10]))
        emu_cm.run(FLASH + 0x28176, stop=DONE, args=(0x38004, 4, 1), seed_sentinels=True)
        assert emu_cm.ble_notifications == [bytes([0x00, 0x1D, 0x3F, 0x10, 0x01])]
        assert saved_page_log == [0, 8], f"首次切 0x3F 应精确刷写 [0, 8]：{saved_page_log}"
        assert flash_pages[0][0xF3] == 0x3F
        assert bytes(flash_pages[8][0x00:0x3C]) == saved_800
        assert bytes(flash_pages[8][0x40:0x8C]) == saved_840

        # 场景 2：清空 RAM 后经真实 cm_read + cm_page_offset 冷启加载 -> 18 段完整恢复且 0 次刷写
        saved_page_log.clear()
        emu_cm.u.mem_write(0x24FF0, b"\x00" * 60)
        emu_cm.u.mem_write(0x17FB4, b"\x00" * 76)
        emu_cm.run(FLASH + 0x27642, stop=DONE, seed_sentinels=True)
        assert saved_page_log == [], f"冷启重载不得触发 cm_save_page：{saved_page_log}"
        assert bytes(emu_cm.u.mem_read(0x24FF0, 60)) == saved_800
        assert bytes(emu_cm.u.mem_read(0x17FB4, 76)) == saved_840

        # 场景 3：验证原厂 BLE TX 0x10058EB4 对 78 B (0x0A05 page=1) 的 ATT MTU 门控（MTU=80 返 0x0C，MTU=81 放行）
        emu_mtu = RV32Emulator(xcod)
        emu_mtu.write_u(0x23BA6, 80, 2)  # ATT MTU = 80 -> payload limit = 77 < 78
        rc_low = emu_mtu.run(FLASH + 0x58EB4, stop=DONE, args=(0, 0x64000, 78), seed_sentinels=True)
        assert rc_low == 0x0C, f"ATT MTU=80 时 78 B 通知应返回 0x0C，实际 {rc_low:#x}"
        emu_mtu.write_u(0x23BA6, 81, 2)  # ATT MTU = 81 -> payload limit = 78 >= 78
        mtu_gate_passed = False

        def on_mtu_passed(e: RV32Emulator, _a: int) -> bool:
            nonlocal mtu_gate_passed
            mtu_gate_passed = True
            e.u.reg_write(A0, 0)
            e.u.reg_write(PC, FLASH + 0x58EC6)
            return True

        emu_mtu.custom_hooks[FLASH + 0x58ECA] = on_mtu_passed
        rc_ok = emu_mtu.run(FLASH + 0x58EB4, stop=DONE, args=(0, 0x64000, 78), seed_sentinels=True)
        assert rc_ok == 0 and mtu_gate_passed
        total_abi_calls += emu_cm.abi_checked_calls + emu_mtu.abi_checked_calls
        total_boundary_cases += 4

        # (F) Off (0xFF) 零静音数学证明：0..7 与 8..17 均设为 Off (含 freq=0, q=0 极端值) -> 全部 18 槽为精确单位传递
        for idx in range(18):
            f_hz = 0 if idx in (0, 8) else 1000
            q_raw = 0 if idx in (0, 8) else 0x0C00
            off_7b = struct.pack(">HHBh", f_hz, q_raw, 0xFF, 0)
            assert send_gaia(bytes([0x00, 0x1D, 0x0A, 0x06, idx, idx]) + struct.pack(">h", 0) + off_7b) == []
        ipc_captures.clear()
        emu.run(FLASH + 0x26746, stop=DONE, max_insns=8000000, seed_sentinels=True)
        assert len(ipc_captures) == 2
        unity_blob = ipc_captures[0][4]
        for slot_idx in range(18):
            fw_words = struct.unpack_from("<5i", unity_blob, 4 + slot_idx * 20)
            assert fw_words == (0x08000000, 0, 0, 0, 0), f"Off 槽 {slot_idx} 必须为精确单位传递：{fw_words}"
        # RAM 保留 0xFF：USB GET (b=0, b=9) 回读 Off(0)，BLE Page 0/1 回读 0xFF
        for check_b in (0, 7, 8, 9, 17):
            r_off_usb, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x09, 0x02, 0x00, check_b]))
            assert r_off_usb is not None and r_off_usb[14] == 0x00
        r_off_p0 = send_gaia(bytes([0x00, 0x1D, 0x0A, 0x05, 0x00]))
        r_off_p1 = send_gaia(bytes([0x00, 0x1D, 0x0A, 0x05, 0x01]))
        assert all(r_off_p0[0][8 + k * 7 + 4] == 0xFF for k in range(8))
        assert all(r_off_p1[0][8 + k * 7 + 4] == 0xFF for k in range(10))

        # (G) 能力位核验：HID 0x26 page=1 p[11]==18, p[12]==0x01 与 F31 op 0x07 (p[15] & 0x10) != 0
        r26_p1, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x01, 0x01]))
        assert r26_p1 is not None and r26_p1[15] == 18 and r26_p1[16] == 0x01
        r_f31_07 = send_gaia(bytes([0x00, 0x1D, 0x3E, 0x07]))
        assert len(r_f31_07) == 1 and (r_f31_07[0][19] & 0x10) == 0x10
        total_abi_calls += emu.abi_checked_calls

    return {
        "lite_isolated_caves": ("R2", "C16", "C17"),
        "hifi4_sram_unchanged": True,
        "acm_crossover_unchanged": True,
        "profiles_verified": ("v2-full", "v2-debug"),
        "biquad_18band_rbj_ok": True,
        "off_unity_guard_ok": True,
        "nvram_page8_corrupt_cases": 11,
        "real_cm_page_offset_ok": True,
        "biquad_pole_stability_ok": True,
        "boundary_cases": total_boundary_cases,
        "abi_checked_calls": total_abi_calls,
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
            "包含官方 MM3A-{1.2.3,1.2.4,1.2.5}.fot 的目录"
            "（覆盖环境变量 MM3A_OFFICIAL_FW_DIR；默认为 firmware/assets/official）"
        ),
    )
    parser.add_argument(
        "--patched-fot",
        type=Path,
        default=None,
        help="可选：对 build_patch.py 产出的补丁 .fot 直接执行完整性、洞位合规与 UAC1 FU2 回归",
    )
    parser.add_argument(
        "--profile",
        choices=tuple(MANIFEST.nvram_layout.profile_ids.values()),
        default="v2-lite",
        help="配合 --patched-fot 使用的目标 Profile（默认 v2-lite）",
    )
    parser.add_argument(
        "--silent-fot",
        type=Path,
        default=None,
        help="可选：配合 --patched-fot 校验 --xres-silent-pack 产物（163 项顺序与 HiFi4 零位移）",
    )
    parser.add_argument(
        "--xres-silent-pack",
        action="store_true",
        help="显式声明 --patched-fot 本身为 --xres-silent-pack 产物并校验 163 项 XRES 静音重定向",
    )
    parser.add_argument(
        "--require-firmware",
        action="store_true",
        help="当缺少原厂 .fot 文件或仿真依赖时以非零退出码失败",
    )
    parser.add_argument("--verbose", action="store_true", help="输出完整 UAC 描述符十六进制转储与补丁表")
    args = parser.parse_args(argv)

    fw_dir = _resolve_firmware_dir(args.firmware_dir)
    if args.patched_fot is not None:
        baseline_file = MANIFEST.baseline_version().local_file
        needed = (baseline_file,)
    else:
        needed = REQUIRED_FOT_FILES
    missing = [name for name in needed if not (fw_dir / name).is_file()]
    if missing:
        msg = (
            f"[SKIP] 未在 `{fw_dir}` 中找到原厂 MM3A .fot 文件（缺失：{', '.join(missing)}）。\n"
            "专有原厂固件不会提交至 git 仓库。\n"
            "请通过 --firmware-dir <dir> 或 MM3A_OFFICIAL_FW_DIR=<dir> 指定官方 MM3A-{1.2.3,1.2.4,1.2.5}.fot 所在目录。"
        )
        print(msg, file=sys.stderr if args.require_firmware else sys.stdout)
        return 1 if args.require_firmware else 0

    if _EMU_IMPORT_ERROR is not None:
        msg = (
            f"[SKIP] 缺少 Python 仿真依赖（{_EMU_IMPORT_ERROR}）。\n"
            "请在虚拟环境中安装 `unicorn` 与 `capstone` 后再运行 RV32IMC 验证套件。"
        )
        print(msg, file=sys.stderr if args.require_firmware else sys.stdout)
        return 1 if args.require_firmware else 0

    if args.patched_fot is not None:
        baseline_ver = MANIFEST.baseline_version()
        baseline_raw = (fw_dir / baseline_ver.local_file).read_bytes()
        assert fot_tool.sha256_hex(baseline_raw) == baseline_ver.sha256, "基线 SHA-256 不匹配"
        baseline_img = fot_tool.parse_fot(baseline_raw)
        if not args.patched_fot.is_file():
            print(f"✗ 未找到补丁镜像：{args.patched_fot}", file=sys.stderr)
            return 1
        if args.silent_fot is not None and not args.silent_fot.is_file():
            print(f"✗ 未找到 XRES 静音包镜像：{args.silent_fot}", file=sys.stderr)
            return 1
        rp = check_patched_fot_regression(
            args.patched_fot,
            baseline_img,
            args.profile,
            silent_path=args.silent_fot,
            expect_xres_silent_pack=bool(args.xres_silent_pack),
        )
        print(
            f"[PASS] Patched FOT 全套 Unicorn 回归 ({args.patched_fot.name}, profile={rp['profile']}/id={rp['v2_profile_id']}): "
            f"SHA={rp['patched_sha256'][:16]}..., 变更={rp['xcod_diff_bytes']}B/{rp['xcod_diff_span_count']} 段, "
            f"未授权洞位全零={rp['untouched_caves_verified']} 个"
        )
        print(
            f"  [PASS] Case U-01 (Module A UAC1 FU2): 描述符={rp['desc_len']}B (AC={rp['ac_len']}B), "
            f"EP0 MIN/MAX/RES={rp['ep0_get_min_max_res']}, cm_write={rp['ep0_cm_write_count']}, cm_sync={rp['ep0_cm_sync_count']}"
        )
        print(f"  [PASS] Case U-02 (Module B 零磨损与 HID): {rp['u02']}")
        print(f"  [PASS] Case U-03 (休眠/LED/冷启 NVRAM): {rp['u03']}")
        print(f"  [PASS] Case U-04 (Guard v2 与 GAIA F31): {rp['u04']}")
        print(f"  [PASS] Case U-05 (Module D 防蓝灯死机): {rp['u05']}")
        print(f"  [PASS] Case U-06 (v2.1 扩展与调试代理): {rp['u06']}")
        print(f"  [PASS] Case U-07 (全边界/对抗/SP+s0..s11 不变量矩阵): {rp['u07']}")
        print(f"  [PASS] Case U-09 (防爆音时序/静音跳播/BLE F23 USB 保活): {rp['u09']}")
        print(f"  [PASS] Case U-RT (1674 块双槽往返与静音包): {rp['urt']}")
        return 0

    print(f"=== MOONDROP MM3A 离线 Unicorn RV32IMC 验证套件 (fw_dir={fw_dir}) ===")

    r1 = check_1_fot_diff_xres(fw_dir)
    print(
        f"[PASS] Check 1 — FOT 往返重打包、三版本差异与 XRES: "
        f"版本={r1['roundtrip_versions']} 无损=True, "
        f"1.2.3->1.2.4 差异={len(r1['diff_123_124'])}B, "
        f"LED 位点={r1['led_verified']}/7, XRES={r1['xres_count']} 条 "
        f"(en_aux_mode.mp3={r1['en_aux_mode_mp3'][1]}B @ {r1['en_aux_mode_mp3'][0]:#x}, "
        f"hifi4_sram.bin={r1['hifi4_sram_bin'][1]}B @ {r1['hifi4_sram_bin'][0]:#x})"
    )

    r2 = check_2_acm8625s_crossover_safety(r1["xcod_125"])
    print(
        f"[PASS] Check 2 — 双 ACM8625S 分频安全证明: "
        f"96kHz 差异={r2['96kHz']['diff_bytes']}B (仅 P04:20..2F, Ch1 100Hz={r2['96kHz']['ch1_100Hz_dB']}dB / "
        f"10kHz={r2['96kHz']['ch1_10kHz_dB']}dB, Ch2 100Hz={r2['96kHz']['ch2_100Hz_dB']}dB / "
        f"10kHz={r2['96kHz']['ch2_10kHz_dB']}dB); "
        f"48kHz 差异={r2['48kHz']['diff_bytes']}B (仅 P04:20..2F, 30/30 Biquad 一致)"
    )

    r3 = check_3_hid_4b_unicorn(r1["xcod_125"])
    print(
        f"[PASS] Check 3 — Unicorn USB HID 0x4B 分发器 (0x1000C048): "
        f"PRE_GAIN 单位确认为 1/60 dB {[(a, b, c) for a, b, c, _ in r3['pregain_cases'][:3]]}, "
        f"投递 0x794 -> cm_save_page(变更={r3['event_0x794_changed_commits']}, "
        f"重复={r3['event_0x794_repeat_commits']}); "
        f"0x01/0x04=空操作; 0x30 GET={r3['lr_get_prefix']} (reply[3]==0x00) SET_reinit={r3['lr_set_called_reinit']}; "
        f"0x39 丢弃@{r3['cmd_0x39_dropped_at']}; rep0x54 丢弃@{r3['report_0x54_dropped_at']}"
    )

    r4 = check_4_ble_gaia_unicorn(r1["xcod_125"])
    print(
        f"[PASS] Check 4 — Unicorn 原厂 BLE GAIA (0x10028176): "
        f"F30 SET={r4['f30_set_on_rsp']} GET={r4['f30_get_rsp']} acm_reinit={r4['f30_acm_reinit_calls']}; "
        f"F5 SET={r4['f5_set_music_rsps']} GET={r4['f5_get_rsp']} "
        f"eq_apply={r4['f5_eq_apply_calls']} eq_save={r4['f5_eq_save_calls']}"
    )

    r5 = check_5_uac_fu_restoration_and_ep0(r1["xcod_125"], r1["fot_125"])
    print(
        f"[PASS] Check 5 — Unicorn UAC Feature Unit ID=2 恢复 PoC 与 EP0 控制: "
        f"原厂={r5['stock_desc_len']}B (AC={r5['stock_ac_len']}B, 无 FU) -> "
        f"补丁={r5['patched_desc_len']}B (AC={r5['patched_ac_len']}B, IT1->FU2(0x03)->OT3, "
        f"原地修改 {r5['patch_bytes_changed']}B, PoC FOT SHA={r5['repacked_poc_sha256'][:16]}...); "
        f"EP0 MIN/MAX/RES={r5['ep0_get_min_max_res']}, 17/17 档位 0..16 通过 "
        f"(step0={r5['ep0_vol_trace'][0][2]}..step16={r5['ep0_vol_trace'][16][2]}), "
        f"mute/unmute={r5['ep0_mute_calls']}, cm_write={r5['ep0_cm_write_count']}, cm_sync={r5['ep0_cm_sync_count']}"
    )

    # Check 6: 全三档自定义固件 (v2-lite / v2-full / v2-debug) 全量 Unicorn 回归与对抗门禁（每次 make verify 必跑）
    baseline_img = fot_tool.parse_fot(r1["fot_125"])
    profile_summaries: list[str] = []
    with tempfile.TemporaryDirectory(prefix="mm3a-unicorn-all-profiles-") as td:
        td_path = Path(td)
        for pname in ("v2-lite", "v2-full", "v2-debug"):
            prof = build_patch.load_profile(DEFAULT_PROFILES_DIR / f"{pname}.toml", MANIFEST)
            patched_bytes, _audit = build_patch.build_patched_fot(prof, r1["fot_125"], MANIFEST)
            out_fot = td_path / f"MM3A-{pname}.fot"
            out_fot.write_bytes(patched_bytes)
            rp = check_patched_fot_regression(out_fot, baseline_img, pname)
            u07 = rp["u07"]
            u09 = rp["u09"]
            abi_n = u07.get("abi_checked_calls", u07.get("abi_sp_s0_s11_verified_calls", 0)) + u09.get("abi_checked_calls", 0)
            extra = f", i2c_blk={u07['debug_i2c_guard_blocks']}" if pname == "v2-debug" else ""
            profile_summaries.append(
                f"{pname}(sha={rp['patched_sha256'][:12]}, diff={rp['xcod_diff_bytes']}B, abi={abi_n}, u09=ok{extra})"
            )
    print(f"[PASS] Check 6 — 全三档自定义固件 Unicorn U-01..U-07/U-09/U-RT 对抗门禁: {', '.join(profile_summaries)}")

    r7 = check_7_peq_18band_end_to_end(r1["xcod_125"], r1["fot_125"])
    print(
        f"[PASS] Check 7 — 对称 18 段硬件 PEQ 端到端真字节与双盲对抗门禁: "
        f"v2-lite 隔离={list(r7['lite_isolated_caves'])}, hifi4_sram 零改动={r7['hifi4_sram_unchanged']}, "
        f"18 段极端 RBJ 校验={r7['biquad_18band_rbj_ok']}, Off 单位护栏={r7['off_unity_guard_ok']}, "
        f"Page 8 故障矩阵={r7['nvram_page8_corrupt_cases']} 项, 边界对抗={r7['boundary_cases']} 项, ABI={r7['abi_checked_calls']} 次"
    )

    if args.verbose:
        print("\n--- UAC Feature Unit ID=2 恢复补丁（10 条指令，改动 13 字节） ---")
        for off, old_h, new_h, old_a, new_a in r5["patched_asm"]:
            print(f"  0x{FLASH + off:08x} (+0x{off:05x}): {old_h:<8s} -> {new_h:<8s}  |  {old_a:<24s} -> {new_a}")
        print(f"\n原厂配置描述符（{len(r5['stock_desc'])} B）:\n  {r5['stock_desc'].hex()}")
        print(f"\n补丁后配置描述符（{len(r5['patched_desc'])} B）:\n  {r5['patched_desc'].hex()}")
        print(f"\nEP0 SET_CUR 17 档轨迹:\n  {r5['ep0_vol_trace']}")

    print("=== 全部 7 项验证通过 ===")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
