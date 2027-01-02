"""BT8961B 固件蓝牙修复与优化专项 Unicorn 回归套件（A1/A2/A3/B1/B2）。

覆盖五项 W149-FW-BT-FIXES 闭环断言：
  - A1 (BUG-FW1): 热切一拖二同步写 0x17E54 与运行态 0x21748 (max_acl_link)，并运行真 0x1007F60C..0x1007F636
                  证明热关一拖二后单连 Page Scan 立即切为 bt_set_scan(0)；
  - A2 (BUG-FW2): BLE F23 SET USB 仅置独立易失位 0x0002BBDF bit3 (0x08)，不污染 0x2BBE3 bit5；
                  is_background(19/6)==1 且 source_packet 放行，随后 HID 0x25 LED 持久写盘 -> 冷启后 NVRAM 0xC0 bit5 仍为 0；
  - A3 (BUG-FW3): 0x2BBF1 拆分持久 bits[1:0] 与会话运行态 bits[3:2]；暖重启 (BT->USB(ka=OFF)->BT) 保留
                  persist=0 临时态且不复活「持久 ON + 临时 OFF」，落盘 0xD0 严格满足 ext_flags & 0xFC == 0；
  - B1 (BLE ADV): 全三档 (v2-lite/v2-full/v2-debug) 运行真 0x1005B452..0x1005B4B6，验证
                  *(u16*)0x2314C == *(u16*)0x2314E == 0x140 (200.0 ms) 且 ble_set_adv_param(a0=0x140, a1=0x140)；
  - B2 (+40 ms):  v2-full/v2-debug 单连 (0x17E54==1) 保持 60/80 ms，一拖二 (0x17E54==2) 在热切 0x10054D30、
                  流启动 0x10054F4C 与 stock_bt_latency_get (0x10055106) 上均精确返回 100 ms (SBC) / 120 ms (AAC)。
"""
from __future__ import annotations

import struct

from .emulator import RV32Emulator, create_v2_harness
from .rom_stubs import A0, A1, A2, A3, A4, A5, DONE, FLASH, S0, S1, S2, T1, T3, fot_tool


def _verify_b1_ble_adv_200ms(xcod: bytes) -> dict[str, object]:
    """B1：运行真 0x1005B452..0x1005B4B6，断言 0x2314C/0x2314E 与 ble_set_adv_param 均为 0x140 (200.0 ms)。"""
    emu = RV32Emulator(xcod)
    emu.write_u(0x17F02, 1, 1)  # ble_auto_adv = 1
    adv_params: list[tuple[int, int]] = []

    emu.custom_hooks[FLASH + 0x46B9E] = lambda e, _a: (e.record("ble_adv_en_cfg", e.u.reg_read(A0)), e.ret(0), True)[2]

    def on_set_adv_param(e: RV32Emulator, _a: int) -> bool:
        adv_params.append((e.u.reg_read(A0) & 0xFFFF, e.u.reg_read(A1) & 0xFFFF))
        e.ret(0)
        return True

    emu.custom_hooks[FLASH + 0x58A04] = on_set_adv_param
    emu.run(FLASH + 0x5B452, stop=FLASH + 0x5B4B6)

    int_min = emu.read_u(0x2314C, 2)
    int_max = emu.read_u(0x2314E, 2)
    assert int_min == 0x140 and int_max == 0x140, f"B1 预期 0x2314C/E=0x140 (200 ms)，实际 ({int_min:#x}, {int_max:#x})"
    assert adv_params == [(0x140, 0x140)], f"B1 ble_set_adv_param 入参异常：{adv_params}"
    return {"b1_ble_adv_interval_hex": "0x140", "b1_ble_adv_ms": 200.0}


