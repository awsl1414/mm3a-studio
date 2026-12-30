# MM3A Studio Android 构建与实机安装指南

本文档记录 `apps/studio` 在 Tauri 2 Android 平台上的工具链配置、纯净移动端 ARM64 Release APK 构建与签名流程，以及当前实机运行能力边界。

## 1. 环境与工具链要求

| 组件                              | 推荐版本 / 路径                                                                                           | 说明                                                                                                                                      |
| --------------------------------- | --------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| OpenJDK                           | 21（仓库根目录 `mise.toml` 声明 `java = "temurin-21"`）                                                   | 由 `mise` 统一托管并通过 `mise activate` 注入 `JAVA_HOME`，满足 Gradle 9 / AGP 9 要求                                                     |
| Android SDK Root (`ANDROID_HOME`) | `~/Library/Android/sdk`                                                                                   | macOS 官方共享根目录，与 Android Studio 及 `sdkmanager` / `android` CLI 共享                                                              |
| Android Platform / Build-Tools    | `platforms/android-37.0`、`build-tools/37.0.0`（可并存 `android-36`/`36.0.0`）                            | 与 `app/build.gradle.kts` 的 `compileSdk = 37` / `targetSdk = 37` 对齐                                                                    |
| Android NDK (`NDK_HOME`)          | `ndk/28.2.13676358`（NDK r28c LTS）                                                                       | 由 Shell 按 `$ANDROID_HOME/ndk/*` 动态选取最新版并导出 `NDK_HOME` / `ANDROID_NDK_HOME`，支持 16 KB 页对齐与 `rusqlite` bundled C 静态编译 |
| Rust Target                       | `aarch64-linux-android`（可选配 `armv7-linux-androideabi`、`x86_64-linux-android`、`i686-linux-android`） | 现代 Android 手机主架构为 `arm64-v8a`，由 `rustup` 管理                                                                                   |

在仓库根目录安装项目声明的 JDK 21，并使用 Android CLI 将 SDK 组件安装到共享目录 `~/Library/Android/sdk`（避免使用已弃用的 `sdkmanager`）：

```bash
# 安装根目录 mise.toml 声明的 Temurin 21
mise install

export ANDROID_HOME="$HOME/Library/Android/sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"

android sdk --sdk="$ANDROID_HOME" install \
  platform-tools \
  platforms/android-37.0 \
  build-tools/37.0.0 \
  ndk/28.2.13676358
```

如需代理访问 `dl.google.com` 或 `rustup`，仅通过当前 Shell 临时环境变量传递（严禁将本地代理硬编码写入仓库内的 `gradle.properties`；Gradle 构建在 `plugins.gradle.org` / `google()` / `mavenCentral()` 可直连时建议直接运行，避免 Apache HttpClient 经 HTTP CONNECT 代理握手异常）：

```bash
export http_proxy=http://<proxy-host>:<port>
export https_proxy=http://<proxy-host>:<port>
export no_proxy="localhost,127.0.0.1,192.168.0.0/16,10.0.0.0/8,172.16.0.0/12"
export JAVA_TOOL_OPTIONS="-Dhttp.proxyHost=<proxy-host> -Dhttp.proxyPort=<port> -Dhttps.proxyHost=<proxy-host> -Dhttps.proxyPort=<port>"
```

## 2. 编译纯净移动端 ARM64 Release APK

`apps/studio/src-tauri/tauri.android.conf.json` 会自动将前端构建切换为 `MM3A_BUILD_TARGET=mobile pnpm build`，物理裁剪桌面桌宠 WebP 图集、`tray.html`、`mascot.html` 及开发态调试工具。

```bash
# JAVA_HOME 由 `mise activate` 根据根目录 mise.toml 自动注入（temurin-21）
export ANDROID_HOME="$HOME/Library/Android/sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export NDK_HOME="$(find "$ANDROID_HOME/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1)"
export ANDROID_NDK_HOME="$NDK_HOME"
TOOLCHAIN="$NDK_HOME/toolchains/llvm/prebuilt/darwin-x86_64/bin"
export CC_aarch64_linux_android="$TOOLCHAIN/aarch64-linux-android24-clang"
export CXX_aarch64_linux_android="$TOOLCHAIN/aarch64-linux-android24-clang++"
export AR_aarch64_linux_android="$TOOLCHAIN/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/aarch64-linux-android24-clang"

# 1. 验证移动端前端构建纯净度
MM3A_BUILD_TARGET=mobile pnpm --filter @mm3a/studio run build
node scripts/verify_dist_purity.mjs --target mobile

# 2. 编译 ARM64 Release APK
pnpm --filter @mm3a/studio exec tauri android build \
  --apk \
  --target aarch64 \
  --config src-tauri/tauri.android.conf.json \
  --ci
```

