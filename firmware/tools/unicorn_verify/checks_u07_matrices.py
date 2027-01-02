"""Case U-07 对抗验证子矩阵 A（音量边界）、A-Boot（冷启静音）、B（持久/临时与损坏恢复）、C（防爆音与平衡）。"""
from __future__ import annotations

import math
import struct

from .emulator import RV32Emulator, create_v2_harness
from .rom_stubs import A0, A1, A2, A3, A4, A5, DONE, FLASH, PC, S1, fot_tool


def make_u07_helpers(xcod: bytes):
    """构造 Case U-07 复用的 harness、HID/F31 收发与完整冷启动仿真辅助函数。"""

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

    return _make_harness, _hid, _f31_raw, _f31, _cold_boot


def run_u07_matrix_a_volume(_make_harness, _hid, _f31) -> tuple[int, int]:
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
        # 下溢钳位：cur=0 + (-1 / -100) -> 0
        for delta in (-1, -100):
            emu_vol.write_u(0x4E4F1, 0, 1)
            ok, rsp = _run_vol(ch, bytes([0xFE, delta & 0xFF]))
            assert ok and emu_vol.read_u(0x4E4F1) == 0 and "cm_sync" not in emu_vol.calls
            if rsp:
                assert rsp == bytes([0x00, 0x1D, 0x3F, 0x04, 0, (emu_vol.read_u(0x4E575) >> 1) & 1])
        # 上溢钳位：cur=100 + (+1 / +100) -> 100
        for delta in (1, 100):
            emu_vol.write_u(0x4E4F1, 100, 1)
            ok, rsp = _run_vol(ch, bytes([0xFE, delta & 0xFF]))
            assert ok and emu_vol.read_u(0x4E4F1) == 100 and "cm_sync" not in emu_vol.calls
            if rsp:
                assert rsp == bytes([0x00, 0x1D, 0x3F, 0x04, 100, (emu_vol.read_u(0x4E575) >> 1) & 1])
        # delta=0 不改值
        emu_vol.write_u(0x4E4F1, 55, 1)
        ok, rsp = _run_vol(ch, bytes([0xFE, 0]))
        assert ok and emu_vol.read_u(0x4E4F1) == 55 and "cm_sync" not in emu_vol.calls
        # 越界 delta (+101 / -101 / -128 / +127) 全部拒绝且不改动状态
        for bad_d in (101, -101, -128, 127):
            emu_vol.write_u(0x4E4F1, 55, 1)
            ok, rsp = _run_vol(ch, bytes([0xFE, bad_d & 0xFF]))
            assert emu_vol.read_u(0x4E4F1) == 55 and "bsp_set_volume" not in emu_vol.calls and "cm_sync" not in emu_vol.calls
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
        # 0xFF mute=3 / 0xFF / 截断 len=1 与 0xFE 截断 len=1 / unmute_on_up>=2、vol=101/253、vol=50 mute=3、persist=2 全部拒绝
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
            bytes([101]),
            bytes([253]),
            bytes([50, 3]),
            bytes([50, 0xFF, 2]),
        ):
            emu_vol.write_u(0x4E4F1, 35, 1)
            emu_vol.write_u(0x4E575, 0x02, 1)
            emu_vol.write_u(0x4E56D, 1, 1)
            emu_vol.write_u(0x6200C, 1, 1)
            ok, rsp = _run_vol(ch, bad_payload)
            assert emu_vol.read_u(0x4E4F1) == 35 and emu_vol.read_u(0x4E575) == 0x02 and emu_vol.read_u(0x4E56D) == 1 and emu_vol.read_u(0x6200C) == 1
            assert "bsp_set_volume" not in emu_vol.calls and "uac_mute" not in emu_vol.calls and "cm_sync" not in emu_vol.calls
            if ch == "ble":
                assert not ok and rsp == bytes([0x00, 0x1D, 0x3F, 0x84, 0x05])
        # vol=62 mute=0xFF persist=0 -> cm_sync == 0；persist=1 -> 写双键 (0x04=10, 0xE0=[62, 62^0xA5]) + cm_sync == 1
        ok, rsp = _run_vol(ch, bytes([62, 0xFF, 0]))
        assert ok and emu_vol.read_u(0x4E4F1) == 62 and "cm_sync" not in emu_vol.calls
        ok, rsp = _run_vol(ch, bytes([62, 0xFF, 1]))
        assert ok and emu_vol.read_u(0x4E4F1) == 62 and len(emu_vol.calls.get("cm_sync", [])) == 1
        assert (4, 1) in emu_vol.calls.get("cm_write", []) and (0xE0, 2) in emu_vol.calls.get("cm_write", [])
        # vol=75 mute=2 (abs + 原子静音翻转)
        emu_vol.write_u(0x4E575, 0x00, 1)
        emu_vol.write_u(0x4E56D, 1, 1)
        emu_vol.write_u(0x6200C, 0, 1)
        ok, rsp = _run_vol(ch, bytes([75, 2]))
        assert ok and emu_vol.read_u(0x4E4F1) == 75 and emu_vol.read_u(0x4E575) == 0x02 and "cm_sync" not in emu_vol.calls

    return vol_cases, emu_vol.abi_checked_calls


