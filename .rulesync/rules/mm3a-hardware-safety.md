---
root: false
targets: ["antigravity-cli", "claudecode", "cursor"]
description: "MM3A 硬件协议、Flash 寿命、OTA 防变砖与勘误铁律（不可违背）"
globs: ["crates/**", "firmware/**", "docs/HARDWARE_PROTOCOL_SPEC.md", "api/**", "apps/studio/**"]
---

# MM3A 硬件安全与协议红线

涉 HID、BLE GAIA、UAC1、NVRAM、`.fot`、OTA 或 DSP 寄存器实现必守本文件与 `docs/HARDWARE_PROTOCOL_SPEC.md`（E-01..E-21）。

## 1. SPI NOR Flash 寿命保护（ADR-002 / E-06 / E-07）

- BT8961B 内置不可更换 16 Mbit (2 MB) SPI NOR；原厂 `1.2.5` `HID 0x01`/`0x04` 为 No-op，数值变化的 `HID 0x23` (`PRE_GAIN`) 立即调 `cm_save_page` (`0x1003061E`) 擦写 Flash。
- 原厂 `1.2.5` 三层（前端+Tauri+Core）硬锁止高频 `HID 0x23` 返回 `FLASH_PROTECTION_BLOCKED`；`PRE_GAIN` 限低频防削波（`>= 500 ms`，钳位 `[-128.0, 0.0]` dB 禁 `+12 dB`）。`v2` 走 13 B 原地恢复 UAC1 FU `ID=2` 与易失 `HID 0x24`/BLE `F31`（`cm_sync=0`），显式刷盘单次 `HID 0x01`。

## 2. `.fot` 校验与防误标（E-10）

- 拦截误标 `"MOONDROP littlewhite"`（`1,701,412 B`, `MM3A-1.2.2.bin`）；导入/构建/刷写 fail-closed 必检：`857,088 B`（`0xD1400`, `1,674×512 B`）、`FOT\0`+`QUEN`、ROM Product ID `0xC6A3A868`、全量 CRC-16 + XRES 完整 + SHA-256，禁吞 `parse_xres` 错误或强行忽略。
- **全 5 端匿名自动下载官方 `1.2.5` 基线**：桌面 + Android + iOS 经 `mm3a-community::client::ota` 与 `services/official_firmware.rs` 拉取官方基线并本地合成 `v2-*`，**必须**过 E-10 过滤（含全产品 `name`/UUID 匹配，防 `EDGE2`/`MOCA` 混入）、SSRF 静态 CDN 白名单（`cdn.moondroplab.tech` ↔ `kaigai.cdn.moondroplab.tech`，重定向后二次校验）、2 MiB 有界读取、精确 `857,088 B` 与 SHA-256 硬锁定；缓存仅落本机应用目录，**严禁将专有 `.fot` 入库 Git**。

## 3. BLE `FF15` OTA 防变砖（ADR-005 / E-13 / E-15）

- `XCOD`（`NOR 0x002000..0x09A7FF`）单 Bank 无硬件救砖，仅开放 **BLE `FF15`**（`token=0xFFFFFFFF` 禁跨端续传）：① Auth `CC AA 55 EE 12 19 E4` 无回复；② `91 00 01` → 严检 `91 00 01 40 00`；③ 9 B Start `91 01 02 40 00 <token:u32 LE>` → 14 B 回复严检 `cursor==0`/`block==512`/`ready==1`，分片按 `min(244, peer_limit, local_mtu_payload)` 钳位（`<20 B` 拒）；④ `A0`/`20` `seq` 从 `2` 起 `mod 256`，默认流控 **`20 ms`**（搭配 macOS `1 s` 写卡顿自恢复与 `10 s` 写入硬超时），每块严检 `90 <blk_seq> <status>`（`blk_seq==(block_idx+2)&0xFF`），终块 1,674 严检 **`90 8B FF`**；⑤ 收到 `90 8B FF` 后独立不可取消任务保连 BLE **≥ 5 s** 绝不主动断连（原厂 `1.2.5` 首刷蓝灯常亮须长按旋钮 2–3 s 开机，`v2` Module D `sw_reset_kick(4)` 免按键冷启，E-17）。
- 刷前必经 GAIA `F0 CORE`、蓝牙模式、拔 USB-C、交流供电、`fsync` 回执，前端 5 项清单默认全未勾选；全链路永封有线 `MSC 0xF0`/`HID 0x3A`；上机前过 6 重静态+Unicorn（Check 1..8 + `Case U-01..U-07`/`U-09`/`U-10`/`U-12`/`U-RT`）门禁。
- **BLE `FF14` 懒订阅与切源稳态保护**：非 BT 背景态建链命中 Guard v2 `ATT 0x08` 时暂缓 `FF14` 订阅（仅强制 `1102`，进入蓝牙 OTA 前按需补订）；单次 `ble_timeout` 禁触发踢断与盲刷新。

