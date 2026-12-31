# BT8961B `sys_cb.mute` (`0x4E575` bit 1) vs `SPK_MUTE_LO` (`0x4E56D`) 离线反汇编取证报告

> **取证基线**：`firmware/assets/official/MM3A-1.2.5.fot`（`XCOD 0x10000000..0x10097DFF`，`622,080 B`，SHA-256 `e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e`），离线 RV32IMC 反汇编与 Unicorn 仿真验证。

---

## 1. 结论摘要

蓝牙空闲（冷启后未触发 UAC/静音写命令）时 `snapshot.muted == true` 的根因位于 **`v2` 固件补丁读取了错误的静音地址**：

1. **冷启默认值即为 `1`（直接根因）**：原厂 `sys_init`（`0x10024BD2`，由 `0x10024DAA` 与 `0x10024F3C` 调用）先清零 `SYS+0x04..SYS+0x8F`（`0x4E4F0..0x4E57B`），随即在 `0x10024BEE` **无条件将 `0x4E56D`（`SYS+0x81`）置为 `1`**（同时写 `0x4E56E = 1`），而 `0x4E575` bit 1（`SYS+0x89 & 0x02`）保持为 `0`。
2. **`0x4E575` bit 1 才是原厂唯一的 `sys_cb.mute` 用户静音真相源**：
   - 全 XCOD 线性与重定向扫描证实：**原厂代码零处读取 `0x4E56D`（`SYS+0x81`）**；
   - 原厂全部静音读取点——专有 getter `0x100041BA`（RAM 别名 `0x24DBA`）、`hw_spk_mute`（`0x100246E0`）、`hw_spk_unmute`（`0x10024716`）、`clear_mute_flag`（`0x1002474A`）、按键跳表 `0x1001E368`（消息 `0x807`）与状态同步点 `0x10025666` / `0x1002572A`——**全部读取 `0x4E575` bit 1（`SYS+0x89 & 0x02`，即 `*(u32*)0x4E574` bit 9）**。
3. **`0x4E56D` 与 `0x4E575` bit 1 在多个原厂路径下必然失步**：
   - `0x1002474A`（5 处调用点：`0x1001E460`、`0x10025786`、`0x10025966`、`0x100259CA`、`0x10025EC6`）清除 `0x4E575` bit 1 时**完全不修改 `0x4E56D`**；
   - 提示音播放（`0x100236C2` / `0x1002378E`）会临时清零/恢复 `0x4E56D` 而不改变用户静音语义。
4. **连带缺陷**：旧版 `v2` 补丁在 `v2_read_vol_3b`（`module_c_gaia_f31.S`）与 `v2_apply_vol` 的 `Lv_rel`（`unmute_on_up`）/`Lv_mute_arg`（`0xFF, 2` 静音翻转，`module_nvram_ext.S`）中均读取 `*(u8*)0x4E56D | *(u8*)0x6200C`，导致：
   - 蓝牙冷启空闲后 `F31 op 0x07` / `HID 0x26` / `F31 op 0x03` / `HID 0x24` 持续误报 `muted == 1`；
   - 误报期间首次点击静音翻转（`0xFF, 2`）反向发送 `mute=0`；
   - 误报期间执行相对加音量（`0xFE, +delta, 1`）错误触发 `v2_apply_mute(0)`。
5. **主机端清白**：Rust 协议编解码（`gaia.rs` / `hid.rs`）、核心命令层（`commands.rs`）、BLE 传输层（`native_ble.rs`）与前端 UI 均严格透传 `p[5] != 0`，无反相或假兜底。

---

## 2. `MM3A-1.2.5.fot` RV32IMC 实字节反汇编证据

### 2.1 `sys_init`（`0x10024BD2`）：冷启即置 `0x4E56D = 1`

```asm
10024bd2: e702e206   jalr   t0, tp, 0x6e        ; push ra, s0, s1, s2
10024bd6: b7e40400   lui    s1, 0x4e
10024bda: 1384c44e   addi   s0, s1, 0x4ec       ; s0 = 0x4E4EC (SYS)
10024bde: 1306c008   addi   a2, zero, 0x8c      ; size = 0x8C
10024be2: 8145       c.li   a1, 0
10024be4: 13054400   addi   a0, s0, 4           ; 0x4E4F0..0x4E57B -> 全清零（含 0x4E575=0）
10024be8: e7000284   jalr   ra, tp, -0x7c0      ; memset
10024bec: 0549       c.li   s2, 1
10024bee: a3002409   sb     s2, 0x81(s0)        ; *(u8*)0x4E56D = 1 (SPK_MUTE_LO!)
...
10024bfc: 23012409   sb     s2, 0x82(s0)        ; *(u8*)0x4E56E = 1
```

