# mm3a-studio 系统架构设计

> **文档定位**：本文档描述 `mm3a-studio` 的 Monorepo 目录分层、双轨能力模型、API-First 与内部 IPC 边界、桌面三窗口与全 5 平台传输适配、以及并发/可靠性/固件安全架构。硬件底层真相见 [HARDWARE_PROTOCOL_SPEC.md](./HARDWARE_PROTOCOL_SPEC.md)，社区 API 契约见 [MOONDROP_COMMUNITY_API.md](./MOONDROP_COMMUNITY_API.md)。

## 一、总体分层架构

```mermaid
flowchart TB
    subgraph Clients["用户交互与自动化层"]
        MAIN["Main Studio 主控台窗口<br/>(Tauri 2 + Svelte 5 + Tailwind v4)"]
        POP["Tray Quick Popover 托盘浮窗<br/>(桌面端共享状态源)"]
        PET["Mascot 透明桌宠窗口<br/>(按需懒创建，零玻璃材质)"]
        MOB["Android / iOS 移动视图<br/>(Tauri 2 Mobile)"]
        CLI["mm3a-cli (--json)<br/>脚本 / Raycast / Alfred / Wayland"]
    end

    subgraph Contracts["契约边界"]
        DTO["Rust 强类型 DTO<br/>(Tauri 2 内部 Command/Event)"]
        APIF["API-First Schema (api/)<br/>daemon-rpc / cli-json / moondrop-community"]
    end

    subgraph Core["Rust Edition 2024 Workspace (crates/)"]
        MDAEM["mm3a-daemon<br/>本地单拥有者 IPC 服务<br/>(UDS 0600 / Named Pipe)"]
        MCORE["mm3a-core<br/>双轨能力位图 / 单拥有者串行队列<br/>ActivationFence / 场景触发 / 偏好存储"]
        MCOMM["mm3a-community<br/>MOONDROP Hub REST / 账号同步 / FR 曲线"]
        MFOT["mm3a-fot<br/>.fot 解析校验构建 / manifest SSOT<br/>mm3a-fot::ota sans-I/O FF15 状态机"]
        MTRANS["mm3a-transport<br/>对象安全 Hid/Ble/Gaia Transport<br/>两级 Fail-Closed 物理身份门控"]
        MPROTO["mm3a-protocol (纯层, 零 I/O)<br/>HID 0x4B / GAIA F0..F31 / v2_cfg_t<br/>Q8.8 <-> 1/60 dB / 24B 快照 / RBJ Biquad"]
    end

    subgraph Hardware["目标设备与外部服务"]
        MM3A["MOONDROP MM3A (MD-SP-007)<br/>原厂 1.2.5 或自定义固件 v2-lite / v2-full"]
        HUB["MOONDROP Hub API<br/>mitsukiai.moondroplab.tech<br/>cdn-service.moondroplab.tech"]
    end

    MAIN <--> DTO
    POP <--> DTO
    PET <--> DTO
    MOB <--> DTO
    CLI <--> APIF
    DTO <--> MCORE
    APIF <--> MDAEM
    MDAEM <--> MCORE
    MCORE --> MTRANS
    MCORE --> MFOT
    MCORE --> MCOMM
    MTRANS --> MPROTO
    MFOT --> MPROTO
    MFOT --> MTRANS
    MCOMM --> APIF
    MTRANS <--> MM3A
    MCOMM <--> HUB
```

---

## 二、Monorepo 目录结构

