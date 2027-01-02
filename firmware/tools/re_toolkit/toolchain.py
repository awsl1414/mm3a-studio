"""本地逆向工具链探测（Ghidra 12.2 / rizin / Capstone / llvm-objdump）与基线/补丁 XCOD 缓存管理。"""
from __future__ import annotations

from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent.parent
REPO_ROOT = TOOLS_DIR.parent.parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import manifest_loader  # noqa: E402
import mm3a_fot_tool as fot_tool  # noqa: E402
from .memory_map import (  # noqa: E402
    RAM_DATA_SIZE,
    RAM_DATA_XCOD_OFFSET,
    RAM_RELOC_SIZE,
    RAM_RELOC_XCOD_OFFSET,
)

DEFAULT_CACHE_ROOT = REPO_ROOT / ".cache" / "re"
BUNDLES_DIR = REPO_ROOT / "firmware" / "patches" / "bundles"
VALID_PROFILES = ("stock", "v2-lite", "v2-full", "v2-debug")


@dataclass(frozen=True)
class ToolchainStatus:
    ghidra_headless: Path | None
    ghidra_version: str | None
    ghidra_java_min: int | None
    java_home: Path | None
    java_major: int | None
    rizin_bin: Path | None
    rizin_version: str | None
    rizin_riscv_supported: bool
    capstone_version: str | None
    llvm_objdump: Path | None
    preferred_disasm_backend: str | None

    def to_dict(self) -> dict[str, Any]:
        return {
            "ghidra": {
                "available": self.ghidra_headless is not None,
                "path": str(self.ghidra_headless) if self.ghidra_headless else None,
                "version": self.ghidra_version,
                "java_min": self.ghidra_java_min,
                "java_home": str(self.java_home) if self.java_home else None,
                "java_major": self.java_major,
            },
            "rizin": {
                "available": self.rizin_bin is not None,
                "path": str(self.rizin_bin) if self.rizin_bin else None,
                "version": self.rizin_version,
                "riscv_plugin": self.rizin_riscv_supported,
            },
            "capstone": {
                "available": self.capstone_version is not None,
                "version": self.capstone_version,
            },
            "llvm_objdump": {
                "available": self.llvm_objdump is not None,
                "path": str(self.llvm_objdump) if self.llvm_objdump else None,
            },
            "preferred_disasm_backend": self.preferred_disasm_backend,
        }


def _find_ghidra_headless() -> tuple[Path | None, str | None, int | None]:
    candidates: list[Path] = []
    env_headless = os.environ.get("GHIDRA_ANALYZE_HEADLESS")
    if env_headless:
        candidates.append(Path(env_headless))
    env_home = os.environ.get("GHIDRA_HOME")
    if env_home:
        candidates.append(Path(env_home) / "support" / "analyzeHeadless")
    which_path = shutil.which("analyzeHeadless")
    if which_path:
        candidates.append(Path(which_path))
    candidates.extend(
        [
            Path("/opt/homebrew/opt/ghidra/libexec/support/analyzeHeadless"),
            Path("/usr/local/opt/ghidra/libexec/support/analyzeHeadless"),
        ]
    )

    for cand in candidates:
        if cand.is_file() and os.access(cand, os.X_OK):
            version, java_min = _read_ghidra_props(cand)
            return cand, version, java_min
    return None, None, None


def _read_ghidra_props(headless_path: Path) -> tuple[str | None, int | None]:
    app_props = headless_path.resolve().parent.parent / "Ghidra" / "application.properties"
    if not app_props.is_file():
        return None, None
    version: str | None = None
    java_min: int | None = None
    for line in app_props.read_text(encoding="utf-8", errors="replace").splitlines():
        if line.startswith("application.version="):
            version = line.split("=", 1)[1].strip()
        elif line.startswith("application.java.min="):
            raw = line.split("=", 1)[1].strip()
            if raw.isdigit():
                java_min = int(raw)
    return version, java_min


def _probe_jdk_major(java_home: Path) -> int | None:
    java_bin = java_home / "bin" / "java"
    if not (java_bin.is_file() and os.access(java_bin, os.X_OK)):
        return None
    try:
        proc = subprocess.run([str(java_bin), "-version"], capture_output=True, text=True, check=False, timeout=5)
        text = (proc.stderr or "") + "\n" + (proc.stdout or "")
        match = re.search(r'version\s+"(\d+)(?:\.\d+)*', text)
        if match:
            return int(match.group(1))
    except (OSError, subprocess.SubprocessError):
        pass
    return None