## 4. 协议与身份安全（ADR-007）

- 蓝牙为 **Sony LDAC (`0x012D:0x00AA`)**（非 LHDC，E-04），USB 为 **UAC 1.0 24-bit/96 kHz**（非 UAC 2.0，E-05）。
- **两级 Fail-Closed 身份门控**：禁凭 `"MM3A"` 放行、禁 `HID 0x2C`（`"SN1234567890"`/`"SKU001"`, E-09）、`identity()==None` 必拒；USB 用 `verify_usb_device_fail_closed`（音量键加检 `verify_audio_output_ancestor_match`），BLE 用 `verify_ble_fail_closed`。
- 单拥有者串行+双检 `ActivationFence`；GET 前至多 **64 次非阻塞排空读**，严检 `buf[0..3]==[0x4B,0x80,cmd]`，不匹配返 `HidCommandCollision`。GAIA `F5` (`0x0A06`) 含 `pregain_be16`（`1/60 dB` 禁正）+ `XCOD+0x97AFC` 映射，20 B 仅限入站 BLE RX 不限 TX/RFCOMM (`240 B`)。
- `PRE_GAIN` 单位 `1/60 dB`（E-02），读回拒正且容差 `<= 5/256 dB` (`<= 0.03 dB`)；`HID 0x05`（E-11 清配对并关机）禁 `RawHid` 旁路并二次确认；`apply_peq_bands` 检 `0..=7` 唯一顺序、`duckPreGainOnEqWrite` 压 `-128.0 dB` 失败必恢复；双 `ACM8625S`（主右 `0x58`/副左 `0x5C`）禁单通道反相，仅按 `(MODE==7)^(LR_REVERSE!=0)` 换 `P04:0x20..0x2F`。

## 5. 持久/临时三层治理、固件边界与 `v2-debug` 护栏

