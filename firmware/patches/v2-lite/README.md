# `v2-lite` — 低风险日常首发固件补丁规格

`v2-lite` 是改动面最小、验证最充分的首刷版本，聚焦用极低代码增量解决 MM3A 最痛的日常问题：

- **底座**：完整继承 `mm3a-switch v1.1.0` 全部补丁（BLE GAIA Feature 23 切源含同源幂等守卫防 USB `MODE 6` 控制器重启、USB HID `0x2D` 切源、USB Mode `19 → 6` 自动枚举、后台 BLE 保活与防火墙、`C1` 放行 AUX/光纤/同轴背景态严格 4 字节只读 `F0 CORE op ∈ {0x01, 0x04, 0x05}`、静态 `no-idle`）。
- **Module A（仅 13 字节原地替换，0 字节代码洞）**：在 `ude_get_cfg_descriptor`（`0x1000C58A..0x1000C62A`）恢复原厂 SDK 保留在 `0x1000EC9C` 的 UAC1 Feature Unit `ID=2`，解锁 macOS / Windows / Linux 原生系统音量键与静音（17 档真主音量 `0x4E4F1`，`cm_sync = 0` 零 Flash 磨损）。
- **Module B 核心**：
  - 在 `0x1001E1F0` 拦截 `msg 0x794`，使 `HID 0x23` (`PRE_GAIN`) 恢复真正的纯 RAM 写入，并将 `HID 0x01` / `0x04` 接通为显式刷盘提交，彻底消除 SPI NOR Flash 磨损隐患；
  - 修复 `HID 0x30` (`LR_REVERSE`) 的 GET 长度字段（`reply[3] = 0x01`，兼容官方 Hub `Gu()` 探测）与 SET 缺失 `0x1001D6DA` 调用。
- **Module D（防 OTA 蓝灯死机与免按键冷启，E-17）**：在 iCache 锁定区 `C3`（`0x1001BA08..0x1001BBFF`）部署断连守卫、将提交后延迟从 `3,000 ms` 缩短至 `250 ms`，并先写 `PICCONCLR=1` / `PICEN=0` 关中断再调用 RAM 常驻 `sw_reset_kick(4)` 绕过 `power_on_check_do` 关机门禁，实现 `v2` 后续升级全程免按键自动冷启。

> 具体 RV32IMC 汇编文件将在对应 OpenSpec 变更提案通过后落地至本目录，并强制通过 Unicorn 全量往返仿真门禁。
