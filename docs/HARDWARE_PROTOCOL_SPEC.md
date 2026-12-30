# MOONDROP MM3A 硬件、协议与固件规范（唯一真相源）

> **权威性声明**：本文档整合自上游逆向与独立审计基线（`mm3a-research` 的 `MM3A_RESEARCH_MASTER_BLUEPRINT.md`、`ARCHITECTURE_DECISIONS.md` 与 5/5 通过的 Unicorn RV32IMC 离线验证套件），是 `mm3a-studio` 所有协议编解码、固件补丁、OTA 状态机与调试台的**唯一真相源（Single Source of Truth）**。
>
> **证据分级**：`[实证:二进制/Unicorn]` = 经 `1.2.5/XCOD` 机器码与离线仿真证实；`[实证:拆机/抓包]` = 经 FCC `2AY45-MD-SP-007` 拆机图或抓包证实；`[待实机验证]` = 尚未在实体 MM3A 硬件上闭环验证。

---

## 一、已验证物理硬件 BOM 与声学拓扑 `[实证:拆机/二进制]`

- **架构形态**：单主箱全电子化（右箱，丝印 `MX3-000`, `REV: 1.1`, `20V 44W` 内置电源）+ 双数字功放主动二分频 + 副箱纯无源（左箱，`BE-SP007-SLAVE`, `RVE: 1.0`，仅含 Z-DIN4 插座，**零有源芯片与无源分频器**）。
- **主控 SoC（`U1`）**：中科蓝讯 **`BT8961B`**（QFN52），RV32IMC + 自定义指令 @ 125 MHz + Xtensa HiFi4 DSP @ 270 MHz（`hifi4_sram.bin` 108,320 B @ `0x41000000`, IPC `0x41068000`）+ **内置 16 Mbit (2 MB) SPI NOR Flash**（不可更换）+ 892 KB RAM。
- **双数字功放 / DSP（`U4 × 2`）**：至盛半导体 **`ACM8625S × 2`**，8 位写地址 **`0x58`（右/主箱）** 与 **`0x5C`（左/副箱）**，共享软件模拟 I2C（`0x688` bit 2 `SDA` / bit 3 `SCL`），`AMP_PDN = PA9`（`0x600/0x604` bit 9）。每颗负责一只箱体：Ch1 为高音四阶 2.5 kHz HPF（`100 Hz = -114.6 dB`），Ch2 为低音四阶 2.5 kHz LPF + 180° 反相（`10 kHz = -51.47 dB`）。
- **状态灯**：单线 24-bit `[G, R, B]` **WS2812B / SK6812**（Timer `0x0900` IRQ 16 @ `RAM 0x25D90`，GPIO `0x684`），单点 Hook **`0x100285B8`** 即可控制 `0x1434C/48/44` (`R/G/B`)。
- **外露调试点**：正面 3 针白座 **`CON3`（`G / SDA / SCL`）** 可直抓 `ACM8625S` I2C；背面 `U1` 下方有 4 针 + 3 针测试点（Mask ROM 救砖协议待实机测绘）。
- **关键音频 / 遥测内存**：
  - 主音量：`*(u8*)0x4E4F1`（`0..16` 档，对应 `-45.0..0.0 dB` / Q15 `0x0000..0x65AB`，平滑斜坡 `0x14300`）。
  - 实时硬件 VU 表：`*(u16*)0x14366`（左）、`*(u16*)0x1436A`（右）、`*(u16*)0x14368`（综合），`0..65535`。
  - 实时输入采样率：`*(u8*)0x4E53E`（`SYS+0x52`：`0=48k, 1=44.1k, 10=96k, 11=88.2k`）。
  - 用户 PEQ 缓冲：`RAM 0x24FF0`；`PRE_GAIN` 缓冲：`0x24FF2..0x24FF3`（大端 `int16`，单位 **`1/60 dB`**）。

---

## 二、SPI Flash (`2 MB`) 与 `.fot` 固件容器 `[实证:二进制]`

- **官方基线 `MM3A-1.2.5.fot`**：
  - 精确大小：**`857,088` B（`0xD1400`, `1,674 × 512 B`）**
  - SHA-256：`e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e`
  - ROM Product ID：**`0xC6A3A868`** | Boot Tag：**`QUEN`** | 文件头魔数：**`FOT\0`**
- **校验与加解密**：CRC-16/CCITT-FALSE（`poly 0x1021`）+ 对称 LFSR 流密码（`poly 0xA3000000`）。
- **分区映射**：

| `.fot` 偏移        | Flash 物理地址               | 名称与说明                                              | 备注                                                                                                     |
| ------------------ | ---------------------------- | ------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| `0x00000..0x001FF` | —（镜像 `0xD0200..0xD03FF`） | FOT 头（512 B）                                         | 含 4 个关键区 CRC (`0x38..0x3F`) 与头 CRC (`0xFE..0xFF`)                                                 |
| `0x00200..0x00BFF` | `NOR 0x002000..0x0029FF`     | **`XCOD` 段头（`0xA00` / 2,560 B）**                    | 明文 16 B 段头（`D8 C3 CF C4`）+ 1,215 × `u16` 扇区 CRC（`0x210..0xB8D`）                                |
| `0x00C00..0x989FF` | `NOR 0x002A00..0x09A7FF`     | **`XCOD` 净载荷（`0x97E00` = 622,080 B / 1,215 扇区）** | 密钥 `0xCFD86F58 ^ sector_crc`；**单 Bank 原地覆写！**                                                   |
| `0x98A00..0x98DFF` | `NOR 0x09A800..0x09ABFF`     | **`XRES` 段头（`0x400` / 1,024 B）**                    | 明文 16 B 段头（`D8 D2 C5 D3`）+ 扇区 CRC 表（`0x98A10+`）                                               |
| `0x98E00..0xCFBFF` | `NOR 0x09AC00..0x0D19FF`     | **`XRES` 净载荷（`0x36E00` = 224,768 B / 439 扇区）**   | 密钥 `0x00000000 ^ sector_crc`；XIP `0x11000000`；163 项，`en_aux_mode.mp3`（160 B 纯静音）位于 `0x3240` |
| `0xCFC00..0xD01FF` | `NOR 0x0D1A00..0x0D1FFF`     | **`XRES` 4 KiB 尾部填充（`0x600` / 1,536 B / 3 扇区）** | 全零填充至 4 KiB 边界 `0xD0200`（与净载荷合称 `0x37400` B，并计入 `region_table` 聚合 CRC）              |
| `0xD0400..0xD13FF` | `NOR 0x000000` / `0x001000`  | 双槽 `boot_page`（4 KiB）                               | `boot_header` + `region_table` + `INFO` + `3,072 B` `boot_loader.bin`（**无 USB/UART/按键救砖代码**）    |
| —                  | `NOR 0x1FB000..0x1FFFFF`     | NVRAM（20 KiB, 10 页）                                  | `cm_init(10, 0x1FB000, 0x5000)`，每页上限 250 B                                                          |

