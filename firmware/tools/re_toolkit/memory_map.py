"""BT8961B (MOONDROP MM3A 1.2.5) 权威内存映射、符号种子解析与指纹校验。"""
from __future__ import annotations

from dataclasses import dataclass
import hashlib
from pathlib import Path
import re
import sys

TOOLS_DIR = Path(__file__).resolve().parent.parent
REPO_ROOT = TOOLS_DIR.parent.parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import manifest_loader  # noqa: E402
from manifest_loader import FirmwareManifest, XCOD_PAYLOAD_SIZE, XCOD_XIP_BASE_VA  # noqa: E402

DEFAULT_LD_SYMBOLS_PATH = REPO_ROOT / "firmware" / "patches" / "ld" / "stock_125_symbols.ld"
GHIDRA_SCRIPTS_DIR = TOOLS_DIR / "ghidra_scripts"

# 与 build_patch.py / unicorn_verify/emulator.py 严格一致的 BT8961B 重定位边界
RAM_LOW_INIT_VA = 0x00014C00
RAM_DATA_VA = 0x00016000
RAM_DATA_XCOD_OFFSET = 0x001400
RAM_DATA_SIZE = 0x002000
RAM_RELOC_VA = 0x00024000
RAM_RELOC_XCOD_OFFSET = 0x003400
RAM_RELOC_SIZE = 0x007C00  # 0x003400..0x00AFFF -> 0x00024000..0x0002BBFF
XCOD_XIP_END_VA = XCOD_XIP_BASE_VA + XCOD_PAYLOAD_SIZE

LD_SYMBOL_RE = re.compile(r"^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(0x[0-9a-fA-F]+)\s*;")

# 属于函数中间标签或纯数据表的后缀，不得强制拆分新 Ghidra Function（保留为标签）
NON_FUNCTION_ENTRY_SUFFIXES = (
    "_tail",
    "_resume",
    "_epilogue",
    "_done",
    "_body",
    "_fallthrough",
    "_rest",
    "_ret0",
    "_return",
    "_table",
    "_10bands",
    "_page0",
    "_restore",
)


@dataclass(frozen=True)
class MemoryRegion:
    name: str
    start_va: int
    end_va: int
    perms: str
    xcod_offset: int | None
    description: str

    @property
    def size(self) -> int:
        return self.end_va - self.start_va

    def contains(self, va: int) -> bool:
        return self.start_va <= va < self.end_va


BT8961B_MEMORY_REGIONS: tuple[MemoryRegion, ...] = (
    MemoryRegion("SFR", 0x00000000, 0x00004000, "rw", None, "BT8961B 外设寄存器 SFR 窗口"),
    MemoryRegion("RAM_SYS", 0x00010000, 0x00014C00, "rw", None, "低地址系统 RAM（含 0x142FC I2S SR 影子）"),
    MemoryRegion("RAM_LOW_INIT", 0x00014C00, 0x00016000, "rw", 0x000000, "XCOD[0x0000..0x1400] 低区初始化 RAM"),
    MemoryRegion("RAM_DATA", 0x00016000, 0x00018000, "rw", 0x001400, "XCOD[0x1400..0x3400] .data 初始化全局与 R2 镜像"),
    MemoryRegion("RAM_PRE_RELOC", 0x00018000, 0x00024000, "rw", None, "重定位前 SRAM（含 0x21748 BT_MAX_ACL_LIVE）"),
    MemoryRegion("RAM_RELOC_CODE", 0x00024000, 0x0002BC00, "rwx", 0x003400, "XCOD[0x3400..0xB000] RAM 常驻代码与 R0/R1 洞"),
    MemoryRegion("RAM_HEAP_BSS", 0x0002BC00, 0x00070000, "rw", None, "主 SRAM/BSS（sys_cb/BT/USB 状态区）"),
    MemoryRegion("RAM_STACK", 0x00070000, 0x00080000, "rw", None, "主线程栈区（STACK_TOP=0x78000）"),
    MemoryRegion("MASK_ROM", 0x00080000, 0x00100000, "rx", None, "Bluetrum Mask ROM（含 tp=0x84800 millicode）"),
    MemoryRegion("XCOD", XCOD_XIP_BASE_VA, XCOD_XIP_END_VA, "rx", 0x000000, "BT8961B SPI-XIP 固件代码与只读表"),
)

