"""自定义固件 v2 基础模块验证：Case U-02（Module B）、Case U-03（休眠/LED/NVRAM）、Case U-04（Guard v2 / GAIA F31）。"""
from __future__ import annotations

import struct

from .checks_core import _assert_uac_fu2_descriptor, _verify_uac_ep0_on_xcod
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
    HID_OP_READ,
    HID_OP_WRITE,
    HID_REPORT_ID,
    MANIFEST,
    S0,
    S1,
    T1,
    T3,
    T4,
    fot_tool,
)

def _compute_info_checksum(boot_page: bytes | bytearray) -> int:
    """Bluetrum INFO 块 1 字节校验和：(-sum(page[0x100:0x10F] + page[0x110:0x23D])) & 0xFF。"""
    total = sum(boot_page[0x100:0x10F]) + sum(boot_page[0x110:0x23D])
    return (-total) & 0xFF


def _case_u02_module_b_hid_and_flash(xcod: bytes, is_full: bool, profile_id: int) -> dict:
    """Case U-02：Module B 零 Flash 磨损、HID 0x01/0x04/0x24/0x26/0x2D/0x2E/0x30/0x39、0x3A 阻断与 Mode 19->6。"""
    # 1) msg 0x794 Flash 磨损门控验证
    emu794 = RV32Emulator(xcod)
    emu794.u.mem_write(0x84270, b"\x82\x80")
    emu794.u.mem_write(0x84274, b"\x82\x80")
    emu794.write_u(0x4E4F4, 0x3F, 1)
    emu794.u.mem_write(0x24FF2, struct.pack(">h", -2633))
    emu794.write_u(0x2BBF0, 0, 1)  # v2_flash_commit_req = 0

    def stub0(name: str):
        def _h(e: RV32Emulator, _a: int) -> bool:
            e.record(name, e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2))
            e.ret(0)
            return True
        return _h

    def on_cm_page_offset(e: RV32Emulator, _a: int) -> bool:
        key = e.u.reg_read(A0)
        e.record("cm_page_offset", key, e.u.reg_read(A1))
        e.ret(0 if key == 0x800 else 0x80)
        return True

    def on_cm_save_page(e: RV32Emulator, _a: int) -> bool:
        e.record("cm_save_page", e.u.reg_read(A0))
        e.write_u(0x40588, 1, 1)
        e.ret(0)
        return True

    emu794.custom_hooks[0x84270] = stub0("mutex_lock")
    emu794.custom_hooks[0x84274] = stub0("mutex_unlock")
    emu794.custom_hooks[FLASH + 0x306E8] = on_cm_page_offset
    emu794.custom_hooks[FLASH + 0x3061E] = on_cm_save_page
    emu794.custom_hooks[FLASH + 0x215C0] = stub0("eq_apply")

    # 连续模拟 20 次 PRE_GAIN 变更后投递 0x794：必须 0 次写 Flash，仅调 eq_apply
    for idx in range(20):
        emu794.u.mem_write(0x24FF2, struct.pack(">h", -2633 - idx * 10))
        emu794.u.reg_write(S1, 0x4E4EC)
        emu794.run(FLASH + 0x1E1E2, stop=FLASH + 0x1DF5C)
    assert "cm_save_page" not in emu794.calls, f"v2 0x794 在未请求刷盘时不应写 Flash：{emu794.calls}"
    assert len(emu794.calls.get("eq_apply", [])) == 20

    # 置位 v2_flash_commit_req=1（模拟 HID 0x01/0x04）后再跑 0x794：执行刷盘并自动清零标志
    emu794.calls.clear()
    emu794.write_u(0x2BBF0, 1, 1)
    emu794.u.reg_write(S1, 0x4E4EC)
    emu794.run(FLASH + 0x1E1E2, stop=FLASH + 0x1DF5C)
    assert len(emu794.calls.get("cm_save_page", [])) == 2, f"显式刷盘应写入 PEQ+EQ 两页：{emu794.calls}"
    assert emu794.read_u(0x2BBF0) == 0, "刷盘完成后必须自动清零 v2_flash_commit_req"

    # 2) HID 0x4B 分发器完整验证（0x01/0x04/0x30/0x3A/0x2D + v2-full 0x39/0x24/0x26/0x2E）
    emu = RV32Emulator(xcod)
    nvram_store: dict[int, bytes] = {}

    def on_hid_send(e: RV32Emulator, _a: int) -> bool:
        buf, length = e.u.reg_read(A0), e.u.reg_read(A1)
        e.hid_replies.append(bytes(e.u.mem_read(buf, length)))
        e.ret(0)
        return True

    def on_cm_write(e: RV32Emulator, _a: int) -> bool:
        ptr, key, sz = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
        nvram_store[key] = bytes(e.u.mem_read(ptr, sz))
        e.record("cm_write", key, sz)
        e.ret(0)
        return True

    def on_cm_sync(e: RV32Emulator, _a: int) -> bool:
        e.record("cm_sync")
        e.ret(0)
        return True

    def on_set_vol(e: RV32Emulator, _a: int) -> bool:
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

    emu.custom_hooks[FLASH + 0x0E46E] = on_hid_send
    emu.custom_hooks[FLASH + 0x1D6DA] = stub0("acm_i2s_reinit")
    emu.custom_hooks[FLASH + 0x1D99C] = stub0("acm_init_all")
    emu.custom_hooks[FLASH + 0x1D77C] = stub0("acm_i2c_write")
    emu.custom_hooks[FLASH + 0x1D92C] = stub0("acm_mute")
    emu.custom_hooks[FLASH + 0x1D964] = stub0("acm_unmute")
    emu.custom_hooks[0x00026FE0] = stub0("mdelay")
    emu.custom_hooks[FLASH + 0x308CA] = on_cm_write
    emu.custom_hooks[FLASH + 0x307B8] = on_cm_sync
    # F-03: 仅桩硬件叶子，让真实 v2_set_vol_ram_only / 0x24648 运行
    emu.custom_hooks[0x247F0] = lambda e, _a: (e.ret(0), True)[1]
    emu.custom_hooks[0x25458] = lambda e, _a: (e.record("soft_vol", e.u.reg_read(A0)), e.ret(0), True)[2]
    emu.u.mem_write(0xE0938, b"\x82\x80")
    emu.custom_hooks[0xE0938] = lambda e, _a: (e.ret(0), True)[1]
    emu.write_u(0x4E4FA, 1, 1)
    emu.custom_hooks[FLASH + 0x0C014] = on_uac_mute
    emu.custom_hooks[FLASH + 0x28560] = stub0("led_update")
    # F-02: 严禁桩掉 0x1005D9BE；初始化非 TWS 连接态 (0x142A2=0, 0x4131C=6) 让真 RV32IMC 返回 1
    emu.write_u(0x142A2, 0, 1)
    emu.write_u(0x4003E, 1, 1)
    emu.write_u(0x4131C, 6, 1)

    # 初始化默认 v2_cfg_t 镜像
    emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg()))

    def send_hid(packet: bytes) -> tuple[bytes | None, list[int]]:
        emu.hid_replies.clear()
        emu.messages.clear()
        emu.u.mem_write(0x64000, packet.ljust(64, b"\x00"))
        emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
        return (emu.hid_replies[-1] if emu.hid_replies else None), list(emu.messages)

    # HID 0x01 / 0x04 SET 置位 v2_flash_commit_req 并投递 0x794
    for cmd in (0x01, 0x04):
        emu.write_u(0x2BBF0, 0, 1)
        reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, cmd, 0x00]))
        assert reply is None and msgs == [0x794], f"HID {cmd:#x} 应投递 0x794：{msgs}"
        assert emu.read_u(0x2BBF0) == 1

    # HID 0x30 SET + GET（修复 Hub Gu() reply[3]==0x01 且经 v2_acm_reload_safe 仅重载 ACM8625S，零调用 0x1001D6DA）
    emu.calls.clear()
    emu.write_u(0x4E551, 0, 1)
    emu.write_u(0x0002BBDF, 0, 1)
    reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x30, 0x01, 0x01]))
    assert reply is None and not msgs
    assert emu.read_u(0x4E551) == 1
    assert len(emu.calls.get("acm_init_all", [])) == 1 and emu.calls["acm_init_all"][0][0] == 16
    assert "acm_i2s_reinit" not in emu.calls, "HID 0x30 严禁调用破坏 I2S/时钟的 stock_acm_i2s_reinit"
    assert emu.read_u(0x0002BBDF, 1) == 0
    assert len(emu.calls.get("cm_sync", [])) == 1
    assert 0xC0 in nvram_store and fot_tool.verify_v2_cfg_bytes(nvram_store[0xC0])
    assert fot_tool.decode_v2_cfg(nvram_store[0xC0]).flags & 0x01
    lr_reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x30, 0x00]))
    assert lr_reply is not None and lr_reply[:5] == bytes([0x4B, 0x80, 0x30, 0x01, 0x01])

    # HID 0x3A（永久禁止 E-15）GET 与 SET 均严格拒绝
    emu.calls.clear()
    for op in (HID_OP_READ, HID_OP_WRITE):
        reply, msgs = send_hid(bytes([HID_REPORT_ID, op, 0x3A, 0x01, 0x01]))
        assert reply is None and not msgs and not emu.calls, f"HID 0x3A (op={op:#x}) 未被拦截"

    # HID 0x2D 5 路输入源切换（GET 与 SET 2=AUX，拒绝 5；LEN=0 载荷位于 raw[4]，与 mm3a-switch/mm3a-protocol 对齐）
    emu.write_u(0x4E557, 1, 1)  # USB
    emu.write_u(0x4E4C0, 6, 1)  # MODE=6
    r2d, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x2D, 0x00]))
    assert r2d is not None and r2d[:5] == bytes([0x4B, 0x80, 0x2D, 0x00, 0x01])
    _, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x2D, 0x01, 0x02]))
    assert emu.read_u(0x4E4C0) == 7 and not msgs
    _, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x2D, 0x01, 0x05]))
    assert emu.read_u(0x4E4C0) == 7 and not msgs

    # Mode 19 -> 6 激活钩子（0x01EE3C -> M3）
    emu_m3 = RV32Emulator(xcod)
    emu_m3.write_u(0x4E4C0, 19, 1)
    emu_m3.u.reg_write(S0, 0x4E4C0)
    emu_m3.u.reg_write(A0, 1)
    emu_m3.run(FLASH + 0x1EE3C, stop=FLASH + 0x1EE4E)
    assert emu_m3.read_u(0x4E4C0) == 6, f"M3 未将 MODE 19 激活为 6：{emu_m3.read_u(0x4E4C0)}"

    # Mode != 19（MODE == 7 AUX）负向分支：M3 不得改写非等待态模式
    emu_m3_neg = RV32Emulator(xcod)
    emu_m3_neg.write_u(0x4E4C0, 7, 1)
    emu_m3_neg.u.reg_write(S0, 0x4E4C0)
    emu_m3_neg.u.reg_write(A0, 1)
    emu_m3_neg.run(FLASH + 0x1EE3C, stop=FLASH + 0x1EE4E)
    assert emu_m3_neg.read_u(0x4E4C0) == 7, (
        f"M3 在 MODE==7 时不得误改写：{emu_m3_neg.read_u(0x4E4C0)}"
    )

    # 端到端状态转换：AUX(MODE=7) -> HID 0x2D 切 USB 写 MODE=19 -> 重复 0x2D USB 幂等 -> M3 激活为 MODE=6
    emu.calls.clear()
    assert emu.read_u(0x4E4C0) == 7
    reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x2D, 0x01, 0x01]))
    assert reply is None and not msgs and emu.read_u(0x4E4C0) == 19, (
        f"HID 0x2D 切 USB 应写入 MODE=19，实际：{emu.read_u(0x4E4C0)}"
    )
    reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x2D, 0x01, 0x01]))
    assert reply is None and not msgs and not emu.calls and emu.read_u(0x4E4C0) == 19, (
        f"MODE=19 下重复下发 HID 0x2D USB 必须保持幂等：{emu.read_u(0x4E4C0)}"
    )
    emu.u.reg_write(S0, 0x4E4C0)
    emu.u.reg_write(A0, 1)
    emu.run(FLASH + 0x1EE3C, stop=FLASH + 0x1EE4E)
    assert emu.read_u(0x4E4C0) == 6, (
        f"HID 0x2D->MODE 19 后经 M3 应激活为 MODE=6，实际：{emu.read_u(0x4E4C0)}"
    )
    reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x2D, 0x01, 0x01]))
    assert reply is None and not msgs and emu.read_u(0x4E4C0) == 6, (
        f"MODE=6 下重复下发 HID 0x2D USB 必须保持幂等：{emu.read_u(0x4E4C0)}"
    )

    expected_build_rev = MANIFEST.v2_firmware_release.build_revision
    expected_build_rev_le = struct.pack("<H", expected_build_rev)
    extra: dict[str, object] = {}
    if not is_full:
        # v2-lite 向后兼容不变量：严格拒收 HID 0x26 page=0 / page>=2 / len!=1 / SET，避免旧版 Studio 误判为 v2-full
        for bad_26 in (
            bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x00]),
            bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x01, 0x00]),
            bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x01, 0x02]),
            bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x02, 0x01, 0x00]),
            bytes([HID_REPORT_ID, HID_OP_WRITE, 0x26, 0x01, 0x01]),
        ):
            r_bad_26, _ = send_hid(bad_26)
            assert r_bad_26 is None, f"v2-lite 必须忽略非 page=1 的 HID 0x26：{bad_26.hex()}"
        # v2-lite HID 0x26 page=1 返回精确的 24 B 载荷：p[12]=0x02, p[13]=100, p[14..16]=V2_BUILD_REV, p[16]=1
        r26_lite_p1, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x01, 0x01]))
        assert r26_lite_p1 is not None and r26_lite_p1[:6] == bytes([0x4B, 0x80, 0x26, 24, 0x21, 0x01])
        assert r26_lite_p1[4 + 2 : 4 + 12] == bytes(10)
        assert r26_lite_p1[4 + 12] == 0x02 and r26_lite_p1[4 + 13] == 100
        assert r26_lite_p1[4 + 14 : 4 + 16] == expected_build_rev_le
        assert r26_lite_p1[4 + 16] == profile_id == 1
        assert r26_lite_p1[4 + 17 : 4 + 24] == bytes(7)
        extra["hid_26_lite_p1_rev"] = expected_build_rev
    if is_full:
        # HID 0x39 AUTO_SLEEP（SET 1 -> GET 4B 80 39 01 01）
        emu.calls.clear()
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x39, 0x01, 0x01]))
        r39, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x39, 0x00]))
        assert r39 is not None and r39[:5] == bytes([0x4B, 0x80, 0x39, 0x01, 0x01])
        assert emu.read_u(0x4E50C, 4) == 9000

        # HID 0x2E OFF_TIMER GET 读回修复（E-08）
        emu.write_u(0x4E514, 0xFFFFFFFF, 4)
        r2e_off, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x2E, 0x00]))
        assert r2e_off is not None and r2e_off[:6] == bytes([0x4B, 0x80, 0x2E, 0x02, 0x00, 0x00])
        emu.write_u(0x4E514, 1800, 4)
        r2e_on, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x2E, 0x00]))
        assert r2e_on is not None and r2e_on[:6] == bytes([0x4B, 0x80, 0x2E, 0x02, 0x01, 30])

        # HID 0x24 易失主音量与静音（零 Flash 写盘，动态上报 VOL_MAX=100，验证冷启 SPK_MUTE_LO=1 且 0x4E575[1]=0 时上报 muted=0）
        emu.write_u(0x402B7, 100, 1)
        emu.write_u(0x4E4F1, 12, 1)
        emu.write_u(0x4E56D, 1, 1)
        emu.write_u(0x4E575, 0x00, 1)
        emu.write_u(0x6200C, 0, 1)
        r24_boot, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x24, 0x00]))
        assert r24_boot is not None and r24_boot[:7] == bytes([0x4B, 0x80, 0x24, 0x03, 12, 0, 100])
        emu.calls.clear()
        emu.write_u(0x4E575, 0, 1)
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x24, 0x02, 75, 1]))
        assert emu.read_u(0x4E4F1) == 75 and emu.read_u(0x6200D) == 75
        assert emu.read_i16(0x6200A) == (75 - 100) * 128
        assert len(emu.calls.get("soft_vol", [])) == 1
        assert len(emu.calls.get("uac_mute", [])) == 1
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls
        assert (emu.read_u(0x4E575) & 0x0A) == 0x02  # bit1 mute=1, bit3 lazy-save=0 (F-03)
        r24, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x24, 0x00]))
        assert r24 is not None and r24[:7] == bytes([0x4B, 0x80, 0x24, 0x03, 75, 1, 100])

        # HID 0x26 page=0 24 B 快照与 page=1 VU 遥测（SYS+0x52 96 kHz = 10）
        emu.write_u(0x4E53E, 10, 1)  # 96 kHz
        emu.write_u(0x4E53B, 1, 1)   # LDAC on
        emu.write_u(0x14366, 0x1234, 2)
        emu.write_u(0x1436A, 0xFE10, 2)
        emu.write_u(0x14368, 0x5678, 2)
        r26_p0, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x00]))
        assert r26_p0 is not None and r26_p0[:6] == bytes([0x4B, 0x80, 0x26, 24, 0x20, profile_id])
        assert r26_p0[4 + 4] == 75 and r26_p0[4 + 17] == 10 and r26_p0[4 + 18] == 1
        r26_p1, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x01, 0x01]))
        assert r26_p1 is not None and r26_p1[:6] == bytes([0x4B, 0x80, 0x26, 24, 0x21, 0x01])
        assert struct.unpack_from("<HHHBB", r26_p1, 6) == (0x1234, 0xFE10, 0x5678, 10, 0x02)
        assert r26_p1[14] == 1  # bt_conn_state (非桩化 0x1005D9BE 真值: 0=未连, 1=已连)
        assert r26_p1[15] == 18 and r26_p1[16] == 0x03 and r26_p1[17] == 100  # max_peq_bands=18, CAP_PEQ_18BAND|CAP_FINE_VOL_100, vol_max=100
        assert r26_p1[18:20] == expected_build_rev_le, (
            f"HID 0x26 page=1 p[14..16] build_rev 异常：{r26_p1[18:20].hex()}"
        )
        assert r26_p1[20] == profile_id, f"HID 0x26 page=1 p[16] profile_id 异常：{r26_p1[20]}"
        assert r26_p1[21:28] == bytes(7), f"HID 0x26 page=1 p[17..24] 应全零：{r26_p1[21:28].hex()}"
        extra = {
            "hid_39_get": r39[:5].hex(),
            "hid_2e_off": r2e_off[:6].hex(),
            "hid_24_get": r24[:7].hex(),
            "hid_26_p0_hdr": r26_p0[:6].hex(),
            "hid_26_p1_clip": r26_p1[13],
            "abi_checked_calls": emu.abi_checked_calls,
        }

    return {
        "pregain_20x_cm_save": 0,
        "explicit_commit_cm_save": 2,
        "hid_30_get": lr_reply[:5].hex(),
        "hid_3a_blocked": True,
        "mode_19_to_6": True,
        **extra,
    }


