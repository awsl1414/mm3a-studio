"""Case U-10（Check 8）：跨轨道 NVRAM 降级/回滚至官方 1.2.5 真二进制 + 极点稳定度 + 4,096 点时域冲激 + 三轮 2 MB Flash OTA 硬门禁。"""
from __future__ import annotations

import math
import random
import struct

from .checks_v2_base import _compute_info_checksum
from .emulator import RV32Emulator, create_v2_harness
from .peq18_biquad import (
    _assert_biquad_stable,
    _biquad_max_pole_radius,
    _rbj_biquad_fw_order,
    _simulate_biquad_cascade,
)
from .rom_stubs import (
    A0,
    A1,
    A2,
    A3,
    DEFAULT_PROFILES_DIR,
    DONE,
    FLASH,
    FOT_BLOCK_SIZE,
    HID_OP_WRITE,
    HID_REPORT_ID,
    MANIFEST,
    S0,
    S1,
    build_patch,
    fot_tool,
)

NVRAM_NOR_BASE = 0x1FB000
NVRAM_NOR_SIZE = 0x5000  # 20 KiB = 5 x 4 KiB 扇区 = 80 x 256 B 页块
NVRAM_MAX_PAGES = 10
TIME_DOMAIN_SAMPLES = 4096
EXPECTED_FLAT_BAND_7B = bytes([0x03, 0xE8, 0x10, 0x00, 0x00, 0x00, 0x00])  # Peaking 1000 Hz, Q=1.0, 0 dB


def _attach_real_nor_20k(emu: RV32Emulator, nor_20k: bytearray) -> dict[str, int]:
    """为真实原厂 cm_init / cm_read / cm_write / cm_sync 挂载 20 KiB SPI NOR Flash 介质。

    - 0x841A0: spiflash_read(buf, addr, len)
    - 0x841A4: spiflash_program(buf, addr, len)（严格模拟 NOR 按位与编程，0 不可翻 1）
    - 0x841A8: spiflash_erase(addr)（4 KiB 扇区擦除为 0xFF）
    - 0x84078: crc16(buf, len, seed)
    - 0x84184 / 0x84270 / 0x84274: printf 与临界区锁桩
    """
    assert len(nor_20k) == NVRAM_NOR_SIZE
    stats = {"reads": 0, "programs": 0, "erases": 0}

    for addr in (0x84078, 0x84184, 0x841A0, 0x841A4, 0x841A8, 0x84270, 0x84274):
        emu.u.mem_write(addr, b"\x82\x80")

    def on_spiflash_read(e: RV32Emulator, _a: int) -> bool:
        dst, addr, length = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
        off = addr - NVRAM_NOR_BASE
        assert 0 <= off and off + length <= NVRAM_NOR_SIZE, (
            f"spiflash_read 越界：addr={addr:#x} len={length}"
        )
        e.u.mem_write(dst, bytes(nor_20k[off : off + length]))
        stats["reads"] += 1
        e.ret(0)
        return True

    def on_spiflash_program(e: RV32Emulator, _a: int) -> bool:
        src, addr, length = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2)
        off = addr - NVRAM_NOR_BASE
        assert 0 <= off and off + length <= NVRAM_NOR_SIZE, (
            f"spiflash_program 越界：addr={addr:#x} len={length}"
        )
        data = bytes(e.u.mem_read(src, length))
        for i, b in enumerate(data):
            nor_20k[off + i] &= b
        stats["programs"] += 1
        e.ret(0)
        return True

    def on_spiflash_erase(e: RV32Emulator, _a: int) -> bool:
        addr = e.u.reg_read(A0) & ~0xFFF
        off = addr - NVRAM_NOR_BASE
        assert 0 <= off and off + 0x1000 <= NVRAM_NOR_SIZE, (
            f"spiflash_erase 越界：addr={addr:#x}"
        )
        nor_20k[off : off + 0x1000] = b"\xFF" * 0x1000
        stats["erases"] += 1
        e.ret(0)
        return True

    def on_crc16(e: RV32Emulator, _a: int) -> bool:
        buf, length, seed = e.u.reg_read(A0), e.u.reg_read(A1), e.u.reg_read(A2) & 0xFFFF
        data = bytes(e.u.mem_read(buf, length))
        e.ret(fot_tool.crc16(data, seed))
        return True

    emu.custom_hooks[0x841A0] = on_spiflash_read
    emu.custom_hooks[0x841A4] = on_spiflash_program
    emu.custom_hooks[0x841A8] = on_spiflash_erase
    emu.custom_hooks[0x84078] = on_crc16
    emu.custom_hooks[0x84184] = lambda e, _a: (e.ret(0), True)[1]
    emu.custom_hooks[0x84270] = lambda e, _a: (e.ret(0), True)[1]
    emu.custom_hooks[0x84274] = lambda e, _a: (e.ret(0), True)[1]
    # 确保 Page 0 合法性校验 cm_page_check (0x100245F4) 可读到真实最大音量上限 16
    emu.write_u(0x402A8 + 0x0F, 16, 1)
    # 阻止 0x10024644 初始化空白页时意外依赖硬件随机数外设：给安全种子
    emu.write_u(0x4E4F1, 8, 1)
    return stats


def _init_cm_on_nor_20k(emu: RV32Emulator) -> None:
    """运行真实原厂 cm_init(max_page=10, flash_addr=0x1FB000, size=0x5000) (0x10030946)。"""
    emu.run(
        FLASH + 0x30946,
        stop=DONE,
        args=(NVRAM_MAX_PAGES, NVRAM_NOR_BASE, NVRAM_NOR_SIZE),
        max_insns=2_000_000,
        seed_sentinels=True,
    )
    assert emu.read_u(0x4058A, 1) == NVRAM_MAX_PAGES, "cm_init 后 page_count 必须为 10"


def _extract_18_biquads_from_ipc(ipc_blob: bytes) -> tuple[float, list[tuple[int, int, int, int, int]]]:
    """从 HiFi4 IPC 0xE004 载荷提取 Q9.23 线性 PRE_GAIN 与 18 组 Q5.27 Biquad 系数。"""
    assert len(ipc_blob) == 4 + 18 * 20
    pre_gain_lin = struct.unpack_from("<i", ipc_blob, 0)[0] / float(1 << 23)
    sections = [struct.unpack_from("<5i", ipc_blob, 4 + i * 20) for i in range(18)]
    return pre_gain_lin, sections


