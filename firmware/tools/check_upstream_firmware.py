#!/usr/bin/env python3
"""MOONDROP MM3A 官方固件基线校验、线上目录探测与 .fot 差异初筛工具（纯 Python 3 标准库）。

常用用法：
  python3 firmware/tools/check_upstream_firmware.py --check-local [--strict]
  python3 firmware/tools/check_upstream_firmware.py --fetch-catalog
  python3 firmware/tools/check_upstream_firmware.py --diff-fot <旧基线.fot> <新版.fot>

退出码约定：
  0  - 校验通过 / 线上无未收录新版 / 差异安全无冲突
  1  - --check-local 校验失败（或 --strict 缺失基线） / --diff-fot 发现洞位冲突或锚点漂移
  2  - 网络请求失败或上游 API Schema 异常（含核心端点返回空列表）
  10 - --fetch-catalog 发现未收录新版官方固件或已收录条目的 remoteFile 被原地替换
  20 - --diff-fot 高危阻断：boot_loader / boot_header / region_table 发生字节变动
"""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import sys
import urllib.error
import urllib.request

TOOLS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOLS_DIR.parent.parent
DEFAULT_MANIFEST = REPO_ROOT / "firmware" / "baselines" / "manifest.json"
DEFAULT_FW_DIR = REPO_ROOT / "firmware" / "assets" / "official"

EXIT_OK = 0
EXIT_CHECK_OR_CONFLICT = 1
EXIT_NETWORK_OR_SCHEMA = 2
EXIT_UPSTREAM_UPDATE = 10
EXIT_CRITICAL_BOOT_DIFF = 20
DEFAULT_HTTP_TIMEOUT_SEC = 15

# --fetch-catalog 中必须返回非空列表的核心端点（防止 Schema 变更返回空列表误绿）。
CORE_NONEMPTY_ENDPOINTS = ("products", "otaConfigs")
# 其余需巡检的辅助端点。
AUXILIARY_ENDPOINTS = (
    "otaConfigEqualizers",
    "otaConfigVoices",
    "otaConfigAppResources",
    "promptToneOtas",
)

if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import manifest_loader  # noqa: E402
import mm3a_fot_tool as fot_tool  # noqa: E402


def resolve_firmware_dir(cli_dir: str | None) -> Path:
    if cli_dir:
        return Path(cli_dir).expanduser().resolve()
    env_dir = os.environ.get("MM3A_OFFICIAL_FW_DIR")
    if env_dir:
        return Path(env_dir).expanduser().resolve()
    return DEFAULT_FW_DIR


