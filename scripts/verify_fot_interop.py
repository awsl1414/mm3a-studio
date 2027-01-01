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
        (
            "vu_rhythm_bit6",
            fot_tool.V2Cfg(
                flags=fot_tool.V2_CFG_FLAG_LED_VU_RHYTHM_EN | fot_tool.V2_CFG_FLAG_USB_KEEPALIVE_EN,
                sleep_timeout_sec=300,
                led_brightness=210,
                custom_rgb=(17, 68, 153),
                boot_default_source=1,
            ),
            ["--boot-source", "usb"],
            "17,68,153",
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

    # 负向边界：互斥 0x44 (CUSTOM_RGB|VU_RHYTHM) 与保留 bit7 (0x80) 在 Python 与 Rust 编码/解码双侧均必须拒收
    for bad_flag, label in ((0x44, "mutex_custom_and_vu"), (0x80, "reserved_bit7")):
        proc = subprocess.run(
            [str(cli_bin), "protocol", "nvram-encode", "--flags", f"0x{bad_flag:02X}", "--json"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        assert proc.returncode != 0, f"[v2_cfg_t:{label}] Rust 编码器必须拒绝 flags=0x{bad_flag:02X}"
        raw_bad = bytearray(fot_tool.encode_v2_cfg(fot_tool.V2Cfg()))
        raw_bad[3] = bad_flag
        raw_bad[-1] = fot_tool.crc8_smbus(raw_bad[:-1])
        assert not fot_tool.verify_v2_cfg_bytes(raw_bad), f"[v2_cfg_t:{label}] Python 解码器必须拒绝"
        proc_dec = subprocess.run(
            [str(cli_bin), "protocol", "nvram-decode", raw_bad.hex(), "--json"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        assert proc_dec.returncode != 0, f"[v2_cfg_t:{label}] Rust 解码器必须拒绝 flags=0x{bad_flag:02X}"

    print(f"✓ v2_cfg_t 跨语言编解码互验通过（{len(vectors)} 组正向向量 + 2 组互斥/保留位负向边界一致）")


def compare_v2_cfg_ext_python_vs_rust(cli_bin: Path) -> None:
    """Python mm3a_fot_tool <-> Rust mm3a-cli protocol nvram-ext-encode/decode 正反边界逐字节互验。"""
    valid_vectors = [
        ("default_zero", fot_tool.V2CfgExt()),
        (
            "multipoint_only",
            fot_tool.V2CfgExt(
                ext_flags=fot_tool.V2_EXT_FLAG_MULTIPOINT_LABS,
                left_trim_steps=30,
                right_trim_steps=0,
            ),
        ),
        (
            "game_only",
            fot_tool.V2CfgExt(
                ext_flags=fot_tool.V2_EXT_FLAG_BT_GAME_MODE,
                left_trim_steps=0,
                right_trim_steps=60,
            ),
        ),
        (
            "both_flags_max_trim",
            fot_tool.V2CfgExt(
                ext_flags=fot_tool.V2_EXT_FLAG_MULTIPOINT_LABS | fot_tool.V2_EXT_FLAG_BT_GAME_MODE,
                left_trim_steps=fot_tool.ACM_MAX_BALANCE_STEPS,
                right_trim_steps=fot_tool.ACM_MAX_BALANCE_STEPS,
            ),
        ),
    ]

    for name, py_cfg in valid_vectors:
        py_bytes = fot_tool.encode_v2_cfg_ext(py_cfg)
        rs_enc = run_cli_json(
            cli_bin,
            [
                "protocol",
                "nvram-ext-encode",
                "--ext-flags",
                f"0x{py_cfg.ext_flags:02X}",
                "--left-trim-steps",
                str(py_cfg.left_trim_steps),
                "--right-trim-steps",
                str(py_cfg.right_trim_steps),
            ],
        )
        assert rs_enc["hex"] == py_bytes.hex(), (
            f"[v2_cfg_ext:{name}] 编码不一致：rs={rs_enc['hex']} py={py_bytes.hex()}"
        )
        assert rs_enc["crc8Verify"] is True
        rs_dec = run_cli_json(cli_bin, ["protocol", "nvram-ext-decode", py_bytes.hex()])
        assert rs_dec["integrityOk"] is True
        assert fot_tool.decode_v2_cfg_ext(bytes.fromhex(rs_enc["hex"])) == py_cfg

    # 负向边界：未定义位 bit2..7、trim > 480、CRC-8 损坏，Python 与 Rust 双侧必须同时拒收！
    for bad_args, label in (
        (["protocol", "nvram-ext-encode", "--ext-flags", "0x04"], "undefined_flag_bit2"),
        (["protocol", "nvram-ext-encode", "--ext-flags", "0x80"], "undefined_flag_bit7"),
        (["protocol", "nvram-ext-encode", "--left-trim-steps", "481"], "left_trim_gt_480"),
        (["protocol", "nvram-ext-encode", "--right-trim-steps", "481"], "right_trim_gt_480"),
    ):
        proc = subprocess.run(
            [str(cli_bin), *bad_args, "--json"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        assert proc.returncode != 0, f"[v2_cfg_ext:{label}] Rust 必须拒绝非法参数，实际成功：{proc.stdout}"

    # 篡改有效 v2_cfg_ext 的 CRC-8 与未定义标志位（重算合法 CRC）-> 双侧解码器均必须拒绝
    good_bytes = bytearray(fot_tool.encode_v2_cfg_ext(fot_tool.V2CfgExt(ext_flags=0x03, left_trim_steps=120)))
    bad_crc = bytearray(good_bytes)
    bad_crc[-1] ^= 0x01
    bad_flag_raw = bytearray(good_bytes)
    bad_flag_raw[3] = 0x04
    bad_flag_raw[-1] = fot_tool.crc8_smbus(bad_flag_raw[:-1])
    bad_trim_raw = bytearray(good_bytes)
    bad_trim_raw[4:6] = (481).to_bytes(2, "little")
    bad_trim_raw[-1] = fot_tool.crc8_smbus(bad_trim_raw[:-1])

    for raw_bad, label in (
        (bytes(bad_crc), "corrupted_crc8"),
        (bytes(bad_flag_raw), "decode_undefined_flag_bit2"),
        (bytes(bad_trim_raw), "decode_trim_gt_480"),
    ):
        assert not fot_tool.verify_v2_cfg_ext_bytes(raw_bad), f"[v2_cfg_ext:{label}] Python 必须拒绝"
        proc = subprocess.run(
            [str(cli_bin), "protocol", "nvram-ext-decode", raw_bad.hex(), "--json"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        assert proc.returncode != 0, f"[v2_cfg_ext:{label}] Rust 解码器必须拒绝：{proc.stdout}"

    print(
        f"✓ v2_cfg_ext 跨语言编解码互验通过（{len(valid_vectors)} 组正向向量 + 7 组负向边界双侧严格一致）"
    )


def verify_rust_protocol_vs_unicorn_firmware(cli_bin: Path, official: Path) -> None:
    """将 Rust mm3a-protocol 真实编码的 HID 0x24..0x3E 与 GAIA F31 op 0x01..0x0F 字节帧
    直接喂入 Unicorn 运行编译后的 MM3A-v2-full.fot 与 MM3A-v2-debug.fot，
    并将固件真实回复字节回送 Rust mm3a-protocol 解码器做 100% 真字节闭环验证。
    """
    require_unicorn = os.environ.get("MM3A_REQUIRE_UNICORN") == "1"
    py_exe = sys.executable
    has_sim = (
        subprocess.run(
            [py_exe, "-c", "import unicorn, capstone"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=False,
        ).returncode
        == 0
    )
    if not has_sim:
        if require_unicorn:
            raise RuntimeError(
                "MM3A_REQUIRE_UNICORN=1 但当前 Python 缺少 unicorn/capstone，禁止静默跳过真字节互验"
            )
        print("- Rust mm3a-protocol ↔ Unicorn 真字节互验已跳过（当前 Python 缺少 unicorn/capstone）")
        return

    import mm3a_unicorn_verify as uverify  # noqa: E402

    # 1. 从 Rust mm3a-protocol 真实编码导出全部请求字节帧
    dump_proc = subprocess.run(
        ["cargo", "run", "--quiet", "-p", "mm3a-protocol", "--example", "wire_codec_interop", "--", "--dump-requests"],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    req_frames: dict[str, bytes] = {}
    for line in dump_proc.stdout.splitlines():
        line = line.strip()
        if not line:
            continue
        k, v = line.split("=", 1)
        req_frames[k] = bytes.fromhex(v)
    assert len(req_frames) >= 40, f"Rust 请求帧数量异常：{len(req_frames)}"

    def send_hid(emu: uverify.RV32Emulator, frame: bytes) -> bytes | None:
        emu.hid_replies.clear()
        emu.u.mem_write(0x64000, frame.ljust(64, b"\x00"))
        emu.run(uverify.FLASH + 0x0C048, stop=uverify.DONE, args=(0x64000, 64), seed_sentinels=True)
        return emu.hid_replies[-1] if emu.hid_replies else None

    def send_f31(emu: uverify.RV32Emulator, pdu: bytes) -> bytes:
        emu.ble_notifications.clear()
        emu.u.mem_write(0x38004, pdu)
        emu.run(uverify.FLASH + 0x28176, stop=uverify.DONE, args=(0x38004, len(pdu), 1), seed_sentinels=True)
        assert len(emu.ble_notifications) == 1, f"F31 PDU {pdu.hex()} 未返回单帧回复：{emu.ble_notifications}"
        return emu.ble_notifications[0]

    responses: dict[str, bytes] = {}

    with tempfile.TemporaryDirectory(prefix="mm3a-rust-unicorn-") as td:
        tmp_dir = Path(td)
        full_fot_path = tmp_dir / "MM3A-v2-full.fot"
        debug_fot_path = tmp_dir / "MM3A-v2-debug.fot"
        bundles_dir = REPO_ROOT / "firmware" / "patches" / "bundles"

        run_cli_json(
            cli_bin,
            [
                "fot",
                "build",
                "--baseline",
                str(official),
                "--bundle",
                str(bundles_dir / "v2-full.json"),
                "--output",
                str(full_fot_path),
            ],
        )
        run_cli_json(
            cli_bin,
            [
                "fot",
                "build",
                "--baseline",
                str(official),
                "--bundle",
                str(bundles_dir / "v2-debug.json"),
                "--output",
                str(debug_fot_path),
            ],
        )

        full_xcod = fot_tool.parse_fot(full_fot_path.read_bytes()).xcod
        debug_xcod = fot_tool.parse_fot(debug_fot_path.read_bytes()).xcod

        # --- A. MM3A-v2-full.fot: USB HID 0x24..0x3D 真字节往返 ---
        emu_hid, _ = uverify.create_v2_harness(full_xcod)
        emu_hid.write_u(0x14366, 0xFF00, 2)
        emu_hid.write_u(0x1436A, 0x4000, 2)
        emu_hid.write_u(0x14368, 0x9F80, 2)
        emu_hid.write_u(0x4E53E, 10, 1)  # 96 kHz
        emu_hid.write_u(0x21711, 5, 1)   # LDAC
        emu_hid.write_u(0x142A2, 0, 1)   # 非 TWS 单机
        emu_hid.write_u(0x17EC4, 85, 2)  # 互验目标低延迟 85 ms（写入 0x40ACC，0x41774 留 280）
        emu_hid.write_u(0x40ACC, 280, 2)
        emu_hid.write_u(0x41774, 280, 2)
        emu_hid.write_u(0x17E54, 1, 1)
        emu_hid.write_u(0x4E53B, 1, 1)

        send_hid(emu_hid, req_frames["hid_24_set_abs"])
        send_hid(emu_hid, req_frames["hid_24_set_rel_up"])
        send_hid(emu_hid, req_frames["hid_24_set_mute_toggle"])
        send_hid(emu_hid, req_frames["hid_24_set_rel_down_keep_mute"])
        r = send_hid(emu_hid, req_frames["hid_24_get"])
        assert r is not None
        responses["hid_24_get"] = r

        send_hid(emu_hid, req_frames["hid_25_set"])
        r = send_hid(emu_hid, req_frames["hid_25_get"])
        assert r is not None
        responses["hid_25_get"] = r

        send_hid(emu_hid, req_frames["hid_29_set"])
        r = send_hid(emu_hid, req_frames["hid_29_get"])
        assert r is not None
        responses["hid_29_get"] = r

        send_hid(emu_hid, req_frames["hid_2a_set"])
        send_hid(emu_hid, req_frames["hid_39_set"])
        r = send_hid(emu_hid, req_frames["hid_2a_get"])
        assert r is not None
        responses["hid_2a_get"] = r
        r = send_hid(emu_hid, req_frames["hid_39_get"])
        assert r is not None
        responses["hid_39_get"] = r

        send_hid(emu_hid, req_frames["hid_2e_set_on"])
        r = send_hid(emu_hid, req_frames["hid_2e_get"])
        assert r is not None
        responses["hid_2e_get_on"] = r
        send_hid(emu_hid, req_frames["hid_2e_set_off"])
        r = send_hid(emu_hid, req_frames["hid_2e_get"])
        assert r is not None
        responses["hid_2e_get_off"] = r

        send_hid(emu_hid, req_frames["hid_30_set"])
        r = send_hid(emu_hid, req_frames["hid_30_get"])
        assert r is not None
        responses["hid_30_get"] = r

        r = send_hid(emu_hid, req_frames["hid_26_page0"])
        assert r is not None
        responses["hid_26_page0_full"] = r
        r = send_hid(emu_hid, req_frames["hid_26_page1"])
        assert r is not None
        responses["hid_26_page1"] = r

        send_hid(emu_hid, req_frames["hid_3c_game_set"])
        r = send_hid(emu_hid, req_frames["hid_3b_get"])
        assert r is not None
        responses["hid_3b_get"] = r
        r = send_hid(emu_hid, req_frames["hid_3c_game_get"])
        assert r is not None
        responses["hid_3c_game_get"] = r

        send_hid(emu_hid, req_frames["hid_3c_pair"])
        send_hid(emu_hid, req_frames["hid_3c_clear_pdl"])
        send_hid(emu_hid, req_frames["hid_3c_mp_set"])
        r = send_hid(emu_hid, req_frames["hid_3c_mp_get"])
        assert r is not None
        responses["hid_3c_mp_get"] = r

        send_hid(emu_hid, req_frames["hid_3d_bal_set"])
        r = send_hid(emu_hid, req_frames["hid_3d_bal_get"])
        assert r is not None
        responses["hid_3d_bal_get"] = r

        send_hid(emu_hid, req_frames["hid_3d_mono_set"])
        r = send_hid(emu_hid, req_frames["hid_3d_mono_get"])
        assert r is not None
        responses["hid_3d_mono_get"] = r

        # HID 0x25 mode=2 (VuRhythm) + HID 0x26 page=0 真字节闭环
        send_hid(emu_hid, req_frames["hid_25_set_vu"])
        r = send_hid(emu_hid, req_frames["hid_25_get"])
        assert r is not None
        responses["hid_25_get_vu"] = r
        r = send_hid(emu_hid, req_frames["hid_26_page0"])
        assert r is not None
        responses["hid_26_page0_vu"] = r

        # 负向拒收 (d): HID 0x26 page=2 与 HID 0x25 mode=3 必须被固件静默拒收且零副作用
        assert send_hid(emu_hid, bytes([0x4B, 0x80, 0x26, 0x01, 0x02])) is None, (
            "HID 0x26 page=2 必须被固件拒收（零回复）"
        )
        v2_cfg_before_bad_led = bytes(emu_hid.u.mem_read(0x2BBE0, 16))
        assert (
            send_hid(emu_hid, bytes([0x4B, 0x00, 0x25, 0x06, 0x03, 0xC8, 0x11, 0x22, 0x33, 0x00]))
            is None
        ), "HID 0x25 mode=3 必须被固件拒收（零回复）"
        assert bytes(emu_hid.u.mem_read(0x2BBE0, 16)) == v2_cfg_before_bad_led, (
            "HID 0x25 mode=3 拒收后严禁修改 v2_cfg RAM"
        )

        # HID 0x29 与 GAIA F31 op 0x09 置位保留 bit7 (0x80) 必须零副作用拒收
        v2_cfg_before_bit7 = bytes(emu_hid.u.mem_read(0x2BBE0, 16))
        emu_hid.calls.clear()
        for mask_b, val_b in ((0x80, 0x80), (0xFF, 0x80), (0x80, 0x00)):
            assert (
                send_hid(emu_hid, bytes([0x4B, 0x00, 0x29, 0x04, 0x01, mask_b, val_b, 0x01]))
                is None
            ), f"HID 0x29 bit7 (mask={mask_b:#04x}, val={val_b:#04x}) 必须零回复拒收"
        assert bytes(emu_hid.u.mem_read(0x2BBE0, 16)) == v2_cfg_before_bit7, (
            "HID 0x29 bit7 拒收后严禁修改 v2_cfg RAM"
        )
        assert "cm_sync" not in emu_hid.calls, "HID 0x29 bit7 拒收后严禁调用 cm_sync"

        emu_ble_bit7, _ = uverify.create_v2_harness(full_xcod)
        ble_cfg_before_bit7 = bytes(emu_ble_bit7.u.mem_read(0x2BBE0, 16))
        emu_ble_bit7.calls.clear()
        for mask_b, val_b in ((0x80, 0x80), (0xFF, 0x80), (0x80, 0x00)):
            rsp_b7 = send_f31(
                emu_ble_bit7, bytes([0x00, 0x1D, 0x3E, 0x09, 0x01, mask_b, val_b, 0x01])
            )
            assert rsp_b7 == bytes([0x00, 0x1D, 0x3F, 0x89, 0x05]), (
                f"F31 op 0x09 bit7 (mask={mask_b:#04x}, val={val_b:#04x}) 必须返回 0x89 0x05，实际 {rsp_b7.hex()}"
            )
        assert bytes(emu_ble_bit7.u.mem_read(0x2BBE0, 16)) == ble_cfg_before_bit7, (
            "F31 op 0x09 bit7 拒收后严禁修改 v2_cfg RAM"
        )
        assert "cm_sync" not in emu_ble_bit7.calls, "F31 op 0x09 bit7 拒收后严禁调用 cm_sync"

        # 负向拒收 (c): 非 BT 背景态（AUX: MODE=7, SOURCE=2）Guard v2 拦截 Rust 编码的 F31 op 0x0C..0x0E
        emu_guard = uverify.RV32Emulator(full_xcod)
        emu_guard.write_u(0x14280, 0x10, 1)  # TX handle = 0x10
        emu_guard.write_u(0x14284, 0x12, 1)  # RX handle = 0x12

        def _guard_allow(e: uverify.RV32Emulator, _a: int) -> bool:
            if e.frames:
                e.frames.pop()
            e.ret(0)
            return True

        emu_guard.custom_hooks[uverify.FLASH + 0x590C0] = _guard_allow
        emu_guard.write_u(0x4E4C0, 7, 1)  # AUX MODE
        emu_guard.write_u(0x4E557, 2, 1)  # AUX SOURCE

        def att_write_guard(pdu: bytes) -> int:
            emu_guard.u.mem_write(0x64100, pdu)
            return emu_guard.run(
                uverify.FLASH + 0x590BC,
                stop=uverify.DONE,
                args=(1, 0x12, 0, 0, 0x64100, len(pdu)),
                seed_sentinels=True,
            )

        assert att_write_guard(req_frames["f31_07_get"]) == 0, "AUX 背景态 Guard v2 应放行 F31 op 0x07"
        for guard_key in ("f31_0c_pair", "f31_0d_clear_pdl", "f31_0e_set", "f31_0e_get"):
            rc = att_write_guard(req_frames[guard_key])
            assert rc == 0x08, (
                f"AUX 非 BT 背景态 Guard v2 必须以 ATT 0x08 拦截 Rust 编码的 {guard_key}，实际 rc={rc:#x}"
            )

        # --- A2. MM3A-v2-full.fot: USB HID 0x09 (0..=17) 18 段 PEQ 跨语言真字节闭环 ---
        emu_hid.calls.clear()
        for idx in range(18):
            send_hid(emu_hid, req_frames[f"hid_09_set_{idx}"])
        assert "cm_write" not in emu_hid.calls and "cm_sync" not in emu_hid.calls, (
            f"USB HID 0x09 写 18 段期间严禁刷盘：{emu_hid.calls}"
        )
        for idx in range(18):
            r = send_hid(emu_hid, req_frames[f"hid_09_get_{idx}"])
            assert r is not None, f"USB HID 0x09 GET band={idx} 无回复"
            responses[f"hid_09_get_{idx}"] = r

        # --- B. MM3A-v2-full.fot: BLE GAIA F31 op 0x01..0x10 & F5 0x0A05/0x0A06 真字节往返 ---
        emu_ble, st_ble = uverify.create_v2_harness(full_xcod)
        emu_ble.custom_hooks[uverify.FLASH + 0x215C0] = lambda e, _a: (e.ret(0), True)[1]
        emu_ble.write_u(0x40428, 1, 1)
        emu_ble.write_u(0x14281, 14, 1)
        emu_ble.u.mem_write(0x24FF0, full_xcod[0x930D0 : 0x930D0 + 60])
        emu_ble.write_u(0x14366, 0xFE80, 2)
        emu_ble.write_u(0x1436A, 0x3000, 2)
        emu_ble.write_u(0x14368, 0x9000, 2)
        emu_ble.write_u(0x4E53E, 10, 1)
        emu_ble.write_u(0x21711, 5, 1)
        emu_ble.write_u(0x142A2, 0, 1)   # 非 TWS 单机
        emu_ble.write_u(0x17EC4, 65, 2)  # 互验目标低延迟 65 ms（走真 0x40ACC，0x41774 留 280）
        emu_ble.write_u(0x40ACC, 65, 2)
        emu_ble.write_u(0x41774, 280, 2)
        emu_ble.write_u(0x17E54, 1, 1)
        emu_ble.write_u(0x4E53B, 1, 1)

        responses["f31_02_set"] = send_f31(emu_ble, req_frames["f31_02_set"])
        responses["f31_01_get"] = send_f31(emu_ble, req_frames["f31_01_get"])
        send_f31(emu_ble, req_frames["f31_04_abs"])
        send_f31(emu_ble, req_frames["f31_04_rel"])
        responses["f31_04_toggle"] = send_f31(emu_ble, req_frames["f31_04_toggle"])
        responses["f31_03_get"] = send_f31(emu_ble, req_frames["f31_03_get"])
        send_f31(emu_ble, req_frames["f31_06_set"])
        responses["f31_05_get"] = send_f31(emu_ble, req_frames["f31_05_get"])
        responses["f31_07_get"] = send_f31(emu_ble, req_frames["f31_07_get"])
        send_f31(emu_ble, req_frames["f31_09_set"])
        responses["f31_08_get"] = send_f31(emu_ble, req_frames["f31_08_get"])
        responses["f31_0a_get"] = send_f31(emu_ble, req_frames["f31_0a_get"])
        send_f31(emu_ble, req_frames["f31_0b_set"])
        responses["f31_0b_get"] = send_f31(emu_ble, req_frames["f31_0b_get"])
        responses["f31_0c_pair"] = send_f31(emu_ble, req_frames["f31_0c_pair"])
        responses["f31_0d_clear_pdl"] = send_f31(emu_ble, req_frames["f31_0d_clear_pdl"])
        send_f31(emu_ble, req_frames["f31_0e_set"])
        responses["f31_0e_get"] = send_f31(emu_ble, req_frames["f31_0e_get"])
        send_f31(emu_ble, req_frames["f31_0f_bal_set"])
        responses["f31_0f_bal_get"] = send_f31(emu_ble, req_frames["f31_0f_bal_get"])
        send_f31(emu_ble, req_frames["f31_0f_mono_set"])
        responses["f31_0f_mono_get"] = send_f31(emu_ble, req_frames["f31_0f_mono_get"])

        # GAIA F31 op 0x06 mode=2 (VuRhythm) + op 0x05 + op 0x07 真字节闭环
        send_f31(emu_ble, req_frames["f31_06_set_vu"])
        responses["f31_05_get_vu"] = send_f31(emu_ble, req_frames["f31_05_get"])
        responses["f31_07_get_vu"] = send_f31(emu_ble, req_frames["f31_07_get"])

        # GAIA F5 0x0A06 (0..=17 修正后 7 B 大端序) + F5 0x0A05 page=0/1 + F31 op 0x10 + V2PeqExtNvram 76 B 闭环
        emu_ble.calls.clear()
        for idx in range(18):
            emu_ble.ble_notifications.clear()
            pdu_b = req_frames[f"f5_0a06_set_{idx}"]
            emu_ble.u.mem_write(0x38004, pdu_b)
            emu_ble.run(
                uverify.FLASH + 0x28176,
                stop=uverify.DONE,
                args=(0x38004, len(pdu_b), 1),
                seed_sentinels=True,
            )
            assert emu_ble.ble_notifications == [], (
                f"F5 0x0A06 band={idx} 合法写入不应返回错误：{emu_ble.ble_notifications}"
            )
        assert "cm_write" not in emu_ble.calls and "cm_sync" not in emu_ble.calls, (
            f"BLE F5 0x0A06 写 18 段期间严禁刷盘：{emu_ble.calls}"
        )
        responses["f5_0a05_page0"] = send_f31(emu_ble, req_frames["f5_0a05_page0"])
        responses["f5_0a05_page1"] = send_f31(emu_ble, req_frames["f5_0a05_page1"])
        responses["f31_10_eq_save"] = send_f31(emu_ble, req_frames["f31_10_eq_save"])
        assert len(emu_ble.calls.get("cm_sync", [])) == 1, (
            f"F31 op 0x10 必须仅触发 1 次 cm_sync：{emu_ble.calls}"
        )
        saved_peq_ext = st_ble["nvram"].get(0x840)
        assert saved_peq_ext is not None and len(saved_peq_ext) == 76, (
            f"F31 op 0x10 未写出 76 B Page 8 0x840 扩展 PEQ：{saved_peq_ext}"
        )
        assert saved_peq_ext[:4] == b"PE\x01\x00", f"v2_peq_ext_t 头字节异常：{saved_peq_ext[:4].hex()}"
        assert saved_peq_ext[74] == 0 and saved_peq_ext[75] == fot_tool.crc8_smbus(saved_peq_ext[:75]), (
            "v2_peq_ext_t 保留字节或 CRC-8/SMBUS 与 Python 校验不一致"
        )
        saved_peq_base = st_ble["nvram"].get(0x800)
        assert saved_peq_base is not None and len(saved_peq_base) == 60, (
            f"F31 op 0x10 未写出 60 B Page 8 0x800 基础 PEQ：{saved_peq_base}"
        )
        assert saved_peq_base[:2] == b"\x00\x07", f"Page 8 0x800 头字节异常：{saved_peq_base[:2].hex()}"
        for b_idx in range(8):
            assert saved_peq_base[4 + b_idx * 7 + 4] != 0xFF, (
                f"Page 8 0x800 段 {b_idx} 违反零 0xFF 不变量"
            )
        responses["nvram_peq_ext_from_ble_save"] = saved_peq_ext

        # U-11 跨轨回滚闭环：将 Rust 编码的 Off (0xFF) 帧（由 f5_0a06_set_15 的真实 Off 7B 载荷映射到段 0..7）
        # 经 v2-full 与 v2-debug 落盘至 Page 8 0x800，验证 0x800 零 0xFF 不变量且回灌官方 1.2.5 真二进制极点全部稳定！
        rust_off_band_7b = req_frames["f5_0a06_set_15"][8:15]
        assert rust_off_band_7b[4] == 0xFF, f"Rust wire_codec_interop band 15 应为 Off (0xFF)：{rust_off_band_7b.hex()}"
        expected_flat_7b = bytes([0x03, 0xE8, 0x10, 0x00, 0x00, 0x00, 0x00])
        stock_xcod = fot_tool.parse_fot(official.read_bytes()).xcod
        for pname_u11, xcod_u11 in (("v2-full", full_xcod), ("v2-debug", debug_xcod)):
            emu_u11, st_u11 = uverify.create_v2_harness(xcod_u11)
            emu_u11.custom_hooks[uverify.FLASH + 0x215C0] = lambda e, _a: (e.ret(0), True)[1]
            emu_u11.u.mem_write(0x24FF0, stock_xcod[0x930D0 : 0x930D0 + 60])
            # 先写入 Rust 真实编码的 0..7 段，再将段 2、段 5、段 7 替换为 Rust 真实编码的 Off 7B
            for idx in range(8):
                pdu_b = bytearray(req_frames[f"f5_0a06_set_{idx}"])
                if idx in (2, 5, 7):
                    pdu_b[8:15] = rust_off_band_7b
                emu_u11.ble_notifications.clear()
                emu_u11.u.mem_write(0x38004, bytes(pdu_b))
                emu_u11.run(
                    uverify.FLASH + 0x28176,
                    stop=uverify.DONE,
                    args=(0x38004, len(pdu_b), 1),
                    seed_sentinels=True,
                )
                assert emu_u11.ble_notifications == []
            assert send_f31(emu_u11, req_frames["f31_10_eq_save"]) == bytes([0x00, 0x1D, 0x3F, 0x10, 0x01])
            nv800 = st_u11["nvram"][0x800]
            assert len(nv800) == 60 and nv800[:2] == b"\x00\x07"
            for idx in range(8):
                slot_7b = nv800[4 + idx * 7 : 4 + (idx + 1) * 7]
                assert slot_7b[4] != 0xFF and slot_7b[4] <= 4, (
                    f"[U-11 {pname_u11}] Page 8 0x800 段 {idx} 残留非法类型：{slot_7b.hex()}"
                )
                if idx in (2, 5, 7):
                    assert slot_7b == expected_flat_7b, (
                        f"[U-11 {pname_u11}] Off 段 {idx} 未归一化为安全直通：{slot_7b.hex()}"
                    )
            # 直接灌入未打补丁官方 1.2.5 真二进制计算 48k/96k Biquad 并校验极点 |z|_max < 0.9999
            emu_stk = uverify.RV32Emulator(stock_xcod)
            ipc_caps: list[bytes] = []
            emu_stk.custom_hooks[uverify.FLASH + 0x23166] = lambda e, _a: (
                ipc_caps.append(bytes(e.u.mem_read(e.u.reg_read(uverify.A0), 4 + e.u.reg_read(uverify.A1) * 20))),
                e.ret(0),
                True,
            )[2]
            emu_stk.write_u(0x4E53B, 1, 1)
            emu_stk.u.mem_write(0x24FF0, nv800)
            for sr_code in (0, 10):
                emu_stk.write_u(0x4E53E, sr_code, 1)
                ipc_caps.clear()
                emu_stk.run(uverify.FLASH + 0x26746, stop=uverify.DONE, max_insns=8_000_000, seed_sentinels=True)
                assert len(ipc_caps) == 2 and ipc_caps[0] == ipc_caps[1]
                for s_i in range(18):
                    import struct as _struct

                    w5 = _struct.unpack_from("<5i", ipc_caps[0], 4 + s_i * 20)
                    uverify._assert_biquad_stable(w5, f"U-11/{pname_u11}->stock125/sr={sr_code}/s={s_i}")

        # 反向闭环：在全新冷启 Unicorn 实例中将 Rust V2PeqExtNvram::encode 产出的 76 B 写入
        # NVRAM Page 8 0x840，清空 R2 后执行真实固件 v2_peq_boot_load (0x10027642)，验证 0 写盘且 R2 逐字节一致。
        emu_boot, st_boot = uverify.create_v2_harness(full_xcod)
        emu_boot.custom_hooks[uverify.FLASH + 0x215C0] = lambda e, _a: (e.ret(0), True)[1]
        emu_boot.write_u(0x4E53B, 1, 1)
        st_boot["nvram"][0x840] = req_frames["nvram_peq_ext_76b"]
        emu_boot.u.mem_write(0x17FB4, b"\x00" * 76)
        emu_boot.calls.clear()
        emu_boot.run(uverify.FLASH + 0x27642, stop=uverify.DONE, seed_sentinels=True)
        assert "cm_write" not in emu_boot.calls and "cm_sync" not in emu_boot.calls, (
            f"冷启加载合法 V2PeqExtNvram 期间严禁写盘：{emu_boot.calls}"
        )
        r2_after_boot = bytes(emu_boot.u.mem_read(0x17FB4, 76))
        assert r2_after_boot == req_frames["nvram_peq_ext_76b"], (
            "Unicorn 冷启加载 Rust 编码的 V2PeqExtNvram 后 R2 与输入不一致"
        )
        responses["nvram_peq_ext_after_boot_load"] = r2_after_boot

        # --- C. MM3A-v2-debug.fot: HID 0x3E sub 0/1/2 + HID 0x3D sub 0x80/0x81 真字节往返 ---
        emu_dbg, st_dbg = uverify.create_v2_harness(debug_xcod)
        r = send_hid(emu_dbg, req_frames["hid_26_page0"])
        assert r is not None
        responses["hid_26_page0_debug"] = r

        # 负向拒收 (a): 未武装态 HID 0x3E (sub 1/2) 与 HID 0x3D sub 0x80/0x81 必须零回复且零 I2C
        st_dbg["i2c_writes"].clear()
        for disarmed_key in (
            "hid_3e_ring_get",
            "hid_3e_peek_v2cfg",
            "hid_3d_i2c_read",
            "hid_3d_i2c_write",
        ):
            assert send_hid(emu_dbg, req_frames[disarmed_key]) is None, (
                f"未武装态 {disarmed_key} 必须零回复"
            )
        assert not st_dbg["i2c_writes"], f"未武装态严禁触发 I2C 写入：{st_dbg['i2c_writes']}"

        send_hid(emu_dbg, req_frames["hid_3e_arm_set"])
        r = send_hid(emu_dbg, req_frames["hid_3e_arm_get"])
        assert r is not None
        responses["hid_3e_arm_get"] = r

        # 负向拒收 (b): 已武装态发 reg=0x00（切页）与 P05（分频 DRC）写入必须被 C10 拦截且环日志读出 0xDF
        for bad_label, bad_frame in (
            ("reg_0x00_page_switch", bytes([0x4B, 0x00, 0x3D, 6, 0x81, 0x58, 0x00, 0x00, 1, 0x01])),
            ("page_0x05_crossover_drc", bytes([0x4B, 0x00, 0x3D, 6, 0x81, 0x58, 0x05, 0x04, 1, 0x00])),
        ):
            st_dbg["i2c_writes"].clear()
            send_hid(emu_dbg, bad_frame)
            assert not st_dbg["i2c_writes"], f"C10 必须拦截 {bad_label} 且零 I2C 写入"
            ring_rsp = send_hid(emu_dbg, req_frames["hid_3e_ring_get"])
            assert ring_rsp is not None and ring_rsp[3] >= 7 and ring_rsp[4] == 0x01, (
                f"{bad_label} 后读环日志格式异常：{ring_rsp.hex() if ring_rsp else None}"
            )
            ring_head = ring_rsp[5]
            latest_evt = ring_rsp[6 + ((ring_head - 1) % 5)]
            assert latest_evt == 0xDF, (
                f"C10 拦截 {bad_label} 后 HID 0x3E sub 1 最新事件必须为 0xDF，实际为 {latest_evt:#04x}"
            )

        send_hid(emu_dbg, req_frames["hid_3d_i2c_write"])
        r = send_hid(emu_dbg, req_frames["hid_3e_ring_get"])
        assert r is not None
        responses["hid_3e_ring_get"] = r

        r = send_hid(emu_dbg, req_frames["hid_3d_i2c_read"])
        assert r is not None
        responses["hid_3d_i2c_read"] = r

        r = send_hid(emu_dbg, req_frames["hid_3e_peek_v2cfg"])
        assert r is not None
        responses["hid_3e_peek_v2cfg"] = r

        # 武装 v2-debug 触发真实 UAC1 EP0 钩子（SET_MUTE/SET_VOL/GET_CUR/GET_MIN/OTHER）并经 HID 0x3E 读回环日志
        ep0_ctx = 0x62100
        for is_get, b_req, cs in (
            (False, 0x01, 0x01),  # 0xC1 EP0_SET_MUTE
            (False, 0x01, 0x02),  # 0xC2 EP0_SET_VOL
            (True, 0x81, 0x02),   # 0xC3 EP0_GET_CUR
            (True, 0x82, 0x02),   # 0xC4 EP0_GET_RANGE
            (True, 0x85, 0x02),   # 0xCE EP0_OTHER
        ):
            emu_dbg.write_u(ep0_ctx + 0x22, 0xA1 if is_get else 0x21, 1)
            emu_dbg.write_u(ep0_ctx + 0x23, b_req, 1)
            emu_dbg.write_u(ep0_ctx + 0x24, cs << 8, 2)
            emu_dbg.write_u(ep0_ctx + 0x26, 2 << 8, 2)
            emu_dbg.u.reg_write(uverify.S0, ep0_ctx)
            if is_get:
                emu_dbg.u.reg_write(uverify.A5, 1)
                emu_dbg.run(uverify.FLASH + 0x0DA08, stop=uverify.FLASH + 0x0DA0C, check_callee_saved=True)
            else:
                emu_dbg.run(uverify.FLASH + 0x0DCE4, stop=uverify.FLASH + 0x0DCE8, check_callee_saved=True)
        r = send_hid(emu_dbg, req_frames["hid_3e_ring_get"])
        assert r is not None
        responses["hid_3e_ring_ep0"] = r

    # 2. 将全部 Unicorn 真机固件回复喂回 Rust mm3a-protocol 解码器做 100% 校验
    stdin_payload = "\n".join(f"{k}={v.hex()}" for k, v in sorted(responses.items())) + "\n"
    verify_proc = subprocess.run(
        [
            "cargo",
            "run",
            "--quiet",
            "-p",
            "mm3a-protocol",
            "--example",
            "wire_codec_interop",
            "--",
            "--verify-responses",
        ],
        cwd=REPO_ROOT,
        input=stdin_payload,
        capture_output=True,
        text=True,
        check=False,
    )
    if verify_proc.returncode != 0:
        raise AssertionError(
            f"Rust mm3a-protocol 解码 Unicorn 固件回复失败：\nstdout={verify_proc.stdout}\nstderr={verify_proc.stderr}"
        )
    print(
        f"✓ Rust mm3a-protocol ↔ Unicorn 真字节端到端互验通过（v2-full HID 0x24..0x3D + "
        f"GAIA F31 op 0x01..0x0F + v2-debug 0x3E/0x3D I2C，共 {len(responses)} 项真机回复 100% 解码一致）"
    )


def find_official_baseline() -> Path | None:
    env_dir = os.environ.get("MM3A_OFFICIAL_FW_DIR")
    candidates = []
    if env_dir:
        candidates.append(Path(env_dir) / "MM3A-1.2.5.fot")
    candidates.append(REPO_ROOT / "firmware" / "assets" / "official" / "MM3A-1.2.5.fot")
    # 在 git worktree 中自动回退探测主仓库的只读 firmware/assets/official/（与 verify.mjs 一致）
    try:
        probe = subprocess.run(
            ["git", "rev-parse", "--git-common-dir"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        if probe.returncode == 0 and probe.stdout.strip():
            common_dir = Path(probe.stdout.strip())
            if not common_dir.is_absolute():
                common_dir = (REPO_ROOT / common_dir).resolve()
            if common_dir.name == ".git":
                candidates.append(common_dir.parent / "firmware" / "assets" / "official" / "MM3A-1.2.5.fot")
    except OSError:
        pass
    for path in candidates:
        if path.is_file():
            return path
    return None


def verify_committed_patch_bundles_ssot() -> None:
    """校验仓库已提交的 firmware/patches/bundles/{v2-lite,v2-full,v2-debug}.json 与 build_patch.py 导出零漂移。"""
    import shutil

    llvm_tools = ("clang", "ld.lld", "llvm-objcopy", "llvm-objdump")
    extra_llvm_dirs = (
        Path("/opt/homebrew/opt/llvm/bin"),
        Path("/usr/local/opt/llvm/bin"),
    )
    missing_llvm = []
    for tool in llvm_tools:
        found = shutil.which(tool)
        if not found:
            for d in extra_llvm_dirs:
                cand = d / tool
                if cand.is_file() and os.access(cand, os.X_OK):
                    found = str(cand)
                    break
        if not found:
            missing_llvm.append(tool)
    if missing_llvm and os.environ.get("MM3A_REQUIRE_UNICORN") != "1":
        print(
            f"ℹ 跳过 PatchBundleSpec 重编译漂移校验（当前环境未安装 LLVM：{', '.join(missing_llvm)}；设置 MM3A_REQUIRE_UNICORN=1 可强制失败）"
        )
        return

    py_exe = sys.executable
    build_script = TOOLS_DIR / "build_patch.py"
    profiles_dir = REPO_ROOT / "firmware" / "patches" / "profiles"
    bundles_dir = REPO_ROOT / "firmware" / "patches" / "bundles"
    profiles = ("v2-lite", "v2-full", "v2-debug")

    with tempfile.TemporaryDirectory(prefix="mm3a-bundle-ssot-") as td:
        tmp_dir = Path(td)
        for profile_id in profiles:
            profile_toml = profiles_dir / f"{profile_id}.toml"
            committed_path = bundles_dir / f"{profile_id}.json"
            assert profile_toml.is_file(), f"缺少补丁配置：{profile_toml}"
            assert committed_path.is_file(), f"缺少已提交 PatchBundleSpec：{committed_path}"

            exported_path = tmp_dir / f"{profile_id}.json"
            subprocess.run(
                [
                    py_exe,
                    str(build_script),
                    "--profile",
                    str(profile_toml),
                    "--export-bundle",
                    str(exported_path),
                ],
                cwd=REPO_ROOT,
                check=True,
                stdout=subprocess.DEVNULL,
            )

            committed_obj = json.loads(committed_path.read_text(encoding="utf-8"))
            exported_obj = json.loads(exported_path.read_text(encoding="utf-8"))
            committed_canon = json.dumps(committed_obj, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
            exported_canon = json.dumps(exported_obj, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
            if committed_obj != exported_obj or committed_canon != exported_canon:
                diff_keys = sorted(
                    k
                    for k in set(committed_obj.keys()) | set(exported_obj.keys())
                    if committed_obj.get(k) != exported_obj.get(k)
                )
                raise AssertionError(
                    f"[SSOT 漂移] {committed_path.relative_to(REPO_ROOT)} 与 "
                    f"build_patch.py --profile {profile_id} --export-bundle 不一致；"
                    f"差异字段：{diff_keys}"
                )

    print(
        f"✓ PatchBundleSpec SSOT 零漂移校验通过（{' / '.join(profiles)} 共 {len(profiles)} 档，"
        "与 build_patch.py 导出规范化 JSON 字段完全一致）"
    )


def compare_patched_fot_python_vs_rust(cli_bin: Path, official: Path) -> None:
    """验证 Python build_patch.py 与 Rust mm3a-cli fot build 对全三档 v2-lite/v2-full(+silent)/v2-debug 逐字节一致。"""
    py_exe = sys.executable
    profiles_dir = REPO_ROOT / "firmware" / "patches" / "profiles"
    bundles_dir = REPO_ROOT / "firmware" / "patches" / "bundles"
    build_script = TOOLS_DIR / "build_patch.py"
    unicorn_script = TOOLS_DIR / "mm3a_unicorn_verify.py"

    with tempfile.TemporaryDirectory(prefix="mm3a-patch-interop-") as td:
        tmp_dir = Path(td)
        rs_built: dict[str, Path] = {}

        for profile_id in ("v2-lite", "v2-full", "v2-debug"):
            profile_toml = profiles_dir / f"{profile_id}.toml"
            committed_bundle = bundles_dir / f"{profile_id}.json"
            py_out = tmp_dir / f"py-{profile_id}.fot"
            rs_out = tmp_dir / f"rs-{profile_id}.fot"

            subprocess.run(
                [
                    py_exe,
                    str(build_script),
                    "--profile",
                    str(profile_toml),
                    "--baseline",
                    str(official),
                    "--out",
                    str(py_out),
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
                    str(committed_bundle),
                    "--output",
                    str(rs_out),
                ],
            )
            py_bytes = py_out.read_bytes()
            rs_bytes = rs_out.read_bytes()
            assert py_bytes == rs_bytes, (
                f"[{profile_id}] Python 与 Rust 构建产物不一致：py={fot_tool.sha256_hex(py_bytes)} "
                f"rs={fot_tool.sha256_hex(rs_bytes)}"
            )
            rs_built[profile_id] = rs_out
            print(
                f"✓ {profile_id} 离线补丁构建跨语言逐字节一致：sha256={fot_tool.sha256_hex(rs_bytes)[:16]}..."
            )

        # 同时校验 v2-full --xres-silent-pack 逐字节一致
        profile_toml = profiles_dir / "v2-full.toml"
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

        # 若当前 Python 环境具备 unicorn + capstone，直接对 Rust 构建的 v2-full (+ silent) 与 v2-lite 跑 Unicorn 门禁
        require_unicorn = os.environ.get("MM3A_REQUIRE_UNICORN") == "1"
        has_sim = (
            subprocess.run(
                [py_exe, "-c", "import unicorn, capstone"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                check=False,
            ).returncode
            == 0
        )
        if not has_sim and require_unicorn:
            raise RuntimeError(
                "MM3A_REQUIRE_UNICORN=1 但当前 Python 缺少 unicorn/capstone，禁止静默跳过补丁 Unicorn 门禁"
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
                    str(rs_built["v2-full"]),
                    "--silent-fot",
                    str(rs_silent),
                ],
                cwd=REPO_ROOT,
                check=True,
                stdout=subprocess.DEVNULL,
            )
            subprocess.run(
                [
                    py_exe,
                    str(unicorn_script),
                    "--require-firmware",
                    "--profile",
                    "v2-lite",
                    "--patched-fot",
                    str(rs_built["v2-lite"]),
                ],
                cwd=REPO_ROOT,
                check=True,
                stdout=subprocess.DEVNULL,
            )
            print("✓ Rust 构建的 v2-lite 与 v2-full (+ silent) 通过 Unicorn RV32IMC 全套回归与 U-RT 往返")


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

    # v2_cfg_t & v2_cfg_ext (16 B + CRC-8/SMBUS) 双向互验
    compare_v2_cfg_python_vs_rust(cli_bin)
    compare_v2_cfg_ext_python_vs_rust(cli_bin)

    # 校验仓库提交的 firmware/patches/bundles/{v2-lite,v2-full,v2-debug}.json 与 build_patch.py 导出零漂移
    verify_committed_patch_bundles_ssot()

    # 若本地缓存有官方基线 MM3A-1.2.5.fot，追加只读交叉核验、离线补丁逐字节互验与 Rust↔Unicorn 真字节互验
    require_unicorn = os.environ.get("MM3A_REQUIRE_UNICORN") == "1"
    official = find_official_baseline()
    if official is not None:
        compare_fot_python_vs_rust(cli_bin, official, "官方基线MM3A-1.2.5.fot")
        compare_patched_fot_python_vs_rust(cli_bin, official)
        verify_rust_protocol_vs_unicorn_firmware(cli_bin, official)
    elif require_unicorn:
        raise RuntimeError(
            "MM3A_REQUIRE_UNICORN=1 但未找到官方基线 MM3A-1.2.5.fot（请设置 MM3A_OFFICIAL_FW_DIR 或放入 firmware/assets/official/）"
        )
    else:
        print("- 官方基线 MM3A-1.2.5.fot 只读互验与 Rust↔Unicorn 真字节互验已跳过（本地未缓存官方镜像）")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
