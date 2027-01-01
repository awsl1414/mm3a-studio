# 12 — BT8961B 切模式杂音（Pop/Click）软静音抑制、静音跳过空等与 BLE `F23 SET USB` 固件级保活取证与实现报告

> **取证与验证基线**：官方 `MM3A-1.2.5.fot`（`857,088 B`，SHA-256 `e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e`，解密 `XCOD.bin` `622,080 B`，XIP 基址 `0x10000000`），并与 `1.2.3`/`1.2.4` 三版本全零洞位与 Unicorn RV32IMC `Case U-09`（T-01..T-09）交叉实证。
> **证据分级**：文中指令地址、寄存器偏移、机器码与事件时序均经实机基线反汇编与 Unicorn RV32IMC 仿真双重证实 **[实证]**。

---

## 一、背景与五大杂音叠加根因 [实证]

对 `MM3A-1.2.5.fot` 全量 `XCOD` 扫描 `stock_acm_mute`（`0x1001D92C`）、`stock_acm_unmute`（`0x1001D964`）、`acm_init_all`（`0x1001D99C`）、`stock_acm_i2s_reinit`（`0x1001D6DA`）、`i2s_exit`（`0x10023DF4`，经 thunk `0x1001D73C`）与 `hw_spk_mute`/`hw_spk_unmute`（`0x100246E0`/`0x10024716`）交叉引用后，确认原厂输入模式切换杂音来自 **5 重叠加硬件/固件时序缺陷**：

1. **`mp3_res_play`（`0x1002364E`）+ `stock_acm_i2s_reinit`（`0x1001D6DA`）单次切模触发 3 次未静音 `I2S` 硬杀/重配且顺序颠倒**：
   - `0x1002366A` 与 `0x100237BC` 两次调 `i2s_exit`（`0x1001D73C → 0x10023DF4`），在双片 `ACM8625S` 仍处 `P00:04 = 0x03 (Play)` 时直接将 I2S GPIO 置高阻并写 `I2SCON0(0x500) = 0`，从机 PLL 失锁毛刺直入 Class-D 功放；
   - `0x1001D6DA`（`stock_acm_i2s_reinit`）先执行 `acm_init_all(16)`（在 `0x1001DA88` 已解除静音），**然后**才写 `0x1420C`（含 Bluetrum 自定义位清指令 `0x1001D6E8: 0xde07b7b3`，清 `bits[14:0]` 并保留 `bit 15`，再 `ori 0x2D8`）、调 `i2s_cfg_init`（`0x10023ECA`）与 `audio_i2s_reset`（`0x100270EC`）。
2. **0 ms 软静音直接硬切 `Hi-Z`/复位 + 4 张 1,845 对初始化表末提前写 `P00:04 = 0x03`**：
   - `acm_init_all` 在 `0x1001D9EC` 直接写 `0x0E`（`MUTE_L|MUTE_R|Hi-Z`）且 0 ms 等待即写 `P00:04=0x00` 与 `FC=86, FD=25, FE=15` 硬复位；
   - 4 张 1,845 对初始化表（`96k_L` `0x08ECCC`、`48k_L` `0x08FB38`、`96k_R` `0x0909A4`、`48k_R` `0x091810`）末对均为 `04:03`（值字节位于 `0x08FB35`/`0x0909A1`/`0x09180D`/`0x092679`），导致首片写完瞬间即提前进入 `Play`，早于第二片初始化、`acm_set_volume(16)` 与 `i2s_cfg_init`。
