"""MOONDROP MM3A 1.2.3/1.2.4/1.2.5 原厂与 v2/v2.1 补丁固件离线 Unicorn RV32IMC 验证套件。

原厂实证校验项（Check 1..5）：
  Check 1: 1.2.3/1.2.4/1.2.5 FOT 往返重打包、三版本差异、LED 降亮度与 XRES 完整性
  Check 2: 双 ACM8625S 分频安全数学证明
  Check 3: Unicorn 执行 USB HID 0x4B 分发器（0x1000C048）、PRE_GAIN 单位与 0x794 Flash 同步
  Check 4: Unicorn 执行原厂 BLE GAIA 实时控制（0x10028176，Feature 30 与 Feature 5）
  Check 5: Unicorn 端到端验证 macOS 原生 UAC Feature Unit ID=2 恢复与 EP0 UAC 控制

自定义固件 v2/v2.1 实证回归套件（传入 --patched-fot 与 --profile，可选 --silent-fot）：
  Case U-01: Module A UAC1 Feature Unit ID=2（203 B 描述符 + 17/17 档 EP0 零 Flash 写入）
  Case U-02: Module B 零 Flash 磨损门控 + HID 0x01/0x04/0x24/0x26/0x2D/0x2E/0x30/0x39 + 0x3A 阻断 + Mode 19->6
  Case U-03: R0/R1 动态休眠、BT 断连超时、WS2812B LED 缩放/RGB、冷启 NVRAM 读取与默认源恢复
  Case U-04: Module C Guard v2 白名单、usb_keepalive_en 联动与 GAIA F31 (op 0x01..0x09, <=20 B)
  Case U-05: Module D 250 ms + .hook_01b6ca 关中断 + RAM sw_reset_kick(4) + power_on_check_do 正负对抗 + v2_ota_disc_guard
  Case U-06: v2.1 扩展 HID 0x3B/0x3C/0x3D（真 0x2B/0x2C 派发、真 0x10055106 非 TWS 延迟、有界同步轮询与 v2-debug 0x3E）
  Case U-RT: 1,674 块双槽 NOR Flash 往返（1.2.5 -> v2 -> 1.2.5，保 0xE037 6 B ID 与 22 B 校准）+ XRES 静音包校验

通过以下方式指定官方原厂固件目录：
  --firmware-dir /path/to/official/firmware
或环境变量：
  MM3A_OFFICIAL_FW_DIR=/path/to/official/firmware

若缺少专有原厂 .fot 文件（例如无资产的公共 CI），脚本默认打印指引并正常退出；传入 --require-firmware 时返回非零退出码。
"""
from __future__ import annotations

import argparse
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from .checks_core import (
    check_1_fot_diff_xres,
    check_2_acm8625s_crossover_safety,
    check_3_hid_4b_unicorn,
    check_4_ble_gaia_unicorn,
    check_5_uac_fu_restoration_and_ep0,
)
from .checks_downgrade_safety import check_8_u10_downgrade_safety
from .checks_extended import check_patched_fot_regression
from .checks_peq18 import check_7_peq_18band_end_to_end
from .rom_stubs import (
    DEFAULT_FIRMWARE_DIR,
    DEFAULT_PROFILES_DIR,
    FLASH,
    MANIFEST,
    REQUIRED_FOT_FILES,
    _EMU_IMPORT_ERROR,
    build_patch,
    fot_tool,
)