def _verify_stock_125_red_probe(xcod_125: bytes) -> dict:
    """红灯基线反证：向未打补丁官方 1.2.5 喂入 1 个 type_internal=0xFF，证明必然产出 [0x7FFFFFFF; 5] 并 5 采样爆轨。"""
    emu = RV32Emulator(xcod_125)
    ipc_captures: list[bytes] = []

    def on_send_ipc(e: RV32Emulator, _a: int) -> bool:
        buf, bands = e.u.reg_read(A0), e.u.reg_read(A1)
        ipc_captures.append(bytes(e.u.mem_read(buf, 4 + bands * 20)))
        e.ret(0)
        return True

    emu.custom_hooks[FLASH + 0x23166] = on_send_ipc
    emu.write_u(0x4E53E, 0, 1)  # 48 kHz
    emu.write_u(0x4E53B, 1, 1)

    # 构造 0x24FF0：段 0 为 Off (0xFF)，其余 7 段平坦 Peaking 1000 Hz Q=1.0 0 dB
    peq_8 = bytearray(b"\x00\x07\x00\x00")
    peq_8 += struct.pack(">HHBh", 1000, 0x1000, 0xFF, 0)
    peq_8 += EXPECTED_FLAT_BAND_7B * 7
    emu.u.mem_write(0x24FF0, bytes(peq_8))

    emu.run(FLASH + 0x26746, stop=DONE, max_insns=8_000_000, seed_sentinels=True)
    assert len(ipc_captures) == 2 and ipc_captures[0] == ipc_captures[1]
    pre_gain_lin, sections = _extract_18_biquads_from_ipc(ipc_captures[0])
    # 0x10026746 槽位顺序：前 10 槽为扩展表，槽 10..17 对应基础段 0..7
    off_words = sections[10]
    assert off_words == (0x7FFFFFFF, 0x7FFFFFFF, 0x7FFFFFFF, 0x7FFFFFFF, 0x7FFFFFFF), (
        f"红灯基线失效：原厂 1.2.5 对 0xFF 预期产出 [0x7FFFFFFF; 5]，实际 {[hex(w & 0xFFFFFFFF) for w in off_words]}"
    )
    pole_r = _biquad_max_pole_radius(off_words)
    assert pole_r > 16.0, f"红灯基线失效：极点模长应 > 16.0，实际 {pole_r:.4f}"

    # 仅输入 -60 dBFS 脉冲（x[0] = 0.001），5 采样内必然冲破 0 dBFS (> 1.0)
    impulse_60 = [10.0 ** (-60.0 / 20.0)] + [0.0] * 15
    y_red = _simulate_biquad_cascade(sections, impulse_60, pre_gain_linear=pre_gain_lin)
    peak_5 = max(abs(v) for v in y_red[:5])
    assert peak_5 > 1.0, f"红灯基线失效：原厂 1.2.5 5 采样内未冲破 0 dBFS，peak_5={peak_5}"

    return {
        "off_words_hex": [hex(w & 0xFFFFFFFF) for w in off_words],
        "pole_radius": round(pole_r, 4),
        "impulse_m60dbfs_peak_5samples": round(peak_5, 4),
    }


