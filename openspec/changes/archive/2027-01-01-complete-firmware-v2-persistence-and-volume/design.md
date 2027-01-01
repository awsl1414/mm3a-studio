# Design

## Context

本设计落实 `proposal.md` 的规划边界，以 `docs/HARDWARE_PROTOCOL_SPEC.md`（含勘误 E-01..E-16）与 `firmware/baselines/manifest.json` 为唯一真相源，补全统一自定义固件 `v2-full` / `v2-debug` 在扩展持久化、开关持久/临时三分法、原子相对音量与静音翻转、`GAIA F31 op 0x0A..0x0F`、受控 `ACM8625S` 调试代理及严格边界离线仿真方面的架构契约。

当前仓库现状（已核查 `firmware/patches/src/`、`crates/mm3a-protocol/src/nvram.rs` 与 `manifest.json`）：
- `manifest.json` 现有 15 个洞位（`R0, R1, C1..C8, M1..M5`）与 32 处锚点，Page 0 `0xC0..0xCF` 为 `v2_cfg_t`，`0xD0..0xE1`（18 B）为 E-16 预留扩展区；
- `module_c_gaia_f31.S` 仅支持 `op 0x01..0x09`，`v2_apply_vol` 仅支持绝对档位与 `0/1` 静音；
- `v2_set_lr_reverse` / `v2_set_auto_sleep` / `v2_apply_sleep_tmo_buf` / `v2_apply_boot` 尚无 `persist=0` 纯 RAM 模式；
- `v2_hid_3d_acoustic_cal` 的单声道 `-3 dB` 下混尚未包裹 `stock_acm_mute` (`0x1001D92C`) / `stock_acm_unmute` (`0x1001D964`)，且 `left_trim_steps` / `right_trim_steps` 仅存易失 `R1`（`0x2BBF6/F8`），开机或 `acm_i2s_reinit` (`0x1001D6DA`) 后丢失；
- `v2_hid_3e_debug_agent`（`C7`）仅支持 `arm`/`ring`/`peek`，尚无受控 `ACM8625S` I2C 读/写代理。

## Goals / Non-Goals

**Goals:**
1. 建立固件单职责模块化汇编结构与主机端强类型策略注册表，消除裸布尔参数与跨层魔术数字复制；
2. 扩容 `C9` / `C10` 两个零冲突代码洞并定义 16 B `v2_cfg_ext`（Page 0 `0xD0..0xDF`）扩展 NVRAM 结构；
3. 落地「双模式（支持 `persist=0|1`）/ 强制仅临时 / 编辑临时+显式刷盘」三分法持久化矩阵；
4. 扩展 `HID 0x24` 与 `GAIA F31 op 0x04` 支持绝对音量、硬件原子相对步进（`0xFE`）与原子静音翻转（`0xFF`），全部零 Flash 磨损；
5. 定义覆盖溢出、非法参数、短帧、未武装、跨区写保护、损坏 NVRAM、冷启 0 写盘、`sp`/`s0..s11` 不变量与双槽 1,674 块往返的严格边界测试矩阵。

**Non-Goals:**
- 不引入 18–26 段非对称箱体 PEQ、夜间模式 3 段 MB-DRC、无静音 3 ms 热切声道混音器；
- 所有 Profile（含 `v2-debug`）永久严禁 `HID 0x3A` / `MSC 0xF0` 有线 USB 刷机（E-15）；
- 本变更不修改任何实现源码（`firmware/`、`crates/`、`apps/`、`packaging/`、`.rulesync/`），仅冻结设计、规格、任务与权威协议文档。

## Decisions

### Decision 1: 高可维护与可扩展架构分层

