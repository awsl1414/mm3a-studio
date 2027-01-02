---
root: false
targets: ["antigravity-cli", "claudecode", "cursor"]
description: "MM3A 逆向知识库检索策略与官方固件持续跟进维护规程"
globs: ["docs/research/**", "docs/HARDWARE_PROTOCOL_SPEC.md", "firmware/**", "pyproject.toml"]
---

# 逆向知识库与固件维护规程

## 1. 分层检索（禁全目录盲读）

1. 先读 `docs/HARDWARE_PROTOCOL_SPEC.md` 与 `firmware/baselines/manifest.json`（32 洞 / 93 锚点，`94/127/132` 补丁）；仅查反汇编/寄存器/ADR/仿真细节时经 `docs/research/README.md` 定向读单份 `reports/01..12`。
2. `reports/01..12` 只追加不篡改；官方发新版时追加差分报告（如 `13-firmware-1.2.6-diff.md`）并刷新实时规范层。

## 2. 广度优先逆向取证铁律与可复现逆向沉淀规范

- **广度优先逆向取证铁律（改固件字节前的硬门禁）**：定位芯片异常或设计新补丁前，必须先构建多方向**假设排除矩阵**，并行排查以下 6 个维度并用反汇编/实机字节逐项证伪或证实，严禁抓着单一表象盲猜改字节：
  1. **复位源与冷启门禁**：`LVDCON`/`CRSTPND`/`WDTCON`/`sw_reset_kick`/`sw_reset_source_get`/`power_on_check_do` 与 `info_block` `xcfg_cb` 开机键配置；
  2. **异常向量与陷阱路径**：`.vector`、`_exception_isr`、看门狗/硬件异常停机点；
  3. **iCache 锁区与重定位边界**：`lock_code_fota` 锁定区间与 `.com_text` RAM 常驻段，确保刷写后零越界 XIP 取指；
  4. **SPI-XIP、时钟与外设锁存**：BootROM 读片、`GPIO`/LED 像素锁存、`ACM8625S` I2C 与电源域关断时序；
  5. **中断屏蔽与 RTOS 线程抢占**：`PICCONCLR`/`PICEN`、RT-Thread 线程优先级表及高优先级线程喂狗/队列竞态；
  6. **主机线协议与状态机**：BLE 连接参数/监管超时、保连窗口、块确认与写后读回对账。
- **可复现逆向沉淀规范**：仅将**经反汇编与仿真/实机双重证实**的指令签名、精确虚拟地址/XCOD 偏移、SFR/结构体字段表与官方升级重验清单沉淀至 `docs/research/reports/` 与 `docs/HARDWARE_PROTOCOL_SPEC.md`；严禁提交原始二进制转储、临时反汇编全量文件或未证实猜测。

## 3. 工具链、双盲对抗与跨层真字节闭环

