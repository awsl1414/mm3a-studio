# 10-B：BT8961B 复位/开机门禁（`sw_reset_kick` / `power_on_check_do`）与蓝牙低延迟（`0x2B/0x2C`）深度反汇编实证

- **基线固件**：`MM3A-1.2.5.fot`（SHA-256 `e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e`，`857,088 B`，`XCOD = 0x97E00 B`）
- **SDK 对照源**：Bluetrum `sdk_bt896x_s15811_20241108`（`sfr.h` / `macro.h` / `api_sys.h` / `api_pwr.h` / `api_btstack.h` / `app_fota.c` / `func_lowpwr.c`）
- **对应权威规范**：[HARDWARE_PROTOCOL_SPEC.md](../../HARDWARE_PROTOCOL_SPEC.md)（第六章 Module D、勘误 **E-17** / **E-18**）
- **实证级别**：100% `MM3A-1.2.5.fot` 字节反汇编 + `info_block[16:]` 原始字节 + Unicorn RV32IMC 正负对抗仿真 + 真实物理 BT8961B 硅片复现验证

---

## 一、BT8961B `WDTCON` 与复位/PMU 寄存器真相表

### 1.1 `WDTCON`（`0x00000068`）官方宏与 `1.2.5` 全镜像统计（73 处 XCOD + 1 处 `boot_loader`）

| 官方宏              | 写入 `WDTCON (0x68)` 值     | 硬件位域与语义                                                                             | `1.2.5` 出现次数 |
| ------------------- | --------------------------- | ------------------------------------------------------------------------------------------ | :--------------: |
| `WDT_CLR()`         | `0x0000000A`                | 清零看门狗计数器（喂狗密钥 `0x0A`）                                                        | 45（+ BL 1 处）  |
| `WDT_RST()`         | `0x0A000110`                | `key=0xA<<24 \| TWDT=0 (1 ms) \| WDT_RST_EN \| WDT_EN`（复位仅置 `LVDCON[16]`）            |        22        |
| `WDT_DIS()`         | `0x00000AA0`                | **关闭看门狗**（禁用密钥 `0xAA0`——绝非复位！`0x10008896` 为调试 `"error: %08x"` 关狗停机） |        4         |
| `WDTCON &= ~BIT(8)` | `lw` + `andi -0x101` + `sw` | 深度休眠 `func_sleepmode` (`0x1001F5CE..0x1001F5D6`) 清除复位输出位                        | 2（1 读 + 1 写） |
| `WDT_EN()`          | `0x00000110`                | 使能默认超时看门狗                                                                         |        0         |
| `WDT_RST_DELAY()`   | `0x0A100110`                | 延迟 `256 ms`（`TWDT=1`）看门狗复位                                                        |        0         |

### 1.2 中断控制与软复位 / PMU 关键 SFR

| SFR                | 地址                            | 关键位域与用途                                                                                                                                             |
| ------------------ | ------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `PICCONCLR`        | `0x00000430`                    | 写 `BIT(0) = 1` 即 `GLOBAL_INT_DISABLE()`                                                                                                                  |
| `PICEN`            | `0x00000444`                    | 32 路外设中断屏蔽字，写 `0` 屏蔽全部外设 IRQ                                                                                                               |
| `LVDCON`           | `0x000003C0`                    | `BIT(12)`=`SW_RST_EN`、`bits[11:8]`=`sw_rst_flag`（写入即触发硬复位）、`BIT(16)`=`WDT_RST` pending、`BIT(19)`=`WKO10S` pending、`BIT(24)`=`SW_RST` pending |
| `CRSTPND`          | `0x000003C4`                    | 写 `BIT(24)` 或 `0x01FF0000` 清除复位源挂起位                                                                                                              |
| `RTCCON1/10/12/13` | `0x9C4 / 0x9E8 / 0x9F0 / 0x9F4` | `WKO10S` 10 s 硬复位（`RTCCON12=0x10`）与 `WKO0` 唤醒门控                                                                                                  |

---

## 二、BLE OTA 后蓝灯假死 / 关机双重硅片根因（E-17）

### 2.1 第一重根因：RT-Thread 抢占优先级倒置导致高优先级线程持续喂狗

对 `0x10032C38..0x100330EA` 全部 `rt_thread_create (0x00084208)` 反汇编还原出完整线程优先级表（数值越小优先级越高）：

