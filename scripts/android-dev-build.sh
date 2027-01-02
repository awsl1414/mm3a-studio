#!/usr/bin/env bash
set -euo pipefail

# MM3A Studio Android 一键交叉构建与无线 adb install -r 安装脚本
# 适用场景：本地 Linux/macOS 主机检测 NDK/SDK/JDK/Rust 环境、合并 USB OTG 桥接文件、
#           构建 debug/release APK，并通过 USB 或无线 ADB（Android 11+ 配对/连接）安装。

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
STUDIO_DIR="${REPO_ROOT}/apps/studio"
ANDROID_GEN_DIR="${STUDIO_DIR}/src-tauri/gen/android"
PACKAGING_ANDROID_DIR="${REPO_ROOT}/packaging/android"
APP_ID="com.mm3a.studio"
MAIN_ACTIVITY="${APP_ID}/.MainActivity"

CHECK_ONLY=0
DO_INIT=0
BUILD_ONLY=0
RELEASE=0
DO_LAUNCH=0
TARGET_SHORT="aarch64"
WIRELESS_ADDR=""
PAIR_ADDR=""
PAIR_CODE=""
DEVICE_SERIAL=""
APK_PATH_OVERRIDE=""

usage() {
  cat <<'EOF'
用法: scripts/android-dev-build.sh [选项]

选项:
  --check-only             仅核查 ANDROID_HOME / NDK / JDK / Rust / adb 环境并退出
  --init                   初始化 Tauri Android 工程并同步 USB/Kotlin 桥接资源
  --build-only             仅构建 APK，不执行 adb install
  --release                构建 release APK（默认构建 debug APK）
  --target <arch>          Rust 目标架构：aarch64 | armv7 | x86_64（默认 aarch64）
  --wireless <ip:port>     连接无线调试设备（执行 adb connect <ip:port>）
  --pair <ip:port> <code>  先执行 Android 11+ 无线调试配对（adb pair）
  --device <serial>        指定目标 adb 设备序列号（含无线 ip:port）
  --apk <path>             跳过构建，直接安装指定 APK
  --launch                 安装完成后启动 MainActivity
  -h, --help               显示本帮助信息

示例:
  scripts/android-dev-build.sh --check-only
  scripts/android-dev-build.sh --wireless 192.168.1.50:5555 --launch
  scripts/android-dev-build.sh --pair 192.168.1.50:37123 123456 --wireless 192.168.1.50:41234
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
    --release) RELEASE=1; shift ;;
    --launch) DO_LAUNCH=1; shift ;;
    --target)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then log_err "--target 缺少参数值"; exit 2; fi
      TARGET_SHORT="$2"
      shift 2
      ;;
    --wireless)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then log_err "--wireless 缺少参数值"; exit 2; fi
      WIRELESS_ADDR="$2"
      shift 2
      ;;
    --pair)
      if [[ $# -lt 3 || -z "${2:-}" || -z "${3:-}" ]]; then log_err "--pair 需要 <ip:port> <6位配对码> 两个参数"; exit 2; fi
      PAIR_ADDR="$2"
      PAIR_CODE="$3"
      shift 3
      ;;
    --device)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then log_err "--device 缺少参数值"; exit 2; fi
      DEVICE_SERIAL="$2"
      shift 2
      ;;
    --apk)
      if [[ $# -lt 2 || -z "${2:-}" ]]; then log_err "--apk 缺少参数值"; exit 2; fi
      APK_PATH_OVERRIDE="$2"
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

case "${TARGET_SHORT}" in
  aarch64) RUST_TARGET="aarch64-linux-android"; ABI_DIR="arm64-v8a" ;;
  armv7)   RUST_TARGET="armv7-linux-androideabi"; ABI_DIR="armeabi-v7a" ;;
  x86_64)  RUST_TARGET="x86_64-linux-android"; ABI_DIR="x86_64" ;;
  *)
    log_err "不支持的架构 '${TARGET_SHORT}'（可选：aarch64 | armv7 | x86_64）"
    exit 2
    ;;
esac

