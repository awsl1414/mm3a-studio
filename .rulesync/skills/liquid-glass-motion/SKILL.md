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

## 2. WebGL2 液滴折射滑移物理引擎（`LiquidGlassSegment` / `LiquidCardSelector` / `MobileBottomDock`）

1. **严禁在 `value` 变更响应中调用 `snapToRect` 覆盖起点**：
   - `measureRects(snapToActiveIfIdle = false)` 仅在首次挂载、`reducedMotion` 或 `ResizeObserver` 尺寸改变且静止时同步坐标；
   - `$effect` 响应 `value` 切换时先刷新几何，再由 `animateToIndex()` / `flyToIndex()` 从当前坐标与速度平滑起跳，保证连续滑移且随时可打断。
2. **MIT 移植 WebGL2 光学渲染核与 SSOT 模块地图**：
   - 光学折射与弹簧模型基于 MIT 协议移植适配自 `bilalgursen/liquid-glass`（commit `64e81488d06060c6e5d3a4625a25d8fcf31afc0b`，原始授权见 `apps/studio/src/lib/liquid-glass/LICENSE-UPSTREAM-MIT.txt`）；
   - 单一真相源模块地图：`apps/studio/src/lib/liquid-glass/{optical-constants,droplet-lifecycle,shaders,renderer,geometry,dom-capture,scissor,engine,types,index}.ts`（经 `sharedLiquidGlassRenderer` 与 `LiquidGlassDropletCanvas.svelte` 直出，不再使用旧式 SVG `<feDisplacementMap>` 折射滤镜）；
   - 已彻底删除历史过渡入口 `apps/studio/src/lib/liquid-glass-gl.ts` 与 `apps/studio/src/lib/liquid-glass/dom-extractors.ts`，并同步将分段控制器拆分为 `apps/studio/src/lib/ui-engines/{liquid-segment-controller.svelte,segment-dom-mount,segment-physics-stepper,segment-pointer-session,segment-selection-sync,thumb-dom-sync}.ts`；**已移除全部 3 条遗留 UI 架构文件行数棘轮**（`liquid-segment-controller.svelte.ts`、`spring-physics.ts`、`LiquidGlassDropletCanvas.svelte`）；
   - 光学特性：中心高原区保持 **1:1 清澈清晰（零色散、零速度拖影）**，物理折射、微妙边缘色散与窄镜面高光严格收敛于**外周薄倒角带**；纹理采样上限为 **`3×` DPR**（`MAX_DEVICE_PIXEL_RATIO = 3`），频响图/电平表 Canvas2D 统一封顶 **`2×` DPR**（`EQ_CHART_MAX_DPR = 2`），移动端与 Android WebView 同步收紧 CSS 模糊半径（`--lg-blur: 14px/16px`，Android `10px`）削减 Skia 多遍填充率；`resolveBackingSurfaceRgb()` 自底向上合成半透明祖先表面确保深浅主题与裸轨落位色差归零，OTA 锁定态下裸轨分段保持清晰对比边界。
3. **落位零跳变衔接（`computeHandoffEnvelope`）与弹簧归口**：
   - 弹簧与解析阻尼积分归口 `apps/studio/src/lib/spring-physics.ts`（含 `AnalyticalSpring`、`LIQUID_POSITION_SPRING` `stiffness: 250, damping: 21`、`FROSTED_POSITION_SPRING` 临界阻尼无过冲等）；上游角频率/阻尼比参数 `UPSTREAM_SPRINGS` 与三档缩放 `GLASS_INTENSITY_SCALES` 归口 `optical-constants.ts`；
   - `computeHandoffEnvelope()`（`HANDOFF_CROSSFADE_END = 0.14`、`HANDOFF_SETTLE_EPSILON = 0.008`）按连续光学包络同步推进 `pressClear` / `frost`（`1 - pressClear`）/ `gpuAlpha` / `thumbOpacity`，杜绝双胶囊重影、阈值硬切断崖与落位亚像素跳变，静息后归零退场实现 **0% 空闲 GPU 开销**；
   - 非 WebGL2 `css-fallback` 态严格限定于显式降级类名下，关闭材质（`off`）仅禁用光学特效，绝不阉割交互动效物理。
4. **移动端悬浮液态底栏（`lensMode="tab"`）**：
   - 物理核心与 DOM 驱动归口于 `apps/studio/src/lib/mobile/{tab-bar-motion,dock-motion-driver}.ts`（移植自上游 `glass-tab-bar-motion.ts`，复用 `stepAnalyticalSpring`）；
   - `MOBILE_DOCK_LENS_CAPS` 启用 `lensMode: 'tab'`、`clampToTrackBounds: true`、`maxLiftScaleX: 1.09`、`maxLiftScaleY: 1.15`、`restSync: true`：静止与滑动视觉 1:1 合一，拖拽支持速度拉伸与轨道越界橡胶回弹，且严格约束在底栏内界不遮挡系统手势指示条；
   - `shouldPreferCssDropletEngine()` 在 Android WebView 中保留普通分段走 CSS，同时对常驻悬浮底栏（`dock` / `tab` 模式，静息 0% GPU）放行原生高 DPI WebGL2 `tabLens`。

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
