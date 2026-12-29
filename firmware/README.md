# MOONDROP MM3A 统一自定义固件 v2 工程与离线仿真门禁

本目录存放面向 **水月雨 MOONDROP MM3A（`MD-SP-007`，主控 Bluetrum `BT8961B` + 双至盛 `ACM8625S`）** 的固件补丁规格、离线 `.fot` 容器工具与 RV32IMC Unicorn 仿真验证套件。

> **官方二进制隔离约定**：官方 `.fot` 固件属于版权二进制文件，**严禁**提交进本仓库（`.gitignore` 已忽略 `firmware/assets/` 与 `*.fot`）。运行离线验证时，请通过 `--firmware-dir` 或环境变量 `MM3A_OFFICIAL_FW_DIR` 指定本地存放的官方 `MM3A-1.2.3.fot`、`MM3A-1.2.4.fot`、`MM3A-1.2.5.fot` 目录。

## 固件分级路线（`v2-lite` / `v2-full` / `v2-debug`）

| 档位                                         | 目标场景                 | 包含范围                                                                                                                                                                                                                                                                                                       | 风险级别                  |
| -------------------------------------------- | ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------- |
| **[`v2-lite`](patches/v2-lite/README.md)**   | 日常主力首发（推荐首刷） | `mm3a-switch` 基础 + **Module A**（13 B 原地恢复 UAC1 Feature Unit `ID=2` 解锁原生系统音量键）+ **Module B 核心**（修复 `HID 0x23` Flash 磨损、`0x01`/`0x04` 真落盘、修复 `HID 0x30` L/R 互换）+ **Module D**（250 ms OTA WDT + iCache 锁定防蓝灯死机）+ 静态禁休眠                                            | **低**                    |
| **[`v2-full`](patches/v2-full/README.md)**   | 全平台完整旗舰版         | 在 `v2-lite` 基础上，以动态 NVRAM 自动休眠（`HID 0x39`/`0x2A` + RAM 门控 `R0`）取代静态禁休眠，加入 Page 0 `0xC0..0xCF` 原子配置 `v2_cfg_t`、`0x24` 真主音量、`0x25` 24-bit WS2812B 灯光、`0x26` 24 B 快照、`0x29` 开机配置、`0x2E` 读回修复、BLE Guard v2（`C4`）与 GAIA Feature `31`（`C6`，严格 `<= 20 B`） | **低–中**                 |
| **[`v2-debug`](patches/v2-debug/README.md)** | 免拆机在线调试扩展       | 面向不拆机场景的按需 RAM 级调试通道：环形日志缓冲拉取、双 `ACM8625S`（`0x58`/`0x5C`）I2C 寄存器只读/受控读写、RAM 快照、USB EP0 请求追踪，以及只读 VU 遥测（`0x26 page=1` / `0x3B`）与 60/80 ms 蓝牙低延迟探针（`0x3C`）                                                                                       | **低–中（按需内存触发）** |

> **显式非目标（严禁纳入）**：因 `XCOD` 为单 Bank 原地覆写且 3 KB `boot_loader.bin` 无 USB/UART 救砖代码，本工程**严禁开放有线 USB 刷机（MSC SCSI `0xF0` / HID `0x3A`）**，亦暂不纳入 3 ms 无静音热切声道、18–26 段非对称箱体 EQ 与夜间三段 MB-DRC。

## 零冲突代码洞（Cave）分配总表（相对 `1.2.5/XCOD.bin`）

所有代码洞均已校验为 100% 全零（`0x00`）、4 字节对齐、与 `mm3a-switch v1.1.0`（`M1..M5`）零重叠，且严格避开活跃 RAM BSS 区间（`0x03400..0x0AF87`）。

