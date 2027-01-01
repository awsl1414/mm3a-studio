# Design: 解锁 MM3A 对称 18 段硬件 PEQ

## Context

官方 `MM3A-1.2.5.fot` 的自定义 PEQ 拼装例程 `0x10026746` 已原生计算 18 段 Q5.27 RBJ Biquad 并分左右声道下发 HiFi4 DSP（`0x10023166`, `bands=18`, `ch=0/1`, IPC `0xE004`）。其中前 10 槽（`s10 = 0..9`）从只读平直表 `0x10093088`（70 B）读取，后 8 槽（`s10 = 10..17`）从 `RAM 0x24FF4..0x2502B`（56 B）读取。输出缓冲 `0x2502C..0x25197` 精确为 `4 + 18 × 20 = 364 B`，紧邻的 `0x25198..0x25505`（840 B）为活跃重定位 `.com_text` 代码，严禁触碰。

由于串联 18 个 LTI 二阶 IIR 滤波器满足乘法交换律 $H(z)=\prod_{k=0}^{17}H_k(z)$，将 `s11` 从 `0x10093088` 重定向至零冲突 RWX SRAM 洞位 `R2+4`（`0x00017FB8..0x00017FFD`，70 B）即可在不修改 `hifi4_sram.bin` 或双 `ACM8625S` 分频 Biquad 的前提下原生释放全部 18 段硬件 PEQ。

## Goals / Non-Goals

- **Goals**：
  1. 仅在 `v2-full` / `v2-debug` 中释放对称 18 段硬件 PEQ；`v2-lite` 严格保持 `R2`/`C16`/`C17` 100% 全零且 0 字节改动；
  2. `R2`（`0x00017FB4..0x00017FFF`，76 B）与 NVRAM Page 8 `0x840..0x88B`（76 B）1:1 逐字节镜像，与原厂 `0x800..0x83B`（60 B）合批共处 Page 8（单页上限 `0xFA = 250 B`），单次 `cm_sync()` 原子落盘，零额外 Flash 擦写页；
  3. 消除原厂 `0x10026178` 对 `type_internal == 0xFF (Off)` 的除零饱和 `0x7FFFFFFF` 缺陷，安全输出单位传递函数 `[0x08000000, 0, 0, 0, 0]`；
  4. 提供 USB `HID 0x09`（`0..=17`）、BLE GAIA `F5 0x0A05`（`page=0/1`）、`F5 0x0A06`（`0..=17` 纯 RAM 生效）与 `F31 op 0x10`（4 B 显式刷盘），并通过 `HID 0x26 page=1` 与 `F31 op 0x07` 显式上报能力位；
  5. 通过 6 重静态门禁与 Unicorn Check 7 全套真字节及双盲对抗测试。
- **Non-Goals**：
  - 不修改 `hifi4_sram.bin` / `hifi4_iram.bin` / `ACM8625S` 分频与 DRC 保护表；
  - 不引入左右非对称分箱体 26 段 PEQ、夜间 3 段 MB-DRC、3 ms 热切混音或有线 USB 刷机（`MSC 0xF0` / `HID 0x3A`）。

## Decisions

