---
root: false
targets: ["antigravity-cli", "claudecode", "cursor"]
description: "mm3a-studio 全栈高性能 SLA、Async-First 非阻塞后端、GPU 渲染优先、务实 Worker/WASM 算力卸载与 UI/逻辑严格解耦铁律"
globs: ["apps/studio/**", "crates/**", "scripts/verify_*_architecture.mjs", "scripts/ui-arch/**", "scripts/lib/**"]
---

# 全栈高性能、GPU 优先与 UI/逻辑严格解耦规范

在 `apps/studio/`、`crates/` 及架构守门脚本上新增或重构任何代码时，必须遵守本文件全部硬性性能与分层红线（实战代码模板、决策矩阵与剖析命令按需加载技能 `fullstack-perf-architecture`）。

## 1. 硬性性能 SLA 预算

- **交互视觉响应**：按钮、切换、滑块与拖拽首帧反馈 **`< 8 ms`**。
- **渲染帧预算**：高刷屏（120fps ProMotion）单帧 **`<= 8.3 ms`**，常规屏/移动端（60fps）单帧 **`<= 16.7 ms`**。
- **零主线程长任务**：全部核心交互路径（18 段 PEQ 拖拽、房间扫频分析、社区翻页搜索、主题切换、AI 配置保存、备份导入导出）保持 **`0` 次主线程 Long Task（`> 50 ms`）**。

## 2. 后端 Async-First 与锁粒度铁律

1. **阻塞型 Tauri Command 全量异步卸载**：
   - 凡触及 **SQLite**、**磁盘 I/O（尤以 `sync_all` 为甚）**、**OS Keyring（macOS Keychain / Secret Service）**、**`.fot`（857 KB）解析与构建**、**AutoEQ 求解**、**`/sys` 遍历** 或 **子进程拉起** 的 `#[tauri::command]`，**必须声明为 `async fn` 并经 `tokio::task::spawn_blocking` 卸载至阻塞线程池**；
   - 仅纯内存只读（`< 0.1 ms`）或 macOS AppKit 要求在主线程执行的原生窗口/托盘/桌宠操作允许保留同步 `fn`。
2. **严禁持锁执行任何阻塞 I/O**：
   - 禁止在持有 `std::sync::Mutex`（或任何同步锁）期间执行磁盘写盘/`sync_all`、OS Keyring、SQLite 或网络 I/O；
   - 全局快照锁仅允许纯内存短持（`< 50 µs`），持久化落盘必须在锁外通过独立异步写入锁 + `spawn_blocking` 完成。
3. **热路径零冗余探测与冷启动异步化**：
   - 音量滑块、PEQ、LED 等高频控制热路径**禁止每次串行调用 `daemon.ping().await`**；改为后台连接循环维护原子可达标志（`AtomicBool`），RPC 失败立即清零回退进程内控制器；
   - 应用冷启动阶段主线程禁止串行执行全库维护清理、重复偏好读取或 OS Keyring 探测，首帧前仅做必要轻量初始化，清理与 Keyring 预热延迟到后台 `spawn_blocking`；
   - 后台轮询（如设备发现/状态轮询）须感知前台最近用户操作时间戳（如 `1.5 s` 退避窗口），交互期主动让出串行设备锁。

## 3. GPU 优先渲染管线（60/120fps）

1. **高频图形优先 GPU 合成路径**：
   - 频响图表（`EqFrequencyChart`）、电平表（`VuMeter`）、氛围粒子（`AmbientEffectsCanvas` + `lib/ambient-engine/`）与液态玻璃（`lib/liquid-glass/`）必须走 **GPU 加速 Canvas2D / WebGL2 / 合成器 `transform: translate3d/scaleX`** 管线；
   - 氛围粒子使用初始化阶段预烘焙的 **离屏 Sprite Atlas 纹理图集**（主循环仅 `drawImage` 贴图，禁止每帧创建渐变对象或调用 `fillText`）；
   - WebGL2 纹理刷新尺寸未变时必须复用显存走 **`gl.texSubImage2D`**，禁止反复 `gl.texImage2D` 触发显存重分配。
