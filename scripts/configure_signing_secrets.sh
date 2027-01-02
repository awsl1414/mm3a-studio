#!/usr/bin/env bash
set -euo pipefail

# mm3a-studio 全端签名与发版 GitHub Secrets 一键交互式配置脚本
# 约束：
#   - 严禁向仓库或磁盘落盘任何明文密钥、私钥或证书副本
#   - 所有密码/Token 均经隐藏输入并通过 stdin 管道提交 `gh secret set`（不出现在进程 argv）
#   - 兼容 macOS 默认 bash 3.2+ 与 Linux bash 4/5+，支持 `--dry-run` 安全校验

REPO_OVERRIDE=""
DRY_RUN=0
SUBCOMMAND=""

# 缓存当前仓库已存在的 Secret 列表（每行 `<NAME>\t<UPDATED>`）
EXISTING_SECRETS_TABLE=""

usage() {
  cat <<'EOF'
用法: scripts/configure_signing_secrets.sh [全局选项] [子命令]

子命令（省略时进入交互式菜单）:
  status     查看全端 7 组签名与分发 Secrets 就绪矩阵
  updater    导入 Tauri 2 应用自升级 Minisign 私钥与口令（TAURI_SIGNING_PRIVATE_KEY*）
  macos      导入 macOS Developer ID 证书与公证凭据（API Key 优先 / Apple ID）
  ios        导入 iOS 正式签名证书、描述文件与导出配置
  windows    导入 Windows Authenticode .pfx 代码签名证书
  android    核验现有 Android Keystore Secrets 状态（可选重新导入）
  homebrew   导入 Homebrew Tap 自动同步令牌（HOMEBREW_TAP_TOKEN）

全局选项:
  --repo <owner/repo>  指定目标 GitHub 仓库（默认自动从 git origin 推导）
  --dry-run            仅做本地文件、格式与口令校验，不向 GitHub 写入任何 Secret
  -h, --help           显示本帮助信息

示例:
  scripts/configure_signing_secrets.sh status
  scripts/configure_signing_secrets.sh --dry-run macos
  scripts/configure_signing_secrets.sh --repo awsl1414/mm3a-studio homebrew
EOF
}

log_info() { printf '[INFO] %s\n' "$*"; }
log_ok()   { printf '[ OK ] %s\n' "$*"; }
log_warn() { printf '[WARN] %s\n' "$*" >&2; }
log_err()  { printf '[ERR ] %s\n' "$*" >&2; }

parse_args() {
  while [ "$#" -gt 0 ]; do
    case "$1" in
      --repo)
        if [ "$#" -lt 2 ] || [ -z "${2:-}" ]; then
          log_err "--repo 需要参数 <owner/repo>"
          exit 2
        fi
        REPO_OVERRIDE="$2"
        shift 2
        ;;
      --dry-run)
        DRY_RUN=1
        shift
        ;;
      -h|--help)
        usage
        exit 0
        ;;
      status|updater|macos|ios|windows|android|homebrew)
        if [ -n "${SUBCOMMAND}" ]; then
          log_err "不能同时指定多个子命令: ${SUBCOMMAND} 与 $1"
          exit 2
        fi
        SUBCOMMAND="$1"
        shift
        ;;
      *)
        log_err "未知参数或子命令: $1"
        usage >&2
        exit 2
        ;;
    esac
  done
}

