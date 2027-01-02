"""基础实证检查 Check 1..5（FOT 差异、ACM 分频安全、HID 0x4B、BLE GAIA、UAC1 FU2 恢复）。"""
from __future__ import annotations

import cmath
import math
from pathlib import Path
import struct

from .emulator import RV32Emulator
from .rom_stubs import (
    A0,
    A1,
    A2,
    A3,
    A5,
    ACM_BIQUAD_Q27_SCALE,
    ACM_INIT_TABLE_PAIRS,
    CS_ARCH_RISCV,
    CS_MODE_RISCV32,
    CS_MODE_RISCVC,
    Cs,
    DEFAULT_PROFILES_DIR,
    DONE,
    FLASH,
    FOT_BLOCK_SIZE,
    GAIA_VENDOR_MOONDROP,
    HID_OP_READ,
    HID_OP_WRITE,
    HID_REPORT_ID,
    MANIFEST,
    S0,
    S1,
    S2,
    UAC_VOL_MIN_Q88,
    UAC_VOL_STEPS,
    UC_HOOK_MEM_READ,
    USB_DESC_CONFIGURATION,
    USB_DESC_CS_ENDPOINT,
    USB_DESC_CS_INTERFACE,
    USB_DESC_ENDPOINT,
    USB_DESC_HID,
    USB_DESC_INTERFACE,
    build_patch,
    fot_tool,
)

# Check 1：FOT 往返重打包、三版本差异、LED 降亮度与 XRES 完整性
def check_1_fot_diff_xres(fw_dir: Path) -> dict:
    expected_hashes = {
        item.version: item.sha256 for item in MANIFEST.firmware_versions if item.local_file
    }
    parsed: dict[str, fot_tool.FotImage] = {}
    for item in MANIFEST.firmware_versions:
        if not item.local_file:
            continue
        ver = item.version
        exp_sha = item.sha256
        raw = (fw_dir / item.local_file).read_bytes()
        assert len(raw) % FOT_BLOCK_SIZE == 0, f"{ver} 大小未按 {FOT_BLOCK_SIZE} B 块对齐"
        assert fot_tool.sha256_hex(raw) == exp_sha, f"{ver} SHA-256 不匹配"
        img = fot_tool.parse_fot(raw)
        rebuilt_xcod = fot_tool.repack_fot(raw, img.xcod)
        rebuilt_both = fot_tool.repack_fot(raw, img.xcod, img.xres)
        assert rebuilt_xcod == raw, f"{ver} 仅替换 XCOD 重打包不一致"
        assert rebuilt_both == raw, f"{ver} 同时替换 XCOD+XRES 重打包不一致"
        assert fot_tool.sha256_hex(rebuilt_both) == exp_sha
        parsed[ver] = img

    x123, x124, x125 = parsed["1.2.3"].xcod, parsed["1.2.4"].xcod, parsed["1.2.5"].xcod
    diffs_34 = [(i, x123[i], x124[i]) for i in range(len(x123)) if x123[i] != x124[i]]
    expected_34 = [(0x00C178, 0x30, 0x40), (0x0219A9, 0x02, 0x03), (0x0279EA, 0x30, 0x40)]
    assert diffs_34 == expected_34, f"1.2.3->1.2.4 差异异常：{diffs_34}"
    assert parsed["1.2.3"].xres == parsed["1.2.4"].xres == parsed["1.2.5"].xres

    md = Cs(CS_ARCH_RISCV, CS_MODE_RISCV32 | CS_MODE_RISCVC)

    def insn_at(img: bytes, off: int) -> str:
        ins = next(md.disasm(img[off : off + 4], FLASH + off))
        return f"{ins.mnemonic} {ins.op_str}"

    led_checks = [
        ("BT_BREATH_DIV", 0x285D2, 0x285DE, "c.li a3, 5", "c.li a3, 0xa"),
        ("BT_BREATH_MAX", 0x285FA, 0x28604, "addi a5, zero, 0x64", "c.li a5, 0x12"),
        ("USB_WHITE", 0x28630, 0x28638, "addi a5, zero, 0x64", "c.li a5, 0xa"),
        ("AUX_GREEN", 0x2865E, 0x28664, "addi a4, zero, 0x64", "c.li a4, 0x12"),
        ("OPTICAL_RED", 0x28680, 0x28684, "addi a4, zero, 0x64", "c.li a4, 0x12"),
        ("COAX_YELLOW", 0x28698, 0x2869A, "addi a5, zero, 0x64", "c.li a5, 0x12"),
        ("BT_SOLID_BLUE", 0x286CA, 0x286CA, "addi a4, zero, 0x64", "c.li a4, 0x12"),
    ]
    for label, off124, off125, exp124, exp125 in led_checks:
        got124, got125 = insn_at(x124, off124), insn_at(x125, off125)
        assert got124 == exp124 and got125 == exp125, f"LED {label}: {got124!r} vs {got125!r}"

    xres_entries = fot_tool.parse_xres(parsed["1.2.5"].xres)
    assert len(xres_entries) == 163
    by_name = {e.name: e for e in xres_entries}
    aux_mp3 = by_name["en_aux_mode.mp3"]
    assert aux_mp3.offset == 0x03240 and aux_mp3.size == 160 and aux_mp3.magic[:4] == bytes.fromhex("fff330c4")
    hifi4_sram = by_name["hifi4_sram.bin"]
    assert hifi4_sram.offset == 0x1C580 and hifi4_sram.size == 108320
    cursor = 0x1480
    for e in xres_entries:
        assert e.offset == cursor, f"{e.name} 前出现空洞：{e.offset:#x} != {cursor:#x}"
        cursor += e.size
    assert cursor == 0x36CA0

    return {
        "roundtrip_versions": list(expected_hashes.keys()),
        "diff_123_124": diffs_34,
        "led_verified": len(led_checks),
        "xres_count": len(xres_entries),
        "en_aux_mode_mp3": (aux_mp3.offset, aux_mp3.size),
        "hifi4_sram_bin": (hifi4_sram.offset, hifi4_sram.size),
        "xcod_125": x125,
        "fot_125": parsed["1.2.5"].raw,
    }


# Check 2：双 ACM8625S 分频安全数学证明
def _parse_acm_table(
    xcod: bytes, offset: int, n_pairs: int = ACM_INIT_TABLE_PAIRS
) -> list[tuple[int, int, int]]:
    raw = xcod[offset : offset + 2 * n_pairs]
    page = 0
    writes: list[tuple[int, int, int]] = []
    for i in range(0, len(raw), 2):
        reg, val = raw[i], raw[i + 1]
        if reg == 0x00:
            page = val
        writes.append((page, reg, val))
    return writes