3. **4 路模式退出/进入各自缺少 `ACM8625S` 保护窗**：
   - **AUX (`MODE 7`)**：`0x1001E5FA`（`stock_aux_adc_enable` `0x10020E74`）开启模拟 `LINEIN` ADC 后 0 ms 即出声，模拟偏置/VCM 隔直电容充电产生明显低频 DC Thump；退出 `0x1001E606` 未静音功放；
   - **SPDIF (`MODE 8/9`)**：`0x1001FAA8`（`stock_spdif_rx_enable` `0x100345A2`）在 RX PLL 尚未锁定时即出声，退出 `0x1001FAC6` 未静音功放；
   - **USB (`MODE 6` / `19→6`)**：退出 `0x1001FCCC` 先停 UAC（`0x10089910`）并复位 I2S 直到末尾才静音 ROM DAC；进入 `0x1001FCA8` 复位 I2S 且 `MODE 19→6` 跳过 `mp3_res_play`；
   - **BT (`MODE 4`)**：退出 `0x1001EC50`（`dac_dvol(0)`）与挂起 A2DP 前未静音 `ACM8625S`。
4. **物理模式键 `0x1001E326` 冗余重刷**：常态（`*(u8*)0x4E55A != 0`）仍无条件调一次 ~300 ms `acm_init_all(16)`，叠加二次爆音。
5. **`func_run_pre`（`0x1001E460`）强清用户静音位**：`0x1001E460` 无条件调用 `clear_mute_flag`（`0x1002474A`）清除 `0x4E575 bit 1`；而 `hw_spk_unmute`（`0x10024716`）只解 ROM DAC、不碰 `ACM8625S`，若仅在静音态保持 `ACM8625S` 静音而不同步 `hw_spk_unmute` 则会导致解静音后无声。

---

## 二、纯 BLE 快速切源卡死 USB 的两项固件侧根因与加固 [实证]

1. **BLE `F23 SET USB` 易失 RAM 自动保活**：
   - `v2-full` / `v2-debug` 中 `is_background` 对 `MODE 7/8/9` 无条件保活，但对 USB `MODE 6/19` 依赖 RAM `0x0002BBE3 bit 5`（`V2_FLAG_USB_KEEPALIVE`）。若主机侧遗漏前置 `F31 op 0x09` 或第三方客户端直接经 BLE 发 `F23 SET USB`，旧版固件会在切入 `MODE 19` 时调用 `bt_off()` 物理关闭蓝牙射频；
   - 固件在 `mm3a_switch_gaia.S` `.Lf23_commit`（`#ifdef V2_ENABLE_FULL`）跳转至 `C19` `v2_f23_ble_usb_keepalive`：当且仅当 **`s2 == 1`（BLE 传输）且 `*(u8*)(s0 + 4) == 1`（目标输入源为 USB）** 时，原子置位易失 RAM **`0x0002BBE3 |= 0x20`**（**0 次 Flash 写入**，Classic SPP `s2 == 0` 与非 USB 目标绝不修改），使“纯 BLE 切 USB 绝不触发 `bt_off()`”成为固件级硬不变量。
2. **`PROMPT_MUTE == 1` 跳过 `mp3_res_play` 无效播放循环（压缩 `300 ms–1.2 s` 切模黑洞）**：
   - 反汇编 `mp3_res_play`（`0x1002364E..0x100237D0`）实证：原厂在 `0x100236DE`（`lbu a5, 0x60(s0)`，即 `*(u8*)0x4E54C` `PROMPT_MUTE`）为 `1` 时仅把提示音音量置 `0`，依然完整运行 `0x100236EA..0x10023776` 的 MP3 解码与同步等待循环（期间 0 次 `stock_app_pump`）；
   - **栈帧与寄存器活性严格证伪（关键安全修正）**：若从 `0x100236DE` 直接跳往 `0x100237A2` 会漏掉 `0x1002377A..0x100237A0`（恢复 `s1` 用户静音位、`s5` `0x1001E802` 与 `s4` `dac_dvol`，否则 `dac_dvol` 卡死为 `0` 导致永久无声！）。正确跳点为 **`0x1002377A`**（`stock_mp3_play_restore`）：`0x100236DE` 钩子 `v2_mp3_mute_skip` 在 `PROMPT_MUTE != 0` 时直跳 `0x1002377A`，完整执行 `sys_cb.mute`/`s5`/`s4`/`stock_eq_apply`/`i2s_exit`/`v2_acm_reinit_with_bal` 与 `0x142B8/0x142B9` 清零及全量栈帧恢复，零泄漏且经 Unicorn `T-08` `sp`/`s0..s11` 100% 证实。

