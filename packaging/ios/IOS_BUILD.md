# iOS 个人免费账号（Personal Team）真机调试与纯 BLE GATT 指南

`MM3A Studio` iOS 端基于 **Tauri 2 Mobile** 与 **CoreBluetooth** 构建，严格采用 **纯 BLE GATT** 通信（`00001100-d102-11e1-9b23-00025b00a5a5` GAIA 与 `0000FF12-0000-1000-8000-00805F9B34FB` OTA）。

> **零 MFi & 零付费账号声明**：
> - iOS 端**不使用** Apple ExternalAccessory 协议、**不申请**有线 USB HID 权限、**无需** Apple MFi 认证或 `UISupportedExternalAccessoryProtocols`。
> - 实体 iPhone / iPad 开发调试**仅需普通免费 Apple ID（Xcode Personal Team）**，无需购买付费 Apple Developer Program。

## 1. 环境准备（`mac-yue`）

- macOS 构建机（`mac-yue`）+ 最新稳定版 Xcode（含 iOS SDK）
- **普通免费 Apple ID**：在 Xcode → **Settings → Accounts** 登录即可生成 Personal Team
- Rust iOS 目标：

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
```

## 2. 一键初始化与实体机调试（`scripts/ios-personal-dev.sh`）

```bash
# 1) 核查 Xcode / Rust iOS 目标 / 已连接设备（xcrun devicectl）
scripts/ios-personal-dev.sh --check-only

# 2) 初始化 Tauri 2 iOS 工程、安全合并 Info.mm3a-overlay.plist，并打开 Xcode 选择 Personal Team
scripts/ios-personal-dev.sh --init --bundle-id com.<yourname>.mm3a-studio --open-xcode

# 3) 配置好 Team ID 后直接命令行启动真机调试
scripts/ios-personal-dev.sh --team-id <PERSONAL_TEAM_ID> --bundle-id com.<yourname>.mm3a-studio

# 4) 仅触发 debug 构建（不立即安装）
scripts/ios-personal-dev.sh --team-id <PERSONAL_TEAM_ID> --bundle-id com.<yourname>.mm3a-studio --build-only
```

### 免费 Personal Team 实操限制与处理方式

| 限制项           | 免费账号表现                                  | 处理方式                                                                               |
| ---------------- | --------------------------------------------- | -------------------------------------------------------------------------------------- |
| Bundle ID 唯一性 | 默认 `com.mm3a.studio` 若被他人占用会签名失败 | 通过 `--bundle-id com.<yourname>.mm3a-studio` 改为个人唯一标识                         |
| 描述文件有效期   | **7 天**后 App 无法冷启动                     | 重新连接 `mac-yue` 执行脚本或 Xcode `Cmd+R` 刷新（数据不丢）                           |
| 同时侧载数量     | 单台设备最多同时保留 **3 个** 免费签名 App    | 调试前移除不再使用的其他测试 App                                                       |
| 首次真机运行信任 | iOS 16+ 默认拦截开发证书与未开开发者模式      | 开启 **设置 → 隐私与安全性 → 开发者模式**，并在 **通用 → VPN 与设备管理** 信任个人证书 |
| 后台蓝牙与零 MFi | **完全支持** `bluetooth-central` 纯 BLE       | 不需要付费账号或 MFi，禁止添加 `ExternalAccessory`                                     |

## 3. `Info.plist` 叠加片段核验

`scripts/ios-personal-dev.sh` 会自动将 `packaging/ios/Info.mm3a-overlay.plist` 安全合并至 `apps/studio/src-tauri/gen/ios/**/Info.plist` 并强校验：

- `NSBluetoothAlwaysUsageDescription`：说明 BLE GATT `1100` / `FF12` 连接用途；
- `NSMicrophoneUsageDescription`：仅在用户启动房间校准 / AutoEQ 时请求麦克风；
- `UIBackgroundModes` 含 `bluetooth-central`：保障 BLE `FF15` OTA 及收到终块 `90 8B FF` 后 **≥ 5 秒保连守卫** 不被切后台中断；
- **零 MFi 门禁**：若检测到 `UISupportedExternalAccessoryProtocols` 立即报错中止。

## 4. 纯 BLE 能力降级矩阵（相对桌面端）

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

## 5. 真机验证清单

- [ ] 首次启动按预期弹出蓝牙权限弹窗；拒绝授权时明确展示可恢复错误提示。
- [ ] `Info.plist` 无 `UISupportedExternalAccessoryProtocols` 且不含多余权限。
- [ ] BLE 连接严格核验 `1100` / `FF12` 服务 UUID，不仅凭广播名 `"MM3A"` 放行。
- [ ] `F5` (`0x0A06`) 逐段写入总 PDU 严格 `<= 20 B`，下行通知按协商 ATT MTU 完整接收。
- [ ] `FF15` OTA 刷机期间禁用自动锁屏并在 `90 8B FF` 后保持连接 **≥ 5 秒**。
- [ ] 界面正确适配灵动岛与底部 Home Indicator 的 `env(safe-area-inset-*)` 安全区。
- [ ] 在普通免费 Personal Team 账号下可独立完成真机安装、启动、调试与 7 天重签。