def _extract_biquads(writes: list[tuple[int, int, int]]) -> list[tuple[float, float, float, float, float]]:
    regmap: dict[tuple[int, int], int] = {}
    for page, reg, val in writes:
        if 0x06 <= page <= 0x09 and reg >= 0x04:
            regmap[(page, reg)] = val

    stream = bytearray()
    page, reg = 0x06, 0xB0
    while len(stream) < 30 * 20:
        assert (page, reg) in regmap, f"缺少 P{page:02x}:{reg:02x} 处的 Biquad 字节"
        stream.append(regmap[(page, reg)])
        reg += 1
        if reg > 0xFF:
            page += 1
            reg = 0x04

    biquads = []
    for i in range(30):
        words = struct.unpack_from(">5i", stream, i * 20)
        biquads.append(tuple(w / ACM_BIQUAD_Q27_SCALE for w in words))
    return biquads


def _cascade_db(biquads: list[tuple[float, float, float, float, float]], freq: float, fs: float) -> float:
    w = 2.0 * math.pi * freq / fs
    z1 = cmath.exp(-1j * w)
    z2 = z1 * z1
    h = 1.0 + 0.0j
    for b0, b1, b2, a1, a2 in biquads:
        num = b0 + b1 * z1 + b2 * z2
        den = 1.0 - a1 * z1 - a2 * z2
        h *= num / den
    return 20.0 * math.log10(max(abs(h), 1e-12))


def check_2_acm8625s_crossover_safety(xcod: bytes) -> dict:
    tables = {
        "T0_96k_L": _parse_acm_table(xcod, 0x08ECCC),
        "T1_48k_L": _parse_acm_table(xcod, 0x08FB38),
        "T2_96k_R": _parse_acm_table(xcod, 0x0909A4),
        "T3_48k_R": _parse_acm_table(xcod, 0x091810),
    }

    diff_summary = {}
    for rate_label, left_key, right_key, fs in (
        ("96kHz", "T0_96k_L", "T2_96k_R", 96000.0),
        ("48kHz", "T1_48k_L", "T3_48k_R", 48000.0),
    ):
        left, right = tables[left_key], tables[right_key]
        assert len(left) == len(right) == ACM_INIT_TABLE_PAIRS
        diffs = []
        for idx, (lw, rw) in enumerate(zip(left, right)):
            if lw != rw:
                assert lw[0] == rw[0] == 0x04 and lw[1] == rw[1] and 0x20 <= lw[1] <= 0x2F, (
                    f"第 {idx} 组存在非混音器差异：{lw} vs {rw}"
                )
                diffs.append((idx, lw[0], lw[1], lw[2], rw[2]))
        assert len(diffs) == 14, f"{rate_label}：期望 14 字节混音器差异，实际为 {len(diffs)}"

        l_mix = {r: v for p, r, v in left if p == 0x04 and 0x20 <= r <= 0x2F}
        r_mix = {r: v for p, r, v in right if p == 0x04 and 0x20 <= r <= 0x2F}
        l_words = [struct.unpack(">I", bytes(l_mix[b + k] for k in range(4)))[0] for b in (0x20, 0x24, 0x28, 0x2C)]
        r_words = [struct.unpack(">I", bytes(r_mix[b + k] for k in range(4)))[0] for b in (0x20, 0x24, 0x28, 0x2C)]
        assert l_words == [0x00B4CE08, 0x00000000, 0xFF4B31F8, 0x00000000]
        assert r_words == [0x00000000, 0x00B4CE08, 0x00000000, 0xFF4B31F8]

        bq_l, bq_r = _extract_biquads(left), _extract_biquads(right)
        assert bq_l == bq_r and len(bq_l) == 30
        ch1_100 = _cascade_db(bq_l[:15], 100.0, fs)
        ch1_10k = _cascade_db(bq_l[:15], 10000.0, fs)
        ch2_100 = _cascade_db(bq_l[15:], 100.0, fs)
        ch2_10k = _cascade_db(bq_l[15:], 10000.0, fs)
        assert ch1_100 < -100.0 and ch1_10k > -10.0, f"Ch1 频响异常：{ch1_100}, {ch1_10k}"
        assert ch2_100 > 0.0 and ch2_10k < -50.0, f"Ch2 频响异常：{ch2_100}, {ch2_10k}"
        diff_summary[rate_label] = {
            "diff_bytes": len(diffs),
            "ch1_100Hz_dB": round(ch1_100, 2),
            "ch1_10kHz_dB": round(ch1_10k, 2),
            "ch2_100Hz_dB": round(ch2_100, 2),
            "ch2_10kHz_dB": round(ch2_10k, 2),
        }

    return diff_summary


