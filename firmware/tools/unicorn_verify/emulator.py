"""面向 MM3A RV32IMC XCOD 例程的 Unicorn 仿真器核心与 v2 硬件桩脚手架。"""
from __future__ import annotations

import struct

from .bluetrum_isa import _u32, emulate_bluetrum_custom_insn
from .rom_stubs import (
    A0,
    A1,
    A2,
    DONE,
    FLASH,
    PC,
    RA,
    ROM_POP,
    ROM_PUSH,
    ROM_STUBS,
    SP,
    STACK_TOP,
    S_REGS,
    S_REG_NAMES,
    TP,
    TP_BASE,
    UC_ARCH_RISCV,
    UC_HOOK_CODE,
    UC_MODE_RISCV32,
    Uc,
    _attach_real_bt_dispatch,
    fot_tool,
    handle_rom_stub,
)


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
        if handle_rom_stub(self, u, addr):
            return
        if emulate_bluetrum_custom_insn(self, u, addr, size):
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