```text
mm3a-studio/
├── api/                         # API-First 契约（OpenAPI 3.1 / JSON Schema Draft 2020-12）
│   ├── README.md
│   ├── moondrop-community/      # openapi.json 社区 REST 契约
│   ├── daemon-rpc/              # rpc.schema.json 本地单拥有者守护进程 RPC 契约
│   └── cli-json/                # envelope.schema.json 与 error-codes.schema.json
├── apps/
│   └── studio/                  # @mm3a/studio: Tauri 2 + Svelte 5 + Vite 8 + Tailwind v4
│       ├── src/                 # 桌面三窗口（main / popover / mascot）与移动端自适应视图
│       └── src-tauri/           # Rust DTO Command/Event、mm3a-macos-glass、单通道通知、托盘与桌宠
├── crates/
│   ├── mm3a-protocol/           # 无 I/O 纯协议、v2_cfg_t 与声学数学库
│   ├── mm3a-fot/                # .fot 容器验证/补丁/重打包 + mm3a-fot::ota sans-I/O FF15 状态机
│   ├── mm3a-transport/          # 对象安全 HID/BLE/GAIA 抽象、两级身份门控与 ActivationFence
│   ├── mm3a-community/          # 对齐 OpenAPI 3.1 的官方社区 API 客户端与认证刷新（rustls）
│   ├── mm3a-ai/                 # 只读 AI 声学助手（OpenAI-Compatible/Anthropic/离线规则 + AiPeqGuard）
│   ├── mm3a-storage/            # 分级存储引擎（SQLite WAL + 独立 Blob 资产目录 + 脱敏导出）
│   ├── mm3a-core/               # 单拥有者异步串行队列、能力探测、PEQ 恢复与异步 OTA 驱动
│   ├── mm3a-daemon/             # 本地单拥有者守护进程（Unix Socket 0600 / Windows Named Pipe NDJSON RPC）
│   └── mm3a-cli/                # 独立 CLI 客户端（DeviceBackend + 稳定 --json 信封）
├── firmware/
│   ├── baselines/               # manifest.json 唯一真相源（27 洞位 / 67 锚点 / NVRAM / 禁令）与 SOP
│   ├── patches/profiles/        # 声明式 v2-lite / v2-full / v2-debug TOML 补丁配置
│   └── tools/                   # build_patch.py、check_upstream_firmware.py、Unicorn 仿真与单测
├── packaging/                   # 全 5 平台系统集成与打包配置（Linux / macOS / Windows / Android / iOS）
├── docs/                        # 唯一真相源权威文档套件（含 REAL_DEVICE_VERIFICATION_SOP.md）
├── openspec/                    # OpenSpec 2.x 规格与变更四件套
├── .rulesync/                   # Agent 规则、命令、钩子、子代理、技能唯一真相源
├── .github/                     # Linux/macOS/Windows CI 工作流矩阵与 Dependabot
├── scripts/
│   ├── verify.mjs               # 并行验证门禁脚本（含 API、Rust、Web、Firmware 与条件门禁）
│   └── verify_fot_interop.py    # Python ↔ Rust 跨语言 .fot 与 v2_cfg_t 互验脚本
├── Makefile                     # 统一开发、治理与缓存清理入口（含 make clean-artifacts）
└── .kache.toml / biome.json / Cargo.toml / package.json / pnpm-workspace.yaml
```

> **安全边界**：`.gitignore` 强制排除 `firmware/assets/`、`firmware/out/`、`*.fot`、`*.bin`、`*.elf` 与 `.env*`，绝不将官方专有固件或用户凭据提交至仓库。

---

## 三、双轨自适应能力模型（`DeviceCapabilities`）

项目采用**同一套应用与状态机**自动识别原厂 `1.2.5` 与自定义固件 `v2-lite` / `v2-full`：

1. **连接探测序列**：
   - USB HID 通道：发送 `OP=0x80` 只读探测 `0x0C`（固件版本字符串）、`0x26`（`v2` 原子快照）、`0x30`（检查 `reply[3] == 0x01` 以通过官方 `Gu()` 校验）、`0x39`（检查 `Gu()` 响应）。
   - BLE GAIA 通道：查询 `F0 CORE` 型号与版本（新版 `v2` 非蓝牙背景态放行严格 4 字节只读 `F0 op ∈ {0x01, 0x04, 0x05}`；对尚未放行 `F0` 返回 `ATT 0x08` 的旧版 `v2-full`/`v2-debug` 自动回退至 `F31 op 0x07` 紧凑快照），再依次探测 `F31`（`v2-full`/`v2-debug`）、`F23`（`v2-lite`）与 `F30`（`Stock125`）。
