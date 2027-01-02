#!/usr/bin/env python3
"""MOONDROP MM3A (BT8961B RV32IMC) Agent-First Ghidra 12.2 逆向分析平台 CLI。

用法示例：
  uv run --group sim python firmware/tools/mm3a_re.py status
  uv run --group sim python firmware/tools/mm3a_re.py index
  uv run --group sim python firmware/tools/mm3a_re.py decompile stock_audio_i2s_reset
  uv run --group sim python firmware/tools/mm3a_re.py xrefs 0x1001D6DA
  uv run --group sim python firmware/tools/mm3a_re.py callgraph stock_acm_i2s_reinit --depth 2
  uv run --group sim python firmware/tools/mm3a_re.py diff-patched v2-full --addr 0x1001D6FC --text
"""
from __future__ import annotations

from pathlib import Path
import sys

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from re_toolkit.cli import main  # noqa: E402

if __name__ == "__main__":
    raise SystemExit(main())
