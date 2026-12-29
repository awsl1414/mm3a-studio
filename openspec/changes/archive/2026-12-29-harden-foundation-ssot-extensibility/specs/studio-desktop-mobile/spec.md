# Spec Delta: Studio Desktop Dual-Window and Mobile App

## Purpose

定义 `apps/studio`（Tauri 2 + Svelte 5）在桌面双窗口（`main` / `popover`）与 Android/iOS 移动端上的强类型 DTO 统一、多 Store 与依赖注入架构、硬件安全交互（防 Flash 磨损与 BLE `FF15` OTA 清单）、双窗口稳定性、最小权限安全策略以及全主题/移动端适配规范。

## ADDED Requirements

### Requirement: Tauri 后端必须复用 Rust 核心 DTO 并输出结构化错误与单调修订号
`apps/studio/src-tauri` SHALL 直接依赖 `mm3a-protocol`、`mm3a-core` 与 `mm3a-fot`，彻底移除平行业务模型。
- 快照 DTO MUST 包含单调递增的 `revision: u64`、`capabilities: DeviceCapabilities`、`platform: PlatformCapabilities` 与来自 `mm3a-protocol` 的设备状态字段。
- 所有 Tauri Command MUST 返回结构化 `CommandError`（`{ code, message, recoverable, details? }`），禁止吞掉底层硬件错误或回退假默认值。
- `tray-icon` 及桌面专属插件（`single-instance`、`positioner`）MUST 仅在桌面目标（`not(any(target_os = "android", target_os = "ios"))`）条件编译。

#### Scenario: 移动端构建不包含桌面托盘依赖
- **WHEN** 面向 Android 或 iOS 目标编译 `apps/studio/src-tauri`
- **THEN** 桌面专属托盘与单实例插件 MUST 被条件编译排除，且核心协议与控制 Command 完整保留

### Requirement: 双窗口生命周期与事件同步必须无竞态且最小权限
`apps/studio` MUST 保障 `main` 与 `popover` 双窗口在 macOS、Windows 与 Linux 上的稳定交互与安全边界。
- 前端初始化 MUST 先完成 `studio://snapshot` 事件监听注册，再调用 `get_studio_snapshot()`，并按 `revision` 丢弃过期快照。
- `main` 窗口在开启最小化到托盘时收到 `CloseRequested` MUST 拦截关闭并隐藏窗口而非退出进程。
- `popover` 托盘浮窗对 `Focused(false)` MUST 执行防抖与托盘点击去重，避免点击托盘图标时闪退重开。
- `tauri.conf.json` MUST 配置严格 CSP（禁止 `unsafe-eval`）并按窗口最小化授予 Capability 权限。

#### Scenario: 快照事件早于初始拉取返回时不发生状态回退
- **WHEN** 前端先注册事件监听收到 `revision = 5` 的推送，随后初始 `get_studio_snapshot()` 返回较旧的 `revision = 4`
- **THEN** Store MUST 保留 `revision = 5` 的状态而不被旧快照覆盖

### Requirement: 前端状态管理必须拆分为多 Store、支持 Transport DI 且无隐式响应式陷阱
`apps/studio/src/lib/` SHALL 将单一大文件 `studio.svelte.ts` 拆分为职责清晰的多 Store 模块，并与 Tauri 运行时解耦。
- MUST 提供统一的 `StudioTransport` 接口及生产（Tauri IPC）/ 预览测试（Mock）双实现注入。
- 涉及主题同步或持久化的 `$effect` MUST 避免隐式追踪 `theme` 导致的循环/冗余触发。
- 所有组件颜色 MUST 100% 使用 `app.css` 语义 CSS 变量，同时适配 `starlight-monitor`、`sakura-sky` 与 `vdsf-overdrive` 三套主题；移动端视图 MUST 正确适配 `env(safe-area-inset-*)` 安全区。

#### Scenario: 浏览器预览与 Vitest 单元测试无需真实 Tauri 运行时
- **WHEN** 在 Vitest 中使用 `MockStudioTransport` 挂载设备与 OTA Store
- **THEN** 测试套件 MUST 能在无 Tauri 原生窗口下确定性验证状态变更、错误展示与防磨损逻辑

### Requirement: UI 必须硬锁止原厂 Flash 磨损滑块并强制 BLE FF15 OTA 安全清单
前端交互 MUST 在视觉与操作层面兜底 ADR-002 与 ADR-005 硬件安全铁律。
- 当 `capabilities.flash_wear_on_pre_gain == true`（原厂 `1.2.5`）时，控制台高频音量滑块 MUST 处于禁用锁止态并展示 Flash 磨损保护说明，严禁发送高频 `HID 0x23`。
- `FirmwareView` 的 BLE `FF15` 安全刷机清单全部确认项（蓝牙模式、已拔除 USB-C 线、交流供电稳定、理解 `90 8B FF` 后保持连接 `>= 5 s`）MUST 默认**全部未勾选**；在任一项未勾选或本地 `.fot` 未通过校验前，刷写按钮 MUST 不可触发。

#### Scenario: 原厂 1.2.5 模式下用户无法拖动高频音量滑块
- **WHEN** 设备能力位图指示 `flash_wear_on_pre_gain = true`
- **THEN** 控制台音量滑块 MUST 禁用且不发出任何 `HID 0x23` 写入请求

#### Scenario: OTA 安全清单任一项未勾选时禁止启动刷写
- **WHEN** 用户打开 `FirmwareView` 加载有效 `.fot` 但未手动勾选全部 4 项安全前提
- **THEN** “开始安全 BLE 刷机”按钮 MUST 保持禁用状态
