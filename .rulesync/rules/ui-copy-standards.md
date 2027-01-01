---
root: false
targets: ["antigravity-cli", "claudecode", "cursor"]
description: "终端产品文案、对外展示文档与阅读体验规范（禁止内部任务号、开发黑话、测试 KPI 与首屏文字墙外泄）"
globs: ["apps/studio/**", "apps/site/**", "crates/mm3a-cli/**", "README.md", "README.en.md", "CHANGELOG.md", "docs/VISUAL_DESIGN_AND_EASTER_EGGS.md", "docs/GITHUB_SEO_CHECKLIST.md"]
---

# 终端产品文案、对外文档与阅读体验规范

所有面向真实用户的触点——应用 UI（主控台/报错/托盘/助教/彩蛋）、产品官网（`apps/site`）、仓库门面（`README.md`/`README.en.md`）与发版说明（`CHANGELOG.md`/GitHub Releases）——必须站在**真实终端用户视角与产品功能价值**写作，与开发者内部信息严格分离（UI 细则另见 `docs/VISUAL_DESIGN_AND_EASTER_EGGS.md` 与 `i18n.test.ts`）。

## 1. 五类硬禁令

1. **防御性自证**：禁“绝不乱写/绝不会/绝不落盘/稳稳拦截/零 Flash 写入/零磨损/zero reckless/never recklessly”等发誓表功文案；安全由代码保证，界面只述状态与能力。
2. **内部任务与开发/逆向黑话外泄**：面向用户的界面、官网、README 与发版日志严禁出现内部任务/波次号（`W70`/`W78B`/`W88`/`REQ-*`/`Check 1..7`/`Case U-09`）、补丁/锚点/洞位代号（`C10`/`C13`/`C18`/`C19`/`27 洞`/`67 锚点`/`Module D`/`XRES`/`Unicorn 7+1`）与底层协议/芯片代号（`ADR-xxx`、`勘误 E-xx`/`Erratum E-xx`、`Fail-Closed`、`SPI NOR`、`XCOD`、`APPUHDR5`、`0xC6A3A868`、`0xFFFFFFFF`、`HID 0x..`、`GAIA F..`、`BLE FF15`、`90 8B FF`、`UAC1 FU2`、`35D8:012E`、`WS2812B`、`BT8961B`、`ACM8625S`、`PRE_GAIN` 原始变量名、`mm3a-core`、`L4 Keyring`、`NSWorkspace`）。
3. **内部测试 KPI 指标外泄**：禁止把内部压测或 QA 验收指标（如后台 CPU 百分比、冷启毫秒数、AutoEQ 求解毫秒、寄存器量化误差、bundle gzip 体积、强制回流耗时）当成面向普通用户的卖点大表或数字卡片陈列；需表达流畅省电时仅用一句自然人话带过。
4. **恐吓、黑话与滥用感叹号**：禁“护盘中/必变砖/蓝灯死机/硬锁止/乱写/blue-LED lockup/brick”；UI 提示、报错、清单与气泡**原则禁用 `!`/`！`**。
5. **实现细节泄漏与首屏文字墙**：禁暴露补丁字节数、内部 crate 或开发态自述；禁止在 README 或官网首屏塞入多列长段落文字墙、居中窄列挤压表格或每格重复堆叠状态药丸徽章。

## 2. 阅读动线、分层与门禁

- **用户优先阅读顺序（README / 官网 / Release Notes）**：遵循「一句话产品价值 → 3 秒极简一眼对比（左对齐、每格限一行短句，细粒度对照跳转独立完整页）→ 快速下载与上手 → 真实界面实拍 → 安全与隐私安心承诺 → 赞赏支持 → **面向开发者的架构图/验签命令/底层技术文档统一沉底或折叠 `<details>`**」；发版日志以真实用户可感知的功能与体验为准，首发正式版须按完整产品亮点呈现，绝不写成内部波次增量流水账。
- **底层术语唯一白名单**：`DebugView`、默认收起的折叠技术附录（`<details>`）、诊断日志/控制台、`mm3a-cli --json` 与错误码、源码/测试与 `docs/` 内部技术文档。
- **语调与安全语义**：消费级监听中性双语表达，受限/报错用三段式「当前状态 / 客观原因 / 下一步建议」；去黑话与 `!`/`！` 同时 100% 保留真实安全提醒（存储保护、拔 USB-C、交流供电、完刷保连 ≥5 s、清配对二次确认）。
- **门禁**：`apps/studio/src/lib/__tests__/i18n.test.ts` 自动扫描应用非 `debug` 命名空间；修改任何面向用户的 README / 官网 / Release 文案须人工复核阅读节奏、表格列宽与黑话零外泄，并过 `pnpm --filter @mm3a/studio test` / `make site-check` / `make check`。
