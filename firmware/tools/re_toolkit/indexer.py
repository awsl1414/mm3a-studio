"""Ghidra 12.2 Headless 离线分析编排与持久 .gpr 脚本执行器。"""
from __future__ import annotations

from dataclasses import dataclass
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent.parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import manifest_loader  # noqa: E402
from .memory_map import (  # noqa: E402
    DEFAULT_LD_SYMBOLS_PATH,
    GHIDRA_SCRIPTS_DIR,
    build_seed_symbols,
    compute_seed_fingerprint,
    write_seed_tsv,
)
from .store import ReIndexStore, ingest_jsonl_to_sqlite  # noqa: E402
from .toolchain import (  # noqa: E402
    detect_toolchain,
    ensure_stock_xcod,
    resolve_baseline_fot,
    resolve_cache_dir,
)

GHIDRA_PROJECT_NAME = "mm3a_125"
GHIDRA_PROCESSOR = "RISCV:LE:32:default"
GHIDRA_CSPEC = "gcc"
GHIDRA_BASE_ADDR = "0x10000000"


@dataclass(frozen=True)
class IndexResult:
    cache_dir: Path
    db_path: Path
    gpr_path: Path
    baseline_fot: Path
    baseline_sha256: str
    seed_fingerprint: str
    rebuilt: bool
    ghidra_seconds: float
    ingest_seconds: float
    total_seconds: float
    function_count: int
    xref_count: int
    symbol_count: int
    meta: dict[str, str]

    def to_dict(self) -> dict[str, Any]:
        return {
            "rebuilt": self.rebuilt,
            "cache_dir": str(self.cache_dir),
            "db_path": str(self.db_path),
            "gpr_path": str(self.gpr_path),
            "baseline_fot": str(self.baseline_fot),
            "baseline_sha256": self.baseline_sha256,
            "seed_fingerprint": self.seed_fingerprint,
            "timing_sec": {
                "ghidra": round(self.ghidra_seconds, 3),
                "ingest": round(self.ingest_seconds, 3),
                "total": round(self.total_seconds, 3),
            },
            "counts": {
                "functions": self.function_count,
                "xrefs": self.xref_count,
                "symbols": self.symbol_count,
                "decompile_ok": int(self.meta.get("decompile_ok_count", "0")),
                "decompile_fail": int(self.meta.get("decompile_fail_count", "0")),
            },
            "ghidra_version": self.meta.get("ghidra_version"),
            "language_id": self.meta.get("language_id"),
        }


def is_index_fresh(db_path: Path, expected_baseline_sha: str, expected_seed_fp: str) -> tuple[bool, str, dict[str, str]]:
    if not db_path.is_file():
        return False, "missing", {}
    try:
        with ReIndexStore(db_path) as store:
            meta = store.get_meta()
    except Exception as exc:
        return False, f"unreadable: {exc}", {}

    if meta.get("baseline_sha256") != expected_baseline_sha:
        return False, "baseline_sha256_changed", meta
    if meta.get("seed_fingerprint") != expected_seed_fp:
        return False, "seed_fingerprint_changed", meta
    return True, "fresh", meta