2. **轨道判定**：
   - **Track A（原厂 `1.2.5`）**：`HID 0x26` 无响应、`0x30` `reply[3] == 0x00`、`0x39` 丢弃 → 自动将 `flash_wear_on_pre_gain = true` 置位，**锁定高频 `0x23` 音量拖动**，启用 BLE `F14`/`F16`/`F24`/`F30`/`F5` 能力。
   - **Track B（`v2-lite`）**：检测到 UAC1 FU2 / `0x30` 修复 / `0x2D` 切换且无 `0x26` 快照 → 解锁原生音量、零磨损 `0x23`、5 路输入直切与 L/R 修复。
   - **Track B（`v2-full`）**：检测到 `HID 0x26` 快照或 GAIA `F31` → 解锁全套动态休眠、易失主音量 `0x24`、WS2812B LED `0x25`、开机默认源 `0x29` 及 `v2.1` 遥测/平衡/游戏低延迟扩展。
3. **UI 零硬编码分支**：前端 Svelte 5 组件仅读取 `DeviceCapabilities` 位图决定控件可用态、禁用原因与升级引导标签，严禁在前端散布固件版本号字符串判断。

---

## 四、API-First 与内部 IPC 分治策略

- **外部与跨进程边界（API-First）**：
  - `mm3a-community`、`mm3a-daemon` RPC 与 `mm3a-cli --json` 均先在 `api/` 下定义 OpenAPI / JSON Schema 契约，含显式 `schemaVersion` 与稳定错误码枚举。
- **Tauri 2 内部 IPC（Rust 强类型 DTO）**：
  - 桌面三窗口（`main` / `popover` / `mascot`）与移动端通过 Tauri Command / Event 与 `mm3a-core` 通信；数据结构以 Rust `#[derive(Serialize, Deserialize)]` DTO 为唯一真相源，前端 TypeScript 类型与 DTO 保持严格手写同步（**明确不引入 `tauri-specta` RC**，避免预发布依赖绑定与代码生成脆弱性）。
  - 高频硬件 VU 电平遥测通过独立频道 **`studio://vu-telemetry`** 推送，与低频全量设备快照 **`studio://snapshot`** 物理隔离，避免高频刷新触发无关视图重绘或递增快照 `revision`。

---

## 五、全 5 平台传输与桌面三窗口设计

### 5.1 桌面三窗口（macOS / Windows / Linux）

> **窗口标签统一说明**：桌面端 Tauri 配置中的窗口 ID 固定为 `main`、`popover` 与按需创建的 `mascot`，分别对应「**Main Studio 主控台窗口**（`main`）」、「**Tray Quick Popover 托盘快捷浮窗**（`popover`）」与「**独立透明桌面桌宠窗口**（`mascot`）」。

- **`main`（Main Studio）**：完整工作台（控制台、8/18 段自适应 PEQ & 房间校准 & AI 只读调音助手、独立频道实时 VU 与声学设置、社区调音浏览器、安全 OTA 向导、免拆机调试台、跨平台自动化与开机自启、系统通知与偏好设置）。
- **`popover`（Tray Quick Popover）**：轻量化托盘快捷浮窗，常驻渲染高频操作（输入源直切、主音量与静音、L/R 互换、EQ 预设切换、LED 开关/全黑、休眠开关与设备连接态）。
- **`mascot`（独立透明桌宠窗口）**：260×280 逻辑像素无边框透明置顶窗口，内置米娅/小晴/露娜三位原创透明 WebP 旗舰伙伴，支持零 `unsafe` 透明区鼠标穿透、四向停靠托盘浮窗、硬件实时联动与可选 AI 情境短气泡；macOS 原生液态玻璃（`mm3a-macos-glass`）仅作用于 `main` 与 `popover`，严禁作用于 `mascot`。
- 三个窗口共享同一 Rust `mm3a-core` 实例与单拥有者设备队列，通过 Tauri Event 广播增量快照，绝不各自持有独立 HID/BLE 句柄；系统通知统一走 Rust 单通道 `tauri-plugin-notification`；跨平台开机自启经 `autostart.rs`（macOS `LaunchAgent` / Windows `HKCU\...\Run` / Linux XDG `.desktop`）由 `spawn_blocking` 原子同步并支持失败回滚。

### 5.2 各平台传输与系统集成要点

完整配置模板、权限叠加文件与打包检查清单统一归口 [packaging/README.md](../packaging/README.md)。

