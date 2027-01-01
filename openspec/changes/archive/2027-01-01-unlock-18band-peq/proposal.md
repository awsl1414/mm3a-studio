# Proposal

## Why

MOONDROP MM3A 原厂 `1.2.5` 固件中的自定义 PEQ 计算与下发例程 `0x10026746` 原生计算 **18 段** RBJ 双二阶 Biquad（输出至 `0x2502C..0x25197`，精确 `4 + 18 × 20 = 364 B`）并分别下发至 HiFi4 DSP 左右声道（`0x10023166`, `ch=0/1`, IPC `0xE004`）。其中前 10 段被静态硬编码指向只读 0 dB 平直占位表 `0x10093088`（70 B），导致主机只能操作后 8 段（`0x24FF4..0x2502B`）。

经用户显式授权解除「对称 18 段硬件 PEQ」非目标红线后，我们可以在**不修改 `hifi4_sram.bin` 任何 1 字节**、**不触碰双 `ACM8625S` 30/30 分频 Biquad**、**不新增任何 SPI NOR Flash 擦写页**的前提下，通过 `v2-full` / `v2-debug` RV32IMC 补丁释放 `0x10093088` 占用的 10 个 HiFi4 Biquad 槽位，将硬件 PEQ 从 8 段原生解锁至 **18 段**，并全栈按真实 `DeviceCapabilities.max_peq_bands`（`8` vs `18`）确定性自适应。

## What Changes

- **零冲突洞位扩容与 NVRAM Page 8 布局（总洞位 `22 → 25`，新增 9 处锚点）**：
  - 在 `firmware/baselines/manifest.json` 登记 3 个经全镜像零引用审计的 4 B 对齐洞位：`R2`（`XCOD 0x0033B4..0x0033FF` → `VA 0x00017FB4..0x00017FFF`，76 B RWX SRAM，`v2-full`）、`C16`（`0x02FCD8..0x02FDFF`，296 B XIP，`v2-full`）与 `C17`（`0x030098..0x0301F3`，348 B XIP，`v2-full`）；
  - 登记 `nvramLayoutPeqExt`（Page 8 `0x840..0x88B`，76 B，`magic = 0x4550 ("PE")`，`schema_ver = 1`，`CRC-8/SMBUS`），与原厂 8 段 PEQ（Page 8 `0x800..0x83B`，60 B）共处 Page 8（`0xFA` 上限内），单次 `cm_sync()` 原子落盘，零额外擦写页；
  - `v2-lite` 严格保持 `R2`/`C16`/`C17` 100% 全零且 `0x026794`/`0x0267AE`/`0x026918` 等锚点零改动。
- **RV32IMC 18 段 PEQ 固件补丁（仅 `v2-full` / `v2-debug`）**：
  - 重定向 `0x10026746` 中 `s11`（`0x026794` + `0x0267AE`，8 B）指向 `R2+4` (`0x00017FB8`)，并挂钩 `0x026918` 将 `type_internal == 0xFF (Off)` 安全映射为单位传递函数 `[0x08000000, 0, 0, 0, 0]`（消除原厂 `0x10026178` 除零饱和 `0x7FFFFFFF` 隐患，同时 RAM 保持 `0xFF` 供 GET 回读 `Off`）；
  - 挂钩 `0x027654` 实现 `v2_peq_boot_load`：先调原厂 `0x100269AE`，再加载并校验 Page 8 `0x840`；损坏/空闪存时拷贝 `0x10093088` 70 B 平直表至 RAM，**0 次 `cm_write`/`cm_sync`**；
  - 扩展 USB `HID 0x09`（`0..=17` 段读写与 `band==7 || band==17 || in[6]==1` 纯 RAM 生效）、`HID 0x01`/`0x04` 经 `v2_peq_save_all_sync` 单次 Page 8 原子提交；
  - 扩展 BLE GAIA `F5 0x0A05`（支持 `page=0` 60 B 与 `page=1` 74 B 扩展 10 段、`page>=2` 拒返 `0x85 0x05`）、`F5 0x0A06`（支持 `0..=17`、严格长度/负增益/类型校验与纯 RAM 生效，零自动 Flash 写）、`F31 op 0x10`（4 B 显式原子刷盘 `0x800`+`0x840`+`0xF3`，回 `00 1D 3F 10 01`）与 Guard v2 背景态放行；
  - 显式硬件能力上报：USB `HID 0x26 page=1` `p[11] = 18`、`p[12] = 0x01`（`CAP_PEQ_18BAND`）；BLE `F31 op 0x07` `p[15] |= 0x10`（`COMPACT_CAP_PEQ_18BAND`）。
- **修正既有文档与协议 7 B 内部频段字节序**：
  - 经 `MM3A-1.2.5.fot` 二进制反汇编复验，内部 7 B 频段格式确为 `[freq_be16(+0..1), q_q12_be16(+2..3), type_internal(+4), gain_60th_be16(+5..6)]`，同步更正 `docs/HARDWARE_PROTOCOL_SPEC.md` 并在后续 Rust 栈中统一修复与互验。
- **Unicorn Check 7 端到端真字节与双盲对抗门禁**：
  - 升级 `RV32Emulator` ROM 栈帧桩与 Bluetrum 自定义指令解码，新增 Check 7 完整验证 `v2-lite` 隔离、`hifi4_sram.bin` 零变动、USB/BLE 18 段边界压测、HiFi4 `0xE004` 18 段真实 Biquad 系数（含 `0x25198..0x25505` 代码区零踩踏）、Page 8 持久与损坏零写回、回切 8 段残留清零与能力位核验。
- **显式非目标（仍严格保留）**：
  - 左右非对称分箱体 26 段 PEQ（挂载 HiFi4 `ch=4/5` 与额外占用 NVRAM Page 2/4）；
  - 夜间模式 3 段 MB-DRC；
  - 无静音 3 ms 热切混音器；
  - 有线 USB 刷机（`MSC 0xF0` / `HID 0x3A`，E-15）。

## Capabilities

### New Capabilities
- `peq-18band`: 规范对称 18 段硬件 PEQ 的零冲突洞位（`R2`/`C16`/`C17`）、NVRAM Page 8 `0x840..0x88B` 布局与损坏回退、`Off` 单位传递护栏、USB `HID 0x09` / BLE `F5`/`F31 op 0x10` 线协议、显式硬件能力上报及 Unicorn Check 7 双盲对抗验收门禁。

### Modified Capabilities
（本变更新增独立能力 `peq-18band`，归档时与现有 `firmware-ssot-and-verification`、`firmware-v2-patches`、`protocol-and-safety` 保持正交对齐。）

## Impact

- **固件与校验工具链**：`firmware/baselines/manifest.json`、`crates/mm3a-fot/src/{layout,manifest}.rs`、`firmware/patches/{ld,profiles,src}/`、`firmware/tools/{manifest_loader,build_patch,mm3a_unicorn_verify,test_firmware_tools}.py`。
- **权威文档与治理**：`docs/HARDWARE_PROTOCOL_SPEC.md`、`docs/FEATURE_TREE.md`、`docs/ROADMAP.md`、`.rulesync/rules/openspec-workflow.md`。
- **后续 Rust 全栈与 Studio 消费层（分阶段独立交付）**：`crates/mm3a-{protocol,transport,core,ai,daemon,cli}`、`api/` Schema 与 `apps/studio`。