def _verify_a1_multipoint_runtime_sync(xcod: bytes) -> dict[str, object]:
    """A1 (BUG-FW1)：热开关一拖二同步更新 0x17E54 与 0x21748，并在真 0x1007F60C 上验证 Page Scan 立即关闭。"""
    emu, _ = create_v2_harness(xcod)
    def run_page_scan_ctrl(active_links: int) -> int:
        emu.write_u(0x1429F, 0, 1)  # 无额外强制可发现标志
        emu.write_u(0x142A1, 0, 1)
        emu.u.reg_write(A0, active_links)
        emu.run(FLASH + 0x7F60C, stop=FLASH + 0x476EC)
        return emu.u.reg_read(A0) & 0xFF

    def send_hid(pkt: bytes) -> None:
        emu.u.mem_write(0x64000, pkt.ljust(64, b"\x00"))
        emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)

    # 初始单连
    emu.write_u(0x17E54, 1, 1)
    emu.write_u(0x21748, 1, 1)
    emu.write_u(0x4E53B, 1, 1)
    assert run_page_scan_ctrl(1) == 0, "单连 1 ACL 时 Page Scan 应为 OFF (0)"

    # 热开一拖二 (HID 0x3C sub 4, en=1, force_disable_ldac=1, persist=0)
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x01, 0x01, 0x00]))
    assert emu.read_u(0x17E54) == 2 and emu.read_u(0x21748) == 2, (
        f"A1 热开后 0x17E54/0x21748 未同步为 2：({emu.read_u(0x17E54)}, {emu.read_u(0x21748)})"
    )
    assert run_page_scan_ctrl(1) == 2, "A1 热开一拖二后 1 ACL 时应立即开启 Page Scan (2)"

    # 热关一拖二 (GAIA F31 op 0x0E, en=0, force_disable_ldac=0, persist=0)
    pdu = bytes([0x00, 0x1D, 0x3E, 0x0E, 0x00, 0x00, 0x00])
    emu.u.mem_write(0x38004, pdu)
    emu.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), 1), seed_sentinels=True)
    assert emu.read_u(0x17E54) == 1 and emu.read_u(0x21748) == 1, (
        f"A1 热关后 0x17E54/0x21748 未同步为 1：({emu.read_u(0x17E54)}, {emu.read_u(0x21748)})"
    )
    assert run_page_scan_ctrl(1) == 0, "A1 热关一拖二后 1 ACL 时 Page Scan 必须立即关闭 (0)"
    return {"a1_live_21748_sync_ok": True, "a1_page_scan_off_on_hot_disable": True}


