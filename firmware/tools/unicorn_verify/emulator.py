"""面向 MM3A RV32IMC XCOD 例程的 Unicorn 仿真器核心与 v2 硬件桩脚手架。"""
from __future__ import annotations

import os
import struct
from typing import Any, Callable

from .bluetrum_isa import _u32, emulate_bluetrum_custom_insn
from .rom_stubs import (
    A0,
    A1,
    A2,
    DONE,
    FLASH,
    PC,
    RA,
    ROM_HOOK_BEGIN,
    ROM_HOOK_END,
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
    UC_HOOK_INTR,
    UC_MODE_RISCV32,
    Uc,
    _attach_real_bt_dispatch,
    fot_tool,
    handle_rom_stub,
)

# RISC-V 规范 Illegal Instruction 异常号（Bluetrum 私有扩展指令全部落入该异常）
RISCV_EXCP_ILLEGAL_INST = 2


class _CustomHookMap(dict[int, Callable[..., Any]]):
    """自动同步单地址 UC_HOOK_CODE 与精确 JIT 缓存失效的 custom_hooks 字典。"""

    def __init__(self, emu: RV32Emulator) -> None:
        super().__init__()
        self._emu = emu
        self._handles: dict[int, int] = {}

    def _register_addr(self, addr: int) -> None:
        if self._emu._use_global_hook or addr in self._handles:
            return
        handle = self._emu.u.hook_add(
            UC_HOOK_CODE,
            self._emu._on_custom_hook,
            begin=addr,
            end=addr,
        )
        self._handles[addr] = handle
        self._emu.u.ctl_remove_cache(addr, addr + 4)

    def _unregister_addr(self, addr: int) -> None:
        handle = self._handles.pop(addr, None)
        if handle is not None:
            self._emu.u.hook_del(handle)
            self._emu.u.ctl_remove_cache(addr, addr + 4)

    def __setitem__(self, addr: int, fn: Callable[..., Any]) -> None:
        super().__setitem__(addr, fn)
        self._register_addr(addr)

    def __delitem__(self, addr: int) -> None:
        super().__delitem__(addr)
        self._unregister_addr(addr)

    def pop(self, addr: int, *args: Any) -> Any:
        had_key = addr in self
        val = super().pop(addr, *args)
        if had_key:
            self._unregister_addr(addr)
        return val

    def popitem(self) -> tuple[int, Callable[..., Any]]:
        addr, fn = super().popitem()
        self._unregister_addr(addr)
        return addr, fn

    def clear(self) -> None:
        addrs = list(self._handles.keys())
        super().clear()
        for addr in addrs:
            self._unregister_addr(addr)

    def update(self, *args: Any, **kwargs: Any) -> None:
        temp = dict(*args, **kwargs)
        for addr, fn in temp.items():
            self[addr] = fn

    def setdefault(self, addr: int, default: Any = None) -> Any:
        if addr not in self:
            self[addr] = default
        return self[addr]


