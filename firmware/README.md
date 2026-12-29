# MOONDROP MM3A 统一自定义固件 v2 / v2.1 工程与离线仿真门禁

本目录存放面向 **水月雨 MOONDROP MM3A（`MD-SP-007`，主控 Bluetrum `BT8961B` + 双至盛 `ACM8625S`）** 的 RV32IMC 汇编补丁源码工程、声明式 Profile 配置、离线 `.fot` 容器工具与 Unicorn RV32IMC 仿真验证套件。

> **官方二进制隔离约定**：官方 `.fot` 固件与编译产物属于专有二进制文件，**严禁**提交进本仓库（`.gitignore` 已忽略 `firmware/assets/`、`firmware/out/` 与 `*.fot`/`*.bin`/`*.elf`/`*.o`）。运行构建或仿真时，请通过 `--firmware-dir` / `--baseline` 或环境变量 `MM3A_OFFICIAL_FW_DIR` 只读引用本地官方 `MM3A-1.2.{3,4,5}.fot` 目录。

## 固件分级路线（`v2-lite` / `v2-full` / `v2-debug`）

| 档位           | `v2_profile_id` | 包含范围                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | 启用洞位                                                   | 风险级别              |
| -------------- | :-------------: | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------- | --------------------- |
| **`v2-lite`**  |       `1`       | `mm3a-switch` 基础（`HID 0x2D` / `GAIA F23` / `Mode 19→6` / 背景保活）+ **Module A**（13 B 原地恢复 UAC1 Feature Unit `ID=2`）+ **Module B 核心**（`msg 0x794` 零 Flash 磨损、`0x01`/`0x04` 显式落盘、`HID 0x30` Hub `Gu()` 修复与 `0x1001D6DA` 重初始化、静态禁休眠）+ **Module D**（250 ms OTA WDT + `v2_ota_disc_guard` 防蓝灯死机）                                                                                                                                  | `R1, C1, C2, C3, C5, M1..M5`（保留 `R0/C4/C6/C7/C8` 全零） | **低**                |
| **`v2-full`**  |       `2`       | `v2-lite` 全部能力 + **动态休眠**（`R0` RAM 门控 + `0x39`/`0x2A`）+ Page 0 `0xC0..0xCF` `v2_cfg_t` CRC-8 原子配置 + `0x24` 易失主音量、`0x25` WS2812B 调光与 24-bit RGB、`0x26` 24 B 快照（`page=0/1`）、`0x29` 开机默认源、`0x2E` E-08 读回修复 + **Guard v2**（`C4`）与 **GAIA F31**（`C6`，`<= 20 B`）+ **`v2.1` 扩展**（`0x3B` VU/SR/BT 遥测、`0x3C` 游戏低延迟/远程配对/不关机清 PDL/一拖二 Labs 强制 LDAC 互斥、`0x3D` 0.05 dB 衰减平衡与一键单声道 `-3 dB` 下混） | `R0, R1, C1..C6, C8, M1..M5`（保留 `C7` 全零）             | **低–中**             |
| **`v2-debug`** |       `3`       | `v2-full` 全部能力 + **`C7` 按需 RAM 诊断代理**（`HID 0x3E`：开机默认休眠态 `v2_debug_armed=0`，显式激活后支持环形日志与 4 个白名单安全 RAM 窗口只读快照，严格拒绝 MMIO 与越界地址）                                                                                                                                                                                                                                                                                     | 全部 15 洞位                                               | **低–中（按需触发）** |

> **显式非目标（永久红线）**：`XCOD` 为单 Bank 原地覆写且 3 KB `boot_loader.bin` 无 USB/UART/按键救砖代码。本工程**永久封锁有线 USB 刷机（`HID 0x3A` / `MSC 0xF0`，E-15）**，严禁引入 18–26 段非对称箱体 EQ、夜间模式 3 段 MB-DRC 与 3 ms 无静音热切混音器（L/R 互换恒调原厂 `0x1001D6DA`）。

## RV32IMC 汇编源码与链接布局（`firmware/patches/`）

- `firmware/patches/ld/stock_125_symbols.ld`：原厂 `1.2.5` RAM / XIP 权威符号地址表。
- `firmware/patches/ld/v2_layout.ld`：严格按 VMA 升序排列的洞位与钩子链接脚本，所有洞位运行时地址严格对齐 `firmware/baselines/manifest.json`。
- `firmware/patches/src/`：
  - `v2_common.inc`：`R1` 32 B RAM 镜像、`SYS` 偏移、`v2_cfg_t` 标志位与 `ACM8625S` Q9.23 常量；
  - `module_d_ota.S`：Module D `C3` `v2_ota_disc_guard`（位于 `lock_code_fota [0x1001B200, 0x1001BC00)` 内）与 `250 ms` WDT；
  - `module_b_ram_sleep.S`：`v2-lite` 静态禁休眠钩子 / `v2-full+` `R0` 动态休眠门控；
  - `module_b_core.S`：`C2` `msg 0x794` 零磨损门控、BT 断连超时、CRC-8/SMBUS、冷启 NVRAM 恢复、默认源覆盖与 WS2812B 滤波；
  - `module_b_shared.S`：`C5` `HID 0x30` 修复、GAIA F30 同步、`v2_set_lr_reverse` / `v2_set_auto_sleep` 与配置短读助手；
  - `module_b_hid.S`：`C1` HID 低位/高位分发器（硬拒 `0x3A`）与 `0x24`/`0x25`/`0x26`/`0x29`/`0x2A`/`0x2E`/`0x39`；
  - `mm3a_switch_{guard,usb,gaia,keepalive}.S`：`M1..M5` 输入源切换、Mode `19→6`、GAIA F23 与后台保活；
  - `module_c_guard_v2.S` / `module_c_gaia_f31.S`：`C4` Guard v2 白名单与 `C6` GAIA `F31`（`0x3E`/`0x3F`，`op 0x01..0x09` 严格 `<= 20 B`）；
  - `module_v21_ext.S`：`C8` `v2.1` `HID 0x3B` / `0x3C` / `0x3D` 扩展；
  - `module_debug.S`：`C7` `v2-debug` `HID 0x3E` 按需 RAM 诊断代理。

