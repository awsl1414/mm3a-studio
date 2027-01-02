"""Case U-09 扩展航空级 Unicorn 回归套件（T-10..T-15）：跨采样率热切、MSG 0x793、全局 P04 静音不变量与风暴压测。"""
from __future__ import annotations

import struct

from .bluetrum_isa import _u32
from .checks_downgrade_safety import (
    EXPECTED_FLAT_BAND_7B,
    NVRAM_NOR_SIZE,
    _attach_real_nor_20k,
    _extract_18_biquads_from_ipc,
    _init_cm_on_nor_20k,
)
from .emulator import RV32Emulator
from .peq18_biquad import _assert_biquad_stable
from .rom_stubs import (
    A0,
    A1,
    A2,
    A3,
    A5,
    ACM_INIT_TABLE_PAIRS,
    DONE,
    FLASH,
    PC,
    S0,
    S1,
    S2,
    S5,
)


class AcmBusMonitor:
    """状态化双 ACM8625S (0x58/0x5C) I2C 总线与静音/页寄存器硬不变量监护器。"""

    def __init__(self, emu: RV32Emulator, *, enforce_p04_mute: bool = True) -> None:
        self.emu = emu
        self.enforce_p04_mute = enforce_p04_mute
        self.events: list[tuple] = []
        self.page: dict[int, int] = {0x58: 0, 0x5C: 0}
        self.reg04: dict[int, int] = {0x58: 0x03, 0x5C: 0x03}
        self.soft_mute_armed: dict[int, bool] = {0x58: False, 0x5C: False}
        self.soft_mute_waited_ms: int = 0
        self.clean_muted: dict[int, bool] = {0x58: False, 0x5C: False}
        self.p04_writes: dict[tuple[int, int], int] = {}
        self.acm_tbl_ptrs: list[tuple[int, int, int]] = []
        self.unmute_sr_snapshots: list[tuple[int, int, int]] = []
        self.on_mdelay_cb = None

    def set_dirty_page4(self) -> None:
        """故意将双片 ACM8625S 留在 Page 4，以验证静音/解静音前强制归位 P00:00=0。"""
        self.page[0x58] = 4
        self.page[0x5C] = 4

    def reset_playing(self) -> None:
        self.page = {0x58: 0, 0x5C: 0}
        self.reg04 = {0x58: 0x03, 0x5C: 0x03}
        self.soft_mute_armed = {0x58: False, 0x5C: False}
        self.soft_mute_waited_ms = 0
        self.clean_muted = {0x58: False, 0x5C: False}

    def both_cleanly_muted(self) -> bool:
        return (
            self.reg04[0x58] == 0x0E
            and self.reg04[0x5C] == 0x0E
            and self.clean_muted[0x58]
            and self.clean_muted[0x5C]
        )

    def attach(self) -> None:
        emu = self.emu

        def on_i2c_write(e: RV32Emulator, _a: int) -> bool:
            chip = e.u.reg_read(A0) & 0xFF
            reg = e.u.reg_read(A1) & 0xFF
            val = e.u.reg_read(A2) & 0xFF
            self.events.append(("i2c", chip, self.page.get(chip, 0), reg, val))
            if reg == 0x00:
                self.page[chip] = val
            else:
                pg = self.page.get(chip, 0)
                assert pg not in (6, 7, 8, 9), f"严禁触碰二分频页 P{pg:02d}: chip={chip:#x} reg={reg:#x}"
                if reg == 0x04:
                    assert pg == 0, (
                        f"Page-0 卫生违例：在 P{pg:02d} 误写 reg 0x04={val:#x} (chip={chip:#x})"
                    )
                    self.reg04[chip] = val
                    if val == 0x0F:
                        self.soft_mute_armed[chip] = True
                        self.soft_mute_waited_ms = 0
                        self.clean_muted[chip] = False
                    elif val == 0x0E:
                        if self.soft_mute_armed[chip] and self.soft_mute_waited_ms >= 15:
                            self.clean_muted[chip] = True
                        self.soft_mute_armed[chip] = False
                    elif val == 0x03:
                        self.soft_mute_armed[chip] = False
                        self.clean_muted[chip] = False
                        sr52 = e.read_u(0x4E53E, 1)
                        sr53 = e.read_u(0x4E53F, 1)
                        self.unmute_sr_snapshots.append((chip, sr52, sr53))
                elif pg == 4:
                    if self.enforce_p04_mute:
                        assert self.both_cleanly_muted(), (
                            f"全局 P04 静音违例：chip={chip:#x} P04:{reg:02X}={val:02X} 时 "
                            f"reg04={self.reg04}, clean_muted={self.clean_muted}"
                        )
                    self.p04_writes[(chip, reg)] = val
            e.ret(1)
            return True

        def on_mdelay(e: RV32Emulator, _a: int) -> bool:
            ms = e.u.reg_read(A0) & 0xFFFFFFFF
            self.events.append(("mdelay", ms))
            if self.soft_mute_armed[0x58] and self.soft_mute_armed[0x5C]:
                self.soft_mute_waited_ms += ms
            if self.on_mdelay_cb is not None:
                self.on_mdelay_cb(e, ms)
            e.ret(0)
            return True

        def on_acm_table(e: RV32Emulator, _a: int) -> bool:
            chip = e.u.reg_read(A0) & 0xFF
            cnt = e.u.reg_read(A1)
            ptr = e.u.reg_read(A2)
            last_reg = e.read_u(ptr + (cnt - 1) * 2, 1)
            last_val = e.read_u(ptr + (cnt - 1) * 2 + 1, 1)
            if cnt == ACM_INIT_TABLE_PAIRS:
                assert last_reg == 0x04 and last_val == 0x0E
                self.page[chip] = 0
                self.reg04[chip] = last_val
            self.acm_tbl_ptrs.append((chip, cnt, ptr))
            self.events.append(("acm_tbl", chip, cnt, last_reg, last_val))
            e.ret(0)
            return True

        def on_rom_dac_spr_set(e: RV32Emulator, _a: int) -> bool:
            # CRIT-01: 调用线程实时切速率时采用纯 RAM 数字 DAC 静音 (0x4E58E == 0) 且 0 I2C；
            # 模式切入/退出与主线程 reinit 时则处于双片 ACM 0x0F->15ms->0x0E 软静音。
            assert self.both_cleanly_muted() or e.read_u(0x4E58E, 1) == 0, (
                f"时钟切换违例：ROM dac_spr_set (0x000E034C) 执行时既未软静音 ACM 又未静音数字 DAC！"
                f"reg04={self.reg04}, clean_muted={self.clean_muted}, dac_dvol={e.read_u(0x4E58E, 1)}"
            )
            self.events.append(
                (
                    "rom_dac_spr_set",
                    e.u.reg_read(A0),
                    e.u.reg_read(A1),
                    e.u.reg_read(A2),
                    e.u.reg_read(A3),
                )
            )
            e.ret(0)
            return True

        def on_bfclr(e: RV32Emulator, addr: int) -> bool:
            e.u.reg_write(A5, e.u.reg_read(A5) & 0xFFFF8000)
            e.u.reg_write(PC, addr + 4)
            return True

        # ROM 0x000E034C & RAM 0x0002621A / 0x00027B74 / 0x00027B6C 写合法 C.RET 以供挂载
        for stub_va in (0x000E034C, 0x0002621A, 0x00027B74, 0x00027B6C):
            emu.u.mem_write(stub_va, b"\x82\x80")

        emu.custom_hooks[FLASH + 0x1D77C] = on_i2c_write
        emu.custom_hooks[0x00026FE0] = on_mdelay
        emu.custom_hooks[0x00026FFA] = lambda e, _a: (self.events.append(("busy_delay", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x1D6A6] = lambda e, _a: (self.events.append(("acm_i2c_init",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x1D7C4] = on_acm_table
        emu.custom_hooks[FLASH + 0x1D7F0] = lambda e, _a: (self.events.append(("acm_set_vol", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x1D6E8] = on_bfclr
        emu.custom_hooks[FLASH + 0x1D724] = on_bfclr
        emu.custom_hooks[FLASH + 0x23DF4] = lambda e, _a: (self.events.append(("i2s_exit",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x23ECA] = lambda e, _a: (self.events.append(("i2s_cfg_init", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x28A30] = lambda e, _a: (self.events.append(("i2s_dma_stop", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[0x0002621A] = lambda e, _a: (self.events.append(("src_cfg", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[0x000E034C] = on_rom_dac_spr_set
        emu.custom_hooks[0x00027B74] = lambda e, _a: (e.ret(1), True)[1]
        emu.custom_hooks[0x00027B6C] = lambda e, _a: (e.ret(1000), True)[1]
        # 必须保证 0x17E93 == 1（与实机 xcfg 一致，启用 0x10027022 完整采样率映射）
        emu.write_u(0x17E93, 1, 1)


def _decode_jal_target(xcod: bytes, hook_off: int) -> int:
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


def _run_func_process_1s_check(emu: RV32Emulator) -> None:
    """执行真实原厂 func_process 1,000 ms 采样率巡检切片 (0x1001DDEA..0x1001DE20)。"""
    emu.messages.clear()
    emu.u.reg_write(S0, 0x4E4EC)
    emu.u.reg_write(S1, 0x14000)
    emu.write_u(0x14214, 0, 4)
    emu.run(FLASH + 0x1DDEA, stop=FLASH + 0x1DE20, seed_sentinels=False)


def _verify_bal_mono_p04(p04_writes: dict[tuple[int, int], int], left_steps: int, right_steps: int) -> None:
    if left_steps or right_steps:
        assert all((0x5C, r) in p04_writes for r in range(0x7C, 0x84)), "缺少左箱平衡 P04:7C..83 写入"
        assert all((0x58, r) in p04_writes for r in range(0x7C, 0x84)), "缺少右箱平衡 P04:7C..83 写入"
    assert all((c, r) in p04_writes for c in (0x58, 0x5C) for r in range(0x20, 0x30)), (
        "缺少双箱单声道 P04:20..2F 写入"
    )
    assert bytes(p04_writes[(0x58, r)] for r in range(0x28, 0x2C)) == bytes.fromhex("ffa57d87")


def run_pop_stress_tests(
    xcod: bytes,
    baseline_xcod: bytes,
    is_full: bool,
) -> dict:
    """执行 T-10..T-15 航空级零爆音回归与对抗压测（全三档 v2-lite/v2-full/v2-debug 必过）。"""
    total_abi = 0
    run_pre_va = _decode_jal_target(xcod, 0x01E460)

    # =========================================================================
    # T-10: 非桩化 audio_i2s_reset (0x100270EC) 端到端 BT(96k/48k) -> USB(48k/96k)
    #       + 400 ms 枚举窗内 0x1000C4D2 -> 0x10027022 + 1,000 ms func_process 零 MSG 0x793
    # =========================================================================
    for bt_sr in (0x0A, 0x00):
        for usb_os_sr in (0x00, 0x0A):
            emu = RV32Emulator(xcod)
            mon = AcmBusMonitor(emu)
            mon.attach()
            emu.write_u(0x0002BBDF, 0, 1)
            emu.write_u(0x4E575, 0, 1)
            emu.write_u(0x4E53E, bt_sr, 1)
            emu.write_u(0x4E53F, bt_sr, 1)
            emu.write_u(0x4E4C0, 6, 1)  # 切入 USB MODE 6
            if is_full:
                emu.write_u(0x0002BBF6, 40, 2)
                emu.write_u(0x0002BBF8, 20, 2)
                emu.write_u(0x0002BBF5, 1, 1)

            # 1) func_run_pre(MODE 6)：置 POP_ENTER_DEFER 并完成 0x0F->15ms->0x0E 预静音
            emu.run(run_pre_va, stop=DONE, seed_sentinels=True)
            assert mon.both_cleanly_muted(), f"T-10({bt_sr}->{usb_os_sr}) func_run_pre 后未软静音"

            # 2) 先执行真实 0x1001FCA8..0x1001FCB6（非桩化 stock_audio_i2s_reset -> 0x10027022(0)）
            emu.u.reg_write(S2, 0x4E4EC)
            emu.run(FLASH + 0x1FCA8, stop=FLASH + 0x1FCB6, seed_sentinels=False)
            assert emu.u.reg_read(A0) == 400, "T-10 0x1001FCB6 前应已加载 a0=400"
            assert not mon.unmute_sr_snapshots, (
                f"T-10({bt_sr}->{usb_os_sr}) 在 400 ms 枚举完成前提前解静音：{mon.unmute_sr_snapshots}"
            )

            # 3) 在 400 ms 枚举窗内模拟主机 ude 线程经真实 0x1000C4D2 -> 0x10027022 下发 UAC1 采样率
            emu.run(FLASH + 0x0C4D2, stop=DONE, args=(usb_os_sr,), seed_sentinels=True)
            assert not mon.unmute_sr_snapshots, (
                f"T-10({bt_sr}->{usb_os_sr}) 枚举窗内 0x10027022 不得提前解静音！"
            )

            # 4) 执行真实 0x1001FCB6..0x1001FCBE（v2_pop_usb_enter: mdelay(400) -> 采样率对齐检查 -> mdelay(25) -> 受控解静音）
            emu.u.reg_write(A0, 400)
            emu.run(FLASH + 0x1FCB6, stop=FLASH + 0x1FCBE, seed_sentinels=False)
            assert ("mdelay", 400) in mon.events, "T-10 未执行 mdelay(400) USB 枚举窗"
            assert len(mon.unmute_sr_snapshots) == 2, (
                f"T-10({bt_sr}->{usb_os_sr}) 枚举后应且仅应双片解静音一次：{mon.unmute_sr_snapshots}"
            )
            for chip, sr52, sr53 in mon.unmute_sr_snapshots:
                assert sr52 == sr53 == usb_os_sr, (
                    f"T-10({bt_sr}->{usb_os_sr}) 解静音时采样率未对齐：chip={chip:#x} sr52={sr52} sr53={sr53}"
                )
            assert emu.read_u(0x0002BBDF, 1) == 0, f"T-10 标志泄漏：{emu.read_u(0x0002BBDF, 1):#x}"
            # 5) 1,000 ms 后执行真实 func_process 巡检：必须 0 次入队 MSG 0x793！
            _run_func_process_1s_check(emu)
            assert 0x793 not in emu.messages, f"T-10({bt_sr}->{usb_os_sr}) 仍触发了延迟 MSG 0x793：{emu.messages}"
            total_abi += emu.abi_checked_calls

    # 额外验证 v2_pop_usb_enter 自身 SYS+0x52 != SYS+0x53 兜底分支（即使旁路直接改写 SYS+0x52）
    emu = RV32Emulator(xcod)
    mon = AcmBusMonitor(emu, enforce_p04_mute=True)
    mon.attach()
    emu.write_u(0x0002BBDF, 0, 1)
    emu.write_u(0x4E575, 0, 1)
    emu.write_u(0x4E4C0, 6, 1)
    emu.write_u(0x4E53E, 0x0A, 1)
    emu.write_u(0x4E53F, 0x00, 1)
    if is_full:
        emu.write_u(0x0002BBF6, 40, 2)
        emu.write_u(0x0002BBF8, 20, 2)
        emu.write_u(0x0002BBF5, 1, 1)
    emu.run(run_pre_va, stop=DONE, seed_sentinels=True)
    emu.u.reg_write(A0, 400)
    emu.run(FLASH + 0x1FCB6, stop=FLASH + 0x1FCBE, seed_sentinels=False)
    assert emu.read_u(0x4E53F, 1) == 0x0A and len(mon.unmute_sr_snapshots) == 2
    if is_full:
        _verify_bal_mono_p04(mon.p04_writes, 40, 20)
    total_abi += emu.abi_checked_calls

    # =========================================================================
    # T-11: 实时采样率热切 0x10027022 (48k->96k, 96k->48k, 44.1k->48k, 96k->88.2k)
    #       + MSG 0x793 (0x1001E1DA) 纵深保护 + 用户静音不变量
    # =========================================================================
    for user_muted in (0, 1):
        emu = RV32Emulator(xcod)
        mon = AcmBusMonitor(emu)
        mon.attach()
        emu.write_u(0x0002BBDF, 0, 1)
        emu.write_u(0x4E575, 0x02 if user_muted else 0x00, 1)
        emu.write_u(0x4E53E, 0x00, 1)
        emu.write_u(0x4E53F, 0x00, 1)
        if is_full:
            emu.write_u(0x0002BBF6, 40, 2)
            emu.write_u(0x0002BBF8, 20, 2)
            emu.write_u(0x0002BBF5, 1, 1)

        # (a) CRIT-01 + CRIT-02: 跨族 48k -> 96k (0x0A) 在调用线程上 0 I2C、不碰 0x2BBDF，
        #     播放态立即入队 MSG 0x793，随后由 main 线程 (0x1001E1DA) 单线程重载 96k 表 + 平衡/单声道 + 15ms + 解静音
        mon.events.clear()
        mon.p04_writes.clear()
        mon.unmute_sr_snapshots.clear()
        emu.messages.clear()
        if user_muted:
            emu.write_u(0x0002BBDF, 0x02, 1)  # 用户静音态下 ACM 已处于 POP_ACM_MUTED=1
            mon.reg04 = {0x58: 0x0E, 0x5C: 0x0E}
            mon.clean_muted = {0x58: True, 0x5C: True}
        emu.run(FLASH + 0x27022, stop=DONE, args=(0x0A,), seed_sentinels=True)
        assert not [e for e in mon.events if e[0] in ("i2c", "acm_tbl")], (
            f"T-11a CRIT-01: 0x10027022 严禁在调用线程执行位操作 I2C：{mon.events}"
        )
        assert emu.read_u(0x4E53E, 1) == 0x0A
        if user_muted:
            assert 0x793 not in emu.messages and not mon.unmute_sr_snapshots
            assert emu.read_u(0x0002BBDF, 1) == 0x02
            # 模拟 main 线程响应 1s 巡检入队的 MSG 0x793 -> 重载 96k 表但保持静音
            emu.run(FLASH + 0x1E1DA, stop=FLASH + 0x1E1E0, seed_sentinels=False)
            assert emu.read_u(0x4E53F, 1) == 0x0A
            assert not mon.unmute_sr_snapshots and mon.reg04 == {0x58: 0x0E, 0x5C: 0x0E}
            assert emu.read_u(0x0002BBDF, 1) == 0x02
        else:
            assert emu.read_u(0x4E53F, 1) == 0x0A and emu.messages == [0x793], (
                f"T-11a 跨族 48k->96k 应立即入队 MSG 0x793：{emu.messages}"
            )
            emu.run(FLASH + 0x1E1DA, stop=FLASH + 0x1E1E0, seed_sentinels=False)
            tbl_hits = [e for e in mon.events if e[0] == "acm_tbl" and e[2] == ACM_INIT_TABLE_PAIRS]
            assert len(tbl_hits) == 2, f"T-11a main 线程 MSG 0x793 应重载双片 1845 对表：{tbl_hits}"
            if is_full:
                _verify_bal_mono_p04(mon.p04_writes, 40, 20)
            assert len(mon.unmute_sr_snapshots) == 2 and mon.reg04 == {0x58: 0x03, 0x5C: 0x03}
            assert emu.read_u(0x0002BBDF, 1) == 0x00
        assert mon.page == {0x58: 0, 0x5C: 0}

        # (b) 同族 96k -> 88.2k (0x0B)：0 I2C 且不得触发 MSG 0x793
        mon.events.clear()
        mon.unmute_sr_snapshots.clear()
        emu.messages.clear()
        emu.run(FLASH + 0x27022, stop=DONE, args=(0x0B,), seed_sentinels=True)
        assert emu.read_u(0x4E53E, 1) == 0x0A and emu.read_u(0x4E53F, 1) == 0x0A
        assert not [e for e in mon.events if e[0] in ("i2c", "acm_tbl")]
        assert 0x793 not in emu.messages, "T-11b 同族 96k->88.2k 不应入队 MSG 0x793"

        # (c) 跨族 96k -> 48k (0x00)
        mon.events.clear()
        mon.p04_writes.clear()
        mon.unmute_sr_snapshots.clear()
        emu.messages.clear()
        emu.run(FLASH + 0x27022, stop=DONE, args=(0x00,), seed_sentinels=True)
        assert emu.read_u(0x4E53E, 1) == 0x00
        assert not [e for e in mon.events if e[0] in ("i2c", "acm_tbl")]
        if not user_muted:
            assert emu.messages == [0x793]
        emu.run(FLASH + 0x1E1DA, stop=FLASH + 0x1E1E0, seed_sentinels=False)
        assert emu.read_u(0x4E53F, 1) == 0x00
        assert len([e for e in mon.events if e[0] == "acm_tbl" and e[2] == ACM_INIT_TABLE_PAIRS]) == 2
        if is_full:
            _verify_bal_mono_p04(mon.p04_writes, 40, 20)

        # (d) 同族 48k -> 44.1k (0x01) -> 48k (0x00)：零 I2C、零 0x793
        for sr_c in (0x01, 0x00):
            mon.events.clear()
            emu.messages.clear()
            emu.run(FLASH + 0x27022, stop=DONE, args=(sr_c,), seed_sentinels=True)
            assert emu.read_u(0x4E53E, 1) == 0x00 and emu.read_u(0x4E53F, 1) == 0x00
            assert not [e for e in mon.events if e[0] in ("i2c", "acm_tbl")] and 0x793 not in emu.messages

        # (e) MSG 0x793 兜底路径 (0x1001E1DA..0x1001E1E0，对齐原厂 0x1001E1DA 语义：仅重载 ACM，严禁调用 stock_i2s_cfg_init 破坏 0x118/0x504)
        mon.events.clear()
        mon.p04_writes.clear()
        mon.acm_tbl_ptrs.clear()
        mon.unmute_sr_snapshots.clear()
        emu.write_u(0x4E53E, 0x0A, 1)
        emu.write_u(0x4E53F, 0x00, 1)
        emu.run(FLASH + 0x1E1DA, stop=FLASH + 0x1E1E0, seed_sentinels=False)
        assert emu.read_u(0x4E53E, 1) == 0x0A and emu.read_u(0x4E53F, 1) == 0x0A
        assert not any(e[0] == "i2s_cfg_init" for e in mon.events), (
            f"T-11e MSG 0x793 严禁调用 stock_i2s_cfg_init 覆盖 0x118=0x09/0x504=0x181：{mon.events}"
        )
        assert not any(e[0] == "rom_dac_spr_set" for e in mon.events), (
            f"T-11e MSG 0x793 不得改写 DAC/I2S 时钟：{mon.events}"
        )
        tbl_1845 = [i for i, e in enumerate(mon.events) if e[0] == "acm_tbl" and e[2] == ACM_INIT_TABLE_PAIRS]
        assert len(tbl_1845) == 2
        if is_full:
            _verify_bal_mono_p04(mon.p04_writes, 40, 20)
        if user_muted:
            assert not mon.unmute_sr_snapshots and mon.reg04 == {0x58: 0x0E, 0x5C: 0x0E}
        else:
            assert len(mon.unmute_sr_snapshots) == 2
            last_tbl_idx = tbl_1845[-1]
            first_unmute_idx = next(
                i for i, e in enumerate(mon.events) if e[0] == "i2c" and e[3] == 0x04 and e[4] == 0x03
            )
            assert last_tbl_idx < first_unmute_idx
            assert ("mdelay", 15) in mon.events[last_tbl_idx:first_unmute_idx]
        assert mon.page == {0x58: 0, 0x5C: 0}
        total_abi += emu.abi_checked_calls

    # =========================================================================
    # T-12: 全局 P04 I2C 静音硬不变量与 Page-0 归位（v2-full/v2-debug + MSG 0x793）
    # =========================================================================
    if is_full:
        for user_muted in (0, 1):
            emu = RV32Emulator(xcod)
            mon = AcmBusMonitor(emu, enforce_p04_mute=True)
            mon.attach()
            emu.custom_hooks[FLASH + 0x0E46E] = lambda e, _a: (e.ret(0), True)[1]
            emu.write_u(0x0002BBDF, 0, 1)
            emu.write_u(0x4E575, 0x02 if user_muted else 0x00, 1)
            emu.write_u(0x4E53E, 0x00, 1)
            emu.write_u(0x4E53F, 0x00, 1)

            def _send_hid(pkt: bytes) -> None:
                emu.u.mem_write(0x64000, pkt.ljust(64, b"\x00"))
                emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)

            # 1) 独立调用 v2_apply_lr_balance (HID 0x3D sub 0x01)
            mon.p04_writes.clear()
            _send_hid(bytes([0x4B, 0x01, 0x3D, 0x05, 0x01]) + struct.pack("<HH", 50, 25))
            assert all((c, r) in mon.p04_writes for c in (0x58, 0x5C) for r in range(0x7C, 0x84))
            assert mon.page == {0x58: 0, 0x5C: 0}, f"T-12 balance 后未归位 Page 0：{mon.page}"
            assert mon.reg04 == ({0x58: 0x0E, 0x5C: 0x0E} if user_muted else {0x58: 0x03, 0x5C: 0x03})

            # 2) 独立调用 v2_apply_mono_downmix(1) (HID 0x3D sub 0x02)
            mon.p04_writes.clear()
            _send_hid(bytes([0x4B, 0x01, 0x3D, 0x02, 0x02, 0x01]))
            assert all((c, r) in mon.p04_writes for c in (0x58, 0x5C) for r in range(0x20, 0x30))
            assert mon.page == {0x58: 0, 0x5C: 0}, f"T-12 mono(1) 后未归位 Page 0：{mon.page}"
            assert mon.reg04 == ({0x58: 0x0E, 0x5C: 0x0E} if user_muted else {0x58: 0x03, 0x5C: 0x03})

            # 3) stock_acm_i2s_reinit (OPT-01)：单次末尾受控解静音，全程 P04 写入均在 0x0E 下完成
            mon.p04_writes.clear()
            mon.unmute_sr_snapshots.clear()
            emu.run(FLASH + 0x1D6DA, stop=DONE, seed_sentinels=True)
            _verify_bal_mono_p04(mon.p04_writes, 50, 25)
            assert mon.page == {0x58: 0, 0x5C: 0}
            assert len(mon.unmute_sr_snapshots) == (0 if user_muted else 2)
            assert emu.read_u(0x0002BBDF, 1) == (0x02 if user_muted else 0x00)
            total_abi += emu.abi_checked_calls

    # =========================================================================
    # T-13: acm_i2s_reinit_if_dirty (0x1001D704)
    # =========================================================================
    emu = RV32Emulator(xcod)
    mon = AcmBusMonitor(emu, enforce_p04_mute=True)
    mon.attach()
    emu.write_u(0x0002BBDF, 0, 1)
    emu.write_u(0x4E575, 0, 1)
    emu.write_u(0x4E53E, 0x0A, 1)
    emu.write_u(0x4E53F, 0x0A, 1)
    emu.write_u(0x1420C, 0x8000, 2)
    # dirty == 0 -> 零操作快速返回
    emu.write_u(0x4E569, 0, 1)
    emu.run(FLASH + 0x1D704, stop=DONE, seed_sentinels=True)
    assert mon.events == [], f"T-13 dirty==0 不应产生任何 I2C/延时：{mon.events}"
    # dirty == 1 -> 清脏标志、持锁 POP_DEFER_UNMUTE、i2s_cfg_init + balance/mono + 15ms 后单次解静音
    if is_full:
        emu.write_u(0x0002BBF6, 30, 2)
        emu.write_u(0x0002BBF8, 10, 2)
        emu.write_u(0x0002BBF5, 1, 1)
    emu.write_u(0x4E569, 1, 1)
    emu.run(FLASH + 0x1D704, stop=DONE, seed_sentinels=True)
    assert emu.read_u(0x4E569, 1) == 0, "T-13 未清零脏标志 0x4E569"
    assert emu.read_u(0x1420C, 2) == 0x8298, f"T-13 0x1420C 应为 0x8298：{emu.read_u(0x1420C, 2):#x}"
    cfg_idx = mon.events.index(("i2s_cfg_init", 0x1420C))
    unm_idx = next(i for i, e in enumerate(mon.events) if e[0] == "i2c" and e[3] == 0x04 and e[4] == 0x03)
    assert cfg_idx < unm_idx and ("mdelay", 15) in mon.events[cfg_idx:unm_idx]
    if is_full:
        _verify_bal_mono_p04(mon.p04_writes, 30, 10)
    assert mon.page == {0x58: 0, 0x5C: 0} and emu.read_u(0x0002BBDF, 1) == 0
    total_abi += emu.abi_checked_calls

    # =========================================================================
    # T-14: 逆向升级冷启（Stock 1.2.5 脏 NVRAM 0x800 含 6x0xFF + 未初始化 0xC0/0xD0/0x840
    #       -> v2-lite/v2-full/v2-debug）+ BT -> USB 96k 全链路（0 Flash 写、0 E-20 发散、0 爆音）
    # =========================================================================
    nor_20k = bytearray(b"\xFF" * NVRAM_NOR_SIZE)
    emu_stock = RV32Emulator(baseline_xcod)
    _attach_real_nor_20k(emu_stock, nor_20k)
    _init_cm_on_nor_20k(emu_stock)
    # 写入 Stock 1.2.5 脏 Page 8 0x800（6 段 0xFF Off + 2 段平坦 Peaking），不写 0xC0/0xD0/0x840
    dirty_800 = bytearray(b"\x00\x07\x00\x00")
    for _ in range(6):
        dirty_800 += struct.pack(">HHBh", 1000, 0x1000, 0xFF, 0)
    dirty_800 += EXPECTED_FLAT_BAND_7B * 2
    emu_stock.u.mem_write(0x56000, bytes(dirty_800))
    emu_stock.run(FLASH + 0x308CA, stop=DONE, args=(0x56000, 0x800, 60), max_insns=1_000_000, seed_sentinels=True)
    emu_stock.run(FLASH + 0x307B8, stop=DONE, max_insns=1_000_000, seed_sentinels=True)

    # 切入新构建固件执行冷启：必须 0 次 Flash 编程/擦除、0 处 E-20 极点发散
    emu_up = RV32Emulator(xcod)
    nor_stats = _attach_real_nor_20k(emu_up, nor_20k)
    _init_cm_on_nor_20k(emu_up)
    nor_stats["programs"] = 0
    nor_stats["erases"] = 0
    ipc_caps: list[bytes] = []
    emu_up.custom_hooks[FLASH + 0x23166] = lambda e, _a: (
        ipc_caps.append(bytes(e.u.mem_read(e.u.reg_read(A0), 4 + e.u.reg_read(A1) * 20))),
        e.ret(0),
        True,
    )[2]
    emu_up.custom_hooks[FLASH + 0x215C0] = lambda e, _a: (e.ret(0), True)[1]
    emu_up.write_u(0x4E53E, 0x0A, 1)
    emu_up.write_u(0x4E53F, 0x0A, 1)
    emu_up.write_u(0x4E53B, 1, 1)
    # 1) 冷启加载 NVRAM (0x10024E34 对应 boot_nvram_load，sys_init 传入 s1=0x4E4EC)
    if is_full:
        emu_up.u.reg_write(S1, 0x4E4EC)
        emu_up.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, max_insns=1_000_000, check_callee_saved=True)
    # 2) 冷启加载 PEQ (0x10027642) 并计算 18 段 Biquad (0x10026746)
    emu_up.u.mem_write(0x24FF0, b"\x00" * 60)
    emu_up.run(FLASH + 0x27642, stop=DONE, max_insns=1_000_000, seed_sentinels=True)
    assert nor_stats["programs"] == 0 and nor_stats["erases"] == 0, (
        f"T-14 逆向升级冷启严禁写 Flash：{nor_stats}"
    )
    emu_up.run(FLASH + 0x26746, stop=DONE, max_insns=8_000_000, seed_sentinels=True)
    assert len(ipc_caps) == 2
    _, sections = _extract_18_biquads_from_ipc(ipc_caps[0])
    for idx in range(10, 16):
        assert sections[idx] == (0x08000000, 0, 0, 0, 0), f"T-14 槽 {idx} 未钳位为单位直通：{sections[idx]}"
    for idx, sec in enumerate(sections):
        _assert_biquad_stable(sec, f"T-14/slot{idx}", max_pole_radius=0.9999)

    # 3) 冷启后直接执行 BT(96k) -> USB(96k) 完整切源与 1,000 ms 巡检
    mon_up = AcmBusMonitor(emu_up, enforce_p04_mute=True)
    mon_up.attach()
    emu_up.write_u(0x0002BBDF, 0, 1)
    emu_up.write_u(0x4E575, 0, 1)
    emu_up.write_u(0x4E4C0, 6, 1)
    emu_up.run(run_pre_va, stop=DONE, seed_sentinels=True)

    emu_up.u.reg_write(S2, 0x4E4EC)
    emu_up.run(FLASH + 0x1FCA8, stop=FLASH + 0x1FCB6, seed_sentinels=False)
    assert not mon_up.unmute_sr_snapshots, "T-14 400 ms 枚举窗前不得提前解静音"
    emu_up.run(FLASH + 0x0C4D2, stop=DONE, args=(0x0A,), seed_sentinels=True)
    assert not mon_up.unmute_sr_snapshots, "T-14 枚举窗内 0x10027022 不得提前解静音"
    emu_up.u.reg_write(A0, 400)
    emu_up.run(FLASH + 0x1FCB6, stop=FLASH + 0x1FCBE, seed_sentinels=False)
    assert emu_up.read_u(0x4E53E, 1) == 0x0A and emu_up.read_u(0x4E53F, 1) == 0x0A
    assert len(mon_up.unmute_sr_snapshots) == 2 and emu_up.read_u(0x0002BBDF, 1) == 0
    _run_func_process_1s_check(emu_up)
    assert 0x793 not in emu_up.messages, f"T-14 逆向升级切 USB 96k 后误触发 MSG 0x793：{emu_up.messages}"
    total_abi += emu_up.abi_checked_calls

    # =========================================================================
    # T-15: 对抗压测 — 采样率风暴 (48k->96k->44.1k->88.2k->48k) + 故意脏 Page=4
    #       + 双重静音幂等 + 嵌套 POP_DEFER_UNMUTE 所有权（用户静音/非静音双态）
    # =========================================================================
    soft_mute_va = _decode_jal_target(xcod, 0x01D9EC)
    for user_muted in (0, 1):
        emu = RV32Emulator(xcod)
        mon = AcmBusMonitor(emu, enforce_p04_mute=True)
        mon.attach()
        emu.write_u(0x0002BBDF, 0, 1)
        emu.write_u(0x4E575, 0x02 if user_muted else 0x00, 1)
        emu.write_u(0x4E53E, 0x00, 1)
        emu.write_u(0x4E53F, 0x00, 1)
        if is_full:
            emu.write_u(0x0002BBF6, 60, 2)
            emu.write_u(0x0002BBF8, 30, 2)
            emu.write_u(0x0002BBF5, 1, 1)

        # (a) 采样率风暴：每次 0x10027022 仅更新时钟并按需入队 0x793（0 I2C），
        #     当入队 0x793 时由 main 线程执行 0x1001E1DA 并消毒故意置脏的 Page=4！
        storm = (0x00, 0x0A, 0x01, 0x0B, 0x00)
        expected_sr52 = (0x00, 0x0A, 0x00, 0x0A, 0x00)
        if user_muted:
            emu.write_u(0x0002BBDF, 0x02, 1)
            mon.reg04 = {0x58: 0x0E, 0x5C: 0x0E}
            mon.clean_muted = {0x58: True, 0x5C: True}
        for req_sr, exp_sr in zip(storm, expected_sr52):
            mon.events.clear()
            mon.p04_writes.clear()
            mon.unmute_sr_snapshots.clear()
            emu.messages.clear()
            emu.run(FLASH + 0x27022, stop=DONE, args=(req_sr,), seed_sentinels=True)
            assert emu.read_u(0x4E53E, 1) == exp_sr
            assert not [e for e in mon.events if e[0] in ("i2c", "acm_tbl")], "T-15a 0x10027022 不得在调用线程发 I2C"
            if 0x793 in emu.messages or emu.read_u(0x4E53F, 1) != exp_sr:
                mon.set_dirty_page4()
                emu.run(FLASH + 0x1E1DA, stop=FLASH + 0x1E1E0, seed_sentinels=False)
                assert emu.read_u(0x4E53F, 1) == exp_sr
                assert mon.page == {0x58: 0, 0x5C: 0}, f"T-15 风暴后未归位 Page 0：{mon.page}"
                assert (emu.read_u(0x0002BBDF, 1) & 0x01) == 0, "T-15 POP_DEFER_UNMUTE 发生泄漏"
                if user_muted:
                    assert not mon.unmute_sr_snapshots and mon.reg04 == {0x58: 0x0E, 0x5C: 0x0E}
                else:
                    assert len(mon.unmute_sr_snapshots) == 2 and mon.reg04 == {0x58: 0x03, 0x5C: 0x03}
                    assert emu.read_u(0x0002BBDF, 1) == 0

        # (b) 双重静音幂等 + 脏 Page=4 消毒：首次软静音 15 ms，连续第二次 0 ms 跳过
        mon.events.clear()
        mon.set_dirty_page4()
        if user_muted:
            # 先重置为未静音以测量首次软静音
            emu.write_u(0x0002BBDF, 0, 1)
            mon.reset_playing()
            mon.set_dirty_page4()
        emu.run(soft_mute_va, stop=DONE, seed_sentinels=True)
        assert mon.events.count(("mdelay", 15)) == 1 and mon.both_cleanly_muted()
        mon.events.clear()
        emu.run(soft_mute_va, stop=DONE, seed_sentinels=True)
        assert mon.events == [], f"T-15 双重软静音未幂等跳过：{mon.events}"

        # (c) 外层已持锁 POP_DEFER_UNMUTE 时，内层执行 0x1001D6DA / 0x10027022 / 0x1001E1DA 绝不可提前解静音且不破坏 bit0
        mon.events.clear()
        mon.unmute_sr_snapshots.clear()
        emu.write_u(0x0002BBDF, 0x01 | 0x02, 1)  # 外层持有 POP_DEFER_UNMUTE + 已软静音
        emu.run(FLASH + 0x1D6DA, stop=DONE, seed_sentinels=True)
        assert (emu.read_u(0x0002BBDF, 1) & 0x01) == 0x01, "T-15 内层 acm_i2s_reinit 破坏了外层 POP_DEFER_UNMUTE"
        assert not mon.unmute_sr_snapshots, "T-15 内层 acm_i2s_reinit 提前解静音"
        emu.run(FLASH + 0x27022, stop=DONE, args=(0x0A,), seed_sentinels=True)
        assert (emu.read_u(0x0002BBDF, 1) & 0x01) == 0x01, "T-15 内层 0x10027022 破坏了外层 POP_DEFER_UNMUTE"
        assert not mon.unmute_sr_snapshots, "T-15 内层 0x10027022 提前解静音"
        if is_full:
            emu.run(FLASH + 0x1E1DA, stop=FLASH + 0x1E1E0, seed_sentinels=False)
            assert (emu.read_u(0x0002BBDF, 1) & 0x01) == 0x01, "T-15 内层 MSG 0x793 破坏了外层 POP_DEFER_UNMUTE"
            assert not mon.unmute_sr_snapshots, "T-15 内层 MSG 0x793 提前解静音"
        # 归还最外层测试状态后执行完整最外层 reinit，必须彻底释放 POP_DEFER_UNMUTE（零卡死静音）
        emu.write_u(0x0002BBDF, 0x02, 1)
        mon.unmute_sr_snapshots.clear()
        emu.run(FLASH + 0x1D6DA, stop=DONE, seed_sentinels=True)
        assert (emu.read_u(0x0002BBDF, 1) & 0x01) == 0
        if user_muted:
            assert not mon.unmute_sr_snapshots and emu.read_u(0x0002BBDF, 1) == 0x02
        else:
            assert len(mon.unmute_sr_snapshots) == 2 and emu.read_u(0x0002BBDF, 1) == 0
        total_abi += emu.abi_checked_calls

    from .checks_sr_reinit import run_sr_reinit_regression_tests

    sr_reinit_res = run_sr_reinit_regression_tests(xcod, is_full)
    total_abi += sr_reinit_res.pop("sr_reinit_abi_checked_calls")

    return {
        "t10_unstubbed_usb_400ms_zero_msg793_ok": True,
        "t11_live_sr_and_msg793_ok": True,
        "t12_global_p04_mute_invariant_ok": is_full,
        "t13_reinit_if_dirty_ok": True,
        "t14_reverse_upgrade_cold_boot_ok": True,
        "t15_sr_storm_nested_defer_page0_ok": True,
        **sr_reinit_res,
        "stress_abi_checked_calls": total_abi,
    }