### Decision 1: 零冲突洞位布局（`R2` / `C16` / `C17` 及既有 `v2-full` 洞位尾部余量）与隔离
- `R2`（`XCOD 0x0033B4..0x0033FF` → `VA 0x00017FB4..0x00017FFF`，76 B，`ram_relocated`）：位于 `0x10031144` 开机拷贝窗口 `[0x16000, 0x18000)` 末尾全零区（全镜像静态审计 `0` 引用，`lui/c.lui 0x18` 最高数据访问 `0x17F24`）。4 B 头部（`0x17FB4..0x17FB7`）与 `0x24FF0..0x24FF3` 对齐，使 `HID 0x09` 读写公式 `base + idx * 7 + 4..10` 无需修改偏移直接复用。
- `C16`（`0x02FCD8..0x02FDFF`，296 B，`xip_text`）：承载 `v2_peq_band_base`、`v2_peq_chk_band`、`v2_hid09_set_hook`、`.Lr2_cm_args`、`.Lr2_seal`、`v2_peq_boot_load`、`v2_peq_save_all_sync`。
- `C17`（`0x030098..0x0301F3`，348 B，`xip_text`）：承载 `v2_gaia_f5_0a05_hook`、`.Lf5_err_param`、`v2_gaia_f5_0a06_hook` 与 `v2_peq_biquad_safe`。
- 既有 `v2-full` 洞位尾部余量（零影响 `v2-lite`）：`C2`（`v2_set_eq_custom`、`v2_peq_r2_crc`）、`C5`（`v2_peq_chk_fq`）、`C6`（`v2_gaia_f31_op10_save`、`v2_hid09_get_hook`、`v2_peq_f5_err_tail`）、`C8`（`v2_peq_hid09_tail`）、`C11`（`v2_peq_sync_ret`）与 `C12`（`v2_hid09_trigger_hook`）。
- 上述全部洞位均位于 `lock_code_fota` `[0x1001B200, 0x1001BC00)` 之外，与 `v2-debug` `C7`/`C10`/`C15` 物理零重叠；`R2`/`C16`/`C17` 在 `v2-lite` 产物中 100% 全零。

### Decision 2: `Off` / 奇异参数 (`q <= 0` / `freq == 0` / `freq >= Fs/2`) 单位传递安全护栏
Unicorn 实测表明，原厂 `0x10026178` 收到 `type_internal == 0xFF`、`q == 0` 或 `freq == 0` / `freq >= Fs/2` 时会触发除零饱和 `[0x7FFFFFFF; 5]`（极点 `|z| = 4.0` 指数发散）或单位圆双极点。本方案在协议入口、冷启加载与 `0x10026918` 实施纵深防线：
- **协议入口与冷启校验**：USB `HID 0x09` SET、BLE `F5 0x0A06` 与 `v2_peq_boot_load` 均复用 `v2_peq_chk_band` / `v2_peq_chk_fq` 拒绝非 `Off` 段的 `freq == 0 || q == 0`（`F5 0x0A06` 亦先校验 `s1 >= 15` 防短帧越界读）；
- **最后防线 `v2_peq_biquad_safe`（`C17`，挂钩 `0x10026918`）**：当 `a7 <= 4` 且归一化频率高字 `0 < a2 < 0x3FE00000`（`0 < freq < Fs/2`）且 `a4 > 0`（`q > 0`）时尾调原厂 `0x10026178`，0 额外系数偏差；任一条件不满足（含 `type == 0xFF Off`、`freq == 0`、`freq >= Fs/2`、负频/NaN 或 `q <= 0`）均直接向输出槽写入精确 Q5.27 单位传递函数 `[0x08000000, 0, 0, 0, 0]` 并返回，同时 RAM 仍保持原值供 GET 回读 `Off`。

### Decision 3: NVRAM Page 8 `0x840..0x88B` 持久化、Flash 磨损保护与损坏回退
- 结构体 `v2_peq_ext_t`（76 B）：`magic = 0x4550 ("PE")` (`+0..1`)、`schema_ver = 1` (`+2`)、`flags = 0` (`+3`)、`bands_ext[10]` (`+4..73`，70 B，大端 7 B/段：`[freq_be16, q_q12_be16, type_internal, gain_60th_be16]`)、`reserved = 0` (`+74`)、`crc8` (`+75`，CRC-8/SMBUS `poly 0x07` 覆盖 `+0..74`)。
- **零磨损编辑期**：USB `HID 0x09` 与 BLE `F5 0x0A06` 仅写 RAM 并触发 `stock_eq_apply`（`cm_write == 0`, `cm_sync == 0`）。
- **单次刷盘提交**：仅在用户显式触发 `HID 0x01`/`0x04` 或 BLE `F31 op 0x10` 时，通过 `v2_peq_save_all_sync` 防御性归一化 `0x24FF0[0..1] = {0x00, 0x07}`、重算 R2 CRC-8、合批写 Page 8 `0x800` (60 B) + `0x840` (76 B) 后仅调 **1 次 `cm_sync()`**。
- **冷启损坏安全**：`v2_peq_boot_load` 校验失败（含空闪存 `0xFF`、CRC 错、magic/ver/flags/reserved 非法、或任意非 `0xFF` 段 `type > 4` / `freq == 0` / `q == 0`）时，仅在 RAM 填充合法头 + 拷贝 `0x10093088` 70 B 平直表并重算 RAM CRC，**绝对 0 次调用 `cm_write`/`cm_sync`**。

