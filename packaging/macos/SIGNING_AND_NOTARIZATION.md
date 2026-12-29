# macOS 签名、公证、权限与休眠唤醒核查指南

本文档说明 `MM3A Studio` 在 macOS（Apple Silicon / Intel）上的签名策略、Hardened Runtime、`Entitlements.plist`、公证（Notarization）与 `IOKit` 休眠唤醒重连核查要点。

## 1. 为什么必须禁用 App Sandbox

`packaging/macos/Entitlements.plist` 明确设置：

- `com.apple.security.app-sandbox = false`：macOS App Sandbox 会阻止直接枚举与打开非标准供应商自定义用途页（`UsagePage 0x008C`, `Report 0x4B`）的 `IOHIDDevice`，导致 `hidapi` 报错 `not permitted`。
- `com.apple.security.device.bluetooth = true`：用于 CoreBluetooth 扫描连接 MM3A 的 BLE GAIA（`00001100-...`）与 `FF15` OTA（`0000FF12-...`）服务。
- `com.apple.security.device.usb = true`：用于 `IOKit` 采集 `IOUSBHostDevice` 祖先路径以完成 Fail-Closed 物理身份核验。
- `com.apple.security.network.client = true`：用于访问水月雨官方社区 API（`mitsukiai.moondroplab.tech` / `cdn-service.moondroplab.tech`）。
- `com.apple.security.device.audio-input = true`：用于房间声学测量麦克风扫频与 AutoEQ 计算。

> 在 `Info.plist` 中还应配置面向用户的用途说明（`NSBluetoothAlwaysUsageDescription` 与 `NSMicrophoneUsageDescription`），确保首次授权弹窗文案清晰可理解。

## 2. 固定签名证书（严禁使用 Ad-hoc 签名发布）

- **禁止**在正式或内部长期测试包中使用 `codesign --sign -`（Ad-hoc 签名）：每次重新构建都会改变二进制 `cdhash`，导致用户在 macOS **隐私与安全性** 中授予的辅助功能、输入监控、蓝牙与麦克风 TCC 权限在升级后全部失效，必须重新手动勾选。
- **必须**使用固定 **Developer ID Application** 证书签名，并启用 **Hardened Runtime**（`--options runtime`）与时间戳（`--timestamp`）。

### Tauri 2 构建配置参考

可在 CI 或本地发布环境变量中提供（**严禁将证书密码或 `.p12` 提交进 Git 仓库**）：

```bash
export APPLE_SIGNING_IDENTITY="Developer ID Application: <Your Team Name> (<TEAM_ID>)"
export APPLE_API_KEY="<KEY_ID>"
export APPLE_API_ISSUER="<ISSUER_ID>"
export APPLE_API_KEY_PATH="/secure/path/AuthKey_<KEY_ID>.p8"

# 执行签名构建（打包阶段传入 Entitlements.plist）
pnpm run tauri:build -- --target universal-apple-darwin
```

在 `apps/studio/src-tauri/tauri.conf.json` 的 `bundle.macOS` 段可指定：

```json
{
  "bundle": {
    "macOS": {
      "entitlements": "../../../packaging/macos/Entitlements.plist",
      "minimumSystemVersion": "12.0"
    }
  }
}
```

### 手动签名与公证核验命令

```bash
# 校验签名与 Hardened Runtime
codesign --verify --deep --strict --verbose=2 "MM3A Studio.app"
codesign -d --entitlements - "MM3A Studio.app"

# 提交 Apple Notary 公证并钉选票据（Staple）
xcrun notarytool submit "MM3A Studio.dmg" \
  --key "$APPLE_API_KEY_PATH" \
  --key-id "$APPLE_API_KEY" \
  --issuer "$APPLE_API_ISSUER" \
  --wait
xcrun stapler staple "MM3A Studio.dmg"

# 验证 Gatekeeper 评估通过
spctl --assess --type open --context context:primary-signature --verbose "MM3A Studio.dmg"
```

## 3. 休眠 / 唤醒 `IOKit` 重连与 `ActivationFence` 核查清单

`HID 0x4B` 无事务序号且休眠会导致 USB 枚举句柄失效，发布前须在实体 Mac 上核查以下项目：

1. **休眠前围栏触发**：监听 `NSWorkspace.willSleepNotification`，同步递增 `ActivationFence` 代际号并取消在途请求；**验证 `deactivate(oldGen)` 在非活跃态下为幂等空操作**。
2. **唤醒稳定期**：监听 `NSWorkspace.didWakeNotification`，等待至少 **`1000 ms`** 后再重新枚举 `IOUSBHostDevice` 物理祖先路径并与 CoreAudio 默认输出核对。
3. **无幽灵句柄与无崩溃**：连续执行 5 次合盖休眠 → 唤醒后，读写设备快照无 `SIGSEGV` / 挂死，且 `revision` 保持单调递增。
4. **双窗口状态一致**：唤醒后 `main` 与 `popover` 浮窗均能通过 `studio://snapshot` 同步恢复真实连接状态。
5. **原厂 `1.2.5` 安全状态保持**：休眠唤醒恢复后，`capabilities.flash_wear_on_pre_gain == true` 依然锁止高频 `HID 0x23` 音量滑块。
