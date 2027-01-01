"""Bluetrum BT8961B 自定义 RV32 扩展指令与位操作解码。"""
from __future__ import annotations

from .rom_stubs import A0, A3, A4, A5, FLASH, PC, Uc


def _sext8(val: int) -> int:
    val &= 0xFF
    return val - 0x100 if (val & 0x80) else val


def _sext16(val: int) -> int:
    val &= 0xFFFF
    return val - 0x10000 if (val & 0x8000) else val


def _u32(val: int) -> int:
    return val & 0xFFFFFFFF



def emulate_bluetrum_custom_insn(emu: object, u: Uc, addr: int, size: int) -> bool:
    """模拟原厂 XCOD/RAM 中出现的 Bluetrum 自定义 RV32 扩展指令；命中返回 True。"""
    if not (size == 4 or (addr >= FLASH or 0x16000 <= addr < 0x18000 or 0x20C00 <= addr < 0x2BC00)):
        return False
    word = int.from_bytes(u.mem_read(addr, 4), "little")
    opcode = word & 0x7F
    f3 = (word >> 12) & 0x7
    f7 = (word >> 25) & 0x7F
    if opcode == 0x03 and f3 == 7 and f7 in (0x10, 0x20):
        rd = (word >> 7) & 0x1F
        rs1 = (word >> 15) & 0x1F
        rs2 = (word >> 20) & 0x1F
        nbytes = 4 if f7 == 0x10 else 1
        val = emu.read_u(_u32(u.reg_read(A0 - 10 + rs1) + u.reg_read(A0 - 10 + rs2)), nbytes)
        u.reg_write(A0 - 10 + rd, val)
        u.reg_write(PC, addr + 4)
        return True
    if opcode == 0x33 and f7 == 0x08 and f3 in (4, 6):
        rd = (word >> 7) & 0x1F
        rs1 = (word >> 15) & 0x1F
        raw_v = u.reg_read(A0 - 10 + rs1)
        v = _sext16(raw_v) if f3 == 4 else _sext8(raw_v)
        u.reg_write(A0 - 10 + rd, _u32(v))
        u.reg_write(PC, addr + 4)
        return True
    if opcode == 0x33 and f7 == 0x02 and f3 == 5:
        rd = (word >> 7) & 0x1F
        rs1 = (word >> 15) & 0x1F
        rs2 = (word >> 20) & 0x1F
        v1 = u.reg_read(A0 - 10 + rs1)
        v2 = u.reg_read(A0 - 10 + rs2)
        u.reg_write(A0 - 10 + rd, min(v1, v2))
        u.reg_write(PC, addr + 4)
        return True
    if word == 0xFFE7168B:
        ptr = u.reg_read(A4)
        val = emu.read_i16(ptr)
        u.reg_write(A3, _u32(val))
        u.reg_write(A4, _u32(ptr - 2))
        u.reg_write(PC, addr + 4)
        return True
    # Bluetrum 自定义后增无符号半字加载（lhu rd, (rs1); rs1 += sext12(imm)），
    # 实证见 cm_init (0x10030AF8: 0x0026D70B, 0x10030B06: 0x0029D50B)。
    if opcode == 0x0B and f3 == 5:
        rd = (word >> 7) & 0x1F
        rs1 = (word >> 15) & 0x1F
        imm = (word >> 20) & 0xFFF
        if imm & 0x800:
            imm -= 0x1000
        ptr = u.reg_read(A0 - 10 + rs1)
        val = emu.read_u(ptr, 2)
        u.reg_write(A0 - 10 + rd, _u32(val))
        u.reg_write(A0 - 10 + rs1, _u32(ptr + imm))
        u.reg_write(PC, addr + 4)
        return True
    # Bluetrum 自定义位域清零/置位指令（经 1.2.5 反汇编实证：sw_reset_kick / sw_reset_source_get / power_on_check_do）：
    #   0xca873733: a4 &= ~(0x1F << 8)   [RAM 0x0002887C sw_reset_kick]
    #   0xc2c74733: a4 |= BIT(12)        [RAM 0x00028884 sw_reset_kick]
    #   0xca87b7b3: a5 &= ~(0x1F << 8)   [0x100361C2 / 0x1002514C / 0x100252EA]
    #   0xc387b7b3: a5 &= ~BIT(24)       [0x1002515C power_on_check_do RTCCON13]
    if word == 0xCA873733:
        u.reg_write(A4, _u32(u.reg_read(A4) & ~0x1F00))
        emu.record("bluetrum_bitop", addr, word)
        u.reg_write(PC, addr + 4)
        return True
    if word == 0xC2C74733:
        u.reg_write(A4, _u32(u.reg_read(A4) | 0x1000))
        emu.record("bluetrum_bitop", addr, word)
        u.reg_write(PC, addr + 4)
        return True
    if word == 0xCA87B7B3:
        u.reg_write(A5, _u32(u.reg_read(A5) & ~0x1F00))
        emu.record("bluetrum_bitop", addr, word)
        u.reg_write(PC, addr + 4)
        return True
    if word == 0xC387B7B3:
        u.reg_write(A5, _u32(u.reg_read(A5) & ~(1 << 24)))
        emu.record("bluetrum_bitop", addr, word)
        u.reg_write(PC, addr + 4)
        return True
    return False
