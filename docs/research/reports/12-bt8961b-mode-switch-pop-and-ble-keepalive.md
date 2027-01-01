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
