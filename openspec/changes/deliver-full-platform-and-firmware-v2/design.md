# Design: 全平台功能交付与统一自定义固件 v2/v2.1 架构与契约设计

## Context

详见 `proposal.md`（`## Why`）。本设计建立在 M0 封板基线（`0e68163`）与以下唯一真相源之上：
- 硬件、协议、容器与勘误 E-01..E-16：`docs/HARDWARE_PROTOCOL_SPEC.md`
- 机器可读固件基线、15 洞位、NVRAM `v2_cfg_t`、32 锚点与禁令：`firmware/baselines/manifest.json`
- 固件 `v2` 字节级蓝图与 `v2.1` 扩展逆向证据：`docs/research/reports/11-unified-firmware-v2-blueprint.md`、`docs/research/reports/10-hifi4-dsp-and-extended-features-re.md`
- 本地跨进程守护进程契约：`api/daemon-rpc/rpc.schema.json`（`schemaVersion: "1.0.0"`）

本设计为 M1–M3 全部并行工位冻结**零歧义接口签名、二进制偏移、错误边界与验收门禁**，使固件轨、核心库轨、守护进程/CLI 轨与桌面/移动端轨能够并行推进且无合并冲突。

```mermaid
flowchart TB
    subgraph W0["M1-W0 (本阶段契约与骨架)"]
        SPEC["OpenSpec 四件套"]
        RPC["api/daemon-rpc/rpc.schema.json"]
        DSKEL["crates/mm3a-daemon 骨架"]
    end

    subgraph W1["M1-W1 (三路并行)"]
        FW["固件轨: RV32IMC .S 补丁<br/>v2-lite / v2-full / v2-debug / v2.1 / XRES 静音<br/>Unicorn Case U-01..U-06 + 1674 块往返"]
        CORE["协议/容器/传输轨:<br/>mm3a-protocol v2.1 + AutoEQ + APO/REW<br/>mm3a-fot 离线构建 + hidapi / btleplug"]
        SRV["守护进程与服务轨:<br/>mm3a-daemon UDS/NamedPipe<br/>mm3a-core 自动化/Labs/调试护栏<br/>mm3a-community CredentialStore"]
    end

    subgraph W2["M1-W2 (跨进程集成)"]
        CLI["mm3a-cli 全命令树<br/>device / peq / fot / community / daemon"]
    end

    subgraph M2["M2 (桌面双窗口全功能)"]
        STUDIO["apps/studio: src-tauri 真实挂载<br/>房间校准 / 社区互动 / OTA 向导 / 调试台"]
    end

    subgraph M3["M3 (全 5 端打包与真机 SOP)"]
        PKG["Linux udev / macOS 非沙盒 / Windows<br/>Android OTG+BLE / iOS BLE / Phase 0-2 SOP"]
    end

    W0 --> FW & CORE & SRV
    CORE & SRV --> CLI
    CLI & CORE --> STUDIO
    FW & STUDIO --> PKG
```

## Goals / Non-Goals

### Goals
1. 定义 `v2-lite` / `v2-full` / `v2-debug` + `v2.1`（`HID 0x3B/0x3C/0x3D`）+ 可选 `XRES` 静音包的 RV32IMC 汇编构建链、15 洞位分工、防变砖门禁与 Unicorn 全套验收用例。
2. 定义 `mm3a-protocol`、`mm3a-fot`、`mm3a-transport` 的精确帧格式、8 段 AutoEQ 与 Equalizer APO/REW 互通模型、纯 Rust 离线 `.fot` 构建引擎以及真实 `hidapi`/`btleplug` 驱动架构。
3. 定义 `mm3a-daemon` 跨平台传输与 NDJSON JSON-RPC 2.0 行为、`mm3a-core` 自动化/实验门控/受控 I2C 调试护栏、`mm3a-community` 安全凭据存储抽象与 `mm3a-cli` 完整子命令树。
4. 定义 `apps/studio` 生产态真实控制器挂载、全功能双语 UI 契约、5 端打包配置及实体 MM3A 音箱 Phase 0/1/2 真机物理验证 SOP。

### Non-Goals
严格沿用 `proposal.md` 的 7 条显式非目标红线：不纳入 18–26 段非对称箱体 PEQ、夜间模式 3 段 MB-DRC、3 ms 无静音热切混音器、有线 USB 刷机（`MSC 0xF0` / `HID 0x3A`）、原厂 `1.2.5` 高频 `HID 0x23` 音量拖动、LHDC/LC3/aptX/UAC 2.0 伪支持，且绝不伪造实体硬件实测结论。

---

## Decisions

### Decision 1：固件 `v2-lite` / `v2-full` / `v2-debug` + `v2.1` + 可选 `XRES` 静音包设计

