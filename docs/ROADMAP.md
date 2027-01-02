# mm3a-studio 分阶段演进路线图

> **文档定位**：本文档定义 `mm3a-studio` 的工程里程碑、依赖关系与真机验证关口。所有新增特性均须经 `OpenSpec 2.x` 提案推进，且显式非目标（见 [FEATURE_TREE.md](./FEATURE_TREE.md)）未经重新授权不得混入任何里程碑。

## 阶段总览

```mermaid
flowchart LR
    S0["S0: 仓库基线与治理"] --> S1["S1: 权威文档与规则体系"]
    S1 --> S2["S2: Rust 核心与契约层<br/>(protocol / fot / transport / community)"]
    S2 --> S3["S3: 桌面三窗口与 CLI<br/>(Track A 零刷机 + 社区 + 调试台)"]
    S3 --> S4["S4: 固件 v2-lite/v2-full 与<br/>安全 BLE OTA 向导"]
    S4 --> S5["S5: 全 5 端扩展<br/>(Android/iOS + P1 声学/硬件扩展)"]
```

---

## S0：仓库基线（已完成）

- 初始化 Monorepo 根配置（`package.json`、`pnpm-workspace.yaml`、`biome.json`、`rust-toolchain.toml`、`rulesync.jsonc`、`openspec/config.yaml`、`.gitignore`、`.worktreeinclude`）。
- 锁定 `rulesync`、`@fission-ai/openspec` 与 `@biomejs/biome` 依赖。

## S1：治理体系与权威文档（已完成）

- 完善 `.rulesync/`（规则、命令、格式化钩子、MCP、权限、规划/审查子代理、项目上下文技能），并确立 **`main`（稳定正式版 `vX.Y.Z`）/ `dev`（日常开发与预览版 `vX.Y.Z-rc.N`）** 双分支双通道发布体系与「3+1 消化节拍」（配合 `make bump-version` 与 `release.yml` 分支强门禁）。
- 建立 `Makefile`、`scripts/verify.mjs`（并行门禁 + 串行 `interop`/`dto` 零漂移校验）、`.github/workflows/ci.yml`（Linux / macOS / Windows 矩阵）、`upstream-firmware-watch.yml`（每日海外抗抖动官方固件巡检）与 `.github/dependabot.yml`（覆盖 `/` 与 `/apps/studio`）。
- 产出权威文档套件：`README.md`、`api/README.md`、`docs/FEATURE_TREE.md`、`docs/ARCHITECTURE.md`、`docs/ROADMAP.md`、`docs/HARDWARE_PROTOCOL_SPEC.md`、`docs/MOONDROP_COMMUNITY_API.md`、`docs/VISUAL_DESIGN_AND_EASTER_EGGS.md`。
- 验收标准：`make sync`、`node scripts/verify.mjs --only agents` 与 `node scripts/verify.mjs --only spec` 退出码均为 `0`。

## S2：API-First 契约与 Rust 核心底座（已完成）

