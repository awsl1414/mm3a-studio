# Android 构建、权限流与 OTG/BLE 验证指南

`MM3A Studio` Android 端基于 **Tauri 2 Mobile** 构建，复用了 `mm3a-protocol`、`mm3a-fot`、`mm3a-core` 与 `mm3a-community`，并已通过 `Cargo.toml` 条件编译自动剥离桌面专属依赖（`tray-icon`、`tauri-plugin-positioner`、`tauri-plugin-single-instance`）。

## 1. 环境与工具链要求

| 组件                              | 推荐版本 / 路径                                                                                           | 说明                                                                                                                                      |
| --------------------------------- | --------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| OpenJDK                           | 21（仓库根目录 `mise.toml` 声明 `java = "temurin-21"`）                                                   | 由 `mise` 统一托管并通过 `mise activate` 注入 `JAVA_HOME`，满足 Gradle 9 / AGP 9 要求                                                     |
| Android SDK Root (`ANDROID_HOME`) | `~/Library/Android/sdk`                                                                                   | macOS 官方共享根目录，与 Android Studio 及 `android` CLI 共享                                                                             |
| Android Platform / Build-Tools    | `platforms/android-37.0`、`build-tools/37.0.0`（可并存 `android-36`/`36.0.0`）                            | 与 `app/build.gradle.kts` 的 `compileSdk = 37` / `targetSdk = 37` 对齐（`minSdkVersion` 建议 `26+`）                                      |
| Android NDK (`NDK_HOME`)          | `ndk/28.2.13676358`（NDK r28c LTS）                                                                       | 由 Shell 按 `$ANDROID_HOME/ndk/*` 动态选取最新版并导出 `NDK_HOME` / `ANDROID_NDK_HOME`，支持 16 KB 页对齐与 `rusqlite` bundled C 静态编译 |
| Rust Target                       | `aarch64-linux-android`（可选配 `armv7-linux-androideabi`、`x86_64-linux-android`、`i686-linux-android`） | 现代 Android 手机主架构为 `arm64-v8a`，由 `rustup` 管理                                                                                   |

安装项目声明的 JDK 21 与 Android SDK 组件（避免使用已弃用的 `sdkmanager`）：

```bash
# 安装根目录 mise.toml 声明的 Temurin 21 与 Rust target
mise install
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android

export ANDROID_HOME="$HOME/Library/Android/sdk"
export ANDROID_SDK_ROOT="$ANDROID_HOME"

android sdk --sdk="$ANDROID_HOME" install \
  platform-tools \
  platforms/android-37.0 \
  build-tools/37.0.0 \
  ndk/28.2.13676358

# 初始化 Tauri 2 Android 工程（生成至 apps/studio/src-tauri/gen/android/）
pnpm --filter @mm3a/studio tauri android init
```

如需代理访问 `dl.google.com` 或 `rustup`，仅通过当前 Shell 临时环境变量传递（严禁将本地代理硬编码写入仓库内的 `gradle.properties`；Gradle 构建在 `plugins.gradle.org` / `google()` / `mavenCentral()` 可直连时建议直接运行，避免 Apache HttpClient 经 HTTP CONNECT 代理握手异常）：

```bash
export http_proxy=http://<proxy-host>:<port>
export https_proxy=http://<proxy-host>:<port>
export no_proxy="localhost,127.0.0.1,192.168.0.0/16,10.0.0.0/8,172.16.0.0/12"
export JAVA_TOOL_OPTIONS="-Dhttp.proxyHost=<proxy-host> -Dhttp.proxyPort=<port> -Dhttps.proxyHost=<proxy-host> -Dhttps.proxyPort=<port>"
```

## 2. 合并权限、USB OTG 过滤器与 Kotlin 原生桥接

1. 复制 `packaging/android/usb_device_filter.xml` 至：
   `apps/studio/src-tauri/gen/android/app/src/main/res/xml/usb_device_filter.xml`
   （精确匹配 **VID `0x35D8` = `13784`** / **PID `0x012E` = `302`**）。
2. 复制 `packaging/android/kotlin/com/mm3a/studio/` 下全部 Kotlin 桥接源码至：
   `apps/studio/src-tauri/gen/android/app/src/main/java/com/mm3a/studio/`
   - `usb/Mm3aUsbConstants.kt`：与 Rust `mm3a-protocol::constants` 对齐的常量与占位 SN 判定（勘误 E-09）；
   - `usb/HidReportDescriptorParser.kt`：USB HID 1.11 Short/Long Item 报告描述符解析器（精确校验 Report ID `0x4B`，Fail-Closed 拒绝畸形/截断或载荷巧合匹配）；
   - `usb/Mm3aUsbHidBridge.kt`：`UsbManager` 枚举、`FLAG_MUTABLE` + 显式包名授权广播（兼容 Android 14+）、`GET_DESCRIPTOR` (`0x2200`) 二次验签、单拥有者串行锁、64 B 中断收发、64 次短超时排空（规避 Android `bulkTransfer` `timeout=0` 无限阻塞陷阱）以及 `HID 0x3A` / 未确认 `0x05` 拦截；
   - `permissions/Mm3aBluetoothPermissionHelper.kt`：基于 `ActivityResultContracts.RequestMultiplePermissions` 的 Android 12+ 蓝牙权限状态机（仅申请 `BLUETOOTH_SCAN` `neverForLocation` 与 `BLUETOOTH_CONNECT`，含永久拒绝跳转设置页）。
