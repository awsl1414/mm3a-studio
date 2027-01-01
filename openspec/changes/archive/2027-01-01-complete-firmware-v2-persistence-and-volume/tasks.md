# Tasks

## 1. 治理与权威规范（本变更已完成起草）

- [x] 1.1 起草 `openspec/changes/complete-firmware-v2-persistence-and-volume/` 四件套（`proposal.md`、`design.md`、`specs/<cap>/spec.md`、`tasks.md`）
- [x] 1.2 同步更新权威协议规范 `docs/HARDWARE_PROTOCOL_SPEC.md`（`C9`/`C10`、`v2_cfg_ext`、三分法策略矩阵、音量三模式与 `GAIA F31 op 0x0A..0x0F`）
- [x] 1.3 运行 `make spec-validate` 确认 `doctor`、`validate --all --strict` 与 `validate --archived` 全部通过（归档前需所有实现任务完成）

## 2. 固件 SSOT、洞位扩容与单职责模块化汇编（W2）

- [x] 2.1 在本地官方 `MM3A-1.2.5.fot` / `XCOD.bin` 上复验 `C9..C14`（6 洞，总计 21 洞）全零、4 B 对齐且无重叠（`C10` 严格位于 `lock_code_fota` 之外）
- [x] 2.2 更新 `firmware/baselines/manifest.json`（洞位 `15 → 21`、锚点 `32 → 36`、登记 `v2_cfg_ext` Page 0 `0xD0..0xDF`、校验 `forbiddenCommands` 永久封锁 `0x3A`/`0xF0`）及 `firmware/tools/manifest_loader.py`
- [x] 2.3 更新 `firmware/patches/ld/v2_layout.ld` 与 `firmware/patches/profiles/{v2-full,v2-debug}.toml`，纳入 `C9..C14`（`v2-full` 确保 `C7`/`C10` 100% 全零隔离）
- [x] 2.4 新增/拆分单职责汇编模块：`module_nvram_ext.S`（`v2_cfg_ext` `magic=0x4532`/CRC-8/损坏回退、`v2_apply_vol` 统一音量引擎、`v2_acm_reinit_with_bal` 平衡与单声道重应用）、`module_b_shared.S`/`module_b_hid.S`（公共 `v2_hid_chk_s2` 长度守卫与 `persist=0|1` 持久化）、`module_c_gaia_f31.S`/`module_c_guard_v2.S`（`GAIA F31 op 0x01..0x0F` 与背景态 Guard v2 细粒度门控）
- [x] 2.5 更新双模式开关处理器（`HID 0x30`/`0x39`/`0x2A`/`0x25`/`0x29`/`0x3C sub 1,4`/`0x3D sub 1` 与对应 `GAIA F30`/`F31`）落实三分法策略矩阵：游戏低延迟默认临时 `0`、一拖二 Labs 开启强要求 `force_disable_ldac=1`、清 `*(u16*)0x17E4E` LDAC bit 6 并持久化 NVRAM `0xF7`、`F31 op 0x0E` 先回包再调 `0x1005E66C`、强制仅临时项禁持久且重启恒归零
- [x] 2.6 修复一键单声道 `-3 dB` 下混（`HID 0x3D sub 2` / `GAIA F31 op 0x0F sub 2`）：写 `P04:0x20..0x2F` 前后严格包裹 `stock_acm_mute`（`0x1001D92C`）/ `stock_acm_unmute`（`0x1001D964`）并维持 Ch2 180° 反相，且采样率切换/`HID 0x30` 后无缝重应用
- [x] 2.7 在 `C10` 实现 `v2-debug` 受控 `ACM8625S` I2C 读/写代理（路由 `HID 0x3D sub 0x80/0x81`，受 `0x3E sub 0` 武装门控）与全套固件纵深护栏及环形事件记录（`0xD1`/`0xDE`/`0xDF`）
- [x] 2.8 在 `v2-full` / `v2-debug` 实现纯整数 WS2812B 音乐 VU 律动模式（`mode = 2`，`v2_cfg_t.flags bit6 = 0x40`，与 `bit2 = 0x04` 严格互斥拒 `0x44`，`v2-lite` 零改动），并在 `v2-debug` 新增零引用洞位 `C15`（`0x01C0B0..0x01C1FF`，336 B）与 UAC1 EP0 追踪钩子（`0x1000DA08`/`0x1000DCE4`，`0xC1..0xC4`/`0xCE`，未武装 0 日志）