| 线程                         | 入口地址             | 栈大小  | 优先级 (`a4`) | 是否在主循环执行 `WDT_CLR()` (`0x68 = 0x0A`)           |
| ---------------------------- | -------------------- | ------- | :-----------: | ------------------------------------------------------ |
| `"bth"`（BT 基带/HCI）       | `RAM 0x0001624C`     | `0x400` |    **10**     | 否（唤醒 `"bts"`）                                     |
| `"pcm"`                      | `RAM 0x000288CC`     | `0x300` |      12       | 否                                                     |
| `"drv"`                      | `RAM 0x00027E22`     | `0x300` |      16       | 是（`RAM 0x00027E4C`）                                 |
| `"dec"`                      | `XIP 0x10031B60`     | `0x400` |      20       | 是（`0x10031B90`、`RAM 0x00027A04`）                   |
| `"alg"`                      | `RAM 0x000268CC`     | `0x500` |      23       | 是（`RAM 0x00026904`）                                 |
| **`"bts"`（BT/BLE 协议栈）** | **`RAM 0x000161F2`** | `0x800` |    **24**     | **是：`RAM 0x00016242: sw s4(0x0A), 0x68(zero)`**      |
| **`"mai"`（主线程）**        | `XIP 0x10032E08`     | `0x600` |    **26**     | 执行 `func_process` → `bsp_fot_flag_do` (`0x1001B698`) |
| `"idl"`                      | `ROM 0x0008411C`     | `0x200` |      31       | 否                                                     |

原厂 `bsp_fot_flag_do`（`0x1001B6CA`）在未关中断状态下写 `WDTCON = 0x0A000110; c.j 0`，导致 `"mai"` 锁死而 `"bts"`（prio 24 > 26）持续抢占并写 `WDTCON = 0x0A` 喂狗，1 ms WDT 永远无法超时。因此在复位前必须**先写 `PICCONCLR = 1`（`0x430`）与 `PICEN = 0`（`0x444`）**。

### 2.2 第二重根因：MM3A `xcfg_cb` 开机键门禁导致 `WDT_RST()` 冷启 20 ms 后立即自关机

即使关中断使 `WDT_RST()` 生效，硬件 WDT 仅置位 `LVDCON[16]`，而 `LVDCON[24]`（`SW_RST`）与 `LVDCON[11:8]`（`sw_rst_flag`）均为 `0`。

#### MM3A 实机 `xcfg_cb` 关键配置字节（`info_block[16:]` → RAM `0x402A8`）

| 偏移                  | 原始字节（`1.2.5`）          | 解析值与对应固件逻辑                                                                                        |
| --------------------- | ---------------------------- | ----------------------------------------------------------------------------------------------------------- |
| `xcfg_cb[0x01]`       | `0xE6`                       | `bit 2 = 1` → `wko10s_rst_en = 1`（`0x10024DF4..0x10024E10` 配置 `RTCCON12 = 0x10`，10 s 硬复位）           |
| `xcfg_cb[0x14..0x17]` | `2c 2c 18 80` (`0x80182C2C`) | `(u32 >> 17) & 7 = 4` → **`PWRON_PRESS_TIME = 4 × 500 ms = 2,000 ms`**（`0x1002522A..0x10025234`）          |
| `xcfg_cb[0xBB]`       | `0x21`                       | `bit 5 = 1` → **`user_pwrkey_en = 1`** → `0x100274D2..0x100274E2` 置位 `sys_cb.wko_pwrkey_en (0x4E529) = 1` |

#### `sw_reset_source_get()`（`0x100361A2`）与 `power_on_check_do()`（`0x1002510A..0x100252F6`）决定性分叉

