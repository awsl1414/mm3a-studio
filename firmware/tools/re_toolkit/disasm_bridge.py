"""亚秒级 RV32IMC 反汇编与原厂/补丁（v2-lite / v2-full / v2-debug）并排差异引擎。

后端优先级（`--backend auto`）：
  1. `rizin`（当本地 rizin 构建包含 `riscv` 架构插件时优先使用）
  2. `capstone`（`uv --group sim` 内置 Capstone 5 RV32IMC，进程内 < 5 ms，兼容 Bluetrum 私有指令）
  3. `llvm-objdump`（Homebrew LLVM 兜底）
"""
from __future__ import annotations

from dataclasses import dataclass
import json
from pathlib import Path
import re
import struct
import subprocess
import tempfile
from typing import Any

from .memory_map import RAM_DATA_VA, RAM_LOW_INIT_VA, RAM_RELOC_VA, va_to_xcod_offset
from .toolchain import ToolchainStatus, detect_toolchain

OBJDUMP_LINE_RE = re.compile(r"^\s*([0-9a-fA-F]+):\s+((?:[0-9a-fA-F]{2}\s+)+)\s*(.+?)\s*$")
BRANCH_TARGET_HEX_RE = re.compile(r"\b(0x[0-9a-fA-F]+)\b")


@dataclass(frozen=True)
class DisasmLine:
    addr: int
    size: int
    hex_bytes: str
    disasm: str
    symbol: str | None = None
    target_symbol: str | None = None

    def to_dict(self) -> dict[str, Any]:
        out: dict[str, Any] = {
            "addr": f"0x{self.addr:08x}",
            "size": self.size,
            "bytes": self.hex_bytes,
            "disasm": self.disasm,
        }
        if self.symbol:
            out["symbol"] = self.symbol
        if self.target_symbol:
            out["target_symbol"] = self.target_symbol
        return out


def _annotate_lines(lines: list[DisasmLine], sym_by_addr: dict[int, str] | None) -> list[DisasmLine]:
    if not sym_by_addr:
        return lines
    out: list[DisasmLine] = []
    for item in lines:
        sym = sym_by_addr.get(item.addr)
        target_sym: str | None = None
        for match in BRANCH_TARGET_HEX_RE.finditer(item.disasm):
            try:
                val = int(match.group(1), 16)
            except ValueError:
                continue
            if val in sym_by_addr:
                target_sym = sym_by_addr[val]
                break
        out.append(
            DisasmLine(
                addr=item.addr,
                size=item.size,
                hex_bytes=item.hex_bytes,
                disasm=item.disasm,
                symbol=sym,
                target_symbol=target_sym,
            )
        )
    return out


def _disasm_via_rizin(
    rizin_bin: Path,
    slice_bytes: bytes,
    start_va: int,
    count: int,
) -> list[DisasmLine]:
    with tempfile.NamedTemporaryFile(suffix=".bin") as tmp:
        tmp.write(slice_bytes)
        tmp.flush()
        cmd = [
            str(rizin_bin),
            "-q",
            "-N",
            "-a",
            "riscv",
            "-b",
            "32",
            "-m",
            f"0x{start_va:x}",
            "-e",
            "scr.color=0",
            "-c",
            f"pdj {count} @ 0x{start_va:x}",
            tmp.name,
        ]
        proc = subprocess.run(cmd, capture_output=True, text=True, check=False, timeout=15)
        if proc.returncode != 0 or "cannot set 'riscv'" in proc.stderr:
            raise RuntimeError(f"rizin RV32IMC 反汇编失败：{proc.stderr.strip()}")
        raw_items = json.loads(proc.stdout)
        lines: list[DisasmLine] = []
        for entry in raw_items:
            lines.append(
                DisasmLine(
                    addr=int(entry["offset"]),
                    size=int(entry.get("size", 2)),
                    hex_bytes=str(entry.get("bytes", "")),
                    disasm=str(entry.get("disasm") or entry.get("opcode") or "invalid"),
                )
            )
        return lines[:count]