def _find_compatible_java_home(min_major: int | None) -> tuple[Path | None, int | None]:
    """自动探测满足 Ghidra application.java.min 要求的 JDK（避免 LaunchSupport 阻塞等待 stdin）。"""
    required = min_major or 21
    candidates: list[Path] = []
    for env_key in ("GHIDRA_JAVA_HOME", "JAVA_HOME"):
        val = os.environ.get(env_key)
        if val:
            candidates.append(Path(val))
    for brew_root in (Path("/opt/homebrew/opt"), Path("/usr/local/opt")):
        for name in (f"openjdk@{required}", "openjdk@25", "openjdk", "openjdk@21"):
            candidates.append(brew_root / name / "libexec" / "openjdk.jdk" / "Contents" / "Home")
            candidates.append(brew_root / name)
    jvm_root = Path("/Library/Java/JavaVirtualMachines")
    if jvm_root.is_dir():
        for entry in sorted(jvm_root.iterdir(), reverse=True):
            candidates.append(entry / "Contents" / "Home")

    best_fallback: tuple[Path | None, int | None] = (None, None)
    seen: set[Path] = set()
    for cand in candidates:
        resolved = cand.resolve() if cand.exists() else cand
        if resolved in seen:
            continue
        seen.add(resolved)
        major = _probe_jdk_major(resolved)
        if major is None:
            continue
        if major >= required:
            return resolved, major
        if best_fallback[1] is None or major > best_fallback[1]:
            best_fallback = (resolved, major)
    return best_fallback


def _probe_rizin() -> tuple[Path | None, str | None, bool]:
    candidates: list[Path] = []
    env_rz = os.environ.get("RIZIN_BIN")
    if env_rz:
        candidates.append(Path(env_rz))
    which_rz = shutil.which("rizin")
    if which_rz:
        candidates.append(Path(which_rz))
    candidates.extend([Path("/opt/homebrew/bin/rizin"), Path("/usr/local/bin/rizin")])

    rz_path: Path | None = None
    for cand in candidates:
        if cand.is_file() and os.access(cand, os.X_OK):
            rz_path = cand
            break
    if rz_path is None:
        return None, None, False

    version: str | None = None
    try:
        proc = subprocess.run([str(rz_path), "-v"], capture_output=True, text=True, check=False, timeout=5)
        match = re.search(r"rizin\s+([0-9]+\.[0-9]+(?:\.[0-9]+)?)", proc.stdout or proc.stderr)
        if match:
            version = match.group(1)
    except (OSError, subprocess.SubprocessError):
        pass

    riscv_ok = False
    rz_asm = rz_path.parent / "rz-asm"
    if rz_asm.is_file() and os.access(rz_asm, os.X_OK):
        try:
            proc = subprocess.run([str(rz_asm), "-L"], capture_output=True, text=True, check=False, timeout=5)
            for line in proc.stdout.splitlines():
                cols = line.split()
                if len(cols) >= 3 and any(c.lower() == "riscv" for c in cols[1:4]):
                    riscv_ok = True
                    break
        except (OSError, subprocess.SubprocessError):
            pass
    return rz_path, version, riscv_ok


def _probe_capstone() -> str | None:
    try:
        import capstone  # noqa: PLC0415

        return getattr(capstone, "__version__", "unknown")
    except ImportError:
        return None


def _find_llvm_objdump() -> Path | None:
    candidates: list[Path] = []
    which_obj = shutil.which("llvm-objdump")
    if which_obj:
        candidates.append(Path(which_obj))
    candidates.extend(
        [
            Path("/opt/homebrew/opt/llvm/bin/llvm-objdump"),
            Path("/usr/local/opt/llvm/bin/llvm-objdump"),
        ]
    )
    for cand in candidates:
        if cand.is_file() and os.access(cand, os.X_OK):
            return cand
    return None


def detect_toolchain() -> ToolchainStatus:
    ghidra_path, ghidra_ver, ghidra_java_min = _find_ghidra_headless()
    java_home, java_major = _find_compatible_java_home(ghidra_java_min)
    rz_path, rz_ver, rz_riscv = _probe_rizin()
    cap_ver = _probe_capstone()
    llvm_obj = _find_llvm_objdump()

    if rz_path is not None and rz_riscv:
        preferred = "rizin"
    elif cap_ver is not None:
        preferred = "capstone"
    elif llvm_obj is not None:
        preferred = "llvm-objdump"
    else:
        preferred = None

    return ToolchainStatus(
        ghidra_headless=ghidra_path,
        ghidra_version=ghidra_ver,
        ghidra_java_min=ghidra_java_min,
        java_home=java_home,
        java_major=java_major,
        rizin_bin=rz_path,
        rizin_version=rz_ver,
        rizin_riscv_supported=rz_riscv,
        capstone_version=cap_ver,
        llvm_objdump=llvm_obj,
        preferred_disasm_backend=preferred,
    )


