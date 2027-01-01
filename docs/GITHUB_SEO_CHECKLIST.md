# GitHub 仓库门面与 SEO 配置清单（待授权执行）

> **重要提醒**：本清单整理了 `awsl1414/mm3a-studio` 仓库的 GitHub 门面元数据、20 个高曝光 SEO Topics、Social Preview 上传指引与精确 `gh` CLI 命令。**所有向 GitHub 远端写入的命令须经仓库维护者显式授权后执行。**

---

## 1. 仓库元数据推荐值

### Repository Description（建议不超过 220 字符，面向真实用户、兼顾中英文全球检索）

```text
Cross-platform console for MOONDROP MM3A speakers — works out of the box, with 18-band hardware EQ, pop-free switching, AutoEQ & safe wireless firmware upgrades. 水月雨 MM3A 全平台控台，免刷机即用，支持 18 段硬件调音与无爆音切源。
```

### Homepage URL

```text
https://awsl1414.github.io/mm3a-studio/
```

### 20 个黄金 SEO Topics（GitHub 上限 20 个，全小写连字符）

1. `moondrop`
2. `mm3a`
3. `moondrop-mm3a`
4. `peq`
5. `parametric-eq`
6. `autoeq`
7. `dsp`
8. `audio`
9. `hi-fi`
10. `bluetooth-le`
11. `usb-hid`
12. `custom-firmware`
13. `riscv`
14. `rust`
15. `tauri`
16. `svelte`
17. `macos`
18. `liquid-glass`
19. `cross-platform`
20. `open-source`

---

## 2. 一键同步命令（待用户显式授权后在本地终端执行）

确认 `gh auth status` 已登录 `awsl1414` 后，执行以下单条命令即可一次性写入 Description、Homepage 与全部 20 个 Topics：

```bash
gh repo edit awsl1414/mm3a-studio \
  --description "Cross-platform console for MOONDROP MM3A speakers — works out of the box, with 18-band hardware EQ, pop-free switching, AutoEQ & safe wireless firmware upgrades. 水月雨 MM3A 全平台控台，免刷机即用，支持 18 段硬件调音与无爆音切源。" \
  --homepage "https://awsl1414.github.io/mm3a-studio/" \
  --add-topic moondrop \
  --add-topic mm3a \
  --add-topic moondrop-mm3a \
  --add-topic peq \
  --add-topic parametric-eq \
  --add-topic autoeq \
  --add-topic dsp \
  --add-topic audio \
  --add-topic hi-fi \
  --add-topic bluetooth-le \
  --add-topic usb-hid \
  --add-topic custom-firmware \
  --add-topic riscv \
  --add-topic rust \
  --add-topic tauri \
  --add-topic svelte \
  --add-topic macos \
  --add-topic liquid-glass \
  --add-topic cross-platform \
  --add-topic open-source
```

---

## 3. GitHub Social Preview 横幅上传指引

- **已生成资产路径**：`docs/assets/showcase/social-preview.png`
- **规格核验**：`1280 × 640 px` PNG（GitHub 官方标准 2:1 尺寸，体积 `< 500 KB`，适配 Twitter / Discord / 微信 / GitHub OpenGraph 分享卡片）
- **上传路径**（GitHub 暂未开放 Social Preview 的 REST/CLI 上传接口，需在网页端上传一次）：
  1. 打开 `https://github.com/awsl1414/mm3a-studio/settings`
  2. 找到 **General → Social preview**
  3. 点击 **Edit → Upload an image...**，选择仓库内的 `docs/assets/showcase/social-preview.png` 保存即可。

---

## 4. 仓库互动与展示开关检查表

- [ ] **Sponsorships（Sponsor 按钮）**：确认 Settings → General → Features → 勾选 **Sponsorships**（推送 `.github/FUNDING.yml` 后仓库顶部自动亮起 Sponsor 按钮，直达官网赞赏区块 `https://awsl1414.github.io/mm3a-studio/#sponsor`）。
- [ ] **GitHub Discussions（可选）**：建议在 Settings → General → Features 勾选 **Discussions**，方便社区用户分享 18 段 PEQ 调音方案与桌面搭配。
- [ ] **GitHub Releases 置顶**：确保 `v1.0.0` 正式版勾选 `Set as the latest release`，配合 README 顶部 Shields.io Release 徽章自动同步。
- [ ] **README 双语与暗黑模式预览**：推送 `main` 后分别在 GitHub 浅色模式与深色模式下打开仓库首页与 `README.en.md`，确认 `<picture>` 自动切换、核心对比表左对齐清晰不挤压、底部开发者折叠块与赞赏码正常显示。
