"""自定义固件 v2 Module D 防蓝灯假死与 OTA 断连复位门禁验证（Case U-05）。"""
from __future__ import annotations

import struct

from .emulator import RV32Emulator
from .rom_stubs import (
    A0,
    A1,
    A2,
    A3,
    A4,
    A5,
    DONE,
    FLASH,
    PC,
    RA,
    S1,
    STOCK_SW_RESET_KICK_BYTES,
    SW_RESET_KICK_RAM_END,
    SW_RESET_KICK_RAM_START,
    UC_HOOK_CODE,
    UC_HOOK_MEM_READ,
    UC_HOOK_MEM_WRITE,
)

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
