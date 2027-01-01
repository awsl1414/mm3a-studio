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
