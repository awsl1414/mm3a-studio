---
name: studio-agent-debug
description: 面向 Agent 开发、排查、截图与回归 apps/studio 前端 UI、双窗口（main/popover）、IPC/Store 状态与 Tauri 2 dev-debug 桌面后端的调试武器库与操作规程
---

当需要开发、排查、验证、截图或回归 `apps/studio` 前端 UI、双窗口（`main` / `popover`）、IPC/Store 状态或 Tauri 2 桌面后端时，使用本技能与项目内建的调试工具链。

## 1. 工程入口速查

- **根 `package.json`**：
  - `pnpm run verify:dist-purity`：运行 `scripts/verify_dist_purity.mjs` 生产包纯净度硬门禁
  - `pnpm run verify:ui-native`：运行原生 macOS Tauri 三窗自动化验证并自动串联确定性像素门禁（强制 `MM3A_MOCK_TRACK=v2full`）
  - `pnpm run verify:ui-ai-audit -- --report <path>`：对原生截图执行零依赖确定性像素门禁并产出 `agent-review-bundle.json` 供 Agent `read_file` 复审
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
  - `make ui-native-verify`（原生 macOS 三窗实拍验证 + CoreGraphics 窗口硬断言 + 确定性像素门禁）
  - `make ui-ai-audit ARGS="--dir <dir>"`（零依赖像素门禁与 Agent 审查包 JSON 生成）

## 2. 零依赖 CDP 探针与 Agent 一线调试 CLI（`scripts/studio-debug.mjs`）

`node scripts/studio-debug.mjs`（或 `pnpm run studio:debug -- ...`）直接通过 Node 原生 WebSocket / HTTP 驱动无头浏览器或连接 Vite Dev Bridge，全部 JSON 输出均经强脱敏过滤（屏蔽 `apiKey` / `token` / `password` / `Bearer ` / `sk-*` / `AIzaSy*`），支持 10 个子命令：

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
node scripts/studio-debug.mjs eval --scenario stock-125 --expr "window.__MM3A_DEV__.getState()"

# 4. 批量跑场景/语言/主题/视图矩阵并汇总错误
node scripts/studio-debug.mjs matrix --fail-on-error

# 5. 终端实时查询或清空 Vite Dev Bridge（/__mm3a_dev/*）
node scripts/studio-debug.mjs tail

# 6. 下发复合测试场景预设（v2full-18band / ios-mobile / christmas-egg / ota-hold-5s 或任意 JSON）
node scripts/studio-debug.mjs scenario v2full-18band
node scripts/studio-debug.mjs scenario '{"track":"V2Full","peqBandCount":18,"platformOverride":"ios-mobile"}'

# 7. 下发一次性不可立即触发事件（节日礼盒/米娅离位/OTA 阶段瞬移/存储维护/通知/唤醒重连）
node scripts/studio-debug.mjs trigger festival_drop '{"festivalId":"christmas","count":6}'
node scripts/studio-debug.mjs trigger ota_dry_run '{"phase":"post_commit_hold"}'

# 8. 运行时不变量门禁（0 错误 / 0 溢出 / localStorage 仅 boot-hint / 0 密钥泄漏；失败返回非 0 退出码）
node scripts/studio-debug.mjs invariants

# 9. 查看 L1/L2/L3 脱敏存储统计与维护报告（可选 --mode refresh|run_gc|aggressive_gc|reset_prompts）
node scripts/studio-debug.mjs inspect-storage --mode run_gc

