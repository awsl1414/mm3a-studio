"""Case U-09 非桩化采样率/I2S 保真回归测试（T-16 与 T-17，勘误 E-21）：
- T-16: USB 96 kHz / AUX 96 kHz / SPDIF 192 kHz 实时 HID 0x30 (临时 ON->OFF)、GAIA F30 (ON->OFF)
        与 HID 0x3D 单声道 (ON->OFF) 全链路非桩化验证（绝不桩掉 0x1001D6DA / 0x100270EC）
- T-17: mp3_res_play 尾部 (0x100237C0) 与 v2_acm_i2s_reinit_safe (0x1001D6DA) 跨
        sr ∈ {0x00, 0x0A, 0x0C, 0x0D} 及 44.1k/88.2k 0x4E592 保留非桩化验证
"""
from __future__ import annotations

import struct

from .checks_pop_stress import AcmBusMonitor
from .emulator import RV32Emulator
from .rom_stubs import A0, A1, A2, ACM_INIT_TABLE_PAIRS, DONE, FLASH, GAIA_VENDOR_MOONDROP, fot_tool

ACM_TBL_96K_B = FLASH + 0x08ECCC  # Ch1=+3dB*L, Ch2=-3dB*L
ACM_TBL_96K_A = FLASH + 0x0909A4  # Ch1=+3dB*R, Ch2=-3dB*R
ACM_TBL_48K_B = FLASH + 0x08FB38
ACM_TBL_48K_A = FLASH + 0x091810

EXPECTED_CLOCK_TUPLES: dict[int, tuple[int, int, int, int]] = {
    0x00: (0x00, 0x09, 0x00, 0x07),  # 48 kHz / 44.1 kHz (12.288 MHz, 0x504=0x380)
    0x0A: (0x00, 0x04, 0x00, 0x07),  # 96 kHz / 88.2 kHz (24.576 MHz, 0x504=0x380)
    0x0C: (0x00, 0x04, 0x00, 0x03),  # 192 kHz (24.576 MHz, 0x504=0x180)
    0x0D: (0x00, 0x04, 0x00, 0x03),  # 176.4 kHz (24.576 MHz, 0x504=0x180)
}


def _assert_acm_table_swap(
    acm_tbl_ptrs: list[tuple[int, int, int]],
    *,
    sr: int,
    mode: int,
    lr_rev: int,
    label: str,
) -> None:
    """精确校验仅写入 2 张 1845 对表、采样率表族匹配，且 0x58/0x5C 极性互换与 (mode==7)^lr_rev 一致。"""
    hits = [(chip, ptr) for chip, cnt, ptr in acm_tbl_ptrs if cnt == ACM_INIT_TABLE_PAIRS]
    assert len(hits) == 2, f"{label}: 期望恰好 2 次 1845 对 ACM 表写入（禁止二次重初始化），实际 {hits}"
    by_chip = dict(hits)
    assert set(by_chip.keys()) == {0x58, 0x5C}, f"{label}: 未覆盖双片 0x58/0x5C：{hits}"

    swap = (mode == 7) ^ (lr_rev != 0)
    if sr == 0x0A:
        exp_a, exp_b = ACM_TBL_96K_A, ACM_TBL_96K_B
    else:
        exp_a, exp_b = ACM_TBL_48K_A, ACM_TBL_48K_B

    if swap:
        assert by_chip[0x5C] == exp_a and by_chip[0x58] == exp_b, (
            f"{label}: swap=True 期望 0x5C={exp_a:#x}/0x58={exp_b:#x}，实际 {by_chip}"
        )
    else:
        assert by_chip[0x58] == exp_a and by_chip[0x5C] == exp_b, (
            f"{label}: swap=False 期望 0x58={exp_a:#x}/0x5C={exp_b:#x}，实际 {by_chip}"
        )