- **三版本官方 Diff 结论（`1.2.3 → 1.2.4 → 1.2.5`）**：
  - `XRES.bin`、`boot_header.bin`、`boot_loader.bin`、`info_block.bin` 三版 100% 字节级一致。
  - `1.2.3 → 1.2.4`：仅 3 字节版本号递增。
  - `1.2.4 → 1.2.5`：LED 大幅降亮（USB 白灯 `100→10`，其余 `100→18`，呼吸分频 `5→10`）、全局最大音量净提 `+3.000 dB` + 高频微亮（`2k +1.08 / 5k +0.81 / 6k +1.03 / 8k +0.65 / 12k +1.23 dB`）、`HID 0x23` 统一大端并补 `bswap16`、版本号递增。

---

## 三、USB HID Report `0x4B` 协议（`VID 0x35D8`, `PID 0x012E`）

- **物理通道**：`UsagePage 0x008C`, 64 B；EP `0x82` IN (1 ms) / EP `0x02` OUT (10 ms)；**EP0 `SET_REPORT (0x09)` 返回 STALL**；Report `0x54` 被丢弃。
- **帧格式**：`[0x4B][OP: 0x01写 | 0x80读][CMD][LEN][PAYLOAD: 0..60B][0x00...]`（**无校验和、无序号**）。
- **统一权威命令表（已按勘误 E-16 消解冲突）**：

|        CMD | 名称                | 归属                                  | 写请求 (`OP=0x01`)                                                                                                          | 读回复 (`OP=0x80`)                        | 说明与安全约束                                                                                                       |
| ---------: | ------------------- | ------------------------------------- | --------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
|     `0x01` | `EQ_SAVE_FLASH`     | `v2` 修复（原厂 No-op）               | `LEN=0`                                                                                                                     | 无                                        | 触发 `0x794` 刷盘（`0x800` + `0x840` + `0xF3`）                                                                      |
|     `0x04` | `OFFSET_SAVE_FLASH` | `v2` 修复（原厂 No-op）               | `LEN=0`                                                                                                                     | 无                                        | 同 `0x01`                                                                                                            |
|     `0x05` | `BT_CLEAR_POWEROFF` | 原厂 `1.2.5`                          | `LEN=1, [0x04]`                                                                                                             | `4B 01 05 00`                             | **清蓝牙配对表并立即关机**（E-11，非重置 PEQ）                                                                       |
|     `0x09` | `PEQ_BAND`          | 原厂 + `v2` 零磨损（`v2-full` 18 段） | `LEN=11, [0,b,apply?,0,freq:u16,q:i16,g:i16,t:u8]`                                                                          | `4B 80 09 0B ...`                         | 原厂/`v2-lite` `0..7` 段，`v2-full+` `0..17` 段（`b==7\|\|17\|\|apply==1` 纯 RAM 生效）；必走 `duckPreGainOnEqWrite` |
|     `0x0C` | `FW_VERSION`        | 原厂 `1.2.5`                          | 无                                                                                                                          | `4B 80 0C 00 "1.2.5"`                     | 固件版本字符串                                                                                                       |
|     `0x0F` | `EQ_ACTIVE`         | 原厂 + `v2` 零磨损                    | `LEN=1, [slot]`                                                                                                             | `4B 80 0F 00 <slot>`                      | `0..3` 预设、`4..5` 隐藏、`0x3F` 自定义                                                                              |
|     `0x23` | `PRE_GAIN`          | 原厂(**磨损!**) / `v2`(纯RAM)         | `LEN=2, [i16 LE Q8.8]`                                                                                                      | `4B 80 23 02 <lo> <hi>`                   | 内部 `1/60 dB` BE（E-02）；**必钳位 `[-128.0, 0.0]` dB**                                                             |
| **`0x24`** | `MASTER_VOL`        | `v2-full`                             | 绝对 `[vol 0..16, mute?, persist?]` / 相对 `[0xFE, delta:i8 -16..16, unmute_on_up?]` / 静音 `[0xFF, mute 0\|1\|2]`          | `4B 80 24 03 <vol> <mute> 10`             | `persist=1` 写原厂 Page 0 `0x04`；`muted` 永不持久（见下）                                                           |
| **`0x25`** | `LED_CTRL`          | `v2-full`                             | `LEN=2..6, [mode,bri,R?,G?,B?,persist?]`                                                                                    | `4B 80 25 05 <mode> <bri> <R> <G> <B>`    | `bri=0` 全黑；`mode=0` 原厂 / `1` 自定义 RGB(`bit2`) / `2` 音乐 VU 律动(`bit6`)；显式 `persist`                      |
| **`0x26`** | `STATUS_SNAPSHOT`   | `v2-full`                             | 无（读 `LEN=0` 或 `in[4]∈{0,1}`，拒 `>=2`）                                                                                 | `4B 80 26 18 <24B>`                       | `page=0`: 核心快照；`page=1`: VU/BT/采样率遥测 + `p[11]=18, p[12]=0x01` (`CAP_PEQ_18BAND`)                           |
|     `0x28` | `LED` (原厂)        | 原厂 `1.2.5`                          | `LEN=1, [0\|1]`                                                                                                             | `4B 80 28 00 <0\|1>`                      | 原厂开灯会强制置白灯 (`SYS+0x5B=2`)                                                                                  |
| **`0x29`** | `BOOT_CONFIG`       | `v2-full`                             | `LEN=1..4, [boot_src, mask?, val?, persist?]`                                                                               | `4B 80 29 03 <src> <flags> <pmute>`       | 开机默认源、`usb_keepalive_en`、开机静音；默认持久 `1`                                                               |
| **`0x2A`** | `SLEEP_TIMEOUT`     | `v2-full`                             | `LEN=2..3, [tmo_sec:u16 LE, persist?]`                                                                                      | `4B 80 2A 03 <en> <lo> <hi>`              | 无信号待机秒数（`0`=1139 s，`60..65534` s）；默认持久 `1`                                                            |
|     `0x2B` | `PROMPT_TONE`       | 原厂 `1.2.5` (2B RAM)                 | `LEN=2, [mute_raw, vol]`                                                                                                    | `4B 80 2B 00 <mute> <vol>`                | 极性与 GAIA F14/Hub **相反**（`1`=静音）且不持久（E-12）                                                             |
|     `0x2C` | `SKU_SN` (占位)     | 原厂 `1.2.5`                          | 无                                                                                                                          | `"SN1234567890"` / `"SKU001"`             | 硬编码占位符（E-09），不可区分多机                                                                                   |
| **`0x2D`** | `INPUT_SOURCE`      | `v2-lite` / `v2-full`                 | `LEN=1, [src 0..4]`                                                                                                         | `4B 80 2D 00 <src>`                       | `0=BT, 1=USB, 2=AUX, 3=OPT, 4=COAX`                                                                                  |
|     `0x2E` | `OFF_TIMER`         | 原厂(Bug) / `v2-full` 修复            | `LEN=2, [en, mins 1..254]`                                                                                                  | 原厂误报 `01 44` / `v2`: `02 <en> <mins>` | 定时关机（E-08），**强制仅临时**（重启归零）                                                                         |
|     `0x2F` | `POWER_OFF`         | 原厂 `1.2.5`                          | `LEN=0`                                                                                                                     | `4B 80 2F 00`                             | 立即关机 (`0x1EE1`)                                                                                                  |
| **`0x30`** | `LR_REVERSE`        | 原厂(损) / `v2` 修复                  | `LEN=1..2, [rev 0\|1, persist?]`                                                                                            | `4B 80 30 01 <0\|1>`                      | 通过 Hub `Gu()` + 恒调 `0x1001D6DA`；默认持久 `1`                                                                    |
| **`0x39`** | `AUTO_SLEEP`        | `v2-full`                             | `LEN=1..2, [en 0\|1, persist?]`                                                                                             | `4B 80 39 01 <0\|1>`                      | 通过 Hub `Gu(e,t,57)`；默认持久 `1`                                                                                  |
|     `0x3A` | `USB_HID_OTA`       | **严格封锁（非目标）**                | —                                                                                                                           | —                                         | 单 Bank `XCOD` 变砖风险（E-15）                                                                                      |
|     `0x3B` | `VU_TELEMETRY`      | `v2-full` / `v2-debug`                | 只读                                                                                                                        | 实时 VU / 采样率 / BT 状态（14 B）        | 与 `0x26 page=1` 及 `F31 op 0x0A` 对齐                                                                               |
|     `0x3C` | `BT_CTRL`           | `v2-full` / `v2-debug`                | `sub 1` 游戏`[en,persist?]` / `2` 配对 / `3` 清 PDL / `4` 一拖二`[en,force_ldac,persist?]`                                  | `sub 4` 回 `[04, mp_en, ldac_en]`         | 调 `0x1005E2D4/DE/92`、`0x1002F5B0`、`0x1005E1CC`/`E66C`                                                             |
|     `0x3D` | `ACOUSTIC_CAL`      | `v2-full` / `v2-debug`                | `sub 1` 0.05 dB 平衡`[l:u16,r:u16,persist?]` / `sub 2` 单声道`[en]` / `sub 0x80/0x81` `C10` ACM8625S I2C 代理（`v2-debug`） | 状态回复 / `0x80` 读回复                  | `P04:0x7C..0x83` 与 `P04:0x20..0x2F`；`0x80/0x81` 受 `0x3E sub 0` 武装门控                                           |
|     `0x3E` | `DEBUG_AGENT`       | `v2-debug`                            | `sub 0` 武装（禁持久）/ `1` 环形日志（含 `C15` EP0 `0xC1..0xC4/0xCE`）/ `2` 只读 RAM peek                                   | 诊断回复                                  | 开机 `v2_debug_armed=0`；严禁承载 `0x3A`/`0xF0`                                                                      |

