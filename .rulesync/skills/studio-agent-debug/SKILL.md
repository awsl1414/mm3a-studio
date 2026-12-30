---
name: studio-agent-debug
description: 面向 Agent 开发、排查、截图与回归 apps/studio 前端 UI、双窗口（main/popover）、IPC/Store 状态与 Tauri 2 dev-debug 桌面后端的调试武器库与操作规程
---

当需要开发、排查、验证、截图或回归 `apps/studio` 前端 UI、双窗口（`main` / `popover`）、IPC/Store 状态或 Tauri 2 桌面后端时，使用本技能与项目内建的调试工具链。

## 1. 工程入口速查

- **根 `package.json`**：
  - `pnpm run verify:dist-purity`：运行 `scripts/verify_dist_purity.mjs` 生产包纯净度硬门禁
  - `pnpm run studio:debug -- <子命令> [参数]`：调用零依赖 CDP 探针 `scripts/studio-debug.mjs`
  - `pnpm run studio:debug:matrix -- [参数]`：运行多场景/语言/主题矩阵检查
  - `pnpm run studio:tauri:dev:debug`：以 `src-tauri/tauri.dev.conf.json` 与 `--features dev-debug` 启动 Tauri 2 桌面联调
- **根 `Makefile`**：
  - `make studio-dist-purity`
  - `make studio-debug-scenarios`
  - `make studio-debug-inspect ARGS="--scenario v2-full"`
  - `make studio-debug-matrix ARGS="--fail-on-error"`
  - `make studio-tauri-dev-debug`
  - `make ui-geometry-verify`（全 7 页 + 托盘浮窗真实浏览器 0 px 跳变与防溢出几何门禁）

## 2. 零依赖 CDP 探针（`scripts/studio-debug.mjs`）

`node scripts/studio-debug.mjs`（或 `pnpm run studio:debug -- ...`）直接通过 Node 原生 WebSocket 与 CDP 驱动本地无头浏览器或连接运行中的调试端口，支持 5 个子命令：

```bash
# 1. 列出全部标准预设场景
node scripts/studio-debug.mjs scenarios

# 2. 检查指定场景/窗口/语言/主题/视口并截图
node scripts/studio-debug.mjs inspect \
  --scenario v2-full \
  --window popover \
  --locale zh-CN \
  --theme light \
  --view console \
  --viewport 360x520 \
  --screenshot /tmp/mm3a-popover.png \
  --fail-on-error

# 3. 在目标页面上下文执行表达式（配合 window.__MM3A_DEV__）
node scripts/studio-debug.mjs eval --scenario stock-125 "window.__MM3A_DEV__.getState()"

# 4. 批量跑场景/语言/主题/视图矩阵并汇总错误
node scripts/studio-debug.mjs matrix --fail-on-error

# 5. 终端实时订阅 Vite Dev Bridge 事件流（零干扰观测运行中的浏览器或 Tauri Dev 窗口）
node scripts/studio-debug.mjs tail
```

常用参数：`--scenario`、`--window popover`、`--locale`、`--theme`、`--view`、`--viewport`、`--screenshot`、`--fail-on-error`。

## 3. 11 个标准预设场景与 URL Query 参数

### 预设场景速查

| 场景 ID | 覆盖状态 |
|---|---|
| `v2-full` | 自定义固件 v2-full 全能力基准态 |
| `stock-125` | 原厂 `1.2.5` 受限轨道（Flash 保护锁止） |
| `v2-lite` | 自定义固件 v2-lite 能力轨道 |
| `v2-debug` | 自定义固件 v2-debug 调试能力轨道 |
| `offline` | 设备未连接/离线态 |
| `linux-udev-denied` | Linux USB `udev` 权限缺失闭环态 |
| `community-error` | 水月雨社区 API 请求失败/错误提示态 |
| `ota-streaming` | BLE `FF15` OTA 刷机分片传输中 |
| `ota-post-commit-hold` | 收到终块确认后的 ≥5 s 保连守卫倒计时 |
| `ota-failed` | OTA 刷机失败/回滚提示态 |
| `hid-collision` | `HID 0x4B` 命令号不匹配串包告警态 |

### URL Query 参数

打开前端 dev 地址时可直接通过查询参数预设运行态：

```text
?scenario=<id>&track=<stock125|v2lite|v2full|v2debug>&locale=<zh-CN|en-US>&theme=<id>&view=<section>&latency=<ms>&bridge=<1|0>
```

## 4. 浏览器运行时句柄 `window.__MM3A_DEV__`

仅在 `import.meta.env.DEV` 下挂载，供 CDP `eval` 或 Orca Browser 交互调试调用：

- **就绪与状态查询**：`ready()`、`getState()`、`listScenarios()`、`inspectDom()`
- **场景与界面切换**：`applyScenario(id)`、`navigate(section)`、`setLocale`、`setTheme`
- **IPC 追踪与错误检查**：`getTrace`、`clearTrace`、`getErrors`、`clearErrors`
- **故障注入与延迟模拟**：`injectError`、`clearInjectedErrors`、`setLatency`
- **并发/事件/硬件状态模拟**：`emitStaleSnapshot`、`emitNavigate`、`setLinuxUsbPermission`、`triggerOtaPhase`

