---
name: studio-agent-debug
description: 面向 Agent 开发、排查、截图与回归 apps/studio 前端 UI、三窗（main/popover/mascot）、IPC/Store 状态与 Tauri 2 dev-debug 桌面后端的调试武器库与操作规程
---

当需要开发、排查、验证、截图或回归 `apps/studio` 前端 UI、桌面三窗（`main` / `popover` / `mascot`）、IPC/Store 状态或 Tauri 2 桌面后端时，使用本技能与 Agent-First CLI 调试链路。

## 1. 调试架构与入口速查

核心源码全部限定在非正式环境（`import.meta.env.DEV` + Vite `apply: 'serve'` + Rust `--features dev-debug`），生产包零残留：

- **CDP 调试 CLI**：`scripts/studio-debug.mjs`（`pnpm run studio:debug -- <子命令> [参数]`）
- **Vite 调试桥插件**：`apps/studio/vite-dev-debug.ts`（`/__mm3a_dev/*` 观测端点与 `/__mm3a_debug/*` 结构化调试端点）
- **前端开发态模块（`apps/studio/src/lib/dev/`）**：
  - `dev-harness.ts`：挂载 `window.__MM3A_DEV__` 运行时句柄
  - `tracing-transport.ts`：IPC 与事件追踪包装器
  - `dev-bridge-client.ts`：向 Vite Dev Bridge 上报遥测与接收调试指令
  - `scenarios.ts`：11 个标准预设场景与 Query 解析
  - `redact.ts`：**全链路唯一脱敏单源**（屏蔽 `apiKey` / `token` / `password` / `Bearer ` / `sk-*` / `AIzaSy*`）
- **原生与像素 QA 脚本**：`scripts/verify_studio_native_macos.mjs`（Tier 2 原生三窗实拍）与 `scripts/ai_visual_qa_judge.mjs`（Tier 3 零依赖确定性 PNG 像素门禁 + `agent-review-bundle.json`）
- **常用 `Makefile` 入口**：
  - `make studio-dist-purity` / `pnpm run verify:dist-purity`（生产包纯净度门禁）
  - `make studio-debug-scenarios` / `make studio-debug-inspect ARGS="..."` / `make studio-debug-matrix ARGS="--fail-on-error"`
  - `make studio-tauri-dev-debug` / `pnpm run studio:tauri:dev:debug`
  - `make ui-geometry-verify` / `make ui-mobile-geometry-verify` / `make ui-e2e-verify` / `make site-e2e-verify`
  - `make ui-native-verify` / `make ui-ai-audit ARGS="--dir <dir>"`

## 2. Agent CLI 调试探针（`scripts/studio-debug.mjs`）

直接经 Node 原生 WebSocket/HTTP 驱动无头浏览器或连接 Vite Dev Bridge，全部输出经 `redact.ts` 脱敏，支持 10 个子命令：

```bash
# 1. 列出全部 11 个标准预设场景
node scripts/studio-debug.mjs scenarios

# 2. 检查指定场景/窗口/语言/主题/视口并截图
node scripts/studio-debug.mjs inspect \
  --scenario v2-full --window popover --locale zh-CN --theme light \
  --view console --viewport 360x520 --screenshot /tmp/mm3a-popover.png --fail-on-error

# 3. 在目标页面执行表达式（配合 window.__MM3A_DEV__）
node scripts/studio-debug.mjs eval --scenario stock-125 --expr "window.__MM3A_DEV__.getState()"

# 4. 批量跑场景/语言/主题/视图矩阵并汇总错误
node scripts/studio-debug.mjs matrix --fail-on-error

# 5. 查询或清空 Vite Dev Bridge（/__mm3a_dev/*）
node scripts/studio-debug.mjs tail

# 6. 下发复合场景预设（v2full-18band / ios-mobile / android-mobile / christmas-egg / ota-hold-5s / stock-125 / v2-lite / v2-debug 或 JSON）
node scripts/studio-debug.mjs scenario v2full-18band

# 7. 下发一次性事件（如 festival_drop / ota_dry_run / mascot_departure / storage_maintenance）
node scripts/studio-debug.mjs trigger festival_drop '{"festivalId":"christmas","count":6}'

# 8. 运行时不变量门禁（0 错误 / 0 溢出 / localStorage 仅 boot-hint / 0 密钥泄漏）
node scripts/studio-debug.mjs invariants

# 9. 查看脱敏存储统计与维护报告（--mode refresh|run_gc|aggressive_gc|reset_prompts）
node scripts/studio-debug.mjs inspect-storage --mode run_gc

# 10. 计算最近两次追踪快照的结构化 diff
node scripts/studio-debug.mjs diff-snapshot
```

