# firmware-v2-patches Delta Specification

## Purpose

规范统一自定义固件 `v2-full` / `v2-debug` 的单职责模块化汇编架构、`C9..C14` 代码洞分配、`v2_cfg_ext` 扩展持久化、三分法持久化策略、硬件原子相对音量与静音翻转、`GAIA F31 op 0x0A..0x0F`、Guard v2 细粒度边界、`HID 0x3D sub 0x80/0x81` 受控 `ACM8625S` I2C 代理纵深护栏及严格边界离线仿真要求。

## MODIFIED Requirements

### Requirement: 固件 v2 与 v2.1 补丁必须基于声明式 RV32IMC 汇编工具链与 6 重静态安全门禁构建
固件工程 SHALL 使用 `clang --target=riscv32 -march=rv32imc -mabi=ilp32` 与 `ld.lld`/`llvm-objcopy` 将单职责 `.S` 模块（`module_nvram_ext.S`、`module_b_shared.S`、`module_b_hid.S`、`module_c_gaia_f31.S`、`module_c_guard_v2.S`、`module_v21_ext.S`、`module_debug.S`）编译注入 `1.2.5/XCOD.bin`。
- 所有 Profile MUST 通过 6 重门禁：基线 E-10 与 SHA-256、封锁 `0x3A`/`0xF0`、22 洞位全零无重叠、`expect_bytes`（38 锚点）、不可变区零改动与回读自检；`v2-lite` 与 `v2-full` MUST 保持 `C7`/`C10`/`C15` 100% 全零隔离。

#### Scenario: 成功构建 v2-lite 与 v2-full 并通过 6 重静态安全门禁
- **WHEN** 开发者执行固件汇编构建并运行 `build_patch.py` 生成 `v2-lite` 与 `v2-full` `.fot` 产物
- **THEN** 产物大小 MUST 精确等于 `857,088` 字节且全量扇区 CRC、聚合 CRC 与 FOT 镜像头校验通过
- **AND** `boot_loader.bin`、`boot_header.bin`、`INFO (0x100..0x23C)` 与默认模式 `XRES.bin` 的 SHA-256 MUST 与官方 `1.2.5` 字节级一致

#### Scenario: 成功构建 v2-full 与 v2-debug 并启用 C9..C15
- **WHEN** 开发者运行 `build_patch.py` 构建 `v2-full`（`C9`/`C11..C14`，`C7`/`C10`/`C15` 全零）与 `v2-debug`（`C7` + `C9..C15`）
- **THEN** 产物大小 MUST 精确等于 `857,088` 字节，22 个洞位均严格 4 B 对齐且无重叠，`boot_loader.bin`、`boot_header.bin`、`INFO (0x100..0x23C)` 与默认模式 `XRES.bin` 的 SHA-256 与官方 `1.2.5` 一致

#### Scenario: 任何 Profile 尝试注入禁止指令或越界洞位时立即阻断
- **WHEN** 补丁配置尝试占用 `HID 0x3A`、`MSC 0xF0`、将 `C10` 越入 `lock_code_fota`（`< 0x1001BC00`）或写入 `0x00000..0x0AF8F` 活跃 RAM 区
- **THEN** `build_patch.py` MUST fail-closed 报错并退出非零状态码，绝不输出 `.fot` 文件

### Requirement: 固件 v2.1 扩展必须安全开放 VU 遥测与蓝牙控制指令
`v2-full` 与 `v2-debug` SHALL 经 `HID 0x3B`/`0x3C` 及 `GAIA F31 op 0x0A..0x0E` 暴露 VU 遥测（`op 0x0A` 回 `18 B`）、游戏低延迟（默认临时 `0`，可选 `persist=1`）、远程进配对、不关机清 PDL 及一拖二 Labs（默认持久 `1`）。
- 开启一拖二 Labs MUST 要求 `force_disable_ldac == 1`、清 `SYS+0x4F` 与 `*(u16*)0x17E4E` bit 6 并持久化 `0xF7`；`F31 op 0x0E` MUST 先回包再调 `0x1005E66C`；Guard v2 背景态 MUST 限长 `<= 12 B` 并拒 `F5 op==0` 与 `F31 op 0x0C..0x0E`。

#### Scenario: 开启蓝牙一拖二 Labs 时强制执行 LDAC 互斥
- **WHEN** 固件收到开启 `BT_2ACL` 一拖二的 `HID 0x3C` 指令
- **THEN** 固件 MUST 同步将 `SYS+0x4F`（Sony LDAC 使能）置零并清除 `*(u16*)0x17E4E` bit 6 以防双倍 A2DP 缓冲溢出

