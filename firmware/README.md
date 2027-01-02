# MOONDROP MM3A 统一自定义固件 v2 / v2.1 工程与离线仿真门禁

本目录存放面向 **水月雨 MOONDROP MM3A（`MD-SP-007`，主控 Bluetrum `BT8961B` + 双至盛 `ACM8625S`）** 的 RV32IMC 汇编补丁源码工程、声明式 Profile 配置、离线 `.fot` 容器工具与 Unicorn RV32IMC 仿真验证套件。

> **官方二进制隔离约定**：官方 `.fot` 固件与编译产物属于专有二进制文件，**严禁**提交进本仓库（`.gitignore` 已忽略 `firmware/assets/`、`firmware/out/` 与 `*.fot`/`*.bin`/`*.elf`/`*.o`）。运行构建或仿真时，请通过 `--firmware-dir` / `--baseline` 或环境变量 `MM3A_OFFICIAL_FW_DIR` 只读引用本地官方 `MM3A-1.2.{3,4,5}.fot` 目录。

## 固件分级路线（`v2-lite` / `v2-full` / `v2-debug`）

| 档位           | `v2_profile_id` | 补丁数 | 包含范围                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               | 启用洞位                                                                                     | 风险级别              |
| -------------- | :-------------: | :----: | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------- | --------------------- |
| **`v2-lite`**  |       `1`       |  `93`  | `mm3a-switch` 基础（`HID 0x2D` / `GAIA F23` 含同源幂等防 USB `MODE 6` 重启 / Classic SPP `s2==0` 归一化 / `Mode 19→6` / 背景保活与 `ka_tick` USB 立即关停 + `C1` 放行非 BT 严格 4 B 只读 `F0 CORE`）+ **Module A**（13 B 原地恢复 UAC1 Feature Unit `ID=2` + `GET_RES=0x0080` + `0x8000` 静音 + 静音态同步）+ **`C21`/`C22`/`C24` `0..100` 精细主音量**（`0.50 dB`/步、旋钮 `±2` 且自动解静音、提示音/BT 铃声 `(v*100+8)>>4` 缩放、双键回滚安全 NVRAM `0x04`/`0xE0..0xE1`）+ **Module B 核心**（`msg 0x794` 零 Flash 磨损、`0x01`/`0x04` 显式落盘、`HID 0x30` Hub `Gu()` 修复与 `v2_acm_reload_safe` 零破坏 I2S/高采样率软静音重载、静态禁休眠）+ **Module D**（`250 ms` 延迟 + `PICCONCLR/PICEN` + RAM `sw_reset_kick(4)` 免按键冷启与 `v2_ota_disc_guard`）+ **Module Pop Guard**（`C18..C20`/`C24` 切模式双 `ACM8625S` 软静音抑制、零 I2C 调用线程 `0x10027022` + `MSG 0x793` 单线程重载与 PEQ 重算、`.hook_01d6fc` 采样率保真复位、全局 `0x1002474A` 同步解静音、`.hook_0236d6` `PROMPT_MUTE` 跳播与播中解静音）+ **200 ms BLE ADV**（`0x1005B46A`）+ **`v2_peq_biquad_safe` / `v2_peq_fs_ext` (`192k`/`176.4k` + `lhu`) / `v2_peq_pregain_clamp` & `peq_cm_save_800_safe`（`0x0269A2`）安全护栏** | `R1, C1, C2, C3, C5, C18..C22, C24, M1..M5`（基础 15 洞；不含 18 段扩展与 `C7/C10/C15/C23`） | **低**                |
| **`v2-full`**  |       `2`       | `127`  | `v2-lite` 全部能力 + **BLE `F23 SET USB` 独立易失保活**（`0x0002BBDF bit3`，0 Flash 写、切离 USB 或显式关保活自动清零）+ **动态休眠**（`R0` RAM 门控 + `0x39`/`0x2A`，关自动休眠置 `0x4E56B=1` 唤醒且保用户 `0x2E` 倒计时）+ Page 0 `0xC0..0xDF` (`v2_cfg_t`/`v2_cfg_ext`) 与 Page 8 `0x840..0x88B` (`v2_peq_ext_t`) 原子配置 + **原生对称 18 段 PEQ**（`R2`/`C16`/`C17`）+ `0x24` `persist=0` 真零磨损 / `persist=1` 持久 `0..100` 主音量、`0x25` WS2812B 调光/RGB/VU 律动（含脏检查恢复与 `LED_STATE==1` 配对蓝呼吸保留）、`0x26` 24 B 快照（`page=0/1`）、`0x29` 开机默认源（`NVRAM[0xEB]` SSOT）、`0x2E` 向上取整修复 + **Guard v2**（`C4`）与 **GAIA F31**（`C6`/`C9`，`op 0x01..0x10` 支持 BLE & Classic SPP）+ **`v2.1` 扩展**（`0x3B` VU/SR/BT 遥测、`0x3C` 停栈 `0x4003E==0` 守卫、热切一拖二即时重算 `0x40ACC`、非 TWS 真实 ACL 断连 `0x1005E3E6(0xFF)` 与清 PDL、`0x3D` 平衡与单声道经 `v2_acm_init_unmute_gate` 全局唤醒统一重放）                                                                                                                                                                                                                                                         | `R0..R2, C1..C6, C8..C9, C11..C14, C16..C24, M1..M5`（共 29 洞，保留 `C7/C10/C15` 全零）     | **低–中**             |
| **`v2-debug`** |       `3`       | `132`  | `v2-full` 全部能力 + **`C7` 按需 RAM 诊断代理**（`HID 0x3E`：`v2_debug_armed=0` 开机休眠、环形日志与 4 白名单 RAM 窗口）+ **`C10` 受控双 `ACM8625S` I2C 读写硬护栏**（`HID 0x3D sub 0x80/0x81`，含入站长度校验与退出/NACK 自动归位 `P00:00=0`）+ **`C15` UAC1 EP0 武装实时追踪**                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | 全部 32 洞位                                                                                 | **低–中（按需触发）** |

