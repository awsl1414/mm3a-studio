# mm3a-studio 分阶段演进路线图

> **文档定位**：本文档定义 `mm3a-studio` 的工程里程碑、依赖关系与真机验证关口。所有新增特性均须经 `OpenSpec 2.x` 提案推进，且显式非目标（见 [FEATURE_TREE.md](./FEATURE_TREE.md)）未经重新授权不得混入任何里程碑。

## 阶段总览

```mermaid
flowchart LR
    S0["S0: 仓库基线与治理"] --> S1["S1: 权威文档与规则体系"]
    S1 --> S2["S2: Rust 核心与契约层<br/>(protocol / fot / transport / community)"]
    S2 --> S3["S3: 桌面双窗口与 CLI<br/>(Track A 零刷机 + 社区 + 调试台)"]
    S3 --> S4["S4: 固件 v2-lite/v2-full 与<br/>安全 BLE OTA 向导"]
    S4 --> S5["S5: 全 5 端扩展<br/>(Android/iOS + P1 声学/硬件扩展)"]
```

---

## S0：仓库基线（已完成）

- 初始化 Monorepo 根配置（`package.json`、`pnpm-workspace.yaml`、`biome.json`、`rust-toolchain.toml`、`rulesync.jsonc`、`openspec/config.yaml`、`.gitignore`、`.worktreeinclude`）。
- 锁定 `rulesync`、`@fission-ai/openspec` 与 `@biomejs/biome` 依赖。

## S1：治理体系与权威文档（当前阶段）

- 完善 `.rulesync/`（规则、命令、格式化钩子、MCP、权限、规划/审查子代理、项目上下文技能）。
- 建立 `Makefile`、`scripts/verify.mjs`（并行门禁，支持 `--only all|agents|spec|rust|web|firmware`）、`.github/workflows/ci.yml` 与 `.github/dependabot.yml`。
- 产出权威文档套件：`README.md`、`api/README.md`、`docs/FEATURE_TREE.md`、`docs/ARCHITECTURE.md`、`docs/ROADMAP.md`、`docs/HARDWARE_PROTOCOL_SPEC.md`、`docs/MOONDROP_COMMUNITY_API.md`。
- 验收标准：`make sync`、`node scripts/verify.mjs --only agents` 与 `node scripts/verify.mjs --only spec` 退出码均为 `0`。

## S2：API-First 契约与 Rust 核心底座

- 在 `api/` 下落盘 `moondrop-community`、`daemon-rpc` 与 `cli-json` 的初始 OpenAPI / JSON Schema 契约。
- 落地 Rust Edition 2024 Workspace：
  - `mm3a-protocol`：HID `0x4B`、BLE GAIA `F0/F5/F14/F16/F23/F24/F30/F31`、`Q8.8 ↔ 1/60 dB`、24 B 快照、RBJ Biquad 与 AutoEQ 求解器（100% 离线单测）；
  - `mm3a-fot`：`.fot` 解析/全量 CRC/SHA-256/`857,088 B + 0xC6A3A868` 校验器（含拦截 `1.2.2` 误标夹具测试）+ BLE `FF15` 安全 OTA 状态机（含 ≥ 5 s 保连状态约束）；
  - `mm3a-transport`：跨平台 HID/BLE 抽象与 Fail-Closed 物理身份门控；
  - `mm3a-community`：水月雨官方社区 REST 客户端、多区域切换、账号登录与 Token 刷新；
  - `mm3a-core`：单拥有者串行队列、`ActivationFence` 休眠唤醒恢复、`DeviceCapabilities` 双轨能力探测；
  - `mm3a-cli`：首版稳定 `--json` 命令集。

## S3：桌面双窗口应用（Track A 零刷机首发）

