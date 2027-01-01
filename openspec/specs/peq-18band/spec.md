# peq-18band Specification

## Purpose

规范 MOONDROP MM3A 自定义固件 `v2-full` 与 `v2-debug` 对称 18 段硬件 PEQ 的零冲突代码洞/RAM 布局、NVRAM Page 8 持久化与损坏回退、`Off` 单位传递安全护栏、USB HID `0x09` 与 BLE GAIA `F5`/`F31 op 0x10` 线协议、显式硬件能力上报及 Unicorn Check 7 端到端双盲对抗门禁。

## Requirements

### Requirement: 18 段 PEQ 必须使用零冲突洞位 R2/C16/C17 且严格隔离 v2-lite 与不可变分区
`firmware/baselines/manifest.json` SHALL 登记全部 4 B 对齐且互不重叠的洞位（18 段 PEQ 阶段扩容至 25 洞，后续含 `C18`/`C19` 演进为 27 洞），其中 `R2`（`0x0033B4..0x0033FF` → `VA 0x00017FB4..0x00017FFF`, 76 B）、`C16`（`0x02FCD8..0x02FDFF`, 296 B）与 `C17`（`0x030098..0x0301F3`, 348 B）仅归属 `v2-full` 与 `v2-debug`。`v2-lite` MUST 保持三洞全零，所有 Profile MUST 保持 `hifi4_sram.bin`、`ACM8625S` 分频及不可变分区 0 字节改动并永久封锁 `0x3A`/`0xF0`。

#### Scenario: v2-full 与 v2-debug 启用 R2/C16/C17 且 v2-lite 保持 100% 隔离
- **WHEN** `build_patch.py` 分别构建 `v2-lite`、`v2-full` 与 `v2-debug` `.fot` 镜像
- **THEN** 三档产物 MUST 全部通过 6 重静态安全门禁，`v2-lite` 中 `R2`/`C16`/`C17` 全零且 `0x026794`/`0x0267AE`/`0x026918` 保持原厂字节，`hifi4_sram.bin` SHA-256 与官方 `1.2.5` 完全一致

### Requirement: 0x10026746 必须重定向至 R2 并对 Off 段强制输出单位传递函数
`v2-full` 与 `v2-debug` SHALL 将 `0x10026746` 中 `s11`（`0x026794`/`0x0267AE`）重定向至 `0x00017FB8`（`R2 + 4`），经 `0x10023166` 以 `bands = 18` 下发至 HiFi4 `ch = 0/1`。挂钩 `0x026918` MUST 在 `type_internal > 4`（含 `0xFF`）时写入 Q5.27 单位传递 `[0x08000000, 0, 0, 0, 0]` 且保留 RAM `0xFF`，输出严格限于 `0x2502C..0x25197`，严禁踩踏 `0x25198..0x25505`。

#### Scenario: 写入 18 段非平直 PEQ 与回切 8 段 Off 槽均输出精确 Biquad 系数
- **WHEN** 在 Unicorn 中写入 18 段非平直 PEQ 并触发 `0x10026746`，随后将段 `8..17` 写为 `Off` (`0xFF`) 并再次触发
- **THEN** 第一次 MUST 以 `bands=18` 分别向 `ch=0` 与 `ch=1` 下发与独立 Python RBJ 公式匹配的 Q5.27 系数且 `0x25198..0x25505` 0 字节被修改；第二次前 10 槽 MUST 精确恢复 `[0x08000000, 0, 0, 0, 0]`

### Requirement: 扩展 10 段 PEQ 必须使用 NVRAM Page 8 0x840..0x88B 原子持久化并保证损坏零写回
`nvramLayoutPeqExt` SHALL 定义位于 Page 8 `0x840..0x88B`（76 B）的 `v2_peq_ext_t`（`magic = 0x4550`, `schema_ver = 1`, `flags = 0`, `bands_ext[10]`, `reserved = 0`, `CRC-8/SMBUS`）。编辑期 MUST 保持 `cm_write == 0`、`cm_sync == 0`；显式刷盘 MUST 合批写 `0x800`+`0x840` 并仅调 1 次 `cm_sync()`；冷启 `v2_peq_boot_load` 遇到损坏或空闪存 MUST 在 RAM 回退 `0x10093088` 且 0 次写盘。

#### Scenario: Page 8 显式单次刷盘冷启完整还原且损坏时零写回回退平直表
- **WHEN** 写入 18 段后执行显式 `HID 0x01` 或 `F31 op 0x10` 刷盘并模拟冷启；随后破坏 `0x840..0x88B` 任意比特或置全 `0xFF` 再次冷启
- **THEN** 显式刷盘 MUST 仅触发 1 次 Page 8 `cm_sync()` 且冷启完整恢复 18 段；损坏/空闪存冷启 MUST 回退 `0x10093088` 平直表且 `cm_write == 0`、`cm_sync == 0`

### Requirement: USB HID 0x09 与 BLE GAIA F5/F31 op 0x10 必须支持 18 段读写与严格边界校验
`v2-full` 与 `v2-debug` SHALL 扩展 USB `HID 0x09`（`0..=17`，`in[6] <= 1`，`filter <= 5`，`b==7||17||in[6]==1` 纯 RAM 生效）、BLE `F5 0x0A05`（`page=0` 60 B / `page=1` 74 B 独立栈帧无溢出 / `page>=2` 返 `0x85 0x05`）、`F5 0x0A06`（`start <= end < 18`、`pregain <= 0`、`type ∈ {0..4, 0xFF}`、纯 RAM 生效）及 `F31 op 0x10`（4 B 刷盘回 `00 1D 3F 10 01`）；Guard v2 背景态 MUST 同步放行上述合法帧并继续严拒 `F31 op 0x0C..0x0E`。

#### Scenario: Unicorn Check 7 验证全部 USB/BLE 合法读写与越界拒收
- **WHEN** 在 Unicorn 中对 `HID 0x09`、`F5 0x0A05`/`0x0A06`、`F31 op 0x10` 与 Guard v2 注入合法及越界/正增益/非法页帧
- **THEN** 全部 `0..=17` 读写与背景态合法帧 MUST 精准生效且 `sp`/`s0..s11` 守恒；越界索引、正 `pregain`、`page>=2` 与非 BT 背景态 `0x0C..0x0E` MUST 零副作用拒收

### Requirement: 固件必须通过 HID 0x26 page=1 与 GAIA F31 op 0x07 显式上报 18 段 PEQ 能力
`v2-full` 与 `v2-debug` SHALL 在 USB `HID 0x26 page=1` 中填入 `p[11] = 18 (0x12)` 与 `p[12] = 0x01`（`CAP_PEQ_18BAND`），并在 BLE `F31 op 0x07` 紧凑快照中置位 `p[15] |= 0x10`（`COMPACT_CAP_PEQ_18BAND`）；`v2-lite` 与旧版固件 MUST 保持对应字节/位为 `0`，使主机零猜测确定性自适应。

#### Scenario: 能力位在 v2-full/v2-debug 置位且在 v2-lite 为零
- **WHEN** Unicorn 查询 `v2-full`/`v2-debug` 的 `HID 0x26 page=1` 与 `F31 op 0x07`
- **THEN** `HID 0x26 page=1` MUST 返回 `p[11] == 18` 且 `p[12] == 0x01`，`F31 op 0x07` MUST 满足 `(p[15] & 0x10) != 0`