#### 1.1 RV32IMC 汇编编译与 `build_patch.py` 注入流水线
- **选择**：采用本机已验证可用的 LLVM 工具链 `clang --target=riscv32 -march=rv32imc -mabi=ilp32` + `llvm-mc` / `ld.lld` / `llvm-objcopy`，将声明式 `.S` 源码按洞位链接脚本（`-T` 固定精确运行虚拟地址 VMA）编译为纯机器码二进制节区，再由 `firmware/tools/build_patch.py` 注入官方基线 `1.2.5/XCOD.bin` 并执行 6 重静态安全门禁打包为 `857,088 B` `.fot`。
- **备选与舍弃**：手写硬编码十六进制机器码难以维护且易出跳转偏移错误；引入完整 `riscv64-unknown-elf-gcc` 依赖重且跨发行版不一致。采用 LLVM 工具链零额外交叉工具包依赖且可复现逐字节确定性产物。
- **6 重静态安全门禁（全量强制）**：
  1. 基线容器 E-10 校验（`857,088 B`、`FOT\0`、`QUEN`、`0xC6A3A868`）与 `1.2.5` SHA-256 (`e5e65eb5...`) 锁定；
  2. 禁用指令拦截（严禁任何 Profile 挂接 `HID 0x3A` 或 `MSC 0xF0`）；
  3. 洞位全零与无重叠核验（15 个洞位均由 `firmware/baselines/manifest.json` 加载，4 字节对齐且零交集，严禁触碰 `0x00000..0x0AF8F` 非尾端 RAM 活跃区）；
  4. 每个 Hook 位点 `expect_bytes` 逐字节核验；
  5. 不可变区零改动核验（默认构建确保 `boot_loader.bin`、`boot_header.bin`、`INFO (0x100..0x23C)` 与 `XRES.bin` SHA-256 与原厂 `1.2.5` 100% 字节一致；仅显式开启 `--xres-silent-pack` 时允许修改 `XRES` 目录表及对应 CRC）；
  6. `repack_fot` 全量回读自检（验证 1,215 扇区 `XCOD` CRC、439+3 扇区 `XRES` CRC、`region_table` 聚合 CRC、FOT 头 CRC 及 `0xD0200` 镜像头）。

#### 1.2 15 个零冲突洞位（`manifest.json`）与模块/Profile 分工表

| 洞位 ID | `XCOD` 范围 | 运行 VA 范围 | 容量 | 归属 Profile / 模块 | 精确职责与锚点约束 |
|---|---|---|---:|---|---|
| **原地 (0 Cave)** | `0x00C58A..0x00C62A` | `0x1000C58A..0x1000C62A` | 13 B 差分 | `v2-lite`+ / Module A | 切换 `ude_get_cfg_descriptor` 引用 `0x1000EC9C` (31 B `IT1→FU2→OT3`)，总描述符 `193 → 203 B`，零洞位占用（E-03）。 |
| **R0** | `0x00AF90..0x00AFDF` | `0x0002BB90..0x0002BBDF` | 80 B | `v2-full`+ / Module B (RAM) | `sleep_tick_gate`（挂钩 `0x0038DE`）、动态数字/模拟超时加载器（挂钩 `0x003914`/`0x003986`），规避 RAM→XIP `±1 MiB` 跳转限制。 |
| **R1** | `0x00AFE0..0x00AFFF` | `0x0002BBE0..0x0002BBFF` | 32 B | `v2-full`+ / 共享 RAM 镜像 | `0x2BBE0..0x2BBEF` 16 B NVRAM `v2_cfg_t` 镜像 + `0x2BBF0..0x2BBFF` 16 B 易失控制块（含 `v2_flash_commit_req`、`v2_profile_id` `1/2/3`）。 |
| **C1** | `0x00BE2C..0x00BFFF` | `0x1000BE2C..0x1000BFFF` | 468 B | `v2-lite`/`v2-full` / Module B | `v2_hid_hi_dispatch`（`0x00C076` 挂钩 `0x39`/`0x3B`/`0x3C`/`0x3D`，严禁 `0x3A`）、`v2_hid_low_dispatch`（`0x00C094` 挂钩 `0x01`/`0x04` 刷盘）、`0x24`/`0x25`/`0x26`/`0x29`/`0x2A`/`0x2E` 处理器。 |
| **C2** | `0x019A14..0x019BFF` | `0x10019A14..0x10019BFF` | 492 B | `v2-lite`/`v2-full` / Module B | `v2_msg794_guard`（`0x01E1F0` 零磨损门控）、`v2_bt_disc_timeout`（`0x01E92C`）、`v2_cfg_boot_load`（`0x024E34`）、`v2_boot_src_override`（`0x024EDC`）、`v2_led_filter_commit`（`0x0285B8`）、`v2_cfg_save_sync` + CRC-8。 |
| **C3** | `0x01BA08..0x01BBFF` | `0x1001BA08..0x1001BBFF` | 504 B | `v2-lite`+ / Module D (iCache 锁定) | 位于 `lock_code_fota [0x1001B200, 0x1001BC00)` 内：`v2_ota_disc_guard`（`0x01B702` 挂钩）+ `0x01B6B6` `3000 ms → 250 ms` 缩短，已提交断连直接写 `WDTCON = 0x0A000110` 绝不调用 `0x100219CE`/`0x10035ACA`。 |
| **M1** | `0x01C860..0x01C95B` | `0x1001C860..0x1001C95B` | 252 B | `v2-lite`+ / `mm3a-switch` 骨架 | `is_bt`/`source_packet`/`attr_guard`/`ota_guard`/`queue_guard`/`classic_guard`（挂钩 `0x0216B6`/`0x02186A`/`0x022648`/`0x0590BC`）。 |
| **C4** | `0x01C960..0x01C9FF` | `0x1001C960..0x1001C9FF` | 160 B | `v2-full`+ / Module C | `v2_bg_packet_allowlist`（从 `0x01C874` 挂载）：非稳定 BT 模式仅放行 F23/F30/F5/F31 及 TX CCCD，强制拒绝 `FF15`/F24/F16/CORE/Prepared Write；联动 `usb_keepalive_en`。 |
| **M2** | `0x01CA60..0x01CB23` | `0x1001CA60..0x1001CB23` | 196 B | `v2-lite`+ / `mm3a-switch` | `usb_source_handler`（HID `0x2D` 槽位 `0x00C0E8`）与 USB 隐私门控。 |
| **C5** | `0x01CB28..0x01CBFF` | `0x1001CB28..0x1001CBFF` | 216 B | `v2-lite`/`v2-full` / 共享写入器 | `v2_set_lr_reverse`（`0x00C0F4` & GAIA `0x027D42` 共享，恒调原厂 `0x1001D6DA` 分频安全重初始化）、`v2_set_auto_sleep`、`v2_fill_status_snapshot`（含 `page=0` 核心快照与 `page=1` VU/采样率遥测）。 |
| **M3** | `0x01EE70..0x01EE7F` | `0x1001EE70..0x1001EE7F` | 16 B | `v2-lite`+ / `mm3a-switch` | `activate_if_still_waiting`（`0x01EE3C` USB Mode `19 → 6` 直达修复）。 |
| **M4** | `0x01EE80..0x01EFEB` | `0x1001EE80..0x1001EFEB` | 364 B | `v2-lite`+ / `mm3a-switch` | BLE/SPP GAIA F23 (`0x2E`) 处理器与 `spp_guard`（挂钩 `0x0281B0`/`0x028290`）。 |
| **M5** | `0x0242E0..0x0243A5` | `0x100242E0..0x100243A5` | 198 B | `v2-lite`+ / `mm3a-switch` | `is_background`/`ka_mode`/`ka_exit`/`ka_tick`（挂钩 `0x01DDDC`/`0x01E4EA`/`0x01EC58`）。 |
| **C6** | `0x065BF8..0x065DFF` | `0x10065BF8..0x10065DFF` | 520 B | `v2-full`+ / Module C | BLE/SPP GAIA F31 (`0x3E/0x3F`, 全报文严格 `<= 20 B`) 统一控制平面（`op 0x01..0x09` 及 `v2.1` 扩展 `0x0A..0x0F`）。 |
| **C7** | `0x01B038..0x01B1FF` | `0x1001B038..0x1001B1FF` | 456 B | `v2-debug` / 诊断只读预留 | 环形诊断日志缓冲、白名单只读 RAM 快照与 EP0 跟踪；**严禁用于 `HID 0x3A`（E-15）**。 |
| **C8** | `0x04271C..0x0428FF` | `0x1004271C..0x100428FF` | 484 B | `v2-full` (`v2.1`) / `v2-debug` | `HID 0x3B`（VU 遥测）、`HID 0x3C`（BT 游戏模式 `0x1005E2D4/DE/92`、远程配对 `0x1002F5B0(0x0C)`、不关机清 PDL `0x1005E1CC()`、一拖二 Labs `0x17E54=2` + LDAC 互斥）、`HID 0x3D`（0.05 dB 平衡 `ACM8625S P04:0x7C..0x83` 与一键单声道 `-3 dB` 下混 `P04:0x20..0x2F`）与受控 `ACM8625S` I2C 读/写诊断（严禁 3 ms 无静音热切）。 |