- 在 `api/` 下落盘三套权威契约：`moondrop-community/openapi.json`（OpenAPI 3.1）、`cli-json/{envelope,error-codes}.schema.json`（`schemaVersion: "1.0.0"` 与 11 个稳定错误码及精确退出码 `1..11`）与 `daemon-rpc/rpc.schema.json`。
- 落地并加固 Rust Edition 2024 Workspace（根 `Cargo.toml` 特性收窄，零弃用与默认 `unsafe_code = "deny"`，仅必要原生 FFI 隔离 crate 允许最小作用域豁免并附 `// SAFETY:`）：
  - `mm3a-protocol`：HID `0x4B`、BLE GAIA `F0/F5/F14/F16/F23/F24/F30/F31`、`Q8.8 ↔ 1/60 dB`、24 B 快照、`v2_cfg_t` NVRAM、`HID 0x26 page=1` / `0x29`、RBJ Biquad 与 AutoEQ 求解器（100% 离线单测）；
  - `mm3a-fot`：消费 `firmware/baselines/manifest.json` 唯一真相源、`.fot` 解析/全量 CRC/SHA-256/`857,088 B + 0xC6A3A868` 校验器（拦截 E-10 误标 `1.2.2`）+ sans-I/O `BleFf15OtaMachine` 状态机（对齐 Auth 无回复、`91 00 01`、14 B Start 回复、`seq` 从 `2` 起算、`90 8B FF` 终块与 ≥ 5 s 保连状态）；
  - `mm3a-transport`：对象安全 `HidTransport` / `BleTransport` / `GaiaTransport`、两级 Fail-Closed 物理身份门控与 `ActivationFence`；
  - `mm3a-community`：对齐 OpenAPI 3.1、`reqwest`（`rustls`）置于 `client` feature、多区域切换、过期前 5 分钟刷新与 E-10 拒收门禁；
  - `mm3a-core`：单拥有者异步串行队列、代际围栏、纯 BLE 能力探测、WebHID 串包显式错误、写后对账、`apply_peq_bands` 异常恢复、以及异步 OTA 驱动（`fsync` 回执 + 不可取消 ≥ 5 s 保连）；
  - `mm3a-daemon`：本地单拥有者守护进程（Unix Domain Socket `0600` / Windows Named Pipe `\\.\pipe\mm3a-daemon`）NDJSON JSON-RPC 2.0 服务骨架与方法契约；
  - `mm3a-cli`：`DeviceBackend` 抽象（`auto`/`direct`/`daemon`/`mock`）、全局 `--json` 稳定信封、`fot`/`protocol`/`schema`/`device` 子命令及契约集成测试。

## S3：桌面三窗口应用、跨平台原生能力与 SSOT 加固（macOS / Android 真机已验；Win/Linux/iOS 待真机签收）

- 桌面三窗口 `apps/studio`（`main` / `popover` / 按需透明 `mascot`，Tauri 2 + Svelte 5 Runes + Vite 8 + Tailwind CSS v4 + `bits-ui`）已落地多 Store/DI、Vitest 单测、正交外观极性 × 双变体主题与自定义工坊、三位原创透明 WebP 旗舰伙伴（米娅/小晴/露娜）、独立高频 `studio://vu-telemetry` 频道、真实跨平台开机自启（macOS LaunchAgent / Windows HKCU Run / Linux XDG `.desktop`）、`automation_runtime.rs` 跨平台前台应用检测与 Wayland 优雅降级、安全清单默认未勾选与原厂 `1.2.5` 音量滑块硬锁止。
- 验证金字塔（`scripts/verify.mjs`）已升级纳入 6 道反熵增自动化门禁（`verify_rust_architecture.mjs` 12 条存量文件棘轮 / `too_many_lines <= 28`、`verify_ui_architecture.mjs`、`verify_anti_false_green.mjs` 5 条规则含 0 遗留源码正则测试棘轮、`verify_workflow_hygiene.mjs`）、**`163` Rust DTO → `types.generated.ts` 零漂移校验**、Rust `--all-features` 与 `--no-default-features`、API Schema 校验、Vitest、`verify_dist_purity.mjs`、`make site-e2e-verify`（官网 CDP E2E）、跨语言 Python↔Rust `.fot`/`v2_cfg_t` 互验（`scripts/verify_fot_interop.py`）与条件 Unicorn 模块包回归（`firmware/tools/unicorn_verify/`）。
- 全 5 端（桌面 + Android + iOS）已落地 **匿名一键自动下载官方 `1.2.5` 基线 + E-10/SSRF 白名单/SHA-256 校验缓存 + 本地纯 Rust 合成 `v2-*`**（保留本地 `.fot` 导入与桌面离线构建兜底），并配合官方新版感知横幅与未知新版原厂安全兼容模式。
- **`v1.0.0-rc.4` 已达成里程碑收口**：
  - 固件与声学：全三档 `0..100`（`0.50 dB`/步）精细主音量与回滚安全双 NVRAM（`C21`）、`200 ms` BLE 广播抗干扰、`+40 ms` 一拖二+低延迟安全缓冲底线（`100/120 ms`）与暖重启状态存活、`NVRAM[0xEB]` `PROMPT_MUTE` 单一真相源、`peq_cm_save_800_safe`（`<24000 Hz` / `|gain|<=24 dB`）三档共享清洗；
  - 桌面与移动体验：Studio ↔ OS USB 音频双向音量/静音同步（`mm3a-os-audio`）、快速切源防断联连续性优化、单项与组合蓝牙功能提示横幅、内置双分类「声学与功能词典」、全端刷写风险免责提示、MIT `bilalgursen/liquid-glass` WebGL2 光学引擎与明暗落位一致、移动端按住搓动底栏与 44 px 触控工学、Android 原生返回手势栈/安全区/状态栏极性；
  - 全仓安全与质量门禁：`mm3a-daemon` 优雅退出 OTA 保连守卫、`ExitRequested` OTA 退出门禁、Windows Named Pipe DACL 与 `ShellExecuteW`、Android R8/明文禁止/来源校验、iOS ATS、零遗留前端 `readFileSync` 源码正则假绿测试与官网 CDP E2E（`make site-e2e-verify` / `make pre-release-check`）。