def _case_u03_sleep_led_nvram(xcod: bytes, is_full: bool) -> dict:
    """Case U-03：动态休眠（R0）、BT 断连超时、WS2812B 调光/RGB 与冷启 NVRAM 恢复。"""
    # 1) RAM 重定位休眠滴答（0x000244D8）与 BT 断连超时（0x1001E92C）
    emu = RV32Emulator(xcod)
    emu.custom_hooks[FLASH + 0x1F93C] = lambda e, _a: (e.record("amp_standby"), e.ret(0), True)[2]

    def tick_digital_silence() -> None:
        emu.write_u(0x4E4C0, 8, 1)    # MODE=8 (SPDIF 数字路：8-8=0 <= 1)
        emu.write_u(0x4E558, 0x55, 2)  # SYS+0x6C = prev sample
        emu.write_u(0x17E34, 0x55, 2)  # current sample == prev -> 静音
        emu.u.reg_write(S0, 0x4E4EC)
        emu.run(0x000244D8, stop=0x00024524)

    if not is_full:
        # v2-lite 静态禁休眠：0x244DE 无条件跳 0x24524，0x1001E92C 置 a4=-1
        emu.write_u(0x4E55A, 1, 1)
        tick_digital_silence()
        assert emu.read_u(0x4E55A) == 1 and "amp_standby" not in emu.calls
        emu.run(FLASH + 0x1E92C, stop=FLASH + 0x1E930)
        assert emu.u.reg_read(A4) == 0xFFFFFFFF
        return {"mode": "v2-lite-static-no-idle", "bt_disc_a4": "0xffffffff"}

    # v2-full / v2-debug：auto_sleep=0 跑 1200 次不休眠
    emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x00, sleep_timeout_sec=60)))
    emu.write_u(0x4E55A, 1, 1)  # SYS+0x6E = awake
    emu.write_u(0x4E548, 0, 1)  # SYS+0x5C = LED_BLANK
    emu.write_u(0x14244, 0, 2)
    for _ in range(1200):
        tick_digital_silence()
    assert emu.read_u(0x4E55A) == 1 and emu.read_u(0x4E548) == 0 and emu.read_u(0x604, 4) == 0
    assert "amp_standby" not in emu.calls

    # auto_sleep=1 + timeout=60 s：第 60 tick 熄灯，第 61 tick 进入待机
    emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x02, sleep_timeout_sec=60)))
    emu.write_u(0x14244, 0, 2)
    for _ in range(60):
        tick_digital_silence()
    assert emu.read_u(0x4E548) == 1 and emu.read_u(0x4E55A) == 1 and "amp_standby" not in emu.calls
    tick_digital_silence()
    assert emu.read_u(0x4E55A) == 0 and emu.read_u(0x604, 4) == 0x200
    assert len(emu.calls.get("amp_standby", [])) == 1

    # BT 断连超时动态判定（0x1001E92C）
    emu.run(FLASH + 0x1E92C, stop=FLASH + 0x1E930)
    assert emu.u.reg_read(A4) == 180
    emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x00)))
    emu.run(FLASH + 0x1E92C, stop=FLASH + 0x1E930)
    assert emu.u.reg_read(A4) == 0xFFFFFFFF

    # 2) WS2812B 亮度缩放与 24-bit 自定义 RGB（0x100285B8 单拍 + 0x10028560 多拍零频闪回归）
    emu_led = RV32Emulator(xcod)
    committed_rgbs: list[tuple[int, int, int]] = []

    def on_led_rgb_commit(e: RV32Emulator, _a: int) -> bool:
        committed_rgbs.append((e.read_u(0x1434C), e.read_u(0x14348), e.read_u(0x14344)))
        e.record("led_rgb_commit")
        e.ret(0)
        return True

    emu_led.custom_hooks[FLASH + 0x284C0] = on_led_rgb_commit
    emu_led.u.reg_write(S0, 0x4E4EC)
    emu_led.write_u(0x4E547, 2, 1)  # LED_STATE >= 2 (常规工作态；0=关灯，1=BT 配对呼吸由 O-5 保留)
    emu_led.write_u(0x4E548, 0, 1)  # LED_BLANK == 0
    # 熄灯 bri=0：提交值必须为 (0,0,0)，返回后必须还原原始未缩放 (0x56, 0x34, 0x12)
    emu_led.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x00, led_brightness=0)))
    emu_led.write_u(0x14344, 0x12, 1)
    emu_led.write_u(0x14348, 0x34, 1)
    emu_led.write_u(0x1434C, 0x56, 1)
    emu_led.run(FLASH + 0x285B8, stop=FLASH + 0x285BC)
    assert committed_rgbs[-1] == (0, 0, 0), f"bri=0 提交值异常：{committed_rgbs[-1]}"
    assert (emu_led.read_u(0x1434C), emu_led.read_u(0x14348), emu_led.read_u(0x14344)) == (0x56, 0x34, 0x12), (
        "v2_led_filter_commit 返回后未恢复原始 0x14344/0x14348/0x1434C"
    )
    # 自定义 RGB (0x80, 0x40, 0x20) + 50% 亮度 (bri=128)：提交缩放值且不破坏底色
    emu_led.u.mem_write(
        0x2BBE0,
        fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x04, led_brightness=128, custom_rgb=(0x80, 0x40, 0x20))),
    )
    emu_led.run(FLASH + 0x285B8, stop=FLASH + 0x285BC)
    exp_rgb = tuple((c * 129) >> 8 for c in (0x80, 0x40, 0x20))
    got_rgb = committed_rgbs[-1]
    assert got_rgb == exp_rgb, f"WS2812B 缩放结果异常：{got_rgb} != {exp_rgb}"
    assert (emu_led.read_u(0x1434C), emu_led.read_u(0x14348), emu_led.read_u(0x14344)) == (0x56, 0x34, 0x12)

    # 2a) WS2812B 音乐 VU 律动模式（mode=2, V2_FLAG_LED_VU_RHYTHM=0x40）穷尽整数矩阵与防污染验证
    vu_base_rgb = (0xF0, 0x80, 0x40)
    # bri=0 + vu=0xFFFF 必须严格输出 (0, 0, 0)，夜间全黑绝不被音乐打破
    emu_led.u.mem_write(
        0x2BBE0,
        fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x40, led_brightness=0, custom_rgb=vu_base_rgb)),
    )
    emu_led.write_u(0x14368, 0xFFFF, 2)
    emu_led.write_u(0x4E547, 2, 1)
    emu_led.write_u(0x4E548, 0, 1)
    emu_led.run(FLASH + 0x285B8, stop=FLASH + 0x285BC, check_callee_saved=True)
    assert committed_rgbs[-1] == (0, 0, 0), f"VU 律动 bri=0 未全黑：{committed_rgbs[-1]}"
    assert (emu_led.read_u(0x1434C), emu_led.read_u(0x14348), emu_led.read_u(0x14344)) == (0x56, 0x34, 0x12)

    vu_matrix_cases = 0
    for bri in (1, 128, 255):
        emu_led.u.mem_write(
            0x2BBE0,
            fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x40, led_brightness=bri, custom_rgb=vu_base_rgb)),
        )
        prev_out = (-1, -1, -1)
        for vu16 in (0x0000, 0x0100, 0x4000, 0x8000, 0xFE00, 0xFFFF):
            emu_led.write_u(0x14368, vu16, 2)
            emu_led.run(FLASH + 0x285B8, stop=FLASH + 0x285BC, check_callee_saved=True)
            vu8 = vu16 >> 8
            mod = 16 + ((vu8 * 240) >> 8)
            eff_scale = ((bri + 1) * (mod + 1)) >> 8
            exp_vu_rgb = tuple((c * eff_scale) >> 8 for c in vu_base_rgb)
            got_vu_rgb = committed_rgbs[-1]
            assert got_vu_rgb == exp_vu_rgb, (
                f"VU 律动公式偏差 bri={bri} vu=0x{vu16:04X}: got={got_vu_rgb} != exp={exp_vu_rgb}"
            )
            assert all(got_vu_rgb[i] >= prev_out[i] for i in range(3)), (
                f"VU 律动单调性违背 bri={bri} vu=0x{vu16:04X}: {got_vu_rgb} < {prev_out}"
            )
            assert (emu_led.read_u(0x1434C), emu_led.read_u(0x14348), emu_led.read_u(0x14344)) == (
                0x56,
                0x34,
                0x12,
            ), "VU 律动返回后未恢复原始 0x14344..0x1434C"
            prev_out = got_vu_rgb
            vu_matrix_cases += 1

    # 非常亮动画态（LED_BLANK != 0 或 LED_STATE == 0）：VU 律动不得覆写原厂状态色，仍按 bri 缩放原厂色
    emu_led.u.mem_write(
        0x2BBE0,
        fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x40, led_brightness=128, custom_rgb=vu_base_rgb)),
    )
    emu_led.write_u(0x14368, 0xFFFF, 2)
    exp_stock_dim = tuple((c * 129) >> 8 for c in (0x56, 0x34, 0x12))
    for led_st, led_blk in ((1, 1), (0, 0)):
        emu_led.write_u(0x4E547, led_st, 1)
        emu_led.write_u(0x4E548, led_blk, 1)
        emu_led.run(FLASH + 0x285B8, stop=FLASH + 0x285BC, check_callee_saved=True)
        assert committed_rgbs[-1] == exp_stock_dim, (
            f"非常亮态(state={led_st}, blank={led_blk}) 被 VU 律动覆写：{committed_rgbs[-1]} != {exp_stock_dim}"
        )
        assert (emu_led.read_u(0x1434C), emu_led.read_u(0x14348), emu_led.read_u(0x14344)) == (0x56, 0x34, 0x12)
    emu_led.write_u(0x4E547, 1, 1)
    emu_led.write_u(0x4E548, 0, 1)

    # 2b) 多拍零衰减/零频闪回归：完整执行原厂 stock_led_update (0x10028560) + stock_led_rgb_commit (0x100284C0)
    def run_led_multitick(
        led_state: int,
        cfg: fot_tool.V2Cfg,
        expected_rgb: tuple[int, int, int],
        expected_raw_rgb: tuple[int, int, int],
        ticks: int = 12,
    ) -> list[tuple[int, int, int]]:
        emu_mt = RV32Emulator(xcod, track_seen_offs=True)
        emu_mt.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(cfg))
        emu_mt.write_u(0x4E547, led_state, 1)  # LED_STATE (2=USB 白灯, 6=BT 蓝灯)
        emu_mt.write_u(0x4E548, 0, 1)          # LED_BLANK = 0
        emu_mt.write_u(0x4E546, 4, 1)          # 首拍触发每 5 拍重装，随后 4 拍走保持路径，跨 2+ 周期
        emu_mt.u.mem_write(0x14350, b"\x00" * 8)
        trace: list[tuple[int, int, int]] = []
        for tick_idx in range(ticks):
            emu_mt.seen_offs.clear()
            emu_mt.run(FLASH + 0x28560, stop=DONE)
            # stock_led_rgb_commit 按 [G, R, B] 写入 0x14354..0x14356 并同步至 0x14350..0x14352
            staged_rgb = (emu_mt.read_u(0x14355), emu_mt.read_u(0x14354), emu_mt.read_u(0x14356))
            active_rgb = (emu_mt.read_u(0x14351), emu_mt.read_u(0x14350), emu_mt.read_u(0x14352))
            raw_rgb = (emu_mt.read_u(0x1434C), emu_mt.read_u(0x14348), emu_mt.read_u(0x14344))
            assert staged_rgb == expected_rgb and active_rgb == expected_rgb, (
                f"LED state={led_state} 第 {tick_idx + 1} 拍发生衰减/频闪："
                f"staged={staged_rgb}, active={active_rgb}, expected={expected_rgb}"
            )
            assert raw_rgb == expected_raw_rgb, (
                f"LED state={led_state} 第 {tick_idx + 1} 拍原值遭污染：{raw_rgb} != {expected_raw_rgb}"
            )
            # 0x100284FA 仅在 memcmp(0x14350, 0x14354, 3) != 0（颜色变化）时执行；第 2..N 拍必须未进入该分支
            if tick_idx == 0:
                assert 0x284FA in emu_mt.seen_offs, f"LED state={led_state} 首拍未提交目标色"
            else:
                assert 0x284FA not in emu_mt.seen_offs, (
                    f"LED state={led_state} 第 {tick_idx + 1} 拍颜色变化分支被触发（存在频闪）"
                )
            trace.append(active_rgb)
        return trace

    cfg_dim_50 = fot_tool.V2Cfg(flags=0x00, led_brightness=128)
    usb_white_trace = run_led_multitick(2, cfg_dim_50, (5, 5, 5), (10, 10, 10), ticks=12)
    bt_blue_trace = run_led_multitick(6, cfg_dim_50, (0, 0, 9), (0, 0, 18), ticks=12)
    # 同样验证 custom_rgb_en=1 多拍稳定且关闭后立刻恢复原厂缩放色
    custom_trace = run_led_multitick(
        6,
        fot_tool.V2Cfg(flags=0x04, led_brightness=128, custom_rgb=(0x80, 0x40, 0x20)),
        exp_rgb,
        (0, 0, 18),
        ticks=10,
    )
    assert len(usb_white_trace) == 12 and len(bt_blue_trace) == 12 and len(custom_trace) == 10

    # 3) 冷启 NVRAM 读取（0x10024E34）与默认输入源覆盖（0x10024EDC）
    emu_boot = RV32Emulator(xcod)
    nvram_blobs: dict[int, bytes] = {0xC0: b"\xFF" * 16, 0xD0: b"\xFF" * 16, 0xEB: b"\x00"}

    def on_cm_read(e: RV32Emulator, _a: int) -> bool:
        ptr, key, sz = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
        blob = nvram_blobs.get(key, b"\xFF" * sz)
        e.u.mem_write(ptr, blob[:sz])
        e.ret(0)
        return True

    # H-3: 不再桩掉 0x24B30，让真实 stock_prompt_nvram_load 经 cm_read 读取 0xEB
    emu_boot.custom_hooks[FLASH + 0x30868] = on_cm_read
    emu_boot.custom_hooks[FLASH + 0x308CA] = lambda e, _a: (e.record("cm_write"), e.ret(0), True)[2]
    emu_boot.custom_hooks[FLASH + 0x307B8] = lambda e, _a: (e.record("cm_sync"), e.ret(0), True)[2]

    # 空 Flash -> 内存默认初始化且零写入 Flash（覆盖 v2_cfg_t 与 v2_cfg_ext）
    emu_boot.u.reg_write(S1, 0x4E4EC)
    emu_boot.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
    assert "cm_write" not in emu_boot.calls and "cm_sync" not in emu_boot.calls
    assert emu_boot.read_u(0x2BBE0, 2) == 0x3256 and emu_boot.read_u(0x2BBE6) == 0xFF
    assert emu_boot.read_u(0x4E50C, 4) == 0xFFFFFFFF  # 默认 auto_sleep=0 -> OFF_DEFAULT=-1
    assert emu_boot.read_u(0x2BBF1) == 0 and emu_boot.read_u(0x2BBF6, 2) == 0 and emu_boot.read_u(0x2BBF8, 2) == 0

    # 合法 CRC-8 NVRAM + 0xEB=1 -> 恢复 lr_rev=1, auto_sleep=0, prompt_mute=1, boot_src=2
    nvram_blobs[0xC0] = fot_tool.encode_v2_cfg(
        fot_tool.V2Cfg(flags=0x01 | 0x08 | 0x10, boot_default_source=2)
    )
    nvram_blobs[0xEB] = b"\x01"
    emu_boot.write_u(0x4E551, 0, 1)
    emu_boot.write_u(0x4E54C, 0, 1)
    emu_boot.write_u(0x4E557, 0, 1)
    emu_boot.u.reg_write(S1, 0x4E4EC)
    emu_boot.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
    assert emu_boot.read_u(0x4E551) == 1 and emu_boot.read_u(0x4E54C) == 1
    assert (emu_boot.read_u(0x2BBE3) & 0x08) == 0x08
    emu_boot.u.reg_write(S1, 0x4E4EC)
    emu_boot.run(FLASH + 0x24EDC, stop=FLASH + 0x24EE0, check_callee_saved=True)
    assert emu_boot.read_u(0x4E557) == 2

    # H-3 双向 PROMPT_MUTE 脑裂回归（真实 0x24B30 + 0xEB SSOT）：
    # Case 1: 原厂/F14 已静音 (0xEB=1, 0xC0.bit3=0) -> 冷启 0x4E54C==1 且镜像至 0x2BBE3.bit3==1；
    #         再经 Studio HID 0x29 persist=1 取消静音 -> 同步落盘 0xEB=0 与 0xC0.bit3=0 -> 冷启保持 0！
    emu_h3, st_h3 = create_v2_harness(xcod)
    st_h3["nvram"][0xEB] = b"\x01"
    st_h3["nvram"][0xC0] = fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x00))
    emu_h3.write_u(0x4E54C, 0, 1)
    emu_h3.u.reg_write(S1, 0x4E4EC)
    emu_h3.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
    assert emu_h3.read_u(0x4E54C) == 1 and (emu_h3.read_u(0x2BBE3) & 0x08) == 0x08, (
        "H-3 Case 1: 冷启未从 0xEB=1 同步镜像 PROMPT_MUTE 至 0x2BBE3 bit3"
    )
    emu_h3.calls.clear()
    unmute_pkt = bytes([HID_REPORT_ID, HID_OP_WRITE, 0x29, 0x04, 0xFF, 0x08, 0x00, 0x01])
    emu_h3.u.mem_write(0x64000, unmute_pkt.ljust(64, b"\x00"))
    emu_h3.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
    assert st_h3["nvram"][0xEB] == b"\x00", f"H-3 Case 1: HID 0x29 取消静音未同步写 0xEB=0：{st_h3['nvram'][0xEB]!r}"
    assert (st_h3["nvram"][0xC0][3] & 0x08) == 0x00
    assert len(emu_h3.calls.get("cm_sync", [])) == 1, "H-3 Case 1: 必须复用单次 cm_sync（零额外磨损）"
    emu_h3.write_u(0x4E54C, 1, 1)
    emu_h3.u.reg_write(S1, 0x4E4EC)
    emu_h3.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
    assert emu_h3.read_u(0x4E54C) == 0 and (emu_h3.read_u(0x2BBE3) & 0x08) == 0x00, (
        "H-3 Case 1: Studio 取消静音后冷启回弹静音！"
    )

    # Case 2: Studio 静音后，原厂 GAIA F14 仅写 0xEB=0 取消静音 (0xEB=0, 0xC0.bit3=1) -> 冷启必须保持 0 且清 bit3！
    st_h3["nvram"][0xEB] = b"\x00"
    st_h3["nvram"][0xC0] = fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x08))
    emu_h3.write_u(0x4E54C, 1, 1)
    emu_h3.u.reg_write(S1, 0x4E4EC)
    emu_h3.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
    assert emu_h3.read_u(0x4E54C) == 0 and (emu_h3.read_u(0x2BBE3) & 0x08) == 0x00, (
        "H-3 Case 2: F14 取消静音 (0xEB=0) 后冷启被 0xC0.bit3=1 粘滞拉回静音！"
    )

    # 互斥损坏 NVRAM：(flags & 0x44) == 0x44 或保留高位 bit7 (0x80) 即使 CRC-8 合法也必须冷启安全降级且 0 次写回
    nvram_blobs[0xEB] = b"\x00"
    for bad_flags in (0x44, 0x45, 0x80, 0xC4):
        bad_payload = struct.pack(
            "<HBBHBBBBB4s", 0x3256, 1, bad_flags, 180, 64, 1, 2, 3, 2, b"\x00\x00\x00\x00"
        )
        nvram_blobs[0xC0] = bad_payload + bytes((fot_tool.crc8_smbus(bad_payload),))
        emu_boot.calls.clear()
        emu_boot.u.reg_write(S1, 0x4E4EC)
        emu_boot.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, check_callee_saved=True)
        assert "cm_write" not in emu_boot.calls and "cm_sync" not in emu_boot.calls
        assert emu_boot.read_u(0x2BBE3) == 0x00 and emu_boot.read_u(0x2BBE6) == 0xFF, (
            f"非法 flags={bad_flags:#04x} 冷启未降级为默认配置"
        )

    return {
        "sleep_off_1200_ticks_standby": False,
        "sleep_60s_blank_and_standby_tick": 61,
        "bt_disc_auto_on_off": (180, "0xffffffff"),
        "led_custom_scaled_rgb": got_rgb,
        "led_vu_rhythm_matrix_cases": vu_matrix_cases,
        "led_usb_12tick_stable": usb_white_trace[0],
        "led_bt_12tick_stable": bt_blue_trace[0],
        "cold_boot_empty_flash_writes": 0,
        "cold_boot_restored_src": 2,
    }