- **固件汇编按单一职责拆模块（实际模块落位）**：
  - `module_nvram_ext.S`：专门负责 `v2_cfg_ext`（`0xD0..0xDF`）加载、CRC-8/SMBUS 校验、默认值回退、按需落盘、统一音量引擎 `v2_apply_vol`（绝对/相对 `0xFE`/仅静音 `0xFF`）与 `v2_acm_reinit_with_bal`（开机及采样率切换后重应用平衡与 `*(u8*)0x2BBF5 != 0` 单声道矩阵）；
  - `module_b_shared.S` & `module_b_hid.S`：公共长度守卫 `v2_hid_chk_s2`（统一校验 `s2 >= 4 && s2 >= 4 + in[3]`）、公共持久化助手（`persist=0|1`）、`HID 0x26` 仅放行 `len==0` 或 `page ∈ {0, 1}` 及双模式 HID 命令分发；
  - `module_v21_ext.S`：VU 遥测、`HID 0x3C` 蓝牙控制（`0x021F02` 与一拖二同步清 `*(u16*)0x17E4E` LDAC bit 6、`en=0` 拒 `force>=2`）、`HID 0x3D sub 1/2` 平衡与单声道（包裹 `stock_acm_mute`/`stock_acm_unmute`）；
  - `module_c_gaia_f31.S` & `module_c_guard_v2.S`：统一 `GAIA F31 op 0x01..0x0F` 处理（`op 0x0E` 经 `v2_gaia_f31_send_then_mp` 先发回复再调 `0x1005E66C`）与背景态 Guard v2（入站 `<= 12 B`、拒 `F5 op==0`、非 BT 背景态拒 `F31 op 0x0C..0x0E`）；
  - `module_debug.S`：仅在 `V2_ENABLE_DEBUG` 编译链接，`C7`（`HID 0x3E` 武装/环日志/RAM peek）、`C10`（`HID 0x3D sub 0x80/0x81` `ACM8625S` I2C 代理及纵深护栏）与 `C15`（UAC1 EP0 GET `0x1000DA08`/SET `0x1000DCE4` 武装实时追踪入环日志 + P04/大端调试助手），确保 `v2-lite`/`v2-full` 的 `C7`/`C10`/`C15` 100% 全零隔离；
  - 单一真相源：所有 22 个洞位、NVRAM 偏移、38 处 Hook 锚点与禁令唯一归口 `firmware/baselines/manifest.json`，并经 `manifest_loader.py` 与 `mm3a-fot` 编译期嵌入校验同步。
- **主机侧强类型枚举与单一策略注册表**：
  - 在 `mm3a-protocol` 唯一定义 `PersistenceMode`（`Temporary` / `Persistent`）、`MuteAction`（`Unmute` / `Mute` / `Toggle` / `Unchanged`）、`VolumeCommand`（`Absolute { level, mute, persistence }` / `RelativeStep { delta, unmute_on_up }` / `MuteOnly(MuteAction)`）与 `V2NvramExtConfig`；
  - 定义 `SwitchPersistencePolicy`（`DualMode { default_mode }` / `TemporaryOnly` / `PersistentOnly`）与轨道感知函数 `switch_persistence_policy_for_track(feature, track)`，由 `mm3a-core`、`mm3a-daemon`、`mm3a-cli` 与 `apps/studio` 统一消费（如 `v2-lite` 如实透出 `LrReverse` 为 `PersistentOnly`），严禁跨层复制硬编码布尔默认值或平行策略表。
- **向前兼容扩展槽**：
  - `v2_cfg_t`（`magic = 0x3256`、`schema_ver = 1`、`reserved[4]`、`crc8`）与 `v2_cfg_ext`（`magic = 0x4532`、`schema_ver = 1`、`reserved[7]`、`crc8`）均遵循「未知高版本 `schema_ver` 或 CRC 失败时 fail-closed 回退默认值、不写盘覆盖」原则。
- **备选方案权衡**：若将新字段直接塞入 `v2_cfg_t.reserved[4]`，虽省去一个 NVRAM 键，但 4 B 不足以容纳 `left_trim_steps(2B) + right_trim_steps(2B) + ext_flags(1B)`；独立 `v2_cfg_ext` 保持 `v2_cfg_t` 100% 向后兼容并预留 7 B 未来槽位。