def build_ghidra_index(
    *,
    fot_path: Path | None = None,
    force: bool = False,
    verbose: bool = False,
) -> IndexResult:
    """使用 Ghidra 12.2 Headless 全量分析 MM3A 1.2.5 XCOD 并原子生成 SQLite 索引。"""
    t_total_start = time.perf_counter()
    manifest = manifest_loader.load_manifest()
    resolved_fot, fot_sha = resolve_baseline_fot(fot_path)
    if resolved_fot is None or fot_sha is None:
        raise FileNotFoundError(
            "未找到官方 MM3A-1.2.5.fot 基线固件。请设置 MM3A_OFFICIAL_FW_DIR 或通过 --fot <path> 指定。"
        )

    expected_sha = manifest.baseline_version().sha256
    if fot_sha != expected_sha:
        raise ValueError(
            f"基线 .fot SHA-256 校验失败：期望 {expected_sha}，实际 {fot_sha} ({resolved_fot})"
        )

    cache_dir = resolve_cache_dir(fot_sha, for_write=True)
    db_path = cache_dir / "index.sqlite"
    proj_dir = cache_dir / "ghidra_proj"
    gpr_path = proj_dir / f"{GHIDRA_PROJECT_NAME}.gpr"
    seed_fp = compute_seed_fingerprint()

    if not force:
        fresh, _reason, meta = is_index_fresh(db_path, fot_sha, seed_fp)
        if fresh and gpr_path.is_file():
            elapsed = time.perf_counter() - t_total_start
            return IndexResult(
                cache_dir=cache_dir,
                db_path=db_path,
                gpr_path=gpr_path,
                baseline_fot=resolved_fot,
                baseline_sha256=fot_sha,
                seed_fingerprint=seed_fp,
                rebuilt=False,
                ghidra_seconds=0.0,
                ingest_seconds=0.0,
                total_seconds=elapsed,
                function_count=int(meta.get("function_count", "0")),
                xref_count=int(meta.get("xref_count", "0")),
                symbol_count=int(meta.get("symbol_count", "0")),
                meta=meta,
            )

    tc = detect_toolchain()
    if tc.ghidra_headless is None:
        raise RuntimeError(
            "未检测到 Ghidra analyzeHeadless。请安装 Ghidra 12.2（brew install --cask ghidra）"
            "或设置环境变量 GHIDRA_ANALYZE_HEADLESS。"
        )

    xcod_path, _xcod_bytes, _ = ensure_stock_xcod(resolved_fot, cache_dir)
    seeds = build_seed_symbols(manifest, DEFAULT_LD_SYMBOLS_PATH)
    seed_tsv_path = cache_dir / "seed_symbols.tsv"
    write_seed_tsv(seeds, seed_tsv_path)

    jsonl_path = cache_dir / "ghidra_export.jsonl"
    if jsonl_path.exists():
        jsonl_path.unlink()

    if proj_dir.exists():
        shutil.rmtree(proj_dir)
    proj_dir.mkdir(parents=True, exist_ok=True)

    # Ghidra 12.2 ProjectLocator 禁止项目路径包含以 `.` 开头的目录段（如 `.cache`），
    # 因此若目标路径含点号目录，先在系统临时目录中执行分析再迁移回 `.cache/re/<sha12>/ghidra_proj`。
    needs_staging = any(part.startswith(".") for part in proj_dir.resolve().parts)
    staging_ctx = tempfile.TemporaryDirectory(prefix="mm3a_ghidra_proj_") if needs_staging else None
    try:
        active_proj_dir = Path(staging_ctx.name) if staging_ctx is not None else proj_dir

        cmd = [
            str(tc.ghidra_headless),
            str(active_proj_dir),
            GHIDRA_PROJECT_NAME,
            "-import",
            str(xcod_path),
            "-overwrite",
            "-loader",
            "BinaryLoader",
            "-loader-baseAddr",
            GHIDRA_BASE_ADDR,
            "-processor",
            GHIDRA_PROCESSOR,
            "-cspec",
            GHIDRA_CSPEC,
            "-scriptPath",
            str(GHIDRA_SCRIPTS_DIR),
            "-preScript",
            "mm3a_setup_memory.java",
            str(seed_tsv_path),
            str(cache_dir),
            "-postScript",
            "mm3a_export_index.java",
            str(jsonl_path),
            str(seed_tsv_path),
        ]

        t_ghidra_start = time.perf_counter()
        env = _build_ghidra_env(tc)
        proc = subprocess.run(
            cmd,
            env=env,
            stdin=subprocess.DEVNULL,
            capture_output=not verbose,
            text=True,
            check=False,
        )
        ghidra_seconds = time.perf_counter() - t_ghidra_start

        log_path = cache_dir / "ghidra_last_run.log"
        if not verbose:
            log_path.write_text(
                f"$ {' '.join(cmd)}\n\n--- STDOUT ---\n{proc.stdout}\n--- STDERR ---\n{proc.stderr}\n",
                encoding="utf-8",
            )

        if proc.returncode != 0 or not jsonl_path.is_file():
            tail = ""
            if not verbose:
                tail_lines = (proc.stderr or proc.stdout or "").splitlines()[-25:]
                tail = "\n" + "\n".join(tail_lines)
            raise RuntimeError(
                f"Ghidra Headless 执行失败（exit={proc.returncode}，日志见 {log_path}）{tail}"
            )

        if staging_ctx is not None:
            for item in active_proj_dir.iterdir():
                dest = proj_dir / item.name
                if dest.exists():
                    if dest.is_dir():
                        shutil.rmtree(dest)
                    else:
                        dest.unlink()
                shutil.move(str(item), str(dest))
    finally:
        if staging_ctx is not None:
            staging_ctx.cleanup()

    t_ingest_start = time.perf_counter()
    ingested = ingest_jsonl_to_sqlite(
        jsonl_path,
        db_path,
        extra_meta={
            "baseline_sha256": fot_sha,
            "baseline_version": manifest.current_patch_baseline,
            "seed_fingerprint": seed_fp,
            "ghidra_elapsed_sec": f"{ghidra_seconds:.3f}",
        },
    )
    ingest_seconds = time.perf_counter() - t_ingest_start
    total_seconds = time.perf_counter() - t_total_start

    return IndexResult(
        cache_dir=cache_dir,
        db_path=db_path,
        gpr_path=gpr_path,
        baseline_fot=resolved_fot,
        baseline_sha256=fot_sha,
        seed_fingerprint=seed_fp,
        rebuilt=True,
        ghidra_seconds=ghidra_seconds,
        ingest_seconds=ingest_seconds,
        total_seconds=total_seconds,
        function_count=int(ingested["function_count"]),
        xref_count=int(ingested["xref_count"]),
        symbol_count=int(ingested["symbol_count"]),
        meta=dict(ingested["meta"]),
    )