def _setup_live_emu(xcod: bytes, *, mode: int, sr: int, spdif_cache: int, is_full: bool) -> tuple[RV32Emulator, AcmBusMonitor]:
    emu = RV32Emulator(xcod)
    mon = AcmBusMonitor(emu, enforce_p04_mute=True)
    mon.attach()
    # 仅挂载宿主通信与 NVRAM I/O；严禁桩掉 0x1001D6DA 或 0x100270EC！
    emu.custom_hooks[FLASH + 0x0E46E] = lambda e, _a: (e.ret(0), True)[1]
    emu.custom_hooks[FLASH + 0x58EB4] = lambda e, _a: (
        e.ble_notifications.append(bytes(e.u.mem_read(e.u.reg_read(A1), e.u.reg_read(A2)))),
        e.ret(0),
        True,
    )[2]
    emu.custom_hooks[0x0002B0D8] = lambda e, _a: (e.ret(1), True)[1]
    emu.custom_hooks[FLASH + 0x308CA] = lambda e, _a: (e.record("cm_write", e.u.reg_read(A1)), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x307B8] = lambda e, _a: (e.record("cm_sync"), e.ret(0), True)[2]

    emu.u.mem_write(0x0002BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x20)))
    emu.write_u(0x0002BBDF, 0, 1)
    emu.write_u(0x4E575, 0, 1)
    emu.write_u(0x4E4C0, mode, 1)
    emu.write_u(0x4E53E, sr, 1)
    emu.write_u(0x4E53F, sr, 1)
    emu.write_u(0x4E551, 0, 1)
    emu.write_u(0x1420C, 0x82D8, 2)
    emu.write_u(0x142FC, spdif_cache, 4)
    emu.write_u(0x40428, 1, 1)
    emu.write_u(0x14281, 14, 1)
    if is_full:
        emu.write_u(0x0002BBF6, 40, 2)
        emu.write_u(0x0002BBF8, 20, 2)
        emu.write_u(0x0002BBF5, 0, 1)
    return emu, mon