### 2.2 原厂静音状态唯一 Getter：`0x100041BA`（RAM 别名 `0x24DBA`）

```asm
100041ba: b7e70400   lui    a5, 0x4e
100041be: 03a54757   lw     a0, 0x574(a5)       ; 0x4E574 = SYS+0x88
100041c2: 2581       c.srli a0, 9               ; bit 9 = *(u8*)0x4E575 bit 1 (SYS+0x89 & 0x02)
100041c4: 0589       c.andi a0, 1
100041c6: 8280       c.jr   ra
```

### 2.3 原厂静音控制链：`0x1000CE28` → `0x1000C014` → `0x100246E0` / `0x10024716` 与 `0x1002474A`

```asm
; UAC1 SET_CUR Mute (0x1000CE28)：仅同步 0x6200C 并尾调 stock_uac_mute
1000ce28: b7270600   lui    a5, 0x62
1000ce2c: 2386a700   sb     a0, 0xc(a5)         ; *(u8*)0x6200C = a0 (UAC GET_CUR 镜像)
1000ce30: 6ff04f9e   j      0x1000c014          ; stock_uac_mute(a0)

; stock_uac_mute (0x1000C014)
1000c014: e702c208   jalr   t0, tp, 0x8c
1000c018: 09c5       c.beqz a0, 0x1000c022
1000c01a: ef80616c   jal    0x100246e0          ; hw_spk_mute
1000c01e: 6700220c   jalr   zero, tp, 0xc2
1000c022: ef80416f   jal    0x10024716          ; hw_spk_unmute
1000c026: e5bf       c.j    0x1000c01e

; hw_spk_mute (0x100246E0)：以 0x4E575 bit 1 作为唯一防重入锁与状态位
100246ec: 83479408   lbu    a5, 0x89(s0)        ; *(u8*)0x4E575
100246f0: 13f72700   andi   a4, a5, 2
100246f4: 19ef       c.bnez a4, 0x10024712      ; 已静音则直接返回
100246f6: 93e72700   ori    a5, a5, 2
100246fa: a304f408   sb     a5, 0x89(s0)        ; 0x4E575 |= 0x02
100246fe:            call   0x000e08b8          ; ROM DAC mute
10024706: 8547       c.li   a5, 1
10024708: 0145       c.li   a0, 0
1002470a: a300f408   sb     a5, 0x81(s0)        ; *(u8*)0x4E56D = 1
1002470e: ef90003c   jal    0x1002dace          ; 数字音量置 0

; hw_spk_unmute (0x10024716)：仅当 0x4E575 bit 1 == 1 时执行解静音
10024722: 83479408   lbu    a5, 0x89(s0)        ; *(u8*)0x4E575
10024726: 13f72700   andi   a4, a5, 2
1002472a: 11cf       c.beqz a4, 0x10024746      ; 未静音则直接返回
1002472c: f59b       c.andi a5, -3
1002472e: a304f408   sb     a5, 0x89(s0)        ; 0x4E575 &= ~0x02
10024732: a3000408   sb     zero, 0x81(s0)      ; *(u8*)0x4E56D = 0
10024736:            call   0x000e07d6          ; ROM DAC unmute
1002473e: 03451401   lbu    a0, 0x11(s0)        ; 恢复数字音量 *(u8*)0x4E4FD
10024742: ef90c038   jal    0x1002dace

; clear_mute_flag (0x1002474A)：清除 0x4E575 bit 1 但完全不动 0x4E56D！
10024752: 03c79708   lbu    a4, 0x89(a5)
10024756: 93762700   andi   a3, a4, 2
1002475a: 81ca       c.beqz a3, 0x1002476a
1002475c: 03c51701   lbu    a0, 0x11(a5)
10024760: 759b       c.andi a4, -3
10024762: a384e708   sb     a4, 0x89(a5)        ; 0x4E575 &= ~0x02（不写 0x4E56D）
10024766: 6f908036   j      0x1002dace
```

### 2.4 `0x4E56D`（`SYS+0x81`）全 XCOD 引用清单（5 处写入，**0 处读取**）

