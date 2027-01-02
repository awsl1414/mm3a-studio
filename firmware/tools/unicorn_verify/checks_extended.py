"""自定义固件 v2.1 / v2-debug 扩展验证（Case U-06）、防爆音与 BLE 保活（Case U-09）及全量补丁回归入口。"""
from __future__ import annotations

import math
from pathlib import Path
import struct

from .bluetrum_isa import _u32
from .checks_adversarial import (
    _case_u07_adversarial_boundary_matrix,
    _case_urt_dual_slot_roundtrip,
    _verify_xres_silent_pack_against_baseline,
)
from .checks_bt_fixes import run_bt_fixes_regression
from .checks_w166_remediation import run_w166_remediation_suite
from .checks_core import _assert_uac_fu2_descriptor, _verify_uac_ep0_on_xcod
from .checks_fine_vol import _case_u12_fine_volume_suite
from .checks_ota_guard import (
    _case_u05_module_d_ota_disc_guard,
    _run_ota_reset_with_bts_hazard,
    _verify_post_reset_power_on_check_do,
)
from .checks_pop_stress import run_pop_stress_tests
from .checks_v2_base import (
    _case_u02_module_b_hid_and_flash,
    _case_u03_sleep_led_nvram,
    _case_u04_guard_v2_and_gaia_f31,
    _compute_info_checksum,
)
from .emulator import RV32Emulator, create_v2_harness
from .rom_stubs import (
    A0,
    A1,
    A2,
    A3,
    A4,
    A5,
    ACM_INIT_TABLE_PAIRS,
    DEFAULT_PROFILES_DIR,
    DONE,
    FLASH,
    MANIFEST,
    PC,
    S0,
    S1,
    S2,
    S3,
    T1,
    _attach_real_bt_dispatch,
    build_patch,
    fot_tool,
)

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
        e.ret(1)
        return True

    emu.custom_hooks[FLASH + 0x0E46E] = on_hid_send
    emu.custom_hooks[FLASH + 0x1D77C] = on_acm_i2c
    emu.custom_hooks[FLASH + 0x1D6DA] = lambda e, _a: (e.record("acm_i2s_reinit"), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x1D99C] = lambda e, _a: (e.record("acm_init_all", e.u.reg_read(A0)), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x1D92C] = lambda e, _a: (e.record("acm_mute"), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x1D964] = lambda e, _a: (e.record("acm_unmute"), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x30868] = lambda e, _a: (
        e.u.mem_write(e.u.reg_read(A0), b"\x00" * e.u.reg_read(A2)),
        e.record("cm_read", e.u.reg_read(A1), e.u.reg_read(A2)),
        e.ret(0),
        True,
    )[3]
    emu.custom_hooks[FLASH + 0x308CA] = lambda e, _a: (e.record("cm_write", e.u.reg_read(A1), e.u.reg_read(A2)), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x307B8] = lambda e, _a: (e.record("cm_sync"), e.ret(0), True)[2]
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
    assert struct.unpack_from("<HHHBBBBBH B".replace(" ", ""), r3b_sbc, 4) == (0xFF00, 0x4000, 0x9F80, 10, 0x01, 1, 2, 0, 60, 1)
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
    assert r3b_aac is not None and struct.unpack_from("<HHHBBBBBHB", r3b_aac, 4) == (0xFF00, 0x4000, 0x9F80, 10, 0x01, 1, 2, 2, 80, 1)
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

    # 2) HID 0x3C 真配对 (FW-4 真实 RV32IMC 扫描链)、不关机清 PDL、一拖二 LDAC 互斥
    hci_ctx = int(bt_state["hci_ctx_addr"])
    emu.calls.clear()
    emu.write_u(hci_ctx + 0x6C, 0, 1)
    emu.write_u(0x2176C, 2, 2)
    emu.write_u(0x21798, 0, 2)
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x02, 0x02, 0x01]))
    assert emu.calls.get("bt_disconnect_acl") == [(0x010400FF,)]
    assert emu.calls.get("hci_scan_enable") == [(3,)] and emu.read_u(hci_ctx + 0x6C, 1) == 3
    assert (emu.read_u(0x2BBF1, 1) & 0x10) == 0x10

    emu.calls.clear()
    emu.write_u(hci_ctx + 0x6C, 0, 1)
    emu.write_u(0x2176C, 2, 2)
    emu.write_u(0x4E4C0, 4, 1)  # BT mode
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x02, 0x03, 0x01]))
    assert emu.calls.get("bt_disconnect_acl") == [(0x010400FF,)]
    assert emu.calls.get("hci_scan_enable") == [(3,)] and emu.read_u(hci_ctx + 0x6C, 1) == 3
    assert (emu.read_u(0x2BBF1, 1) & 0x10) == 0x00  # 清 PDL 同步清除陈旧 V2_RUN_BT_PAIR2
    assert len(emu.calls.get("cm_sync", [])) == 1 and emu.read_u(0x4E4C0) == 4  # 非 TWS 真实 ACL 断连+清 PDL+可发现，绝不关机！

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
    assert emu.calls.get("acm_init_all") == [(16,)] and "acm_i2s_reinit" not in emu.calls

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
        for stub_va in (0x000E034C, 0x0002621A):
            emu.u.mem_write(stub_va, b"\x82\x80")
        emu.write_u(0x17E93, 1, 1)
        emu.custom_hooks[FLASH + 0x23DF4] = lambda e, _a: (events.append(("i2s_exit",)), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x23ECA] = lambda e, _a: (events.append(("i2s_cfg_init", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[FLASH + 0x28A30] = lambda e, _a: (events.append(("dac_clk_en", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[0x0002621A] = lambda e, _a: (events.append(("src_cfg", e.u.reg_read(A0))), e.ret(0), True)[2]
        emu.custom_hooks[0x000E034C] = lambda e, _a: (
            events.append(("rom_dac_spr_set", e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2), e.u.reg_read(A3))),
            e.ret(0),
            True,
        )[2]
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

    # --- T-02: v2_acm_i2s_reinit_safe (0x1001D6DA) 非桩化 0x100270EC：翻转顺序、保留 96 kHz 与 0x142FC ---
    emu, ev = make_emu()
    emu.write_u(0x0002BBDF, 0, 1)
    emu.write_u(0x4E575, 0, 1)
    emu.write_u(0x4E53E, 0x0A, 1)  # 96 kHz 分支
    emu.write_u(0x4E53F, 0x0A, 1)
    emu.write_u(0x4E4C0, 4, 1)     # BT 模式
    emu.write_u(0x1420C, 0x8000, 2)
    emu.write_u(0x142FC, 6, 4)     # SPDIF 速率缓存不得被清零
    emu.run(FLASH + 0x1D6DA, stop=DONE, seed_sentinels=True)
    unmute_idxs = [i for i, e in enumerate(ev) if e[0] == "i2c" and e[2] == 4 and e[3] == 0x03]
    cfg_idx = next(i for i, e in enumerate(ev) if e[0] == "i2s_cfg_init")
    clk_idx = next(i for i, e in enumerate(ev) if e == ("dac_clk_en", 1))
    spr_idx = next(i for i, e in enumerate(ev) if e == ("rom_dac_spr_set", 0x00, 0x04, 0x00, 0x07))
    tbl_1845 = [e for e in ev if e[0] == "acm_tbl" and e[2] == ACM_INIT_TABLE_PAIRS]
    assert len(tbl_1845) == 2 and all(e[3] == 0x04 and e[4] == 0x0E for e in tbl_1845), f"T-02 1845 对表异常：{tbl_1845}"
    assert emu.read_u(0x4E53E, 1) == 0x0A and emu.read_u(0x4E53F, 1) == 0x0A, "T-02 必须保留 SYS+0x52/53 == 0x0A"
    assert emu.read_u(0x142FC, 4) == 6, "T-02 不得抹除 0x142FC SPDIF 采样率缓存"
    assert len(unmute_idxs) == 2 and cfg_idx < clk_idx < spr_idx < unmute_idxs[0]
    assert ("mdelay", 15) in ev[spr_idx : unmute_idxs[0]], "T-02 缺少保留采样率复位后 mdelay(15)"
    for e in ev:
        if e[0] == "i2c":
            assert e[2] in (0, 4), f"T-02 越界写入 ACM 寄存器：{e}"
    assert emu.read_u(0x0002BBDF, 1) == 0 and emu.read_u(0x1420C, 2) == 0x82D8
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
    usb_enter_va = decode_jal_target(0x01FCB6)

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

    # --- T-05: MODE 19 -> MODE 6 (无 mp3_res_play 路径，枚举 400 ms 后才解静音) ---
    emu, ev = make_emu()
    emu.write_u(0x0002BBDF, 0, 1)
    emu.write_u(0x4E575, 0, 1)
    emu.write_u(0x4E53E, 0, 1)
    emu.write_u(0x4E53F, 0, 1)
    emu.write_u(0x4E4C0, 6, 1)
    emu.run(run_pre_va, stop=DONE, seed_sentinels=True)
    assert emu.read_u(0x0002BBDF, 1) == (0x04 | 0x02), "T-05 进 MODE 6 应置 POP_ENTER_DEFER 并完成预静音"
    assert ("i2c", 0x5C, 4, 0x0E) in ev
    ev.clear()
    emu.u.reg_write(A0, 400)
    emu.run(usb_enter_va, stop=DONE, seed_sentinels=True)
    assert ev.index(("mdelay", 400)) < ev.index(("mdelay", 25)) < ev.index(("i2c", 0x58, 4, 0x03))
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

    # --- T-07: v2-full / v2-debug 平衡 + 单声道回归（OPT-01 统一经 stock_acm_i2s_reinit -> v2_acm_init_unmute_gate，0 触碰 P06..P09） ---
    t07_checked = False
    if is_full:
        emu, ev = make_emu()
        emu.write_u(0x0002BBDF, 0, 1)
        emu.write_u(0x4E575, 0, 1)
        emu.write_u(0x4E53E, 0x0A, 1)
        emu.write_u(0x0002BBF6, 40, 2)  # left_trim_steps = 40
        emu.write_u(0x0002BBF8, 0, 2)
        emu.write_u(0x0002BBF5, 1, 1)   # mono = 1
        emu.run(FLASH + 0x1D6DA, stop=DONE, seed_sentinels=True)
        # 解析页状态，校验 P04:7C..83 平衡、P04:20..2F 单声道反相、Page-00 归位与 P06..P09 零写入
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
        assert page_by_chip == {0x58: 0, 0x5C: 0}, f"T-07 退出后未归位 Page 0：{page_by_chip}"
        assert all((0x5C, r) in p04_writes for r in range(0x7C, 0x84)), "T-07 缺少左箱 P04:7C..83 平衡写入"
        assert all((c, r) in p04_writes for c in (0x58, 0x5C) for r in range(0x20, 0x30)), (
            "T-07 缺少双箱 P04:20..2F 单声道混音矩阵写入"
        )
        # Ch2 低音必须保持 180° 反相 (-0.7071 = 0xFFA57D87)
        assert bytes(p04_writes[(0x58, r)] for r in range(0x28, 0x2C)) == bytes.fromhex("ffa57d87")
        assert ev[-1] == ("i2c", 0x5C, 4, 0x03), f"T-07 末尾应解静音：{ev[-4:]}"
        # POP_ENTER_DEFER==1 + mono==1 时，stock_acm_i2s_reinit 严禁提前解静音且必须归位 Page 0
        ev.clear()
        emu.write_u(0x0002BBDF, 0x04 | 0x02, 1)
        emu.run(FLASH + 0x1D6DA, stop=DONE, seed_sentinels=True)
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
            # CRIT-03 修复：原厂 0..16 提示音音量 14 自动按 (14*100+8)>>4 = 88 映射至 0..100 细调表
            assert ("set_prompt_vol", 88) in ev and ("mp3_start",) in ev and ("mp3_stop",) in ev, (
                f"T-08 PROMPT_MUTE==0 应按 0..100 映射音量 (88) 正常播提示音：{ev}"
            )
        total_abi += emu.abi_checked_calls

    # --- T-09: BLE F23 SET USB 自动置位独立易失位 0x0002BBDF bit3 (0x08)，严禁污染 0x2BBE3 bit5 (BUG-FW2) ---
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
            # C-1 真原厂约定：BLE (transport=1) 传整帧长 len(pdu)=5，SPP (transport=0, 0x10028290) 传负载长 len(pdu)-4=1
            emu.u.reg_write(A1, len(pdu) if transport == 1 else len(pdu) - 4)
            emu.u.reg_write(A2, transport)
            emu.run(FLASH + 0x28176, stop=DONE, seed_sentinels=True)

        # (a) BLE (s2=1) F23 SET USB -> RAM 0x0002BBDF |= 0x08, 0x0002BBE3 bit5 == 0, 0 Flash 写, is_background(19)==1
        emu.write_u(0x0002BBE3, 0x00, 1)
        emu.write_u(0x0002BBDF, 0x00, 1)
        emu.write_u(0x4E557, 0, 1)  # SOURCE = BT
        emu.write_u(0x4E4C0, 4, 1)  # MODE = 4
        send_f23_set(1, 1)
        assert emu.read_u(0x4E4C0, 1) == 19, "T-09a BLE F23 SET USB 应切 MODE 19"
        assert (emu.read_u(0x0002BBDF, 1) & 0x08) == 0x08, "T-09a BLE F23 SET USB 必须置位 0x2BBDF bit3 (POP_BLE_USB_KA_TMP)"
        assert (emu.read_u(0x0002BBE3, 1) & 0x20) == 0x00, "T-09a BLE F23 SET USB 严禁污染持久镜像 0x2BBE3 bit5"
        assert flash_ops == [], f"T-09a 仅允许易失 RAM 置位，禁止写 Flash：{flash_ops}"
        # 复验 is_background(19) 在易失位 0x2BBDF bit3 置位后返回 t1==1（绝不触发 bt_off）
        emu.u.reg_write(A5, 19)
        emu.run(FLASH + 0x242E0, stop=DONE, seed_sentinels=True)
        assert emu.u.reg_read(T1) == 1, "T-09a 置位后 is_background(19) 必须返回 1"

        # (b) BLE (s2=1) F23 SET AUX -> 不误置 USB keepalive
        emu.write_u(0x0002BBE3, 0x00, 1)
        emu.write_u(0x0002BBDF, 0x00, 1)
        emu.write_u(0x4E557, 0, 1)
        emu.write_u(0x4E4C0, 4, 1)
        send_f23_set(1, 2)
        assert emu.read_u(0x4E4C0, 1) == 7
        assert (emu.read_u(0x0002BBDF, 1) & 0x08) == 0 and (emu.read_u(0x0002BBE3, 1) & 0x20) == 0

        # (c) SPP (s2=0) F23 SET USB -> 不置 BLE USB keepalive
        emu.write_u(0x0002BBE3, 0x00, 1)
        emu.write_u(0x0002BBDF, 0x00, 1)
        emu.write_u(0x4E557, 0, 1)
        emu.write_u(0x4E4C0, 4, 1)
        send_f23_set(0, 1)
        assert emu.read_u(0x4E4C0, 1) == 19
        assert (emu.read_u(0x0002BBDF, 1) & 0x08) == 0 and (emu.read_u(0x0002BBE3, 1) & 0x20) == 0
        assert flash_ops == []
        total_abi += emu.abi_checked_calls
        t09_checked = True

    stress_res = run_pop_stress_tests(xcod, baseline_xcod, is_full)
    total_abi += stress_res.pop("stress_abi_checked_calls")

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
        **stress_res,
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
    ep0_res = _verify_uac_ep0_on_xcod(patched_img.xcod, is_debug=is_debug, fine_vol=True)
    # Case U-12: 全三档 0..100 精细主音量引擎（0.50 dB/步、AVRCP、旋钮 +-2、UAC 零越界、冷启升级/恢复）
    u12_res = _case_u12_fine_volume_suite(patched_img.xcod, is_full)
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
    bt_fixes_res = run_bt_fixes_regression(patched_img.xcod, is_full)
    w166_res = run_w166_remediation_suite(patched_img.xcod, is_full, is_debug)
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
        "bt_fixes": bt_fixes_res,
        "w166": w166_res,
        "u12": u12_res,
        "urt": urt_res,
    }
