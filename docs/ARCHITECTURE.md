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
        DTO["163 Rust DTO → types.generated.ts<br/>(schemars 零运行期新增依赖 SSOT)"]
        APIF["API-First Schema (api/)<br/>daemon-rpc / cli-json / moondrop-community"]
    end

    subgraph Core["Rust Edition 2024 Workspace (crates/, 9 Crate)"]
        MDAEM["mm3a-daemon<br/>本地单拥有者 IPC 服务<br/>(UDS 0600 / Named Pipe)"]
        MCLI["mm3a-cli<br/>DeviceBackend / --json 信封"]
        MCORE["mm3a-core<br/>双轨能力位图 / 单拥有者串行队列<br/>ActivationFence / 场景触发 / 调试护栏"]
        MAI["mm3a-ai<br/>只读 AI 声学助手 / AiPeqGuard"]
        MSTOR["mm3a-storage<br/>SQLite WAL / Blob 资产 / 脱敏导出"]
        MCOMM["mm3a-community<br/>MOONDROP Hub REST / 官方 fot 安全下载"]
        MFOT["mm3a-fot<br/>.fot 校验构建 / manifest SSOT<br/>patcher / sans-I/O FF15 状态机"]
        MTRANS["mm3a-transport<br/>对象安全 Hid/Ble/Gaia Transport<br/>两级 Fail-Closed 物理身份门控"]
        MPROTO["mm3a-protocol (纯层, 零 I/O, wasm32)<br/>HID 0x4B / GAIA F0..F31 / v2_cfg_t<br/>Q8.8 <-> 1/60 dB / 24B 快照 / RBJ Biquad"]
    end

    subgraph Hardware["目标设备与外部服务"]
        MM3A["MOONDROP MM3A (MD-SP-007)<br/>原厂 1.2.5 或自定义固件 v2-lite / v2-full"]
        HUB["MOONDROP Hub API<br/>cdn-service.moondroplab.tech<br/>cdn / kaigai.cdn.moondroplab.tech"]
    end

    MAIN <--> DTO
    POP <--> DTO
    PET <--> DTO
    MOB <--> DTO
    CLI <--> MCLI
    MCLI <--> APIF
    DTO <--> MCORE
    APIF <--> MDAEM
    MDAEM <--> MCORE
    MCORE --> MTRANS
    MCORE --> MFOT
    MCORE --> MCOMM
    MCORE --> MAI
    MCORE --> MSTOR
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
│   ├── site/                    # @mm3a/site: 双语产品官网（GitHub Pages 自动部署）
│   └── studio/                  # @mm3a/studio: Tauri 2 + Svelte 5 + Vite 8 + Tailwind v4
│       ├── src/                 # 桌面三窗与移动视图、components/{ui,firmware,mobile}/、lib/{liquid-glass,mobile,ui-engines,ambient-engine,mock,controllers,dev,stores/{device,theme},bluetooth-feature-advisories.ts,types.generated.ts}
│       └── src-tauri/           # 子模块化 Rust 壳层（commands/、services/{device/,mobile_discovery.rs,official_firmware.rs}、bridge/、snapshot/、mascot/、liquid_glass/、vendor/{mm3a-macos-glass,mm3a-ios-tabbar,mm3a-os-audio}/、tests/）
├── crates/                      # 9 个子模块化 Rust Crate（生产文件受 600/800 L 门禁约束）
│   ├── mm3a-protocol/           # 无 I/O 纯协议、v2_cfg_t 与声学数学库（原生支持 wasm32-unknown-unknown）
│   ├── mm3a-fot/                # .fot 容器验证/补丁/重打包 + patcher + sans-I/O FF15 状态机
│   ├── mm3a-transport/          # 对象安全 HID/BLE/GAIA 抽象、两级身份门控与 ActivationFence
│   ├── mm3a-community/          # 对齐 OpenAPI 3.1 的社区 API 客户端与安全官方 .fot 下载（rustls，双 CDN 容灾）
│   ├── mm3a-ai/                 # 只读 AI 声学助手（OpenAI-Compatible/Anthropic/离线规则 + AiPeqGuard）
│   ├── mm3a-storage/            # 分级存储引擎（SQLite WAL + 独立 Blob 资产目录 + 脱敏导出）
│   ├── mm3a-core/               # 单拥有者异步串行队列、能力探测、PEQ 恢复、调试护栏与异步 OTA 驱动
│   ├── mm3a-daemon/             # 本地单拥有者守护进程（Unix Socket 0600 / Windows Named Pipe NDJSON RPC）
│   └── mm3a-cli/                # 独立 CLI 客户端（DeviceBackend + 稳定 --json 信封）
├── firmware/
│   ├── baselines/               # manifest.json 唯一真相源（32 洞位 / 96 锚点 / NVRAM / 禁令）与 UPSTREAM_UPDATE_SOP.md
│   ├── patches/                 # src/*.S、ld/、profiles/{v2-lite,v2-full,v2-debug}.toml 与确定性预编译 bundles/*.json（95/130/135 补丁）
│   └── tools/                   # build_patch.py、check_upstream_firmware.py、mm3a_unicorn_verify.py（unicorn_verify/ 模块包）与单测
├── packaging/                   # 全 5 平台系统集成与打包配置（Linux / macOS / Windows / Android / iOS）
├── docs/                        # 唯一真相源权威文档套件（含 REAL_DEVICE_VERIFICATION_SOP.md）
├── openspec/                    # OpenSpec 2.x 规格与变更四件套
├── .rulesync/                   # Agent 规则、命令、钩子、子代理、技能唯一真相源
├── .github/workflows/           # ci.yml、release.yml、site-pages.yml 与每日巡检 upstream-firmware-watch.yml
├── scripts/
│   ├── verify.mjs               # 预算受控三阶段 DAG 验证编排器（agents/spec/api/rust/web/firmware/site + --profile pre-release/test-fast）
│   ├── run_rust_tests.mjs       # 零依赖预算受控并行 Rust 测试调度器（自动探测 cargo-nextest，LPT 重任务优先）
│   ├── generate_studio_types.mjs # 163 Rust DTO → apps/studio/src/lib/types.generated.ts 自动生成与零漂移校验
│   ├── verify_rust_architecture.mjs # Rust 8 条静态红线与反膨胀棘轮（600/800 L、12 条存量文件棘轮、too_many_lines<=28、block_on=0、Feature/TLS）
│   ├── verify_ui_architecture.mjs   # Svelte/GPU/UI 分层静态守门（规则源 scripts/ui-arch/）
│   ├── verify_anti_false_green.mjs  # 5 条反假绿灯与零吞错守门（含 0 遗留前端 readFileSync 源码正则测试棘轮）
│   ├── verify_workflow_hygiene.mjs  # GitHub Actions 40 位 SHA 锁定与内联脚本卫生门禁
│   ├── verify_dist_purity.mjs   # 生产 dist/ 零 Mock/调试残留纯净度门禁
│   ├── e2e/verify_site_e2e.mjs  # 官网双语交互、下载中心与比较页 Headless Chromium CDP E2E 门禁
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
- **Tauri 2 内部 IPC（163 Rust DTO → TS 自动生成 SSOT 管线）**：
  - 桌面三窗口（`main` / `popover` / `mascot`）与移动端通过 Tauri Command / Event 与 `mm3a-core` 通信；数据结构以 Rust `#[derive(Serialize, Deserialize)]` DTO 为唯一真相源，通过 feature-gated `schemars`（运行期零新增依赖，明确不引入 `tauri-specta` RC）+ `scripts/generate_studio_types.mjs` 自动生成 **`163`** 个 TypeScript DTO 至 `apps/studio/src/lib/types.generated.ts`（`make sync-dto` / `make check-dto`），并由 `studio-contract.fixture.json` 维持双向契约断言。
  - 官方固件自动获取链路同样归口该架构：`apps/studio/src-tauri/src/services/official_firmware.rs` 编排 `mm3a-community` 安全下载（E-10 过滤 + SSRF 官方静态 CDN 白名单 + `cdn.moondroplab.tech` ↔ `kaigai.cdn.moondroplab.tech` 双源容灾 + 2 MiB 有界流读与精确 `857,088 B` 校验）与 `mm3a-fot::patcher`（SHA-256 硬锁定 + 本地 `bundles/*.json` 合成），全程卸载至 `tokio::task::spawn_blocking`。
  - 高频硬件 VU 电平遥测通过独立频道 **`studio://vu-telemetry`** 推送，与低频全量设备快照 **`studio://snapshot`** 物理隔离，避免高频刷新触发无关视图重绘或递增快照 `revision`。