### Decision 2: 代码洞扩容（`C9..C15`，15 → 22 洞）与锚点补登（32 → 38 处）

基于本地官方 `MM3A-1.2.5.fot` / `XCOD.bin` 实证全零 4 B 对齐区间并经 `build_patch.py` 与 `mm3a-fot` 强验无重叠：

| ID | `XCOD` 偏移 | 运行时 VA | 大小 | 归属 | 区域约束 | 职责 |
|---|---|---|---:|---|---|---|
| **`C10`** | `0x01BC44..0x01BDFF` | `0x1001BC44..0x1001BDFF` | `444 B` | `v2-debug` | `xip_text`（`lock_code_fota` 之外） | 受控 `ACM8625S` I2C 代理（`HID 0x3D sub 0x80/0x81`）与护栏 |
| **`C15`** | `0x01C0B0..0x01C1FF` | `0x1001C0B0..0x1001C1FF` | `336 B` | `v2-debug` | `xip_text`（`lock_code_fota` 之外，0 引用） | UAC1 EP0 控制传输武装追踪入环日志（`0xC1..0xC4/0xCE`）与 P04/大端调试助手 |
| **`C14`** | `0x03EA98..0x03EBFF` | `0x1003EA98..0x1003EBFF` | `360 B` | `v2-full` | `xip_text` | BT 挂钩、平衡/单声道与短拷贝写入器（`v2-debug` 复用余量承载 `v2_dbg_ring_push`） |
| **`C11`** | `0x04194C..0x041AFF` | `0x1004194C..0x10041AFF` | `436 B` | `v2-full` | `xip_text` | `v2_cfg_ext` 读写、`v2_acm_be32` 与 `acm_i2s_reinit` 平衡/单声道重应用 |
| **`C9`** | `0x04422C..0x0443FF` | `0x1004422C..0x100443FF` | `468 B` | `v2-full` | `xip_text` | `BLE GAIA F31 op 0x0A..0x0F` 处理与分派 |
| **`C13`** | `0x063ABC..0x063BFF` | `0x10063ABC..0x10063BFF` | `324 B` | `v2-full` | `xip_text` | 状态快照与 `F31`/HID 共享读助手（含 LED `mode=0/1/2` 解码） |
| **`C12`** | `0x064C5C..0x064DFF` | `0x10064C5C..0x10064DFF` | `420 B` | `v2-full` | `xip_text` | 统一音量引擎 `v2_apply_vol`、`v2_boot_src_override` 与 `v2_led_vu_scale` |

- **新增 6 处锚点（总计 38 锚点）**：`ep0_uac_get_trace`（`0x00DA08`, `03453402`, 仅 `v2-debug`）、`ep0_uac_set_trace`（`0x00DCE4`, `83576402`, 仅 `v2-debug`）、`bt_cfg_multipoint_override`（`0x021F02`, `230af7e4`）、`bt_cfg_post_stack_init`（`0x021F52`, `efc04343`）、`sr_acm_i2s_reinit`（`0x0237C0`, `ef90bff1`）、`boot_acm_i2s_reinit`（`0x024E82`, `ef809f85`）。
- **防变砖边界**：`C10`/`C15` 严禁进入 `lock_code_fota` 区间；`v2-lite`/`v2-full` 零链接任何 `v2-debug` 代码且 `C7`/`C10`/`C15` 100% 全零；全部洞位严禁承载 `HID 0x3A` / `MSC 0xF0`（E-15）；`boot_loader.bin`、`boot_header.bin`、`INFO (0x100..0x23C)` 与默认模式 `XRES.bin` 保持字节级零改动。

### Decision 3: 扩展 NVRAM 记录 `v2_cfg_ext`（Page 0 `0xD0..0xDF`，16 B）

位于 E-16 预留区 `0xD0..0xE1`（18 B，余留 `0xE0..0xE1` 2 B）：