# Check 3：Unicorn 执行 USB HID 0x4B 分发器（0x1000C048）
def check_3_hid_4b_unicorn(xcod: bytes) -> dict:
    emu = RV32Emulator(xcod, track_seen_offs=True)

    def on_hid_send(e: RV32Emulator, _addr: int) -> bool:
        buf, length = e.u.reg_read(A0), e.u.reg_read(A1)
        e.hid_replies.append(bytes(e.u.mem_read(buf, length)))
        e.ret(0)
        return True

    def on_acm_reinit(e: RV32Emulator, _addr: int) -> bool:
        e.record("acm_i2s_reinit")
        e.ret(0)
        return True

    emu.custom_hooks[FLASH + 0x0E46E] = on_hid_send
    emu.custom_hooks[FLASH + 0x1D6DA] = on_acm_reinit

    def send_hid(packet: bytes, length: int = 64) -> tuple[bytes | None, list[int]]:
        emu.hid_replies.clear()
        emu.messages.clear()
        emu.seen_offs.clear()
        emu.u.mem_write(0x64000, packet.ljust(64, b"\x00"))
        emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, length))
        reply = emu.hid_replies[-1] if emu.hid_replies else None
        return reply, list(emu.messages)

    pregain_results = []
    for raw_q88, exp_stored_1_60, exp_readback_q88 in (
        (-11238, -2633, -11234),
        (-11827, -2771, -11822),
        (-12518, -2933, -12514),
        (-1280, -300, -1280),
        (512, 120, 512),
    ):
        w_pkt = bytes([HID_REPORT_ID, HID_OP_WRITE, 0x23, 0x02]) + struct.pack("<h", raw_q88)
        w_reply, w_msgs = send_hid(w_pkt)
        assert w_reply is None
        assert w_msgs == [0x794], f"PRE_GAIN 写入 {raw_q88} 未投递 0x794 事件：{w_msgs}"
        stored_be = struct.unpack(">h", bytes(emu.u.mem_read(0x24FF2, 2)))[0]
        assert stored_be == exp_stored_1_60, (
            f"PRE_GAIN raw={raw_q88}：存储值={stored_be}（期望 1/60 dB 下为 {exp_stored_1_60}）"
        )
        r_reply, r_msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x23, 0x00]))
        assert r_reply is not None and len(r_reply) == 64 and not r_msgs
        assert r_reply[:4] == bytes([HID_REPORT_ID, HID_OP_READ, 0x23, 0x02])
        rb_q88 = struct.unpack("<h", r_reply[4:6])[0]
        assert rb_q88 == exp_readback_q88, f"PRE_GAIN 读回值异常：{rb_q88} != {exp_readback_q88}"
        pregain_results.append((raw_q88, stored_be, rb_q88, w_msgs))

    emu794 = RV32Emulator(xcod)
    emu794.u.mem_write(0x84270, b"\x82\x80")
    emu794.u.mem_write(0x84274, b"\x82\x80")
    emu794.write_u(0x4E4F4, 0x3F, 1)
    emu794.u.mem_write(0x24FF2, struct.pack(">h", -2633))

    def on_noop_ret0(name: str):
        def _hook(e: RV32Emulator, _addr: int) -> bool:
            e.record(name, e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2))
            e.ret(0)
            return True
        return _hook

    def on_cm_page_offset(e: RV32Emulator, _addr: int) -> bool:
        key = e.u.reg_read(A0)
        e.record("cm_page_offset", key, e.u.reg_read(A1))
        e.ret(0 if key == 0x800 else 0x80)
        return True

    def on_cm_save_page(e: RV32Emulator, _addr: int) -> bool:
        e.record("cm_save_page", e.u.reg_read(A0))
        e.write_u(0x40588, 1, 1)
        e.ret(0)
        return True

    emu794.custom_hooks[0x84270] = on_noop_ret0("mutex_lock")
    emu794.custom_hooks[0x84274] = on_noop_ret0("mutex_unlock")
    emu794.custom_hooks[FLASH + 0x306E8] = on_cm_page_offset
    emu794.custom_hooks[FLASH + 0x3061E] = on_cm_save_page
    emu794.custom_hooks[FLASH + 0x215C0] = on_noop_ret0("eq_apply")

    emu794.u.reg_write(S1, 0x4E4EC)
    emu794.run(FLASH + 0x1E1E2, stop=FLASH + 0x1E204)
    assert len(emu794.calls.get("cm_save_page", [])) == 2, emu794.calls
    assert emu794.calls.get("cm_page_offset") == [(0x800, 0x3C), (0xF3, 1)]
    assert emu794.calls.get("eq_apply")[0][0] == 0x3F

    emu794.calls.clear()
    emu794.u.reg_write(S1, 0x4E4EC)
    emu794.run(FLASH + 0x1E1E2, stop=FLASH + 0x1E204)
    assert "cm_save_page" not in emu794.calls, f"相同值重复写入不应触发 Flash 擦写：{emu794.calls}"

    emu794.calls.clear()
    emu794.u.mem_write(0x24FF2, struct.pack(">h", -2771))
    emu794.u.reg_write(S1, 0x4E4EC)
    emu794.run(FLASH + 0x1E1E2, stop=FLASH + 0x1E204)
    assert len(emu794.calls.get("cm_save_page", [])) == 1, emu794.calls

    for cmd in (0x01, 0x04):
        snap = bytes(emu.u.mem_read(0x4E400, 0x200))
        reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, cmd, 0x01, 0x01]))
        assert reply is None and not msgs
        assert 0x0C098 in emu.seen_offs
        assert bytes(emu.u.mem_read(0x4E400, 0x200)) == snap

    emu.calls.clear()
    emu.write_u(0x4E551, 0, 1)
    reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x30, 0x01, 0x01]))
    assert reply is None and not msgs
    assert emu.read_u(0x4E551) == 1
    assert "acm_i2s_reinit" not in emu.calls, "原厂 HID 0x30 SET 意外调用了 0x1001D6DA"
    lr_get_reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x30, 0x00]))
    assert lr_get_reply is not None and not msgs
    assert lr_get_reply[:5] == bytes([HID_REPORT_ID, HID_OP_READ, 0x30, 0x00, 0x01])
    assert lr_get_reply[3] == 0x00

    reply, msgs = send_hid(bytes([HID_REPORT_ID, HID_OP_READ, 0x39, 0x00]))
    assert reply is None and not msgs
    assert 0x0C076 in emu.seen_offs and 0x0C098 in emu.seen_offs and 0x0C0A0 not in emu.seen_offs

    reply, msgs = send_hid(bytes.fromhex("54800c00"))
    assert reply is None and not msgs
    assert 0x0C06A in emu.seen_offs and 0x0C098 in emu.seen_offs and 0x0C06E not in emu.seen_offs

    return {
        "pregain_cases": pregain_results,
        "event_0x794_changed_commits": 1,
        "event_0x794_repeat_commits": 0,
        "noop_cmds": [0x01, 0x04],
        "lr_get_prefix": lr_get_reply[:5].hex(),
        "lr_set_called_reinit": False,
        "cmd_0x39_dropped_at": "0x1000c076",
        "report_0x54_dropped_at": "0x1000c06a",
    }


