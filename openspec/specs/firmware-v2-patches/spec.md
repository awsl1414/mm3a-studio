# firmware-v2-patches Specification

## Purpose

定义统一自定义固件 `v2-lite`、`v2-full`、`v2-debug`、`v2.1` 协议扩展（`HID 0x3B/0x3C/0x3D`）及可选 `XRES` 静音包的 RV32IMC 汇编构建、6 重静态安全门禁、防变砖边界与 Unicorn Case `U-01..U-06` 加双槽往返离线验证规范。

## Requirements

### Requirement: 固件 v2 与 v2.1 补丁必须基于声明式 RV32IMC 汇编工具链与 6 重静态安全门禁构建
固件工程 SHALL 使用 `clang --target=riscv32 -march=rv32imc -mabi=ilp32` 与 `llvm-mc`/`ld.lld`/`llvm-objcopy` 将 `.S` 源码编译为精确机器码，经 `firmware/tools/build_patch.py` 消费 `manifest.json` 注入 `1.2.5/XCOD.bin`。
- 所有 Profile（`v2-lite`/`v2-full`/`v2-debug`）MUST 通过 6 重门禁：基线 E-10 与 SHA-256、永久封锁 `0x3A`/`0xF0`、全部 27 个代码洞位（`R0..R2`/`C1..C19`/`M1..M5`）全零无重叠、`expect_bytes` 核验、不可变区零改动与 `repack_fot` 回读自检（三档补丁数 `62/96/101`），严守显式非目标红线。

#### Scenario: 成功构建 v2-lite 与 v2-full 并通过 6 重静态安全门禁
- **WHEN** 开发者执行固件汇编构建并运行 `build_patch.py` 生成 `v2-lite` 与 `v2-full` `.fot` 产物
- **THEN** 产物大小 MUST 精确等于 `857,088` 字节且全量扇区 CRC、聚合 CRC 与 FOT 镜像头校验通过
- **AND** `boot_loader.bin`、`boot_header.bin`、`INFO (0x100..0x23C)` 与默认模式 `XRES.bin` 的 SHA-256 MUST 与官方 `1.2.5` 字节级一致

#### Scenario: 任何 Profile 尝试注入禁止指令或越界洞位时立即阻断
- **WHEN** 补丁配置尝试占用 `HID 0x3A`、`MSC 0xF0` 或写入 `0x00000..0x0AF8F` 活跃 RAM 区
- **THEN** `build_patch.py` MUST fail-closed 报错并退出非零状态码，绝不输出 `.fot` 文件

### Requirement: 固件 v2.1 扩展必须安全开放 VU 遥测与蓝牙控制指令
`v2-full` 与 `v2-debug` SHALL 在洞位 `C1`/`C5`/`C6`/`C8` 内提供非冲突 `HID 0x3B` 与 `0x3C` 扩展（遵循勘误 E-16）：
- `HID 0x3B` MUST 只读返回 `0x14366`/`0x1436A`/`0x14368` VU 峰值、`SYS+0x52` 采样率与蓝牙链路/延迟遥测。
- `HID 0x3C` MUST 封装低延迟游戏模式（`bt_send_msg_do(0x2B/0x2C)` 经 `stock_bt_latency_get` 读回 SBC `60 ms` / AAC `80 ms` / 普通 `280 ms`，勘误 E-18）、远程进配对（`0x1002F5B0(0x0C)`）、不关机清 PDL（`0x1005E1CC()`）及一拖二 Labs（`0x17E54=2`），开启一拖二时 MUST 强制关闭 Sony LDAC（`SYS+0x4F=0` 并清除 `*(u16*)0x17E4E` LDAC bit 6）。

#### Scenario: 开启蓝牙一拖二 Labs 时强制执行 LDAC 互斥
- **WHEN** 固件收到开启 `BT_2ACL` 一拖二的 `HID 0x3C` 指令
- **THEN** 固件 MUST 同步将 `SYS+0x4F`（Sony LDAC 使能）置零以防双倍 A2DP 缓冲溢出

