"""Agent-First SQLite + FTS5 逆向亚 50ms 查询引擎。"""
from __future__ import annotations

from collections import deque
import json
from pathlib import Path
import re
import sqlite3
import struct
import sys
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent.parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from manifest_loader import FirmwareManifest  # noqa: E402
from .memory_map import (  # noqa: E402
    RAM_DATA_SIZE,
    RAM_DATA_VA,
    region_for_addr,
    va_to_xcod_offset,
)
from .store_ingest import SCHEMA_SQL, ingest_jsonl_to_sqlite  # noqa: E402, F401

HEX_LITERAL_RE = re.compile(r"^(?:0x)?([0-9a-fA-F]{4,8})$")
FTS_SAFE_TOKEN_RE = re.compile(r"^[A-Za-z0-9_]+$")


def fmt_hex(addr: int | None) -> str | None:
    if addr is None:
        return None
    return f"0x{addr:08x}"


def _truncate_text_lines(text: str, max_lines: int) -> tuple[str, bool, int]:
    lines = text.splitlines()
    total = len(lines)
    if max_lines > 0 and total > max_lines:
        return "\n".join(lines[:max_lines]), True, total
    return text, False, total


class ReIndexStore:
    """只读 SQLite + FTS5 逆向查询接口（支持 context manager 自动关闭连接）。"""

    def __init__(self, db_path: Path) -> None:
        if not db_path.is_file():
            raise FileNotFoundError(
                f"未找到逆向索引数据库：{db_path}。请先运行 `make re-index` 生成 Ghidra 12.2 预索引。"
            )
        self.db_path = db_path
        self.conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
        self.conn.row_factory = sqlite3.Row

    def __enter__(self) -> ReIndexStore:
        return self

    def __exit__(self, *_exc: object) -> None:
        self.close()

    def close(self) -> None:
        self.conn.close()

    def get_meta(self) -> dict[str, str]:
        rows = self.conn.execute("SELECT key, value FROM meta").fetchall()
        return {str(r["key"]): str(r["value"]) for r in rows}

    def resolve_target(self, target: str) -> tuple[int, str | None]:
        """解析十六进制地址或符号名（支持 ld_symbol / 函数名 / anchor_<id> / cave_<id>）。"""
        raw = target.strip()
        if raw.lower().startswith("0x"):
            return int(raw, 16), None

        # 先尝试精确符号/函数名（避免类似 "C18" 等洞位名被误当十六进制）
        row = self.conn.execute(
            "SELECT addr, name FROM functions WHERE name = ? COLLATE NOCASE LIMIT 1", (raw,)
        ).fetchone()
        if row is not None:
            return int(row["addr"]), str(row["name"])

        for candidate in (raw, f"anchor_{raw}", f"cave_{raw}"):
            srow = self.conn.execute(
                """
                SELECT addr, name FROM symbols
                WHERE name = ? COLLATE NOCASE
                ORDER BY CASE kind
                    WHEN 'ld_symbol' THEN 0
                    WHEN 'ram' THEN 1
                    WHEN 'anchor' THEN 2
                    WHEN 'cave' THEN 3
                    WHEN 'auto_func' THEN 4
                    ELSE 5
                END
                LIMIT 1
                """,
                (candidate,),
            ).fetchone()
            if srow is not None:
                return int(srow["addr"]), str(srow["name"])

        if HEX_LITERAL_RE.match(raw):
            return int(raw, 16), None

        # 模糊建议
        suggestions = [
            f"{r['name']} ({fmt_hex(int(r['addr']))})"
            for r in self.conn.execute(
                "SELECT addr, name FROM symbols WHERE name LIKE ? COLLATE NOCASE LIMIT 5",
                (f"%{raw}%",),
            ).fetchall()
        ]
        hint = f"；相近符号：{', '.join(suggestions)}" if suggestions else ""
        raise KeyError(f"无法解析目标地址或符号：{target!r}{hint}")

    def best_name_for_addr(self, addr: int) -> str | None:
        row = self.conn.execute("SELECT name FROM functions WHERE addr = ?", (addr,)).fetchone()
        if row is not None:
            return str(row["name"])
        srow = self.conn.execute(
            """
            SELECT name FROM symbols
            WHERE addr = ?
            ORDER BY CASE kind
                WHEN 'ld_symbol' THEN 0
                WHEN 'ram' THEN 1
                WHEN 'anchor' THEN 2
                WHEN 'cave' THEN 3
                WHEN 'rom_stub' THEN 4
                ELSE 5
            END
            LIMIT 1
            """,
            (addr,),
        ).fetchone()
        return str(srow["name"]) if srow is not None else None

    def get_enclosing_function(self, addr: int) -> sqlite3.Row | None:
        return self.conn.execute(
            "SELECT * FROM functions WHERE addr <= ? AND end_addr > ? ORDER BY addr DESC LIMIT 1",
            (addr, addr),
        ).fetchone()

    def decompile(
        self,
        target: str,
        *,
        with_asm: bool = False,
        max_lines: int = 200,
    ) -> dict[str, Any]:
        addr, _ = self.resolve_target(target)
        fn = self.conn.execute("SELECT * FROM functions WHERE addr = ?", (addr,)).fetchone()
        contained_offset = 0
        if fn is None:
            fn = self.get_enclosing_function(addr)
            if fn is not None:
                contained_offset = addr - int(fn["addr"])
        if fn is None:
            raise KeyError(f"地址 {fmt_hex(addr)} 不属于任何已识别函数，可先运行 `info {fmt_hex(addr)}` 或 `disasm {fmt_hex(addr)}`。")

        c_code, c_trunc, c_total = _truncate_text_lines(str(fn["c_code"]), max_lines)
        callers = [
            {"addr": fmt_hex(a), "name": self.best_name_for_addr(a) or f"FUN_{a:08x}"}
            for a in json.loads(str(fn["callers_json"]))
        ]
        callees = [
            {"addr": fmt_hex(a), "name": self.best_name_for_addr(a) or f"FUN_{a:08x}"}
            for a in json.loads(str(fn["callees_json"]))
        ]
        result: dict[str, Any] = {
            "query": target,
            "query_addr": fmt_hex(addr),
            "func_addr": fmt_hex(int(fn["addr"])),
            "end_addr": fmt_hex(int(fn["end_addr"])),
            "size": int(fn["size"]),
            "offset_in_func": contained_offset,
            "name": str(fn["name"]),
            "signature": str(fn["signature"]),
            "decompile_ok": bool(fn["decompile_ok"]),
            "callers": callers,
            "callees": callees,
            "c_code": c_code,
            "c_total_lines": c_total,
            "c_truncated": c_trunc,
        }
        if with_asm:
            asm_text, asm_trunc, asm_total = _truncate_text_lines(str(fn["disasm"]), max_lines)
            result["disasm"] = asm_text
            result["disasm_total_lines"] = asm_total
            result["disasm_truncated"] = asm_trunc
        return result

    def xrefs(
        self,
        target: str,
        *,
        direction: str = "both",
        limit: int = 100,
    ) -> dict[str, Any]:
        addr, _ = self.resolve_target(target)
        fn = self.get_enclosing_function(addr)
        out: dict[str, Any] = {
            "query": target,
            "addr": fmt_hex(addr),
            "name": self.best_name_for_addr(addr),
            "direction": direction,
        }
        if direction in ("in", "both"):
            rows = self.conn.execute(
                "SELECT from_addr, from_func, to_addr, ref_type FROM xrefs WHERE to_addr = ? ORDER BY from_addr LIMIT ?",
                (addr, limit),
            ).fetchall()
            total_in = int(
                self.conn.execute("SELECT COUNT(*) FROM xrefs WHERE to_addr = ?", (addr,)).fetchone()[0]
            )
            out["incoming_total"] = total_in
            out["incoming"] = [
                {
                    "from_addr": fmt_hex(int(r["from_addr"])),
                    "from_func": fmt_hex(int(r["from_func"])) if r["from_func"] is not None else None,
                    "from_func_name": self.best_name_for_addr(int(r["from_func"])) if r["from_func"] is not None else None,
                    "ref_type": str(r["ref_type"]),
                }
                for r in rows
            ]
        if direction in ("out", "both"):
            # 若目标为函数入口，同时汇聚整函数的出边引用；否则查单地址出边
            if fn is not None and int(fn["addr"]) == addr:
                rows = self.conn.execute(
                    "SELECT from_addr, from_func, to_addr, ref_type FROM xrefs WHERE from_func = ? ORDER BY from_addr LIMIT ?",
                    (addr, limit),
                ).fetchall()
                total_out = int(
                    self.conn.execute("SELECT COUNT(*) FROM xrefs WHERE from_func = ?", (addr,)).fetchone()[0]
                )
            else:
                rows = self.conn.execute(
                    "SELECT from_addr, from_func, to_addr, ref_type FROM xrefs WHERE from_addr = ? ORDER BY to_addr LIMIT ?",
                    (addr, limit),
                ).fetchall()
                total_out = int(
                    self.conn.execute("SELECT COUNT(*) FROM xrefs WHERE from_addr = ?", (addr,)).fetchone()[0]
                )
            out["outgoing_total"] = total_out
            out["outgoing"] = [
                {
                    "from_addr": fmt_hex(int(r["from_addr"])),
                    "to_addr": fmt_hex(int(r["to_addr"])),
                    "to_name": self.best_name_for_addr(int(r["to_addr"])),
                    "ref_type": str(r["ref_type"]),
                }
                for r in rows
            ]
        return out

    def callgraph(
        self,
        target: str,
        *,
        depth: int = 3,
        direction: str = "down",
        max_nodes: int = 120,
    ) -> dict[str, Any]:
        addr, _ = self.resolve_target(target)
        root_fn = self.get_enclosing_function(addr)
        if root_fn is None:
            raise KeyError(f"地址 {fmt_hex(addr)} 未落在已识别函数内，无法生成调用图。")
        root_addr = int(root_fn["addr"])

        def _bfs(step_dir: str) -> dict[str, Any]:
            visited: set[int] = {root_addr}
            queue: deque[tuple[int, int]] = deque([(root_addr, 0)])
            nodes: list[dict[str, Any]] = []
            edges: list[dict[str, Any]] = []
            truncated = False

            while queue:
                cur_addr, cur_depth = queue.popleft()
                row = self.conn.execute(
                    "SELECT addr, name, size, callers_json, callees_json FROM functions WHERE addr = ?",
                    (cur_addr,),
                ).fetchone()
                if row is None:
                    nodes.append({"addr": fmt_hex(cur_addr), "name": self.best_name_for_addr(cur_addr), "depth": cur_depth})
                    continue

                neighbors = json.loads(str(row["callees_json"] if step_dir == "down" else row["callers_json"]))
                nodes.append(
                    {
                        "addr": fmt_hex(cur_addr),
                        "name": str(row["name"]),
                        "size": int(row["size"]),
                        "depth": cur_depth,
                    }
                )
                if cur_depth >= depth:
                    continue
                for nxt in neighbors:
                    edges.append(
                        {
                            "from": fmt_hex(cur_addr if step_dir == "down" else nxt),
                            "to": fmt_hex(nxt if step_dir == "down" else cur_addr),
                        }
                    )
                    if nxt not in visited:
                        if len(visited) >= max_nodes:
                            truncated = True
                            break
                        visited.add(nxt)
                        queue.append((nxt, cur_depth + 1))
                if truncated:
                    break

            return {"nodes": nodes, "edges": edges, "truncated": truncated}

        result: dict[str, Any] = {
            "root": fmt_hex(root_addr),
            "root_name": str(root_fn["name"]),
            "depth": depth,
            "direction": direction,
        }
        if direction in ("down", "both"):
            result["down"] = _bfs("down")
        if direction in ("up", "both"):
            result["up"] = _bfs("up")
        return result

    def search(
        self,
        query: str,
        *,
        scope: str = "all",
        limit: int = 30,
    ) -> dict[str, Any]:
        q = query.strip()
        if not q:
            raise ValueError("search 查询词不能为空")

        hits: list[dict[str, Any]] = []
        remaining = max(1, limit)

        if scope in ("sym", "all") and remaining > 0:
            sym_rows = self.conn.execute(
                "SELECT addr, name, kind, detail FROM symbols WHERE name LIKE ? COLLATE NOCASE ORDER BY kind, addr LIMIT ?",
                (f"%{q}%", remaining),
            ).fetchall()
            for r in sym_rows:
                hits.append(
                    {
                        "scope": "sym",
                        "addr": fmt_hex(int(r["addr"])),
                        "name": str(r["name"]),
                        "kind": str(r["kind"]),
                        "snippet": str(r["detail"]),
                    }
                )
            remaining = max(0, limit - len(hits))

        if scope in ("c", "asm", "all") and remaining > 0:
            cols = ["c_code"] if scope == "c" else (["disasm"] if scope == "asm" else ["c_code", "disasm"])
            for col in cols:
                if remaining <= 0:
                    break
                rows = self._search_function_column(col, q, remaining)
                for r in rows:
                    hits.append(
                        {
                            "scope": "c" if col == "c_code" else "asm",
                            "addr": fmt_hex(int(r["addr"])),
                            "name": str(r["name"]),
                            "snippet": _extract_match_line(str(r[col]), q),
                        }
                    )
                remaining = max(0, limit - len(hits))

        return {"query": q, "scope": scope, "count": len(hits), "hits": hits}

    def _search_function_column(self, col: str, query: str, limit: int) -> list[sqlite3.Row]:
        # 优先走 FTS5 毫秒级检索；若查询含特殊标点或 FTS5 无命中则自动回退精确子串 LIKE
        fts_query = f'{col} : "{query.replace(chr(34), chr(34) * 2)}"'
        rows: list[sqlite3.Row] = []
        try:
            if FTS_SAFE_TOKEN_RE.match(query) or " " in query:
                rows = self.conn.execute(
                    f"""
                    SELECT f.addr, f.name, f.{col}
                    FROM functions_fts
                    JOIN functions f ON f.addr = functions_fts.rowid
                    WHERE functions_fts MATCH ?
                    ORDER BY rank
                    LIMIT ?
                    """,
                    (fts_query, limit),
                ).fetchall()
        except sqlite3.OperationalError:
            rows = []

        if not rows:
            rows = self.conn.execute(
                f"SELECT addr, name, {col} FROM functions WHERE {col} LIKE ? COLLATE NOCASE LIMIT ?",
                (f"%{query}%", limit),
            ).fetchall()
        return rows

    def info(
        self,
        target: str,
        manifest: FirmwareManifest,
        xcod_bytes: bytes | None = None,
    ) -> dict[str, Any]:
        addr, _ = self.resolve_target(target)
        region = region_for_addr(addr)
        xcod_off = va_to_xcod_offset(addr)
        fn = self.get_enclosing_function(addr)
        sym_rows = self.conn.execute(
            "SELECT name, kind, detail FROM symbols WHERE addr = ? ORDER BY kind, name", (addr,)
        ).fetchall()

        cave_hit = next(
            (
                {
                    "id": c.id,
                    "label": c.label,
                    "owner": c.owner,
                    "range": f"{fmt_hex(c.runtime_va_start)}..{fmt_hex(c.runtime_va_end)}",
                    "size_bytes": c.size_bytes,
                }
                for c in manifest.code_caves
                if c.runtime_va_start <= addr <= c.runtime_va_end
            ),
            None,
        )
        anchor_hit = next(
            (
                {
                    "id": a.id,
                    "module": a.module,
                    "range": f"{fmt_hex(a.runtime_va)}..{fmt_hex(a.runtime_va + a.length_bytes - 1)}",
                    "length_bytes": a.length_bytes,
                    "purpose": a.purpose,
                }
                for a in manifest.patch_anchors
                if a.runtime_va <= addr < (a.runtime_va + a.length_bytes)
            ),
            None,
        )

        raw_info: dict[str, Any] | None = None
        if xcod_bytes is not None and xcod_off is not None and xcod_off < len(xcod_bytes):
            chunk = xcod_bytes[xcod_off : xcod_off + 16]
            raw_info = {"hex_16b": chunk.hex()}
            if len(chunk) >= 2:
                raw_info["u16_le"] = struct.unpack_from("<H", chunk, 0)[0]
                raw_info["u16_le_hex"] = f"0x{raw_info['u16_le']:04x}"
            if len(chunk) >= 4:
                raw_info["u32_le"] = struct.unpack_from("<I", chunk, 0)[0]
                raw_info["u32_le_hex"] = f"0x{raw_info['u32_le']:08x}"
            if RAM_DATA_VA <= addr < (RAM_DATA_VA + RAM_DATA_SIZE):
                raw_info["is_initialized_dot_data"] = True

        return {
            "query": target,
            "addr": fmt_hex(addr),
            "region": (
                {
                    "name": region.name,
                    "range": f"{fmt_hex(region.start_va)}..{fmt_hex(region.end_va)}",
                    "perms": region.perms,
                    "description": region.description,
                }
                if region is not None
                else None
            ),
            "xcod_offset": f"0x{xcod_off:06x}" if xcod_off is not None else None,
            "enclosing_function": (
                {
                    "addr": fmt_hex(int(fn["addr"])),
                    "end_addr": fmt_hex(int(fn["end_addr"])),
                    "name": str(fn["name"]),
                    "offset": addr - int(fn["addr"]),
                }
                if fn is not None
                else None
            ),
            "symbols": [{"name": str(r["name"]), "kind": str(r["kind"]), "detail": str(r["detail"])} for r in sym_rows],
            "cave": cave_hit,
            "anchor": anchor_hit,
            "bytes": raw_info,
        }


def _extract_match_line(text: str, query: str) -> str:
    q_low = query.lower()
    for idx, line in enumerate(text.splitlines(), start=1):
        if q_low in line.lower():
            return f"L{idx}: {line.strip()[:160]}"
    first = text.splitlines()[0].strip() if text else ""
    return first[:160]