---

## 三、新增纯净洞位 `C18` / `C19`、易失状态字节与全部 19 处锚点

### 3.1 新增 XIP 代码洞（跨 `1.2.3`/`1.2.4`/`1.2.5` 全零、0 引用、4 B 对齐、位于 `lock_code_fota` 之外）

|  洞位 ID  |      XCOD 偏移       |        运行时 VA         |  容量   |       `v2-lite` 占用       | `v2-full` / `v2-debug` 占用 | 职责                                                                                                                                        |
| :-------: | :------------------: | :----------------------: | :-----: | :------------------------: | :-------------------------: | :------------------------------------------------------------------------------------------------------------------------------------------ |
| **`C18`** | `0x01A6C4..0x01A7FF` | `0x1001A6C4..0x1001A7FF` | `316 B` | `272 / 316 B`（余 `44 B`） | `272 / 316 B`（余 `44 B`）  | 软静音斜坡幂等状态机、`v2_acm_i2s_reinit_safe`、`v2_i2s_exit_safe`、`v2_btn_mode_acm_guard`、`v2_pop_run_pre_hook`、`v2_hw_unmute_sync_acm` |
| **`C19`** | `0x02F628..0x02F6FF` | `0x1002F628..0x1002F6FF` | `216 B` | `128 / 216 B`（余 `88 B`） | `162 / 216 B`（余 `54 B`）  | 4 路模式 Exit/Enter 稳态包装、`v2_mp3_mute_skip`、`v2_f23_ble_usb_keepalive`（`v2-full+`）                                                  |

- **易失状态字节**：`0x0002BBDF`（`R0` 末尾保留 1 B，`.fot` 内保持全零、冷启自动清零，与 `v2-lite`/`v2-full`/`v2-debug` 零冲突，0 污染 `0x4E575` 与 `0x6200C`）：
  - `bit 0` (`0x01`, `POP_DEFER_UNMUTE`)：`v2_acm_i2s_reinit_safe` 栈帧内部置位，返回前无条件清零；
  - `bit 1` (`0x02`, `POP_ACM_MUTED`)：软静音幂等守卫，严格镜像 `ACM8625S` 当前静音态；
  - `bit 2` (`0x04`, `POP_ENTER_DEFER`)：`v2_pop_run_pre_hook` 仅在切入 `MODE 6/7/8/9` 时置位、由各自 `pop_{usb,aux,spdif}_enter` 稳态延时后清零，确保切入期间 `mp3_res_play` 与 `mono` 下混（`module_v21_ext.S` 同步改为调用 `v2_acm_init_unmute_gate`）不提前解静音，而稳态 L/R 互换/采样率切换/最大音量提示音立即解静音，彻底杜绝静音死锁。

### 3.2 全部 19 处锚点（`firmware/baselines/manifest.json` 唯一真相源）