#### 1.3 可选 `XRES` 静音包设计
- **触发方式**：独立开关 `--xres-silent-pack`（默认关闭，确保标准 `v2-lite`/`v2-full` 对 `XRES.bin` 零改动）。
- **实现规则**：仅修改 `XRES.bin` 163 项目录表（`0x00020..0x0147F`）中 7 个活跃提示音条目（`#15 en_connected.mp3`、`#17 en_disconnect.mp3`、`#24 en_max_vol.mp3`、`#25 en_mode_change.mp3`、`#37 en_pairing.mp3`、`#39 en_poweroff.mp3`、`#40 en_poweron.mp3`）的 `(flash_addr, size)` 字段，原地重定向至内置 160 B 纯静音条目 `en_aux_mode.mp3`（`flash_addr = 0x11003240, size = 160`）。
- **不变式**：目录项总数恒为 `163`、顺序不变、`hifi4_iram.bin`（`0x1BF60`）与 `hifi4_sram.bin`（`0x1C580`）字节偏移零位移；重加密受影响扇区（LFSR key `0x00000000 ^ sector_crc`）并重算 `XRES` 扇区 CRC 表、`region_table` 聚合 CRC 与 FOT 头 CRC。

#### 1.4 防变砖红线、Flash 磨损评估与回滚路径
- **防变砖边界**：`XCOD` 为单 Bank 原地覆写且 `boot_loader.bin` 无 USB/UART/按键救砖代码。所有构建严禁修改 `boot_loader.bin`、`boot_header.bin`、`INFO (0x100..0x23C)`；所有通道永久封锁 `HID 0x3A` / `MSC 0xF0`；仅经 BLE `FF15`（默认 `token = 0xFFFFFFFF`）并在稳定蓝牙模式下刷写，原厂升级时主机端必须通过不可取消任务保持 BLE 连接 `>= 5 s`。
- **SPI NOR Flash 磨损评估**：
  - Module A UAC1 音量调节与 `HID 0x24` 主音量均走 `0x10021020`（`cm_sync = 0` 零即时擦写）；
  - Module B `v2_msg794_guard` 拦截 `HID 0x23/0x09/0x0F` 的即时写盘，仅在显式 `HID 0x01`/`0x04` 时单次提交；
  - `v2_cfg_t`（16 B）驻留 Page 0 `0xC0..0xCF`（已驻留缓存页），单次配置变更仅触发一次 Page 0 写回，避免跨页换出擦写。
- **回滚路径**：通过物理旋钮或 BLE GAIA `F23 (0)` 切回蓝牙模式，拔掉 USB-C，使用本应用 OTA 向导刷回校验通过的官方 `MM3A-1.2.5.fot`（SHA-256 `e5e65eb5...`）。原厂 `1.2.5` 开机自然忽略未使用的 Page 0 `0xC0..0xE1`，零副作用恢复原厂态。