def _drive_v2_dirty_nvram_session(
    v2_xcod: bytes,
    stock_xcod: bytes,
    *,
    scenario: str,
    is_lite: bool = False,
) -> tuple[bytearray, int]:
    """在真实 20 KiB SPI NOR Flash 上驱动 v2-full / v2-debug 执行完整用户写入并落盘 cm_sync。"""
    nor_20k = bytearray(b"\xFF" * NVRAM_NOR_SIZE)
    emu, _state = create_v2_harness(v2_xcod)
    # 用真实 20 KiB SPI NOR Flash 引擎取代内存 dict 桩（让真实 cm_init/cm_read/cm_write/cm_sync 执行）
    for key_hook in (FLASH + 0x30868, FLASH + 0x308CA, FLASH + 0x307B8):
        emu.custom_hooks.pop(key_hook, None)
    emu.custom_hooks[FLASH + 0x215C0] = lambda e, _a: (e.ret(0), True)[1]
    _attach_real_nor_20k(emu, nor_20k)
    _init_cm_on_nor_20k(emu)

    emu.write_u(0x4E53E, 0, 1)
    emu.write_u(0x4E53B, 1, 1)
    emu.u.mem_write(0x24FF0, stock_xcod[0x930D0 : 0x930D0 + 60])
    emu.run(FLASH + 0x27642, stop=DONE, seed_sentinels=True)

    def send_hid(pkt: bytes) -> None:
        emu.hid_replies.clear()
        emu.messages.clear()
        emu.u.mem_write(0x64000, pkt.ljust(64, b"\x00"))
        emu.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), max_insns=1_000_000, seed_sentinels=True)

    def send_gaia(pdu: bytes) -> list[bytes]:
        emu.ble_notifications.clear()
        emu.u.mem_write(0x38004, pdu)
        emu.run(FLASH + 0x28176, stop=DONE, args=(0x38004, len(pdu), 1), max_insns=1_000_000, seed_sentinels=True)
        return list(emu.ble_notifications)

    # 1) 写入全量非 PEQ 真实用户偏好（音量/LED/休眠/平衡/单声道/开机配置/游戏模式/LDAC）并落盘
    # vol=62 (62%) -> 回滚安全 key 0x04 = (62*16+50)//100 = 10，key 0xE0 = [62, 62^0xA5]
    emu.write_u(0x402B7, 100, 1)
    if is_lite:
        # v2-lite 无 HID 0x24，走全三档共享 C21 nvram_vol_save (0x100247F8) 落盘双键 0x04/0xE0
        emu.write_u(0x4E4F1, 62, 1)
        emu.run(FLASH + 0x247F8, stop=DONE, max_insns=500_000, seed_sentinels=True)
    else:
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x24, 0x03, 62, 0x00, 0x01]))  # 音量=62, persist=1
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x25, 0x06, 0x01, 180, 12, 34, 56, 0x01]))  # LED CustomRgb
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x2A, 0x03]) + struct.pack("<HB", 600, 0x01))  # 休眠 600s
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x39, 0x02, 0x01, 0x01]))  # auto_sleep=1
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x29, 0x04, 0x03, 0x38, 0x38, 0x01]))  # Optical+mute+ka
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x3D, 0x06, 0x01]) + struct.pack("<HHB", 30, 60, 0x01))  # 平衡
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x3D, 0x02, 0x02, 0x01]))  # 单声道（易失 RAM）
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x3C, 0x03, 0x01, 0x01, 0x01]))  # BT 游戏模式 persist=1
    # 持久化 LDAC_EN = 1 至原厂 Page 0 0xF7
    emu.u.mem_write(0x64200, b"\x01")
    emu.run(FLASH + 0x308CA, stop=DONE, args=(0x64200, 0xF7, 1), max_insns=500_000, seed_sentinels=True)
    emu.run(FLASH + 0x307B8, stop=DONE, max_insns=1_000_000, seed_sentinels=True)

    # 2) 按场景写入含 Off (0xFF) / Nyquist (>=24kHz) / 极端 gain (±32768) 的 PEQ 并落盘
    pregain_60 = -78  # -1.3 dB
    if scenario == "ble_off_mix":
        # 模拟 Studio 内置 <8 段预设 + 工作台旁通：段 0..3 活跃滤波，段 4..7 全 Off (0xFF)，段 8..17 混合 Off
        bands_18 = [
            (20, 0.71, -1.0, 3),    # LowShelf
            (54, 0.71, -2.0, 0),    # Peaking
            (1036, 1.0, 1.5, 0),    # Peaking
            (7455, 0.71, 2.0, 4),   # HighShelf
            (0, 0.0, 0.0, 0xFF),    # Off (freq=0, q=0 极端值)
            (1000, 0.75, 0.0, 0xFF),
            (2500, 1.0, 0.0, 0xFF),
            (8000, 1.0, 0.0, 0xFF),
            (62, 1.5, 3.0, 0),      # R2[0]
            (155, 2.0, -2.5, 0),    # R2[1]
            (0, 0.0, 0.0, 0xFF),    # R2[2] Off
            (1000, 0.75, 0.0, 0xFF),
            (2000, 0.75, 0.0, 0xFF),
            (3500, 1.2, 1.0, 0),
            (5000, 0.75, 0.0, 0xFF),
            (8000, 0.75, 0.0, 0xFF),
            (12000, 0.75, 0.0, 0xFF),
            (16000, 0.75, -1.5, 4),
        ]
        for idx, (freq, q_val, g_db, t_int) in enumerate(bands_18):
            q_raw = 0 if q_val == 0.0 else min(65535, int(round(q_val * 4096.0)))
            b7 = struct.pack(">HHBh", freq, q_raw, t_int, int(round(g_db * 60.0)))
            pdu = bytes([0x00, 0x1D, 0x0A, 0x06, idx, idx]) + struct.pack(">h", pregain_60) + b7
            assert send_gaia(pdu) == [], f"BLE F5 0x0A06 band={idx} 写入失败"
        rsp = send_gaia(bytes([0x00, 0x1D, 0x3E, 0x10]))
        assert rsp == [bytes([0x00, 0x1D, 0x3F, 0x10, 0x01])]
    elif scenario == "nyquist_and_extreme_gain":
        # H-1: 96 kHz 超声频段 (24k/25k/30k/65535 Hz) 与极端 gain (±32768) 经 Page 8 0x800 落盘前必须全部清洗，
        #      防止回滚原厂 48 kHz 1.2.5 产生 |z| > 1 不稳定极点或 a2 = -1.0 临界振荡！
        poison_8 = [
            struct.pack(">HHBh", 24000, 4096, 0, 36),      # 48 kHz Nyquist
            struct.pack(">HHBh", 25000, 4096, 0, 36),      # |z| = 1.065 > 1
            struct.pack(">HHBh", 30000, 4096, 0, 36),      # |z| = 1.427 > 1
            struct.pack(">HHBh", 65535, 4096, 0, 36),      # |z| > 1
            struct.pack(">HHBh", 1000, 4096, 0, -32768),   # a2 = -1.0 临界振荡
            struct.pack(">HHBh", 1000, 4096, 0, 32767),    # 系数饱和溢出
            struct.pack(">HHBh", 0, 4096, 0, 360),         # freq == 0
            struct.pack(">HHBh", 1000, 4096, 0xFF, 0),     # Off (E-20)
        ]
        ram_buf = bytes([0x00, 0x07]) + struct.pack(">h", pregain_60) + b"".join(poison_8)
        emu.write_u(0x4E4F4, 0x3F, 1)  # EQ_ACTIVE = Custom PEQ
        emu.u.mem_write(0x24FF0, ram_buf)
        # 触发 USB HID 0x01 -> msg 0x794 落盘（全三档共用，保留 RAM 0x24FF0 本体供 96 kHz 实播）
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x01, 0x00]))
        assert emu.read_u(0x2BBF0, 1) == 1
        emu.u.reg_write(S1, 0x4E4EC)
        emu.run(FLASH + 0x1E1E2, stop=FLASH + 0x1DF5C, max_insns=1_000_000)
        assert emu.read_u(0x2BBF0, 1) == 0
        # 确认 RAM 0x24FF0 未被改写（保留 96 kHz 实播槽位）
        assert bytes(emu.u.mem_read(0x24FF4, 56)) == b"".join(poison_8)
    elif scenario == "lite_ble_f5_poison":
        # H-2: v2-lite 未挂钩 0x10027FDC，BLE F5 0x0A06 直调 stock_peq_cm_save (0x10026996 -> hook 0x100269A2)
        poison_8 = [
            struct.pack(">HHBh", 1000, 4096, 0xFF, 0),     # Off (E-20)
            struct.pack(">HHBh", 0, 4096, 0, 360),         # freq == 0
            struct.pack(">HHBh", 1000, 0, 0, 360),         # q == 0
            struct.pack(">HHBh", 25000, 4096, 0, 36),      # > 24 kHz Nyquist (H-1)
            struct.pack(">HHBh", 30000, 4096, 0, 36),      # > 24 kHz Nyquist (H-1)
            struct.pack(">HHBh", 1000, 4096, 0, -32768),   # extreme gain (H-1)
            struct.pack(">HHBh", 1000, 4096, 0, 32767),    # extreme gain (H-1)
            struct.pack(">HHBh", 1036, 4096, 0, 90),       # 合法 Peaking
        ]
        emu.write_u(0x4E4F4, 0x3F, 1)  # 用户先启用 Custom PEQ (0x3F)
        emu.run(FLASH + 0x308CA, stop=DONE, args=(0x4E4F4, 0xF3, 1), max_insns=500_000, seed_sentinels=True)
        pdu = bytes([0x00, 0x1D, 0x0A, 0x06, 0, 7]) + struct.pack(">h", pregain_60) + b"".join(poison_8)
        send_gaia(pdu)
    elif scenario == "usb_community_with_off":
        # 复现社区 8 段调音（"中低频修正 清透向调音"）且用户在工作台关闭段 2 与段 7 (Off) + PRE_GAIN=-1.3 dB
        community_8 = [
            (20, 0.71, -1.0, 2),    # HID Peaking=2
            (54, 0.71, -2.0, 2),
            (144, 0.71, -1.4, 0),   # HID Off=0 -> 固件内写 0xFF
            (386, 0.71, -0.4, 2),
            (1036, 0.71, 0.5, 2),
            (2779, 0.71, 1.0, 2),
            (7455, 0.71, 0.5, 2),
            (20000, 0.71, 0.0, 0),  # HID Off=0 -> 固件内写 0xFF
        ]
        for idx, (freq, q_val, g_db, f_hid) in enumerate(community_8):
            pkt = (
                bytes([HID_REPORT_ID, HID_OP_WRITE, 0x09, 0x0B, 0x00, idx, 0x00, 0x00])
                + struct.pack("<HhhB", freq, int(round(q_val * 256.0)), int(round(g_db * 256.0)), f_hid)
            )
            send_hid(pkt)
        # HID 0x23 PRE_GAIN = -1.3 dB (Q8.8 = -333)
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x23, 0x02]) + struct.pack("<h", -333))
        # HID 0x01 显式刷盘 -> 触发 msg 0x794 -> v2_msg794_guard -> v2_peq_save_all_sync / stock_peq_cm_save
        send_hid(bytes([HID_REPORT_ID, HID_OP_WRITE, 0x01, 0x00]))
        assert emu.read_u(0x2BBF0, 1) == 1
        emu.u.reg_write(S1, 0x4E4EC)
        emu.run(FLASH + 0x1E1E2, stop=FLASH + 0x1DF5C, max_insns=1_000_000)
        assert emu.read_u(0x2BBF0, 1) == 0
    else:
        raise ValueError(f"未知降级场景：{scenario}")
    _ = is_lite

    return nor_20k, emu.abi_checked_calls


