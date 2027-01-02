"""W179-A (勘误 E-28) 蓝牙一拖二第二台设备配对、BLE ADV Flags 与真配对模式 Unicorn 回归套件（U-MP-1..U-MP-6）。

全部 6 项场景均运行真实 BT8961B RV32IMC 指令链（严禁截桩 msg 0x0C 或 0x0102XXXX）：
  - U-MP-1 (全三档): 真执行 FUN_ram_1002172a (0x1002172A)，断言 ADV_IND Flags == 0x06 (LE General | BR/EDR Not Supported)；
  - U-MP-2 (v2-full+): HID 0x3C sub 4 与 GAIA F31 op 0x0E 开启一拖二 -> 置位 V2_RUN_BT_PAIR2 -> 设备 1 重连
                       0x1005B146(3) (link_count=1) 后仍维持 *(u8*)(hci_ctx+0x6C) == 3 (Inquiry + Page Scan ON)；
  - U-MP-3 (v2-full+): 设备 2 连入 0x1005B146(3) (link_count=2) -> scan=0 且自动清除 V2_RUN_BT_PAIR2；随后断回
                       link_count=1 (0x1005B146(1)) -> 仅保留 Page Scan (scan=2)；
  - U-MP-4 (v2-full+): 一拖二 1/2 连接态且 V2_RUN_BT_PAIR2=0 时，执行 HID 0x3C sub 2 与 GAIA F31 op 0x0C ->
                       0 次断连设备 1 (0x1005E3E6)、置位 V2_RUN_BT_PAIR2、GAIA ACK 正常、真链路提交 scan=3；
  - U-MP-5 (v2-full+): 满槽态 (1/1 单连 与 2/2 一拖二) 执行 HID 0x3C sub 2 与 GAIA F31 op 0x0C ->
                       先发 GAIA ACK 再断连 Classic ACL (0x1005E3E6(0xFF))、保活 BLE (0x4131D==2)、真链路提交 scan=3；
  - U-MP-6 (v2-full+): NVRAM 0xD0 严格剥离 V2_RUN_BT_PAIR2 (buf[3] & ~0x03 == 0)、关闭一拖二与清 PDL 同步清除锁存。
"""
from __future__ import annotations

from .emulator import RV32Emulator, create_v2_harness
from .rom_stubs import DONE, FLASH, fot_tool

V2_RUN_BT_PAIR2 = 0x10


def _verify_u_mp_1_ble_adv_flags(xcod: bytes) -> dict[str, object]:
    """U-MP-1 (全三档)：运行真 FUN_ram_1002172a (0x1002172A)，断言 BLE ADV_IND Flags == 0x06。"""
    emu = RV32Emulator(xcod)
    adv_buf = 0x65000
    emu.u.mem_write(adv_buf, b"\xAA" * 32)
    emu.u.mem_write(0x40313, b"MOONDROP MM3A\x00")
    ret_len = emu.run(FLASH + 0x2172A, stop=DONE, args=(adv_buf, 31), seed_sentinels=True)
    adv = bytes(emu.u.mem_read(adv_buf, 31))
    assert ret_len == 22, f"U-MP-1: FUN_ram_1002172a 返回长度应为 22，实际 {ret_len}"
    assert adv[0:3] == bytes([0x02, 0x01, 0x06]), (
        f"U-MP-1: BLE ADV_IND Flags 必须为 [02, 01, 06]，实际 {adv[0:3].hex(' ')}"
    )
    assert adv[3:7] == bytes([0x03, 0xFF, 0x42, 0x06]), (
        f"U-MP-1: Manufacturer Specific AD 异常：{adv[3:7].hex(' ')}"
    )
    assert adv[7:9] == bytes([0x0E, 0x09]) and adv[9:22] == b"MOONDROP MM3A", (
        f"U-MP-1: Complete Local Name AD 异常：{adv[7:22]!r}"
    )
    return {
        "u_mp_1_adv_flags_hex": "0x06",
        "u_mp_1_adv_len": ret_len,
    }


def _send_hid(emu: RV32Emulator, pkt: bytes) -> None:
    emu.u.mem_write(0x64000, pkt.ljust(64, b"\x00"))
    emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)