| 偏移 | 长度 | 类型 | 字段 | 默认值 / 合法范围 |
|---|---:|---|---|---|
| `+0x00..+0x01` | 2 B | `u16 LE` | `magic` | `0x4532`（ASCII `"2E"` LE，字节 `32 45`） |
| `+0x02` | 1 B | `u8` | `schema_ver` | `1`（非 `1` 回退默认值，不覆写 Flash） |
| `+0x03` | 1 B | `u8` bitfield | `ext_flags` | `bit0 = multipoint_labs_en`，`bit1 = bt_game_mode_en`，`bit2..7 = 0` |
| `+0x04..+0x05` | 2 B | `u16 LE` | `left_trim_steps` | `0..=480`（步进 `0.05 dB` 纯衰减，上限 `24.00 dB`） |
| `+0x06..+0x07` | 2 B | `u16 LE` | `right_trim_steps` | `0..=480`（步进 `0.05 dB` 纯衰减，上限 `24.00 dB`） |
| `+0x08..+0x0E` | 7 B | `u8[7]` | `reserved` | 恒为 `0`（向前兼容扩展槽） |
| `+0x0F` | 1 B | `u8` | `crc8` | CRC-8/SMBUS（`poly 0x07`, `init 0x00`），覆盖 `0x00..0x0E` |

- **RAM 镜像约束**：既有 `R1`（`0x0002BBE0..0x0002BBFF`，32 B）中 `0x2BBE0..0x2BBEF` 为 `v2_cfg_t` 镜像，**`0x2BBF1` 已分配给 `v2_ext_flags` 运行态镜像**（`bit0=multipoint`, `bit1=bt_game`），`0x2BBF5` 为单声道下混运行态标志，`0x2BBF6/F8` 为 `left/right_trim_steps`。`v2_cfg_ext` 持久化读写使用栈上 16 B 缓冲经 `stock_cm_read`/`stock_cm_write` 同步，严禁占用活跃 RAM `0x00000..0x0AF8F` 或偏移 `R1` 地址。
- **回滚兼容性**：刷回原厂 `1.2.5` 时，原厂固件不读取 `0xD0..0xDF`，零副作用且不会触发异常。

### Decision 4: 开关「持久化 vs 临时」三分法策略矩阵