### 绝对音量、相对步进与静音翻转（`HID 0x24` & `GAIA F31 op 0x04`）`[实证:二进制/Unicorn]`

两者共用唯一固件音量引擎（`module_nvram_ext.S::v2_apply_vol`，严禁触碰原厂 `HID 0x23`；全量挂钩 HID 入口先经 `v2_hid_chk_s2` 统一校验 `s2 >= 4 && s2 >= 4 + in[3]`）：

- **绝对模式**：`[vol: 0..=16]` / `[vol: 0..=16, mute: 0|1|2|0xFF]` / `[vol: 0..=16, mute: 0|1|2|0xFF, persist: 0|1]`（`0`=取消静音、`1`=静音、`2`=原子静音翻转、`0xFF`=保持静音态；`persist > 1` 拒绝）。`persist = 1` 写 1 字节 `MASTER_VOL_LO` 至**原厂 NVRAM Page 0 `0x04`**（`V2_VOL_NVRAM_KEY`）并刷盘；`muted` 态**永不持久化**。**缓存耦合说明**：`stock_bsp_set_volume` 会写脏原厂 RAM NVRAM 缓存 Key `0x04`（`persist = 0` 不即时触发 `cm_sync`，零 Flash 磨损；但后续任意其它命令执行 `persist = 1` 刷盘时会一并将该脏缓存落盘）。
- **相对模式**：`[0xFE, delta: i8 (-16..=+16), unmute_on_up?: 0|1]`（`LEN=2..3`，省略 `unmute_on_up` 时默认 `1`，主机恒发 `LEN=3`；固件原子 `clamp(cur + delta, 0, 16)`，仅当 `delta > 0 && unmute_on_up != 0` 自动取消静音；越界 `delta` 或 `unmute_on_up >= 2` 拒绝且零副作用）。
- **仅静音模式**：`[0xFF, mute: 0|1|2]`（`LEN=2`；`2`=原子静音翻转；`mute >= 3` 含 `0xFF` 均拒绝；主机 `VolumeCommand::MuteOnly(MuteAction::Unchanged)` 同样在编码前拒绝）。
- **主机侧扩展**：在 `v2` 轨道（`msg 0x794` 零磨损）上允许相对 `PRE_GAIN` dB 微调（钳位 `[-128.0, 0.0]` dB，`1/60 dB`）；在原厂 `1.2.5` 轨道上**严禁**并返回 `FLASH_PROTECTION_BLOCKED`（E-06）。

### 开关「持久化 vs 临时」三分法策略矩阵 `[实证:二进制/Unicorn]`