## 3. 标准预设场景与运行时句柄

### 11 个标准预设场景（`apps/studio/src/lib/dev/scenarios.ts`）

`v2-full`、`stock-125`、`v2-lite`、`v2-debug`、`offline`、`linux-udev-denied`、`community-error`、`ota-streaming`、`ota-post-commit-hold`、`ota-failed`、`hid-collision`。

URL Query 预设格式：
```text
?scenario=<id>&track=<stock125|v2lite|v2full|v2debug>&locale=<zh-CN|en-US>&theme=<id>&view=<section>&latency=<ms>&bridge=<1|0>
```

### `window.__MM3A_DEV__`（仅 `import.meta.env.DEV` 挂载）

- **就绪与状态**：`ready()`、`getState()`、`listScenarios()`、`inspectDom()`
- **导航与外观**：`navigate(section)`、`setLocale`、`setTheme`、`setPlatform`
- **追踪与错误**：`getTrace`、`clearTrace`、`getErrors`、`clearErrors`
- **故障与并发模拟**：`injectError`、`clearInjectedErrors`、`setLatency`、`emitStaleSnapshot`、`emitNavigate`、`setLinuxUsbPermission`、`triggerOtaPhase`
- **场景切换**：详见 `apps/studio/src/lib/dev/dev-harness.ts` `StudioDevHarnessApi` 接口。

### Vite Dev Bridge 端点（`apps/studio/vite-dev-debug.ts`，仅回环同源）

- 观测端点：`/__mm3a_dev/{health,ingest,events,state,clear,contract}`（双窗同步使用 `BroadcastChannel('mm3a-studio-dev-bus')`）
- 结构化调试端点：`/__mm3a_debug/{scenario,trigger,invariants,diff-snapshot,commands}`

## 4. Tauri 2 Rust 后端 `dev-debug` 联调

```bash
pnpm run studio:tauri:dev:debug
# 等价于：
pnpm --filter @mm3a/studio tauri dev --config src-tauri/tauri.dev.conf.json -- --features dev-debug
```

- **4 个环境变量**：`MM3A_MOCK_TRACK=<stock125|v2lite|v2full|v2debug>`、`MM3A_DAEMON_ENDPOINT=<path>`、`MM3A_COMMUNITY_API_BASE=<url>`、`MM3A_OPEN_DEVTOOLS=1`。
- **9 个 dev-only Command（`apps/studio/src-tauri/src/dev_debug.rs`，仅 `--features dev-debug` 注册）**：`dev_dump_diagnostics`、`dev_get_trace`、`dev_clear_trace`、`dev_switch_mock_track`、`dev_inject_mock_fault`、`dev_build_synthetic_fot`、`dev_control_window`、`dev_inspect_storage_health`、`dev_apply_scenario`。

## 5. Agent-First 三层原生 QA 与像素门禁闭环

Chrome Headless 无法替代真实 macOS WKWebView 与双层玻璃合成。项目采用三层渐进式 QA，由 Agent 直接用 `read_file` 审阅实拍 PNG（不在仓库内维护第三方多模态 HTTP 客户端）：

