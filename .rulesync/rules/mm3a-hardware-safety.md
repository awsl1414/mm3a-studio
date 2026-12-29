---
root: false
targets: ["cursor", "antigravity-cli", "codexcli"]
description: "MM3A 硬件协议、Flash 寿命、OTA 防变砖与勘误铁律（不可违背）"
globs: ["crates/**", "firmware/**", "docs/HARDWARE_PROTOCOL_SPEC.md", "api/**", "apps/studio/**"]
---

# MM3A 硬件安全与协议红线

任何涉及 USB HID、BLE GAIA、UAC1、NVRAM、`.fot` 容器、OTA 刷机、前端安全向导或 DSP 寄存器的代码与文档，**必须**严格遵守本文件与 `docs/HARDWARE_PROTOCOL_SPEC.md`（含勘误 E-01..E-16）。

## 1. SPI NOR Flash 寿命保护铁律（ADR-002 / E-06）

- BT8961B **内置 16 Mbit (2 MB) SPI NOR Flash**，不可更换。
- 在**原厂 `1.2.5`** 上，`HID 0x01`/`0x04` 实为 No-op，而**每次数值变化的 `HID 0x23` (`PRE_GAIN`) 写入都会立即调用 `cm_save_page` (`0x1003061E`) 擦写 Flash**！
- **硬性禁令**：在原厂 `1.2.5` 上**严禁**开放高频拖动 `HID 0x23` 音量滑块或媒体键连按（前端 + Tauri + `mm3a-core` 三层硬锁止并返回 `FLASH_PROTECTION_BLOCKED`）；`PRE_GAIN` 仅限低频 PEQ 防削波余量（最小间隔 `>= 500 ms`，严格钳位 **`[-128.0, 0.0]` dB**，绝不允许正值 `+12 dB`，E-07）。
- 在自定义固件 `v2` 上，优先通过 **13 B 原地恢复的 UAC1 Feature Unit `ID=2`** 与易失主音量 `HID 0x24` / BLE F31 调音量（`cm_sync = 0` 零即时写盘）；`v2` 显式刷盘仅发**单次** `HID 0x01`。

## 2. 固件容器校验与防误标铁律（E-10）

- 官方目录曾将高通芯片 `"MOONDROP littlewhite"` 固件（`1,701,412 B`）误标为 `MM3A-1.2.2.bin`。
- 任何固件导入、下载、构建或刷写入口，**必须**同时校验：
  1. 精确文件大小：**`857,088` 字节（`0xD1400`, `1,674 × 512 B`）**；
  2. 文件头魔数 **`FOT\0`** 与 Boot Tag **`QUEN`**；
  3. ROM Product ID **`0xC6A3A868`**；
  4. `XCOD` / `XRES` / `region_table` / FOT Header 全量 CRC-16、XRES 目录完整性与 SHA-256。
- 任一项不符立即 fail-closed 拒绝，严禁静默吞掉 `parse_xres` 错误或提供“强行忽略校验”开关。

## 3. OTA 刷机防变砖红线（ADR-005 / E-13 / E-15）

- **`XCOD` (`NOR 0x002000..0x09A7FF`) 为单 Bank 原地覆写**，`boot_loader.bin` 无 USB/UART/按键救砖代码。
- **主推通道与精确线协议**：仅开放 **BLE `FF15`** 安全刷机向导（桌面默认 `token = 0xFFFFFFFF` 全新会话，禁止跨端续传）：
  1. Auth `CC AA 55 EE 12 19 E4` **无设备回复**；
  2. Version Query `91 00 01` → 严格校验 `91 00 01 40 00`；
  3. Start 为 **9 字节** `91 01 02 40 00 <token:u32 LE>` → 解析 **14 字节**回复并校验 `cursor == 0`、`block == 512`、`ready == 1` 且按 `min(244, peer_limit, local_mtu_payload)` 钳位分片载荷（`< 20 B` 拒绝）；
  4. 数据分片 `A0`/`20` 的 `seq` 从 **`2`** 起按片 `mod 256` 递增；每块严格核对 `90 <blk_seq> <status>` 且 `blk_seq == (block_idx + 2) & 0xFF`，第 1,674 块严格匹配终块确认 **`90 8B FF`**；
  5. **蓝灯死机防线**：收到 **`90 8B FF`** 后，主机端**必须通过独立不可取消任务保持 BLE 连接 ≥ 5 秒**，绝不可主动断连；刷前必经 GAIA `F0 CORE` 核验、稳定蓝牙模式、拔掉 USB-C 线、交流供电稳定确认与 `fsync` 刷机回执落盘；前端 5 项安全确认清单必须**全部默认未勾选**。
