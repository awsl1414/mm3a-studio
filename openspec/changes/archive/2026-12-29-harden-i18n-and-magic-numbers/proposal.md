# Proposal: 全仓 i18n 国际化底座、魔术数字唯一源收口与 `uv` 离线仿真强门禁

## Why

在完成基础安全红线与单一真相源（SSOT）加固后，针对高拓展性与高可维护性目标进行的二次全仓专项审计发现两类系统性结构债：

1. **国际化（i18n）尚未建立基础设施且存在前后端越界**：
   - `apps/studio/src/` 内 10 个视图组件、4 个 Store、`constants.ts` 与 `easter-eggs.ts` 散落大量硬编码中文文案；部分状态（`secretQuote`、`temporalGreeting`、`avatarError`、`statusMessage`、`hubAccountName`、`createDisconnectedSnapshot`）直接存储预渲染中文字符串，切换语言后无法自动更新。
   - `apps/studio/src-tauri/` 中的原生系统托盘菜单（`tray.rs`）、窗口标题与 `CommandError.message` 写死中文且部分 `CommandError.details` 缺少机器可读 `reason` 键，无法在不破坏硬件错误透明度的前提下由前端按语言渲染。
   - `stores/index.ts` 启动时存在内存态 `StudioState::default()` 覆盖前端 `localStorage` 偏好的现存缺陷，扩展 `locale` 后会导致重启丢失语言选择。
2. **魔术数字跨层重复与散落**：
   - 协议与声学物理边界（PEQ 范围、`PRE_GAIN`、主音量 `16` / `45.0 dB`、休眠超时 `60..=65534` / `1139 s`、定时关机 `1..=254`、左右平衡 `-6.0..=6.0` / `0.05 dB`、LED 默认值）在 Rust（`mm3a-protocol`、`mm3a-community`、`mm3a-transport`、`mm3a-cli`、`src-tauri`）、TypeScript 与 Python 间存在 2–5 份重复硬编码。
   - `.fot`/XRES 容器偏移、GAIA 操作码、BLE `FF15` 帧头常量、Core 时序基线与前端防抖/限流/VU/上传阈值仍有大量裸字面量。
3. **Python 离线仿真环境未标准化接入 `uv`**：
   - 需通过 `pyproject.toml` 声明 `uv` 管理的固件仿真依赖（`unicorn` / `capstone`），并让 `scripts/verify.mjs` 自动优先发现 `.venv/bin/python`，使本地 `make verify` 直接跑满 5/5 Unicorn RV32IMC 实证门禁。

## What Changes

1. **治理与工具链底座（Batch A）**：
   - 在 `.rulesync/rules/rust-tauri-svelte.md` 固化“i18n 零硬编码与错误码本地化”及“禁止魔术数字”两条长期工程规范，并执行 `make sync`；
   - 新增 `pyproject.toml`（声明 `uv` 固件仿真依赖）并升级 `scripts/verify.mjs` 自动优先探测项目本地 `.venv/bin/python` 激活 Unicorn 5/5 强门禁。
2. **Rust & Python 魔术数字唯一真相源收口 + `StudioLocale` 跨层契约（Batch B）**：
   - 在 `mm3a-protocol::constants`、`mm3a-fot::layout`、`mm3a-core`、`mm3a-transport`、`mm3a-community`、`mm3a-cli` 全面清除重复与裸魔术数字；
   - 在 `mm3a-core::prefs` 定义 `StudioLocale`（`zh-CN` / `en-US`，预留 `ja-JP`）并扩展 `StudioPreferences.locale`；
   - 在 `firmware/tools/{manifest_loader,mm3a_fot_tool,check_upstream_firmware,mm3a_unicorn_verify}.py` 收口全部 `.fot`/XRES/XIP/ACM/USB 具名常量。
3. **`apps/studio` 全栈强类型 i18n 底座、文件偏好持久化与前端常量收口（Batch C）**：
   - `src-tauri` 接入 `mm3a_core::StudioLocale` 与文件持久化 `PreferenceStore`（根治重启覆写缺陷）、实现原生托盘菜单与双窗口标题随 `locale` 实时重建同步、补齐全量 `CommandError.details.reason` 并收口 `state.rs`/`tray.rs` 魔术数字；
   - 前端落地零新增依赖的强类型 Svelte 5 Runes `src/lib/i18n/`（`zh-CN` + `en-US` 同构分模块字典 + `satisfies Messages` + `formatCommandError` + `Intl.NumberFormat` + HTML `lang`/多语言字体栈），将全部 Store 改为存储 ID/结构化状态，全量替换 10 个视图组件硬编码文案，在主控台与托盘浮窗顶部提供一键语言切换，同步收口全部前端魔术数字并新增 `i18n.test.ts`（防漏翻/英文零残留汉字/双语 OTA 安全红线回归）。

## Non-Goals

- 严守 `docs/FEATURE_TREE.md` 全部显式非目标（不引入 18–26 段非对称 PEQ、夜间 MB-DRC、3 ms 热切混音器、有线 USB 刷机 `MSC 0xF0`/`HID 0x3A`、原厂 `1.2.5` 高频 `HID 0x23` 音量或 LHDC/UAC 2.0 伪支持）。
- 底层协议与硬件 crates（`mm3a-protocol`、`mm3a-fot`、`mm3a-transport`、`mm3a-core`、`mm3a-community`）不引入重型本地化框架；CLI 自动化契约保持依赖稳定 `code`/`details` 而非本地化 `message`。
- 本次首期完整交付 `zh-CN` 与 `en-US` 两套语言包并预留 `ja-JP` 扩展与字体栈，暂不机翻日文文案。
- 不引入 `svelte-i18n`、`typesafe-i18n` 等遗留或过重第三方 i18n 依赖。
