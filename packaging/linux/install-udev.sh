#!/usr/bin/env bash
set -euo pipefail

# 规则唯一真相源：同目录 70-mm3a-studio.rules（前缀 < 73，早于 73-seat-late.rules 生效 TAG+="uaccess"）
if command -v readlink >/dev/null 2>&1; then
  SCRIPT_PATH="$(readlink -f -- "${BASH_SOURCE[0]}")"
  SCRIPT_DIR="$(dirname -- "${SCRIPT_PATH}")"
else
  SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
  SCRIPT_PATH="${SCRIPT_DIR}/$(basename -- "${BASH_SOURCE[0]}")"
fi

RULE_NAME="70-mm3a-studio.rules"
RULE_SRC="${SCRIPT_DIR}/${RULE_NAME}"
RULE_DST="/etc/udev/rules.d/${RULE_NAME}"
SYSTEM_RULE_DST="/usr/lib/udev/rules.d/${RULE_NAME}"
LEGACY_RULE_DST="/etc/udev/rules.d/99-mm3a-studio.rules"

ACTION=""
FORCE_CLI=0

usage() {
  cat <<EOF
用法: $(basename -- "${SCRIPT_PATH}") [选项]

为 MOONDROP MM3A (USB 35d8:012e) 安装、检查或卸载最小权限 udev 规则（MODE="0660", TAG+="uaccess"）。
规则源固定读取同目录的 ${RULE_NAME}。

选项:
  --install     安装规则到 ${RULE_DST} 并即时重载 udev（默认行为）
  --check       只读检查系统是否已安装有效规则（存在返回 0，缺失或无效返回 1）
  --uninstall   删除 ${RULE_DST} 并重载 udev 规则
  --cli         提权时强制使用 sudo（忽略图形会话下的 pkexec）
  -h, --help    显示本帮助信息
EOF
}

set_action() {
  local next="$1"
  if [[ -n "${ACTION}" && "${ACTION}" != "${next}" ]]; then
    echo "错误: 参数冲突，不能同时指定 --${ACTION} 与 --${next}" >&2
    exit 2
  fi
  ACTION="${next}"
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --install)
      set_action "install"
      ;;
    --check)
      set_action "check"
      ;;
    --uninstall)
      set_action "uninstall"
      ;;
    --cli)
      FORCE_CLI=1
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      echo "错误: 未知参数 '$1'（使用 --help 查看用法）" >&2
      exit 2
      ;;
  esac
  shift
done

ACTION="${ACTION:-install}"

check_rule_file() {
  local file="$1"
  [[ -f "${file}" ]] || return 1
  local active
  active="$(grep -Ev '^[[:space:]]*#' "${file}" || true)"
  grep -qi '35d8' <<<"${active}" &&
    grep -qi '012e' <<<"${active}" &&
    grep -q 'uaccess' <<<"${active}" &&
    ! grep -q '0666' <<<"${active}"
}

warn_legacy_rule() {
  if [[ -e "${LEGACY_RULE_DST}" ]]; then
    echo "提示: 检测到旧版规则 ${LEGACY_RULE_DST}（前缀 99 晚于 73-seat-late.rules，uaccess 不会生效），建议确认后手动移除。" >&2
  fi
}

reload_udev() {
  if ! command -v udevadm >/dev/null 2>&1; then
    echo "警告: 未找到 udevadm，无法自动重载规则；请手动执行重载或重新登录。" >&2
    return 0
  fi
  udevadm control --reload-rules
  udevadm trigger --subsystem-match=hidraw --subsystem-match=usb --action=change
  udevadm settle --timeout=3
}

reexec_elevated() {
  local action_flag="$1"
  local bash_bin
  bash_bin="$(command -v bash)"

  if [[ "${FORCE_CLI}" -eq 0 ]] && [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]] && command -v pkexec >/dev/null 2>&1; then
    exec pkexec "${bash_bin}" "${SCRIPT_PATH}" "${action_flag}"
  elif command -v sudo >/dev/null 2>&1; then
    exec sudo "${bash_bin}" "${SCRIPT_PATH}" "${action_flag}"
  else
    echo "错误: 需要管理员权限，但系统未找到可用的 pkexec 或 sudo。" >&2
    exit 1
  fi
}