| 策略类别                                            | 控制项                               | HID / GAIA 入口                                            | 默认行为                                                       | NVRAM 落点与约束                                                                                                                                                                                                                              |
| --------------------------------------------------- | ------------------------------------ | ---------------------------------------------------------- | -------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **双模式**（`persist=0` 纯 RAM / `persist=1` 落盘） | L/R 声道互换                         | `HID 0x30` / `GAIA F30`                                    | `v2-full+` 默认持久 (`1`)；`v2-lite` 恒持久 (`PersistentOnly`) | `v2_cfg_t.flags bit0`；仍恒调 `0x1001D6DA` 并经 `v2_acm_reinit_with_bal` 保持平衡与单声道矩阵                                                                                                                                                 |
| **双模式**                                          | 动态自动休眠与超时                   | `HID 0x39`, `0x2A` / `F31 op 0x02`                         | 默认持久 (`1`)                                                 | `v2_cfg_t.flags bit1` + `sleep_timeout_sec`；`F31 op 0x02` 支持 5/6/7/8 B 四种长度并合并单次 `cm_sync`                                                                                                                                        |
| **双模式**                                          | WS2812B 调光、24-bit RGB 与 VU 律动  | `HID 0x25` / `F31 op 0x06`                                 | 显式 `persist`（省略默认 `1`）                                 | `v2_cfg_t.flags bit2(0x04)/bit6(0x40)` 严格互斥（拒 `0x44`）+ `led_brightness` + `custom_rgb`；`mode=2` 常亮态读 `*(u16*)0x14368` 按 `mod=16+((vu8*240)>>8)`、`eff=((bri+1)*(mod+1))>>8` 缩放，`bri=0` 恒 `(0,0,0)`                           |
| **双模式**                                          | 0.05 dB L/R 平衡                     | `HID 0x3D sub 1` / `F31 op 0x0F sub 1`                     | 固件省略字节默认 `0`（RAM）；主机策略默认显式下发 `1`（持久）  | `v2_cfg_ext.left/right_trim_steps`（`0..=480`）；冷启（`0x024E82`）及采样率切换/重初始化（`0x0237C0`）经 `v2_acm_reinit_with_bal` 自动重应用                                                                                                  |
| **双模式**                                          | 蓝牙低延迟游戏模式                   | `HID 0x3C sub 1` / `F31 op 0x0B`                           | **默认临时 (`0`)**                                             | `v2_cfg_ext.ext_flags bit1`（RAM 镜像 `0x2BBF1 bit1`）                                                                                                                                                                                        |
| **双模式**                                          | 蓝牙一拖二 Labs                      | `HID 0x3C sub 4` / `F31 op 0x0E`                           | 默认持久 (`1`)                                                 | `v2_cfg_ext.ext_flags bit0`（RAM 镜像 `0x2BBF1 bit0`）；开启强要求 `force_disable_ldac=1`、`en=0` 亦拒 `force>=2`；同步清 `SYS+0x4F=0`、清 `*(u16*)0x17E4E` LDAC bit 6（`~0x0040`）并写 NVRAM `0xF7`；`F31 op 0x0E` 先发回复再调 `0x1005E66C` |
| **双模式**                                          | 开机配置与提示音静音                 | `HID 0x29` / `F31 op 0x09`（+ `0x2B`/`F14`）               | 默认持久 (`1`)                                                 | `v2_cfg_t.boot_default_source` + `flags`（`bit3` 提示音静音、`bit4` 开机源覆盖、`bit5` USB 保活 BLE）                                                                                                                                         |
| **编辑临时 + 显式刷盘**                             | EQ 预设 / 8·18 段 PEQ / `PRE_GAIN`   | `0x0F` / `0x09` / `0x23`；`0x01`/`0x04`/`F31 op 0x10` 刷盘 | 编辑期纯 RAM                                                   | `msg 0x794` 门控与 `F31 op 0x10` 仅在显式提交时合批写 Page 8 `0x800` + `0x840`（单次 `cm_sync()`）+ `0xF3`                                                                                                                                    |
| **强制仅临时**（严禁持久化）                        | 一键单声道 `-3 dB` 下混              | `HID 0x3D sub 2` / `F31 op 0x0F sub 2`                     | 重启恒归 `0`                                                   | 写 `P04:0x20..0x2F` 必包裹 `stock_acm_mute` (`0x1001D92C`) / `stock_acm_unmute` (`0x1001D964`)；`v2_acm_reinit_with_bal` 在 `*(u8*)0x2BBF5 != 0` 时采样率切换/重初始化无缝重应用                                                              |
| **强制仅临时**                                      | 倒计时关机定时器                     | `HID 0x2E`                                                 | 重启恒归 `0`                                                   | 修复 E-08 禁用态读回 `00 00`；独立纯 RAM 命令，绝不借道 `AutoSleep`                                                                                                                                                                           |
| **强制仅临时**                                      | 硬件静音态 (`muted`)                 | `HID 0x24` / `F31 op 0x04`                                 | 重启恒归 `0`                                                   | 任何路径严禁写入 NVRAM                                                                                                                                                                                                                        |
| **强制仅临时**                                      | `v2-debug` 武装态 (`v2_debug_armed`) | `HID 0x3E sub 0`                                           | 开机恒为 `0`                                                   | 未武装态拒绝 `C7`/`C10` 全部诊断与 `0x3D sub 0x80/0x81` I2C 操作，且 `C15` UAC1 EP0 追踪钩子零写环日志                                                                                                                                        |

> **主机侧强类型治理**：主机端（`mm3a-protocol` / `mm3a-core` / `mm3a-daemon` / `mm3a-cli` / Studio）统一消费 `mm3a_protocol::{PersistenceMode::{Temporary, Persistent}, VolumeCommand::{Absolute, RelativeStep, MuteOnly}, MuteAction::{Unmute, Mute, Toggle, Unchanged}, SwitchPersistencePolicy::{DualMode, TemporaryOnly, PersistentOnly}, switch_persistence_policy_for_track, V2NvramExtConfig}`，按固件轨道如实透出能力，禁止裸布尔参数与跨层平行策略表。

### 输入源 ↔ 内部 Mode ↔ 灯态映射表

| `SOURCE` (`0x4E557`) | 输入源            | 内部 `MODE` (`0x4E4C0`) |         `SYS+0x5B` 灯态 | `1.2.5` 默认 `(R, G, B)` |
| -------------------: | ----------------- | ----------------------: | ----------------------: | ------------------------ |
|                  `0` | Bluetooth         |                     `4` | `6` 常亮蓝 / `1` 呼吸蓝 | `(0, 0, 18)`             |
|                  `1` | USB (UAC 1.0)     |    `19` 等待 → `6` 激活 |                  `2` 白 | `(10, 10, 10)`           |
|                  `2` | AUX (3.5 mm)      |                     `7` |                  `3` 绿 | `(0, 18, 0)`             |
|                  `3` | Optical (TOSLINK) |                     `9` |                  `4` 红 | `(18, 0, 0)`             |
|                  `4` | Coax (RCA)        |                     `8` |                  `5` 黄 | `(18, 18, 0)`            |

---

## 四、USB UAC 1.0 Feature Unit `ID=2` 恢复（Module A）

- **真实规格**：**UAC 1.0**（`bcdADC = 0x0100`，USB 1.1 全速 ISO EP `0x03`, `768 B/ms`），支持 Alt 1 **16-bit** 与 Alt 2 **24-bit** @ `44.1 / 48 / 88.2 / 96 kHz`（E-05）。
- **13 字节原地补丁（0 Cave 字节，E-03）**：修改 `0x1000C526` (`ude_get_cfg_descriptor`) 内 `0x1000C58A..0x1000C62A` 共 13 B，引用已有 31 B SDK 终端链 `0x1000EC9C`（`IT 1 → FU 2 [0x03,0x00,0x00] → OT 3`），配置描述符 `193 B → 203 B`。
- **EP0 行为（Unicorn Check 5 已证）**：`GET_MIN = -11520 (-45.00 dB)`、`GET_MAX = 0`、`GET_RES = 1`；17 档映射至 `0x4E4F1`，**`cm_write = 17, cm_sync = 0`** 零 Flash 写入；静音切换 `0x6200C` 并调 `0x100246E0` / `0x10024716`。

