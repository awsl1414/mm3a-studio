#!/usr/bin/env python3
"""Python <-> Rust 跨语言 .fot 容器解析与 v2_cfg_t (16 B + CRC-8/SMBUS) 互验脚本。

纯离线运行，所有临时测试 .fot 均写入系统临时目录并用完即删，不污染工作区。
若本地存在官方基线 MM3A-1.2.5.fot，额外对其执行一次只读交叉比对。
"""
from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

REPO_ROOT = Path(__file__).resolve().parent.parent
TOOLS_DIR = REPO_ROOT / "firmware" / "tools"
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import mm3a_fot_tool as fot_tool  # noqa: E402
import test_firmware_tools as fw_tests  # noqa: E402


def resolve_cli_bin() -> Path:
    env_bin = os.environ.get("MM3A_CLI_BIN")
    if env_bin:
        candidate = Path(env_bin)
        if candidate.is_file():
            return candidate
        raise RuntimeError(f"MM3A_CLI_BIN 指向的文件不存在：{candidate}")

    exe_name = "mm3a-cli.exe" if os.name == "nt" else "mm3a-cli"
    for profile in ("debug", "release"):
        candidate = REPO_ROOT / "target" / profile / exe_name
        if candidate.is_file():
            return candidate

    subprocess.run(["cargo", "build", "--quiet", "-p", "mm3a-cli"], cwd=REPO_ROOT, check=True)
    candidate = REPO_ROOT / "target" / "debug" / exe_name
    if not candidate.is_file():
        raise RuntimeError(f"未能找到构建后的 mm3a-cli 二进制：{candidate}")
    return candidate


