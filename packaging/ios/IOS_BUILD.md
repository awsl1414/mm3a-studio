# iOS 构建与纯 BLE GATT 能力说明

`MM3A Studio` iOS 端基于 **Tauri 2 Mobile** 与 **CoreBluetooth** 构建，严格采用 **纯 BLE GATT** 通信（`00001100-d102-11e1-9b23-00025b00a5a5` GAIA 与 `0000FF12-0000-1000-8000-00805F9B34FB` OTA）。

> **零 MFi 声明**：iOS 端**不使用** Apple ExternalAccessory 协议、**不申请**有线 USB HID 权限、**无需** Apple MFi 认证或 `UISupportedExternalAccessoryProtocols`。

## 1. 环境准备与工程初始化

- macOS 构建机 + 最新稳定版 Xcode（含 iOS SDK）
- Apple Developer 账号（用于真机签名 / TestFlight / App Store）
- Rust iOS 目标：

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim

# 初始化 Tauri 2 iOS 工程（生成至 apps/studio/src-tauri/gen/ios/）
pnpm --filter @mm3a/studio tauri ios init
```

## 2. 合并 `Info.plist` 叠加片段

将 `packaging/ios/Info.mm3a-overlay.plist` 中的键值合并至 `apps/studio/src-tauri/gen/ios/app/Info.plist`：

- `NSBluetoothAlwaysUsageDescription`：说明 BLE GATT `1100` / `FF12` 连接用途；
- `NSMicrophoneUsageDescription`：仅在用户启动房间校准 / AutoEQ 时请求麦克风；
- `UIBackgroundModes` 含 `bluetooth-central`：保障 BLE `FF15` OTA 及收到终块 `90 8B FF` 后 **≥ 5 秒保连守卫** 不被切后台中断。

确认最终 `Info.plist` 中**不存在** `UISupportedExternalAccessoryProtocols` 与任何 USB Host / HID 声明。

## 3. 纯 BLE 能力降级矩阵（相对桌面端）

iOS 端完全由 `PlatformCapabilities` + `DeviceCapabilities` 驱动 UI 可用态，仅禁用 USB 专属能力：

| 能力项                                           | 原厂 `1.2.5` (iOS BLE)      | `v2-lite` (iOS BLE) | `v2-full` / `v2.1` (iOS BLE) |
| ------------------------------------------------ | --------------------------- | ------------------- | ---------------------------- |
| USB 信息 / 原始 HID `0x4B` 调试                  | 禁用（USB 专属）            | 禁用（USB 专属）    | 禁用（USB 专属）             |
| 6 组预设 / 8 段 PEQ (`F5`)                       | 支持（`<= 20 B` 逐段 RX）   | 支持                | 支持                         |
| L/R 声道互换 (`F30`)                             | 支持（RAM）                 | 支持（持久）        | 支持（持久）                 |
| 提示音永久静音 (`F14`)                           | 支持（持久）                | 支持（持久）        | 支持（持久）                 |
| Sony LDAC 开关 (`F16`)                           | 支持                        | 支持                | 支持                         |
| 远程关机 (`F24`)                                 | 支持                        | 支持                | 支持                         |
| 5 路输入直切 (`F23`)                             | 不支持（需 `v2`）           | 支持                | 支持                         |
| 动态休眠 / 易失音量 / WS2812B / 开机配置 (`F31`) | 不支持（需 `v2-full`）      | 不支持              | 支持                         |
| 安全 BLE `FF15` OTA 升级与回滚                   | 支持（需拔 USB-C、BT 模式） | 支持                | 支持                         |
| 社区 Hub 调音 / 账号同步 / AutoEQ                | 支持                        | 支持                | 支持                         |

## 4. 构建与真机验证命令

```bash
# 真机开发调试
pnpm --filter @mm3a/studio tauri ios dev

# 生成 Archive / IPA（用于 TestFlight / App Store 分发）
pnpm --filter @mm3a/studio tauri ios build
```

## 5. 验证清单

- [ ] 首次启动按预期弹出蓝牙权限弹窗；拒绝授权时明确展示可恢复错误提示。
- [ ] `Info.plist` 无 `UISupportedExternalAccessoryProtocols` 且不含多余权限。
- [ ] BLE 连接严格核验 `1100` / `FF12` 服务 UUID，不仅凭广播名 `"MM3A"` 放行。
- [ ] `F5` (`0x0A06`) 逐段写入总 PDU 严格 `<= 20 B`，下行通知按协商 ATT MTU 完整接收。
- [ ] `FF15` OTA 刷机期间禁用自动锁屏并在 `90 8B FF` 后保持连接 **≥ 5 秒**。
- [ ] 界面正确适配灵动岛与底部 Home Indicator 的 `env(safe-area-inset-*)` 安全区。