---

## 五、BLE GAIA (`00001100-...`) 与 Classic RFCOMM

- **GATT UUID**：Service `00001100-d102-11e1-9b23-00025b00a5a5` | RX `...1101` | TX Notify `...1102`。
- **精确长度边界**：`0x10021682` 的 **20 字节 (`0x14`) 截断仅作用于入站 BLE GATT RX (`1101`, 主机→设备)**，**不限制**下行 BLE TX 通知（例如 `F5 0x0A05 page=0` 返回 60 B 载荷 / 64 B BLE 通知需 `ATT MTU >= 67`，`v2-full+` `F5 0x0A05 page=1` 返回 74 B 载荷 / 78 B BLE 通知**要求 BLE 协商 `ATT MTU >= 81`**，否则 `0x10058EB4` 经 `0x10059268` 检查 `MTU - 3 < len` 安全返回错误 `0x0C` 不溢出；`F0 0x0001` 返回 23 B 特性表）与 Classic RFCOMM（`0x25508` 队列支持 4 × 240 B 帧）。
- **Classic RFCOMM 封包**：`FF <03|04> 00 <len> <BLE_PDU>`（`00001107` / `00001101`）。

| Feature              | ID (hex)    | 归属                    | 关键指令与说明                                                                                                                                                                                                                                                                                                                                                                  |
| -------------------- | ----------- | ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `F0 CORE`            | `0x00`      | 原厂                    | `cmd 0/1/3/4/5/7/C/D/F`（型号/版本/能力）                                                                                                                                                                                                                                                                                                                                       |
| `F5 EQ/PEQ`          | `0x0A`      | 原厂（Unicorn Check 4） | `00 1D 0A 02` 读 / `00 1D 0A 03 <slot>` 写并持久至 `0xF3`；`0x0A05` 读 60 B 全量 `0x24FF0`；`0x0A06` 写 PEQ+Pre-Gain（详下）                                                                                                                                                                                                                                                    |
| `F14 PromptTone`     | `0x1C`      | 原厂                    | `00 1D 1C 02 <en> <vol> <conf>`（`00 1D 1C 02 00 00 00` 永久静音，持久 `0xEB..0xEF`）                                                                                                                                                                                                                                                                                           |
| `F16 LDAC`           | `0x20`      | 原厂                    | `00 1D 20 02` 读 / `00 1D 20 04 <0\|1>` 写（**Sony LDAC `0x012D:0x00AA`**，E-04）                                                                                                                                                                                                                                                                                               |
| `F23 InputSource`    | `0x2E`      | `v2-lite` / `v2-full`   | `00 1D 2E 01` 读 / `00 1D 2E 02 <src 0..4>` 写（切换中回 `0x07 IN_PROGRESS`）                                                                                                                                                                                                                                                                                                   |
| `F24 PowerOff`       | `0x30`      | 原厂                    | `00 1D 30 01 01` 远程关机                                                                                                                                                                                                                                                                                                                                                       |
| `F30 LR_Reverse`     | `0x3C`      | 原厂(RAM) / `v2`(持久)  | `00 1D 3C 01` 读 / `00 1D 3C 02 <0\|1>` 立即硬切                                                                                                                                                                                                                                                                                                                                |
| **`F31 UNIFIED_V2`** | `0x3E/0x3F` | `v2-full`               | `op 0x01/02` 休眠（5/6/7/8 B 含 `persist?`）、`03/04` 音量三模式、`05/06` LED、`07` 20 B 紧凑快照（`p[15]\|=0x10` 表 18 段 PEQ）、`08/09` 启动配置、`0A` 18 B VU 遥测、`0B` 游戏低延迟、`0C` 进配对、`0D` 清 PDL、`0E` 一拖二 Labs（回 `[mp_en, ldac_forced_off]` 且先发回复再调 `0x1005E66C`）、`0F` 平衡/单声道、`10` 4 B 显式原子刷盘 PEQ（RX 恒 `<= 10 B <= 12 B <= 20 B`） |

- **`F5` (`0x0A05` / `0x0A06`) 精确帧布局 `[实证:二进制]`**：
  - `0x0A05`（GET 全量 PEQ）：原厂及 `page=0`（`00 1D 0A 05` 或 `00 1D 0A 05 00`）返回 60 B（直读 `RAM 0x24FF0`：`[0x00, 0x07, pregain_be16, band0..7(56 B)]`）；`v2-full+` `page=1`（`00 1D 0A 05 01`）返回 74 B 载荷 / 78 B BLE 通知（`[0x08, 0x11, pregain_be16, band8..17(70 B)]`，要求 BLE 协商 `ATT MTU >= 81`，否则 `0x10058EB4` 安全返回错误 `0x0C`）；`page >= 2` 返 `00 1D 0B 85 05`。
  - `0x0A06`（SET PEQ + Pre-Gain）请求载荷：`[start_band:u8, end_band:u8, pregain_be16:i16 BE, bands..., apply_now?:0|1]`；每段 7 B 严格为 **`[freq_hz:u16 BE (+0..1), q_q12:u16 BE (+2..3), internal_filter_type:u8 (+4), gain_60th:i16 BE (+5..6)]`**。
  - BLE RX (`1101`) 下按单段逐帧发送 `start_band = b, end_band = b`（总 PDU 15 B 或 16 B `<= 20 B`）；原厂 `1.2.5` 在 `(0,7)`/`(7,7)` 时写 Flash，`v2-full+` 先验 `len >= 15` 防短帧越界读，拒绝非 `Off` 段的 `freq == 0 || q == 0`（USB `HID 0x09` SET 同理拒收），支持 `0..=17` 纯 RAM 写入（`end==7 || end==17 || apply_now==1` 调 `stock_eq_apply`，零自动 Flash 写），显式持久经 `F31 op 0x10`（刷盘前防御性归一化 `0x24FF0[0..1] = {0x00, 0x07}`）。
  - **滤波器类型映射查表（`XCOD+0x97AFC`）**：协议枚举 `0=Off, 1=LowShelf, 2=Peak, 3=HighShelf, 4=LowPass, 5=HighPass` 对应内部字节 **`ff 03 00 04 01 02`**（反向解码表位于 `XCOD+0x97AF4`）。`pregain_be16` 使用 `1/60 dB` 单位且客户端与固件均拒绝正值（钳位 `[-128.0, 0.0]` dB）；`v2-full+` 挂钩 `0x10026918`（`v2_peq_biquad_safe`）将 `type_internal > 4`（含 `0xFF Off`）、`freq == 0`、`freq >= Fs/2`（或负/NaN）及 `q <= 0` 一律安全输出为精确 Q5.27 单位传递 `[0x08000000, 0, 0, 0, 0]`，杜绝除零发散与 Nyquist 双极点。