- **封锁有线 USB 刷机**：协议编码层、调试入口、`manifest.json`、`build_patch.py` 与前端 UI 永久封锁 `MSC 0xF0` 与 `HID 0x3A`。
- **仿真门禁**：任何固件补丁发布或上真机前，必须 100% 通过 `firmware/tools/` 的 6 重静态门禁与 Unicorn RV32IMC 离线回归。

## 4. 协议实现与设备身份安全铁律（ADR-007）

- **真实硬件规格**：蓝牙编解码为 **Sony LDAC (`0x012D:0x00AA`)**（非 LHDC，E-04）；USB 为 **UAC 1.0 24-bit/96 kHz**（非 UAC 2.0，E-05）。
- **两级 Fail-Closed 物理/BLE 身份门控**：禁止仅凭名称含 `"MM3A"` 放行；禁止用占位符 `HID 0x2C` (`"SN1234567890"`/`"SKU001"`, E-09) 区分多机；`identity() == None` 强制拒绝（严禁 Fail-Open）。USB 常规控制校验 `verify_usb_device_fail_closed`，仅桌面音量键拦截额外校验 `verify_audio_output_ancestor_match`；BLE 强制 `verify_ble_fail_closed`。
- **防串包、并发与精确线协议**：
  - `HID 0x4B` 无校验和、无序号，单机同一时刻仅允许单拥有者串行访问并双检 `ActivationFence`；每次 GET 前最多执行 **64 次非阻塞排空读**，回复严格核对 `buf[0]==0x4B && buf[1]==0x80 && buf[2]==cmd`，遇到命令号不匹配立即返回 `HidCommandCollision`（禁止静默降级）。
  - **BLE GAIA `F5` (`0x0A06`)**：单段载荷必含 `pregain_be16`（`1/60 dB`，禁止正增益）并走 `XCOD+0x97AFC` 滤波器映射表；`20 B` 截断上限仅约束入站 BLE RX，绝不可限制下行 TX 通知或 Classic RFCOMM（`240 B`）。
- **量化与高危操作警示**：
  - `PRE_GAIN` 内部存储单位为 **`1/60 dB`**（E-02），读回比对必须先拒绝正值且量化容差 `<= 5/256 dB`（`<= 0.03 dB`）。
  - `HID 0x05` 会**清空蓝牙配对表并立即关机**（E-11），协议层禁止经通用 `RawHid` 旁路，仅允许带显式确认类型的专用构造器且 UI 二次确认。
  - `apply_peq_bands` 必须前置校验 `0..=7` 唯一顺序，严格遵循 `duckPreGainOnEqWrite`（先压低 `-128.0 dB` → 写 8 段 → 恢复余量），中途任何失败必须自动恢复原 `PRE_GAIN` 绝不遗留 `-128 dB` 静音。
  - 双 `ACM8625S` 分频安全：绝不可单独反相 Ch1（高音）或 Ch2（低音），仅允许按 `(MODE == 7) ^ (LR_REVERSE != 0)` 交换 Page `0x04` (`0x20..0x2F`) 输入混音器；主右箱地址 `0x58`、副左箱地址 `0x5C`。