```asm
; sw_reset_source_get() @ 0x100361A2（由 0x100248BA 写入 sys_cb.sw_rst_flag @ 0x4E52C）
100361a2: 8327003c  lw      a5, 0x3c0(zero)    ; LVDCON
100361a6: 37070001  lui     a4, 0x1000         ; BIT(24) = SW_RST pending
100361aa: f98f      c.and   a5, a4
100361ac: 81cb      c.beqz  a5, 0x100361bc     ; WDT_RST 时 BIT(24)==0 -> 返回 0
100361ae: 2322e03c  sw      a4, 0x3c4(zero)    ; CRSTPND = BIT(24)
100361b2: 0325003c  lw      a0, 0x3c0(zero)    ; LVDCON
100361b6: 2181      c.srli  a0, 8
100361b8: 3d89      c.andi  a0, 0xf            ; 提取 bits[11:8] -> SW_RST_FLAG (4)
100361ba: 8280      c.jr    ra

; power_on_check_do() @ 0x1002510A（s0 = 0x4E4EC = &sys_cb, s1 = 0x402A8 = &xcfg_cb）
10025170: 83470404  lbu     a5, 0x40(s0)       ; a5 = sys_cb.sw_rst_flag (0x4E52C)
10025174: f117      c.addi  a5, -4             ; a5 -= SW_RST_FLAG (4)
10025176: 93b71700  seqz    a5, a5             ; a5 = (sw_rst_flag == 4)
10025182: 0347b70b  lbu     a4, 0xbb(a4)       ; xcfg_cb[0xBB] = 0x21
1002518a: 13770702  andi    a4, a4, 0x20       ; user_pwrkey_en = 0x20 (非零)
1002518e: 11e7      c.bnez  a4, 0x1002519a
1002519a: 63920714  bnez    a5, 0x100252de     ; *** sw_rst_flag == 4 直跳 0x100252DE 免按键冷启 ***
; WDT_RST (a5==0) 落入旋钮检测循环 -> 未按旋钮 -> 0x100252C6 命中 wko_pwrkey_en=1:
100252ce: ef00815b  jal     0x10035886         ; unlock_code_charge()
100252d2: ef803f92  jal     0x1001dbf4         ; bsp_saradc_exit()
100252d6: 0545      c.li    a0, 1
100252d8: efa04fd8  jal     0x1001f85c         ; *** sfunc_pwrdown(1) -> 立刻断核关机! ***
```

由于未经过 `func_pwroff()`（`0x1001F86E`）熄灯与拉低 `PA9`，AC 供电下 WS2812B 像素锁存器保持**纯蓝常亮**，直到用户长按旋钮 `2–3 s`（满足 `PWRON_PRESS_TIME = 2,000 ms`）通过 `WKO0` 唤醒开机。

### 2.3 官方 RAM 常驻软复位 `sw_reset_kick(4)`（`RAM 0x00028874` / `XCOD 0x07C74`）

水月雨自身在 GAIA `0x21` 复位入口（`0x10028104`、`0x1002816C`）即调用该函数并传入 `SW_RST_FLAG = 4`。函数随 `.com_text` 永驻 SRAM（`0x20C00 + 0x07C74 = 0x00028874`），**全程零 XIP Flash 访问**，与 `lock_code_fota [0x1001B200, 0x1001BC00)` 具备同级后刷写安全性：

```asm
; RAM 0x00028874 (XCOD 0x07C74, 30 B: 9307003c98432205333787ca98c398433347c7c298c39843598d88c38280)
00028874: 9307003c  addi    a5, zero, 0x3c0    ; &LVDCON
00028878: 9843      c.lw    a4, 0(a5)
0002887a: 2205      c.slli  a0, 8              ; source << 8 (4 << 8 = 0x400)
0002887c: 333787ca  .word   0xca873733         ; Bluetrum bit-clear: a4 &= ~(0x1F << 8)
00028880: 98c3      c.sw    a4, 0(a5)          ; [Write #1] LVDCON &= ~0x1F00
00028882: 9843      c.lw    a4, 0(a5)
00028884: 3347c7c2  .word   0xc2c74733         ; Bluetrum bit-set:   a4 |= BIT(12)
00028888: 98c3      c.sw    a4, 0(a5)          ; [Write #2] LVDCON |= 0x1000 (SW_RST_EN)
0002888a: 9843      c.lw    a4, 0(a5)
0002888c: 598d      c.or    a0, a4
0002888e: 88c3      c.sw    a0, 0(a5)          ; [Write #3] LVDCON |= (4 << 8) -> 立即硬复位!
00028890: 8280      c.jr    ra
```

Module D 修复方案在 `.hook_01b6ca`（14 B）执行 `PICCONCLR = 1; PICEN = 0; j v2_ota_sw_reset`，`C3` 仅占 12 B（`c.li a0, 4; lui a5, 0x29; jalr ra, a5, -0x78c; c.j .`，`0x00029000 - 0x78c = 0x00028874`），使 `v2-full` / `v2-debug` `C3` 从 `504/504 B` 降至 **`502/504 B`**。

---

## 三、蓝牙低延迟（`bt-game-mode`）与非 TWS 延迟读回实证（E-18）

