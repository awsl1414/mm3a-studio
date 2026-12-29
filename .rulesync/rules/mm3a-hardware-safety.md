---
root: false
targets: ["cursor", "antigravity-cli", "codexcli"]
description: "MM3A 硬件协议、Flash 寿命、OTA 防变砖与勘误铁律（不可违背）"
globs: ["crates/**", "firmware/**", "docs/HARDWARE_PROTOCOL_SPEC.md", "api/**"]
---

# MM3A 硬件安全与协议红线

任何涉及 USB HID、BLE GAIA、UAC1、NVRAM、`.fot` 容器、OTA 刷机或 DSP 寄存器的代码与文档，**必须**严格遵守本文件与 `docs/HARDWARE_PROTOCOL_SPEC.md`（含勘误 E-01..E-16）。

## 1. SPI NOR Flash 寿命保护铁律（ADR-002 / E-06）

- BT8961B **内置 16 Mbit (2 MB) SPI NOR Flash**，不可更换。
- 在**原厂 `1.2.5`** 上，`HID 0x01`/`0x04` 实为 No-op，而**每次数值变化的 `HID 0x23` (`PRE_GAIN`) 写入都会立即调用 `cm_save_page` (`0x1003061E`) 擦写 Flash**！
- **硬性禁令**：在原厂 `1.2.5` 上**严禁**默认开放高频拖动 `HID 0x23` 音量滑块或媒体键连按；`PRE_GAIN` 仅限低频 PEQ 防削波余量（严格钳位 **`[-128.0, 0.0]` dB**，绝不允许正值 `+12 dB`，E-07）。
- 在自定义固件 `v2` 上，优先通过 **13 B 原地恢复的 UAC1 Feature Unit `ID=2`** 与易失主音量 `HID 0x24` / BLE F31 调音量（`cm_sync = 0` 零即时写盘）。

## 2. 固件容器校验与防误标铁律（E-10）

- 官方目录曾将高通芯片 `"MOONDROP littlewhite"` 固件（`1,701,412 B`）误标为 `MM3A-1.2.2.bin`。
- 任何固件导入、下载、构建或刷写入口，**必须**同时校验：
  1. 精确文件大小：**`857,088` 字节（`0xD1400`, `1,674 × 512 B`）**；
  2. 文件头魔数 **`FOT\0`** 与 Boot Tag **`QUEN`**；
  3. ROM Product ID **`0xC6A3A868`**；
  4. `XCOD` / `XRES` / `region_table` / FOT Header 全量 CRC-16 与 SHA-256。
- 任一项不符立即 fail-closed 拒绝，严禁跳过或提供“强行忽略校验”开关。

## 3. OTA 刷机防变砖红线（ADR-005 / E-13 / E-15）

- **`XCOD` (`NOR 0x002000..0x09A7FF`) 为单 Bank 原地覆写**，`boot_loader.bin` 无 USB/UART/按键救砖代码。
- **主推通道**：仅开放 **BLE `FF15`** 安全刷机向导（Classic SPP `00001101` Token 为 `MD5[:4]`，与 BLE `SHA256[:4]`/`0xFFFFFFFF` 不可跨端续传；桌面端默认使用 `0xFFFFFFFF` 强制全新会话）。
- **蓝灯死机防线**：收到终块确认 **`90 8B FF`** 后，主机端**必须保持 BLE 连接 ≥ 5 秒**，绝不可主动断开连接；仅允许在稳定蓝牙模式、拔掉 USB-C 线、交流供电稳定且已 `fsync` 写入刷机回执后发起刷写。
- **封锁有线 USB 刷机**：严禁在日常版（`v2-lite` / `v2-full`）开放 `MSC 0xF0` 或 `HID 0x3A` 有线刷机。
- **仿真门禁**：任何固件补丁发布或上真机前，必须 100% 通过 `firmware/tools/` 的 Python + Unicorn RV32IMC 离线回归（含往返解包重打包校验）。

## 4. 协议实现与设备身份安全铁律（ADR-007）

- **真实硬件规格**：蓝牙编解码为 **Sony LDAC (`0x012D:0x00AA`)**（非手册误印的 LHDC，E-04）；USB 为 **UAC 1.0 24-bit/96 kHz**（非 UAC 2.0，E-05）。
- **Fail-Closed 物理身份门控**：禁止仅凭设备名包含 `"MM3A"` 放行写入；禁止用原厂占位符 `HID 0x2C` (`"SN1234567890"`/`"SKU001"`, E-09) 或 GAIA `0x0003` 区分多机。
- **防串包与严格匹配**：`HID 0x4B` 无校验和、无序号，单机同一时刻仅允许一个拥有者串行访问；每次 GET 前最多执行 **64 次非阻塞排空读**，回复须严格核对 `buf[0]==0x4B && buf[1]==0x80 && buf[2]==cmd`（并按能力表核对 `len`）。
- **量化与高危操作警示**：
  - `PRE_GAIN` 内部存储单位为 **`1/60 dB`**（非 `1/10 dB`, E-02），读回比对允许量化偏差 `≤ 0.03 dB`。
  - `HID 0x05` 实际会**清空蓝牙配对表并立即关机**（非重置 PEQ, E-11），UI 必须二次确认并明确告知副作用。
  - 写入多段 PEQ (`0x09`) 时遵循官方 `duckPreGainOnEqWrite` 防爆音规程（先压低 `-128.0 dB` → 写段 → 恢复钳位后的余量）。
  - 双 `ACM8625S` 分频安全：绝不可单独反相 Ch1（高音）或 Ch2（低音），仅允许按 `(MODE == 7) ^ (LR_REVERSE != 0)` 交换 Page `0x04` (`0x20..0x2F`) 输入混音器。