> **显式非目标（永久红线）**：`XCOD` 为单 Bank 原地覆写且 3 KB `boot_loader.bin` 无 USB/UART/按键救砖代码。本工程**永久封锁有线 USB 刷机（`HID 0x3A` / `MSC 0xF0`，E-15）**，严禁引入 18–26 段非对称箱体 EQ、夜间模式 3 段 MB-DRC 与 3 ms 无静音热切混音器（L/R 互换与单声道关闭恒经 `v2_acm_reload_safe` 软静音整表重载 `ACM8625S` 保分频与高采样率安全，E-21）。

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
  - `module_c_guard_v2.S` / `module_c_gaia_f31.S`：`C4` Guard v2 白名单（含非 BT 放行严格 4 B 只读 `F0 CORE` `op ∈ {0x01, 0x04, 0x05}`）与 `C6`/`C9` GAIA `F31`（`0x3E`/`0x3F`，`op 0x01..0x10` 严格 `<= 20 B`）；
  - `module_v21_ext.S`：`C8` `v2.1` `HID 0x3B` / `0x3C` / `0x3D` 扩展；
  - `module_nvram_ext.S`：`C11`/`C12`/`C13`/`C14` Page 0 `0xD0..0xDF` (`v2_cfg_ext`) 持久读写、统一音量引擎 `v2_apply_vol`、平衡/单声道/蓝牙一拖二与游戏模式落地；
  - `module_fine_vol.S`：`C21` 全三档共享 `0..100` 精细主音量引擎（`0.50 dB`/步、UAC1 闭式换算、双键回滚安全 NVRAM `0x04`/`0xE0` 与旋钮 `±2`）；
  - `module_peq_biquad_safe.S` / `module_peq_18band.S`：全三档共享 `v2_peq_biquad_safe` / `v2_peq_write_800_safe`（`0x0269A2`）安全护栏，及 `v2-full+` `R2`/`C16`/`C17` 18 段对称 PEQ 扩展；
  - `module_pop_guard.S`：`C18`/`C19`/`C20` 切模式双 `ACM8625S` 软静音抑制、跨采样率热切保护、用户静音跨模保护、`PROMPT_MUTE` 跳过空等与 BLE `F23 SET USB` 易失位 `POP_BLE_USB_KA_TMP` 生命周期管理；
  - `module_debug.S`：`C7`/`C10`/`C15` `v2-debug` `HID 0x3E` 按需 RAM 诊断代理、`ACM8625S` I2C 护栏与 UAC1 EP0 实时追踪。