def resolve_main_worktree_root(repo_root: Path = REPO_ROOT) -> Path | None:
    """若当前仓库位于 git 子 worktree，返回主 worktree 根目录；否则返回 None。"""
    try:
        probe = subprocess.run(
            ["git", "rev-parse", "--git-common-dir"],
            cwd=repo_root,
            capture_output=True,
            text=True,
            check=False,
            timeout=3,
        )
        if probe.returncode == 0 and probe.stdout.strip():
            common_dir = Path(probe.stdout.strip())
            if not common_dir.is_absolute():
                common_dir = (repo_root / common_dir).resolve()
            else:
                common_dir = common_dir.resolve()
            if common_dir.name == ".git":
                main_root = common_dir.parent.resolve()
                if main_root != repo_root.resolve():
                    return main_root
    except (OSError, subprocess.SubprocessError):
        pass
    return None


def resolve_baseline_fot(cli_fot: Path | None = None) -> tuple[Path | None, str | None]:
    """按优先级查找并校验官方 MM3A-1.2.5.fot 基线路径（支持 git worktree 回退与 Studio 本地缓存）。"""
    manifest = manifest_loader.load_manifest()
    baseline = manifest.baseline_version()
    filename = baseline.local_file

    candidates: list[Path] = []
    if cli_fot is not None:
        candidates.append(cli_fot)
    else:
        env_dir = os.environ.get("MM3A_OFFICIAL_FW_DIR")
        if env_dir:
            candidates.append(Path(env_dir) / filename)
        candidates.append(REPO_ROOT / "firmware" / "assets" / "official" / filename)

        main_root = resolve_main_worktree_root()
        if main_root is not None:
            candidates.append(main_root / "firmware" / "assets" / "official" / filename)

        # 本机 MM3A Studio 匿名下载缓存回退
        home = Path.home()
        candidates.append(home / "Library" / "Application Support" / "com.mm3a.studio" / "firmware" / "official" / filename)
        candidates.append(home / ".local" / "share" / "com.mm3a.studio" / "firmware" / "official" / filename)

    for cand in candidates:
        if cand.is_file():
            sha = hashlib.sha256(cand.read_bytes()).hexdigest()
            return cand.resolve(), sha
    return None, None


def resolve_cache_dir(
    sha256_hex: str | None = None,
    *,
    for_write: bool = False,
    repo_root: Path | None = None,
) -> Path:
    """返回 `.cache/re/<sha256[:12]>` 缓存目录（自动感知 git worktree，优先共享主仓 `.cache/re`）。"""
    if sha256_hex is None:
        manifest = manifest_loader.load_manifest()
        sha256_hex = manifest.baseline_version().sha256
    sha12 = sha256_hex[:12]

    env_cache = os.environ.get("MM3A_RE_CACHE_DIR")
    if env_cache:
        return Path(env_cache) / sha12

    cur_root = repo_root if repo_root is not None else REPO_ROOT
    local_base = cur_root / ".cache" / "re"
    local_dir = local_base / sha12
    main_root = resolve_main_worktree_root(cur_root)

    if for_write:
        if main_root is not None:
            main_base = main_root / ".cache" / "re"
            # 若子 worktree 尚无本地独立目录，直接落盘至主仓 `.cache/re` 并建立零拷贝符号链接
            if not local_base.exists() and not local_base.is_symlink():
                main_base.mkdir(parents=True, exist_ok=True)
                local_base.parent.mkdir(parents=True, exist_ok=True)
                try:
                    os.symlink(main_base, local_base, target_is_directory=True)
                except OSError:
                    return main_base / sha12
                return main_base / sha12
            if local_base.is_symlink():
                return main_base / sha12
        return local_dir

    # 只读查询：先看当前 worktree，缺失时自动回退至主仓 `.cache/re/<sha12>`
    if (local_dir / "index.sqlite").is_file() or (local_dir / "xcod.bin").is_file():
        return local_dir
    if main_root is not None:
        main_dir = main_root / ".cache" / "re" / sha12
        if (main_dir / "index.sqlite").is_file() or (main_dir / "xcod.bin").is_file() or main_dir.is_dir():
            return main_dir
    return local_dir