#### 1.5 Unicorn 离线仿真验收矩阵（Case `U-01..U-06` + 1,674 块双槽往返）
`firmware/tools/mm3a_unicorn_verify.py` 扩展以下 7 组必过门禁（在具备官方 `MM3A-1.2.5.fot` 与 `uv` 仿真环境时以 `--require-firmware` 强制全绿）：
- **Case U-01（Module A UAC1 FU2）**：仿真 `0x1000C526 (cfg=6)` 验证 `wTotalLength == 203`、`FU ID=2 [0x03,0x00,0x00]`、接口号 `0/1/2`；仿真 `0x1000CE36` 全部 17 档单调映射 + 拒收 `+256` + `cm_sync == 0`；仿真 `0x1000CE28` 静音/解除静音。
- **Case U-02（Module B 零磨损与 Hub `Gu()` 合规）**：仿真 `HID 0x23/0x09/0x0F → msg 0x794` 断言 `cm_sync == 0`；再发 `HID 0x01`/`0x04 → msg 0x794` 断言 `cm_sync == 2` 且 `v2_flash_commit_req` 清零；验证 `HID 0x30`/`0x39` GET 返回 `reply[3] == 0x01` 且 SET 触发 `0x1001D6DA` 与 NVRAM CRC-8 写回；验证 `HID 0x2E` 禁用态返回 `02 00 00`（E-08）与 `HID 0x24`/`0x26`。
- **Case U-03（RAM 重定位动态休眠、WS2812B 与冷启恢复）**：映射 `XCOD[0x03400..0x0B000] → RAM 0x24000..0x2BC00`，验证 `auto_sleep=0` 跑 1,200 拍不触发待机、`auto_sleep=1 + tmo=60 s` 在第 60/61 拍精确熄灯并置 `SYS+0x6E=0`；验证 `0x1001E92C` 返回 `180` / `-1`；验证 `0x100285B8` 在 `bri=0` 全黑与自定义 RGB 缩放；验证 `0x10024E34`/`0x10024EDC` 冷启恢复（空 Flash 落默认值，有效记录恢复 `lr_rev`/`auto_sleep`/`prompt_mute`/`boot_default_source`）。
- **Case U-04（Module C 背景 Guard v2 与 GAIA F31）**：在 Mode 7 (AUX) 验证 F23/F30/F5/F31 放行、`FF15`/F24/F16/CORE/Prepared Write 全部被拒（ATT `0x08`）；验证 Mode 6 (USB) 下 `usb_keepalive_en` `0/1` 切换；验证 `F31 op 0x07` 下行严格 `<= 20 B`。
- **Case U-05（Module D 防蓝灯死机）**：验证已提交（`fot_state[0x1F] |= 3, 0x14498=1`）后立即断连时 `0x100219CE` 与 `0x10035ACA` 调用次数均为 `0` 且 `WDTCON (0x68) == 0x0A000110`；验证中途断连安全调用 `0x100219CE`；验证正常连接下 `250 ms` 触发复位。
- **Case U-06（`v2.1` 协议扩展安全验证）**：验证 `HID 0x3B` 读取 `0x14366/6A/68`、`SYS+0x52`、`0x21711`、`0x41774`；验证 `HID 0x3C` 调用 `0x1005E2D4/DE/92`、`0x1002F5B0(0x0C)`、`0x1005E1CC()`（不置 `MODE=12`）与一拖二 `0x17E54=2` 时强制清零 `SYS+0x4F`（LDAC 互斥）；验证 `HID 0x3D` 0.05 dB 平衡仅接受 `<= 0 dB` 且 Ch1/Ch2 同步写 `P04:0x7C..0x83`、单声道 `-3 dB` 下混保持 Ch2 180° 反相。
- **Case U-RT（1,674 块双槽往返 + `XRES` 静音包校验）**：仿真 `stock 1.2.5 → v2-full → stock 1.2.5` 完整 1,674 × 512 B 双槽写入，验证每台机独有 `0xE037` 6 B ID（`0x152..0x157`）与 22 B 校准数据（`0x227..0x23C`）逐字节保留、Boot Slot `0 ↔ 1` 切换无误、全量扇区 CRC 零错，以及 `--xres-silent-pack` 生成的 `.fot` 163 项目录与 HiFi4 偏移零错位。

---

### Decision 2：`mm3a-protocol` / `mm3a-fot` / `mm3a-transport` 扩展设计

#### 2.1 `mm3a-protocol`：`v2.1` 精确帧、8 段 AutoEQ 与 Equalizer APO / REW 双向互通
所有命令号、字节偏移与物理上下限唯一归口 `mm3a-protocol::constants`：

1. **`v2.1` USB HID `0x4B` 扩展帧（与 `GAIA F31 op 0x0A..0x0F` 对齐，BLE RX 恒 `<= 20 B`）**：
   - **`HID 0x3B` (`VU_TELEMETRY`, 只读)**：
     - 请求：`[0x4B, 0x80, 0x3B, 0x00]`
     - 响应（`LEN = 14`）：`[0x4B, 0x80, 0x3B, 0x0E, left_u16_le(2), right_u16_le(2), avg_u16_le(2), sys52_sr_idx(1), clip_flags(1), bt_conn_state(1), bt_link_count(1), bt_codec_id(1), bt_latency_ms_u16_le(2), bt_game_mode(1)]`。与 `HID 0x26 page=1` 共享同一 `StereoVuTelemetry`（补齐 `bt_codec`、`bt_latency_ms`、`bt_game_mode`、`bt_link_count` 可选字段）。
   - **`HID 0x3C` (`BT_CTRL`, R/W)**：
     - 子操作码 `sub_op` 位于 `in[4]`：
       - `0x01`: 读/写游戏低延迟模式（W: `[0x01, en(0|1)]`；R: `[0x01, en, latency_ms_lo, latency_ms_hi]`）
       - `0x02`: 远程进入配对（W: `[0x02, 0x01]` → 调 `0x1002F5B0(0x0C)`）
       - `0x03`: 不关机清除蓝牙配对表 PDL（W: `[0x03, 0x01]` → 调 `0x1005E1CC()`，区别于原厂 `0x05` 关机）
       - `0x04`: 蓝牙一拖二 Labs 开关（W: `[0x04, en(0|1), force_disable_ldac(1)]`；当 `en == 1` 且 `force_disable_ldac != 1` 时协议层直接返回 `ProtocolError::InvalidParameter` 强制 LDAC 内存互斥）
   - **`HID 0x3D` (`ACOUSTIC_CAL`, R/W)**：
     - 子操作码 `sub_op` 位于 `in[4]`：
       - `0x01`: `0.05 dB` L/R 平衡微调（W: `[0x01, left_steps_u16_le, right_steps_u16_le, persist(0|1)]`，单位为 `0.05 dB` 非负衰减步数 `0..=480` 即 `0.00..-24.00 dB`，杜绝正增益）
       - `0x02`: 一键单声道 `-3 dB` 下混（W: `[0x02, en(0|1)]`；R: `[0x02, en]`）
