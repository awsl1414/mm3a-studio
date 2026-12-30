# studio-full-experience-and-packaging Specification

## Purpose

定义 `apps/studio` 生产态真实控制器挂载、全功能双语工作台视图（房间校准 AutoEQ、社区账号互动、安全 BLE `FF15` OTA 与回滚、免拆机调试台与安全确认）、全 5 平台打包集成以及实体 MM3A 音箱 Phase 0/1/2 真机验证 SOP 规范。

## Requirements

### Requirement: apps/studio 生产构建必须真实挂载控制器并严格 Fail-Closed 初始化
`apps/studio/src-tauri` SHALL 在生产构建中真实挂载 `Mm3aController`（或经 `DaemonRpcBackend` 连接 `mm3a-daemon`），严禁将 Mock 设备状态或调试桩代码编入生产包。
- 在未检测到并通过 Fail-Closed 身份门控校验的实体 MM3A 前，后端 MUST 返回 `connected: false` 且 `track` 保守为 `FirmwareTrack::Stock125`（锁定高频 `HID 0x23` 音量拖动）。
- 扩展后的 `StudioSnapshotDto` 与新增 Command/Event MUST 同步覆盖 `studio-contract.fixture.json` 的 Rust 单测与前端 Vitest 双向校验。

#### Scenario: 无实体设备时生产构建以保守 Stock125 未连接态启动
- **WHEN** 生产构建的 `apps/studio` 在未连接 MM3A 硬件的主机上启动并拉取初始快照
- **THEN** 快照 MUST 报告 `connected: false`、`capabilities.track == "stock_125"` 且高频 `0x23` 音量控件保持锁定状态

### Requirement: 前端双窗口必须交付全功能双语工作台与严格硬件安全交互
`apps/studio`（Svelte 5 Runes + 多 Store + DI）SHALL 交付覆盖 `zh-CN` 与 `en-US`（Store 零缓存预渲染译文）的完整功能视图，且所有控件可用态 100% 由 `capabilities.*` 驱动：
- 房间校准与 AutoEQ 面板（频响导入/目标曲线求解/RBJ 响应预览/Equalizer APO 与 REW 双向导入导出）；
- 水月雨社区面板（四区域切换、账号登录同步、社区 PEQ 搜索试听一键应用、点赞收藏发布与 E-10 拦截提示）；
- 安全 BLE `FF15` OTA 与回滚向导（离线 `.fot` 构建、5 项默认未勾选安全确认清单、实时进度条与收到 `90 8B FF` 后 ≥ 5 s 不可取消保连倒计时）；
- 免拆机调试台（环形日志、受控 `ACM8625S` I2C 读写与分频保护确认、只读 RAM 快照）、一拖二 Labs 互斥提示及 `HID 0x05` 二次危险确认弹窗。

#### Scenario: OTA 向导 5 项安全清单默认未勾选且严禁绕过 857,088 B 校验
- **WHEN** 用户打开安全 OTA 刷机向导并载入非法的 `1.2.2`（`1,701,412 B`）文件或尚未勾选全部 5 项安全确认
- **THEN** 开始刷机按钮 MUST 保持禁用状态并显示精确本地化拦截原因

#### Scenario: 原厂 HID 0x05 触发前强制弹出二次危险确认
- **WHEN** 用户在调试台或蓝牙管理页点击“清除配对并关机”操作
- **THEN** 前端 MUST 弹出包含“清空蓝牙配对表并立即关机（勘误 E-11）”警示的二次确认弹窗，未显式确认绝不调用后端 Command

### Requirement: 全 5 平台打包配置与真机 Phase 0/1/2 验证 SOP 必须完整可复现
项目 SHALL 为 5 个目标平台提供可复现的打包与系统权限配置，并交付实体 MM3A 音箱真机验证 SOP：
- Linux 提供 `udev` 非 root 规则（`35d8:012e`, `MODE="0660", TAG+="uaccess"`）与 Wayland 快捷键经 Portal/`mm3a-cli` 指南；
- macOS 提供禁用 App Sandbox 的 `Entitlements.plist` 与固定签名证书指引；
- Windows 提供打包与 WASAPI 物理祖先校验配置；
- Android（BLE + USB OTG HID）与 iOS（纯 BLE GATT，零 MFi）提供 Tauri 2 Mobile 配置并条件排除桌面托盘依赖；
- 真机验证 SOP MUST 分层定义 Phase 0（原厂零写入）、Phase 1（`v2-lite` 与回滚）与 Phase 2（`v2-full` + `v2.1`）逐项验收与回滚判据，严禁以离线仿真冒充实机签收。

#### Scenario: 移动端与桌面端权限配置满足各自平台安全边界
- **WHEN** 检查 5 端打包配置清单与 `tauri.conf.json`
- **THEN** macOS entitlements MUST 不启用 App Sandbox、Linux `udev` 规则 MUST 精确匹配 `35d8:012e`、iOS 清单 MUST 仅声明 BLE 权限且零 MFi 声明、`tauri.conf.json` MUST 保留无 `unsafe-eval` 的严格 CSP
