# firmware-ssot-and-verification Delta Specification

## Purpose

扩展 `firmware/baselines/manifest.json` 唯一真相源台账以登记 22 个零冲突代码洞（新增 `C9..C15`）、38 处钩子锚点、`v2_cfg_t.flags bit6 (led_vu_rhythm_en)` 与 `v2_cfg_ext`（Page 0 `0xD0..0xDF`）NVRAM 布局，并确立覆盖溢出、非法参数、短帧、未武装、跨区写保护、损坏 NVRAM、冷启 0 写盘、WS2812B VU 律动、`v2-debug` EP0 追踪与 `sp`/`s0..s11` 不变量的严格离线仿真门禁。

## REMOVED Requirements

### Requirement: firmware/baselines/manifest.json 必须是固件工程的唯一机器可读真相源
**Reason**: 本次变更将 `manifest.json` 的零冲突代码洞台账由 15 项扩容为 22 项（新增 `C9..C15`），锚点由 32 处补登至 38 处，并登记 `v2_cfg_t.flags bit6 (led_vu_rhythm_en)` 与 `v2_cfg_ext`（Page 0 `0xD0..0xDF`），原“精确 15 个代码洞”场景已不再准确。
**Migration**: 替换为下方要求 `firmware/baselines/manifest.json 必须是包含 22 个代码洞、38 处锚点与 v2_cfg_ext 的唯一机器可读真相源`，原有 `R0/R1/C1..C8/M1..M5` 边界与 `v2_cfg_t` 布局全部保留且向后兼容。

## ADDED Requirements

### Requirement: firmware/baselines/manifest.json 必须是包含 22 个代码洞、38 处锚点与 v2_cfg_ext 的唯一机器可读真相源
`firmware/baselines/manifest.json` SHALL 保持 `schemaVersion: 1` 向后兼容，统一承载全部 22 个零冲突 `codeCaves`（含 `C9..C15`）、`nvramLayout`（`v2_cfg_t` `0xC0..0xCF` 含 `bit6 = led_vu_rhythm_en`）、`nvramLayoutExt`（`v2_cfg_ext` `0xD0..0xDF`）、38 处 `patchAnchors`（含 `ep0_uac_get_trace` 与 `ep0_uac_set_trace`）及 `forbiddenCommands`（`0x3A`/`0xF0`）。

#### Scenario: 上游固件差分脚本从 manifest.json 加载精确 22 个代码洞与 38 处锚点
- **WHEN** 运行 `python3 firmware/tools/check_upstream_firmware.py --check-local` 或 `--diff-fot`
- **THEN** 脚本 MUST 校验 `manifest.json` 全部 22 个洞位 4 B 对齐且无重叠（含原有 `M4: 0x01EE80..0x01EFEB` 与新增 `C9..C15`）及 38 处锚点 `expect_bytes` 全部匹配

#### Scenario: manifest.json 同步约束 v2_cfg_ext 位于 E-16 预留区且不越界
- **WHEN** `manifest_loader.py` 或 `mm3a-fot` 加载 `manifest.json` 的扩展 NVRAM 定义
- **THEN** `v2_cfg_ext` MUST 精确位于 Page 0 `0xD0..0xDF`（16 B，魔数 `0x4532`、`schema_ver == 1`、`ext_flags` 仅 `bit0..1`、CRC-8 `poly 0x07`），严格处于 E-16 预留区 `0xD0..0xE1` 内

### Requirement: 严格固件边界测试矩阵必须作为 Unicorn 离线门禁必选项
`firmware/tools/mm3a_unicorn_verify.py` SHALL 对 `v2-lite`、`v2-full` 与 `v2-debug` 强制执行严格边界测试矩阵（Check 1..6），覆盖溢出/饱和、非法参数、短帧、未武装、跨区写保护、损坏 NVRAM、冷启 0 写盘及 `sp`/`s0..s11` 不变量校验；任一失败 MUST 以非零退出码阻断发布。

#### Scenario: 任意边界用例违反零写盘或寄存器不变量时门禁失败
- **WHEN** 仿真执行冷启加载、`persist=0` 操作、相对音量步进或异常短帧后检测到非预期 `cm_sync != 0`、`sp` 偏移未归零或 `s0..s11` 被破坏
- **THEN** Unicorn 验证脚本 MUST 立即失败并返回非零退出码，明确指出违例用例与寄存器/地址现场

#### Scenario: 跨区写保护与未武装拦截在仿真中被严格断言
- **WHEN** 在 `v2_debug_armed == 0` 态调用 `HID 0x3E` / `HID 0x3D sub 0x80/0x81` 代理或在已武装态请求 `reg == 0x00`、非法芯片地址、分频/DRC 保护页或越界 RAM peek
- **THEN** 仿真器 MUST 断言请求全部被拒绝且未发生任何非法 I2C 写事务或越界内存访问