2. **渲染热路径硬禁令**：
   - **严禁在渲染循环/热路径**（`render`/`drawFrame`/`tickFrame`/`stepFrame`、`requestAnimationFrame` 回调及含 `drawArrays`/`drawElements` 的函数内）调用 **`gl.getError()`、`gl.readPixels()`、`gl.finish()`** 导致 GPU/CPU 管线强制同步停顿；
   - **严禁在高频交互图表 `.svelte` 使用 `<feGaussianBlur>` / `<feDropShadow>`** 触发 WebKit CPU 离屏重光栅化（发光效果以 GPU 叠加描边实现）；
   - **严禁在 Svelte `$effect` 块内（未用 `untrack()` 包裹且非清理函数）同步调用 `getBoundingClientRect` / `getComputedStyle` / `offsetWidth` / `scrollWidth`** 并回写响应式状态形成强制布局回流环；拖拽交互在 `pointerdown` 缓存 `DOMRect` 并由 `ResizeObserver` 失效，场景捕获遵循 Read-All-Then-Draw 批处理。
3. **光学落地连续性与零降级泄露**：
   - GPU 着色器落地收尾须引入平滑光学包络（`settleEnv`），将折射位移、穹顶曲率、色散、边缘轮廓与投影连续归零至静息态，杜绝阈值硬切跳变；
   - 非 WebGL2 降级 CSS 态（如彩色内描边与重投影）须严格限定在显式降级类名下，严禁在 GPU 淡出窗口泄露为生硬「第三中间态」。

## 4. 务实 Web Worker 与 WebAssembly (`wasm32`) 算力卸载

1. **重 CPU/DSP 任务卸载 Web Worker**：
   - 512K 点 FFT 房间扫频线性卷积、大 FR CSV（`> 16 KB`）实时解析、高分辨率图片压缩等重任务必须卸载至 **Web Worker**；
   - 大数组跨线程传输使用 **`Transferable ArrayBuffer`** 零拷贝移交；图片解码缩放压缩优先调用原生硬件管线 **`createImageBitmap` + `OffscreenCanvas.convertToBlob`**（优于软件 WASM 编解码）。
2. **按投入产出比务实使用 `wasm32`**：
   - `crates/mm3a-protocol` 零 I/O 且原生支持 `wasm32-unknown-unknown`，仅在 **跨边界拷贝开销远小于计算本身** 或需在纯前端复现唯一权威 DSP/AutoEQ 算法（如高密 120fps 线性内存批量求值、Web 预览 AutoEQ）时引入 WASM；
   - Tauri 桌面/移动端的一次性重计算（如 AutoEQ 求解、`.fot` 校验构建）直接走原生 Rust `tokio::task::spawn_blocking`，享受完整原生 SIMD 且零前端包体增长；
   - **严禁教条式滥用**：对单次耗时 **`< 1 ms`** 的轻计算（如社区 40~100 条预设过滤排序、小表单校验、轻量 JSON 处理）严禁盲目上 WASM 或 Web Worker，避免序列化与线程切换带来净负收益。

## 5. UI 与业务逻辑严格物理分层解耦

1. **唯一 IPC 网关与零穿透**：
   - `.svelte` 视图组件 **严禁直接 `import @tauri-apps/api/*`**、**严禁访问 `__TAURI_INTERNALS__`**、**严禁调用 `.getTransport()`**、**严禁导入 `normalizeCommandError`**；
   - 全部原生 IPC 与平台事件订阅统一收口于 `apps/studio/src/lib/transport*.ts`（唯一允许导入 `@tauri-apps/api/*` 的生产网关，测试与 `lib/dev/**` 除外）。
2. **视图 / 控制器 / 领域 Store / 纯服务职责边界**：
   - `.svelte` 仅负责声明式渲染、局部展示态与事件派发；复杂流程编排、拖拽/弹簧物理引擎、多步骤表单与硬件写入策略下沉至 `apps/studio/src/lib/controllers/*.svelte.ts`、职责单一的领域 Store 与纯 TS Service，禁止出现混装多个正交域的上帝 Store。