- 落地 `apps/studio`（Tauri 2 + Svelte 5 Runes + Vite 8 + Tailwind CSS v4 + `bits-ui`/`shadcn-svelte`），实现桌面**双窗口**：`main` 主控台与 `popover` 托盘快捷浮窗。
- 完整交付 **Track A（原厂 `1.2.5` 零刷机）** 功能：
  - USB 信息读取、6 组预设与 8 段 PEQ（`duckPreGainOnEqWrite` 防爆音、原厂 Flash 磨损保护与禁用高频 `0x23` 拖动）；
  - BLE GAIA L/R 互换 (`F30`)、EQ/PEQ (`F5`)、永久提示音静音与音量 (`F14`)、Sony LDAC 开关 (`F16`)、远程关机 (`F24`)；
  - 水月雨 Hub 社区 PEQ 浏览/搜索/试听/一键应用、官方参考/目标曲线、账号登录与云端同步；
  - 房间麦克风校准扫频 + AutoEQ + Equalizer APO / REW 双向导入导出；
  - 桌面自动化：全局自定义快捷键（含 Linux Wayland）、应用/场景自动触发、开机自启与静默最小化到托盘；
  - 免拆机固件调试台只读诊断视图。

## S4：统一自定义固件 `v2` 与安全 OTA 刷机闭环

- 在 `firmware/` 沉淀补丁构建工具与 Python + Unicorn RV32IMC 离线回归门禁（`stock → v2-lite → stock` 与 `v2-full` 往返仿真）。
- 在应用内交付**一键安全 BLE `FF15` OTA 刷机与回滚向导**（本地离线 `.fot` 构建器、`fsync` 回执、≥ 5 s 终块保连）。
- **必须按序通过真机验证关口**：
  1. **Phase 0（原厂零写入）**：原始 USB 193 B 描述符核对、只读 HID 探针、BLE `F30`/`F5`/`F14`/`F16` 实测；
  2. **Phase 1（`v2-lite` 最小闭环）**：UAC1 FU2 16 档原生音量与静音无爆音、Mode `19 → 6` 与 5 路输入直切、HID `0x30` 修复通过 Hub `Gu()`、HID `0x23` 零磨损验证、刷回官方 `1.2.5` 回滚验证；
  3. **Phase 2（`v2-full` 完整版）**：Module D 强制断连防蓝灯死机实测、动态自动休眠 (`0x39`/`0x2A`)、易失主音量 (`0x24`)、WS2812B LED (`0x25`)、24 B 快照 (`0x26`)、开机配置 (`0x29`) 与 BLE GAIA `F31`。

## S5：全 5 平台与已确认扩展全面落地

- **移动端打包与实测**：Android（BLE + USB OTG HID）与 iOS（BLE GATT，无需 MFi）。
- **声学与硬件扩展（`v2.1` 协议扩展，严格沿用 E-16 非冲突槽位）**：
  - 实时硬件立体声 VU 表与真实采样率徽章（`0x14366/6A/68`、`SYS+0x52`，`HID 0x26 page=1` / `0x3B`）；
  - 0.05 dB 演播室级 L/R 平衡微调与一键单声道下混（`ACM8625S` `P04:0x7C..0x83` 与 `P04:0x20..0x2F`）；
  - 60 / 80 ms 蓝牙低延迟游戏模式（`0x1005E2D4/DE/92`，`HID 0x3C` / GAIA `F31`）；
  - 远程进配对与不关机清蓝牙配对表（`0x1002F5B0(0x0C)` / `0x1005E1CC()`）；
  - 蓝牙一拖二多点连接（Labs 实验门控 + LDAC 内存保护互斥策略，须实机压测）；
  - 可选 `XRES.bin` 静音包定制（开机音重定向至 `0x11003240`）；
  - 调试台扩展：双 `ACM8625S` I2C peek/poke（附安全护栏）、RAM 快照与 EP0 跟踪。

## 明确不在本路线图内

18–26 段非对称分箱体 PEQ、夜间模式 3 段 MB-DRC、3 ms 热切混音器与有线 USB 刷机（`MSC 0xF0` / `HID 0x3A`）均属显式非目标，详见 [FEATURE_TREE.md](./FEATURE_TREE.md)。
