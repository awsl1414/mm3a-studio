---
name: liquid-glass-motion
description: mm3a-studio 的 macOS 26/27 官方级双层防直透液态玻璃架构、WebGL2 液滴折射滑移物理引擎与全应用动效铁律
---

当在 `apps/studio`（含 `src-tauri/src/liquid_glass/`、`src/lib/liquid-glass/`、`src/components/ui/` 与样式令牌）开发、调整或审查液态玻璃材质与交互动效时，必须遵守本手册。

## 1. macOS 26/27 原生与 Web 液态玻璃防直透铁律

1. **严禁整窗使用 `NSGlassEffectViewStyle::Clear (1)`**：
   - 原生 `main` 与 `popover` 在 `liquid` / `frosted` 全档位一律使用 `Regular (0)`；
   - `mm3a-macos-glass` 在 `NSGlassEffectView` 下方叠加可控 `NSVisualEffectView`（`mm3a.studio.nativeGlassBackdrop`，`BehindWindow` + `Active`，`Sidebar` 对 `main` / `Popover` 对 `popover`），确保背后高对比文字被柔化；关闭玻璃（`mode == "off"`）时两层一并移除并恢复不透明实底；
   - 参数解析归口于 `apps/studio/src-tauri/src/liquid_glass/`：三档着色阶梯严格递减（`subtle` >= 0.75 > `balanced` > `vivid` >= 0.38，相邻差值 >= 0.14）；
   - 安全白名单仅允许 `main` 与 `popover`，严禁对透明穿透 `mascot` 施加原生玻璃。
2. **主窗口 HIG 分层与交通灯安全区**：
   - `<main>` 主内容区（`.studio-main-canvas`）维持柔和护眼实底，严禁半透明漏背后文字；
   - 液态玻璃重点承载于左侧导航栏、顶栏、托盘浮窗 `TrayApp`、弹窗 `AppModal`、微提示 `ToastStack`、分段滑块、卡片选择器、开关与玻璃操作按钮；
   - 仅真实 macOS Tauri Overlay 窗口挂载 `data-macos-overlay="1"` 并在侧栏顶部预留交通灯 `data-tauri-drag-region` 安全区，普通浏览器 / Headless Chrome 保持 0 px 跳变。

## 2. WebGL2 液滴折射滑移物理引擎（`LiquidGlassSegment` / `LiquidCardSelector`）

1. **严禁在 `value` 变更响应中调用 `snapToRect` 覆盖起点**：
   - `measureRects(snapToActiveIfIdle = false)` 仅在首次挂载、`reducedMotion` 或 `ResizeObserver` 尺寸改变且静止时同步坐标；
   - `$effect` 响应 `value` 切换时先刷新几何，再由 `animateToIndex()` / `flyToIndex()` 从当前坐标与速度平滑起跳，保证连续滑移且随时可打断。
2. **全局单例 WebGL2 渲染核与连续落地**：
   - 光学折射由 `apps/studio/src/lib/liquid-glass/`（`engine.ts`/`renderer.ts`/`shaders.ts`/`geometry.ts`/`scissor.ts`/`dom-capture.ts`/`dom-extractors.ts`，兼容入口 `liquid-glass-gl.ts`）经 `sharedLiquidGlassRenderer` 与 `LiquidGlassDropletCanvas.svelte` 直出，不再使用旧式 SVG `<feDisplacementMap>` 折射滤镜；
   - 弹簧常量归口 `apps/studio/src/lib/spring-physics.ts`：`LIQUID_POSITION_SPRING`（`stiffness: 250, damping: 21`）、`FROSTED_POSITION_SPRING`（临界阻尼无过冲）；`off` 模式走平滑 CSS 位移；
   - GPU 着色器落地收尾须经平滑光学包络（`settleEnv`）连续归零折射位移、穹顶曲率、色散与投影，严禁阈值硬切断崖；
   - 非 WebGL2 `css-fallback` 态须严格限定于显式降级类名下，严禁在 GPU 淡出窗口泄露为中间态；关闭材质（`off`）仅禁用光学特效，绝不阉割交互动效物理。

## 3. 全应用动效规范

1. **统一曲线令牌**（定义于 `apps/studio/src/app.css`）：
   - `--ease-out-strong: cubic-bezier(0.23, 1, 0.32, 1)`（入场、按压与默认 UI 反馈）
   - `--ease-in-out-strong: cubic-bezier(0.77, 0, 0.175, 1)`（屏内平滑位移/变形）
   - `--ease-spring-pop: cubic-bezier(0.34, 1.4, 0.64, 1)`（果冻开关、勾选徽标微弹）
2. **触感与按钮收敛**：
   - 按钮统一复用 `.studio-btn-primary` / `.studio-btn-secondary` / `.studio-btn-glass` / `.studio-btn-danger`；`StudioSwitch`、`StudioSlider` 与 `AppModal` 遵循统一按压缩放与入场时序。
3. **四条不可违背红线**：
   - 零 `transition: all` / `transition-all`，显式列出动效属性；
   - 零 `scale(0)`，入场从 `0.84–0.95` 起步；
   - 悬停位移动效门控于 `@media (hover: hover) and (pointer: fine)`；
   - 完整响应 `prefers-reduced-motion: reduce` 与 `prefers-reduced-transparency: reduce`；变更交互后必过 `make ui-e2e-verify` 与 `make ui-geometry-verify`。

## 4. 自动化静态架构守门员

规则清单唯一真相源位于 `scripts/ui-arch/shared.mjs`（UI：18 条 `error` + 2 条 `warning`）与 `scripts/verify_rust_architecture.mjs`（Rust 含 `no-whole-window-clear-glass`、`no-unconditional-set-theme-override`）：

- 每次修改样式、Svelte 组件、`src-tauri/src/liquid_glass/` 或源码注释后，运行 `make ui-arch-verify`（Agent 可追加 `ARGS="--json"`）；改动守门脚本时补跑 `node --test scripts/__tests__/verify_ui_architecture.test.mjs`。
- 关键防线涵盖：Tailwind v4 双变换、禁 `transition-all`、禁 WKWebView `backdrop-filter: url(#...)`、禁隐藏 SVG `<defs>`（`opacity-0`/`0x0`/`display:none`）、禁旧 SVG 折射滤镜、低对比 `disabled:opacity-*`、禁内联 `color-scheme:` 覆写、禁 `leading-none` 裁切下伸部、禁业务 `localStorage`、UI/IPC 分层、GL 热路径同步屏障、高频图表 SVG 模糊、`$effect` 回流环、组件 `<script>` 与单文件 `800 L` 棘轮、注释卫生与弃用 API 检查；Rust 侧守护禁整窗 `Clear` 与无 `follow_system` 检查的 `set_theme(Some(...))`。
- 极少数确需豁免的单行必须附带规则 ID 与括号理由：`/* arch-guard-ignore: <ruleId> (<reason>) */`。
