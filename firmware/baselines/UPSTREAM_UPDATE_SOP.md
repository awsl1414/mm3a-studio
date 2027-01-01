# 官方固件更新持续跟进与补丁迁移 SOP

本规程用于在水月雨发布新版 MM3A 官方固件（如 `1.2.6` / `1.3.0`）、提示音资源或升级 MOONDROP Hub / Link 2.0 时，以可复现、防变砖、零遗漏的方式同步迭代本仓库的逆向知识库、协议真相源与自定义固件 v2 补丁。

## 一、二进制资产隔离原则（红线）

- 官方 `.fot`、`.bin`、APK、Hub 安装包与 FCC PDF **严禁提交进 Git**（`.gitignore` 已拦截 `firmware/assets/`、`*.fot`、`*.bin`）。
- 本机分析与离线仿真用的官方固件统一存放在 `firmware/assets/official/`（可通过环境变量 `MM3A_OFFICIAL_FW_DIR` 覆盖）。
- Git 仓库内仅提交**结构化元数据台账**（[manifest.json](manifest.json)）、**逆向差分报告**（[docs/research/reports/](../../docs/research/reports/)）、**规范修订**与**补丁/验证代码**。

## 二、自动化巡检与客户端防御体系

为避免上游静默发布新版固件、原地替换文件或 API 漂移导致失察，仓库与桌面端共同组成四层闭环：

1. **每日自动巡检工作流（[`.github/workflows/upstream-firmware-watch.yml`](../../.github/workflows/upstream-firmware-watch.yml)）**：
   - 每日 `UTC 02:00`（北京时间 `10:00`）定时执行，亦支持 `workflow_dispatch` 手动触发；仅使用 `contents: read` + `issues: write` 最小权限，**严禁在 CI 下载、缓存或提交任何 `.fot` / `.bin` 专有二进制**。
   - 使用标准请求头、`25s` 超时与 `3` 次指数退避重试（`3s`/`6s`），运行 `python3 firmware/tools/check_upstream_firmware.py --fetch-catalog --json-out /tmp/upstream-firmware-report.json` 并留存 JSON Artifact 30 天。
   - **退出码 `0`**：绿灯结束，零噪音；
   - **退出码 `10`**：立即确保 `upstream-firmware` 标签存在，并按标题去重创建/更新结构化 Issue（含 `uuid`、`version`、`remoteFile`、`desc`、E-10 预检结果与下方 6 步清单），摘要无变化时绝不重复刷屏；
   - **退出码 `2`**：先等待 `30s` 自动重试一次以应对海外 GitHub Actions runner 经阿里云 ESA 访问大陆源站的跨洋抖动；若仍为 `transient_network` 或 `waf_or_html_block`，仅上传诊断 JSON Artifact 并输出 `::warning::` / Job Summary（请在本机执行 `make firmware-upstream-check` 交叉核验，不制造噪音 Issue）；若确认为 `schema_or_contract`（核心端点非零业务码、空列表或契约漂移），则创建/更新唯一去重告警 Issue `[Upstream Watch] MOONDROP API check failed`。
2. **官方基线 SHA-256 硬锁定**：自定义固件 v2 补丁构建器与刷写前校验严格绑定 `manifest.json` 中已逆向验证基线（当前为 `1.2.5`）的 SHA-256 与容器结构。
3. **官方新版温和提示与未知新版原厂安全兼容模式**：客户端检测到高于已验证基线的新官方版本时仅做温和提示，绝不强行移植旧补丁；面对未知新版固件时自动退回原厂安全兼容模式（按真实 `DeviceCapabilities` 显式收敛，不伪造未验证能力）。
4. **Ed25519 自升级闭环**：待维护者按下方 6 步 SOP 完成逆向验证后，经由签名验证的客户端自升级通道向用户交付新基线支持。

## 三、标准 6 步跟进闭环

### 步骤 1：探测官方目录更新

运行在线目录比对命令，巡检 [manifest.json](manifest.json) 声明的全部 6 个 `cdn-service.moondroplab.tech` 端点（`products`、`otaConfigs`、`otaConfigEqualizers`、`otaConfigVoices`、`otaConfigAppResources`、`promptToneOtas`）：

```bash
make firmware-upstream-check
# 或输出结构化 JSON 供脚本/CI 消费：
python3 firmware/tools/check_upstream_firmware.py --fetch-catalog --json-out /tmp/upstream-firmware-report.json
```

退出码约定：

- `0`：线上暂无未收录的新固件或原地替换（`otaConfigEqualizers` / `otaConfigVoices` 等辅助端点若因未知查询参数返回 HTTP 400，会在报告 `endpointErrors` 与 `auxiliarySummary` 中透明记录为非阻断告警，不影响核心固件检测）；
- `10`：发现未收录的新版 MM3A 固件，或已收录 UUID 的 `remoteFile` 被官方原地替换；
- `2`：核心端点网络/超时异常（`transient_network`）、WAF/HTML 拦截（`waf_or_html_block`）或 API Schema 变更（`schema_or_contract`，含空列表与非零业务码），绝不静默误绿。

若海外 CI 节点因跨洋抖动或 CDN 策略触发退出码 `2` 告警，请直接在本地网络运行 `make firmware-upstream-check` 复核。若返回 `10`，记录其 `uuid`、`version`、`file`、`desc`，下载 `.fot` 到本地 `firmware/assets/official/MM3A-<version>.fot` 并计算 SHA-256。

### 步骤 2：容器真伪与防误标初检（E-10 门禁）

立即对新下载文件运行容器校验，防止再次出现类似 `1.2.2`（高通 `littlewhite`）的官方误标文件：