2. **AutoEQ 8 段安全 PEQ 求解器（`mm3a-protocol::autoeq`）**：
   - 公开类型：`FrPoint { freq_hz: f64, spl_db: f64 }`、`TargetCurveProfile`（`Hifi` / `Monitor` / `Movie` / `Vocal`）、`AutoEqOptions { sample_rate_hz: f64, max_boost_db: f32, band_count: usize /* 固定上限 8 */ }`、`AutoEqSolution { bands: Vec<PeqBand>, recommended_pre_gain_db: f32, rms_error_before_db: f32, rms_error_after_db: f32 }`。
   - 算法约束：纯 Rust 零外部数值库依赖；对实测频响在对数频率栅格（`20 Hz..20 kHz`）插值对齐目标曲线，执行多轮坐标下降/残差峰谷拟合最多 8 段 `PeqBand`（频率钳位 `20..20000 Hz`、Q 钳位 `0.3..12.0`、单段增益钳位 `[-12.0, max_boost_db]`），并复用 `recommended_pre_gain_db` 计算严格 `<= 0.0 dB` 的防削波 `PRE_GAIN`（钳位 `[-128.0, 0.0]` dB，绝不输出正值，E-07）。
3. **Equalizer APO / REW 双向文本解析与序列化（`mm3a-protocol::apo`）**：
   - 公开函数：`parse_apo_text(input: &str) -> Result<ApoPeqDocument, ProtocolError>`、`format_apo_text(doc: &ApoPeqDocument) -> String`。
   - 支持标准 Equalizer APO 与 REW 导出语法：`Preamp: -3.5 dB`、`Filter 1: ON PK Fc 1000 Hz Gain 3.5 dB Q 1.41`（支持 `PK`/`PEQ`、`LS`/`LSC`/`LSC 6dB`、`HS`/`HSC`、`LP`/`LPQ`、`HP`/`HPQ`、`OFF`/`None`；自动忽略 `#` 注释与空行；超过 8 个启用段时返回明确 `ProtocolError::InvalidParameter` 而非静默截断；正值 `Preamp` 自动记录原始值并在转换设备余量时严格钳位 `<= 0.0 dB`）。

#### 2.2 `mm3a-fot` 纯 Rust 离线补丁应用引擎（`mm3a-fot::patcher`）
- **动机**：桌面应用与 Android/iOS 移动端需要在无 Python 环境下，基于用户提供的官方 `MM3A-1.2.5.fot` 本地安全构建 `v2-lite`/`v2-full`/`v2-debug` 或可选 `XRES` 静音包 `.fot`。
- **接口契约**：
  - `PatchChunk { id: String, xcod_offset: u32, expect_bytes: Vec<u8>, patch_bytes: Vec<u8> }`
  - `PatchBundleSpec { profile_id: String, v2_profile_id: u8, baseline_sha256: String, required_caves: Vec<String>, patches: Vec<PatchChunk>, enable_xres_silent_pack: bool }`
  - `apply_patch_bundle(stock_fot: &[u8], spec: &PatchBundleSpec) -> Result<PatchedFotArtifact, FotError>`
- **安全门禁与 Python `build_patch.py` 100% 同构**：复用 `mm3a-fot` 内嵌 `manifest.json`，逐项执行 E-10 容器与 SHA-256 校验、禁用命令/洞位边界核验、`expect_bytes` 核验、不可变区保护、可选 `XRES` 7 条目重定向至 `0x11003240 (160 B)`、LFSR 重加密与全量 CRC 重打包，并对产物回读复验通过后输出 SHA-256 与构建报告。

#### 2.3 `mm3a-transport` 真实跨平台硬件驱动（`native-hid` / `native-ble`）
- **`NativeHidTransport`（`#[cfg(feature = "native-hid")]`）**：
  - 使用 `hidapi` 枚举 `VID 0x35D8 / PID 0x012E`，打开前解析原始 Report Descriptor 校验包含 `[0x85, 0x4B]`（Report ID `0x4B`），否则 fail-closed 拒绝。
  - 将阻塞式 `hidapi::HidDevice` 封装在专用 OS 工作线程中，通过 `tokio::sync::mpsc` + `oneshot` 暴露异步对象安全 `HidTransport` 接口，严禁在 Tokio worker 线程直接阻塞。
  - 按平台采集物理 USB 祖先路径：Linux 读 `/sys/class/hidraw/<dev>/device` 规范化 `syspath`；macOS 读 `IOKit` `IOUSBHostDevice` registry path/location ID；Windows 读 `SetupAPI` device instance parent / `ContainerId`。缺少祖先路径或设备身份时返回 `identity() == None` 触发上层 fail-closed 拒绝。
  - GET 前执行最多 64 次非阻塞排空读；优先走异步中断 OUT 写入 64 B 帧，绝不调用会触发 STALL 的 EP0 `SET_REPORT (0x09)`。
