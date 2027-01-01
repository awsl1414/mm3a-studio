---
name: fullstack-perf-architecture
description: mm3a-studio 全栈高性能与严格解耦实战手册：Rust Async-First 与锁拆分、WebGL2/Canvas2D/Sprite Atlas GPU 管线、Transferable Web Worker 与 mm3a-protocol wasm32 务实决策矩阵、正交插件注册表与双生命周期编排模板、Svelte 5 分层与性能剖析门禁
---

当在 `apps/studio`（前端 Svelte 5 / TS / WebGL2 / Worker）或 `apps/studio/src-tauri` 与 `crates/` 中进行性能优化、异步化重构、渲染管线升级、算力卸载选型或前后端解耦拆分时，按本手册落地。

## 1. Rust / Tauri 2 Async-First 与锁拆分模式

### 1.1 同步 vs `async fn + spawn_blocking` 判定表

| 场景类别 | 典型操作 | 强制实现模式 |
| :--- | :--- | :--- |
| 持久化 / 系统 I/O | SQLite 读写、Blob Base64+落盘、文件 `sync_all`、整库导入导出、维护清理、`/sys` 遍历、子进程启动 | **`pub async fn` + `tokio::task::spawn_blocking`** |
| 凭据 / 安全存储 | OS Keyring（macOS Keychain / Linux Secret Service）、`ai-secrets.json` | **`pub async fn` + `tokio::task::spawn_blocking`** |
| 重 CPU / 二进制校验 | 857 KB `.fot` 解析/重打包/SHA-256/CRC-16、AutoEQ 多段非线性优化、大 APO 文本解析 | **`pub async fn` + `tokio::task::spawn_blocking`** |
| 极短纯内存读 | 读取内存策略表、内存追踪缓冲、状态摘要（`< 0.1 ms`，无锁竞争 I/O） | 可保留同步 `pub fn` |
| 原生主线程 UI 桥接 | macOS AppKit 窗口焦点、托盘显隐、桌宠坐标/命中区、系统色域查询 | 按 OS 要求在主线程执行；若从 Tokio 异步上下文切主线程，用 `tokio::sync::oneshot` 而非阻塞 `mpsc::recv()` |

### 1.2 `spawn_blocking` 标准模板（零 `unwrap`/`expect`）

```rust
#[tauri::command]
pub async fn inspect_fot_file(
    path: String,
    state: tauri::State<'_, StudioState>,
) -> Result<FotInspectionDto, CommandError> {
    let service = state.ota_service();
    tokio::task::spawn_blocking(move || service.inspect_fot_blocking(&path))
        .await
        .map_err(|err| CommandError::internal("TASK_JOIN_FAILED", err.to_string()))?
}
```

### 1.3 锁外异步落盘（严禁持 `std::sync::Mutex` 调 `sync_all`/Keyring）

```rust
// 1) 短锁仅更新纯内存快照与递增 revision（< 50 µs）
let next_prefs = {
    let mut guard = self.inner.lock().map_err(|_| CommandError::lock_poisoned())?;
    guard.apply_visual_preferences(patch)?;
    guard.revision += 1;
    guard.preferences.clone()
}; // guard 立即释放！

// 2) 锁外用独立异步写锁串行化落盘，并在阻塞线程池执行原子写 + sync_all
let _write_guard = self.pref_write_lock.lock().await;
let store = self.pref_store.clone();
tokio::task::spawn_blocking(move || store.save(&next_prefs))
    .await
    .map_err(|err| CommandError::internal("TASK_JOIN_FAILED", err.to_string()))??;
```

### 1.4 热路径零 `daemon.ping()` 与后台轮询退避