| 分类 | 开关项 | USB HID `0x4B` 载荷 | BLE GAIA 载荷（RX 恒 `<= 20 B`） | 默认策略 | NVRAM 归属与特殊安全约束 |
|---|---|---|---|---|---|
| **双模式** | L/R 声道互换 | `0x30 [rev, persist?]` | `F30 0x3C02 [rev]` | `v2-full+` 默认持久 (`1`)；`v2-lite` 恒持久 (`PersistentOnly`) | `v2_cfg_t.flags bit0`；仍恒调 `0x1001D6DA` |
| **双模式** | 动态自动休眠与超时 | `0x39 [en, persist?]`<br>`0x2A [lo, hi, persist?]` | `F31 op 0x02`（5/6/7/8 B：`[en]`/`[en,p]`/`[en,lo,hi]`/`[en,lo,hi,p]`） | 默认持久 (`1`) | `v2_cfg_t.flags bit1` + `sleep_timeout_sec`（`0` 或 `60..=65534`）；合并单次 `cm_sync` |
| **双模式** | WS2812B 调光、24-bit RGB 与 VU 律动 | `0x25 [mode 0..2, bri, R?, G?, B?, persist?]` | `F31 op 0x06 [mode 0..2, bri, R?, G?, B?, persist?]` | 显式 `persist`（省略默认 `1`） | `v2_cfg_t.flags bit2(0x04)/bit6(0x40)` 互斥（拒 `0x44`）+ `led_brightness` + `custom_rgb`；`mode=2` 纯整数 VU 调制，`bri=0` 恒 `(0,0,0)` |
| **双模式** | 0.05 dB L/R 平衡 | `0x3D sub 1 [0x01, l_lo, l_hi, r_lo, r_hi, persist?]` | `F31 op 0x0F [0x01, l_lo, l_hi, r_lo, r_hi, persist?]` | 固件省略默认 `0`（RAM）；主机策略默认显式发 `1`（持久） | `v2_cfg_ext.left/right_trim_steps`；开机及采样率切换（`v2_acm_reinit_with_bal`）自动重应用 |
| **双模式** | 蓝牙低延迟游戏模式 | `0x3C sub 1 [0x01, en, persist?]` | `F31 op 0x0B [en, persist?]` | **默认临时 (`0`)** | `v2_cfg_ext.ext_flags bit1`；调 `0x1005E2D4/DE/92` |
| **双模式** | 蓝牙一拖二 Labs | `0x3C sub 4 [0x04, en, force_disable_ldac, persist?]` | `F31 op 0x0E [en, force_disable_ldac, persist?]` | 默认持久 (`1`) | `v2_cfg_ext.ext_flags bit0`；`en=1` 必强要求 `force=1`（`en=0` 亦拒 `force>=2`），同步清 `SYS+0x4F=0`、清 `*(u16*)0x17E4E` LDAC bit 6 并写 NVRAM `0xF7`；`F31 op 0x0E` 先回包 `[mp_en, ldac_forced_off]` 再调 `0x1005E66C`（`HID 0x3C sub 4` 回 `[04, mp_en, ldac_en]`） |
| **双模式** | 开机配置与提示音静音 | `0x29 [boot_src, mask?, val?, persist?]`（+ `0x2B`） | `F31 op 0x09 [boot_src, mask?, val?, persist?]`（+ `F14`） | 默认持久 (`1`) | `v2_cfg_t.boot_default_source` + `flags` |
| **编辑临时 + 显式刷盘** | EQ 预设 / 8 段 PEQ / `PRE_GAIN` | `0x0F` / `0x09` / `0x23`；显式 `0x01`/`0x04` 刷盘 | `F5 0x0A03/0x0A06` | 编辑期纯 RAM | `msg 0x794` 门控仅在 `0x01`/`0x04` 提交时写 `0x800` + `0xF3`；`PRE_GAIN` 钳位 `[-128.0, 0.0]` dB |
| **强制仅临时** | 一键单声道 `-3 dB` 下混 | `0x3D sub 2 [0x02, en]` | `F31 op 0x0F [0x02, en]` | 强制临时（禁持久） | 写 `P04:0x20..0x2F` MUST 包裹 `stock_acm_mute` (`0x1001D92C`) / `stock_acm_unmute` (`0x1001D964`)；采样率切换后经 `v2_acm_reinit_with_bal` 重应用；重启恒归 `0` |
| **强制仅临时** | 倒计时关机定时器 | `0x2E [en, mins]` | — | 强制临时（禁持久） | 修复 E-08 禁用态读回 `00 00`；独立纯 RAM 命令不借道 `AutoSleep`；重启恒归 `0` |
| **强制仅临时** | 硬件静音态 (`muted`) | `0x24`（绝对/相对/仅静音） | `F31 op 0x04` | 强制临时（禁持久） | 任意路径绝不写 NVRAM；重启恒归 `0` |
| **强制仅临时** | `v2-debug` 武装态 (`v2_debug_armed`) | `0x3E sub 0 [0x00, arm]` | — | 强制临时（禁持久） | 开机恒为 `0`，未武装时拒绝 `C7`/`C10` 全部诊断与 `0x3D sub 0x80/0x81` I2C 操作 |

