"""共享常量、路径配置、可选 Unicorn/Capstone 绑定、Bluetrum Mask ROM 桩与 BT 派发模拟。"""
from __future__ import annotations

from pathlib import Path
import struct
import sys

TOOLS_DIR = Path(__file__).resolve().parent.parent
REPO_FIRMWARE_DIR = TOOLS_DIR.parent
DEFAULT_FIRMWARE_DIR = REPO_FIRMWARE_DIR / "assets" / "official"
DEFAULT_PROFILES_DIR = REPO_FIRMWARE_DIR / "patches" / "profiles"

if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import build_patch  # noqa: E402
import manifest_loader  # noqa: E402
from manifest_loader import FOT_BLOCK_SIZE, XCOD_XIP_BASE_VA  # noqa: E402
import mm3a_fot_tool as fot_tool  # noqa: E402

MANIFEST = manifest_loader.load_manifest()
REQUIRED_FOT_FILES = tuple(item.local_file for item in MANIFEST.firmware_versions if item.local_file)

# USB 描述符类型、HID 0x4B / GAIA / ACM8625S / UAC1 协议与硬件边界常量。
USB_DESC_CONFIGURATION = 0x02
USB_DESC_INTERFACE = 0x04
USB_DESC_ENDPOINT = 0x05
USB_DESC_HID = 0x21
USB_DESC_CS_INTERFACE = 0x24
USB_DESC_CS_ENDPOINT = 0x25
HID_REPORT_ID = 0x4B
HID_OP_WRITE = 0x01
HID_OP_READ = 0x80
GAIA_VENDOR_MOONDROP = 0x001D
ACM_INIT_TABLE_PAIRS = 1845
ACM_BIQUAD_Q27_SCALE = float(1 << 27)
UAC_VOL_MIN_Q88 = -11520
UAC_VOL_STEPS = 17

try:
    from capstone import Cs, CS_ARCH_RISCV, CS_MODE_RISCV32, CS_MODE_RISCVC
    from unicorn import (
        Uc,
        UC_ARCH_RISCV,
        UC_HOOK_CODE,
        UC_HOOK_INTR,
        UC_HOOK_MEM_READ,
        UC_HOOK_MEM_WRITE,
        UC_MODE_RISCV32,
    )
    from unicorn.riscv_const import (
        UC_RISCV_REG_A0 as A0,
        UC_RISCV_REG_A1 as A1,
        UC_RISCV_REG_A2 as A2,
        UC_RISCV_REG_A3 as A3,
        UC_RISCV_REG_A4 as A4,
        UC_RISCV_REG_A5 as A5,
        UC_RISCV_REG_PC as PC,
        UC_RISCV_REG_RA as RA,
        UC_RISCV_REG_S0 as S0,
        UC_RISCV_REG_S1 as S1,
        UC_RISCV_REG_S2 as S2,
        UC_RISCV_REG_S3 as S3,
        UC_RISCV_REG_S4 as S4,
        UC_RISCV_REG_S5 as S5,
        UC_RISCV_REG_S6 as S6,
        UC_RISCV_REG_S7 as S7,
        UC_RISCV_REG_S8 as S8,
        UC_RISCV_REG_S9 as S9,
        UC_RISCV_REG_S10 as S10,
        UC_RISCV_REG_S11 as S11,
        UC_RISCV_REG_SP as SP,
        UC_RISCV_REG_T0 as T0,
        UC_RISCV_REG_T1 as T1,
        UC_RISCV_REG_T2 as T2,
        UC_RISCV_REG_T3 as T3,
        UC_RISCV_REG_T4 as T4,
        UC_RISCV_REG_TP as TP,
    )
    _EMU_IMPORT_ERROR: Exception | None = None
except ImportError as exc:
    _EMU_IMPORT_ERROR = exc
    Cs = None  # type: ignore[assignment]
    Uc = None  # type: ignore[assignment]
    A0 = A1 = A2 = A3 = A4 = A5 = PC = RA = 0
    S0 = S1 = S2 = S3 = S4 = S5 = S6 = S7 = S8 = S9 = S10 = S11 = SP = T0 = T1 = T2 = T3 = T4 = TP = 0
    CS_ARCH_RISCV = CS_MODE_RISCV32 = CS_MODE_RISCVC = 0
    UC_ARCH_RISCV = UC_HOOK_CODE = UC_HOOK_INTR = UC_HOOK_MEM_READ = UC_HOOK_MEM_WRITE = UC_MODE_RISCV32 = 0