### Requirement: 固件 v2.1 声学平衡与单声道下混必须保持 2.5 kHz 分频相位安全
`v2-full` 与 `v2-debug` SHALL 通过 `HID 0x3D` 开放 `0.05 dB` L/R 平衡（`ACM8625S P04:0x7C..0x83`，仅允许 `<= 0 dB` 衰减且 Ch1/Ch2 同步写入）与一键单声道 `-3 dB` 下混（`P04:0x20..0x2F`）。
- 任何混音或平衡写入 MUST 严格维持 Ch2 低音相对 Ch1 高音 180° 反相，绝不采用未验证的 3 ms 无静音热切混音器。

#### Scenario: 平衡与单声道写入严格保持 2.5 kHz 分频相位安全
- **WHEN** 固件处理 `HID 0x3D` 设置左箱 `-1.50 dB` 平衡或开启一键单声道下混
- **THEN** 双 `ACM8625S` 的 Ch1（高音）与 Ch2（低音）增益衰减值 MUST 同步更新且 Ch2 180° 相对反相关系 MUST 保持不变

### Requirement: 可选 XRES 静音包必须仅原地重定向提示音目录且零位移 HiFi4 固件
当构建流程显式启用可选 `XRES` 静音包时，构建器 SHALL 仅修改 `XRES.bin` 163 项目录表（`0x00020..0x0147F`）中 7 个活跃提示音条目的 `(flash_addr, size)`，使其指向内置 160 B 纯静音 `en_aux_mode.mp3`（`0x11003240`）。
- 目录总数 MUST 维持 163 项且顺序不变，`hifi4_iram.bin`（`0x1BF60`）与 `hifi4_sram.bin`（`0x1C580`）字节偏移 MUST 保持零位移。

#### Scenario: XRES 静音包打包后 HiFi4 区域字节偏移与内容保持原样
- **WHEN** 使用 `--xres-silent-pack` 生成固件镜像并解析其 `XRES.bin`
- **THEN** 7 项活跃提示音目录均指向 `(0x11003240, 160)`，且 `hifi4_iram.bin` 与 `hifi4_sram.bin` 的偏移与 SHA-256 与官方 `1.2.5` 完全一致

### Requirement: 固件必须通过 C18/C19 实现切模式防杂音软静音抑制与 BLE F23 USB 保活
全三档 Profile SHALL 在 `C18`（`0x01A6C4..0x01A7FF`, 316 B）与 `C19`（`0x02F628..0x02F6FF`, 216 B）配合易失字节 `0x0002BBDF` 实现切模式软静音抑制、跨模静音保护与 `PROMPT_MUTE` 跳过空等；`v2-full`/`v2-debug` 下 BLE `F23 SET USB` MUST 原子置位 `0x0002BBE3 |= 0x20`（`0` 次 Flash 写）。

#### Scenario: 切模式软静音斜坡与稳态延时杜绝提前发声
- **WHEN** 固件执行 `i2s_exit`、`acm_i2s_reinit`、物理模式键切源或 4 路模式切换
- **THEN** 4 张 `ACM8625S` 初始化表末（`0x08FB35`/`0x0909A1`/`0x09180D`/`0x092679`）MUST 保持 `0x0E`，执行幂等 `0x0F → 15 ms → 0x0E` 软静音并在 `i2s_cfg_init` + `audio_i2s_reset` + `15 ms` 后解静音
- **AND** 4 路模式退出先软静音，USB/AUX/SPDIF 进入保留 `25/40/30 ms` 稳态延时，物理键常态跳过冗余 `acm_init_all`

#### Scenario: PROMPT_MUTE 开启时跳过无效播放循环且完整恢复栈态
- **WHEN** `PROMPT_MUTE == 1` 时进入 `mp3_res_play`（`0x100236DE`）
- **THEN** 固件 MUST 跳过 MP3 解码空等并直跳 `0x1002377A` 完整恢复 `dac_dvol`、`sys_cb.mute` 与栈帧