def _disasm_via_capstone(
    slice_bytes: bytes,
    start_va: int,
    count: int,
) -> list[DisasmLine]:
    from capstone import CS_ARCH_RISCV, CS_MODE_RISCV32, CS_MODE_RISCVC, Cs  # noqa: PLC0415

    md = Cs(CS_ARCH_RISCV, CS_MODE_RISCV32 | CS_MODE_RISCVC)
    lines: list[DisasmLine] = []
    pos = 0
    total = len(slice_bytes)

    while pos < total and len(lines) < count:
        chunk = slice_bytes[pos : pos + 4]
        va = start_va + pos
        decoded = list(md.disasm(chunk, va, count=1))
        if decoded:
            insn = decoded[0]
            text = f"{insn.mnemonic} {insn.op_str}".strip()
            lines.append(
                DisasmLine(
                    addr=insn.address,
                    size=insn.size,
                    hex_bytes=insn.bytes.hex(),
                    disasm=text,
                )
            )
            pos += insn.size
            continue

        # 遇到 Bluetrum 私有扩展指令或非标准编码时平滑步进，不提前截断反汇编流
        if pos + 2 <= total:
            half = struct.unpack_from("<H", slice_bytes, pos)[0]
            is_32 = (half & 0x3) == 0x3 and (pos + 4 <= total)
            step = 4 if is_32 else 2
            raw = slice_bytes[pos : pos + step]
            if is_32:
                word = struct.unpack_from("<I", slice_bytes, pos)[0]
                text = f".word 0x{word:08x}  ; bluetrum_custom_or_data"
            else:
                text = f".half 0x{half:04x}  ; bluetrum_custom_or_data"
            lines.append(DisasmLine(addr=va, size=step, hex_bytes=raw.hex(), disasm=text))
            pos += step
        else:
            break

    return lines


def _disasm_via_llvm_objdump(
    llvm_objdump: Path,
    slice_bytes: bytes,
    start_va: int,
    count: int,
) -> list[DisasmLine]:
    with tempfile.NamedTemporaryFile(suffix=".bin") as tmp:
        tmp.write(slice_bytes)
        tmp.flush()
        cmd = [
            str(llvm_objdump),
            "-D",
            "-b",
            "binary",
            "-m",
            "riscv:rv32",
            "--mattr=+m,+c",
            f"--adjust-vma=0x{start_va:x}",
            "--no-show-raw-insn=false",
            tmp.name,
        ]
        proc = subprocess.run(cmd, capture_output=True, text=True, check=False, timeout=15)
        if proc.returncode != 0:
            raise RuntimeError(f"llvm-objdump 执行失败：{proc.stderr.strip()}")
        lines: list[DisasmLine] = []
        for raw_line in proc.stdout.splitlines():
            match = OBJDUMP_LINE_RE.match(raw_line)
            if not match:
                continue
            addr = int(match.group(1), 16)
            hex_bytes = "".join(match.group(2).split())
            disasm = re.sub(r"\s+", " ", match.group(3)).strip()
            lines.append(
                DisasmLine(
                    addr=addr,
                    size=len(hex_bytes) // 2,
                    hex_bytes=hex_bytes,
                    disasm=disasm,
                )
            )
            if len(lines) >= count:
                break
        return lines


def select_backend(requested: str, tc: ToolchainStatus) -> str:
    if requested != "auto":
        if requested == "rizin" and (tc.rizin_bin is None or not tc.rizin_riscv_supported):
            raise RuntimeError(
                "本地 rizin 缺少 riscv 架构插件（可通过 `rz-asm -L` 确认）；请改用 `--backend auto` 或 `--backend capstone`。"
            )
        if requested == "capstone" and tc.capstone_version is None:
            raise RuntimeError("当前 Python 环境未安装 capstone（请使用 `uv run --group sim python ...`）。")
        if requested == "llvm-objdump" and tc.llvm_objdump is None:
            raise RuntimeError("未找到 llvm-objdump。")
        return requested
    if tc.preferred_disasm_backend is None:
        raise RuntimeError(
            "未检测到任何可用 RV32IMC 反汇编后端（rizin+riscv / capstone / llvm-objdump）。"
            "请运行 `uv sync --group sim` 安装 Capstone。"
        )
    return tc.preferred_disasm_backend