| 层级 | 工具入口 | 负责边界 | 适用时机 |
|---|---|---|---|
| **Tier 1：Chrome 逻辑与几何层** | `make ui-geometry-verify`、`make ui-mobile-geometry-verify`、`make ui-e2e-verify`、`make site-e2e-verify`、`make studio-debug-matrix` | 7 页 + 托盘浮窗 0 px 跳变、双语零折行、920×620 / 360×520 / 260×280 与 5 视口移动几何、11 场景与官网 CDP 契约 | 布局、文案、状态机、官网或主题变动 |
| **Tier 2：Native macOS 三窗系统层** | `make ui-native-verify`（`scripts/verify_studio_native_macos.mjs`） | `NSGlassEffectView` + `NSVisualEffectView` 双层玻璃、交通灯安全区、透明 `layer=5` 桌宠窗口、系统通知、WKWebView 渲染与零错误追踪 | 壳体、玻璃材质、桌宠、托盘浮窗、通知或 WKWebView 变动 |
| **Tier 3：确定性像素门禁与审查包** | `make ui-ai-audit`（`scripts/ai_visual_qa_judge.mjs`） | 零依赖 PNG 像素硬检（`checkNonBlankRender` 拦空白/单色崩溃屏、`checkTransparentPetAlpha` 检四角 6×6 严格透明、`checkWashedOutOverlay` 拦惨白洗白块）+ `agent-review-bundle.json` | 串联在 Tier 2 后或复审任意实拍目录 |

### 一条命令端到端实拍与审查

```bash
# 1. 一键运行原生 macOS 三窗实拍并串联确定性像素门禁（强制注入 MM3A_MOCK_TRACK=v2full 隔离真机）
make ui-native-verify
# 复用已启动的 dev-debug 进程：
node scripts/verify_studio_native_macos.mjs --reuse-running --output-dir /tmp/mm3a-native-qa --run-ai-judge
# 无桌面环境/CI 干跑预检：
node scripts/verify_studio_native_macos.mjs --skip-launch

# 2. 单独运行像素门禁并产出审查包（输出 ai-visual-qa-report.json 与 agent-review-bundle.json）
make ui-ai-audit ARGS="--report /tmp/mm3a-native-qa/native-qa-report.json"
node scripts/ai_visual_qa_judge.mjs --dir /tmp/mm3a-native-qa
```

Tier 2 关键机制：通过 `/usr/bin/swift` 调用 CoreGraphics `CGWindowListCopyWindowInfo` 按目标 PID 枚举全部窗口（覆盖 AX `list-windows` 容易漏报的 `layer=5` 透明浮动窗）；抓拍主窗控制台/设置浅深色、测试通知零错误、桌宠透明 Alpha 通道（`screencapture -x -o -l`）及摸头互动气泡并召回校验；结束后按 `agent-review-bundle.json` 中的 `recommendedAgentActions` 用 `read_file` 逐图审阅实拍 PNG。

## 6. 不可违背的红线

- **生产包纯净度硬门禁**：`scripts/verify_dist_purity.mjs`（已接入 `make verify` 的 `web` 组）扫描 `apps/studio/dist/` 全部 `.js`/`.mjs`/`.html`/`.css` 及非调试 `.map` 文件，拦截全部 `FORBIDDEN_TOKENS`（完整禁用符号清单以该脚本为唯一真相源，覆盖 Mock、Tracing、Dev Harness、Dev Bridge 与已退役调试抽屉标识）。
- **全后台零打扰与硬件隔离**：驱动 `orca computer` 严禁传递 `--restore-window`；自拉起 Tauri 强制注入 `MM3A_MOCK_TRACK=v2full`，严禁向真实 MM3A 硬件发写指令。
- **安全与护栏不放松**：严禁放宽生产 `tauri.conf.json` 的 CSP；调试与故障注入不得绕过原厂 `1.2.5` Flash 锁止、E-10 校验、BLE `FF15` ≥5 s 保连守卫及 `MSC 0xF0` / `HID 0x3A` 封锁。
- **文案与仓库卫生**：调试场景与内部协议代号严禁外泄至用户 UI；实拍 PNG、临时报告与密钥严禁提交进 git；改动本技能源头后运行 `make sync && make check`。
