#!/usr/bin/env python3
"""Agent-First Ghidra 12.2 逆向工具包（re_toolkit / mm3a_re.py）纯离线单元测试（CI 零 Ghidra/rizin 依赖）。"""
from __future__ import annotations

from contextlib import redirect_stderr, redirect_stdout
import io
import json
import os
from pathlib import Path
import struct
import sys
import tempfile
import unittest
from unittest import mock

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import manifest_loader  # noqa: E402
from re_toolkit import (  # noqa: E402
    ReIndexStore,
    ToolchainStatus,
    build_seed_symbols,
    compute_seed_fingerprint,
    diff_patched_xcod,
    disasm_xcod,
    ingest_jsonl_to_sqlite,
    parse_ld_symbols,
    region_for_addr,
    va_to_xcod_offset,
    xcod_offset_to_va,
)
from re_toolkit.cli import main as re_cli_main  # noqa: E402
from re_toolkit.disasm_bridge import _disasm_via_llvm_objdump, _disasm_via_rizin  # noqa: E402
from re_toolkit.indexer import is_index_fresh  # noqa: E402
from re_toolkit.memory_map import DEFAULT_LD_SYMBOLS_PATH, is_canonical_func_entry  # noqa: E402
from re_toolkit.toolchain import BUNDLES_DIR, apply_patch_bundle_to_xcod, resolve_cache_dir  # noqa: E402


def _write_synthetic_jsonl(path: Path) -> None:
    records = [
        {
            "t": "func",
            "addr": 0x100270EC,
            "end_addr": 0x10027118,
            "size": 44,
            "name": "stock_audio_i2s_reset",
            "signature": "void stock_audio_i2s_reset(void)",
            "c_code": "void stock_audio_i2s_reset(void) {\n  stock_dac_spr_set(0);\n  *(byte *)0x0004e53e = 0;\n}",
            "disasm": "0x100270ec: 0145      c.li a0, 0\n0x100270ee: efff5ff0  jal stock_dac_spr_set\n0x100270f2: 8280      ret",
            "callers": [0x1001D6DA],
            "callees": [0x10027022],
            "decompile_ok": 1,
        },
        {
            "t": "func",
            "addr": 0x10027022,
            "end_addr": 0x10027070,
            "size": 78,
            "name": "stock_dac_spr_set",
            "signature": "void stock_dac_spr_set(int sr)",
            "c_code": "void stock_dac_spr_set(int sr) {\n  *(byte *)0x000142fc = (byte)sr;\n}",
            "disasm": "0x10027022: 8280      ret",
            "callers": [0x100270EC],
            "callees": [],
            "decompile_ok": 1,
        },
        {
            "t": "func",
            "addr": 0x1001D6DA,
            "end_addr": 0x1001D71E,
            "size": 68,
            "name": "stock_acm_i2s_reinit",
            "signature": "void stock_acm_i2s_reinit(void)",
            "c_code": "void stock_acm_i2s_reinit(void) {\n  stock_audio_i2s_reset();\n}",
            "disasm": "0x1001d6da: 000000ef  jal stock_audio_i2s_reset",
            "callers": [0x100237B0, 0x1001D6DA],  # 故意含自环以验证 callgraph 环安全
            "callees": [0x100270EC, 0x1001D6DA],
            "decompile_ok": 1,
        },
        {
            "t": "func",
            "addr": 0x100237B0,
            "end_addr": 0x100237E0,
            "size": 48,
            "name": "FUN_100237b0",
            "signature": "void FUN_100237b0(void)",
            "c_code": "void FUN_100237b0(void) {\n  stock_acm_i2s_reinit();\n}",
            "disasm": "0x100237c0: 000000ef  jal stock_acm_i2s_reinit",
            "callers": [],
            "callees": [0x1001D6DA],
            "decompile_ok": 1,
        },
        {"t": "xref", "from": 0x100237C0, "from_func": 0x100237B0, "to": 0x1001D6DA, "ref_type": "UNCONDITIONAL_CALL"},
        {"t": "xref", "from": 0x1001D6FC, "from_func": 0x1001D6DA, "to": 0x100270EC, "ref_type": "UNCONDITIONAL_CALL"},
        {"t": "xref", "from": 0x100270EE, "from_func": 0x100270EC, "to": 0x10027022, "ref_type": "UNCONDITIONAL_CALL"},
        {"t": "xref", "from": 0x100270F0, "from_func": 0x100270EC, "to": 0x0004E53E, "ref_type": "WRITE"},
        {"t": "sym", "addr": 0x100270EC, "name": "stock_audio_i2s_reset", "kind": "ld_symbol", "detail": "stock_125_symbols.ld"},
        {"t": "sym", "addr": 0x10027022, "name": "stock_dac_spr_set", "kind": "ld_symbol", "detail": "stock_125_symbols.ld"},
        {"t": "sym", "addr": 0x1001D6DA, "name": "stock_acm_i2s_reinit", "kind": "ld_symbol", "detail": "stock_125_symbols.ld"},
        {"t": "sym", "addr": 0x0004E53E, "name": "SYS_SR_CUR", "kind": "ram", "detail": "sys_cb+0x52"},
        {"t": "sym", "addr": 0x1001A6C4, "name": "cave_C18", "kind": "cave", "detail": "Module Pop Guard"},
        {
            "t": "meta",
            "ghidra_version": "12.2",
            "language_id": "RISCV:LE:32:default",
            "decompile_ok_count": 4,
            "decompile_fail_count": 0,
        },
    ]
    with path.open("w", encoding="utf-8") as fh:
        for rec in records:
            fh.write(json.dumps(rec) + "\n")