class RV32Emulator:
    """面向 MM3A 1.2.5 XCOD 例程的可复用 Unicorn RV32IMC 仿真脚手架。"""

    def __init__(self, xcod: bytes, *, track_seen_offs: bool = False) -> None:
        self.xcod = xcod
        self._strict_global = os.environ.get("MM3A_UNICORN_STRICT_GLOBAL_HOOK") == "1"
        self._track_seen_offs = bool(track_seen_offs)
        self._use_global_hook = self._strict_global or self._track_seen_offs
        self._in_run = False
        self._unhandled_intr: tuple[int, int] | None = None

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
        self.custom_hooks: dict[int, Callable[..., Any]] = _CustomHookMap(self)
        self.stopped_by_hook: bool = False
        self.abi_checked_calls: int = 0

        self.u.reg_write(TP, TP_BASE)
        self.u.reg_write(SP, STACK_TOP)
        if self._use_global_hook:
            self.u.hook_add(UC_HOOK_CODE, self._on_code)
        else:
            # 精确分层钩子：零全局逐指令回调，仅在 Mask ROM 桩区间、动态注册的 custom_hooks 单地址
            # 以及 Bluetrum 自定义扩展指令触发的非法指令异常 (intno=2) 处进入 Python。
            self.u.hook_add(
                UC_HOOK_CODE,
                self._on_rom_hook,
                begin=ROM_HOOK_BEGIN,
                end=ROM_HOOK_END,
            )
            self.u.hook_add(UC_HOOK_INTR, self._on_intr)
            raw_mem_write = self.u.mem_write

            def _tracked_mem_write(address: int, data: bytes) -> None:
                raw_mem_write(address, data)
                if not self._in_run and (
                    address >= FLASH
                    or 0x84000 <= address < 0x85000
                    or 0xE0000 <= address < 0xE1000
                    or 0x16000 <= address < 0x18000
                    or 0x20C00 <= address < 0x2BC00
                ):
                    self.u.ctl_remove_cache(address, max(address + len(data), address + 4))

            self.u.mem_write = _tracked_mem_write  # type: ignore[method-assign]

    def invalidate_code_cache(self, start: int | None = None, end: int | None = None) -> None:
        """显式失效指定区间的 Unicorn JIT 翻译块缓存；省略参数时失效全地址空间。"""
        if start is None or end is None:
            self.u.ctl_remove_cache(FLASH, FLASH + 0xA0000)
            self.u.ctl_remove_cache(0, 0x100000)
        else:
            self.u.ctl_remove_cache(start, end)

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

    def _on_custom_hook(self, u: Uc, addr: int, size: int, _user) -> None:
        fn = self.custom_hooks.get(addr)
        if fn is not None and fn(self, addr):
            return
        if handle_rom_stub(self, u, addr):
            return
        emulate_bluetrum_custom_insn(self, u, addr, size)

    def _on_rom_hook(self, u: Uc, addr: int, _size: int, _user) -> None:
        if addr in self.custom_hooks:
            return
        handle_rom_stub(self, u, addr)

    def _on_intr(self, u: Uc, intno: int, _user) -> None:
        if intno == RISCV_EXCP_ILLEGAL_INST:
            # QEMU RISC-V 在触发 ILLEGAL_INST 异常进入 UC_HOOK_INTR 时 PC 已前推至 fault_addr + 4。
            fault_addr = u.reg_read(PC) - 4
            if (
                fault_addr >= FLASH
                or 0x16000 <= fault_addr < 0x18000
                or 0x20C00 <= fault_addr < 0x2BC00
            ):
                if emulate_bluetrum_custom_insn(self, u, fault_addr, 4):
                    return
        self._unhandled_intr = (intno, u.reg_read(PC))
        u.emu_stop()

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
        if self._strict_global:
            self.invalidate_code_cache()
        elif stop != DONE:
            # 精确失效覆盖 mid-function stop 地址的单个 TB，防止旧 TB 跨越新停止点。
            self.u.ctl_remove_cache(stop, stop + 4)
        self.u.reg_write(RA, stop)
        self.u.reg_write(SP, STACK_TOP)
        self.u.reg_write(TP, TP_BASE)
        self.frames.clear()
        self.stopped_by_hook = False
        self._unhandled_intr = None
        if seed_sentinels:
            for idx, reg in enumerate(S_REGS):
                self.u.reg_write(reg, 0x5A10_0000 | (idx + 1))
        for idx, val in enumerate(args):
            self.u.reg_write(A0 + idx, _u32(val))
        enforce_abi = (stop == DONE and not expect_halt) if check_callee_saved is None else check_callee_saved
        entry_sp = self.u.reg_read(SP)
        entry_s = tuple(self.u.reg_read(r) for r in S_REGS)
        self._in_run = True
        try:
            self.u.emu_start(start, stop, count=max_insns)
        except Exception as exc:
            pc = self.u.reg_read(PC)
            raise RuntimeError(f"Unicorn 在 PC={pc:#010x}（off={pc - FLASH:#x}）执行 {start:#x} 时发生故障") from exc
        finally:
            self._in_run = False
        if self._unhandled_intr is not None:
            intno, fault_pc = self._unhandled_intr
            raise RuntimeError(
                f"Unicorn 在 PC={fault_pc:#010x}（off={fault_pc - FLASH:#x}）执行 {start:#x} 时触发未处理异常 intno={intno}"
            )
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
            0xEB: b"\x00",
            0xF7: b"\x01",
            0x04: b"\x08",
        },
        "cm_dirty_page": None,
        "cm_auto_flushes": [],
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
    emu.write_u(0x402B7, 100, 1)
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
        page = (key >> 8) & 0xFFFF
        off = key & 0xFF
        assert page < 10, f"cm_read 非法页号：page={page} (key={key:#x}, sz={sz})"
        assert off + sz <= 0xFA, f"cm_read 越界：off={off:#x} + sz={sz} > 0xFA (key={key:#x})"
        nv = state["nvram"]
        blob = nv.get(key, b"\xFF" * sz)
        e.u.mem_write(ptr, blob[:sz].ljust(sz, b"\xFF"))
        e.record("cm_read", key, sz)
        e.ret(0)
        return True

    def on_cm_write(e: RV32Emulator, _a: int) -> bool:
        ptr, key, sz = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
        page = (key >> 8) & 0xFFFF
        off = key & 0xFF
        assert page < 10, f"cm_write 非法页号：page={page} (key={key:#x}, sz={sz})"
        assert off + sz <= 0xFA, f"cm_write 越界：off={off:#x} + sz={sz} > 0xFA (key={key:#x})"
        dirty_pg = state["cm_dirty_page"]
        if dirty_pg is not None and dirty_pg != page:
            # 模拟原厂单页 256 B CM 缓存跨页自动刷盘 (cm_save_page)
            state["cm_auto_flushes"].append((dirty_pg, page))
            e.record("cm_auto_flush", dirty_pg, page)
        state["cm_dirty_page"] = page
        state["nvram"][key] = bytes(e.u.mem_read(ptr, sz))
        e.record("cm_write", key, sz)
        e.ret(0)
        return True

    def on_cm_sync(e: RV32Emulator, _a: int) -> bool:
        state["cm_dirty_page"] = None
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

    def on_acm_init_all(e: RV32Emulator, _a: int) -> bool:
        arg = e.u.reg_read(A0) & 0xFFFFFFFF
        state["events"].append(("acm_init_all", arg))
        e.record("acm_init_all", arg)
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
    # H-3: 严禁桩掉 0x10024B30 (stock_prompt_nvram_load)，让真实 cm_read(0x4E54C, 0xEB, 1) 运行！
    emu.custom_hooks[FLASH + 0x30868] = on_cm_read
    emu.custom_hooks[FLASH + 0x308CA] = on_cm_write
    emu.custom_hooks[FLASH + 0x307B8] = on_cm_sync
    # F-03: 仅桩硬件叶子 (0x247F0 / 0x25458 / 0xE0938)，让真实 v2_set_vol_ram_only / 0x24648 / 0x10021020 运行
    emu.custom_hooks[0x247F0] = lambda e, _a: (e.ret(0), True)[1]
    emu.custom_hooks[0x25458] = lambda e, _a: (e.record("soft_vol", e.u.reg_read(A0)), e.ret(0), True)[2]
    emu.u.mem_write(0xE0938, b"\x82\x80")
    emu.custom_hooks[0xE0938] = lambda e, _a: (e.ret(0), True)[1]
    emu.write_u(0x4E4FA, 1, 1)
    emu.custom_hooks[FLASH + 0x0C014] = on_uac_mute
    emu.custom_hooks[FLASH + 0x28560] = lambda e, _a: (e.record("led_update"), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x1D77C] = on_acm_write_reg
    emu.custom_hooks[FLASH + 0x1D92C] = on_acm_mute
    emu.custom_hooks[FLASH + 0x1D964] = on_acm_unmute
    emu.custom_hooks[FLASH + 0x1D6DA] = on_acm_reinit
    emu.custom_hooks[FLASH + 0x1D99C] = on_acm_init_all
    emu.custom_hooks[FLASH + 0x1D4C4] = on_i2c_start
    emu.custom_hooks[FLASH + 0x1D53C] = on_i2c_stop
    emu.custom_hooks[FLASH + 0x1D58E] = on_i2c_write_byte
    emu.custom_hooks[FLASH + 0x1D3F8] = on_i2c_wait_ack
    emu.custom_hooks[FLASH + 0x1D61C] = on_i2c_read_byte
    emu.custom_hooks[FLASH + 0x1D462] = on_i2c_send_nack
    # W166 Anti-False-Green: 严禁桩掉 0x1005D9BE / 0x1005D9D6 / 0x1005E66C / 0x1005E1CC / 0x1005E3E6 / 0x1005E1B4！
    # 让非 TWS (0x142A2=0) 下的真实 RV32IMC 蓝牙查询、ACL 断连与 PDL 清除完整执行。
    emu.custom_hooks[FLASH + 0x5E386] = lambda e, _a: (e.record("bt_stack_init"), e.ret(1), True)[2]
    _attach_real_bt_dispatch(emu, state)
    return emu, state