- **三层策略与原子音量**：`switch_persistence_policy_for_track` 区分双模式（`persist=0` RAM / `1` NVRAM）、仅持久（`v2-lite` `LR_REVERSE`）与强制临时（冷启归零、零 Flash 写：`MonoDownmix`/`OffTimer`/`DebugAgentArm`/`muted`）；禁跨功能借道（`OffTimer` 不借 `AutoSleep`）；音量步进/静音直调原子原语（`HID 0x24`/`F31 op 0x04` 绝对、相对 `0xFE`、静音翻转 `0xFF 0x02`，`muted` 永不持久化）。
- **固件明确边界（零盲猜）**：USB `s2>=4 && s2>=4+in[3]`（含 `v2-lite` `HID 0x09` 与 `v2-debug` `0x3D`）；Classic SPP (`s2==0`) 入口归一化 `s1+=4`（E-25）；布尔严格 `0|1`；`HID 0x25`/`F31 op 0x06` 支持 `mode∈{0,1,2}`（`mode=2` VU 律动 `bit6=0x40` 与 `bit2=0x04` 严格互斥拒 `0x44`，`bri=0` 恒黑，`LED_STATE==1` 保留蓝牙配对蓝呼吸）；`HID 0x26` 仅 `len==0` 或 `page∈{0,1}` 禁静默回退（`bt_state` 为 `0x1005D9BE` 布尔 `0/1`）；`Guard v2 <= 12 B`（`F5 0x0A06` 放行 `15..=20 B`），非 BT 背景态放行严格 4 B 只读 `F0 CORE`（`op∈{0x01,0x04,0x05}`，`v2-lite` AUX/OPT/COAX 同放行，拒其它 `F0`/非 4 B）、`F23 SET` 同源幂等保原 `MODE`（防 USB `MODE 6` 误回写 `MODE 19` 重启控制器），`v2-full+` 下 BLE（`s2==1`）`F23 SET USB` 固件级原子置位独立易失位 `0x0002BBDF bit3`（0 Flash 写、零污染 `0x2BBE3`，切离 USB 模式即清）、拒 `F5 op==0` 与非 BT 背景态 `F31 op 0x0C..0x0E`；`F31 op 0x0E` 先回包再调非 TWS `0x1005E3E6(0xFF)`（E-25）；`0x021F02` 与一拖二清 `*(u16*)0x17E4E` LDAC bit 6；`v2_acm_init_unmute_gate` 统一重放平衡与单声道并强制归位 `P00:00=0`（E-26）。
- **切模式防杂音软静音抑制与高采样率时钟保真（`C18..C24`，E-21..E-28）、精细主音量（`C21`）与蓝牙抗干扰/一拖二真配对（全三档共 32 洞 / 96 锚点，`95/130/135` 补丁，`v2-r3`）**：4 张 `ACM8625S` 初始化表末（`0x08FB35`/`0x0909A1`/`0x09180D`/`0x092679`）改 `0x0E` 防提前 `Play`；`C18..C20` + `C22..C24` 经易失字节 `0x0002BBDF` 维护嵌套所有权 `POP_DEFER_UNMUTE`、`POP_ACM_MUTED`/`POP_ENTER_DEFER` 与 `POP_BLE_USB_KA_TMP`（`bit 3`，切离 `MODE ∈ {6, 19}` 或显式关 `usb_keepalive` 必清），强制 `0x0F→15 ms→0x0E` 幂等软静音斜坡、翻转 `v2_acm_i2s_reinit_safe` 时序并挂钩 `.hook_01d6fc` 至 `v2_audio_i2s_reset_preserve_sr`（保留 `SYS+0x52` 48k/96k/192k/176.4k 时钟、`0x4E592` 与 `0x142FC`）、补 4 路 Exit（含 SPDIF `0x01FA00`）软静音与 USB/AUX/SPDIF Enter 稳态延时（`25/40/30 ms`）、物理键常态跳过冗余重刷；`0x10027022`（`v2_pop_sr_set`）严禁在调用线程发 I2C 或改写 `0x2BBDF`，仅纯 RAM 静音数字 DAC 并在播放态跨速率变更时立即入队 `MSG 0x793` 交由 `main` 线程单线程安全重载 ACM + 重算 18 段 PEQ（E-22/E-24）；`v2_acm_init_unmute_gate`（`0x01DA88`）统一覆盖全部 6 路 `stock_acm_init_all` 唤醒路径的平衡/单声道重放与双片 `P00:00=0` 归位；`C21`（312 B）+ `C22`/`C24` 实现 `0..100`（`0.50 dB/步`）无表 `mulhu` 增益、旋钮 `±2` 且自动解静音、`persist=0` 真零磨损（`v2_set_vol_ram_only`）、UAC1 `GET_RES=0x0080` + `0x8000` 静音 + 静音态同步及双 NVRAM 回滚安全（`0x04 <= 16` + `0xE0..0xE1`）；全三档放宽 BLE 广播至 `200 ms`（`0x1005B46A`）并改 `ADV_IND` Flags `0x02→0x06`（`0x10092DFA`，E-28），`v2-full+` 解封 `0x1005CCB0` 扫描门禁、以 `0x2BBF1 bit4` (`V2_RUN_BT_PAIR2`) + `0x1005B1A0` 实现 1/2 态一次性配对发现、以 `v2_bt_enter_pairing_safe` 取代误指 HFP `0x1005CF2A` 的 `bt_send_msg(0x0C)`（GAIA F31 op `0x0C` 先发 ACK 再执行）、同步 `0x21748`、支持热切一拖二即时重算 `0x40ACC` 与停栈 `0x4003E==0` 守卫；全局钩住 `0x1002474A` 同步解静音；`NVRAM[0xEB]` 为 `PROMPT_MUTE` 唯一真相源，`.hook_0236d6` 先检 `PROMPT_MUTE` 再处理 `0x4E550` 并将提示音/BT 铃声按 `(v*100+8)>>4` 缩放至 `0..100`（E-23）；改 `C18..C24` 必过非桩化 Unicorn `Case U-09`（T-01..T-17）、`Case U-12`、`checks_w166_remediation` 与 `U-MP-1..U-MP-6`。
- **`v2-debug` `C10` I2C 双层护栏与 `C15` EP0 追踪（仅 `v2-debug`，`v2-lite`/`v2-full` `C7`/`C10`/`C15` 全零）**：`HID 0x3D sub 0x80/0x81` 受 `HID 0x3E sub 0` 武装门控；同步拦截 `reg==0x00` 切页、闭区间重叠、`P05..P09`/`P04:0x8C..0xFF`/`P0A:0x00..0x77`/`P0C:0xD4..0xFF`/`P0D`/`P0E:0x00..0x27` DRC、`P01:0x02`、`P00:0xFC..0xFE`、`P00:0x0F/0x10 > 0xCF`、`P04:0x20..0x2F` 原子 16 B（`0<=ch1<=0x00B4CE08` 免疫 `INT32_MIN` 且 `ch2==-ch1`）、`P04:0x7C..0x83` 原子 8 B（`0<=bal_ch1<=0x00800000` 且 `bal_ch2==bal_ch1`）；写后必读 `HID 0x3E sub 1` 核验 `0xD1`/`0xDE`/`0xDF`，快照先读 `RingLog` 再 `sub 2` peek 防 `0xE2` 冲刷；`C15` 挂钩 `0x1000DA08`/`0x1000DCE4` 仅武装入环 `0xC1..0xC4`/`0xCE`（未武装 0 写）。

