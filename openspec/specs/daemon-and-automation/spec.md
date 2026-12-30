# daemon-and-automation Specification

## Purpose

定义本地单拥有者守护进程（`mm3a-daemon`）、`api/daemon-rpc/rpc.schema.json` 完整跨进程契约、`mm3a-core` 场景自动触发与调试护栏、`mm3a-community` 安全凭据存储抽象（`CredentialStore`）以及 `mm3a-cli` 全能力子命令树的行为规范。

## Requirements

### Requirement: api/daemon-rpc/rpc.schema.json 与 mm3a-daemon 必须提供跨平台 NDJSON JSON-RPC 2.0 传输
`api/daemon-rpc/rpc.schema.json`（`schemaVersion: "1.0.0"`）与 `crates/mm3a-daemon` SHALL 向后兼容覆盖健康检查、基础与 `v2.1` 设备控制、PEQ/AutoEQ/APO-REW、OTA 状态、受控调试台及事件订阅方法。
- `mm3a-daemon` MUST 在 Linux/macOS 监听权限 `0600` 的 Unix Domain Socket（`$XDG_RUNTIME_DIR/mm3a-daemon.sock` 或 `/tmp/mm3a-daemon.sock`），在 Windows 监听 Named Pipe（`\\.\pipe\mm3a-daemon`），采用 NDJSON 逐行帧协议。

#### Scenario: 守护进程响应 NDJSON 健康检查与状态查询
- **WHEN** 客户端向守护进程端点发送 `daemon.ping`、`daemon.health` 或 `daemon.status` NDJSON 请求
- **THEN** 守护进程 MUST 返回符合 `schemaVersion: "1.0.0"` 的响应帧，包含 `ok: true` 与当前单调 `revision`

### Requirement: mm3a-daemon 必须执行单拥有者串行调度、乐观版本校验与危险方法拦截
`mm3a-daemon` SHALL 仅持有唯一 `Mm3aController` 将并发客户端请求严格串行化，维护单调递增 `revision`，并通过订阅机制推送状态事件。
- 写请求携带过期的 `expectedRevision` 时 MUST 拒绝并返回 `INVALID_ARGS`；永久禁止暴露 `HID 0x3A`/`MSC 0xF0` 有线刷机；`device.clear_bt_pair_and_power_off` MUST 要求显式 `confirmed: true`。

#### Scenario: 多客户端并发调用守护进程时严格串行并按 revision 拦截陈旧写请求
- **WHEN** `mm3a-cli` 与桌面双窗口同时向 `mm3a-daemon` 发起请求，其中一个写请求携带过期的 `expectedRevision`
- **THEN** 守护进程 MUST 串行执行有效请求并递增 `revision`，同时对过期 `expectedRevision` 请求立即返回 `INVALID_ARGS` 错误

#### Scenario: 未携带显式 confirmed=true 调用清配对关机方法被拒绝
- **WHEN** 客户端调用 `device.clear_bt_pair_and_power_off` 但缺少 `confirmed: true`
- **THEN** 守护进程 MUST 拒绝执行 `HID 0x05` 并返回结构化 `INVALID_ARGS` 错误

### Requirement: mm3a-core 必须实现热插拔发现、场景自动触发、一拖二 Labs 互斥与受控 ACM8625S I2C 护栏
`mm3a-core` SHALL 在单拥有者控制器基础上提供热插拔发现与休眠恢复调度（唤醒后 `1000 ms` 重采身份）、与平台解耦的场景自动触发引擎（支持前台应用、音频输出与时间条件及冷却期）、蓝牙一拖二 Labs 互斥门控（强制关闭 Sony LDAC），以及免拆机调试台 `ACM8625S` I2C 护栏（仅放行 `0x58`/`0x5C`，硬拦截分频区、单独反相 Ch1/Ch2 与抬高保护 DRC 阈值）。

#### Scenario: 受控 ACM8625S 调试护栏阻断破坏分频或单独反相的写入
- **WHEN** 调试台通过 `debug.acm_i2c_write` 尝试写入非法 I2C 地址、单独反相 Ch1 高音混音系数或抬高 `Page 0x05` 保护 DRC 阈值
- **THEN** `mm3a-core` MUST 在下发硬件前拦截并返回显式安全拒绝错误

#### Scenario: 场景自动触发引擎按优先级与冷却期执行预设切换
- **WHEN** 前台应用匹配已启用的场景规则且距离上次触发超过冷却期
- **THEN** 自动化引擎 MUST 产出对应动作并通过 `Mm3aController` 串行执行，同时发布 `automation.rule_triggered` 事件

### Requirement: mm3a-community 必须通过安全凭据存储抽象隔离账号凭据
`mm3a-community` SHALL 定义 `CredentialStore` 抽象，提供系统凭据库适配与权限 `0600` 的独立隔离文件回退，禁止将 Access/Refresh Token 或账号密码写入普通偏好 JSON 或诊断日志；所有凭据结构 MUST 实现脱敏 `Debug`。

#### Scenario: 社区凭据存储与日志脱敏验证
- **WHEN** 账号登录或 Token 自动刷新完成并持久化至 `CredentialStore`
- **THEN** 凭据文件权限（Unix）MUST 为 `0600` 且格式化 `Debug` 输出中 MUST 不包含真实 Token 明文

### Requirement: mm3a-cli 必须暴露完整子命令树并严格遵守 api/cli-json 1.0.0 信封与退出码
`mm3a-cli` SHALL 提供 `device`、`peq`、`fot`、`community` 与 `daemon` 五大子命令树，全面打通 `DirectBackend`、`DaemonRpcBackend` 与 `MockBackend`，所有 `--json` 输出 MUST 符合 `api/cli-json/envelope.schema.json`（`schemaVersion: "1.0.0"`）与 11 个稳定错误码及退出码 `1..11`。

#### Scenario: CLI 经 DaemonRpcBackend 执行设备控制与 AutoEQ 命令返回标准 1.0.0 信封
- **WHEN** 用户在守护进程运行状态下执行 `mm3a-cli --json device vu` 或 `mm3a-cli --json peq import-apo <file>`
- **THEN** CLI MUST 输出 `schemaVersion: "1.0.0"`、`ok: true` 及对应 `data` 字段，且进程退出码为 `0`