#### Scenario: 开启蓝牙一拖二 Labs 时强制执行 LDAC 互斥并持久化 0xF7 且 F31 先回包
- **WHEN** 固件收到开启 `BT_2ACL` 一拖二且 `force_disable_ldac == 1` 的 `HID 0x3C sub 4` 或 `GAIA F31 op 0x0E` 指令
- **THEN** 固件 MUST 同步将 `SYS+0x4F` 置零、清 `*(u16*)0x17E4E` bit 6 并持久化 NVRAM `0xF7`；`GAIA F31 op 0x0E` MUST 先发送回复再调 `0x1005E66C`；当 `force_disable_ldac == 0`（或 `en == 0 && force >= 2`）时 MUST 拒绝请求且保持原状态

#### Scenario: 游戏低延迟模式默认临时且显式 persist=1 才写入 v2_cfg_ext
- **WHEN** 调用方发送 `HID 0x3C sub 1 [0x01, 0x01]` 或 `GAIA F31 op 0x0B [0x01]`（省略 `persist`）
- **THEN** 固件 MUST 仅在运行态开启游戏低延迟（同步 RAM `0x2BBF1 bit1`）且记录 `cm_write == 0`；仅当显式传入 `persist = 1` 时才更新 `v2_cfg_ext.ext_flags bit1` 并落盘

### Requirement: 固件 v2.1 声学平衡与单声道下混必须保持 2.5 kHz 分频相位安全
`v2-full` 与 `v2-debug` SHALL 通过 `HID 0x3D` 与 `GAIA F31 op 0x0F` 开放 `0.05 dB` 衰减平衡（`0..=480` 步，固件省略 `persist` 默认 `0`，支持 `persist=0|1` 存入 `v2_cfg_ext`，冷启与采样率切换经 `v2_acm_reinit_with_bal` 自动重应用）与强制仅临时单声道 `-3 dB` 下混（重启恒归零）。
- 单声道写 `P04:0x20..0x2F` MUST 包裹 `stock_acm_mute`（`0x1001D92C`）/ `stock_acm_unmute`（`0x1001D964`）并维持 Ch2 180° 反相；采样率切换（`0x0237C0`）或 `HID 0x30` 触发 `v2_acm_reinit_with_bal` 时若 `*(u8*)0x2BBF5 != 0` MUST 无缝重应用单声道矩阵。

#### Scenario: 平衡与单声道写入严格保持 2.5 kHz 分频相位安全
- **WHEN** 固件处理 `HID 0x3D` 设置左箱 `-1.50 dB` 平衡或开启一键单声道下混
- **THEN** 双 `ACM8625S` 的 Ch1（高音）与 Ch2（低音）增益衰减值 MUST 同步更新且 Ch2 180° 相对反相关系 MUST 保持不变

#### Scenario: 单声道下混写入全程包裹 mute 与 unmute 且采样率切换后保持一致
- **WHEN** 固件处理 `HID 0x3D sub 2` 或 `GAIA F31 op 0x0F sub 2` 开启单声道 `-3 dB` 下混，并随后发生采样率切换或 `HID 0x30`
- **THEN** 固件 MUST 先调用 `0x1001D92C` 静音、更新双 `ACM8625S` `P04:0x20..0x2F`（维持 Ch2 180° 反相）、再调用 `0x1001D964` 恢复，重初始化后硬件矩阵与 `*(u8*)0x2BBF5` MUST 保持一致且 `cm_write == 0`

#### Scenario: 持久化 L/R 平衡在冷启与 acm_i2s_reinit 后自动重应用
- **WHEN** `v2_cfg_ext` 中保存了 `left_trim_steps = 30`、`right_trim_steps = 0` 并触发冷启（`0x024E82`）或 `acm_i2s_reinit`（`0x0237C0` / `HID 0x30`）
- **THEN** 固件 MUST 自动将对应 `0.05 dB` 衰减值重写入双 `ACM8625S` `P04:0x7C..0x83`，且冷启过程 `cm_write == 0`

## ADDED Requirements