- **`NativeBleTransport`（`#[cfg(feature = "native-ble")]`）**：
  - 使用 `btleplug` 扫描并过滤含 `00001100-d102-11e1-9b23-00025b00a5a5`（GAIA）或 `0000FF12-0000-1000-8000-00805F9B34FB`（OTA）GATT 服务的真实设备，禁止仅凭广播名含 `"MM3A"` 放行。
  - 订阅 `1102`（GAIA TX Notify）与 `FF14`（OTA Notify）通知流，暴露真实协商 ATT MTU（回退保守 23 B），按 `1101`（Write / Write-Without-Response）与 `FF15`（Write-Without-Response）路由下行帧。

---

### Decision 3：`crates/mm3a-daemon`、`mm3a-core`、`mm3a-community` 与 `mm3a-cli` 设计

#### 3.1 `crates/mm3a-daemon` 单拥有者跨进程服务
- **传输层与端点唯一约定**：
  - Linux / macOS：Unix Domain Socket `$XDG_RUNTIME_DIR/mm3a-daemon.sock`（缺省回退 `/tmp/mm3a-daemon.sock`），启动前检测并清理失效 stale socket，创建后强制权限 `0600` 仅当前用户可读写。
  - Windows：Named Pipe `\\.\pipe\mm3a-daemon`（基于 `tokio::net::windows::named_pipe`，无需任何新第三方依赖）。
- **帧协议与并发模型**：
  - 严格采用 NDJSON（每条 JSON 独占一行 `\n` 结尾，单行上限 256 KiB 防 OOM），请求/响应/事件 100% 校验 `api/daemon-rpc/rpc.schema.json`（`schemaVersion: "1.0.0"`）。
  - 守护进程内部维护唯一 `Arc<Mm3aController>` 与 `tokio::sync::broadcast::Sender<RpcEvent>`：所有并发客户端连接异步读写，硬件操作经控制器单拥有者锁严格串行化；任何状态变更递增单调 `revision` 并向订阅客户端广播 `device.snapshot_updated` / `ota.progress` / `device.vu_telemetry` / `automation.rule_triggered`；请求带 `expectedRevision` 且与当前 `revision` 不符时立即拒绝返回 `INVALID_ARGS`。
- **Wave 0 骨架边界（本阶段已落地）**：`crates/mm3a-daemon` 零新第三方依赖，已提供 `DaemonConfig`、`RpcMethod`（与扩展后的 `rpc.schema.json` 1:1 对齐）、`RpcRequest`/`RpcResponse`、`DaemonRuntime` 与 `daemon.ping`/`daemon.health`/`daemon.status` 派发及单测；M1-W1 在此骨架上直接实现监听循环与全部业务方法路由。

#### 3.2 `mm3a-core` 全业务命令、热插拔、场景自动化与安全护栏
- **全业务命令**：补齐 `v2.1`（`set_lr_balance`、`set_mono_downmix`、`set_bt_game_mode`、`bt_enter_pairing`、`bt_clear_pdl`、`set_multipoint_labs`、`read_vu_telemetry_v21`）、`set_off_timer`、`set_prompt_tone`、`set_ldac`、`power_off` 与显式确认 `clear_bt_pair_and_power_off(DangerousActionConfirm::Confirmed)`。
- **热插拔与自动发现调度器**：周期或系统事件驱动扫描 USB/BLE，发现变更时走 `verify_usb_device_fail_closed` / `verify_ble_fail_closed`，通过 `attach_hid`/`attach_ble` 更新句柄并自动执行 `probe_capabilities()`；休眠前调用 `invalidate_for_sleep()`，唤醒后等待 `1000 ms` 再重采物理祖先节点并 `reactivate()`。
- **场景自动触发引擎（`mm3a-core::automation`）**：纯逻辑规则求值器（条件：`ForegroundApp` / `AudioOutputDevice` / `TimeWindow`；动作：切换输入源、EQ 预设、PEQ 配置、主音量、LED 或自动休眠；支持优先级、防抖冷却期与规则启停），与平台采集解耦以保证 100% 离线单测覆盖。
- **蓝牙一拖二 Labs 互斥护栏**：调用 `set_multipoint_labs(true)` 时必须携带 `acknowledge_labs_risk = true`，且默认先经 GAIA `F16` 或 `HID 0x3C` 关闭 Sony LDAC（防止 `0x1000BC40` 双倍 A2DP 缓冲溢出）；开启一拖二期间若尝试开启 LDAC，控制器显式返回 `CoreError::MultipointLdacConflict`（对应 RPC `UNSUPPORTED_CAPABILITY` + `recoverable: true`）。
- **免拆机调试台受控 `ACM8625S` I2C 护栏（`mm3a-core::debug_guard`）**：
  - 仅放行 8 位芯片地址 `0x58`（右/主箱）与 `0x5C`（左/副箱）；
  - 禁止写入任何 `2.5 kHz` 四阶主动分频系数寄存器区（防止烧毁高音单元）；
  - 禁止对 `Page 0x04: 0x20..0x2F` 单独反相 Ch1 或 Ch2（必须保持 Ch2 相对 Ch1 180° 反相）；
  - 禁止将 `Page 0x05: 0x4C/0x74/0x9C` 保护 DRC 阈值抬高至高于原厂 `1.2.5` 安全限值（Low `-19.50 dBFS`、Mid `-13.50 dBFS`、High `-16.50 dBFS`）；
  - 所有写入必须经 `acknowledge_crossover_guard = true` 并记录审计日志。