#### Scenario: 用户静音态跨模切源不突然出声且解除静音后同步恢复
- **WHEN** `0x4E575 bit 1 == 1` 时依次切换 `USB → AUX → SPDIF → USB`，随后调用 `hw_spk_unmute`（`0x10024742`）
- **THEN** 全程切模期间 `func_run_pre`（`0x1001E460`）MUST 保留用户静音位且不篡改 `0x4E575`/`0x6200C`；解除静音后双片 `ACM8625S` MUST 同步写入 `0x03` 恢复出声

#### Scenario: BLE F23 SET USB 固件级自动置位易失保活标志
- **WHEN** `v2-full` 或 `v2-debug` 通过 BLE（`s2 == 1`）处理 `F23 SET USB`（目标 `source == 1`）
- **THEN** 固件 MUST 原子置位 `0x0002BBE3 |= 0x20`（`0` 次 Flash 写入；Classic SPP `s2 == 0` 与非 USB 目标不修改），确保切入 `MODE 19` 不调用 `bt_off()`

### Requirement: 固件补丁上真机前必须通过 Unicorn 全量核心与防爆音仿真
`firmware/tools/mm3a_unicorn_verify.py` SHALL 自动化验收 Check 1..7、Case `U-01..U-07`（UAC1 FU2、零磨损、动态休眠/WS2812B、Guard v2 只读 `F0` 与 `F23` 幂等、Module D `sw_reset_kick(4)`、`v2.1` 边界、对抗矩阵与 18 段 PEQ）及 `U-09`（T-01..T-09 切模式软静音抑制、静音保护、跳播与 BLE `F23` 保活）。

#### Scenario: Module D 仿真证明提交后立即断连绝不触发蓝灯死机或关机门禁
- **WHEN** Unicorn 仿真器在 `fot_state[0x1F] |= 3` 且 `0x14498 == 1` 后立即注入 BLE 断连并推进 OTA 节拍
- **THEN** 仿真器 MUST 记录 `0x100219CE` 与 `0x10035ACA` 命中次数为 `0`，依次写入 `PICCONCLR=1` (`0x430`) 与 `PICEN=0` (`0x444`) 并经 `C3` `v2_ota_sw_reset` 调用 RAM 常驻 `sw_reset_kick(4)`（置 `LVDCON[24]=1, sw_rst_flag=4` 绕过 `power_on_check_do` 实现免按键冷启）

### Requirement: 固件更新与回滚必须通过 1,674 块双槽往返仿真验证
`firmware/tools/mm3a_unicorn_verify.py` SHALL 执行 `stock 1.2.5 → v2-full → stock 1.2.5` 两次完整 1,674 × 512 B 双槽 NOR Flash 写入往返仿真（Case `U-RT`），确保每台机独有 `0xE037` 6 B ID（`0x152..0x157`）与 22 B 校准区（`0x227..0x23C`）逐字节无损保留。

#### Scenario: 1,674 块双槽往返保留单机校准区并无损回滚原厂 1.2.5
- **WHEN** Unicorn 仿真器连续执行 `stock 1.2.5 → v2-full → stock 1.2.5` 两次完整 1,674 块刷写
- **THEN** Boot Slot MUST 在 `0 ↔ 1` 间干净切换，且 `INFO` 区 `0x152..0x157`（6 B ID）与 `0x227..0x23C`（22 B 校准）逐字节未受损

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
`mm3a_unicorn_verify.py` SHALL 在 Check 1..7 中验证 `v2-lite`/`v2-full`/`v2-debug` 全部 9 类边界维度与对抗用例（溢出/饱和、非法参数、短帧、未武装、跨区写保护、损坏 NVRAM、冷启 0 写盘、`sp`/`s0..s11` 不变量与双槽 1,674 块往返）。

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