- **macOS**（[packaging/macos/](../packaging/macos/)）：禁用 App Sandbox（否则 IOKit HID 报 `not permitted`）；使用固定签名证书（禁用 ad-hoc，避免 TCC `cdhash` 变更失效）；使用 `CoreAudio` + `IOKit` `IOUSBHostDevice` 祖先核验；监听 `NSWorkspace` 休眠/唤醒通知；守护进程端点 `$XDG_RUNTIME_DIR/mm3a-daemon.sock`（缺省回退 `/tmp/mm3a-daemon.sock`，`0600`）。
- **Windows**（[packaging/windows/](../packaging/windows/)）：使用 `hidapi` (`windows-native`) + `btleplug`；通过 `WASAPI` `IMMDeviceEnumerator` + `PKEY_Device_ContainerId` / `SetupAPI` 关联默认输出与 `VID_35D8&PID_012E` HID 节点；守护进程端点 `\\.\pipe\mm3a-daemon`。
- **Linux**（[packaging/linux/](../packaging/linux/)）：使用 `hidapi` (`linux-native-basic-udev`) + BlueZ；打包附带 `udev` 规则 `70-mm3a-studio.rules`（`ATTRS{idVendor}=="35d8", ATTRS{idProduct}=="012e", MODE="0660", TAG+="uaccess"`；前缀必须 `< 73` 以便早于 systemd `/usr/lib/udev/rules.d/73-seat-late.rules` 执行使 `uaccess` 生效）与 systemd 用户级单元 `mm3a-daemon.service`；PipeWire/ALSA `sysfs` `syspath` 匹配；Wayland 全局快捷键经 XDG Desktop Portal `GlobalShortcuts` 或 `mm3a-cli` 接入。
- **Android**（[packaging/android/](../packaging/android/)）：支持 BLE GATT（`00001100` / `0000FF12`，API 31+ `neverForLocation`）与 USB OTG HID（`0x4B`，过滤器 `13784:302`），通过权限声明与动态授权管理。
- **iOS**（[packaging/ios/](../packaging/ios/)）：仅走 **BLE GATT**（CoreBluetooth），无需 Apple MFi 认证，不申请 `ExternalAccessory` 或有线 HID 权限；仍可完整覆盖 L/R、预设/PEQ、提示音静音、LDAC、输入直切（`v2`）、休眠/LED（`v2-full`）与安全 `FF15` OTA 向导。

---

## 六、并发、设备身份门控与可靠性铁律

因 MM3A `HID 0x4B` **无校验和、无事务序号、无跨进程锁**，`mm3a-core` 强制实施 7 项铁律：