## 3. Rust 协议层、容器层、核心控制器与 Studio 接线（W3 / W4 / W9）

- [x] 3.1 在 `mm3a-protocol` 定义强类型枚举与轨道感知策略注册表：`PersistenceMode::{Temporary, Persistent}`、`MuteAction::{Unmute, Mute, Toggle, Unchanged}`、`VolumeCommand::{Absolute, RelativeStep, MuteOnly}`、`SwitchPersistencePolicy::{DualMode, TemporaryOnly, PersistentOnly}`、`switch_persistence_policy_for_track` 及 `V2NvramExtConfig` 16 B 编解码（CRC-8/SMBUS `poly 0x07`、`bit2..7 == 0`、`0..=480`）
- [x] 3.2 扩展 `mm3a-protocol` 的 `HID 0x24` / `GAIA F31 op 0x04` 音量三模式编码、`HID 0x25`/`0x29`/`0x2A`/`0x30`/`0x39`/`0x3C`/`0x3D` 可选 `persist` 字段与 `GAIA F31 op 0x0A..0x0F`（严格 `<= 20 B` BLE RX）编解码，并补全边界单元测试
- [x] 3.3 更新 `mm3a-fot` 编译期嵌入校验新 22 洞 / 38 锚点 `manifest.json` 与 `v2_cfg_ext` 布局约束
- [x] 3.4 更新 `mm3a-core` / `mm3a-daemon` 统一经 `switch_persistence_policy_for_track` 执行持久化与临时语义、拦截强制仅临时项的 `Persistent` 请求与 `v2-lite` `LrReverse` 的 `Temporary` 请求、落地独立 `device.set_off_timer` RPC 与 `v2` 零磨损相对 `PRE_GAIN` dB 微调（原厂 `1.2.5` 持续返回 `FLASH_PROTECTION_BLOCKED`）
- [x] 3.5 同步 `api/daemon-rpc/rpc.schema.json`、`studio-contract.fixture.json` 与 `apps/studio` 消费层接线（拆除平行策略表、接入原子音量/静音与独立 `set_off_timer_async`、补齐纯 BLE `v2.1` 能力与真实 `HID 0x3E` RAM 快照、接入 `LedMode::VuRhythm` 音乐律动与 `DebugRingEvent` 环形事件解码展示、绑定 OS 唤醒恢复回调，全量通过双语 i18n 与文案门禁）

## 4. 严格边界测试矩阵与全仓门禁验收（W4 / W9 / W11）

- [x] 4.1 扩展 `firmware/tools/mm3a_unicorn_verify.py`（Check 1..6）验收全部 9 类边界维度及 W7/W11 全量对抗用例：溢出/饱和、非法参数、短帧、未武装、跨区写保护、损坏 NVRAM、冷启 0 写盘、WS2812B VU 律动整数矩阵、`v2-debug` EP0 武装/未武装追踪、`sp`（16 B 对齐）与 `s0..s11` 不变量及双槽 1,674 块往返
- [x] 4.2 扩展 `firmware/tools/test_firmware_tools.py` 与 `scripts/verify_fot_interop.py` 覆盖 22 洞校验、`v2_cfg_t`/`v2_cfg_ext` Python↔Rust 跨语言互验及 Rust `mm3a-protocol` ↔ Unicorn 编译 `.fot` 真字节端到端互验（含 `LedMode::VuRhythm` 与 `DebugRingEvent` EP0 真实环日志字节）
- [x] 4.3 运行全仓一站式验证 `make verify`（含 `MM3A_REQUIRE_UNICORN=1`）与 `make ui-geometry-verify` 确认全部门禁通过
- [x] 4.4 在本地真机完成实测验收项（实体 MM3A 音箱 6 跳 OTA 含 `W78B` `v2-lite`/`v2-full`/`v2-debug` 与免按键 `sw_reset_kick(4)` 6–10 s 自动重启回连 + 原厂 `1.2.5` 回滚闭环；`REQ-80` 双 `ACM8625S` 硅片 0.05 dB 平衡误差 `< 0.00003 dB`、`-3 dB` 单声道 180° 反相无爆音、2.5 kHz 分频 4/4 禁区拦截、`C15` EP0 追踪、USB/BLE 快速切源 24 连点 0 断联与五层消爆音、WS2812B 律动与 `v2-debug` 代理隔离；`W90` 纯蓝牙 4 项回归 + 无线刷回 `W78B v2-full` 均已通过；Windows / Linux / iOS 实体真机待社区签收）后执行 OpenSpec 归档