def _verify_a2_no_nvram_c0_leak(xcod: bytes) -> dict[str, object]:
    """A2 (BUG-FW2)：BLE F23 SET USB 置位 0x2BBDF bit3 不污染 0x2BBE3 bit5；后续 LED 持久保存后冷启 0xC0 bit5 仍为 0。"""
    emu, st = create_v2_harness(xcod)
    emu.write_u(0x0002BBE3, 0x00, 1)
    emu.write_u(0x0002BBDF, 0x00, 1)
    emu.write_u(0x4E557, 0, 1)  # SOURCE = BT
    emu.write_u(0x4E4C0, 4, 1)  # MODE = 4

    # 1) BLE (transport=1) F23 SET USB -> MODE=19, 0x2BBDF bit3=1, 0x2BBE3 bit5=0, 0 Flash 写
    pdu = bytes([0x00, 0x1D, 0x2E, 0x02, 0x01])
    emu.u.mem_write(0x38004, pdu)
    emu.calls.clear()
    emu.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), 1), seed_sentinels=True)
    assert emu.read_u(0x4E4C0) == 19
    assert (emu.read_u(0x0002BBDF) & 0x08) == 0x08, "A2 BLE F23 SET USB 必须置位 0x2BBDF bit3"
    assert (emu.read_u(0x0002BBE3) & 0x20) == 0x00, "A2 BLE F23 SET USB 严禁污染 0x2BBE3 bit5"
    assert "cm_sync" not in emu.calls and "cm_write" not in emu.calls

    # 2) is_background(19) == 1, is_background(6) == 1 且 source_packet 在 USB 态放行合法 BLE 包
    for usb_mode in (19, 6):
        emu.u.reg_write(A5, usb_mode)
        emu.run(FLASH + 0x242E0, stop=DONE, seed_sentinels=True)
        assert emu.u.reg_read(T1) == 1, f"A2 0x2BBDF bit3=1 时 is_background({usb_mode}) 必须为 1"

    emu.write_u(0x4E4C0, 19, 1)
    emu.write_u(0x4E557, 1, 1)
    f23_get = bytes([0x00, 0x1D, 0x2E, 0x01])
    emu.u.mem_write(0x38010, f23_get)
    emu.u.reg_write(A4, 0x38010)
    emu.u.reg_write(A5, len(f23_get))
    emu.u.reg_write(T1, DONE)
    emu.run(FLASH + 0x1C874, stop=DONE)
    assert emu.u.reg_read(T3) == 0, "A2 0x2BBDF bit3=1 时 source_packet 必须放行 USB 背景态 F23 GET"

    # 3) F31 op 0x07 状态快照中 v2_cfg_flags 仍报告 bit5 == 0（不误翻用户 USB 保活开关）
    emu.ble_notifications.clear()
    snap_pdu = bytes([0x00, 0x1D, 0x3E, 0x07])
    emu.u.mem_write(0x38004, snap_pdu)
    emu.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(snap_pdu), 1), seed_sentinels=True)
    assert len(emu.ble_notifications) == 1 and (emu.ble_notifications[0][4 + 10] & 0x20) == 0

    # 4) 同电源周期内触发一次持久 v2_cfg_t 写盘（HID 0x25 LED mode=1, bri=128, RGB=(10,20,30), persist=1）
    led_pkt = bytes([0x4B, 0x01, 0x25, 0x06, 0x01, 0x80, 10, 20, 30, 0x01])
    emu.u.mem_write(0x64000, led_pkt.ljust(64, b"\x00"))
    emu.calls.clear()
    emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
    assert len(emu.calls.get("cm_sync", [])) == 1
    c0_blob = st["nvram"][0xC0]
    assert fot_tool.verify_v2_cfg_bytes(c0_blob)
    assert (c0_blob[3] & 0x20) == 0x00, f"A2 NVRAM 0xC0 泄漏了 usb_keepalive bit5：flags={c0_blob[3]:#x}"

    # 5) H-1 / M-1a: 切入非 USB 模式 (0x1001E460 -> v2_pop_run_pre_hook，覆盖 MODE 19 退出与 usbdev 提前退出)
    #    必须自动清除易失 0x2BBDF bit3；而在 MODE 19 -> MODE 6 (USB 枚举完成) 期间必须保持 bit3 不被误清！
    emu.custom_hooks[0x00026FE0] = lambda e, _a: (e.ret(0), True)[1]
    emu.custom_hooks[FLASH + 0x1E650] = lambda e, _a: (e.ret(0), True)[1]
    emu.write_u(0x4E4C0, 6, 1)
    emu.run(FLASH + 0x1E460, stop=FLASH + 0x1E464, check_callee_saved=True)
    assert (emu.read_u(0x0002BBDF) & 0x08) == 0x08, "H-1: MODE 19->6 不得提前清除 POP_BLE_USB_KA_TMP"
    emu.write_u(0x4E4C0, 7, 1)  # 离开 USB 切入 AUX
    emu.run(FLASH + 0x1E460, stop=FLASH + 0x1E464, check_callee_saved=True)
    assert (emu.read_u(0x0002BBDF) & 0x08) == 0x00, "H-1: 切离 USB 模式后 v2_pop_run_pre_hook 未清除 POP_BLE_USB_KA_TMP"
    emu.u.reg_write(A5, 19)
    emu.run(FLASH + 0x242E0, stop=DONE, seed_sentinels=True)
    assert emu.u.reg_read(T1) == 0, "M-1: 退出 USB 后 is_background(19) 应归零"

    # 6) M-1b: 重新经 BLE F23 SET USB 置位 bit3；无关 HID 0x29 (仅改 PROMPT_MUTE) 保持 bit3，
    #          而显式 HID 0x29 (mask=0x20, val=0x00, persist=0) 关闭 usb_keepalive 必须立即清除 bit3！
    emu.write_u(0x4E557, 0, 1)
    emu.write_u(0x4E4C0, 4, 1)
    emu.u.mem_write(0x38004, pdu)
    emu.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), 1), seed_sentinels=True)
    assert (emu.read_u(0x0002BBDF) & 0x08) == 0x08
    unrelated_29 = bytes([0x4B, 0x01, 0x29, 0x04, 0xFF, 0x08, 0x08, 0x00])
    emu.u.mem_write(0x64000, unrelated_29.ljust(64, b"\x00"))
    emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
    assert (emu.read_u(0x0002BBDF) & 0x08) == 0x08, "M-1: 仅改 PROMPT_MUTE 不得误清活动中的 POP_BLE_USB_KA_TMP"
    clear_ka_29 = bytes([0x4B, 0x01, 0x29, 0x04, 0xFF, 0x20, 0x00, 0x00])
    emu.u.mem_write(0x64000, clear_ka_29.ljust(64, b"\x00"))
    emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
    assert (emu.read_u(0x0002BBDF) & 0x08) == 0x00, "M-1: 显式关闭 usb_keepalive 未清除 POP_BLE_USB_KA_TMP"
    emu.u.reg_write(A5, 19)
    emu.run(FLASH + 0x242E0, stop=DONE, seed_sentinels=True)
    assert emu.u.reg_read(T1) == 0, "M-1: 显式关闭 usb_keepalive 后 is_background(19) 必须立即归零"

    # 7) 冷启（清零 0x2BBDF 与 0x2BBF0..0x2BBFF，从 NVRAM 0xC0 重载）-> usb_keepalive 仍为 0 且 is_background(19)==0
    emu.write_u(0x0002BBDF, 0x00, 1)
    emu.u.mem_write(0x0002BBF0, b"\x00" * 16)
    emu.u.reg_write(S1, 0x4E4EC)
    emu.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
    assert (emu.read_u(0x0002BBE3) & 0x20) == 0x00 and (emu.read_u(0x0002BBDF) & 0x08) == 0x00
    emu.u.reg_write(A5, 19)
    emu.run(FLASH + 0x242E0, stop=DONE, seed_sentinels=True)
    assert emu.u.reg_read(T1) == 0, "A2 冷启后未开启持久 usb_keepalive 时 is_background(19) 必须为 0"
    return {"a2_no_nvram_c0_leak_ok": True, "m1_tmp_ka_clear_on_exit_and_disable_ok": True}