def _verify_cold_boot_on_target(
    target_xcod: bytes,
    dirty_nor_20k: bytearray,
    *,
    label: str,
) -> dict:
    """将 20 KiB 脏 NVRAM 镜像直接挂载进目标固件（官方 1.2.5 或 v2-lite）执行冷启 + 48k/96k 极点与 4,096 点时域门禁。"""
    nor_copy = bytearray(dirty_nor_20k)
    emu = RV32Emulator(target_xcod)
    ipc_captures: list[bytes] = []

    def on_send_ipc(e: RV32Emulator, _a: int) -> bool:
        buf, bands = e.u.reg_read(A0), e.u.reg_read(A1)
        ipc_captures.append(bytes(e.u.mem_read(buf, 4 + bands * 20)))
        e.ret(0)
        return True

    emu.custom_hooks[FLASH + 0x23166] = on_send_ipc
    _attach_real_nor_20k(emu, nor_copy)
    _init_cm_on_nor_20k(emu)

    # 1) 经真实 cm_read 直接读回 Page 8 0x800 (60 B) 与 Page 0 0xF3 (1 B)
    emu.run(FLASH + 0x30868, stop=DONE, args=(0x64300, 0x800, 60), max_insns=500_000, seed_sentinels=True)
    page8_800 = bytes(emu.u.mem_read(0x64300, 60))
    assert page8_800[:2] == b"\x00\x07", f"[{label}] Page 8 0x800 头字节异常：{page8_800[:2].hex()}"
    for k in range(8):
        b = page8_800[4 + k * 7 : 4 + (k + 1) * 7]
        freq, q_raw, t_int, _gain = struct.unpack(">HHBh", b)
        assert t_int != 0xFF and 0 <= t_int <= 4, (
            f"[{label}] Page 8 0x800 段 {k} 残留非法滤波类型 {t_int:#x}：{b.hex()}"
        )
        assert freq > 0 and q_raw > 0, f"[{label}] Page 8 0x800 段 {k} 残留零频/零Q：{b.hex()}"

    emu.run(FLASH + 0x30868, stop=DONE, args=(0x64340, 0xF3, 1), max_insns=500_000, seed_sentinels=True)
    eq_active_nv = emu.read_u(0x64340, 1)
    assert eq_active_nv == 0x3F, f"[{label}] Page 0 0xF3 应为 0x3F，实际 {eq_active_nv:#x}"

    # 校验原厂共享 Page 0 键（0x04 主音量=10, 0xF7 LDAC_EN=1）在降级冷启后 100% 零污染完好读回
    emu.run(FLASH + 0x30868, stop=DONE, args=(0x64344, 0x04, 1), max_insns=500_000, seed_sentinels=True)
    emu.run(FLASH + 0x30868, stop=DONE, args=(0x64348, 0xF7, 1), max_insns=500_000, seed_sentinels=True)
    assert emu.read_u(0x64344, 1) == 10, f"[{label}] Page 0 0x04 主音量应为 10，实际 {emu.read_u(0x64344, 1)}"
    assert emu.read_u(0x64348, 1) == 1, f"[{label}] Page 0 0xF7 LDAC_EN 应为 1，实际 {emu.read_u(0x64348, 1)}"

    # 2) 清零 RAM 0x24FF0 后执行真实冷启 boot_peq_load (0x10027642)
    emu.u.mem_write(0x24FF0, b"\x00" * 60)
    emu.write_u(0x4E4F4, eq_active_nv, 1)
    emu.write_u(0x4E53B, 1, 1)
    emu.run(FLASH + 0x27642, stop=DONE, max_insns=1_000_000, seed_sentinels=True)
    assert bytes(emu.u.mem_read(0x24FF0, 60)) == page8_800, f"[{label}] boot_peq_load 未精确恢复 0x800"

    # 构造确定性 4,096 采样点激励：-60 dBFS 单位脉冲 + -40 dBFS 伪随机白噪
    impulse_4096 = [10.0 ** (-60.0 / 20.0)] + [0.0] * (TIME_DOMAIN_SAMPLES - 1)
    rng = random.Random(0x4D4D3341)
    noise_amp = 10.0 ** (-40.0 / 20.0)
    noise_4096 = [rng.uniform(-noise_amp, noise_amp) for _ in range(TIME_DOMAIN_SAMPLES)]

    max_pole_seen = 0.0
    max_peak_seen = 0.0
    for sr_code, sr_hz in ((0, 48000), (10, 96000)):
        emu.write_u(0x4E53E, sr_code, 1)
        ipc_captures.clear()
        emu.run(FLASH + 0x26746, stop=DONE, max_insns=8_000_000, seed_sentinels=True)
        assert len(ipc_captures) == 2 and ipc_captures[0] == ipc_captures[1]
        pre_gain_lin, sections = _extract_18_biquads_from_ipc(ipc_captures[0])
        assert 0.0 < pre_gain_lin <= 1.001, f"[{label}@{sr_hz}] 异常 PRE_GAIN={pre_gain_lin}"

        for s_idx, fw_w in enumerate(sections):
            r = _assert_biquad_stable(fw_w, f"{label}@{sr_hz}/slot={s_idx}", max_pole_radius=0.9999)
            max_pole_seen = max(max_pole_seen, r)

        y_imp = _simulate_biquad_cascade(sections, impulse_4096, pre_gain_linear=pre_gain_lin)
        y_nse = _simulate_biquad_cascade(sections, noise_4096, pre_gain_linear=pre_gain_lin)
        assert all(math.isfinite(v) for v in y_imp) and all(math.isfinite(v) for v in y_nse)
        peak_imp = max(abs(v) for v in y_imp)
        peak_nse = max(abs(v) for v in y_nse)
        tail_imp = max(abs(v) for v in y_imp[-256:])
        assert peak_imp < 1.0, f"[{label}@{sr_hz}] 脉冲响应峰值越界：{peak_imp}"
        assert peak_nse < 1.0, f"[{label}@{sr_hz}] 白噪响应峰值越界：{peak_nse}"
        assert tail_imp < 1e-3, f"[{label}@{sr_hz}] 脉冲尾部未衰减（疑似 DC 锁死）：{tail_imp}"
        max_peak_seen = max(max_peak_seen, peak_imp, peak_nse)

    return {
        "max_pole_radius": round(max_pole_seen, 6),
        "max_time_domain_peak": round(max_peak_seen, 6),
        "abi_checked_calls": emu.abi_checked_calls,
    }