- **`GAIA F31 op 0x0A..0x0F` 与 Guard v2 精确边界**（全部入站 BLE RX 为 `4 + payload <= 10 B <= 12 B <= 20 B`）：
  - `op 0x0A`：只读 VU / 采样率 / BT 遥测（RX `4 B`，TX **`4 + 14 = 18 B <= 20 B`**）；
  - `op 0x0B`：蓝牙低延迟游戏模式（`len=0` GET；`len=1..2` SET `[en, persist?]`，RX `<= 6 B`）；
  - `op 0x0C`：远程进配对（`[0x01]`，RX `5 B`，调 `0x1002F5B0(0x0C)`；**非稳定 BT 背景态由 Guard v2 拒收并返回 ATT `0x08`**）；
  - `op 0x0D`：不关机清 PDL（`[0x01]`，RX `5 B`，调 `0x1005E1CC()`；**非稳定 BT 背景态由 Guard v2 拒收并返回 ATT `0x08`**）；
  - `op 0x0E`：蓝牙一拖二 Labs（`len=0` GET；`len=2..3` SET `[en, force_disable_ldac, persist?]`，RX `<= 7 B`；回 `[mp_en, ldac_forced_off]` 且先发回复再调 `0x1005E66C`；**非稳定 BT 背景态由 Guard v2 拒收并返回 ATT `0x08`**）；
  - `op 0x0F`：声学校准（`len=1` GET `[sub]`；`sub=1` SET 平衡 RX `9..10 B`；`sub=2` SET 单声道 RX `6 B`）；
  - Guard v2 非稳定 BT 背景态同时拒绝 `F5 op == 0`（仅放行 `op ∈ 1..=6`）并拦截 `> 12 B` PDU。
- **Flash 磨损评估**：所有 `persist=0`、强制仅临时项、编辑期 EQ/`PRE_GAIN` 以及音量/静音操作实现 `cm_write == 0, cm_sync == 0`；双模式 `persist=1` 仅单次调用 `cm_write` + `cm_sync`（如 `F31 op 0x02` 同时修改使能与超时仅合并为 1 次 `cm_sync`）；一拖二开启时联动关闭 LDAC 写 `0xF7` 与 `v2_cfg_ext` 为受控低频设置操作。

### Decision 5: 绝对音量 + 硬件原子相对步进 + 原子静音翻转

`HID 0x24` 与 `GAIA F31 op 0x04` 共用 `module_nvram_ext.S::v2_apply_vol`：
- **绝对模式**：
  - `[vol: 0..=16]`（`LEN=1`）
  - `[vol: 0..=16, mute: 0|1|2|0xFF]`（`LEN=2`；`0`=取消静音、`1`=静音、`2`=翻转静音、`0xFF`=保持当前静音态）
  - `[vol: 0..=16, mute: 0|1|2|0xFF, persist: 0|1]`（`LEN=3`；`persist > 1` 拒绝；`persist = 1` 写 1 B `MASTER_VOL_LO` 至**原厂 NVRAM Page 0 `0x04`** 并刷盘；`muted` 恒强制临时绝不写入 NVRAM。注：`stock_bsp_set_volume` 会写脏内存缓存 Key `0x04`，`persist = 0` 不即时 `cm_sync`，但后续任意 `persist = 1` 刷盘时会一并落盘）
- **相对模式**：
  - `[0xFE, delta: i8 (-16..=+16), unmute_on_up?: 0|1]`（`LEN=2..3`，主机恒发 `LEN=3`）
  - 固件原子执行 `next_vol = clamp(cur_vol + delta, 0, 16)`；当 `delta > 0 && unmute_on_up != 0` 且当前静音时自动取消静音；`delta < -16 || delta > 16 || unmute_on_up >= 2` 立即拒绝且零副作用；零即时 Flash 刷盘。
- **仅静音模式**：
  - `[0xFF, mute: 0|1|2]`（严格 `LEN == 2`；`0`=取消静音、`1`=静音、`2`=原子静音翻转；`mute >= 3` 含 `0xFF` 均拒绝；主机 `VolumeCommand::MuteOnly(MuteAction::Unchanged)` 在编码前即拒绝；零即时 Flash 刷盘）。