# Check 4：Unicorn 执行原厂 BLE GAIA 实时控制（0x10028176）
def check_4_ble_gaia_unicorn(xcod: bytes) -> dict:
    emu = RV32Emulator(xcod)
    emu.write_u(0x40428, 1, 1)
    emu.write_u(0x14281, 14, 1)

    def on_ble_send(e: RV32Emulator, _addr: int) -> bool:
        buf, length = e.u.reg_read(A1), e.u.reg_read(A2)
        e.ble_notifications.append(bytes(e.u.mem_read(buf, length)))
        e.ret(0)
        return True

    def on_acm_reinit(e: RV32Emulator, _addr: int) -> bool:
        e.record("acm_i2s_reinit", e.read_u(0x4E551))
        e.ret(0)
        return True

    def on_eq_apply(e: RV32Emulator, _addr: int) -> bool:
        e.record("eq_apply", e.u.reg_read(A0))
        e.ret(0)
        return True

    def on_eq_save_nvram(e: RV32Emulator, _addr: int) -> bool:
        e.record("eq_save_nvram", e.u.reg_read(A0))
        e.ret(0)
        return True

    def on_ble_link_ready(e: RV32Emulator, _addr: int) -> bool:
        e.ret(1)
        return True

    emu.custom_hooks[FLASH + 0x58EB4] = on_ble_send
    emu.custom_hooks[FLASH + 0x1D6DA] = on_acm_reinit
    emu.custom_hooks[FLASH + 0x215C0] = on_eq_apply
    emu.custom_hooks[FLASH + 0x249A4] = on_eq_save_nvram
    emu.custom_hooks[0x2B0D8] = on_ble_link_ready

    def send_gaia(pdu: bytes) -> list[bytes]:
        emu.ble_notifications.clear()
        emu.u.mem_write(0x38004, pdu)
        emu.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), 1))
        return list(emu.ble_notifications)

    vendor_prefix = struct.pack(">H", GAIA_VENDOR_MOONDROP)

    emu.write_u(0x4E551, 0, 1)
    rsp_lr_set1 = send_gaia(vendor_prefix + bytes.fromhex("3c0201"))
    assert emu.read_u(0x4E551) == 1
    assert emu.calls.get("acm_i2s_reinit") == [(1,)], f"期望 acm_i2s_reinit(1)，实际为 {emu.calls}"
    assert rsp_lr_set1 == [vendor_prefix + bytes.fromhex("3d02ff01")], [r.hex() for r in rsp_lr_set1]

    rsp_lr_get1 = send_gaia(vendor_prefix + bytes.fromhex("3c01"))
    assert rsp_lr_get1 == [vendor_prefix + bytes.fromhex("3d01ff01")], [r.hex() for r in rsp_lr_get1]

    rsp_lr_set0 = send_gaia(vendor_prefix + bytes.fromhex("3c0200"))
    assert emu.read_u(0x4E551) == 0
    assert emu.calls.get("acm_i2s_reinit") == [(1,), (0,)]
    assert rsp_lr_set0 == [vendor_prefix + bytes.fromhex("3d02ff00")]

    emu.write_u(0x4E4F4, 0, 1)
    rsp_eq_set = send_gaia(vendor_prefix + bytes.fromhex("0a0301"))
    assert emu.read_u(0x4E4F4) == 1
    assert emu.calls.get("eq_apply") == [(1,)]
    assert emu.calls.get("eq_save_nvram") == [(1,)]
    assert rsp_eq_set[0] == vendor_prefix + bytes.fromhex("0b0301"), [r.hex() for r in rsp_eq_set]
    assert len(rsp_eq_set) == 2 and rsp_eq_set[1] == vendor_prefix + bytes.fromhex("0a8101")

    rsp_eq_get = send_gaia(vendor_prefix + bytes.fromhex("0a02"))
    assert rsp_eq_get == [vendor_prefix + bytes.fromhex("0b0201")], [r.hex() for r in rsp_eq_get]

    return {
        "f30_set_on_rsp": rsp_lr_set1[0].hex(),
        "f30_get_rsp": rsp_lr_get1[0].hex(),
        "f30_acm_reinit_calls": emu.calls["acm_i2s_reinit"],
        "f5_set_music_rsps": [r.hex() for r in rsp_eq_set],
        "f5_get_rsp": rsp_eq_get[0].hex(),
        "f5_eq_apply_calls": emu.calls["eq_apply"],
        "f5_eq_save_calls": emu.calls["eq_save_nvram"],
    }


# Check 5：原生 macOS UAC Feature Unit ID=2 恢复 PoC 与 EP0 控制
# 从声明式配置 firmware/patches/profiles/v2-lite.toml 动态加载，避免跨脚本维护两份补丁字节。
def load_uac_fu_patch() -> list[tuple[int, bytes, bytes, str]]:
    profile = build_patch.load_profile(DEFAULT_PROFILES_DIR / "v2-lite.toml", MANIFEST)
    return [
        (p.xcod_offset, p.expect_bytes, p.patch_bytes, p.description)
        for p in profile.patches
        if p.module == "module_a_uac1_fu2"
    ]


UAC_FU_PATCH: list[tuple[int, bytes, bytes, str]] = load_uac_fu_patch()


def apply_uac_fu_patch(xcod: bytes) -> bytes:
    patched = bytearray(xcod)
    for off, old, new, desc in UAC_FU_PATCH:
        assert len(old) == len(new)
        actual = bytes(patched[off : off + len(old)])
        assert actual == old, f"补丁偏移 {off:#x}（{desc}）不匹配：{actual.hex()} != {old.hex()}"
        patched[off : off + len(new)] = new
    return bytes(patched)