FLASH = XCOD_XIP_BASE_VA
TP_BASE = 0x84800
STACK_TOP = 0x78000
DONE = FLASH + 0x97F00

# 相对于 tp = 0x84800 的 Bluetrum Mask ROM push/pop millicode 精确寄存器集合（严格对齐实机硅片）。
CALLEE_SAVED = (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11)
S_REGS = (S0, S1, S2, S3, S4, S5, S6, S7, S8, S9, S10, S11)
S_REG_NAMES = tuple(f"s{i}" for i in range(12))
ROM_PUSH_REGS: dict[int, tuple[int, ...]] = {
    0x8488C: (RA,),
    0x84884: (RA, S0),
    0x8487A: (RA, S0, S1),
    0x8486E: (RA, S0, S1, S2),
    0x84860: (RA, S0, S1, S2, S3),
    0x84850: (RA, S0, S1, S2, S3, S4),
    0x8483E: (RA, S0, S1, S2, S3, S4, S5),
    0x8482A: (RA, S0, S1, S2, S3, S4, S5, S6),
    0x84814: (RA, S0, S1, S2, S3, S4, S5, S6, S7),
    0x84812: (RA, S0, S1, S2, S3, S4, S5, S6, S7),
    0x847FC: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8),
    0x847F8: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9, S10),
    0x847E0: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9),
    0x847DC: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9),
    0x847C0: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9, S10),
    0x847A0: CALLEE_SAVED,
}
ROM_POP_REGS: dict[int, tuple[int, ...]] = {
    0x848C2: (RA,),
    0x848BE: (RA, S0),
    0x848BA: (RA, S0, S1),
    0x848B6: (RA, S0, S1, S2),
    0x848B2: (RA, S0, S1, S2, S3),
    0x848AE: (RA, S0, S1, S2, S3, S4),
    0x848AA: (RA, S0, S1, S2, S3, S4, S5),
    0x848A6: (RA, S0, S1, S2, S3, S4, S5, S6),
    0x848A2: (RA, S0, S1, S2, S3, S4, S5, S6, S7),
    0x8489E: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8),
    0x8489A: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9),
    0x84896: (RA, S0, S1, S2, S3, S4, S5, S6, S7, S8, S9, S10),
    0x84892: CALLEE_SAVED,
}
ROM_PUSH = set(ROM_PUSH_REGS.keys())
ROM_POP = set(ROM_POP_REGS.keys())
ROM_STUBS = {
    0x84004,  # printf
    0x84040,  # memset
    0x84044,  # memcpy
    0x84048,  # memcmp
    0x84050,  # strlen
    0x840B4,  # msg_enqueue(msg_id)
    0x840DE,  # bswap16
    0x84270,  # rt_mutex_take (供真实 0x0002AEDC bt_get_status 运行)
    0x84274,  # rt_mutex_release
    0x843D8,  # bt_status_notify (可选)
    0x84B64,  # ble_att_notify
    0x84CD4,  # __truncdfsf2 (IEEE-754 double -> float)
    0x84CD8,  # __extendsfdf2 (IEEE-754 float -> double)
    0x84CDC,  # __clzsi2（前导零计数，供软浮点例程调用）
}
ROM_HOOK_BEGIN = min(ROM_PUSH | ROM_POP | ROM_STUBS)
ROM_HOOK_END = max(ROM_PUSH | ROM_POP | ROM_STUBS)


STOCK_SW_RESET_KICK_BYTES = bytes.fromhex(
    "9307003c98432205333787ca98c398433347c7c298c39843598d88c38280"
)
SW_RESET_KICK_RAM_START = 0x00028874
SW_RESET_KICK_RAM_END = SW_RESET_KICK_RAM_START + len(STOCK_SW_RESET_KICK_BYTES)