- **路由缓存**：后台连接维护任务周期性刷新 `daemon_reachable: AtomicBool`；热路径（音量滑块、PEQ 拖拽、LED）直接 `Relaxed/Acquire` 读取布尔位决定路由，RPC 返回连接错误时立即 `store(false, Release)` 并无感回退进程内 `Mm3aController`，禁止每次控制前串行 `daemon.ping().await`。
- **前台交互退避**：在核心控制器维护 `last_user_op_ms: AtomicU64`；用户触发滑块/写入时写入当前毫秒时间戳，后台 3 s 轮询/发现循环若发现 `now - last_user_op_ms < 1_500` 直接跳过本轮，避免争抢设备串行锁。
- **冷启动异步化**：应用初始化仅读一次偏好文件与完成轻量 SQLite WAL/迁移即可展示窗口；整库维护清理、孤儿 Blob 回收与 OS Keyring 凭据预热延迟 `~3 s` 后在后台 `spawn_blocking` 执行。
- **后端四层目录约定（`apps/studio/src-tauri/src/`）**：`commands/`（薄 IPC 适配与 `spawn_blocking`）→ `services/device/`、`services/official_firmware.rs` & `services/`（用例编排、官方基线下载/SHA-256 校验/本地合成、后端路由、退避发现）→ `bridge/` & `snapshot/`（跨 Crate 桥接、纯内存读模型与校验）→ 原生适配（`liquid_glass/`、`mascot/`、`tray.rs`、`ios_tabbar.rs`、`linux_udev.rs`、`keyring_backend.rs`、`notifications.rs`、`autostart.rs`、`power_events.rs`、`updater.rs`）与 `tests/`。
- **核心 Crate 模块化目录**：`crates/mm3a-{core,cli,ai,daemon,community,protocol,transport}/src/`。

---

## 2. GPU 优先渲染管线模式（60/120fps）

### 2.1 高频频响图双层架构（零 SVG `<feGaussianBlur>`）

- **底层 GPU `<canvas>`**（高 DPI `devicePixelRatio` 缩放，支持 Canvas2D 硬件加速或 WebGL2）：
  - 统一负责网格、0 dBFS 削波警告区、原始/目标/对比/单段/总合成曲线；
  - 曲线发光采用**双线宽半透明描边叠加**（如外层 6 px `alpha=0.18` + 内层 2 px `alpha=1.0`），彻底替代会导致 WebKit CPU 离屏重光栅化的 `<feGaussianBlur>` / `<feDropShadow>`；
  - 18 段 PEQ 拖拽采用预计算 `Float64Array` 频率/三角查表 + **单段增量叠加**，每帧重算 1 段而非全量 18 段。
- **顶层轻交互与无障碍层**：
  - 仅保留各频段定位热区按钮（用 `transform: translate3d(x, y, 0)` 定位，保留键盘微调与读屏语义）；
  - `pointerdown` 时缓存一次 `DOMRect`（由 `ResizeObserver` 标记失效），`pointermove` 严禁反复调用 `getBoundingClientRect()`，渲染经 `requestAnimationFrame` 合帧。

### 2.2 电平表、迷你缩略曲线与氛围粒子 GPU 模式

- **`VuMeter`**：优先单高 DPI `<canvas>` 批绘左右声道分段与峰值保持落点（仅电平变化时重绘，静态 0 CPU）；或使用固定渐变槽 + 2 条 `transform: scaleX()` 合成器遮罩条，杜绝 48 个 `<div>` 高频切换 Tailwind `class`。
- **`MiniCurveSparkline`**：按 `(bandsSignature, sampleRateHz)` 做 **LRU 记忆化缓存**，长列表卡片（如社区 40~100 张预设卡）结合 `IntersectionObserver` 懒渲染，滚出视口不占用重渲染资源。
- **`AmbientEffectsCanvas`（Sprite Atlas，`apps/studio/src/lib/ambient-engine/`，兼容门面 `ambient-effects-engine.ts`）**：主题/季节切换时一次性将雪花、花瓣、星芒、光晕、字符粒子预烘焙到离屏 `OffscreenCanvas` 图集；主动画循环 100% 改为纯 `ctx.drawImage(atlas, sx, sy, sw, sh, dx, dy, dw, dh)`，实现 **0 每帧渐变创建、0 `fillText`、0 GC 抖动**；超高粒子密度场景可进一步升级 WebGL2 `drawArraysInstanced`。

### 2.3 WebGL2 液态玻璃零停顿清单（`apps/studio/src/lib/liquid-glass/`，兼容门面 `liquid-glass-gl.ts`）