def _verify_v2_lite_biquad_safe_guard(lite_xcod: bytes) -> dict:
    """验证 v2-lite 即使被外部直接向 RAM 注入 0xFF/freq=0/q=0/freq>=Fs/2，仍 100% 输出单位传递。"""
    emu = RV32Emulator(lite_xcod)
    ipc_captures: list[bytes] = []

    def on_send_ipc(e: RV32Emulator, _a: int) -> bool:
        buf, bands = e.u.reg_read(A0), e.u.reg_read(A1)
        ipc_captures.append(bytes(e.u.mem_read(buf, 4 + bands * 20)))
        e.ret(0)
        return True

    emu.custom_hooks[FLASH + 0x23166] = on_send_ipc
    emu.write_u(0x4E53B, 1, 1)

    # 1) 48 kHz：8 段全部注入非法/极端故障值，必须全部兜底为 [0x08000000, 0, 0, 0, 0]
    emu.write_u(0x4E53E, 0, 1)
    malicious_8 = [
        (1000, 0x1000, 0xFF, 0),    # Off (0xFF)
        (0, 0, 0xFF, 0),            # Off + freq=0 + q=0
        (1000, 0x1000, 5, 360),     # 非法 type=5
        (0, 0x1000, 0, 360),        # Peaking freq=0
        (1000, 0, 0, 360),          # Peaking q=0
        (1000, 0, 2, 0),            # HighPass q=0
        (24000, 0x1000, 0, 360),    # 48 kHz Nyquist (f_norm == 0.5)
        (30000, 0x1000, 0, 360),    # > Nyquist
    ]
    peq_buf = b"\x00\x07\x00\x00" + b"".join(struct.pack(">HHBh", f, q, t, g) for f, q, t, g in malicious_8)
    emu.u.mem_write(0x24FF0, peq_buf)
    ipc_captures.clear()
    emu.run(FLASH + 0x26746, stop=DONE, max_insns=8_000_000, seed_sentinels=True)
    assert len(ipc_captures) == 2 and ipc_captures[0] == ipc_captures[1]
    pre_lin, sections_48k = _extract_18_biquads_from_ipc(ipc_captures[0])
    for k in range(8):
        assert sections_48k[10 + k] == (0x08000000, 0, 0, 0, 0), (
            f"v2-lite @ 48kHz 槽 {k} 未被 v2_peq_biquad_safe 兜底：{sections_48k[10 + k]}"
        )
    # 4,096 点时域脉冲验证（全单位传递，输出峰值 == 输入脉冲）
    imp_60 = [10.0 ** (-60.0 / 20.0)] + [0.0] * (TIME_DOMAIN_SAMPLES - 1)
    y_lite = _simulate_biquad_cascade(sections_48k, imp_60, pre_gain_linear=pre_lin)
    assert abs(y_lite[0] - imp_60[0]) < 1e-5 and max(abs(v) for v in y_lite[1:]) < 1e-5

    # 2) 96 kHz：24 kHz 合法 (< 48 kHz) 正常算 RBJ 且稳定，48 kHz (Nyquist) 兜底单位传递
    emu.write_u(0x4E53E, 10, 1)
    peq_96 = (
        b"\x00\x07\x00\x00"
        + struct.pack(">HHBh", 24000, 0x1000, 0, 360)
        + struct.pack(">HHBh", 48000, 0x1000, 0, 360)
        + EXPECTED_FLAT_BAND_7B * 6
    )
    emu.u.mem_write(0x24FF0, peq_96)
    ipc_captures.clear()
    emu.run(FLASH + 0x26746, stop=DONE, max_insns=8_000_000, seed_sentinels=True)
    _, sections_96k = _extract_18_biquads_from_ipc(ipc_captures[0])
    _assert_biquad_stable(sections_96k[10], "v2-lite@96k/24kHz", max_pole_radius=0.9999)
    ref_24k = _rbj_biquad_fw_order(24000.0, 1.0, 6.0, 0, 96000.0)
    assert max(abs(w / float(1 << 27) - r) for w, r in zip(sections_96k[10], ref_24k)) < 2e-4
    assert sections_96k[11] == (0x08000000, 0, 0, 0, 0)

    return {
        "malicious_cases_blocked_48k": len(malicious_8),
        "nyquist_96k_guarded": True,
        "abi_checked_calls": emu.abi_checked_calls,
    }