- **背景 Guard v2 白名单 `[实证:二进制/Unicorn]`**：非稳定 BT 模式下入站 PDU 长度严格限制 **`<= 12 B`**（`F5 0x0A06` 例外放行 `15..=20 B` 且 `start == end < 18`），仅放行 `F23`、`F30`、`F5`（`op ∈ 1..=6` 含 `0x0A05 page=0|1`，**拒绝 `op == 0`**）、`F31`（仅 **`op 0x01..0x0B`、`0x0F` 与 `0x10`**，**非稳定 BT 背景态拒绝 `op 0x0C/0x0D/0x0E`** 回 ATT `0x08`）与 TX CCCD；**严禁放行 `FF15` OTA、`F24` 关机、`F16` LDAC 重启与 `CORE`**（回 ATT Error `0x08`）。
- **注**：官方 Link APK 中发现的新 BLE 协议 `9ECA0000-...` **不**存在于 MM3A `1.2.5`，仅作参考。

---

## 六、BLE `FF15` OTA 刷机协议与防变砖红线

- **服务**：GATT `0000FF12-0000-1000-8000-00805F9B34FB`（`FF15` Write-Without-Response / `FF14` Notify）。
- **精确线协议状态机 `[实证:二进制/实机]`**：
  1. **Auth（H→D，7 B）**：`CC AA 55 EE 12 19 E4` — **无设备回复**，仅解锁外层 OTA 引擎（`FOT+0x1E = 1, FOT+0x21 = 2`）。
  2. **Version Query（H→D / D→H）**：发送 `91 00 01`（`seq=0x00, cmd=0x01`）→ 设备回复 **`91 00 01 40 00`**（OTA 引擎版本 `0x0040` u16 LE；序号错误回 `90 00 40` 并取消会话）。
  3. **Start / Resume（H→D / D→H）**：
     - 请求（9 B）：`91 01 02 40 00 <token:u32 LE>`（`40 00` 为版本号 `0x0040` u16 LE；桌面端默认 `token = FF FF FF FF` 强制全新会话，避免与 APK SPP `MD5[:4]` 跨端续传冲突，E-13）；
     - 回复（**14 字节**）：`91 01 02 <cursor:u32 LE> <block:u32 LE> <peer_limit:u16 LE> <ready:u8>`。全新就绪态为 `cursor=0, block=512, peer_limit=MTU-3, ready=1`；忙态返回 `ready=0, peer_limit=0`；主机分片长度上限取 `min(244, peer_limit, local_mtu_limit)`。
  4. **分块与分片传输（`512 B` × `1,674` 块）**：
     - 首片（10 B 头）：`A0 <seq:u8> <offset:u32 LE> <512:u32 LE> <data: up to limit-10>`；
     - 续片（2 B 头）：`20 <seq:u8> <data: up to limit-2>`；
     - 序号规则：数据块传输 `seq` 从 **`2`** 起算，每发出一个分片（首片 `A0` 或续片 `20`）按 `(seq + 1) & 0xFF` 递增；每片间隔 `4 ms`，单块 ACK 超时 `90 s`。
  5. **块确认与终块提交**：设备每收完一个 512 B 块回复 `90 <blk_seq:u8> <status:u8>`，其中 `blk_seq = (block_index + 2) & 0xFF`（第 1,674 块即索引 `1673` 满足 `(1673 + 2) & 0xFF = 0x8B`）。`status = 0x00` 正常，终块精确确认 **`90 8B FF`**；错误码：`0x01` 同版本拒收、`0x03` 头部损坏、`0x0B` 读回 CRC 错、`0x40` 序号错。
- **防蓝灯死机双保险**：
  - **主机端（原厂 `1.2.5` 必选）**：收到终块确认 **`90 8B FF`** 后**必须保持 BLE 连接 ≥ 5 秒绝不主动断连**，直至设备自主断连冷启；
  - **固件端（Module D）**：将 `0x1001B6B6` 延迟从 `3000 ms` 缩至 **`250 ms`**，并在 `lock_code_fota` 区间内的 `C3` (`0x1001BA08`) 直接写 `WDTCON = 0x0A000110` 冷启，不再调用 `unlock_code_fota`。

---

## 七、统一固件 `v2` 内存 Cave 与 NVRAM 布局

- **NVRAM Page 0 `0xC0..0xCF`（`v2_cfg_t`, 16 B, CRC-8/SMBUS poly `0x07`）**：
  - `+0x00` `magic = 0x3256 ("V2")` | `+0x02` `schema_ver = 1` | `+0x03` `flags`（`bit0` L/R、`bit1` 自动休眠、`bit2` 自定义 RGB `0x04`、`bit3` 开机静音 `0x08`、`bit4` 强制开机源 `0x10`、`bit5` USB 保活 BLE `0x20`、`bit6` 音乐 VU 律动 `0x40`，合法掩码 `0x7F`，`bit7` 保留恒 `0`；**严格互斥不变式**：`(flags & 0x44) == 0x44` 在冷启、`0x29`/`F31 op 0x09` 与协议编解码中一律 fail-closed 拒收）| `+0x04` `sleep_timeout_sec (u16 LE)` | `+0x06` `led_brightness (0..255)` | `+0x07` `custom_rgb[3]` | `+0x0A` `boot_default_source (0..4|0xFF)` | `+0x0B` `reserved[4]` | `+0x0F` `crc8`。
- **NVRAM Page 0 `0xD0..0xDF`（`v2_cfg_ext`, 16 B, 位于 E-16 预留区 `0xD0..0xE1`, CRC-8/SMBUS poly `0x07`）`[实证:二进制/Unicorn]`**：
  - `+0x00..+0x01` `magic = 0x4532 ("2E" LE)` | `+0x02` `schema_ver = 1` | `+0x03` `ext_flags`（`bit0 = multipoint_labs_en`, `bit1 = bt_game_mode_en`, `bit2..7 = 0`，非零冷启丢弃整块）| `+0x04..+0x05` `left_trim_steps (u16 LE, 0..=480)` | `+0x06..+0x07` `right_trim_steps (u16 LE, 0..=480)` | `+0x08..+0x0E` `reserved[7] = 0` | `+0x0F` `crc8`（覆盖 `0x00..0x0E`）。
  - 魔数错误、`schema_ver != 1`、`ext_flags & 0xFC != 0`、CRC-8 损坏、全 `0xFF` 或 `trim_steps > 480` 时 fail-closed 回退安全默认值且零写盘；刷回原厂 `1.2.5` 时自动忽略 `0xC0..0xDF`，零副作用。余留 `0xE0..0xE1`（2 B）备用。
