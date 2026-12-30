# MM3A Studio Agent-First 原生 macOS 与 AI 混合视觉评审架构

本文档定义 `mm3a-studio` 面向 AI Coding Agent 的三层分层 UI/系统验证体系：用 Chrome Headless 保证高频逻辑与几何回归速度，用原生 macOS Tauri 2 三窗实测守住操作系统合成层真相，再用确定性像素分析 + 可选多模态大模型 + Agent 审查包实现闭环缺陷发现。

## 1. 分层验证金字塔

| 层级                                | 工具入口                                                                                | 负责边界                                                                                                                                                                                  | 适用时机                                                                 |
| ----------------------------------- | --------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| **Tier 1：Chrome 逻辑与几何层**     | `make ui-geometry-verify`、`make ui-e2e-verify`、`node scripts/studio-debug.mjs matrix` | 全 7 页 + 托盘浮窗 0 px 跳变、双语零折行、920×620 / 360×520 / 260×280 溢出检查、11 场景 Store/IPC 契约                                                                                    | 每次前端布局、文案、状态机或主题变量改动                                 |
| **Tier 2：Native macOS 三窗系统层** | `make ui-native-verify`（`scripts/verify_studio_native_macos.mjs`）                     | macOS 27 `NSGlassEffectView` + `NSVisualEffectView` 双层玻璃合成、左上角交通灯安全区、真实独立透明 `layer=5` 桌宠窗口、系统通知中心、真实 WKWebView 渲染差异与 Vite Dev Bridge 零错误追踪 | 涉及 Tauri 壳体、玻璃材质、桌宠窗口、托盘浮窗、通知或 WKWebView 视觉修复 |
| **Tier 3：AI 混合视觉/体验评审层**  | `make ui-ai-audit`（`scripts/ai_visual_qa_judge.mjs`）                                  | 确定性像素物理拦截（桌宠四角 Alpha 透明硬检、WKWebView 惨白洗白块、空白屏）+ 可选多模态 Vision API 评分 + Agent-Ready 结构化审查包                                                        | 自动串联在 Tier 2 之后，或单独复审任意实拍截图目录                       |

## 2. Tier 2：原生 macOS Tauri 三窗自动化验证器

脚本位置：`scripts/verify_studio_native_macos.mjs`（零外部 npm 依赖，Node ≥ 20 ESM）。

### 核心机制

1. **硬件安全隔离**：自拉起 `pnpm --filter @mm3a/studio tauri dev --config src-tauri/tauri.dev.conf.json -- --features dev-debug` 时强制注入 `MM3A_MOCK_TRACK=v2full`，彻底隔离真实 MM3A 硬件；退出或收到中断信号时优雅清理自拉起的进程组（含 Vite）。
2. **CoreGraphics 全层级窗口枚举**：通过 `/usr/bin/swift` 调用 `CGWindowListCopyWindowInfo` 按目标 PID 枚举全部原生窗口，覆盖无障碍 `list-windows` 容易漏报的 `layer=5` 透明浮动窗口（`mascot` / `popover`）。
3. **全后台无抢焦点驱动**：所有 `orca computer` 命令均在后台执行，**代码级禁止传递 `--restore-window`**。
4. **实拍与系统断言链路**：
   - 探测 CoreGraphics 主窗与 Vite Dev Bridge `GET /__mm3a_dev/health`（要求 `errorCount === 0`）；
   - 抓取主窗控制台 `01-native-main-console.png`、设置页 `02-native-main-settings-light.png`、切换柔和/通透光感与星月监听暗色主题后的 `03-native-main-settings-dark.png`；
   - 点击「发送测试通知」并校验 UI 反馈与 Dev Bridge `/__mm3a_dev/events?kind=error` 零错误；
   - 点击「走出程序，开启桌面桌宠陪伴」，轮询 CoreGraphics 硬断言 `260×280, layer=5, onscreen=1` 的独立桌宠窗口，分别抓取 ScreenCaptureKit 截图 `04-native-mascot-idle.png` 与带原始 Alpha 通道的 `screencapture -x -o -l` 截图 `04b-native-mascot-alpha.png`；
   - 后台点击独立桌宠舞台摸头，硬断言无障碍树中出现实时互动气泡文本并保存 `05-native-mascot-bubble.png`；
   - 点击「召回中枢」，断言桌宠独立窗口正常收起（`onscreen !== true`），汇总生成 `native-qa-report.json`。