def parse_usb_cfg_descriptor(blob: bytes) -> dict:
    assert len(blob) >= 9
    b_len, b_type, w_total, b_num_if, _b_cfg_val, _, _bm_attr, _b_max_pwr = struct.unpack_from("<BBHBBBBB", blob, 0)
    assert b_len == 9 and b_type == USB_DESC_CONFIGURATION, f"配置描述符头无效：len={b_len}，type={b_type}"
    assert w_total == len(blob), f"wTotalLength={w_total} 与实际长度 {len(blob)} 不一致"

    pos = 9
    cur_if = None
    interfaces = []
    ac_header = None
    ac_entities: dict[int, dict] = {}
    ac_cs_total = 0
    as_alts = []
    hid_desc = None
    endpoints = []

    while pos < len(blob):
        d_len = blob[pos]
        assert d_len >= 2 and pos + d_len <= len(blob), f"偏移 +{pos:#x} 处描述符异常，len={d_len}"
        d = blob[pos : pos + d_len]
        d_type = d[1]

        if d_type == USB_DESC_INTERFACE:
            assert d_len == 9
            _, _, if_num, alt, n_ep, cls, subcls, proto, _ = struct.unpack("<BBBBBBBBB", d)
            cur_if = {"if_num": if_num, "alt": alt, "n_ep": n_ep, "class": cls, "subclass": subcls, "proto": proto}
            interfaces.append(cur_if)
            if cls == 0x01 and subcls == 0x02:
                as_alts.append({"if_num": if_num, "alt": alt, "n_ep": n_ep, "rates": []})
        elif d_type == USB_DESC_CS_INTERFACE:
            assert cur_if is not None and cur_if["class"] == 0x01
            subtype = d[2]
            if cur_if["subclass"] == 0x01:
                ac_cs_total += d_len
                if subtype == 0x01:
                    bcd_adc, ac_w_total, b_in_coll = struct.unpack_from("<HHB", d, 3)
                    assert d_len == 8 + b_in_coll
                    ba_if = list(d[8 : 8 + b_in_coll])
                    ac_header = {"bcdADC": bcd_adc, "wTotalLength": ac_w_total, "interfaces": ba_if}
                elif subtype == 0x02:
                    assert d_len == 12
                    tid, ttype, _assoc, nch, chcfg = struct.unpack_from("<BHBBH", d, 3)
                    ac_entities[tid] = {"kind": "IT", "id": tid, "type": ttype, "channels": nch, "channel_config": chcfg}
                elif subtype == 0x06:
                    uid, src_id, ctrl_sz = struct.unpack_from("<BBB", d, 3)
                    controls = list(d[6 : d_len - 1])
                    ac_entities[uid] = {
                        "kind": "FU",
                        "id": uid,
                        "source_id": src_id,
                        "control_size": ctrl_sz,
                        "bmaControls": controls,
                    }
                elif subtype == 0x03:
                    assert d_len == 9
                    tid, ttype, _assoc, src_id = struct.unpack_from("<BHBB", d, 3)
                    ac_entities[tid] = {"kind": "OT", "id": tid, "type": ttype, "source_id": src_id}
                else:
                    raise AssertionError(f"非预期的 AC CS 子类型 {subtype:#x}")
            elif cur_if["subclass"] == 0x02:
                if subtype == 0x01:
                    assert d_len == 7
                    as_alts[-1]["terminal_link"] = d[3]
                    as_alts[-1]["format_tag"] = struct.unpack_from("<H", d, 5)[0]
                elif subtype == 0x02:
                    n_rates = d[7]
                    assert d_len == 8 + 3 * n_rates
                    rates = [d[8 + 3 * i] | (d[9 + 3 * i] << 8) | (d[10 + 3 * i] << 16) for i in range(n_rates)]
                    as_alts[-1]["channels"] = d[4]
                    as_alts[-1]["subframe_size"] = d[5]
                    as_alts[-1]["bit_resolution"] = d[6]
                    as_alts[-1]["rates"] = rates
        elif d_type == USB_DESC_HID:
            assert d_len == 9 and cur_if is not None and cur_if["class"] == 0x03
            bcd_hid, _, _num_desc, rpt_type, rpt_len = struct.unpack_from("<HBBBH", d, 2)
            assert rpt_type == 0x22
            hid_desc = {"if_num": cur_if["if_num"], "bcdHID": bcd_hid, "report_len": rpt_len}
        elif d_type == USB_DESC_ENDPOINT:
            assert d_len in (7, 9) and cur_if is not None
            ep_addr, ep_attr, max_pkt, interval = struct.unpack_from("<BBHB", d, 2)
            endpoints.append({
                "if_num": cur_if["if_num"],
                "alt": cur_if["alt"],
                "addr": ep_addr,
                "attr": ep_attr,
                "max_pkt": max_pkt,
                "interval": interval,
            })
        elif d_type == USB_DESC_CS_ENDPOINT:
            assert d_len == 7
        else:
            raise AssertionError(f"偏移 +{pos:#x} 处遇到非预期描述符类型 {d_type:#x}")
        pos += d_len

    assert pos == len(blob)
    unique_ifs = sorted({i["if_num"] for i in interfaces})
    assert len(unique_ifs) == b_num_if and unique_ifs == list(range(b_num_if))
    assert ac_header is not None and ac_header["wTotalLength"] == ac_cs_total, (
        f"AC wTotalLength={ac_header['wTotalLength']} 与实际 CS 字节数 {ac_cs_total} 不一致"
    )
    for ent in ac_entities.values():
        if "source_id" in ent:
            assert ent["source_id"] in ac_entities, f"{ent} 中存在悬空 bSourceID={ent['source_id']}"

    return {
        "wTotalLength": w_total,
        "bNumInterfaces": b_num_if,
        "ac_header": ac_header,
        "ac_entities": ac_entities,
        "as_alts": as_alts,
        "hid_desc": hid_desc,
        "endpoints": endpoints,
    }


def _run_get_cfg_descriptor(xcod: bytes, cfg_mask: int = 0x06) -> bytes:
    emu = RV32Emulator(xcod)
    emu.write_u(0x6204F, cfg_mask, 1)
    emu.run(FLASH + 0x0C526, stop=DONE)
    w_total = emu.read_u(0x68002, 2)
    return bytes(emu.u.mem_read(0x68000, w_total))