def _send_gaia_f31(emu: RV32Emulator, op: int, payload: bytes = b"") -> bytes:
    emu.ble_notifications.clear()
    pdu = bytes([0x00, 0x1D, 0x3E, op]) + payload
    emu.u.mem_write(0x38004, pdu)
    emu.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), 1), seed_sentinels=True)
    assert len(emu.ble_notifications) == 1, f"GAIA F31 op {op:#x} 应回 1 帧通知，实际 {emu.ble_notifications}"
    return emu.ble_notifications[0]


def _set_classic_links(emu: RV32Emulator, count: int) -> None:
    """设置真实 Classic ACL 槽位状态（由原厂 0x100561C2 读取 0x2176C / 0x21798）。"""
    emu.write_u(0x2176C, 2 if count >= 1 else 0, 2)
    emu.write_u(0x21798, 2 if count >= 2 else 0, 2)
    emu.write_u(0x4131C, 6 if count >= 1 else 2, 1)


def _verify_u_mp_2_to_6(xcod: bytes) -> dict[str, object]:
    """U-MP-2..U-MP-6 (v2-full / v2-debug)：全链路真 RV32IMC 一拖二配对与反假绿验证。"""
    emu, st = create_v2_harness(xcod)
    hci_ctx = int(st["hci_ctx_addr"])

    # -------------------------------------------------------------------------
    # U-MP-2: HID 0x3C sub 4 与 GAIA F31 op 0x0E 开启一拖二 -> V2_RUN_BT_PAIR2=1
    #         设备 1 重连 (link_count=1) 触发真 0x1005B146(3) -> 保持 scan=3 (Inquiry+Page ON)
    # -------------------------------------------------------------------------
    for via in ("hid", "gaia"):
        emu.write_u(0x17E54, 1, 1)
        emu.write_u(0x21748, 1, 1)
        emu.write_u(0x2BBF1, 0, 1)
        emu.write_u(0x4E53B, 1, 1)
        emu.write_u(hci_ctx + 0x6C, 0, 1)
        _set_classic_links(emu, 1)
        if via == "hid":
            _send_hid(emu, bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x01, 0x01, 0x00]))
        else:
            rsp = _send_gaia_f31(emu, 0x0E, bytes([1, 1, 0]))
            assert rsp == bytes([0x00, 0x1D, 0x3F, 0x0E, 1, 1]), f"U-MP-2 GAIA F31 op 0x0E 响应异常：{rsp.hex()}"
        assert emu.read_u(0x17E54, 1) == 2 and emu.read_u(0x21748, 1) == 2, f"U-MP-2({via}): max_acl 未同步为 2"
        assert (emu.read_u(0x2BBF1, 1) & V2_RUN_BT_PAIR2) == V2_RUN_BT_PAIR2, f"U-MP-2({via}): V2_RUN_BT_PAIR2 未置位"

        # 模拟设备 1 (Mac) 1~3 秒后自动回连 (link_count=1 -> HCI evt 0x03 -> 0x1005B146(3))
        _set_classic_links(emu, 1)
        emu.write_u(hci_ctx + 0x6C, 0, 1)
        emu.calls.clear()
        emu.run(FLASH + 0x5B146, stop=DONE, args=(3,), seed_sentinels=True)
        assert emu.read_u(hci_ctx + 0x6C, 1) == 3, (
            f"U-MP-2({via}): 设备 1 回连后必须维持 scan=3，实际 {emu.read_u(hci_ctx + 0x6C, 1)}"
        )
        assert emu.calls.get("hci_scan_enable") == [(3,)]

    # -------------------------------------------------------------------------
    # U-MP-3: 设备 2 连入 (link_count=2) -> scan=0 且自动清零 V2_RUN_BT_PAIR2；
    #         随后掉回 link_count=1 -> 仅保留 Page Scan (scan=2)，不持久暴露 Inquiry Scan
    # -------------------------------------------------------------------------
    _set_classic_links(emu, 2)
    emu.calls.clear()
    emu.run(FLASH + 0x5B146, stop=DONE, args=(3,), seed_sentinels=True)
    assert emu.read_u(hci_ctx + 0x6C, 1) == 0, f"U-MP-3: 2/2 满槽时 scan 必须为 0，实际 {emu.read_u(hci_ctx + 0x6C, 1)}"
    assert (emu.read_u(0x2BBF1, 1) & V2_RUN_BT_PAIR2) == 0, "U-MP-3: 2/2 满槽时必须自动清零 V2_RUN_BT_PAIR2"

    _set_classic_links(emu, 1)
    emu.calls.clear()
    emu.run(FLASH + 0x5B146, stop=DONE, args=(1,), seed_sentinels=True)
    assert emu.read_u(hci_ctx + 0x6C, 1) == 2, (
        f"U-MP-3: 清锁存后回落 1/2 必须为 Page-only (scan=2)，实际 {emu.read_u(hci_ctx + 0x6C, 1)}"
    )

    # -------------------------------------------------------------------------
    # U-MP-4: multipoint=1, link_count=1, V2_RUN_BT_PAIR2=0 时点击「进入配对」
    #         (HID 0x3C sub 2 & GAIA F31 op 0x0C) -> 0 次断连设备 1，真链路提交 scan=3！
    # -------------------------------------------------------------------------
    for via in ("hid", "gaia"):
        emu.write_u(0x17E54, 2, 1)
        emu.write_u(0x21748, 2, 1)
        emu.write_u(0x142A1, 0, 1)  # 实机门禁=0，证明 0x1005CCB0 c.nop 真正生效
        emu.write_u(0x2BBF1, 0x04, 1)  # multipoint active, PAIR2=0
        emu.write_u(hci_ctx + 0x6C, 2, 1)
        emu.write_u(0x4131D, 2, 1)
        _set_classic_links(emu, 1)
        emu.calls.clear()
        st["events"].clear()
        if via == "hid":
            _send_hid(emu, bytes([0x4B, 0x01, 0x3C, 0x02, 0x02, 0x01]))
        else:
            rsp = _send_gaia_f31(emu, 0x0C, bytes([1]))
            assert rsp == bytes([0x00, 0x1D, 0x3F, 0x0C, 1]), f"U-MP-4 GAIA ACK 异常：{rsp.hex()}"
            ev_kinds = [ev[0] for ev in st["events"] if ev[0] in ("gaia_send", "bt_disconnect_acl", "hci_scan_enable")]
            assert ev_kinds == ["gaia_send", "hci_scan_enable"], f"U-MP-4 GAIA 事件时序异常：{ev_kinds}"
        assert "bt_disconnect_acl" not in emu.calls, f"U-MP-4({via}): 1/2 空闲槽位严禁断连设备 1！"
        assert (emu.read_u(0x2BBF1, 1) & V2_RUN_BT_PAIR2) == V2_RUN_BT_PAIR2
        assert emu.read_u(hci_ctx + 0x6C, 1) == 3, (
            f"U-MP-4({via}): 真链路应提交 scan=3，实际 {emu.read_u(hci_ctx + 0x6C, 1)}"
        )
        assert emu.calls.get("hci_scan_enable") == [(3,)]

    # -------------------------------------------------------------------------
    # U-MP-5: 满槽态 (1/1 单连 与 2/2 一拖二) 执行 HID 0x3C sub 2 & GAIA F31 op 0x0C ->
    #         先发 GAIA ACK、断连 Classic ACL 一次、保活 BLE (0x4131D==2)、真链路提交 scan=3！
    # -------------------------------------------------------------------------
    for max_acl, links in ((1, 1), (2, 2)):
        for via in ("hid", "gaia"):
            emu.write_u(0x17E54, max_acl, 1)
            emu.write_u(0x21748, max_acl, 1)
            emu.write_u(0x142A1, 0, 1)
            emu.write_u(0x2BBF1, 0x04 if max_acl == 2 else 0x00, 1)
            emu.write_u(hci_ctx + 0x6C, 0, 1)
            emu.write_u(0x4131D, 2, 1)  # BLE GATT 活跃连接
            _set_classic_links(emu, links)
            emu.calls.clear()
            st["events"].clear()
            if via == "hid":
                _send_hid(emu, bytes([0x4B, 0x01, 0x3C, 0x02, 0x02, 0x01]))
            else:
                rsp = _send_gaia_f31(emu, 0x0C, bytes([1]))
                assert rsp == bytes([0x00, 0x1D, 0x3F, 0x0C, 1])
                ev_kinds = [
                    ev[0] for ev in st["events"] if ev[0] in ("gaia_send", "bt_disconnect_acl", "hci_scan_enable")
                ]
                assert ev_kinds == ["gaia_send", "bt_disconnect_acl", "hci_scan_enable"], (
                    f"U-MP-5({max_acl}/{links}, gaia): 必须先发 GAIA ACK 再断连再开扫描：{ev_kinds}"
                )
            assert emu.calls.get("bt_disconnect_acl") == [(0x010400FF,)], (
                f"U-MP-5({max_acl}/{links}, {via}): 满槽配对必须调用一次 0x1005E3E6(0xFF)"
            )
            assert emu.read_u(0x4131D, 1) == 2, f"U-MP-5({max_acl}/{links}, {via}): BLE 活跃连接 0x4131D 被破坏"
            assert emu.read_u(hci_ctx + 0x6C, 1) == 3, (
                f"U-MP-5({max_acl}/{links}, {via}): 满槽配对后最终 scan 必须为 3，实际 {emu.read_u(hci_ctx + 0x6C, 1)}"
            )

    # -------------------------------------------------------------------------
    # U-MP-6: NVRAM 0xD0 严格剥离 V2_RUN_BT_PAIR2 + 关闭一拖二/清 PDL 同步清除锁存
    # -------------------------------------------------------------------------
    st["nvram"].clear()
    emu.write_u(0x17E54, 1, 1)
    emu.write_u(0x21748, 1, 1)
    emu.write_u(0x2BBF1, 0, 1)
    emu.write_u(0x4E53B, 1, 1)
    _send_hid(emu, bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x01, 0x01, 0x01]))  # persist=1
    assert (emu.read_u(0x2BBF1, 1) & V2_RUN_BT_PAIR2) == V2_RUN_BT_PAIR2
    d0 = st["nvram"][0xD0]
    assert fot_tool.verify_v2_cfg_ext_bytes(d0), "U-MP-6: NVRAM 0xD0 校验失败"
    assert (d0[3] & ~0x03) == 0 and d0[3] == 0x01, (
        f"U-MP-6: v2_cfg_ext_save_sync 泄漏了 V2_RUN_BT_PAIR2 至 NVRAM 0xD0：buf[3]={d0[3]:#x}"
    )

    # 关闭一拖二 (en=0) 立即清除 V2_RUN_BT_PAIR2
    _send_hid(emu, bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x00, 0x00, 0x00]))
    assert (emu.read_u(0x2BBF1, 1) & V2_RUN_BT_PAIR2) == 0, "U-MP-6: 关闭一拖二未清除 V2_RUN_BT_PAIR2"

    # 清 PDL (HID 0x3C sub 3) 同步清除陈旧 V2_RUN_BT_PAIR2 并提交 scan=3
    emu.write_u(0x2BBF1, V2_RUN_BT_PAIR2, 1)
    emu.write_u(hci_ctx + 0x6C, 0, 1)
    _set_classic_links(emu, 1)
    _send_hid(emu, bytes([0x4B, 0x01, 0x3C, 0x02, 0x03, 0x01]))
    assert (emu.read_u(0x2BBF1, 1) & V2_RUN_BT_PAIR2) == 0, "U-MP-6: 清 PDL 未清除陈旧 V2_RUN_BT_PAIR2"
    assert emu.read_u(hci_ctx + 0x6C, 1) == 3, "U-MP-6: 清 PDL 后未恢复 scan=3"

    return {
        "u_mp_2_reconnect_keeps_scan3_ok": True,
        "u_mp_3_full_autoclear_and_page_only_ok": True,
        "u_mp_4_pair_1of2_preserves_dev1_ok": True,
        "u_mp_5_pair_full_ack_first_ble_intact_ok": True,
        "u_mp_6_nvram_d0_strip_and_disable_clear_ok": True,
        "u_mp_abi_checked_calls": emu.abi_checked_calls,
    }


def run_multipoint_bt_regression(xcod: bytes, is_full: bool) -> dict[str, object]:
    """运行 W179-A (E-28) 全量回归：全三档跑 U-MP-1，v2-full/v2-debug 跑 U-MP-1..U-MP-6。"""
    res: dict[str, object] = {}
    res.update(_verify_u_mp_1_ble_adv_flags(xcod))
    if is_full:
        res.update(_verify_u_mp_2_to_6(xcod))
    return res
