# i18n-architecture Specification

## Purpose

定义 MM3A Studio 全栈（Rust 偏好模型、Tauri 2 桌面宿主与 Svelte 5 前端）的国际化（i18n）架构、双窗口实时语言同步、结构化错误本地化与防漏翻验证契约。

## Requirements

### Requirement: 跨层 Locale 真相源与文件持久化

系统 MUST 在 `mm3a-core` 中定义统一的 `StudioLocale` 枚举（首批支持 `zh-CN` 与 `en-US`，默认 `zh-CN`，预留 `ja-JP`），并将其纳入 `StudioPreferences` 与 Tauri `VisualPreferencesDto`；桌面宿主 MUST 将偏好持久化至本地应用配置目录，避免重启时默认值覆盖用户已选主题或语言。

#### Scenario: 历史偏好文件缺省字段向后兼容

- **WHEN** 反序列化不含 `locale` 字段的旧版 `StudioPreferences` JSON
- **THEN** 系统 MUST 自动回退至默认语言 `zh-CN` 且不报错

#### Scenario: 重启应用保留用户已选语言与主题

- **WHEN** 用户切换至 `en-US` 与指定主题并重启桌面宿主状态
- **THEN** 磁盘持久化 `PreferenceStore` MUST 恢复 `en-US` 与已选主题，不再被内存默认值覆写

### Requirement: 原生桌面托盘菜单与双窗口实时语言同步

桌面宿主在 `set_visual_preferences` 更新 `locale` 时，MUST 在单次操作中同步刷新系统托盘菜单文案、Tooltip、`main` 与 `popover` 原生窗口标题，并通过事件广播同步所有前端窗口的语言、`<html lang>` 与 `document.title`。

#### Scenario: 主控台或托盘切换语言实时联动全端

- **WHEN** 用户在主控台或托盘浮窗点击语言切换按钮（`zh-CN` ↔ `en-US`）
- **THEN** 主控台、托盘浮窗、原生系统托盘菜单文案与窗口标题 MUST 同步更新为目标语言

### Requirement: 强类型零漏翻前端 i18n 与错误码本地化

前端 MUST 采用零外部重型依赖的强类型 Svelte 5 Runes i18n 体系（`zh-CN` / `en-US` 同构模块字典），所有 Store MUST 仅存 ID/枚举/结构化错误码而非预渲染译文；`CommandError` 展示文案 MUST 依据 `code` 与 `details` 在前端本地化渲染，未覆盖分支保留底层技术详情兜底，绝不吞错。

#### Scenario: 双语字典完整性与英文零残留汉字门禁

- **WHEN** 运行前端 Vitest 国际化测试套件
- **THEN** `zh-CN` 与 `en-US` 全部叶节点键集合、定长数组长度与插值函数参数个数 MUST 100% 一致，且 `en-US` 全树（含函数渲染结果）MUST 不含意外残留中文字符

#### Scenario: 双语 BLE FF15 OTA 安全清单红线一致

- **WHEN** 切换至 `zh-CN` 或 `en-US` 查看固件刷写向导
- **THEN** 5 项默认未勾选安全确认项 MUST 均准确传达 BLE `FF15`、拔除 USB-C 线与收到 `90 8B FF` 后保连 `>= 5 s` 的安全红线