3. 参考 `packaging/android/AndroidManifest.mm3a-overlay.xml` 合并下列配置至 `gen/android/app/src/main/AndroidManifest.xml`：
   - API 31+：`BLUETOOTH_SCAN`（带 `android:usesPermissionFlags="neverForLocation"`，不索取多余定位权限）与 `BLUETOOTH_CONNECT`；
   - API ≤ 30：`BLUETOOTH` 与 `BLUETOOTH_ADMIN`（带 `android:maxSdkVersion="30"`）；
   - `android.hardware.usb.host` 与 `android.hardware.bluetooth_le`（均为 `required="false"`）；
   - `MainActivity` 的 `USB_DEVICE_ATTACHED` `intent-filter` 与 `@xml/usb_device_filter` `meta-data`；
   - `INTERNET`（社区 API）与可选 `RECORD_AUDIO`（房间声学测量 AutoEQ）。

> 上述 `usb_device_filter.xml` 与 Kotlin 文件可由 `scripts/android-dev-build.sh --init` 自动同步至 `gen/android/`。

## 3. 运行时权限与硬件通道流程

1. **BLE GATT 通道（`00001100-...` / `0000FF12-...`）**：
   - 运行时按系统版本申请 `BLUETOOTH_SCAN` + `BLUETOOTH_CONNECT`（API 31+）；
   - 仅当外设广播或 GATT 服务中包含目标 UUID 时通过 Fail-Closed 门控，严禁仅凭名称 `"MM3A"` 放行。
2. **USB OTG HID `0x4B` 通道**：
   - 通过 `UsbManager` 捕获 `13784:302` 接入并请求一次性/持久 USB 访问授权；
   - 校验接口 Report Descriptor 含 `[0x85, 0x4B]` 后交由 `mm3a-core` 单拥有者队列访问。
3. **BLE `FF15` OTA 安全红线**：
   - 刷机前必须提醒用户**拔除 OTG USB-C 线**并保持音箱稳定蓝牙模式与交流供电；
   - Android 默认 `token = 0xFFFFFFFF` 全新会话，禁止与官方 Link APK SPP 续传混用（勘误 E-13）；
   - 收到终块 `90 8B FF` 后必须保持 BLE 连接 **≥ 5 秒**。

## 4. 一键交叉构建、纯净 ARM64 Release APK 与签名安装

### 4.1 开发构建与无线 ADB 调试（`scripts/android-dev-build.sh`）

```bash
# 仅核查 ANDROID_HOME / NDK / JDK / Rust target / adb 环境
scripts/android-dev-build.sh --check-only

# 首次初始化 Tauri Android 工程并同步 USB/Kotlin 桥接文件 + 构建 debug APK
scripts/android-dev-build.sh --init --build-only

# Android 11+ 无线调试配对并连接安装（替换实际手机 IP 与端口）
scripts/android-dev-build.sh --pair 192.168.x.x:37123 123456 --wireless 192.168.x.x:41234 --launch

# 仅连接已有无线调试端口并覆盖安装（adb install -r）
scripts/android-dev-build.sh --wireless 192.168.x.x:5555 --launch
```

### 4.2 编译纯净移动端 ARM64 Release APK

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

### 4.3 对齐、Debug 签名与实机验收

Tauri 默认生成未签名 Release APK（无法直接安装到 Android 实机）。公开发行版正式签名见 [docs/RELEASE_SIGNING.md](../../docs/RELEASE_SIGNING.md)；本机自用安装使用开发密钥（`~/.android/debug.keystore`，绝不提交入库）执行 4 字节对齐与 APK Signature Scheme v2/v3 签名：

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

## 5. Android 运行能力边界与验证清单

遵循 **Firmware-Capability-First** 与零伪造原则，Android ARM64 构建的能力边界如下：

- **已完整就绪**：
  - `MobileShell` 单窗自适应布局、三主题切换（跟随系统明暗外观 + 边到边透明系统栏与安全区 `env(safe-area-inset-*)` 适配）、中英双语 i18n；
  - 四层分级存储自动映射至 Android 应用沙盒（`StoragePaths::for_android_app(filesDir, cacheDir)`：`files/config`、`files/data/mm3a.db` SQLite WAL、`cacheDir`）；
  - L4 凭据与 AI 密钥受控回退至 `files/config/` 下 `0o600` 权限隔离文件，零 panic；
  - 社区 OpenAPI 3.1 客户端（基于 `rustls-platform-verifier-android` 系统证书信任库）、AI 只读声学助手、AutoEQ 求解器、APO 导入导出、`.fot` 离线镜像校验。
- **硬件传输层桥接说明**：
  - **BLE GATT**：`btleplug` 的 Android 后端（`droidplug`）需要配套 Java/Kotlin `com.nonpolynomial.btleplug.android.impl.Adapter` 类库与 JNI 初始化（未初始化会触发 panic）；未接入原生桥接的裸构建须保持零未初始化原生依赖；
  - **USB OTG HID**：清单声明可选 `android.hardware.usb.host` 特性及 MOONDROP MM3A (`0x35D8:0x012E`) 设备过滤表，需经 `scripts/android-dev-build.sh --init` 同步 Kotlin `Mm3aUsbHidBridge` 与权限辅助类后启用实机 OTG HID 控制。

### 验证清单

- [ ] Android 12+ 首次启动仅弹出“附近设备”蓝牙权限，不要求定位权限。
- [ ] 关闭蓝牙权限时 UI 给出明确可恢复错误提示，不崩溃或静默回退假设备。
- [ ] 插入 MM3A USB-C OTG 线后正确识别 `13784:302` 并弹出 USB 权限确认。
- [ ] 移动端视图完整适配刘海/手势条 `env(safe-area-inset-*)` 安全区。
- [ ] 原厂 `1.2.5` 下高频 `HID 0x23` 滑块保持禁用锁止；BLE `FF15` 5 项安全清单默认全部未勾选。
