---
root: false
targets: ["cursor", "antigravity-cli", "codexcli"]
description: "MM3A Studio 二次元视觉双主题、多语言字体、原创声学助教槽位与 UI 彩蛋开发规范"
globs: ["apps/studio/**", "docs/VISUAL_DESIGN_AND_EASTER_EGGS.md"]
---

# 二次元美学、双主题、多语言字体与 UI 彩蛋规范

MM3A Studio 以「**水月声学研究所（精密 VDSF 声学仪表 × 轻二次元美学）**」为核心视觉气质，所有前端页面与组件开发必须遵循 `docs/VISUAL_DESIGN_AND_EASTER_EGGS.md`：

1. **三主题语义变量与多语言字体强制约束**：
   - 必须同时适配 `starlight-monitor`（星月监听暗色，默认）、`sakura-sky`（樱羽晴空亮色）与 Konami 解锁的 `vdsf-overdrive`（星月超频隐藏主题）。
   - 严禁在组件、SVG 或 CSS 中硬编码仅适配单主题的明暗颜色或覆盖 `color-scheme`；背景、面板、边框、文字、曲线与主辅色一律走 `app.css` 语义变量（目标硬件 WS2812B 物理 RGB 色板除外）。
   - `app.css` 与 `i18nStore` 须同步更新 `<html lang>`、`document.title` 与多语言字体回退栈（兼容 `zh-CN`、`en-US` 并预留 `ja-JP`），数字格式化统一走 `Intl.NumberFormat(locale)`。
2. **偏好跨窗同步与原创声学助教版权红线**：
   - 主题、语言（`StudioLocale`）与纯净监听模式统一经 Rust `VisualPreferencesDto` 磁盘持久化与 Tauri Event 跨双窗口同步，不依赖易失效的 `localStorage` 跨窗事件。
   - 严禁在仓库中提交水月雨官方版权角色立绘、商图或版权语音切片；默认使用原创轻量 SVG 星月助教，支持本地自定义上传（严格校验 `data:image/` 前缀与体积上限常量）与“纯净监听模式”一键隐藏。
3. **UI 交互彩蛋边界**：
   - Konami 秘籍（`↑↑↓↓←→←→BA`，含 `↑↑↑` 正确状态机回退）、连续点击徽章（具名常量 5 次 / 2000 ms）与深夜/纪念日问候彩蛋必须是非侵入式的：焦点在输入框内禁止拦截按键；所有动效与 VU 刷新遵循 `prefers-reduced-motion`；彩蛋文案收口于 `src/lib/i18n/locales/`（Store 仅存 ID/索引），绝不发送未授权硬件指令或降低 OTA 安全警示可读性。
