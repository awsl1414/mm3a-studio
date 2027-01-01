# MM3A 逆向知识库与持续演进索引

本目录保存面向 Agent 与开发者的 **水月雨 MOONDROP MM3A（`MD-SP-007`）** 完整逆向证据、架构决策记录（ADR）、深度反汇编报告与中文导读，是 [HARDWARE_PROTOCOL_SPEC.md](../HARDWARE_PROTOCOL_SPEC.md) 和 [firmware/](../../firmware/README.md) 补丁工程的底层证据库。

## 一、文档分层与检索原则

> **Agent 精准查询原则**：遇到协议字段、安全红线或 NVRAM/Cave 布局时，先读精炼权威规范；只有在修改固件补丁、验证反汇编偏移、排查底层硬件怪癖或跟进官方新固件时，再按下方索引定向打开对应报告，禁止无方向全量扫描本目录。

| 层级                  | 文件位置                                                                                                                                                                                                       | 角色定位                                                     | 更新策略                                                                          |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ | --------------------------------------------------------------------------------- |
| **L1 权威实时规范**   | [docs/HARDWARE_PROTOCOL_SPEC.md](../HARDWARE_PROTOCOL_SPEC.md)<br>[docs/MOONDROP_COMMUNITY_API.md](../MOONDROP_COMMUNITY_API.md)<br>[firmware/baselines/manifest.json](../../firmware/baselines/manifest.json) | 当前生效的协议真相源、勘误表（E-01..E-19）与官方固件基线台账 | **随官方固件 / 社区 API 更新实时修改**                                            |
| **L2 总蓝图与决策**   | [MM3A_RESEARCH_MASTER_BLUEPRINT.md](MM3A_RESEARCH_MASTER_BLUEPRINT.md)<br>[ARCHITECTURE_DECISIONS.md](ARCHITECTURE_DECISIONS.md)                                                                               | 跨模块总体逆向结论、ADR-001..ADR-008 架构裁决依据            | 新增重大硬件发现或官方架构变化时追加新 ADR / 修订注记                             |
| **L3 分专题取证报告** | [reports/01..11](reports/)（及后续 `12+`）                                                                                                                                                                     | 逐字节反汇编证据、地址表、三方对比与 Unicorn 实证记录        | **只追加不篡改**：官方发布新固件（如 `1.2.6+`）时新增 `12-firmware-1.2.x-diff.md` |
| **L4 中文速览导读**   | [guides/01..04](guides/)                                                                                                                                                                                       | 面向人类阅读者的简体中文核心发现、方案对比与安全指南         | 重大基线换代时同步刷新核心结论                                                    |

## 二、专题报告精准检索地图（`reports/`）

需要查某类底层事实时，直接按主题打开对应文件：