detect_env() {
  if [[ -z "${ANDROID_HOME:-}" ]]; then
    if [[ -n "${ANDROID_SDK_ROOT:-}" ]]; then
      ANDROID_HOME="${ANDROID_SDK_ROOT}"
    elif [[ -d "/opt/android-sdk" ]]; then
      ANDROID_HOME="/opt/android-sdk"
    elif [[ -d "${HOME}/Android/Sdk" ]]; then
      ANDROID_HOME="${HOME}/Android/Sdk"
    elif [[ -d "${HOME}/Library/Android/sdk" ]]; then
      ANDROID_HOME="${HOME}/Library/Android/sdk"
    fi
  fi
  export ANDROID_HOME="${ANDROID_HOME:-}"
  export ANDROID_SDK_ROOT="${ANDROID_HOME}"

  if [[ -z "${NDK_HOME:-}" ]]; then
    if [[ -n "${ANDROID_NDK_HOME:-}" && -d "${ANDROID_NDK_HOME}" ]]; then
      NDK_HOME="${ANDROID_NDK_HOME}"
    elif [[ -d "/opt/android-ndk" ]]; then
      NDK_HOME="/opt/android-ndk"
    elif [[ -n "${ANDROID_HOME}" && -d "${ANDROID_HOME}/ndk" ]]; then
      local latest_ndk
      latest_ndk="$(find "${ANDROID_HOME}/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1 || true)"
      if [[ -n "${latest_ndk}" ]]; then
        NDK_HOME="${latest_ndk}"
      fi
    fi
  fi
  export NDK_HOME="${NDK_HOME:-}"
  export ANDROID_NDK_HOME="${NDK_HOME}"

  if [[ -z "${JAVA_HOME:-}" ]]; then
    if [[ -x "/usr/libexec/java_home" ]]; then
      JAVA_HOME="$(/usr/libexec/java_home -v 21 2>/dev/null || /usr/libexec/java_home -v 17 2>/dev/null || /usr/libexec/java_home 2>/dev/null || true)"
    fi
  fi
  if [[ -z "${JAVA_HOME:-}" ]]; then
    local candidate
    for candidate in /usr/lib/jvm/java-21-openjdk /usr/lib/jvm/java-17-openjdk /usr/lib/jvm/default; do
      if [[ -d "${candidate}" && -x "${candidate}/bin/java" ]]; then
        JAVA_HOME="${candidate}"
        break
      fi
    done
  fi
  if [[ -n "${JAVA_HOME:-}" ]]; then
    export JAVA_HOME
    export PATH="${JAVA_HOME}/bin:${PATH}"
  fi
  if [[ -n "${ANDROID_HOME}" && -d "${ANDROID_HOME}/platform-tools" ]]; then
    export PATH="${ANDROID_HOME}/platform-tools:${PATH}"
  fi
}