def _verify_three_round_ota_2mb_flash(
    stock_125_raw: bytes,
    v2_full_raw: bytes,
    nvram_20k_snapshot: bytes,
) -> dict:
    """三轮 2 MB SPI NOR Flash 完整 OTA 仿真（1.2.5 -> v2-full -> 1.2.5 -> 1.2.5，5,022 块）。"""
    total_blocks = len(stock_125_raw) // FOT_BLOCK_SIZE
    assert total_blocks == 1674 and len(v2_full_raw) == len(stock_125_raw)
    assert len(nvram_20k_snapshot) == NVRAM_NOR_SIZE

    unique_mac_6b = bytes([0x11, 0x22, 0x33, 0x44, 0x55, 0x66])
    unique_rf_cal_22b = bytes(range(0xA1, 0xA1 + 22))
    nor_2mb = bytearray(b"\xFF" * 0x200000)

    # 预置 Slot 0 (0x0000) 官方 1.2.5 boot_page、体部 (0x2000..0xD1FFF) 及末尾 20 KiB 脏 NVRAM
    init_boot = bytearray(stock_125_raw[fot_tool.BOOT_OFFSET : fot_tool.BOOT_OFFSET + fot_tool.BOOT_SIZE])
    init_boot[0x152:0x158] = unique_mac_6b
    init_boot[0x227:0x23D] = unique_rf_cal_22b
    init_boot[0x10F] = _compute_info_checksum(init_boot)
    nor_2mb[0x0000:0x1000] = init_boot
    nor_2mb[0x2000 : 0x2000 + 0xD0000] = stock_125_raw[0x200:0xD0200]
    nor_2mb[NVRAM_NOR_BASE : NVRAM_NOR_BASE + NVRAM_NOR_SIZE] = nvram_20k_snapshot

    active_slot = 0
    slot_history = [active_slot]
    rounds = [
        ("R1:1.2.5->v2-full", v2_full_raw),
        ("R2:v2-full->1.2.5", stock_125_raw),
        ("R3:1.2.5->1.2.5", stock_125_raw),
    ]

    for round_name, target_fot in rounds:
        target_img = fot_tool.parse_fot(target_fot)
        assert target_img.rom_product_id == MANIFEST.rom_product_id

        erases = 0
        programs = 0
        staged_boot = bytearray(fot_tool.BOOT_SIZE)
        for blk_idx in range(total_blocks):
            blk_seq = (blk_idx + 2) & 0xFF
            blk = target_fot[blk_idx * FOT_BLOCK_SIZE : (blk_idx + 1) * FOT_BLOCK_SIZE]
            if blk_idx == total_blocks - 1:
                assert blk_seq == 0x8B, f"[{round_name}] 终块序号异常：{blk_seq:#x}"
            if 1 <= blk_idx <= 1664:
                nor_off = 0x2000 + (blk_idx - 1) * FOT_BLOCK_SIZE
                if nor_off % 0x1000 == 0:
                    nor_2mb[nor_off : nor_off + 0x1000] = b"\xFF" * 0x1000
                    erases += 1
                nor_2mb[nor_off : nor_off + 512] = blk
                programs += 2
            elif 1666 <= blk_idx <= 1673:
                boot_off = (blk_idx - 1666) * FOT_BLOCK_SIZE
                staged_boot[boot_off : boot_off + FOT_BLOCK_SIZE] = blk

        assert erases == 208 and programs == 3328
        # 校验 XCOD + XRES 读回 CRC-16 与目标头 0x3C 完全一致
        expected_body_crc = struct.unpack_from("<H", target_fot, 0x3C)[0]
        actual_body_crc = fot_tool.crc16(nor_2mb[0x2000 : 0x2000 + 0xD0000])
        assert actual_body_crc == expected_body_crc, (
            f"[{round_name}] XCOD+XRES CRC-16 不匹配：{actual_body_crc:#06x} != {expected_body_crc:#06x}"
        )

        # 双槽 boot_page 切换 + 保留 MAC/RF 校准 + INFO+0x0F 校验和 + 擦除旧槽
        old_base = active_slot * 0x1000
        new_slot = active_slot ^ 1
        new_base = new_slot * 0x1000
        nor_2mb[new_base : new_base + 0x1000] = b"\xFF" * 0x1000
        staged_boot[0x152:0x158] = nor_2mb[old_base + 0x152 : old_base + 0x158]
        staged_boot[0x227:0x23D] = nor_2mb[old_base + 0x227 : old_base + 0x23D]
        staged_boot[0x10F] = _compute_info_checksum(staged_boot)
        nor_2mb[new_base : new_base + 0x1000] = staged_boot
        nor_2mb[old_base : old_base + 0x1000] = b"\xFF" * 0x1000
        active_slot = new_slot
        slot_history.append(active_slot)

        live_boot = bytes(nor_2mb[new_base : new_base + 0x1000])
        assert live_boot[0x152:0x158] == unique_mac_6b, f"[{round_name}] MAC 丢失"
        assert live_boot[0x227:0x23D] == unique_rf_cal_22b, f"[{round_name}] RF 校准丢失"
        assert live_boot[0x10F] == _compute_info_checksum(live_boot), f"[{round_name}] INFO 校验和异常"
        assert bytes(nor_2mb[old_base : old_base + 0x1000]) == b"\xFF" * 0x1000, f"[{round_name}] 旧槽未擦除"
        assert bytes(nor_2mb[NVRAM_NOR_BASE : NVRAM_NOR_BASE + NVRAM_NOR_SIZE]) == nvram_20k_snapshot, (
            f"[{round_name}] OTA 意外修改了 20 KiB NVRAM 分区"
        )

    assert slot_history == [0, 1, 0, 1], f"三轮 OTA 槽位序列异常：{slot_history}"
    return {
        "rounds": 3,
        "total_blocks": total_blocks * 3,
        "slot_sequence": slot_history,
        "mac_and_rf_cal_preserved": True,
        "nvram_20k_untouched": True,
    }


