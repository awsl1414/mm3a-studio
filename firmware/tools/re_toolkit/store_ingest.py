"""Ghidra NDJSON 导出向 SQLite + FTS5 原子入库模块。"""
from __future__ import annotations

from datetime import datetime, timezone
import json
import os
from pathlib import Path
import sqlite3
from typing import Any

SCHEMA_SQL = """
CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE functions (
    addr INTEGER PRIMARY KEY,
    end_addr INTEGER NOT NULL,
    size INTEGER NOT NULL,
    name TEXT NOT NULL,
    signature TEXT NOT NULL,
    c_code TEXT NOT NULL,
    disasm TEXT NOT NULL,
    callers_json TEXT NOT NULL,
    callees_json TEXT NOT NULL,
    decompile_ok INTEGER NOT NULL
);

CREATE TABLE xrefs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    from_addr INTEGER NOT NULL,
    from_func INTEGER,
    to_addr INTEGER NOT NULL,
    ref_type TEXT NOT NULL
);

CREATE TABLE symbols (
    addr INTEGER NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    detail TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (addr, name, kind)
);

CREATE INDEX idx_functions_name ON functions(name COLLATE NOCASE);
CREATE INDEX idx_functions_end ON functions(end_addr);
CREATE INDEX idx_xrefs_to ON xrefs(to_addr);
CREATE INDEX idx_xrefs_from ON xrefs(from_addr);
CREATE INDEX idx_xrefs_from_func ON xrefs(from_func);
CREATE INDEX idx_symbols_addr ON symbols(addr);
CREATE INDEX idx_symbols_name ON symbols(name COLLATE NOCASE);
CREATE INDEX idx_symbols_kind ON symbols(kind);

CREATE VIRTUAL TABLE functions_fts USING fts5(
    name,
    signature,
    c_code,
    disasm,
    content='functions',
    content_rowid='addr',
    tokenize="unicode61 tokenchars '_'"
);
"""


def ingest_jsonl_to_sqlite(
    jsonl_path: Path,
    db_path: Path,
    extra_meta: dict[str, str] | None = None,
) -> dict[str, Any]:
    """将 Ghidra NDJSON 导出原子写入 SQLite + FTS5 索引（临时文件 + os.replace）。"""
    db_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_path = db_path.with_name(f"{db_path.name}.tmp.{os.getpid()}")
    if tmp_path.exists():
        tmp_path.unlink()

    func_rows: list[tuple[Any, ...]] = []
    xref_rows: list[tuple[Any, ...]] = []
    sym_rows: list[tuple[Any, ...]] = []
    meta_map: dict[str, str] = {
        "schema_version": "1",
        "built_at_utc": datetime.now(timezone.utc).isoformat(),
    }

    with jsonl_path.open("r", encoding="utf-8") as fh:
        for raw_line in fh:
            line = raw_line.strip()
            if not line:
                continue
            rec = json.loads(line)
            kind = rec.get("t")
            if kind == "func":
                func_rows.append(
                    (
                        int(rec["addr"]),
                        int(rec["end_addr"]),
                        int(rec["size"]),
                        str(rec["name"]),
                        str(rec.get("signature", "")),
                        str(rec.get("c_code", "")),
                        str(rec.get("disasm", "")),
                        json.dumps([int(x) for x in rec.get("callers", [])]),
                        json.dumps([int(x) for x in rec.get("callees", [])]),
                        int(rec.get("decompile_ok", 0)),
                    )
                )
            elif kind == "xref":
                ff = rec.get("from_func")
                xref_rows.append(
                    (
                        int(rec["from"]),
                        int(ff) if ff is not None else None,
                        int(rec["to"]),
                        str(rec.get("ref_type", "UNKNOWN")),
                    )
                )
            elif kind == "sym":
                sym_rows.append(
                    (
                        int(rec["addr"]),
                        str(rec["name"]),
                        str(rec.get("kind", "unknown")),
                        str(rec.get("detail", "")),
                    )
                )
            elif kind == "meta":
                for k, v in rec.items():
                    if k != "t":
                        meta_map[str(k)] = str(v)

    if extra_meta:
        for k, v in extra_meta.items():
            meta_map[str(k)] = str(v)

    meta_map["function_count"] = str(len(func_rows))
    meta_map["xref_count"] = str(len(xref_rows))
    meta_map["symbol_count"] = str(len(sym_rows))

    conn = sqlite3.connect(str(tmp_path))
    try:
        conn.execute("PRAGMA journal_mode = OFF")
        conn.execute("PRAGMA synchronous = OFF")
        conn.execute("PRAGMA temp_store = MEMORY")
        conn.executescript(SCHEMA_SQL)
        conn.executemany(
            """
            INSERT OR REPLACE INTO functions
            (addr, end_addr, size, name, signature, c_code, disasm, callers_json, callees_json, decompile_ok)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            func_rows,
        )
        conn.executemany(
            "INSERT INTO xrefs (from_addr, from_func, to_addr, ref_type) VALUES (?, ?, ?, ?)",
            xref_rows,
        )
        conn.executemany(
            "INSERT OR IGNORE INTO symbols (addr, name, kind, detail) VALUES (?, ?, ?, ?)",
            sym_rows,
        )
        conn.executemany(
            "INSERT OR REPLACE INTO meta (key, value) VALUES (?, ?)",
            list(meta_map.items()),
        )
        conn.execute("INSERT INTO functions_fts(functions_fts) VALUES('rebuild')")
        conn.execute("ANALYZE")
        conn.commit()
    finally:
        conn.close()

    os.replace(tmp_path, db_path)
    return {
        "db_path": str(db_path),
        "function_count": len(func_rows),
        "xref_count": len(xref_rows),
        "symbol_count": len(sym_rows),
        "meta": meta_map,
    }
