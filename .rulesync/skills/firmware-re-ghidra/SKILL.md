---
name: firmware-re-ghidra
description: Agent-First BT8961B (MM3A 1.2.5) Ghidra 12.2 pre-indexed reverse-engineering CLI (`mm3a_re.py`) workflow, sub-50 ms C decompilation/xrefs/callgraph queries, sub-second patched RV32IMC diffs, and anti-false-green Unicorn stubbing discipline
---

# BT8961B Agent-First Reverse-Engineering Workflow (`mm3a_re.py`)

Use `firmware/tools/mm3a_re.py` as the **primary** reverse-engineering interface for MOONDROP MM3A (`BT8961B`, RV32IMC). It pairs a pre-indexed **Ghidra 12.2 Headless** SQLite + FTS5 cache (`.cache/re/<sha12>/index.sqlite`, sub-50 ms queries) with a sub-second RV32IMC disassembler/diff engine (`rizin` with riscv plugin / in-process `Capstone 5` / `llvm-objdump`) for live stock vs patched (`v2-lite`/`v2-full`/`v2-debug`) verification.

## 1. Quick Start & Freshness Check

```bash
# 1. Verify Ghidra 12.2, disassembler backend, MM3A-1.2.5.fot baseline, and index freshness
make re-status

# 2. Build (or refresh when stock_125_symbols.ld / manifest.json changes)
make re-index
# Force full rebuild:
make re-index-force
```

- All outputs live under gitignored `.cache/re/<sha12>/` (`xcod.bin`, `ghidra_proj/mm3a_125.gpr`, `index.sqlite`). NEVER commit `.fot`, `.bin`, `.gpr`, `.rep/`, or `.sqlite` files.
- **Zero-copy git worktree sharing**: `scripts/worktree-setup.sh` symlinks `.cache/re` from the main worktree, and `mm3a_re.py` automatically falls back to `<main_worktree>/.cache/re` in child worktrees so every agent immediately shares the sub-50 ms SQLite index with zero rebuild.
- `mm3a_re.py` auto-discovers `MM3A-1.2.5.fot` from `--fot`, `MM3A_OFFICIAL_FW_DIR`, `firmware/assets/official/`, the main git worktree, or local MM3A Studio cache, and fail-closed verifies SHA-256 against `firmware/baselines/manifest.json`.

## 2. Sub-50 ms Query Playbook (JSON default; pass `--text` for compact human view)

| Goal | Command |
| :--- | :--- |
| Decompile function to C + callers/callees | `uv run --group sim python firmware/tools/mm3a_re.py decompile stock_audio_i2s_reset [--with-asm] [--max-lines 200]` |
| Find all callers & RAM/SFR data xrefs | `uv run --group sim python firmware/tools/mm3a_re.py xrefs 0x1001D6DA [--direction in\|out\|both]` |
| Traverse multi-hop call tree | `uv run --group sim python firmware/tools/mm3a_re.py callgraph stock_acm_i2s_reinit --depth 2 [--direction down\|up\|both]` |
| Search across all decompiled C / asm / symbols | `uv run --group sim python firmware/tools/mm3a_re.py search stock_dac_spr_set [--scope c\|asm\|sym\|all] [--limit 30]` |
| Inspect region, cave/anchor overlap & `.data` value | `uv run --group sim python firmware/tools/mm3a_re.py info 0x00017EC4` |
| Disassemble stock or patched (`v2-*`) XCOD | `uv run --group sim python firmware/tools/mm3a_re.py disasm 0x1001D6FC --profile v2-full --count 20` |
| Side-by-side stock vs patched hook/cave diff | `uv run --group sim python firmware/tools/mm3a_re.py diff-patched v2-full --addr 0x1001D6FC --text` |
| Run custom Ghidra script on persisted `.gpr` | `uv run --group sim python firmware/tools/mm3a_re.py live-ghidra --script path/to/MyScript.java --args ...` |

## 3. Anti-False-Green Unicorn Discipline (MANDATORY)

1. **ALWAYS decompile every callee before stubbing anything in Unicorn**: Run `mm3a_re.py decompile <callee>` and `mm3a_re.py callgraph <entry> --depth 2` BEFORE adding a `custom_hooks` stub in `firmware/tools/unicorn_verify/`. Stubbing an uninspected callee hides real hardware side effects (e.g., `stock_audio_i2s_reset` @ `0x100270EC` calling `stock_dac_spr_set(0)` and resetting `SYS_SR_CUR` / `0x142FC`, E-21).
2. **Verify both `.data` and RAM relocated code**: BT8961B copies `XCOD[0x1400:0x3400] -> 0x00016000..0x00018000` (`.data`, e.g., `0x17924`/`0x17930`/`0x17EC4`/`0x17EC6`/`0x17E54`) and `XCOD[0x3400:0xB000] -> 0x00024000..0x0002BC00` (RAM code + `R0`/`R1`). Both are pre-mapped in Ghidra and queryable via `info` / `decompile` / `xrefs`.
3. **Keep agent context bounded**: Always rely on default compact JSON and `--max-lines` / `--limit`; NEVER dump full binary disassembly or raw `ghidra_export.jsonl` into context.
4. **Verify every patched hook**: After editing `firmware/patches/src/*.S` and re-exporting `firmware/patches/bundles/*.json`, inspect the exact hook/cave delta with `mm3a_re.py diff-patched <profile> --anchor <id> --text` before running `make firmware-unicorn`.
