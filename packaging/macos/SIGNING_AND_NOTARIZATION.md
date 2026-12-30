# macOS 本地签名（免费 Personal Team）、权限与休眠唤醒核查指南

本文档面向 **普通免费 Apple ID（Xcode Personal Team，无需付费 Apple Developer Program）** 的本地构建与调试场景（例如在 `mac-yue` 上直接编译并本机签名运行），并说明 App Sandbox 禁用原因、`Entitlements.plist` 与 `IOKit` 休眠唤醒核查要点。

> **零付费门槛原则**：本机自用构建、USB HID `0x4B` 调试与 BLE `FF15` 联调**不需要**购买 $99/年 Apple Developer 会员，也**不需要** Developer ID 证书或 Notary 公证。仅在未来面向外部公众分发 `.dmg` 时，才需要附录中的公证流程。

## 1. 为什么必须禁用 App Sandbox

`packaging/macos/Entitlements.plist` 明确设置：

- `com.apple.security.app-sandbox = false`：macOS App Sandbox 会阻止直接枚举与打开非标准供应商自定义用途页（`UsagePage 0x008C`, `Report 0x4B`）的 `IOHIDDevice`，导致 `hidapi` 报错 `not permitted`。
- `com.apple.security.device.bluetooth = true`：用于 CoreBluetooth 扫描连接 MM3A 的 BLE GAIA（`00001100-...`）与 `FF15` OTA（`0000FF12-...`）服务。
- `com.apple.security.device.usb = true`：用于 `IOKit` 采集 `IOUSBHostDevice` 祖先路径以完成 Fail-Closed 物理身份核验。
- `com.apple.security.network.client = true`：用于访问水月雨官方社区 API（`mitsukiai.moondroplab.tech` / `cdn-service.moondroplab.tech`）。
- `com.apple.security.device.audio-input = true`：用于房间声学测量麦克风扫频与 AutoEQ 计算。

> 在 `apps/studio/src-tauri/Info.macos.plist` 中统一维护面向用户的权限用途说明（`NSBluetoothAlwaysUsageDescription` 与 `NSMicrophoneUsageDescription`），由 `tauri.macos.conf.json` 显式引入，确保首次授权弹窗文案清晰可理解且不污染 iOS / Android 构建。

## 2. 普通免费 Apple ID 本地签名流程（推荐）

在 `mac-yue` 上打开一次 Xcode 完成免费个人证书签发后，即可通过固定个人 `Apple Development` 证书重复本地签名，尽量避免每次重新编译后 TCC 授权失效：

1. 打开 Xcode → **Settings → Accounts**，登录普通免费 Apple ID（会自动创建 **Personal Team**）。
2. 点击 **Manage Certificates… → `+` → Apple Development**（免费账号即可签发）。
3. 运行一键本地构建与签名脚本：

```bash
# 仅核查 Xcode / codesign / 个人证书 / Entitlements 环境
scripts/macos-local-build.sh --check-only

# 自动发现本地 "Apple Development:" 证书，构建并签名 .app（自动跳过公证）
scripts/macos-local-build.sh

# 指定特定证书或架构
scripts/macos-local-build.sh --target aarch64-apple-darwin --identity "Apple Development: <Your Name> (<ID>)"

# 临时未登录 Xcode 账号时的兜底（每次重编会重置 cdhash 与 TCC 权限）
scripts/macos-local-build.sh --adhoc
```

### 跨机复制与首次打开（无公证）

未公证的本地签名 `.app` 若通过 AirDrop / `scp` 复制到另一台自己的 Mac，可能会被 Quarantine 隔离属性拦截；在目标机执行一次即可：

```bash
xattr -cr "MM3A Studio.app"
```

然后在**系统设置 → 隐私与安全性**点击**仍要打开**。

### 手动核验签名与 Entitlements

```bash
codesign --verify --deep --strict --verbose=2 "MM3A Studio.app"
codesign -d --entitlements :- "MM3A Studio.app"
```

确认输出包含 `com.apple.security.app-sandbox = false`、`device.bluetooth = true` 与 `device.usb = true`。

### Tauri 2 配置参考（`apps/studio/src-tauri/tauri.macos.conf.json`）

macOS 专属打包配置统一收口在 `apps/studio/src-tauri/tauri.macos.conf.json`（`app.macOSPrivateApi: true` 由基础 `tauri.conf.json` 单一声明，不重复填写）：

```json
{
  "bundle": {
    "macOS": {
      "entitlements": "../../../packaging/macos/Entitlements.plist",
      "infoPlist": "Info.macos.plist",
      "minimumSystemVersion": "14.0"
    }
  }
}
```

> **为什么使用 `Info.macos.plist` 而非裸 `Info.plist`**：Tauri 2.13 在构建 iOS 时会自动查找与配置文件同目录的 `Info.plist` 与 `Info.ios.plist`。将 macOS 权限叠加片段命名为 `Info.macos.plist` 并由 `tauri.macos.conf.json` 的 `bundle.macOS.infoPlist` 显式指向，可与 `tauri.ios.conf.json`（`Info.ios.plist`）完全隔离。

## 3. macOS 27.3 / Xcode 27.3 工具链与 SDK 基线备忘

本机实测基线：macOS `27.3.1 (26C91)`、Xcode `27.3 (27C47)`、`MacOSX27.3.sdk`、`Apple Swift 6.4.4`、`Apple clang 21.0.0`、`xcrun devicectl 699.4`、`xcrun notarytool 1.1.4 (43)`。

