"""MOONDROP MM3A (BT8961B RV32IMC) Agent-First Ghidra 12.2 逆向与预索引工具包。"""
from __future__ import annotations

from .disasm_bridge import DisasmLine, diff_patched_xcod, disasm_xcod
from .indexer import IndexResult, build_ghidra_index, run_live_ghidra_script
from .memory_map import (
    BT8961B_MEMORY_REGIONS,
    BT8961B_RAM_SYMBOLS,
    MemoryRegion,
    SeedSymbol,
    build_seed_symbols,
    compute_seed_fingerprint,
    parse_ld_symbols,
    region_for_addr,
    va_to_xcod_offset,
    write_seed_tsv,
    xcod_offset_to_va,
)
from .store import ReIndexStore, ingest_jsonl_to_sqlite
from .toolchain import (
    ToolchainStatus,
    detect_toolchain,
    ensure_patched_xcod,
    ensure_stock_xcod,
    resolve_baseline_fot,
    resolve_cache_dir,
)

__all__ = [
    "BT8961B_MEMORY_REGIONS",
    "BT8961B_RAM_SYMBOLS",
    "DisasmLine",
    "IndexResult",
    "MemoryRegion",
    "ReIndexStore",
    "SeedSymbol",
    "ToolchainStatus",
    "build_ghidra_index",
    "build_seed_symbols",
    "compute_seed_fingerprint",
    "detect_toolchain",
    "diff_patched_xcod",
    "disasm_xcod",
    "ensure_patched_xcod",
    "ensure_stock_xcod",
    "ingest_jsonl_to_sqlite",
    "parse_ld_symbols",
    "region_for_addr",
    "resolve_baseline_fot",
    "resolve_cache_dir",
    "run_live_ghidra_script",
    "va_to_xcod_offset",
    "write_seed_tsv",
    "xcod_offset_to_va",
]