| 锚点 ID                       |                  XCOD 偏移 / VA                   |  原厂字节  | 补丁作用                                                                                                                                                                                     |
| :---------------------------- | :-----------------------------------------------: | :--------: | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pop_acm_i2s_reinit`          |             `0x01D6DA` / `0x1001D6DA`             | `e702c208` | `j v2_acm_i2s_reinit_safe`：置 `POP_DEFER_UNMUTE` → `acm_init_all(16)` → 原厂 `0x1001D6E2..0x1001D700`（保留 `0x1001D6E8` 位清与 I2S 重配复位）→ `rt_thread_mdelay(15)` → 清标志并受控解静音 |
| `pop_i2s_exit_mute`           |             `0x01D73C` / `0x1001D73C`             | `6f60806b` | `j v2_i2s_exit_safe`：硬杀 `I2SCON0=0` 前先软静音 `0x0F → 15 ms → 0x0E`                                                                                                                      |
| `pop_acm_mute_soft`           |             `0x01D9EC` / `0x1001D9EC`             | `eff01ff4` | `jal v2_acm_soft_mute_delay`：`acm_init_all` 开头改为幂等软静音斜坡                                                                                                                          |
| `pop_acm_unmute_gate`         |             `0x01DA88` / `0x1001DA88`             | `eff0dfed` | `jal v2_acm_init_unmute_gate`：`acm_init_all` 结尾受 `POP_DEFER_UNMUTE \| POP_ENTER_DEFER` 与用户静音位门控                                                                                  |
| `pop_btn_acm_guard`           |             `0x01E326` / `0x1001E326`             | `eff06fe7` | `jal v2_btn_mode_acm_guard`：常态（`0x4E55A!=0`）跳过 300 ms 冗余 `acm_init_all` 仅软静音                                                                                                    |
| `pop_keep_user_mute`          |             `0x01E460` / `0x1001E460`             | `ef60a02e` | `jal v2_pop_run_pre_hook`：不清除 `0x4E575 bit 1`，维护 `POP_ENTER_DEFER` 并在进 `MODE 6` 时预静音                                                                                           |
| `pop_aux_enter_settle`        |             `0x01E5FA` / `0x1001E5FA`             | `ef20b007` | `jal v2_pop_aux_enter`：透传 `a0/a1/a2` 开模拟 ADC → `mdelay(40)` → 解静音                                                                                                                   |
| `pop_aux_exit`                |             `0x01E606` / `0x1001E606`             | `ef202062` | `jal v2_pop_aux_exit`：先软静音再调 `0x10020C28`（保留返回值 `a0`）                                                                                                                          |
| `pop_bt_exit`                 |             `0x01EC50` / `0x1001EC50`             | `efe0f067` | `jal v2_pop_bt_exit`：先软静音再 `dac_dvol(0)`                                                                                                                                               |
| `pop_spdif_enter_settle`      |             `0x01FAA8` / `0x1001FAA8`             | `ef40b12f` | `jal v2_pop_spdif_enter`：使能 SPDIF RX → `mdelay(30)` → 解静音                                                                                                                              |
| `pop_spdif_exit`              |             `0x01FAC6` / `0x1001FAC6`             | `ef40517d` | `jal v2_pop_spdif_exit`：先软静音再关闭 SPDIF RX                                                                                                                                             |
| `pop_usb_enter_settle`        |             `0x01FCA8` / `0x1001FCA8`             | `ef704044` | `jal v2_pop_usb_enter`：复位 I2S → `mdelay(25)` → 解静音（覆盖 `MODE 19→6`）                                                                                                                 |
| `pop_usb_exit`                |             `0x01FCCC` / `0x1001FCCC`             | `ef905644` | `jal v2_pop_usb_exit`：停 UAC 前先软静音                                                                                                                                                     |
| `mp3_prompt_mute_skip`        |             `0x0236DE` / `0x100236DE`             | `83470406` | `j v2_mp3_mute_skip`：`PROMPT_MUTE != 0` 时直跳 `0x1002377A`                                                                                                                                 |
| `pop_unmute_sync_acm`         |             `0x024742` / `0x10024742`             | `ef90c038` | `jal v2_hw_unmute_sync_acm`：解除手动静音且 `POP_ACM_MUTED==1` 时同步恢复 `ACM8625S`                                                                                                         |
| `acm_tbl_{96k,48k}_{l,r}_end` | `0x08FB35` / `0x0909A1` / `0x09180D` / `0x092679` |    `03`    | 单字节改为 `0x0E`，4 张表其余全部 3,689 B（二分频/相位/DRC）0 字节改动                                                                                                                       |

---

## 四、Unicorn RV32IMC `Case U-09`（T-01..T-09）与三档产物实证

- **全部 9 项断言在 `v2-lite` / `v2-full` / `v2-debug` 三档全绿（含 `sp`/`s0..s11` ABI 守恒）**：
  - `T-01`：`v2_i2s_exit_safe` 严格按 `0x58/0x5C P00:04=0x0F → mdelay(15) → 0x0E → i2s_exit` 执行，连续第二次幂等 0 ms 跳过；
  - `T-02`：`v2_acm_i2s_reinit_safe` 期间 4 张表末均为 `0x0E`、零提前 `0x03`，`i2s_cfg_init` + `audio_i2s_reset` + `mdelay(15)` 完成后才双片写 `0x03`，仅触碰 `P00:00`/`P00:04`；
  - `T-03`：物理键常态 0 次调用 `acm_init_all`，待机态（`0x4E55A==0`）正常 `acm_init_all(16)`；
  - `T-04`：`USB 6` 退出 → `func_run_pre(AUX 7)` → `reinit`（保持 `0x0E`）→ `AUX` 开 ADC（透传 `a0/a1/a2`）→ `mdelay(40)` → `0x03`，并验证 `AUX/BT/SPDIF` 退出与 `SPDIF` `30 ms` 切入；
  - `T-05`：`MODE 19 → 6`（无 `mp3_res_play`）经 `func_run_pre` 预静音与 `v2_pop_usb_enter` `25 ms` 后解静音，零卡死静音；
  - `T-06`：用户手动静音态（`0x4E575 bit 1 = 1`）跨模切源全程不篡改 `0x4E575`/`0x6200C` 且绝不突然出声；调用真实 `hw_spk_unmute`（`0x10024716`）后同步恢复 `ACM8625S` `0x03`；
  - `T-07`：`v2-full`/`v2-debug` 开启 `left_trim_steps=40, mono=1` 执行 `v2_acm_reinit_with_bal`，验证 `P04:7C..83` 平衡与 `P04:20..2F` 单声道 Ch2 180° 反相矩阵、`P06..P09` 分频页 0 写入，且 `POP_ENTER_DEFER==1` 时 `mono` 不提前解静音；
  - `T-08`：真实 `mp3_res_play`（`0x1002364E`）在 `PROMPT_MUTE==1` 时 0 次调用 `mp3_start`/`mp3_stop`/`set_prompt_vol`，同时完整恢复 `sys_cb.mute`/`s5`/`dac_dvol(s4)`/`stock_eq_apply`/`acm_i2s_reinit`/`0x142B8..B9`；`PROMPT_MUTE==0` 正常播放；
  - `T-09`：`v2-full`/`v2-debug` 下 BLE（`s2==1`）`F23 SET USB` 原子置位 `0x0002BBE3 |= 0x20`、0 次 Flash 写且 `is_background(19)==1`；非 USB 目标与 Classic SPP（`s2==0`）均不误置。
- **三档补丁产物摘要（基线 `MM3A-1.2.5.fot`）**：
  - `v2-lite`：`62` 条补丁（`1,971 B` 变更），`.fot` SHA-256 `14aa8121758f97e3114ce4737156863a01903079279a851144523f2c27d92958`
  - `v2-full`：`96` 条补丁（`6,563 B` 变更），`.fot` SHA-256 `77fdbb27ae05af1ff9d878ce6a5176f5810ca1787980cc3e4e3b45ede6c3c595`
  - `v2-debug`：`101` 条补丁（`7,695 B` 变更），`.fot` SHA-256 `6b3116127278837a6d4b475d228585342548fadbc0b0eee95468d87977657e49`

---

## 五、W125A 全通路跨采样率热切、`MSG 0x793` 纵深保护、功放静音原子性与 `T-10..T-15` 回归追加记录 [实证]

### 5.1 实机爆音根因闭环与调用上下文线程安全证明

1. **BT→USB 切源后 1–2 s 单次爆音（`"砰"`）双方向根因实证**：
   - `func_usb_enter`（`0x1001FC9E..0x1001FCBE`）原顺序为 `usb_dev_init(6)` → `0x1001FCA8` `stock_audio_i2s_reset()`（内部调用 `0x10027022(0)` 将 `SYS+0x52` 置为 `0` [48 kHz] 而不更新 `SYS+0x53`）→ `0x1001FCB6` `rt_thread_mdelay(400)`；旧补丁在 `0x1001FCA8` 处仅等待 `25 ms` 即于 `mdelay(400)` 之前解除 `ACM8625S` 静音；
   - 随后在 `400 ms` USB 枚举窗内主机下发 UAC1 `96 kHz`（`0x1000C4D2 ude_set_spr_user` → `0x10027022(0x0A)`），直接调用 ROM `dac_spr_set`（`0x000E034C`）并将 `SYS+0x52` 改为 `0x0A` 而未静音功放、未同步 `SYS+0x53`；
   - 约 `1,000 ms` 后 `func_process`（`0x1001DDEA..0x1001DE1C`）检测到 `SYS+0x52 != SYS+0x53` 并投递 **`MSG 0x793`**，`func_message`（`0x1001E1DC`）在音频流播放中直接调用未受保护的 `stock_acm_init_all(16)`，引发二次硬复位爆音并洗掉 `v2-full+` 平衡与单声道设置；
   - 反汇编 `stock_acm_init_all`（`0x1001D9E4..0x1001DA02`）实证：原厂仅以 **`SYS+0x52 == 0x0A`** 划分 `96 kHz` 族（`96k`/`88.2k`，经 `0x10027022` 统一归一化至 `SYS+0x52 = 0x0A`）与 `48 kHz` 族（`48k`/`44.1k` 等，归一化至 `SYS+0x52 = 0x00`），且 `stock_acm_init_all` 开头同步 `SYS+0x53 = SYS+0x52`。
2. **线程 vs 硬中断（ISR）上下文反汇编实证**：
   - 追踪 `0x1000D5FA`（USB EP0 分发器，调用 `0x10089778 → 0x1000C4D2 → 0x10027022` 与 `0x1000DBB2 → 0x1000D068 SET_INTERFACE`）上游调用者：唯一调用点为 `RAM 0x00027F08`（位于 RT-Thread 工作线程循环 `0x00027E22..0x00027F32`，通过 `0x000842D4` `rt_mq_recv(mq=*(0x14404), timeout=-1)` 阻塞取事件并喂狗 `WDTCON=0x0A`），USB 硬件 ISR 仅通过 `0x000842D0` `rt_mq_send` 投递 1 B 事件码；
   - 核验 `0x10027022` 全部 17 处 XIP 调用点及 `RAM 0x00025442`（`usb_2_i2s_spr_set`，调用 `printf` 与 XIP 函数）：**全部运行在 RT-Thread 线程上下文**，无硬 ISR 调用，可安全执行 `rt_thread_mdelay` 让出调度与 I2C 软静音；
   - `0x1000D068`（`SET_INTERFACE` `set_spk_bits`/`set_mic_bits`）仅在 `is_mic == 0` 且位深实际变更（`16/24/32-bit`，Alt 0 停流不进入）时执行 `0x1000D02E`（`memset(0x69618, 0, 0x1800)` 清 UAC PCM 环缓冲），不触碰 I2S 时钟与 `ACM8625S`，枚举期间又被 `400 ms` `POP_ENTER_DEFER` 全程静音覆盖，无需在 `ude` 线程额外交织 I2C 写；
   - `stock_eq_apply`（`0x100215C0`）被实时 PEQ 滑块（`MSG 0x794` @ `0x1001E1F8`、`GAIA F5 0x0A06` @ `0x10028016`）与预设切换共用，且仅更新 HiFi4 DSP Biquad 系数而不复位 I2S/功放，故刻意不包裹 15 ms 功放静音以保证实时 PEQ 拖动零卡顿。

### 5.2 新增三版本纯净洞位 `C20`、4 处锚点演进与 5 项嵌入式鲁棒不变量

- **新增洞位 `C20`**（`XCOD 0x023CBC..0x023DF3`，VA `0x10023CBC..0x10023DF3`，`312 B`，跨 `1.2.3`/`1.2.4`/`1.2.5` 全零、0 指令/指针引用、4 B 对齐、严格位于 `lock_code_fota` 之外，全三档共享）：
  - `v2-lite` 占用 `266/312 B`（余 `46 B`），`v2-full`/`v2-debug` 占用 `306/312 B`（余 `6 B`）；
  - `C18` 收缩至 `308/316 B`（余 `8 B`），`C19` 承接 `v2_acm_p0`/`v2_acm_p4` 后为 `116/216 B`（`v2-lite`）/ `214/216 B`（`v2-full+`），`C11` `432/436 B`、`C14` `356/360 B`、`C8` `456/484 B`（`v2-full`）/ `480/484 B`（`v2-debug`）。
- **新增 / 迁移锚点（全仓增至 28 洞 / 70 锚点）**：
  - `pop_acm_reinit_dirty`（`0x01D704`, 4 B `e702c208` → `j v2_pop_reinit_if_dirty`）：脏标志 `*(u8*)0x4E569 != 0` 时嵌套持锁 `POP_DEFER_UNMUTE` 贯穿 `stock_acm_init_all(16)` → 原厂 `0x1001D71E..0x1001D738`（含 `0xde07b7b3` + `i2s_cfg_init`）→ `v2-full+` 平衡/单声道恢复 → `mdelay(15)` → 最外层受控解静音；
  - `pop_msg793_safe`（`0x01E1DC`, 4 B `eff00ffc` → `jal ra, v2_pop_msg793_safe`）：全三档纵深防护 USB、BT LDAC、光纤/同轴 S/PDIF 采样率切换，嵌套持锁 `POP_DEFER_UNMUTE` → 幂等软静音 → `stock_acm_init_all(16)` → `i2s_cfg_init(0x1420C)` → `v2-full+` 平衡/单声道恢复 → `mdelay(15)` → 最外层受控解静音；
  - `pop_usb_enter_settle`（迁移至 `0x01FCB6`, 8 B `977000f0e780a032` → `jal ra, v2_pop_usb_enter; c.nop; c.nop`）：完整执行 `rt_thread_mdelay(400)` 期间保持双片 `0x0E` 静音，枚举结束后再核验 `SYS+0x52 == SYS+0x53`（若失配则在静音窗内重载功放与平衡/单声道），随后 `mdelay(25)`、清 `POP_ENTER_DEFER` 并单次受控解静音；
  - `pop_sr_set_safe`（`0x027022`, 4 B `e7024208` → `j v2_pop_sr_set`）：ROM `dac_spr_set`（`0x000E034C`）前强制幂等软静音（`0x0F→15 ms→0x0E`）；跨族（`48k ↔ 96k`）在静音窗内立即重载功放表与平衡/单声道并同步 `SYS+0x53`；同族（`44.1k ↔ 48k` / `88.2k ↔ 96k`）跳过 300 ms 全复位，仅同步 `SYS+0x53 = SYS+0x52` + `15 ms` PLL 稳态，彻底消除 1,000 ms 后误触 `MSG 0x793`。
- **5 项全通路嵌入式鲁棒不变量**：
  1. **嵌套 `POP_DEFER_UNMUTE` 所有权安全**：`v2_pop_defer_enter_t1` / `v2_pop_defer_exit` 记录外层原 bit 0 状态，仅最外层拥有者负责清位与解静音，嵌套调用（如 `v2_acm_reinit_with_bal → v2_acm_i2s_reinit_safe → audio_i2s_reset → v2_pop_sr_set` 与 `v2_pop_reapply_amp_state → v2_apply_mono_downmix`）绝不提前解静音、绝不泄漏 `POP_DEFER_UNMUTE = 1`；
  2. **双重静音幂等**：`v2_acm_soft_mute_delay` 见 `POP_ACM_MUTED == 1` 零毫秒直返，连续事件不叠加延时；
  3. **严格 Page-0 卫生**：`v2_acm_apply_bal_chip` 与 `v2_apply_mono_downmix` 每次写完 `P04` 后经 `v2_acm_p0` 强制双片归位 `P00:00 = 0`，且每次 `P00:04` 写前必先显式写 `P00:00 = 0`；
  4. **全局 `P04` 静音原子性**：`v2_apply_lr_balance`、`v2_apply_mono_downmix` 与 `v2_acm_reinit_with_bal` 全部纳入嵌套 `POP_DEFER_UNMUTE` + `0x0F→15 ms→0x0E` 软静音包裹，严禁在 Play 态直接写 `P04:20..2F` 或 `P04:7C..83`；
  5. **全三档 `T-10..T-15` Unicorn 压测全绿**（`firmware/tools/unicorn_verify/checks_pop_stress.py`）：
     - `T-10`：非桩化 `audio_i2s_reset (0x100270EC)` + 4 种 `BT(96k/48k) → USB(48k/96k)` 枚举窗注入 `0x1000C4D2` + 真实 `func_process` `1,000 ms` 巡检（0 次 `MSG 0x793`、解静音前 100% `SYS+0x52 == SYS+0x53`）及 `v2_pop_usb_enter` 旁路兜底；
     - `T-11`：`0x10027022` 跨族/同族热切与 `MSG 0x793`（`0x1001E1DA`）在用户静音/非静音双态下严格验证 `0x0F→15 ms→0x0E` 先于 `0x000E034C`、同族 0 次全表复位、平衡/单声道无损保留；
     - `T-12`：状态化 `AcmBusMonitor` 对 `v2_apply_lr_balance`、`v2_apply_mono_downmix`、`v2_acm_reinit_with_bal` 逐字节强验全局 `P04` 静音不变量与 `P00:00 == 0` 归位；
     - `T-13`：`acm_i2s_reinit_if_dirty`（`0x1001D704`）验证 `dirty==0` 零操作与 `dirty==1` 时 `i2s_cfg_init + balance/mono + 15 ms` 先于解静音；
     - `T-14`：逆向升级冷启（真实 20 KiB NOR 脏 `0x800` 含 `6×0xFF` + 未初始化 `0xC0/0xD0/0x840` → `v2-lite`/`v2-full`/`v2-debug`）验证 0 次 Flash 写、0 处 E-20 极点发散、紧接 BT→USB 96k 全链路 0 次延迟 `MSG 0x793`；
     - `T-15`：采样率风暴（`48k→96k→44.1k→88.2k→48k`）+ 故意脏 `Page=4` 投毒 + 双重静音幂等 + 嵌套 `POP_DEFER_UNMUTE` 所有权压测（用户静音/非静音双态全绿）。

### 5.3 W125A 三档最新补丁产物摘要（基线 `MM3A-1.2.5.fot`）

- `v2-lite`：`67` 条补丁（`2,264 B` 变更），`.fot` SHA-256 `ac07a165b6fd060a9333b9a893b203ca2ea789d9e98e05383a50e30f0227cf14`
- `v2-full`：`100` 条补丁（`6,960 B` 变更），`.fot` SHA-256 `894051fd4937df2b8b1b97e53d9c98a20f3053dacfbc3844d798112218fcd0b9`
- `v2-debug`：`105` 条补丁（`8,092 B` 变更），`.fot` SHA-256 `0dd9435deebe777aff274770a0dd2132b1e3eda16a1a2af2697e5b5dc29871cd`