### Requirement: 固件必须严格执行开关持久化与临时三分法策略矩阵
双模式开关（`HID 0x30`/`0x39`/`0x2A`/`0x25`/`0x29`/`0x3C sub 1,4`/`0x3D sub 1` 与对应 `GAIA F30`/`F31`）SHALL 在 `v2-full+` 下支持 `persist=0` 纯 RAM 零磨损临时与 `persist=1` 单次落盘持久（`v2-lite` `HID 0x30` 恒持久化）；强制仅临时项（单声道下混、`HID 0x2E` 关机定时、`muted`、`v2_debug_armed`）MUST 严禁持久化且冷启恒归零；EQ/PEQ/`PRE_GAIN` 仅在显式 `0x01`/`0x04` 提交时刷盘；全量挂钩 HID 入口 MUST 经 `v2_hid_chk_s2` 统一校验 `s2 >= 4 && s2 >= 4 + in[3]`，`HID 0x26` 仅放行 `len==0` 或 `page ∈ {0, 1}`。

#### Scenario: 双模式开关传 persist=0 时零 Flash 写入
- **WHEN** 调用方对 `HID 0x30`、`0x39`、`0x2A`、`0x25`、`0x29`、`0x3C sub 1/4` 或 `0x3D sub 1` 传入 `persist = 0`
- **THEN** 固件 MUST 仅更新运行态与 RAM 镜像，并记录 `cm_write == 0` 与 `cm_sync == 0`

#### Scenario: 损坏或未初始化的 v2_cfg_ext 在冷启时安全回退且不写盘
- **WHEN** 冷启读取 Page 0 `0xD0..0xDF` 时遇到魔数非 `0x4532`、`schema_ver != 1`、`ext_flags & 0xFC != 0`、CRC-8 错误、全 `0xFF` 或 `trim_steps > 480`
- **THEN** 固件 MUST 回退安全默认值（零衰减、标志位清零）且 `cm_write == 0`、`cm_sync == 0`

### Requirement: 固件音量引擎必须提供零磨损绝对模式、原子相对步进与静音翻转
`HID 0x24` 与 `GAIA F31 op 0x04` SHALL 共用唯一音量引擎 `v2_apply_vol`，支持绝对模式（`[vol]` / `[vol, mute]` / `[vol, mute, persist]`，其中 `persist = 1` 写原厂 NVRAM Page 0 `0x04` 刷盘，`persist = 0` 零即时 `cm_sync`）、相对模式（`[0xFE, delta: -16..=+16, unmute_on_up?: 0|1]`）与仅静音模式（`[0xFF, mute: 0|1|2]`）。
- 所有相对步进与静音翻转 MUST 原子饱和且 `cm_sync == 0`；`muted` 态 MUST 永不持久化。

#### Scenario: 原子相对步进在边界处饱和并在上调时按需取消静音
- **WHEN** 当前音量 `15` 且静音，固件收到 `[0xFE, +16, 1]`；或当前音量 `0`，收到 `[0xFE, -1, 1]`
- **THEN** 前者 MUST 原子置音量为 `16` 并取消静音；后者 MUST 饱和保持 `0`；两次操作均满足 `cm_sync == 0`

#### Scenario: 仅静音模式支持原子翻转且拒绝非法参数与短帧
- **WHEN** 固件依次收到 `[0xFF, 2]`（两次）、`[0xFE, 17, 0]`、`[0xFE, 1, 2]` 与 `[0xFE]`（短帧）
- **THEN** 前两次 `[0xFF, 2]` MUST 在静音与非静音间原子翻转；非法 `delta`、`unmute_on_up >= 2` 与短帧 MUST 被拒绝且零副作用

### Requirement: v2-debug 洞位 C10 必须仅在武装后经 HID 0x3D sub 0x80/0x81 提供受控 ACM8625S I2C 代理与纵深护栏
`v2-debug` Profile SHALL 在洞位 `C10`（`0x01BC44..0x01BDFF`，444 B）经 `HID 0x3D sub 0x80/0x81` 提供受控 `ACM8625S` I2C 读写代理与环形日志（`0xD1`/`0xDE`/`0xDF`）。
- 开机默认 `v2_debug_armed == 0` 拒绝全部读写；已武装态 MUST 仅允许 `0x58`/`0x5C`，拦截 `reg==0`、闭区间写穿、全部保护页/寄存器（`P04:0x8C..0xFF`、`P05..P09`、`P0A:0x00..0x77`、`P0C:0xD4..0xFF`、`P0D`、`P0E:0x00..0x27`、`P01:0x02`、`P00:0xFC..0xFE`、`P00:0x0F/0x10>0xCF`），并对 `P04:0x20`（16 B）与 `P04:0x7C`（8 B）执行 Q9.23 相位与增益上限核验。

