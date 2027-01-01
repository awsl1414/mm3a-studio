# 安全政策与硬件安全边界 / Security Policy

MM3A Studio 直接与声学硬件（MOONDROP MM3A `MD-SP-007`）、蓝牙无线 OTA 链路、操作系统钥匙串及官方社区 API 交互，因此我们将**硬件物理防变砖安全**与**软件供应链安全**视为同等最高优先级。

MM3A Studio interacts directly with speaker hardware, BLE OTA flashing, OS keychains, and external APIs. Both **physical anti-brick hardware safety** and **software supply-chain security** are top priorities.

---

## 1. 硬件与固件安全红线 / Hardware & OTA Safety Guardrails

在报告或评估硬件相关风险时，请知晓以下架构硬约束：

- **仅允许纯蓝牙 `FF15` 无线 OTA（永久封锁有线 USB 刷机）**：
  - BT8961B 的 `XCOD` 分区采用单 Bank 原地覆写，而 `lock_code_fota` 仅锁定 `2.5 KiB` 代码；有线 USB 刷机在擦写期间一旦触发未锁定 XIP iCache 驱逐将导致无法恢复的硬砖。
  - 刷机向导强制要求**拔除 USB-C 线**、音箱处于稳定蓝牙模式、使用精确校验（`857,088 B` + `FOT\0` + Boot Tag `QUEN` + ROM Product ID `0xC6A3A868`）的本地官方基线镜像，并在收到终块回执 `90 8B FF` 后**强制保持 BLE 连接 ≥ 5 秒**。
- **双 `ACM8625S` 主动分频防烧高音护栏**：
  - 任何左右声道互换、平衡调节及 `v2-debug` I²C 写入均受 2.5 kHz 四阶主动分频安全守卫保护，防止低频大功率信号误路由至高音单元。
- **SPI NOR Flash 寿命保护**：
  - 原厂 `1.2.5` 固件下默认拦截高频 `HID 0x23` 音量拖动，防止快速耗尽不可更换的 16 Mbit SPI NOR Flash 擦写寿命。
- **离线仿真门禁**：
  - 所有自定义固件 `v2` 补丁配置均须通过 RV32IMC Unicorn Check 1..7 + `Case U-09` 指令级仿真与跨语言 `.fot` 互验。

---

## 2. 软件、密钥与供应链安全 / Software & Supply-Chain Security

- **L4 操作系统钥匙串隔离**：AI Provider API Key 与水月雨社区登录 Token 统一存入操作系统原生 Keychain / Windows Credential Manager / Linux Secret Service，绝不明文落盘、绝不写入日志或诊断导出包。
- **AI 物理只读防火墙**：`mm3a-ai` 模块无权调用 `mm3a-transport`，任何模型输出（即使遭遇提示词注入）均无法自动向音箱发送写入指令。
- **密码学验签与构建证明**：
  - 全部 GitHub Releases 发行包与 `SHA256SUMS.txt` 均签发 **GitHub Sigstore / SLSA Build Provenance**，可通过 `gh attestation verify <file> -R awsl1414/mm3a-studio` 校验。
  - 桌面端内置 **Ed25519 Minisign** 自升级验签，并在 BLE OTA 刷机活跃期间硬拦截更新安装与重启。详见 [docs/RELEASE_SIGNING.md](./docs/RELEASE_SIGNING.md)。

---

## 3. 受支持版本 / Supported Versions

| 版本 / Version             | 安全更新支持 / Security Support  |
| :------------------------- | :------------------------------- |
| 最新 Release / `main` 分支 | ✅ 持续维护 / Actively supported |
| 历史旧版预发行包           | ❌ 请升级至最新 Release          |

---

## 4. 漏洞私密报告方式 / Reporting a Vulnerability

如发现涉及**密钥泄漏、OTA 刷机绕过安全校验、分频护栏失效、自升级验签绕过或恶意代码注入**等安全问题，**请勿提交公开 GitHub Issue**。

请通过以下私密渠道联系维护者：

- **首选方式**：使用 GitHub 官方私密漏洞报告入口  
  👉 [**Create a Private Security Advisory**](https://github.com/awsl1414/mm3a-studio/security/advisories/new)

提交时请尽量附带：

1. 受影响模块与版本号（App / CLI / 固件轨道）；
2. 最小复现步骤或 PoC（严禁附带专有固件二进制或真实个人密钥）；
3. 潜在影响评估与可选修复建议。

我们将在 **72 小时内** 确认收到报告，并在验证修复后协调公开披露与致谢。