- **主机侧相对 `PRE_GAIN` dB 微调**：
  - 在 `v2` 轨道（`msg 0x794` 已门控为零磨损）上，`mm3a-core` 提供 `PRE_GAIN` 相对步进接口（钳位 `[-128.0, 0.0]` dB，按 `1/60 dB` 编码且容差 `<= 0.03 dB`）；
  - 在原厂 `1.2.5` 轨道上严格封锁，立即返回 `FLASH_PROTECTION_BLOCKED`（ADR-002 / E-06）。

### Decision 6: `v2-debug` `C10` 受控 `ACM8625S` I2C 代理与纵深护栏（`HID 0x3D sub 0x80/0x81`）

- 路由位于 **`HID 0x3D sub 0x80`（读）/ `sub 0x81`（写）**，受 `HID 0x3E sub 0` 武装态（`v2_debug_armed`）门控；开机默认 `v2_debug_armed == 0`，未武装时静默拒绝全部 `C7` 与 `C10` 请求且零 I2C 事务、零环日志；
- 仅允许访问已证实的双功放 8 位写地址 `0x58`（主右箱）与 `0x5C`（副左箱）；
- 固件 `C10` 与主机 `debug_guard.rs` 实施双层同构纵深护栏：永久封锁 `reg == 0x00` 单包切页绕过、闭区间重叠写穿、`P04:0x8C..0xFF`、`P05..P09`（整页拦截保护分频 Biquad）、`P0A:0x00..0x77`、`P0C:0xD4..0xFF`、`P0D:0x00..0xFF`、`P0E:0x00..0x27`、`P01:0x02`、`P00:0xFC..0xFE`、`P00:0x0F/0x10 > 0xCF`；对 `P04:0x20..0x2F` 强制 16 B Q9.23 原子写（`0 <= ch1 <= 0x00B4CE08` 且 `ch2 == -ch1`）；对 `P04:0x7C..0x83` 强制 8 B Q9.23 原子写（`0 <= bal_ch1 <= 0x00800000` 且 `bal_ch2 == bal_ch1`）；
- 写入成功向 5 B 环形日志推 `0xD1`、I2C NACK 推 `0xDE`、护栏拦截推 `0xDF`；主机写后必读 `HID 0x3E sub 1` 核验事件码，且多区 `debug_ram_snapshot` 必须先读 `RingLog` 再执行 `sub 2` peek 防 `0xE2` 冲刷。
- **`C15` UAC1 EP0 实时追踪（仅 `v2-debug`）**：在 `0x1000DA08`（EP0 GET）与 `0x1000DCE4`（EP0 SET_CUR）以 `jal t0` 跳入 `C15`（经实证 `0x1000D5FA..0x1000DD3A` 零使用 `t0..t6`），`v2_debug_armed == 0` 零写环日志直返；`v2_debug_armed == 1` 按 `bRequest (0x23(s0))` 与 `cs (0x25(s0))` 确定性入环 `0xC1` (`SET_MUTE`)、`0xC2` (`SET_VOL`)、`0xC3` (`GET_CUR`)、`0xC4` (`GET_RANGE`)、`0xCE` (`OTHER`)，由 `mm3a-protocol::DebugRingEvent` 与 `DebugView` 结构化解码展示。

### Decision 7: 严格固件边界测试矩阵规范（Unicorn 离线门禁）

`firmware/tools/mm3a_unicorn_verify.py` 扩展并强制验收以下 9 类边界场景（W2/W4 实现）：

