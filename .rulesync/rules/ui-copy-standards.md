---
root: false
targets: ["antigravity-cli", "claudecode", "cursor"]
description: "终端产品文案专业度与内部工程心智防泄漏规范（禁止防御性自证、恐吓黑话与底层代号外泄）"
globs: ["apps/studio/**", "crates/mm3a-cli/**", "docs/VISUAL_DESIGN_AND_EASTER_EGGS.md"]
---

# 终端产品文案与防泄漏规范

面向用户的 UI 文案、报错、托盘、助教气泡与彩蛋须冷静克制（细则见 `docs/VISUAL_DESIGN_AND_EASTER_EGGS.md` 与 `i18n.test.ts`）。

## 1. 四类禁令

1. **防御性自证**：禁“绝不乱写/绝不会/绝不落盘/稳稳拦截/零 Flash 写入/零磨损/zero reckless/never recklessly”等发誓表功文案；安全由代码保证，界面只述状态。
2. **内部工程/逆向术语外泄**：普通界面禁现 `ADR-xxx`、`勘误 E-xx`/`Erratum E-xx`、`Fail-Closed`/`fail-closed`、`SPI NOR`、`单 Bank XCOD`/`XCOD`、`APPUHDR5`、`0xC6A3A868`、`0xFFFFFFFF`、`HID 0x..`、`GAIA F..`、`BLE FF15`、`90 8B FF`、`UAC1 FU2`/`UAC 1.0 FU2`、`35D8:012E`、`WS2812B`、`BT8961B`、`ACM8625S`、`mm3a-core`。
3. **恐吓、黑话与感叹号**：禁“护盘中/必变砖/蓝灯死机/硬锁止/乱写/blue-LED lockup/brick”；提示、报错、清单与气泡**原则禁用 `!`/`！`**。
4. **实现细节泄漏**：禁向普通用户暴露补丁字节数、内部 crate、静音模板字节或开发态自述（如“13 字节原地恢复”“160 B 静音模板”“走 mm3a-core BLE”）。

## 2. 边界、语调与门禁

- **仅允许底层术语**：`DebugView`/折叠技术详情、诊断日志/控制台、`mm3a-cli --json` 与错误码、源码/测试/技术文档；**严禁泄漏**：主控台、调音与社区、灯光与休眠、固件升级向导、托盘浮窗、顶栏徽章、状态卡、助教气泡、彩蛋与普通错误消息。
- **语调与安全语义**：消费级监听中性双语表达，受限/报错用三段式「当前状态 / 客观原因 / 下一步建议」；去黑话与 `!`/`！` 同时 100% 保留安全红线（存储保护、拔 USB-C、交流供电、完刷保连 ≥5 s、清配对关机二次确认）。
- **门禁**：`apps/studio/src/lib/__tests__/i18n.test.ts` 自动扫描 `zhCN`/`enUS` 全非 `debug` 命名空间，改文案必过 `pnpm --filter @mm3a/studio test`。