```bash
python3 firmware/tools/mm3a_fot_tool.py inspect firmware/assets/official/MM3A-<version>.fot
cargo run -q -p mm3a-cli -- fot inspect firmware/assets/official/MM3A-<version>.fot --json
```

**强制放行条件**（任一项不符立即归入 `rejectedFirmwareEntries` 并中止后续移植）：

1. 文件大小精确等于 `857,088` 字节（`0xD1400`）
2. 头部魔数 `FOT\0`、Boot Tag `QUEN`、ROM Product ID `0xC6A3A868`
3. `XCOD` / `XRES` / `region_table` / FOT Header 全量 CRC-16 通过

### 步骤 3：分区与代码洞差异初筛

使用自带差分脚本对比旧基线（当前为 `1.2.5`）与新固件：

```bash
python3 firmware/tools/check_upstream_firmware.py \
  --diff-fot firmware/assets/official/MM3A-1.2.5.fot \
             firmware/assets/official/MM3A-<version>.fot
```

重点确认：

- `boot_loader.bin`、`boot_header.bin`、`region_table`、`INFO`、`XRES.bin` 是否发生字节变化。**若 `boot_loader`、`boot_header` 或 `region_table` 发生任何字节变动，脚本将输出高危阻断告警并返回退出码 `20`**，必须中止移植并重新评估单 Bank OTA 风险。
- `XCOD.bin` 的精确变更字节偏移区间，判断官方修改是否涉及：
  - UAC1 描述符（Feature Unit `ID=2` 附近）
  - `HID 0x4B` 分发表、`PRE_GAIN`（`0x23`）与 `msg 0x794` / `cm_save_page`
  - USB `HID 0x09` GET 原厂查表路径 `0x1001FE7A..0x1001FE8C`（`type_internal == 0xFF (Off)` 走原厂越界查表 `*(u8*)(0x10097AF4 + 0xFF) = *(u8*)0x10097BF3`，在 `1.2.5` 下恰好落入 IEEE-754 `-Inf` 常量中的 `0x00` 字节；**官方新版基线若发生 `.rodata` 位移必须核查对应 `table_base + 0xFF` 字节是否为 `0x00`，否则须显式补丁拦截 `0xFF -> 0x00`**）
  - 自动休眠定时器与 BT 断连关机逻辑
  - BLE GAIA 分发表与 `20 B` 截断逻辑
  - BLE `FF15` OTA 终块确认 `90 8B FF` 延时与 `lock_code_fota` 区间
  - 双 `ACM8625S`（`0x58`/`0x5C`）I2C 初始化或混音器路径
- 从 `manifest.json` 加载的全部 **27 个零冲突代码洞**（`R0..R2/C1..C19/M1..M5`，含 `M4: 0x01EE80..0x01EFEB`）在新 `XCOD.bin` 中是否仍保持 100% 全零（`0x00`），以及全部 **67 处 `patchAnchors`** 原字节是否发生漂移（任一冲突或漂移返回退出码 `1`）。

### 步骤 4：深度逆向并追加差分报告

对 `XCOD.bin` 的变更函数进行反汇编定位（优先核查上述 6 大关键子系统，避免无方向全盘反汇编）：

1. 在 `docs/research/reports/` 追加编号报告（例如 `12-firmware-1.2.6-diff.md`），记录精确函数地址变化、官方修复内容（例如官方若自行修复了 Flash 磨损或 UAC 音量，必须如实记录并简化对应自制补丁）。
2. 更新 [manifest.json](manifest.json)：新增该版本条目（SHA-256、UUID、发布说明、报告路径）；待补丁迁移完成并通过仿真门禁后，再将 `currentPatchBaseline` 切换至新版本。
3. 若涉及协议字段、新 HID/GAIA 命令或勘误变更，同步更新 [docs/HARDWARE_PROTOCOL_SPEC.md](../../docs/HARDWARE_PROTOCOL_SPEC.md) 与 [docs/research/README.md](../../docs/research/README.md)。

### 步骤 5：声明式补丁校验、重定位与 Unicorn 仿真门禁

1. 更新 `firmware/patches/profiles/{v2-lite,v2-full,v2-debug}.toml` 中的偏移、洞位引用与 `expect_bytes`/`patch_bytes`，并执行静态校验与工具单元测试：

```bash
python3 firmware/tools/build_patch.py --validate-profiles
python3 -m unittest discover -s firmware/tools -p 'test_*.py' -v
```

2. 使用 `build_patch.py` 执行 6 重安全门禁构建（或 `--dry-run`），再运行离线 Unicorn 仿真门禁验证补丁镜像与完整 5 项回归（强制 `--require-firmware` 防止静默假绿）：

```bash
MM3A_OFFICIAL_FW_DIR=firmware/assets/official \
  python3 firmware/tools/build_patch.py \
    --profile firmware/patches/profiles/v2-lite.toml \
    --baseline firmware/assets/official/MM3A-<version>.fot \
    --out /tmp/mm3a-v2-lite.fot --dry-run
MM3A_OFFICIAL_FW_DIR=firmware/assets/official \
  python3 firmware/tools/mm3a_unicorn_verify.py --require-firmware --verbose
MM3A_OFFICIAL_FW_DIR=firmware/assets/official \
  python3 firmware/tools/check_upstream_firmware.py --check-local --strict
```

### 步骤 6：OpenSpec 行为变更与全仓校验

如果新版官方固件改变了原厂能力边界（例如新增原厂指令、修复旧 Bug 或需要调整能力位图探测逻辑）：

1. 通过 `make spec-new NAME=support-stock-fw-<version>` 创建 OpenSpec 变更。
2. 同步更新 `crates/mm3a-protocol`、`crates/mm3a-fot`、`crates/mm3a-core` 与 `apps/studio` 能力矩阵。
3. 运行 `make verify` 确保全部门禁绿灯后再提交。