# BT8961B 关键 RAM 与初始化 .data 地址标签（注入 Ghidra 符号表）
BT8961B_RAM_SYMBOLS: tuple[tuple[int, str, str], ...] = (
    (0x000142FC, "I2S_SR_SHADOW", "I2S/DAC 采样率硬件影子变量（E-21）"),
    (0x00017924, "DATA_00017924", ".data 初始化常量表/配置项 0x17924"),
    (0x00017930, "DATA_00017930", ".data 初始化常量表/配置项 0x17930"),
    (0x00017E54, "DATA_00017E54", ".data 初始化配置项 0x17E54"),
    (0x00017EC4, "BT_LATENCY_SBC_CFG", ".data BT SBC 延迟基线（ms）"),
    (0x00017EC6, "BT_LATENCY_AAC_CFG", ".data BT AAC 延迟基线（ms）"),
    (0x00017FB4, "V2_PEQ_EXT_RAM", "v2 R2 18 段 PEQ 扩展 RAM 镜像 (76 B)"),
    (0x00021748, "BT_MAX_ACL_LIVE", "蓝牙栈运行态 max_acl_link（一拖二同步 E-18）"),
    (0x0002BBDF, "POP_BLE_USB_KA_RAM", "v2 易失状态字节（bit3=BLE F23 USB 保活）"),
    (0x0002BBE0, "V2_CFG_RAM", "v2 R1 16 B NVRAM 持久配置镜像"),
    (0x0002BBF0, "V2_VOLATILE_RAM", "v2 R1 16 B 易失控制块"),
    (0x00040ACC, "BT_LATENCY_MS", "蓝牙运行态延迟缓冲（ms）"),
    (0x0004E4EC, "sys_cb", "BT8961B 主系统控制块 sys_cb 基址"),
    (0x0004E53E, "SYS_SR_CUR", "当前音频采样率索引 sys_cb+0x52"),
    (0x0004E53F, "SYS_SR_PREV", "上一音频采样率索引 sys_cb+0x53"),
    (0x0004E551, "LR_REV", "左右声道反转标志 sys_cb+0x65"),
    (0x0004E56D, "SYS_VOL_CUR", "当前主音量槽位 sys_cb+0x81"),
    (0x0004E575, "SYS_MUTE_FLAGS", "系统静音标志字节 bit1=sys_cb.mute（E-19）"),
    (0x00062012, "USB_SR_CACHE", "USB UAC 采样率缓存地址"),
)

# Bluetrum Mask ROM push/pop millicode 与标准库桩（严格对齐 unicorn_verify/rom_stubs.py）
MASK_ROM_PUSH_SYMBOLS: tuple[tuple[int, str, str], ...] = (
    (0x000847A0, "rom_push_all", "Mask ROM millicode push ra,s0..s11"),
    (0x000847C0, "rom_push_s10", "Mask ROM millicode push ra,s0..s10"),
    (0x000847DC, "rom_push_s9_alt", "Mask ROM millicode push ra,s0..s9"),
    (0x000847E0, "rom_push_s9", "Mask ROM millicode push ra,s0..s9"),
    (0x000847F8, "rom_push_s10_alt", "Mask ROM millicode push ra,s0..s10"),
    (0x000847FC, "rom_push_s8", "Mask ROM millicode push ra,s0..s8"),
    (0x00084814, "rom_push_s7", "Mask ROM millicode push ra,s0..s7"),
    (0x0008482A, "rom_push_s6", "Mask ROM millicode push ra,s0..s6"),
    (0x0008483E, "rom_push_s5", "Mask ROM millicode push ra,s0..s5"),
    (0x00084850, "rom_push_s4", "Mask ROM millicode push ra,s0..s4"),
    (0x00084860, "rom_push_s3", "Mask ROM millicode push ra,s0..s3"),
    (0x0008486E, "rom_push_s2", "Mask ROM millicode push ra,s0..s2"),
    (0x0008487A, "rom_push_s1", "Mask ROM millicode push ra,s0..s1"),
    (0x00084884, "rom_push_s0", "Mask ROM millicode push ra,s0"),
    (0x0008488C, "rom_push_ra", "Mask ROM millicode push ra"),
)

