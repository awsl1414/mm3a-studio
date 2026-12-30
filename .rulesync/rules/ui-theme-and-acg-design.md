---
root: false
targets: ["cursor", "antigravity-cli", "codexcli"]
description: "MM3A Studio 二次元视觉双主题、多语言字体、原创声学助教槽位与 UI 彩蛋开发规范"
globs: ["apps/studio/**", "docs/VISUAL_DESIGN_AND_EASTER_EGGS.md"]
---

# 三主题、多语言字体与 UI 彩蛋规范

视觉遵循 `docs/VISUAL_DESIGN_AND_EASTER_EGGS.md` 与 `ui-copy-standards.md`：

1. **三主题与排版**：适配 `starlight-monitor`（默认暗）、`sakura-sky`（亮）、`vdsf-overdrive`（隐藏）；禁硬编码单主题明暗色或覆写 `color-scheme`（硬件 RGB 除外）；同步 `<html lang>`、`document.title`、多语言字体栈（`zh-CN`/`en-US`/预留 `ja-JP`）与 `Intl.NumberFormat(locale)`。
2. **偏好与版权红线**：主题/`StudioLocale`/纯净监听模式经 Rust `VisualPreferencesDto` 落盘与 Tauri Event 跨双窗同步（不靠 `localStorage`）；禁提交官方版权立绘/商图/语音，默认原创轻量 SVG 助教，自定义上传校验 `data:image/` 与体积上限常量，支持纯净监听模式隐藏。
3. **非侵入彩蛋**：Konami/徽章连点/时段问候须非侵入、输入框内禁拦截、遵循 `prefers-reduced-motion`，文案归口 `i18n/locales/`（Store 仅存 ID/索引），绝不发未授权硬件指令或弱化 OTA 安全警示。