### Decision 4: GAIA `F5 0x0A05` Page 1 栈安全与能力上报
- 原厂 `0x10027E60` 栈帧仅 `0x50`（80 B），而 `0x0A05 page=1` 下行回复含 8 B GAIA 封装 + 74 B 载荷 = 82 B。`v2_gaia_f5_0a05_hook` 在 `page == 1` 分支临时扩展 96 B 栈帧（`addi sp, sp, -0x60`，保持 16 B 对齐）组装并发送 82 B 通知，返回前精确恢复 `sp`，彻底避免 2 B 栈溢出。
- 显式能力上报向后兼容旧版客户端与旧版 `v2-full`：
  - USB `HID 0x26 page=1`：`p[11] = 18 (0x12)`、`p[12] = 0x01`（`CAP_PEQ_18BAND`）；
  - BLE `F31 op 0x07`：`p[15] |= 0x10`（`COMPACT_CAP_PEQ_18BAND`）。

## Risks / Trade-offs & Rollback

- **防变砖与回滚**：仅修改 `XCOD` 中经静态审计全零的 `R2`/`C16`/`C17` 及 9 处精确 `expect_bytes` 锚点；`boot_loader`、`boot_header`、`region_table`、`INFO`、`XRES`（含 `hifi4_sram.bin`）0 字节改动；仍永久封锁有线 `MSC 0xF0` / `HID 0x3A`，仅经 BLE `FF15` OTA 刷写。刷回原厂 `1.2.5` 或 `v2-lite` 时，Page 8 `0x840..0x88B` 自动被忽略，零副作用。
- **Unicorn 仿真验证计划（Check 7）**：
  1. `v2-lite` 洞位隔离全零 + `hifi4_sram.bin` SHA-256 零变动；
  2. USB `HID 0x09` `0/7/8/17` 读写与 `18/255`/`in[6]=2`/`filter=6` 越界拒绝；
  3. BLE `F5 0x0A05 page=0/1/2`、`F5 0x0A06` `0..17`/越界/正增益/坏类型拒绝、`F31 op 0x10`、Guard v2 背景态放行与拒绝；
  4. 18 段非平直曲线触发 `0x10026746` → 捕获 `0x10023166` `ch=0/1`, `bands=18` → 独立 Python RBJ 公式逐系数比对 `0x2502C+4..+204`（段 `8..17`）+ 核验 `0x25198..0x25505` 0 字节被踩；
  5. 写 18 段 `cm_write==0, cm_sync==0` → `HID 0x01` / `F31 op 0x10` 单次 `cm_sync()` → 冷启重载 18 段一致；损坏/空闪存冷启回退 `0x10093088` 且 `cm_write==0, cm_sync==0`；
  6. 回切 8 段社区方案（段 `8..17` 填 `Off`）→ 前 10 槽严格为单位传递 `[0x08000000, 0, 0, 0, 0]`，无残留；
  7. 能力位核验：`HID 0x26 page=1` `p[11]==18, p[12]==0x01` 与 `F31 op 0x07` `(p[15] & 0x10) != 0`（`v2-lite` 均为 0），全量 `sp`/`s0..s11` ABI 不变量守恒。
