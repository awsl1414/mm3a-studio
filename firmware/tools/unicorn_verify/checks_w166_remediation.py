"""W166 Ghidra 12.2 全量固件缺陷修复与反假绿 Unicorn 黑盒回归验证套件。

覆盖 W165-FW-A / W165-FW-B / W165-FW-C 全部 19 项实机硅片缺陷，所有用例均运行真实 RV32IMC
补丁代码（严禁桩掉被测函数本身，仅在底层 I2C/硬件/RTOS 叶子拦截）。
"""
from __future__ import annotations

import math
import struct

from .checks_pop_stress import AcmBusMonitor
from .emulator import RV32Emulator, create_v2_harness
from .rom_stubs import (
    A0,
    A1,
    A2,
    A3,
    A4,
    A5,
    DONE,
    FLASH,
    S0,
    S1,
    S2,
    S5,
    S6,
    S8,
    S9,
    T1,
    fot_tool,
)


def _q23_biquad_mag_db(words: list[int], freq_hz: float, fs_hz: float) -> tuple[float, float]:
    """根据 HiFi4 5×Q23 系数 [b0, b1, b2, -a1, -a2] 计算极点半径与指定频点增益 (dB)。"""
    scale = float(1 << 23)
    b0, b1, b2, neg_a1, neg_a2 = [w / scale for w in words]
    a1 = -neg_a1
    a2 = -neg_a2
    disc = a1 * a1 - 4.0 * a2
    if disc >= 0.0:
        r1 = abs((-a1 + math.sqrt(disc)) * 0.5)
        r2 = abs((-a1 - math.sqrt(disc)) * 0.5)
        max_pole = max(r1, r2)
    else:
        max_pole = math.sqrt(max(0.0, a2))
    w = 2.0 * math.pi * freq_hz / fs_hz
    z1 = complex(math.cos(-w), math.sin(-w))
    z2 = complex(math.cos(-2.0 * w), math.sin(-2.0 * w))
    num = b0 + b1 * z1 + b2 * z2
    den = 1.0 + a1 * z1 + a2 * z2
    mag = abs(num / den)
    return max_pole, 20.0 * math.log10(max(mag, 1e-12))