## 6. 固件与声学安全最高标准（永久适用于所有后续迭代）

- **E-20 永久禁令**：原厂 `1.2.5` `stock_peq_calc_biquad`（`0x10026178 -> 0x1002672C -> 0x100262B8`）遇 `type_internal > 4`（含 `FilterType::Off = 0xFF`）会产出 `0.0/0.0 = NaN -> [0x7FFFFFFF; 5]`（极点 `z = +16.944`，`0.1 ms` 爆直流轨）。硬件段 `0..7`（共享 `NVRAM Page 8 0x800`）全栈严禁编出或落盘 `FilterType::Off (0xFF)`，禁用槽位统一编码为三轨通用 `Peaking 1000 Hz, Q=0.75, 0.0 dB`；`v2-lite`/`v2-full`/`v2-debug` 全三档共享 `v2_peq_biquad_safe` 与 `peq_cm_save_800_safe`（`0x0269A2`，清洗 `<24000 Hz` / `|gain|<=24 dB`）护栏；USB `Stock125` 严禁向 `HID 0x23` 写 `-128 dB` 落盘 Flash。
- **零跨轨遗毒红线**：任何触及共享 NVRAM（如 `Page 0 0x04/0x0C/0xF3/0xF7`、`Page 8 0x800`）的固件补丁或主机协议修改，**必须证明在直接回滚未打补丁的官方 `1.2.5` 真二进制后零发散、零静音砖、零功能损坏**；降级/回滚 `Stock 1.2.5` 或 `v2-lite` 前强制执行 Pre-Rollback NVRAM 清洗并切回 `Monitor (0x00)`。
- **真实信号/数学稳定红线**：任何涉及 DSP/PEQ/Biquad/DRC/ACM8625S/音频通路的改动，禁止只做“字段能读回”的浅层测试，**必须在 Unicorn 真二进制仿真中同时通过：① 全极点严格在单位圆内（`|z| < 0.9999`）② 4,096 采样点时域冲激与噪声差分方程零发散/零 DC 漂移 ③ 跨轨 NVRAM 脏数据回灌官方 `1.2.5` 冷启测试（`U-10`）**。
- **连续多轮 OTA 红线**：任何涉及 OTA/Flash/boot_page/XRES 的改动，必须通过真实 2 MB NOR Flash 三轮连续升降级（`1.2.5 -> v2 -> 1.2.5 -> 1.2.5`）全量 CRC 与校准保留仿真。