def _verify_fine_vol_rollback_safety(v2_xcod: bytes, stock_125_xcod: bytes) -> dict:
    """原厂 1.2.5 主音量回滚安全硬门禁（防 100% 满音爆轰 + cm_page_check 零抹页 + 首次升级 8->50）。"""
    # 0) 负例红灯证明：若 key 0x04 误写 > 16 (如 35)，原厂 1.2.5 0x10024888..0x100248AA 会重置为 xcfg_default_vol=16 (100% 满音爆轰!)
    nor_red = bytearray(b"\xFF" * NVRAM_NOR_SIZE)
    emu_red = RV32Emulator(stock_125_xcod)
    _attach_real_nor_20k(emu_red, nor_red)
    _init_cm_on_nor_20k(emu_red)
    emu_red.write_u(0x64200, 35, 1)
    emu_red.run(FLASH + 0x308CA, stop=DONE, args=(0x64200, 0x04, 1), max_insns=500_000)
    emu_red.write_u(0x402B7, 16, 1)  # VOL_MAX = 16
    emu_red.write_u(0x402B8, 16, 1)  # xcfg_default_vol = 16 (100% MAX BLAST!)
    emu_red.write_u(0x402B9, 5, 1)   # xcfg_min_vol = 5
    emu_red.u.reg_write(S0, 0x4E4EC)
    emu_red.u.reg_write(S1, 0x402A8)
    emu_red.run(FLASH + 0x24888, stop=FLASH + 0x248AA, max_insns=500_000)
    assert emu_red.read_u(0x4E4F1) == 16, (
        f"红灯反证失效：原厂 1.2.5 读 key 0x04=35 应爆轰至 16，实际 {emu_red.read_u(0x4E4F1)}"
    )

    # 1) 正例矩阵：v2 持久化 vol ∈ {35, 50, 100} -> 校验 NOR Page 0 key 0x04 ∈ {6, 8, 16} (<=16)
    #    随后直接引导未打补丁原厂 1.2.5 执行真 cm_init (含 cm_page_check) + 0x10024888..0x100248AA，
    #    证明原厂精准停在安全缩放响度 {6, 8, 16}，绝不爆轰 16！
    rollback_pairs: list[tuple[int, int]] = []
    for fine_v, exp_v16 in ((35, 6), (50, 8), (100, 16)):
        nor_20k = bytearray(b"\xFF" * NVRAM_NOR_SIZE)
        emu_v2, _ = create_v2_harness(v2_xcod)
        for key_hook in (FLASH + 0x30868, FLASH + 0x308CA, FLASH + 0x307B8):
            emu_v2.custom_hooks.pop(key_hook, None)
        _attach_real_nor_20k(emu_v2, nor_20k)
        emu_v2.write_u(0x402B7, 100, 1)
        _init_cm_on_nor_20k(emu_v2)

        pkt = bytes([HID_REPORT_ID, HID_OP_WRITE, 0x24, 0x03, fine_v, 0xFF, 0x01]).ljust(64, b"\x00")
        emu_v2.u.mem_write(0x64000, pkt)
        emu_v2.run(FLASH + 0x0C048, stop=DONE, args=(0x64000, 64), max_insns=1_000_000, seed_sentinels=True)

        # 直接以未打补丁官方 1.2.5 挂载该 20 KiB NOR Flash 执行冷启
        emu_stk = RV32Emulator(stock_125_xcod)
        _attach_real_nor_20k(emu_stk, bytearray(nor_20k))
        emu_stk.write_u(0x402B7, 16, 1)  # 原厂 VOL_MAX = 16
        emu_stk.write_u(0x402B8, 16, 1)  # xcfg_default_vol = 16
        emu_stk.write_u(0x402B9, 5, 1)   # xcfg_min_vol = 5
        _init_cm_on_nor_20k(emu_stk)     # 触发真实 cm_page_check (0x100245F4)

        emu_stk.run(FLASH + 0x30868, stop=DONE, args=(0x64344, 0x04, 1), max_insns=500_000)
        got_k04 = emu_stk.read_u(0x64344, 1)
        assert got_k04 == exp_v16 and got_k04 <= 16, (
            f"v2 vol={fine_v} -> key 0x04={got_k04} != {exp_v16}"
        )
        emu_stk.run(FLASH + 0x30868, stop=DONE, args=(0x64348, 0xE0, 2), max_insns=500_000)
        assert bytes(emu_stk.u.mem_read(0x64348, 2)) == bytes([fine_v, fine_v ^ 0xA5])

        emu_stk.write_u(0x4E4F1, 0, 1)
        emu_stk.u.reg_write(S0, 0x4E4EC)
        emu_stk.u.reg_write(S1, 0x402A8)
        emu_stk.run(FLASH + 0x24888, stop=FLASH + 0x248AA, max_insns=500_000)
        stock_boot_vol = emu_stk.read_u(0x4E4F1)
        assert stock_boot_vol == exp_v16, (
            f"原厂 1.2.5 回滚冷启音量异常（v2={fine_v}）：实际 {stock_boot_vol} != 预期 {exp_v16}"
        )
        rollback_pairs.append((fine_v, stock_boot_vol))

    # 2) 原厂 1.2.5 (key 0x04 = 8, 0xE0 空白) 首次升级冷启 v2 -> 自动无损恢复为 50 且零写盘
    nor_upg = bytearray(b"\xFF" * NVRAM_NOR_SIZE)
    emu_orig = RV32Emulator(stock_125_xcod)
    _attach_real_nor_20k(emu_orig, nor_upg)
    _init_cm_on_nor_20k(emu_orig)
    emu_orig.write_u(0x64200, 8, 1)
    emu_orig.run(FLASH + 0x308CA, stop=DONE, args=(0x64200, 0x04, 1), max_insns=500_000)
    emu_orig.run(FLASH + 0x307B8, stop=DONE, max_insns=1_000_000)

    emu_up = RV32Emulator(v2_xcod)
    nor_up_copy = bytearray(nor_upg)
    nor_stats = _attach_real_nor_20k(emu_up, nor_up_copy)
    emu_up.write_u(0x402B7, 100, 1)
    emu_up.write_u(0x402B8, 16, 1)
    emu_up.write_u(0x402B9, 5, 1)
    _init_cm_on_nor_20k(emu_up)
    nor_stats["programs"] = 0
    nor_stats["erases"] = 0
    emu_up.u.reg_write(S0, 0x4E4EC)
    emu_up.u.reg_write(S1, 0x402A8)
    emu_up.run(FLASH + 0x24888, stop=FLASH + 0x248AA, max_insns=500_000)
    assert emu_up.read_u(0x4E4F1) == 8
    emu_up.u.reg_write(S1, 0x4E4EC)
    emu_up.run(FLASH + 0x24E34, stop=FLASH + 0x24E38, max_insns=1_000_000, check_callee_saved=True)
    assert emu_up.read_u(0x4E4F1) == 50, f"首次升级应将 8 换算为 50，实际 {emu_up.read_u(0x4E4F1)}"
    assert emu_up.read_i16(0x6200A) == -6400
    assert nor_stats["programs"] == 0 and nor_stats["erases"] == 0, "冷启升级不得触发 NOR 擦写"

    return {
        "red_probe_stock_blast_vol": 16,
        "rollback_pairs": rollback_pairs,
        "first_upgrade_8_to_50": True,
    }