def run_u07_matrix_a_boot_mute(_make_harness, _hid, _f31) -> tuple[int, int]:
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
        assert _f31(emu_bm, 0x03) == bytes([0x00, 0x1D, 0x3F, 0x03, 8, 0, 100])
        r24_g = _hid(emu_bm, bytes([0x4B, 0x80, 0x24, 0x00]))
        assert r24_g is not None and r24_g[:7] == bytes([0x4B, 0x80, 0x24, 0x03, 8, 0, 100])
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

    # 4) HIGH-04 (OPT-05): 全局钩住 0x1002474A 经 v2_global_unmute_hook 路由至 stock_uac_mute(0)，
    #    同步清零 0x4E575 bit1、0x4E56D 与 UAC_MUTE (0x6200C) 并解除 ACM8625S 静音！
    emu_bm.calls.clear()
    emu_bm.run(FLASH + 0x2474A, stop=DONE, seed_sentinels=True)
    assert emu_bm.read_u(0x4E575) == 0x49 and emu_bm.read_u(0x4E56D) == 0 and emu_bm.read_u(0x6200C) == 0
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

    return boot_mute_cases, emu_bm.abi_checked_calls


def run_u07_matrix_b_persist(_make_harness, _hid, _f31, _cold_boot) -> tuple[int, int, int]:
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
    # 同步校验清除 A2DP LDAC 能力位 *(u16*)0x17E4E bit6，以及 GAIA F31 op 0x0E 先发 ACK 再调真实非 TWS ACL 断连 (0x1005E3E6(0xFF) -> 0x010400FF)
    emu_p.calls.clear()
    st_p["events"].clear()
    emu_p.write_u(0x17E4E, 0x0045, 2)  # 预置 bit6 (LDAC) 与 bit0/bit2
    _hid(emu_p, bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x01, 0x01, 0x00]))
    assert emu_p.read_u(0x17E54) == 2 and emu_p.read_u(0x21748) == 2 and emu_p.read_u(0x4E53B) == 0 and "cm_sync" not in emu_p.calls
    assert emu_p.read_u(0x17E4E, 2) == 0x0005, f"HID 0x3C sub4 未清除 0x17E4E bit6：{emu_p.read_u(0x17E4E, 2):#x}"
    assert emu_p.calls.get("bt_disconnect_acl") == [(0x010400FF,)]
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
    assert emu_p.calls.get("bt_disconnect_acl") == [(0x010400FF,)]
    # 严格断言 stock_gaia_send 先于 0x1005E3E6(0xFF) 发出 0x010400FF
    ev_kinds = [ev[0] for ev in st_p["events"] if ev[0] in ("gaia_send", "bt_disconnect_acl")]
    assert ev_kinds == ["gaia_send", "bt_disconnect_acl"], f"F31 op 0x0E 调用时序错误：{ev_kinds}"
    # GET op 0x0E 仅发回复，绝不调用 0x1005E3E6
    st_p["events"].clear()
    assert _f31(emu_p, 0x0E) == bytes([0x00, 0x1D, 0x3F, 0x0E, 1, 1])
    assert [ev[0] for ev in st_p["events"] if ev[0] in ("gaia_send", "bt_disconnect_acl")] == ["gaia_send"]
    # 模拟持久化 multipoint=1 后官方 App 重新写 SYS+0x4F=1 再重入 bt_cfg_init (0x10021EF6..0x10021F06)
    _cold_boot(emu_p, st_p)
    assert emu_p.read_u(0x17E54) == 2 and emu_p.read_u(0x4E53B) == 0 and ((emu_p.read_u(0x41328, 4) >> 20) & 1) == 1
    assert emu_p.read_u(0x40ACC, 2) == 120, f"B2 一拖二+AAC 冷启应为 120 ms，实际 {emu_p.read_u(0x40ACC, 2)}"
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
        st_p["nvram"][0xEB] = b"\x00"
        st_p["nvram"][0xF7] = b"\x01"
        emu_p.calls.clear()
        _cold_boot(emu_p, st_p)
        assert "cm_write" not in emu_p.calls and "cm_sync" not in emu_p.calls, f"损坏冷启意外写盘：{emu_p.calls}"
        assert emu_p.read_u(0x2BBF1) == 0 and emu_p.read_u(0x2BBF6, 2) == 0 and emu_p.read_u(0x2BBF8, 2) == 0
        assert emu_p.read_u(0x17E54) == 1 and ((emu_p.read_u(0x41328, 4) >> 20) & 1) == 0
        if c0_blob != bytes(good_c0):
            assert emu_p.read_u(0x2BBE0, 2) == 0x3256 and emu_p.read_u(0x2BBE3) == 0
        corruption_cases += 1

    return persist_cases, corruption_cases, emu_p.abi_checked_calls


