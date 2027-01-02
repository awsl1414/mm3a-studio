#!/usr/bin/env bash
set -euo pipefail

# MM3A Studio iOS 实体机调试脚本（适用于普通免费 Apple ID / Xcode Personal Team）
# 说明：严禁依赖付费 Apple Developer Program、TestFlight 或 Apple MFi。
#       纯 BLE GATT 通信（1100 / FF12），不含 UISupportedExternalAccessoryProtocols。

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
STUDIO_DIR="${REPO_ROOT}/apps/studio"
IOS_GEN_DIR="${STUDIO_DIR}/src-tauri/gen/apple"
IOS_INFO_PLIST="${STUDIO_DIR}/src-tauri/Info.ios.plist"

CHECK_ONLY=0
DO_INIT=0
BUILD_ONLY=0
OPEN_XCODE=0
TEAM_ID="${APPLE_DEVELOPMENT_TEAM:-}"
BUNDLE_ID="${MM3A_IOS_BUNDLE_ID:-}"
DEVICE_ID=""

usage() {
  cat <<'EOF'
用法: scripts/ios-personal-dev.sh [选项]

选项:
  --check-only             仅核查 macOS Xcode / Rust iOS 目标 / 已连接实体机
  --init                   初始化 Tauri 2 iOS 工程并合并 Info.ios.plist
  --team-id <TEAM_ID>      Xcode Personal Team ID（或设置 APPLE_DEVELOPMENT_TEAM）
  --bundle-id <id>         自定义唯一 Bundle ID（免费 Personal Team 若默认 ID 冲突必填）
  --device <name_or_udid>  指定目标 iPhone/iPad
  --build-only             仅构建并触发 Xcode 自动签名，不启动真机安装
  --open-xcode             合并完配置后直接打开 Xcode 工程（推荐首次手动选 Personal Team）
  -h, --help               显示本帮助信息

示例（mac-yue 上直接运行）:
  scripts/ios-personal-dev.sh --check-only
  scripts/ios-personal-dev.sh --init --bundle-id com.yourname.mm3a-studio --open-xcode
  scripts/ios-personal-dev.sh --team-id ABCDE12345 --bundle-id com.yourname.mm3a-studio
EOF
}

log_info() { printf '[INFO] %s\n' "$*"; }
log_warn() { printf '[WARN] %s\n' "$*" >&2; }
log_err()  { printf '[ERR ] %s\n' "$*" >&2; }

while [[ $# -gt 0 ]]; do
  case "$1" in
    --check-only) CHECK_ONLY=1; shift ;;
    --init) DO_INIT=1; shift ;;
    --build-only) BUILD_ONLY=1; shift ;;
    --open-xcode) OPEN_XCODE=1; shift ;;
    --team-id)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then log_err "--team-id 缺少参数值"; exit 2; fi
      TEAM_ID="$2"
      shift 2
      ;;
    --bundle-id)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then log_err "--bundle-id 缺少参数值"; exit 2; fi
      BUNDLE_ID="$2"
      shift 2
      ;;
    --device)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then log_err "--device 缺少参数值"; exit 2; fi
      DEVICE_ID="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      log_err "未知参数: $1"
      usage
      exit 2
      ;;
  esac
done

check_ios_env() {
  if [[ "$(uname -s)" != "Darwin" ]]; then
    log_err "本脚本仅在 macOS 构建机（如 mac-yue）上执行；当前系统为 $(uname -s)。"
    return 1
  fi

  local missing=0
  for cmd in xcodebuild xcrun rustup pnpm; do
    if command -v "${cmd}" >/dev/null 2>&1; then
      log_info "  [OK] ${cmd}: $(command -v "${cmd}")"
    else
      log_err "  [缺] 未找到 ${cmd}"
      missing=1
    fi
  done

  if command -v xcodebuild >/dev/null 2>&1; then
    log_info "  [OK] $(xcodebuild -version | tr '\n' ' ')"
  fi

  if command -v rustup >/dev/null 2>&1; then
    if grep -qx "aarch64-apple-ios" < <(rustup target list --installed); then
      log_info "  [OK] rustup target 已安装: aarch64-apple-ios"
    else
      log_err "  [缺] rustup target 未安装: aarch64-apple-ios（执行: rustup target add aarch64-apple-ios）"
      missing=1
    fi
  fi

  if command -v xcrun >/dev/null 2>&1; then
    log_info "  [INFO] 已配对/连接的 iOS 实体设备（devicectl）："
    xcrun devicectl list devices 2>&1 | sed 's/^/         /' || true
  fi

  return "${missing}"
}

find_app_info_plist() {
  find "${IOS_GEN_DIR}" -maxdepth 3 -type f -name 'Info.plist' \
    ! -path '*/Tests/*' ! -path '*/Pods/*' 2>/dev/null | sort | head -n 1 || true
}

