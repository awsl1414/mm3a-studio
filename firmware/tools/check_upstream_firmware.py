#!/usr/bin/env python3
"""MOONDROP MM3A 官方固件基线校验、线上目录探测与 .fot 差异初筛工具（纯 Python 3 标准库）。

常用用法：
  python3 firmware/tools/check_upstream_firmware.py --check-local [--strict]
  python3 firmware/tools/check_upstream_firmware.py --fetch-catalog [--json] [--json-out <path>]
  python3 firmware/tools/check_upstream_firmware.py --json-out <path>
  python3 firmware/tools/check_upstream_firmware.py --diff-fot <旧基线.fot> <新版.fot>

退出码约定：
  0  - 校验通过 / 线上无未收录新版 / 差异安全无冲突
  1  - --check-local 校验失败（或 --strict 缺失基线） / --diff-fot 发现洞位冲突或锚点漂移
  2  - 网络请求失败或上游 API Schema 异常（含核心端点返回空列表、非零业务码或 WAF/HTML 拦截）
  10 - --fetch-catalog 发现未收录新版官方固件或已收录条目的 remoteFile 被原地替换
  20 - --diff-fot 高危阻断：boot_loader / boot_header / region_table 发生字节变动
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import http.client
import json
import os
from pathlib import Path
import sys
import time
from typing import Any, Callable
import urllib.error
import urllib.parse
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
DEFAULT_HTTP_TIMEOUT_SEC = 25
DEFAULT_HTTP_RETRIES = 3
DEFAULT_RETRY_BACKOFF_SEC = 3.0
MAX_RETRY_AFTER_SEC = 30.0
MAX_RESPONSE_BYTES = 8 * 1024 * 1024
MAX_ERROR_BODY_BYTES = 64 * 1024
API_SUCCESS_CODES = (0, 200)
RETRYABLE_HTTP_STATUS_CODES = frozenset({429, 500, 502, 503, 504})

# 面向海外 GitHub Actions runner 经阿里云 ESA 访问时的标准请求头，避免因过简头触发 WAF 误拦。
DEFAULT_HTTP_HEADERS: dict[str, str] = {
    "User-Agent": (
        "Mozilla/5.0 (compatible; mm3a-studio-baseline-checker/1.0; "
        "+https://github.com/awsl1414/mm3a-studio)"
    ),
    "Accept": "application/json, text/plain, */*",
    "Accept-Language": "zh-CN,zh;q=0.9,en;q=0.8",
}

ZERO_UUID = "00000000-0000-0000-0000-000000000000"
MM3A_NAME_MARKERS = ("mm3a", "md-sp-007")
WAF_HTML_MARKERS = ("acw_sc__v2", "cdn_sec_tc", "cloudflare", "captcha", "<html", "<!doctype")

# --fetch-catalog 中必须返回非空列表的核心端点（防止 Schema 变更返回空列表误绿）。
CORE_NONEMPTY_ENDPOINTS = ("products", "otaConfigs")
# 其余需巡检的辅助端点。
AUXILIARY_ENDPOINTS = (
    "otaConfigEqualizers",
    "otaConfigVoices",
    "otaConfigAppResources",
    "promptToneOtas",
)

ERROR_KIND_TRANSIENT = "transient_network"
ERROR_KIND_WAF_HTML = "waf_or_html_block"
ERROR_KIND_SCHEMA = "schema_or_contract"
ERROR_KIND_AUX_BAD_REQUEST = "auxiliary_bad_request"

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


class UpstreamFetchError(Exception):
    """上游 API 请求或响应解析错误，携带稳定分类字段供 JSON 报告与 CI 决策消费。"""

    def __init__(
        self,
        error_kind: str,
        message: str,
        *,
        http_status: int | None = None,
        attempts: int = 1,
    ) -> None:
        super().__init__(message)
        self.error_kind = error_kind
        self.message = message
        self.http_status = http_status
        self.attempts = attempts


def _is_html_or_waf_body(body_text: str, content_type: str = "") -> bool:
    ctype = content_type.lower()
    if "text/html" in ctype or "application/xhtml" in ctype:
        return True
    sample = body_text.lstrip()[:512].lower()
    if sample.startswith("<"):
        return True
    return any(marker in sample for marker in WAF_HTML_MARKERS)


def _parse_retry_after(header_value: str | None) -> float | None:
    if not header_value:
        return None
    raw = header_value.strip()
    if raw.isdigit():
        return min(float(raw), MAX_RETRY_AFTER_SEC)
    return None


def _compute_backoff_delay(
    attempt: int,
    backoff_sec: float,
    retry_after: float | None = None,
) -> float:
    if retry_after is not None and retry_after >= 0:
        return retry_after
    return backoff_sec * (2 ** (attempt - 1))


def _read_response_bytes(resp: Any, max_bytes: int, *, status: int | None, attempt: int) -> bytes:
    raw = resp.read(max_bytes + 1)
    if len(raw) > max_bytes:
        raise UpstreamFetchError(
            ERROR_KIND_SCHEMA,
            f"响应体超出安全上限（>{max_bytes} B）",
            http_status=status,
            attempts=attempt,
        )
    return raw


def fetch_json(
    url: str,
    timeout: int = DEFAULT_HTTP_TIMEOUT_SEC,
    *,
    retries: int = DEFAULT_HTTP_RETRIES,
    backoff_sec: float = DEFAULT_RETRY_BACKOFF_SEC,
    extra_headers: dict[str, str] | None = None,
    sleep_fn: Callable[[float], None] = time.sleep,
) -> object:
    """请求上游 JSON 接口；对网络抖动/超时/429/5xx 执行有界指数退避重试并分类错误。"""
    headers = dict(DEFAULT_HTTP_HEADERS)
    if extra_headers:
        headers.update(extra_headers)
    max_attempts = max(1, retries)

    for attempt in range(1, max_attempts + 1):
        req = urllib.request.Request(url, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                status = getattr(resp, "status", 200)
                raw_bytes = _read_response_bytes(
                    resp, MAX_RESPONSE_BYTES, status=status, attempt=attempt
                )
                content_type = resp.headers.get("Content-Type", "")
                text = raw_bytes.decode("utf-8", errors="replace")
                if _is_html_or_waf_body(text, content_type):
                    snippet = " ".join(text.split())[:120]
                    raise UpstreamFetchError(
                        ERROR_KIND_WAF_HTML,
                        f"响应疑似 WAF/CDN HTML 拦截页面（Content-Type={content_type or 'unknown'}）：{snippet}",
                        http_status=status,
                        attempts=attempt,
                    )
                try:
                    return json.loads(text)
                except json.JSONDecodeError as exc:
                    raise UpstreamFetchError(
                        ERROR_KIND_SCHEMA,
                        f"JSON 解码失败：{exc}",
                        http_status=status,
                        attempts=attempt,
                    ) from exc
        except UpstreamFetchError:
            raise
        except urllib.error.HTTPError as exc:
            body_text = ""
            content_type = ""
            try:
                content_type = exc.headers.get("Content-Type", "") if exc.headers else ""
                body_text = exc.read(MAX_ERROR_BODY_BYTES).decode("utf-8", errors="replace")
            except OSError:
                pass
            retry_after = _parse_retry_after(
                exc.headers.get("Retry-After") if exc.headers else None
            )
            if exc.code in RETRYABLE_HTTP_STATUS_CODES:
                if attempt < max_attempts:
                    sleep_fn(_compute_backoff_delay(attempt, backoff_sec, retry_after))
                    continue
                raise UpstreamFetchError(
                    ERROR_KIND_TRANSIENT,
                    f"HTTP {exc.code}: {exc.reason}（已重试 {attempt} 次）",
                    http_status=exc.code,
                    attempts=attempt,
                ) from exc
            if _is_html_or_waf_body(body_text, content_type):
                snippet = " ".join(body_text.split())[:120]
                raise UpstreamFetchError(
                    ERROR_KIND_WAF_HTML,
                    f"HTTP {exc.code} 疑似 WAF/CDN 拦截（{snippet}）",
                    http_status=exc.code,
                    attempts=attempt,
                ) from exc
            raise UpstreamFetchError(
                ERROR_KIND_SCHEMA,
                f"HTTP {exc.code}: {exc.reason}",
                http_status=exc.code,
                attempts=attempt,
            ) from exc
        except (
            urllib.error.URLError,
            TimeoutError,
            ConnectionError,
            http.client.HTTPException,
            OSError,
        ) as exc:
            if attempt < max_attempts:
                sleep_fn(_compute_backoff_delay(attempt, backoff_sec))
                continue
            raise UpstreamFetchError(
                ERROR_KIND_TRANSIENT,
                f"网络/超时异常：{exc}（已重试 {attempt} 次）",
                http_status=None,
                attempts=attempt,
            ) from exc

    raise UpstreamFetchError(ERROR_KIND_TRANSIENT, "请求失败：超出最大重试次数", attempts=max_attempts)


def extract_items(payload: object, *, endpoint_name: str = "endpoint", allow_empty: bool = False) -> list[dict]:
    """从 API 响应中提取 dict 条目列表；校验信封 code 与结构，Schema 不符或核心端点为空时抛 ValueError。"""
    if isinstance(payload, list):
        raw_items = payload
    elif isinstance(payload, dict):
        if "code" in payload:
            code = payload.get("code")
            if isinstance(code, bool) or code not in API_SUCCESS_CODES:
                raise ValueError(
                    f"端点 {endpoint_name} 返回非零业务码：code={code!r}, desc={payload.get('desc')!r}"
                )
        data = payload.get("data")
        if not isinstance(data, list):
            raise ValueError(
                f"端点 {endpoint_name} 响应 Schema 异常：期望 JSON 数组或包含 data 数组的对象"
            )
        raw_items = data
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
    for key in ("productUuid", "product_uuid", "productId", "parentUuid", "parent_uuid"):
        val = entry.get(key)
        if isinstance(val, str) and val and val != ZERO_UUID:
            uuids.add(val)
    prod = entry.get("product")
    if isinstance(prod, dict):
        val = prod.get("uuid")
        if isinstance(val, str) and val and val != ZERO_UUID:
            uuids.add(val)
    products = entry.get("products")
    if isinstance(products, list):
        for p in products:
            if isinstance(p, dict):
                val = p.get("uuid")
                if isinstance(val, str) and val and val != ZERO_UUID:
                    uuids.add(val)
            elif isinstance(p, str) and p and p != ZERO_UUID:
                uuids.add(p)
    return uuids


def _entry_remote_file(entry: dict) -> str:
    for key in ("file", "remoteFile", "url"):
        val = entry.get(key)
        if isinstance(val, str) and val:
            return val
    return ""


def _rejected_file_markers(manifest: Any) -> tuple[str, ...]:
    markers: list[str] = []
    for item in manifest.rejected_entries:
        stem = Path(item.remote_file.split("?", 1)[0].split("#", 1)[0]).stem.lower()
        if stem and len(stem) >= 8:
            markers.append(stem)
    return tuple(markers)


def _is_mm3a_ota_entry(
    entry: dict,
    *,
    product_uuid: str,
    known_ota_uuids: set[str],
    rejected_markers: tuple[str, ...],
) -> bool:
    """对齐 crates/mm3a-community 的 MM3A 匹配规则：兼容线上 ota-configs/all 全零 parentUuid 现状。"""
    uid = str(entry.get("uuid") or "")
    if uid in known_ota_uuids:
        return True
    if product_uuid in _entry_product_uuids(entry):
        return True
    name_lower = str(entry.get("name") or "").lower()
    if any(marker in name_lower for marker in MM3A_NAME_MARKERS):
        return True
    file_lower = _entry_remote_file(entry).lower()
    if file_lower and any(marker in file_lower for marker in rejected_markers):
        return True
    return False


def _e10_precheck_metadata(
    entry: dict,
    *,
    rejected_versions: set[str],
    rejected_markers: tuple[str, ...],
) -> tuple[bool, str | None]:
    """对未收录的新 MM3A 条目执行勘误 E-10 元数据预检（扩展名/误标版本/已知坏文件特征）。"""
    version = str(entry.get("version") or "").strip()
    remote_file = _entry_remote_file(entry)
    file_lower = remote_file.lower()
    file_no_query = file_lower.split("?", 1)[0].split("#", 1)[0]

    if version in rejected_versions or any(m in file_lower for m in rejected_markers):
        return False, f"勘误 E-10：命中已知误标高通固件特征（version={version!r}, file={remote_file!r}）"
    if not file_no_query.endswith(".fot"):
        return False, f"勘误 E-10：固件文件扩展名不是 .fot（{remote_file or '<empty>'}）"
    return True, None


def _build_endpoint_request(
    api_base: str,
    ep_name: str,
    raw_path: str,
    *,
    product_uuid: str,
    baseline_version: str,
) -> tuple[str, dict[str, str] | None]:
    url = api_base + raw_path.lstrip("/")
    extra_headers: dict[str, str] | None = None
    query: dict[str, str] = {}

    if ep_name == "otaConfigAppResources":
        query = {"productUuid": product_uuid, "version": baseline_version}
    elif ep_name == "promptToneOtas":
        query = {"productUuid": product_uuid, "sku": ""}
        extra_headers = {"language": "zh"}
    elif ep_name in ("otaConfigEqualizers", "otaConfigVoices"):
        query = {"productUuid": product_uuid, "version": baseline_version}

    if query:
        sep = "&" if "?" in url else "?"
        url = f"{url}{sep}{urllib.parse.urlencode(query)}"
    return url, extra_headers


def _emit_report(report: dict[str, Any], *, json_out: Path | None, json_stdout: bool) -> None:
    if json_out is not None:
        json_out.parent.mkdir(parents=True, exist_ok=True)
        json_out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    if json_stdout:
        print(json.dumps(report, ensure_ascii=False, indent=2))


def _record_endpoint_error(
    endpoint_errors: list[dict[str, Any]],
    auxiliary_summary: dict[str, dict[str, Any]],
    *,
    ep_name: str,
    url: str,
    is_core: bool,
    error_kind: str,
    http_status: int | None,
    attempts: int,
    message: str,
) -> None:
    if not is_core and http_status == 400 and error_kind == ERROR_KIND_SCHEMA:
        error_kind = ERROR_KIND_AUX_BAD_REQUEST
    endpoint_errors.append(
        {"endpoint": ep_name, "url": url, "fatal": is_core, "errorKind": error_kind,
         "httpStatus": http_status, "attempts": attempts, "message": message}
    )
    if not is_core:
        auxiliary_summary[ep_name] = {
            "ok": False, "totalCount": 0, "relatedCount": 0,
            "httpStatus": http_status, "errorKind": error_kind,
        }


def _classify_fatal_error_kind(endpoint_errors: list[dict[str, Any]]) -> str | None:
    fatal_kinds = [e["errorKind"] for e in endpoint_errors if e.get("fatal")]
    if not fatal_kinds:
        return None
    if ERROR_KIND_SCHEMA in fatal_kinds:
        return ERROR_KIND_SCHEMA
    return ERROR_KIND_WAF_HTML if ERROR_KIND_WAF_HTML in fatal_kinds else ERROR_KIND_TRANSIENT


def _call_fetch_endpoint(
    url: str, *, timeout: int, retries: int, backoff_sec: float, extra_headers: dict[str, str] | None
) -> object:
    """调用 fetch_json；兼容外部单测对 fetch_json(url, timeout=...) 的精简签名 mock。"""
    if retries == DEFAULT_HTTP_RETRIES and backoff_sec == DEFAULT_RETRY_BACKOFF_SEC and not extra_headers:
        return fetch_json(url, timeout=timeout)
    try:
        return fetch_json(url, timeout=timeout, retries=retries, backoff_sec=backoff_sec, extra_headers=extra_headers)
    except TypeError:
        return fetch_json(url, timeout=timeout)


def _print_catalog_summary(
    report: dict[str, Any], known_baseline_total: int, endpoints_checked: int
) -> None:
    stats = report["catalogStats"]
    print(f"官方目录检索完成（共巡检 {endpoints_checked} 个端点，productUuid={report['productUuid']}）：")
    print(
        f"  [otaConfigs] 总计 {stats['totalOtaConfigs']} 条，精确匹配 MM3A {stats['matchedMm3a']} 条"
        f"（已过滤非 MM3A {stats['nonMm3aFiltered']} 条；基线 {stats['knownBaseline']}/{known_baseline_total}，"
        f"E-10 拦截 {len(report['rejectedE10'])}（未收录新拦截 {stats.get('newRejectedE10', 0)}），"
        f"新发现 {stats['newReleases']}，原地替换 {stats['replacedEntries']}）"
    )
    freq = report["freqResponse"]
    if freq["foundProduct"]:
        print(
            f"  ! 官方产品频响曲线已更新：{freq['baselineFile']} -> {freq['remoteFile']}"
            if freq["updated"] else "  [products] MM3A 产品频响曲线与本地基线一致"
        )
    else:
        print("  ! 警告：products 列表中未找到 MM3A productUuid", file=sys.stderr)
    for ep_name in AUXILIARY_ENDPOINTS:
        s = report["auxiliarySummary"].get(ep_name)
        if not s:
            continue
        if s["ok"]:
            print(f"  [{ep_name}] 总计 {s['totalCount']} 条，匹配 MM3A 相关 {s['relatedCount']} 条")
        else:
            print(f"  ! [{ep_name}] 辅助端点未返回数据（非阻断，{s['errorKind']}）：HTTP {s['httpStatus']}")
    if report["replacedEntries"]:
        print("\n! 高危告警：以下已收录 UUID 的 remoteFile 被官方原地替换：", file=sys.stderr)
        for rep in report["replacedEntries"]:
            print(f"  - {rep['label']} (uuid={rep['uuid']}): {rep['oldFile']} -> {rep['newFile']}", file=sys.stderr)
    if report["newReleases"]:
        print("\n! 发现未收录的新官方固件条目（请按 firmware/baselines/UPSTREAM_UPDATE_SOP.md 跟进）：")
        for entry in report["newReleases"]:
            print(
                f"  - version={entry['version']!r} name={entry['name']!r} uuid={entry['uuid']!r} [E-10 元数据预检通过]\n"
                f"    下载链接：{entry['downloadUrl'] or '(无文件字段)'}\n    发布说明：{entry['desc'] or '(空)'}"
            )
    if report.get("newRejectedE10"):
        print("\n! 发现未收录但被 E-10 预检拦截的误标条目（非合法新版本，请核查并登记至 manifest.json 黑名单）：")
        for entry in report["newRejectedE10"]:
            print(
                f"  - version={entry['version']!r} name={entry['name']!r} uuid={entry['uuid']!r} "
                f"[E-10 拦截：{entry['e10Reason']}]\n    远程文件：{entry['remoteFile'] or '(无文件字段)'}"
            )
    if report["exitCode"] == EXIT_OK:
        print("✓ 线上暂无未收录的 MM3A 新固件或原地替换，当前基线已是最新。")


def cmd_fetch_catalog(
    manifest_path: Path,
    timeout: int,
    *,
    retries: int = DEFAULT_HTTP_RETRIES,
    backoff_sec: float = DEFAULT_RETRY_BACKOFF_SEC,
    json_out: Path | None = None,
    json_stdout: bool = False,
) -> int:
    manifest = manifest_loader.load_manifest(manifest_path, repo_root=REPO_ROOT)
    api_base = manifest.catalog_api_base.rstrip("/") + "/"
    cdn_base = manifest.cdn_base.rstrip("/") + "/"
    checked_at = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    known_by_uuid = {item.uuid: item for item in manifest.firmware_versions}
    rejected_by_uuid = {item.uuid: item for item in manifest.rejected_entries}
    known_ota_uuids = set(known_by_uuid) | set(rejected_by_uuid)
    rejected_versions = {item.version.strip() for item in manifest.rejected_entries}
    rejected_markers = _rejected_file_markers(manifest)
    product_uuid = manifest.product_uuid

    payloads: dict[str, list[dict]] = {}
    endpoint_errors: list[dict[str, Any]] = []
    auxiliary_summary: dict[str, dict[str, Any]] = {}
    all_endpoints = [ep for ep in (*CORE_NONEMPTY_ENDPOINTS, *AUXILIARY_ENDPOINTS) if ep in manifest.endpoints]
    all_endpoints.extend(ep for ep in manifest.endpoints if ep not in all_endpoints)

    for ep_name in all_endpoints:
        is_core = ep_name in CORE_NONEMPTY_ENDPOINTS
        ep_url, extra_headers = _build_endpoint_request(
            api_base, ep_name, manifest.endpoints[ep_name],
            product_uuid=product_uuid, baseline_version=manifest.current_patch_baseline,
        )
        try:
            raw_payload = _call_fetch_endpoint(
                ep_url, timeout=timeout, retries=retries, backoff_sec=backoff_sec, extra_headers=extra_headers
            )
            payloads[ep_name] = extract_items(raw_payload, endpoint_name=ep_name, allow_empty=not is_core)
        except UpstreamFetchError as exc:
            _record_endpoint_error(
                endpoint_errors, auxiliary_summary, ep_name=ep_name, url=ep_url, is_core=is_core,
                error_kind=exc.error_kind, http_status=exc.http_status, attempts=exc.attempts, message=exc.message,
            )
        except (urllib.error.URLError, TimeoutError, json.JSONDecodeError, ValueError) as exc:
            kind = ERROR_KIND_TRANSIENT if isinstance(exc, (urllib.error.URLError, TimeoutError)) else ERROR_KIND_SCHEMA
            _record_endpoint_error(
                endpoint_errors, auxiliary_summary, ep_name=ep_name, url=ep_url, is_core=is_core,
                error_kind=kind, http_status=None, attempts=1, message=str(exc),
            )

    endpoint_errors.sort(key=lambda e: (e.get("endpoint") or "", e.get("errorKind") or ""))
    fatal_errors = [e for e in endpoint_errors if e["fatal"]]
    if fatal_errors:
        report: dict[str, Any] = {
            "status": "error", "exitCode": EXIT_NETWORK_OR_SCHEMA,
            "errorKind": _classify_fatal_error_kind(endpoint_errors), "checkedAt": checked_at,
            "baselineVersion": manifest.current_patch_baseline, "productUuid": product_uuid,
            "catalogStats": {
                "endpointsChecked": len(all_endpoints), "endpointsFailedFatal": len(fatal_errors),
                "endpointsFailedAux": len(endpoint_errors) - len(fatal_errors),
                "totalProducts": len(payloads.get("products", [])),
                "totalOtaConfigs": len(payloads.get("otaConfigs", [])),
            },
            "newReleases": [], "newRejectedE10": [], "replacedEntries": [], "rejectedE10": [],
            "endpointErrors": endpoint_errors, "auxiliarySummary": auxiliary_summary, "freqResponse": None,
        }
        _emit_report(report, json_out=json_out, json_stdout=json_stdout)
        if not json_stdout:
            for err in fatal_errors:
                print(f"✗ 拉取或解析核心端点 {err['endpoint']}（{err['url']}）失败 [{err['errorKind']}]：{err['message']}", file=sys.stderr)
        return EXIT_NETWORK_OR_SCHEMA

    ota_items_all = payloads.get("otaConfigs", [])
    matched_ota = [
        item for item in ota_items_all
        if _is_mm3a_ota_entry(item, product_uuid=product_uuid, known_ota_uuids=known_ota_uuids, rejected_markers=rejected_markers)
    ]
    new_releases: list[dict[str, Any]] = []
    new_rejected_e10: list[dict[str, Any]] = []
    replaced_entries: list[dict[str, Any]] = []
    rejected_e10: list[dict[str, Any]] = []
    known_baseline_matched = 0
    known_rejected_matched = 0

    for item in matched_ota:
        uid = str(item.get("uuid") or "")
        remote_file = _entry_remote_file(item)
        dl_url = cdn_base + remote_file.lstrip("/") if remote_file else ""
        if uid in known_by_uuid:
            known_baseline_matched += 1
            expected = known_by_uuid[uid].remote_file
            if expected and remote_file and remote_file != expected:
                replaced_entries.append({
                    "label": f"基线 v{known_by_uuid[uid].version}", "kind": "baseline_replaced",
                    "uuid": uid, "version": known_by_uuid[uid].version,
                    "oldFile": expected, "newFile": remote_file, "newDownloadUrl": dl_url,
                })
        elif uid in rejected_by_uuid:
            known_rejected_matched += 1
            rej = rejected_by_uuid[uid]
            rejected_e10.append({
                "uuid": uid, "version": str(item.get("version") or rej.version),
                "name": str(item.get("name") or rej.catalog_name),
                "remoteFile": remote_file or rej.remote_file, "source": "manifest_blacklist", "reason": rej.reason,
            })
            if rej.remote_file and remote_file and remote_file != rej.remote_file:
                replaced_entries.append({
                    "label": f"黑名单 v{rej.version}", "kind": "rejected_replaced",
                    "uuid": uid, "version": rej.version,
                    "oldFile": rej.remote_file, "newFile": remote_file, "newDownloadUrl": dl_url,
                })
        else:
            e10_ok, e10_reason = _e10_precheck_metadata(
                item, rejected_versions=rejected_versions, rejected_markers=rejected_markers
            )
            rec = {
                "uuid": uid, "version": str(item.get("version") or ""), "name": str(item.get("name") or ""),
                "remoteFile": remote_file, "downloadUrl": dl_url, "desc": str(item.get("desc") or ""),
                "status": item.get("status"), "e10Passed": e10_ok, "e10Reason": e10_reason,
            }
            if e10_ok:
                new_releases.append(rec)
            else:
                new_rejected_e10.append(rec)
                rejected_e10.append({
                    "uuid": uid, "version": rec["version"], "name": rec["name"],
                    "remoteFile": remote_file, "source": "new_entry_blocked_e10",
                    "reason": e10_reason or "未通过 E-10 预检",
                })

    # 确定性排序，避免上游接口返回顺序抖动导致重复告警与摘要翻转。
    new_releases.sort(key=lambda r: (r["uuid"], r["version"], r["remoteFile"]))
    new_rejected_e10.sort(key=lambda r: (r["uuid"], r["version"], r["remoteFile"]))
    replaced_entries.sort(key=lambda r: (r["uuid"], r["newFile"], r["oldFile"]))
    rejected_e10.sort(key=lambda r: (r["uuid"], r["source"], r["remoteFile"]))

    ref_freq = next((a.remote_file for a in manifest.reference_assets if a.id == "mm3a-freq-response"), None)
    freq_info: dict[str, Any] = {"foundProduct": False, "baselineFile": ref_freq, "remoteFile": None, "updated": False}
    for prod in payloads.get("products", []):
        if prod.get("uuid") == product_uuid:
            rf = prod.get("freqResponse")
            freq_info = {"foundProduct": True, "baselineFile": ref_freq, "remoteFile": rf, "updated": bool(ref_freq and rf and rf != ref_freq)}
            break

    for ep_name in AUXILIARY_ENDPOINTS:
        if ep_name not in payloads:
            continue
        ep_items = payloads[ep_name]
        related = sum(
            1 for it in ep_items
            if product_uuid in _entry_product_uuids(it)
            or any(str(it.get(k) or "") in known_ota_uuids for k in ("otaConfigUuid", "ota_config_uuid", "otaUuid"))
            or str(it.get("uri") or "").startswith("/bluetrumusb")
        )
        auxiliary_summary[ep_name] = {"ok": True, "totalCount": len(ep_items), "relatedCount": related, "httpStatus": 200, "errorKind": None}

    has_alert = bool(replaced_entries or new_releases or new_rejected_e10)
    exit_code = EXIT_UPSTREAM_UPDATE if has_alert else EXIT_OK
    report = {
        "status": "update_detected" if has_alert else "ok", "exitCode": exit_code, "errorKind": None,
        "checkedAt": checked_at, "baselineVersion": manifest.current_patch_baseline, "productUuid": product_uuid,
        "catalogStats": {
            "endpointsChecked": len(all_endpoints), "endpointsFailedFatal": 0, "endpointsFailedAux": len(endpoint_errors),
            "totalProducts": len(payloads.get("products", [])), "totalOtaConfigs": len(ota_items_all),
            "matchedMm3a": len(matched_ota), "nonMm3aFiltered": len(ota_items_all) - len(matched_ota),
            "knownBaseline": known_baseline_matched, "knownRejected": known_rejected_matched,
            "newReleases": len(new_releases), "newRejectedE10": len(new_rejected_e10), "replacedEntries": len(replaced_entries),
        },
        "newReleases": new_releases, "newRejectedE10": new_rejected_e10, "replacedEntries": replaced_entries, "rejectedE10": rejected_e10,
        "endpointErrors": endpoint_errors, "auxiliarySummary": auxiliary_summary, "freqResponse": freq_info,
    }
    _emit_report(report, json_out=json_out, json_stdout=json_stdout)
    if not json_stdout:
        _print_catalog_summary(report, len(known_by_uuid), len(all_endpoints))
    return exit_code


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
        help=f"线上目录单次请求超时时间（秒，默认 {DEFAULT_HTTP_TIMEOUT_SEC}）",
    )
    parser.add_argument(
        "--retries",
        type=int,
        default=DEFAULT_HTTP_RETRIES,
        help=f"线上目录瞬态失败最大尝试次数（默认 {DEFAULT_HTTP_RETRIES}）",
    )
    parser.add_argument(
        "--retry-backoff",
        type=float,
        default=DEFAULT_RETRY_BACKOFF_SEC,
        help=f"线上目录指数退避基准秒数（默认 {DEFAULT_RETRY_BACKOFF_SEC}，依次 3s/6s）",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="以结构化 JSON 输出 --fetch-catalog 巡检报告至 stdout",
    )
    parser.add_argument(
        "--json-out",
        type=Path,
        default=None,
        help="将 --fetch-catalog 结构化 JSON 报告写入指定路径",
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="在 --check-local 模式下，若目录缺失、为空或缺少当前基线则以非零退出码失败",
    )

    mode = parser.add_mutually_exclusive_group(required=False)
    mode.add_argument(
        "--check-local",
        action="store_true",
        help="校验 manifest.json 全量结构不变量，并核验本地已缓存官方 .fot 与参考资产 SHA-256",
    )
    mode.add_argument(
        "--fetch-catalog",
        action="store_true",
        help="联网巡检 manifest.json 声明的全部 6 个官方目录端点，探测新固件或原地替换（未指定模式时默认启用）",
    )
    mode.add_argument(
        "--diff-fot",
        nargs=2,
        metavar=("OLD_FOT", "NEW_FOT"),
        help="对比两版官方 .fot 精确字节区间，阻断引导区变更并核查全部 27 洞与锚点漂移",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    if args.check_local:
        return cmd_check_local(args.manifest, args.firmware_dir, strict=args.strict)
    if args.diff_fot:
        old_path, new_path = (Path(p).resolve() for p in args.diff_fot)
        return cmd_diff_fot(args.manifest, old_path, new_path)
    return cmd_fetch_catalog(
        args.manifest,
        args.timeout,
        retries=args.retries,
        backoff_sec=args.retry_backoff,
        json_out=args.json_out,
        json_stdout=args.json,
    )


if __name__ == "__main__":
    raise SystemExit(main())