1. **单拥有者串行队列**：本机所有窗口、CLI 与自动化触发统一经单拥有者队列串行访问设备，严守实测间隔（普通查询 `50 ms`、PEQ 逐段 `25 ms`、EQ 预设切换 `150 ms`、Flash 提交 `200 ms`、打开/唤醒稳定期 `1000 ms`）。
2. **Fail-Closed 物理身份门控**：绝不凭设备名称包含 `"MM3A"` 放行写入，也不依赖原厂占位符 `HID 0x2C` (`"SN1234567890"`/`"SKU001"`) 或 GAIA `0x0003` 区分多机；必须验证音频输出与含 `[0x85, 0x4B]` 的 HID 节点共享同一物理 USB 祖先（`35D8:012E`）。
3. **强制排空读与严格回包匹配**：每次 GET 前执行最多 **64 次非阻塞排空读**丢弃陈旧报告；回复必须严格匹配 `buf[0]==0x4B && buf[1]==0x80 && buf[2]==cmd` 与对应长度白名单。
4. **防 STALL 传输策略**：优先使用异步中断 OUT 管道发送 64 B 帧，避免触发 `wMaxPacketSize=64` 边界及固件会直接 STALL 的 EP0 `SET_REPORT (0x09)`。
5. **休眠/唤醒代际围栏（`ActivationFence`）**：休眠前同步递增代际号并取消在途请求；**`deactivate(oldGen)` 在非活跃态下必须是幂等空操作**；唤醒后等待 `1000 ms` 再重采物理祖先节点。
6. **写后对账与 `1/60 dB` 量化容差**：关键写入执行读回对账（超时不盲目重放写操作）；`PRE_GAIN` 读回允许 `1/60 dB` 量化偏差（`≤ 0.03 dB`），`-32768` 与 `0` 精确匹配；检测到意外 `CMD` 回包时提示用户关闭浏览器版 MOONDROP Hub WebHID。
7. **PEQ 防爆音写入规程**：写 8 段（原厂/`v2-lite`）或对称 18 段（`v2-full`/`v2-debug`）PEQ (`0x09`) 时强制执行 `duckPreGainOnEqWrite`（先压低 `-128.0 dB` → 间隔 25 ms 写段 → 恢复钳位至 `≤ 0 dB` 的余量 → 仅用户保存时发 `0x01`/`0x04`）。
8. **BLE 非 BT 懒订阅与快速切源防断联**：`NativeBleTransport` 连接期仅强制订阅 GAIA TX (`1102`)，OTA TX (`FF14`) 在 Guard v2 返回 `ATT 0x08` 时暂缓并在进入蓝牙 OTA 前按需补订；`SessionState` 缓存 `usb_keepalive_ram_armed`，切源交互读超时放宽至 `1,200 ms`（3 次退避重试 `250/400/600 ms`）并设 `>= 2,000 ms` 静默保护窗；`probe_via_ble` 对 `F31 op 0x07` 首次超时执行短退避复探防止误降级 `V2Full→V2Lite`；`device_service` 严禁因单次 `ble_timeout` 驱逐健康 BLE 句柄（须连续 `>= 3` 次超时且探活失败）；前端 `DeviceStore` 执行 `120 ms` 输入切换意图合并防抖。
9. **全端 GitHub Releases 自升级与 OTA 硬拦截**：桌面端集成 `tauri-plugin-updater`（Ed25519 Minisign 验签、`Stable`/`Pre-release` 双轨、`release.yml` 签名产出 `latest.json`），移动端提供检新与下载引导；BLE `FF15` OTA 活跃期间硬拦截一切应用升级安装与重启。

---

## 七、并存治理与 CI 验证流水线

- **规则治理（`rulesync`）**：`.rulesync/` + `rulesync.jsonc` → `make sync` 生成各 Agent 配置，生成目录已忽略入库。
- **规格治理（`OpenSpec 2.x`）**：`openspec/specs/` + `openspec/changes/`，`make spec-validate` 执行 `doctor`、`--all --strict` 与 `--archived`。
- **并行门禁（`scripts/verify.mjs`）**：通过 `Promise.all` 并行运行以下检查组并输出精确耗时：
  - `agents`：`rulesync doctor` 与 `rulesync generate --check`；
  - `spec`：`openspec doctor`、`validate --all --strict` 与 `validate --archived`；
  - `api`：校验 `api/**/*.json` 全部 OpenAPI 3.1 / JSON Schema 基本不变量；
  - `rust`：`cargo fmt --check`、`clippy`（默认及 `--all-features`）、4 个核心 crate `--no-default-features` 检查与 `cargo test --workspace --all-features`；
  - `web`：`biome check .`、`svelte-check`、条件 Vitest（检测 `apps/studio/package.json` 的 `scripts.test`）与 `build`；
  - `firmware`：`py_compile`、`check_upstream_firmware.py --check-local`、`build_patch.py --validate-profiles`、`unittest` 离线单测与条件 `mm3a_unicorn_verify.py --require-firmware`；
  - `interop`（并行组全绿后串行执行，避免 Cargo 锁竞争）：`scripts/verify_fot_interop.py` 双向校验 Python ↔ Rust `.fot` 与 `v2_cfg_t` 字节级一致性。
- **跨平台 CI（`.github/workflows/ci.yml`）**：包含 `actionlint` 工作流检查与 `ubuntu-latest` / `macos-latest` / `windows-latest` 三平台矩阵；Linux 跑完整 `make sync && make verify`，macOS / Windows 跑 `api`、`rust`、`web` 与 `firmware` 离线门禁。
- **磁盘空间与 Rust 缓存优化（`.kache.toml`）**：仓库根目录启用 `kache` 自动共享编译单元与清理孤立 worktree `target`；日常可通过 `make clean-artifacts`（执行 `kache clean --units -y && kache clean --orphans -y`）按需回收构建空间。