def _verify_a3_warm_bt_restart_and_b2_floor(xcod: bytes) -> dict[str, object]:
    """A3 (BUG-FW3) + B2 (+40 ms 一拖二低延迟安全缓冲)：验证暖重启会话保活、0xD0 掩码卫生与 0x10054D30/0x10054F4C。"""
    emu, st = create_v2_harness(xcod)

    # 增强 stock_bt_stack_init (0x1005E386) 桩：忠实复现 0x1005DC9C..0x1005DCA2 将 0x17E54 复制至 0x21748
    def on_bt_stack_init(e: RV32Emulator, _a: int) -> bool:
        e.record("bt_stack_init")
        e.write_u(0x21748, e.read_u(0x17E54, 1), 1)
        e.ret(1)
        return True

    emu.custom_hooks[FLASH + 0x5E386] = on_bt_stack_init

    def send_hid(pkt: bytes) -> bytes | None:
        emu.hid_replies.clear()
        emu.u.mem_write(0x64000, pkt.ljust(64, b"\x00"))
        emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
        return emu.hid_replies[-1] if emu.hid_replies else None

    def warm_bt_restart() -> None:
        """模拟 BT -> USB(keepalive=OFF) -> BT 暖重启：保留 0x2BBF0..0x2BBFF，仅重置 BT 栈运行态并重跑 bt_cfg_init。"""
        emu.write_u(0x17E54, 1, 1)
        emu.write_u(0x21748, 1, 1)
        emu.write_u(0x142A2, 0, 1)
        emu.write_u(0x41328, 0, 4)
        emu.write_u(0x40ACC, 280, 2)
        emu.write_u(0x17E4E, 0x0045, 2)
        emu.write_u(0x4E53B, st["nvram"].get(0xF7, b"\x01")[0], 1)
        emu.write_u(0x402A8 + 0x48, 0x00, 1)
        emu.u.reg_write(A4, 0x402A8)
        emu.run(FLASH + 0x21EF6, stop=FLASH + 0x21F06, check_callee_saved=True)
        emu.run(FLASH + 0x21F52, stop=FLASH + 0x21F56, check_callee_saved=True)

    def cold_boot() -> None:
        emu.u.mem_write(0x0002BBF0, b"\x00" * 16)
        emu.write_u(0x4E53B, st["nvram"].get(0xF7, b"\x01")[0], 1)
        emu.u.reg_write(S1, 0x4E4EC)
        emu.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
        warm_bt_restart()

    # 1) A3 Case 1: 临时 ON (persist=0) 在暖重启后存活，且后续平衡 persist=1 落盘 0xD0 不泄漏 bits[3:2]
    st["nvram"].clear()
    st["nvram"][0xF7] = b"\x01"
    cold_boot()
    assert emu.read_u(0x2BBF1) == 0x00 and emu.read_u(0x17E54) == 1 and emu.read_u(0x21748) == 1

    emu.write_u(0x21711, 2, 1)  # AAC
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x01, 0x01, 0x00]))  # multipoint ON (persist=0) -> 同步置 V2_RUN_BT_PAIR2
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x03, 0x01, 0x01, 0x00]))        # bt_game_mode ON (persist=0)
    assert emu.read_u(0x2BBF1) == 0x1C, f"A3 临时双开后 0x2BBF1 应为 0x1C (含 V2_RUN_BT_PAIR2)，实际 {emu.read_u(0x2BBF1):#x}"
    assert emu.read_u(0x40ACC, 2) == 120, f"B2 一拖二+AAC 应为 120 ms，实际 {emu.read_u(0x40ACC, 2)}"

    warm_bt_restart()
    assert emu.read_u(0x17E54) == 2 and emu.read_u(0x21748) == 2, "A3 暖重启后临时 multipoint 丢失"
    assert emu.read_u(0x4E53B) == 0 and (emu.read_u(0x17E4E, 2) & 0x0040) == 0
    assert ((emu.read_u(0x41328, 4) >> 20) & 1) == 1 and emu.read_u(0x40ACC, 2) == 120, (
        f"A3 暖重启后临时 bt_game_mode 丢失或未叠加 B2 +40 ms：{emu.read_u(0x40ACC, 2)}"
    )

    # 触发一次平衡 persist=1 写 NVRAM 0xD0：验证 ext_flags 严格剥离 bits[3:2]（bits[7:2] == 0）
    send_hid(bytes([0x4B, 0x01, 0x3D, 0x06, 0x01]) + struct.pack("<HHB", 10, 20, 1))
    d0_tmp = st["nvram"][0xD0]
    assert fot_tool.verify_v2_cfg_ext_bytes(d0_tmp), "A3 落盘 0xD0 CRC/格式校验失败"
    assert d0_tmp[3] == 0x00, f"A3 落盘 0xD0 泄漏了临时运行位：ext_flags={d0_tmp[3]:#x}"

    # 冷启后临时 ON 必须归零（仅持久平衡 10/20 存活）
    cold_boot()
    assert emu.read_u(0x2BBF1) == 0x00 and emu.read_u(0x17E54) == 1 and emu.read_u(0x21748) == 1
    assert ((emu.read_u(0x41328, 4) >> 20) & 1) == 0 and emu.read_u(0x40ACC, 2) == 280
    assert emu.read_u(0x2BBF6, 2) == 10 and emu.read_u(0x2BBF8, 2) == 20

    # 2) A3 Case 2: 持久 ON + 临时 OFF 在暖重启后保持 OFF，冷启后恢复持久 ON
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x01, 0x01, 0x01]))  # multipoint ON (persist=1) -> 同步置 V2_RUN_BT_PAIR2
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x03, 0x01, 0x01, 0x01]))        # bt_game_mode ON (persist=1)
    assert emu.read_u(0x2BBF1) == 0x1F
    d0_pers = st["nvram"][0xD0]
    assert fot_tool.verify_v2_cfg_ext_bytes(d0_pers) and d0_pers[3] == 0x03
    assert (d0_pers[3] & 0xFC) == 0x00

    send_hid(bytes([0x4B, 0x01, 0x3C, 0x04, 0x04, 0x00, 0x00, 0x00]))  # multipoint temp OFF (persist=0)
    send_hid(bytes([0x4B, 0x01, 0x3C, 0x03, 0x01, 0x00, 0x00]))        # bt_game_mode temp OFF (persist=0)
    assert emu.read_u(0x2BBF1) == 0x03
    assert emu.read_u(0x17E54) == 1 and emu.read_u(0x21748) == 1 and ((emu.read_u(0x41328, 4) >> 20) & 1) == 0

    warm_bt_restart()
    assert emu.read_u(0x17E54) == 1 and emu.read_u(0x21748) == 1, "A3 暖重启错误复活了已临时关闭的 multipoint"
    assert ((emu.read_u(0x41328, 4) >> 20) & 1) == 0 and emu.read_u(0x40ACC, 2) == 280, (
        "A3 暖重启错误复活了已临时关闭的 bt_game_mode"
    )

    cold_boot()
    assert emu.read_u(0x2BBF1) == 0x0F and emu.read_u(0x17E54) == 2 and emu.read_u(0x21748) == 2
    assert ((emu.read_u(0x41328, 4) >> 20) & 1) == 1 and emu.read_u(0x40ACC, 2) == 120

    # 3) B2 全矩阵验证：同时覆盖 live toggle (0x10054D30)、a2dp_play_init (0x10054F4C) 与 stock_bt_latency_get (0x10055106)
    emu.custom_hooks[0x00025DE8] = lambda e, _a: (e.ret(1), True)[1]
    emu.custom_hooks[FLASH + 0x2F700] = lambda e, _a: (e.record("dac_slew", e.u.reg_read(A0)), e.ret(0), True)[2]

    b2_matrix: dict[str, int] = {}
    for mp_val, mp_tag in ((1, "1acl"), (2, "2acl")):
        for codec_id, codec_tag, exp_ms in (
            (0, "sbc", 60 if mp_val == 1 else 100),
            (2, "aac", 80 if mp_val == 1 else 120),
        ):
            emu.write_u(0x17E54, mp_val, 1)
            emu.write_u(0x21711, codec_id, 1)
            emu.write_u(0x21712, 0x10, 1)  # SBC 44.1k flag
            emu.write_u(0x21714, 0x10, 1)  # AAC 44.1k flag
            # (a) live toggle 0x10054D30: 先关后开
            send_hid(bytes([0x4B, 0x01, 0x3C, 0x03, 0x01, 0x00, 0x00]))
            assert emu.read_u(0x40ACC, 2) == 280
            send_hid(bytes([0x4B, 0x01, 0x3C, 0x03, 0x01, 0x01, 0x00]))
            assert emu.read_u(0x40ACC, 2) == exp_ms, f"B2 0x10054D30 ({mp_tag},{codec_tag})={emu.read_u(0x40ACC, 2)} != {exp_ms}"
            # (b) stream init 0x10054F4C（含完整 ABI 哨兵校验）
            emu.write_u(0x40ACC, 0, 2)
            emu.run(FLASH + 0x54F4C, stop=DONE, seed_sentinels=True)
            assert emu.read_u(0x40ACC, 2) == exp_ms, f"B2 0x10054F4C ({mp_tag},{codec_tag})={emu.read_u(0x40ACC, 2)} != {exp_ms}"
            # (c) stock_bt_latency_get (0x10055106)
            emu.run(FLASH + 0x55106, stop=DONE, seed_sentinels=True)
            got_ms = emu.u.reg_read(A0) & 0xFFFF
            assert got_ms == exp_ms, f"B2 stock_bt_latency_get ({mp_tag},{codec_tag})={got_ms} != {exp_ms}"
            b2_matrix[f"{mp_tag}_{codec_tag}"] = got_ms

    return {
        "a3_warm_bt_restart_ok": True,
        "a3_nvram_d0_mask_clean": True,
        "b2_latency_matrix_ms": b2_matrix,
        "abi_checked_calls": emu.abi_checked_calls,
    }


def run_bt_fixes_regression(xcod: bytes, is_full: bool) -> dict[str, object]:
    """执行 W149-FW-BT-FIXES + W179-A (E-28) 专项回归：全三档跑 B1 + U-MP-1，v2-full/v2-debug 全量跑 A1..A3/B1/B2/U-MP-1..6。"""
    from .checks_multipoint_bt import run_multipoint_bt_regression

    res: dict[str, object] = {}
    res.update(_verify_b1_ble_adv_200ms(xcod))
    if is_full:
        res.update(_verify_a1_multipoint_runtime_sync(xcod))
        res.update(_verify_a2_no_nvram_c0_leak(xcod))
        res.update(_verify_a3_warm_bt_restart_and_b2_floor(xcod))
    res.update(run_multipoint_bt_regression(xcod, is_full=is_full))
    return res
