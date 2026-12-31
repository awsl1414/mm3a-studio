---
root: false
targets: ["antigravity-cli", "claudecode", "cursor"]
description: "MM3A Studio 正交外观极性（light/dark/system）× 双变体主题家族、多语言字体、原创声学助教槽位与 UI 彩蛋开发规范"
globs: ["apps/studio/**", "docs/VISUAL_DESIGN_AND_EASTER_EGGS.md"]
---

# 正交外观模式、双变体主题家族、多语言字体与 UI 彩蛋规范

视觉遵循 `docs/VISUAL_DESIGN_AND_EASTER_EGGS.md` 与 `ui-copy-standards.md`：

1. **正交外观极性与双变体主题家族（macOS 范式）**：
   - **外观极性**（`AppearanceMode`: `light` | `dark` | `system`，默认 `system`）与 **主题家族**（`sakura-sky` | `starlight-monitor` | `vdsf-overdrive` | 自定义 `variants.{light, dark}`，默认 `sakura-sky`）严格正交：切换主题家族绝不关闭 `appearanceMode = "system"`，切换外观极性绝不篡改当前主题家族。
   - 根 DOM 同步双属性 `html[data-theme][data-scheme]`；CSS 暗色极性样式与 WebGL2 光学上下文一律读取 `[data-scheme="dark"]`，严禁以 `[data-theme="starlight-monitor"]` 或 `[data-theme="vdsf-overdrive"]` 代指暗色模式；禁硬编码明暗色或覆写 `color-scheme`；同步 `<html lang>`、`document.title`、字体栈与 `Intl.NumberFormat(locale)`。
2. **偏好与版权红线**：主题/`AppearanceMode`/`StudioLocale`/纯净监听模式经 Rust `VisualPreferencesDto` 落盘与 Tauri Event 跨桌面三窗（`main`/`popover`/`mascot`）同步（不靠 `localStorage`，首帧防闪烁仅限 `boot-hint` + `public/boot-theme.js`）；禁提交官方版权立绘/商图/语音，默认内置三位原创透明 WebP 声学伙伴（米娅/小晴/露娜），自定义上传校验 `data:image/` 与体积上限常量，支持纯净监听模式隐藏。
3. **非侵入彩蛋**：Konami/徽章连点/时段问候须非侵入、输入框内禁拦截、遵循 `prefers-reduced-motion`，文案归口 `i18n/locales/`（Store 仅存 ID/索引），绝不发未授权硬件指令或弱化 OTA 安全警示。
4. **双生命周期设计（常驻低打扰层 vs 一次性高光剧场）**：
   - **常驻背景层**（如常驻氛围模式）：默认关闭、无限持续、克制低对比低密度、零交互遮挡，窗口隐藏即停机归零（`0% GPU`）；
   - **一次性彩蛋/仪式剧场**（如 15 节日彩蛋、Konami 超频、徽章 5 连点、剧场口令）：由事件或自然日首遇触发，采用严格有限时长三幕剧（开场 → 专属轨迹交互高潮 → 优雅谢幕，约 `2.2s–12.5s`），演完自动清场归零（`0% GPU`），**绝不篡改用户既有常驻偏好**。