## 零冲突代码洞（Cave）与 NVRAM 布局

- 全部 32 个洞位 / 96 处锚点唯一真相源：`firmware/baselines/manifest.json`（`R0..R2`/`C1..C24`/`M1..M5`）。
- NVRAM `v2_cfg_t` 位于 Page 0 空闲区 `0xC0..0xCF`（16 B，魔数 `0x3256 ("V2")`，`schema_ver=1`，CRC-8/SMBUS `poly 0x07`）。刷回原厂 `1.2.5` 时自动忽略该区域，零副作用。
- **跨轨道 NVRAM 安全与回滚清洗**：共享 PEQ 槽位 `0..7`（`NVRAM Page 8 0x800`）全栈严禁写入或持久化 `0xFF (Off)`（原厂 `1.2.5` 会发生除零发散导致爆音），禁用槽位统一编码为三轨通用 `Peaking 1000 Hz, Q=0.75, 0.0 dB`；`v2-lite`/`v2-full`/`v2-debug` 全三档均共享 `v2_peq_biquad_safe` 安全护栏，并在任意档位降级/回滚至官方 `1.2.5` 或 `v2-lite` 前自动执行 NVRAM 预清洗并切回 `Monitor (0x00)`，确保回滚 `1.2.5` 零爆音、零静音砖、零功能损坏。
- 可选 **`--xres-silent-pack`**（默认关闭）：仅原地改写 `XRES.bin` 163 项目录表中 7 个提示音条目（`en_connected/disconnect/max_vol/mode_change/pairing/poweroff/poweron.mp3`）重定向至 `en_aux_mode.mp3`（`0x11003240, 160 B`），严格校验 163 项顺序与 `hifi4_iram.bin`（`0x1BF60`）/`hifi4_sram.bin`（`0x1C580`）零位移。

## 为什么 `firmware/patches/bundles/*.json` 会入库 Git

仓库内已提交的 `firmware/patches/bundles/{v2-lite,v2-full,v2-debug}.json` 是**确定性预编译补丁契约（`PatchBundleSpec`）**，入库出于以下工程原因：

1. **客户端离线零依赖合成**：跨平台客户端（macOS / Windows / Linux / Android / iOS）与 `mm3a-cli` 只需读取对应 JSON，即可在终端用户本机无 Python、LLVM（`clang`/`ld.lld`）与 Unicorn 的环境下，配合全 5 端内置的匿名一键官方 `1.2.5` 基线安全下载器（`mm3a-community` SSRF 白名单 + 双 CDN 容灾 + E-10 + SHA-256 校验缓存，亦支持用户手动导入本地 `.fot`），通过 Rust `mm3a-fot::patcher` 离线合成目标自定义 `.fot` 镜像。
2. **不包含任何官方专有二进制**：bundle 中仅包含本仓库开源汇编源码（`firmware/patches/src/*.S`）编译出的补丁指令增量、洞位地址、钩子位置与元数据，不含任何官方原厂固件镜像内容。
3. **自动逐字节一致性校验**：`scripts/verify_fot_interop.py` 会在检测到 LLVM（或设置 `MM3A_REQUIRE_UNICORN=1`）时，重新执行 `build_patch.py --profile ... --export-bundle ...`，并对规范化 JSON 做逐字节比对，保证入库文件与 `src/*.S` + `profiles/*.toml` 零漂移。

