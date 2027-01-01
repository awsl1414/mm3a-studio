## 变更摘要 / Summary

<!-- 请简明说明本次 PR 解决的问题、改动范围及关联 Issue / Briefly describe the changes and related issue. -->

- 关联 Issue / Related Issue: #

## 变更类型 / Type of Change

- [ ] Bug 修复 / Bug fix
- [ ] 新功能 / Feature
- [ ] 性能与架构优化 / Performance or Refactor
- [ ] 固件补丁与仿真 / Firmware v2 or Unicorn Simulation
- [ ] 文档与打包 / Documentation or Packaging

## 验证与门禁自检 / Verification Checklist

- [ ] 已运行 `make verify`（或对应子域 `node scripts/verify.mjs --only ...`）全部通过且 0 警告
- [ ] 若修改了 `.rulesync/`，已运行 `make sync` 且 `make check` 零漂移（未手改 `AGENTS.md` 或 `.agents/` / `.claude/` 等生成目录）
- [ ] 生产 Rust 代码遵守 `unsafe_code = "forbid"`，无 `unwrap()` / `expect()` / `panic!`，无吞错 `.catch(() => default)`
- [ ] 遵守硬件安全红线：
  - 未引入有线 USB 刷机路径
  - 未在原厂 `1.2.5` 上放行高频 `HID 0x23` Flash 磨损写入
  - 未在仓库中提交任何官方专有固件二进制（`*.fot` / `*.bin` / `*.elf`）、密钥或 `.env`
  - 未添加硬件不支持的虚假协议开关（LHDC / LC3 / aptX / UAC 2.0）
- [ ] UI / 视觉改动已附前后对比截图或实测数据（若适用）