def run_live_ghidra_script(
    script_path: Path,
    script_args: list[str] | None = None,
    *,
    fot_path: Path | None = None,
) -> dict[str, Any]:
    """在不重新导入/重新分析的前提下，对已持久化 .gpr 项目运行自定义 Ghidra 脚本。"""
    tc = detect_toolchain()
    if tc.ghidra_headless is None:
        raise RuntimeError("未检测到 Ghidra analyzeHeadless。")

    resolved_fot, fot_sha = resolve_baseline_fot(fot_path)
    cache_dir = resolve_cache_dir(fot_sha)
    proj_dir = cache_dir / "ghidra_proj"
    gpr_path = proj_dir / f"{GHIDRA_PROJECT_NAME}.gpr"
    if not gpr_path.is_file():
        raise FileNotFoundError(
            f"未找到持久化 Ghidra 项目：{gpr_path}。请先运行 `make re-index`。"
        )

    script_resolved = script_path.resolve()
    if not script_resolved.is_file():
        raise FileNotFoundError(f"未找到 Ghidra 脚本：{script_resolved}")

    needs_staging = any(part.startswith(".") for part in proj_dir.resolve().parts)
    staging_ctx = tempfile.TemporaryDirectory(prefix="mm3a_ghidra_live_") if needs_staging else None
    try:
        if staging_ctx is not None:
            active_proj_dir = Path(staging_ctx.name) / "ghidra_proj"
            shutil.copytree(proj_dir, active_proj_dir)
        else:
            active_proj_dir = proj_dir

        cmd = [
            str(tc.ghidra_headless),
            str(active_proj_dir),
            GHIDRA_PROJECT_NAME,
            "-process",
            "xcod.bin",
            "-noanalysis",
            "-readOnly",
            "-scriptPath",
            f"{script_resolved.parent};{GHIDRA_SCRIPTS_DIR}",
            "-postScript",
            script_resolved.name,
            *(script_args or []),
        ]
        t0 = time.perf_counter()
        env = _build_ghidra_env(tc)
        proc = subprocess.run(cmd, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, check=False)
        elapsed = time.perf_counter() - t0
    finally:
        if staging_ctx is not None:
            staging_ctx.cleanup()
    return {
        "returncode": proc.returncode,
        "elapsed_sec": round(elapsed, 3),
        "script": str(script_resolved),
        "stdout": proc.stdout,
        "stderr": proc.stderr,
    }


def _build_ghidra_env(tc: Any) -> dict[str, str]:
    env = os.environ.copy()
    if tc.java_home is not None:
        env["JAVA_HOME"] = str(tc.java_home)
        env["PATH"] = f"{tc.java_home / 'bin'}{os.pathsep}{env.get('PATH', '')}"
    return env