MASK_ROM_SYMBOLS: tuple[tuple[int, str, str], ...] = (
    *MASK_ROM_PUSH_SYMBOLS,
    (0x00084892, "rom_pop_all", "Mask ROM millicode pop ra,s0..s11 & ret"),
    (0x00084896, "rom_pop_s10", "Mask ROM millicode pop ra,s0..s10 & ret"),
    (0x0008489A, "rom_pop_s9", "Mask ROM millicode pop ra,s0..s9 & ret"),
    (0x0008489E, "rom_pop_s8", "Mask ROM millicode pop ra,s0..s8 & ret"),
    (0x000848A2, "rom_pop_s7", "Mask ROM millicode pop ra,s0..s7 & ret"),
    (0x000848A6, "rom_pop_s6", "Mask ROM millicode pop ra,s0..s6 & ret"),
    (0x000848AA, "rom_pop_s5", "Mask ROM millicode pop ra,s0..s5 & ret"),
    (0x000848AE, "rom_pop_s4", "Mask ROM millicode pop ra,s0..s4 & ret"),
    (0x000848B2, "rom_pop_s3", "Mask ROM millicode pop ra,s0..s3 & ret"),
    (0x000848B6, "rom_pop_s2", "Mask ROM millicode pop ra,s0..s2 & ret"),
    (0x000848BA, "rom_pop_s1", "Mask ROM millicode pop ra,s0..s1 & ret"),
    (0x000848BE, "rom_pop_s0", "Mask ROM millicode pop ra,s0 & ret"),
    (0x000848C2, "rom_pop_ra", "Mask ROM millicode pop ra & ret"),
    (0x00084004, "rom_printf", "Mask ROM printf"),
    (0x00084040, "rom_memset", "Mask ROM memset"),
    (0x00084044, "rom_memcpy", "Mask ROM memcpy"),
    (0x00084048, "rom_memcmp", "Mask ROM memcmp"),
    (0x00084050, "rom_strlen", "Mask ROM strlen"),
    (0x000840B4, "rom_msg_enqueue", "Mask ROM msg_enqueue(msg_id)"),
    (0x000840DE, "rom_bswap16", "Mask ROM bswap16"),
    (0x00084B64, "rom_ble_att_notify", "Mask ROM ble_att_notify"),
    (0x00084CD4, "rom_truncdfsf2", "Mask ROM __truncdfsf2"),
    (0x00084CD8, "rom_extendsfdf2", "Mask ROM __extendsfdf2"),
    (0x00084CDC, "rom_clzsi2", "Mask ROM __clzsi2"),
)


@dataclass(frozen=True)
class SeedSymbol:
    addr: int
    name: str
    kind: str
    is_func_entry: bool
    detail: str = ""


def region_for_addr(va: int) -> MemoryRegion | None:
    for region in BT8961B_MEMORY_REGIONS:
        if region.contains(va):
            return region
    return None


def va_to_xcod_offset(va: int) -> int | None:
    """将 BT8961B 运行时虚拟地址换算为 XCOD 净载荷偏移（支持 XIP、低区 .data 与高区 RAM 重定位）。"""
    if XCOD_XIP_BASE_VA <= va < XCOD_XIP_END_VA:
        return va - XCOD_XIP_BASE_VA
    if RAM_LOW_INIT_VA <= va < (RAM_DATA_VA + RAM_DATA_SIZE):
        return va - RAM_LOW_INIT_VA
    if RAM_RELOC_VA <= va < (RAM_RELOC_VA + RAM_RELOC_SIZE):
        return (va - RAM_RELOC_VA) + RAM_RELOC_XCOD_OFFSET
    return None


def xcod_offset_to_va(xcod_offset: int) -> int:
    """将 XCOD 偏移换算为默认运行时 VA（低区重定位返回 RAM VA，其余返回 XIP VA）。"""
    if xcod_offset < 0 or xcod_offset >= XCOD_PAYLOAD_SIZE:
        raise ValueError(f"xcod_offset 超出合法范围 [0, {XCOD_PAYLOAD_SIZE:#x}): {xcod_offset:#x}")
    if xcod_offset < RAM_DATA_XCOD_OFFSET + RAM_DATA_SIZE:
        return RAM_LOW_INIT_VA + xcod_offset
    if xcod_offset < RAM_RELOC_XCOD_OFFSET + RAM_RELOC_SIZE:
        return RAM_RELOC_VA + (xcod_offset - RAM_RELOC_XCOD_OFFSET)
    return XCOD_XIP_BASE_VA + xcod_offset