| 编号 | 文件                                                                                                       | 涵盖的核心证据与关键词                                                                                                                                                                                     |
| :--: | ---------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
|  01  | [01-mm3a-switch-firmware-analysis.md](reports/01-mm3a-switch-firmware-analysis.md)                         | `mm3a-switch v1.1.0` 二进制补丁拆解、代码洞 `M1..M5`、HID `0x2D` / GAIA F23 / USB Mode `19→6`                                                                                                              |
|  02  | [02-hid-protocol-and-clients-survey.md](reports/02-hid-protocol-and-clients-survey.md)                     | `MM3AControl`、`moondrop-mm3a-tuner`、`mm3a-ctl` 三方客户端对比、HID `0x4B` 协议勘误与踩坑                                                                                                                 |
|  03  | [03-official-firmware-and-hardware-intel.md](reports/03-official-firmware-and-hardware-intel.md)           | 官方目录 API、`1.2.2` 高通误标陷阱（E-10）、`1.2.3/1.2.4/1.2.5` `.fot` 结构与 BOM 线索                                                                                                                     |
|  04  | [04-firmware-hid-uac-gaia-re.md](reports/04-firmware-hid-uac-gaia-re.md)                                   | `1.2.5/XCOD` 反汇编：HID `0x4B` 分发表、13 字节 UAC1 Feature Unit `ID=2` 恢复、BLE GAIA `<= 20 B` 截断                                                                                                     |
|  05  | [05-firmware-audio-dsp-acm8625s-re.md](reports/05-firmware-audio-dsp-acm8625s-re.md)                       | 双 `ACM8625S`（`0x58` 右主 / `0x5C` 左副）I2C 初始化、2.5 kHz 二分频防烧单元证明、L/R 互换与 `PRE_GAIN` `1/60 dB`                                                                                          |
|  06  | [06-firmware-3way-diff-sleep-power-usb-dfu.md](reports/06-firmware-3way-diff-sleep-power-usb-dfu.md)       | `1.2.3` vs `1.2.4` vs `1.2.5` 三方全量对比、自动休眠定时器、OTA `90 8B FF` 蓝灯死机根因、单 Bank `XCOD` 与有线刷机风险                                                                                     |
|  07  | [07-official-apk-hub-xres-analysis.md](reports/07-official-apk-hub-xres-analysis.md)                       | MOONDROP Hub v1.11.2 Web 前端、MOONDROP Link 2.0 APK（GAIA/OTA/蓝牙编码）、`XRES.bin` 提示音资源                                                                                                           |
|  08  | [08-fcc-hardware-teardown-verification.md](reports/08-fcc-hardware-teardown-verification.md)               | FCC `2AY45-MD-SP-007` 内外部拆解图与手册核实：`BT8961B`、双 `ACM8625S`、Z-DIN4 无源副箱线、`CON3`（`G/SDA/SCL`）                                                                                           |
|  09  | [09-offline-unicorn-verification.md](reports/09-offline-unicorn-verification.md)                           | 离线 Unicorn RV32IMC + Capstone 5 项自动化仿真证明记录                                                                                                                                                     |
|  10  | [10-hifi4-dsp-and-extended-features-re.md](reports/10-hifi4-dsp-and-extended-features-re.md)               | `hifi4_sram.bin`（108 KB）DSP 能力边界、VU 遥测、WS2812B 24-bit RGB、60/80 ms 游戏低延迟、LDAC/多点连接                                                                                                    |
| 10-B | [10-bt8961b-reset-poweron-and-bt-latency-re.md](reports/10-bt8961b-reset-poweron-and-bt-latency-re.md)     | `WDTCON` 全表、`"bts"` 抢占喂狗、RAM `sw_reset_kick(4)`、`power_on_check_do` 关机门禁、`xcfg_cb`、真 `0x2B/0x2C` 蓝牙低延迟与 `1.2.6+` 锚点重验清单                                                        |
|  11  | [11-unified-firmware-v2-blueprint.md](reports/11-unified-firmware-v2-blueprint.md)                         | 统一自定义固件 `v2-lite` / `v2-full` / `v2-debug` 完整洞位（当前台账 `R0..R2/C1..C19/M1..M5`，共 27 洞）、NVRAM `v2_cfg_t` 与模块设计蓝图                                                                  |
| 11-B | [11-bt8961b-sys-mute-bit-forensics.md](reports/11-bt8961b-sys-mute-bit-forensics.md)                       | `sys_init` (`0x10024BEE`) 冷启置 `0x4E56D=1` 根因、`0x4E575 bit 1` (`sys_cb.mute`) 真相源反汇编（`0x100041BA`/`0x100246E0`/`0x10024716`/`0x1002474A`）与勘误 E-19                                          |
|  12  | [12-bt8961b-mode-switch-pop-and-ble-keepalive.md](reports/12-bt8961b-mode-switch-pop-and-ble-keepalive.md) | 切模式 5 重杂音根因与 `C18`/`C19` 软静音抑制（4 表末 `0x0E` + `v2_acm_i2s_reinit_safe` + 4 路 Exit/Enter + 跨模静音保护）、`PROMPT_MUTE` 跳播空等与 BLE `F23 SET USB` 易失 RAM 保活（Unicorn `Case U-09`） |

## 三、中文导读（`guides/`）

- [01-快速总览与核心发现.md](guides/01-快速总览与核心发现.md)
- [02-五大需求方案与隐藏功能清单.md](guides/02-五大需求方案与隐藏功能清单.md)
- [03-安全红线、固件分级与桌面软件规划.md](guides/03-安全红线、固件分级与桌面软件规划.md)
- [04-现有开源项目与官方软件对比.md](guides/04-现有开源项目与官方软件对比.md)

## 四、官方固件更新持续跟进机制

每当水月雨官方发布新版 MM3A 固件、提示音包或升级 MOONDROP Hub / Link 2.0 时，严格按 [UPSTREAM_UPDATE_SOP.md](../../firmware/baselines/UPSTREAM_UPDATE_SOP.md) 执行闭环迭代：

1. 运行 `make firmware-upstream-check` 探测官方目录是否有未收录的新固件版本。
2. 下载官方 `.fot` 到本地 gitignored 目录 `firmware/assets/official/`（**绝不提交二进制到 Git**）。
3. 运行 `python3 firmware/tools/check_upstream_firmware.py --diff-fot <旧基线.fot> <新版.fot>` 自动比对分区变化与全部代码洞（`R0..R2/C1..C19/M1..M5`，共 27 洞）占用情况。
4. 在 `docs/research/reports/` 追加新版差分分析报告（如 `12-firmware-1.2.6-diff.md`），并同步更新 [manifest.json](../../firmware/baselines/manifest.json)、[HARDWARE_PROTOCOL_SPEC.md](../HARDWARE_PROTOCOL_SPEC.md) 与 [firmware/patches/](../../firmware/patches/)。
5. 通过 Unicorn RV32IMC 离线仿真门禁与 `make verify` 后，再按需创建 OpenSpec 变更同步桌面/移动端协议层。