def handle_rom_stub(emu: object, u: Uc, addr: int) -> bool:
    """处理 Bluetrum Mask ROM push/pop millicode 与 libc/软浮点桩；命中返回 True。"""
    if addr in ROM_PUSH_REGS:
        regs = ROM_PUSH_REGS[addr]
        emu.frames.append((regs, tuple(u.reg_read(r) for r in regs)))
        u.reg_write(PC, u.reg_read(T0))
        return True
    if addr in ROM_POP_REGS:
        if not emu.frames:
            raise RuntimeError(f"ROM pop {addr:#x} 发生空栈下溢")
        pushed_regs, saved = emu.frames.pop()
        pop_regs = ROM_POP_REGS[addr]
        if len(pop_regs) != len(pushed_regs):
            raise RuntimeError(
                f"ROM push/pop 寄存器数量不匹配：push={len(pushed_regs)}, pop={len(pop_regs)} @ {addr:#x}"
            )
        for reg, val in zip(pop_regs, saved):
            u.reg_write(reg, val)
        emu.ret()
        return True
    if addr == 0x84004:  # ROM 桩：printf
        emu.ret(0)
        return True
    if addr == 0x84040:  # ROM 桩：memset(dst, byte, n)
        dst, ch, n = u.reg_read(A0), u.reg_read(A1) & 0xFF, u.reg_read(A2)
        if n:
            u.mem_write(dst, bytes([ch]) * n)
        emu.ret(dst)
        return True
    if addr == 0x84044:  # ROM 桩：memcpy(dst, src, n)
        dst, src, n = u.reg_read(A0), u.reg_read(A1), u.reg_read(A2)
        if n:
            u.mem_write(dst, bytes(u.mem_read(src, n)))
        emu.ret(dst)
        return True
    if addr == 0x84048:  # ROM 桩：memcmp(a, b, n)
        a, b, n = u.reg_read(A0), u.reg_read(A1), u.reg_read(A2)
        ba, bb = bytes(u.mem_read(a, n)), bytes(u.mem_read(b, n))
        emu.ret(0 if ba == bb else (-1 if ba < bb else 1))
        return True
    if addr == 0x84050:  # ROM 桩：strlen
        s = bytes(u.mem_read(u.reg_read(A0), 256))
        emu.ret(s.index(0))
        return True
    if addr == 0x840B4:  # ROM 桩：msg_enqueue(msg_id)
        emu.messages.append(u.reg_read(A0))
        emu.ret(0)
        return True
    if addr == 0x840DE:  # ROM 桩：bswap16
        v = u.reg_read(A0)
        emu.ret(((v & 0xFF) << 8) | ((v >> 8) & 0xFF))
        return True
    if addr in (0x84270, 0x84274, 0x843D8):  # ROM 桩：rt_mutex_take/release & bt_status_notify
        emu.ret(0)
        return True
    if addr == 0x84B64:  # ROM 桩：ble_att_notify
        data = bytes(u.mem_read(u.reg_read(A2), u.reg_read(A3)))
        emu.ble_notifications.append(data)
        emu.ret(0)
        return True
    if addr == 0x84CD4:  # ROM 桩：__truncdfsf2(a0:a1 -> a0)
        d = struct.unpack("<d", struct.pack("<II", u.reg_read(A0), u.reg_read(A1)))[0]
        emu.ret(struct.unpack("<I", struct.pack("<f", d))[0])
        return True
    if addr == 0x84CD8:  # ROM 桩：__extendsfdf2(a0 -> a0:a1)
        f = struct.unpack("<f", struct.pack("<I", u.reg_read(A0)))[0]
        lo, hi = struct.unpack("<II", struct.pack("<d", f))
        u.reg_write(A1, hi)
        emu.ret(lo)
        return True
    if addr == 0x84CDC:  # ROM 桩：__clzsi2(a0)
        v = u.reg_read(A0) & 0xFFFFFFFF
        emu.ret(32 - v.bit_length())
        return True
    return False