def is_canonical_func_entry(name: str, addr: int) -> bool:
    """判断 stock_125_symbols.ld 中的符号是否应作为独立函数入口注入 Ghidra。"""
    if name.endswith(NON_FUNCTION_ENTRY_SUFFIXES):
        return False
    in_xip = XCOD_XIP_BASE_VA <= addr < XCOD_XIP_END_VA
    in_ram_code = RAM_RELOC_VA <= addr < (RAM_RELOC_VA + RAM_RELOC_SIZE)
    return in_xip or in_ram_code


def parse_ld_symbols(ld_path: Path = DEFAULT_LD_SYMBOLS_PATH) -> list[tuple[str, int]]:
    """解析 firmware/patches/ld/stock_125_symbols.ld 中的原厂 1.2.5 符号定义。"""
    if not ld_path.is_file():
        raise FileNotFoundError(f"未找到原厂符号表文件：{ld_path}")
    symbols: list[tuple[str, int]] = []
    for line in ld_path.read_text(encoding="utf-8").splitlines():
        match = LD_SYMBOL_RE.match(line)
        if match:
            symbols.append((match.group(1), int(match.group(2), 16)))
    return symbols


def build_seed_symbols(
    manifest: FirmwareManifest | None = None,
    ld_path: Path = DEFAULT_LD_SYMBOLS_PATH,
) -> list[SeedSymbol]:
    """汇总全部注入 Ghidra 的种子符号（ld_symbol / anchor / cave / ram / rom_stub）。"""
    mf = manifest if manifest is not None else manifest_loader.load_manifest()
    seeds: list[SeedSymbol] = []
    seen_addrs_for_func: set[int] = set()

    for name, addr in parse_ld_symbols(ld_path):
        is_func = is_canonical_func_entry(name, addr) and addr not in seen_addrs_for_func
        if is_func:
            seen_addrs_for_func.add(addr)
        seeds.append(SeedSymbol(addr=addr, name=name, kind="ld_symbol", is_func_entry=is_func, detail="stock_125_symbols.ld"))

    for anchor in mf.patch_anchors:
        seeds.append(
            SeedSymbol(
                addr=anchor.runtime_va,
                name=f"anchor_{anchor.id}",
                kind="anchor",
                is_func_entry=False,
                detail=f"{anchor.module}: {anchor.purpose}",
            )
        )

    for cave in mf.code_caves:
        seeds.append(
            SeedSymbol(
                addr=cave.runtime_va_start,
                name=f"cave_{cave.id}",
                kind="cave",
                is_func_entry=False,
                detail=f"{cave.owner} ({cave.size_bytes}B): {cave.label}",
            )
        )

    for addr, name, desc in BT8961B_RAM_SYMBOLS:
        seeds.append(SeedSymbol(addr=addr, name=name, kind="ram", is_func_entry=False, detail=desc))

    for addr, name, desc in MASK_ROM_SYMBOLS:
        seeds.append(SeedSymbol(addr=addr, name=name, kind="rom_stub", is_func_entry=False, detail=desc))

    return seeds


def write_seed_tsv(seeds: list[SeedSymbol], out_path: Path) -> None:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    lines = ["# addr_hex\tname\tkind\tis_func_entry\tdetail"]
    for item in seeds:
        safe_detail = item.detail.replace("\t", " ").replace("\n", " ").replace("\r", " ")
        lines.append(
            f"{item.addr:#010x}\t{item.name}\t{item.kind}\t{1 if item.is_func_entry else 0}\t{safe_detail}"
        )
    out_path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def compute_seed_fingerprint(
    ld_path: Path = DEFAULT_LD_SYMBOLS_PATH,
    manifest_path: Path = manifest_loader.DEFAULT_MANIFEST_PATH,
    scripts_dir: Path = GHIDRA_SCRIPTS_DIR,
) -> str:
    """计算符号表、基线清单与 Ghidra 脚本组合 SHA-256 指纹，用于精确判断索引是否过期。"""
    hasher = hashlib.sha256()
    watched = [
        ld_path,
        manifest_path,
        scripts_dir / "mm3a_setup_memory.java",
        scripts_dir / "mm3a_export_index.java",
    ]
    for path in watched:
        hasher.update(path.name.encode("utf-8"))
        hasher.update(b"\0")
        if path.is_file():
            hasher.update(path.read_bytes())
        else:
            hasher.update(b"<missing>")
        hasher.update(b"\0")
    return hasher.hexdigest()[:16]