3. **异步读查询竞态防护与组件行数红线**：
   - 所有异步读查询（社区搜索/翻页、AI 模型拉取/建议、AutoEQ、异步文件解析）必须通过 **`LatestRequestGate`**（单调 `requestSeq` + 可选 `AbortController`）防止晚到旧响应覆写最新状态或误关 loading；
   - 新建 `.svelte` 文件 `<script>` 硬上限 **`<= 320` 行**（推荐目标 **`<= 220` 行**），存量超标文件只减不增；相关约束须经静态架构守门脚本持续验收。

## 6. 正交模块化与插件注册表原则

1. **多维能力正交拆分、注册表优先扩展**：
   - 主题色板、表面光学材质、交互动效物理、常驻氛围、一次性彩蛋剧场、AI Provider 等多维可变能力**必须正交拆分为独立可插拔注册表（Registry / Plugin）**，严禁耦合进同一枚举开关或巨石 `switch`；
   - 新增任意扩展只需新增 **1 个独立模块文件 + 1 行注册**，核心调度引擎保持零改动。
2. **表面光学材质与交互动效物理严格正交**：
   - 关闭玻璃材质（`off`）仅禁用模糊、透明与折射等光学效果，绝不阉割弹簧物理、弹性拉伸包裹、磁吸悬停或页面转场动效；
   - 动效收敛与降级仅由独立动效策略轴或系统 `prefers-reduced-motion` 控制。

## 7. 永久反熵增防反弹铁律（Agent-First 可维护性）

1. **单文件粒度红线（`600 L` 软预警 / `800 L` 硬红线）**：
   - 生产源码（`crates/*/src/**/*.rs`、`apps/studio/src-tauri/src/**/*.rs`、`apps/studio/src/**/*.{ts,svelte}`，排除测试、生成类型与 `i18n/locales/`）软预警 **`600 L`**、硬红线 **`800 L`**，确保任何 Agent 单次 `read_file` 可完整阅读；
   - 存量超限文件仅由守门脚本的显式递减棘轮白名单托管，**只准降不准涨**；新增需求落到超限文件时必须**先拆模块再追加功能**。
2. **复杂度与并发棘轮**：
   - 严禁新增 `#[allow(clippy::too_many_lines)]` / `#![allow(clippy::too_many_lines)]`，全仓豁免计数与存量超 `800 L` 文件白名单受 `scripts/verify_rust_architecture.mjs` 棘轮门禁锁定（当前 `MAX_CLIPPY_TOO_MANY_LINES_ALLOWS = 28`、`RUST_FILE_LINE_RATCHET_LIMITS` 仅余 `12` 条），只准降不准升；
   - 异步 Rust 生产代码严禁新增 `block_on`（同步桥接例外必须显式审校登记）。
3. **先复用后新建与同步退役旧债**：
   - 新增任何基础设施（脱敏器、CDP 浏览器控制、合成 `.fot` 构造、PEQ 数学求值等）前必须先全仓检索复用；
   - 用新方案替换旧实现时必须**当场删除旧代码与孤儿引用**，严禁并存历史兼容壳；一次性排查脚本与草稿不得提交入主仓。
4. **依赖与 Feature 隔离**：
   - 库 Crate 严禁将仅二进制/测试/Schema 用依赖（`clap`/`mock`/`schemars`）放进 `default` features；
   - 桌面生产构建禁止同时启用双 TLS 密码库（`ring` + `aws-lc-rs`），避免体积膨胀与符号/审计分裂。
5. **双分支与「3+1 消化节拍」**：
   - `main` 为稳定发布分支，日常开发一律在 `dev` 分支推进；
   - 每推进 3 个功能波次或每次 `dev → main` 合入发版前，必须完成 1 次轻量消化巡检：减负拆分、去重、依赖/Feature 清理、OpenSpec 归档与文档口径一致性校验。
6. **途中 Bug 联查与链式排查**：
   - 重构、拆文件或常规迭代途中发现任何 Bug，必须沿调用上下游与同类代码模式链式排查根因，顺手修复并补齐回归测试，严禁视而不见或局部打补丁。