- 追踪每张纹理的 `(lastW, lastH)`：尺寸不变时一律走 **`gl.texSubImage2D`** 复用显存，仅尺寸变化时才调 `gl.texImage2D`；
- CSS 颜色解析探针用 `Map<string, RGBA>` 缓存结果，杜绝重复 `getImageData(0, 0, 1, 1)`；
- DOM 场景捕获严格遵守 **Read-All-Then-Draw**（先批量读取所需几何与计算样式，再批量写入/绘制），消除读写交替引发的强制同步布局；
- 渲染热路径（`render`/`drawFrame`/`tickFrame`/`stepFrame`、`rAF`、`drawArrays`/`drawElements`）**永久禁用** `gl.getError()`、`gl.readPixels()`、`gl.finish()`。

---

## 3. 务实 Web Worker 与 `mm3a-protocol` `wasm32` 决策矩阵

### 3.1 选型矩阵（按数据边界开销 vs 计算量级算账）

| 计算场景 | 计算特征 | Tauri 桌面/移动首选 | Web 预览 / 浏览器首选 | 决策理由 |
| :--- | :--- | :--- | :--- | :--- |
| **512K 点 FFT 房间扫频卷积** | 6 × 524,288 Float64 FFT（主线程 400~1,500 ms） | **Web Worker + `Transferable ArrayBuffer`**（可选 Worker 内 WASM FFT） | 同左 | 1.5~3 MB 缓冲经 Transferable 零拷贝移交（`< 0.2 ms`），彻底消除主线程冻结 |
| **18 段 PEQ 拖拽实时曲线与削波** | 每帧输入 ~288 B、输出 ~1.8 KB | 预计算 `Float64Array` 增量查表（`< 0.25 ms`）；高密统一 SSOT 可用同线程 `mm3a-protocol` WASM 线性内存 | 同左 | Tauri IPC 往返 1~4 ms 过慢；同线程查表或共享 WASM 线性内存零异步撕裂 |
| **AutoEQ 多段非线性求解** | 100~3,000 点 FR 迭代优化（原生 15~80 ms） | **Rust Native `tokio::task::spawn_blocking`** | **Web Worker + `mm3a-protocol` WASM** | Tauri 直接享原生 LLVM SIMD 且零包体增量；纯 Web 用 WASM 复用同一份 Rust 算法 |
| **大 FR CSV / APO 解析（`> 16 KB`）** | 数千行浮点切分（15~50 ms） | **180 ms 防抖 + Web Worker**（纯 TS） | 同左 | 避免 UTF-16↔UTF-8 WASM 字符串拷贝抵消收益 |
| **高分辨率头像压缩** | 解码 + 缩放 + 编码（50~200 ms） | **Web Worker + `createImageBitmap` + `OffscreenCanvas.convertToBlob`** | 同左 | 直接调用 OS 硬件图像编解码器，快于且轻于 WASM 软编解码 |
| **40~100 条预设筛选/小表单校验** | `< 0.5 ms` | **主线程轻量纯 TS Service + 缓存** | 同左 | 跨 Worker/WASM 通信开销大于计算本身，严禁滥用 |

### 3.2 Transferable Web Worker 模板

```ts
// 发送端：转移所有权，零拷贝（主线程发送后不再访问原 buffer）
worker.postMessage(
  { seq, type: 'convolve-sweep', recorded: recordedSamples.buffer, inverse: inverseFilter.buffer },
  [recordedSamples.buffer, inverseFilter.buffer],
);

// Worker 端回传同样移交输出 Float64Array.buffer
self.postMessage({ seq, ok: true, impulse: impulse.buffer }, [impulse.buffer]);
```

### 3.3 `mm3a-protocol` `wasm32` 编译前提与约定

- 保持 `crates/mm3a-protocol` 零 I/O 与无 OS 依赖（通过 `cargo check -p mm3a-protocol --target wasm32-unknown-unknown --no-default-features` 验证）；
- WASM 封装层应独立成可选薄 crate（不污染桌面/移动默认依赖链），暴露基于线性内存 `Float64Array` 的批量接口，按需异步加载并在就绪前平滑回退轻量 TS 实现。