check_environment() {
  local missing=0

  log_info "核查 Android 交叉编译环境..."
  log_info "  ANDROID_HOME = ${ANDROID_HOME:-<未设置>}"
  log_info "  NDK_HOME     = ${NDK_HOME:-<未设置>}"
  log_info "  JAVA_HOME    = ${JAVA_HOME:-<未设置>}"
  log_info "  RUST_TARGET  = ${RUST_TARGET}"

  if [[ -z "${ANDROID_HOME}" || ! -d "${ANDROID_HOME}" ]]; then
    log_err "未找到 Android SDK 目录（ANDROID_HOME）"
    missing=1
  else
    if [[ -x "${ANDROID_HOME}/platform-tools/adb" ]]; then
      log_info "  [OK] adb: ${ANDROID_HOME}/platform-tools/adb"
    else
      log_err "  [缺] platform-tools/adb 不存在"
      missing=1
    fi
    if compgen -G "${ANDROID_HOME}/build-tools/*" >/dev/null; then
      log_info "  [OK] build-tools: $(find "${ANDROID_HOME}/build-tools" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1)"
    else
      log_err "  [缺] ${ANDROID_HOME}/build-tools 未安装（Gradle/AGP 打包必需）"
      missing=1
    fi
    if compgen -G "${ANDROID_HOME}/platforms/android-*" >/dev/null; then
      log_info "  [OK] platforms: $(find "${ANDROID_HOME}/platforms" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1)"
    else
      log_err "  [缺] ${ANDROID_HOME}/platforms 未安装（建议 android-35 或 android-36）"
      missing=1
    fi
    if [[ ! -d "${ANDROID_HOME}/cmdline-tools" ]]; then
      log_warn "  [提示] ${ANDROID_HOME}/cmdline-tools 未安装（可用 Android Studio 或 sdkmanager 补齐 SDK 组件）"
    fi
  fi

  if [[ -z "${NDK_HOME}" || ! -d "${NDK_HOME}" ]]; then
    log_err "未找到 Android NDK 目录（NDK_HOME / ANDROID_NDK_HOME）"
    missing=1
  else
    if [[ -f "${NDK_HOME}/source.properties" ]]; then
      local ndk_rev
      ndk_rev="$(grep '^Pkg.Revision' "${NDK_HOME}/source.properties" | cut -d'=' -f2 | tr -d '[:space:]' || true)"
      log_info "  [OK] NDK 版本: ${ndk_rev:-未知} (${NDK_HOME})"
    fi
    if compgen -G "${NDK_HOME}/toolchains/llvm/prebuilt/*/bin/${RUST_TARGET}*-clang" >/dev/null; then
      log_info "  [OK] NDK LLVM clang 已就绪（支持 ${RUST_TARGET}）"
    else
      log_err "  [缺] NDK 中未找到 ${RUST_TARGET}*-clang"
      missing=1
    fi
  fi

  if command -v java >/dev/null 2>&1; then
    local java_ver java_major
    java_ver="$(java -version 2>&1 | head -n 1)"
    java_major="$(java -version 2>&1 | sed -nE 's/.*version "([0-9]+).*/\1/p' | head -n 1)"
    log_info "  [OK] JDK: ${java_ver}"
    if [[ -n "${java_major}" && "${java_major}" -gt 21 ]]; then
      log_warn "  [提示] 当前 JDK 主版本为 ${java_major}；部分 Gradle/AGP 版本仅支持 JDK 17 或 21，构建异常时请切换 JAVA_HOME"
    fi
  else
    log_err "  [缺] 未找到 java"
    missing=1
  fi

  if command -v rustup >/dev/null 2>&1; then
    if rustup target list --installed | grep -qx "${RUST_TARGET}"; then
      log_info "  [OK] rustup target 已安装: ${RUST_TARGET}"
    else
      log_err "  [缺] rustup target 未安装: ${RUST_TARGET}（执行: rustup target add ${RUST_TARGET}）"
      missing=1
    fi
  else
    log_err "  [缺] 未找到 rustup"
    missing=1
  fi

  if command -v pnpm >/dev/null 2>&1; then
    log_info "  [OK] pnpm: $(pnpm --version)"
  else
    log_err "  [缺] 未找到 pnpm"
    missing=1
  fi

  if command -v adb >/dev/null 2>&1; then
    log_info "  [OK] 当前 adb 设备列表:"
    adb devices -l | sed 's/^/        /' || true
  fi

  if [[ "${missing}" -ne 0 ]]; then
    log_warn "环境核查发现缺失项。补齐命令参考："
    log_warn "  1) 安装 Rust 目标: rustup target add ${RUST_TARGET}"
    log_warn "  2) 通过 Android Studio 或 commandlinetools 安装 SDK:"
    log_warn "     sdkmanager \"platform-tools\" \"platforms;android-35\" \"build-tools;35.0.0\""
    log_warn "  3) 如需 JDK 17/21 兼容 Gradle，请安装并设置 JAVA_HOME"
    return 1
  fi

  log_info "Android 交叉编译基础环境检查通过。"
  return 0
}

sync_android_overlay() {
  if [[ ! -d "${ANDROID_GEN_DIR}" ]]; then
    log_err "未找到 ${ANDROID_GEN_DIR}，请先运行 --init"
    exit 1
  fi
  local res_xml_dir="${ANDROID_GEN_DIR}/app/src/main/res/xml"
  local kotlin_dest_dir="${ANDROID_GEN_DIR}/app/src/main/java/com/mm3a/studio"
  mkdir -p "${res_xml_dir}" "${kotlin_dest_dir}"

  cp -f "${PACKAGING_ANDROID_DIR}/usb_device_filter.xml" "${res_xml_dir}/usb_device_filter.xml"
  cp -rf "${PACKAGING_ANDROID_DIR}/kotlin/com/mm3a/studio/." "${kotlin_dest_dir}/"
  log_info "已同步 usb_device_filter.xml 与 Kotlin USB/权限桥接文件至 gen/android/。"
  log_warn "请核对 ${ANDROID_GEN_DIR}/app/src/main/AndroidManifest.xml 已合并 packaging/android/AndroidManifest.mm3a-overlay.xml。"
}