- **Track A（原厂 `1.2.5` 零刷机）与平台联调状态**：
  - **macOS（USB-C + 纯蓝牙）**：已完成实体 MM3A 探测、只读快照、托盘快捷调音同步与重启/重连真实 PEQ 回读（含 USB-C `mm3a-cli` 18 段 PEQ 临时写入 → 真实回读 → 逐位恢复闭环）；
  - **Android（ARM64，纯蓝牙）**：已完成 BLE 真机联调、返回手势栈与原生安全区适配（原生 USB OTG HID JNI 驱动尚未接线，当前诚实上报 `supports_usb_hid = false`）；
  - **Windows / Linux（x86_64 & ARM64）桌面**：CI 构建（含 Linux `.AppImage` / `.deb` / Arch Pacman `.pkg.tar.zst` / `.rpm`）通过，待社区真机反馈；
  - **iOS 移动端**：已完成 iOS 27.3 模拟器验证，待实体 iPhone 真机签收。
- 核心能力范围：
  - USB 信息读取、6 组预设与自适应 PEQ（原厂/`v2-lite` 8 段，`v2-full`/`v2-debug` 原生对称 18 段；`duckPreGainOnEqWrite` 防爆音、原厂 Flash 磨损保护与禁用高频 `0x23` 拖动）；
  - BLE GAIA L/R 互换 (`F30`)、EQ/PEQ (`F5`)、永久提示音静音与音量 (`F14`)、Sony LDAC 开关 (`F16`)、远程关机 (`F24`)；
  - 水月雨 Hub 社区 PEQ 浏览/搜索/试听/一键应用、官方参考/目标曲线、账号登录与云端同步；
  - 房间麦克风校准扫频 + AutoEQ + Equalizer APO / REW 双向导入导出；
  - 桌面自动化：全局自定义快捷键（含 Linux Wayland）、应用/场景自动触发、开机自启与静默最小化到托盘；
  - 免拆机固件调试台只读诊断视图。

## S4：统一自定义固件 `v2` 与安全 OTA 刷机闭环（macOS + 实体 MM3A 真机已签收）