## 零冲突代码洞（Cave）与 NVRAM 布局

- 全部 15 个洞位唯一真相源：`firmware/baselines/manifest.json`（含 `M4` `0x01EE80..0x01EFEB` 364 B）。
- NVRAM `v2_cfg_t` 位于 Page 0 空闲区 `0xC0..0xCF`（16 B，魔数 `0x3256 ("V2")`，`schema_ver=1`，CRC-8/SMBUS `poly 0x07`）。刷回原厂 `1.2.5` 时自动忽略该区域，零副作用。
- 可选 **`--xres-silent-pack`**（默认关闭）：仅原地改写 `XRES.bin` 163 项目录表中 7 个提示音条目（`en_connected/disconnect/max_vol/mode_change/pairing/poweroff/poweron.mp3`）重定向至 `en_aux_mode.mp3`（`0x11003240, 160 B`），严格校验 163 项顺序与 `hifi4_iram.bin`（`0x1BF60`）/`hifi4_sram.bin`（`0x1C580`）零位移。

## 工具链与常用验证命令

- **`firmware/tools/build_patch.py`**：调用 `clang --target=riscv32 -march=rv32imc -mabi=ilp32` + `ld.lld` + `llvm-objcopy` 编译声明式 Profile，执行 6 重静态安全门禁，支持 `--xres-silent-pack` 与 `--export-bundle <bundle.json>`（导出与 Rust `mm3a-fot::patcher` `PatchBundleSpec` 对齐的确定性纯 JSON 补丁包）。
- **`firmware/tools/mm3a_unicorn_verify.py`**：Unicorn RV32IMC + Capstone 离线仿真门禁，覆盖原厂 **Check 1..5** 与补丁 **Case `U-01..U-06` + `U-RT`（1,674 块双槽往返 + XRES 静音包校验）**。
- **`firmware/tools/test_firmware_tools.py`**：纯离线 `unittest` 回归套件（零官方固件依赖）。

```bash
# 1. 纯离线校验全部 Profile、语法与单元测试
python3 -m py_compile firmware/tools/*.py
python3 firmware/tools/build_patch.py --validate-profiles
python3 -m unittest discover -s firmware/tools -p 'test_*.py' -v

# 2. 导出确定性 PatchBundleSpec 纯 JSON 补丁包（供 Rust mm3a-fot::patcher 离线使用，无需官方 .fot）
python3 firmware/tools/build_patch.py \
  --profile firmware/patches/profiles/v2-full.toml \
  --export-bundle /tmp/mm3a-v2-full-bundle.json

# 3. 基于本地官方 MM3A-1.2.5.fot 构建各档位镜像（产出仅放 /tmp，严禁入库）
python3 firmware/tools/build_patch.py \
  --profile firmware/patches/profiles/v2-full.toml \
  --baseline /path/to/official/MM3A-1.2.5.fot \
  --out /tmp/mm3a-v2-full.fot \
  --manifest-out /tmp/mm3a-v2-full.json

# 可选 XRES 静音包构建
python3 firmware/tools/build_patch.py \
  --profile firmware/patches/profiles/v2-full.toml \
  --baseline /path/to/official/MM3A-1.2.5.fot \
  --out /tmp/mm3a-v2-full-silent.fot \
  --xres-silent-pack

# 4. 运行原厂 Check 1..5 与补丁 Case U-01..U-06 + U-RT 全量 Unicorn 仿真
MM3A_OFFICIAL_FW_DIR=/path/to/official \
  .venv/bin/python firmware/tools/mm3a_unicorn_verify.py --require-firmware
MM3A_OFFICIAL_FW_DIR=/path/to/official \
  .venv/bin/python firmware/tools/mm3a_unicorn_verify.py \
    --require-firmware \
    --patched-fot /tmp/mm3a-v2-full.fot \
    --profile v2-full \
    --silent-fot /tmp/mm3a-v2-full-silent.fot
```

任何 `.fot` 补丁在全部静态洞位/CRC 检查与 Unicorn RV32IMC 仿真门禁（Check 1..5 + Case `U-01..U-06` + `U-RT`）以退出码 `0` 通过前，均严禁发布或刷入真机。
