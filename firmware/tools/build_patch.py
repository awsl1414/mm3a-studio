#!/usr/bin/env python3
"""MOONDROP MM3A 声明式固件补丁构建、RV32IMC 汇编编译与静态安全门禁工具（Python 3.11+ 标准库）。

常用用法：
  python3 firmware/tools/build_patch.py --validate-profiles
  python3 firmware/tools/build_patch.py \\
    --profile firmware/patches/profiles/v2-full.toml \\
    --export-bundle /tmp/mm3a-v2-full-bundle.json
  python3 firmware/tools/build_patch.py \\
    --profile firmware/patches/profiles/v2-full.toml \\
    --baseline /path/to/MM3A-1.2.5.fot \\
    --out /tmp/mm3a-v2-full.fot \\
    [--xres-silent-pack] \\
    [--manifest-out /tmp/mm3a-v2-full-audit.json] \\
    [--export-bundle /tmp/mm3a-v2-full-bundle.json] \\
    [--dry-run]
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import tomllib
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOLS_DIR.parent.parent
DEFAULT_MANIFEST = REPO_ROOT / "firmware" / "baselines" / "manifest.json"
DEFAULT_PROFILES_DIR = REPO_ROOT / "firmware" / "patches" / "profiles"

if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import manifest_loader  # noqa: E402
from manifest_loader import FOT_BLOCK_SIZE, XCOD_XIP_BASE_VA  # noqa: E402
import mm3a_fot_tool as fot_tool  # noqa: E402

FORBIDDEN_NAME_TOKENS = (
    "usb_hid_ota",
    "usb_msc_scsi_ota",
    "msc_0xf0",
    "hid_0x3a",
    "wired_ota",
)
HEX_BYTE_TOKEN_RE = re.compile(r"^0x[0-9a-fA-F]{1,2}$")

# RAM 重定位区运行时双窗口（对齐 firmware/baselines/manifest.json 与 v2_layout.ld）：
# 1) 低窗口 XCOD 0x000000..0x0033FF -> RAM 0x00014C00..0x00017FFF（含 R2 @ 0x0033B4 -> 0x00017FB4）
# 2) 高窗口 XCOD 0x003400..0x00AFFF -> RAM 0x00024000..0x0002BBFF（基址 0x00020C00 + xcod_offset，含 R0/R1）
RAM_RELOC_LO_BASE_VA = 0x00014C00
RAM_RELOC_LO_XCOD_END = 0x003400
RAM_RELOC_XCOD_BASE_VA = 0x00020C00
RAM_RELOC_XCOD_END = 0x00B000
LLVM_REQUIRED_TOOLS = ("clang", "ld.lld", "llvm-objcopy", "llvm-objdump")
HOMEBREW_LLVM_BIN_DIRS = (
    Path("/opt/homebrew/opt/llvm/bin"),
    Path("/usr/local/opt/llvm/bin"),
)
RV32_CLANG_TARGET_ARGS = ("--target=riscv32", "-march=rv32imc", "-mabi=ilp32", "-mno-relax")
RV32_LLD_ARGS = ("-m", "elf32lriscv", "--no-relax", "-e", "0")

SECTION_TO_CAVE_ID: dict[str, str] = {
    ".cave_r0": "R0",
    ".cave_c1": "C1",
    ".cave_c2": "C2",
    ".cave_c3": "C3",
    ".cave_c4": "C4",
    ".cave_c5": "C5",
    ".cave_c6": "C6",
    ".cave_c7": "C7",
    ".cave_c8": "C8",
    ".cave_c9": "C9",
    ".cave_c10": "C10",
    ".cave_c11": "C11",
    ".cave_c12": "C12",
    ".cave_c13": "C13",
    ".cave_c14": "C14",
    ".cave_c15": "C15",
    ".cave_c16": "C16",
    ".cave_c17": "C17",
    ".cave_c18": "C18",
    ".cave_c19": "C19",
    ".cave_c20": "C20",
    ".cave_c21": "C21",
    ".cave_c22": "C22",
    ".cave_c23": "C23",
    ".cave_c24": "C24",
    ".cave_m1": "M1",
    ".cave_m2": "M2",
    ".cave_m3": "M3",
    ".cave_m4": "M4",
    ".cave_m5": "M5",
}

# v2-lite 静态禁休眠补丁钩子（位于 0x024C6E，不列入 v2-full 动态休眠锚点表）
EXTRA_HOOK_SPECS: dict[int, tuple[str, str, bytes]] = {
    0x024C6E: ("v2_lite_no_idle_sleep_nop", "module_b_static_no_idle", bytes.fromhex("98d3")),
}

# XRES 静音包唯一权威常量（design.md Decision 1.3）
XRES_EXPECTED_ENTRY_COUNT = 163
XRES_SILENT_TARGET_NAME = "en_aux_mode.mp3"
XRES_SILENT_TARGET_FLASH_ADDR = 0x11003240
XRES_SILENT_TARGET_SIZE = 160
XRES_SILENT_PROMPT_NAMES: tuple[str, ...] = (
    "en_connected.mp3",
    "en_disconnect.mp3",
    "en_max_vol.mp3",
    "en_mode_change.mp3",
    "en_pairing.mp3",
    "en_poweroff.mp3",
    "en_poweron.mp3",
)
XRES_PROTECTED_DSP_BINARIES: tuple[tuple[str, int, int], ...] = (
    ("hifi4_iram.bin", 0x01BF60, 1568),
    ("hifi4_sram.bin", 0x01C580, 108320),
)
PATCH_BUNDLE_SCHEMA_VERSION = 1


@dataclass(frozen=True)
class AsmBuildSpec:
    linker_script: Path
    include_dirs: tuple[Path, ...]
    defines: tuple[str, ...]
    sources: tuple[Path, ...]


@dataclass(frozen=True)
class PatchEntry:
    id: str
    module: str
    xcod_offset: int
    expect_bytes: bytes
    patch_bytes: bytes
    description: str
    anchor: str | None = None
    cave: str | None = None


@dataclass(frozen=True)
class ResolvedProfile:
    path: Path
    profile_id: str
    v2_profile_id: int
    baseline_version: str
    description: str
    status: str
    allow_wired_ota: bool
    on_demand_ram_only: bool
    declared_forbidden: tuple[int, ...]
    enabled_modules: tuple[str, ...]
    required_caves: tuple[str, ...]
    planned_anchors: tuple[str, ...]
    patches: tuple[PatchEntry, ...]
    inheritance_chain: tuple[str, ...]
    asm: AsmBuildSpec | None = None


def resolve_llvm_tool(name: str) -> str | None:
    """定位 LLVM 工具链二进制；`PATH` 未命中或仅命中 macOS Apple clang 时回退 Homebrew keg-only LLVM。"""
    found = shutil.which(name)
    # macOS `/usr/bin/clang` 为 Apple Clang，不支持 `--target=riscv32`；优先回退至 Homebrew LLVM。
    if found is not None and not (name == "clang" and Path(found) == Path("/usr/bin/clang")):
        return found
    for bin_dir in HOMEBREW_LLVM_BIN_DIRS:
        candidate = bin_dir / name
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return str(candidate)
    return found


def llvm_toolchain_available() -> bool:
    """检查本机是否具备完整的 LLVM RV32IMC 交叉汇编与链接工具链。"""
    return all(resolve_llvm_tool(tool) is not None for tool in LLVM_REQUIRED_TOOLS)


def _parse_cmd_byte_list(items: Any, field_name: str) -> list[int]:
    if not isinstance(items, list):
        raise ValueError(f"{field_name} 必须为数组")
    out: list[int] = []
    for raw in items:
        out.append(manifest_loader.parse_hex_int(raw, field_name))
    return out


def _parse_asm_spec(raw_asm: Any, profile_dir: Path, profile_name: str) -> AsmBuildSpec:
    if not isinstance(raw_asm, dict):
        raise ValueError(f"{profile_name} [asm] 必须为表")
    ld_ref = str(raw_asm.get("linker_script", "")).strip()
    if not ld_ref:
        raise ValueError(f"{profile_name} [asm].linker_script 不能为空")
    linker_script = (profile_dir / ld_ref).resolve()
    if not linker_script.is_file():
        raise FileNotFoundError(f"{profile_name} 未找到链接脚本：{linker_script}")

    raw_includes = raw_asm.get("include_dirs", [])
    if not isinstance(raw_includes, list):
        raise ValueError(f"{profile_name} [asm].include_dirs 必须为数组")
    include_dirs: list[Path] = []
    for inc in raw_includes:
        inc_path = (profile_dir / str(inc)).resolve()
        if not inc_path.is_dir():
            raise FileNotFoundError(f"{profile_name} 未找到汇编包含目录：{inc_path}")
        include_dirs.append(inc_path)

    raw_defines = raw_asm.get("defines", [])
    if not isinstance(raw_defines, list):
        raise ValueError(f"{profile_name} [asm].defines 必须为数组")
    defines = tuple(str(d).strip() for d in raw_defines if str(d).strip())

    raw_sources = raw_asm.get("sources", [])
    if not isinstance(raw_sources, list) or not raw_sources:
        raise ValueError(f"{profile_name} [asm].sources 必须为非空数组")
    sources: list[Path] = []
    for src in raw_sources:
        src_path = (profile_dir / str(src)).resolve()
        if not src_path.is_file():
            raise FileNotFoundError(f"{profile_name} 未找到汇编源码：{src_path}")
        if any(tok in src_path.name.lower() for tok in FORBIDDEN_NAME_TOKENS):
            raise ValueError(f"安全阻断：{profile_name} 汇编源码命中禁用关键词：{src_path.name}")
        sources.append(src_path)

    return AsmBuildSpec(
        linker_script=linker_script,
        include_dirs=tuple(include_dirs),
        defines=defines,
        sources=tuple(sources),
    )


def _vma_to_xcod_offset(vma: int) -> int:
    if vma >= XCOD_XIP_BASE_VA:
        off = vma - XCOD_XIP_BASE_VA
    elif RAM_RELOC_LO_BASE_VA <= vma < RAM_RELOC_LO_BASE_VA + RAM_RELOC_LO_XCOD_END:
        off = vma - RAM_RELOC_LO_BASE_VA
    elif (
        RAM_RELOC_XCOD_BASE_VA + RAM_RELOC_LO_XCOD_END
        <= vma
        < RAM_RELOC_XCOD_BASE_VA + RAM_RELOC_XCOD_END
    ):
        off = vma - RAM_RELOC_XCOD_BASE_VA
    else:
        raise ValueError(f"非法的 RV32 链接段 VMA：0x{vma:08X}")
    if off < 0 or off >= manifest_loader.XCOD_PAYLOAD_SIZE:
        raise ValueError(f"链接段偏移越出 XCOD：0x{off:06X}")
    return off


def _xcod_offset_to_runtime_va(xcod_offset: int) -> int:
    if xcod_offset < RAM_RELOC_LO_XCOD_END:
        return RAM_RELOC_LO_BASE_VA + xcod_offset
    if xcod_offset < RAM_RELOC_XCOD_END:
        return RAM_RELOC_XCOD_BASE_VA + xcod_offset
    return XCOD_XIP_BASE_VA + xcod_offset


ALLOC_SECTION_TYPES = frozenset({"TEXT", "DATA", "BSS"})

ELF_MAGIC = b"\x7fELF"
ELFCLASS32 = 1
ELFDATA2LSB = 1
SHT_PROGBITS = 1
SHF_ALLOC = 0x2

PATCH_CACHE_VERSION = 1
PATCH_CACHE_DIR_NAME = "mm3a-patch-cache-v1"
_ASM_PATCH_MEM_CACHE: dict[str, tuple[PatchEntry, ...]] = {}
_ASM_PATCH_MEM_LOCK = threading.Lock()
_TOOL_VERSION_CACHE: dict[str, str] = {}
_TOOL_VERSION_LOCK = threading.Lock()
_SELF_SCRIPT_SHA256: str | None = None


def _parse_objdump_alloc_sections(stdout: str) -> list[tuple[str, int, int]]:
    """解析 llvm-objdump -h 输出中的全部非空 ALLOC（代码/数据/BSS）段，禁止白名单静默丢弃孤儿段。"""
    lines = stdout.splitlines()
    sections: list[tuple[str, int, int]] = []
    idx = 0
    while idx < len(lines):
        parts = lines[idx].split()
        if len(parts) >= 5 and parts[0].isdigit():
            sec_name = parts[1]
            try:
                sec_size = int(parts[2], 16)
                sec_vma = int(parts[3], 16)
            except ValueError:
                idx += 1
                continue
            is_alloc = any(tok in ALLOC_SECTION_TYPES for tok in parts[4:])
            if not is_alloc and idx + 1 < len(lines):
                next_tokens = {tok.strip(",") for tok in lines[idx + 1].split()}
                if "ALLOC" in next_tokens:
                    is_alloc = True
                    idx += 1
            if is_alloc and sec_size > 0:
                sections.append((sec_name, sec_size, sec_vma))
        idx += 1
    return sections


def _extract_elf32_alloc_sections(elf_bytes: bytes) -> list[tuple[str, int, int, bytes | None]]:
    """纯 Python 解析 ELF32 小端节头表并提取全部非空 SHF_ALLOC 段（零 llvm-objcopy 子进程开销）。

    对于 SHT_PROGBITS 返回段原始字节切片；对于非 PROGBITS（例如 SHT_NOBITS/.bss）返回 None，
    保留完整的孤儿段与非法段类型拦截语义。
    """
    if len(elf_bytes) < 52:
        raise ValueError(f"ELF32 文件过短：{len(elf_bytes)} B")
    (
        e_ident,
        _e_type,
        _e_machine,
        _e_version,
        _e_entry,
        _e_phoff,
        e_shoff,
        _e_flags,
        _e_ehsize,
        _e_phentsize,
        _e_phnum,
        e_shentsize,
        e_shnum,
        e_shstrndx,
    ) = struct.unpack_from("<16sHHIIIIIHHHHHH", elf_bytes, 0)
    if e_ident[:4] != ELF_MAGIC or e_ident[4] != ELFCLASS32 or e_ident[5] != ELFDATA2LSB:
        raise ValueError(f"非法 ELF32 小端文件头：{e_ident[:8].hex()}")
    if e_shentsize < 40 or e_shnum == 0:
        raise ValueError(f"非法 ELF32 节表参数：shentsize={e_shentsize}, shnum={e_shnum}")
    if e_shoff + e_shnum * e_shentsize > len(elf_bytes):
        raise ValueError("ELF32 节头表越出文件边界")
    if e_shstrndx >= e_shnum:
        raise ValueError(f"非法 ELF32 节名字符串表索引：{e_shstrndx} >= {e_shnum}")

    str_shdr_off = e_shoff + e_shstrndx * e_shentsize
    _, _, _, _, str_off, str_size, _, _, _, _ = struct.unpack_from("<IIIIIIIIII", elf_bytes, str_shdr_off)
    if str_off + str_size > len(elf_bytes):
        raise ValueError("ELF32 .shstrtab 越出文件边界")
    shstrtab = elf_bytes[str_off : str_off + str_size]

    sections: list[tuple[str, int, int, bytes | None]] = []
    for idx in range(e_shnum):
        shdr_off = e_shoff + idx * e_shentsize
        (
            sh_name,
            sh_type,
            sh_flags,
            sh_addr,
            sh_offset,
            sh_size,
            _sh_link,
            _sh_info,
            _sh_addralign,
            _sh_entsize,
        ) = struct.unpack_from("<IIIIIIIIII", elf_bytes, shdr_off)
        if (sh_flags & SHF_ALLOC) == 0 or sh_size == 0:
            continue
        if sh_name >= len(shstrtab):
            raise ValueError(f"ELF32 节名偏移越界：{sh_name}")
        nul_pos = shstrtab.find(b"\x00", sh_name)
        name_bytes = shstrtab[sh_name:] if nul_pos < 0 else shstrtab[sh_name:nul_pos]
        sec_name = name_bytes.decode("utf-8", errors="strict")
        if sh_type == SHT_PROGBITS:
            if sh_offset + sh_size > len(elf_bytes):
                raise ValueError(f"ELF32 段 {sec_name} 越出文件边界：0x{sh_offset:x}+{sh_size}")
            blob: bytes | None = elf_bytes[sh_offset : sh_offset + sh_size]
        else:
            blob = None
        sections.append((sec_name, sh_size, sh_addr, blob))
    return sections


def _extract_elf32_sections_via_objcopy(elf_path: Path, work_dir: Path) -> list[tuple[str, int, int, bytes]]:
    """通过 llvm-objdump + 单次批量 llvm-objcopy --dump-section 提取全部非空 ALLOC 段，供单测交叉验证与直接 ELF32 解析逐字节一致。"""
    objdump_bin = resolve_llvm_tool("llvm-objdump") or "llvm-objdump"
    objcopy_bin = resolve_llvm_tool("llvm-objcopy") or "llvm-objcopy"
    hdr_res = subprocess.run(
        [objdump_bin, "-h", str(elf_path)],
        capture_output=True,
        text=True,
        check=True,
    )
    sections = _parse_objdump_alloc_sections(hdr_res.stdout)
    if not sections:
        return []

    dump_targets: list[tuple[str, int, int, Path]] = []
    cmd: list[str] = [objcopy_bin]
    for idx, (sec_name, sec_size, sec_vma) in enumerate(sections):
        bin_path = work_dir / f"{idx:03d}_{sec_name.lstrip('.')}.bin"
        cmd.extend(["--dump-section", f"{sec_name}={bin_path}"])
        dump_targets.append((sec_name, sec_size, sec_vma, bin_path))
    cmd.extend([str(elf_path), os.devnull])

    objcopy_res = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if objcopy_res.returncode != 0:
        raise RuntimeError(f"批量提取 ELF 段失败：{objcopy_res.stderr.strip()}")

    extracted: list[tuple[str, int, int, bytes]] = []
    for sec_name, sec_size, sec_vma, bin_path in dump_targets:
        blob = bin_path.read_bytes()
        if len(blob) != sec_size:
            raise RuntimeError(f"段 {sec_name} 提取字节数异常：预期 {sec_size} B，实际 {len(blob)} B")
        extracted.append((sec_name, sec_size, sec_vma, blob))
    return extracted


def _get_tool_version(tool_bin: str) -> str:
    with _TOOL_VERSION_LOCK:
        cached = _TOOL_VERSION_CACHE.get(tool_bin)
        if cached is not None:
            return cached
    res = subprocess.run([tool_bin, "--version"], capture_output=True, text=True, check=False)
    ver = (res.stdout.strip().splitlines()[0] if res.stdout.strip() else res.stderr.strip()) or "unknown"
    with _TOOL_VERSION_LOCK:
        _TOOL_VERSION_CACHE[tool_bin] = ver
    return ver


def _self_script_sha256() -> str:
    global _SELF_SCRIPT_SHA256
    if _SELF_SCRIPT_SHA256 is None:
        _SELF_SCRIPT_SHA256 = hashlib.sha256(Path(__file__).read_bytes()).hexdigest()
    return _SELF_SCRIPT_SHA256


def _file_sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _patch_cache_dir() -> Path:
    override = os.environ.get("MM3A_PATCH_CACHE_DIR")
    if override:
        return Path(override)
    return Path(tempfile.gettempdir()) / PATCH_CACHE_DIR_NAME


def _compute_asm_cache_key(
    profile: ResolvedProfile,
    manifest: manifest_loader.FirmwareManifest,
    clang_bin: str,
    lld_bin: str,
) -> str:
    assert profile.asm is not None
    asm = profile.asm
    # 收集所有直接输入以及 include_dirs / linker_script 目录中的相关文件，杜绝嵌套 .inc/.ld 漏检。
    aux_files: set[Path] = {asm.linker_script}
    for base_dir in (*asm.include_dirs, asm.linker_script.parent):
        if base_dir.is_dir():
            for child in base_dir.rglob("*"):
                if child.is_file():
                    aux_files.add(child.resolve())
    if profile.path.is_file():
        aux_files.add(profile.path.resolve())
        for toml_file in profile.path.parent.glob("*.toml"):
            if toml_file.is_file():
                aux_files.add(toml_file.resolve())

    payload = {
        "cacheVersion": PATCH_CACHE_VERSION,
        "scriptSha256": _self_script_sha256(),
        "manifestLoaderSha256": _file_sha256(Path(manifest_loader.__file__).resolve()),
        "clangVersion": _get_tool_version(clang_bin),
        "lldVersion": _get_tool_version(lld_bin),
        "profileId": profile.profile_id,
        "v2BuildRevision": manifest.v2_firmware_release.build_revision,
        "requiredCaves": list(profile.required_caves),
        "defines": list(asm.defines),
        "linkerScript": [str(asm.linker_script), _file_sha256(asm.linker_script)],
        "sources": [[str(p), _file_sha256(p)] for p in asm.sources],
        "auxFiles": [[str(p), _file_sha256(p)] for p in sorted(aux_files)],
        "manifestCaves": [
            [c.id, c.module, c.xcod_start, c.size_bytes] for c in manifest.code_caves
        ],
        "manifestAnchors": [
            [a.id, a.module, a.xcod_offset, a.stock_bytes.hex()] for a in manifest.patch_anchors
        ],
        "extraHooks": [
            [off, hid, hmod, exp.hex()]
            for off, (hid, hmod, exp) in sorted(EXTRA_HOOK_SPECS.items())
        ],
    }
    raw = json.dumps(payload, sort_keys=True, separators=(",", ":")).encode("utf-8")
    return hashlib.sha256(raw).hexdigest()


def _load_cached_asm_patches(cache_key: str) -> list[PatchEntry] | None:
    with _ASM_PATCH_MEM_LOCK:
        mem_hit = _ASM_PATCH_MEM_CACHE.get(cache_key)
        if mem_hit is not None:
            return list(mem_hit)

    cache_file = _patch_cache_dir() / f"{cache_key}.json"
    if not cache_file.is_file():
        return None
    try:
        data = json.loads(cache_file.read_text(encoding="utf-8"))
        if data.get("cacheVersion") != PATCH_CACHE_VERSION or data.get("cacheKey") != cache_key:
            return None
        entries = tuple(
            PatchEntry(
                id=str(item["id"]),
                module=str(item["module"]),
                xcod_offset=int(item["xcod_offset"]),
                expect_bytes=bytes.fromhex(str(item["expect_bytes_hex"])),
                patch_bytes=bytes.fromhex(str(item["patch_bytes_hex"])),
                description=str(item["description"]),
                anchor=item.get("anchor"),
                cave=item.get("cave"),
            )
            for item in data["entries"]
        )
    except (OSError, ValueError, KeyError, TypeError):
        return None

    with _ASM_PATCH_MEM_LOCK:
        _ASM_PATCH_MEM_CACHE[cache_key] = entries
    return list(entries)


def _store_cached_asm_patches(cache_key: str, entries: list[PatchEntry]) -> None:
    entries_tuple = tuple(entries)
    with _ASM_PATCH_MEM_LOCK:
        _ASM_PATCH_MEM_CACHE[cache_key] = entries_tuple

    try:
        cache_dir = _patch_cache_dir()
        cache_dir.mkdir(parents=True, exist_ok=True)
        final_path = cache_dir / f"{cache_key}.json"
        tmp_path = cache_dir / f"{cache_key}.json.tmp.{os.getpid()}.{threading.get_ident()}"
        payload = {
            "cacheVersion": PATCH_CACHE_VERSION,
            "cacheKey": cache_key,
            "entries": [
                {
                    "id": p.id,
                    "module": p.module,
                    "xcod_offset": p.xcod_offset,
                    "expect_bytes_hex": p.expect_bytes.hex(),
                    "patch_bytes_hex": p.patch_bytes.hex(),
                    "description": p.description,
                    "anchor": p.anchor,
                    "cave": p.cave,
                }
                for p in entries_tuple
            ],
        }
        tmp_path.write_text(json.dumps(payload, separators=(",", ":")), encoding="utf-8")
        os.replace(tmp_path, final_path)
    except OSError:
        # 磁盘缓存写入失败不影响内存缓存与正确性
        pass


def _compile_asm_to_elf(
    profile: ResolvedProfile,
    td_path: Path,
    clang_bin: str,
    lld_bin: str,
    *,
    build_revision: int,
) -> Path:
    """并发调用 clang -c 汇编各独立 .S 文件，并按确定性源码顺序调用 ld.lld 链接为 ELF32。"""
    assert profile.asm is not None
    asm = profile.asm
    if isinstance(build_revision, bool) or not (1 <= build_revision <= 0xFFFF):
        raise ValueError(f"非法的 V2_BUILD_REV：{build_revision!r}（期望 1..=65535）")
    common_flags: list[str] = [clang_bin, *RV32_CLANG_TARGET_ARGS]
    for inc in asm.include_dirs:
        common_flags.extend(["-I", str(inc)])
    for define in asm.defines:
        common_flags.append(f"-D{define}")
    common_flags.append(f"-DV2_BUILD_REV={build_revision}")

    def _assemble_one(item: tuple[int, Path]) -> tuple[int, str]:
        idx, src_path = item
        obj_path = td_path / f"{idx:02d}_{src_path.stem}.o"
        cmd = [*common_flags, "-c", str(src_path), "-o", str(obj_path)]
        res = subprocess.run(cmd, capture_output=True, text=True, check=False)
        if res.returncode != 0:
            raise RuntimeError(f"RV32IMC 编译失败（{src_path.name}）：\n{res.stderr.strip()}")
        return idx, str(obj_path)

    indexed_sources = list(enumerate(asm.sources))
    if len(indexed_sources) <= 1:
        assembled = [_assemble_one(item) for item in indexed_sources]
    else:
        max_workers = min(len(indexed_sources), max(2, os.cpu_count() or 4))
        with ThreadPoolExecutor(max_workers=max_workers) as pool:
            assembled = list(pool.map(_assemble_one, indexed_sources))
    assembled.sort(key=lambda pair: pair[0])
    objs = [obj_path for _, obj_path in assembled]

    elf_path = td_path / f"{profile.profile_id}.elf"
    link_cmd = [
        lld_bin,
        *RV32_LLD_ARGS,
        "-L",
        str(asm.linker_script.parent),
        "-T",
        str(asm.linker_script),
        *objs,
        "-o",
        str(elf_path),
    ]
    link_res = subprocess.run(link_cmd, capture_output=True, text=True, check=False)
    if link_res.returncode != 0:
        raise RuntimeError(
            f"RV32IMC 链接失败（{profile.profile_id}）：\n{link_res.stderr.strip()}"
        )
    return elf_path


def compile_asm_patches(
    profile: ResolvedProfile,
    manifest: manifest_loader.FirmwareManifest,
    *,
    use_cache: bool = True,
) -> list[PatchEntry]:
    """编译 Profile 声明的 RV32IMC .S 源码并转为带洞位/锚点校验的 PatchEntry 列表。"""
    if profile.asm is None:
        return []
    if not llvm_toolchain_available():
        missing = [t for t in LLVM_REQUIRED_TOOLS if resolve_llvm_tool(t) is None]
        raise RuntimeError(
            f"构建 {profile.profile_id} 汇编补丁需要 LLVM 工具链，缺少：{', '.join(missing)}"
        )

    clang_bin = resolve_llvm_tool("clang") or "clang"
    lld_bin = resolve_llvm_tool("ld.lld") or "ld.lld"

    cache_key = _compute_asm_cache_key(profile, manifest, clang_bin, lld_bin)
    if use_cache:
        cached = _load_cached_asm_patches(cache_key)
        if cached is not None:
            return cached

    anchors_by_off = {a.xcod_offset: a for a in manifest.patch_anchors}
    required_cave_set = set(profile.required_caves)
    compiled: list[PatchEntry] = []

    with tempfile.TemporaryDirectory(prefix=f"mm3a_{profile.profile_id}_") as td:
        td_path = Path(td)
        elf_path = _compile_asm_to_elf(
            profile,
            td_path,
            clang_bin,
            lld_bin,
            build_revision=manifest.v2_firmware_release.build_revision,
        )
        sections = _extract_elf32_alloc_sections(elf_path.read_bytes())

        for sec_name, sec_size, sec_vma, blob in sections:
            if sec_name not in SECTION_TO_CAVE_ID and not sec_name.startswith(".hook_"):
                raise ValueError(
                    f"未识别的非空代码/数据段（疑似遗漏 .section 的孤儿段）："
                    f"{sec_name} @ 0x{sec_vma:08X}（{sec_size} B）"
                )
            if blob is None:
                raise ValueError(
                    f"段 {sec_name} @ 0x{sec_vma:08X} 不是 SHT_PROGBITS（{sec_size} B），禁止写入固件"
                )
            if len(blob) != sec_size:
                raise RuntimeError(
                    f"段 {sec_name} 提取字节数异常：预期 {sec_size} B，实际 {len(blob)} B"
                )
            xcod_off = _vma_to_xcod_offset(sec_vma)

            if sec_name in SECTION_TO_CAVE_ID:
                cave_id = SECTION_TO_CAVE_ID[sec_name]
                if cave_id not in required_cave_set:
                    raise ValueError(
                        f"{profile.profile_id} 汇编产物使用了未在 [caves].required 声明的洞位 {cave_id}"
                    )
                cave = manifest.cave_by_id(cave_id)
                if cave is None:
                    raise ValueError(f"manifest 中未收录洞位：{cave_id}")
                if xcod_off != cave.xcod_start:
                    raise ValueError(
                        f"洞位 {cave_id} 链接偏移 0x{xcod_off:06X} 与 manifest "
                        f"0x{cave.xcod_start:06X} 不一致"
                    )
                if len(blob) > cave.size_bytes:
                    raise ValueError(
                        f"洞位溢出：{cave_id} ({sec_name}) 实际 {len(blob)} B > 容量 {cave.size_bytes} B"
                    )
                free_bytes = cave.size_bytes - len(blob)
                if cave_id != "M3" and free_bytes < 8:
                    print(
                        f"⚠ 洞位余量预警（{profile.profile_id}）：{cave_id} 仅余 {free_bytes} B "
                        f"（{len(blob)}/{cave.size_bytes} B，< 8 B 警戒线）",
                        file=sys.stderr,
                    )
                compiled.append(
                    PatchEntry(
                        id=f"asm_cave_{cave_id.lower()}",
                        module=cave.module,
                        xcod_offset=xcod_off,
                        expect_bytes=b"\x00" * len(blob),
                        patch_bytes=blob,
                        description=f"RV32IMC 洞位代码 {cave_id}（{len(blob)}/{cave.size_bytes} B）",
                        anchor=None,
                        cave=cave_id,
                    )
                )
            elif sec_name.startswith(".hook_"):
                anchor = anchors_by_off.get(xcod_off)
                if anchor is not None:
                    if len(blob) != len(anchor.stock_bytes):
                        raise ValueError(
                            f"钩子 {sec_name} @ 0x{xcod_off:06X} 宽度 {len(blob)} B 与 "
                            f"manifest 锚点 {anchor.id} ({len(anchor.stock_bytes)} B) 不一致"
                        )
                    compiled.append(
                        PatchEntry(
                            id=f"asm_hook_{anchor.id}",
                            module=anchor.module,
                            xcod_offset=xcod_off,
                            expect_bytes=anchor.stock_bytes,
                            patch_bytes=blob,
                            description=f"RV32IMC 钩子 {anchor.id} @ 0x{xcod_off:06X}",
                            anchor=anchor.id,
                            cave=None,
                        )
                    )
                elif xcod_off in EXTRA_HOOK_SPECS:
                    hook_id, hook_mod, exp_bytes = EXTRA_HOOK_SPECS[xcod_off]
                    if len(blob) != len(exp_bytes):
                        raise ValueError(
                            f"钩子 {sec_name} @ 0x{xcod_off:06X} 宽度 {len(blob)} B 与预期 "
                            f"{len(exp_bytes)} B 不一致"
                        )
                    compiled.append(
                        PatchEntry(
                            id=f"asm_hook_{hook_id}",
                            module=hook_mod,
                            xcod_offset=xcod_off,
                            expect_bytes=exp_bytes,
                            patch_bytes=blob,
                            description=f"RV32IMC 钩子 {hook_id} @ 0x{xcod_off:06X}",
                            anchor=None,
                            cave=None,
                        )
                    )
                else:
                    raise ValueError(
                        f"钩子段 {sec_name} @ 0x{xcod_off:06X} 未在 manifest patchAnchors 中登记"
                    )
            else:
                raise ValueError(f"未识别的非空代码段：{sec_name} @ 0x{sec_vma:08X}")

    _store_cached_asm_patches(cache_key, compiled)
    return compiled


def resolve_executable_patches(
    profile: ResolvedProfile,
    manifest: manifest_loader.FirmwareManifest,
    *,
    compile_asm: bool = True,
    use_cache: bool = True,
) -> tuple[PatchEntry, ...]:
    """合并静态 TOML [[patches]] 与 RV32IMC 编译产物，并校验无重复 ID、无字节重叠。"""
    all_patches = list(profile.patches)
    if compile_asm and profile.asm is not None:
        all_patches.extend(compile_asm_patches(profile, manifest, use_cache=use_cache))

    seen_ids: set[str] = set()
    for p in all_patches:
        if p.id in seen_ids:
            raise ValueError(f"{profile.profile_id} 存在重复补丁 ID：{p.id!r}")
        seen_ids.add(p.id)

    sorted_patches = sorted(all_patches, key=lambda p: p.xcod_offset)
    for i in range(1, len(sorted_patches)):
        prev_p, curr_p = sorted_patches[i - 1], sorted_patches[i]
        prev_end = prev_p.xcod_offset + len(prev_p.patch_bytes)
        if curr_p.xcod_offset < prev_end:
            raise ValueError(
                f"{profile.profile_id} 补丁字节区间重叠："
                f"{prev_p.id} (0x{prev_p.xcod_offset:06X}..0x{prev_end - 1:06X}) 与 "
                f"{curr_p.id} (0x{curr_p.xcod_offset:06X})"
            )
    return tuple(sorted_patches)


def apply_xres_silent_pack(xres: bytes) -> tuple[bytes, dict[str, Any]]:
    """原地重定向 XRES 163 项目录表中 7 个活跃提示音至 en_aux_mode.mp3 (0x11003240, 160 B)。

    严禁搬移或增删任何 XRES 目录项，确保 hifi4_iram.bin / hifi4_sram.bin 偏移与内容 100% 零位移。
    """
    orig_entries = fot_tool.parse_xres(xres)
    if len(orig_entries) != XRES_EXPECTED_ENTRY_COUNT:
        raise ValueError(
            f"XRES 目录项数异常：{len(orig_entries)}（期望 {XRES_EXPECTED_ENTRY_COUNT}）"
        )
    by_name = {e.name: e for e in orig_entries}

    silent_target = by_name.get(XRES_SILENT_TARGET_NAME)
    if (
        silent_target is None
        or silent_target.flash_addr != XRES_SILENT_TARGET_FLASH_ADDR
        or silent_target.size != XRES_SILENT_TARGET_SIZE
    ):
        raise ValueError(
            f"XRES 静音目标 {XRES_SILENT_TARGET_NAME} 校验失败：{silent_target!r}"
        )

    dsp_before: dict[str, tuple[int, int, str]] = {}
    for dsp_name, exp_off, exp_size in XRES_PROTECTED_DSP_BINARIES:
        entry = by_name.get(dsp_name)
        if entry is None or entry.offset != exp_off or entry.size != exp_size:
            raise ValueError(
                f"XRES 受保护 DSP 镜像 {dsp_name} 偏移/长度异常：{entry!r}"
            )
        dsp_before[dsp_name] = (
            entry.offset,
            entry.size,
            fot_tool.sha256_hex(xres[entry.offset : entry.offset + entry.size]),
        )

    out = bytearray(xres)
    redirected: list[dict[str, Any]] = []
    for prompt_name in XRES_SILENT_PROMPT_NAMES:
        entry = by_name.get(prompt_name)
        if entry is None:
            raise ValueError(f"XRES 缺少待静音提示音条目：{prompt_name}")
        dir_off = fot_tool.XRES_DIR_HEADER_SIZE + entry.index * fot_tool.XRES_ENTRY_SIZE
        struct.pack_into(
            "<II",
            out,
            dir_off + fot_tool.XRES_ENTRY_NAME_LEN,
            XRES_SILENT_TARGET_FLASH_ADDR,
            XRES_SILENT_TARGET_SIZE,
        )
        redirected.append(
            {
                "index": entry.index,
                "name": entry.name,
                "originalFlashAddrHex": f"0x{entry.flash_addr:08X}",
                "originalSizeBytes": entry.size,
                "newFlashAddrHex": f"0x{XRES_SILENT_TARGET_FLASH_ADDR:08X}",
                "newSizeBytes": XRES_SILENT_TARGET_SIZE,
            }
        )

    new_xres = bytes(out)
    new_entries = fot_tool.parse_xres(new_xres)
    if len(new_entries) != len(orig_entries) or [e.name for e in new_entries] != [
        e.name for e in orig_entries
    ]:
        raise RuntimeError("XRES 静音包自检失败：目录项顺序发生变化")

    new_by_name = {e.name: e for e in new_entries}
    for prompt_name in XRES_SILENT_PROMPT_NAMES:
        e = new_by_name[prompt_name]
        if e.flash_addr != XRES_SILENT_TARGET_FLASH_ADDR or e.size != XRES_SILENT_TARGET_SIZE:
            raise RuntimeError(f"XRES 静音包回读失败：{prompt_name} -> {e!r}")

    dsp_checks: dict[str, bool] = {}
    for dsp_name, (exp_off, exp_size, exp_sha) in dsp_before.items():
        e = new_by_name[dsp_name]
        actual_sha = fot_tool.sha256_hex(new_xres[e.offset : e.offset + e.size])
        ok = (e.offset == exp_off) and (e.size == exp_size) and (actual_sha == exp_sha)
        if not ok:
            raise RuntimeError(f"安全阻断：XRES 静音包影响了受保护 DSP 镜像 {dsp_name}")
        dsp_checks[dsp_name] = True

    changed_bytes = sum(a != b for a, b in zip(xres, new_xres))
    report = {
        "enabled": True,
        "targetName": XRES_SILENT_TARGET_NAME,
        "targetFlashAddrHex": f"0x{XRES_SILENT_TARGET_FLASH_ADDR:08X}",
        "targetSizeBytes": XRES_SILENT_TARGET_SIZE,
        "entryCount": len(new_entries),
        "redirectedCount": len(redirected),
        "changedBytes": changed_bytes,
        "protectedDspUnchanged": dsp_checks,
        "redirectedEntries": redirected,
    }
    return new_xres, report


def export_patch_bundle(
    profile: ResolvedProfile,
    manifest: manifest_loader.FirmwareManifest,
    *,
    enable_xres_silent_pack: bool = False,
    use_cache: bool = True,
) -> dict[str, Any]:
    """导出与 Rust mm3a-fot::patcher PatchBundleSpec 对齐的确定性纯 JSON 补丁包。"""
    ver = manifest.version_by_id(profile.baseline_version)
    if ver is None:
        raise ValueError(f"manifest 未收录基线版本：{profile.baseline_version}")
    resolved_patches = resolve_executable_patches(
        profile, manifest, compile_asm=True, use_cache=use_cache
    )

    v2_rel = manifest.v2_firmware_release
    return {
        "schemaVersion": PATCH_BUNDLE_SCHEMA_VERSION,
        "profileId": profile.profile_id,
        "v2ProfileId": profile.v2_profile_id,
        "buildRevision": v2_rel.build_revision,
        "releaseTag": v2_rel.release_tag,
        "releasedAt": v2_rel.released_at,
        "baselineVersion": profile.baseline_version,
        "baselineSha256": ver.sha256,
        "requiredCaves": list(profile.required_caves),
        "enableXresSilentPack": bool(enable_xres_silent_pack),
        "patches": [
            {
                "id": p.id,
                "module": p.module,
                "anchor": p.anchor,
                "cave": p.cave,
                "xcodOffset": p.xcod_offset,
                "xcodOffsetHex": f"0x{p.xcod_offset:06X}",
                "expectBytesHex": p.expect_bytes.hex(),
                "patchBytesHex": p.patch_bytes.hex(),
            }
            for p in resolved_patches
        ],
    }


def format_patch_bundle_json(bundle: dict[str, Any]) -> str:
    """将 PatchBundleSpec 确定性格式化为与仓库 biome.json（2 空格、100 列宽）逐字节一致的 JSON。"""
    raw = json.dumps(bundle, ensure_ascii=False, indent=2) + "\n"
    caves = bundle.get("requiredCaves")
    if isinstance(caves, list) and caves:
        inline = (
            '  "requiredCaves": ['
            + ", ".join(json.dumps(c, ensure_ascii=False) for c in caves)
            + "],"
        )
        if len(inline) <= 100:
            multiline = (
                '  "requiredCaves": [\n'
                + ",\n".join(f"    {json.dumps(c, ensure_ascii=False)}" for c in caves)
                + "\n  ],"
            )
            raw = raw.replace(multiline, inline, 1)
    return raw


def _load_profile_chain(
    profile_path: Path,
    manifest: manifest_loader.FirmwareManifest,
    _visiting: set[Path] | None = None,
) -> ResolvedProfile:
    resolved_path = profile_path.resolve()
    if not resolved_path.is_file():
        raise FileNotFoundError(f"未找到补丁 Profile：{resolved_path}")

    visiting = set() if _visiting is None else set(_visiting)
    if resolved_path in visiting:
        raise ValueError(f"Profile 继承存在循环引用：{resolved_path}")
    visiting.add(resolved_path)

    data = tomllib.loads(resolved_path.read_text(encoding="utf-8"))
    meta = data.get("profile")
    if not isinstance(meta, dict):
        raise ValueError(f"{resolved_path.name} 缺少 [profile] 表")

    parent: ResolvedProfile | None = None
    extends_ref = meta.get("extends")
    if extends_ref:
        parent_path = (resolved_path.parent / str(extends_ref)).resolve()
        parent = _load_profile_chain(parent_path, manifest, visiting)

    profile_id = str(meta.get("id", "")).strip()
    if not profile_id:
        raise ValueError(f"{resolved_path.name} [profile].id 不能为空")

    v2_profile_id = meta.get("v2_profile_id")
    if not isinstance(v2_profile_id, int) or isinstance(v2_profile_id, bool):
        raise ValueError(f"{resolved_path.name} [profile].v2_profile_id 必须为整数")

    expected_name = manifest.nvram_layout.profile_ids.get(v2_profile_id)
    if expected_name != profile_id:
        raise ValueError(
            f"{resolved_path.name} profile id={profile_id!r} / v2_profile_id={v2_profile_id} "
            f"与 manifest.json nvramLayout.profileIds（{manifest.nvram_layout.profile_ids}）不一致"
        )

    baseline_version = str(meta.get("baseline_version", "")).strip()
    if manifest.version_by_id(baseline_version) is None:
        raise ValueError(
            f"{resolved_path.name} baseline_version={baseline_version!r} 未在 manifest.json 中收录"
        )
    if parent is not None and parent.baseline_version != baseline_version:
        raise ValueError(
            f"{resolved_path.name} 基线版本 {baseline_version} 与父 Profile {parent.profile_id} "
            f"({parent.baseline_version}) 不一致"
        )

    allow_wired_ota = bool(meta.get("allow_wired_ota", False))
    if allow_wired_ota:
        raise ValueError(
            f"安全阻断：{resolved_path.name} 设置了 allow_wired_ota=true（永久禁止有线 USB 刷机，E-15）"
        )

    on_demand_ram_only = bool(meta.get("on_demand_ram_only", False))
    forbidden_bytes = manifest.forbidden_bytes()

    declared_forbidden_list = _parse_cmd_byte_list(
        meta.get("forbidden_commands", []),
        f"{resolved_path.name} [profile].forbidden_commands",
    )
    if declared_forbidden_list:
        missing_forbidden = forbidden_bytes - set(declared_forbidden_list)
        if missing_forbidden:
            missing_str = ", ".join(f"{b:#04x}" for b in sorted(missing_forbidden))
            raise ValueError(
                f"安全阻断：{resolved_path.name} [profile].forbidden_commands 缺少必需禁令：{missing_str}"
            )
    else:
        raise ValueError(
            f"{resolved_path.name} 必须显式声明 [profile].forbidden_commands（包含 0x3A 与 0xF0）"
        )

    for section_key in ("commands", "enabled_commands", "hid_commands", "msc_commands"):
        raw_cmds = data.get(section_key)
        if raw_cmds is None:
            continue
        candidates = raw_cmds.get("enabled", []) if isinstance(raw_cmds, dict) else raw_cmds
        for cmd in _parse_cmd_byte_list(candidates, f"{resolved_path.name} {section_key}"):
            if cmd in forbidden_bytes:
                raise ValueError(
                    f"安全阻断：{resolved_path.name} {section_key} 引用了永久禁用命令 {cmd:#04x}（E-15）"
                )

    modules_table = data.get("modules", {})
    own_modules = list(modules_table.get("enabled", [])) if isinstance(modules_table, dict) else []
    for mod in own_modules:
        mod_lower = str(mod).lower()
        if any(tok in mod_lower for tok in FORBIDDEN_NAME_TOKENS):
            raise ValueError(
                f"安全阻断：{resolved_path.name} 启用了涉及有线刷机的禁用模块：{mod!r}（E-15）"
            )

    caves_table = data.get("caves", {})
    own_caves = list(caves_table.get("required", [])) if isinstance(caves_table, dict) else []
    for cid in own_caves:
        if manifest.cave_by_id(str(cid)) is None:
            raise ValueError(f"{resolved_path.name} 引用了未知洞位 ID：{cid!r}")

    anchors_table = data.get("anchors", {})
    own_anchors = list(anchors_table.get("planned", [])) if isinstance(anchors_table, dict) else []
    for aid in own_anchors:
        if manifest.anchor_by_id(str(aid)) is None:
            raise ValueError(f"{resolved_path.name} 引用了未知锚点 ID：{aid!r}")

    own_asm: AsmBuildSpec | None = None
    if "asm" in data:
        own_asm = _parse_asm_spec(data["asm"], resolved_path.parent, resolved_path.name)
    merged_asm = own_asm if own_asm is not None else (parent.asm if parent else None)

    own_patches: list[PatchEntry] = []
    for idx, raw_p in enumerate(data.get("patches", [])):
        if not isinstance(raw_p, dict):
            raise ValueError(f"{resolved_path.name} patches[{idx}] 必须为表")
        pid = str(raw_p.get("id", "")).strip()
        if not pid:
            raise ValueError(f"{resolved_path.name} patches[{idx}].id 不能为空")

        if "command" in raw_p or "command_hex" in raw_p:
            cmd_val = manifest_loader.parse_hex_int(
                raw_p.get("command", raw_p.get("command_hex")),
                f"{resolved_path.name} patches[{pid}].command",
            )
            if cmd_val in forbidden_bytes:
                raise ValueError(
                    f"安全阻断：{resolved_path.name} 补丁 {pid} 试图挂接永久禁用命令 {cmd_val:#04x}（E-15）"
                )

        desc = str(raw_p.get("description", ""))
        pid_lower = pid.lower()
        mod_name = str(raw_p.get("module", "")).strip()
        if any(tok in pid_lower or tok in mod_name.lower() for tok in FORBIDDEN_NAME_TOKENS):
            raise ValueError(
                f"安全阻断：{resolved_path.name} 补丁 {pid} 命中禁用功能关键词（E-15）"
            )

        xcod_offset = manifest_loader.parse_hex_int(
            raw_p["xcod_offset"], f"{resolved_path.name} patches[{pid}].xcod_offset"
        )
        expect_bytes = manifest_loader.parse_hex_bytes(
            raw_p["expect_bytes"], f"{resolved_path.name} patches[{pid}].expect_bytes"
        )
        patch_bytes = manifest_loader.parse_hex_bytes(
            raw_p["patch_bytes"], f"{resolved_path.name} patches[{pid}].patch_bytes"
        )
        if len(expect_bytes) != len(patch_bytes):
            raise ValueError(
                f"{resolved_path.name} 补丁 {pid} expect_bytes({len(expect_bytes)} B) "
                f"与 patch_bytes({len(patch_bytes)} B) 长度不一致"
            )
        if xcod_offset < 0 or xcod_offset + len(patch_bytes) > manifest_loader.XCOD_PAYLOAD_SIZE:
            raise ValueError(
                f"{resolved_path.name} 补丁 {pid} 越界：0x{xcod_offset:06X}+{len(patch_bytes)}"
            )

        anchor_id = str(raw_p["anchor"]).strip() if raw_p.get("anchor") else None
        if anchor_id is not None:
            anchor = manifest.anchor_by_id(anchor_id)
            if anchor is None:
                raise ValueError(f"{resolved_path.name} 补丁 {pid} 引用未知 anchor：{anchor_id!r}")
            a_end = anchor.xcod_offset + anchor.length_bytes
            if xcod_offset < anchor.xcod_offset or xcod_offset + len(patch_bytes) > a_end:
                raise ValueError(
                    f"{resolved_path.name} 补丁 {pid}（0x{xcod_offset:06X}+{len(patch_bytes)}）"
                    f"超出 anchor {anchor_id} 范围（0x{anchor.xcod_offset:06X}..0x{a_end - 1:06X}）"
                )

        cave_id = str(raw_p["cave"]).strip() if raw_p.get("cave") else None
        if cave_id is not None:
            cave = manifest.cave_by_id(cave_id)
            if cave is None:
                raise ValueError(f"{resolved_path.name} 补丁 {pid} 引用未知 cave：{cave_id!r}")
            if xcod_offset < cave.xcod_start or xcod_offset + len(patch_bytes) - 1 > cave.xcod_end:
                raise ValueError(
                    f"{resolved_path.name} 补丁 {pid}（0x{xcod_offset:06X}+{len(patch_bytes)}）"
                    f"超出 cave {cave_id} 范围（0x{cave.xcod_start:06X}..0x{cave.xcod_end:06X}）"
                )

        own_patches.append(
            PatchEntry(
                id=pid,
                module=mod_name,
                xcod_offset=xcod_offset,
                expect_bytes=expect_bytes,
                patch_bytes=patch_bytes,
                description=desc,
                anchor=anchor_id,
                cave=cave_id,
            )
        )

    def _dedupe(seq: list[str]) -> tuple[str, ...]:
        seen: set[str] = set()
        out: list[str] = []
        for s in seq:
            if s not in seen:
                seen.add(s)
                out.append(s)
        return tuple(out)

    merged_modules = _dedupe((list(parent.enabled_modules) if parent else []) + own_modules)
    merged_caves = _dedupe((list(parent.required_caves) if parent else []) + own_caves)
    merged_anchors = _dedupe((list(parent.planned_anchors) if parent else []) + own_anchors)
    merged_patches = (list(parent.patches) if parent else []) + own_patches
    chain = (parent.inheritance_chain if parent else ()) + (profile_id,)

    cave_objs = [manifest.cave_by_id(cid) for cid in merged_caves]
    cave_objs_sorted = sorted((c for c in cave_objs if c is not None), key=lambda c: c.xcod_start)
    for i in range(1, len(cave_objs_sorted)):
        prev_c, curr_c = cave_objs_sorted[i - 1], cave_objs_sorted[i]
        if curr_c.xcod_start <= prev_c.xcod_end:
            raise ValueError(
                f"{resolved_path.name} 声明的洞位发生重叠：{prev_c.id} 与 {curr_c.id}"
            )

    seen_patch_ids: set[str] = set()
    for p in merged_patches:
        if p.id in seen_patch_ids:
            raise ValueError(f"{resolved_path.name} 合并后存在重复补丁 ID：{p.id!r}")
        seen_patch_ids.add(p.id)
    patches_sorted = sorted(merged_patches, key=lambda p: p.xcod_offset)
    for i in range(1, len(patches_sorted)):
        prev_p, curr_p = patches_sorted[i - 1], patches_sorted[i]
        prev_end = prev_p.xcod_offset + len(prev_p.patch_bytes)
        if curr_p.xcod_offset < prev_end:
            raise ValueError(
                f"{resolved_path.name} 补丁字节区间重叠："
                f"{prev_p.id} (0x{prev_p.xcod_offset:06X}..0x{prev_end - 1:06X}) 与 "
                f"{curr_p.id} (0x{curr_p.xcod_offset:06X})"
            )

    required_cave_set = set(merged_caves)
    for p in merged_patches:
        if p.cave is not None and p.cave not in required_cave_set:
            raise ValueError(
                f"{resolved_path.name} 补丁 {p.id} 使用了未在 [caves].required 声明的洞位：{p.cave}"
            )

    return ResolvedProfile(
        path=resolved_path,
        profile_id=profile_id,
        v2_profile_id=v2_profile_id,
        baseline_version=baseline_version,
        description=str(meta.get("description", "")),
        status=str(meta.get("status", "")),
        allow_wired_ota=allow_wired_ota,
        on_demand_ram_only=on_demand_ram_only,
        declared_forbidden=tuple(sorted(set(declared_forbidden_list))),
        enabled_modules=merged_modules,
        required_caves=merged_caves,
        planned_anchors=merged_anchors,
        patches=tuple(merged_patches),
        inheritance_chain=chain,
        asm=merged_asm,
    )


def load_profile(
    profile_path: Path,
    manifest: manifest_loader.FirmwareManifest | None = None,
) -> ResolvedProfile:
    mf = manifest_loader.load_manifest() if manifest is None else manifest
    return _load_profile_chain(profile_path, mf)


def validate_all_profiles(
    profiles_dir: Path,
    manifest: manifest_loader.FirmwareManifest,
) -> list[ResolvedProfile]:
    toml_files = sorted(profiles_dir.glob("*.toml"))
    if not toml_files:
        raise FileNotFoundError(f"在 {profiles_dir} 中未找到任何 Profile TOML 文件")
    return [load_profile(path, manifest) for path in toml_files]


def build_patched_fot(
    profile: ResolvedProfile,
    baseline_bytes: bytes,
    manifest: manifest_loader.FirmwareManifest,
    *,
    verify_baseline_sha: bool = True,
    xres_silent_pack: bool = False,
    use_cache: bool = True,
) -> tuple[bytes, dict[str, Any]]:
    """执行 6 重静态安全门禁并构建补丁 .fot，返回 (rebuilt_fot_bytes, audit_manifest)。"""
    # 门禁 1：基线 .fot 全套 E-10 完整性与 SHA-256 精确匹配
    baseline_img = fot_tool.parse_fot(baseline_bytes)
    if baseline_img.rom_product_id != manifest.rom_product_id:
        raise ValueError(
            f"基线 ROM Product ID 异常：{baseline_img.rom_product_id:#010x}"
        )
    expected_ver = manifest.version_by_id(profile.baseline_version)
    if expected_ver is None:
        raise ValueError(f"manifest 中未收录基线版本：{profile.baseline_version}")
    if verify_baseline_sha and baseline_img.fot_sha256 != expected_ver.sha256:
        raise ValueError(
            f"基线 SHA-256 与 manifest v{expected_ver.version} 不匹配："
            f"预期 {expected_ver.sha256}，实际 {baseline_img.fot_sha256}"
        )

    # 门禁 2：禁止引用 forbiddenCommands（load_profile 已强制拦截，此处二次确认）
    if profile.allow_wired_ota:
        raise ValueError("安全阻断：禁止开放有线 USB OTA（E-15）")
    missing_forbidden = manifest.forbidden_bytes() - set(profile.declared_forbidden)
    if missing_forbidden:
        raise ValueError(f"安全阻断：Profile 未声明必需禁令：{missing_forbidden}")

    # 门禁 3：所有声明洞位在基线 XCOD 中 100% 全零且互不重叠
    cave_stats: list[dict[str, Any]] = []
    for cid in profile.required_caves:
        cave = manifest.cave_by_id(cid)
        if cave is None:
            raise ValueError(f"未知洞位 ID：{cid}")
        window = baseline_img.xcod[cave.xcod_start : cave.xcod_end + 1]
        nonzero = sum(1 for b in window if b != 0)
        if nonzero != 0:
            raise ValueError(
                f"洞位冲突：{cave.id} (0x{cave.xcod_start:06X}..0x{cave.xcod_end:06X}) "
                f"在基线 XCOD 中并非全零（{nonzero} B 非零）"
            )
        cave_stats.append(
            {
                "id": cave.id,
                "xcodStartHex": f"0x{cave.xcod_start:06X}",
                "xcodEndHex": f"0x{cave.xcod_end:06X}",
                "capacityBytes": cave.size_bytes,
                "usedBytes": 0,
                "utilizationPct": 0.0,
            }
        )
    cave_stat_by_id = {c["id"]: c for c in cave_stats}

    # 门禁 4：编译 RV32IMC 源码、逐条核验 expect_bytes 与基线原字节 100% 匹配并应用补丁
    executable_patches = resolve_executable_patches(
        profile, manifest, compile_asm=True, use_cache=use_cache
    )
    patched_xcod = bytearray(baseline_img.xcod)
    applied_records: list[dict[str, Any]] = []
    total_changed_bytes = 0

    for patch in executable_patches:
        actual = bytes(patched_xcod[patch.xcod_offset : patch.xcod_offset + len(patch.expect_bytes)])
        if actual != patch.expect_bytes:
            raise ValueError(
                f"补丁原字节不匹配（拒绝盲打）：{patch.id} @ 0x{patch.xcod_offset:06X} "
                f"预期 {patch.expect_bytes.hex()}，基线实际 {actual.hex()}"
            )
        patched_xcod[patch.xcod_offset : patch.xcod_offset + len(patch.patch_bytes)] = patch.patch_bytes
        changed = sum(a != b for a, b in zip(patch.expect_bytes, patch.patch_bytes))
        total_changed_bytes += changed
        if patch.cave is not None and patch.cave in cave_stat_by_id:
            st = cave_stat_by_id[patch.cave]
            st["usedBytes"] += len(patch.patch_bytes)
            st["utilizationPct"] = round(st["usedBytes"] / st["capacityBytes"] * 100.0, 2)
        runtime_va = _xcod_offset_to_runtime_va(patch.xcod_offset)
        applied_records.append(
            {
                "id": patch.id,
                "module": patch.module,
                "anchor": patch.anchor,
                "cave": patch.cave,
                "xcodOffsetHex": f"0x{patch.xcod_offset:06X}",
                "runtimeVaHex": f"0x{runtime_va:08X}",
                "lengthBytes": len(patch.patch_bytes),
                "changedBytes": changed,
                "expectHex": patch.expect_bytes.hex(),
                "patchHex": patch.patch_bytes.hex(),
            }
        )

    # 可选 XRES 静音包（默认关闭，仅原地改 7 条目录项，严禁移动 DSP 固件）
    new_xres_bytes: bytes | None = None
    xres_silent_report: dict[str, Any] = {"enabled": False}
    if xres_silent_pack:
        new_xres_bytes, xres_silent_report = apply_xres_silent_pack(baseline_img.xres)

    # 门禁 5 & 6：调用 mm3a_fot_tool 重打包并完整回读校验不可变区 100% 字节零改动
    new_xcod_bytes = bytes(patched_xcod)
    rebuilt_bytes = fot_tool.repack_fot(baseline_bytes, new_xcod_bytes, new_xres=new_xres_bytes)
    if len(rebuilt_bytes) % FOT_BLOCK_SIZE != 0:
        raise RuntimeError(
            f"重打包产物长度未按 {FOT_BLOCK_SIZE} B 块对齐：{len(rebuilt_bytes)} B"
        )
    rebuilt_img = fot_tool.parse_fot(rebuilt_bytes)

    immutable_checks = {
        "boot_loader": rebuilt_img.boot_loader == baseline_img.boot_loader,
        "boot_header": rebuilt_img.boot_header == baseline_img.boot_header,
        "info_block": rebuilt_img.info_block == baseline_img.info_block,
        "xres": (
            rebuilt_img.xres == new_xres_bytes
            if xres_silent_pack
            else rebuilt_img.xres == baseline_img.xres
        ),
    }
    violated = [k for k, ok in immutable_checks.items() if not ok]
    if violated:
        raise RuntimeError(f"安全阻断：不可变分区校验失败：{', '.join(violated)}")
    if rebuilt_img.xcod != new_xcod_bytes:
        raise RuntimeError("重打包回读自检失败：解出的 XCOD 与补丁字节不一致")

    v2_rel = manifest.v2_firmware_release
    audit = {
        "schemaVersion": 1,
        "profileId": profile.profile_id,
        "v2ProfileId": profile.v2_profile_id,
        "buildRevision": v2_rel.build_revision,
        "releaseTag": v2_rel.release_tag,
        "releasedAt": v2_rel.released_at,
        "inheritanceChain": list(profile.inheritance_chain),
        "baselineVersion": profile.baseline_version,
        "baselineSha256": baseline_img.fot_sha256,
        "outputSha256": rebuilt_img.fot_sha256,
        "outputSizeBytes": len(rebuilt_bytes),
        "forbiddenCommandsEnforced": [f"0x{b:02X}" for b in profile.declared_forbidden],
        "onDemandRamOnly": profile.on_demand_ram_only,
        "xresSilentPack": xres_silent_report,
        "appliedPatchCount": len(applied_records),
        "totalChangedBytes": total_changed_bytes,
        "immutableRegionsUnchanged": immutable_checks,
        "caveOccupancy": cave_stats,
        "appliedPatches": applied_records,
    }
    return rebuilt_bytes, audit


def _cmd_validate_profiles(profiles_dir: Path, profile_path: Path | None, manifest_path: Path) -> int:
    manifest = manifest_loader.load_manifest(manifest_path, repo_root=REPO_ROOT)
    profiles = (
        [load_profile(profile_path, manifest)]
        if profile_path is not None
        else validate_all_profiles(profiles_dir, manifest)
    )
    has_llvm = llvm_toolchain_available()
    mode_desc = "含 RV32IMC 汇编编译与洞位上限核验" if has_llvm else "仅静态元数据/源码存在性核验（未检测到 clang/ld.lld）"
    print(f"✓ 全部 {len(profiles)} 份声明式补丁 Profile 校验通过（对照 {manifest_path.name}，{mode_desc}）：")
    for p in profiles:
        patches = resolve_executable_patches(p, manifest, compile_asm=has_llvm)
        changed = sum(
            sum(a != b for a, b in zip(item.expect_bytes, item.patch_bytes))
            for item in patches
        )
        print(
            f"  - {p.profile_id:<10} v2_profile_id={p.v2_profile_id}  "
            f"baseline=v{p.baseline_version}  继承链={' -> '.join(p.inheritance_chain)}  "
            f"洞位={list(p.required_caves)}  可执行补丁={len(patches)} 条（改 {changed} B）  "
            f"禁令={[f'0x{b:02X}' for b in p.declared_forbidden]}"
        )
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="MOONDROP MM3A 声明式固件补丁构建、RV32IMC 编译与静态安全门禁工具"
    )
    parser.add_argument(
        "--manifest",
        type=Path,
        default=DEFAULT_MANIFEST,
        help="固件基线台账路径（默认 firmware/baselines/manifest.json）",
    )
    parser.add_argument(
        "--profiles-dir",
        type=Path,
        default=DEFAULT_PROFILES_DIR,
        help="声明式 Profile TOML 目录（默认 firmware/patches/profiles）",
    )
    parser.add_argument(
        "--validate-profiles",
        action="store_true",
        help="无需官方 .fot 文件，校验全部（或指定 --profile）TOML、汇编洞位上限与禁令规则",
    )
    parser.add_argument(
        "--profile",
        type=Path,
        default=None,
        help="目标补丁 Profile TOML 路径",
    )
    parser.add_argument(
        "--baseline",
        type=Path,
        default=None,
        help="官方基线 .fot 文件路径（例如 MM3A-1.2.5.fot）",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=None,
        help="输出补丁 .fot 路径（--dry-run 模式下不落盘）",
    )
    parser.add_argument(
        "--manifest-out",
        type=Path,
        default=None,
        help="可选：输出结构化审计清单 JSON 路径",
    )
    parser.add_argument(
        "--export-bundle",
        type=Path,
        default=None,
        help="可选：导出确定性 PatchBundleSpec 纯 JSON 补丁包（供 Rust mm3a-fot::patcher 离线使用）",
    )
    parser.add_argument(
        "--xres-silent-pack",
        action="store_true",
        help="可选（默认关闭）：原地重定向 XRES 7 个提示音条目至 en_aux_mode.mp3 (160 B)",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="仅执行全量静态安全门禁与内存重打包回读自检，不写入 --out 固件文件",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    try:
        if args.validate_profiles:
            return _cmd_validate_profiles(args.profiles_dir, args.profile, args.manifest)

        manifest = manifest_loader.load_manifest(args.manifest, repo_root=REPO_ROOT)

        # 纯导出 PatchBundleSpec 模式（无需官方 .fot 基线文件）
        if args.export_bundle is not None and args.baseline is None and args.out is None and not args.dry_run:
            if args.profile is None:
                parser.error("--export-bundle 必须指定 --profile")
            profile = load_profile(args.profile, manifest)
            bundle = export_patch_bundle(
                profile, manifest, enable_xres_silent_pack=bool(args.xres_silent_pack)
            )
            args.export_bundle.parent.mkdir(parents=True, exist_ok=True)
            args.export_bundle.write_text(
                format_patch_bundle_json(bundle),
                encoding="utf-8",
            )
            print(
                f"✓ 已导出 PatchBundleSpec：{args.export_bundle} "
                f"（profile={profile.profile_id}, patches={len(bundle['patches'])}, "
                f"xresSilentPack={bundle['enableXresSilentPack']}）"
            )
            return 0

        if args.profile is None or args.baseline is None or (args.out is None and not args.dry_run):
            parser.error("构建模式必须指定 --profile、--baseline 以及 --out（或使用 --dry-run）")

        profile = load_profile(args.profile, manifest)
        baseline_bytes = args.baseline.read_bytes()
        rebuilt_bytes, audit = build_patched_fot(
            profile,
            baseline_bytes,
            manifest,
            xres_silent_pack=bool(args.xres_silent_pack),
        )
        audit["dryRun"] = bool(args.dry_run)

        if not args.dry_run and args.out is not None:
            args.out.parent.mkdir(parents=True, exist_ok=True)
            args.out.write_bytes(rebuilt_bytes)
            print(f"✓ 已写出补丁固件：{args.out}（{len(rebuilt_bytes)} B，SHA-256={audit['outputSha256']}）")
        else:
            print(
                f"✓ [DRY-RUN] 全部 6 项静态门禁与内存重打包回读通过（未写入 .fot，"
                f"预期 SHA-256={audit['outputSha256']}）"
            )

        print(
            f"  Profile={profile.profile_id} (v2_profile_id={profile.v2_profile_id})  "
            f"基线=v{profile.baseline_version}  补丁={audit['appliedPatchCount']} 条 / "
            f"改动 {audit['totalChangedBytes']} B  "
            f"XRES静音包={bool(args.xres_silent_pack)}  "
            f"不可变区校验={audit['immutableRegionsUnchanged']}"
        )

        if args.manifest_out is not None:
            args.manifest_out.parent.mkdir(parents=True, exist_ok=True)
            args.manifest_out.write_text(
                json.dumps(audit, ensure_ascii=False, indent=2) + "\n",
                encoding="utf-8",
            )
            print(f"✓ 已写出审计清单：{args.manifest_out}")

        if args.export_bundle is not None:
            bundle = export_patch_bundle(
                profile, manifest, enable_xres_silent_pack=bool(args.xres_silent_pack)
            )
            args.export_bundle.parent.mkdir(parents=True, exist_ok=True)
            args.export_bundle.write_text(
                format_patch_bundle_json(bundle),
                encoding="utf-8",
            )
            print(f"✓ 已导出 PatchBundleSpec：{args.export_bundle}")
        return 0
    except Exception as exc:  # noqa: BLE001
        print(f"✗ 构建/校验失败：{exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
