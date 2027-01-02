"""Check 7：对称 18 段硬件 PEQ 端到端真字节与双盲对抗验证。"""
from __future__ import annotations

import struct
import tempfile
from pathlib import Path

from .emulator import RV32Emulator, create_v2_harness
from .peq18_biquad import _assert_biquad_stable, _fw_biquad_mag_db, _rbj_biquad_fw_order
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
    HID_OP_READ,
    HID_OP_WRITE,
    HID_REPORT_ID,
    MANIFEST,
    PC,
    S1,
    UC_HOOK_MEM_READ,
    build_patch,
    fot_tool,
)

def check_7_peq_18band_end_to_end(xcod_125: bytes, fot_125: bytes) -> dict:
    """Check 7：对称 18 段硬件 PEQ 全边界笛卡尔积与双盲对抗验证。"""
    base_img = fot_tool.parse_fot(fot_125)
    base_xres_entries = {e.name: e for e in fot_tool.parse_xres(base_img.xres)}
    hifi4_sram_entry = base_xres_entries["hifi4_sram.bin"]
    hifi4_iram_entry = base_xres_entries["hifi4_iram.bin"]
    base_hifi4_sram_sha = fot_tool.sha256_hex(
        base_img.xres[hifi4_sram_entry.offset : hifi4_sram_entry.offset + hifi4_sram_entry.size]
    )
    base_hifi4_iram_sha = fot_tool.sha256_hex(
        base_img.xres[hifi4_iram_entry.offset : hifi4_iram_entry.offset + hifi4_iram_entry.size]
    )
    stock_flat_70b = xcod_125[0x93088 : 0x93088 + 70]
    stock_code_25198 = xcod_125[0x004598 : 0x004906]
    stock_spp_25508 = xcod_125[0x004908 : 0x004CCE]

    built: dict[str, tuple[fot_tool.FotImage, dict]] = {}
    for pname in ("v2-lite", "v2-full", "v2-debug"):
        prof = build_patch.load_profile(DEFAULT_PROFILES_DIR / f"{pname}.toml", MANIFEST)
        patched_bytes, audit = build_patch.build_patched_fot(prof, fot_125, MANIFEST)
        built[pname] = (fot_tool.parse_fot(patched_bytes), audit)

    # 1) 全镜像不变区与三档位物理隔离核验
    lite_img = built["v2-lite"][0]
    full_img = built["v2-full"][0]
    for cid in ("R2", "C16", "C17", "C7", "C10", "C15"):
        cave = MANIFEST.cave_by_id(cid)
        assert cave is not None
        assert lite_img.xcod[cave.xcod_start : cave.xcod_end + 1] == b"\x00" * cave.size_bytes, (
            f"v2-lite 不得触碰洞位 {cid}"
        )
    for cid in ("C7", "C10", "C15"):
        cave = MANIFEST.cave_by_id(cid)
        assert cave is not None
        assert full_img.xcod[cave.xcod_start : cave.xcod_end + 1] == b"\x00" * cave.size_bytes, (
            f"v2-full 必须保持调试洞位 {cid} 100% 全零"
        )
    for aid in (
        "hid09_get_18band",
        "hid09_set_18band",
        "hid09_trigger_18band",
        "peq_18band_s11_hi",
        "peq_18band_s11_lo",
        "peq_18band_boot_load",
        "gaia_f5_0a05_18band",
        "gaia_f5_0a06_18band",
    ):
        anc = MANIFEST.anchor_by_id(aid)
        assert anc is not None
        assert (
            lite_img.xcod[anc.xcod_offset : anc.xcod_offset + anc.length_bytes]
            == anc.stock_bytes
        ), f"v2-lite 不得改动 18 段 PEQ 锚点 {aid}"
    # 全三档共享护栏：v2-lite 必须同样挂载 0x10026918 -> 共享洞位 C24 v2_peq_biquad_safe（E-20）
    safe_anc = MANIFEST.anchor_by_id("peq_18band_biquad_safe")
    c24_cave = MANIFEST.cave_by_id("C24")
    assert safe_anc is not None and c24_cave is not None
    assert (
        lite_img.xcod[safe_anc.xcod_offset : safe_anc.xcod_offset + safe_anc.length_bytes]
        != safe_anc.stock_bytes
    ), "v2-lite 必须挂钩 peq_18band_biquad_safe (0x10026918)"
    w_jal = int.from_bytes(
        lite_img.xcod[safe_anc.xcod_offset : safe_anc.xcod_offset + 4], "little"
    )
    assert (w_jal & 0x7F) == 0x6F, f"v2-lite 0x10026918 必须为 JAL 指令：0x{w_jal:08X}"
    j_imm = (
        (((w_jal >> 31) & 1) << 20)
        | (((w_jal >> 12) & 0xFF) << 12)
        | (((w_jal >> 20) & 1) << 11)
        | (((w_jal >> 21) & 0x3FF) << 1)
    )
    if j_imm & (1 << 20):
        j_imm -= 1 << 21
    lite_safe_target = safe_anc.xcod_offset + j_imm
    assert c24_cave.xcod_start <= lite_safe_target <= c24_cave.xcod_end, (
        f"v2-lite 0x10026918 目标 {lite_safe_target:#x} 必须落入共享洞位 C24"
    )

    # 校验 v2-lite 绝不上报 18 段 PEQ 能力（HID 0x26 page=0 严格无回复，page=1 仅报 FINE_VOL_100 + build_rev 且 bit0=0、p[11]=0，
    # F31 0x07 无回复，F5 0x0A05 page=1 仍仅回 60 B 原厂表）
    emu_lite = RV32Emulator(lite_img.xcod)
    emu_lite.write_u(0x40428, 1, 1)
    emu_lite.write_u(0x14281, 14, 1)
    emu_lite.u.mem_write(0x24FF0, xcod_125[0x930D0 : 0x930D0 + 60])
    emu_lite.custom_hooks[FLASH + 0x0E46E] = lambda e, _a: (
        e.hid_replies.append(bytes(e.u.mem_read(e.u.reg_read(A0), e.u.reg_read(A1)))),
        e.ret(0),
        True,
    )[2]
    emu_lite.custom_hooks[FLASH + 0x58EB4] = lambda e, _a: (
        e.ble_notifications.append(bytes(e.u.mem_read(e.u.reg_read(A1), e.u.reg_read(A2)))),
        e.ret(0),
        True,
    )[2]
    emu_lite.custom_hooks[0x2B0D8] = lambda e, _a: (e.ret(1), True)[1]
    for bad_26 in (
        bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x00]),
        bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x01, 0x00]),
        bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x01, 0x02]),
    ):
        emu_lite.hid_replies.clear()
        emu_lite.u.mem_write(0x64000, bad_26.ljust(64, b"\x00"))
        emu_lite.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
        assert emu_lite.hid_replies == [], f"v2-lite 不得响应 HID 0x26 非 page=1 请求：{bad_26.hex()}"
    emu_lite.hid_replies.clear()
    emu_lite.u.mem_write(0x64000, bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x01, 0x01]).ljust(64, b"\x00"))
    emu_lite.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), seed_sentinels=True)
    assert len(emu_lite.hid_replies) == 1, "v2-lite 应响应 HID 0x26 page=1 构建修订与精细音量能力帧"
    lite_p1 = emu_lite.hid_replies[0]
    exp_rev_le = struct.pack("<H", MANIFEST.v2_firmware_release.build_revision)
    assert lite_p1[:6] == bytes([0x4B, 0x80, 0x26, 24, 0x21, 0x01])
    assert lite_p1[4 + 11] == 0, "v2-lite p[11] 不得上报 18 段 PEQ"
    assert lite_p1[4 + 12] == 0x02 and lite_p1[4 + 13] == 100
    assert lite_p1[4 + 14 : 4 + 16] == exp_rev_le and lite_p1[4 + 16] == 1
    assert lite_p1[4 + 17 : 4 + 24] == bytes(7)
    emu_lite.u.mem_write(0x38004, bytes([0x00, 0x1D, 0x3E, 0x07]))
    emu_lite.run(FLASH + 0x28176, stop=DONE, args=(0x38004, 4, 1), seed_sentinels=True)
    assert emu_lite.ble_notifications == [], "v2-lite 不得响应 F31 op 0x07"
    emu_lite.u.mem_write(0x38004, bytes([0x00, 0x1D, 0x0A, 0x05, 0x01]))
    emu_lite.run(FLASH + 0x28176, stop=DONE, args=(0x38004, 5, 1), seed_sentinels=True)
    assert len(emu_lite.ble_notifications) == 1 and len(emu_lite.ble_notifications[0]) == 64

    # 校验全部 3 档：hifi4_sram/iram、boot_loader/header/region_table、ACM8625S 分频表与 lock_code_fota 零非法改动
    c3_cave = MANIFEST.cave_by_id("C3")
    assert c3_cave is not None
    allowed_fota_offs = set(range(c3_cave.xcod_start, c3_cave.xcod_end + 1))
    for aid in ("ota_wdt_delay_250ms", "ota_wdt_hard_reset", "ota_disc_guard"):
        anc = MANIFEST.anchor_by_id(aid)
        assert anc is not None
        allowed_fota_offs.update(range(anc.xcod_offset, anc.xcod_offset + anc.length_bytes))

    for pname, (pimg, _audit) in built.items():
        assert pimg.boot_loader == base_img.boot_loader, f"{pname} 意外修改 boot_loader"
        assert pimg.boot_header == base_img.boot_header, f"{pname} 意外修改 boot_header"
        assert pimg.info_block == base_img.info_block, f"{pname} 意外修改 info_block"
        sram_sha = fot_tool.sha256_hex(
            pimg.xres[hifi4_sram_entry.offset : hifi4_sram_entry.offset + hifi4_sram_entry.size]
        )
        iram_sha = fot_tool.sha256_hex(
            pimg.xres[hifi4_iram_entry.offset : hifi4_iram_entry.offset + hifi4_iram_entry.size]
        )
        assert sram_sha == base_hifi4_sram_sha, f"{pname} 意外修改了 hifi4_sram.bin"
        assert iram_sha == base_hifi4_iram_sha, f"{pname} 意外修改了 hifi4_iram.bin"
        for tbl_off in (0x08ECCC, 0x08FB38, 0x0909A4, 0x091810):
            # 前 3,689 B（全部 P04 混音、P06..P09 30 段二分频 biquad 与 DRC/AGL）必须 100% 零改动；
            # 仅允许表末单字节 P00:04 由原厂 0x03 (Play) 改为 0x0E (MUTE|Hi-Z) 消除提前解静音。
            end_off = tbl_off + 2 * ACM_INIT_TABLE_PAIRS - 1
            assert pimg.xcod[tbl_off:end_off] == xcod_125[tbl_off:end_off], (
                f"{pname} 意外修改了 ACM8625S 分频表主体 @ {tbl_off:#x}"
            )
            assert pimg.xcod[end_off - 1] == 0x04 and pimg.xcod[end_off] == 0x0E, (
                f"{pname} 表末 P00:04 应为 0x0E，实际为 ({pimg.xcod[end_off - 1]:#x}, {pimg.xcod[end_off]:#x})"
            )
        for off in range(0x01B200, 0x01BC00):
            if off not in allowed_fota_offs:
                assert pimg.xcod[off] == xcod_125[off], (
                    f"{pname} 非法修改了 lock_code_fota 区间 @ {off:#x}"
                )

    # 2..5) 对 v2-full 与 v2-debug 两档执行全量笛卡尔积边界、极端声学参数、Off 证明、Page 8 故障矩阵与 ABI 守恒
    total_abi_calls = emu_lite.abi_checked_calls
    total_boundary_cases = 0

    for pname in ("v2-full", "v2-debug"):
        xcod = built[pname][0].xcod
        emu = RV32Emulator(xcod)
        nvram_store: dict[int, bytes] = {}
        ipc_captures: list[tuple[int, int, int, int, bytes]] = []
        eq_apply_calls: list[int] = []

        def on_hid_send(e: RV32Emulator, _a: int) -> bool:
            e.hid_replies.append(bytes(e.u.mem_read(e.u.reg_read(A0), e.u.reg_read(A1))))
            e.ret(0)
            return True

        def on_ble_send(e: RV32Emulator, _a: int) -> bool:
            e.ble_notifications.append(bytes(e.u.mem_read(e.u.reg_read(A1), e.u.reg_read(A2))))
            e.ret(0)
            return True

        def on_cm_read(e: RV32Emulator, _a: int) -> bool:
            dst, key, sz = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
            raw_b = nvram_store.get(key, b"\xFF" * sz)
            e.u.mem_write(dst, raw_b[:sz].ljust(sz, b"\xFF"))
            e.record("cm_read", key, sz)
            e.ret(0)
            return True

        def on_cm_write(e: RV32Emulator, _a: int) -> bool:
            src, key, sz = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
            nvram_store[key] = bytes(e.u.mem_read(src, sz))
            e.record("cm_write", key, sz)
            e.ret(0)
            return True

        def on_cm_sync(e: RV32Emulator, _a: int) -> bool:
            e.record("cm_sync")
            e.ret(0)
            return True

        def on_send_ipc(e: RV32Emulator, _a: int) -> bool:
            buf, bands, ch, sub = (
                e.u.reg_read(A0),
                e.u.reg_read(A1),
                e.u.reg_read(A2),
                e.u.reg_read(A3),
            )
            ipc_captures.append((buf, bands, ch, sub, bytes(e.u.mem_read(buf, 4 + bands * 20))))
            e.ret(0)
            return True

        def on_eq_apply(e: RV32Emulator, _a: int) -> bool:
            eq_apply_calls.append(e.u.reg_read(A0) & 0xFF)
            e.ret(0)
            return True

        emu.custom_hooks[FLASH + 0x0E46E] = on_hid_send
        emu.custom_hooks[FLASH + 0x58EB4] = on_ble_send
        emu.custom_hooks[0x2B0D8] = lambda e, _a: (e.ret(1), True)[1]
        emu.custom_hooks[FLASH + 0x30868] = on_cm_read
        emu.custom_hooks[FLASH + 0x308CA] = on_cm_write
        emu.custom_hooks[FLASH + 0x307B8] = on_cm_sync
        emu.custom_hooks[FLASH + 0x23166] = on_send_ipc
        emu.custom_hooks[FLASH + 0x215C0] = on_eq_apply
        emu.custom_hooks[FLASH + 0x5D9BE] = lambda e, _a: (e.ret(2), True)[1]

        emu.write_u(0x40428, 1, 1)
        emu.write_u(0x14281, 14, 1)
        emu.write_u(0x4E53E, 0, 1)  # 48 kHz
        emu.write_u(0x4E53B, 1, 1)  # LDAC=1
        emu.u.mem_write(0x24FF0, xcod_125[0x930D0 : 0x930D0 + 60])
        emu.u.mem_write(0x2BBE0, fot_tool.encode_v2_cfg(fot_tool.V2Cfg()))

        def send_hid(pkt: bytes, xfer_len: int = 64) -> tuple[bytes | None, list[int]]:
            emu.hid_replies.clear()
            emu.messages.clear()
            emu.u.mem_write(0x64000, pkt.ljust(64, b"\x00")[: max(64, xfer_len)])
            emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, xfer_len), seed_sentinels=True)
            return (emu.hid_replies[-1] if emu.hid_replies else None), list(emu.messages)

        def send_gaia(pdu: bytes, transport: int = 1, pdu_len: int | None = None) -> list[bytes]:
            emu.ble_notifications.clear()
            emu.u.mem_write(0x38004, b"\x00" * max(256, len(pdu)))
            emu.u.mem_write(0x38004, pdu)
            eff_len = len(pdu) if pdu_len is None else pdu_len
            emu.run(FLASH + 0x28176, stop=DONE, args=(0x38004, eff_len, transport), seed_sentinels=True)
            return list(emu.ble_notifications)

        def make_hid09_set(
            band: int, freq_hz: int, q_float: float, gain_db: float, filter_hid: int, apply_now: int = 0, payload_len: int = 0x0B
        ) -> bytes:
            q_q88 = int(round(q_float * 256.0))
            g_q88 = int(round(gain_db * 256.0))
            return (
                bytes([HID_REPORT_ID, HID_OP_WRITE, 0x09, payload_len, 0x00, band, apply_now, 0x00])
                + struct.pack("<HhhB", freq_hz, q_q88, g_q88, filter_hid)
            )

        # (A) 全新空白闪存冷启回退 0x10093088 且 0 写盘 + ABI 守恒
        emu.calls.clear()
        emu.run(FLASH + 0x27642, stop=DONE, seed_sentinels=True)
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls
        assert bytes(emu.u.mem_read(0x17FB8, 70)) == stock_flat_70b
        assert emu.read_u(0x17FB4, 4) == 0x00014550
        assert emu.read_u(0x17FFF, 1) == fot_tool.crc8_smbus(bytes(emu.u.mem_read(0x17FB4, 75)))

        # (B) USB HID 0x09 全边界笛卡尔积 + 畸形/截短/超长帧压测
        emu.calls.clear()
        # 合法段集合：覆盖 0, 1, 7, 8, 9, 16, 17 与全部 6 种滤波器 0..5 与 apply_now ∈ {0, 1}
        for band in (0, 1, 7, 8, 9, 16, 17):
            for app in (0, 1):
                f_hid = (band + app) % 6
                freq = 60 + band * 110
                q_val = 0.75 + (band % 4) * 0.5
                g_db = -6.0 + (band % 7) * 2.0
                reply, msgs = send_hid(make_hid09_set(band, freq, q_val, g_db, f_hid, app))
                assert reply is None
                expect_trig = (band in (7, 17)) or (app == 1)
                assert msgs == ([0x794] if expect_trig else []), f"band={band} app={app} msgs={msgs}"
                r_get, g_msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x09, 0x02, 0x00, band]))
                assert not g_msgs and r_get is not None
                assert r_get[:6] == bytes([0x4B, 0x80, 0x09, 0x0B, 0x00, band])
                rb_freq, rb_q88, rb_g88, rb_filt = struct.unpack_from("<HhhB", r_get, 8)
                assert rb_freq == freq and rb_filt == f_hid
                assert abs(rb_q88 / 256.0 - q_val) <= 0.02
                assert abs(rb_g88 / 256.0 - g_db) <= 0.04
                total_boundary_cases += 1
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls

        # 全量非法 USB HID 0x09 笛卡尔积：band 越界、apply_now 越界、filter 越界、截短/超长帧
        snap_base = bytes(emu.u.mem_read(0x24FF0, 60))
        snap_ext = bytes(emu.u.mem_read(0x17FB4, 76))
        emu.calls.clear()
        for bad_band in (18, 19, 127, 128, 255):
            r_g, m_g = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x09, 0x02, 0x00, bad_band]))
            assert r_g is None and not m_g
            r_s, m_s = send_hid(make_hid09_set(bad_band, 1000, 1.0, 0.0, 2, 1))
            assert r_s is None and not m_s
            total_boundary_cases += 2
        for bad_app in (2, 0xFF):
            r_s, m_s = send_hid(make_hid09_set(8, 1000, 1.0, 0.0, 2, bad_app))
            assert r_s is None and not m_s
            total_boundary_cases += 1
        for bad_flt in (6, 0xFF):
            r_s, m_s = send_hid(make_hid09_set(8, 1000, 1.0, 0.0, bad_flt, 1))
            assert r_s is None and not m_s
            total_boundary_cases += 1
        # 非 Off 滤波器 (1..5) 注入 freq == 0 或 q == 0 必须拒收且零内存污染
        for active_flt in (1, 2, 3, 4, 5):
            for bad_band_idx in (0, 8, 17):
                r_zf, m_zf = send_hid(make_hid09_set(bad_band_idx, 0, 1.0, 3.0, active_flt, 1))
                r_zq, m_zq = send_hid(make_hid09_set(bad_band_idx, 1000, 0.0, 3.0, active_flt, 1))
                assert r_zf is None and not m_zf and r_zq is None and not m_zq
                total_boundary_cases += 2
        for trunc_len in (0, 1, 3, 5, 10):
            # 截短 USB 传输长度 s2 与截短包内 LEN 字段 in[3] 双向覆盖
            r_t1, m_t1 = send_hid(make_hid09_set(8, 1000, 1.0, 0.0, 2, 1), xfer_len=trunc_len)
            assert r_t1 is None and not m_t1
            r_t2, m_t2 = send_hid(make_hid09_set(8, 1000, 1.0, 0.0, 2, 1, payload_len=trunc_len))
            assert r_t2 is None and not m_t2
            if trunc_len < 6:
                r_tg, m_tg = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x09, 0x02, 0x00, 8]), xfer_len=trunc_len)
                assert r_tg is None and not m_tg
            total_boundary_cases += 2
        # GET 截短/超长 in[3] 与 SET 超长 in[3]=12 / xfer_len=65
        for bad_get_len in (0, 1, 3):
            r_g, m_g = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x09, bad_get_len, 0x00, 8]))
            assert r_g is None and not m_g
        r_ov1, m_ov1 = send_hid(make_hid09_set(8, 1000, 1.0, 0.0, 2, 1, payload_len=12))
        r_ov2, m_ov2 = send_hid(make_hid09_set(8, 1000, 1.0, 0.0, 2, 1), xfer_len=65)
        assert r_ov1 is None and not m_ov1 and r_ov2 is None and not m_ov2
        assert bytes(emu.u.mem_read(0x24FF0, 60)) == snap_base, "非法 HID 0x09 污染了 0x24FF0"
        assert bytes(emu.u.mem_read(0x17FB4, 76)) == snap_ext, "非法 HID 0x09 污染了 R2"
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls

        # (C) BLE GAIA F5 0x0A05 / 0x0A06 全边界 + 18 段批写 + Guard v2 背景态 + F31 op 0x10
        emu.calls.clear()
        eq_apply_calls.clear()

        # 多段批写 start=0, end=17 (134 B, Classic RFCOMM 场景) 覆盖全部 5 种滤波类型与极端参数
        extreme_curve_18 = [
            (20, 0.75, -18.0, 3),    # b0: 20 Hz LowShelf -18 dB
            (60, 0.10, 12.0, 0),     # b1: 60 Hz Peaking Q=0.10 +12 dB
            (125, 16.0, -6.0, 0),    # b2: 125 Hz Peaking Q=16.0 -6 dB
            (250, 1.0, 0.0, 0),      # b3: 0.0 dB flat
            (500, 1.4, 3.0, 0),      # b4
            (1000, 0.75, -3.5, 1),   # b5: LowPass
            (2500, 0.75, 0.0, 2),    # b6: HighPass
            (20000, 0.75, 6.0, 4),   # b7: 20 kHz HighShelf +6 dB
            (20, 0.75, 4.0, 3),      # b8 (R2[0]): 20 Hz LowShelf
            (62, 1.0, 4.5, 0),       # b9 (R2[1]): 62 Hz Peaking +4.5 dB
            (95, 16.0, -12.0, 0),    # b10: Q=16.0 -12 dB
            (155, 2.2, -3.0, 0),     # b11: 155 Hz -3.0 dB
            (220, 0.10, 2.0, 0),     # b12: Q=0.10
            (350, 1.3, 0.0, 0),      # b13: 0.0 dB
            (1000, 0.75, 0.0, 1),    # b14: LowPass
            (1800, 0.75, 0.0, 2),    # b15: HighPass
            (4500, 1.25, 2.5, 0),    # b16: +2.5 dB
            (20000, 0.75, -18.0, 4), # b17 (R2[9]): 20 kHz HighShelf -18 dB
        ]
        pregain_60 = -360  # -6.0 dB
        batch_bands = b"".join(
            struct.pack(">HHBh", f, min(65535, int(round(q * 4096.0))), t, int(round(g * 60.0)))
            for f, q, g, t in extreme_curve_18
        )
        batch_pdu = bytes([0x00, 0x1D, 0x0A, 0x06, 0, 17]) + struct.pack(">h", pregain_60) + batch_bands
        assert len(batch_pdu) == 134
        assert send_gaia(batch_pdu, transport=0) == []
        assert eq_apply_calls == [0x3F]
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls

        # 单段逐帧写 BLE RX (15 B <= 20 B)，验证 pregain=-32768 (0x8000), -7680 (-128 dB), -1 (0xFFFF), 0 与 apply_now=0/1
        eq_apply_calls.clear()
        b9_7b = struct.pack(">HHBh", 62, 4096, 0, int(round(4.5 * 60)))
        for pg_ok in (-32768, -7680, -1, 0, pregain_60):
            assert send_gaia(bytes([0x00, 0x1D, 0x0A, 0x06, 9, 9]) + struct.pack(">h", pg_ok) + b9_7b) == []
            assert bytes(emu.u.mem_read(0x24FF2, 2)) == struct.pack(">h", pg_ok)
            total_boundary_cases += 1
        assert eq_apply_calls == [], "b=9 且 apply_now=0 不得提前触发 eq_apply"
        assert send_gaia(bytes([0x00, 0x1D, 0x0A, 0x06, 9, 9]) + struct.pack(">h", pregain_60) + b9_7b + bytes([1])) == []
        assert eq_apply_calls == [0x3F]
        b17_7b = struct.pack(">HHBh", 20000, int(round(0.75 * 4096.0)), 4, int(round(-18.0 * 60.0)))
        assert send_gaia(bytes([0x00, 0x1D, 0x0A, 0x06, 17, 17]) + struct.pack(">h", pregain_60) + b17_7b) == []
        assert eq_apply_calls == [0x3F, 0x3F]

        # F5 0x0A05 全边界：len ∈ {3, 4, 5, 6}，page ∈ {0, 1, 2, 0xFF}
        assert send_gaia(bytes([0x00, 0x1D, 0x0A, 0x05]), pdu_len=3) == [bytes([0x00, 0x1D, 0x0B, 0x85, 0x05])]
        r_p0_a = send_gaia(bytes([0x00, 0x1D, 0x0A, 0x05]))
        r_p0_b = send_gaia(bytes([0x00, 0x1D, 0x0A, 0x05, 0x00]))
        assert len(r_p0_a) == 1 and len(r_p0_a[0]) == 64 and r_p0_a == r_p0_b
        assert r_p0_a[0][:8] == bytes([0x00, 0x1D, 0x0B, 0x05, 0x00, 0x07]) + struct.pack(">h", pregain_60)
        r_p1 = send_gaia(bytes([0x00, 0x1D, 0x0A, 0x05, 0x01]))
        assert len(r_p1) == 1 and len(r_p1[0]) == 78
        assert r_p1[0][:8] == bytes([0x00, 0x1D, 0x0B, 0x05, 0x08, 0x11]) + struct.pack(">h", pregain_60)
        assert r_p1[0][8:78] == bytes(emu.u.mem_read(0x17FB8, 70))
        for bad_05 in (
            bytes([0x00, 0x1D, 0x0A, 0x05, 0x02]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0xFF]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0x00, 0x00]),  # len=6
        ):
            assert send_gaia(bad_05) == [bytes([0x00, 0x1D, 0x0B, 0x85, 0x05])]
            total_boundary_cases += 1

        # F5 0x0A06 全量负向压测（0 RAM 污染，0 Flash 写）
        snap_base2 = bytes(emu.u.mem_read(0x24FF0, 60))
        snap_ext2 = bytes(emu.u.mem_read(0x17FB4, 76))
        emu.calls.clear()
        bad_f5_cases = [
            bytes([0x00, 0x1D, 0x0A, 0x06, 5, 3]) + struct.pack(">h", 0) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 17, 18]) + struct.pack(">h", 0) + b9_7b + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 18, 18]) + struct.pack(">h", 0) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 1) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 720) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0x7FFF) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + struct.pack(">HHBh", 1000, 4096, 5, 0),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + struct.pack(">HHBh", 1000, 4096, 0xFE, 0),
            # 非 Off 类型注入 q == 0 或 freq == 0（含多段批写中第 2 段坏值）必须整帧拒收、零 RAM 污染
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + struct.pack(">HHBh", 1000, 0, 0, 360),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + struct.pack(">HHBh", 1000, 0, 1, 0),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + struct.pack(">HHBh", 0, 4096, 0, 360),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + struct.pack(">HHBh", 0, 4096, 4, -180),
            bytes([0x00, 0x1D, 0x0A, 0x06, 7, 8]) + struct.pack(">h", 0) + b9_7b + struct.pack(">HHBh", 1000, 0, 2, 0),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + b9_7b + bytes([2]),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + b9_7b + bytes([0xFF]),
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + b9_7b[:6],        # 少 1 B
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + b9_7b + b"\x00\x00",  # 多 2 B
            bytes([0x00, 0x1D, 0x0A, 0x06]),  # 仅 4 B 头
            bytes([0x00, 0x1D, 0x0A, 0x06, 0x00]),  # 5 B 短帧
        ]
        for bad_f5 in bad_f5_cases:
            oob_reads: list[tuple[int, int]] = []
            h_oob = None
            if len(bad_f5) < 15:
                h_oob = emu.u.hook_add(
                    UC_HOOK_MEM_READ,
                    lambda _uc, _acc, addr, size, _u: oob_reads.append((addr, size)),
                    begin=0x38004 + len(bad_f5),
                    end=0x38004 + 15,
                )
            try:
                assert send_gaia(bad_f5) == [bytes([0x00, 0x1D, 0x0B, 0x86, 0x05])], (
                    f"非法 F5 0x0A06 未返错：{bad_f5.hex()}"
                )
            finally:
                if h_oob is not None:
                    emu.u.hook_del(h_oob)
            assert oob_reads == [], f"F5 0x0A06 短帧 (len={len(bad_f5)}) 发生越界读：{oob_reads}"
            total_boundary_cases += 1
        assert bytes(emu.u.mem_read(0x24FF0, 60)) == snap_base2
        assert bytes(emu.u.mem_read(0x17FB4, 76)) == snap_ext2
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls

        # Guard v2 背景态（AUX）完整校验
        def resume_pop_ret(val: int):
            def _h(e: RV32Emulator, _a: int) -> bool:
                if e.frames:
                    e.frames.pop()
                e.ret(val)
                return True
            return _h

        emu.custom_hooks[FLASH + 0x590C0] = resume_pop_ret(0)
        emu.write_u(0x14280, 0x10, 1)  # TX handle = 0x10
        emu.write_u(0x14284, 0x12, 1)  # RX handle = 0x12
        emu.write_u(0x4E4C0, 7, 1)
        emu.write_u(0x4E557, 2, 1)

        def att_check(pdu: bytes) -> int:
            emu.u.mem_write(0x64100, pdu)
            return emu.run(FLASH + 0x590BC, stop=DONE, args=(1, 0x12, 0, 0, 0x64100, len(pdu)), seed_sentinels=True)

        for ok_pdu in (
            bytes([0x00, 0x1D, 0x00, 0x01]),
            bytes([0x00, 0x1D, 0x00, 0x04]),
            bytes([0x00, 0x1D, 0x00, 0x05]),
            bytes([0x00, 0x1D, 0x0A, 0x05]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0x00]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0x01]),
            bytes([0x00, 0x1D, 0x0A, 0x06, 0, 0]) + struct.pack(">h", 0) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 17, 17]) + struct.pack(">h", 0) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 17, 17]) + struct.pack(">h", 0) + b9_7b + bytes([1]),
            bytes([0x00, 0x1D, 0x3E, 0x10]),
        ):
            assert att_check(ok_pdu) == 0, f"Guard v2 应放行：{ok_pdu.hex()}"
            total_boundary_cases += 1
        for deny_pdu in (
            bytes([0x00, 0x1D, 0x00, 0x00]),
            bytes([0x00, 0x1D, 0x00, 0x02]),
            bytes([0x00, 0x1D, 0x00, 0x03]),
            bytes([0x00, 0x1D, 0x00, 0x06]),
            bytes([0x00, 0x1D, 0x00, 0x07]),
            bytes([0x00, 0x1D, 0x00, 0x01, 0x00]),
            bytes([0x00, 0x1D, 0x00, 0x04, 0x00]),
            bytes([0x00, 0x1D, 0x00, 0x05, 0x00]),
            bytes([0x00, 0x1D, 0x0A]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0x02]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0xFF]),
            bytes([0x00, 0x1D, 0x0A, 0x05, 0x00, 0x00]),
            bytes([0x00, 0x1D, 0x0A, 0x06, 18, 18]) + struct.pack(">h", 0) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 0, 1]) + struct.pack(">h", 0) + b9_7b,
            bytes([0x00, 0x1D, 0x0A, 0x06, 8, 8]) + struct.pack(">h", 0) + b9_7b[:6],
            bytes([0x00, 0x1D, 0x3E, 0x0C, 0x01]),
            bytes([0x00, 0x1D, 0x3E, 0x0D, 0x01]),
            bytes([0x00, 0x1D, 0x3E, 0x0E]),
            bytes([0x00, 0x1D, 0x3E, 0x11]),
        ):
            assert att_check(deny_pdu) == 8, f"Guard v2 必须拦截：{deny_pdu.hex()}"
            total_boundary_cases += 1

        # (D) 极端声学参数 18 段真 HiFi4 IPC 0xE004 Biquad 验证 + 0x25198..0x25505 / 0x25508..0x258CD 零踩踏
        ipc_captures.clear()
        emu.run(FLASH + 0x26746, stop=DONE, max_insns=8000000, seed_sentinels=True)
        assert len(ipc_captures) == 2
        assert [c[:4] for c in ipc_captures] == [(0x2502C, 18, 0, 0), (0x2502C, 18, 1, 0)]
        assert ipc_captures[0][4] == ipc_captures[1][4]
        ipc_blob = ipc_captures[0][4]
        pg_q23 = struct.unpack_from("<i", ipc_blob, 0)[0] / float(1 << 23)
        assert abs(pg_q23 - 10.0 ** (-6.0 / 20.0)) < 1e-4, f"PRE_GAIN Q9.23 偏差：{pg_q23}"
        slot_order = extreme_curve_18[8:] + extreme_curve_18[:8]
        for slot_idx, (freq, q_val, g_db, t_int) in enumerate(slot_order):
            fw_words = struct.unpack_from("<5i", ipc_blob, 4 + slot_idx * 20)
            _assert_biquad_stable(fw_words, f"{pname}/48k/slot={slot_idx}")
            fw_f = tuple(w / float(1 << 27) for w in fw_words)
            q_quant = min(65535, int(round(q_val * 4096.0))) / 4096.0
            ref_f = _rbj_biquad_fw_order(float(freq), q_quant, g_db, t_int, 48000.0)
            max_err = max(abs(a - b) for a, b in zip(fw_f, ref_f))
            assert max_err < 2e-4, f"slot={slot_idx} ({freq}Hz, Q={q_val}, {g_db}dB, t={t_int}) 偏差 {max_err}: {fw_f} vs {ref_f}"
        # 紧邻活跃 RAM 代码区 (0x25198..0x25505) 与 Classic SPP 队列 (0x25508..0x258CD) 严格 0 字节被踩
        assert bytes(emu.u.mem_read(0x25198, len(stock_code_25198))) == stock_code_25198
        assert bytes(emu.u.mem_read(0x25508, len(stock_spp_25508))) == stock_spp_25508

        # (D2) 脏 RAM 兜底护栏证明：直接注入 q==0 / freq==0 / Nyquist(>=Fs/2) / 负 freq / 非法 type 至 RAM -> v2_peq_biquad_safe 恒输出单位传递
        saved_ram_base = bytes(emu.u.mem_read(0x24FF0, 60))
        saved_ram_ext = bytes(emu.u.mem_read(0x17FB4, 76))
        dirty_ext_cases = [
            (1000, 0, 0, 360),       # slot 0: Peak q==0
            (1000, 0, 1, 0),         # slot 1: LPF q==0
            (1000, 0, 2, 0),         # slot 2: HPF q==0
            (1000, 0, 3, 360),       # slot 3: LowShelf q==0
            (1000, 0, 4, -360),      # slot 4: HighShelf q==0
            (0, 4096, 0, 360),       # slot 5: Peak freq==0
            (0, 4096, 1, 0),         # slot 6: LPF freq==0
            (24000, 4096, 0, 360),   # slot 7: 48 kHz Nyquist (f_norm == 0.5)
            (30000, 4096, 0, 360),   # slot 8: > Nyquist
            (0xFFFF, 4096, 0, 360),  # slot 9: lh 有符号负频
        ]
        emu.u.mem_write(0x17FB8, b"".join(struct.pack(">HHBh", f, q, t, g) for f, q, t, g in dirty_ext_cases))
        # H-1: 同步验证极端 gain (±32768 / ±1441) 与 q==0/freq==0 在 v2_peq_biquad_safe 中全部输出精确单位传递
        emu.u.mem_write(
            0x24FF4,
            struct.pack(">HHBh", 1000, 0, 0, 360)
            + struct.pack(">HHBh", 0, 4096, 2, 0)
            + struct.pack(">HHBh", 1000, 4096, 0, -32768)
            + struct.pack(">HHBh", 1000, 4096, 0, 32767),
        )
        ipc_captures.clear()
        emu.run(FLASH + 0x26746, stop=DONE, max_insns=8000000, seed_sentinels=True)
        dirty_blob = ipc_captures[0][4]
        for s_idx in range(14):  # R2 全部 10 槽 + base 前 4 槽 (含 ±32768)
            fw_w = struct.unpack_from("<5i", dirty_blob, 4 + s_idx * 20)
            assert fw_w == (0x08000000, 0, 0, 0, 0), f"脏 RAM 槽 {s_idx} 未被 v2_peq_biquad_safe 兜底：{fw_w}"
            _assert_biquad_stable(fw_w, f"{pname}/dirty48k/slot={s_idx}")
            total_boundary_cases += 1

        # H-1 入站拦截：USB HID 0x09 与 BLE GAIA F5 0x0A06 严拒 |gain| > 24.0 dB (±32768 / ±1441 / ±6145)
        emu.u.mem_write(0x24FF0, saved_ram_base)
        emu.u.mem_write(0x17FB4, saved_ram_ext)
        for bad_g_q88 in (-32768, -6145, 6145, 32767):
            bad_pkt = (
                bytes([HID_REPORT_ID, HID_OP_WRITE, 0x09, 0x0B, 0x00, 2, 0x01, 0x00])
                + struct.pack("<HhhB", 1000, 256, bad_g_q88, 2)
            )
            r_bg, m_bg = send_hid(bad_pkt)
            assert r_bg is None and not m_bg, f"H-1 HID 0x09 漏放极端 gain_q88={bad_g_q88}"
        assert bytes(emu.u.mem_read(0x24FF0, 60)) == saved_ram_base
        for bad_g_60 in (-32768, -1441, 1441, 32767):
            bad_f5_g = (
                bytes([0x00, 0x1D, 0x0A, 0x06, 2, 2])
                + struct.pack(">h", 0)
                + struct.pack(">HHBh", 1000, 4096, 0, bad_g_60)
            )
            assert send_gaia(bad_f5_g) == [bytes([0x00, 0x1D, 0x0B, 0x86, 0x05])], (
                f"H-1 BLE F5 0x0A06 漏放极端 gain_60={bad_g_60}"
            )
        assert bytes(emu.u.mem_read(0x24FF0, 60)) == saved_ram_base
        # 边界 ±24.0 dB (±1440 in 1/60 dB) 允许入站（且 96 kHz freq=25000 Hz 保留 RAM、落盘 0x800 时清洗）
        ok_f5_g = (
            bytes([0x00, 0x1D, 0x0A, 0x06, 2, 2])
            + struct.pack(">h", 0)
            + struct.pack(">HHBh", 25000, 4096, 0, 1440)
        )
        assert send_gaia(ok_f5_g) == []
        assert bytes(emu.u.mem_read(0x24FF4 + 2 * 7, 7)) == struct.pack(">HHBh", 25000, 4096, 0, 1440)
        emu.u.mem_write(0x24FF0, saved_ram_base)
        emu.u.mem_write(0x17FB4, saved_ram_ext)
        emu.u.mem_write(0x17FB8, b"".join(struct.pack(">HHBh", f, q, t, g) for f, q, t, g in dirty_ext_cases))

        # 96 kHz (SYS+0x52 == 10)：24 kHz 合法 (< 48 kHz Nyquist) 正常计算且稳定，48 kHz (Nyquist) 兜底单位传递
        emu.write_u(0x4E53E, 10, 1)
        emu.u.mem_write(0x17FB8, struct.pack(">HHBh", 24000, 4096, 0, 360) + struct.pack(">HHBh", 48000, 4096, 0, 360))
        ipc_captures.clear()
        emu.run(FLASH + 0x26746, stop=DONE, max_insns=8000000, seed_sentinels=True)
        blob_96k = ipc_captures[0][4]
        fw_24k_96 = struct.unpack_from("<5i", blob_96k, 4)
        _assert_biquad_stable(fw_24k_96, f"{pname}/96k/24kHz")
        ref_24k_96 = _rbj_biquad_fw_order(24000.0, 1.0, 6.0, 0, 96000.0)
        assert max(abs(w / float(1 << 27) - r) for w, r in zip(fw_24k_96, ref_24k_96)) < 2e-4
        assert struct.unpack_from("<5i", blob_96k, 4 + 20) == (0x08000000, 0, 0, 0, 0)
        emu.write_u(0x4E53E, 0, 1)
        emu.u.mem_write(0x24FF0, saved_ram_base)
        emu.u.mem_write(0x17FB4, saved_ram_ext)

        # (E) NVRAM Page 8 持久 + 11 项全区域逐位故障注入矩阵（每次冷启 0 写盘 + 复算 0x10026746 恒平直且极点稳定）
        emu.calls.clear()
        for bad_op10 in (
            bytes([0x00, 0x1D, 0x3E, 0x10, 0x00]),
            bytes([0x00, 0x1D, 0x3E, 0x10, 0x01, 0x02]),
        ):
            assert send_gaia(bad_op10) == [bytes([0x00, 0x1D, 0x3F, 0x90, 0x05])]
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls

        # 故意写入脏 0x24FF0[0..1] 验证 v2_peq_save_all_sync 刷盘前防御性归一化为 {0x00, 0x07}
        emu.u.mem_write(0x24FF0, b"\x55\xAA")
        rsp_save = send_gaia(bytes([0x00, 0x1D, 0x3E, 0x10]))
        assert rsp_save == [bytes([0x00, 0x1D, 0x3F, 0x10, 0x01])]
        assert len(emu.calls.get("cm_sync", [])) == 1, f"F31 op 0x10 必须仅触发 1 次 cm_sync：{emu.calls}"
        assert 0x800 in nvram_store and len(nvram_store[0x800]) == 60
        assert nvram_store[0x800][:2] == b"\x00\x07" and bytes(emu.u.mem_read(0x24FF0, 2)) == b"\x00\x07"
        assert 0x840 in nvram_store and len(nvram_store[0x840]) == 76
        assert 0xF3 in nvram_store and nvram_store[0xF3] == bytes([0x3F])
        saved_800 = nvram_store[0x800]
        saved_840 = nvram_store[0x840]
        assert saved_840[:4] == struct.pack("<HBB", 0x4550, 1, 0)
        assert saved_840[74] == 0 and saved_840[75] == fot_tool.crc8_smbus(saved_840[:75])

        # USB HID 0x01 -> msg 0x794 (v2_msg794_guard) 刷盘一致性验证
        emu.calls.clear()
        emu.write_u(0x2BBF0, 0, 1)
        _, msgs_01 = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x01, 0x00]))
        assert msgs_01 == [0x794] and emu.read_u(0x2BBF0) == 1
        emu.calls.clear()
        emu.u.reg_write(S1, 0x4E4EC)
        emu.run(FLASH + 0x1E1E2, stop=FLASH + 0x1DF5C)
        assert emu.read_u(0x2BBF0) == 0
        assert (0x800, 60) in emu.calls.get("cm_write", []) and (0x840, 76) in emu.calls.get("cm_write", [])
        assert nvram_store[0x840] == saved_840

        # 清空 RAM 后冷启加载 -> 18 段逐字节回读一致
        emu.u.mem_write(0x24FF0, b"\x00" * 60)
        emu.u.mem_write(0x17FB4, b"\x00" * 76)
        emu.calls.clear()
        emu.run(FLASH + 0x27642, stop=DONE, seed_sentinels=True)
        assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls
        assert bytes(emu.u.mem_read(0x24FF0, 60)) == saved_800
        assert bytes(emu.u.mem_read(0x17FB4, 76)) == saved_840

        def _tamper(base_b: bytes, mutator) -> bytes:
            ba = bytearray(base_b)
            mutator(ba)
            return bytes(ba)

        def _tamper_re_crc(base_b: bytes, mutator) -> bytes:
            ba = bytearray(base_b)
            mutator(ba)
            ba[75] = fot_tool.crc8_smbus(bytes(ba[:75]))
            return bytes(ba)

        corrupt_matrix = [
            ("all_ff", b"\xFF" * 76),
            ("all_00", b"\x00" * 76),
            ("magic_bitflip", _tamper_re_crc(saved_840, lambda b: b.__setitem__(0, b[0] ^ 0x01))),
            ("schema_ver_bad", _tamper_re_crc(saved_840, lambda b: b.__setitem__(2, 2))),
            ("flags_nonzero", _tamper_re_crc(saved_840, lambda b: b.__setitem__(3, 0x01))),
            ("reserved_nonzero", _tamper_re_crc(saved_840, lambda b: b.__setitem__(74, 0x01))),
            ("bands_tail_bitflip", _tamper(saved_840, lambda b: b.__setitem__(73, b[73] ^ 0x01))),
            ("valid_crc_bad_type", _tamper_re_crc(saved_840, lambda b: b.__setitem__(4 + 4, 5))),
            ("valid_crc_zero_freq", _tamper_re_crc(saved_840, lambda b: (b.__setitem__(4, 0), b.__setitem__(5, 0)))),
            ("valid_crc_zero_q", _tamper_re_crc(saved_840, lambda b: (b.__setitem__(4 + 2, 0), b.__setitem__(4 + 3, 0)))),
            ("crc8_bitflip", _tamper(saved_840, lambda b: b.__setitem__(75, b[75] ^ 0x80))),
        ]
        for label, bad_nv in corrupt_matrix:
            nvram_store[0x840] = bad_nv
            emu.u.mem_write(0x17FB4, b"\xAA" * 76)
            emu.calls.clear()
            emu.run(FLASH + 0x27642, stop=DONE, seed_sentinels=True)
            assert "cm_write" not in emu.calls and "cm_sync" not in emu.calls, f"损坏场景 {label} 意外写盘"
            assert bytes(emu.u.mem_read(0x17FB8, 70)) == stock_flat_70b, f"损坏场景 {label} 未回退平直表"
            assert emu.read_u(0x17FFF, 1) == fot_tool.crc8_smbus(bytes(emu.u.mem_read(0x17FB4, 75)))
            # 重算 0x10026746 验证前 10 槽全为单位增益 (0.000 dB) 且满足极点稳定
            ipc_captures.clear()
            emu.run(FLASH + 0x26746, stop=DONE, max_insns=8000000, seed_sentinels=True)
            fb_blob = ipc_captures[0][4]
            for s_idx in range(10):
                fw_w = struct.unpack_from("<5i", fb_blob, 4 + s_idx * 20)
                _assert_biquad_stable(fw_w, f"{pname}/corrupt/{label}/slot={s_idx}")
                assert fw_w[0] == 0x08000000, f"损坏场景 {label} slot={s_idx} b0 非单位：{fw_w}"
                assert abs(_fw_biquad_mag_db(fw_w, 1000.0)) < 1e-3
            total_boundary_cases += 1

        # (E2) 真实执行原厂 cm_page_offset (0x100306E8) + cm_write + cm_sync + cm_read 路径（验证 250 B 页上限与单次刷写）
        emu_cm = RV32Emulator(xcod)
        emu_cm.u.mem_write(0x84270, b"\x82\x80")
        emu_cm.u.mem_write(0x84274, b"\x82\x80")
        emu_cm.write_u(0x40428, 1, 1)
        emu_cm.write_u(0x14281, 14, 1)
        emu_cm.write_u(0x4E4F4, 0x3F, 1)
        emu_cm.write_u(0x4E53B, 1, 1)   # LDAC=1
        emu_cm.write_u(0x40588, 0, 1)   # cm cache status = empty
        emu_cm.write_u(0x4058A, 16, 1)  # page_count = 16 (> 8)
        for pg in range(16):
            emu_cm.write_u(0x40594 + 2 * pg, pg, 2)
        flash_pages: dict[int, bytearray] = {pg: bytearray(b"\xFF" * 250) for pg in range(16)}
        flash_pages[0][0xF3] = 0x3F
        saved_page_log: list[int] = []

        def on_real_cm_load_page(e: RV32Emulator, _a: int) -> bool:
            pg_id = e.u.reg_read(A0) & 0xFFFF
            e.u.mem_write(0x405BC, bytes(flash_pages[pg_id]))
            e.write_u(0x40588, 1, 1)
            e.write_u(0x40589, pg_id & 0xFF, 1)
            e.ret(0)
            return True

        def on_real_cm_save_page(e: RV32Emulator, _a: int) -> bool:
            pg_id = e.u.reg_read(A0) & 0xFF
            saved_page_log.append(pg_id)
            flash_pages[pg_id][:] = bytes(e.u.mem_read(0x405BC, 250))
            e.write_u(0x40588, 1, 1)
            e.ret(0)
            return True

        emu_cm.custom_hooks[0x84270] = lambda e, _a: (e.ret(0), True)[1]
        emu_cm.custom_hooks[0x84274] = lambda e, _a: (e.ret(0), True)[1]
        emu_cm.custom_hooks[FLASH + 0x215C0] = lambda e, _a: (e.ret(0), True)[1]
        emu_cm.custom_hooks[FLASH + 0x30290] = on_real_cm_load_page
        emu_cm.custom_hooks[FLASH + 0x3061E] = on_real_cm_save_page
        emu_cm.custom_hooks[FLASH + 0x58EB4] = lambda e, _a: (
            e.ble_notifications.append(bytes(e.u.mem_read(e.u.reg_read(A1), e.u.reg_read(A2)))),
            e.ret(0),
            True,
        )[2]
        emu_cm.custom_hooks[0x2B0D8] = lambda e, _a: (e.ret(1), True)[1]
        emu_cm.u.mem_write(0x24FF0, b"\x99\x88" + saved_800[2:])
        emu_cm.u.mem_write(0x17FB4, saved_840)

        # 场景 1：0xF3 已为 0x3F，F31 op 0x10 仅触发 1 次 Page 8 刷写且自动归一化 0x24FF0[0..1]
        emu_cm.u.mem_write(0x38004, bytes([0x00, 0x1D, 0x3E, 0x10]))
        emu_cm.run(FLASH + 0x28176, stop=DONE, args=(0x38004, 4, 1), seed_sentinels=True)
        assert emu_cm.ble_notifications == [bytes([0x00, 0x1D, 0x3F, 0x10, 0x01])]
        assert saved_page_log == [8], f"0xF3 已为 0x3F 时必须仅刷写 Page 8 一次：{saved_page_log}"
        assert bytes(flash_pages[8][0x00:0x3C]) == saved_800
        assert bytes(flash_pages[8][0x40:0x8C]) == saved_840

        # 场景 1b：0xF3 原为 0x00（首次切自定义 PEQ），跨页切换精确各刷写 Page 0 与 Page 8 一次
        saved_page_log.clear()
        emu_cm.ble_notifications.clear()
        emu_cm.write_u(0x40588, 0, 1)
        flash_pages[0][0xF3] = 0x00
        flash_pages[8][:] = b"\xFF" * 250
        emu_cm.u.mem_write(0x38004, bytes([0x00, 0x1D, 0x3E, 0x10]))
        emu_cm.run(FLASH + 0x28176, stop=DONE, args=(0x38004, 4, 1), seed_sentinels=True)
        assert emu_cm.ble_notifications == [bytes([0x00, 0x1D, 0x3F, 0x10, 0x01])]
        assert saved_page_log == [0, 8], f"首次切 0x3F 应精确刷写 [0, 8]：{saved_page_log}"
        assert flash_pages[0][0xF3] == 0x3F
        assert bytes(flash_pages[8][0x00:0x3C]) == saved_800
        assert bytes(flash_pages[8][0x40:0x8C]) == saved_840

        # 场景 2：清空 RAM 后经真实 cm_read + cm_page_offset 冷启加载 -> 18 段完整恢复且 0 次刷写
        saved_page_log.clear()
        emu_cm.u.mem_write(0x24FF0, b"\x00" * 60)
        emu_cm.u.mem_write(0x17FB4, b"\x00" * 76)
        emu_cm.run(FLASH + 0x27642, stop=DONE, seed_sentinels=True)
        assert saved_page_log == [], f"冷启重载不得触发 cm_save_page：{saved_page_log}"
        assert bytes(emu_cm.u.mem_read(0x24FF0, 60)) == saved_800
        assert bytes(emu_cm.u.mem_read(0x17FB4, 76)) == saved_840

        # 场景 3：验证原厂 BLE TX 0x10058EB4 对 78 B (0x0A05 page=1) 的 ATT MTU 门控（MTU=80 返 0x0C，MTU=81 放行）
        emu_mtu = RV32Emulator(xcod)
        emu_mtu.write_u(0x23BA6, 80, 2)  # ATT MTU = 80 -> payload limit = 77 < 78
        rc_low = emu_mtu.run(FLASH + 0x58EB4, stop=DONE, args=(0, 0x64000, 78), seed_sentinels=True)
        assert rc_low == 0x0C, f"ATT MTU=80 时 78 B 通知应返回 0x0C，实际 {rc_low:#x}"
        emu_mtu.write_u(0x23BA6, 81, 2)  # ATT MTU = 81 -> payload limit = 78 >= 78
        mtu_gate_passed = False

        def on_mtu_passed(e: RV32Emulator, _a: int) -> bool:
            nonlocal mtu_gate_passed
            mtu_gate_passed = True
            e.u.reg_write(A0, 0)
            e.u.reg_write(PC, FLASH + 0x58EC6)
            return True

        emu_mtu.custom_hooks[FLASH + 0x58ECA] = on_mtu_passed
        rc_ok = emu_mtu.run(FLASH + 0x58EB4, stop=DONE, args=(0, 0x64000, 78), seed_sentinels=True)
        assert rc_ok == 0 and mtu_gate_passed
        total_abi_calls += emu_cm.abi_checked_calls + emu_mtu.abi_checked_calls
        total_boundary_cases += 4

        # (F) Off (0xFF) 零静音数学证明：0..7 与 8..17 均设为 Off (含 freq=0, q=0 极端值) -> 全部 18 槽为精确单位传递
        for idx in range(18):
            f_hz = 0 if idx in (0, 8) else 1000
            q_raw = 0 if idx in (0, 8) else 0x0C00
            off_7b = struct.pack(">HHBh", f_hz, q_raw, 0xFF, 0)
            assert send_gaia(bytes([0x00, 0x1D, 0x0A, 0x06, idx, idx]) + struct.pack(">h", 0) + off_7b) == []
        ipc_captures.clear()
        emu.run(FLASH + 0x26746, stop=DONE, max_insns=8000000, seed_sentinels=True)
        assert len(ipc_captures) == 2
        unity_blob = ipc_captures[0][4]
        for slot_idx in range(18):
            fw_words = struct.unpack_from("<5i", unity_blob, 4 + slot_idx * 20)
            assert fw_words == (0x08000000, 0, 0, 0, 0), f"Off 槽 {slot_idx} 必须为精确单位传递：{fw_words}"
        # RAM 保留 0xFF：USB GET (b=0, b=9) 回读 Off(0)，BLE Page 0/1 回读 0xFF
        for check_b in (0, 7, 8, 9, 17):
            r_off_usb, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x09, 0x02, 0x00, check_b]))
            assert r_off_usb is not None and r_off_usb[14] == 0x00
        r_off_p0 = send_gaia(bytes([0x00, 0x1D, 0x0A, 0x05, 0x00]))
        r_off_p1 = send_gaia(bytes([0x00, 0x1D, 0x0A, 0x05, 0x01]))
        assert all(r_off_p0[0][8 + k * 7 + 4] == 0xFF for k in range(8))
        assert all(r_off_p1[0][8 + k * 7 + 4] == 0xFF for k in range(10))

        # (F2) 纵深防御刷盘清洗证明（E-20）：全 18 段为 Off 时落盘 F31 op 0x10，
        #      RAM 0x24FF0 会话态保留 0xFF，但落盘 NVRAM 0x800 (段 0..7) 严禁残留任何 0xFF，
        #      必须全部规范化为原厂 1.2.5 安全单位直通 Peaking (1000 Hz, Q=1.0, 0 dB)！
        expected_flat_7b = bytes([0x03, 0xE8, 0x10, 0x00, 0x00, 0x00, 0x00])
        ram_base_before_save = bytes(emu.u.mem_read(0x24FF0, 60))
        emu.calls.clear()
        rsp_save_off = send_gaia(bytes([0x00, 0x1D, 0x3E, 0x10]))
        assert rsp_save_off == [bytes([0x00, 0x1D, 0x3F, 0x10, 0x01])]
        assert len(emu.calls.get("cm_sync", [])) == 1
        assert bytes(emu.u.mem_read(0x24FF0, 60)) == b"\x00\x07" + ram_base_before_save[2:], (
            "刷盘清洗必须在栈副本执行，严禁篡改 RAM 0x24FF0 的当前会话 Off 状态"
        )
        sanitized_800 = nvram_store[0x800]
        assert sanitized_800[:2] == b"\x00\x07"
        for k in range(8):
            band_bytes = sanitized_800[4 + k * 7 : 4 + (k + 1) * 7]
            assert band_bytes == expected_flat_7b, (
                f"{pname} Page 8 0x800 段 {k} 刷盘未清洗为安全直通 Peaking：{band_bytes.hex()}"
            )
            assert band_bytes[4] != 0xFF
        # 扩展段 8..17 (Page 8 0x840) 原厂 1.2.5 永不读取，合法保留 Off(0xFF) 且 CRC-8 完整
        saved_ext_off = nvram_store[0x840]
        assert all(saved_ext_off[4 + k * 7 + 4] == 0xFF for k in range(10))
        assert saved_ext_off[75] == fot_tool.crc8_smbus(saved_ext_off[:75])
        # 验证清洗后的 0x800 载入 RAM 经 0x10026746 声学响应仍 100% 为精确 0.000 dB 单位直通且稳定
        emu.u.mem_write(0x24FF0, sanitized_800)
        ipc_captures.clear()
        emu.run(FLASH + 0x26746, stop=DONE, max_insns=8000000, seed_sentinels=True)
        san_blob = ipc_captures[0][4]
        for s_idx in range(18):
            fw_w = struct.unpack_from("<5i", san_blob, 4 + s_idx * 20)
            _assert_biquad_stable(fw_w, f"{pname}/sanitized800/slot={s_idx}")
            assert abs(_fw_biquad_mag_db(fw_w, 1000.0)) < 1e-3
            assert abs(_fw_biquad_mag_db(fw_w, 100.0)) < 1e-3
            assert abs(_fw_biquad_mag_db(fw_w, 10000.0)) < 1e-3
        total_boundary_cases += 8

        # (G) 能力位核验：HID 0x26 page=1 p[11]==18, p[12]==0x03 (PEQ18|FINE_VOL_100), p[13]==100 与 F31 op 0x07 (p[15] & 0x30) == 0x30
        emu.write_u(0x402B7, 100, 1)
        r26_p1, _ = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x26, 0x01, 0x01]))
        assert r26_p1 is not None and r26_p1[15] == 18 and r26_p1[16] == 0x03 and r26_p1[17] == 100
        r_f31_07 = send_gaia(bytes([0x00, 0x1D, 0x3E, 0x07]))
        assert len(r_f31_07) == 1 and (r_f31_07[0][19] & 0x30) == 0x30
        total_abi_calls += emu.abi_checked_calls

    return {
        "lite_isolated_caves": ("R2", "C16", "C17"),
        "hifi4_sram_unchanged": True,
        "acm_crossover_unchanged": True,
        "profiles_verified": ("v2-full", "v2-debug"),
        "biquad_18band_rbj_ok": True,
        "off_unity_guard_ok": True,
        "nvram_page8_corrupt_cases": 11,
        "real_cm_page_offset_ok": True,
        "biquad_pole_stability_ok": True,
        "boundary_cases": total_boundary_cases,
        "abi_checked_calls": total_abi_calls,
    }