merge_ios_overlay_plist() {
  local target_plist
  target_plist="$(find_app_info_plist)"
  if [[ -z "${target_plist}" ]]; then
    log_err "未在 ${IOS_GEN_DIR} 下找到 Info.plist"
    exit 1
  fi

  if [[ ! -f "${IOS_INFO_PLIST}" ]]; then
    log_err "未找到 iOS Info.plist 单一真相源: ${IOS_INFO_PLIST}"
    exit 1
  fi

  log_info "合并纯 BLE 权限键至: ${target_plist}"
  python3 - "${IOS_INFO_PLIST}" "${target_plist}" <<'PY'
import plistlib
import sys
from pathlib import Path

overlay_path = Path(sys.argv[1])
target_path = Path(sys.argv[2])

with overlay_path.open("rb") as f:
    overlay = plistlib.load(f)
with target_path.open("rb") as f:
    target = plistlib.load(f)

for key in ("CFBundleDisplayName", "NSBluetoothAlwaysUsageDescription", "NSMicrophoneUsageDescription"):
    if key in overlay:
        target[key] = overlay[key]

bg_modes = list(target.get("UIBackgroundModes", []))
for mode in overlay.get("UIBackgroundModes", []):
    if mode not in bg_modes:
        bg_modes.append(mode)
if bg_modes:
    target["UIBackgroundModes"] = bg_modes

if "UISupportedExternalAccessoryProtocols" in target:
    sys.stderr.write("错误：检测到违规键 UISupportedExternalAccessoryProtocols（iOS 端须保持零 MFi）\n")
    sys.exit(1)

with target_path.open("wb") as f:
    plistlib.dump(target, f, fmt=plistlib.FMT_XML, sort_keys=False)
PY
  log_info "Info.plist 校验通过（已含 bluetooth-central，无 ExternalAccessory）。"
}

apply_personal_team_note() {
  cat <<'EOF'

[提示] 普通免费 Apple ID（Xcode Personal Team）真机调试约束：
  1. 在 Xcode -> Signing & Capabilities 勾选 Automatically manage signing，Team 选择个人账号；
  2. 若提示 com.mm3a.studio 已被占用，请在 Bundle Identifier 改为个人唯一标识（如 com.<yourname>.mm3a-studio）；
  3. 描述文件有效期为 7 天，到期后重新运行本脚本或 Xcode Cmd+R 刷新签名即可（无需付费升级）；
  4. 单台免费设备同时最多保留 3 个侧载 App；
  5. iOS 16+ 首次安装后需开启“设置 -> 隐私与安全性 -> 开发者模式”，并在“通用 -> VPN与设备管理”信任个人证书。
EOF
}

if [[ "${CHECK_ONLY}" -eq 1 ]]; then
  check_ios_env
  exit $?
fi

check_ios_env

if [[ "${DO_INIT}" -eq 1 ]]; then
  if [[ ! -d "${IOS_GEN_DIR}" ]]; then
    log_info "初始化 Tauri 2 iOS 工程..."
    (cd "${REPO_ROOT}" && pnpm --filter @mm3a/studio tauri ios init)
  fi
  merge_ios_overlay_plist
elif [[ ! -d "${IOS_GEN_DIR}" ]]; then
  log_err "尚未初始化 ${IOS_GEN_DIR}，请先添加 --init 参数。"
  exit 1
else
  merge_ios_overlay_plist
fi

if [[ -n "${BUNDLE_ID}" ]]; then
  if [[ ! "${BUNDLE_ID}" =~ ^[A-Za-z0-9._-]+$ ]]; then
    log_err "非法的 Bundle ID: ${BUNDLE_ID}（仅允许字母、数字、点、连字符与下划线）"
    exit 2
  fi
  local_pbxproj="$(find "${IOS_GEN_DIR}" -maxdepth 3 -name 'project.pbxproj' 2>/dev/null | head -n 1 || true)"
  if [[ -n "${local_pbxproj}" ]]; then
    log_info "更新 Bundle Identifier 为: ${BUNDLE_ID}"
    BUNDLE_ID_VAL="${BUNDLE_ID}" python3 - "${local_pbxproj}" <<'PY'
import os
import re
import sys
from pathlib import Path

pbx_path = Path(sys.argv[1])
bundle_id = os.environ["BUNDLE_ID_VAL"]
text = pbx_path.read_text(encoding="utf-8")
updated = re.sub(
    r"(PRODUCT_BUNDLE_IDENTIFIER\s*=\s*)[^;]+;",
    lambda m: f"{m.group(1)}{bundle_id};",
    text,
)
pbx_path.write_text(updated, encoding="utf-8")
PY
  fi
fi

if [[ -n "${TEAM_ID}" ]]; then
  export APPLE_DEVELOPMENT_TEAM="${TEAM_ID}"
  log_info "已设置 APPLE_DEVELOPMENT_TEAM=${TEAM_ID}"
fi

if [[ "${OPEN_XCODE}" -eq 1 ]]; then
  apply_personal_team_note
  log_info "正在打开 Xcode 工程..."
  (cd "${REPO_ROOT}" && pnpm --filter @mm3a/studio tauri ios dev --open)
  exit 0
fi

if [[ "${BUILD_ONLY}" -eq 1 ]]; then
  log_info "执行 iOS 工程构建（aarch64-apple-ios，Automatic Signing）..."
  (cd "${REPO_ROOT}" && pnpm --filter @mm3a/studio tauri ios build --debug --target aarch64)
  apply_personal_team_note
  exit 0
fi

dev_args=(ios dev)
if [[ -n "${DEVICE_ID}" ]]; then
  dev_args+=("${DEVICE_ID}")
fi
log_info "启动 iOS 实体机调试..."
(cd "${REPO_ROOT}" && pnpm --filter @mm3a/studio tauri "${dev_args[@]}")
apply_personal_team_note