def run_sr_reinit_regression_tests(xcod: bytes, is_full: bool) -> dict:
    """运行 T-16 与 T-17 非桩化高采样率/I2S 保真回归（全三档 v2-lite/v2-full/v2-debug 必过）。"""
    total_abi = 0
    vendor_prefix = struct.pack(">H", GAIA_VENDOR_MOONDROP)

    # =========================================================================
    # T-16: USB 96 kHz / AUX 96 kHz / SPDIF 192 kHz 实时 L/R 互换 (HID 0x30 / GAIA F30)
    #       与单声道开关 (HID 0x3D) — 零桩化 0x1001D6DA / 0x100270EC
    # =========================================================================
    t16_scenarios = (
        ("usb_96k", 6, 0x0A, 6),
        ("aux_96k", 7, 0x0A, 6),
        ("spdif_192k", 8, 0x0C, 192000),
    )
    for name, mode, sr, spdif_cache in t16_scenarios:
        emu, mon = _setup_live_emu(xcod, mode=mode, sr=sr, spdif_cache=spdif_cache, is_full=is_full)

        def send_hid(pkt: bytes) -> None:
            emu.u.mem_write(0x64000, pkt.ljust(64, b"\x00"))
            emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)

        def send_gaia(pdu: bytes) -> bytes:
            emu.ble_notifications.clear()
            emu.u.mem_write(0x38004, pdu)
            emu.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), 1), seed_sentinels=True)
            assert len(emu.ble_notifications) == 1
            return emu.ble_notifications[0]

        def assert_live_reload_clean(step_label: str, expected_lr_rev: int) -> None:
            assert emu.read_u(0x4E53E, 1) == sr and emu.read_u(0x4E53F, 1) == sr, (
                f"{step_label}: 采样率被篡改！SYS+0x52={emu.read_u(0x4E53E, 1):#x}, SYS+0x53={emu.read_u(0x4E53F, 1):#x}"
            )
            assert not any(e[0] == "i2s_cfg_init" for e in mon.events), (
                f"{step_label}: 实时重载严禁调用 i2s_cfg_init 破坏 I2S DMA/时钟！"
            )
            assert not any(e[0] == "rom_dac_spr_set" for e in mon.events), (
                f"{step_label}: 实时重载严禁调用 rom_dac_spr_set 改写硬件时钟！"
            )
            _assert_acm_table_swap(mon.acm_tbl_ptrs, sr=sr, mode=mode, lr_rev=expected_lr_rev, label=step_label)
            assert emu.read_u(0x142FC, 4) == spdif_cache, f"{step_label}: 0x142FC SPDIF 速率缓存被破坏"
            if is_full:
                assert all((c, r) in mon.p04_writes for c in (0x58, 0x5C) for r in range(0x7C, 0x84)), (
                    f"{step_label}: 未在静音窗内重应用 L/R 平衡 P04:7C..83"
                )
            assert len(mon.unmute_sr_snapshots) == 2, f"{step_label}: 应仅单次双片解静音：{mon.unmute_sr_snapshots}"
            assert mon.page == {0x58: 0, 0x5C: 0}, f"{step_label}: 结束后未归位 Page 0"
            assert emu.read_u(0x0002BBDF, 1) == 0, f"{step_label}: POP_FLAGS 未归零"

        # 1) HID 0x30 临时 L/R 互换 ON -> OFF
        for rev in (1, 0):
            mon.events.clear()
            mon.acm_tbl_ptrs.clear()
            mon.p04_writes.clear()
            mon.unmute_sr_snapshots.clear()
            emu.calls.clear()
            send_hid(bytes([0x4B, 0x01, 0x30, 0x02, rev, 0x00]))
            assert emu.read_u(0x4E551, 1) == rev
            if is_full:
                assert "cm_sync" not in emu.calls, f"T-16({name}) HID 0x30 persist=0 不得刷盘"
            assert_live_reload_clean(f"T-16({name})/HID30(rev={rev})", rev)

        # 2) GAIA F30 L/R 互换 ON -> OFF（全三档均挂钩 v2_gaia_f30_lr_hook -> v2_acm_reload_safe）
        for rev in (1, 0):
            mon.events.clear()
            mon.acm_tbl_ptrs.clear()
            mon.p04_writes.clear()
            mon.unmute_sr_snapshots.clear()
            rsp = send_gaia(vendor_prefix + bytes([0x3C, 0x02, rev]))
            assert rsp == vendor_prefix + bytes([0x3D, 0x02, 0xFF, rev])
            assert emu.read_u(0x4E551, 1) == rev
            assert_live_reload_clean(f"T-16({name})/GAIA_F30(rev={rev})", rev)

        # 3) v2-full/v2-debug: HID 0x3D 单声道 ON -> OFF
        if is_full:
            mon.events.clear()
            mon.acm_tbl_ptrs.clear()
            mon.p04_writes.clear()
            mon.unmute_sr_snapshots.clear()
            send_hid(bytes([0x4B, 0x01, 0x3D, 0x02, 0x02, 0x01]))
            assert emu.read_u(0x0002BBF5, 1) == 1
            assert emu.read_u(0x4E53E, 1) == sr and emu.read_u(0x4E53F, 1) == sr
            assert not any(e[0] in ("i2s_cfg_init", "rom_dac_spr_set") for e in mon.events)
            assert all((c, r) in mon.p04_writes for c in (0x58, 0x5C) for r in range(0x20, 0x30))
            assert len(mon.unmute_sr_snapshots) == 2 and emu.read_u(0x0002BBDF, 1) == 0

            mon.events.clear()
            mon.acm_tbl_ptrs.clear()
            mon.p04_writes.clear()
            mon.unmute_sr_snapshots.clear()
            send_hid(bytes([0x4B, 0x01, 0x3D, 0x02, 0x02, 0x00]))
            assert emu.read_u(0x0002BBF5, 1) == 0
            assert_live_reload_clean(f"T-16({name})/HID3D_MONO(0)", 0)

        total_abi += emu.abi_checked_calls

    # =========================================================================
    # T-17: mp3_res_play 尾部 (0x100237C0) 与 v2_acm_i2s_reinit_safe (0x1001D6DA)
    #       非桩化 0x100270EC 跨 48k/96k/192k/176.4k 采样率与 44.1k/88.2k 0x4E592 保留
    # =========================================================================
    for sr, exp_tuple in EXPECTED_CLOCK_TUPLES.items():
        for entry_name, start_va, stop_va in (
            ("reinit_safe_01d6da", FLASH + 0x1D6DA, DONE),
            ("mp3_tail_0237c0", FLASH + 0x237C0, FLASH + 0x237C4),
        ):
            emu = RV32Emulator(xcod)
            mon = AcmBusMonitor(emu, enforce_p04_mute=True)
            mon.attach()
            emu.write_u(0x0002BBDF, 0, 1)
            emu.write_u(0x4E575, 0, 1)
            emu.write_u(0x4E4C0, 6, 1)
            emu.write_u(0x4E53E, sr, 1)
            emu.write_u(0x4E53F, sr, 1)
            emu.write_u(0x4E592, 1, 1)       # 模拟 44.1k/88.2k SRC 状态，必须保持不被覆盖
            emu.write_u(0x1420C, 0x8000, 2)
            emu.write_u(0x142FC, 0x123456, 4)
            if is_full:
                emu.write_u(0x0002BBF6, 40, 2)
                emu.write_u(0x0002BBF8, 20, 2)
                emu.write_u(0x0002BBF5, 1, 1)

            if stop_va == DONE:
                emu.run(start_va, stop=DONE, seed_sentinels=True)
            else:
                emu.run(start_va, stop=stop_va, check_callee_saved=True)

            tag = f"T-17({entry_name}, sr={sr:#04x})"
            assert emu.read_u(0x4E53E, 1) == sr and emu.read_u(0x4E53F, 1) == sr, f"{tag}: 采样率被破坏"
            assert emu.read_u(0x142FC, 4) == 0x123456, f"{tag}: 0x142FC SPDIF 速率缓存被抹除"
            assert emu.read_u(0x4E592, 1) == 1, f"{tag}: 0x4E592 44.1k/88.2k SRC 配置被破坏"
            assert not any(e[0] == "src_cfg" for e in mon.events), f"{tag}: 不应误调 src_cfg"
            assert ("i2s_dma_stop", 1) in mon.events, f"{tag}: 缺少 dac_clk_en(1) 调用"
            spr_calls = [e for e in mon.events if e[0] == "rom_dac_spr_set"]
            assert spr_calls == [("rom_dac_spr_set", *exp_tuple)], (
                f"{tag}: ROM dac_spr_set 期望精确时钟元组 {exp_tuple}，实际 {spr_calls}"
            )
            tbl_1845 = [e for e in mon.acm_tbl_ptrs if e[1] == ACM_INIT_TABLE_PAIRS]
            assert len(tbl_1845) == 2, f"{tag}: 发生二次冗余 ACM 表初始化：{tbl_1845}"
            if is_full and entry_name == "mp3_tail_0237c0":
                assert all((c, r) in mon.p04_writes for c in (0x58, 0x5C) for r in range(0x7C, 0x84))
                assert all((c, r) in mon.p04_writes for c in (0x58, 0x5C) for r in range(0x20, 0x30))
            assert len(mon.unmute_sr_snapshots) == 2, f"{tag}: 应仅单次双片解静音：{mon.unmute_sr_snapshots}"
            assert mon.page == {0x58: 0, 0x5C: 0} and emu.read_u(0x0002BBDF, 1) == 0
            total_abi += emu.abi_checked_calls

    return {
        "t16_live_lr_mono_96k_192k_no_clobber_ok": True,
        "t17_reinit_mp3_tail_preserve_sr_ok": True,
        "sr_reinit_abi_checked_calls": total_abi,
    }