修改 `firmware/patches/src/*.S` 或 `firmware/patches/profiles/*.toml` 后，请重新导出全部 3 档 bundle 并一并提交：

```bash
for p in v2-lite v2-full v2-debug; do
  python3 firmware/tools/build_patch.py \
    --profile "firmware/patches/profiles/${p}.toml" \
    --export-bundle "firmware/patches/bundles/${p}.json"
done
```

## 工具链与常用验证命令

- **`firmware/tools/build_patch.py`**：调用 `clang --target=riscv32 -march=rv32imc -mabi=ilp32` + `ld.lld` + `llvm-objcopy` 编译声明式 Profile，执行 6 重静态安全门禁，支持 `--xres-silent-pack` 与 `--export-bundle <bundle.json>`（导出与 Rust `mm3a-fot::patcher` `PatchBundleSpec` 对齐的确定性纯 JSON 补丁包）。
- **`firmware/tools/mm3a_unicorn_verify.py`**：Unicorn RV32IMC + Capstone 离线仿真门禁入口（模块包位于 `firmware/tools/unicorn_verify/`），覆盖原厂 **Check 1..8** 与补丁 **Case `U-01..U-07` + `U-09` + `U-10` + `U-12` + `U-RT`（1,674 块双槽往返 + XRES 静音包 + 18 段 PEQ + 切模式防爆音与 BLE 保活 + 跨轨道 NVRAM 降级实跑官方 `1.2.5` 真二进制、全极点 `|z| < 0.9999` 与 4,096 采样点时域冲激/噪声稳定校验 + 全三档 `0..100` 精细音量与 200 ms BLE ADV / 双连低延迟 `+40 ms` 保护校验）**。
- **`firmware/tools/check_upstream_firmware.py`**：官方固件目录巡检与差分工具（由每日 `.github/workflows/upstream-firmware-watch.yml` 定时执行，仅拉取公开 JSON 元数据，严禁在 CI 下载 `.fot`；详见 [baselines/UPSTREAM_UPDATE_SOP.md](baselines/UPSTREAM_UPDATE_SOP.md)）。
- **`firmware/tools/mm3a_re.py`**：Agent-First **Ghidra 12.2** 预索引 SQLite + FTS5 逆向查询与亚秒级补丁对比 CLI（配套 `re_toolkit/` 与 `ghidra_scripts/mm3a_{setup_memory,export_index}.java`；缓存落 gitignored `.cache/re/`）。支持 `make re-status` / `make re-index` / `decompile` / `xrefs` / `callgraph` / `search` / `info` / `disasm` / `diff-patched` / `live-ghidra`，用于修改补丁或编写 Unicorn 桩前的毫秒级 C 伪代码与交叉引用取证。
- **`firmware/tools/test_firmware_tools.py` & `firmware/tools/test_re_toolkit.py`**：纯离线 `unittest` 回归套件（零官方固件与 Ghidra/rizin 依赖，可在 CI 全量运行）。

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

# 4. 运行原厂 Check 1..8 与补丁 Case U-01..U-07 + U-09 + U-10 + U-12 + U-RT 全量 Unicorn 仿真
MM3A_OFFICIAL_FW_DIR=/path/to/official \
  .venv/bin/python firmware/tools/mm3a_unicorn_verify.py --require-firmware
MM3A_OFFICIAL_FW_DIR=/path/to/official \
  .venv/bin/python firmware/tools/mm3a_unicorn_verify.py \
    --require-firmware \
    --patched-fot /tmp/mm3a-v2-full.fot \
    --profile v2-full \
    --silent-fot /tmp/mm3a-v2-full-silent.fot
```

任何 `.fot` 补丁在全部静态洞位/CRC 检查与 Unicorn RV32IMC 仿真门禁（Check 1..8 + Case `U-01..U-07` + `U-09` + `U-10` + `U-12` + `U-RT`）以退出码 `0` 通过前，均严禁发布或刷入真机。
