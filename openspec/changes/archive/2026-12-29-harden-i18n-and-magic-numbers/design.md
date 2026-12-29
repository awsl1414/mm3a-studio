# Design: 全仓 i18n 国际化底座与魔术数字单一真相源收口

## Context

`mm3a-studio` 面向中/英/日多区域桌面与移动端用户，同时横跨 Rust、TypeScript/Svelte 5 与 Python 三种语言栈。本设计确立两项长期基座标准：**前后端解耦的强类型零依赖 i18n 架构**与**跨语言具名常量单一真相源体系**，并接入 `uv` `.venv` 自动触发本地 5/5 Unicorn RV32IMC 离线仿真强门禁。

## Decisions

### 1. 全栈 i18n 国际化架构

1. **跨层 `StudioLocale` 唯一定义（`crates/mm3a-core/src/prefs.rs`）**：
   - 定义 `StudioLocale::{ZhCn ("zh-CN"), EnUs ("en-US")}`（默认 `ZhCn`，代码注释与字体栈预留 `ja-JP`），合入 `StudioPreferences`（带 `#[serde(default)]` 兼容历史偏好）与 `apps/studio/src-tauri` 的 `VisualPreferencesDto`。
   - `StudioLocale` 与 `mm3a_community::CommunityRegion` 保持解耦，互不强绑定。
2. **文件型持久化 `PreferenceStore` 根治重启覆写**：
   - 在 `apps/studio/src-tauri` 实现基于 `app.path().app_config_dir()` 的文件持久化偏好存储（实现 `mm3a_core::PreferenceStore`，写入 `preferences.json`，测试态支持内存存储），使 Rust 成为 `theme`/`locale`/`pure_monitor_mode`/`minimize_to_tray` 的磁盘真相源；前端 `localStorage` 退居首帧防闪烁缓存，消除重启时默认内存态覆盖用户偏好的问题。
3. **原生桌面托盘菜单与双窗口标题实时同步（`src-tauri/src/tray.rs`）**：
   - 提供 `tray_strings(locale: StudioLocale)` 与 `sync_desktop_locale(app: &AppHandle, locale: StudioLocale)`，在 `set_visual_preferences` 时单次事件循环内同步重建托盘菜单、更新 Tooltip、刷新 `main` 与 `popover` 原生窗口标题，并经 `studio://preferences-updated` 与 `studio://snapshot-updated` 同步全部前端窗口。
4. **错误展示权收归前端，绝不吞错**：
   - `src-tauri/src/error.rs`、`state.rs` 与 `mock-transport.ts` 为所有 `CommandError` 路径补齐结构化 `details.reason` 与上下文字段（`message` 保留作日志与未知错误兜底）；
   - 前端 `src/lib/i18n/error-formatter.ts` 依据 `code + details` 渲染本地化错误消息，未覆盖分支回退到 `errors.byCode[code]` + 技术原文详情。
5. **零依赖强类型 Svelte 5 Runes i18n 引擎（`apps/studio/src/lib/i18n/`）**：
   - 采用分模块 TypeScript 字典树（`locales/zh-CN/*.ts` 与 `locales/en-US/*.ts`），以 `zhCN` 推导 `Messages` 类型并要求 `enUS satisfies Messages`，通过纯函数表达插值与英文复数；
   - `i18nStore`（Svelte 5 `$state` + `$derived`）提供 `locale`、`m`、`setLocale()`、`toggleLocale()`、`formatNumber()` 与 `applyDocumentLocale(windowKind)`（同步 `<html lang>` 与 `document.title`）；
   - 所有 Store（`theme`/`ota`/`device`/`automation`）仅存储 ID、枚举或结构化载荷，绝不缓存预渲染译文；
   - `i18n.test.ts` 强门禁校验：全键集合 100% 严格相等、定长数组长度一致、函数 arity 一致、所有叶节点非空、`enUS` 全树零意外中文字符、中英双语 BLE OTA 5 步安全清单均含 `BLE FF15`/`90 8B FF`/拔 USB-C 警示且无有线刷机误导。

### 2. 魔术数字单一真相源收敛