| XCOD 地址    | RAM 别名  | 所属函数                        | 动作                           | 调用者                                         |
| ------------ | --------- | ------------------------------- | ------------------------------ | ---------------------------------------------- |
| `0x10024BEE` | —         | `sys_init`（`0x10024BD2`）      | `memset` 后立即写 `1`          | `0x10024DAA`、`0x10024F3C`                     |
| `0x100041A6` | `0x24D9C` | `hw_amp_mute_flag` 置位         | 写 `1`                         | `0x10003AF4`、`0x1002378E`（提示音结束恢复）   |
| `0x100041B4` | `0x24DAC` | `hw_amp_mute_flag` 清零         | 写 `0`                         | `0x10003B06`、`0x100236C2`（提示音播放前暂解） |
| `0x1002470A` | —         | `hw_spk_mute`（`0x100246E0`）   | 仅 `0x4E575 bit1` 0→1 时写 `1` | `0x1000C01A`、`0x1001E376`（按键 `0x807`）     |
| `0x10024732` | —         | `hw_spk_unmute`（`0x10024716`） | 仅 `0x4E575 bit1` 1→0 时写 `0` | `0x1000C022`、`0x1001E370`（按键 `0x807`）     |

### 2.5 `0x6200C`（`UAC_MUTE`）全 XCOD 引用清单（仅 2 处）

- `0x1000CDF0`（`GET_CUR Mute`）：读取 `*(u8*)0x6200C` 回传 USB 主机。
- `0x1000CE2C`（`SET_CUR Mute`）：写 `*(u8*)0x6200C = a0` 后立即尾跳 `stock_uac_mute`（`0x1000C014`）同步更新 `0x4E575` bit 1。

---

## 3. `v2` 固件修复与离线仿真证明

1. **汇编修复（`v2-full` / `v2-debug`；`v2-lite` 不含该洞位，字节 100% 不变）**：
   - `firmware/patches/src/v2_common.inc`：以 `SYS_FLAGS_LO = 0x575`、`SYS_MUTE_BIT = 2` 替代误用的 `SPK_MUTE_LO = 0x56D`。
   - `firmware/patches/src/module_c_gaia_f31.S`（`v2_read_vol_3b`，洞位 `C13`）：改为 `((*(u8*)0x4E575) >> 1) & 1`，节省 `10 B`（`C13: 314 / 324 B`）。
   - `firmware/patches/src/module_nvram_ext.S`（洞位 `C12`）：
     - `v2_apply_vol` 的 `.Lv_rel`（`unmute_on_up`）与 `.Lv_mute_arg`（`0xFF, 2` 静音翻转）改为检测 `*(u8*)0x4E575 & 2`；
     - `v2_apply_mute` 对齐原厂 `0x1000CE28`（同步 `0x6200C` 后尾调 `stock_uac_mute`，由 `0x100246E0` / `0x10024716` 原子维护 `0x4E575` bit 1 与 `0x4E56D`；严禁在调用 `stock_uac_mute` 前预先改写 `0x4E575`，否则原厂防重入守卫会跳过真实 DAC 静音/解静音），共节省 `24 B`（`C12: 394 / 420 B`）。
2. **Unicorn 实代码回归（`firmware/tools/mm3a_unicorn_verify.py`）**：
   - 在 `Case U-07` 新增 `Matrix A-Boot`，直接执行原厂 `0x1000C014` → `0x100246E0` / `0x10024716`、`0x1002474A` 与 `0x100041BA` 机器码，验证：
     - 真实 `sys_init` 态（`0x4E56D = 1, 0x4E575 ∈ {0x00, 0x49}, 0x6200C = 0`）下 `F31 op 0x07`、`HID 0x26`、`F31 op 0x03`、`HID 0x24` 全部返回 `muted == 0` 且与原厂 `0x100041BA` 一致；
     - 冷启态首次静音翻转（`0xFF, 2`）正确置位 `0x4E575 bit 1` 并调用 `0x000E08B8` / `0x1002DACE(0)`；
     - 提示音临时清零 `0x4E56D = 0` 时用户静音态不丢失；
     - 原厂 `0x1002474A` 清 `0x4E575 bit 1` 但留 `0x4E56D = 1` 后快照立即报 `muted == 0`；
     - 显式 `v2_apply_mute(1)` / `v2_apply_mute(0)` 与 `unmute_on_up` 行为全部精准一致。
3. **勘误登记**：收录为 [HARDWARE_PROTOCOL_SPEC.md](../../HARDWARE_PROTOCOL_SPEC.md) 勘误 **E-19**。