def disasm_xcod(
    xcod_bytes: bytes,
    start_va: int,
    *,
    count: int = 40,
    backend: str = "auto",
    sym_by_addr: dict[int, str] | None = None,
    toolchain: ToolchainStatus | None = None,
) -> dict[str, Any]:
    """对 XCOD（原厂或补丁版）指定运行时地址执行亚秒级 RV32IMC 反汇编。"""
    off = va_to_xcod_offset(start_va)
    if off is None or off >= len(xcod_bytes):
        raise ValueError(
            f"地址 0x{start_va:08x} 不在 XCOD 可反汇编范围（XIP 0x10000000..0x10097E00 或 RAM 重定位 0x00024000..0x0002BC00）。"
        )
    tc = toolchain if toolchain is not None else detect_toolchain()
    chosen = select_backend(backend, tc)

    # 每条 RV32IMC 指令最多 4 字节，额外预留 16 字节避免尾部截断
    max_slice = min(len(xcod_bytes) - off, max(64, count * 4 + 16))
    slice_bytes = xcod_bytes[off : off + max_slice]

    if chosen == "rizin":
        assert tc.rizin_bin is not None
        lines = _disasm_via_rizin(tc.rizin_bin, slice_bytes, start_va, count)
    elif chosen == "capstone":
        lines = _disasm_via_capstone(slice_bytes, start_va, count)
    else:
        assert tc.llvm_objdump is not None
        lines = _disasm_via_llvm_objdump(tc.llvm_objdump, slice_bytes, start_va, count)

    annotated = _annotate_lines(lines, sym_by_addr)
    return {
        "start_va": f"0x{start_va:08x}",
        "xcod_offset": f"0x{off:06x}",
        "backend": chosen,
        "count": len(annotated),
        "instructions": [item.to_dict() for item in annotated],
    }


def diff_patched_xcod(
    stock_xcod: bytes,
    patched_xcod: bytes,
    start_va: int,
    *,
    profile: str,
    count: int = 24,
    backend: str = "auto",
    sym_by_addr: dict[int, str] | None = None,
    toolchain: ToolchainStatus | None = None,
    anchor_meta: dict[str, Any] | None = None,
) -> dict[str, Any]:
    """生成原厂 vs 补丁版（v2-lite / v2-full / v2-debug）的逐指令并排反汇编差异。"""
    stock_res = disasm_xcod(
        stock_xcod, start_va, count=count, backend=backend, sym_by_addr=sym_by_addr, toolchain=toolchain
    )
    patched_res = disasm_xcod(
        patched_xcod, start_va, count=count, backend=backend, sym_by_addr=sym_by_addr, toolchain=toolchain
    )

    stock_by_addr = {item["addr"]: item for item in stock_res["instructions"]}
    patched_by_addr = {item["addr"]: item for item in patched_res["instructions"]}
    all_addrs = sorted(set(stock_by_addr) | set(patched_by_addr), key=lambda h: int(h, 16))

    diff_rows: list[dict[str, Any]] = []
    changed_count = 0
    for addr_hex in all_addrs:
        s_row = stock_by_addr.get(addr_hex)
        p_row = patched_by_addr.get(addr_hex)
        changed = (
            s_row is None
            or p_row is None
            or s_row["bytes"] != p_row["bytes"]
            or s_row["disasm"] != p_row["disasm"]
        )
        if changed:
            changed_count += 1
        diff_rows.append(
            {
                "addr": addr_hex,
                "changed": changed,
                "stock": s_row,
                "patched": p_row,
            }
        )

    return {
        "profile": profile,
        "start_va": f"0x{start_va:08x}",
        "backend": stock_res["backend"],
        "anchor": anchor_meta,
        "changed_instructions": changed_count,
        "rows": diff_rows,
    }


def _unused_va_helpers_guard() -> tuple[int, int, int]:
    return (RAM_LOW_INIT_VA, RAM_DATA_VA, RAM_RELOC_VA)