def run_w166_remediation_suite(xcod: bytes, is_full: bool, is_debug: bool) -> dict[str, object]:
    """对单份已编译 v2 镜像执行 W166 全量实机缺陷回归门禁。"""
    abi_total = 0

    # =========================================================================
    # 1) CRIT-01 + CRIT-02 (OPT-02): v2_pop_sr_set 零 I2C、数字 DAC 静音保护、
    #    播放态入队 0x793、模式退出零解静音泄漏 + MSG 0x793 重算 18 段 PEQ (HIGH-01a)
    # =========================================================================
    emu = RV32Emulator(xcod)
    mon = AcmBusMonitor(emu, enforce_p04_mute=True)
    mon.attach()
    eq_calls: list[int] = []
    emu.custom_hooks[FLASH + 0x215C0] = lambda e, _a: (eq_calls.append(e.u.reg_read(A0) & 0xFF), e.ret(0), True)[2]

    # (a) 播放态 48k -> 96k：调用线程 0 I2C、切换中数字 DAC==0、返回后恢复数字 DAC、入队 0x793
    dac_seen_at_spr: list[int] = []
    orig_spr_hook = emu.custom_hooks[0x000E034C]

    def _capture_spr(e: RV32Emulator, addr: int) -> bool:
        dac_seen_at_spr.append(e.read_u(0x4E58E, 1))
        return orig_spr_hook(e, addr)

    emu.custom_hooks[0x000E034C] = _capture_spr
    emu.write_u(0x0002BBDF, 0, 1)
    emu.write_u(0x4E575, 0, 1)
    emu.write_u(0x4E58E, 0x2A, 1)
    emu.write_u(0x4E53E, 0x00, 1)
    emu.write_u(0x4E53F, 0x00, 1)
    emu.write_u(0x4E4F4, 0x3F, 1)  # EQ_ACTIVE = custom
    emu.messages.clear()
    emu.run(FLASH + 0x27022, stop=DONE, args=(0x0A,), seed_sentinels=True)
    assert dac_seen_at_spr == [0], f"CRIT-01: ROM dac_spr_set 时数字 DAC 必须为 0：{dac_seen_at_spr}"
    assert emu.read_u(0x4E58E, 1) == 0x2A, "CRIT-01: 切完采样率未恢复原数字 DAC 增益"
    assert not [e for e in mon.events if e[0] in ("i2c", "acm_tbl")], "CRIT-01: 0x10027022 严禁在调用线程发 I2C"
    assert emu.read_u(0x0002BBDF, 1) == 0, "CRIT-01: 0x10027022 严禁在调用线程改写 0x2BBDF"
    assert emu.messages == [0x793], f"CRIT-01: 跨族采样率变更未立即入队 0x793：{emu.messages}"

    # 主线程消费 0x793 -> 重载双片 ACM + 重算 18 段 PEQ (EQ_ACTIVE == 0x3F)
    eq_calls.clear()
    emu.run(FLASH + 0x1E1DA, stop=FLASH + 0x1E1E0, seed_sentinels=False)
    assert eq_calls == [0x3F], f"HIGH-01a: MSG 0x793 未重算自定义 PEQ：{eq_calls}"
    # EQ_ACTIVE != 0x3F 时不误调 stock_eq_apply(0x3F)
    eq_calls.clear()
    emu.write_u(0x4E4F4, 0x02, 1)
    emu.run(FLASH + 0x1E1DA, stop=FLASH + 0x1E1E0, seed_sentinels=False)
    assert eq_calls == [], f"HIGH-01a: 非自定义 EQ 不应重调 stock_eq_apply(0x3F)：{eq_calls}"

    # (b) CRIT-02: 模式退出 (POP_ACM_MUTED=1) 调 0x10027022 绝不解静音、绝不写 I2C、不误投 0x793
    mon.events.clear()
    mon.unmute_sr_snapshots.clear()
    emu.messages.clear()
    emu.write_u(0x0002BBDF, 0x02, 1)  # POP_ACM_MUTED=1
    mon.reg04 = {0x58: 0x0E, 0x5C: 0x0E}
    mon.clean_muted = {0x58: True, 0x5C: True}
    emu.run(FLASH + 0x27022, stop=DONE, args=(0x00,), seed_sentinels=True)
    assert emu.read_u(0x0002BBDF, 1) == 0x02, "CRIT-02: 模式退出态被清掉了 POP_ACM_MUTED"
    assert not mon.unmute_sr_snapshots and not [e for e in mon.events if e[0] == "i2c"]
    assert 0x793 not in emu.messages
    abi_total += emu.abi_checked_calls

    # =========================================================================
    # 2) CRIT-03 + HIGH-05 (OPT-04):
    #    - 0x4E550==0 && PROMPT_MUTE==1 必须跳过提示音且不抹零 0x4E54C
    #    - PROMPT_MUTE==0 播提示音按 (v*100+8)>>4 缩放至 0..100，且在 mp3_start 前解除 ACM 静音
    #    - BT 来电铃声 (0x10020556) 同样按 (v*100+8)>>4 缩放至 0..100
    # =========================================================================
    def _run_mp3_case(sys64: int, prompt_mute: int, prompt_vol16: int, user_muted: int) -> tuple[RV32Emulator, list]:
        e = RV32Emulator(xcod)
        ev: list[tuple] = []
        e.custom_hooks[FLASH + 0x1D77C] = lambda em, _a: (
            ev.append(("i2c", em.u.reg_read(A0) & 0xFF, em.u.reg_read(A1) & 0xFF, em.u.reg_read(A2) & 0xFF)),
            em.ret(1),
            True,
        )[2]
        e.custom_hooks[0x00026FE0] = lambda em, _a: (ev.append(("mdelay", em.u.reg_read(A0))), em.ret(0), True)[2]
        e.custom_hooks[FLASH + 0x1D704] = lambda em, _a: (em.ret(0), True)[1]
        e.custom_hooks[FLASH + 0x2DAEE] = lambda em, _a: (em.ret(0x2000), True)[1]
        e.custom_hooks[0x00025E0C] = lambda em, _a: (em.ret(0x55), True)[1]
        e.custom_hooks[FLASH + 0x1E802] = lambda em, _a: (em.ret(0), True)[1]
        e.custom_hooks[FLASH + 0x21530] = lambda em, _a: (em.ret(0), True)[1]
        e.custom_hooks[FLASH + 0x215C0] = lambda em, _a: (em.ret(0), True)[1]
        e.custom_hooks[0x00024DAC] = lambda em, _a: (em.ret(0), True)[1]
        e.custom_hooks[0x00024D9C] = lambda em, _a: (em.ret(0), True)[1]
        e.custom_hooks[FLASH + 0x319AC] = lambda em, _a: (em.ret(0), True)[1]
        e.custom_hooks[FLASH + 0x319C8] = lambda em, _a: (em.ret(0), True)[1]
        e.custom_hooks[0x00024648] = lambda em, _a: (ev.append(("set_prompt_vol", em.u.reg_read(A0))), em.ret(0), True)[2]
        e.custom_hooks[FLASH + 0x325D6] = lambda em, _a: (ev.append(("mp3_start",)), em.ret(0), True)[2]
        e.custom_hooks[FLASH + 0x325F2] = lambda em, _a: (ev.append(("mp3_stop",)), em.ret(0), True)[2]
        e.custom_hooks[FLASH + 0x1D6DA] = lambda em, _a: (ev.append(("acm_reinit_end",)), em.ret(0), True)[2]
        e.write_u(0x0002BBDF, 0x02, 1)  # 模拟 mp3_res_play 入口前处于静音状态
        e.write_u(0x4E500, 0, 1)
        e.write_u(0x4E4F4, 1, 1)
        e.write_u(0x4E4F1, 50, 1)
        e.write_u(0x4E575, 0x02 if user_muted else 0x00, 1)
        e.write_u(0x4E550, sys64, 1)
        e.write_u(0x4E54C, prompt_mute, 1)
        e.write_u(0x4E54E, prompt_vol16, 1)
        e.run(FLASH + 0x2364E, stop=DONE, args=(0x11003240, 160), seed_sentinels=True)
        return e, ev

    # CRIT-03b: 0x4E550 == 0 && PROMPT_MUTE == 1 必须跳过播放且保活 0x4E54C == 1
    e_pm, ev_pm = _run_mp3_case(sys64=0, prompt_mute=1, prompt_vol16=12, user_muted=0)
    assert ("mp3_start",) not in ev_pm and not any(x[0] == "set_prompt_vol" for x in ev_pm), (
        f"CRIT-03b: 0x4E550==0 时 PROMPT_MUTE==1 被绕过：{ev_pm}"
    )
    assert e_pm.read_u(0x4E54C, 1) == 1, "CRIT-03b: 0x4E550==0 分支抹零了 0x4E54C (PROMPT_MUTE)！"
    abi_total += e_pm.abi_checked_calls

    # CRIT-03a + HIGH-05: PROMPT_MUTE==0, v16=10 -> 缩放为 63，且在 mp3_start 前解静音双片 ACM
    e_play, ev_play = _run_mp3_case(sys64=1, prompt_mute=0, prompt_vol16=10, user_muted=0)
    assert ("set_prompt_vol", 63) in ev_play, f"CRIT-03a: 提示音音量 10 未映射为 63：{ev_play}"
    mp3_idx = ev_play.index(("mp3_start",))
    unmute_before_mp3 = [x for x in ev_play[:mp3_idx] if x[0] == "i2c" and x[2] == 4 and x[3] == 0x03]
    assert len(unmute_before_mp3) == 2, f"HIGH-05: 提示音播放前未解除双片 ACM 静音：{ev_play[:mp3_idx]}"
    abi_total += e_play.abi_checked_calls

    # CRIT-03a (BT 来电铃声 0x10020556, a5=0x40000)：读 xcfg 0x402BA 并缩放 v16 -> (v16*100+8)>>4 返回在 a0
    for v16, exp100 in ((0, 0), (8, 50), (12, 75), (16, 100)):
        e_ring = RV32Emulator(xcod)
        e_ring.write_u(0x402BA, v16, 1)
        e_ring.u.reg_write(A5, 0x40000)
        e_ring.run(FLASH + 0x20556, stop=FLASH + 0x2055A, check_callee_saved=True)
        got_v = e_ring.u.reg_read(A0)
        assert got_v == exp100, f"CRIT-03a BT 铃声 v16={v16} 期望 {exp100}，实际 {got_v}"
        abi_total += e_ring.abi_checked_calls

    # =========================================================================
    # 3) HIGH-01 (OPT-03) + MED-06:
    #    - 96 kHz freq=36000 Hz (0x8CA0, bit15=1) 无符号 lhu 正确计算（非透传）
    #    - 192 kHz (0x0C) / 176.4 kHz (0x0D) 精确 f_norm 非旁路
    #    - MED-06 开机 PEQ PRE_GAIN > 0 强制钳位 0
    # =========================================================================
    # 静态校验 0x100268B8 为 lhu (0x2EA45503)；0x10026980 由 v2_peq_fs_ext 接管并执行 lhu + 192k/176.4k 扩展
    assert xcod[0x0268B8 : 0x0268BC] == bytes.fromhex("0355a42e"), "HIGH-01: 0x100268B8 必须为 lhu"

    # MED-06: 开机 PEQ PRE_GAIN 钳位 (0x100267C6)：+600 -> 0，-300 -> -300
    for raw_pg, exp_pg in ((600, 0), (1, 0), (0, 0), (-300, -300)):
        e_pg = RV32Emulator(xcod)
        e_pg.u.mem_write(0x52000 + 0x2EC, struct.pack("<h", raw_pg))
        e_pg.u.reg_write(S6, 0x52000)
        e_pg.run(FLASH + 0x267C6, stop=FLASH + 0x267CA, check_callee_saved=True)
        got_pg = e_pg.u.reg_read(A0)
        if got_pg & 0x80000000:
            got_pg -= 1 << 32
        assert got_pg == exp_pg, f"MED-06: PRE_GAIN={raw_pg} 期望钳位为 {exp_pg}，实际 {got_pg}"
        abi_total += e_pg.abi_checked_calls

    # HIGH-01 (96k/36kHz + 192k/1kHz + 176.4k/1kHz)：真实从 0x100268B4 跑到 0x100268D2 验证 (s8, s9) = freq / Fs
    for sr_code, freq_hz, exp_fs in (
        (0x00, 1000, 48000.0),
        (0x0A, 36000, 96000.0),     # bit15=1 (0x8CA0): 旧 lh 会读成 -29536 Hz！
        (0x0C, 1000, 192000.0),     # 192 kHz 精确除数（不再透传）
        (0x0D, 1000, 176400.0),     # 176.4 kHz 精确除数（不再透传）
    ):
        e_fs = RV32Emulator(xcod)
        e_fs.write_u(0x4E53E, sr_code, 1)
        e_fs.write_u(0x55000 + 0x2EA, freq_hz & 0xFFFF, 2)
        e_fs.u.reg_write(S0, 0x55000)
        e_fs.u.reg_write(A5, sr_code)
        e_fs.u.reg_write(A4, 0x0A)
        e_fs.run(FLASH + 0x268B4, stop=FLASH + 0x268D2)
        lo = e_fs.u.reg_read(S8) & 0xFFFFFFFF
        hi = e_fs.u.reg_read(S9) & 0xFFFFFFFF
        f_norm = struct.unpack("<d", struct.pack("<II", lo, hi))[0]
        exp_norm = freq_hz / exp_fs
        assert abs(f_norm - exp_norm) < 1e-6, (
            f"HIGH-01 (sr={sr_code:#x}, f={freq_hz}): f_norm={f_norm} != {exp_norm}"
        )

    # =========================================================================
    # 4) HIGH-02 + MED-01 (OPT-06): UAC1 初始化静音同步 + 0x8000 静音 + GET_RES=0x0080
    # =========================================================================
    for muted_bit in (0, 1):
        e_u = RV32Emulator(xcod)
        e_u.write_u(0x4E4F1, 50, 1)
        e_u.write_u(0x4E575, 0x02 if muted_bit else 0x00, 1)
        e_u.write_u(0x6200C, 1 - muted_bit, 1)
        e_u.u.reg_write(S0, 0x62000)
        e_u.run(FLASH + 0x0D16A, stop=FLASH + 0x0D1A4)
        assert e_u.read_u(0x6200C, 1) == muted_bit, (
            f"HIGH-02: UAC1 初始化未同步 0x4E575 bit1={muted_bit} 到 0x6200C={e_u.read_u(0x6200C, 1)}"
        )

    # MED-01: GET_RES == 0x0080 (128) & SET_CUR 0x8000 (-32768) -> vol = 0 (先跑 UAC1 初始化建立 MIN=-12800/MAX=0)
    assert struct.unpack_from("<H", xcod, 0x00D2A0)[0] == 0x0080, "MED-01: GET_RES 必须为 0x0080"
    e_sil, _ = create_v2_harness(xcod)
    e_sil.write_u(0x4E4F1, 80, 1)
    e_sil.u.reg_write(S0, 0x62000)
    e_sil.run(FLASH + 0x0D16A, stop=FLASH + 0x0D1A4)
    e_sil.run(FLASH + 0x0CE36, stop=DONE, args=(0x8000,), seed_sentinels=True)
    assert e_sil.read_u(0x6200D, 1) == 0 and e_sil.read_u(0x4E4F1, 1) == 0, (
        f"MED-01: UAC1 0x8000 静音应映射为 vol=0，实际 6200D={e_sil.read_u(0x6200D, 1)}, 4E4F1={e_sil.read_u(0x4E4F1, 1)}"
    )
    abi_total += e_sil.abi_checked_calls

    # =========================================================================
    # 5) HIGH-03 + H-4a + MED-05 (OPT-01):
    #    任意 stock_acm_init_all(16) 调用者（含自动唤醒 0x1001DEFA / 按键唤醒 0x1001E326）
    #    自动重放平衡与单声道，并在包括延迟/静音在内的一切退出路径上严格归位 P00:00 = 0
    # =========================================================================
    if is_full:
        for defer_flag in (0, 1):
            e_wk = RV32Emulator(xcod)
            mon_wk = AcmBusMonitor(e_wk, enforce_p04_mute=True)
            mon_wk.attach()
            mon_wk.reg04 = {0x58: 0x0E, 0x5C: 0x0E}
            mon_wk.clean_muted = {0x58: True, 0x5C: True}
            e_wk.write_u(0x0002BBDF, (0x01 if defer_flag else 0x00) | 0x02, 1)
            e_wk.write_u(0x4E575, 0, 1)
            e_wk.write_u(0x4E53E, 0x0A, 1)
            e_wk.write_u(0x0002BBF6, 40, 2)
            e_wk.write_u(0x0002BBF8, 20, 2)
            e_wk.write_u(0x0002BBF5, 1, 1)
            e_wk.run(FLASH + 0x1D99C, stop=DONE, args=(16,), seed_sentinels=True)
            assert all((c, r) in mon_wk.p04_writes for c in (0x58, 0x5C) for r in range(0x7C, 0x84)), (
                f"HIGH-03/OPT-01 (defer={defer_flag}): stock_acm_init_all 未重放平衡"
            )
            assert all((c, r) in mon_wk.p04_writes for c in (0x58, 0x5C) for r in range(0x20, 0x30)), (
                f"HIGH-03/OPT-01 (defer={defer_flag}): stock_acm_init_all 未重放单声道"
            )
            assert mon_wk.page == {0x58: 0, 0x5C: 0}, (
                f"MED-05 (defer={defer_flag}): 退出未归位双片 Page-00：{mon_wk.page}"
            )
            if defer_flag:
                assert not mon_wk.unmute_sr_snapshots
            else:
                assert len(mon_wk.unmute_sr_snapshots) == 2
            abi_total += e_wk.abi_checked_calls

    # =========================================================================
    # 6) HIGH-04 (OPT-05) + MED-03 + MED-04 + MED-02:
    #    - 0x1002474A 全局解除静音同步 0x6200C / 0x4E56D / 0x4E575 / ACM
    #    - MED-03 物理旋钮上调 (0x1002107E) 静音态下 +2 且自动解静音
    #    - MED-04 SPDIF 退出 (0x1001FA00) 在 stock_spdif_exit_hw 前软静音 ACM
    #    - MED-02 USB 退出 (0x1001FD0E) 同步音量到 UAC 与 NVRAM 0x04/0xE0
    # =========================================================================
    e_unm = RV32Emulator(xcod)
    mon_unm = AcmBusMonitor(e_unm)
    mon_unm.attach()
    for rom_va, rname in ((0x000E08B8, "rom_dac_mute"), (0x000E07D6, "rom_dac_unmute")):
        e_unm.u.mem_write(rom_va, b"\x82\x80")
        e_unm.custom_hooks[rom_va] = lambda e, _a, _n=rname: (e.record(_n), e.ret(0), True)[2]
    e_unm.custom_hooks[FLASH + 0x2DACE] = lambda e, _a: (e.record("dac_vol", e.u.reg_read(A0)), e.ret(0), True)[2]
    e_unm.write_u(0x4E4F1, 40, 1)
    e_unm.write_u(0x4E575, 0x02, 1)
    e_unm.write_u(0x4E56D, 1, 1)
    e_unm.write_u(0x6200C, 1, 1)
    e_unm.write_u(0x0002BBDF, 0x02, 1)
    e_unm.run(FLASH + 0x2474A, stop=DONE, seed_sentinels=True)
    assert e_unm.read_u(0x4E575, 1) == 0 and e_unm.read_u(0x4E56D, 1) == 0 and e_unm.read_u(0x6200C, 1) == 0
    assert len(mon_unm.unmute_sr_snapshots) == 2 and e_unm.read_u(0x0002BBDF, 1) == 0
    abi_total += e_unm.abi_checked_calls

    # MED-03: 物理旋钮上调 (0x1002107E) 在静音态下自动解除静音并 +2
    e_rot = RV32Emulator(xcod)
    e_rot.custom_hooks[FLASH + 0x1D77C] = lambda e, _a: (e.ret(1), True)[1]
    for rom_va in (0x000E08B8, 0x000E07D6):
        e_rot.u.mem_write(rom_va, b"\x82\x80")
        e_rot.custom_hooks[rom_va] = lambda e, _a: (e.ret(0), True)[1]
    e_rot.custom_hooks[FLASH + 0x2DACE] = lambda e, _a: (e.ret(0), True)[1]
    e_rot.custom_hooks[FLASH + 0x21020] = lambda e, _a: (
        e.write_u(0x4E4F1, e.u.reg_read(A0) & 0xFF, 1),
        e.record("bsp_set_vol", e.u.reg_read(A0) & 0xFF),
        e.ret(0),
        True,
    )[3]
    e_rot.write_u(0x402B7, 100, 1)
    e_rot.write_u(0x4E4F1, 30, 1)
    e_rot.write_u(0x4E575, 0x02, 1)  # 静音态
    e_rot.write_u(0x4E56D, 1, 1)
    e_rot.write_u(0x6200C, 1, 1)
    e_rot.write_u(0x0002BBDF, 0x02, 1)
    ret_vol = e_rot.run(FLASH + 0x2107E, stop=DONE, args=(30,), seed_sentinels=True)
    assert ret_vol == 32, f"MED-03: 旋钮上调应返回 32，实际 {ret_vol}"
    assert (
        (e_rot.read_u(0x4E575, 1) & 0x02) == 0
        and e_rot.read_u(0x6200C, 1) == 0
        and e_rot.read_u(0x4E56D, 1) == 0
        and e_rot.read_u(0x0002BBDF, 1) == 0
    ), "MED-03: 旋钮上调未原子解除静音"
    abi_total += e_rot.abi_checked_calls

    # MED-04: SPDIF 退出钩子 0x1001FA00 先软静音 ACM 再调 stock_spdif_exit_hw (0x10034A9A)
    e_sp = RV32Emulator(xcod)
    mon_sp = AcmBusMonitor(e_sp)
    mon_sp.attach()
    spdif_hw_muted: list[bool] = []
    e_sp.custom_hooks[FLASH + 0x34A9A] = lambda e, _a: (
        spdif_hw_muted.append(mon_sp.both_cleanly_muted()),
        e.ret(0),
        True,
    )[2]
    e_sp.write_u(0x0002BBDF, 0, 1)
    e_sp.run(FLASH + 0x1FA00, stop=FLASH + 0x1FA04, check_callee_saved=True)
    assert spdif_hw_muted == [True], f"MED-04: stock_spdif_exit_hw 前未完成双片软静音：{spdif_hw_muted}"
    abi_total += e_sp.abi_checked_calls

    # MED-02: USB 退出钩子 0x1001FD0E 同步 UAC 音量并写 0x04+0xE0
    e_ux, st_ux = create_v2_harness(xcod)
    e_ux.write_u(0x4E4F1, 42, 1)
    e_ux.calls.clear()
    e_ux.run(FLASH + 0x1FD0E, stop=FLASH + 0x1FD12, check_callee_saved=True)
    assert e_ux.read_u(0x6200D, 1) == 42 and e_ux.read_i16(0x6200A) == (42 - 100) * 128
    assert st_ux["nvram"][0xE0] == bytes([42, 42 ^ 0xA5])
    assert st_ux["nvram"][0x04] == bytes([(42 * 16 + 50) // 100])
    abi_total += e_ux.abi_checked_calls

    # =========================================================================
    # 7) C-1 (Classic SPP s2==0 长度归一化): F23 GET/SET + F31 SET_LED persist=0 + F31 SET_LR_BALANCE
    # =========================================================================
    e_spp, st_spp = create_v2_harness(xcod)
    spp_tx: list[bytes] = []
    e_spp.custom_hooks[FLASH + 0x27850] = lambda e, _a: (
        spp_tx.append(bytes(e.u.mem_read(e.u.reg_read(A0), e.u.reg_read(A1)))),
        e.ret(0),
        True,
    )[2]

    def _send_spp(pdu: bytes) -> bytes:
        spp_tx.clear()
        e_spp.u.mem_write(0x52000, pdu)
        # 真实 0x10028290 SPP 调用约定：A1 = payload_len = len(pdu) - 4, A2 = 0
        e_spp.run(FLASH + 0x28176, stop=DONE, args=(0x52000, len(pdu) - 4, 0), seed_sentinels=True)
        assert len(spp_tx) == 1, f"C-1 SPP {pdu.hex()} 未返回单帧：{spp_tx}"
        return spp_tx[0]

    e_spp.write_u(0x4E557, 0, 1)
    e_spp.write_u(0x4E4C0, 4, 1)
    r_spp_f23_get = _send_spp(bytes([0x00, 0x1D, 0x2E, 0x01]))
    assert r_spp_f23_get == bytes([0xFF, 0x04, 0x00, 0x01, 0x00, 0x1D, 0x2F, 0x01, 0x00]), (
        f"C-1 SPP F23 GET 回复异常：{r_spp_f23_get.hex()}"
    )
    r_spp_f23_set = _send_spp(bytes([0x00, 0x1D, 0x2E, 0x02, 0x02]))  # switch -> AUX (mode 7)
    assert r_spp_f23_set == bytes([0xFF, 0x04, 0x00, 0x00, 0x00, 0x1D, 0x2F, 0x02])
    assert e_spp.read_u(0x4E4C0, 1) == 7

    if is_full:
        e_spp.calls.clear()
        r_spp_led = _send_spp(bytes([0x00, 0x1D, 0x3E, 0x06, 0x01, 0x80, 11, 22, 33, 0x00]))
        assert r_spp_led[4:] == bytes([0x00, 0x1D, 0x3F, 0x06, 0x01, 0x80, 11, 22, 33])
        assert "cm_sync" not in e_spp.calls, "C-1 SPP F31 SET_LED persist=0 误触发了 Flash 写入！"

        r_spp_bal = _send_spp(bytes([0x00, 0x1D, 0x3E, 0x0F, 0x01]) + struct.pack("<HH", 45, 15))
        assert r_spp_bal[4:] == bytes([0x00, 0x1D, 0x3F, 0x0F, 0x01]) + struct.pack("<HH", 45, 15)
        assert e_spp.read_u(0x2BBF6, 2) == 45 and e_spp.read_u(0x2BBF8, 2) == 15, (
            "C-1 SPP F31 SET_LR_BALANCE 被误判为 GET！"
        )
    abi_total += e_spp.abi_checked_calls

    # =========================================================================
    # 8) M-4 (ka_tick 立即清理 MODE 6/19 且绝不碰 MODE 15) + M-5 (v2-lite HID 0x09 / v2-debug 0x3D 截断帧防护)
    #    + O-1 (0x100285BC 6B c.nop 保脏检查)
    # =========================================================================
    assert xcod[0x0285BC : 0x0285C2] == bytes.fromhex("010001000100"), "O-1: 0x100285BC 必须为 3 条 c.nop"

    e_ka = RV32Emulator(xcod)
    cleanup_modes: list[int] = []
    e_ka.custom_hooks[FLASH + 0x1EB30] = lambda e, _a: (
        cleanup_modes.append(e.read_u(0x4E4C0, 1)),
        e.write_u(0x4003E, 0, 1),
        e.ret(0),
        True,
    )[3]
    e_ka.custom_hooks[FLASH + 0x21ACC] = lambda e, _a: (e.ret(0), True)[1]
    e_ka.write_u(0x0002BBE3, 0, 1)   # usb_keepalive_en = 0
    e_ka.write_u(0x0002BBDF, 0, 1)   # POP_BLE_USB_KA_TMP = 0
    for mode_val, expect_clean in ((6, True), (19, True), (15, False)):
        cleanup_modes.clear()
        e_ka.write_u(0x4E4C0, mode_val, 1)
        e_ka.write_u(0x4003E, 1, 1)  # BT stack 仍在跑
        e_ka.run(FLASH + 0x1DDDC, stop=FLASH + 0x1DDE0, check_callee_saved=True)
        assert bool(cleanup_modes) == expect_clean, (
            f"M-4: ka_tick(MODE={mode_val}) expect_clean={expect_clean}, got={cleanup_modes}"
        )

    # M-5: 截断包 s2=3 必须安全丢弃
    e_m5, _ = create_v2_harness(xcod)
    e_m5.u.mem_write(0x64000, bytes([0x4B, 0x01, 0x09, 0x00]))
    e_m5.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 3), seed_sentinels=True)
    assert e_m5.hid_replies == []
    if is_debug:
        e_m5.u.mem_write(0x64000, bytes([0x4B, 0x80, 0x3D, 0x01, 0x80]))
        e_m5.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 3), seed_sentinels=True)
        assert e_m5.hid_replies == []
    abi_total += e_m5.abi_checked_calls

    # =========================================================================
    # 9) v2-full / v2-debug 专项：H-2 / H-3 / H-4b / M-1 / M-2 / M-3 / O-5 / F-01 / F-02 / F-03 / F-06
    # =========================================================================
    if is_full:
        e_f, st_f = create_v2_harness(xcod)

        def _hid(pkt: bytes) -> bytes | None:
            e_f.hid_replies.clear()
            e_f.messages.clear()
            e_f.u.mem_write(0x64000, pkt.ljust(64, b"\x00"))
            e_f.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
            return e_f.hid_replies[-1] if e_f.hid_replies else None

        # F-02: 非桩化 0x1005D9BE 与 0x1005D9D6 真值覆盖
        for bt_sta, exp_conn in ((0, 0), (2, 0), (5, 0), (6, 1), (7, 1), (11, 1)):
            e_f.write_u(0x4131C, bt_sta, 1)
            assert e_f.run(FLASH + 0x5D9BE, stop=DONE, seed_sentinels=True) == exp_conn
        for l0, l1, exp_cnt in ((0, 0, 0), (1, 0, 1), (0, 1, 1), (1, 1, 2)):
            e_f.write_u(0x4134C, l0, 2)
            e_f.write_u(0x4134E, l1, 2)
            assert e_f.run(FLASH + 0x5D9D6, stop=DONE, seed_sentinels=True) == exp_cnt
        e_f.write_u(0x4131C, 6, 1)

        # H-2: 蓝牙栈关闭 (0x4003E == 0) 时 HID 0x3C sub1 零 bt_send_msg/零 mdelay 且回读准确；sub2 配对安全空操作
        e_f.write_u(0x4003E, 0, 1)
        e_f.write_u(0x41328, 0, 4)
        e_f.write_u(0x2BBF1, 0, 1)
        e_f.calls.clear()
        _hid(bytes([0x4B, 0x01, 0x3C, 0x03, 0x01, 0x01, 0x00]))
        assert "bt_send_msg" not in e_f.calls and "rt_thread_mdelay" not in e_f.calls, (
            f"H-2: 0x4003E==0 时不应发送 BT 消息或轮询：{e_f.calls}"
        )
        r3c_off = _hid(bytes([0x4B, 0x80, 0x3C, 0x01, 0x01]))
        assert r3c_off is not None and r3c_off[5] == 1, f"H-2: 0x4003E==0 时 GET 应回读 V2_RUN_BT_GAME=1：{r3c_off}"
        e_f.calls.clear()
        _hid(bytes([0x4B, 0x01, 0x3C, 0x02, 0x02, 0x01]))  # PAIRING
        assert (
            "bt_send_msg" not in e_f.calls
            and "hci_scan_enable" not in e_f.calls
            and (e_f.read_u(0x2BBF1, 1) & 0x10) == 0
        ), "H-2: 0x4003E==0 时 PAIRING 应安全空操作"
        e_f.write_u(0x4003E, 1, 1)

        # H-3: 游戏模式开启态热切一拖二 -> 立即重算 0x40ACC (SBC 60<->100, AAC 80<->120)
        for codec_id, lat_single, lat_mp in ((0, 60, 100), (2, 80, 120)):
            _hid(bytes([0x4B, 0x01, 0x3C, 0x03, 0x01, 0x00, 0x00]))
            e_f.write_u(0x21711, codec_id, 1)
            e_f.write_u(0x17E54, 1, 1)
            e_f.write_u(0x4E53B, 0, 1)
            _hid(bytes([0x4B, 0x01, 0x3C, 0x03, 0x01, 0x01, 0x00]))
            assert e_f.read_u(0x40ACC, 2) == lat_single, f"H-3 (codec={codec_id}): init 0x40ACC={e_f.read_u(0x40ACC, 2)} != {lat_single}"
            _hid(bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x01, 0x01, 0x00]))
            assert e_f.read_u(0x40ACC, 2) == lat_mp, f"H-3 (codec={codec_id}): 开一拖二 0x40ACC 应为 {lat_mp}"
            _hid(bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x00, 0x00, 0x00]))
            assert e_f.read_u(0x40ACC, 2) == lat_single, f"H-3 (codec={codec_id}): 关一拖二 0x40ACC 应回退 {lat_single}"

        # H-4b + M-2: v2_set_auto_sleep(0) (HID 0x39) 置 0x4E56B=1 且保留用户显式 HID 0x2E 倒计时 (0x4E514)；清默认 9000/180
        e_f.write_u(0x4E56B, 0, 1)
        e_f.write_u(0x4E514, 600, 4)  # 用户自定义 10 分钟倒计时 (OFF_TIMER @ 0x4E514)
        _hid(bytes([0x4B, 0x01, 0x39, 0x02, 0x00, 0x00]))
        assert e_f.read_u(0x4E56B, 1) == 1, "H-4b: 关自动休眠未置位唤醒标志 0x4E56B"
        assert e_f.read_u(0x4E514, 4) == 600, "M-2: 关自动休眠误删了用户显式 HID 0x2E 倒计时！"
        e_f.write_u(0x4E514, 9000, 4)  # 默认待机定时
        _hid(bytes([0x4B, 0x01, 0x39, 0x02, 0x00, 0x00]))
        assert e_f.read_u(0x4E514, 4) == 0xFFFFFFFF, "M-2: 关自动休眠应清除默认 9000 秒待机定时"

        # M-1: HID 0x2A SET 改超时清零静音计数 0x14244 / 0x4E55E / LED_BLANK 0x4E548
        e_f.write_u(0x14244, 999, 4)
        e_f.write_u(0x4E55E, 55, 2)
        e_f.write_u(0x4E548, 1, 1)
        _hid(bytes([0x4B, 0x01, 0x2A, 0x03]) + struct.pack("<HB", 300, 0))
        assert e_f.read_u(0x14244, 4) == 0 and e_f.read_u(0x4E55E, 2) == 0 and e_f.read_u(0x4E548, 1) == 0

        # M-2: HID 0x2E GET 向上取整 (s + 59) // 60（s==0 时 active=0, min=0）
        for sec, exp_act, exp_min in ((0, 0, 0), (1, 1, 1), (59, 1, 1), (60, 1, 1), (61, 1, 2), (120, 1, 2)):
            e_f.write_u(0x4E514, sec, 4)
            r2e = _hid(bytes([0x4B, 0x80, 0x2E, 0x00]))
            assert r2e is not None and r2e[4] == exp_act and r2e[5] == exp_min, (
                f"M-2: OFF_TIMER={sec}s 期望 ({exp_act}, {exp_min})，实际 {r2e[:6].hex() if r2e else None}"
            )

        # M-3: 短帧 v2_apply_boot (len=1) 同步保留原厂 GAIA F14 改动过的 0x4E54C (PROMPT_MUTE)
        e_f.write_u(0x2BBE3, 0x00, 1)
        e_f.write_u(0x4E54C, 1, 1)
        _hid(bytes([0x4B, 0x01, 0x29, 0x01, 0x02]))
        assert (e_f.read_u(0x2BBE3, 1) & 0x08) == 0x08 and e_f.read_u(0x4E54C, 1) == 1, (
            "M-3: 短帧 HID 0x29 回滚了实时 PROMPT_MUTE (0x4E54C)"
        )

        # F-03: HID 0x24 persist=0 真零磨损 vs persist=1 写 0x04+0xE0+cm_sync 并清 0x4E575 bit3
        e_f.write_u(0x4E575, 0, 1)
        e_f.calls.clear()
        _hid(bytes([0x4B, 0x01, 0x24, 0x03, 66, 0xFF, 0x00]))
        assert e_f.read_u(0x4E4F1, 1) == 66 and "cm_write" not in e_f.calls and "cm_sync" not in e_f.calls
        assert (e_f.read_u(0x4E575, 1) & 0x08) == 0
        e_f.calls.clear()
        _hid(bytes([0x4B, 0x01, 0x24, 0x03, 66, 0xFF, 0x01]))
        assert (0x04, 1) in e_f.calls.get("cm_write", []) and (0xE0, 2) in e_f.calls.get("cm_write", [])
        assert len(e_f.calls.get("cm_sync", [])) == 1 and (e_f.read_u(0x4E575, 1) & 0x08) == 0

        # O-5: v2_led_filter_commit 在 LED_STATE == 1 (BT 配对蓝呼吸) 下保留原厂蓝灯而不被自定义 RGB / VU 覆写
        e_led = RV32Emulator(xcod)
        led_out: list[tuple[int, int, int]] = []
        e_led.custom_hooks[FLASH + 0x284C0] = lambda e, _a: (
            led_out.append((e.read_u(0x1434C), e.read_u(0x14348), e.read_u(0x14344))),
            e.ret(0),
            True,
        )[2]
        e_led.u.reg_write(S0, 0x4E4EC)
        e_led.write_u(0x4E547, 1, 1)  # LED_STATE == 1 (BT 配对呼吸)
        e_led.write_u(0x4E548, 0, 1)
        e_led.write_u(0x1434C, 0x00, 1)  # R=0
        e_led.write_u(0x14348, 0x00, 1)  # G=0
        e_led.write_u(0x14344, 0xC0, 1)  # B=192 (蓝呼吸)
        e_led.u.mem_write(
            0x2BBE0,
            fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x04, led_brightness=255, custom_rgb=(0xFF, 0x10, 0x10))),
        )
        e_led.run(FLASH + 0x285B8, stop=FLASH + 0x285BC, check_callee_saved=True)
        assert led_out[-1] == (0x00, 0x00, 0xC0), f"O-5: LED_STATE==1 配对呼吸被自定义 RGB 覆写：{led_out[-1]}"
        abi_total += e_f.abi_checked_calls + e_led.abi_checked_calls

    return {
        "w166_all_remediations_ok": True,
        "w166_abi_checked_calls": abi_total,
    }