## 3. 对齐、签名与实机验收

Tauri 默认生成未签名 Release APK（无法直接安装到 Android 实机）。使用本机开发密钥（`~/.android/debug.keystore`，绝不提交入库）进行 4 字节对齐与 APK Signature Scheme v2/v3 签名：

```bash
BUILD_TOOLS="$ANDROID_HOME/build-tools/37.0.0"
KEYSTORE="$HOME/.android/debug.keystore"
if [ ! -f "$KEYSTORE" ]; then
  mkdir -p "$HOME/.android"
  keytool -genkeypair -v -keystore "$KEYSTORE" -storepass android \
    -alias androiddebugkey -keypass android -keyalg RSA -keysize 2048 \
    -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
fi

UNSIGNED="apps/studio/src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk"
ALIGNED="/tmp/mm3a-studio-aligned.apk"
SIGNED="/tmp/MM3A-Studio-android-arm64.apk"

"$BUILD_TOOLS/zipalign" -f -p 4 "$UNSIGNED" "$ALIGNED"
"$BUILD_TOOLS/apksigner" sign \
  --ks "$KEYSTORE" \
  --ks-pass pass:android \
  --ks-key-alias androiddebugkey \
  --key-pass pass:android \
  --v2-signing-enabled true \
  --v3-signing-enabled true \
  --out "$SIGNED" \
  "$ALIGNED"

# 校验签名、包元数据与内容纯净度
"$BUILD_TOOLS/apksigner" verify --verbose --print-certs "$SIGNED"
"$BUILD_TOOLS/aapt2" dump badging "$SIGNED"
unzip -l "$SIGNED" | rg 'libmm3a_studio_lib\.so|mia-pet|tray\.html|mascot\.html|DevLab'
```

实机安装（任选其一）：

- USB 调试：`adb install -r "$SIGNED"`
- 离线传包：将签名 APK 发送至手机并通过系统文件管理器授权安装。

## 4. 当前 Android 实机运行能力边界

遵循 **Firmware-Capability-First** 与零伪造原则，当前 Android ARM64 构建的实机能力边界如下：

- **已完整就绪**：
  - `MobileShell` 单窗自适应布局、三主题切换（跟随系统明暗外观 + 边到边透明系统栏与安全区 `env(safe-area-inset-*)` 适配）、中英双语 i18n；
  - 四层分级存储自动映射至 Android 应用沙盒（`StoragePaths::for_android_app(filesDir, cacheDir)`：`files/config`、`files/data/mm3a.db` SQLite WAL、`cacheDir`）；
  - L4 凭据与 AI 密钥受控回退至 `files/config/` 下 `0o600` 权限隔离文件，零 panic；
  - 社区 OpenAPI 3.1 客户端（基于 `rustls-platform-verifier-android` 系统证书信任库）、AI 只读声学助手、AutoEQ 求解器、APO 导入导出、`.fot` 离线镜像校验。
- **硬件传输层待后续原生桥接（当前严格 Fail-Closed 离线态）**：
  - **BLE GATT**：`btleplug` 的 Android 后端（`droidplug`）需要配套 Java/Kotlin `com.nonpolynomial.btleplug.android.impl.Adapter` 类库与 JNI 初始化（未初始化会触发 panic），因此当前 Android 目标保持 `mm3a-transport` 零未初始化原生依赖；待补齐 Android BLE JNI/Kotlin 插件后启用实机 BLE 扫描与 `FF15` OTA；
  - **USB OTG HID**：清单已声明可选 `android.hardware.usb.host` 特性及 MOONDROP MM3A (`0x35D8:0x012E`) 设备过滤表，待接入 Android `UsbManager` 权限授权与端点收发桥接后启用实机 OTG HID 控制。
