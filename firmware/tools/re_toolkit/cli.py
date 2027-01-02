"""Agent-First 统一逆向查询 CLI（默认输出紧凑 JSON，支持 `--text` 与严格 `--max-lines` 防刷屏）。"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys
import time
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent.parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import manifest_loader  # noqa: E402
from .disasm_bridge import diff_patched_xcod, disasm_xcod  # noqa: E402
from .indexer import (  # noqa: E402
    GHIDRA_PROJECT_NAME,
    build_ghidra_index,
    is_index_fresh,
    run_live_ghidra_script,
)
from .memory_map import (  # noqa: E402
    DEFAULT_LD_SYMBOLS_PATH,
    build_seed_symbols,
    compute_seed_fingerprint,
)
from .store import ReIndexStore, fmt_hex  # noqa: E402
from .toolchain import (  # noqa: E402
    VALID_PROFILES,
    detect_toolchain,
    ensure_patched_xcod,
    ensure_stock_xcod,
    resolve_baseline_fot,
    resolve_cache_dir,
)


def _emit(payload: dict[str, Any], *, as_text: bool, text_renderer: Any = None) -> None:
    if as_text and text_renderer is not None:
        print(text_renderer(payload))
    else:
        print(json.dumps(payload, ensure_ascii=False, indent=2))


def _load_symbol_lookup(db_path: Path, manifest: manifest_loader.FirmwareManifest) -> dict[int, str]:
    sym_map: dict[int, str] = {}
    for seed in build_seed_symbols(manifest, DEFAULT_LD_SYMBOLS_PATH):
        if seed.addr not in sym_map or seed.kind == "ld_symbol":
            sym_map[seed.addr] = seed.name
    if db_path.is_file():
        with ReIndexStore(db_path) as store:
            for row in store.conn.execute("SELECT addr, name FROM functions").fetchall():
                addr = int(row["addr"])
                if addr not in sym_map:
                    sym_map[addr] = str(row["name"])
    return sym_map


def _resolve_va_without_requiring_index(
    target: str,
    db_path: Path,
    manifest: manifest_loader.FirmwareManifest,
) -> int:
    if db_path.is_file():
        with ReIndexStore(db_path) as store:
            addr, _ = store.resolve_target(target)
            return addr

    raw = target.strip()
    if raw.lower().startswith("0x"):
        return int(raw, 16)
    for seed in build_seed_symbols(manifest, DEFAULT_LD_SYMBOLS_PATH):
        if seed.name.lower() in (raw.lower(), f"anchor_{raw}".lower(), f"cave_{raw}".lower()):
            return seed.addr
    return int(raw, 16)


def _render_decompile_text(data: dict[str, Any]) -> str:
    lines = [
        f"Function: {data['name']} ({data['func_addr']}..{data['end_addr']}, {data['size']} B)",
        f"Signature: {data['signature']}",
        f"Callers ({len(data['callers'])}): "
        + (", ".join(f"{c['name']}@{c['addr']}" for c in data["callers"][:12]) or "(none)"),
        f"Callees ({len(data['callees'])}): "
        + (", ".join(f"{c['name']}@{c['addr']}" for c in data["callees"][:12]) or "(none)"),
        "--- Decompiled C ---",
        data["c_code"],
    ]
    if data.get("c_truncated"):
        lines.append(f"... (truncated; total {data['c_total_lines']} lines, increase --max-lines)")
    if "disasm" in data:
        lines.append("--- RV32IMC Disassembly ---")
        lines.append(data["disasm"])
        if data.get("disasm_truncated"):
            lines.append(f"... (truncated; total {data['disasm_total_lines']} lines)")
    return "\n".join(lines)


def _render_xrefs_text(data: dict[str, Any]) -> str:
    lines = [f"Xrefs for {data.get('name') or data['addr']} ({data['addr']}) [dir={data['direction']}]"]
    if "incoming" in data:
        lines.append(f"Incoming ({len(data['incoming'])} / {data['incoming_total']}):")
        for item in data["incoming"]:
            fn_label = f"{item['from_func_name']}@{item['from_func']}" if item["from_func"] else "<no-func>"
            lines.append(f"  <- {item['from_addr']}  [{item['ref_type']}]  in {fn_label}")
    if "outgoing" in data:
        lines.append(f"Outgoing ({len(data['outgoing'])} / {data['outgoing_total']}):")
        for item in data["outgoing"]:
            tgt = f"{item['to_name']} ({item['to_addr']})" if item["to_name"] else item["to_addr"]
            lines.append(f"  -> {item['from_addr']}  [{item['ref_type']}]  => {tgt}")
    return "\n".join(lines)


def _render_callgraph_text(data: dict[str, Any]) -> str:
    lines = [f"Callgraph root: {data['root_name']} ({data['root']}) [depth={data['depth']}, dir={data['direction']}]"]
    for branch in ("down", "up"):
        if branch not in data:
            continue
        sub = data[branch]
        lines.append(f"--- {branch.upper()} ({len(sub['nodes'])} nodes, {len(sub['edges'])} edges) ---")
        for node in sub["nodes"]:
            indent = "  " * int(node["depth"])
            lines.append(f"{indent}- {node['name']} ({node['addr']})")
        if sub.get("truncated"):
            lines.append("  ... (truncated by --max-nodes)")
    return "\n".join(lines)


def _render_diff_text(data: dict[str, Any]) -> str:
    lines = [
        f"Patched Diff [{data['profile']}] @ {data['start_va']} "
        f"(backend={data['backend']}, changed={data['changed_instructions']})"
    ]
    if data.get("anchor"):
        a = data["anchor"]
        lines.append(f"Anchor: {a['id']} ({a['module']}) - {a['purpose']}")
    lines.append(f"{'ADDR':10s}  {'ST':2s}  {'STOCK':38s} | {'PATCHED':38s}")
    for row in data["rows"]:
        mark = "!!" if row["changed"] else "  "
        s = row["stock"]
        p = row["patched"]
        s_txt = f"{s['bytes']:8s} {s['disasm']}" if s else "-"
        p_txt = f"{p['bytes']:8s} {p['disasm']}" if p else "-"
        if p and p.get("target_symbol"):
            p_txt += f"  ; {p['target_symbol']}"
        lines.append(f"{row['addr']:10s}  {mark}  {s_txt:38s} | {p_txt}")
    return "\n".join(lines)


def _cmd_status(args: argparse.Namespace) -> int:
    manifest = manifest_loader.load_manifest()
    baseline = manifest.baseline_version()
    tc = detect_toolchain()
    fot_path, fot_sha = resolve_baseline_fot(args.fot)
    sha_for_cache = fot_sha or baseline.sha256
    cache_dir = resolve_cache_dir(sha_for_cache)
    db_path = cache_dir / "index.sqlite"
    gpr_path = cache_dir / "ghidra_proj" / f"{GHIDRA_PROJECT_NAME}.gpr"
    seed_fp = compute_seed_fingerprint()

    fresh, reason, meta = is_index_fresh(db_path, baseline.sha256, seed_fp)
    payload: dict[str, Any] = {
        "toolchain": tc.to_dict(),
        "baseline": {
            "version": baseline.version,
            "expected_sha256": baseline.sha256,
            "found": fot_path is not None,
            "path": str(fot_path) if fot_path else None,
            "sha256_match": (fot_sha == baseline.sha256) if fot_sha else False,
        },
        "index": {
            "cache_dir": str(cache_dir),
            "db_path": str(db_path),
            "db_exists": db_path.is_file(),
            "gpr_exists": gpr_path.is_file(),
            "fresh": fresh,
            "status": reason,
            "expected_seed_fingerprint": seed_fp,
            "indexed_seed_fingerprint": meta.get("seed_fingerprint"),
            "built_at_utc": meta.get("built_at_utc"),
            "counts": {
                "functions": int(meta.get("function_count", "0")),
                "xrefs": int(meta.get("xref_count", "0")),
                "symbols": int(meta.get("symbol_count", "0")),
            }
            if meta
            else None,
        },
    }
    _emit(payload, as_text=args.text)
    return 0


def _cmd_index(args: argparse.Namespace) -> int:
    res = build_ghidra_index(fot_path=args.fot, force=args.force, verbose=args.verbose)
    _emit(res.to_dict(), as_text=args.text)
    return 0


def _cmd_decompile(args: argparse.Namespace) -> int:
    t0 = time.perf_counter()
    db_path = resolve_cache_dir() / "index.sqlite"
    with ReIndexStore(db_path) as store:
        data = store.decompile(args.target, with_asm=args.with_asm, max_lines=args.max_lines)
    data["query_ms"] = round((time.perf_counter() - t0) * 1000.0, 2)
    _emit(data, as_text=args.text, text_renderer=_render_decompile_text)
    return 0


def _cmd_xrefs(args: argparse.Namespace) -> int:
    t0 = time.perf_counter()
    db_path = resolve_cache_dir() / "index.sqlite"
    with ReIndexStore(db_path) as store:
        data = store.xrefs(args.target, direction=args.direction, limit=args.limit)
    data["query_ms"] = round((time.perf_counter() - t0) * 1000.0, 2)
    _emit(data, as_text=args.text, text_renderer=_render_xrefs_text)
    return 0


def _cmd_callgraph(args: argparse.Namespace) -> int:
    t0 = time.perf_counter()
    db_path = resolve_cache_dir() / "index.sqlite"
    with ReIndexStore(db_path) as store:
        data = store.callgraph(
            args.target, depth=args.depth, direction=args.direction, max_nodes=args.max_nodes
        )
    data["query_ms"] = round((time.perf_counter() - t0) * 1000.0, 2)
    _emit(data, as_text=args.text, text_renderer=_render_callgraph_text)
    return 0


def _cmd_search(args: argparse.Namespace) -> int:
    t0 = time.perf_counter()
    db_path = resolve_cache_dir() / "index.sqlite"
    with ReIndexStore(db_path) as store:
        data = store.search(args.query, scope=args.scope, limit=args.limit)
    data["query_ms"] = round((time.perf_counter() - t0) * 1000.0, 2)
    _emit(data, as_text=args.text)
    return 0


def _cmd_info(args: argparse.Namespace) -> int:
    t0 = time.perf_counter()
    manifest = manifest_loader.load_manifest()
    cache_dir = resolve_cache_dir()
    db_path = cache_dir / "index.sqlite"
    xcod_path = cache_dir / "xcod.bin"
    xcod_bytes = xcod_path.read_bytes() if xcod_path.is_file() else None
    if xcod_bytes is None:
        fot_path, _ = resolve_baseline_fot(args.fot)
        if fot_path is not None:
            _, xcod_bytes, _ = ensure_stock_xcod(fot_path, cache_dir)
    with ReIndexStore(db_path) as store:
        data = store.info(args.target, manifest, xcod_bytes=xcod_bytes)
    data["query_ms"] = round((time.perf_counter() - t0) * 1000.0, 2)
    _emit(data, as_text=args.text)
    return 0


def _cmd_disasm(args: argparse.Namespace) -> int:
    t0 = time.perf_counter()
    manifest = manifest_loader.load_manifest()
    fot_path, fot_sha = resolve_baseline_fot(args.fot)
    cache_dir = resolve_cache_dir(fot_sha)
    xcod_path = cache_dir / "xcod.bin"
    if xcod_path.is_file():
        stock_xcod = xcod_path.read_bytes()
    else:
        if fot_path is None:
            raise FileNotFoundError("未找到缓存 xcod.bin 或官方 MM3A-1.2.5.fot 基线。")
        _, stock_xcod, _ = ensure_stock_xcod(fot_path, cache_dir)

    if args.profile == "stock":
        target_xcod = stock_xcod
    else:
        _, target_xcod = ensure_patched_xcod(args.profile, stock_xcod, cache_dir)

    db_path = cache_dir / "index.sqlite"
    start_va = _resolve_va_without_requiring_index(args.target, db_path, manifest)
    sym_map = _load_symbol_lookup(db_path, manifest)

    data = disasm_xcod(
        target_xcod,
        start_va,
        count=args.count,
        backend=args.backend,
        sym_by_addr=sym_map,
    )
    data["profile"] = args.profile
    data["query_ms"] = round((time.perf_counter() - t0) * 1000.0, 2)
    _emit(data, as_text=args.text)
    return 0


def _cmd_diff_patched(args: argparse.Namespace) -> int:
    t0 = time.perf_counter()
    manifest = manifest_loader.load_manifest()
    fot_path, fot_sha = resolve_baseline_fot(args.fot)
    cache_dir = resolve_cache_dir(fot_sha)
    xcod_path = cache_dir / "xcod.bin"
    if xcod_path.is_file():
        stock_xcod = xcod_path.read_bytes()
    else:
        if fot_path is None:
            raise FileNotFoundError("未找到缓存 xcod.bin 或官方 MM3A-1.2.5.fot 基线。")
        _, stock_xcod, _ = ensure_stock_xcod(fot_path, cache_dir)

    _, patched_xcod = ensure_patched_xcod(args.profile, stock_xcod, cache_dir)
    db_path = cache_dir / "index.sqlite"
    sym_map = _load_symbol_lookup(db_path, manifest)

    anchor_meta: dict[str, Any] | None = None
    if args.anchor:
        anchor = next((a for a in manifest.patch_anchors if a.id == args.anchor), None)
        if anchor is None:
            raise KeyError(f"未在 manifest.json 中找到锚点：{args.anchor!r}")
        start_va = anchor.runtime_va
        anchor_meta = {
            "id": anchor.id,
            "module": anchor.module,
            "runtime_va": fmt_hex(anchor.runtime_va),
            "length_bytes": anchor.length_bytes,
            "purpose": anchor.purpose,
        }
    elif args.addr:
        start_va = _resolve_va_without_requiring_index(args.addr, db_path, manifest)
        hit = next(
            (a for a in manifest.patch_anchors if a.runtime_va <= start_va < (a.runtime_va + a.length_bytes)),
            None,
        )
        if hit is not None:
            anchor_meta = {
                "id": hit.id,
                "module": hit.module,
                "runtime_va": fmt_hex(hit.runtime_va),
                "length_bytes": hit.length_bytes,
                "purpose": hit.purpose,
            }
    else:
        raise ValueError("diff-patched 必须指定 `--anchor <id>` 或 `--addr <hex|symbol>`。")

    data = diff_patched_xcod(
        stock_xcod,
        patched_xcod,
        start_va,
        profile=args.profile,
        count=args.count,
        backend=args.backend,
        sym_by_addr=sym_map,
        anchor_meta=anchor_meta,
    )
    data["query_ms"] = round((time.perf_counter() - t0) * 1000.0, 2)
    _emit(data, as_text=args.text, text_renderer=_render_diff_text)
    return 0


def _cmd_live_ghidra(args: argparse.Namespace) -> int:
    res = run_live_ghidra_script(args.script, args.script_args, fot_path=args.fot)
    _emit(res, as_text=args.text)
    return int(res["returncode"])


def _add_output_flags(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("--json", action="store_true", help="输出紧凑 JSON（默认行为，显式标志便于脚本自解释）")
    parser.add_argument("--text", action="store_true", help="输出人类可读文本视图")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="mm3a_re.py",
        description="MOONDROP MM3A (BT8961B RV32IMC) Agent-First Ghidra 12.2 逆向预索引与查询 CLI",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_status = sub.add_parser("status", help="检查 Ghidra 12.2 / 反汇编后端 / 基线 .fot 与索引新鲜度")
    p_status.add_argument("--fot", type=Path, default=None, help="显式指定官方 MM3A-1.2.5.fot 路径")
    _add_output_flags(p_status)
    p_status.set_defaults(func=_cmd_status)

    p_index = sub.add_parser("index", help="运行 Ghidra 12.2 Headless 全量分析并生成 SQLite 索引")
    p_index.add_argument("--force", action="store_true", help="忽略新鲜度检查强制重建 .gpr 与 index.sqlite")
    p_index.add_argument("--fot", type=Path, default=None, help="显式指定官方 MM3A-1.2.5.fot 路径")
    p_index.add_argument("--verbose", action="store_true", help="将 Ghidra Headless 实时日志输出到终端")
    _add_output_flags(p_index)
    p_index.set_defaults(func=_cmd_index)

    p_dec = sub.add_parser("decompile", help="毫秒级读取 Ghidra 反编译 C 伪代码、调用关系与可选汇编")
    p_dec.add_argument("target", help="十六进制地址（如 0x100270EC）或符号名（如 stock_audio_i2s_reset）")
    p_dec.add_argument("--with-asm", action="store_true", help="附带紧凑 RV32IMC 汇编清单")
    p_dec.add_argument("--max-lines", type=int, default=200, help="单段最大行数上限（防上下文刷屏，默认 200）")
    _add_output_flags(p_dec)
    p_dec.set_defaults(func=_cmd_decompile)

    p_xref = sub.add_parser("xrefs", help="毫秒级查询代码调用与 RAM/SFR 数据交叉引用")
    p_xref.add_argument("target", help="目标十六进制地址或符号名")
    p_xref.add_argument("--direction", choices=("in", "out", "both"), default="both", help="引用方向（默认 both）")
    p_xref.add_argument("--limit", type=int, default=100, help="每方向最大返回条数（默认 100）")
    _add_output_flags(p_xref)
    p_xref.set_defaults(func=_cmd_xrefs)

    p_cg = sub.add_parser("callgraph", help="毫秒级生成多跳上下游调用树")
    p_cg.add_argument("target", help="根函数十六进制地址或符号名")
    p_cg.add_argument("--depth", type=int, default=3, help="最大遍历深度（默认 3）")
    p_cg.add_argument("--direction", choices=("down", "up", "both"), default="down", help="方向（默认 down）")
    p_cg.add_argument("--max-nodes", type=int, default=120, help="最大节点数上限（默认 120）")
    _add_output_flags(p_cg)
    p_cg.set_defaults(func=_cmd_callgraph)

    p_search = sub.add_parser("search", help="FTS5 毫秒级检索反编译 C、汇编或符号名")
    p_search.add_argument("query", help="关键词、函数名或地址字面量（如 stock_dac_spr_set / 0x4e53e）")
    p_search.add_argument("--scope", choices=("c", "asm", "sym", "all"), default="all", help="检索范围（默认 all）")
    p_search.add_argument("--limit", type=int, default=30, help="最大返回命中条数（默认 30）")
    _add_output_flags(p_search)
    p_search.set_defaults(func=_cmd_search)

    p_info = sub.add_parser("info", help="检查内存区间、洞位/锚点重叠、原始字节、.data 初始值与所属函数")
    p_info.add_argument("target", help="目标十六进制地址或符号名")
    p_info.add_argument("--fot", type=Path, default=None, help="可选基线 .fot（缓存缺失时自动提取 XCOD）")
    _add_output_flags(p_info)
    p_info.set_defaults(func=_cmd_info)

    p_dis = sub.add_parser("disasm", help="亚秒级 RV32IMC 反汇编（支持原厂或 v2-lite/v2-full/v2-debug）")
    p_dis.add_argument("target", help="目标十六进制地址或符号名")
    p_dis.add_argument("--count", type=int, default=40, help="反汇编指令条数（默认 40）")
    p_dis.add_argument("--profile", choices=VALID_PROFILES, default="stock", help="镜像档位（默认 stock）")
    p_dis.add_argument("--backend", choices=("auto", "rizin", "capstone", "llvm-objdump"), default="auto")
    p_dis.add_argument("--fot", type=Path, default=None, help="可选基线 .fot 路径")
    _add_output_flags(p_dis)
    p_dis.set_defaults(func=_cmd_disasm)

    p_diff = sub.add_parser("diff-patched", help="亚秒级原厂 vs 补丁（v2-lite/v2-full/v2-debug）逐指令并排差异")
    p_diff.add_argument("profile", choices=("v2-lite", "v2-full", "v2-debug"), help="目标补丁档位")
    p_diff.add_argument("--anchor", default=None, help="manifest.json 中的锚点 ID")
    p_diff.add_argument("--addr", default=None, help="自定义起始十六进制地址或符号名")
    p_diff.add_argument("--count", type=int, default=24, help="对比指令条数（默认 24）")
    p_diff.add_argument("--backend", choices=("auto", "rizin", "capstone", "llvm-objdump"), default="auto")
    p_diff.add_argument("--fot", type=Path, default=None, help="可选基线 .fot 路径")
    _add_output_flags(p_diff)
    p_diff.set_defaults(func=_cmd_diff_patched)

    p_live = sub.add_parser("live-ghidra", help="对已持久化 .gpr 项目运行自定义 Ghidra 脚本（免重新导入）")
    p_live.add_argument("--script", type=Path, required=True, help="自定义 GhidraScript 文件路径")
    p_live.add_argument("--args", dest="script_args", nargs="*", default=[], help="透传给脚本的参数列表")
    p_live.add_argument("--fot", type=Path, default=None, help="可选基线 .fot 路径")
    _add_output_flags(p_live)
    p_live.set_defaults(func=_cmd_live_ghidra)

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        return int(args.func(args))
    except FileNotFoundError as exc:
        print(json.dumps({"error": "not_found", "message": str(exc)}, ensure_ascii=False), file=sys.stderr)
        return 2
    except (KeyError, ValueError, RuntimeError) as exc:
        print(json.dumps({"error": "query_failed", "message": str(exc)}, ensure_ascii=False), file=sys.stderr)
        return 1