1. **`hdiutil` 弃用与 `diskutil image` 替代**：macOS `27.3.1` 下 `hdiutil attach` / `detach` / `create` / `convert` 均已标记为 deprecated。所有新建镜像脚本或手工打包统一采用现代替代命令：
   - 挂载：`diskutil image attach <image>`
   - 卸载：`diskutil eject <device>`
   - 新建空白镜像：`diskutil image create`
   - 从目录/镜像转换打包：`diskutil image create from <source> <dest>`（默认格式 `ULFO`，支持 `ASIF` / `RAW` / `UDRO` / `UDSB` / `UDZO` / `ULFO` / `ULMO` 及 `--encrypt` AES-256）。
2. **`DeviceHub.app` 取代 `Simulator.app`**：Xcode 27.3 已移除 `Developer/Applications/Simulator.app`，模拟器宿主迁移至 `/Applications/Xcode.app/Contents/Applications/DeviceHub.app`（`com.apple.dt.Devices`，URL Scheme `devices://`，入口 `DevicesTrampoline` 无 CLI `--help`）；全部自动化控制统一走 `xcrun simctl` 与 `xcrun devicectl`（支持 `--omit-deprecated-fields-in-json` 与 `--json-output -`）。
3. **两份同名 `ictool` 区分**：
   - `/Applications/Xcode.app/Contents/Developer/usr/bin/ictool`：Interface Builder / `actool` shim，不接受 `--help`；
   - `/Applications/Xcode.app/Contents/Applications/Icon Composer.app/Contents/Executables/ictool`：真正的 Icon Composer `.icon` 导出 CLI，支持 `--export-image` 与 `--design-generation 26|27`。
4. **`xcodebuild -exportOptionsPlist` 新 `method` 值**：使用 `app-store-connect`、`release-testing`、`debugging`（替代已弃用的 `app-store`、`ad-hoc`、`development`）。
5. **`MacOSX27.3.sdk` 原生 API 与权限基线**：
   - **Liquid Glass**：`NSGlassEffectView` / `NSGlassEffectContainerView`（`macos(26.0)`，仅公开 `Regular` / `Clear` 样式），`effectIsInteractive` 为 `macos(27.0)` 新增（默认 `NO`）；`NSWindow.disablesDirectTouchSystemGestures` 为 `macos(27.3)` 新增。`mm3a-macos-glass` 将 `glass_view` 作为 `WKWebView` 的下层 sibling 并叠加 `NSVisualEffectView` 基底，严格遵循 `NSGlassEffectView` 仅保证 `contentView` z-order 的契约并防止窗后文字直透。
   - **WebKit**：`WKWebView.obscuredContentInsets`（`macos(26.0)`）、`WKWebView.refreshController`（`macos(27.0)`）、`WKWebView.qualifiedServerTrust`（`macos(27.3)`）。
   - **CoreBluetooth & IOKit**：`NSBluetoothAlwaysUsageDescription` 无变更（`CoreBluetooth` `Channel Sounding` 为 `ios(27.0)` 且 `API_UNAVAILABLE(macos)`）；非沙盒 + `com.apple.security.device.usb` + `com.apple.security.device.bluetooth` 仍是 `IOKit` 直连 `0x35D8:0x012E` `HID 0x4B` 的唯一正确方案。

## 4. 休眠 / 唤醒 `IOKit` 重连与 `ActivationFence` 核查清单

`HID 0x4B` 无事务序号且休眠会导致 USB 枚举句柄失效，发布前须在实体 Mac 上核查以下项目：

1. **休眠前围栏触发**：监听 `NSWorkspace.willSleepNotification`，同步递增 `ActivationFence` 代际号并取消在途请求；**验证 `deactivate(oldGen)` 在非活跃态下为幂等空操作**。
2. **唤醒稳定期**：监听 `NSWorkspace.didWakeNotification`，等待至少 **`1000 ms`** 后再重新枚举 `IOUSBHostDevice` 物理祖先路径并与 CoreAudio 默认输出核对。
3. **无幽灵句柄与无崩溃**：连续执行 5 次合盖休眠 → 唤醒后，读写设备快照无 `SIGSEGV` / 挂死，且 `revision` 保持单调递增。
4. **双窗口状态一致**：唤醒后 `main` 与 `popover` 浮窗均能通过 `studio://snapshot` 同步恢复真实连接状态。
5. **原厂 `1.2.5` 安全状态保持**：休眠唤醒恢复后，`capabilities.flash_wear_on_pre_gain == true` 依然锁止高频 `HID 0x23` 音量滑块。

## 附录：仅未来公开发布才需要的可选公证流程

若后续团队决定面向外部普通用户公开分发 `.dmg`，才需要另行使用付费 **Developer ID Application** 证书与 `xcrun notarytool` 公证（本仓库本地开发与自用流程不依赖此步骤）：

```bash
export APPLE_SIGNING_IDENTITY="Developer ID Application: <Team Name> (<TEAM_ID>)"
codesign --force --deep --options runtime --timestamp \
  --sign "$APPLE_SIGNING_IDENTITY" \
  --entitlements packaging/macos/Entitlements.plist \
  "MM3A Studio.app"
xcrun notarytool submit "MM3A Studio.dmg" \
  --key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER" --wait
xcrun stapler staple "MM3A Studio.dmg"
spctl --assess --type open --context context:primary-signature --verbose "MM3A Studio.dmg"
```