class TestMemoryMapAndSeeds(unittest.TestCase):
    def test_memory_regions_and_xcod_translation(self) -> None:
        self.assertEqual(region_for_addr(0x00001000).name, "SFR")  # type: ignore[union-attr]
        self.assertEqual(region_for_addr(0x000142FC).name, "RAM_SYS")  # type: ignore[union-attr]
        self.assertEqual(region_for_addr(0x00017EC4).name, "RAM_DATA")  # type: ignore[union-attr]
        self.assertEqual(region_for_addr(0x000244E2).name, "RAM_RELOC_CODE")  # type: ignore[union-attr]
        self.assertEqual(region_for_addr(0x0004E53E).name, "RAM_HEAP_BSS")  # type: ignore[union-attr]
        self.assertEqual(region_for_addr(0x0008488C).name, "MASK_ROM")  # type: ignore[union-attr]
        self.assertEqual(region_for_addr(0x100270EC).name, "XCOD")  # type: ignore[union-attr]
        self.assertIsNone(region_for_addr(0x20000000))

        # XIP, .data, RAM relocated VA <-> XCOD offset
        self.assertEqual(va_to_xcod_offset(0x100270EC), 0x0270EC)
        self.assertEqual(va_to_xcod_offset(0x00016000), 0x001400)
        self.assertEqual(va_to_xcod_offset(0x00017EC4), 0x0032C4)
        self.assertEqual(va_to_xcod_offset(0x000244E2), 0x0038E2)
        self.assertIsNone(va_to_xcod_offset(0x0004E53E))

        self.assertEqual(xcod_offset_to_va(0x001400), 0x00016000)
        self.assertEqual(xcod_offset_to_va(0x0038E2), 0x000244E2)
        self.assertEqual(xcod_offset_to_va(0x0270EC), 0x100270EC)

    def test_seed_symbols_from_real_manifest_and_ld(self) -> None:
        manifest = manifest_loader.load_manifest()
        ld_syms = parse_ld_symbols(DEFAULT_LD_SYMBOLS_PATH)
        self.assertGreaterEqual(len(ld_syms), 70)

        seeds = build_seed_symbols(manifest, DEFAULT_LD_SYMBOLS_PATH)
        by_kind: dict[str, list] = {}
        for s in seeds:
            by_kind.setdefault(s.kind, []).append(s)

        self.assertEqual(len(by_kind["anchor"]), len(manifest.patch_anchors))
        self.assertEqual(len(by_kind["cave"]), len(manifest.code_caves))
        self.assertGreaterEqual(len(by_kind["ram"]), 15)

        # 验证函数入口分类：真函数入口为 True，mid-function / tail / data table 为 False
        self.assertTrue(is_canonical_func_entry("stock_audio_i2s_reset", 0x100270EC))
        self.assertTrue(is_canonical_func_entry("stock_acm_i2s_reinit", 0x1001D6DA))
        self.assertFalse(is_canonical_func_entry("stock_acm_i2s_reinit_tail", 0x1001D6E2))
        self.assertFalse(is_canonical_func_entry("stock_dac_spr_set_body", 0x10027026))
        self.assertFalse(is_canonical_func_entry("stock_vol_q15_table", 0x1009282C))

        # 确定性指纹验证
        fp1 = compute_seed_fingerprint()
        fp2 = compute_seed_fingerprint()
        self.assertEqual(fp1, fp2)
        self.assertEqual(len(fp1), 16)