def _resolve_worker_count(cli_workers: int | None) -> int:
    if cli_workers is not None:
        return max(1, cli_workers)
    env_val = os.environ.get("MM3A_UNICORN_WORKERS")
    if env_val:
        try:
            return max(1, int(env_val))
        except ValueError:
            pass
    return min(5, max(2, (os.cpu_count() or 4) // 2))


def _worker_check6_profile(pname: str, out_fot_str: str, fot_125: bytes) -> dict:
    baseline_img = fot_tool.parse_fot(fot_125)
    return check_patched_fot_regression(Path(out_fot_str), baseline_img, pname)


def _worker_check7(xcod_125: bytes, fot_125: bytes) -> dict:
    return check_7_peq_18band_end_to_end(xcod_125, fot_125)


def _worker_check8(xcod_125: bytes, fot_125: bytes) -> dict:
    return check_8_u10_downgrade_safety(xcod_125, fot_125)


def _run_checks_2_to_5(r1: dict) -> dict:
    r2 = check_2_acm8625s_crossover_safety(r1["xcod_125"])
    print(
        f"[PASS] Check 2 — 双 ACM8625S 分频安全证明: "
        f"96kHz 差异={r2['96kHz']['diff_bytes']}B (仅 P04:20..2F, Ch1 100Hz={r2['96kHz']['ch1_100Hz_dB']}dB / "
        f"10kHz={r2['96kHz']['ch1_10kHz_dB']}dB, Ch2 100Hz={r2['96kHz']['ch2_100Hz_dB']}dB / "
        f"10kHz={r2['96kHz']['ch2_10kHz_dB']}dB); "
        f"48kHz 差异={r2['48kHz']['diff_bytes']}B (仅 P04:20..2F, 30/30 Biquad 一致)"
    )

    r3 = check_3_hid_4b_unicorn(r1["xcod_125"])
    print(
        f"[PASS] Check 3 — Unicorn USB HID 0x4B 分发器 (0x1000C048): "
        f"PRE_GAIN 单位确认为 1/60 dB {[(a, b, c) for a, b, c, _ in r3['pregain_cases'][:3]]}, "
        f"投递 0x794 -> cm_save_page(变更={r3['event_0x794_changed_commits']}, "
        f"重复={r3['event_0x794_repeat_commits']}); "
        f"0x01/0x04=空操作; 0x30 GET={r3['lr_get_prefix']} (reply[3]==0x00) SET_reinit={r3['lr_set_called_reinit']}; "
        f"0x39 丢弃@{r3['cmd_0x39_dropped_at']}; rep0x54 丢弃@{r3['report_0x54_dropped_at']}"
    )

    r4 = check_4_ble_gaia_unicorn(r1["xcod_125"])
    print(
        f"[PASS] Check 4 — Unicorn 原厂 BLE GAIA (0x10028176): "
        f"F30 SET={r4['f30_set_on_rsp']} GET={r4['f30_get_rsp']} acm_reinit={r4['f30_acm_reinit_calls']}; "
        f"F5 SET={r4['f5_set_music_rsps']} GET={r4['f5_get_rsp']} "
        f"eq_apply={r4['f5_eq_apply_calls']} eq_save={r4['f5_eq_save_calls']}"
    )

    r5 = check_5_uac_fu_restoration_and_ep0(r1["xcod_125"], r1["fot_125"])
    print(
        f"[PASS] Check 5 — Unicorn UAC Feature Unit ID=2 恢复 PoC 与 EP0 控制: "
        f"原厂={r5['stock_desc_len']}B (AC={r5['stock_ac_len']}B, 无 FU) -> "
        f"补丁={r5['patched_desc_len']}B (AC={r5['patched_ac_len']}B, IT1->FU2(0x03)->OT3, "
        f"原地修改 {r5['patch_bytes_changed']}B, PoC FOT SHA={r5['repacked_poc_sha256'][:16]}...); "
        f"EP0 MIN/MAX/RES={r5['ep0_get_min_max_res']}, 17/17 档位 0..16 通过 "
        f"(step0={r5['ep0_vol_trace'][0][2]}..step16={r5['ep0_vol_trace'][16][2]}), "
        f"mute/unmute={r5['ep0_mute_calls']}, cm_write={r5['ep0_cm_write_count']}, cm_sync={r5['ep0_cm_sync_count']}"
    )
    return r5


def _resolve_firmware_dir(cli_dir: Path | None) -> Path:
    if cli_dir is not None:
        return cli_dir
    env_dir = os.environ.get("MM3A_OFFICIAL_FW_DIR")
    if env_dir:
        return Path(env_dir)
    if DEFAULT_FIRMWARE_DIR.is_dir() and any((DEFAULT_FIRMWARE_DIR / f).is_file() for f in REQUIRED_FOT_FILES):
        return DEFAULT_FIRMWARE_DIR
    # 在 git worktree 中自动回退探测主仓库的只读 firmware/assets/official/ 目录（与 verify.mjs 一致）
    try:
        probe = subprocess.run(
            ["git", "rev-parse", "--git-common-dir"],
            cwd=DEFAULT_FIRMWARE_DIR.parent.parent,
            capture_output=True,
            text=True,
            check=False,
        )
        if probe.returncode == 0 and probe.stdout.strip():
            common_dir = Path(probe.stdout.strip())
            if not common_dir.is_absolute():
                common_dir = (DEFAULT_FIRMWARE_DIR.parent.parent / common_dir).resolve()
            if common_dir.name == ".git":
                main_fw_dir = common_dir.parent / "firmware" / "assets" / "official"
                if main_fw_dir.is_dir():
                    return main_fw_dir
    except OSError:
        pass
    return DEFAULT_FIRMWARE_DIR


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument(
        "--firmware-dir",
        type=Path,
        default=None,
        help=(
            "包含官方 MM3A-{1.2.3,1.2.4,1.2.5}.fot 的目录"
            "（覆盖环境变量 MM3A_OFFICIAL_FW_DIR；默认为 firmware/assets/official）"
        ),
    )
    parser.add_argument(
        "--patched-fot",
        type=Path,
        default=None,
        help="可选：对 build_patch.py 产出的补丁 .fot 直接执行完整性、洞位合规与 UAC1 FU2 回归",
    )
    parser.add_argument(
        "--profile",
        choices=tuple(MANIFEST.nvram_layout.profile_ids.values()),
        default="v2-lite",
        help="配合 --patched-fot 使用的目标 Profile（默认 v2-lite）",
    )
    parser.add_argument(
        "--silent-fot",
        type=Path,
        default=None,
        help="可选：配合 --patched-fot 校验 --xres-silent-pack 产物（163 项顺序与 HiFi4 零位移）",
    )
    parser.add_argument(
        "--xres-silent-pack",
        action="store_true",
        help="显式声明 --patched-fot 本身为 --xres-silent-pack 产物并校验 163 项 XRES 静音重定向",
    )
    parser.add_argument(
        "--require-firmware",
        action="store_true",
        help="当缺少原厂 .fot 文件或仿真依赖时以非零退出码失败",
    )
    parser.add_argument(
        "--workers",
        type=int,
        default=None,
        help="Check 6..8 并行进程数（覆盖环境变量 MM3A_UNICORN_WORKERS；传 1 可串行调试）",
    )
    parser.add_argument("--verbose", action="store_true", help="输出完整 UAC 描述符十六进制转储与补丁表")
    args = parser.parse_args(argv)

    fw_dir = _resolve_firmware_dir(args.firmware_dir)
    if args.patched_fot is not None:
        baseline_file = MANIFEST.baseline_version().local_file
        needed = (baseline_file,)
    else:
        needed = REQUIRED_FOT_FILES
    missing = [name for name in needed if not (fw_dir / name).is_file()]
    if missing:
        msg = (
            f"[SKIP] 未在 `{fw_dir}` 中找到原厂 MM3A .fot 文件（缺失：{', '.join(missing)}）。\n"
            "专有原厂固件不会提交至 git 仓库。\n"
            "请通过 --firmware-dir <dir> 或 MM3A_OFFICIAL_FW_DIR=<dir> 指定官方 MM3A-{1.2.3,1.2.4,1.2.5}.fot 所在目录。"
        )
        print(msg, file=sys.stderr if args.require_firmware else sys.stdout)
        return 1 if args.require_firmware else 0

    if _EMU_IMPORT_ERROR is not None:
        msg = (
            f"[SKIP] 缺少 Python 仿真依赖（{_EMU_IMPORT_ERROR}）。\n"
            "请在虚拟环境中安装 `unicorn` 与 `capstone` 后再运行 RV32IMC 验证套件。"
        )
        print(msg, file=sys.stderr if args.require_firmware else sys.stdout)
        return 1 if args.require_firmware else 0

    if args.patched_fot is not None:
        baseline_ver = MANIFEST.baseline_version()
        baseline_raw = (fw_dir / baseline_ver.local_file).read_bytes()
        assert fot_tool.sha256_hex(baseline_raw) == baseline_ver.sha256, "基线 SHA-256 不匹配"
        baseline_img = fot_tool.parse_fot(baseline_raw)
        if not args.patched_fot.is_file():
            print(f"✗ 未找到补丁镜像：{args.patched_fot}", file=sys.stderr)
            return 1
        if args.silent_fot is not None and not args.silent_fot.is_file():
            print(f"✗ 未找到 XRES 静音包镜像：{args.silent_fot}", file=sys.stderr)
            return 1
        rp = check_patched_fot_regression(
            args.patched_fot,
            baseline_img,
            args.profile,
            silent_path=args.silent_fot,
            expect_xres_silent_pack=bool(args.xres_silent_pack),
        )
        print(
            f"[PASS] Patched FOT 全套 Unicorn 回归 ({args.patched_fot.name}, profile={rp['profile']}/id={rp['v2_profile_id']}): "
            f"SHA={rp['patched_sha256'][:16]}..., 变更={rp['xcod_diff_bytes']}B/{rp['xcod_diff_span_count']} 段, "
            f"未授权洞位全零={rp['untouched_caves_verified']} 个"
        )
        print(
            f"  [PASS] Case U-01 (Module A UAC1 FU2): 描述符={rp['desc_len']}B (AC={rp['ac_len']}B), "
            f"EP0 MIN/MAX/RES={rp['ep0_get_min_max_res']}, cm_write={rp['ep0_cm_write_count']}, cm_sync={rp['ep0_cm_sync_count']}"
        )
        print(f"  [PASS] Case U-02 (Module B 零磨损与 HID): {rp['u02']}")
        print(f"  [PASS] Case U-03 (休眠/LED/冷启 NVRAM): {rp['u03']}")
        print(f"  [PASS] Case U-04 (Guard v2 与 GAIA F31): {rp['u04']}")
        print(f"  [PASS] Case U-05 (Module D 防蓝灯死机): {rp['u05']}")
        print(f"  [PASS] Case U-06 (v2.1 扩展与调试代理): {rp['u06']}")
        print(f"  [PASS] Case U-07 (全边界/对抗/SP+s0..s11 不变量矩阵): {rp['u07']}")
        print(f"  [PASS] Case U-09 (防爆音时序/静音跳播/BLE F23 USB 保活): {rp['u09']}")
        print(f"  [PASS] Case U-RT (1674 块双槽往返与静音包): {rp['urt']}")
        return 0

    print(f"=== MOONDROP MM3A 离线 Unicorn RV32IMC 验证套件 (fw_dir={fw_dir}) ===")

    r1 = check_1_fot_diff_xres(fw_dir)
    print(
        f"[PASS] Check 1 — FOT 往返重打包、三版本差异与 XRES: "
        f"版本={r1['roundtrip_versions']} 无损=True, "
        f"1.2.3->1.2.4 差异={len(r1['diff_123_124'])}B, "
        f"LED 位点={r1['led_verified']}/7, XRES={r1['xres_count']} 条 "
        f"(en_aux_mode.mp3={r1['en_aux_mode_mp3'][1]}B @ {r1['en_aux_mode_mp3'][0]:#x}, "
        f"hifi4_sram.bin={r1['hifi4_sram_bin'][1]}B @ {r1['hifi4_sram_bin'][0]:#x})"
    )

    # Check 2..8 流水线编排：
    # Check 7/8 仅依赖 Check 1 产物（xcod_125 / fot_125），多进程模式下立即入池与 Check 2..5 + 并发三档补丁构建完全重叠，
    # 随后将 Check 6 三档入池，把 ~1.8s 编译与基础检查完全折叠进 Check 8 关键路径。
    profile_order = ("v2-lite", "v2-full", "v2-debug")
    heavy_profile_order = ("v2-debug", "v2-full", "v2-lite")
    workers = _resolve_worker_count(args.workers)
    with tempfile.TemporaryDirectory(prefix="mm3a-unicorn-all-profiles-") as td:
        td_path = Path(td)

        def _build_profile_fot(pname: str) -> tuple[str, Path]:
            prof = build_patch.load_profile(DEFAULT_PROFILES_DIR / f"{pname}.toml", MANIFEST)
            patched_bytes, _audit = build_patch.build_patched_fot(prof, r1["fot_125"], MANIFEST)
            out_fot = td_path / f"MM3A-{pname}.fot"
            out_fot.write_bytes(patched_bytes)
            return pname, out_fot

        if workers <= 1:
            r5 = _run_checks_2_to_5(r1)
            baseline_img = fot_tool.parse_fot(r1["fot_125"])
            out_fots = dict(_build_profile_fot(pname) for pname in profile_order)
            check6_results = {
                pname: check_patched_fot_regression(out_fots[pname], baseline_img, pname)
                for pname in profile_order
            }
            r7 = check_7_peq_18band_end_to_end(r1["xcod_125"], r1["fot_125"])
            r8 = check_8_u10_downgrade_safety(r1["xcod_125"], r1["fot_125"])
        else:
            with ProcessPoolExecutor(max_workers=workers) as pool:
                f_c8 = pool.submit(_worker_check8, r1["xcod_125"], r1["fot_125"])
                f_c7 = pool.submit(_worker_check7, r1["xcod_125"], r1["fot_125"])
                try:
                    with ThreadPoolExecutor(max_workers=3) as build_pool:
                        build_futs = {
                            pname: build_pool.submit(_build_profile_fot, pname)
                            for pname in heavy_profile_order
                        }
                        r5 = _run_checks_2_to_5(r1)
                        f_c6 = {}
                        for pname in heavy_profile_order:
                            _, out_fot = build_futs[pname].result()
                            f_c6[pname] = pool.submit(
                                _worker_check6_profile,
                                pname,
                                str(out_fot),
                                r1["fot_125"],
                            )
                except BaseException:
                    f_c7.cancel()
                    f_c8.cancel()
                    raise

                check6_results = {pname: f_c6[pname].result() for pname in profile_order}
                r7 = f_c7.result()
                r8 = f_c8.result()

    profile_summaries: list[str] = []
    for pname in profile_order:
        rp = check6_results[pname]
        u07 = rp["u07"]
        u09 = rp["u09"]
        u12 = rp["u12"]
        abi_n = (
            u07.get("abi_checked_calls", u07.get("abi_sp_s0_s11_verified_calls", 0))
            + u09.get("abi_checked_calls", 0)
            + u12.get("abi_checked_calls", 0)
        )
        extra = f", i2c_blk={u07['debug_i2c_guard_blocks']}" if pname == "v2-debug" else ""
        profile_summaries.append(
            f"{pname}(sha={rp['patched_sha256'][:12]}, diff={rp['xcod_diff_bytes']}B, abi={abi_n}, u09=ok, u12=ok{extra})"
        )
    print(f"[PASS] Check 6 — 全三档自定义固件 Unicorn U-01..U-07/U-09/U-12/U-RT 对抗门禁: {', '.join(profile_summaries)}")

    print(
        f"[PASS] Check 7 — 对称 18 段硬件 PEQ 端到端真字节与双盲对抗门禁: "
        f"v2-lite 隔离={list(r7['lite_isolated_caves'])}, hifi4_sram 零改动={r7['hifi4_sram_unchanged']}, "
        f"18 段极端 RBJ 校验={r7['biquad_18band_rbj_ok']}, Off 单位护栏={r7['off_unity_guard_ok']}, "
        f"Page 8 故障矩阵={r7['nvram_page8_corrupt_cases']} 项, 边界对抗={r7['boundary_cases']} 项, ABI={r7['abi_checked_calls']} 次"
    )

    rp_red = r8["red_probe_stock_125"]
    fvr = r8["fine_vol_rollback"]
    ota3 = r8["ota_3round"]
    print(
        f"[PASS] Check 8 (Case U-10) — 跨轨 NVRAM 降级回滚安全、极点/4096 点时域冲激与三轮 2MB OTA 门禁: "
        f"红灯反证(1.2.5 |z|={rp_red['pole_radius']}, 5采样峰值={rp_red['impulse_m60dbfs_peak_5samples']}), "
        f"降级矩阵={r8['downgrade_matrix_cases']} 组(max|z|={r8['max_pole_radius']}<0.9999, "
        f"4096点max峰值={r8['max_time_domain_peak']}<1.0), "
        f"v2-lite 恶意注入拦截={r8['v2_lite_guard']['malicious_cases_blocked_48k']} 项, "
        f"精细音量回滚={fvr['rollback_pairs']} (升级8->50={fvr['first_upgrade_8_to_50']}), "
        f"3轮OTA={ota3['total_blocks']} 块槽序={ota3['slot_sequence']}, ABI={r8['abi_checked_calls']} 次"
    )

    if args.verbose:
        print("\n--- UAC Feature Unit ID=2 恢复补丁（10 条指令，改动 13 字节） ---")
        for off, old_h, new_h, old_a, new_a in r5["patched_asm"]:
            print(f"  0x{FLASH + off:08x} (+0x{off:05x}): {old_h:<8s} -> {new_h:<8s}  |  {old_a:<24s} -> {new_a}")
        print(f"\n原厂配置描述符（{len(r5['stock_desc'])} B）:\n  {r5['stock_desc'].hex()}")
        print(f"\n补丁后配置描述符（{len(r5['patched_desc'])} B）:\n  {r5['patched_desc'].hex()}")
        print(f"\nEP0 SET_CUR 17 档轨迹:\n  {r5['ep0_vol_trace']}")

    print("=== 全部 8 项验证通过 ===")
    return 0