do_check() {
  # /etc/udev/rules.d/ 同名文件会完全遮蔽 /usr/lib/udev/rules.d/，按 udevd 实际优先级检查。
  if [[ -e "${RULE_DST}" ]]; then
    if check_rule_file "${RULE_DST}"; then
      echo "已检测到有效 MM3A udev 规则: ${RULE_DST}"
      return 0
    fi
    echo "检测到 ${RULE_DST} 但缺少必需的 35d8 / 012e / uaccess 配置（或包含不安全的 0666）。" >&2
    return 1
  fi

  if [[ -e "${SYSTEM_RULE_DST}" ]]; then
    if check_rule_file "${SYSTEM_RULE_DST}"; then
      echo "已检测到发行包提供的有效 MM3A udev 规则: ${SYSTEM_RULE_DST}"
      return 0
    fi
    echo "检测到 ${SYSTEM_RULE_DST} 但缺少必需的 35d8 / 012e / uaccess 配置（或包含不安全的 0666）。" >&2
    return 1
  fi

  echo "未检测到 MM3A udev 规则（${RULE_DST} 或 ${SYSTEM_RULE_DST}）。" >&2
  return 1
}

do_install() {
  if [[ ! -f "${RULE_SRC}" ]]; then
    echo "错误: 未找到规则源文件 ${RULE_SRC}" >&2
    exit 1
  fi

  if ! check_rule_file "${RULE_SRC}"; then
    echo "错误: 规则源文件 ${RULE_SRC} 未通过安全校验（需包含 35d8、012e、uaccess 且禁止 0666）。" >&2
    exit 1
  fi

  warn_legacy_rule

  if [[ -f "${RULE_DST}" ]] && cmp -s "${RULE_SRC}" "${RULE_DST}"; then
    echo "MM3A udev 规则已安装且与当前版本一致: ${RULE_DST}"
    echo "无需重复安装；若仍无访问权限，请重新插拔 MM3A 的 USB-C 数据线。"
    return 0
  fi

  if [[ ! -e "${RULE_DST}" ]] && [[ -f "${SYSTEM_RULE_DST}" ]] && cmp -s "${RULE_SRC}" "${SYSTEM_RULE_DST}"; then
    echo "发行包已提供一致的 MM3A udev 规则: ${SYSTEM_RULE_DST}"
    echo "无需额外安装；若仍无访问权限，请重新插拔 MM3A 的 USB-C 数据线。"
    return 0
  fi

  if [[ "${EUID}" -ne 0 ]]; then
    reexec_elevated "--install"
  fi

  install -Dm644 "${RULE_SRC}" "${RULE_DST}"
  reload_udev

  echo "已完成: MM3A udev 规则已安装至 ${RULE_DST} 并完成重载。"
  echo "无需重启电脑，通常即刻生效；若应用仍提示无权限，请重新插拔 USB-C 数据线。"
}

do_uninstall() {
  if [[ ! -e "${RULE_DST}" ]]; then
    echo "未安装 ${RULE_DST}，无需卸载。"
    if [[ -f "${SYSTEM_RULE_DST}" ]]; then
      echo "提示: 系统仍存在发行包管理的 ${SYSTEM_RULE_DST}，请通过系统包管理器卸载。"
    fi
    return 0
  fi

  if [[ "${EUID}" -ne 0 ]]; then
    reexec_elevated "--uninstall"
  fi

  rm -f "${RULE_DST}"
  reload_udev

  echo "已完成: 已移除 ${RULE_DST} 并重载 udev 规则。"
}

case "${ACTION}" in
  check)
    do_check
    ;;
  install)
    do_install
    ;;
  uninstall)
    do_uninstall
    ;;
esac