def _verify_uac_ep0_on_xcod(xcod: bytes, *, is_debug: bool = False, fine_vol: bool = False) -> dict:
    emu = RV32Emulator(xcod)
    max_vol = 100 if fine_vol else 16
    init_vol = 50 if fine_vol else 8
    init_cur_q88 = -6400 if fine_vol else -2792
    expected_min_q88 = -12800 if fine_vol else UAC_VOL_MIN_Q88
    emu.write_u(0x402B7, max_vol, 1)
    emu.write_u(0x4E4F1, init_vol, 1)
    emu.write_u(0x62016, max_vol, 1)
    emu.write_u(0x6201C, FLASH + 0x0D270, 4)
    emu.write_u(0x6200D, init_vol, 1)
    emu.write_u(0x6200A, struct.unpack("<H", struct.pack("<h", init_cur_q88))[0], 2)
    emu.write_u(0x6200C, 0, 1)
    # 初始化 v2-debug RAM 调试块为未武装（v2_debug_armed = 0）且环日志全零
    emu.write_u(0x2BBF4, 0, 1)
    emu.write_u(0x2BBFA, 0, 1)
    emu.u.mem_write(0x2BBFB, b"\x00" * 5)

    ep0_ctx = 0x62100
    ep0_buf = 0x62200
    usb_sie = 0x62300
    emu.write_u(ep0_ctx + 0x00, usb_sie, 4)
    emu.write_u(ep0_ctx + 0x08, ep0_buf, 4)

    cm_writes_data: list[tuple[int, bytes]] = []

    def stub_ret0(name: str):
        def _hook(e: RV32Emulator, _addr: int) -> bool:
            a0, a1, a2 = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
            e.record(name, a0, a1, a2)
            if name == "cm_write":
                cm_writes_data.append((a1, bytes(e.u.mem_read(a0, a2))))
            e.ret(0)
            return True
        return _hook

    emu.custom_hooks[FLASH + 0x246E0] = stub_ret0("hw_spk_mute")
    emu.custom_hooks[FLASH + 0x24716] = stub_ret0("hw_spk_unmute")
    emu.custom_hooks[FLASH + 0x308CA] = stub_ret0("cm_write")
    emu.custom_hooks[FLASH + 0x307B8] = stub_ret0("cm_sync")
    emu.custom_hooks[0x247F0] = stub_ret0("bsp_vol_busy_check")
    emu.custom_hooks[0x25458] = stub_ret0("soft_vol_set_target")
    emu.custom_hooks[0xE0938] = stub_ret0("rom_dac_dvol")
    emu.u.mem_write(0xE0938, b"\x82\x80")
    emu.custom_hooks[FLASH + 0x0D2F6] = stub_ret0("ep0_tx_kick")
    emu.custom_hooks[FLASH + 0x22C7C] = stub_ret0("ep0_rx_ack")

    def ep0_uac_get(b_request: int, cs: int, length: int) -> bytes:
        emu.write_u(ep0_ctx + 0x22, 0xA1, 1)
        emu.write_u(ep0_ctx + 0x23, b_request, 1)
        emu.write_u(ep0_ctx + 0x24, cs << 8, 2)
        emu.write_u(ep0_ctx + 0x26, 2 << 8, 2)
        emu.write_u(ep0_ctx + 0x28, length, 2)
        emu.u.mem_write(ep0_buf, b"\xAA" * 8)
        emu.u.reg_write(S0, ep0_ctx)
        emu.u.reg_write(A5, 1)
        stop = FLASH + (0x0DA48 if cs == 1 else 0x0DA7E)
        emu.run(FLASH + 0x0DA08, stop=stop)
        return bytes(emu.u.mem_read(ep0_buf, length))

    get_min = struct.unpack("<h", ep0_uac_get(0x82, 2, 2))[0]
    get_max = struct.unpack("<h", ep0_uac_get(0x83, 2, 2))[0]
    get_res = struct.unpack("<h", ep0_uac_get(0x84, 2, 2))[0]
    get_cur_vol = struct.unpack("<h", ep0_uac_get(0x81, 2, 2))[0]
    get_cur_mute = ep0_uac_get(0x81, 1, 1)[0]
    expected_res_q88 = 128 if fine_vol else 1
    assert (get_min, get_max, get_res) == (expected_min_q88, 0, expected_res_q88), (
        f"UAC1 MIN/MAX/RES 异常：{(get_min, get_max, get_res)} != {(expected_min_q88, 0, expected_res_q88)}"
    )
    assert get_cur_vol == init_cur_q88 and get_cur_mute == 0

    def ep0_uac_set(cs: int, payload: bytes) -> None:
        emu.write_u(ep0_ctx + 0x18, 0, 1)
        emu.write_u(ep0_ctx + 0x22, 0x21, 1)
        emu.write_u(ep0_ctx + 0x23, 0x01, 1)
        emu.write_u(ep0_ctx + 0x24, cs << 8, 2)
        emu.write_u(ep0_ctx + 0x26, 2 << 8, 2)
        emu.write_u(ep0_ctx + 0x28, len(payload), 2)
        emu.u.reg_write(S0, ep0_ctx)
        emu.run(FLASH + 0x0DCE4, stop=FLASH + 0x0DCFE)
        assert emu.read_u(ep0_ctx + 0x18) == 2

        emu.u.mem_write(ep0_buf, payload)
        emu.write_u(usb_sie + 0x58, len(payload), 4)
        emu.u.reg_write(S0, ep0_ctx)
        emu.u.reg_write(S2, usb_sie)
        emu.u.reg_write(A3, 2)
        emu.u.reg_write(A5, ep0_buf)
        emu.run(FLASH + 0x0D6F4, stop=FLASH + 0x0D728)
        assert emu.read_u(ep0_ctx + 0x18) == 0

    if fine_vol:
        uac_table = tuple((step - 100) * 128 for step in range(101))
    else:
        uac_table = struct.unpack_from(f"<{UAC_VOL_STEPS}h", xcod, 0x0D270)
    uac_oob_reads: list[int] = []
    h_oob = None
    if fine_vol:
        h_oob = emu.u.hook_add(
            UC_HOOK_MEM_READ,
            lambda _u, _acc, addr, _sz, _val, _usr: uac_oob_reads.append(addr),
            begin=FLASH + 0x0D1C4,
            end=FLASH + 0x0D290,
        )

    vol_trace = []
    emu.calls.clear()
    cm_writes_data.clear()
    for exp_step, db_q88 in enumerate(uac_table):
        emu.calls.pop("soft_vol_set_target", None)
        ep0_uac_set(2, struct.pack("<h", db_q88))
        assert emu.read_u(0x4E4F1) == exp_step, f"db={db_q88}: 0x4E4F1={emu.read_u(0x4E4F1)} != {exp_step}"
        assert emu.read_u(0x6200D) == exp_step
        assert emu.read_i16(0x6200A) == db_q88
        got_q15 = emu.calls["soft_vol_set_target"][-1][0]
        assert struct.unpack("<h", ep0_uac_get(0x81, 2, 2))[0] == db_q88
        vol_trace.append((exp_step, db_q88, hex(got_q15)))

    if h_oob is not None:
        emu.u.hook_del(h_oob)
        assert not uac_oob_reads, f"UAC1 SET_CUR 越界读取旧查表区：{[hex(a) for a in uac_oob_reads]}"

    max_step = len(uac_table) - 1
    ep0_uac_set(2, struct.pack("<h", 0))
    assert emu.read_u(0x4E4F1) == max_step and emu.calls["soft_vol_set_target"][-1][0] == 0x65AB
    assert vol_trace[0][2] == "0x0" and vol_trace[max_step][2] == "0x65ab"

    # 越界值 (+1.0 dB / -51.0 dB) 拒绝，不改变当前音量与 0x6200A
    ep0_uac_set(2, struct.pack("<h", 256))
    assert emu.read_u(0x4E4F1) == max_step and emu.read_i16(0x6200A) == 0
    if fine_vol:
        ep0_uac_set(2, struct.pack("<h", -13056))
        assert emu.read_u(0x4E4F1) == max_step and emu.read_i16(0x6200A) == 0
        # 校验非 UAC 路径 (bsp_set_volume(37)) 后 UAC1 GET_CUR 实时同步为 (37-100)*128 = -8064
        emu.run(FLASH + 0x21020, stop=DONE, args=(37,))
        assert emu.read_u(0x4E4F1) == 37 and struct.unpack("<h", ep0_uac_get(0x81, 2, 2))[0] == (37 - 100) * 128

    ep0_uac_set(1, b"\x01")
    assert emu.read_u(0x6200C) == 1 and ep0_uac_get(0x81, 1, 1)[0] == 1
    assert len(emu.calls.get("hw_spk_mute", [])) == 1

    ep0_uac_set(1, b"\x00")
    assert emu.read_u(0x6200C) == 0 and ep0_uac_get(0x81, 1, 1)[0] == 0
    assert len(emu.calls.get("hw_spk_unmute", [])) == 1

    if fine_vol:
        # 101 步扫描 + 1 次 bsp_set_volume(37) -> 每次写 key 0x04 (<=16) 与 key 0xE0 (2 B)
        key04_writes = [blob for key, blob in cm_writes_data if key == 0x04]
        key_e0_writes = [blob for key, blob in cm_writes_data if key == 0xE0]
        assert len(key04_writes) == 102 and all(len(b) == 1 and b[0] <= 16 for b in key04_writes)
        assert len(key_e0_writes) == 102 and all(
            len(b) == 2 and b[0] <= 100 and (b[0] ^ 0xA5) == b[1] for b in key_e0_writes
        )
    else:
        assert len(emu.calls.get("cm_write", [])) == UAC_VOL_STEPS and all(
            c == (0x4E4F1, 4, 1) for c in emu.calls["cm_write"]
        )
    assert "cm_sync" not in emu.calls, f"UAC 音量/静音操作意外触发了 SPI NOR Flash 同步：{emu.calls}"
    # 未武装（v2_debug_armed == 0）下全量 EP0 必须产生 0 次环形日志写入
    assert emu.read_u(0x2BBFA) == 0 and bytes(emu.u.mem_read(0x2BBFB, 5)) == b"\x00" * 5, (
        "未武装状态下 UAC1 EP0 意外写入了调试环形日志"
    )

    ep0_trace_events: list[int] = []
    if is_debug:
        # 武装（v2_debug_armed == 1）：验证全部 5 类 EP0 事件码精确入环、环形回绕与 UAC1 行为 100% 不变
        emu.write_u(0x2BBF4, 1, 1)
        emu.write_u(0x2BBFA, 0, 1)
        emu.u.mem_write(0x2BBFB, b"\x00" * 5)

        def read_ring_snapshot() -> tuple[int, bytes]:
            return emu.read_u(0x2BBFA), bytes(emu.u.mem_read(0x2BBFB, 5))

        def run_ep0_get_checked(b_req: int, cs: int, length: int, *, stop_off: int | None = None) -> bytes:
            emu.write_u(ep0_ctx + 0x22, 0xA1, 1)
            emu.write_u(ep0_ctx + 0x23, b_req, 1)
            emu.write_u(ep0_ctx + 0x24, cs << 8, 2)
            emu.write_u(ep0_ctx + 0x26, 2 << 8, 2)
            emu.write_u(ep0_ctx + 0x28, length, 2)
            emu.u.mem_write(ep0_buf, b"\xAA" * 8)
            emu.u.reg_write(S0, ep0_ctx)
            emu.u.reg_write(A5, 1)
            # 核验钩子入口 0x0DA08 -> 0x0DA0C ABI 守恒
            emu.run(FLASH + 0x0DA08, stop=FLASH + 0x0DA0C, check_callee_saved=True)
            assert emu.u.reg_read(A0) == b_req and emu.u.reg_read(A5) == 1
            if stop_off is not None:
                emu.run(FLASH + 0x0DA0C, stop=FLASH + stop_off)
            return bytes(emu.u.mem_read(ep0_buf, length))

        def run_ep0_set_checked(cs: int, payload: bytes, *, run_data_stage: bool = True) -> None:
            emu.write_u(ep0_ctx + 0x18, 0, 1)
            emu.write_u(ep0_ctx + 0x22, 0x21, 1)
            emu.write_u(ep0_ctx + 0x23, 0x01, 1)
            emu.write_u(ep0_ctx + 0x24, cs << 8, 2)
            emu.write_u(ep0_ctx + 0x26, 2 << 8, 2)
            emu.write_u(ep0_ctx + 0x28, len(payload), 2)
            emu.u.reg_write(S0, ep0_ctx)
            # 核验钩子入口 0x0DCE4 -> 0x0DCE8 ABI 守恒
            emu.run(FLASH + 0x0DCE4, stop=FLASH + 0x0DCE8, check_callee_saved=True)
            assert emu.u.reg_read(A5) == (2 << 8)
            if run_data_stage:
                emu.run(FLASH + 0x0DCE8, stop=FLASH + 0x0DCFE)
                assert emu.read_u(ep0_ctx + 0x18) == 2
                emu.u.mem_write(ep0_buf, payload)
                emu.write_u(usb_sie + 0x58, len(payload), 4)
                emu.u.reg_write(S0, ep0_ctx)
                emu.u.reg_write(S2, usb_sie)
                emu.u.reg_write(A3, 2)
                emu.u.reg_write(A5, ep0_buf)
                emu.run(FLASH + 0x0D6F4, stop=FLASH + 0x0D728)
                assert emu.read_u(ep0_ctx + 0x18) == 0

        # 1) SET_MUTE (0xC1)
        run_ep0_set_checked(1, b"\x01")
        assert emu.read_u(0x6200C) == 1
        assert read_ring_snapshot() == (1, bytes([0xC1, 0, 0, 0, 0]))
        # 2) SET_VOL (0xC2)
        dbg_vol_idx = 50 if fine_vol else 8
        run_ep0_set_checked(2, struct.pack("<h", uac_table[dbg_vol_idx]))
        assert emu.read_u(0x4E4F1) == dbg_vol_idx
        assert read_ring_snapshot() == (2, bytes([0xC1, 0xC2, 0, 0, 0]))
        # 3) GET_CUR cs=1 (0xC3)
        assert run_ep0_get_checked(0x81, 1, 1, stop_off=0x0DA48)[0] == 1
        assert read_ring_snapshot() == (3, bytes([0xC1, 0xC2, 0xC3, 0, 0]))
        # 4) GET_MIN / GET_MAX / GET_RES (0xC4)
        assert struct.unpack("<h", run_ep0_get_checked(0x82, 2, 2, stop_off=0x0DA7E))[0] == expected_min_q88
        assert read_ring_snapshot() == (4, bytes([0xC1, 0xC2, 0xC3, 0xC4, 0]))
        # 5) OTHER: GET_CUR cs=3 -> 0xCE（填满第 5 槽并回绕 head=0）
        run_ep0_get_checked(0x81, 3, 2, stop_off=None)
        assert read_ring_snapshot() == (0, bytes([0xC1, 0xC2, 0xC3, 0xC4, 0xCE]))
        # 6..9) 环回绕覆写验证：GET_MAX(0xC4), GET_RES(0xC4), GET_CUR cs=2(0xC3), OTHER(bReq=0x85 -> 0xCE), OTHER(SET cs=3 -> 0xCE)
        assert struct.unpack("<h", run_ep0_get_checked(0x83, 2, 2, stop_off=0x0DA7E))[0] == 0
        assert struct.unpack("<h", run_ep0_get_checked(0x84, 2, 2, stop_off=0x0DA7E))[0] == (128 if fine_vol else 1)
        assert struct.unpack("<h", run_ep0_get_checked(0x81, 2, 2, stop_off=0x0DA7E))[0] == uac_table[dbg_vol_idx]
        run_ep0_get_checked(0x85, 2, 2, stop_off=None)
        run_ep0_set_checked(3, b"\x00", run_data_stage=False)
        assert read_ring_snapshot() == (0, bytes([0xC4, 0xC4, 0xC3, 0xCE, 0xCE]))
        ep0_trace_events = [0xC1, 0xC2, 0xC3, 0xC4, 0xCE]
        assert "cm_sync" not in emu.calls

    return {
        "ep0_get_min_max_res": (get_min, get_max, get_res),
        "ep0_vol_trace": vol_trace,
        "ep0_mute_calls": (len(emu.calls["hw_spk_mute"]), len(emu.calls["hw_spk_unmute"])),
        "ep0_cm_write_count": len(emu.calls["cm_write"]),
        "ep0_cm_sync_count": len(emu.calls.get("cm_sync", [])),
        "ep0_trace_events": ep0_trace_events,
    }


