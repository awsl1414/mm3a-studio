# firmware-ssot-and-verification Specification

## Purpose

确立 `firmware/baselines/manifest.json` 作为固件基线、代码洞、NVRAM 布局、Hook 锚点与禁用指令的唯一机器可读真相源，定义声明式补丁编排与静态门禁、Unicorn 离线仿真增强以及全仓跨语言/多平台验证金字塔规范。

## Requirements

### Requirement: firmware/baselines/manifest.json 必须是固件工程的唯一机器可读真相源
`firmware/baselines/manifest.json` SHALL 保持 `schemaVersion: 1` 向后兼容，统一承载全部 27 个零冲突 `codeCaves`（`R0..R2`/`C1..C19`/`M1..M5`，精确对齐蓝图 11 与报告 12）、`nvramLayout`（Page 0 `0xC0..0xCF`, `v2_cfg_t` 16 B, 含 `bit6 = led_vu_rhythm_en`, CRC-8 `poly 0x07`）、`nvramLayoutExt`（Page 0 `0xD0..0xDF`, `v2_cfg_ext` 16 B, 魔数 `0x4532`）、`nvramLayoutPeqExt`（Page 8 `0x840..0x88B`, `v2_peq_ext_t` 76 B, 魔数 `0x4550`）、67 处 `patchAnchors` 与 `forbiddenCommands`（`HID 0x3A` / `MSC 0xF0`），由 Python 工具链与 `mm3a-fot` 共同消费。

#### Scenario: 上游固件差分脚本从 manifest.json 加载精确 27 个代码洞
- **WHEN** 运行 `python3 firmware/tools/check_upstream_firmware.py --check-local` 或 `--diff-fot`
- **THEN** 脚本 MUST 校验 `manifest.json` 全部洞位无重叠并按其中精确边界（包括 `M4: 0x01EE80..0x01EFEB`、`C18: 0x01A6C4..0x01A7FF`、`C19: 0x02F628..0x02F6FF`）扫描目标 `.fot`

#### Scenario: manifest.json 同步约束 v2_cfg_ext 位于 E-16 预留区且不越界
- **WHEN** `manifest_loader.py` 或 `mm3a-fot` 加载 `manifest.json` 的扩展 NVRAM 定义
- **THEN** `v2_cfg_ext` MUST 精确位于 Page 0 `0xD0..0xDF`（16 B，魔数 `0x4532`、`schema_ver == 1`、`ext_flags` 仅 `bit0..1`、CRC-8 `poly 0x07`），严格处于 E-16 预留区 `0xD0..0xE1` 内

### Requirement: 严格固件边界测试矩阵必须作为 Unicorn 离线门禁必选项
`firmware/tools/mm3a_unicorn_verify.py` SHALL 对 `v2-lite`、`v2-full` 与 `v2-debug` 强制执行严格边界测试矩阵（Check 1..7 及 Case `U-09`），覆盖溢出/饱和、非法参数、短帧、未武装、跨区写保护、损坏 NVRAM、冷启 0 写盘及 `sp`/`s0..s11` 不变量校验；任一失败 MUST 以非零退出码阻断发布。

#### Scenario: 任意边界用例违反零写盘或寄存器不变量时门禁失败
- **WHEN** 仿真执行冷启加载、`persist=0` 操作、相对音量步进或异常短帧后检测到非预期 `cm_sync != 0`、`sp` 偏移未归零或 `s0..s11` 被破坏
- **THEN** Unicorn 验证脚本 MUST 立即失败并返回非零退出码，明确指出违例用例与寄存器/地址现场

#### Scenario: 跨区写保护与未武装拦截在仿真中被严格断言
- **WHEN** 在 `v2_debug_armed == 0` 态调用 `HID 0x3E` / `HID 0x3D sub 0x80/0x81` 代理或在已武装态请求 `reg == 0x00`、非法芯片地址、分频/DRC 保护页或越界 RAM peek
- **THEN** 仿真器 MUST 断言请求全部被拒绝且未发生任何非法 I2C 写事务或越界内存访问

### Requirement: 声明式固件补丁编排与 build_patch.py 静态门禁
`firmware/patches/profiles/{v2-lite,v2-full,v2-debug}.toml` 与 `firmware/tools/build_patch.py` SHALL 以声明式配置驱动补丁构建（`v2-debug` 对应 `v2_profile_id == 3` 且不含任何有线刷机），并强制校验基线 SHA-256、锚点原字节、洞位全零无重叠、禁止命中 `forbiddenCommands` 以及 `boot_loader`/`INFO`/`XRES` 零修改。

#### Scenario: 补丁锚点原字节不匹配或洞位越界时立即中止构建
- **WHEN** `build_patch.py` 在基线上检测到任一锚点原字节不符，或补丁超出声明的 `codeCaves` 边界
- **THEN** 构建工具 MUST 返回非零退出码并拒绝产出 `.fot` 文件

### Requirement: Unicorn 离线仿真工具必须补齐 RAM 映射并支持严格门禁参数
`firmware/tools/mm3a_unicorn_verify.py` MUST 补齐 `0x16000..0x17FFF` RAM 重定位映射，并提供 `--patched-fot <path>` 与 `--require-firmware` CLI 选项，确保有固件环境时缺失镜像不会静默假绿。

#### Scenario: 启用 --require-firmware 时缺失官方镜像不会假绿通过
- **WHEN** 在缺少官方 `MM3A-1.2.5.fot` 的环境中执行 `python3 firmware/tools/mm3a_unicorn_verify.py --require-firmware`
- **THEN** 脚本 MUST 以非零退出码失败并明确指出缺失的基线文件路径

### Requirement: 验证门禁与 CI 必须覆盖跨语言契约互验与三桌面平台矩阵
`scripts/verify.mjs` SHALL 纳入 Rust `--all-features`、前端 Vitest、Rust↔TS DTO 契约夹具互验、Python↔Rust `.fot` 互验与条件 Unicorn 回归；`.github/workflows/ci.yml` MUST 覆盖 Linux、macOS 与 Windows 矩阵。

#### Scenario: Rust 与前端 DTO 契约漂移在 verify 阶段被拦截
- **WHEN** Rust 侧修改了 `StudioSnapshotDto` 或 `api/cli-json/` 关键字段而未同步前端 TypeScript 类型或 Schema 夹具
- **THEN** `make verify` MUST 在跨语言契约夹具测试中失败并报告字段差异