---

## 4. Svelte 5 UI / 业务逻辑严格解耦蓝图

### 4.1 单向依赖拓扑

```text
.svelte 视图（仅渲染/交互事件，script <= 320L，目标 <= 220L）
  ↓ 调用动作 / 读取派生状态
lib/controllers/*.svelte.ts（复杂页面编排、手势/弹簧状态机、表单草稿）
  + 专责领域 Store（stores/device/、stores/theme/、community / ota / ai / storage-backup / notifications / glass / ambient / mascot）
  ↓ 唯一 IPC 抽象接口
lib/transport*.ts（全仓生产代码唯一允许 import @tauri-apps/api/* 的网关）
  ↓
Tauri IPC / Mock 适配器（lib/mock/ + mock-transport.ts，严禁进入生产 dist）
```

### 4.2 `LatestRequestGate` 防竞态乱序模板

```ts
export class LatestRequestGate {
  #seq = 0;
  #controller: AbortController | null = null;

  begin(): { seq: number; signal: AbortSignal } {
    this.#controller?.abort();
    const controller = new AbortController();
    this.#controller = controller;
    const seq = ++this.#seq;
    return { seq, signal: controller.signal };
  }

  isLatest(seq: number): boolean {
    return seq === this.#seq;
  }

  cancel(): void {
    this.#seq += 1;
    this.#controller?.abort();
    this.#controller = null;
  }
}
```

- 在 Store 异步查询中使用：仅当 `gate.isLatest(seq)` 为真时才写入结果与关闭 `loading` 标志，彻底消除快速切换标签/搜索时的旧响应覆写与提前关态。

### 4.3 `$effect` 杜绝布局回流环

- 需要根据响应式键变化触发布局测量时，先在 `$effect` 顶部只读取触发依赖，再将 `getBoundingClientRect` / `getComputedStyle` 与内部状态更新包裹在 `untrack(() => { ... })` 中，避免读取+写入形成同步重排死循环；容器尺寸监听统一交给 `ResizeObserver`。

---

## 5. 正交插件注册表与双生命周期编排模板

### 5.1 正交轴拆分原则（1 文件 + 1 行注册）

将多维可变能力拆分为彼此独立的注册表，核心引擎只面向插件契约调度，严禁混写巨石 `switch` 或单枚举总开关：

| 正交维度 | 注册表职责 | 严禁耦合的轴 |
| :--- | :--- | :--- |
| **主题色板** | 语义令牌、明暗方案与默认排版映射 | 材质档位、氛围粒子 |
| **表面光学材质** | `liquid` / `frosted` / `off` 的模糊、透明、折射参数 | 弹簧物理、弹性拉伸、磁吸悬停、页面转场 |
| **交互动效物理** | 弹簧参数、动效策略轴与 `prefers-reduced-motion` 收敛 | 玻璃材质开关 |
| **常驻氛围** | 可开关的低打扰背景层插件（离屏 Atlas、隐藏停机） | 一次性彩蛋剧场 |
| **一次性彩蛋/仪式剧场** | 有限时长三幕剧脚本与专属交互轨迹插件 | 用户既有常驻偏好 |
| **AI Provider** | 模型探测、鉴权与只读建议适配器 | UI 组件或单一厂商分支 |

```ts
export interface RegistryPlugin<Id extends string = string> {
  readonly id: Id;
  readonly labelKey: string;
}

export class ExtensionRegistry<P extends RegistryPlugin> {
  readonly #items = new Map<P['id'], P>();

  register(plugin: P): this {
    if (this.#items.has(plugin.id)) {
      throw new Error(`DUPLICATE_PLUGIN:${plugin.id}`);
    }
    this.#items.set(plugin.id, plugin);
    return this;
  }

  resolve(id: P['id']): P | undefined {
    return this.#items.get(id);
  }

  list(): readonly P[] {
    return [...this.#items.values()];
  }
}

// 新增扩展 = 新建 1 个模块文件 + 1 行 register(...)，核心引擎零改动：
// export const ambientRegistry = new ExtensionRegistry<AmbientPlugin>()
//   .register(sakuraBreezePlugin);
//
// 材质与动效正交解析：关闭材质（off）仅关闭光学特效，不阉割交互物理。
export interface ResolvedSurfaceConfig {
  readonly opticalEnabled: boolean;
  readonly enableSpringPhysics: boolean;
}

export function resolveSurfaceConfig(
  materialMode: 'liquid' | 'frosted' | 'off',
  motionPolicy: 'full' | 'reduced',
  prefersReducedMotion: boolean,
): ResolvedSurfaceConfig {
  return {
    opticalEnabled: materialMode !== 'off',
    enableSpringPhysics: motionPolicy === 'full' && !prefersReducedMotion,
  };
}
```