def _assert_uac_fu2_descriptor(patched_xcod: bytes) -> tuple[bytes, dict]:
    patched_desc = _run_get_cfg_descriptor(patched_xcod, cfg_mask=0x06)
    patched_parsed = parse_usb_cfg_descriptor(patched_desc)
    assert len(patched_desc) == 203 and patched_parsed["wTotalLength"] == 203
    assert patched_parsed["bNumInterfaces"] == 3
    assert patched_parsed["ac_header"] == {"bcdADC": 0x0100, "wTotalLength": 40, "interfaces": [1]}
    assert set(patched_parsed["ac_entities"].keys()) == {1, 2, 3}
    assert patched_parsed["ac_entities"][1] == {"kind": "IT", "id": 1, "type": 0x0101, "channels": 2, "channel_config": 0x0003}
    assert patched_parsed["ac_entities"][2] == {
        "kind": "FU",
        "id": 2,
        "source_id": 1,
        "control_size": 1,
        "bmaControls": [0x03, 0x00, 0x00],
    }
    assert patched_parsed["ac_entities"][3] == {"kind": "OT", "id": 3, "type": 0x0301, "source_id": 2}
    assert [(a["if_num"], a["alt"], a.get("bit_resolution")) for a in patched_parsed["as_alts"]] == [
        (1, 0, None),
        (1, 1, 16),
        (1, 2, 24),
    ]
    for alt in patched_parsed["as_alts"][1:]:
        assert alt["terminal_link"] == 1 and alt["rates"] == [44100, 48000, 96000, 88200]
    assert patched_parsed["hid_desc"] == {"if_num": 2, "bcdHID": 0x0201, "report_len": 95}
    assert [(ep["if_num"], ep["addr"], ep["max_pkt"]) for ep in patched_parsed["endpoints"]] == [
        (1, 0x03, 768),
        (1, 0x03, 768),
        (2, 0x82, 64),
        (2, 0x02, 64),
    ]
    return patched_desc, patched_parsed