1. **Rust 核心与协议层**：
   - `mm3a-protocol::constants` 成为协议帧头/长度、硬件与声学物理边界（`PEQ_*`、`MASTER_VOL_MAX/RANGE_DB`、`PRE_GAIN_*`、`LR_BALANCE_*`、`SLEEP_TIMEOUT_*`、`OFF_TIMER_*`、`PROMPT_TONE_VOLUME_MAX`、`LED_BRIGHTNESS_MAX`、`VU_CLIPPING_PEAK_THRESHOLD`、`HID_SNAPSHOT_PAGE_*`、`V2_SNAPSHOT_PAGE*_MAGIC`、`V2_PROFILE_ID_*`、`SYS52_RATE_*`、`INTERNAL_MODE_*`、`Q88_SCALE`/`Q12_SCALE`/`SIXTIETH_DB_SCALE`、`BLE_ATT_HEADER_LEN`/`BLE_DEFAULT_MTU`、`OTA_*` 帧常量、`GAIA_*` 常量）的唯一真相源。
   - `mm3a-community/src/sanitizer.rs`、`mm3a-protocol/src/{gaia,types,dsp}.rs`、`mm3a-transport/src/mock.rs`、`mm3a-core/src/{session,commands,ota,lib}.rs`、`mm3a-cli/src/{main,error,synthetic_fot}.rs`、`apps/studio/src-tauri/src/{state,tray}.rs` 全部消除重复字面量并复用共享常量。
   - `mm3a-fot::layout` 收拢全部 `.fot`/Boot/RegionTable/InfoBlock/XRES 偏移与乘数常量，供 `unpack.rs`、`repack.rs`、`xres.rs` 与 `mm3a-cli/src/synthetic_fot.rs` 共同复用；`mm3a-fot::manifest` 定义 `EXPECTED_CODE_CAVE_COUNT = 15`。
2. **前端 TypeScript 层**：
   - `apps/studio/src/lib/constants.ts` 集中定义 `PEQ_LIMITS`、`LR_BALANCE_LIMITS`、`LED_DEFAULTS`、`SLEEP_UI_LIMITS`、`PRE_GAIN_SLIDER_MIN_DB`、`UI_THROTTLE_MS`、`FOT_CONSTANTS`（含 `MAGIC_BYTES`/`ROM_PRODUCT_ID_OFFSET`/`QUALCOMM_MAGIC`）、`MAX_CUSTOM_AVATAR_BYTES` 与 `VU_METER_CONFIG`；
   - `PeqCurve.svelte`、`ConsoleView.svelte`、`EqCommunityView.svelte`、`LightSleepView.svelte`、`TrayApp.svelte`、`VuMeter.svelte`、`AcousticAssistantSlot.svelte`、`AutomationView.svelte`、`easter-eggs.ts`、`peq-math.ts` 与各 Store 全部引用具名常量，并消除 `automation.svelte.ts` 与 `defaults.ts` 的 `HOTKEYS` 重复定义。
3. **Python 固件工具层与 `uv` 门禁**：
   - `firmware/tools/manifest_loader.py` 统一导出 `FOT_BLOCK_SIZE`、`XCOD_XIP_BASE_VA`、`XCOD_PAYLOAD_SIZE`、`V2_NVRAM_*` 等核心常量；`mm3a_fot_tool.py`、`check_upstream_firmware.py`、`build_patch.py`、`mm3a_unicorn_verify.py` 顶部具名常量化剩余容器偏移、LFSR 多项式、HTTP 超时、USB/UAC/ACM 协议常量；
   - 根目录新增 `pyproject.toml`（声明 `uv` 固件仿真依赖 `unicorn` / `capstone`），升级 `scripts/verify.mjs` 优先识别 `.venv/bin/python` 自动运行 5/5 Unicorn RV32IMC 仿真强门禁。

## 硬件安全、防变砖与回归评估

- 本次变更不修改任何固件机器码补丁逻辑、不放宽任何 E-01..E-16 / ADR-002 / ADR-005 门禁，仅通过具名常量化消除字节偏移/阈值误写风险，并通过中英双语安全红线单测确保英文界面下 OTA 防变砖与 Flash 寿命警示同样醒目准确。
- 回滚路径清晰：所有常量重构与 i18n 变更均为纯主机软件与工具层改动，零设备侧持久化格式破坏（`StudioPreferences.locale` 带 `#[serde(default)]`）。
- Unicorn 回归用例：经 `uv` `.venv` 在本机直接运行 `mm3a_unicorn_verify.py --require-firmware` 覆盖 Check 1–5 全部实证回归。
