---
name: liquid-glass-motion
description: mm3a-studio 的 macOS 26/27 官方级双层防直透液态玻璃架构、Apple 液滴折射滑移物理引擎与 improve-animations 全应用动效铁律
---

当在 `apps/studio`（含 `src-tauri` 原生窗口、`src/components/ui/` 与样式令牌）开发、调整或审查液态玻璃材质与交互动效时，必须遵守本技能全部铁律。

## 1. macOS 26/27 原生与 Web 液态玻璃防直透铁律

1. **严禁整窗使用 `NSGlassEffectViewStyle::Clear (1)`**：
   - macOS 26/27 原生 `main` 与 `popover` 在 `liquid` / `frosted` 全档位一律使用 `Regular (0)`；
   - `mm3a-macos-glass` 在 `NSGlassEffectView` 下方叠加可控 `NSVisualEffectView`（`mm3a.studio.nativeGlassBackdrop`，`BehindWindow` + `Active`，`Sidebar` 对 `main` / `Popover` 对 `popover`），确保背后任何高对比文字都被柔化为氛围色晕；关闭玻璃（`mode == "off"`）时两层一并移除并恢复不透明实底；
   - 原生三档着色阶梯保持肉眼清晰区分且守住防直透下限：`subtle` (~0.78) > `balanced` (~0.58) > `vivid` (~0.40)；
   - 安全白名单仅允许 `main` 与 `popover`，严禁对透明穿透 `mascot` 施加原生玻璃。
2. **主窗口 HIG 分层与交通灯安全区**：
   - `<main>` 主内容区（`.studio-main-canvas`）维持 `96%–99%` 柔和护眼实底，严禁廉价半透明漏背后终端文字；
   - 液态玻璃重点承载于左侧导航栏、顶栏、托盘浮窗 `TrayApp`、弹窗 `AppModal`、微提示 `ToastStack`、分段滑块、卡片选择器、开关与玻璃操作按钮；
   - 仅真实 macOS Tauri Overlay 窗口挂载 `data-macos-overlay="1"` 并渲染侧栏顶部 `h-9` 交通灯 `data-tauri-drag-region` 安全区，普通浏览器 / Headless Chrome 保持 14 视图 `Δ = 0 px`。

## 2. 液滴折射滑移物理引擎（`<LiquidGlassSegment>` 与 `<LiquidCardSelector>`）

1. **严禁在 `value` 变更响应中调用 `snapToRect` 覆盖起点**：
   - `measureRects(snapToActiveIfIdle = false)` 仅在首次挂载（`!initializedSnap`）、`reducedMotion` 或 `ResizeObserver` 尺寸改变且静止时才同步坐标；
   - `$effect` 响应 `value` 切换时先 `measureRects(false)` 刷新几何，再由 `animateToIndex()` / `flyToIndex()` 从当前坐标与速度平滑起跳，保证 100% 连续滑移且随时可打断。
2. **双端 2x Retina 光学折射与静息零重影**：
   - `LIQUID_POSITION_SPRING`（`stiffness: 250, damping: 21`, `ζ ≈ 0.66`, 240Hz 子步积分）提供 ~340–420ms 丝滑液态轨迹与轻柔回弹；`frosted` 走临界阻尼无过冲；`off` 走 160ms `var(--ease-out-strong)` 平滑位移；
   - 滑移/拖动中段启用 Portal-Mirror 透镜层（`z-index: 20` + `pointer-events: none`）、`#mm3a-lens-capsule-active`（`scale 20..26`，3 通道 RGB 棱镜色散 `R=1.14x / G=1.0x / B=0.86x`）、`lensScale 1.09..1.13` 与液滴体积膨起 `1.08..1.13`；
   - 弹簧收敛至静息态后立即回落 `z-index: 2` 且 `mirrorOpacity = 0`，保障静止态文字 100% 锐利零重影。
3. **光学落地连续性与零降级泄露（Zero Optical Cliff & Zero Fallback Leak）**：
   - GPU 着色器落地收尾须引入平滑光学包络（`settleEnv`），将折射位移、穹顶曲率、色散、边缘轮廓与投影连续归零至静息态，严禁在阈值处硬切归零产生跳变断崖；
   - 非 WebGL2 降级 CSS 态（如彩色内描边与重投影）须严格限定在显式降级类名下，严禁在 GPU 淡出窗口泄露为生硬「第三中间态」；
   - 表面光学材质与交互动效物理严格正交：关闭材质（`off`）仅禁用模糊、透明与折射，弹性拉伸包裹、磁吸悬停与转场物理收敛由独立动效策略轴或 `prefers-reduced-motion` 控制。

## 3. 全应用动效规范（对齐 `improve-animations`）

1. **统一曲线令牌**（定义于 `apps/studio/src/app.css`）：
   - `--ease-out-strong: cubic-bezier(0.23, 1, 0.32, 1)`（入场、按压与默认 UI 反馈）
   - `--ease-in-out-strong: cubic-bezier(0.77, 0, 0.175, 1)`（屏内平滑位移/变形）
   - `--ease-spring-pop: cubic-bezier(0.34, 1.4, 0.64, 1)`（果冻开关、勾选徽标微弹）