def run_u07_matrix_c_acoustic(_make_harness, _hid, _f31) -> int:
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
        # W125A：软静音斜坡 (0x58/0x5C P00:04=0x0F -> mdelay(15) -> acm_mute) 必须在全部 P04 写之前完成，且末尾归位 P00:00=0 后解静音
        assert ("i2c_write", 0x58, 4, 0x0F) in evs and ("i2c_write", 0x5C, 4, 0x0F) in evs
        mute_idx = evs.index(("acm_mute",))
        first_p04_idx = next(i for i, ev in enumerate(evs) if ev[0] == "i2c_write" and ev[2] == 0x20)
        assert mute_idx < first_p04_idx, f"{trigger} 单声道 P04 写入早于 acm_mute：{evs[:10]}"
        assert evs[-1] == ("acm_unmute",), f"{trigger} 单声道开尾事件必须为 acm_unmute：{evs[-3:]}"
        assert st_ac["acm_page"].get(0x58) == 0 and st_ac["acm_page"].get(0x5C) == 0, (
            f"{trigger} 单声道结束后未归位 Page 0：{st_ac['acm_page']}"
        )
        mono_regs = {(c, r): v for c, r, v in st_ac["i2c_writes"] if 0x20 <= r <= 0x2F}
        for chip in (0x58, 0x5C):
            words = [struct.unpack(">I", bytes(mono_regs[(chip, b + i)] for i in range(4)))[0] for b in (0x20, 0x24, 0x28, 0x2C)]
            assert words == [0x005A8279, 0x005A8279, 0xFFA57D87, 0xFFA57D87]

        # 关闭单声道 -> 经 v2_acm_reload_safe 软静音重载 ACM8625S + 自动重应用平衡（零调用 acm_i2s_reinit）
        st_ac["events"].clear()
        if trigger == "hid":
            _hid(emu_ac, bytes([0x4B, 0x01, 0x3D, 0x02, 0x02, 0x00]))
        else:
            r_m0 = _f31(emu_ac, 0x0F, bytes([0x02, 0x00]))
            assert r_m0 == bytes([0x00, 0x1D, 0x3F, 0x0F, 0x02, 0x00])
        assert ("acm_i2s_reinit",) not in st_ac["events"], f"{trigger} 关单声道严禁调用 acm_i2s_reinit"
        init_idx = st_ac["events"].index(("acm_init_all", 16))
        assert init_idx >= 0, f"{trigger} 关单声道应触发 acm_init_all(16)"

    # OPT-01 真非桩化验证：解除 0x1D6DA / 0x1D99C / 0x1D92C / 0x1D964 高层桩，仅桩 I2C/HW 叶子，
    # 证明 HID 0x30、0x100237C0 与 0x10024E82 全部经真实 stock_acm_init_all -> v2_acm_init_unmute_gate 重放平衡与单声道并归位 Page 0！
    for _addr in (FLASH + 0x1D6DA, FLASH + 0x1D99C, FLASH + 0x1D92C, FLASH + 0x1D964):
        emu_ac.custom_hooks.pop(_addr, None)
    emu_ac.custom_hooks[0x00026FFA] = lambda e, _a: (e.ret(0), True)[1]
    emu_ac.custom_hooks[FLASH + 0x1D6A6] = lambda e, _a: (e.ret(0), True)[1]
    emu_ac.custom_hooks[FLASH + 0x1D7C4] = lambda e, _a: (
        st_ac["events"].append(("acm_tbl", e.u.reg_read(A0), e.u.reg_read(A2))),
        e.ret(0),
        True,
    )[2]
    emu_ac.custom_hooks[FLASH + 0x1D7F0] = lambda e, _a: (e.ret(0), True)[1]
    emu_ac.custom_hooks[FLASH + 0x1D6E8] = lambda e, a: (
        e.u.reg_write(A5, e.u.reg_read(A5) & 0xFFFF8000),
        e.u.reg_write(PC, a + 4),
        True,
    )[2]
    emu_ac.custom_hooks[FLASH + 0x23DF4] = lambda e, _a: (e.ret(0), True)[1]
    emu_ac.custom_hooks[FLASH + 0x23ECA] = lambda e, _a: (e.ret(0), True)[1]
    emu_ac.custom_hooks[FLASH + 0x28A30] = lambda e, _a: (e.ret(0), True)[1]
    emu_ac.custom_hooks[FLASH + 0x26D0E] = lambda e, _a: (e.ret(0), True)[1]
    emu_ac.custom_hooks[FLASH + 0x270FA] = lambda e, _a: (e.ret(0), True)[1]
    emu_ac.custom_hooks[FLASH + 0x26FB2] = lambda e, _a: (e.ret(0), True)[1]
    emu_ac.custom_hooks[0x0002621A] = lambda e, _a: (e.ret(0), True)[1]
    emu_ac.custom_hooks[0x000E034C] = lambda e, _a: (e.ret(0), True)[1]
    emu_ac.u.mem_write(0x000E034C, b"\x82\x80")
    emu_ac.u.mem_write(0x0002621A, b"\x82\x80")
    emu_ac.write_u(0x0002BBDF, 0, 1)
    emu_ac.write_u(0x4E575, 0, 1)

    for label, fn in (
        ("hid_30", lambda: _hid(emu_ac, bytes([0x4B, 0x01, 0x30, 0x02, 0x01, 0x00]))),
        ("sr_reinit", lambda: emu_ac.run(FLASH + 0x237C0, stop=FLASH + 0x237C4, check_callee_saved=True)),
        ("boot_reinit", lambda: emu_ac.run(FLASH + 0x24E82, stop=FLASH + 0x24E86, check_callee_saved=True)),
    ):
        st_ac["events"].clear()
        fn()
        tbl_idx = next(i for i, ev in enumerate(st_ac["events"]) if ev[0] == "acm_tbl")
        chips = {ev[1] for ev in st_ac["events"][tbl_idx + 1 :] if ev[0] == "i2c_write" and ev[2] == 0x7C}
        assert chips == {0x58, 0x5C}, f"{label} 后未经 v2_acm_init_unmute_gate 重应用平衡衰减"
        assert st_ac["acm_page"].get(0x58) == 0 and st_ac["acm_page"].get(0x5C) == 0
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
        bal_chips = {ev[1] for ev in st_ac["events"] if ev[0] == "i2c_write" and ev[2] == 0x7C}
        assert bal_chips == {0x58, 0x5C}, f"{label} 未重应用平衡衰减"
        assert st_ac["acm_page"].get(0x58) == 0 and st_ac["acm_page"].get(0x5C) == 0
        mono_regs = {(c, r): v for c, r, v in st_ac["i2c_writes"] if 0x20 <= r <= 0x2F}
        for chip in (0x58, 0x5C):
            words = [struct.unpack(">I", bytes(mono_regs[(chip, b + i)] for i in range(4)))[0] for b in (0x20, 0x24, 0x28, 0x2C)]
            assert words == [0x005A8279, 0x005A8279, 0xFFA57D87, 0xFFA57D87], f"{label} 硬件混音器与 0x2BBF5 脱节"
        # 末两条 I2C 必为双片 P00:04 = 0x03 (单次解静音)
        assert st_ac["i2c_writes"][-4:] == [(0x58, 0, 0), (0x58, 4, 0x03), (0x5C, 0, 0), (0x5C, 4, 0x03)], (
            f"{label} 末尾应单次解静音：{st_ac['i2c_writes'][-4:]}"
        )
    # 关闭单声道并将平衡归零 (0, 0) 后，reinit 不应发多余平衡或单声道 P04 I2C
    _hid(emu_ac, bytes([0x4B, 0x01, 0x3D, 0x02, 0x02, 0x00]))
    assert emu_ac.read_u(0x2BBF5) == 0
    _hid(emu_ac, bytes([0x4B, 0x01, 0x3D, 0x05, 0x01]) + struct.pack("<HH", 0, 0))
    st_ac["i2c_writes"].clear()
    emu_ac.run(FLASH + 0x24E82, stop=FLASH + 0x24E86, check_callee_saved=True)
    assert not any(r in range(0x20, 0x30) or r in range(0x7C, 0x84) for _, r, _ in st_ac["i2c_writes"])
    assert st_ac["i2c_writes"][-4:] == [(0x58, 0, 0), (0x58, 4, 0x03), (0x5C, 0, 0), (0x5C, 4, 0x03)]

    return emu_ac.abi_checked_calls