### 5.2 「常驻低打扰层 vs 一次性高光剧场」双生命周期对照表

| 维度 | 常驻背景层（Persistent） | 一次性高光剧场（Episodic） |
| :--- | :--- | :--- |
| **典型实例** | 常驻氛围模式 | 15 节日彩蛋、Konami 超频、徽章 5 连点、剧场口令 |
| **默认状态** | 默认关闭，由用户显式开启 | 不占常驻开关，由事件或自然日首遇触发 |
| **时长与结构** | 无限持续、平稳低频循环 | 严格有限时长三幕剧（开场 → 专属轨迹交互高潮 → 优雅谢幕，约 `2.2s–12.5s`） |
| **视觉与交互** | 低对比低密度、`pointer-events: none` 零遮挡 | 允许局部短时高光焦点，结束后立即让出交互层 |
| **停机与 GPU** | 窗口隐藏 / 失活立即暂停 `rAF` 归零（`0% GPU`） | 演完自动清场释放画布与定时器归零（`0% GPU`）；中断/隐藏/卸载立即销毁 |
| **偏好持久化** | 经 `VisualPreferencesDto` 落盘 | **严禁篡改用户既有常驻偏好**（仅按需记录已触发日期/防重键） |

---

## 6. 性能剖析、验证与门禁命令

- **架构与静态守门**：
  - `make ui-arch-verify`（或 `pnpm run verify:ui-arch`）：运行 `scripts/verify_ui_architecture.mjs`（规则源 `scripts/ui-arch/`），检查 UI 分层、GPU 热路径禁令、`<script>` 与 `800 L` 棘轮及 Tailwind/WKWebView 规范；
  - `node scripts/verify_rust_architecture.mjs`：检查阻塞型同步 `#[tauri::command]`、持锁阻塞 I/O、`600/800 L`、`too_many_lines` 棘轮、零新增 `block_on` 与 Cargo Feature/TLS 隔离；
  - `make check-dto`（`node scripts/generate_studio_types.mjs --check`）：校验 `162` 个 Rust DTO 与 `apps/studio/src/lib/types.generated.ts` 零漂移（已接入 `make verify` 串行 `after` 阶段）；
  - `node --test scripts/__tests__/*.test.mjs`：运行全部门禁与工具脚本单测；
  - `make check`：校验 `rulesync doctor` 零警告与零同步漂移。
- **前端与几何/纯净度回归**：
  - `pnpm run lint && pnpm run web:check && pnpm --filter @mm3a/studio test`
  - `pnpm run verify:dist-purity`、`make ui-geometry-verify`、`make ui-e2e-verify`
- **Rust 全量验证**：
  - `cargo fmt --check`
  - `cargo clippy --workspace --all-targets --all-features -- -D warnings`
  - `cargo test --workspace --all-features`
- **性能实测定位**：
  - 前端帧率与 Long Task：使用 Chromium DevTools Performance 录制 18 段 PEQ 连续拖拽、扫频分析与社区翻页，核验主线程 0 Long Task（`> 50 ms`）与帧时间 `<= 8.3 / 16.7 ms`；
  - 自动化场景巡检：`node scripts/studio-debug.mjs matrix --fail-on-error`；
  - 原生 macOS CPU/GPU：`Instruments`（Time Profiler 查主线程同步阻塞调用栈，Metal System Trace 查纹理分配与帧提交）。
