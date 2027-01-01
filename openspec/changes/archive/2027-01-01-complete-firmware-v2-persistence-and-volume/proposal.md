# Proposal

## Why

当前统一自定义固件 `v2-full` / `v2-debug` 已完成 `v2_cfg_t`（Page 0 `0xC0..0xCF`）、`HID 0x24..0x3D` 与 `GAIA F31 op 0x01..0x09` 的基础闭环，但仍存在四项关键架构与体验缺口：
1. 现有开关缺少统一的「持久化 vs 临时」语义分层（`0x30`/`0x39`/`0x2A`/`0x29` 恒写 NVRAM，游戏低延迟与 0.05 dB L/R 平衡缺乏受控持久化，`HID 0x3C`/`0x3D` 亦未对齐 `GAIA F31 op 0x0A..0x0F`）；
2. 音量控制（`HID 0x24` / `GAIA F31 op 0x04`）仅支持绝对档位与 `0/1` 静音，缺少零磨损硬件原子相对步进（`0xFE`）与原子静音翻转（`0xFF`）；
3. `0.05 dB` L/R 平衡在冷启及 `acm_i2s_reinit` 后会丢失，一键单声道 `-3 dB` 下混尚未包裹 `stock_acm_mute`/`stock_acm_unmute`，且 `v2-debug` 缺少受控 `ACM8625S` I2C 读/写代理与独立代码洞空间；
4. 固件汇编与主机侧协议/控制器尚未通过 `v2_cfg_ext`、公共助手与强类型策略枚举实现高可维护、可扩展的单一真相源治理，且缺少覆盖溢出、非法参数、短帧、未武装、跨区写保护、损坏 NVRAM、冷启 0 写盘与调用栈/寄存器不变量的严格边界测试矩阵。

## What Changes

- **高可维护与可扩展架构契约**：
  - 固件汇编按单一职责拆分模块（`v2_cfg_ext` 独立模块、公共持久化助手、公共音量引擎、表驱动 `GAIA F31` 分发），全部洞位/NVRAM/锚点/禁令唯一归口 `firmware/baselines/manifest.json`；
  - 主机侧引入强类型枚举与单一策略注册表（`PersistenceMode`、`VolumeCommand`、`MuteAction`、`SwitchPersistencePolicy`），消除裸布尔参数与跨层硬编码；
  - `v2_cfg_t` 与 `v2_cfg_ext` 均保留 `magic + schema_ver + reserved[] + crc8` 向前兼容扩展槽。
- **代码洞扩容与锚点补登（基于 `1.2.5/XCOD.bin` 实证全零 4 B 对齐区间，总洞位 `15 → 22`、锚点 `32 → 38`）**：
  - 新增 `C9..C15` 共 7 洞：`C10`（`0x01BC44..0x01BDFF`, 444 B, `v2-debug` 受控 `ACM8625S` I2C 代理与纵深护栏）、`C15`（`0x01C0B0..0x01C1FF`, 336 B, `v2-debug` UAC1 EP0 控制传输实时追踪与 P04/大端助手，`v2-lite`/`v2-full` 100% 全零隔离）、`C14`（`0x03EA98..0x03EBFF`, 360 B, `v2-full`）、`C11`（`0x04194C..0x041AFF`, 436 B, `v2-full`）、`C9`（`0x04422C..0x0443FF`, 468 B, `v2-full`）、`C13`（`0x063ABC..0x063BFF`, 324 B, `v2-full`）、`C12`（`0x064C5C..0x064DFF`, 420 B, `v2-full`）；
  - 新增 6 处锚点：`ep0_uac_get_trace`（`0x00DA08`, `03453402`, `v2-debug`）、`ep0_uac_set_trace`（`0x00DCE4`, `83576402`, `v2-debug`）、`bt_cfg_multipoint_override`（`0x021F02`, `230af7e4`）、`bt_cfg_post_stack_init`（`0x021F52`, `efc04343`）、`sr_acm_i2s_reinit`（`0x0237C0`, `ef90bff1`）、`boot_acm_i2s_reinit`（`0x024E82`, `ef809f85`）；
  - 扩展 `v2_cfg_t.flags` `bit6 = V2_FLAG_LED_VU_RHYTHM (0x40)`（合法掩码 `0x7F`，与 `bit2 = V2_FLAG_LED_CUSTOM_RGB (0x04)` 严格互斥，拒收 `0x44`），在 `v2-full` / `v2-debug` 中提供纯整数 WS2812B 音乐 VU 律动模式（`mode = 2`），并在主机侧统一暴露 `LedMode` 与 `DebugRingEvent` 强类型枚举；
  - 永久维持红线：所有 Profile（含 `v2-debug`）严禁启用 `HID 0x3A` / `MSC 0xF0` 有线 USB 刷机（勘误 E-15）。
- **扩展 NVRAM 记录 `v2_cfg_ext`（Page 0 `0xD0..0xDF`，16 B）**：
  - 落位于 E-16 预留扩展区 `0xD0..0xE1` 内，`magic = 0x4532`（`"2E"` LE）、`schema_ver = 1`、`ext_flags`（`bit0 = multipoint_labs_en`, `bit1 = bt_game_mode_en`）、`left_trim_steps` / `right_trim_steps`（`u16 LE`, `0..=480`）、`reserved[7] = 0`、`crc8`（CRC-8/SMBUS `poly 0x07`）。