connect_wireless_if_needed() {
  if [[ -n "${PAIR_ADDR}" ]]; then
    if [[ -z "${PAIR_CODE}" ]]; then
      log_err "--pair 需要同时提供 <ip:port> 与配对码 <code>"
      exit 2
    fi
    log_info "执行无线调试配对: adb pair ${PAIR_ADDR}"
    adb pair "${PAIR_ADDR}" "${PAIR_CODE}"
  fi

  if [[ -n "${WIRELESS_ADDR}" ]]; then
    log_info "连接无线调试设备: adb connect ${WIRELESS_ADDR}"
    adb connect "${WIRELESS_ADDR}"
    if [[ -z "${DEVICE_SERIAL}" ]]; then
      DEVICE_SERIAL="${WIRELESS_ADDR}"
    fi
  fi
}

resolve_apk_path() {
  if [[ -n "${APK_PATH_OVERRIDE}" ]]; then
    if [[ ! -f "${APK_PATH_OVERRIDE}" ]]; then
      log_err "指定的 APK 不存在: ${APK_PATH_OVERRIDE}"
      exit 1
    fi
    printf '%s\n' "${APK_PATH_OVERRIDE}"
    return 0
  fi

  local mode_dir="debug"
  if [[ "${RELEASE}" -eq 1 ]]; then
    mode_dir="release"
  fi
  local apk_root="${ANDROID_GEN_DIR}/app/build/outputs/apk"
  local found
  found="$(find "${apk_root}" -type f -name '*.apk' -path "*/${mode_dir}/*" 2>/dev/null | sort | head -n 1 || true)"
  if [[ -z "${found}" ]]; then
    log_err "未在 ${apk_root} 下找到 ${mode_dir} APK"
    exit 1
  fi
  printf '%s\n' "${found}"
}

detect_env

if [[ "${CHECK_ONLY}" -eq 1 ]]; then
  check_environment
  exit $?
fi

if [[ -z "${APK_PATH_OVERRIDE}" ]]; then
  check_environment

  if [[ "${DO_INIT}" -eq 1 ]]; then
    if [[ ! -d "${ANDROID_GEN_DIR}" ]]; then
      log_info "初始化 Tauri 2 Android 工程..."
      (cd "${REPO_ROOT}" && pnpm --filter @mm3a/studio tauri android init)
    fi
    sync_android_overlay
  elif [[ ! -d "${ANDROID_GEN_DIR}" ]]; then
    log_err "尚未初始化 ${ANDROID_GEN_DIR}，请先添加 --init 参数。"
    exit 1
  else
    sync_android_overlay
  fi

  log_info "开始构建 Android APK (target=${TARGET_SHORT}, abi=${ABI_DIR}, release=${RELEASE})..."
  build_args=(android build --apk --target "${TARGET_SHORT}")
  if [[ "${RELEASE}" -eq 0 ]]; then
    build_args+=(--debug)
  fi
  (cd "${REPO_ROOT}" && pnpm --filter @mm3a/studio tauri "${build_args[@]}")
fi

if [[ "${BUILD_ONLY}" -eq 1 ]]; then
  apk_out="$(resolve_apk_path)"
  log_info "构建完成（已跳过安装）: ${apk_out}"
  exit 0
fi

connect_wireless_if_needed
apk_out="$(resolve_apk_path)"

adb_cmd=(adb)
if [[ -n "${DEVICE_SERIAL}" ]]; then
  adb_cmd+=(-s "${DEVICE_SERIAL}")
fi

log_info "安装 APK: ${apk_out}"
"${adb_cmd[@]}" install -r "${apk_out}"

if [[ "${DO_LAUNCH}" -eq 1 ]]; then
  log_info "启动应用: ${MAIN_ACTIVITY}"
  "${adb_cmd[@]}" shell am start -n "${MAIN_ACTIVITY}"
fi

log_info "完成。"
