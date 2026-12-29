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

## 2. 合并权限与 USB OTG 过滤器

1. 复制 `packaging/android/usb_device_filter.xml` 至：
   `apps/studio/src-tauri/gen/android/app/src/main/res/xml/usb_device_filter.xml`
   （精确匹配 **VID `0x35D8` = `13784`** / **PID `0x012E` = `302`**）。
2. 参考 `packaging/android/AndroidManifest.mm3a-overlay.xml` 合并下列配置至 `gen/android/app/src/main/AndroidManifest.xml`：
   - API 31+：`BLUETOOTH_SCAN`（带 `android:usesPermissionFlags="neverForLocation"`，不索取多余定位权限）与 `BLUETOOTH_CONNECT`；
   - API ≤ 30：`BLUETOOTH` 与 `BLUETOOTH_ADMIN`（带 `android:maxSdkVersion="30"`）；
   - `android.hardware.usb.host` 与 `android.hardware.bluetooth_le`（均为 `required="false"`）；
   - `MainActivity` 的 `USB_DEVICE_ATTACHED` `intent-filter` 与 `@xml/usb_device_filter` `meta-data`；
   - `INTERNET`（社区 API）与可选 `RECORD_AUDIO`（房间声学测量 AutoEQ）。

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

## 4. 构建命令

```bash
# 开发调试（真机 USB 调试）
pnpm --filter @mm3a/studio tauri android dev

# 生成发布签名 APK / AAB
pnpm --filter @mm3a/studio tauri android build --apk
pnpm --filter @mm3a/studio tauri android build --aab
```

## 5. 验证清单

- [ ] Android 12+ 首次启动仅弹出“附近设备”蓝牙权限，不要求定位权限。
- [ ] 关闭蓝牙权限时 UI 给出明确可恢复错误提示，不崩溃或静默回退假设备。
- [ ] 插入 MM3A USB-C OTG 线后正确识别 `13784:302` 并弹出 USB 权限确认。
- [ ] 移动端视图完整适配刘海/手势条 `env(safe-area-inset-*)` 安全区。
- [ ] 原厂 `1.2.5` 下高频 `HID 0x23` 滑块保持禁用锁止；BLE `FF15` 5 项安全清单默认全部未勾选。