### 常用命令

```bash
# 全自动拉起（v2full）+ 实拍验证 + 串联 AI 视觉评审
make ui-native-verify

# 复用已运行的 dev-debug 实例并输出到指定临时目录
node scripts/verify_studio_native_macos.mjs --reuse-running --output-dir /tmp/mm3a-native-qa --run-ai-judge

# 仅做环境与工具链干跑预检（适合 CI 或无桌面会话）
node scripts/verify_studio_native_macos.mjs --skip-launch
```

## 3. Tier 3：AI 混合视觉/体验评审引擎

脚本位置：`scripts/ai_visual_qa_judge.mjs`（零外部 npm 依赖，内置纯 Node `zlib` PNG 编解码器）。

### 三层渐进式评审

1. **Layer 1：确定性物理像素检测（永远可用，离线零成本）**
   - `checkTransparentPetAlpha`：校验 `04b-native-mascot-alpha.png` 存在 Alpha 通道、四角 6×6 像素严格 `alpha === 0`（零白底/黑底方框），且中心舞台角色区 `alpha > 200` 占比达标（排除空白透明窗）。
   - `checkWashedOutOverlay`：针对侧栏与顶部控制 ROI 检测「高亮度 + 低饱和 + 低局部边缘梯度」的 WKWebView 惨白洗白死白块，同时不误报对比度清晰的正常浅色主题。
   - `checkNonBlankRender`：拦截纯白/纯黑/单色崩溃屏，输出亮度动态范围与饱和度分布。
2. **Layer 2：可选多模态 AI Vision Judge**
   - 支持 OpenAI-compatible（`openai`）、Anthropic（`anthropic`）与 Gemini（`gemini`），按声学工作台 6 维 Rubric（防直透、交通灯安全区、液态玻璃层次、可读性与暗黑护眼度、透明桌宠观感、布局完整性）输出严格 JSON 评分（`0..10`）与带 `severity`、`reproHint`、`suspectedFile` 的缺陷清单。
   - **诚实降级原则**：未配置 `MM3A_AI_QA_API_KEY` 时绝不静默伪造通过，而是显式记录 `visionJudgeStatus: "skipped_no_api_key"` 并转交 Layer 3。
3. **Layer 3：Agent-Ready 审查包**
   - 自动生成 `agent-review-bundle.json` 与 `agent-review-prompt.md`，为每张关键截图附带物理指标、AI 发现与逐图核查清单。
   - Coding Agent 运行完 `make ui-native-verify` 后，按 `recommendedAgentActions` 用 `read_file` 审阅标有 `needsVisualCheck: true` 的截图即可在 1 轮内闭环修复视觉问题。

### 环境变量与 CLI

| 变量                  | 说明                                                                                   |
| --------------------- | -------------------------------------------------------------------------------------- |
| `MM3A_AI_QA_API_KEY`  | 外部多模态 API 密钥（严禁硬编码或提交进 git；未设置时自动降级为 `skipped_no_api_key`） |
| `MM3A_AI_QA_BASE_URL` | 可选自定义兼容接口地址                                                                 |
| `MM3A_AI_QA_MODEL`    | 可选视觉模型名                                                                         |
| `MM3A_AI_QA_PROVIDER` | 可选默认接口类型：`auto` / `openai` / `anthropic` / `gemini` / `none`                  |

```bash
# 对原生报告目录运行评审（默认输出 ai-visual-qa-report.json、agent-review-bundle.json、agent-review-prompt.md）
make ui-ai-audit ARGS="--report /tmp/mm3a-native-qa/native-qa-report.json"

# 仅跑物理检测与 Agent 审查包（显式关闭外部 API）
node scripts/ai_visual_qa_judge.mjs --dir /tmp/mm3a-native-qa --provider none

# 运行评审引擎离线单元测试
node --test scripts/__tests__/ai_visual_qa_judge.test.mjs
```

## 4. 安全与仓库卫生红线

- 严禁向真实 MM3A 设备发送写指令，原生自动化必须锁定 `MM3A_MOCK_TRACK=v2full`。
- 严禁将实拍 PNG 截图、临时报告日志或任何 API 密钥提交进仓库。
- 所有脚本与文档严禁引入已弃用 API；修改 `.rulesync/skills/studio-agent-debug/SKILL.md` 后必须运行 `make sync && make check` 并确认 `AGENTS.md <= 19,000 B`。