| 组件                            | `1.2.5` 精确地址                         | 实证语义                                                                                                                                                                                                                                                                                  |
| ------------------------------- | ---------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 已废弃空桩（**禁调**）          | `0x1005E2D4` / `0x1005E2DE`              | 投递 `ogf = 0x0A` (`0x0A000001/2`) → 分发表 `0x10095388[0x0A]` (`0x100953B0`) → `0x10020BA8: c.jr ra`                                                                                                                                                                                     |
| **真控制入口 `bt_send_msg_do`** | **`0x1002F5B0`**                         | 传入 `a0 = 0x2B`（`BT_CTL_LOW_LATENCY_EN`）或 `0x2C`（`BT_CTL_LOW_LATENCY_DIS`），经 `0x100952B4[0x2B/0x2C]` 派发至 `0x1005B69C` (`a0=1`) / `0x1005B6A2` (`a0=0`) → `0x10054D30`                                                                                                          |
| `bt_low_latency_set_do`         | `0x10054D30`（非 TWS 分支 `0x10054E1A`） | MM3A 为单机非 TWS（`*(u8*)0x142A2 == 0` 恒成立），**无 A2DP 播放态门槛**；更新 `*(u32*)0x41328 bit 20` 与 **`*(u16*)0x40ACC`**（绝非 TWS 字段 `0x41774`）：SBC=`*(u16*)0x17EC4` (**`60 ms`**)、AAC（`*(u8*)0x21711 == 2`）加 `+20 ms` (**`80 ms`**)、关闭=`*(u16*)0x17EC6` (**`280 ms`**) |
| **`stock_bt_latency_get`**      | **`0x10055106`**                         | 统一读回：按 `*(u8*)0x142A2` 自动选择 TWS `*(u16*)0x41774` 或非 TWS `*(u16*)0x40ACC`                                                                                                                                                                                                      |
| `stock_bt_game_get`             | `0x1005E292`                             | 读取 `(*(u32*)0x41328 >> 20) & 1`                                                                                                                                                                                                                                                         |
| `rt_thread_mdelay`              | `RAM 0x00026FE0`                         | 固件 `v2_apply_bt_game_mode` 发完 `0x2B/0x2C` 后最多轮询 10 × 2 ms 等 `"bts"` 落地                                                                                                                                                                                                        |

---

## 四、官方固件升级（`1.2.6+`）锚点重验清单

若水月雨发布新版官方 `.fot`（如 `1.2.6+`），升级 `firmware/baselines/manifest.json` 与补丁前**必须逐项核验以下锚点**：

1. **`lock_code_fota` 锁区边界**：定位 `lock_code_fota` 调用 `lock_cache(start, end)` 的实参，确认 `.hook_01b6b6`、`.hook_01b6ca`、`.hook_01b702` 与 `Cave C3` 仍 100% 落在该区间内。
2. **`bsp_fot_flag_do` 复位点**：搜索 `WDTCON = 0x0A000110`（`b707000a 93870711 2324f006 01a0`）与 `tick_check_expire(..., 3000)`，重算 `.hook_01b6b6` / `.hook_01b6ca` / `.hook_01b702` 偏移。
3. **RAM 常驻 `sw_reset_kick` 地址与精确字节**：在 `XCOD` 低地址 `.com_text` 重定位段检索特征串 `9307003c 9843 2205 333787ca 98c3 9843 3347c7c2 98c3 9843 598d 88c3 8280`，加上重定位基址（`1.2.5` 为 `0x00020C00`，核对启动搬运循环确认是否变化），同步更新 `v2_ota_sw_reset` 的 `lui`/`jalr` 目标地址并与 GAIA `0x21` 调用点互验。
4. **`sw_reset_source_get`、`power_on_check_do` 与 `info_block` `xcfg_cb`**：检索 `CRSTPND (0x3C4)` 与 `BIT(24)`（`lui a4, 0x1000`）定位 `sw_reset_source_get`，核对 `power_on_check_do` 中 `sw_rst_flag == 4` 常量及 `info_block[16:]` 中 `xcfg_cb[0xBB]` / `xcfg_cb[0x14..0x17]` 是否改变，并在 Unicorn U-05 重跑正负对抗用例。
5. **蓝牙低延迟三锚点**：检索 `0x2B` / `0x2C` 投递点确认 `bt_send_msg_do`（`0x1002F5B0`）、`stock_bt_game_get`（`0x1005E292`）、`stock_bt_latency_get`（`0x10055106`）与 `rt_thread_mdelay`（`0x00026FE0`）地址及 `*(u16*)0x40ACC` 偏移未漂移。