class TestSqliteStoreAndQueries(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp_dir = Path(self._tmp.name)
        self.jsonl_path = self.tmp_dir / "export.jsonl"
        self.db_path = self.tmp_dir / "index.sqlite"
        _write_synthetic_jsonl(self.jsonl_path)
        self.summary = ingest_jsonl_to_sqlite(
            self.jsonl_path,
            self.db_path,
            extra_meta={
                "baseline_sha256": "abc123",
                "seed_fingerprint": "fp999",
            },
        )

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def test_ingest_and_freshness(self) -> None:
        self.assertEqual(self.summary["function_count"], 4)
        self.assertEqual(self.summary["xref_count"], 4)
        self.assertTrue(self.db_path.is_file())

        fresh, reason, _ = is_index_fresh(self.db_path, "abc123", "fp999")
        self.assertTrue(fresh)
        self.assertEqual(reason, "fresh")

        fresh2, reason2, _ = is_index_fresh(self.db_path, "abc123", "fp_changed")
        self.assertFalse(fresh2)
        self.assertEqual(reason2, "seed_fingerprint_changed")

        fresh3, reason3, _ = is_index_fresh(self.db_path, "other_sha", "fp999")
        self.assertFalse(fresh3)
        self.assertEqual(reason3, "baseline_sha256_changed")

    def test_decompile_xrefs_callgraph_search_info(self) -> None:
        manifest = manifest_loader.load_manifest()
        with ReIndexStore(self.db_path) as store:
            # decompile by symbol + mid-function hex + truncation
            dec = store.decompile("stock_audio_i2s_reset", with_asm=True, max_lines=2)
            self.assertEqual(dec["func_addr"], "0x100270ec")
            self.assertIn("stock_dac_spr_set(0)", dec["c_code"])
            self.assertTrue(dec["c_truncated"])
            self.assertEqual(dec["c_total_lines"], 4)
            self.assertIn("disasm", dec)

            dec_mid = store.decompile("0x100270F0")
            self.assertEqual(dec_mid["name"], "stock_audio_i2s_reset")
            self.assertEqual(dec_mid["offset_in_func"], 4)

            # xrefs in/out/both
            xr = store.xrefs("0x1001D6DA", direction="both")
            self.assertEqual(xr["incoming_total"], 1)
            self.assertEqual(xr["incoming"][0]["from_addr"], "0x100237c0")
            self.assertEqual(xr["outgoing_total"], 1)
            self.assertEqual(xr["outgoing"][0]["to_name"], "stock_audio_i2s_reset")

            # RAM data xref
            ram_xr = store.xrefs("SYS_SR_CUR", direction="in")
            self.assertEqual(ram_xr["incoming_total"], 1)
            self.assertEqual(ram_xr["incoming"][0]["ref_type"], "WRITE")

            # callgraph with cycle safety
            cg = store.callgraph("stock_acm_i2s_reinit", depth=3, direction="both")
            down_names = [n["name"] for n in cg["down"]["nodes"]]
            up_names = [n["name"] for n in cg["up"]["nodes"]]
            self.assertIn("stock_audio_i2s_reset", down_names)
            self.assertIn("stock_dac_spr_set", down_names)
            self.assertIn("FUN_100237b0", up_names)

            # search across c, sym, and hex literal
            res_c = store.search("stock_dac_spr_set", scope="c")
            self.assertGreaterEqual(res_c["count"], 1)
            res_hex = store.search("0x0004e53e", scope="c")
            self.assertGreaterEqual(res_hex["count"], 1)
            res_sym = store.search("SYS_SR", scope="sym")
            self.assertEqual(res_sym["hits"][0]["name"], "SYS_SR_CUR")

            # info with synthetic XCOD for .data inspection + cave overlap
            fake_xcod = bytearray(0x97E00)
            struct.pack_into("<H", fake_xcod, 0x0032C4, 100)  # 0x00017EC4 -> 100 ms
            info_data = store.info("0x00017EC4", manifest, xcod_bytes=bytes(fake_xcod))
            self.assertEqual(info_data["region"]["name"], "RAM_DATA")
            self.assertEqual(info_data["bytes"]["u16_le"], 100)
            self.assertTrue(info_data["bytes"]["is_initialized_dot_data"])

            info_cave = store.info("cave_C18", manifest, xcod_bytes=bytes(fake_xcod))
            self.assertEqual(info_cave["cave"]["id"], "C18")


class TestDisasmBridgeAndBundlePatching(unittest.TestCase):
    def test_apply_real_v2_full_bundle_on_synthetic_xcod(self) -> None:
        bundle_path = BUNDLES_DIR / "v2-full.json"
        spec = json.loads(bundle_path.read_text(encoding="utf-8"))
        # 构造一个满足所有 expectBytesHex 的合成 XCOD 镜像，验证离线补丁合成与篡改校验
        stock = bytearray(0x97E00)
        for entry in spec["patches"]:
            self.assertNotIn("expectBytes", entry)
            self.assertNotIn("patchBytes", entry)
            off = int(entry["xcodOffset"])
            expect = bytes.fromhex(entry["expectBytesHex"])
            stock[off : off + len(expect)] = expect

        patched = apply_patch_bundle_to_xcod(bytes(stock), bundle_path)
        self.assertEqual(len(patched), len(stock))
        first = spec["patches"][0]
        off0 = int(first["xcodOffset"])
        patch0 = bytes.fromhex(first["patchBytesHex"])
        self.assertEqual(patched[off0 : off0 + len(patch0)], patch0)

        # 篡改 expectBytesHex 必须 fail-closed 报错
        bad_stock = bytearray(stock)
        bad_stock[off0] ^= 0xFF
        with self.assertRaises(ValueError):
            apply_patch_bundle_to_xcod(bytes(bad_stock), bundle_path)

        # 缺失或非法十六进制字段必须 fail-closed 报错
        with tempfile.TemporaryDirectory() as td:
            for bad_entry in (
                {"id": "missing_hex", "xcodOffset": 0, "expectBytes": [0], "patchBytes": [1]},
                {"id": "odd_hex", "xcodOffset": 0, "expectBytesHex": "0", "patchBytesHex": "01"},
                {"id": "non_hex", "xcodOffset": 0, "expectBytesHex": "zz", "patchBytesHex": "01"},
                {"id": "space_hex", "xcodOffset": 0, "expectBytesHex": "00 11", "patchBytesHex": "0011"},
            ):
                bad_bundle = Path(td) / f"{bad_entry['id']}.json"
                bad_bundle.write_text(json.dumps({"patches": [bad_entry]}), encoding="utf-8")
                with self.assertRaises(ValueError):
                    apply_patch_bundle_to_xcod(bytes(stock), bad_bundle)

    def test_rizin_and_llvm_parsers_with_mocked_subproc(self) -> None:
        mock_rizin_out = json.dumps(
            [
                {"offset": 0x1001D6FC, "size": 2, "bytes": "0145", "disasm": "c.li a0, 0"},
                {"offset": 0x1001D6FE, "size": 2, "bytes": "8280", "disasm": "ret"},
            ]
        )
        with mock.patch("re_toolkit.disasm_bridge.subprocess.run") as m_run:
            m_run.return_value = mock.Mock(returncode=0, stdout=mock_rizin_out, stderr="")
            lines = _disasm_via_rizin(Path("/usr/bin/rizin"), b"\x01\x45\x82\x80", 0x1001D6FC, 2)
        self.assertEqual(len(lines), 2)
        self.assertEqual(lines[0].addr, 0x1001D6FC)
        self.assertEqual(lines[0].disasm, "c.li a0, 0")

        mock_objdump_out = (
            "1001d6fc: 01 45       li\ta0, 0\n"
            "1001d6fe: 82 80       ret\n"
        )
        with mock.patch("re_toolkit.disasm_bridge.subprocess.run") as m_run:
            m_run.return_value = mock.Mock(returncode=0, stdout=mock_objdump_out, stderr="")
            lines2 = _disasm_via_llvm_objdump(Path("/usr/bin/llvm-objdump"), b"\x01\x45\x82\x80", 0x1001D6FC, 2)
        self.assertEqual(len(lines2), 2)
        self.assertEqual(lines2[1].hex_bytes, "8280")

    def test_diff_patched_xcod_with_mock_backend(self) -> None:
        stock = bytearray(0x97E00)
        patched = bytearray(0x97E00)
        stock[0x01D6FC:0x01D700] = bytes.fromhex("01458280")
        patched[0x01D6FC:0x01D700] = bytes.fromhex("05458280")

        fake_tc = ToolchainStatus(
            ghidra_headless=None,
            ghidra_version=None,
            ghidra_java_min=None,
            java_home=None,
            java_major=None,
            rizin_bin=Path("/fake/rizin"),
            rizin_version="0.9.1",
            rizin_riscv_supported=True,
            capstone_version=None,
            llvm_objdump=None,
            preferred_disasm_backend="rizin",
        )
        side_effects = [
            mock.Mock(
                returncode=0,
                stdout=json.dumps(
                    [
                        {"offset": 0x1001D6FC, "size": 2, "bytes": "0145", "disasm": "c.li a0, 0"},
                        {"offset": 0x1001D6FE, "size": 2, "bytes": "8280", "disasm": "ret"},
                    ]
                ),
                stderr="",
            ),
            mock.Mock(
                returncode=0,
                stdout=json.dumps(
                    [
                        {"offset": 0x1001D6FC, "size": 2, "bytes": "0545", "disasm": "c.li a0, 1"},
                        {"offset": 0x1001D6FE, "size": 2, "bytes": "8280", "disasm": "ret"},
                    ]
                ),
                stderr="",
            ),
        ]
        with mock.patch("re_toolkit.disasm_bridge.subprocess.run", side_effect=side_effects):
            diff = diff_patched_xcod(
                bytes(stock), bytes(patched), 0x1001D6FC, profile="v2-full", count=2, toolchain=fake_tc
            )
        self.assertEqual(diff["changed_instructions"], 1)
        self.assertTrue(diff["rows"][0]["changed"])
        self.assertFalse(diff["rows"][1]["changed"])

        # 如果本机安装了 capstone，额外验证 Bluetrum 自定义非法指令不中断反汇编流
        try:
            import capstone  # noqa: F401, PLC0415
        except ImportError:
            return
        custom_buf = bytearray(0x97E00)
        custom_buf[0x01D6FC:0x01D702] = bytes.fromhex("01450b008280")
        res = disasm_xcod(bytes(custom_buf), 0x1001D6FC, count=3, backend="capstone")
        self.assertEqual(res["backend"], "capstone")
        self.assertGreaterEqual(res["count"], 2)


class TestWorktreeCacheSharing(unittest.TestCase):
    def test_child_worktree_fallback_and_shared_write_symlink(self) -> None:
        fake_sha = "e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e"
        sha12 = fake_sha[:12]
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            main_root = root / "main_repo"
            child_root = root / "child_wt"
            main_root.mkdir()
            child_root.mkdir()

            # 1. 主仓已有 index.sqlite 时，子 worktree 只读查询自动回退至主仓 .cache/re/<sha12>
            main_idx_dir = main_root / ".cache" / "re" / sha12
            main_idx_dir.mkdir(parents=True)
            (main_idx_dir / "index.sqlite").write_bytes(b"sqlite-placeholder")

            with (
                mock.patch.dict(os.environ, {}, clear=False),
                mock.patch("re_toolkit.toolchain.resolve_main_worktree_root", return_value=main_root),
            ):
                os.environ.pop("MM3A_RE_CACHE_DIR", None)
                resolved_read = resolve_cache_dir(fake_sha, for_write=False, repo_root=child_root)
                self.assertEqual(resolved_read, main_idx_dir)

                # 2. 写入模式在子 worktree 无 .cache/re 时落盘主仓并自动建零拷贝符号链接
                resolved_write = resolve_cache_dir(fake_sha, for_write=True, repo_root=child_root)
                self.assertEqual(resolved_write, main_idx_dir)
                child_link = child_root / ".cache" / "re"
                self.assertTrue(child_link.is_symlink())
                self.assertEqual(child_link.resolve(), (main_root / ".cache" / "re").resolve())


class TestCliEndToEnd(unittest.TestCase):
    def test_cli_queries_against_isolated_cache(self) -> None:
        manifest = manifest_loader.load_manifest()
        sha12 = manifest.baseline_version().sha256[:12]

        with tempfile.TemporaryDirectory() as tmp:
            cache_root = Path(tmp)
            cache_dir = cache_root / sha12
            cache_dir.mkdir(parents=True, exist_ok=True)
            jsonl = cache_dir / "export.jsonl"
            _write_synthetic_jsonl(jsonl)
            ingest_jsonl_to_sqlite(
                jsonl,
                cache_dir / "index.sqlite",
                extra_meta={
                    "baseline_sha256": manifest.baseline_version().sha256,
                    "seed_fingerprint": compute_seed_fingerprint(),
                },
            )

            with mock.patch.dict(os.environ, {"MM3A_RE_CACHE_DIR": str(cache_root)}):
                buf = io.StringIO()
                with redirect_stdout(buf):
                    rc = re_cli_main(["decompile", "stock_audio_i2s_reset"])
                self.assertEqual(rc, 0)
                payload = json.loads(buf.getvalue())
                self.assertEqual(payload["name"], "stock_audio_i2s_reset")

                buf_txt = io.StringIO()
                with redirect_stdout(buf_txt):
                    rc2 = re_cli_main(["xrefs", "0x1001D6DA", "--text"])
                self.assertEqual(rc2, 0)
                self.assertIn("0x100237c0", buf_txt.getvalue())

                err_buf = io.StringIO()
                with redirect_stderr(err_buf):
                    rc_miss = re_cli_main(["decompile", "nonexistent_symbol_xyz"])
                self.assertEqual(rc_miss, 1)


if __name__ == "__main__":
    unittest.main()