#### Scenario: 未武装、切页穿透或越界保护页请求被 C10 纵深护栏 fail-closed 拒绝
- **WHEN** 在 `v2_debug_armed == 0` 时调用 `0x3D sub 0x80/0x81`，或在武装态请求 `reg == 0x00`、非 `0x58`/`0x5C` 地址、`P05..P09` / DRC 保护页或破坏 180° 相位的 `P04:0x20` 写入
- **THEN** 代理 MUST 拒绝请求、记录零非法 I2C 事务（已武装拦截推 `0xDF`），且保持分频相位与硬件保护完好

### Requirement: 严格边界测试矩阵与调用栈不变量必须通过 Unicorn 回归
`mm3a_unicorn_verify.py` SHALL 在 Check 1..6 中验证 `v2-lite`/`v2-full`/`v2-debug` 全部 9 类边界维度与对抗用例（溢出/饱和、非法参数、短帧、未武装、跨区写保护、损坏 NVRAM、冷启 0 写盘、`sp`/`s0..s11` 不变量与双槽 1,674 块往返）。

#### Scenario: 所有新增与修改固件入口保持 sp 与 s0..s11 严格不变量
- **WHEN** Unicorn 仿真器逐项执行音量引擎、`v2_cfg_ext`、WS2812B VU 律动（`mode=2`）、`GAIA F31 op 0x0A..0x0F`、单声道下混、`C10` 代理与 `C15` EP0 追踪边界用例
- **THEN** 每次调用返回后 `sp` MUST 与入口完全相等且保持 16 B 对齐，`s0..s11` MUST 逐寄存器完全恢复

### Requirement: v2-full 与 v2-debug 必须提供纯整数 WS2812B 音乐 VU 律动模式（mode=2）并严格校验互斥不变式
`v2-full` 与 `v2-debug` SHALL 通过 `v2_cfg_t.flags bit6 = 0x40`（`HID 0x25` / `F31 op 0x05/0x06` `mode = 2`）提供纯整数 WS2812B 音乐 VU 律动，与 `bit2 = 0x04` 严格互斥（拒收 `0x44` 与 `bit7 != 0`），`v2-lite` MUST 零改动。常亮态下 `bri=0` 恒 `(0,0,0)`，`bri∈1..=255` 按 `*(u16*)0x14368` 调制用户 RGB 并恢复原始底色；非常亮动画态保持原厂色缩放。

#### Scenario: VU 律动在 bri=0 全黑、多档单调且互斥标志零副作用拒收
- **WHEN** Unicorn 在 `mode=2` 执行 `bri=0, vu=0xFFFF`、`bri∈{1,128,255} × vu∈{0x0000..0xFFFF}` 与非法 `flags=0x44` 冷启/`0x29` 写入
- **THEN** `bri=0` MUST 严格输出 `(0,0,0)`，亮度×VU 矩阵 MUST 逐字节吻合公式并单调恢复底色，非法 `mode>=3` 与 `0x44` MUST 零副作用拒收

### Requirement: v2-debug 洞位 C15 必须仅在武装后追踪 USB UAC1 EP0 控制传输入环日志
`v2-debug` Profile SHALL 仅在洞位 `C15`（`0x01C0B0..0x01C1FF`，336 B）挂钩 UAC1 EP0 GET（`0x1000DA08`）与 SET_CUR（`0x1000DCE4`）实时追踪。
- 未武装态（`v2_debug_armed == 0`）MUST 产生 0 次环形日志写入且 UAC1 行为 100% 不变；已武装态（`v2_debug_armed == 1`）MUST 按 `bRequest` 与 `cs` 确定性入环 `0xC1` (`SET_MUTE`)、`0xC2` (`SET_VOL`)、`0xC3` (`GET_CUR`)、`0xC4` (`GET_RANGE`)、`0xCE` (`OTHER`)，且 `v2-lite` 与 `v2-full` MUST 零链接该钩子并保持 `C15` 100% 全零。

#### Scenario: v2-debug 未武装零日志写入且武装态精确记录 5 类 EP0 事件并正确回绕
- **WHEN** Unicorn 在 `v2-debug` 未武装态跑完完整 Check 5，随后武装并依次触发 `SET_MUTE`/`SET_VOL`/`GET_CUR`/`GET_MIN..RES`/`OTHER`
- **THEN** 未武装态环日志 MUST 保持全零且 `cm_sync == 0`；武装态 MUST 精确推入 `0xC1`/`0xC2`/`0xC3`/`0xC4`/`0xCE` 并正确回绕，且全部 UAC1 响应与 `sp`/`s0..s11` 100% 守恒