def check_8_u10_downgrade_safety(xcod_125: bytes, fot_125: bytes) -> dict:
    """Case U-10（Check 8）：红灯反证 + 跨轨道 20 KiB NOR 降级极点/4,096 点时域冲激 + v2-lite 护栏 + 三轮 2 MB OTA。"""
    # 1) 红灯验证基线断言（确保检测探针 100% 敏锐，绝非假绿灯）
    red_probe = _verify_stock_125_red_probe(xcod_125)

    # 构建三档最新补丁镜像
    built_raw: dict[str, bytes] = {}
    built_xcod: dict[str, bytes] = {}
    for pname in ("v2-lite", "v2-full", "v2-debug"):
        prof = build_patch.load_profile(DEFAULT_PROFILES_DIR / f"{pname}.toml", MANIFEST)
        patched_bytes, _audit = build_patch.build_patched_fot(prof, fot_125, MANIFEST)
        built_raw[pname] = patched_bytes
        built_xcod[pname] = fot_tool.parse_fot(patched_bytes).xcod

    # 2) 全三档降级 20 KiB NOR Flash 实跑矩阵（含 H-1 Nyquist/极端 gain 与 H-2 v2-lite 路径）
    matrix_results: dict[str, dict] = {}
    max_pole_all = 0.0
    max_peak_all = 0.0
    total_abi = 0
    saved_nor_for_ota: bytes | None = None

    profile_scenarios: list[tuple[str, tuple[str, ...]]] = [
        ("v2-lite", ("usb_community_with_off", "lite_ble_f5_poison", "nyquist_and_extreme_gain")),
        ("v2-full", ("ble_off_mix", "usb_community_with_off", "nyquist_and_extreme_gain")),
        ("v2-debug", ("ble_off_mix", "usb_community_with_off", "nyquist_and_extreme_gain")),
    ]
    for src_profile, scenarios in profile_scenarios:
        for scenario in scenarios:
            dirty_nor, abi_src = _drive_v2_dirty_nvram_session(
                built_xcod[src_profile], xcod_125, scenario=scenario, is_lite=(src_profile == "v2-lite")
            )
            total_abi += abi_src
            if saved_nor_for_ota is None and src_profile == "v2-full":
                saved_nor_for_ota = bytes(dirty_nor)
            for dst_name, dst_xcod in (("stock-1.2.5", xcod_125), ("v2-lite", built_xcod["v2-lite"])):
                key = f"{src_profile}:{scenario}->{dst_name}"
                res = _verify_cold_boot_on_target(dst_xcod, dirty_nor, label=key)
                matrix_results[key] = res
                max_pole_all = max(max_pole_all, res["max_pole_radius"])
                max_peak_all = max(max_peak_all, res["max_time_domain_peak"])
                total_abi += res["abi_checked_calls"]

    # 3) v2-lite 独立直接注入恶意 RAM 兜底验证
    lite_guard = _verify_v2_lite_biquad_safe_guard(built_xcod["v2-lite"])
    total_abi += lite_guard["abi_checked_calls"]

    # 4) 0..100 精细主音量回滚至原厂 1.2.5 安全门禁（防 100% 满音爆轰 + 首次升级 8->50）
    fine_vol_rollback = _verify_fine_vol_rollback_safety(built_xcod["v2-full"], xcod_125)

    # 5) 三轮 2 MB Flash OTA 完整仿真（1.2.5 -> v2-full -> 1.2.5 -> 1.2.5）
    assert saved_nor_for_ota is not None
    ota_3round = _verify_three_round_ota_2mb_flash(fot_125, built_raw["v2-full"], saved_nor_for_ota)

    return {
        "red_probe_stock_125": red_probe,
        "downgrade_matrix_cases": len(matrix_results),
        "max_pole_radius": round(max_pole_all, 6),
        "max_time_domain_peak": round(max_peak_all, 6),
        "time_domain_samples": TIME_DOMAIN_SAMPLES,
        "v2_lite_guard": lite_guard,
        "fine_vol_rollback": fine_vol_rollback,
        "ota_3round": ota_3round,
        "abi_checked_calls": total_abi,
    }