2. **触感与按钮收敛**：
   - 主/次/玻璃/危险操作按钮统一复用 `.studio-btn-primary` / `.studio-btn-secondary` / `.studio-btn-glass` / `.studio-btn-danger`（`:active` `scale(0.965)` 140ms）；
   - `StudioSwitch` 保持 iOS 26 液态果冻横向拉伸（`scaleX(1.22) scaleY(0.92)`）；`StudioSlider` 拇指悬停/拖动平滑放大 `scale(1.15)`；`AppModal` 从 `scale(0.95)` + `opacity: 0` 入场（220ms）。
3. **四条不可违背红线**：
   - **全仓零 `transition: all` / `transition-all`**，必须显式列出 `transform` / `opacity` / 色彩属性；
   - **零 `scale(0)`**，入场统一从 `0.84–0.95` 起步；
   - **悬停位移动效必须门控于 `@media (hover: hover) and (pointer: fine)`**；
   - **完整响应 `prefers-reduced-motion: reduce` 与 `prefers-reduced-transparency: reduce`**；
   - 变更交互或滑块后必过 `node scripts/verify_studio_e2e_ux.mjs` 的中段帧实测断言与 `make ui-geometry-verify`。

## 4. 自动化静态架构守门员（9 条红线，永久接入 `make verify`）

每次修改前端样式、Svelte 组件、macOS 原生玻璃桥接或跨仓源码注释后，必须运行 `make ui-arch-verify`（或 `pnpm run verify:ui-arch`；Agent 机器消费可追加 `--json`），并在单测变更时运行 `node --test scripts/__tests__/verify_ui_architecture.test.mjs`。

`scripts/verify_ui_architecture.mjs`（零依赖 ESM，< 300 ms）强制守护以下 9 条错误级红线（另附 2 条建议级提示）：

1. **`tw4-double-transform`**：Tailwind v4 的 `translate-*` / `scale-*` / `rotate-*` 编译为独立 CSS 属性，严禁在同一元素或选择器上再与手写 CSS `transform: translate(...)/scale(...)/rotate(...)` 或内联 `style:transform` 同轴叠加（如 `-translate-x-1/2 -translate-y-1/2` + `transform: translate(-50%, -50%)` 导致双倍 `-100%` 偏移）；
2. **`no-transition-all`**：全仓零容忍 `transition-all` 与 CSS `transition: all` / `transition-property: all`；
3. **`no-wkwebview-backdrop-svg-url`**：严禁 `backdrop-filter: url(#...)`（macOS 27 WKWebView 静默忽略）；
4. **`no-hidden-svg-defs-opacity-zero`**：严禁承载 `<defs>`/`<filter>` 的 `<svg>` 使用 `opacity-0`、`opacity: 0`、`w-0`/`h-0`、`width="0"`/`height="0"` 或 `display: none`（会导致 WebKit 跳过 `<feImage>` 解码），须采用 `1×1` 屏幕外定位（参考 `LiquidGlassDefs.svelte`）；
5. **`no-whole-window-clear-glass`**：严禁在 `liquid_glass.rs` 或 `mm3a-macos-glass` 生产路径中将主窗/浮窗映射为 `Clear` 透字风格；
6. **`no-unconditional-set-theme-override`**：严禁在 `src-tauri/src/` 中不检查 `follow_system` 直接调用 `set_theme(Some(...))`（必须经 `resolve_window_tauri_theme(follow_system, ...)` 在跟随系统时传入 `None`）；
7. **`no-low-contrast-disabled-opacity`**：严禁交互控件使用 `disabled:opacity-40/45/50` 或非装饰文字元素使用 `opacity-40/45`，须改用 `.studio-disabled-*` 与 `--color-studio-disabled`；
8. **`no-inline-color-scheme-override`**：严禁在 `.svelte` 组件内硬编码 `color-scheme:` 覆写三主题根配置；
9. **`no-process-task-id-in-comments`**：严禁在源码注释（`crates/`、`apps/studio/src/`、`apps/studio/src-tauri/src/`、`firmware/tools/`、`scripts/`）中泄漏一次性开发批次、临时任务或工位标号，仅保留永久业务契约与规范引用（`ADR-xxx`、`E-xx`、`C10`、`F31`、`W3C` 等放行）；
10. **建议级护栏（`warning`）**：`no-uncontrolled-focus-within-ring`（改用 `:has(:focus-visible)` 避免鼠标点击出现静态聚焦框）与 `no-ungated-hover-transform`（CSS `:hover` 位移/缩放包裹于 `@media (hover: hover) and (pointer: fine)`）。

极少数确需豁免的单行必须显式附带规则 ID 与理由：`/* arch-guard-ignore: <ruleId> (<reason>) */`（无理由或未知规则 ID 均会被拒绝放行）。