- **易失状态块 `R1`（`0x0002BBE0..0x0002BBFF`, 32 B）关键字段**：`0x2BBE0..0x2BBEF` 为 `v2_cfg_t` 镜像；`0x2BBF1` 为 **`v2_ext_flags`** 运行态镜像（`bit0=multipoint_labs`, `bit1=bt_game_mode`）；`0x2BBF3` 为 `v2_profile_id`（`1 = v2-lite`、`2 = v2-full`、**`3 = v2-debug`**，永久不包含 `HID 0x3A` / `MSC 0xF0`）；`0x2BBF5` 为单声道下混标志（`v2_acm_reinit_with_bal` 据此在采样率切换/重初始化时无缝重应用单声道矩阵）；`0x2BBF6/F8` 为 `left/right_trim_steps`；`0x2BBFA..0x2BBFF` 为 `v2-debug` 5 B 环形日志头与内容。
- **NVRAM Page 8 `0x840..0x88B`（`v2_peq_ext_t`, 76 B, CRC-8/SMBUS poly `0x07`）`[实证:二进制/Unicorn]`**：
  - 与 `R2`（`0x00017FB4..0x00017FFF`, 76 B RWX SRAM）1:1 镜像，与原厂 8 段 PEQ（Page 8 `0x800..0x83B`, 60 B）共处同一 Page 8（`0xFA` 上限内）：`+0x00..+0x01` `magic = 0x4550 ("PE" LE)` | `+0x02` `schema_ver = 1` | `+0x03` `flags = 0` | `+0x04..+0x49` `bands_ext[10]`（段 `8..17`，70 B）| `+0x4A` `reserved = 0` | `+0x4B` `crc8`。损坏/空闪存冷启回退 `0x10093088` 70 B 平直表且 **0 次 `cm_write`/`cm_sync`**。
- **关键零冲突 Cave 与锚点台账（25 洞 / 47 锚点；以 `firmware/baselines/manifest.json` 为机器可读唯一源）**：
  - 原有 15 洞：`R0/R1` (`0x0002BB90..0x0002BBFF`, 112 B RAM)、`C1` (`0x1000BE2C`, 468 B)、`C2` (`0x10019A14`, 492 B)、`C7` (`0x1001B038`, 456 B, `v2-debug`)、`C3` (`0x1001BA08`, 504 B, 位于 `lock_code_fota` 内)、`M1–M5`（`M1` `0x01C860..0x01C95B`、`M2` `0x01CA60..0x01CB23`、`M3` `0x01EE70..0x01EE7F`、`M4` `0x01EE80..0x01EFEB`、`M5` `0x0242E0..0x0243A5`）、`C4/C5` (`0x1001C960`/`0x1001CB28`, 376 B)、`C8` (`0x1004271C`, 484 B)、`C6` (`0x10065BF8`, 520 B)；
  - 既有 7 洞（`C9..C15`，全部实证 4 B 对齐全零无重叠）：`C10` (`0x01BC44..0x01BDFF`, VA `0x1001BC44..0x1001BDFF`, 444 B, `v2-debug` `ACM8625S` I2C 代理与护栏)、`C15` (`0x01C0B0..0x01C1FF`, VA `0x1001C0B0..0x1001C1FF`, 336 B, `v2-debug` UAC1 EP0 实时追踪与 P04/大端助手，位于 `lock_code_fota` 之外且 0 指令引用)、`C14` (`0x03EA98..0x03EBFF`, VA `0x1003EA98..0x1003EBFF`, 360 B, `v2-full`)、`C11` (`0x04194C..0x041AFF`, VA `0x1004194C..0x10041AFF`, 436 B, `v2-full`)、`C9` (`0x04422C..0x0443FF`, VA `0x1004422C..0x100443FF`, 468 B, `v2-full`)、`C13` (`0x063ABC..0x063BFF`, VA `0x10063ABC..0x10063BFF`, 324 B, `v2-full`)、`C12` (`0x064C5C..0x064DFF`, VA `0x10064C5C..0x10064DFF`, 420 B, `v2-full`)；
  - 新增 3 洞（`R2`/`C16`/`C17`，仅 `v2-full` / `v2-debug`，`v2-lite` 100% 全零）：`R2` (`0x0033B4..0x0033FF`, VA `0x00017FB4..0x00017FFF`, 76 B RWX SRAM `v2_peq_ext_t`)、`C16` (`0x02FCD8..0x02FDFF`, VA `0x1002FCD8..0x1002FDFF`, 296 B, 段址/段校验 + USB `HID 0x09` SET + Page 8 冷启/保存)、`C17` (`0x030098..0x0301F3`, VA `0x10030098..0x100301F3`, 348 B, BLE `F5 0x0A05/0x0A06` + `v2_peq_biquad_safe` 安全护栏)；公共短助手（`v2_set_eq_custom`/`v2_peq_r2_crc`、`v2_peq_chk_fq`、`v2_gaia_f31_op10_save`/`v2_hid09_get_hook`/`v2_peq_f5_err_tail`、`v2_peq_hid09_tail`、`v2_peq_sync_ret`、`v2_hid09_trigger_hook`）复用于既有 `v2-full` 洞位 `C2`/`C5`/`C6`/`C8`/`C11`/`C12` 尾部余量；
  - 新增 9 处 18 段 PEQ 锚点（总计 47 锚点）：`hid09_get_18band` (`0x01FE26`)、`hid09_set_18band` (`0x01FEE8`)、`hid09_trigger_18band` (`0x01FF5A`)、`peq_18band_s11_hi` (`0x026794`)、`peq_18band_s11_lo` (`0x0267AE`)、`peq_18band_biquad_safe` (`0x026918`)、`peq_18band_boot_load` (`0x027654`)、`gaia_f5_0a05_18band` (`0x027F88`)、`gaia_f5_0a06_18band` (`0x027FDC`)。
- **`v2-debug` `C15` UAC1 EP0 控制传输实时追踪（仅 `v2-debug`，`v2-lite`/`v2-full` 100% 零改动）`[实证:二进制/Unicorn]`**：
  - 挂钩 `0x1000DA08`（UAC1 Class-Interface EP0 GET，`lbu a0, 0x23(s0)`）与 `0x1000DCE4`（UAC1 Class-Interface EP0 SET_CUR，`lhu a5, 0x26(s0)`），经反汇编实证整个 EP0 分发函数 `0x1000D5FA..0x1000DD3A` 除入口 prologue 外零使用 `t0..t6`，故以 `jal t0` 跳入 `C15` 且仅使用 `t0..t5`，零栈消耗、100% 保护 `ra`/`sp`/`s0..s11`/`a0..a5`；
  - 入口先检 `v2_debug_armed`（`*(u8*)0x2BBF4`）：`0` 时直返且 **0 次环日志写入**；`1` 时按 `bRequest` (`0x23(s0)`) 与 `cs` (`0x25(s0)`) 确定性推入 5 B 环日志：`0xC1` (`SET_MUTE`: `0x01/cs=1`)、`0xC2` (`SET_VOL`: `0x01/cs=2`)、`0xC3` (`GET_CUR`: `0x81/cs∈{1,2}`)、`0xC4` (`GET_RANGE`: `0x82..0x84`)、`0xCE` (`OTHER`，其余请求)，由 `mm3a-protocol::DebugRingEvent` 与 `DebugView` 结构化解码展示。