| 洞编号      | 归属                  | `XCOD` 偏移范围                                       | 运行时虚拟地址              |    容量 | 用途                                                                                         |
| ----------- | --------------------- | ----------------------------------------------------- | --------------------------- | ------: | -------------------------------------------------------------------------------------------- |
| **R0**      | `v2-full`（RAM）      | `0x00AF90..0x00AFDF`                                  | `0x0002BB90..0x0002BBDF`    |    80 B | RAM 重定位 `sleep_tick_gate` 与动态超时加载器                                                |
| **R1**      | `v2`（RAM 镜像）      | `0x00AFE0..0x00AFFF`                                  | `0x0002BBE0..0x0002BBFF`    |    32 B | 16 B `v2_cfg_ram` NVRAM 镜像 + 16 B 易失状态标志                                             |
| **C1**      | `v2`（Module B HID）  | `0x00BE2C..0x00BFFF`                                  | `0x1000BE2C..0x1000BFFF`    |   468 B | HID `0x01`/`0x04`/`0x24`/`0x25`/`0x26`/`0x29`/`0x2A`/`0x2E`/`0x39`（Module A 占 **0 字节**） |
| **C2**      | `v2`（Module B 核心） | `0x019A14..0x019BFF`                                  | `0x10019A14..0x10019BFF`    |   492 B | `msg 0x794` 磨损门控、BT 断连超时、开机 NVRAM 恢复、LED 滤波、CRC-8 保存                     |
| **C3**      | `v2`（Module D OTA）  | `0x01BA08..0x01BBFF`                                  | `0x1001BA08..0x1001BBFF`    |   504 B | **位于 `lock_code_fota` `[0x1001B200, 0x1001BC00)` 内**：`v2_ota_disc_guard`                 |
| **M1–M5**   | `mm3a-switch`         | `0x1C860`, `0x1CA60`, `0x1EE70`, `0x1EE80`, `0x242E0` | `+0x10000000`               | 1,026 B | 完整保留 `mm3a-switch v1.1.0` 防火墙、HID `0x2D`、GAIA F23、USB Mode `19→6`、后台保活        |
| **C4 / C5** | `v2-full`             | `0x01C960..0x01C9FF` / `0x01CB28..0x01CBFF`           | `0x1001C960` / `0x1001CB28` |   376 B | Guard v2 白名单（`F23/F30/F5/F31`）+ HID/GAIA 共享写入与快照构建                             |
| **C6**      | `v2-full`（GAIA F31） | `0x065BF8..0x065DFF`                                  | `0x10065BF8..0x10065DFF`    |   520 B | 统一 BLE/SPP GAIA Feature `31`（`0x3E`/`0x3F`，单包严格 `<= 20 B`）                          |
| **C7 / C8** | `v2-debug` 预留       | `0x01B038..0x01B1FF` / `0x04271C..0x0428FF`           | `0x1001B038` / `0x1004271C` |   940 B | 免拆机调试代理（环形日志、`ACM8625S` I2C 读写、RAM/EP0 窥探）预留空间                        |

### NVRAM 持久配置区（Page 0 `0xC0..0xCF`，16 字节原子结构）

`v2_cfg_t` 占用 Page 0 经核实完全空闲的 `0xB4..0xE1` 区间内 16 字节，含魔数 `0x3256 ("V2")`、`schema_ver = 1` 与 CRC-8/SMBUS（`poly 0x07`）。刷回原厂 `1.2.5` 时会自动忽略该区域，零副作用。

## 单 Bank `XCOD` 防变砖红线

> **强制红线**：仅 4 KiB Boot Page（`NOR 0x0000` / `0x1000`）支持乒乓双槽；**`XCOD`（`NOR 0x002000..0x09A7FF`）在 OTA 期间为单区原地覆写**，且 `boot_loader.bin`（`3,072 B`）**不含任何 USB/UART/按键救砖代码**！
>
> 1. `v2-lite` / `v2-full` 绝不修改 `boot_loader.bin`、`boot_header.bin`、`INFO`（`0x100..0x23C`）或 `XRES.bin`。
> 2. 仅允许在稳定蓝牙模式（常亮蓝灯）、拔掉 USB-C 线、供电稳定时通过 BLE `FF15`（或 Classic SPP）刷写。
> 3. 从原厂 `1.2.5` 升级时，收到终块确认 `90 8B FF` 后**必须保持 BLE 连接 `>= 5,000 ms` 不主动断连**（升级到含 Module D 的 v2 后固件端自动根治）。
> 4. 免拆机调试实验必须坚持**“开机默认不激活，仅由主机按需在 RAM 中触发”**，断电重启即回到安全稳态。

## 离线工具与 Unicorn 仿真门禁

- **`firmware/tools/mm3a_fot_tool.py`**：纯 Python 3 标准库 `.fot` / `XRES.bin` 校验、解包、无损重打包与对比工具（生产环境在 `crates/mm3a-fot` 与 `mm3a-cli` 已有纯 Rust 实现）。
- **`firmware/tools/mm3a_unicorn_verify.py`**：基于 Unicorn RV32IMC + Capstone 的 5 项离线实证仿真套件（`.fot`/`XRES` 完整性、双 `ACM8625S` 分频安全证明、`HID 0x4B` `1/60 dB` 与 `0x794` Flash 磨损证明、原厂 BLE GAIA F30/F5、13 字节 UAC1 Feature Unit `ID=2` 恢复与 17 档 EP0 实测）。

```bash
# 指定本地官方固件目录运行完整离线仿真
MM3A_OFFICIAL_FW_DIR=/path/to/official/firmware \
  python3 firmware/tools/mm3a_unicorn_verify.py --verbose
```

任何 `.fot` 补丁在全部静态洞位/CRC 检查与 Unicorn RV32IMC 仿真门禁以退出码 `0` 通过前，均严禁发布或刷入真机。