def cmd_check_local(manifest_path: Path, fw_dir_arg: str | None, *, strict: bool = False) -> int:
    try:
        raw = manifest_loader.load_manifest_raw(manifest_path)
    except (FileNotFoundError, ValueError, json.JSONDecodeError) as exc:
        print(f"✗ 读取 manifest.json 失败：{exc}", file=sys.stderr)
        return EXIT_CHECK_OR_CONFLICT

    errors = manifest_loader.validate_manifest_dict(raw, repo_root=REPO_ROOT)
    if errors:
        print("✗ 基线台账 manifest.json 校验失败：", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return EXIT_CHECK_OR_CONFLICT

    manifest = manifest_loader.load_manifest(manifest_path, repo_root=REPO_ROOT)
    print(
        f"✓ manifest.json 校验通过（有效基线 {len(manifest.firmware_versions)} 个，"
        f"当前补丁基线：{manifest.current_patch_baseline}，"
        f"黑名单 {len(manifest.rejected_entries)} 项，"
        f"代码洞 {len(manifest.code_caves)} 个，"
        f"Hook 锚点 {len(manifest.patch_anchors)} 处，"
        f"永久禁令 {len(manifest.forbidden_commands)} 项）"
    )

    fw_dir = resolve_firmware_dir(fw_dir_arg)
    if not fw_dir.is_dir():
        msg = f"- 本地官方固件缓存目录不存在（{fw_dir}）"
        if strict:
            print(f"✗ {msg}（--strict 模式要求存在本地基线目录）", file=sys.stderr)
            return EXIT_CHECK_OR_CONFLICT
        print(f"{msg}，跳过二进制校验（离线 CI 模式正常）")
        return EXIT_OK

    verified_versions: set[str] = set()
    missing_versions: list[str] = []

    for item in manifest.firmware_versions:
        if not item.local_file:
            continue
        candidate = fw_dir / item.local_file
        if not candidate.is_file():
            missing_versions.append(item.version)
            continue

        raw_fot = candidate.read_bytes()
        actual_sha = fot_tool.sha256_hex(raw_fot)
        if actual_sha != item.sha256:
            print(
                f"✗ {candidate.name} SHA-256 不匹配：预期 {item.sha256}，实际 {actual_sha}",
                file=sys.stderr,
            )
            return EXIT_CHECK_OR_CONFLICT

        try:
            parsed = fot_tool.parse_fot(raw_fot)
        except Exception as exc:  # noqa: BLE001
            print(f"✗ {candidate.name} .fot 容器校验失败：{exc}", file=sys.stderr)
            return EXIT_CHECK_OR_CONFLICT

        if parsed.rom_product_id != manifest.rom_product_id:
            print(
                f"✗ {candidate.name} ROM Product ID 异常：{parsed.rom_product_id:#010x}"
                f"（期望 {manifest.rom_product_id:#010x}）",
                file=sys.stderr,
            )
            return EXIT_CHECK_OR_CONFLICT

        verified_versions.add(item.version)
        print(
            f"✓ {candidate.name}（v{item.version}）SHA-256、ROM ID 与全分区 CRC-16 校验通过"
        )

    # 校验本地已存在的 referenceAssets（如 MM3A-freq-response.txt）。
    ref_verified = 0
    for asset in manifest.reference_assets:
        asset_path = fw_dir / asset.local_file
        if not asset_path.is_file():
            continue
        actual_sha = fot_tool.sha256_hex(asset_path.read_bytes())
        if actual_sha != asset.sha256:
            print(
                f"✗ 参考资产 {asset.local_file} SHA-256 不匹配："
                f"预期 {asset.sha256}，实际 {actual_sha}",
                file=sys.stderr,
            )
            return EXIT_CHECK_OR_CONFLICT
        ref_verified += 1
        print(f"✓ 参考资产 {asset.local_file} SHA-256 校验通过")

    if verified_versions and manifest.current_patch_baseline not in verified_versions:
        baseline_item = manifest.baseline_version()
        warn = (
            f"! 警告：本地固件目录存在部分 .fot（{', '.join(sorted(verified_versions))}），"
            f"但缺失当前补丁基线 {baseline_item.local_file}（v{baseline_item.version}）"
        )
        if strict:
            print(f"✗ {warn}", file=sys.stderr)
            return EXIT_CHECK_OR_CONFLICT
        print(warn, file=sys.stderr)
    elif not verified_versions and missing_versions:
        msg = f"- 本地目录 {fw_dir} 中未放置官方 .fot 文件（缺失：{', '.join(missing_versions)}）"
        if strict:
            print(f"✗ {msg}（--strict 模式不允许空目录）", file=sys.stderr)
            return EXIT_CHECK_OR_CONFLICT
        print(f"{msg}（参考资产已校验 {ref_verified} 项）")

    return EXIT_OK


def fetch_json(url: str, timeout: int = DEFAULT_HTTP_TIMEOUT_SEC) -> object:
    req = urllib.request.Request(
        url,
        headers={
            "User-Agent": "mm3a-studio-baseline-checker/0.2",
            "Accept": "application/json",
        },
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def extract_items(payload: object, *, endpoint_name: str = "endpoint", allow_empty: bool = False) -> list[dict]:
    """从 API 响应中提取 dict 条目列表；Schema 不符或核心端点为空时抛 ValueError。"""
    if isinstance(payload, list):
        raw_items = payload
    elif isinstance(payload, dict) and isinstance(payload.get("data"), list):
        raw_items = payload["data"]
    else:
        raise ValueError(f"端点 {endpoint_name} 响应 Schema 异常：期望 JSON 数组或包含 data 数组的对象")

    items = [x for x in raw_items if isinstance(x, dict)]
    if len(items) != len(raw_items):
        raise ValueError(f"端点 {endpoint_name} 响应数组中包含非对象元素")
    if not items and not allow_empty:
        raise ValueError(f"端点 {endpoint_name} 返回空列表（疑似 API Schema 变更或服务异常，拒绝静默通过）")
    return items


def _entry_product_uuids(entry: dict) -> set[str]:
    uuids: set[str] = set()
    for key in ("productUuid", "product_uuid", "productId"):
        val = entry.get(key)
        if isinstance(val, str) and val:
            uuids.add(val)
    prod = entry.get("product")
    if isinstance(prod, dict):
        val = prod.get("uuid")
        if isinstance(val, str) and val:
            uuids.add(val)
    products = entry.get("products")
    if isinstance(products, list):
        for p in products:
            if isinstance(p, dict) and isinstance(p.get("uuid"), str):
                uuids.add(p["uuid"])
            elif isinstance(p, str) and p:
                uuids.add(p)
    return uuids


def _entry_remote_file(entry: dict) -> str:
    for key in ("file", "remoteFile", "url"):
        val = entry.get(key)
        if isinstance(val, str) and val:
            return val
    return ""


def cmd_fetch_catalog(manifest_path: Path, timeout: int) -> int:
    manifest = manifest_loader.load_manifest(manifest_path, repo_root=REPO_ROOT)
    api_base = manifest.catalog_api_base.rstrip("/") + "/"
    cdn_base = manifest.cdn_base.rstrip("/") + "/"

    known_by_uuid = {item.uuid: item for item in manifest.firmware_versions}
    rejected_by_uuid = {item.uuid: item for item in manifest.rejected_entries}
    known_ota_uuids = set(known_by_uuid) | set(rejected_by_uuid)
    product_uuid = manifest.product_uuid

    payloads: dict[str, list[dict]] = {}
    all_endpoints = [ep for ep in CORE_NONEMPTY_ENDPOINTS if ep in manifest.endpoints]
    for ep in AUXILIARY_ENDPOINTS:
        if ep in manifest.endpoints:
            all_endpoints.append(ep)
    for ep in manifest.endpoints:
        if ep not in all_endpoints:
            all_endpoints.append(ep)

    for ep_name in all_endpoints:
        ep_url = api_base + manifest.endpoints[ep_name].lstrip("/")
        try:
            raw_payload = fetch_json(ep_url, timeout=timeout)
            payloads[ep_name] = extract_items(
                raw_payload,
                endpoint_name=ep_name,
                allow_empty=(ep_name not in CORE_NONEMPTY_ENDPOINTS),
            )
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError, ValueError) as exc:
            print(f"✗ 拉取或解析端点 {ep_name}（{ep_url}）失败：{exc}", file=sys.stderr)
            return EXIT_NETWORK_OR_SCHEMA

    ota_items_all = payloads.get("otaConfigs", [])
    matched_ota = [
        item
        for item in ota_items_all
        if product_uuid in _entry_product_uuids(item) or item.get("uuid") in known_ota_uuids
    ]

    new_entries: list[dict] = []
    replaced_entries: list[tuple[str, str, str, str]] = []  # (label, uuid, old_file, new_file)

    for item in matched_ota:
        uid = str(item.get("uuid", ""))
        remote_file = _entry_remote_file(item)
        if uid in known_by_uuid:
            expected = known_by_uuid[uid].remote_file
            if expected and remote_file and remote_file != expected:
                replaced_entries.append(
                    (f"基线 v{known_by_uuid[uid].version}", uid, expected, remote_file)
                )
        elif uid in rejected_by_uuid:
            expected = rejected_by_uuid[uid].remote_file
            if expected and remote_file and remote_file != expected:
                replaced_entries.append(
                    (f"黑名单 v{rejected_by_uuid[uid].version}", uid, expected, remote_file)
                )
        else:
            new_entries.append(item)

    print(f"官方目录检索完成（共巡检 {len(all_endpoints)} 个端点，productUuid={product_uuid}）：")
    print(
        f"  [otaConfigs] 总计 {len(ota_items_all)} 条，精确匹配 MM3A {len(matched_ota)} 条"
        f"（基线 {len(known_by_uuid)}，黑名单 {len(rejected_by_uuid)}，"
        f"新发现 {len(new_entries)}，原地替换 {len(replaced_entries)}）"
    )

    for prod in payloads.get("products", []):
        if prod.get("uuid") == product_uuid:
            ref_freq = next(
                (a.remote_file for a in manifest.reference_assets if a.id == "mm3a-freq-response"),
                None,
            )
            remote_freq = prod.get("freqResponse")
            if ref_freq and remote_freq and remote_freq != ref_freq:
                print(f"  ! 官方产品频响曲线已更新：{ref_freq} -> {remote_freq}")
            else:
                print("  [products] MM3A 产品频响曲线与本地基线一致")
            break
    else:
        print("  ! 警告：products 列表中未找到 MM3A productUuid", file=sys.stderr)

    # 巡检其余 4 个辅助端点（均衡器/语音/App 资源/提示音）。
    for ep_name in AUXILIARY_ENDPOINTS:
        if ep_name not in payloads:
            continue
        ep_items = payloads[ep_name]
        related = [
            it
            for it in ep_items
            if product_uuid in _entry_product_uuids(it)
            or any(
                str(it.get(k, "")) in known_ota_uuids
                for k in ("otaConfigUuid", "ota_config_uuid", "otaUuid")
            )
        ]
        print(f"  [{ep_name}] 总计 {len(ep_items)} 条，匹配 MM3A 相关 {len(related)} 条")

    has_alert = False
    if replaced_entries:
        has_alert = True
        print("\n! 高危告警：以下已收录 UUID 的 remoteFile 被官方原地替换：", file=sys.stderr)
        for label, uid, old_f, new_f in replaced_entries:
            print(f"  - {label} (uuid={uid}): {old_f} -> {new_f}", file=sys.stderr)

    if new_entries:
        has_alert = True
        print("\n! 发现未收录的新官方固件条目（请按 firmware/baselines/UPSTREAM_UPDATE_SOP.md 跟进）：")
        for entry in new_entries:
            remote_file = _entry_remote_file(entry)
            dl_url = cdn_base + remote_file.lstrip("/") if remote_file else "(无文件字段)"
            print(
                f"  - version={entry.get('version')!r} name={entry.get('name')!r} "
                f"uuid={entry.get('uuid')!r}\n"
                f"    下载链接：{dl_url}\n"
                f"    发布说明：{entry.get('desc') or '(空)'}"
            )

    if has_alert:
        return EXIT_UPSTREAM_UPDATE

    print("✓ 线上暂无未收录的 MM3A 新固件或原地替换，当前基线已是最新。")
    return EXIT_OK


def _format_spans(spans: list[tuple[int, int]], *, limit: int = 8) -> str:
    if not spans:
        return "无"
    shown = [f"0x{s:06X}..0x{e - 1:06X}({e - s}B)" for s, e in spans[:limit]]
    if len(spans) > limit:
        shown.append(f"...其余 {len(spans) - limit} 段")
    return ", ".join(shown)


# region_table 两个表项内的 agg_crc 字段（XCOD @ 12..13，XRES @ 28..29）会随载荷正常变化，
# 其余字节（flash_addr/size/flags/index/kind/尾填充）一旦改变即视为高危分区布局变动。
REGION_TABLE_CRC_OFFSETS = frozenset(
    {
        entry_idx * fot_tool.REGION_ENTRY_SIZE + fot_tool.REGION_ENTRY_CRC_OFFSET + byte_idx
        for entry_idx in (0, 1)
        for byte_idx in (0, 1)
    }
)


def _mask_region_table_crcs(table: bytes) -> bytes:
    buf = bytearray(table)
    for off in REGION_TABLE_CRC_OFFSETS:
        if off < len(buf):
            buf[off] = 0
    return bytes(buf)


CRITICAL_PARSE_ERROR_MARKERS = (
    "region_table",
    "引导布局",
    "Boot Header",
    "Boot Loader",
)


def _precheck_raw_boot_and_region_layout(
    old_fot: fot_tool.FotImage,
    new_raw: bytes,
) -> tuple[list[str], list[str]]:
    """在 parse_fot 全量解包前预对比 boot_header 与 region_table 布局结构，防止分区表变更触发未归类异常。"""
    critical_changed: list[str] = []
    details: list[str] = []
    if len(new_raw) != fot_tool.FOT_SIZE or new_raw[: len(fot_tool.FOT_MAGIC)] != fot_tool.FOT_MAGIC:
        return critical_changed, details

    new_boot_page = new_raw[fot_tool.BOOT_OFFSET : fot_tool.BOOT_OFFSET + fot_tool.BOOT_SIZE]
    new_boot_header = fot_tool.lfsr_crypt(
        new_boot_page[: fot_tool.BOOT_HEADER_SIZE], fot_tool.BOOT_KEY
    )
    bh_delta, bh_spans = fot_tool.diff_spans(old_fot.boot_header, new_boot_header)
    if bh_delta > 0:
        critical_changed.append("boot_header")
        details.append(
            f"  - {'boot_header':<14} {len(old_fot.boot_header):>7} B -> {len(new_boot_header):>7} B  "
            f"[变更 {bh_delta} B，区间：{_format_spans(bh_spans)}] [高危阻断]"
        )

    try:
        new_region_table = fot_tool.decode_region_table(new_boot_page)
    except ValueError:
        return critical_changed, details

    struct_delta, struct_spans = fot_tool.diff_spans(
        _mask_region_table_crcs(old_fot.region_table),
        _mask_region_table_crcs(new_region_table),
    )
    if struct_delta > 0:
        critical_changed.append("region_table(layout)")
        details.append(
            f"  - {'region_table':<14} {len(old_fot.region_table):>7} B -> {len(new_region_table):>7} B  "
            f"[结构变更 {struct_delta} B，区间：{_format_spans(struct_spans)}] [高危阻断]"
        )
    return critical_changed, details


def cmd_diff_fot(manifest_path: Path, old_path: Path, new_path: Path) -> int:
    manifest = manifest_loader.load_manifest(manifest_path, repo_root=REPO_ROOT)
    try:
        old_raw = old_path.read_bytes()
        old_fot = fot_tool.parse_fot(old_raw)
    except (OSError, ValueError) as exc:
        print(f"✗ 解析旧基线固件 {old_path} 失败：{exc}", file=sys.stderr)
        return EXIT_CHECK_OR_CONFLICT

    try:
        new_raw = new_path.read_bytes()
    except OSError as exc:
        print(f"✗ 读取新固件 {new_path} 失败：{exc}", file=sys.stderr)
        return EXIT_CHECK_OR_CONFLICT

    pre_critical, pre_details = _precheck_raw_boot_and_region_layout(old_fot, new_raw)
    try:
        new_fot = fot_tool.parse_fot(new_raw)
    except ValueError as exc:
        err_msg = str(exc)
        if not pre_critical and any(marker in err_msg for marker in CRITICAL_PARSE_ERROR_MARKERS):
            pre_critical.append("region_table(layout)" if "region_table" in err_msg else "boot_layout")
        if pre_critical:
            print(f"旧基线：{old_path.name}  SHA-256={old_fot.fot_sha256}")
            print(f"新固件：{new_path.name}  SHA-256={fot_tool.sha256_hex(new_raw)}")
            if pre_details:
                print("\n分区字节差异与偏移区间（原始头部/分区表预检）：")
                for line in pre_details:
                    print(line)
            print(
                f"\n✗ 高危阻断：关键引导/分区表区发生字节变动（{', '.join(pre_critical)}），"
                f"parse_fot 报告：{err_msg}\n"
                "  因 BT8961B 为单 Bank 原地覆写且无救砖代码，严禁直接迁移补丁，返回退出码 20。",
                file=sys.stderr,
            )
            return EXIT_CRITICAL_BOOT_DIFF
        print(f"✗ 解析新固件 {new_path.name} 失败：{err_msg}", file=sys.stderr)
        return EXIT_CHECK_OR_CONFLICT

    print(f"旧基线：{old_path.name}  SHA-256={old_fot.fot_sha256}")
    print(f"新固件：{new_path.name}  SHA-256={new_fot.fot_sha256}")
    print("\n分区字节差异与偏移区间：")

    critical_changed: list[str] = []
    sections = (
        ("boot_header", old_fot.boot_header, new_fot.boot_header, True),
        ("boot_loader", old_fot.boot_loader, new_fot.boot_loader, True),
        ("region_table", old_fot.region_table, new_fot.region_table, False),
        ("info_block", old_fot.info_block, new_fot.info_block, False),
        ("XRES.bin", old_fot.xres, new_fot.xres, False),
        ("XCOD.bin", old_fot.xcod, new_fot.xcod, False),
    )
    for name, a, b, is_critical in sections:
        delta, spans = fot_tool.diff_spans(a, b)
        if delta == 0:
            print(f"  - {name:<14} {len(a):>7} B -> {len(b):>7} B  [无变化]")
        else:
            if name == "region_table":
                struct_delta, struct_spans = fot_tool.diff_spans(
                    _mask_region_table_crcs(a), _mask_region_table_crcs(b)
                )
                if struct_delta > 0:
                    critical_changed.append("region_table(layout)")
                    print(
                        f"  - {name:<14} {len(a):>7} B -> {len(b):>7} B  "
                        f"[结构变更 {struct_delta} B，区间：{_format_spans(struct_spans)}] [高危阻断]"
                    )
                else:
                    print(
                        f"  - {name:<14} {len(a):>7} B -> {len(b):>7} B  "
                        f"[仅 agg_crc 更新 {delta} B，区间：{_format_spans(spans)}（布局未变）]"
                    )
            else:
                if is_critical:
                    critical_changed.append(name)
                flag = " [高危阻断]" if is_critical else ""
                print(
                    f"  - {name:<14} {len(a):>7} B -> {len(b):>7} B  "
                    f"[变更 {delta} B，区间：{_format_spans(spans)}]{flag}"
                )

    print(f"\n新固件 XCOD.bin 零冲突代码洞占用初筛（共 {len(manifest.code_caves)} 个，源自 manifest.json）：")
    collided = 0
    for cave in manifest.code_caves:
        window = new_fot.xcod[cave.xcod_start : cave.xcod_end + 1]
        nonzero = sum(1 for byte in window if byte != 0)
        if nonzero == 0:
            print(
                f"  ✓ {cave.label:<34} 0x{cave.xcod_start:06X}..0x{cave.xcod_end:06X} "
                f"({len(window):>4} B) 全零可用"
            )
        else:
            collided += 1
            print(
                f"  ✗ {cave.label:<34} 0x{cave.xcod_start:06X}..0x{cave.xcod_end:06X} "
                f"({len(window):>4} B) 发生占用（{nonzero} B 非零）"
            )

    print(f"\n新固件 patchAnchors 原字节漂移检查（共 {len(manifest.patch_anchors)} 处）：")
    drifted_anchors: list[str] = []
    for anchor in manifest.patch_anchors:
        actual = new_fot.xcod[anchor.xcod_offset : anchor.xcod_offset + len(anchor.stock_bytes)]
        if actual == anchor.stock_bytes:
            print(
                f"  ✓ {anchor.id:<26} @ 0x{anchor.xcod_offset:06X} "
                f"({anchor.stock_bytes.hex()}) 一致"
            )
        else:
            drifted_anchors.append(anchor.id)
            print(
                f"  ✗ {anchor.id:<26} @ 0x{anchor.xcod_offset:06X} "
                f"发生漂移：预期 {anchor.stock_bytes.hex()}，实际 {actual.hex()}"
            )

    if critical_changed:
        print(
            f"\n✗ 高危阻断：关键引导/分区表区发生字节变动（{', '.join(critical_changed)}）！\n"
            "  因 BT8961B 为单 Bank 原地覆写且无救砖代码，严禁直接迁移补丁，返回退出码 20。",
            file=sys.stderr,
        )
        return EXIT_CRITICAL_BOOT_DIFF

    if collided > 0 or drifted_anchors:
        print(
            f"\n! 兼容性告警：代码洞冲突 {collided} 个，Hook 锚点漂移 {len(drifted_anchors)} 处"
            f"（{', '.join(drifted_anchors) if drifted_anchors else '无'}）。"
            "请重定位后重新通过仿真门禁。",
            file=sys.stderr,
        )
        return EXIT_CHECK_OR_CONFLICT

    print(
        f"\n✓ 引导/分区表零修改，全部 {len(manifest.code_caves)} 个代码洞 100% 全零，"
        f"全部 {len(manifest.patch_anchors)} 处 patchAnchors 原字节一致。"
    )
    return EXIT_OK


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="MOONDROP MM3A 官方固件基线校验、线上目录探测与 .fot 差异初筛工具"
    )
    parser.add_argument(
        "--manifest",
        type=Path,
        default=DEFAULT_MANIFEST,
        help="固件基线台账路径（默认 firmware/baselines/manifest.json）",
    )
    parser.add_argument(
        "--firmware-dir",
        type=str,
        default=None,
        help="本地官方 .fot 目录（默认取 MM3A_OFFICIAL_FW_DIR 或 firmware/assets/official）",
    )
    parser.add_argument(
        "--timeout",
        type=int,
        default=DEFAULT_HTTP_TIMEOUT_SEC,
        help=f"线上目录请求超时时间（秒，默认 {DEFAULT_HTTP_TIMEOUT_SEC}）",
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="在 --check-local 模式下，若目录缺失、为空或缺少当前基线则以非零退出码失败",
    )

    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument(
        "--check-local",
        action="store_true",
        help="校验 manifest.json 全量结构不变量，并核验本地已缓存官方 .fot 与参考资产 SHA-256",
    )
    mode.add_argument(
        "--fetch-catalog",
        action="store_true",
        help="联网巡检 manifest.json 声明的全部 6 个官方目录端点，探测新固件或原地替换",
    )
    mode.add_argument(
        "--diff-fot",
        nargs=2,
        metavar=("OLD_FOT", "NEW_FOT"),
        help="对比两版官方 .fot 精确字节区间，阻断引导区变更并核查全部 25 洞与锚点漂移",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    if args.check_local:
        return cmd_check_local(args.manifest, args.firmware_dir, strict=args.strict)
    if args.fetch_catalog:
        return cmd_fetch_catalog(args.manifest, args.timeout)
    if args.diff_fot:
        old_path, new_path = (Path(p).resolve() for p in args.diff_fot)
        return cmd_diff_fot(args.manifest, old_path, new_path)
    return EXIT_NETWORK_OR_SCHEMA


if __name__ == "__main__":
    raise SystemExit(main())