- **`v2-debug` `C10` `ACM8625S` I2C 纵深防御护栏（`HID 0x3D sub 0x80/0x81`，受 `0x3E sub 0` 武装门控）`[实证:二进制/Unicorn]`**：
  - 未武装（`v2_debug_armed == 0`）静默拒绝、零 I2C 事务、零环日志；已武装仅允许 `0x58`（主右）/ `0x5C`（副左），写入成功推 `0xD1`、NACK 推 `0xDE`、护栏拦截推 `0xDF`；
  - 固件 `C10`（与主机 `debug_guard.rs` 双层同构）永久拦截：`reg == 0x00` 切页穿透、闭区间重叠写穿、`P04:0x8C..0xFF`、`P05..P09`（整页拦截保护分频 Biquad）、`P0A:0x00..0x77`、`P0C:0xD4..0xFF`、`P0D:0x00..0xFF`、`P0E:0x00..0x27`、`P01:0x02`、`P00:0xFC..0xFE`、`P00:0x0F/0x10 > 0xCF`；
  - `P04:0x20..0x2F` 强制整块 `reg == 0x20 && len == 16` 并逐 word 校验大端 Q9.23：`0 <= ch1_l, ch1_r <= 0x00B4CE08`（+3.00 dB）且 `ch2_l == -ch1_l`、`ch2_r == -ch1_r`；
  - `P04:0x7C..0x83` 强制整块 `reg == 0x7C && len == 8` 并逐 word 校验大端 Q9.23：`0 <= bal_ch1 <= 0x00800000`（0.00 dB）且 `bal_ch2 == bal_ch1`。
- **严格边界离线仿真门禁（`mm3a_unicorn_verify.py` Check 1..7）**：`v2-lite` / `v2-full` / `v2-debug` 全三档通过溢出/饱和、非法参数、短帧、未武装、跨区写保护、损坏 NVRAM、冷启 0 写盘、WS2812B VU 律动整数矩阵、`v2-debug` EP0 追踪、18 段 PEQ 真 Biquad 系数与 Page 8 持久（Check 7）、`sp`（16 B 对齐）与 `s0..s11` 不变量及双槽 1,674 块往返回归（含 `v2-lite` `R2`/`C16`/`C17`/`C7`/`C10`/`C15` 100% 全零隔离校验）。

---

## 八、16 项跨报告勘误总账（E-01..E-16）

|     编号 | 主题                      | 权威裁决（开发必须遵循）                                                                                                                     |
| -------: | ------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| **E-01** | `ACM_HP`/`LP`/`POST`      | 实为 **`DACM_*.DRC`**（HiFi4 单声道资源），`ACM8625S` 无 ASCII 字符串                                                                        |
| **E-02** | `PRE_GAIN` 存储单位       | **`1/60 dB`** 大端 `int16`（非 `1/10 dB`），读回容差 `≤ 0.03 dB`                                                                             |
| **E-03** | UAC1 FU2 补丁规模         | **13 B 原地补丁（0 Cave）**，函数 `0x1000C526`，模板 `0x1000EC9C`                                                                            |
| **E-04** | 手册 `"LHDC 990 kbps"`    | **印刷误标**，真实为 **Sony LDAC (`0x012D:0x00AA`)**                                                                                         |
| **E-05** | 手册 `"UAC 2.0"`          | **印刷误标**，真实为 **UAC 1.0 (`bcdADC = 0x0100`, 24-bit/96 kHz)**                                                                          |
| **E-06** | 原厂 `HID 0x23` 磨损      | **`0x01`/`0x04` 为 No-op，每次改值写 `0x23` 立即刷 SPI NOR Flash！**                                                                         |
| **E-07** | `moondrop-mm3a-tuner` Bug | 含 `preGainMax: +12`、DAC 枚举错位、`op/cmd` 未校验、静默吞错 4 处缺陷，禁照搬                                                               |
| **E-08** | `HID 0x2E` 禁用态读回     | 低字节为 **`0x44`**（`68`），非 `0x34`；`v2` 修复为 `00 00`                                                                                  |
| **E-09** | `HID 0x2C` 占位符         | 返回 **`"SKU001"`** / `"SN1234567890"`，不可区分多机                                                                                         |
| **E-10** | 官方误标 `MM3A-1.2.2.bin` | 实为高通 `"littlewhite"` (`1,701,412 B`)，必校 **`857,088 B + 0xC6A3A868`**                                                                  |
| **E-11** | `HID 0x05` 真实副作用     | **清空蓝牙配对表并立即关机**，非重置 PEQ                                                                                                     |
| **E-12** | `HID 0x2B` vs GAIA `F14`  | `F14` 为 3 B 持久化；USB `0x2B` 为 2 B RAM 且**极性反转**                                                                                    |
| **E-13** | APK vs BLE OTA Token      | SPP `4096 B`/`MD5[:4]` 与 BLE `512 B`/`SHA256[:4]` 不可跨端续传                                                                              |
| **E-14** | `XRES` `.eq`/`.drc` 作用  | `ACM8625S` 管分频与末级保护 DRC；HiFi4 执行 `XRES` 预设与用户 PEQ                                                                            |
| **E-15** | 有线 USB 刷机风险         | `XCOD` 单 Bank 原地覆写 + `lock_code_fota` 仅 2.5 KiB，**严格封锁！**                                                                        |
| **E-16** | `HID` 与 NVRAM 命名冲突   | `0x24` MasterVol / `0x25` LED / `0x26` 快照(`page=0/1`) / `0x29` Boot / `0x2A` 休眠超时 / `0x3B..0x3D` `v2.1` 扩展 / `0xC0..0xCF` `v2_cfg_t` |

---

## 九、仍待实机验证项 `[待实机验证]`

1. UAC1 FU2 在 macOS / Windows / Linux 真实枚举、16 档线性度与 `F10` 静音无爆音；
2. Module D 收到 `90 8B FF` 后故意立即断连能否 250 ms 干净冷启；
3. HiFi4 `V3D#` / `VORE` / `BATR` / `DELA` 内核存在性；
4. 蓝牙一拖二 (`BT_2ACL`) 与 LDAC 并发内存压力；
5. `ACM8625S` 播放中热写 `P04:0x7C..0x83` 平衡与单声道混音无爆音；
6. 开机提示音 `en_poweron.mp3` 与 NVRAM `0xEB` 读取时序（确认是否需 `XRES` 重定向静音包）；
7. `MX3-000` 背面测试点 Mask ROM 救砖引脚与波特率；
8. Android 官方 Link APK 实际 OTA 抓包确认传输通道。