| 边界维度 | 必测用例 | 期望结果 |
|---|---|---|
| **溢出/饱和** | `cur=0, delta=-1`、`cur=16, delta=+1`、`cur=15, delta=+16`、`delta=-16/+16`；`trim_steps=480/481`；`sleep_timeout_sec=0,59,60,65534,65535`；`PRE_GAIN +0.1/-128.1 dB` | 音量严格饱和至 `0..=16`；超界 `trim`/`timeout`/`PRE_GAIN` 被拒绝或安全钳位 |
| **非法参数** | `vol=17`、`mute=3`、`persist=2`、`delta=-17/+17/-128/+127`、`unmute_on_up=2`、未知 `sub_op` / `op 0x10`、一拖二 `en=1 && force_disable_ldac=0`、`HID 0x3A` / `MSC 0xF0` | 全部拒绝，状态保持不变，`cm_write == 0` |
| **短帧** | `LEN=0`、相对模式 `LEN=1/2`、仅静音 `LEN=1`、平衡 `LEN<5`、一拖二 `LEN<3`、GAIA `F31 LEN<4` 或 `>20 B` | 全部拒绝且不越界读缓冲区 |
| **未武装** | `v2-debug` `v2_debug_armed == 0` 时调用 `C7` 环形日志/peek 与 `C10` `ACM8625S` 读/写代理；模拟冷启后检查武装态 | 全部拒绝，零 I2C 事务，冷启后 `v2_debug_armed == 0` |
| **跨区写保护** | `C10` 写非 `0x58`/`0x5C` 或非白名单分频/反相寄存器；`C7` peek 读白名单外 RAM/MMIO；核对不可变分区 | 代理全部拒绝；`boot_loader`/`boot_header`/`INFO`/`XRES` SHA-256 零改动 |
| **损坏 NVRAM** | `v2_cfg_t` 与 `v2_cfg_ext` 魔数错误、`schema_ver!=1`、CRC-8 单比特翻转、全 `0xFF`、`trim_steps>480` | fail-closed 回退安全默认值，零异常零覆写 Flash |
| **冷启 0 写盘** | 冷启加载（有效/损坏 NVRAM）；全部 `persist=0` 与强制仅临时操作；相对音量/静音翻转 | `cm_write == 0` 且 `cm_sync == 0` |
| **调用栈与寄存器不变量** | 所有新增/修改入口与跨洞调用返回前后断言 `sp`、`sp % 16 == 0` 与 `s0..s11` | `sp` 严格相等、16 B 对齐，`s0..s11` 逐寄存器恢复 |
| **双槽 1,674 块往返** | `stock 1.2.5 → v2-full → stock 1.2.5` 与 `v2-debug` 完整 1,674 × 512 B 往返 | Boot Slot `0 ↔ 1` 干净切换，`INFO` `0x152..0x157` (6 B) 与 `0x227..0x23C` (22 B) 逐字节无损 |

## Risks / Trade-offs

- **[Risk] `C9`/`C10` 全零洞位尚未在当前干净 worktree 的实盘 `1.2.5/XCOD.bin` 上二次复检** → Mitigation: 在 `tasks.md` 中强制要求 W2 首步对本地官方 `MM3A-1.2.5.fot` 执行洞位全零、4 B 对齐与无重叠静态校验，未通过则阻断构建。
- **[Risk] `ACM8625S` `stock_acm_mute`/`stock_acm_unmute` 与 `v2_cfg_ext` 重应用顺序错误引发爆音或丢失平衡** → Mitigation: 规定单声道下混严格 `mute -> write P04:0x20..0x2F -> unmute`，平衡重应用挂接在冷启与 `acm_i2s_reinit` 结尾且先断言 `0..=480` 衰减上限；通过 Unicorn 仿真核验调用序与寄存器值，并保留真机无爆音实测关口。
- **[Risk] `HID 0x24` / `GAIA F31 op 0x04` 传入 `persist=1` 可能造成主机端误以为音量已持久** → Mitigation: 显式规定 `schema_ver=1` 期间 `muted` 恒仅临时、`persist=1` 在无音量槽位前必须显式拒绝而非静默忽略。
- **[Risk] `v2-full` / `v2-debug` 洞位余量紧张导致代码膨胀越界** → Mitigation: 强制单职责公共助手（`v2_nvram_persist`、`v2_volume_engine`）与表驱动 `F31` 分发，并由 `build_patch.py` 与链接脚本严格按字节边界拦截溢出。