---

## 五、全 5 平台传输与桌面三窗口设计

### 5.1 桌面三窗口（macOS / Windows / Linux）

> **窗口标签统一说明**：桌面端 Tauri 配置中的窗口 ID 固定为 `main`、`popover` 与按需创建的 `mascot`，分别对应「**Main Studio 主控台窗口**（`main`）」、「**Tray Quick Popover 托盘快捷浮窗**（`popover`）」与「**独立透明桌面桌宠窗口**（`mascot`）」。

- **`main`（Main Studio）**：完整工作台（控制台、8/18 段自适应 PEQ & 房间校准 & AI 只读调音助手、独立频道实时 VU 与声学设置、社区调音浏览器、安全 OTA 向导、免拆机调试台、跨平台自动化与开机自启、系统通知与偏好设置）。
- **`popover`（Tray Quick Popover）**：轻量化托盘快捷浮窗，常驻渲染高频操作（输入源直切、主音量与静音、L/R 互换、EQ 预设切换、LED 开关/全黑、休眠开关与设备连接态）。
- **`mascot`（独立透明桌宠窗口）**：260×280 逻辑像素无边框透明置顶窗口，内置米娅/小晴/露娜三位原创透明 WebP 旗舰伙伴，支持零 `unsafe` 透明区鼠标穿透、四向停靠托盘浮窗、硬件实时联动与可选 AI 情境短气泡；macOS 原生液态玻璃（`mm3a-macos-glass`）仅作用于 `main` 与 `popover`，严禁作用于 `mascot`。
- 三个窗口共享同一 Rust `mm3a-core` 实例与单拥有者设备队列，通过 Tauri Event 广播增量快照，绝不各自持有独立 HID/BLE 句柄；系统通知统一走 Rust 单通道 `tauri-plugin-notification`；跨平台开机自启经 `autostart.rs`（macOS `LaunchAgent` / Windows `HKCU\...\Run` / Linux XDG `.desktop`）由 `spawn_blocking` 原子同步并支持失败回滚。
- **WebGL2 液态玻璃光学引擎与移动端底栏物理（MIT 上游移植）**：前端液态玻璃渲染核 `apps/studio/src/lib/liquid-glass/{optical-constants,droplet-lifecycle,shaders,renderer,geometry,dom-capture,scissor,engine,types,index}.ts` 与移动端悬浮底栏物理驱动 `apps/studio/src/lib/mobile/{tab-bar-motion,dock-motion-driver}.ts` 均基于 **MIT 协议**移植适配自 [`bilalgursen/liquid-glass`](https://github.com/bilalgursen/liquid-glass)（commit `64e81488d06060c6e5d3a4625a25d8fcf31afc0b`，授权全文见 `apps/studio/src/lib/liquid-glass/LICENSE-UPSTREAM-MIT.txt`）；配合拆解后的 `apps/studio/src/lib/ui-engines/{liquid-segment-controller.svelte,segment-dom-mount,segment-physics-stepper,segment-pointer-session,segment-selection-sync,thumb-dom-sync}.ts` 实现中心 1:1 清晰高原、边缘薄倒角微折射、最高 `3×` DPR 清晰字形、`computeHandoffEnvelope()` 落位零跳变衔接与静息 0% GPU 开销（历史兼容入口 `liquid-glass-gl.ts` 与 `dom-extractors.ts` 及对应 3 条遗留文件行数棘轮均已移除）。

### 5.2 各平台传输与系统集成要点

完整配置模板、权限叠加文件与打包检查清单统一归口 [packaging/README.md](../packaging/README.md)。桌面三端通过独立 vendor crate **`apps/studio/src-tauri/vendor/mm3a-os-audio`**（`CoreAudio` / `WASAPI` / Linux `wpctl`/`pactl`/`amixer`）隔离原生音频 FFI 并实现 Studio ↔ OS USB 音频端点双向音量与静音同步（同级 vendor 隔离 crate 另有 `mm3a-macos-glass` 与 `mm3a-ios-tabbar`）。

- **macOS**（[packaging/macos/](../packaging/macos/)）：禁用 App Sandbox（否则 IOKit HID 报 `not permitted`）；使用固定签名证书（禁用 ad-hoc，避免 TCC `cdhash` 变更失效）；使用 `CoreAudio` + `IOKit` `IOUSBHostDevice` 祖先核验；监听 `NSWorkspace` 休眠/唤醒通知；守护进程端点 `$XDG_RUNTIME_DIR/mm3a-daemon.sock`（缺省回退 `/tmp/mm3a-daemon.sock`，`0600`）。
- **Windows**（[packaging/windows/](../packaging/windows/)）：使用 `hidapi` (`windows-native`) + `btleplug`；通过 `WASAPI` `IMMDeviceEnumerator` + `PKEY_Device_ContainerId` / `SetupAPI`（含 `usbccgp` 复合设备祖先归一化）关联默认输出与 `VID_35D8&PID_012E` HID 节点；守护进程端点 `\\.\pipe\mm3a-daemon` 启用 **`reject_remote_clients(true)` + 仅当前用户安全 DACL**；应用内打开外部更新链接通过 Win32 **`ShellExecuteW`** + URL 元字符白名单，杜绝 `cmd /C start` 注入风险；前台窗口检测走原生 Win32 FFI。
- **Linux**（[packaging/linux/](../packaging/linux/)）：使用 `hidapi` (`linux-native-basic-udev`) + BlueZ；打包附带 `udev` 规则 `70-mm3a-studio.rules`（`ATTRS{idVendor}=="35d8", ATTRS{idProduct}=="012e", MODE="0660", TAG+="uaccess"`；前缀必须 `< 73` 以便早于 systemd `/usr/lib/udev/rules.d/73-seat-late.rules` 执行使 `uaccess` 生效）与 systemd 用户级单元 `mm3a-daemon.service`；PipeWire/ALSA `sysfs` `syspath` 匹配；Wayland 全局快捷键经 XDG Desktop Portal `GlobalShortcuts` 或 `mm3a-cli` 接入。
- **Android**（[packaging/android/](../packaging/android/)）：当前移动入口走 **BLE GATT**（`00001100` / `0000FF12`，API 31+ `neverForLocation`；原生 USB OTG HID JNI 驱动尚未接线，`PlatformCapabilities.supports_usb_hid = false`、`mobile_discovery.rs` 跳过空转轮询）；发布包启用 **R8/ProGuard 混淆压缩**、Release `network_security_config.xml` 强制禁用明文流量（`cleartextTrafficPermitted="false"`，仅 Debug 变体开放本地联调）、`MainActivity.kt` 校验可信来源（`isTrustedAppOrigin`）拦截非受信任 WebView 权限请求，并集成原生返回手势栈（`OnBackPressedCallback`）、系统状态栏/导航栏亮暗对比度（`WindowInsetsControllerCompat`）与原生安全区边距注入。
- **iOS**（[packaging/ios/](../packaging/ios/)）：仅走 **BLE GATT**（CoreBluetooth，经 `services/mobile_discovery.rs` 与防丢失唤醒死锁的 `MobileMonitorGate` 驱动），无需 Apple MFi 认证，不申请 `ExternalAccessory` 或有线 HID 权限；`Info.plist` 收紧 **ATS（App Transport Security）** 策略，完整覆盖 L/R、预设/PEQ、提示音静音、LDAC、输入直切（`v2`）、休眠/LED（`v2-full`）与安全 `FF15` OTA 向导。

---

## 六、并发、设备身份门控与可靠性铁律

因 MM3A `HID 0x4B` **无校验和、无事务序号、无跨进程锁**，`mm3a-core` 强制实施 9 项铁律：

1. **单拥有者串行队列**：本机所有窗口、CLI 与自动化触发统一经单拥有者队列串行访问设备，严守实测间隔（普通查询 `50 ms`、PEQ 逐段 `25 ms`、EQ 预设切换 `150 ms`、Flash 提交 `200 ms`、打开/唤醒稳定期 `1000 ms`）。
2. **Fail-Closed 物理身份门控**：绝不凭设备名称包含 `"MM3A"` 放行写入，也不依赖原厂占位符 `HID 0x2C` (`"SN1234567890"`/`"SKU001"`) 或 GAIA `0x0003` 区分多机；必须验证音频输出与含 `[0x85, 0x4B]` 的 HID 节点共享同一物理 USB 祖先（`35D8:012E`）。
3. **强制排空读与严格回包匹配**：每次 GET 前执行最多 **64 次非阻塞排空读**丢弃陈旧报告；回复必须严格匹配 `buf[0]==0x4B && buf[1]==0x80 && buf[2]==cmd` 与对应长度白名单。
4. **防 STALL 传输策略**：优先使用异步中断 OUT 管道发送 64 B 帧，避免触发 `wMaxPacketSize=64` 边界及固件会直接 STALL 的 EP0 `SET_REPORT (0x09)`。
5. **休眠/唤醒代际围栏（`ActivationFence`）**：休眠前同步递增代际号并取消在途请求；**`deactivate(oldGen)` 在非活跃态下必须是幂等空操作**；唤醒后等待 `1000 ms` 再重采物理祖先节点。
6. **写后对账与 `1/60 dB` 量化容差**：关键写入执行读回对账（超时不盲目重放写操作）；`PRE_GAIN` 读回允许 `1/60 dB` 量化偏差（`≤ 0.03 dB`），`-32768` 与 `0` 精确匹配；检测到意外 `CMD` 回包时提示用户关闭浏览器版 MOONDROP Hub WebHID。
7. **PEQ 防爆音写入规程**：写 8 段（原厂/`v2-lite`）或对称 18 段（`v2-full`/`v2-debug`）PEQ (`0x09`) 时强制执行 `duckPreGainOnEqWrite`（先压低 `-128.0 dB` → 间隔 25 ms 写段 → 恢复钳位至 `≤ 0 dB` 的余量 → 仅用户保存时发 `0x01`/`0x04`）。
8. **BLE 非 BT 懒订阅与快速切源防断联**：`NativeBleTransport` 连接期仅强制订阅 GAIA TX (`1102`)，OTA TX (`FF14`) 在 Guard v2 返回 `ATT 0x08` 时暂缓并在进入蓝牙 OTA 前按需补订；`SessionState` 缓存 `usb_keepalive_ram_armed`，切源交互读超时放宽至 `1,200 ms`（3 次退避重试 `250/400/600 ms`）并设 `>= 2,000 ms` 静默保护窗；`probe_via_ble` 对 `F31 op 0x07` 首次超时执行短退避复探防止误降级 `V2Full→V2Lite`；`device_service` 严禁因单次 `ble_timeout` 驱逐健康 BLE 句柄（须连续 `>= 3` 次超时且探活失败）；前端 `DeviceStore` 执行 `120 ms` 输入切换意图合并防抖。
9. **全端自升级、退出门禁与守护进程 OTA 优雅停机护栏**：桌面端集成 `tauri-plugin-updater`（Ed25519 Minisign 验签、`Stable`/`Pre-release` 双轨、`release.yml` 签名产出 `latest.json`），移动端提供检新与下载引导；BLE `FF15` OTA 活动期与 `>= 5 s` 保连窗口内，桌面端硬拦截应用升级安装/重启及 `ExitRequested` 退出，本地守护进程（`mm3a-daemon` `main.rs` / `runtime/ota_handlers.rs`）收到 `SIGINT`/`SIGTERM` 时自动等待在途 OTA 与保连期安全收敛后再退出，Unix 套接字创建原子化 `0600` 权限防并发竞态。

---

## 七、并存治理、反熵增门禁与 CI/巡检流水线

- **双分支与「3+1 消化节拍」**：**`main`** 为稳定发布分支，日常开发一律在 **`dev`** 分支推进；每 3 个功能波次或每次 `dev → main` 合入发版前执行 1 次轻量消化巡检（拆分、去重、依赖/Feature 清理、OpenSpec 归档与文档口径校准）。
- **6 道反熵增自动化防线（Agent-First）**：
  1. 生产单文件粒度红线：软预警 `600 L` / 硬红线 `800 L`（存量超限文件仅由递减棘轮托管，当前 `RUST_FILE_LINE_RATCHET_LIMITS` 仅余 `12` 条，超限先拆后改）；
  2. 复杂度棘轮：`#[allow(clippy::too_many_lines)]` 全仓计数只降不升（由 `verify_rust_architecture.mjs` 锁定上限 `28`）；
  3. 并发防阻塞：异步 Rust 生产代码严禁新增 `block_on`（当前白名单 `0` 处）；
  4. 依赖与 Feature 隔离：库 Crate `default` 禁含 `clap`/`mock`/`schemars`，桌面生产构建禁双 TLS（`ring` + `aws-lc-rs`）；
  5. 反假绿灯与工作流卫生：`verify_anti_false_green.mjs` 强制执行 5 条规则（含 `SOURCE_GREP_TEST_RATCHET` 清零全部遗留前端 `readFileSync` 源码正则测试，仅留 3 个合法静态契约扫描器），`verify_workflow_hygiene.mjs` 强制全工作流 40 位 commit SHA 锁定与内联脚本 `<= 30` 行；
  6. 先复用后新建、同步退役旧债与途中 Bug 链式排查：禁止并存历史兼容壳或临时草稿入仓，修改途中发现的缺陷须沿上下游排查根因并补齐回归测试（发版前叠加 `make site-e2e-verify` 与 `make pre-release-check` 全链预检）。
- **规则与规格治理**：`.rulesync/` + `rulesync.jsonc` → `make sync` 生成各 Agent 配置（生成目录已忽略入库，`AGENTS.md <= 6,500 B`）；`openspec/specs/` + `openspec/changes/` 由 `make spec-validate` 校验。
- **预算受控三阶段 DAG 门禁（`scripts/verify.mjs`）**：严格限制全局重型线程上限 `<= hw.ncpu`（避免 45 线程过载抖动），分三阶段编排并输出精确耗时：
  - **静态与治理阶段（零重型编译竞争）**：`rulesync doctor && generate --check`、`AGENTS.md` 字节预算、`openspec` 3 项校验、`api/**/*.json` Schema 不变量、直接本地二进制 `biome check --error-on-warnings .`、`verify_ui_architecture.mjs`、`verify_rust_architecture.mjs`、`verify_anti_false_green.mjs`、`verify_workflow_hygiene.mjs`、隔离全量 `scripts/__tests__/*.test.mjs`、`cargo fmt --check`、固件 `py_compile`/台账/Profile 校验（`pre-release` 额外包含 `bump_version.mjs --check`）；
  - **重型工具链受控双泳道**：
    - **Lane A（Rust 单 Cargo 拥有者）**：`clippy`（默认及 `--all-features`）→ 8 个核心 crate 独立 `--no-default-features` 检查（永不合并以防 `dev-dependencies` 特性统一）→ `scripts/run_rust_tests.mjs --budget <rustBudget>` → 复用 `--all-features` 缓存的 `generate_studio_types.mjs --check`（163 DTO 零漂移）与 `scripts/verify_fot_interop.py` →（`pre-release`）macOS iOS 双目标串行交叉编译校验；
    - **Lane B（Web / Firmware / Site 错峰）**：Studio `svelte-check` + `Vitest`（`MM3A_VITEST_WORKERS`）+ `vite build -> verify_dist_purity.mjs` → 释放核数后运行固件 `unittest` 与 `mm3a_unicorn_verify.py`（`MM3A_UNICORN_WORKERS`）→（`pre-release`）去重并发 `site-verify` 与 `verify_site_e2e.mjs --skip-build`；
  - **独占 GPU E2E 阶段（`pre-release`）**：`verify_studio_e2e_ux.mjs --no-screenshots --skip-build`（macOS ANGLE Metal + 4 隔离 CDP BrowserContext 并发）；
  - **日常高频入口**：`make test-fast`（`--profile test-fast` 仅跑隔离脚本单测 + 预算并行 Rust + Vitest + 固件单测）、`make rust-test`（默认走 `run_rust_tests.mjs`，传 `ARGS` 时直通 `cargo test`）、`make site-verify`（`--only site` 4 路并发）与 `make pre-release-check`（`--profile pre-release --require-unicorn` 零重复执行全量发版门禁）。
- **跨平台 CI 与每日上游固件巡检（`.github/workflows/`）**：
  - `ci.yml`：含 `actionlint` 工作流检查与 `ubuntu-latest` / `macos-latest` / `windows-latest` 三平台矩阵（Linux 跑完整 `make sync && make verify`）；
  - `release.yml` / `site-pages.yml`：双通道（`main` 正式版 `vX.Y.Z` / `dev` 预览版 `vX.Y.Z-rc.N`）分支强门禁、全端 6 平台（含 Linux `x86_64` 与 `ARM64` `.AppImage`/`.deb`/`.pkg.tar.zst`/`.rpm`）签名发布（Ed25519 Minisign `latest.json`、Homebrew Tap 仅限正式版同步）与双语官网自动部署；
  - **`upstream-firmware-watch.yml`**：每日 `UTC 02:00`（北京时间 `10:00`）仅拉取公开 JSON 元数据巡检官方 MM3A 固件目录（**严禁在 CI 下载/缓存/提交 `.fot` 或 `.bin`**）；退出码 `10` 去重创建/更新告警 Issue，退出码 `2` 自动等待 `30s` 重试 1 次以抗海外抖动——瞬态网络/WAF 仅上传 30 天诊断 Artifact 与 `::warning::`，`schema_or_contract` 才开唯一契约告警 Issue。
- **磁盘空间与 Rust 缓存优化（`.kache.toml`）**：仓库根目录启用 `kache` 自动共享编译单元与清理孤立 worktree `target`；日常可通过 `make clean-artifacts`（执行 `kache clean --units -y && kache clean --orphans -y`）按需回收构建空间。
