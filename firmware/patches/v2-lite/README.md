# `v2-lite` — 低风险日常首发固件补丁规格

`v2-lite`（当前预编译补丁包 `95` 项补丁，`v2-r3`，属全仓 `32 洞 / 96 锚点` 架构，启用 16 个基础洞位）是改动面最小、验证最充分的首刷版本，聚焦用极低代码增量解决 MM3A 最痛的日常问题：

- **底座与 200 ms BLE 射频共存**：完整继承 `mm3a-switch v1.1.0` 全部补丁（BLE GAIA Feature 23 切源含同源幂等守卫防 USB `MODE 6` 控制器重启、USB HID `0x2D` 切源、USB Mode `19 → 6` 自动枚举、后台 BLE 保活与防火墙、`C1` 放行 AUX/光纤/同轴背景态严格 4 字节只读 `F0 CORE op ∈ {0x01, 0x04, 0x05}`、静态 `no-idle`），并通过 `0x1005B46A` 将常驻 BLE 广播间隔放宽至 `200 ms` 降低 2.4 GHz 干扰。
- **Module A（仅 13 字节原地替换，0 字节代码洞）+ `C21` 100 档精细音量**：在 `ude_get_cfg_descriptor`（`0x1000C58A..0x1000C62A`）恢复原厂 SDK 保留在 `0x1000EC9C` 的 UAC1 Feature Unit `ID=2`，配合共享 `C21` `module_fine_vol.S` 解锁 macOS / Windows / Linux 原生系统音量键与静音（`v2.2+` `0..=100` 精细主音量、`0.50 dB`/步、物理旋钮 `±2`/格、`cm_sync = 0` 零 Flash 磨损，持久化经 `0x04 <= 16` 与 `0xE0..0xE1` `[vol, vol^0xA5]` 回滚安全双写，刷回官方 `1.2.5` 等响度安全开机）。
- **Module B 核心 + Pop Guard + PEQ 安全护栏**：
  - 在 `0x1001E1F0` 拦截 `msg 0x794`，使 `HID 0x23` (`PRE_GAIN`) 恢复真正的纯 RAM 写入，并将 `HID 0x01` / `0x04` 接通为显式刷盘提交，彻底消除 SPI NOR Flash 磨损隐患；
  - 共享 `C18`/`C19`/`C20` 切模式双 `ACM8625S` 软静音抑制、跨采样率 `48k ↔ 96k` 热切保护、用户静音跨模保护与 `PROMPT_MUTE`（`NVRAM[0xEB]`）跳播空等；
  - 共享 `v2_peq_biquad_safe`（`0x10026918`）与 `peq_cm_save_800_safe`（`0x0269A2`），拦截 `type > 4` / `freq == 0` / `freq >= Fs/2` / `q <= 0` / `|gain| > 24 dB`，并在 Page 8 `0x800` 落盘前原地清洗栈副本（`< 24000 Hz` / `|gain| <= 24 dB`），确保任意 `v2-lite` 状态回滚 `1.2.5` 零爆音；
  - 修复 `HID 0x30` (`LR_REVERSE`) 的 GET 长度字段（`reply[3] = 0x01`，兼容官方 Hub `Gu()` 探测），并使 `HID 0x30` / `GAIA F30` 改经 `v2_acm_reload_safe` 软静音整表重载 `ACM8625S`（零触碰 I2S/时钟，保留 96 kHz/192 kHz 采样率，E-21），同时挂钩 `.hook_01d6fc` 保留 `mp3_res_play` 尾部采样率时钟。
- **Module D（防 OTA 蓝灯死机与免按键冷启，E-17）**：在 iCache 锁定区 `C3`（`0x1001BA08..0x1001BBFF`）部署断连守卫、将提交后延迟从 `3,000 ms` 缩短至 `250 ms`，并先写 `PICCONCLR=1` / `PICEN=0` 关中断再调用 RAM 常驻 `sw_reset_kick(4)` 绕过 `power_on_check_do` 关机门禁，实现 `v2` 后续升级全程免按键自动冷启。

> 对应 RV32IMC 汇编与声明式构建定义位于 `firmware/patches/src/` 与 `firmware/patches/profiles/v2-lite.toml`，强制通过 Unicorn Check 1..8（含 `U-09`/`U-10`/`U-12`/`U-RT`）全量仿真门禁。
