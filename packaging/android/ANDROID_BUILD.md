# Android 构建、权限流与 OTG/BLE 验证指南

`MM3A Studio` Android 端基于 **Tauri 2 Mobile** 构建，复用了 `mm3a-protocol`、`mm3a-fot`、`mm3a-core` 与 `mm3a-community`，并已通过 `Cargo.toml` 条件编译自动剥离桌面专属依赖（`tray-icon`、`tauri-plugin-positioner`、`tauri-plugin-single-instance`）。

## 1. 环境准备与工程初始化

- Android Studio / Android SDK（`minSdkVersion` 建议 `26+`，`targetSdkVersion` 使用当前官方最新稳定 API 35+）
- Android NDK（设置 `ANDROID_HOME` 与 `NDK_HOME`）
- Rust Android 编译目标：

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android

# 初始化 Tauri 2 Android 工程（生成至 apps/studio/src-tauri/gen/android/）
pnpm --filter @mm3a/studio tauri android init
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

## 4. 一键交叉构建与无线 ADB 安装

```bash
# 仅核查 ANDROID_HOME / NDK / JDK / Rust target / adb 环境
scripts/android-dev-build.sh --check-only

# 首次初始化 Tauri Android 工程并同步 USB/Kotlin 桥接文件 + 构建 debug APK
scripts/android-dev-build.sh --init --build-only

# Android 11+ 无线调试配对并连接安装（替换实际手机 IP 与端口）
scripts/android-dev-build.sh --pair 192.168.x.x:37123 123456 --wireless 192.168.x.x:41234 --launch

# 仅连接已有无线调试端口并覆盖安装（adb install -r）
scripts/android-dev-build.sh --wireless 192.168.x.x:5555 --launch

# 直接通过手动 Tauri 命令构建
pnpm --filter @mm3a/studio tauri android dev
pnpm --filter @mm3a/studio tauri android build --apk
pnpm --filter @mm3a/studio tauri android build --aab
```

## 5. 验证清单

- [ ] Android 12+ 首次启动仅弹出“附近设备”蓝牙权限，不要求定位权限。
- [ ] 关闭蓝牙权限时 UI 给出明确可恢复错误提示，不崩溃或静默回退假设备。
- [ ] 插入 MM3A USB-C OTG 线后正确识别 `13784:302` 并弹出 USB 权限确认。
- [ ] 移动端视图完整适配刘海/手势条 `env(safe-area-inset-*)` 安全区。
- [ ] 原厂 `1.2.5` 下高频 `HID 0x23` 滑块保持禁用锁止；BLE `FF15` 5 项安全清单默认全部未勾选。