# 10. 计算最近两次追踪快照的结构化 JSON diff（无需通读完整快照）
node scripts/studio-debug.mjs diff-snapshot
```

常用参数：`--url`、`--window`、`--via <bridge|cdp>`、`--scenario`、`--locale`、`--theme`、`--view`、`--viewport`、`--screenshot`、`--fail-on-error`、`--mode`。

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

## 5. 双通道调试台（人工 `⌘⇧D` Dev Lab + Vite Dev Bridge 观测总线）

调试能力严格限定于非正式环境（`import.meta.env.DEV` 动态导入 + Vite `apply: 'serve'` 插件），包含双通道：

- **人工交互通道（`⌘⇧D` / `Ctrl+Shift+D` 呼出 `DevLabDrawer`）**：8 模块调试抽屉，由 `devLabEngine` 驱动，覆盖设备/轨道/18 段 PEQ/虚拟 VU、跨平台预设（macOS/Windows/Linux/iOS/Android/Tablet）、虚拟时钟与 15 节日彩蛋、氛围特效、米娅表情/离位演出、OTA 干跑阶段瞬移、AI/社区边界与存储维护 GC，以及运行时不变量体检。
- **Agent 结构化调试桥（`/__mm3a_debug/*`，仅限回环同源且全量强脱敏）**：
  - `POST /__mm3a_debug/scenario`：下发复合场景预设或 JSON 载荷，返回结构化回执与前后状态 diff
  - `POST /__mm3a_debug/trigger`：下发一次性事件触发（`festival_drop` / `mascot_departure` / `ota_dry_run` / `storage_maintenance` / `system_notification` / `hardware_fault` 等）
  - `GET /__mm3a_debug/invariants`：拉取运行时不变量体检报告（支持前端 `POST` 上报与桥接遥测兜底）
  - `GET /__mm3a_debug/diff-snapshot`：基于最近两次追踪快照自动计算结构化字段 diff
- **遥测观测端点（`/__mm3a_dev/*`）与双窗总线**：
  - `GET /__mm3a_dev/health`、`GET /__mm3a_dev/events`、`GET /__mm3a_dev/state`、`GET /__mm3a_dev/contract`、`POST /__mm3a_dev/clear`
  - `BroadcastChannel('mm3a-studio-dev-bus')` 用于在 `main` 与 `popover` 之间同步调试观测事件，配合 `node scripts/studio-debug.mjs tail` 零干扰观测。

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

- **生产包纯净度硬门禁（调试功能仅限非正式环境）**：严禁将 Mock、Dev Harness、Dev Lab 或调试日志带入生产 `apps/studio/dist/`。`scripts/verify_dist_purity.mjs`（已接入 `scripts/verify.mjs` 的 `web` 验证组）会断层扫描所有 `.js`/`.mjs`/`.html`/`.css` 产物，拦截以下禁用符号及非调试构建下的 `.map` 文件：
  - `MockStudioTransport`、`TracingStudioTransport`、`installStudioDevHarness`
  - `DEV_MOCK_DEBUG_LOGS`、`DEV_MOCK_I2C_REGISTERS`、`DEV_LAB_OTA_DRY_RUN`
  - `__MM3A_DEV__`、`mm3a-studio-dev-bus`、`/__mm3a_dev/`、`__mm3a_debug`
  - `DevLabDrawer`、`dev-lab-engine`、`devLabEngine`、`applyScenario`、`runRuntimeInvariants`
- **禁止放宽生产安全策略**：严禁修改生产 `tauri.conf.json` 的 CSP（如置为 `null` 或引入 `unsafe-eval`）。
- **禁止绕过硬件安全护栏**：调试模式与故障注入同样不得绕过 Flash 磨损锁止（原厂 `1.2.5`）、E-10 固件校验、BLE `FF15` 终块 ≥5 s 保连守卫及 `MSC 0xF0` / `HID 0x3A` 封锁。
- **严禁底层代号外泄至用户 UI**：调试场景名、芯片型号、内部协议寄存器与勘误代号仅限开发工具与调试视图，不得泄漏到面向普通用户的界面文案。

## 9. Agent-First 三层 QA 与原生 macOS 三窗实测规程

Chrome Headless 仅能覆盖前端逻辑、DOM 几何与 CSS 布局，**无法替代真实 macOS Tauri 2 原生系统级验证**。本项目采用三层渐进式 QA 体系，由 Coding Agent 直接用 `read_file` 审阅实拍截图，不在仓库内维护第三方多模态 HTTP 客户端：

| 层级 | 工具入口 | 负责边界 | 适用时机 |
|---|---|---|---|
| **Tier 1：Chrome 逻辑与几何层** | `make ui-geometry-verify`、`make ui-e2e-verify`、`node scripts/studio-debug.mjs matrix` | 全 7 页 + 托盘浮窗 0 px 跳变、双语零折行、920×620 / 360×520 / 260×280 溢出检查、11 场景 Store/IPC 契约 | 每次前端布局、文案、状态机或主题变量改动 |
| **Tier 2：Native macOS 三窗系统层** | `make ui-native-verify`（`scripts/verify_studio_native_macos.mjs`） | `NSGlassEffectView` + `NSVisualEffectView` 双层玻璃合成、左上角交通灯安全区、独立透明 `layer=5` 桌宠窗口、系统通知中心、WKWebView 渲染差异与 Dev Bridge 零错误追踪 | 涉及 Tauri 壳体、玻璃材质、桌宠窗口、托盘浮窗、通知或 WKWebView 视觉修复 |
| **Tier 3：确定性像素门禁与 Agent 审查包** | `make ui-ai-audit`（`scripts/ai_visual_qa_judge.mjs`） | 零依赖纯 Node PNG 像素门禁（非空 PNG、尺寸、纯白/纯黑/单色屏、桌宠四角 Alpha===0 防白框、WKWebView 惨白洗白块）+ 结构化 `agent-review-bundle.json` 供 Agent `read_file` 复审 | 自动串联在 Tier 2 之后，或单独复审任意实拍截图目录 |

### Tier 2 核心机制与实拍链路

1. **硬件安全隔离**：自拉起 `pnpm --filter @mm3a/studio tauri dev --config src-tauri/tauri.dev.conf.json -- --features dev-debug` 时强制注入 `MM3A_MOCK_TRACK=v2full`，彻底隔离真实 MM3A 硬件；退出或收到中断信号时优雅清理自拉起的进程组（含 Vite）。
2. **CoreGraphics 全层级窗口枚举**：通过 `/usr/bin/swift` 调用 `CGWindowListCopyWindowInfo` 按目标 PID 枚举全部原生窗口，覆盖无障碍 `list-windows` 容易漏报的 `layer=5` 透明浮动窗口（`mascot` / `popover`）。
3. **全后台无抢焦点驱动**：所有 `orca computer` 命令均在后台执行，**代码级禁止传递 `--restore-window`**。
4. **实拍与系统断言链路**：
   - 探测 CoreGraphics 主窗与 Vite Dev Bridge `GET /__mm3a_dev/health`（要求 `errorCount === 0`）；
   - 抓取主窗控制台 `01-native-main-console.png`、设置页浅色 `02-native-main-settings-light.png`、切换柔和/通透光感与星月监听暗色主题后的 `03-native-main-settings-dark.png`；
   - 点击「发送测试通知」并校验 UI 反馈与 Dev Bridge `/__mm3a_dev/events?kind=error` 零错误；
   - 点击「走出程序，开启桌面桌宠陪伴」，轮询 CoreGraphics 硬断言 `260×280, layer=5, onscreen=1` 的独立桌宠窗口，分别抓取 ScreenCaptureKit 截图 `04-native-mascot-idle.png` 与带原始 Alpha 通道的 `screencapture -x -o -l` 截图 `04b-native-mascot-alpha.png`；
   - 后台点击独立桌宠舞台摸头，硬断言无障碍树中出现实时互动气泡文本并保存 `05-native-mascot-bubble.png`；
   - 点击「召回中枢」，断言桌宠独立窗口正常收起（`onscreen !== true`），汇总生成 `native-qa-report.json`。

### 一条命令端到端验证与 Agent 审查闭环

```bash
# 1. 一键运行原生 macOS 三窗实拍验证并自动串联确定性像素门禁（强制隔离真机：MM3A_MOCK_TRACK=v2full）
make ui-native-verify
# 若已有 dev-debug 进程在跑，可直接复用并指定临时输出目录：
node scripts/verify_studio_native_macos.mjs --reuse-running --output-dir /tmp/mm3a-native-qa --run-ai-judge

# 2. 无桌面环境/CI 仅做工具链与结构干跑预检：
node scripts/verify_studio_native_macos.mjs --skip-launch

# 3. 单独运行确定性像素门禁并生成 Agent 审查包（输出 ai-visual-qa-report.json 与 agent-review-bundle.json）：
make ui-ai-audit ARGS="--report /tmp/mm3a-native-qa/native-qa-report.json"
node scripts/ai_visual_qa_judge.mjs --dir /tmp/mm3a-native-qa
```

### Agent 执行与仓库卫生铁律

1. **全后台零打扰**：驱动 `orca computer` 时**严禁传递 `--restore-window`**；用 CoreGraphics 枚举目标 PID 全部窗口（覆盖 AX `list-windows` 漏报的 `layer=5` 浮动窗）。
2. **强制硬件隔离**：自拉起 Tauri 时强制注入 `MM3A_MOCK_TRACK=v2full`，严禁向真实 MM3A 音箱发送任何写指令。
3. **像素硬检 + Agent 直读闭环**：
   - `checkTransparentPetAlpha`：校验 `04b-native-mascot-alpha.png` 存在 Alpha 通道、四角 6×6 像素严格 `alpha === 0`（零白底/黑底方框），且中心舞台角色区 `alpha > 200` 占比达标；
   - `checkWashedOutOverlay`：针对侧栏与顶部控制 ROI 检测「高亮度 + 低饱和 + 低局部边缘梯度」的 WKWebView 惨白洗白死白块；
   - `checkNonBlankRender`：拦截纯白/纯黑/全透明/单色崩溃屏；
   - 运行完成后按 `agent-review-bundle.json` 中的 `recommendedAgentActions` 用 `read_file` 逐图审阅实拍 PNG（交通灯避让、防直透、玻璃层次、文字对比度、气泡裁切）。
4. **严禁脏仓**：所有实拍 PNG、临时报告日志或任何 API 密钥均禁止提交进 git；修改本技能源头 `.rulesync/skills/studio-agent-debug/SKILL.md` 后必须运行 `make sync && make check` 并确认 `AGENTS.md <= 6,500 B`。