- **唯一源与 6 重门禁**：`manifest.json` 经 `firmware/tools/manifest_loader.py` 与 `mm3a-fot` 编译期嵌入消费（禁硬编码副本）；补丁经 `firmware/patches/profiles/{v2-lite,v2-full,v2-debug}.toml` + `build_patch.py` 过 6 重静态门禁（E-10+SHA-256、禁令、洞位全零无重叠、`expect_bytes`、不可变区零改动、`repack_fot` 回读）。
- **双盲对抗审计与真字节闭环**：新增固件钩子/洞位/指令须经 **Ghidra 12.2 预索引 CLI（`firmware/tools/mm3a_re.py`：`make re-index` 后执行 `decompile`/`xrefs`/`callgraph`/`diff-patched`）** 独立核验与 Unicorn 边界故障注入（寄存器活性与 `sp`/`s0..s11` ABI、洞位零引用与档位隔离、`C3` PC 隔离与正负冷启门禁对抗、NVRAM 损坏零写回、I2C 多阶段 NACK 总线释放、状态重初始化一致性、边界笛卡尔积与畸形帧压测）；**防假绿灯铁律**：在 Unicorn 中对任意原厂被调函数加桩前，必须先运行 `mm3a_re.py decompile <callee>` 与 `callgraph --depth 2` 核实真实副作用（如 `0x100270EC` 内调用 `stock_dac_spr_set(0)`，E-21）。涉线协议或 NVRAM 结构体必过 **Rust `mm3a-protocol` 真实编码 → Unicorn 编译 `.fot` → Rust 解码** 与 `scripts/verify_fot_interop.py`。
- **`uv` 仿真**：`uv sync --group sim` 安装 `.venv/`，`scripts/verify.mjs` 自动用 `.venv/bin/python` 跑 `firmware/tools/unicorn_verify/` 模块包全量门禁（Check 1..8 + `Case U-01..U-07`/`U-09`/`U-10`/`U-12`/`U-RT`）。
- **永久固件与声学安全最高标准（持续适用于所有未来迭代）**：
  - **零跨轨遗毒与 E-20 禁令**：任何触及共享 NVRAM（如 `Page 0 0x04/0x0C/0xEB/0xF3/0xF7`、`Page 8 0x800`）的固件补丁或主机协议修改，必须证明在直接回滚未打补丁的官方 `1.2.5` 真二进制后零发散、零静音砖、零功能损坏；降级/回滚 `Stock 1.2.5` 或 `v2-lite` 前强制执行 Pre-Rollback NVRAM 清洗并切回 `Monitor (0x00)`。硬件段 `0..7` 严禁编出或落盘 `FilterType::Off (0xFF)`（统一编码 `Peaking 1000 Hz, Q=0.75, 0.0 dB`）；`v2-lite`/`v2-full`/`v2-debug` 全三档共享 `v2_peq_biquad_safe` 与 `peq_cm_save_800_safe`（`0x0269A2`，清洗 `<24000 Hz` / `|gain|<=24 dB`）护栏；`NVRAM[0xEB]` 为 `PROMPT_MUTE` 唯一真相源；USB `Stock125` 严禁向 `HID 0x23` 写 `-128 dB` 落盘 Flash。
  - **真实信号/数学稳定红线**：涉及 DSP/PEQ/Biquad/DRC/ACM8625S/音频通路的改动，禁止只做“字段能读回”的浅层测试，必须在 Unicorn 真二进制仿真中同时通过：① 全极点严格在单位圆内（`|z| < 0.9999`）② 4,096 采样点时域冲激与噪声差分方程零发散/零 DC 漂移 ③ 跨轨 NVRAM 脏数据回灌官方 `1.2.5` 冷启测试（`U-10`）。
  - **连续多轮 OTA 红线**：涉及 OTA/Flash/boot_page/XRES 的改动，必须通过真实 2 MB NOR Flash 三轮连续升降级（`1.2.5 -> v2 -> 1.2.5 -> 1.2.5`）全量 CRC 与校准保留仿真。
  - **长期标准固化原则**：凡用户提出的长期工程质量要求，均须同步固化至 `.rulesync/` 与自动化 `make verify` 门禁，严禁仅作单次修补。

## 4. 官方固件更新闭环

按 `firmware/baselines/UPSTREAM_UPDATE_SOP.md`：运行 `make firmware-upstream-check`（退出码 `0`=无更新、`10`=新版/原地替换、`2`=异常）；`check_upstream_firmware.py --diff-fot` 检出 `boot_loader`/`boot_header`/`region_table` 变动触发高危阻断 **`20`**（须人工审计）。官方 `.fot` 仅放 gitignored `firmware/assets/official/`（或 `MM3A_OFFICIAL_FW_DIR`），过 E-10 互验（异常入 `rejectedFirmwareEntries`），更新报告/清单/Profile 并过 `mm3a_unicorn_verify.py --require-firmware` + `make verify` 与 OpenSpec 联动。
- **每日自动巡检（`.github/workflows/upstream-firmware-watch.yml`）**：每日 `UTC 02:00`（北京时间 `10:00`）与 `workflow_dispatch` 仅拉取公开 JSON 元数据（**CI 严禁下载/缓存/提交 `.fot`/`.bin`**）；退出码 `10` 按标题去重创建/更新 `upstream-firmware` Issue；退出码 `2` 先等待 `30s` 重试 1 次以抗海外抖动——`transient_network`/`waf_or_html_block` 仅上传 30 天诊断 Artifact 与 `::warning::`，`schema_or_contract` 才开唯一去重契约告警 Issue。线上 `ota-configs/all` 返回 `{code,desc,data}` 信封（215 条全产品需按 MM3A 过滤），`otaConfigEqualizers`/`otaConfigVoices` 无参返回 HTTP 400（记为非阻断辅助告警）。