def run_cli_json(cli_bin: Path, args: list[str]) -> dict:
    proc = subprocess.run(
        [str(cli_bin), *args, "--json"],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        raise AssertionError(
            f"mm3a-cli {' '.join(args)} 失败（退出码 {proc.returncode}）：\nstdout={proc.stdout}\nstderr={proc.stderr}"
        )
    env = json.loads(proc.stdout)
    assert env.get("schemaVersion") == "1.0.0", f"schemaVersion 异常：{env}"
    assert env.get("ok") is True, f"期望 ok=true：{env}"
    return env["data"]


def compare_fot_python_vs_rust(cli_bin: Path, fot_path: Path, label: str) -> None:
    raw = fot_path.read_bytes()
    py_img = fot_tool.parse_fot(raw)
    rs_data = run_cli_json(cli_bin, ["fot", "inspect", str(fot_path)])

    py_regions = {r.name: r for r in py_img.regions}
    rs_regions = {r["name"]: r for r in rs_data["regions"]}
    py_xcod_size = py_regions["XCOD"].size
    py_xres_size = py_regions["XRES"].size
    rs_xcod_size = rs_regions["XCOD"]["size"]
    rs_xres_size = rs_regions["XRES"]["size"]

    assert rs_data["size_bytes"] == len(raw), f"[{label}] sizeBytes 不一致"
    assert rs_data["rom_product_id"] == py_img.rom_product_id, f"[{label}] romProductId 不一致"
    assert rs_xcod_size == py_xcod_size, f"[{label}] xcodSize 不一致"
    assert rs_xres_size == py_xres_size, f"[{label}] xresSize 不一致"
    assert rs_data["integrity_ok"] is True, f"[{label}] integrityOk 非 true"
    assert rs_data["fot_sha256"] == py_img.fot_sha256, f"[{label}] SHA-256 不一致"
    assert rs_regions["XCOD"]["sha256"] == fot_tool.sha256_hex(py_img.xcod), f"[{label}] XCOD SHA-256 不一致"
    assert rs_regions["XRES"]["sha256"] == fot_tool.sha256_hex(py_img.xres), f"[{label}] XRES SHA-256 不一致"

    print(
        f"✓ .fot 互验通过 [{label}]：size={len(raw)} B, "
        f"romPid=0x{py_img.rom_product_id:08X}, "
        f"xcod={py_xcod_size} B, xres={py_xres_size} B, "
        f"sha256={py_img.fot_sha256[:16]}..."
    )


def compare_v2_cfg_python_vs_rust(cli_bin: Path) -> None:
    vectors = [
        ("default", fot_tool.V2Cfg(), [], "10,10,10"),
        (
            "custom_full",
            fot_tool.V2Cfg(
                flags=(
                    fot_tool.V2_CFG_FLAG_LR_REVERSE
                    | fot_tool.V2_CFG_FLAG_AUTO_SLEEP_ENABLED
                    | fot_tool.V2_CFG_FLAG_LED_CUSTOM_RGB_EN
                    | fot_tool.V2_CFG_FLAG_BOOT_SOURCE_OVERRIDE
                    | fot_tool.V2_CFG_FLAG_USB_KEEPALIVE_EN
                ),
                sleep_timeout_sec=600,
                led_brightness=128,
                custom_rgb=(12, 34, 56),
                boot_default_source=1,
            ),
            ["--boot-source", "usb"],
            "12,34,56",
        ),
        (
            "prompt_muted_optical",
            fot_tool.V2Cfg(
                flags=fot_tool.V2_CFG_FLAG_PROMPT_TONE_MUTED | fot_tool.V2_CFG_FLAG_AUTO_SLEEP_ENABLED,
                sleep_timeout_sec=180,
                led_brightness=0,
                custom_rgb=(0, 0, 0),
                boot_default_source=3,
            ),
            ["--boot-source", "optical"],
            "0,0,0",
        ),
    ]

    for name, py_cfg, extra_args, rgb_arg in vectors:
        py_bytes = fot_tool.encode_v2_cfg(py_cfg)
        rs_enc = run_cli_json(
            cli_bin,
            [
                "protocol",
                "nvram-encode",
                "--flags",
                f"0x{py_cfg.flags:02X}",
                "--sleep-timeout-sec",
                str(py_cfg.sleep_timeout_sec),
                "--led-brightness",
                str(py_cfg.led_brightness),
                "--rgb",
                rgb_arg,
                *extra_args,
            ],
        )
        assert rs_enc["hex"] == py_bytes.hex(), (
            f"[v2_cfg_t:{name}] 编码不一致：rs={rs_enc['hex']} py={py_bytes.hex()}"
        )
        rs_dec = run_cli_json(cli_bin, ["protocol", "nvram-decode", py_bytes.hex()])
        assert rs_dec["integrityOk"] is True
        assert fot_tool.decode_v2_cfg(bytes.fromhex(rs_enc["hex"])) == py_cfg

    print(f"✓ v2_cfg_t 跨语言编解码互验通过（{len(vectors)} 组向量字节级完全一致）")


def find_official_baseline() -> Path | None:
    env_dir = os.environ.get("MM3A_OFFICIAL_FW_DIR")
    candidates = []
    if env_dir:
        candidates.append(Path(env_dir) / "MM3A-1.2.5.fot")
    candidates.append(REPO_ROOT / "firmware" / "assets" / "official" / "MM3A-1.2.5.fot")
    for path in candidates:
        if path.is_file():
            return path
    return None


def compare_patched_fot_python_vs_rust(cli_bin: Path, official: Path) -> None:
    """验证 Python build_patch.py 与 Rust mm3a-cli fot build 对 v2-full (+ XRES 静音包) 产出逐字节一致。"""
    py_exe = sys.executable
    profile_toml = REPO_ROOT / "firmware" / "patches" / "profiles" / "v2-full.toml"
    build_script = TOOLS_DIR / "build_patch.py"
    unicorn_script = TOOLS_DIR / "mm3a_unicorn_verify.py"

    with tempfile.TemporaryDirectory(prefix="mm3a-patch-interop-") as td:
        tmp_dir = Path(td)
        py_full = tmp_dir / "py-v2-full.fot"
        bundle_full = tmp_dir / "bundle-v2-full.json"
        rs_full = tmp_dir / "rs-v2-full.fot"

        subprocess.run(
            [
                py_exe,
                str(build_script),
                "--profile",
                str(profile_toml),
                "--baseline",
                str(official),
                "--out",
                str(py_full),
                "--export-bundle",
                str(bundle_full),
            ],
            cwd=REPO_ROOT,
            check=True,
            stdout=subprocess.DEVNULL,
        )
        run_cli_json(
            cli_bin,
            [
                "fot",
                "build",
                "--baseline",
                str(official),
                "--bundle",
                str(bundle_full),
                "--output",
                str(rs_full),
            ],
        )
        py_full_bytes = py_full.read_bytes()
        rs_full_bytes = rs_full.read_bytes()
        assert py_full_bytes == rs_full_bytes, (
            f"[v2-full] Python 与 Rust 构建产物不一致：py={fot_tool.sha256_hex(py_full_bytes)} "
            f"rs={fot_tool.sha256_hex(rs_full_bytes)}"
        )
        print(
            f"✓ v2-full 离线补丁构建跨语言逐字节一致：sha256={fot_tool.sha256_hex(rs_full_bytes)[:16]}..."
        )

        # 同时校验 --xres-silent-pack 逐字节一致
        py_silent = tmp_dir / "py-v2-full-silent.fot"
        bundle_silent = tmp_dir / "bundle-v2-full-silent.json"
        rs_silent = tmp_dir / "rs-v2-full-silent.fot"

        subprocess.run(
            [
                py_exe,
                str(build_script),
                "--profile",
                str(profile_toml),
                "--baseline",
                str(official),
                "--out",
                str(py_silent),
                "--export-bundle",
                str(bundle_silent),
                "--xres-silent-pack",
            ],
            cwd=REPO_ROOT,
            check=True,
            stdout=subprocess.DEVNULL,
        )
        run_cli_json(
            cli_bin,
            [
                "fot",
                "build",
                "--baseline",
                str(official),
                "--bundle",
                str(bundle_silent),
                "--output",
                str(rs_silent),
                "--xres-silent-pack",
            ],
        )
        py_silent_bytes = py_silent.read_bytes()
        rs_silent_bytes = rs_silent.read_bytes()
        assert py_silent_bytes == rs_silent_bytes, (
            f"[v2-full+silent] Python 与 Rust 构建产物不一致：py={fot_tool.sha256_hex(py_silent_bytes)} "
            f"rs={fot_tool.sha256_hex(rs_silent_bytes)}"
        )
        print(
            "✓ v2-full --xres-silent-pack 离线补丁构建跨语言逐字节一致："
            f"sha256={fot_tool.sha256_hex(rs_silent_bytes)[:16]}..."
        )

        # 若当前 Python 环境具备 unicorn + capstone，直接对 Rust 构建的 v2-full (+ silent) 跑全套 U-01..U-06 + U-RT
        has_sim = (
            subprocess.run(
                [py_exe, "-c", "import unicorn, capstone"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                check=False,
            ).returncode
            == 0
        )
        if has_sim and unicorn_script.is_file():
            subprocess.run(
                [
                    py_exe,
                    str(unicorn_script),
                    "--require-firmware",
                    "--profile",
                    "v2-full",
                    "--patched-fot",
                    str(rs_full),
                    "--silent-fot",
                    str(rs_silent),
                ],
                cwd=REPO_ROOT,
                check=True,
                stdout=subprocess.DEVNULL,
            )
            print("✓ Rust 构建的 v2-full (+ silent) 通过 Unicorn RV32IMC Case U-01..U-06 与 U-RT 1,674 块往返")


def main() -> int:
    cli_bin = resolve_cli_bin()

    with tempfile.TemporaryDirectory(prefix="mm3a-fot-interop-") as td:
        tmp_dir = Path(td)

        # 方向一：Python 构造合成 .fot -> Python 与 Rust 同时 inspect 交叉比对
        py_fot = tmp_dir / "py-synth.fot"
        xcod = bytes([0xA5]) * fot_tool.CODE_SIZE
        xres = bytearray(fot_tool.XRES_SIZE)
        xres[:4] = fot_tool.XRES_MAGIC
        py_fot.write_bytes(fw_tests.build_synthetic_fot(xcod=xcod, xres=bytes(xres)))
        compare_fot_python_vs_rust(cli_bin, py_fot, "Python合成镜像")

        # 方向二：Rust 构造合成 .fot -> Python 与 Rust 同时 inspect 交叉比对
        rs_fot = tmp_dir / "rs-synth.fot"
        run_cli_json(cli_bin, ["fot", "build-synthetic-test", str(rs_fot), "--xcod-fill", "0x5A"])
        compare_fot_python_vs_rust(cli_bin, rs_fot, "Rust合成镜像")

    # v2_cfg_t (16 B + CRC-8/SMBUS) 双向互验
    compare_v2_cfg_python_vs_rust(cli_bin)

    # 若本地缓存有官方基线 MM3A-1.2.5.fot，追加只读交叉核验与离线补丁逐字节互验
    official = find_official_baseline()
    if official is not None:
        compare_fot_python_vs_rust(cli_bin, official, "官方基线MM3A-1.2.5.fot")
        compare_patched_fot_python_vs_rust(cli_bin, official)
    else:
        print("- 官方基线 MM3A-1.2.5.fot 只读互验已跳过（本地未缓存官方镜像）")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
