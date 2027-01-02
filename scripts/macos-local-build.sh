#!/usr/bin/env bash
set -euo pipefail

# MM3A Studio macOS 本地签名构建脚本（适用于普通免费 Apple ID / Xcode Personal Team）
# 说明：无需付费 Apple Developer Program、无需 Developer ID 证书与 Notary 公证。
#       优先自动发现本地钥匙串中的固定 `Apple Development:` 证书以尽量保留 TCC 授权；
#       仅在未登录 Xcode 账号且显式传入 --adhoc 时才使用 Ad-hoc 签名。

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
ENTITLEMENTS_PLIST="${REPO_ROOT}/packaging/macos/Entitlements.plist"
CARGO_TARGET_DIR_EFFECTIVE="${CARGO_TARGET_DIR:-${REPO_ROOT}/target}"
APP_BUNDLE_DEFAULT="${CARGO_TARGET_DIR_EFFECTIVE}/release/bundle/macos/MM3A Studio.app"

CHECK_ONLY=0
SKIP_BUILD=0
ALLOW_ADHOC=0
HARDENED_RUNTIME=0
SIGNING_IDENTITY="${APPLE_SIGNING_IDENTITY:-}"
TARGET_TRIPLE=""
APP_PATH=""

usage() {
  cat <<'EOF'
用法: scripts/macos-local-build.sh [选项]

选项:
  --check-only             仅核查 macOS 构建与个人免费签名证书状态
  --identity <name>        指定钥匙串签名身份（默认自动查找 "Apple Development:"）
  --adhoc                  无 Xcode Personal Team 证书时允许使用 ad-hoc 签名（会有 TCC 重置提示）
  --hardened-runtime       追加 --options runtime（默认关闭以避免本地调试误拦）
  --target <triple>        指定 Rust 目标三元组（如 aarch64-apple-darwin）
  --skip-build             跳过 tauri build，仅对已有 .app 执行重签与校验
  --app <path>             指定已有 .app 路径（配合 --skip-build）
  -h, --help               显示本帮助信息

示例（mac-yue 上直接运行）:
  scripts/macos-local-build.sh --check-only
  scripts/macos-local-build.sh
  scripts/macos-local-build.sh --adhoc
EOF
}

log_info() { printf '[INFO] %s\n' "$*"; }
log_warn() { printf '[WARN] %s\n' "$*" >&2; }
log_err()  { printf '[ERR ] %s\n' "$*" >&2; }

while [[ $# -gt 0 ]]; do
  case "$1" in
    --check-only) CHECK_ONLY=1; shift ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    --adhoc) ALLOW_ADHOC=1; shift ;;
    --hardened-runtime) HARDENED_RUNTIME=1; shift ;;
    --identity)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then
        log_err "--identity 缺少参数值"
        exit 2
      fi
      SIGNING_IDENTITY="$2"
      shift 2
      ;;
    --target)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then
        log_err "--target 缺少参数值"
        exit 2
      fi
      TARGET_TRIPLE="$2"
      shift 2
      ;;
    --app)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then
        log_err "--app 缺少参数值"
        exit 2
      fi
      APP_PATH="$2"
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