def ensure_stock_xcod(fot_path: Path, cache_dir: Path) -> tuple[Path, bytes, str]:
    """从官方 .fot 解密提取 XCOD 及 BT8961B 重定位分片到 gitignored 缓存目录。"""
    raw_fot = fot_path.read_bytes()
    fot_img = fot_tool.parse_fot(raw_fot)
    xcod_bytes = fot_img.xcod

    cache_dir.mkdir(parents=True, exist_ok=True)
    xcod_path = cache_dir / "xcod.bin"
    ram_low_path = cache_dir / "ram_low.bin"
    ram_data_path = cache_dir / "ram_data.bin"
    ram_reloc_path = cache_dir / "ram_reloc.bin"

    if not xcod_path.is_file() or xcod_path.read_bytes() != xcod_bytes:
        xcod_path.write_bytes(xcod_bytes)
    ram_low_slice = xcod_bytes[:RAM_DATA_XCOD_OFFSET]
    ram_data_slice = xcod_bytes[RAM_DATA_XCOD_OFFSET : RAM_DATA_XCOD_OFFSET + RAM_DATA_SIZE]
    ram_reloc_slice = xcod_bytes[RAM_RELOC_XCOD_OFFSET : RAM_RELOC_XCOD_OFFSET + RAM_RELOC_SIZE]

    if not ram_low_path.is_file() or ram_low_path.read_bytes() != ram_low_slice:
        ram_low_path.write_bytes(ram_low_slice)
    if not ram_data_path.is_file() or ram_data_path.read_bytes() != ram_data_slice:
        ram_data_path.write_bytes(ram_data_slice)
    if not ram_reloc_path.is_file() or ram_reloc_path.read_bytes() != ram_reloc_slice:
        ram_reloc_path.write_bytes(ram_reloc_slice)

    return xcod_path, xcod_bytes, fot_img.fot_sha256


_HEX_DIGITS = frozenset("0123456789abcdefABCDEF")


def _decode_strict_hex(value: object, field_name: str, patch_id: object) -> bytes:
    if not isinstance(value, str):
        raise ValueError(f"补丁 {patch_id} 缺少或非法的字符串字段 {field_name}")
    if len(value) % 2 != 0 or any(ch not in _HEX_DIGITS for ch in value):
        raise ValueError(f"补丁 {patch_id} 字段 {field_name} 非合法偶数位十六进制字符串：{value!r}")
    return bytes.fromhex(value)


def apply_patch_bundle_to_xcod(stock_xcod: bytes, bundle_path: Path) -> bytes:
    """将 firmware/patches/bundles/<profile>.json 确定性补丁增量应用到原厂 XCOD（校验 expectBytesHex）。"""
    spec = json.loads(bundle_path.read_text(encoding="utf-8"))
    patched = bytearray(stock_xcod)
    for entry in spec.get("patches", []):
        patch_id = entry.get("id")
        off = int(entry["xcodOffset"])
        expect = _decode_strict_hex(entry.get("expectBytesHex"), "expectBytesHex", patch_id)
        patch = _decode_strict_hex(entry.get("patchBytesHex"), "patchBytesHex", patch_id)
        if len(expect) != len(patch):
            raise ValueError(f"补丁 {patch_id} expectBytesHex/patchBytesHex 长度不一致")
        actual = bytes(patched[off : off + len(expect)])
        if actual != expect:
            raise ValueError(
                f"补丁 {patch_id} @ {off:#x} expectBytesHex 不匹配："
                f"期望 {expect.hex()}，实际 {actual.hex()}"
            )
        patched[off : off + len(patch)] = patch
    return bytes(patched)


def ensure_patched_xcod(
    profile: str,
    stock_xcod: bytes,
    cache_dir: Path,
    bundles_dir: Path = BUNDLES_DIR,
) -> tuple[Path, bytes]:
    """合成并缓存指定档位（v2-lite / v2-full / v2-debug）的 XCOD 二进制，毫秒级返回。"""
    if profile not in ("v2-lite", "v2-full", "v2-debug"):
        raise ValueError(f"不支持的补丁档位：{profile!r}（仅支持 v2-lite / v2-full / v2-debug）")
    bundle_path = bundles_dir / f"{profile}.json"
    if not bundle_path.is_file():
        raise FileNotFoundError(f"未找到预编译补丁契约：{bundle_path}")

    bundle_sha = hashlib.sha256(bundle_path.read_bytes()).hexdigest()[:12]
    patched_dir = cache_dir / "patched"
    patched_dir.mkdir(parents=True, exist_ok=True)
    out_path = patched_dir / f"{profile}_{bundle_sha}_xcod.bin"
    if out_path.is_file() and out_path.stat().st_size == len(stock_xcod):
        return out_path, out_path.read_bytes()

    patched_bytes = apply_patch_bundle_to_xcod(stock_xcod, bundle_path)
    out_path.write_bytes(patched_bytes)
    return out_path, patched_bytes