## 5. Vite Dev Bridge 与双窗观测总线

开发服务器内建以下桥接端点与双窗口同步通道：

- **HTTP 端点（`/__mm3a_dev/*`）**：
  - `GET /__mm3a_dev/health`：桥接健康状态探测
  - `GET /__mm3a_dev/events`：查看已记录的事件与追踪流
  - `GET /__mm3a_dev/state`：读取当前上报的应用状态快照
  - `GET /__mm3a_dev/contract`：获取内部 IPC / 调试契约摘要
  - `POST /__mm3a_dev/clear`：清空桥接缓存的事件与状态记录
- **双窗口同步通道**：`BroadcastChannel('mm3a-studio-dev-bus')`（用于在 `main` 与 `popover` 之间同步调试观测事件）
- 配合 `node scripts/studio-debug.mjs tail` 可在不抢焦点、不修改页面的前提下实时查看浏览器或 Tauri Dev 窗口的事件输出。

## 6. Tauri 2 Rust 后端 `dev-debug` 特性联调

需要联调真实 Tauri 2 壳体、双窗口生命周期、命令错误语义或合成 `.fot` 流程时，使用 `dev-debug` 特性启动：

```bash
pnpm run studio:tauri:dev:debug
# 等价于：
pnpm --filter @mm3a/studio tauri dev --config src-tauri/tauri.dev.conf.json -- --features dev-debug
# 单独运行 Rust 编译/检查时同样传递：
cargo ... --features dev-debug
```

### 4 个开发环境变量

| 变量 | 用途 |
|---|---|
| `MM3A_MOCK_TRACK=<stock125\|v2lite\|v2full\|v2debug>` | 指定启动时的模拟固件轨道 |
| `MM3A_DAEMON_ENDPOINT=<path>` | 覆盖 `mm3a-daemon` 本地 RPC 端点路径 |
| `MM3A_COMMUNITY_API_BASE=<url>` | 覆盖水月雨社区 API 基础地址（便于对接本地桩服务） |
| `MM3A_OPEN_DEVTOOLS=1` | 启动时自动打开 WebView DevTools |

### 7 个 dev-only Command（仅 `--features dev-debug` 注册）

- `dev_dump_diagnostics`：导出当前后端诊断快照
- `dev_get_trace`：读取后端调用与传输追踪记录
- `dev_clear_trace`：清空后端追踪记录
- `dev_switch_mock_track`：运行时切换 Mock 固件轨道
- `dev_inject_mock_fault`：注入模拟传输/协议/权限故障
- `dev_build_synthetic_fot`：构造合成 `.fot` 测试夹具（严禁提交任何 `.fot` 到仓库）
- `dev_control_window`：程序化控制 `main` / `popover` 窗口显隐、聚焦与定位

## 7. 与 Orca Browser 协同

需要交互式多步探索、人工核对视觉动效、实时录屏或抓包时，将 Orca Browser（`orca browser`）与 `window.__MM3A_DEV__` 组合使用：

1. 用 URL Query 参数直达目标场景与窗口，再通过 `window.__MM3A_DEV__.ready()` 确认挂载完成。
2. 用 `applyScenario(id)`、`navigate(section)`、`setLocale`、`setTheme`、`triggerOtaPhase` 等句柄切换状态，用 `getTrace` / `getErrors` 核对无异常请求或静默吞错。
3. 需要验证乱序快照丢弃、Linux 权限引导或故障恢复时，分别调用 `emitStaleSnapshot`、`setLinuxUsbPermission`、`injectError` 后复查 DOM 与 `inspectDom()`。
4. 涉及全页批量回归与像素级 0 px 跳变检查时，回到 `studio-debug.mjs matrix` 与 `make ui-geometry-verify` 获取可复现退出码与截图证据。

## 8. 不可违背的红线

- **生产包纯净度硬门禁**：严禁将 Mock、Dev Harness 或调试日志带入生产 `apps/studio/dist/`。`scripts/verify_dist_purity.mjs`（已接入 `scripts/verify.mjs` 的 `web` 验证组）会拦截以下禁用标识符及非调试构建下的 `.map` 文件：
  - `MockStudioTransport`
  - `DEV_MOCK_DEBUG_LOGS`
  - `DEV_MOCK_I2C_REGISTERS`
  - `__MM3A_DEV__`
  - `mm3a-studio-dev-bus`
  - `/__mm3a_dev/`
  - `TracingStudioTransport`
  - `installStudioDevHarness`
- **禁止放宽生产安全策略**：严禁修改生产 `tauri.conf.json` 的 CSP（如置为 `null` 或引入 `unsafe-eval`）。
- **禁止绕过硬件安全护栏**：调试模式与故障注入同样不得绕过 Flash 磨损锁止（原厂 `1.2.5`）、E-10 固件校验、BLE `FF15` 终块 ≥5 s 保连守卫及 `MSC 0xF0` / `HID 0x3A` 封锁。
- **严禁底层代号外泄至用户 UI**：调试场景名、芯片型号、内部协议寄存器与勘误代号仅限开发工具与调试视图，不得泄漏到面向普通用户的界面文案。
