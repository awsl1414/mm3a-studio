# Windows 10 / 11 系统集成与打包说明

本文档说明 `MM3A Studio` 在 Windows 10（19041+）与 Windows 11（x64 / ARM64）上的免驱硬件通信、守护进程 IPC、安装包产物与 WebView2 运行时依赖要求。

## 1. 硬件通道与系统依赖（免驱动）

| 通道                      | 实现方式                                      | Windows 系统要求                                                                                 |
| ------------------------- | --------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| **USB HID `0x4B`**        | `hidapi`（`windows-native`）+ `SetupAPI`      | 系统自带通用 HID 驱动，**无需 Zadig / WinUSB 替换驱动**                                          |
| **USB 音频 (UAC 1.0)**    | `WASAPI` `IMMDeviceEnumerator`                | 系统自带 `usbaudio.sys`，支持 24-bit/96 kHz（真实规格为 **UAC 1.0**，见勘误 E-05）               |
| **物理身份门控**          | `PKEY_Device_ContainerId` / `SetupAPI` 父节点 | Fail-Closed 验证默认音频输出与 `VID_35D8&PID_012E` HID 节点（含 `[0x85, 0x4B]`）同属一台物理设备 |
| **BLE GAIA / `FF15` OTA** | WinRT Bluetooth LE（`btleplug`）              | 需要支持 BLE 4.2+ 的蓝牙适配器与系统蓝牙权限                                                     |
| **桌面渲染运行时**        | Microsoft Edge WebView2                       | Windows 11 内置；Windows 10 由 NSIS/MSI 安装器自动引导下载或离线随包安装                         |

> **切勿替换 USB 驱动**：请勿使用 Zadig 将 MM3A 的 HID 接口替换为 WinUSB，否则会破坏系统标准 HID `0x4B` 枚举以及浏览器/桌面工具兼容。

## 2. 本地守护进程 Named Pipe 端点

- **固定命名管道路径**：`\\.\pipe\mm3a-daemon`（与 `crates/mm3a-daemon` 及 `mm3a-cli` 唯一约定）。
- **协议格式**：NDJSON JSON-RPC 2.0（严格对齐 `api/daemon-rpc/rpc.schema.json` `schemaVersion: "1.0.0"`）。
- **单拥有者保障**：桌面双窗口（`main` / `popover`）、`mm3a-cli --backend daemon` 与自动化触发共享同一 `mm3a-daemon` 管道访问设备。
- **使用浏览器 WebHID 时注意**：请勿同时在 Chrome/Edge 中打开网页版 MOONDROP Hub 占用 `HID 0x4B`；若 `mm3a-core` 检测到异常命令回包，会显式报告 `HidCommandCollision` 提示关闭网页端。

## 3. NSIS / MSI 安装包与 WebView2 配置

Tauri 2 默认同时支持 **NSIS（`*-setup.exe`）** 与 **WiX MSI（`*.msi`）**：

```powershell
# 在 Windows 构建机安装依赖并构建桌面安装包与 CLI/守护进程
pnpm install --frozen-lockfile
pnpm run tauri:build
cargo build --release -p mm3a-daemon -p mm3a-cli
```

- **WebView2 安装策略（`bundle.windows.webviewInstallMode`）**：
  - 在线轻量包：推荐使用默认 `downloadBootstrapper`（体积最小，安装时按需拉取 Evergreen WebView2）；
  - 离线完整包：如需在无外网环境部署，可改为 `offlineInstaller`。
- **代码签名建议**：发布前使用 EV/OV 代码签名证书对主程序、`mm3a-daemon.exe`、`mm3a-cli.exe` 及 NSIS/MSI 安装包执行 Authenticode 签名与时间戳，避免 SmartScreen 误报。
- **目录与缓存清理**：使用 `kache`（根目录已配 `.kache.toml`）或 `cargo clean` 清理过期编译单元。

## 4. 打包后核查清单

1. **纯净 Windows 10 虚拟机测试**：确认安装器正确拉起 WebView2、创建桌面/开始菜单快捷方式且无缺失 VCRUNTIME DLL。
2. **双窗口与托盘行为**：确认关闭 `main` 窗口时默认最小化至系统托盘；点击托盘图标正常唤起 `popover` 且无 180 ms 竞态闪退。
3. **USB 热插拔与权限**：在非管理员标准账户下确认免驱访问 `VID_35D8&PID_012E` 正常，原厂 `1.2.5` 下高频 `HID 0x23` 滑块保持锁止。
4. **BLE 权限与配对提示**：确认系统设置中蓝牙可用，可扫描到含 `00001100-...` / `0000FF12-...` 服务 UUID 的 MM3A。
5. **UAC 1.0 音量与防爆音**：在 `v2-lite` / `v2-full` 固件下验证 Windows 任务栏音量滑块与静音键（待真机 Phase 1 签收）。