def _attach_real_bt_dispatch(emu: RV32Emulator, state: dict[str, object]) -> None:
    """挂接真实 BT8961B XCOD 蓝牙消息分发表（0x10095388 / 0x100952B4 -> 0x1005B69C/A2 -> 0x10054D30）。

    - 严禁 mock stock_bt_game_get (0x1005E292) 或 stock_bt_latency_get (0x10055106)：二者全程执行真实原厂指令；
    - 严禁再走已废弃的空桩 0x1005E2D4 / 0x1005E2DE（若任何代码误调即断言失败）；
    - 支持 state["bt_delay_polls"] 控制 "bts" 线程抢占延迟（0=立即完成，N>0=第 N 次 mdelay(2) 后完成，<0=模拟 bts 卡死）。
    """
    state.setdefault("bt_delay_polls", 0)
    state.setdefault("pending_bt_msg", None)
    state.setdefault("pending_bt_polls", 0)

    # 非 TWS 单机单连默认态（MM3A 实机 bt_cfg_init 后开机态：0x142A2=0, 0x142A1=0, 0x1429F=0, 0x4003E=1, 0x4131C=6）
    HCI_CTX_ADDR = 0x6C000
    HCI_EVT_NODE_ADDR = 0x6C200
    emu.write_u(0x142A2, 0, 1)
    emu.write_u(0x142A1, 0, 1)       # 实机 MM3A 恒为 0（勘误 E-28：严禁在测试里篡改掩盖 0x1005CCB0 门禁）
    emu.write_u(0x1429F, 0, 1)
    emu.write_u(0x144D8, HCI_CTX_ADDR, 4)
    emu.write_u(HCI_CTX_ADDR + 0x14, HCI_EVT_NODE_ADDR, 4)
    emu.write_u(HCI_CTX_ADDR + 0x6C, 0, 1)
    emu.write_u(HCI_EVT_NODE_ADDR + 0x00, 0, 4)
    emu.write_u(HCI_EVT_NODE_ADDR + 0x04, FLASH + 0x5B20A, 4)
    # 清零 BT 栈 .bss 区 (0x216E0..0x217BF：A2DP 链表头 0x216E8、编解码器状态、max_acl 0x21748、ACL 槽位 0x2174C..0x217A3)
    # 实机冷启由 0x1003115E 自动清零，此处抵消 emulator.py 预加载 xcod[:0x3400] 到 0x20C00 留下的非零字节。
    emu.u.mem_write(0x216E0, b"\x00" * 0xE0)
    emu.write_u(0x4003E, 1, 1)
    emu.write_u(0x17E54, 1, 1)
    emu.write_u(0x21748, 1, 1)
    emu.write_u(0x2176C, 2, 2)       # Classic ACL slot 0 活跃（真实 0x100561C2 计数=1）
    emu.write_u(0x21798, 0, 2)       # Classic ACL slot 1 空闲
    emu.write_u(0x4131C, 6, 1)       # BT_STA_CONNECTED -> 真实 stock_bt_conn_state (0x1005D9BE) 返回 1
    emu.write_u(0x4131D, 2, 1)       # BLE 已连接（测试保活断言）
    emu.write_u(0x41328, 0, 4)
    emu.write_u(0x4134C, 1, 2)       # ACL link 0 active
    emu.write_u(0x4134E, 1, 2)       # ACL link 1 active -> 真实 stock_bt_link_count (0x1005D9D6) 返回 2
    emu.write_u(0x41363, 0, 1)
    emu.write_u(0x41338, 0, 2)
    emu.write_u(0x1CD70, 0, 8)
    emu.write_u(0x21940, 0, 1)
    emu.write_u(0x21B78, 0, 1)
    emu.write_u(0x40ACC, 280, 2)
    emu.write_u(0x41774, 280, 2)
    emu.write_u(0x4135C, 0, 1)
    emu.write_u(0x41740, 0, 2)
    state["hci_ctx_addr"] = HCI_CTX_ADDR

    def _dispatch_real_bt_msg(e: RV32Emulator, msg: int) -> bool:
        ogf = (msg >> 24) & 0xFF
        handler = e.read_u(FLASH + 0x95388 + ogf * 4, 4)
        e.record("bt_real_dispatch", msg, handler)
        e.u.reg_write(A0, msg & 0x00FFFFFF)
        e.u.reg_write(PC, handler)
        return True

    def on_bt_special_table_lookup(e: RV32Emulator, _a: int) -> bool:
        """0x1005BEE0 精确语义：扫描 XCOD 0x100950F0 (25 × 8 B)，规避 0x1005BEF0 单条 Bluetrum 私有变址加载指令。"""
        target = e.u.reg_read(A0) & 0xFFFFFFFF
        base = FLASH + 0x950F0
        for idx in range(0x19):
            key = e.read_u(base + idx * 8, 4)
            if key == target:
                e.ret(e.read_u(base + idx * 8 + 4, 1))
                return True
        e.ret(0xFF)
        return True

    def on_bt_send_msg(e: RV32Emulator, _a: int) -> bool:
        msg = e.u.reg_read(A0) & 0xFFFFFFFF
        e.record("bt_send_msg", msg)
        if (msg >> 16) == 0x0104:
            # 真实 bts 线程处理 0x010400FF (Classic ACL 断连)：清 Classic ACL 槽位 0x2176C/0x21798，绝不动 BLE 0x4131D
            cnt = e.read_u(0x41363, 1)
            if cnt > 0:
                e.write_u(0x41363, cnt - 1, 1)
            e.write_u(0x2176C, 0, 2)
            e.write_u(0x21798, 0, 2)
            e.write_u(0x41338, 0, 2)
            e.write_u(0x1CD70, 0, 8)
            e.record("bt_disconnect_acl", msg)
            events = state.get("events")
            if isinstance(events, list):
                events.append(("bt_disconnect_acl", msg))
            e.ret(0)
            return True
        if (msg >> 16) in (0x0105, 0x0108):
            e.ret(0)
            return True
        # 反假绿（勘误 E-28）：msg == 0x0C 与 0x0102XXXX 严禁提前截桩，一律走真实 RV32IMC 分发链！
        delay = int(state.get("bt_delay_polls", 0))
        if delay == 0:
            return _dispatch_real_bt_msg(e, msg)
        if delay > 0:
            state["pending_bt_msg"] = msg
            state["pending_bt_polls"] = delay
        e.ret(0)
        return True

    def on_rt_thread_mdelay(e: RV32Emulator, _a: int) -> bool:
        ms = e.u.reg_read(A0) & 0xFFFFFFFF
        e.record("rt_thread_mdelay", ms)
        pending = state.get("pending_bt_msg")
        rem = int(state.get("pending_bt_polls", 0))
        if pending is not None and rem > 0:
            rem -= 1
            state["pending_bt_polls"] = rem
            if rem == 0:
                state["pending_bt_msg"] = None
                return _dispatch_real_bt_msg(e, int(pending))
        e.ret(0)
        return True

    def on_dead_game_stub(_e: RV32Emulator, addr: int) -> bool:
        raise AssertionError(f"严禁再调用已失效的空桩蓝牙游戏模式函数：{addr:#x}")

    def on_hfp_msg_0c_trap(_e: RV32Emulator, addr: int) -> bool:
        raise AssertionError(
            f"反假绿阻断（勘误 E-28）：严禁误调 bt_send_msg(0x0C) 落入 HFP 呼叫控制处理函数 {addr:#x}！"
        )

    def on_bb_scan_interval_commit(e: RV32Emulator, _a: int) -> bool:
        """0x10062180 硬件基带扫描间隔 SFR 提交叶子（由 0x1003A52E 写入 0x1CB6C/0x1CB62 后调用）。"""
        e.record("bb_scan_interval", e.read_u(0x1CB6C, 2), e.read_u(0x1CB62, 2))
        e.ret(0)
        return True

    def on_hci_hw_scan_commit(e: RV32Emulator, _a: int) -> bool:
        """0x10048600 硬件 HCI Write_Scan_Enable 提交叶子（由真实 0x100476EC 写完 *(u8*)(hci_ctx+0x6C) 后尾调）。"""
        hci_ctx = e.read_u(0x144D8, 4)
        scan_val = e.read_u(hci_ctx + 0x6C, 1)
        e.record("hci_scan_enable", scan_val)
        events = state.get("events")
        if isinstance(events, list):
            events.append(("hci_scan_enable", scan_val))
        e.ret(0)
        return True

    emu.custom_hooks[FLASH + 0x5BEE0] = on_bt_special_table_lookup
    emu.custom_hooks[FLASH + 0x54C7C] = lambda e, _a: (e.record("bt_a2dp_reconfig", e.u.reg_read(A0)), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x53384] = lambda e, _a: (e.record("bt_dsp_sync", e.u.reg_read(A0)), e.ret(0), True)[2]
    emu.custom_hooks[FLASH + 0x62180] = on_bb_scan_interval_commit
    emu.custom_hooks[FLASH + 0x48600] = on_hci_hw_scan_commit
    emu.custom_hooks[FLASH + 0x2F5B0] = on_bt_send_msg
    emu.custom_hooks[0x00026FE0] = on_rt_thread_mdelay
    emu.custom_hooks[FLASH + 0x5E2D4] = on_dead_game_stub
    emu.custom_hooks[FLASH + 0x5E2DE] = on_dead_game_stub
    emu.custom_hooks[FLASH + 0x5CF2A] = on_hfp_msg_0c_trap
