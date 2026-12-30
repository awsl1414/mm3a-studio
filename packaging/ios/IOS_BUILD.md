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

# 2) 初始化 Tauri 2 iOS 工程、安全合并 apps/studio/src-tauri/Info.ios.plist，并打开 Xcode 选择 Personal Team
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

## 3. `Info.plist` 单一真相源核验

`apps/studio/src-tauri/Info.ios.plist` 为 iOS 权限配置的唯一真相源（由 `tauri.ios.conf.json` 的 `bundle.iOS.infoPlist` 直接引用）；`scripts/ios-personal-dev.sh` 亦直接读取同一文件合并至 `apps/studio/src-tauri/gen/apple/**/Info.plist` 并强校验：

- `NSBluetoothAlwaysUsageDescription`：面向用户的消费级蓝牙用途说明（用于连接水月雨 MM3A 音响进行调音、状态同步与无线固件升级，不含底层工程术语）；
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

## 6. iOS Simulator 构建与 macOS 27.3 / Xcode 27.3 工具链变更说明

已实测验证环境：macOS `27.3.1 (26C91)` + Xcode `27.3 (27C47)` + `iOS 27.3 (24C64)` Simulator Runtime（`iPhoneSimulator27.3.sdk`、`Apple Swift 6.4.4`、`Apple clang 21.0.0`），Tauri 2.13 生成目录为 `apps/studio/src-tauri/gen/apple/`。

### 关键工具链变化（`DeviceHub.app`、`devicectl`、`ictool` 与 `exportOptionsPlist`）

1. **`Simulator.app` 已被移除**：Xcode 27.3 不再提供 `/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app`（`Developer/Applications/` 目录已不存在），新模拟器宿主为 **`/Applications/Xcode.app/Contents/Applications/DeviceHub.app`**（`CFBundleIdentifier = com.apple.dt.Devices`，展示名 `DeviceHub`，URL Scheme `devices://`，可执行入口 `DevicesTrampoline` 无 CLI `--help`）。
2. **禁止硬编码 `open -a Simulator` 或直接传参调 `DevicesTrampoline`**：全部模拟器与真机控制统一使用 `xcrun simctl`（`boot` / `install` / `launch` / `terminate` / `io booted screenshot` / `ui booted appearance light|dark` / `spawn booted log show`）与 `xcrun devicectl`（`699.4`，支持 `--omit-deprecated-fields-in-json` 与 `--json-output -` 将纯净 JSON 输出至 stdout）；如需唤起 GUI 窗口，优先检测 `/Applications/Xcode.app/Contents/Applications/DeviceHub.app`，仅在旧 Xcode 环境下再回退 `Simulator.app`。
3. **两份同名 `ictool` 区分**：`Xcode.app/Contents/Developer/usr/bin/ictool` 实为 Interface Builder / `actool` shim（不接受 `--help`）；真正的 Icon Composer `.icon` 导出工具位于 `/Applications/Xcode.app/Contents/Applications/Icon Composer.app/Contents/Executables/ictool`（支持 `--export-image` 与 `--design-generation 26|27`）。
4. **`xcodebuild -exportOptionsPlist` 新 `method` 值**：导出 IPA 时须使用新值 `app-store-connect`、`release-testing`、`debugging`（替代已弃用的 `app-store`、`ad-hoc`、`development`）。
5. **macOS `27.3.1` 宿主机 `hdiutil` 已弃用**：宿主机打包/挂载磁盘镜像脚本统一使用 `diskutil image attach` / `diskutil eject` / `diskutil image create` / `diskutil image create from`，禁止新增 `hdiutil` 调用。
6. **`iPhoneOS27.3.sdk` 关键 API 与权限基线**：
   - **Liquid Glass 与滚动边缘**：`UIGlassEffect`（`Regular`/`Clear`、`interactive`、`tintColor`）、`UIGlassContainerEffect`、`UIScrollEdgeEffect` 与 `UIScrollEdgeElementContainerInteraction` 均为 `ios(26.0)`；`UINavigationController.barContainerBehavior` 与 `UIPasteboardOptionConcealed` 为 `ios(27.3)` 新增。
   - **WebKit**：`WKWebView.obscuredContentInsets`（`ios(26.0)`）用于告知 Web 内容被原生悬浮控件遮挡的安全边距，自动调整 `fixed`/`sticky` 布局。
   - **CoreBluetooth**：`NSBluetoothAlwaysUsageDescription` 无弃用或新增替代键；`ios(27.0)` 新增的 `Channel Sounding` 测距 API 仅面向蓝牙 6.0 测距（`API_UNAVAILABLE(macos)`），MM3A 当前不启用。
7. **无签名独立模拟器构建命令**（自动使用 `tauri.ios.conf.json` 的 `MM3A_BUILD_TARGET=mobile` 单入口构建，0 字节桌宠/托盘/DevLab）：

```bash
# 依赖前提：brew install xcodegen cocoapods libimobiledevice
# 1) Rust iOS 模拟器交叉编译检查
make ios-sim-check

# 2) 构建独立 Release iOS Simulator .app（无需 Apple 开发者证书）
make ios-sim-build

# 3) 安装并启动至已开机模拟器（自动检测 booted 设备并安全唤起 DeviceHub.app）
make ios-sim-install
```

8. **构建注意项**：
   - 首次交叉编译 `tauri` iOS 静态库时，SwiftPM 会从 GitHub 拉取 `swift-rs`；若直连超时，请为当前 Shell 导出 `http_proxy` / `https_proxy` 后重试。
   - 不要单独直接执行裸 `xcodebuild build` 绕过 `tauri ios build`：Tauri 2 的 `Build Rust Code` 脚本阶段需要 `tauri ios build` 托管的 `.tauri/cli-options-server.json`。
   - `apps/studio/src-tauri/gen/apple/build/` 与 `Externals/` 已在 `.gitignore` 中忽略，严禁提交任何 `.app` / `.a` / 截图产物入库。
