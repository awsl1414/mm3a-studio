# studio-desktop-mobile Specification

## Purpose

定义 `apps/studio`（Tauri 2 + Svelte 5）在桌面三窗口（`main` / `popover` / 按需 `mascot`）与 Android/iOS 移动端上的强类型 DTO 统一、多 Store 与依赖注入架构、硬件安全交互（防 Flash 磨损与 BLE `FF15` OTA 清单）、跨窗口稳定性、最小权限安全策略、旗舰声学伙伴、跨平台开机自启、高频遥测事件频道以及全主题/移动端适配规范。

## Requirements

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

### Requirement: 桌面端必须内置三位原创透明 WebP 旗舰声学伙伴并受纯净模式与能力门控约束
`apps/studio` SHALL 默认内置三位原创透明 WebP 声学伙伴（`mia` 星月·米娅、`haru` 樱羽·小晴、`luna` 夜航·露娜），每位伙伴均包含 11 张透明 WebP 资产（2 张侧栏半身像 `portrait-*` 与 9 张桌宠姿态 `pet-*`，位于 `apps/studio/src/assets/mascot/{mia,haru,luna}/`）。
- 桌面端按需懒创建的第三透明窗口 `mascot` MUST 维持无边框、纯 Alpha 透明且严禁施加 macOS 原生液态玻璃材质。
- 桌宠右键与交互设备动作 MUST 严格受 `DeviceCapabilities` 门控，严禁暴露高危清配对关机指令，且开启“纯净监听模式”时 MUST 收起侧栏立绘并销毁独立 `mascot` 窗口。
- 严禁在仓库中提交任何官方受版权保护立绘、商图或语音切片。

#### Scenario: 切换旗舰伙伴或开启纯净监听模式时保持零官方版权依赖与窗口收敛
- **WHEN** 用户在偏好设置中切换 `mia` / `haru` / `luna` 或开启“纯净监听模式”
- **THEN** 前端 MUST 仅加载本地原创透明 WebP 资产或用户本地合规导入图片；开启纯净模式后 `mascot` 窗口 MUST 被关闭且不残留后台粒子循环

### Requirement: 桌面端开机自启必须通过真实跨平台原生机制原子落盘并支持失败回滚
`apps/studio/src-tauri/src/autostart.rs` SHALL 在三个桌面平台实现真实的开机自启同步，并由 `spawn_blocking` 异步执行以避免阻塞运行时线程。
- macOS MUST 原子管理 `~/Library/LaunchAgents/com.mm3a.studio.plist`（同目录临时文件、`sync_all` 后原子重命名）。
- Windows MUST 无 `unsafe` 维护 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的 `"MM3A Studio"` 键值。
- Linux MUST 原子维护 `$XDG_CONFIG_HOME/autostart/mm3a-studio.desktop`。
- 当系统写入失败时，偏好服务 MUST 将 `launch_at_login` 回滚至变更前状态，并将真实 OS 错误以结构化 `CommandError` 透传前端，严禁静默吞错。

#### Scenario: 开机自启写入失败时自动回滚偏好状态
- **WHEN** 用户切换 `launch_at_login` 且底层操作系统拒绝写入 LaunchAgent、注册表或 `.desktop` 文件
- **THEN** 后端 MUST 回滚已保存的 `launch_at_login` 值至操作前状态并返回结构化 `CommandError`

### Requirement: 高频 VU 电平遥测必须使用独立事件频道与全量快照解耦
`apps/studio` SHALL 将高频硬件 VU 电平遥测（`studio://vu-telemetry`）与低频全量设备快照（`studio://snapshot`）物理隔离，避免高频电平刷新触发全量快照序列化与无关视图重绘。
- 后端 `apps/studio/src-tauri/src/commands.rs` MUST 通过 `VU_TELEMETRY_EVENT = "studio://vu-telemetry"` 独立派发 VU 遥测负载。
- 前端 `apps/studio/src/lib/transport.ts` MUST 通过 `VU_TELEMETRY_EVENT_NAME = "studio://vu-telemetry"` 订阅该频道，仅局部更新电平与相关视觉响应，不得递增全量快照 `revision`。

#### Scenario: 持续推送 VU 电平期间不触发全量快照重绘
- **WHEN** 后端以 20–50 Hz 持续发送 `studio://vu-telemetry` 事件且设备控制状态未变化
- **THEN** 前端 MUST 仅更新 VU 遥测消费状态而不改写全量快照 `revision` 或干扰正在编辑的控件草稿

### Requirement: 全端 GitHub Releases 自升级必须支持双轨验签与 OTA 期间硬拦截
`apps/studio` SHALL 集成基于 GitHub Releases 与 `latest.json` 清单的全端应用自升级机制（桌面端 `tauri-plugin-updater` + Ed25519 Minisign 验签，移动端检新与更新引导）：
- 桌面端 MUST 支持 `Stable` / `Pre-release` 双轨切换，并在 `.github/workflows/release.yml` 自动产出带签名 `latest.json`；
- 在 BLE `FF15` OTA 刷机活跃期间，应用升级安装与重启动作 MUST 被硬拦截，严禁中断固件刷写或破坏 `>= 5 s` 保连窗口；
- 前端 `DeviceStore` 对快速输入源切换 MUST 执行 `120 ms` 意图合并防抖，且单次 `ble_timeout` 不得触发 `150 ms` 盲刷新抢锁。

#### Scenario: BLE OTA 刷机活跃期间阻断应用自升级安装
- **WHEN** 检测到 `otaActive == true` 时用户或自动检查触发应用更新安装
- **THEN** 更新器 MUST 硬拦截并返回结构化阻断错误，绝不终止当前 BLE OTA 会话