#### 3.3 `mm3a-community` 安全凭据存储抽象（`CredentialStore`）
- 定义跨平台同步/异步安全存储 Trait `CredentialStore`（`load(&self, region)`、`save(&self, region, creds)`、`delete(&self, region)`）。
- 提供三种实现：
  1. `SystemKeyringStore`（系统安全凭据库适配接口，条件启用）；
  2. `IsolatedFileCredentialStore`（独立凭据文件，Unix 强制 `0600` 权限，路径与普通 `StudioPreferences` JSON 严格分离）；
  3. `InMemoryCredentialStore`（供测试使用）。
- 所有凭据结构体实现脱敏 `Debug`（不输出 Access/Refresh Token 与密码），并在 Token 过期前 300 s 通过并发 CAS 自动刷新。

#### 3.4 `mm3a-cli` 全能力子命令树
保持全局 `--json` 对齐 `api/cli-json/envelope.schema.json`（`schemaVersion: "1.0.0"`）与 `error-codes.schema.json`（11 个稳定错误码与退出码 `1..11`）：
- `mm3a-cli device <list|probe|snapshot|source|volume|mute|lr|balance|mono|sleep|led|boot|prompt|ldac|vu|bt|power-off|clear-bt-pair>`（其中 `clear-bt-pair` 必须显式传 `--confirm-clear-bt-and-power-off`）
- `mm3a-cli peq <preset|get|apply|autoeq|import-apo|export-apo>`
- `mm3a-cli fot <inspect|build|verify|ota-preflight|ota-flash>`
- `mm3a-cli community <login|logout|status|search|download|apply|curves>`
- `mm3a-cli daemon <ping|status|start|stop>`

---

### Decision 4：`apps/studio` 桌面双窗口全功能 + 5 端打包与真机验证 SOP

#### 4.1 `src-tauri` 真实挂载与契约防漂移
- **生产态 Fail-Closed 初始化**：生产构建中 `src-tauri` 真实挂载 `Mm3aController`（或经 `DaemonRpcBackend` 连接 `mm3a-daemon`），在尚未发现并通过 Fail-Closed 身份校验的物理设备前，严格返回 `connected: false`、`track: FirmwareTrack::Stock125`（锁定高频 `0x23` 滑块），严禁注入 Mock 设备或伪造已连接快照。
- **开发预览隔离**：Mock 演示模式仅允许在 `#[cfg(debug_assertions)]` 且显式环境变量或 `import.meta.env.DEV` 下开启，绝不编入生产 `dist` 与发布二进制。
- **内部 IPC 单一真相源**：继续复用 `mm3a-protocol`/`mm3a-core`/`mm3a-fot` DTO（不引入 `tauri-specta` RC），同步扩展 `StudioSnapshotDto`（含 `vuTelemetry`、`lrBalance`、`monoDownmix`、`btGameMode`、`multipointLabs`、`otaProgress`、`communitySession`）与 `studio-contract.fixture.json` Rust↔Vitest 双向断言。

#### 4.2 前端全功能双语视图（Svelte 5 Runes + 多 Store + 零缓存 i18n）
- **房间校准与 AutoEQ 面板**：支持测量频响导入/扫频采集向导、目标曲线选择（`hifi`/`monitor`/`movie`/`vocal`）、实时 RBJ 频响曲线预览、防削波 `PRE_GAIN` 显示、以及 Equalizer APO / REW 文本一键导入导出。
- **社区账号与互动面板**：支持 `cn`/`global`/`hmt`/`jp` 四区域切换、登录/登出、Token 状态展示、社区 PEQ 搜索筛选试听一键应用、点赞/收藏/我的调音/上传发布，并透明展示 E-10 误标拦截状态。
- **一键安全 BLE `FF15` OTA 与回滚向导**：集成离线 `.fot` 构建器（用户选择官方基线镜像构建 `v2-lite`/`v2-full` 或原厂回滚包）、5 项安全确认清单（**全部默认未勾选**）、`watch` 驱动的实时分块进度条与 **≥ 5 s 终块保连不可取消倒计时**。
- **免拆机调试台 & Labs & 危险确认**：环形日志查看、受控 `ACM8625S` I2C 读/写（前置显示分频安全护栏说明与确认）、只读 RAM 快照、一拖二 Labs 显式实验标识与 LDAC 自动互斥提示、原厂 `HID 0x05` 显式二次危险确认弹窗（写明“清空蓝牙配对并立即关机”）。
- **视觉与 i18n**：全部新增文案与错误映射完整覆盖 `zh-CN` 与 `en-US`（预留 `ja-JP`），Store 仅存稳定键/枚举绝不缓存译文；保持双主题（星月监听 / 樱羽晴空）+ 隐藏超频彩蛋 + 原创声学助教与纯净监听模式。

#### 4.3 全 5 平台打包与系统集成
- **Linux**：提供 `99-mm3a-studio.rules`（`SUBSYSTEM=="hidraw", ATTRS{idVendor}=="35d8", ATTRS{idProduct}=="012e", MODE="0660", TAG+="uaccess"`），Wayland 全局快捷键经 XDG Desktop Portal `GlobalShortcuts` 或绑定 `mm3a-cli` 命令实现。
- **macOS**：提供非沙盒 `Entitlements.plist`（禁止 `com.apple.security.app-sandbox`，确保 IOKit HID 权限）与固定开发者证书签名指引（避免 ad-hoc `cdhash` 变更失效），保留 `NSWorkspace` 休眠/唤醒 `ActivationFence` 联动。
- **Windows**：NSIS/MSI 打包配置、Named Pipe 守护进程与 WASAPI `ContainerId` 物理祖先门控。
- **Android / iOS（Tauri 2 Mobile）**：条件编译剥离桌面托盘/单实例插件；Android 声明 BLE 扫描连接与 USB Host (OTG) 设备过滤（`35d8:012e`）；iOS 声明 `NSBluetoothAlwaysUsageDescription` 纯 BLE GATT，零 MFi 依赖。

