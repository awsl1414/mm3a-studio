# MM3A Studio 全 5 平台系统集成与打包指南

本目录存放 `mm3a-studio` 面向 **Linux、macOS、Windows、Android 与 iOS** 五个目标平台的系统集成配置、权限清单模板、守护进程服务模板与打包说明。所有平台行为严格对齐 [docs/HARDWARE_PROTOCOL_SPEC.md](../docs/HARDWARE_PROTOCOL_SPEC.md)、[docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md) 与 [openspec/specs/studio-desktop-mobile/spec.md](../openspec/specs/studio-desktop-mobile/spec.md)。

> **硬性安全边界**：
> - 桌面与 Android USB 节点匹配必须精确锁定 **`VID 0x35D8 / PID 0x012E`** 并经过 Fail-Closed 身份门控，严禁放宽至 `0666` 或仅凭设备名称匹配。
> - `iOS` 端**仅使用纯 BLE GATT**（`00001100-...` / `0000FF12-...`），**无需 Apple MFi 认证**，禁止添加 `ExternalAccessory` 或有线 HID 权限。
> - 任何平台安装包均**不得**内置官方专有固件二进制（`*.fot` / `*.bin` / `*.elf`）。

## 5 平台能力矩阵

| 平台        | 形态                            | USB HID `0x4B`                             | UAC 1.0 音量                 | BLE GAIA / `FF15` OTA                        | `mm3a-daemon` IPC                                | 全局快捷键 / 托盘                                |
| ----------- | ------------------------------- | ------------------------------------------ | ---------------------------- | -------------------------------------------- | ------------------------------------------------ | ------------------------------------------------ |
| **Linux**   | 桌面双窗口 (`main` / `popover`) | 支持（`hidraw` + `udev` `0660`/`uaccess`） | 支持（PipeWire / ALSA）      | 支持（BlueZ / `btleplug`）                   | UDS `$XDG_RUNTIME_DIR/mm3a-daemon.sock` (`0600`) | 托盘 + XDG Portal `GlobalShortcuts` / `mm3a-cli` |
| **macOS**   | 桌面双窗口 (`main` / `popover`) | 支持（`IOKit`，须禁用 App Sandbox）        | 支持（CoreAudio）            | 支持（CoreBluetooth / `btleplug`）           | UDS `$XDG_RUNTIME_DIR/mm3a-daemon.sock` (`0600`) | 托盘 + `NSWorkspace` 休眠唤醒恢复                |
| **Windows** | 桌面双窗口 (`main` / `popover`) | 支持（免驱 `hidapi` `windows-native`）     | 支持（WASAPI `ContainerId`） | 支持（WinRT / `btleplug`）                   | Named Pipe `\\.\pipe\mm3a-daemon`                | 托盘 + 系统全局快捷键                            |
| **Android** | 移动端（Tauri 2 Mobile）        | 支持（USB OTG Host）                       | 视系统 USB Audio 路由        | 支持（BLE GATT，API 31+ `neverForLocation`） | 不适用（进程内 `mm3a-core`）                     | 无（`tray-icon` 已条件编译剥离）                 |
| **iOS**     | 移动端（Tauri 2 Mobile）        | 不支持（零 MFi）                           | 不适用                       | 支持（CoreBluetooth 纯 BLE）                 | 不适用（进程内 `mm3a-core`）                     | 无（`tray-icon` 已条件编译剥离）                 |

## 权限、签名与产物索引

| 平台目录                 | 关键配置文件                                                                                               | 核心权限 / 签名要点                                                                                                                                                  |
| ------------------------ | ---------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [linux/](./linux/)       | `70-mm3a-studio.rules`、`mm3a-daemon.service`、`WAYLAND_HOTKEYS.md`                                        | `udev` 精确匹配 `35d8:012e`（`MODE="0660", TAG+="uaccess"`，前缀 `< 73` 早于 `73-seat-late.rules`）；systemd 用户单元 `UMask=0077`；Wayland 经 Portal/CLI 绑定快捷键 |
| [macos/](./macos/)       | `Entitlements.plist`、`SIGNING_AND_NOTARIZATION.md`（plist 源见 `apps/studio/src-tauri/Info.macos.plist`） | **禁用 App Sandbox**；免费 Personal Team 固定 `Apple Development` 本地签名（免付费公证；公开发布才需 Developer ID）                                                  |
| [windows/](./windows/)   | `README.md`                                                                                                | 免驱 HID/UAC 1.0 + WinRT BLE + WebView2 运行时说明 + NSIS/MSI 打包流程                                                                                               |
| [android/](./android/)   | `AndroidManifest.mm3a-overlay.xml`、`usb_device_filter.xml`、`kotlin/`、`ANDROID_BUILD.md`                 | API 31+ `BLUETOOTH_SCAN`（`neverForLocation`）+ `BLUETOOTH_CONNECT` + `UsbManager` HID `0x4B` Kotlin 桥接（`13784:302`）                                             |
| [ios/](./ios/)           | `IOS_BUILD.md`（plist 唯一源见 `apps/studio/src-tauri/Info.ios.plist`）                                    | `NSBluetoothAlwaysUsageDescription` + 纯 BLE GATT；零 MFi、无 `ExternalAccessory`、支持免费 Personal Team 调试                                                       |
| [homebrew/](./homebrew/) | `Casks/mm3a-studio.rb`、`Formula/mm3a-cli.rb`、`README.md`（由 `scripts/render_homebrew_tap.mjs` 渲染）    | 官方 Homebrew Tap（`awsl1414/homebrew-tap`）仓内镜像与校验基准；`release.yml` 发版后自动按 `SHA256SUMS.txt` 渲染并同步                                               |

## 常用构建与配置校验命令

```bash
# 桌面端生产构建（自动按当前 OS 生成 Tauri 2 产物）
pnpm run tauri:build

# 单独构建守护进程与命令行工具
cargo build --release -p mm3a-daemon -p mm3a-cli

# 校验 packaging/ 下全部 XML / Plist 语法合法性
python3 -c "import xml.etree.ElementTree as ET, glob; [ET.parse(f) for f in sorted(glob.glob('packaging/**/*.[px][lm][ls]*', recursive=True))]"

# Linux 安装 udev 规则与用户级守护进程（需管理员权限安装 udev）
sudo install -m 0644 packaging/linux/70-mm3a-studio.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw --subsystem-match=usb
install -Dm 0644 packaging/linux/mm3a-daemon.service ~/.config/systemd/user/mm3a-daemon.service
systemctl --user daemon-reload && systemctl --user enable --now mm3a-daemon.service

# 清理过期 Rust 编译单元与孤立 worktree target 缓存（需安装 kache）
make clean-artifacts
```

## Tauri 2 Mobile 构建前置说明

`apps/studio/src-tauri/Cargo.toml` 已将 `tray-icon`、`tauri-plugin-positioner` 与 `tauri-plugin-single-instance` 隔离在 `[target.'cfg(not(any(target_os = "android", target_os = "ios")))'.dependencies]` 下。初始化移动端工程（`tauri android init` / `tauri ios init`）后，请按 [android/ANDROID_BUILD.md](./android/ANDROID_BUILD.md) 与 [ios/IOS_BUILD.md](./ios/IOS_BUILD.md) 合并对应 overlay 权限与资源文件。