def check_5_uac_fu_restoration_and_ep0(xcod: bytes, stock_fot: bytes) -> dict:
    stock_desc = _run_get_cfg_descriptor(xcod, cfg_mask=0x06)
    stock_parsed = parse_usb_cfg_descriptor(stock_desc)
    assert len(stock_desc) == 193 and stock_parsed["wTotalLength"] == 193
    assert stock_parsed["ac_header"]["wTotalLength"] == 30
    assert 2 not in stock_parsed["ac_entities"]
    assert stock_parsed["ac_entities"][3]["source_id"] == 1

    patched_xcod = apply_uac_fu_patch(xcod)
    md = Cs(CS_ARCH_RISCV, CS_MODE_RISCV32 | CS_MODE_RISCVC)
    patched_asm = []
    for off, old, new, _desc in UAC_FU_PATCH:
        ins_old = next(md.disasm(old, FLASH + off))
        ins_new = next(md.disasm(new, FLASH + off))
        assert ins_old.size == len(old) and ins_new.size == len(new)
        patched_asm.append((off, old.hex(), new.hex(), f"{ins_old.mnemonic} {ins_old.op_str}", f"{ins_new.mnemonic} {ins_new.op_str}"))
    repacked_poc = fot_tool.repack_fot(stock_fot, patched_xcod)
    assert fot_tool.parse_fot(repacked_poc).xcod == patched_xcod

    patched_desc, patched_parsed = _assert_uac_fu2_descriptor(patched_xcod)
    ep0_res = _verify_uac_ep0_on_xcod(xcod)

    return {
        "stock_desc": stock_desc,
        "patched_desc": patched_desc,
        "patched_asm": patched_asm,
        "stock_desc_len": len(stock_desc),
        "stock_ac_len": stock_parsed["ac_header"]["wTotalLength"],
        "patched_desc_len": len(patched_desc),
        "patched_ac_len": patched_parsed["ac_header"]["wTotalLength"],
        "patch_bytes_changed": sum(sum(a != b for a, b in zip(o, n)) for _, o, n, _ in UAC_FU_PATCH),
        "repacked_poc_sha256": fot_tool.sha256_hex(repacked_poc),
        **ep0_res,
    }