def _case_u04_guard_v2_and_gaia_f31(xcod: bytes, is_full: bool, profile_id: int) -> dict:
    """Case U-04：Module C Guard v2 白名单、usb_keepalive_en 联动与 GAIA F31 (<=20 B)。"""
    emu = RV32Emulator(xcod)
    emu.write_u(0x14280, 0x10, 1)  # TX handle = 0x10 (CCCD = 0x11)
    emu.write_u(0x14284, 0x12, 1)  # RX handle = 0x12
    def resume_pop_ret(val: int):
        def _h(e: RV32Emulator, _a: int) -> bool:
            if e.frames:
                e.frames.pop()
            e.ret(val)
            return True
        return _h

    emu.custom_hooks[FLASH + 0x590C0] = resume_pop_ret(0)  # stock_att_write_resume -> allow(0)
    emu.custom_hooks[FLASH + 0x216BA] = resume_pop_ret(1)  # stock_ota_cb_resume -> allow(1)
    emu.custom_hooks[FLASH + 0x2264C] = resume_pop_ret(1)  # stock_classic_cb_resume -> allow(1)

    def att_write(handle: int, pdu: bytes, phase: int = 0, offset: int = 0) -> int:
        emu.u.mem_write(0x64100, pdu)
        return emu.run(FLASH + 0x590BC, stop=DONE, args=(1, handle, phase, offset, 0x64100, len(pdu)), seed_sentinels=True)

    def source_pkt_check(pdu: bytes) -> int:
        """直接调用 M1 `source_packet`（`0x1001C874` 或按符号入口）不现实，经 `queue_guard` / `attr_guard` 校验；
        同时对 `C4` `v2_bg_packet_allowlist` (`0x1001C960`) 直接校验精确返回 `t3 == 0` / `t3 == 1`。
        """
        emu.u.mem_write(0x64100, pdu)
        emu.u.reg_write(A4, 0x64100)
        emu.u.reg_write(A5, len(pdu))
        emu.u.reg_write(T1, DONE)
        emu.u.reg_write(T3, 0xDEAD)
        emu.u.reg_write(T4, 0xBEEF)
        emu.u.emu_start(FLASH + 0x1C960, DONE, count=5000)
        return emu.u.reg_read(T3) & 0xFFFFFFFF

    # 非稳定蓝牙态（AUX：MODE=7, SOURCE=2）
    emu.write_u(0x4E4C0, 7, 1)
    emu.write_u(0x4E557, 2, 1)
    assert emu.run(FLASH + 0x216B6, stop=DONE) == 0, "AUX 下 FF15 ota_guard 必须拦截"
    assert emu.run(FLASH + 0x22648, stop=DONE) == 0, "AUX 下 Classic classic_guard 必须拦截"
    assert att_write(0x11, b"\x01\x00") == 0, "TX CCCD 订阅必须放行"
    assert att_write(0x12, bytes.fromhex("001d2e01")) == 0, "F23 GET 必须放行"
    assert att_write(0x12, bytes.fromhex("001d2e03")) == 0, "F23 op 0x03 (GET_BUILD_INFO) 背景态必须放行"
    assert att_write(0x12, bytes.fromhex("001d2e0300")) == 8, "F23 op 0x03 带尾随载荷必须在背景态拦截"
    if is_full:
        assert source_pkt_check(bytes.fromhex("001d2e03")) == 0
        assert source_pkt_check(bytes.fromhex("001d2e0300")) == 1
        assert source_pkt_check(bytes.fromhex("001d3c03")) == 1, "F30 不得放行 op 0x03"
    # 严格 4 字节只读 GAIA F0 CORE：op ∈ {0x01, 0x04, 0x05} 放行（v2-lite 与 v2-full+ 一致）
    f0_allowed = (
        bytes.fromhex("001d0001"),  # GET_SUPPORTED_FEATURES (ROM 23 B)
        bytes.fromhex("001d0004"),  # GET_DEVICE_NAME (xcfg_cb 0x402CA "MOONDROP MM3A")
        bytes.fromhex("001d0005"),  # GET_APPLICATION_VERSION (ROM "1.2.5")
    )
    f0_denied = (
        bytes.fromhex("001d0000"),    # GET_API_VERSION (未列入白名单)
        bytes.fromhex("001d0002"),    # no-op
        bytes.fromhex("001d0003"),    # GET_SERIAL_NUMBER
        bytes.fromhex("001d0006"),    # reserved
        bytes.fromhex("001d0007"),    # REGISTER_NOTIFICATION (读 4(s0))
        bytes.fromhex("001d000c"),    # GET_TRANSPORT_INFO (读 4(s0))
        bytes.fromhex("001d000d"),    # SET_TRANSPORT_PARAM (读 4(s0))
        bytes.fromhex("001d000f"),    # LOCAL_BD_ADDR (查 BT 栈)
        bytes.fromhex("001d000100"),  # len == 5 严禁放行
        bytes.fromhex("001d000400"),  # len == 5 严禁放行
        bytes.fromhex("001d000500"),  # len == 5 严禁放行
        bytes.fromhex("001d00"),      # len == 3 严禁放行
    )
    for pdu in f0_allowed:
        assert att_write(0x12, pdu) == 0, f"非 BT 背景态应放行 4 B 只读 F0 CORE：{pdu.hex()}"
        if is_full:
            assert source_pkt_check(pdu) == 0, f"C4 allowlist 对 {pdu.hex()} 必须返回 t3==0"
    for pdu in f0_denied:
        assert att_write(0x12, pdu) == 8, f"非 BT 背景态必须拦截 F0 CORE：{pdu.hex()}"
        if is_full:
            assert source_pkt_check(pdu) == 1, f"C4 allowlist 对 {pdu.hex()} 必须精确返回 t3==1"
    assert att_write(0x12, bytes.fromhex("001d3001")) == 8, "F24 必须拦截"
    assert att_write(0x12, bytes.fromhex("001d2001")) == 8, "F16 必须拦截"
    assert att_write(0x12, bytes.fromhex("001d1c01")) == 8, "F14 必须拦截"
    assert att_write(0x12, bytes.fromhex("001d2e01"), phase=1) == 8, "Prepared Write 必须拦截"

    # GAIA F0 CORE 只读端到端执行验证 + GAIA F23 幂等与跨源切换回归（全 3 档共有）
    emu_g = RV32Emulator(xcod)
    emu_g.write_u(0x40428, 1, 1)
    emu_g.write_u(0x14281, 14, 1)
    emu_g.u.mem_write(0x402CA, b"MOONDROP MM3A\x00")
    emu_g.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x02, sleep_timeout_sec=300, led_brightness=200)))
    emu_g.write_u(0x4E4F1, 10, 1)
    emu_g.write_u(0x4E53E, 10, 1)
    emu_g.write_u(0x4E53B, 1, 1)

    def on_ble_send(e: RV32Emulator, _a: int) -> bool:
        buf, length = e.u.reg_read(A1), e.u.reg_read(A2)
        e.ble_notifications.append(bytes(e.u.mem_read(buf, length)))
        e.ret(0)
        return True

    emu_g.custom_hooks[FLASH + 0x58EB4] = on_ble_send
    emu_g.custom_hooks[0x2B0D8] = lambda e, _a: (e.ret(1), True)[1]
    emu_g.custom_hooks[FLASH + 0x308CA] = lambda e, _a: (
        e.record("cm_write", e.u.reg_read(A1), e.u.reg_read(A2)),
        e.ret(0),
        True,
    )[2]
    emu_g.custom_hooks[FLASH + 0x307B8] = lambda e, _a: (e.record("cm_sync"), e.ret(0), True)[2]

    def send_gaia_raw(pdu: bytes) -> bytes:
        emu_g.ble_notifications.clear()
        emu_g.u.mem_write(0x38004, pdu)
        emu_g.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), 1), seed_sentinels=True)
        assert len(emu_g.ble_notifications) == 1, f"GAIA {pdu.hex()} 未返回单帧通知：{emu_g.ble_notifications}"
        return emu_g.ble_notifications[0]

    # 1b) 全三档共享 F23 op 0x03 (GET_BUILD_INFO)：BLE(s2=1) + Classic SPP(s2=0)，BT 态 + 非 BT 背景态 + 拒尾随字节
    emu_spp = RV32Emulator(xcod)
    spp_replies: list[bytes] = []
    emu_spp.custom_hooks[FLASH + 0x27850] = lambda e, _a: (
        spp_replies.append(bytes(e.u.mem_read(e.u.reg_read(A0), e.u.reg_read(A1)))),
        e.ret(0),
        True,
    )[2]

    def send_gaia_spp(pdu: bytes) -> bytes:
        spp_replies.clear()
        emu_spp.u.mem_write(0x38004, pdu)
        emu_spp.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu) - 4, 0), seed_sentinels=True)
        assert len(spp_replies) == 1, f"SPP GAIA {pdu.hex()} 未返回单帧通知：{spp_replies}"
        return spp_replies[0]

    expected_build_rev = MANIFEST.v2_firmware_release.build_revision
    expected_compat = {1: 0x02, 2: 0x03, 3: 0x07}[profile_id]
    expected_bi_payload = bytes([profile_id]) + struct.pack("<H", expected_build_rev) + bytes([expected_compat])
    for mode_v, src_v in ((4, 0), (7, 2), (19, 0)):
        emu_g.write_u(0x4E4C0, mode_v, 1)
        emu_g.write_u(0x4E557, src_v, 1)
        emu_g.calls.clear()
        rsp_ble_bi = send_gaia_raw(bytes.fromhex("001d2e03"))
        assert rsp_ble_bi == bytes.fromhex("001d2f03") + expected_bi_payload, (
            f"BLE F23 op 0x03 (mode={mode_v}, src={src_v}) 异常：{rsp_ble_bi.hex()}"
        )
        emu_spp.write_u(0x4E4C0, mode_v, 1)
        emu_spp.write_u(0x4E557, src_v, 1)
        rsp_spp_bi = send_gaia_spp(bytes.fromhex("001d2e03"))
        assert rsp_spp_bi == bytes.fromhex("ff040004001d2f03") + expected_bi_payload, (
            f"SPP F23 op 0x03 (mode={mode_v}, src={src_v}) 异常：{rsp_spp_bi.hex()}"
        )
        assert not emu_g.calls.get("cm_write") and not emu_g.calls.get("cm_sync")
        assert emu_g.read_u(0x4E4C0) == mode_v and emu_g.read_u(0x4E557) == src_v
    assert send_gaia_raw(bytes.fromhex("001d2e0300")) == bytes.fromhex("001d2f8305"), "BLE F23 op 0x03 必须拒绝尾随载荷"
    assert send_gaia_spp(bytes.fromhex("001d2e0300")) == bytes.fromhex("ff040001001d2f8305"), "SPP F23 op 0x03 必须拒绝尾随载荷"

    # 1) 实证 F0 op 0x01 / 0x04 / 0x05 在非 BT MODE=19 下 100% 纯只读、零 Flash 写、零 MODE/SOURCE 篡改
    emu_g.write_u(0x4E4C0, 19, 1)
    emu_g.write_u(0x4E557, 1, 1)
    emu_g.calls.clear()
    rsp_f0_01 = send_gaia_raw(bytes.fromhex("001d0001"))
    assert rsp_f0_01[:4] == bytes.fromhex("001d0101") and len(rsp_f0_01) == 27
    assert rsp_f0_01[4:] == xcod[0x932A8 : 0x932A8 + 23]
    rsp_f0_04 = send_gaia_raw(bytes.fromhex("001d0004"))
    assert rsp_f0_04 == bytes.fromhex("001d0104") + b"MOONDROP MM3A"
    rsp_f0_05 = send_gaia_raw(bytes.fromhex("001d0005"))
    assert rsp_f0_05 == bytes.fromhex("001d0105") + b"1.2.5"
    assert not emu_g.calls.get("cm_write") and not emu_g.calls.get("cm_sync")
    assert emu_g.read_u(0x4E4C0) == 19 and emu_g.read_u(0x4E557) == 1

    # 2) GAIA F23 SET 幂等护栏与跨源切换回归（对齐 HID 0x2D）
    # USB 激活态 (MODE=6, SOURCE=1) 重复下发 F23 SET USB -> 保持 MODE=6（严禁回写 MODE=19 重启 USB 控制器）
    emu_g.write_u(0x4E4C0, 6, 1)
    emu_g.write_u(0x4E557, 1, 1)
    assert send_gaia_raw(bytes.fromhex("001d2e0201")) == bytes.fromhex("001d2f02")
    assert emu_g.read_u(0x4E4C0) == 6, "USB MODE 6 下 F23 SET USB 必须幂等保持 MODE=6"
    # USB 等待态 (MODE=19, SOURCE=1) 重复下发 F23 SET USB -> 保持 MODE=19
    emu_g.write_u(0x4E4C0, 19, 1)
    emu_g.write_u(0x4E557, 1, 1)
    assert send_gaia_raw(bytes.fromhex("001d2e0201")) == bytes.fromhex("001d2f02")
    assert emu_g.read_u(0x4E4C0) == 19
    # 跨源切换：BT(4,0)->USB(19), USB(6,1)->BT(4), USB(6,1)->AUX(7)
    emu_g.write_u(0x4E4C0, 4, 1)
    emu_g.write_u(0x4E557, 0, 1)
    assert send_gaia_raw(bytes.fromhex("001d2e0201")) == bytes.fromhex("001d2f02")
    assert emu_g.read_u(0x4E4C0) == 19
    emu_g.write_u(0x4E4C0, 6, 1)
    emu_g.write_u(0x4E557, 1, 1)
    assert send_gaia_raw(bytes.fromhex("001d2e0200")) == bytes.fromhex("001d2f02")
    assert emu_g.read_u(0x4E4C0) == 4
    emu_g.write_u(0x4E4C0, 6, 1)
    emu_g.write_u(0x4E557, 1, 1)
    assert send_gaia_raw(bytes.fromhex("001d2e0202")) == bytes.fromhex("001d2f02")
    assert emu_g.read_u(0x4E4C0) == 7

    if not is_full:
        # v2-lite USB 隐私守卫：MODE 6 / MODE 19 下 F0 与 F23 必须全部拦截
        for usb_mode in (6, 19):
            emu.write_u(0x4E4C0, usb_mode, 1)
            emu.write_u(0x4E557, 1, 1)
            assert att_write(0x12, bytes.fromhex("001d2e01")) == 8, f"v2-lite USB MODE {usb_mode} 必须拦截 F23"
            assert att_write(0x12, bytes.fromhex("001d2e03")) == 8, f"v2-lite USB MODE {usb_mode} 必须拦截 F23 op 0x03"
            for pdu in f0_allowed:
                assert att_write(0x12, pdu) == 8, f"v2-lite USB MODE {usb_mode} 必须拦截 F0 {pdu.hex()}"
        return {
            "aux_ff15_blocked": True,
            "aux_f23_allowed": True,
            "aux_f0_readonly_allowed": True,
            "usb_privacy_guard_blocked": True,
            "f23_usb_mode6_idempotent": True,
        }

    # v2-full+ Guard v2 白名单：F30/F5/F31 放行
    assert att_write(0x12, bytes.fromhex("001d3c01")) == 0, "Guard v2 应放行 F30 GET"
    assert att_write(0x12, bytes.fromhex("001d0a02")) == 0, "Guard v2 应放行 F5 GET"
    assert att_write(0x12, bytes.fromhex("001d0a060000" + "00" * 12)) == 0, "Guard v2 应放行 F5 18B PEQ"
    assert att_write(0x12, bytes.fromhex("001d3e07")) == 0, "Guard v2 应放行 F31 op 0x07"

    # USB 模式（MODE=6 与 MODE=19, SOURCE=1）联动 usb_keepalive_en (flags bit 5)
    for usb_mode in (6, 19):
        emu.write_u(0x4E4C0, usb_mode, 1)
        emu.write_u(0x4E557, 1, 1)
        emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x00)))
        assert att_write(0x12, bytes.fromhex("001d3e07")) == 8, f"usb_keepalive_en=0 时 MODE {usb_mode} 应拒 F31"
        assert att_write(0x12, bytes.fromhex("001d2e03")) == 8, f"usb_keepalive_en=0 时 MODE {usb_mode} 应拒 F23 op 0x03"
        for pdu in f0_allowed:
            assert att_write(0x12, pdu) == 8, f"usb_keepalive_en=0 时 MODE {usb_mode} 应拒 F0 {pdu.hex()}"
        emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg(flags=0x20)))
        assert att_write(0x12, bytes.fromhex("001d3e07")) == 0, f"usb_keepalive_en=1 时 MODE {usb_mode} 应放行 F31"
        assert att_write(0x12, bytes.fromhex("001d2e03")) == 0, f"usb_keepalive_en=1 时 MODE {usb_mode} 应放行 F23 op 0x03"
        assert att_write(0x12, bytes.fromhex("001d2e0300")) == 8, f"usb_keepalive_en=1 时 MODE {usb_mode} 仍应拒带尾字节的 F23 op 0x03"
        for pdu in f0_allowed:
            assert att_write(0x12, pdu) == 0, f"usb_keepalive_en=1 时 MODE {usb_mode} 应放行 F0 {pdu.hex()}"
        for pdu in f0_denied:
            assert att_write(0x12, pdu) == 8, f"usb_keepalive_en=1 时 MODE {usb_mode} 必须拒绝 F0 {pdu.hex()}"

    # GAIA F31 (0x3E/0x3F) 端到端分发（op 0x01..0x09，确保 op 0x07 严格 ==20 B）
    emu_g.write_u(0x402B7, 100, 1)
    emu_g.write_u(0x4E4FA, 1, 1)
    emu_g.custom_hooks[0x247F0] = lambda e, _a: (e.ret(0), True)[1]
    emu_g.custom_hooks[0x25458] = lambda e, _a: (e.record("soft_vol", e.u.reg_read(A0)), e.ret(0), True)[2]
    emu_g.u.mem_write(0xE0938, b"\x82\x80")
    emu_g.custom_hooks[0xE0938] = lambda e, _a: (e.ret(0), True)[1]
    def on_uac_mute_g(e: RV32Emulator, _a: int) -> bool:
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
        e.ret(0)
        return True

    emu_g.custom_hooks[FLASH + 0x0C014] = on_uac_mute_g
    emu_g.custom_hooks[FLASH + 0x28560] = lambda e, _a: (e.ret(0), True)[1]

    def send_f31(op: int, payload: bytes = b"") -> bytes:
        emu_g.ble_notifications.clear()
        pdu = bytes([0x00, 0x1D, 0x3E, op]) + payload
        emu_g.u.mem_write(0x38004, pdu)
        emu_g.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), 1), seed_sentinels=True)
        assert len(emu_g.ble_notifications) == 1, f"F31 op={op:#x} 未返回单帧通知：{emu_g.ble_notifications}"
        rsp = emu_g.ble_notifications[0]
        assert len(rsp) <= 20, f"F31 op={op:#x} 响应超 20 B：{len(rsp)}"
        return rsp

    r_slp = send_f31(0x01)
    assert r_slp == bytes([0x00, 0x1D, 0x3F, 0x01, 0x01]) + struct.pack("<H", 300)
    # op 0x02 带 timeout_sec + enabled (len=3) 必须合并为单次 cm_sync 刷盘（禁止 2 次写 Flash）
    emu_g.calls.clear()
    r_sslp = send_f31(0x02, bytes([1]) + struct.pack("<H", 600))
    assert r_sslp == bytes([0x00, 0x1D, 0x3F, 0x02, 0x01]) + struct.pack("<H", 600)
    assert len(emu_g.calls.get("cm_sync", [])) == 1, (
        f"GAIA F31 op 0x02 单次请求触发了 {len(emu_g.calls.get('cm_sync', []))} 次 cm_sync（必须为 1）"
    )
    assert len(emu_g.calls.get("cm_write", [])) == 1
    # op 0x02 非法超时（30 s < 60 s）必须拒绝且零写盘
    emu_g.calls.clear()
    r_sslp_bad = send_f31(0x02, bytes([1]) + struct.pack("<H", 30))
    assert r_sslp_bad == bytes([0x00, 0x1D, 0x3F, 0x82, 0x05])
    assert len(emu_g.calls.get("cm_sync", [])) == 0
    emu_g.calls.clear()
    emu_g.write_u(0x4E575, 0, 1)
    r_vol = send_f31(0x04, bytes([75, 0]))
    assert r_vol == bytes([0x00, 0x1D, 0x3F, 0x04, 75, 0])
    assert "cm_write" not in emu_g.calls and "cm_sync" not in emu_g.calls
    assert (emu_g.read_u(0x4E575) & 0x08) == 0, "F-03: F31 op 0x04 persist=0 严禁置位 0x4E575 bit3"
    r_gvol = send_f31(0x03)
    assert r_gvol == bytes([0x00, 0x1D, 0x3F, 0x03, 75, 0, 100])
    r_led = send_f31(0x06, bytes([1, 128, 10, 20, 30, 0]))
    assert r_led == bytes([0x00, 0x1D, 0x3F, 0x06, 1, 128, 10, 20, 30])
    r_snap = send_f31(0x07)
    assert len(r_snap) == 20 and r_snap[:6] == bytes([0x00, 0x1D, 0x3F, 0x07, 0x20, profile_id])
    assert r_snap[19] == (0x80 | 0x20 | 0x10 | 10)  # ldac=1, cap_fine_vol_100=1, cap_peq_18band=1, sr=10 (96 kHz)
    r_boot = send_f31(0x09, bytes([2, 0x28, 0x28]))
    assert r_boot[:5] == bytes([0x00, 0x1D, 0x3F, 0x09, 2])
    r_bad = send_f31(0x04, bytes([101]))
    assert r_bad == bytes([0x00, 0x1D, 0x3F, 0x84, 0x05])

    return {
        "guard_v2_aux_pass": True,
        "usb_keepalive_toggle_pass": True,
        "f31_op02_cm_sync_count": 1,
        "f31_op07_len": len(r_snap),
        "f31_op07_sr_ldac": hex(r_snap[19]),
        "f31_err_rsp": r_bad.hex(),
    }