- 已在 `firmware/` 落地声明式补丁配置 `firmware/patches/profiles/{v2-lite,v2-full,v2-debug}.toml`、`firmware/tools/build_patch.py` 静态安全门禁、动态加载 `manifest.json` 全部洞位（`R0..R2/C1..C24/M1..M5`，共 32 洞 / 96 锚点，`95/130/135` 补丁）的 `check_upstream_firmware.py` 与支持 `--patched-fot`/`--require-firmware` 的 `mm3a_unicorn_verify.py`（Check 1..8，含对称 18 段 PEQ Check 7、跨轨降级声学稳定 Check 8 `U-10`、切模式防杂音/高采样率保真重载/跨模静音/BLE `F23` RAM 保活 `Case U-09`、全三档 `0..100` 精细主音量 `Case U-12`、蓝牙一拖二与真配对 `U-MP-1..U-MP-6` 与双槽往返 `U-RT` 端到端仿真门禁）。
- **实体 MM3A 真机验证进展**（详细签收摘要见 [REAL_DEVICE_VERIFICATION_SOP.md](./REAL_DEVICE_VERIFICATION_SOP.md)；未测平台与实验室探针仍保持诚实待填）：
  1. **Phase 0（原厂零写入）**：macOS 纯蓝牙 `F0`/`F5`/`F14`/`F16`/`F30` 只读探测与快照、USB-C 基线及 `1.2.5` 回滚对比已通过；
  2. **Phase 1（`v2-lite` 最小闭环）**：已完成实体 MM3A 6 跳真机 OTA 实测（含 `W78B` `v2-lite`/`v2-full`/`v2-debug` 与免按键 `sw_reset_kick(4)` 6–10 s 自动重启回连 + 原厂 `1.2.5` 回滚闭环）；
  3. **Phase 2（`v2-full` / `v2-debug` 与 `v2.1`）**：`REQ-80` 双 `ACM8625S` 硅片实测通过（0.05 dB 平衡误差 `< 0.00003 dB`、`-3 dB` 单声道 180° 反相无爆音、2.5 kHz 分频 4/4 禁区拦截、`C15` EP0 追踪、USB/BLE 快速切源 24 连点 0 断联与五层消爆音、WS2812B 律动与 `v2-debug` 代理隔离）；`W90` 纯蓝牙 4 项回归 + 免按键无线刷回 `W78B v2-full` 通过；`W97`（`ac10e9d`）实体 USB-C `mm3a-cli` 18 段 PEQ 临时写入 → 真实回读 → 恢复原态逐位校验通过。

## S5：全 5 平台与已确认扩展全面落地

- **全 5 平台系统集成与打包配置**：统一归口 [packaging/README.md](../packaging/README.md)，包含 Linux `udev` (`35d8:012e`, `0660`/`uaccess`) 与 systemd/Wayland 快捷键、macOS 非沙盒 `Entitlements.plist` 与固定签名指引、Windows NSIS/MSI/Named Pipe 说明、Android（当前纯 BLE GATT；USB OTG HID JNI 驱动规划中）与 iOS（纯 BLE GATT，零 MFi）Tauri 2 Mobile 叠加配置。
  - **已实机验证**：macOS（USB-C + 纯蓝牙）、Android（ARM64 纯蓝牙）；
  - **待社区/真机签收**：Windows、Linux（x86_64 & ARM64，含 Arch Pacman `.pkg.tar.zst`）桌面（CI 构建通过，待社区真机反馈）、iOS（iOS 27.3 模拟器验证，待实体 iPhone 真机签收）；Android 原生 USB OTG HID 驱动留待后续迭代接线。
- **声学与硬件扩展（`v2.1` 协议扩展，严格沿用 E-16 非冲突槽位）**：
  - 实时硬件立体声 VU 表与真实采样率徽章（`0x14366/6A/68`、`SYS+0x52`，`HID 0x26 page=1` / `0x3B`）；
  - 0.05 dB 演播室级 L/R 平衡微调与一键单声道下混（`ACM8625S` `P04:0x7C..0x83` 与 `P04:0x20..0x2F`）；
  - 60 / 80 ms 蓝牙低延迟游戏模式（`0x1005E2D4/DE/92`，`HID 0x3C` / GAIA `F31`）；
  - 远程进配对与不关机清蓝牙配对表（`0x1002F5B0(0x0C)` / `0x1005E1CC()`）；
  - 蓝牙一拖二多点连接（Labs 实验门控 + LDAC 内存保护互斥策略，须实机压测）；
  - 可选 `XRES.bin` 静音包定制（开机音重定向至 `0x11003240`）；
  - 调试台扩展：双 `ACM8625S` I2C peek/poke（附安全护栏）、RAM 快照与 EP0 跟踪。

## 明确不在本路线图内

左右非对称分箱体 26 段 PEQ、夜间模式 3 段 MB-DRC、3 ms 热切混音器与有线 USB 刷机（`MSC 0xF0` / `HID 0x3A`）均属显式非目标，详见 [FEATURE_TREE.md](./FEATURE_TREE.md)。