- **开关「持久化 vs 临时」三分法策略矩阵**：
  - 明确 8 类双模式开关（支持 `persist=0` 纯 RAM 零磨损临时 / `persist=1` 写 NVRAM 持久）与各默认策略（含蓝牙游戏模式默认临时 `0`、一拖二 Labs 默认持久 `1` 并强制联动持久化关闭 LDAC NVRAM `0xF7`、L/R 平衡开机与 `acm_i2s_reinit` 后自动重应用）；
  - 明确 4 类强制仅临时项（一键单声道 `-3 dB` 下混、倒计时关机定时器 `HID 0x2E`、硬件静音态 `muted`、`v2-debug` 武装态 `v2_debug_armed`），重启恒归零；
  - 一键单声道 `-3 dB` 下混写 `P04:0x20..0x2F` MUST 包裹 `stock_acm_mute`（`0x1001D92C`）/ `stock_acm_unmute`（`0x1001D964`）。
- **绝对音量 + 硬件原子相对音量步进 + 原子静音翻转**：
  - 扩展 `HID 0x24` 与 `GAIA F31 op 0x04` 支持绝对模式（`[vol]` / `[vol, mute]` / `[vol, mute, persist]`，其中 `persist=1` 写原厂 NVRAM Page 0 `0x04`，`muted` 永不持久）、相对模式（`[0xFE, delta: i8 (-16..=+16), unmute_on_up?: 0|1]`）与仅静音/翻转模式（`[0xFF, mute: 0|1|2]`）；
  - 主机侧在自定义固件 `v2` 上补充零磨损相对 `PRE_GAIN` dB 微调，原厂 `1.2.5` 严禁并继续返回 `FLASH_PROTECTION_BLOCKED`。
- **严格固件边界测试矩阵规范**：
  - 在 `design.md` 与 Delta Spec 中定义覆盖溢出/饱和、非法参数、短帧、未武装、跨区写保护、损坏 NVRAM、冷启 0 写盘、调用栈 `sp` 与 `s0..s11` 不变量及双槽 1,674 块往返的完整离线仿真验收矩阵。
- **非目标（Out of Scope）**：
  - 严禁引入 18–26 段非对称箱体 PEQ、夜间模式 3 段 MB-DRC、无静音 3 ms 热切声道混音器；
  - 严禁开放有线 USB 刷机（`MSC 0xF0` / `HID 0x3A`，E-15）；
  - 本变更仅为规划与权威规范同步，不直接修改 `firmware/`、`crates/`、`apps/`、`packaging/` 或 `.rulesync/`（实现任务拆入 `tasks.md`）。

## Capabilities

### New Capabilities
（无新增顶层能力目录，全部增量归口现有 4 个权威能力域。）

### Modified Capabilities
- `firmware-ssot-and-verification`: 扩容 `manifest.json` 洞位台账至 22 项（新增 `C9..C15`）与 38 处锚点，登记 `v2_cfg_t.flags bit6 (led_vu_rhythm_en)`、`v2_cfg_ext`（Page 0 `0xD0..0xDF`）及严格边界测试矩阵门禁要求。
- `firmware-v2-patches`: 明确固件单职责模块化汇编约束、`v2_cfg_ext` 持久化与开机/`acm_i2s_reinit` 重应用、WS2812B 音乐 VU 律动（`mode = 2`，`v2-lite` 零改动）、三分法持久化策略、单声道静音包裹与重应用、相对音量/静音翻转、`GAIA F31 op 0x0A..0x0F`、Guard v2 细粒度边界、`HID 0x3D sub 0x80/0x81` `C10` 受控 `ACM8625S` I2C 代理、`C15` UAC1 EP0 实时追踪（仅 `v2-debug`）与边界仿真验收场景。
- `protocol-and-safety`: 新增 `LedMode`、`DebugRingEvent`、`V2NvramExtConfig` (`v2_cfg_ext`) 16 B 编解码、强类型策略与音量枚举（`PersistenceMode`、`VolumeCommand`、`MuteAction`、`SwitchPersistencePolicy`、`switch_persistence_policy_for_track`）、`v2_cfg_t.flags` `0x44` 互斥校验、`HID 0x24..0x3E` 与 `GAIA F31 op 0x0A..0x0F`（`<= 20 B` RX）编解码规范。
- `transport-and-core`: 要求 `Mm3aController` 经 `SwitchPersistencePolicy` 单一注册表约束持久化与临时策略，并在 `v2` 上提供零磨损相对 `PRE_GAIN` dB 微调（原厂 `1.2.5` 持续拦截返回 `FLASH_PROTECTION_BLOCKED`）。

## Impact

- **本变更直接同步**：`docs/HARDWARE_PROTOCOL_SPEC.md` 与 `openspec/changes/complete-firmware-v2-persistence-and-volume/` 四件套（无需修改 `.rulesync/`）。
- **后续实现波次影响（见 `tasks.md`）**：
  - 固件层：`firmware/baselines/manifest.json`、`firmware/patches/ld/v2_layout.ld`、`firmware/patches/profiles/{v2-full,v2-debug}.toml`、`firmware/patches/src/`（新增 `v2_cfg_ext`、`v2_nvram_persist`、`v2_volume_engine` 与表驱动 `F31` 模块）、`firmware/tools/mm3a_unicorn_verify.py`、`firmware/tools/test_firmware_tools.py`；
  - Rust 层：`crates/mm3a-protocol/`、`crates/mm3a-fot/`、`crates/mm3a-core/`、`crates/mm3a-cli/`、`api/` 夹具与 Schema（如涉及 CLI JSON 扩展）；
  - 桌面/前端层：`apps/studio/src-tauri/` 与 `apps/studio/src/`（复用强类型策略与双轨渲染）。
