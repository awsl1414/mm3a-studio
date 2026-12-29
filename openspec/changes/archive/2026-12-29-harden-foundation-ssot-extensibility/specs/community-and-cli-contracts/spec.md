# Spec Delta: Community API, CLI JSON, and Daemon RPC Contracts

## Purpose

确立水月雨官方社区 REST API（`api/moondrop-community/`）、`mm3a-cli --json` 稳定输出与错误码（`api/cli-json/`）以及未来本地单拥有者守护进程跨进程协议（`api/daemon-rpc/`）的 API-First 权威契约，确保外部集成与自动化调用零歧义、零静默吞错。

## ADDED Requirements

### Requirement: 水月雨官方社区 REST API 必须以 OpenAPI 3.1 契约为唯一真相源
`api/moondrop-community/openapi.json` SHALL 完整建模 `cn`/`global`/`hmt`/`jp` 四区域与 `{host}api/{version}/{path}` 规则、账号认证与过期前 5 分钟刷新、社区 PEQ 与互动端点、参考曲线端点；`mm3a-community` 的 `reqwest`（`rustls`）MUST 置于可选 `client` feature 下且所有契约零真实凭据。

#### Scenario: 多区域登录与提前刷新遵循契约定义
- **WHEN** `mm3a-community` 在 `cn` 与 `global` 区域切换并检测到 Token 距离过期不足 5 分钟
- **THEN** 客户端 MUST 按契约拼装对应区域基址与 `/account/refresh` 请求，并在刷新失败时显式透传错误

### Requirement: 社区 OTA 目录发现必须强制声明并执行 E-10 误标拦截
`api/moondrop-community/openapi.json` 的 `cdn-service` OTA 发现端点与 `mm3a-community` 客户端 MUST 显式实施勘误 E-10 门禁，强制拦截官方目录误标的 `1.2.2`（`1,701,412 B` 高通固件），仅放行符合 `857,088 B`、`FOT\0`、`QUEN` 与 `0xC6A3A868` 的有效镜像。

#### Scenario: 社区 OTA 清单自动拦截误标 1.2.2 条目
- **WHEN** `cdn-service` 返回的 `ota-configs/all` 列表中包含版本 `1.2.2`（`1,701,412 B` 高通固件）
- **THEN** 过滤器 MUST 将其归入拒收列表并附带勘误 E-10 说明，严禁暴露给刷机入口

### Requirement: mm3a-cli --json 必须输出版本化稳定信封与确定性错误码
`api/cli-json/envelope.schema.json` 与 `error-codes.schema.json` SHALL 约束 `mm3a-cli --json` 必含 `schemaVersion: "1.0.0"`、`ok`、`command` 及互斥的 `data`/`error`（含稳定错误码枚举与 `recoverable`），且 CLI SHALL 经 `DeviceBackend` 抽象统一输出格式。

#### Scenario: CLI 遇到原厂 Flash 磨损拦截时返回结构化错误信封
- **WHEN** 脚本在原厂 `1.2.5` 设备上调用 `mm3a-cli --json` 触发被禁止的交互式 `PRE_GAIN` 音量写入
- **THEN** CLI MUST 输出 `ok: false`、`schemaVersion: "1.0.0"` 与 `error.code: "FLASH_PROTECTION_BLOCKED"`，且返回非零退出码

### Requirement: 本地单拥有者守护进程 RPC 必须定义版本化 JSON-RPC 与事件推送信封
`api/daemon-rpc/rpc.schema.json` SHALL 为跨进程通信（Unix Domain Socket / Windows Named Pipe）定义携带 `schemaVersion`、`revision` 与稳定错误码的请求、响应及事件推送信封，覆盖设备快照、控制命令与 OTA 进度订阅。

#### Scenario: CLI 与桌面浮窗通过同一守护进程契约订阅设备状态
- **WHEN** 多个本地客户端按 `api/daemon-rpc/rpc.schema.json` 向守护进程发送快照订阅与写操作请求
- **THEN** 所有请求 MUST 由单拥有者串行执行并通过带单调 `revision` 的事件帧广播最新快照