expand_tilde() {
  local raw="$1"
  case "${raw}" in
    \~) printf '%s' "${HOME}" ;;
    \~/*) printf '%s/%s' "${HOME}" "${raw#\~/}" ;;
    *) printf '%s' "${raw}" ;;
  esac
}

require_cmd() {
  local cmd="$1"
  if ! command -v "${cmd}" >/dev/null 2>&1; then
    log_err "缺少必需命令: ${cmd}"
    exit 1
  fi
}

resolve_repo() {
  local candidate=""
  if [ -n "${REPO_OVERRIDE}" ]; then
    candidate="${REPO_OVERRIDE}"
  else
    local remote_url=""
    remote_url="$(git remote get-url origin 2>/dev/null || true)"
    if [ -n "${remote_url}" ]; then
      # 兼容 https://github.com/owner/repo(.git) 与 git@github.com:owner/repo(.git)
      candidate="$(printf '%s' "${remote_url}" | sed -E 's#^(https?://[^/]+/|ssh://git@[^/]+/|git@[^:]+:)##; s#\.git$##')"
    fi
    if [ -z "${candidate}" ]; then
      candidate="$(gh repo view --json nameWithOwner -q .nameWithOwner 2>/dev/null || true)"
    fi
  fi

  if ! grep -Eq '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$' <<< "${candidate}"; then
    log_err "无法解析有效的 GitHub 仓库标识（期望 <owner>/<repo>，请使用 --repo 显式指定）。"
    exit 1
  fi

  TARGET_REPO="${candidate}"
}

preflight_checks() {
  require_cmd gh
  require_cmd base64

  if ! gh auth status >/dev/null 2>&1; then
    log_err "gh CLI 未登录或凭据已失效，请先执行: gh auth login"
    exit 1
  fi

  resolve_repo
}

refresh_existing_secrets() {
  local err_file
  err_file="$(mktemp)"
  if ! EXISTING_SECRETS_TABLE="$(gh secret list -R "${TARGET_REPO}" 2>"${err_file}")"; then
    local err_msg
    err_msg="$(cat "${err_file}")"
    rm -f "${err_file}"
    log_err "读取 ${TARGET_REPO} 的 GitHub Secrets 列表失败（请确认仓库名正确、网络连通且当前账号具备 repo admin 权限）："
    if [ -n "${err_msg}" ]; then
      printf '%s\n' "${err_msg}" >&2
    fi
    exit 1
  fi
  rm -f "${err_file}"
}

secret_updated_at() {
  local target="$1"
  printf '%s\n' "${EXISTING_SECRETS_TABLE}" | awk -F'\t' -v k="${target}" '$1 == k { print $2; found=1; exit } END { if (!found) exit 1 }'
}

has_secret() {
  local target="$1"
  secret_updated_at "${target}" >/dev/null 2>&1
}

print_secret_row() {
  local name="$1"
  local updated=""
  if updated="$(secret_updated_at "${name}")"; then
    if [ -n "${updated}" ]; then
      printf '    [✓] %-30s (更新于 %s)\n' "${name}" "${updated}"
    else
      printf '    [✓] %-30s (已配置)\n' "${name}"
    fi
  else
    printf '    [ ] %-30s (缺失)\n' "${name}"
  fi
}

encode_file_base64() {
  local file_path="$1"
  base64 < "${file_path}" | tr -d '\r\n'
}

set_github_secret() {
  local name="$1"
  local value="$2"
  local byte_len
  byte_len="$(printf '%s' "${value}" | wc -c | tr -d ' ')"

  if [ "${byte_len}" -eq 0 ]; then
    log_err "拒绝写入空值 Secret: ${name}"
    return 1
  fi

  if [ "${DRY_RUN}" -eq 1 ]; then
    log_ok "[DRY-RUN] 将写入 Secret ${name} -> ${TARGET_REPO}（长度 ${byte_len} 字节，已脱敏）"
    return 0
  fi

  printf '%s' "${value}" | gh secret set "${name}" -R "${TARGET_REPO}"
  log_ok "已更新 Secret ${name} -> ${TARGET_REPO}（${byte_len} 字节）"
}

prompt_file_path() {
  local prompt_msg="$1"
  local out_var="$2"
  local input_path=""
  local resolved=""

  while true; do
    printf '%s: ' "${prompt_msg}"
    IFS= read -r input_path
    input_path="$(printf '%s' "${input_path}" | sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//; s/^"(.*)"$/\1/; s/^'\''(.*)'\''$/\1/')"
    if [ -z "${input_path}" ]; then
      log_warn "路径不能为空，请重新输入。"
      continue
    fi
    resolved="$(expand_tilde "${input_path}")"
    if [ ! -f "${resolved}" ] || [ ! -r "${resolved}" ] || [ ! -s "${resolved}" ]; then
      log_warn "文件不存在、不可读或为空: ${resolved}"
      continue
    fi
    printf -v "${out_var}" '%s' "${resolved}"
    return 0
  done
}

prompt_hidden_value() {
  local prompt_msg="$1"
  local allow_empty="$2"
  local out_var="$3"
  local value=""

  while true; do
    printf '%s: ' "${prompt_msg}"
    IFS= read -r -s value
    printf '\n'
    if [ -z "${value}" ] && [ "${allow_empty}" != "allow_empty" ]; then
      log_warn "输入不能为空，请重新输入。"
      continue
    fi
    printf -v "${out_var}" '%s' "${value}"
    return 0
  done
}

prompt_plain_value() {
  local prompt_msg="$1"
  local default_val="$2"
  local out_var="$3"
  local value=""

  while true; do
    if [ -n "${default_val}" ]; then
      printf '%s [%s]: ' "${prompt_msg}" "${default_val}"
    else
      printf '%s: ' "${prompt_msg}"
    fi
    IFS= read -r value
    value="$(printf '%s' "${value}" | sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//')"
    if [ -z "${value}" ] && [ -n "${default_val}" ]; then
      value="${default_val}"
    fi
    if [ -z "${value}" ]; then
      log_warn "输入不能为空，请重新输入。"
      continue
    fi
    printf -v "${out_var}" '%s' "${value}"
    return 0
  done
}

inspect_pkcs12_cn() {
  local p12_path="$1"
  local p12_pass="$2"
  if ! command -v openssl >/dev/null 2>&1; then
    return 1
  fi

  local cert_pem=""
  # OpenSSL 3 对 macOS 钥匙串导出的旧 RC2/3DES .p12 可能需要 -legacy 参数，仅在常规解析失败时回退
  if ! cert_pem="$(P12_PASS="${p12_pass}" openssl pkcs12 -in "${p12_path}" -nokeys -clcerts -passin env:P12_PASS 2>/dev/null)"; then
    if ! cert_pem="$(P12_PASS="${p12_pass}" openssl pkcs12 -legacy -in "${p12_path}" -nokeys -clcerts -passin env:P12_PASS 2>/dev/null)"; then
      return 2
    fi
  fi

  local subject=""
  subject="$(printf '%s\n' "${cert_pem}" | openssl x509 -noout -subject -nameopt RFC2253 2>/dev/null || true)"
  if [ -z "${subject}" ]; then
    return 1
  fi

  printf '%s\n' "${subject}" | sed -nE 's/^subject=.*CN=([^,]+).*$/\1/p' | head -n 1
}

inspect_mobileprovision_team_id() {
  local profile_path="$1"
  if ! command -v python3 >/dev/null 2>&1; then
    return 1
  fi

  local plist_xml=""
  if command -v security >/dev/null 2>&1; then
    plist_xml="$(security cms -D -i "${profile_path}" 2>/dev/null || true)"
  elif command -v openssl >/dev/null 2>&1; then
    plist_xml="$(openssl smime -inform DER -verify -noverify -in "${profile_path}" 2>/dev/null || true)"
  fi

  if [ -z "${plist_xml}" ]; then
    return 1
  fi

  printf '%s' "${plist_xml}" | python3 -c '
import plistlib, sys
data = plistlib.loads(sys.stdin.buffer.read())
teams = data.get("TeamIdentifier") or []
name = data.get("Name") or ""
team = teams[0] if teams else ""
print(f"{team}\t{name}")
' 2>/dev/null || true
}

cmd_status() {
  refresh_existing_secrets

  printf '\n======================================================================\n'
  printf '  MM3A Studio 全端签名与分发 GitHub Secrets 就绪矩阵\n'
  printf '  目标仓库: %s\n' "${TARGET_REPO}"
  printf '======================================================================\n\n'

  # 1. Sigstore / SLSA
  printf '1. GitHub Sigstore / SLSA 构建证明（全端 12 产物含 SHA256SUMS.txt）\n'
  printf '   状态: [自动就绪] 基于 OIDC id-token 零密钥自动签发（无需配置 Secret）\n\n'

  # 2. Android
  local android_cnt=0
  for s in ANDROID_KEYSTORE_BASE64 ANDROID_KEYSTORE_PASSWORD ANDROID_KEY_ALIAS ANDROID_KEY_PASSWORD; do
    if has_secret "${s}"; then android_cnt=$((android_cnt + 1)); fi
  done
  printf '2. Android 正式签名（arm64-v8a APK + 16 KB 页对齐 + v2/v3）\n'
  if [ "${android_cnt}" -eq 4 ]; then
    printf '   状态: [已就绪] (4/4)\n'
  elif [ "${android_cnt}" -gt 0 ]; then
    printf '   状态: [部分配置] (%d/4，发布时将阻断并报错)\n' "${android_cnt}"
  else
    printf '   状态: [未配置] (0/4)\n'
  fi
  for s in ANDROID_KEYSTORE_BASE64 ANDROID_KEYSTORE_PASSWORD ANDROID_KEY_ALIAS ANDROID_KEY_PASSWORD; do
    print_secret_row "${s}"
  done
  printf '\n'

  # 3. macOS
  local mac_sign_cnt=0 mac_api_cnt=0 mac_id_cnt=0
  for s in APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY; do
    if has_secret "${s}"; then mac_sign_cnt=$((mac_sign_cnt + 1)); fi
  done
  for s in APPLE_API_ISSUER APPLE_API_KEY APPLE_API_KEY_BASE64; do
    if has_secret "${s}"; then mac_api_cnt=$((mac_api_cnt + 1)); fi
  done
  for s in APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID; do
    if has_secret "${s}"; then mac_id_cnt=$((mac_id_cnt + 1)); fi
  done
  printf '3. macOS 签名与公证（Apple Silicon DMG + mm3a-cli/mm3a-daemon）\n'
  if [ "${mac_sign_cnt}" -eq 3 ] && [ "${mac_api_cnt}" -eq 3 ]; then
    printf '   状态: [已就绪 - Developer ID 签名 + App Store Connect API Key 公证]\n'
  elif [ "${mac_sign_cnt}" -eq 3 ] && [ "${mac_id_cnt}" -eq 3 ]; then
    printf '   状态: [已就绪 - Developer ID 签名 + Apple ID 公证]\n'
  elif [ "${mac_sign_cnt}" -gt 0 ] || [ "${mac_api_cnt}" -gt 0 ] || [ "${mac_id_cnt}" -gt 0 ]; then
    printf '   状态: [部分配置]（签名 %d/3，API Key 公证 %d/3，Apple ID 公证 %d/3）\n' "${mac_sign_cnt}" "${mac_api_cnt}" "${mac_id_cnt}"
  else
    printf '   状态: [未配置]（当前流水线自动回退 Ad-hoc 签名）\n'
  fi
  printf '   -- 签名证书（必需 3 项）:\n'
  for s in APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY; do
    print_secret_row "${s}"
  done
  printf '   -- 公证方式 A（推荐，App Store Connect API Key）:\n'
  for s in APPLE_API_ISSUER APPLE_API_KEY APPLE_API_KEY_BASE64; do
    print_secret_row "${s}"
  done
  printf '   -- 公证方式 B（Apple ID + App 专用密码，与方式 A 二选一）:\n'
  for s in APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID; do
    print_secret_row "${s}"
  done
  printf '\n'

  # 4. iOS
  local ios_cnt=0
  for s in IOS_CERTIFICATE_BASE64 IOS_CERTIFICATE_PASSWORD IOS_PROVISION_PROFILE_BASE64 IOS_TEAM_ID; do
    if has_secret "${s}"; then ios_cnt=$((ios_cnt + 1)); fi
  done
  printf '4. iOS 正式签名（xcodebuild archive + -exportArchive 正式 IPA）\n'
  if [ "${ios_cnt}" -eq 4 ]; then
    printf '   状态: [已就绪] (4/4 必需项齐备)\n'
  elif [ "${ios_cnt}" -gt 0 ]; then
    printf '   状态: [部分配置] (%d/4 必需项，未齐备前自动回退无签 IPA)\n' "${ios_cnt}"
  else
    printf '   状态: [未配置]（当前流水线自动产出无签侧载 IPA）\n'
  fi
  for s in IOS_CERTIFICATE_BASE64 IOS_CERTIFICATE_PASSWORD IOS_PROVISION_PROFILE_BASE64 IOS_TEAM_ID IOS_EXPORT_METHOD; do
    print_secret_row "${s}"
  done
  printf '    (注: IOS_EXPORT_METHOD 为可选项，默认 release-testing)\n\n'

  # 5. Windows
  local win_cnt=0
  for s in WINDOWS_CERTIFICATE_BASE64 WINDOWS_CERTIFICATE_PASSWORD; do
    if has_secret "${s}"; then win_cnt=$((win_cnt + 1)); fi
  done
  printf '5. Windows Authenticode 签名（MSI/NSIS 安装包 + mm3a-cli/mm3a-daemon）\n'
  if [ "${win_cnt}" -eq 2 ]; then
    printf '   状态: [已就绪] (2/2)\n'
  elif [ "${win_cnt}" -gt 0 ]; then
    printf '   状态: [部分配置] (%d/2)\n' "${win_cnt}"
  else
    printf '   状态: [未配置]（当前流水线优雅跳过签名，产出无签安装包与 ZIP）\n'
  fi
  for s in WINDOWS_CERTIFICATE_BASE64 WINDOWS_CERTIFICATE_PASSWORD; do
    print_secret_row "${s}"
  done
  printf '\n'

  # 6. Homebrew Tap
  printf '6. Homebrew Tap 自动同步（awsl1414/homebrew-tap）\n'
  if has_secret "HOMEBREW_TAP_TOKEN"; then
    printf '   状态: [已就绪] (1/1)\n'
  else
    printf '   状态: [未配置]（发版时仍会生成 homebrew-tap 制品供手工同步）\n'
  fi
  print_secret_row "HOMEBREW_TAP_TOKEN"
  printf '\n'

  # 7. Tauri 2 Updater Minisign
  local updater_cnt=0
  for s in TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD; do
    if has_secret "${s}"; then updater_cnt=$((updater_cnt + 1)); fi
  done
  printf '7. Tauri 2 应用自升级签名（Ed25519 Minisign / latest.json + .sig）\n'
  if has_secret "TAURI_SIGNING_PRIVATE_KEY"; then
    if has_secret "TAURI_SIGNING_PRIVATE_KEY_PASSWORD"; then
      printf '   状态: [已就绪] (2/2：私钥与口令齐备，发版自动签发 latest.json)\n'
    else
      printf '   状态: [已就绪 - 无口令私钥] (1/2：已配置私钥，若私钥设置了口令请补全 PASSWORD)\n'
    fi
  else
    printf '   状态: [未配置] (0/2：发版自动禁用 updater 制品，应用内回退发布页手动下载)\n'
  fi
  for s in TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD; do
    print_secret_row "${s}"
  done
  printf '\n'
}

cmd_updater() {
  printf '\n--- 配置 Tauri 2 应用自升级 Minisign 私钥 Secrets (%s) ---\n' "${TARGET_REPO}"
  printf '说明: 公钥已内嵌于 apps/studio/src-tauri/tauri.conf.json；此处仅上传离线生成的 Ed25519 私钥与口令。\n'

  local default_key="${HOME}/.tauri/mm3a-studio.key"
  local key_path="" key_pass="" key_content=""

  if [ -f "${default_key}" ]; then
    log_info "检测到本机默认私钥文件: ${default_key}"
  fi
  prompt_file_path "请输入 Tauri Minisign 私钥路径（如 ~/.tauri/mm3a-studio.key）" key_path

  if ! grep -Eq '^(untrusted comment:|dW50cnVzdGVkIGNvbW1lbnQ6)' "${key_path}"; then
    log_err "文件 ${key_path} 未检测到合法的 Minisign 私钥头（期望 untrusted comment: 或其 Base64 编码），已拒绝上传。"
    exit 1
  fi

  key_content="$(cat "${key_path}")"
  prompt_hidden_value "请输入 TAURI_SIGNING_PRIVATE_KEY_PASSWORD（无口令私钥可直接回车跳过）" "allow_empty" key_pass

  set_github_secret "TAURI_SIGNING_PRIVATE_KEY" "${key_content}"
  if [ -n "${key_pass}" ]; then
    set_github_secret "TAURI_SIGNING_PRIVATE_KEY_PASSWORD" "${key_pass}"
  else
    log_info "未输入私钥口令，已跳过写入 TAURI_SIGNING_PRIVATE_KEY_PASSWORD。"
  fi
}

cmd_macos() {
  printf '\n--- 配置 macOS Developer ID 签名与公证 Secrets (%s) ---\n' "${TARGET_REPO}"
  local p12_path="" p12_pass="" suggested_cn="" signing_identity="" p12_b64=""

  prompt_file_path "请输入 Developer ID Application 证书路径 (.p12)" p12_path
  prompt_hidden_value "请输入 .p12 证书导入密码（不回显）" "" p12_pass

  local cn_rc=0
  suggested_cn="$(inspect_pkcs12_cn "${p12_path}" "${p12_pass}")" || cn_rc=$?
  if [ "${cn_rc}" -eq 2 ]; then
    log_err "openssl 无法使用所输入的密码解密 ${p12_path}，请核对密码或证书格式后重试。"
    exit 1
  elif [ -n "${suggested_cn}" ]; then
    log_ok "检测到证书 CN: ${suggested_cn}"
  else
    log_warn "未能自动提取证书 CN（不影响导入，请手工填写完整签名身份）。"
  fi

  prompt_plain_value "请输入 APPLE_SIGNING_IDENTITY（如 Developer ID Application: Name (TEAMID)）" "${suggested_cn}" signing_identity
  p12_b64="$(encode_file_base64 "${p12_path}")"

  printf '\n请选择 macOS 公证凭据方式:\n'
  printf '  1) App Store Connect API Key（推荐：APPLE_API_ISSUER + APPLE_API_KEY + APPLE_API_KEY_BASE64）\n'
  printf '  2) Apple ID + App 专用密码（APPLE_ID + APPLE_PASSWORD + APPLE_TEAM_ID）\n'
  printf '  3) 暂跳过公证（仅导入签名证书）\n'

  local notary_choice=""
  prompt_plain_value "请选择 [1/2/3]" "1" notary_choice

  local api_issuer="" api_key="" api_p8_path="" api_p8_b64=""
  local apple_id="" apple_pass="" apple_team=""

  case "${notary_choice}" in
    1)
      prompt_plain_value "请输入 APPLE_API_ISSUER（Issuer ID UUID）" "" api_issuer
      prompt_plain_value "请输入 APPLE_API_KEY（10 位 Key ID）" "" api_key
      prompt_file_path "请输入 App Store Connect 私钥文件路径 (AuthKey_XXXXXX.p8)" api_p8_path
      if ! grep -q 'BEGIN PRIVATE KEY' "${api_p8_path}"; then
        log_err "文件 ${api_p8_path} 未包含 'BEGIN PRIVATE KEY' PEM 头，已拒绝上传。"
        exit 1
      fi
      api_p8_b64="$(encode_file_base64 "${api_p8_path}")"
      ;;
    2)
      prompt_plain_value "请输入 APPLE_ID（Apple Developer 邮箱）" "" apple_id
      prompt_hidden_value "请输入 APPLE_PASSWORD（App 专用密码，不回显）" "" apple_pass
      prompt_plain_value "请输入 APPLE_TEAM_ID（10 位 Team ID）" "" apple_team
      ;;
    3)
      log_info "已选择仅导入签名证书，跳过公证 Secrets。"
      ;;
    *)
      log_err "无效选项: ${notary_choice}"
      exit 2
      ;;
  esac

  set_github_secret "APPLE_CERTIFICATE" "${p12_b64}"
  set_github_secret "APPLE_CERTIFICATE_PASSWORD" "${p12_pass}"
  set_github_secret "APPLE_SIGNING_IDENTITY" "${signing_identity}"

  if [ "${notary_choice}" = "1" ]; then
    set_github_secret "APPLE_API_ISSUER" "${api_issuer}"
    set_github_secret "APPLE_API_KEY" "${api_key}"
    set_github_secret "APPLE_API_KEY_BASE64" "${api_p8_b64}"
  elif [ "${notary_choice}" = "2" ]; then
    set_github_secret "APPLE_ID" "${apple_id}"
    set_github_secret "APPLE_PASSWORD" "${apple_pass}"
    set_github_secret "APPLE_TEAM_ID" "${apple_team}"
  fi
}

cmd_ios() {
  printf '\n--- 配置 iOS 正式签名 Secrets (%s) ---\n' "${TARGET_REPO}"
  local p12_path="" p12_pass="" profile_path="" p12_b64="" profile_b64=""
  local suggested_team="" profile_meta="" profile_name="" team_id="" export_method=""

  prompt_file_path "请输入 iOS Distribution/Development 证书路径 (.p12)" p12_path
  prompt_hidden_value "请输入 iOS .p12 证书密码（不回显）" "" p12_pass

  local cn_rc=0
  local ios_cn=""
  ios_cn="$(inspect_pkcs12_cn "${p12_path}" "${p12_pass}")" || cn_rc=$?
  if [ "${cn_rc}" -eq 2 ]; then
    log_err "openssl 无法使用所输入的密码解密 ${p12_path}，请核对密码后重试。"
    exit 1
  elif [ -n "${ios_cn}" ]; then
    log_ok "检测到 iOS 证书 CN: ${ios_cn}"
  fi

  prompt_file_path "请输入描述文件路径 (.mobileprovision)" profile_path
  profile_meta="$(inspect_mobileprovision_team_id "${profile_path}" || true)"
  if [ -n "${profile_meta}" ]; then
    suggested_team="$(printf '%s' "${profile_meta}" | awk -F'\t' '{print $1}')"
    profile_name="$(printf '%s' "${profile_meta}" | awk -F'\t' '{print $2}')"
    if [ -n "${profile_name}" ]; then
      log_ok "检测到描述文件名称: ${profile_name}（Team ID: ${suggested_team:-未知}）"
    fi
  fi

  prompt_plain_value "请输入 IOS_TEAM_ID（10 位 Apple Team ID）" "${suggested_team}" team_id
  if ! grep -Eq '^[A-Z0-9]{10}$' <<< "${team_id}"; then
    log_warn "IOS_TEAM_ID (${team_id}) 不是标准 10 位大写字母/数字格式，请确认无误。"
  fi

  printf '可选 IOS_EXPORT_METHOD（Xcode 15.3+ 推荐值）:\n'
  printf '  - release-testing   (默认，取代已弃用的 ad-hoc)\n'
  printf '  - app-store-connect (取代已弃用的 app-store)\n'
  printf '  - debugging         (取代已弃用的 development)\n'
  printf '  - enterprise\n'
  prompt_plain_value "请输入 IOS_EXPORT_METHOD" "release-testing" export_method
  case "${export_method}" in
    release-testing|app-store-connect|debugging|enterprise) ;;
    *)
      log_err "不支持的 IOS_EXPORT_METHOD: ${export_method}"
      exit 2
      ;;
  esac

  p12_b64="$(encode_file_base64 "${p12_path}")"
  profile_b64="$(encode_file_base64 "${profile_path}")"

  set_github_secret "IOS_CERTIFICATE_BASE64" "${p12_b64}"
  set_github_secret "IOS_CERTIFICATE_PASSWORD" "${p12_pass}"
  set_github_secret "IOS_PROVISION_PROFILE_BASE64" "${profile_b64}"
  set_github_secret "IOS_TEAM_ID" "${team_id}"
  set_github_secret "IOS_EXPORT_METHOD" "${export_method}"
}

cmd_windows() {
  printf '\n--- 配置 Windows Authenticode 代码签名 Secrets (%s) ---\n' "${TARGET_REPO}"
  local pfx_path="" pfx_pass="" pfx_b64="" pfx_cn="" cn_rc=0

  prompt_file_path "请输入 Windows 代码签名证书路径 (.pfx / .p12)" pfx_path
  prompt_hidden_value "请输入 .pfx 证书密码（不回显）" "" pfx_pass

  pfx_cn="$(inspect_pkcs12_cn "${pfx_path}" "${pfx_pass}")" || cn_rc=$?
  if [ "${cn_rc}" -eq 2 ]; then
    log_err "openssl 无法使用所输入的密码解密 ${pfx_path}，请核对密码后重试。"
    exit 1
  elif [ -n "${pfx_cn}" ]; then
    log_ok "检测到 Windows 证书 CN: ${pfx_cn}"
  fi

  pfx_b64="$(encode_file_base64 "${pfx_path}")"

  set_github_secret "WINDOWS_CERTIFICATE_BASE64" "${pfx_b64}"
  set_github_secret "WINDOWS_CERTIFICATE_PASSWORD" "${pfx_pass}"
}

cmd_android() {
  refresh_existing_secrets
  printf '\n--- 核验 / 配置 Android Release Keystore Secrets (%s) ---\n' "${TARGET_REPO}"
  for s in ANDROID_KEYSTORE_BASE64 ANDROID_KEYSTORE_PASSWORD ANDROID_KEY_ALIAS ANDROID_KEY_PASSWORD; do
    print_secret_row "${s}"
  done

  printf '\n是否需要重新导入并覆盖以上 4 项 Android Secrets？[y/N]: '
  local confirm=""
  IFS= read -r confirm
  case "${confirm}" in
    y|Y|yes|YES) ;;
    *)
      log_info "已保持现有 Android Keystore Secrets 不变。"
      return 0
      ;;
  esac

  local ks_path="" ks_pass="" key_alias="" key_pass="" ks_b64=""
  prompt_file_path "请输入 Android Keystore 路径 (.jks / .p12 / .keystore)" ks_path
  prompt_hidden_value "请输入 ANDROID_KEYSTORE_PASSWORD（不回显）" "" ks_pass
  prompt_plain_value "请输入 ANDROID_KEY_ALIAS" "" key_alias
  prompt_hidden_value "请输入 ANDROID_KEY_PASSWORD（PKCS12 若与 Keystore 密码一致可直接回车）" "allow_empty" key_pass
  if [ -z "${key_pass}" ]; then
    key_pass="${ks_pass}"
  fi

  if command -v keytool >/dev/null 2>&1; then
    if ! KS_PASS="${ks_pass}" keytool -list -keystore "${ks_path}" -alias "${key_alias}" -storepass:env KS_PASS >/dev/null 2>&1; then
      log_err "keytool 校验失败：无法用所给密码在 ${ks_path} 中找到别名 ${key_alias}。"
      exit 1
    fi
    log_ok "keytool 校验通过：别名 ${key_alias} 有效。"
  fi

  ks_b64="$(encode_file_base64 "${ks_path}")"
  set_github_secret "ANDROID_KEYSTORE_BASE64" "${ks_b64}"
  set_github_secret "ANDROID_KEYSTORE_PASSWORD" "${ks_pass}"
  set_github_secret "ANDROID_KEY_ALIAS" "${key_alias}"
  set_github_secret "ANDROID_KEY_PASSWORD" "${key_pass}"
}

cmd_homebrew() {
  printf '\n--- 配置 Homebrew Tap 自动同步令牌 (%s) ---\n' "${TARGET_REPO}"
  printf '说明: 请在 GitHub 生成 Fine-grained PAT，仅授予 awsl1414/homebrew-tap 的 Contents: Read and write 权限。\n'
  local tap_token=""
  prompt_hidden_value "请输入 HOMEBREW_TAP_TOKEN（不回显）" "" tap_token
  set_github_secret "HOMEBREW_TAP_TOKEN" "${tap_token}"
}

interactive_menu() {
  while true; do
    printf '\n======================================================================\n'
    printf '  MM3A Studio 全端签名 Secrets 配置向导 (%s%s)\n' "${TARGET_REPO}" "$([ "${DRY_RUN}" -eq 1 ] && printf ' | DRY-RUN' || true)"
    printf '======================================================================\n'
    printf '  1) status   — 查看 7 组签名 Secrets 就绪矩阵\n'
    printf '  2) updater  — 导入 Tauri 2 应用自升级 Minisign 私钥与口令\n'
    printf '  3) macos    — 导入 macOS Developer ID 证书与公证凭据\n'
    printf '  4) ios      — 导入 iOS 正式签名证书与描述文件\n'
    printf '  5) windows  — 导入 Windows Authenticode .pfx 证书\n'
    printf '  6) android  — 核验或重导 Android Keystore Secrets\n'
    printf '  7) homebrew — 导入 HOMEBREW_TAP_TOKEN\n'
    printf '  q) 退出\n'
    printf '请选择 [1-7/q]: '

    local choice=""
    if ! IFS= read -r choice; then
      printf '\n'
      break
    fi

    case "${choice}" in
      1|status)   cmd_status ;;
      2|updater)  cmd_updater ;;
      3|macos)    cmd_macos ;;
      4|ios)      cmd_ios ;;
      5|windows)  cmd_windows ;;
      6|android)  cmd_android ;;
      7|homebrew) cmd_homebrew ;;
      q|Q|quit|exit) break ;;
      *) log_warn "无效选择: ${choice}" ;;
    esac
  done
}

main() {
  parse_args "$@"
  preflight_checks

  case "${SUBCOMMAND}" in
    status)   cmd_status ;;
    updater)  cmd_updater ;;
    macos)    cmd_macos ;;
    ios)      cmd_ios ;;
    windows)  cmd_windows ;;
    android)  cmd_android ;;
    homebrew) cmd_homebrew ;;
    "")       interactive_menu ;;
  esac
}

main "$@"