detect_personal_identity() {
  if [[ -n "${SIGNING_IDENTITY}" ]]; then
    return 0
  fi
  if ! command -v security >/dev/null 2>&1; then
    return 0
  fi
  local first_dev
  first_dev="$(security find-identity -v -p codesigning 2>/dev/null \
    | sed -nE 's/.*"((Apple Development|Mac Developer):[^"]+)".*/\1/p' \
    | head -n 1 || true)"
  if [[ -n "${first_dev}" ]]; then
    SIGNING_IDENTITY="${first_dev}"
  fi
}

check_macos_env() {
  if [[ "$(uname -s)" != "Darwin" ]]; then
    log_err "本脚本仅在 macOS 主机（如 mac-yue）上执行；当前系统为 $(uname -s)。"
    return 1
  fi

  local missing=0
  for cmd in xcodebuild codesign pnpm cargo rustup; do
    if command -v "${cmd}" >/dev/null 2>&1; then
      log_info "  [OK] ${cmd}: $(command -v "${cmd}")"
    else
      log_err "  [缺] 未找到 ${cmd}"
      missing=1
    fi
  done

  if [[ -f "${ENTITLEMENTS_PLIST}" ]]; then
    log_info "  [OK] Entitlements: ${ENTITLEMENTS_PLIST}"
  else
    log_err "  [缺] 找不到 ${ENTITLEMENTS_PLIST}"
    missing=1
  fi

  detect_personal_identity
  if [[ -n "${SIGNING_IDENTITY}" ]]; then
    log_info "  [OK] 个人开发签名身份: ${SIGNING_IDENTITY}"
  elif [[ "${ALLOW_ADHOC}" -eq 1 ]]; then
    SIGNING_IDENTITY="-"
    log_warn "  [提示] 未找到 Apple Development 证书，已显式启用 ad-hoc 签名 (-)"
    log_warn "         每次重编会改变 cdhash，macOS 隐私与安全性中的蓝牙/麦克风授权需重新确认。"
  else
    log_warn "  [提示] 未在钥匙串发现 'Apple Development:' 免费个人证书。"
    log_warn "         请在 Xcode -> Settings -> Accounts 登录普通免费 Apple ID，并为任一测试工程点击 Manage Certificates -> Apple Development。"
    log_warn "         若仅做临时自测，可显式传入 --adhoc 参数。"
    missing=1
  fi

  return "${missing}"
}

if [[ "${CHECK_ONLY}" -eq 1 ]]; then
  check_macos_env
  exit $?
fi

check_macos_env

if [[ "${SKIP_BUILD}" -eq 0 ]]; then
  log_info "构建 MM3A Studio macOS .app（跳过公证，适配免费 Personal Team）..."
  build_cmd=(pnpm --filter @mm3a/studio tauri build --bundles app)
  if [[ -n "${TARGET_TRIPLE}" ]]; then
    build_cmd+=(--target "${TARGET_TRIPLE}")
  fi
  # 清空公证相关环境变量，避免 Tauri 自动尝试 Developer ID 公证流程
  (
    cd "${REPO_ROOT}"
    unset APPLE_API_KEY APPLE_API_ISSUER APPLE_API_KEY_PATH APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID
    APPLE_SIGNING_IDENTITY="${SIGNING_IDENTITY}" "${build_cmd[@]}"
  )
fi

if [[ -z "${APP_PATH}" ]]; then
  if [[ -n "${TARGET_TRIPLE}" ]]; then
    APP_PATH="${CARGO_TARGET_DIR_EFFECTIVE}/${TARGET_TRIPLE}/release/bundle/macos/MM3A Studio.app"
  else
    APP_PATH="${APP_BUNDLE_DEFAULT}"
  fi
fi

if [[ ! -d "${APP_PATH}" ]]; then
  log_err "未找到构建产物: ${APP_PATH}"
  exit 1
fi

log_info "使用 ${ENTITLEMENTS_PLIST} 执行本地签名（禁用 App Sandbox，保留 USB/BLE/麦克风权限）..."
codesign_args=(
  --force
  --deep
  --sign "${SIGNING_IDENTITY}"
  --entitlements "${ENTITLEMENTS_PLIST}"
  --timestamp=none
)
if [[ "${HARDENED_RUNTIME}" -eq 1 ]]; then
  codesign_args+=(--options runtime)
fi
codesign "${codesign_args[@]}" "${APP_PATH}"

log_info "校验签名与 Entitlements..."
codesign --verify --deep --strict --verbose=2 "${APP_PATH}"
codesign -d --entitlements :- "${APP_PATH}" | grep -E 'app-sandbox|device\.bluetooth|device\.usb|network\.client|audio-input' || true

cat <<EOF

[INFO] macOS 本地构建与签名完成: ${APP_PATH}
[INFO] 如需从另一台 Mac/通过 AirDrop 复制后首次打开（无付费公证），请在本机执行：
       xattr -cr "${APP_PATH}"
       并在“系统设置 -> 隐私与安全性”点击“仍要打开”。
EOF
