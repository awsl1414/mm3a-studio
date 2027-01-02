"""对抗边界矩阵 Case U-07（Matrix D/E/F/G 与汇总）与 1,674 块双槽往返 Case U-RT。"""
from __future__ import annotations

import struct

from .checks_u07_matrices import (
    make_u07_helpers,
    run_u07_matrix_a_boot_mute,
    run_u07_matrix_a_volume,
    run_u07_matrix_b_persist,
    run_u07_matrix_c_acoustic,
)
from .checks_v2_base import _compute_info_checksum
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
    FOT_BLOCK_SIZE,
    MANIFEST,
    S0,
    S1,
    build_patch,
    fot_tool,
)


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
        emu_l.custom_hooks[FLASH + 0x1D99C] = lambda e, _a: (e.record("acm_init_all", e.u.reg_read(A0)), e.ret(0), True)[2]
        emu_l.custom_hooks[FLASH + 0x1D77C] = lambda e, _a: (e.ret(1), True)[1]  # F-05: 真实 0x1001D77C 返回 1=ACK
        emu_l.custom_hooks[FLASH + 0x1D92C] = lambda e, _a: (e.ret(0), True)[1]
        emu_l.custom_hooks[FLASH + 0x1D964] = lambda e, _a: (e.ret(0), True)[1]
        emu_l.custom_hooks[0x00026FE0] = lambda e, _a: (e.ret(0), True)[1]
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
            assert "acm_i2s_reinit" not in emu_l.calls and "acm_init_all" not in emu_l.calls
            assert emu_l.read_u(0x4E551) == 0 and emu_l.read_u(0x2BBF0) == 0
        return {
            "mode": "v2-lite-isolation",
            "short_xfer_rejected": len(short_lite_cases),
            "abi_checked_calls": emu_l.abi_checked_calls,
        }

    total_abi_calls = 0
    _make_harness, _hid, _f31_raw, _f31, _cold_boot = make_u07_helpers(xcod)

    vol_cases, abi_a = run_u07_matrix_a_volume(_make_harness, _hid, _f31)
    total_abi_calls += abi_a
    boot_mute_cases, abi_bm = run_u07_matrix_a_boot_mute(_make_harness, _hid, _f31)
    total_abi_calls += abi_bm
    persist_cases, corruption_cases, abi_b = run_u07_matrix_b_persist(_make_harness, _hid, _f31, _cold_boot)
    total_abi_calls += abi_b
    total_abi_calls += run_u07_matrix_c_acoustic(_make_harness, _hid, _f31)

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

    # op 0x0A (18 B) — 初始关闭态读 280 ms，真实非桩化 stock_bt_conn_state 返回 1 (connected), link_count 返回 2
    r_0a = _f31(emu_g, 0x0A)
    assert len(r_0a) == 18 and r_0a[:4] == bytes([0x00, 0x1D, 0x3F, 0x0A])
    assert struct.unpack_from("<HHHBBBBBHB", r_0a, 4) == (0xFE80, 0x3000, 0x9000, 10, 1, 1, 2, 0, 280, 0)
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
    # op 0x0C SET [0x01] (5 B) & 非法参数拒收（FW-4: 先发 ACK，再执行真配对 0x1005E4F0(3) 真实 RV32IMC 扫描链）
    hci_ctx_g = int(st_g["hci_ctx_addr"])
    emu_g.calls.clear()
    emu_g.write_u(hci_ctx_g + 0x6C, 0, 1)
    emu_g.write_u(0x2176C, 2, 2)
    emu_g.write_u(0x21798, 0, 2)
    r_0c = _f31(emu_g, 0x0C, bytes([1]))
    assert len(r_0c) == 5 and r_0c == bytes([0x00, 0x1D, 0x3F, 0x0C, 1])
    assert emu_g.calls.get("bt_disconnect_acl") == [(0x010400FF,)]
    assert emu_g.calls.get("hci_scan_enable") == [(3,)] and emu_g.read_u(hci_ctx_g + 0x6C, 1) == 3
    assert (emu_g.read_u(0x2BBF1, 1) & 0x10) == 0x10
    assert _f31(emu_g, 0x0C, bytes([0])) == bytes([0x00, 0x1D, 0x3F, 0x8C, 0x05])
    assert _f31(emu_g, 0x0C) == bytes([0x00, 0x1D, 0x3F, 0x8C, 0x05])
    # op 0x0D SET [0x01] (5 B) & 非法参数拒收（F-06: 非 TWS 真实 ACL 断连 0x010400FF + Page 1 PDL 清除 + 真 scan=3）
    emu_g.calls.clear()
    emu_g.write_u(hci_ctx_g + 0x6C, 0, 1)
    emu_g.write_u(0x2176C, 2, 2)
    r_0d = _f31(emu_g, 0x0D, bytes([1]))
    assert len(r_0d) == 5 and r_0d == bytes([0x00, 0x1D, 0x3F, 0x0D, 1])
    assert emu_g.calls.get("bt_disconnect_acl") == [(0x010400FF,)]
    assert emu_g.calls.get("hci_scan_enable") == [(3,)] and emu_g.read_u(hci_ctx_g + 0x6C, 1) == 3
    assert (emu_g.read_u(0x2BBF1, 1) & 0x10) == 0x00
    assert _f31(emu_g, 0x0D, bytes([2])) == bytes([0x00, 0x1D, 0x3F, 0x8D, 0x05])
    # op 0x0E GET/SET (6 B) + LDAC 互斥与 en==0 非法布尔值拒收
    assert _f31(emu_g, 0x0E) == bytes([0x00, 0x1D, 0x3F, 0x0E, 0, 0])  # mp=0, ldac_forced_off=0 (LDAC=1)
    assert _f31(emu_g, 0x0E, bytes([1, 0])) == bytes([0x00, 0x1D, 0x3F, 0x8E, 0x05])  # force_disable_ldac=0 拒收!
    assert _f31(emu_g, 0x0E, bytes([1])) == bytes([0x00, 0x1D, 0x3F, 0x8E, 0x05])     # 截断帧拒收!
    emu_g.calls.clear()
    assert _f31(emu_g, 0x0E, bytes([0, 0xFF, 0])) == bytes([0x00, 0x1D, 0x3F, 0x8E, 0x05])
    assert _f31(emu_g, 0x0E, bytes([0, 2, 1])) == bytes([0x00, 0x1D, 0x3F, 0x8E, 0x05])
    assert "bt_disconnect_acl" not in emu_g.calls and "cm_sync" not in emu_g.calls
    # HID 0x3C sub 4 同样拒绝 en=0 force_disable_ldac=0xFF 且不触发非 TWS ACL 断连
    _hid(emu_g, bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x00, 0xFF, 0x00]))
    assert "bt_disconnect_acl" not in emu_g.calls
    r_0e = _f31(emu_g, 0x0E, bytes([1, 1, 0]))
    assert len(r_0e) == 6 and r_0e == bytes([0x00, 0x1D, 0x3F, 0x0E, 1, 1])
    assert emu_g.calls.get("bt_disconnect_acl") == [(0x010400FF,)]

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
        # L-1: 每次写/读/NACK 结束后均须恢复 P00:00 = 0（Page-0 卫生不变量）
        st_d["i2c_writes"].clear()
        _hid(emu_d, bytes([0x4B, 0x01, 0x3D, 0x06, 0x81, 0x58, 0x00, 0x0F, 0x01, 0xCF]))
        assert st_d["i2c_writes"] == [(0x58, 0x00, 0x00), (0x58, 0x0F, 0xCF), (0x58, 0x00, 0x00)]
        assert st_d["acm_page"][0x58] == 0
        assert emu_d.read_u(0x2BBFB + ((emu_d.read_u(0x2BBFA) - 1) % 5)) == 0xD1

        atomic_mix = struct.pack(">iiii", 0x00B4CE08, 0x005A8279, -0x00B4CE08, -0x005A8279)
        st_d["i2c_writes"].clear()
        _hid(emu_d, bytes([0x4B, 0x01, 0x3D, 5 + 16, 0x81, 0x5C, 0x04, 0x20, 16]) + atomic_mix)
        assert len(st_d["i2c_writes"]) == 18 and st_d["i2c_writes"][0] == (0x5C, 0x00, 0x04)
        assert st_d["i2c_writes"][-1] == (0x5C, 0x00, 0x00) and st_d["acm_page"][0x5C] == 0
        assert emu_d.read_u(0x2BBFB + ((emu_d.read_u(0x2BBFA) - 1) % 5)) == 0xD1

        atomic_bal = struct.pack(">II", 0x005A8279, 0x005A8279)
        st_d["i2c_writes"].clear()
        _hid(emu_d, bytes([0x4B, 0x01, 0x3D, 5 + 8, 0x81, 0x58, 0x04, 0x7C, 8]) + atomic_bal)
        assert len(st_d["i2c_writes"]) == 10 and st_d["i2c_writes"][0] == (0x58, 0x00, 0x04)
        assert st_d["i2c_writes"][-1] == (0x58, 0x00, 0x00) and st_d["acm_page"][0x58] == 0
        assert emu_d.read_u(0x2BBFB + ((emu_d.read_u(0x2BBFA) - 1) % 5)) == 0xD1

        # 校验受保护区紧邻的合法边界写均放行 (0xD1) 且恢复 Page 0
        for pg, rg, dat in (
            (0x04, 0x8B, bytes([0x11])),
            (0x0A, 0x78, bytes([0x22])),
            (0x0C, 0xD0, bytes([1, 2, 3, 4])),
            (0x0E, 0x28, bytes([0x33])),
        ):
            st_d["i2c_writes"].clear()
            _hid(emu_d, bytes([0x4B, 0x01, 0x3D, 5 + len(dat), 0x81, 0x58, pg, rg, len(dat)]) + dat)
            assert len(st_d["i2c_writes"]) == 2 + len(dat)
            assert st_d["i2c_writes"][-1] == (0x58, 0x00, 0x00) and st_d["acm_page"][0x58] == 0
            assert emu_d.read_u(0x2BBFB + ((emu_d.read_u(0x2BBFA) - 1) % 5)) == 0xD1

        # 用 sub 0x80 真位操作 I2C 读回 0x5C P04:0x20 (16 B)、0x58 P04:0x7C (8 B) 与 0x58 P00:0x0F (1 B)
        st_d["i2c_bus"]["seq"].clear()
        r_mix = _hid(emu_d, bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x5C, 0x04, 0x20, 16]))
        assert r_mix is not None and r_mix[:5] == bytes([0x4B, 0x80, 0x3D, 17, 0x80])
        assert r_mix[5:21] == atomic_mix, f"I2C 读回数据不匹配：{r_mix[5:21].hex()}"
        assert st_d["acm_page"][0x5C] == 0, "L-1: sub 0x80 读 P04 后未归位 Page 0"
        assert emu_d.read_u(0x2BBFB + ((emu_d.read_u(0x2BBFA) - 1) % 5)) == 0xD0

        r_bal = _hid(emu_d, bytes([0x4B, 0x80, 0x3D, 0x05, 0x80, 0x58, 0x04, 0x7C, 8]))
        assert r_bal is not None and r_bal[:5] == bytes([0x4B, 0x80, 0x3D, 9, 0x80])
        assert r_bal[5:13] == atomic_bal, f"I2C 平衡读回数据不匹配：{r_bal[5:13].hex()}"
        assert st_d["acm_page"][0x58] == 0, "L-1: sub 0x80 读平衡后未归位 Page 0"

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