#### 4.4 实体 MM3A 音箱真机验证 SOP（Phase 0 / Phase 1 / Phase 2）
所有真机验证条目单独归档至操作 SOP 文档，绝不与离线仿真门禁混淆：
- **Phase 0（原厂 `1.2.5` 零写入基线）**：核对 193 B USB 描述符、只读 HID 探针、确认 `0x23` 高频拖动被三层拦截、实测 BLE `F30`/`F5`/`F14`/`F16`/`F24`。
- **Phase 1（`v2-lite` 最小闭环 + 回滚）**：BLE `FF15` 刷入（保持 ≥ 5 s）、验证 UAC1 FU2 203 B 描述符与 16 档原生音量/静音无爆音、Mode `19 → 6` 与 5 路输入直切、`HID 0x30` 通过 Hub `Gu()`、`HID 0x23` 零磨损、刷回 `MM3A-1.2.5.fot` 验证干净回滚。
- **Phase 2（`v2-full` + `v2.1` 全功能）**：实测 Module D 主动断连 250 ms 冷启无蓝灯死机、动态休眠（`0x39`/`0x2A`）、易失主音量（`0x24`）、WS2812B（`0x25`）、24 B 快照（`0x26`）、GAIA `F31`、VU/采样率（`0x3B`）、游戏低延迟/远程配对/清 PDL（`0x3C`）、0.05 dB 平衡与单声道（`0x3D`）以及一拖二 Labs 内存压力测试。

---

## Risks / Trade-offs

- **[Risk] 单 Bank `XCOD` 刷机中途断电或有缺陷机器码导致无法进入 BLE OTA 变砖** → **Mitigation**: 强制先通过 6 重静态门禁 + Unicorn Case `U-01..U-06` + 1,674 块双槽往返仿真；按 `v2-lite → v2-full` 分级上真机；永久封锁 `HID 0x3A` / `MSC 0xF0`；刷机向导强制 5 项默认未勾选安全确认与交流供电稳定检查。
- **[Risk] 蓝牙一拖二（`BT_2ACL`）与 Sony LDAC 并发引发 `0x1000BC40` 双倍 A2DP 缓冲溢出** → **Mitigation**: UI 明确归入 Labs 实验门控，协议层、控制器与守护进程默认强制开启一拖二时自动关闭 LDAC 并阻止两者同时启用。
- **[Risk] 调试台 `ACM8625S` I2C 误写破坏 2.5 kHz 主动分频或高音相位导致烧毁单元** → **Mitigation**: `mm3a-core::debug_guard` 与 `rpc.schema.json` 实施强白名单，仅允许 `0x58`/`0x5C`，硬拦截分频系数区、单声道反相及高于原厂的 DRC 阈值。
- **[Risk] 下游多路工位并行开发引发跨 crate 接口漂移或根 `Cargo.toml` 冲突** → **Mitigation**: Wave 0 提前冻结 `rpc.schema.json`、预挂 `crates/mm3a-daemon` 骨架并在本设计中锁定全部模块签名与写入边界。
- **[Risk] 真实硬件驱动（`hidapi`/`btleplug`）在无实体设备 CI 环境中难以运行集成测试** → **Mitigation**: 保持对象安全 Trait 与 `mock` feature 解耦，所有业务逻辑通过 `InMemoryMockTransport` 在 CI 100% 验证，`native-hid`/`native-ble` 在三平台 CI 编译并通过单元级描述符/UUID 过滤测试。

## Migration Plan

1. **Wave 0（本提交）**：落盘 OpenSpec 四件套、向后兼容扩展 `api/daemon-rpc/rpc.schema.json`、挂载 `crates/mm3a-daemon` 骨架并通过 `make verify`。
2. **Wave 1（三路并行）**：固件轨、核心库轨、守护进程/服务轨分别在各自隔离路径开发并合入 `main`，每路合入前均跑 `make verify`。
3. **Wave 2 & M2/M3（集成与打包）**：依次合入 `mm3a-cli` 全命令树、`apps/studio` 全功能双窗口与 5 端打包配置，全部 `tasks.md` 勾选且 `make verify` 全绿后执行 `make spec-archive CHANGE=deliver-full-platform-and-firmware-v2`。
4. **真机签收**：在实体 MM3A 音箱上按 Phase 0 → Phase 1 → Phase 2 SOP 顺序执行并记录实测证据，任何异常即时经 BLE `FF15` 回滚至官方 `MM3A-1.2.5.fot`。

## Open Questions

以下实体硬件物理特性无法仅靠离线仿真最终定案，已明确归入 Phase 0/1/2 真机验证 SOP，不阻塞本变更的设计与离线交付：
1. `v2-lite` UAC1 FU2 静音（`0x1000C014`）在真实 `ACM8625S` 功放上的无爆音表现与 macOS/Windows/Linux 音量曲线手感。
2. Module D（`250 ms` WDT + `v2_ota_disc_guard`）在真实 BLE RF 链路于 `90 8B FF` 后立刻断连的冷启表现。
3. `BT_2ACL` 一拖二在双宿主连接下的实机内存与稳定性上限（以及关闭 LDAC 后的长期压力表现）。
4. `ACM8625S` 播放正弦波期间热写 `P04:0x7C..0x83` 平衡微调与 `P04:0x20..0x2F` 单声道下混的声学无爆音表现。
5. 开机提示音 `en_poweron.mp3` 与 NVRAM `0xEB` 读取时序，决定日常是否需要默认启用可选 `XRES` 静音包。
