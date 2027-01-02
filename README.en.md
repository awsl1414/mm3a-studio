<div align="center">

<img src="apps/studio/public/favicon.svg" alt="MM3A Studio Logo" width="76" height="76" />

<h1>MM3A Studio</h1>

<p>
  <strong>The all-in-one cross-platform console for MOONDROP MM3A desktop monitors — works out of the box with no flashing required, and unlocks 18-band hardware EQ and pop-free source switching on demand</strong>
</p>

<p>
  macOS · Windows · Linux · iPhone · Android · CLI ｜ 100% Open Source &amp; Free · Zero Telemetry
</p>

<p>
  <a href="./README.md">简体中文</a> ·
  <strong>English</strong> ·
  <a href="https://awsl1414.github.io/mm3a-studio/">Website</a> ·
  <a href="#-why-upgrade-from-the-stock-app">Why MM3A Studio</a> ·
  <a href="#-quick-download-and-setup">Download</a> ·
  <a href="https://awsl1414.github.io/mm3a-studio/compare.html">Full Comparison</a> ·
  <a href="#-support-the-project">Sponsor</a>
</p>

<p>
  <a href="https://github.com/awsl1414/mm3a-studio/releases"><img src="https://img.shields.io/github/v/release/awsl1414/mm3a-studio?style=flat-square&label=Release&color=0ea5e9" alt="GitHub Release" /></a>
  <a href="https://github.com/awsl1414/mm3a-studio/actions/workflows/ci.yml"><img src="https://github.com/awsl1414/mm3a-studio/actions/workflows/ci.yml/badge.svg" alt="CI Status" /></a>
  <img src="https://img.shields.io/badge/Platforms-macOS%20%7C%20Win%20%7C%20Linux%20%7C%20Android%20%7C%20iOS-1e293b?style=flat-square" alt="Platforms" />
  <a href="https://github.com/awsl1414/homebrew-tap"><img src="https://img.shields.io/badge/Homebrew-awsl1414%2Ftap-f59e0b?style=flat-square&logo=homebrew&logoColor=white" alt="Homebrew Tap" /></a>
  <img src="https://img.shields.io/badge/License-MIT-10b981?style=flat-square" alt="MIT License" />
</p>

<p>
  <sub><strong>Unofficial Notice:</strong> Independent open-source community project, not affiliated with or endorsed by MOONDROP. All product names and trademarks belong to their respective owners.</sub>
</p>

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/showcase/hero-desktop-dark.webp" />
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/showcase/hero-desktop-light.webp" />
  <img src="docs/assets/showcase/hero-desktop-dark.webp" alt="MM3A Studio Desktop Console (Adaptive Light/Dark)" width="100%" />
</picture>

</div>

---

## ✨ Why Upgrade from the Stock App

> **Zero Forced Flashing**: Install and control your stock MM3A speaker immediately with no firmware changes. Whenever you want 18-band hardware EQ, pop-free source switching, and precision L/R balance, upgrade wirelessly over Bluetooth—and restore stock firmware anytime.

| Feature           | Stock App                                        | No-Flash Stock       | With v2 Firmware             |
| :---------------- | :----------------------------------------------- | :------------------- | :--------------------------- |
| Platforms         | Mobile & [Web Hub](https://hub.moondroplab.tech) | Desktop, Mobile, CLI | All + live telemetry         |
| Hardware EQ       | Official 8-band PEQ                              | 8-band FR + AutoEQ   | 18-band + Live Bypass        |
| Source Switching  | Pops & drops                                     | Dual USB + BT link   | Soft-mute & seamless handoff |
| Hardware Controls | BT vol, no balance                               | L/R swap, mute beeps | 0–100 vol, OS sync, balance  |
| Community & AI    | Overwrites EQ                                    | Hub, Glossary & AI   | 18-band, Glossary & AI       |
| Safety & Privacy  | Closed source                                    | Open source, private | 1-click fetch & rollback     |

Two optional wireless firmware tracks are available: **v2-lite** unlocks full-path pop-free soft-mute transitions across input switching and real-time `48k ↔ 96k` sample-rate changes, seamless rapid input switching (smooth USB ↔ Bluetooth handoff without brief disconnect flashes), reduced 2.4 GHz Bluetooth broadcast interference, direct 5-input switching, **0–100 (0.5 dB step) fine master volume**, **bidirectional Studio ↔ OS USB audio volume & mute sync on macOS / Windows / Linux**, and persistent L/R channel swap; **v2-full** adds full 18-band hardware EQ with lossless in-memory PEQ Bypass A/B comparison, 0.05 dB L/R balance, mono monitoring, LED dimming/blackout, and automatic stability buffering when Bluetooth multipoint runs alongside low-latency gaming mode. All 5 platforms (macOS, Windows, Linux, Android, and iOS) include a built-in **Audio & App Glossary** (two-category quick reference covering general audio terms and app controls) plus one-click verified fetch of the official `1.2.5` baseline; one-click rollback to stock `1.2.5` automatically cleans custom PEQ settings, restores flat Monitor mode, and maps volume safely back to stock range. If your speaker stays on a solid blue light or powers off after the first upgrade from stock `1.2.5` (short presses do not wake it), hold the speaker knob for 2–3 seconds to boot cleanly into the new firmware.

👉 **[View the Full 8-Category Feature & Firmware Comparison Matrix (including Developer Debug track) →](https://awsl1414.github.io/mm3a-studio/compare.html)**

---

## 🚀 Quick Download and Setup

### Option 1: One-Line Install via Homebrew (macOS / Linux)

```bash
# Add the community tap and trust it (required once on Homebrew 5.x)
brew tap awsl1414/tap
brew trust awsl1414/tap
brew install --cask mm3a-studio

# Install the standalone CLI tool (macOS / Linux)
brew install mm3a-cli

# Upgrade anytime
brew upgrade --cask mm3a-studio && brew upgrade mm3a-cli
```

> **Package-Manager Updates**: Homebrew installs are updated via Homebrew (the app still notifies you of new releases with the matching upgrade command and does not overwrite managed files). The same applies to Arch Linux / AUR, DEB, and RPM packages.

### Option 2: Download Official `v1.0.0` Installers (All 6 Platforms)

> **Dual Release Channels & Equal Signing**: Everyday users receive **Stable (`vX.Y.Z`)** releases by default. To try upcoming features early, enable **Receive preview updates** in **Settings → App Updates** on desktop (preview builds use `vX.Y.Z-rc.N`; Arch Linux users can track previews via `mm3a-studio-pre-bin` while stable users stay on `mm3a-studio-bin`). Preview and stable releases carry the same complete app auto-update signing, Android release signing, SHA-256 checksums, and Sigstore build provenance.

Download pre-built official packages from [**GitHub Releases (v1.0.0)**](https://github.com/awsl1414/mm3a-studio/releases) or the [**Official Website**](https://awsl1414.github.io/mm3a-studio/):

| Platform    | Official Release (`v1.0.0`)                    | Highlights & First-Launch Tips                                                                                                                                                                                                                                                         |
| :---------- | :--------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **macOS**   | `MM3A-Studio-v1.0.0-aarch64.dmg`               | USB-C & Bluetooth dual connection; direct DMG installs support signature-verified one-click auto-updates (update Homebrew installs via `brew upgrade --cask mm3a-studio`); if macOS warns on first launch, run `xattr -cr "/Applications/MM3A Studio.app"`                             |
| **Windows** | `MM3A-Studio-v1.0.0-x64-setup.exe` / `.msi`    | USB-C & Bluetooth dual connection; `.exe` supports signature-verified one-click auto-updates with startup launch and tray popover (`.msi` updates via your deployment tool or newer MSI)                                                                                               |
| **Linux**   | `.AppImage` / `.deb` / `.pkg.tar.zst` / `.rpm` | Supports **x86_64** and **ARM64**; `AppImage` supports signature-verified one-click auto-updates, packages configure non-root USB access; `DEB` / `Pacman` / `AUR` / `RPM` update via their package managers (e.g. `yay -Syu mm3a-studio-bin` or `mm3a-studio-pre-bin`, `apt` / `dnf`) |
| **Android** | `MM3A-Studio-v1.0.0-arm64-v8a.apk`             | Pure wireless Bluetooth control, community presets, read-only AI, and wireless firmware upgrades (no wired USB control yet); release-signed APK with native back-gesture stack, adaptive status-bar contrast, and 44 px touch ergonomics                                               |
| **iOS**     | `MM3A-Studio-v1.0.0-ios*.ipa`                  | Pure wireless Bluetooth connection (no cable needed), sideloadable with a free personal Apple ID, with native Liquid Glass bottom tabs                                                                                                                                                 |
| **CLI**     | `mm3a-cli-v1.0.0-<target>.tar.gz` / `.zip`     | Scriptable automation with standard JSON output for Raycast, Alfred, and Stream Deck                                                                                                                                                                                                   |

### Platform Support & Verification Status

| Platform                   | Verification Status         | Notes                                                                                                                                               |
| :------------------------- | :-------------------------- | :-------------------------------------------------------------------------------------------------------------------------------------------------- |
| **macOS (Apple Silicon)**  | Hardware verified           | Tested on physical MM3A via USB, Bluetooth & wireless firmware upgrades                                                                             |
| **Android (ARM64)**        | Hardware verified           | Tested on physical MM3A via Bluetooth control & wireless firmware upgrades (no wired USB control yet)                                               |
| **iOS (Sideload)**         | Simulator & CI verified     | Personal Apple ID sideload; feedback welcome on [GitHub Issues](https://github.com/awsl1414/mm3a-studio/issues)                                     |
| **Windows (x64)**          | CI build / feedback welcome | Automated builds pass; hardware reports welcome on [GitHub Issues](https://github.com/awsl1414/mm3a-studio/issues)                                  |
| **Linux (x86_64 / ARM64)** | CI build / feedback welcome | Automated AppImage / deb / Arch Pacman / rpm builds pass; distro reports welcome on [GitHub Issues](https://github.com/awsl1414/mm3a-studio/issues) |
| **CLI (`mm3a-cli`)**       | Verified on macOS           | Windows and Linux binaries built via CI                                                                                                             |

### Two Ways to Use It (Decide in 10 Seconds)

- **Plug-and-Play on Stock Firmware (Recommended for Beginners)**: Install the app, connect over USB-C or Bluetooth, and start right away—no firmware changes needed to control your speaker, tune 8-band EQ with AutoEQ, look up PEQ / Q / headroom / Bypass / temporary vs persistent concepts in the built-in **Audio & App Glossary**, audition MOONDROP community presets ([hub.moondroplab.tech](https://hub.moondroplab.tech)) safely, and consult the read-only AI acoustic advisor. On stock `1.2.5`, Bluetooth supports system volume keys while USB mode locks volume control to the speaker knob (with no USB volume step readback); L/R channel swap over Bluetooth applies for the current power session only.
- **Unlock Full Hardware Potential Wirelessly (Recommended for Enthusiasts)**: Open the built-in Firmware Upgrade Wizard on desktop, Android, or iOS, unplug the USB-C cable as guided, and upgrade safely over Bluetooth:
  - **One-Click Official Baseline Fetch & Verification (All 5 Platforms)**: No need to hunt down `.fot` files—anonymously download the official `1.2.5` baseline from MOONDROP inside the app, verify integrity and SHA-256 automatically, cache it locally, and build your target image or restore stock (zero proprietary binaries are bundled in the repo or installers; offline local `.fot` import remains available as a fallback).
  - **`v2-lite` (Clean & Pop-Free)**: Full-path soft-mute protection across input switching and real-time `48k ↔ 96k` sample-rate changes (USB, Bluetooth, Optical, Coaxial), rapid input-switch continuity (seamless USB ↔ Bluetooth handoff without false disconnect flashes), reduced 2.4 GHz Bluetooth broadcast interference, **0–100 (0.5 dB step) fine master volume**, native USB keyboard volume keys with **bidirectional Studio ↔ OS USB audio volume & mute sync on macOS / Windows / Linux**, direct 5-input switching, persistent L/R channel swap across reboots, lossless in-memory PEQ Bypass comparison, and shared PEQ anti-pop safeguards.
  - **`v2-full` (Full Unlock)**: Includes everything in `v2-lite` (including full-path cross-sample-rate soft-mute, 0–100 fine volume, OS USB audio sync, and rapid-switch continuity) plus 18-band hardware EQ (real-time preview and live Bypass A/B run in speaker memory without wearing out storage chip lifespan), 0.05 dB precision L/R balance, mono monitoring (also soft-mute protected), LED dimming/blackout, customizable auto-sleep, and low-latency Bluetooth gaming mode (with automatic stability buffering when paired with multipoint).
  - **Newer Official Firmware Awareness, Safe Rollback & Blue-LED Tip**: When MOONDROP releases a newer official firmware, the app detects it automatically and avoids applying incompatible patches; speakers on newer stock firmware run in safe compatibility mode while the project watches the upstream catalog daily. One-click rollback to official `1.2.5` over Bluetooth automatically cleans custom PEQ settings, restores flat Monitor mode, and maps volume back safely to stock scale. After the first upgrade from stock `1.2.5`, if the speaker remains on a solid blue light or powered off (short presses do not wake it), hold the speaker knob for 2–3 seconds (no need to replug power) to boot cleanly into the new firmware.

> [!WARNING]
> **Flashing Risk & Disclaimer**: Custom `v2` firmware (`v2-lite` / `v2-full` / `v2-debug`) is an unofficial, open-source community modification unrelated to MOONDROP; flashing is **strictly optional**, and Studio works out of the box with stock `1.2.5`. Firmware flashing carries inherent hardware risk: sudden AC power loss, Bluetooth drops, closing or backgrounding the app mid-transfer, or hardware variance may cause boot failure and may affect official manufacturer warranty. **You flash at your own risk.** Keep stable AC power, unplug USB-C before flashing, stay close over Bluetooth, and do not close the app or sleep the device until completion. Official stock `1.2.5` can be flashed back anytime while the speaker is bootable and reachable over Bluetooth.

---

## 📸 Interface Showcase

### 18-Band Hardware EQ, AutoEQ & MOONDROP Community

<p align="center">
  <img src="docs/assets/showcase/peq-18band-workbench.webp" alt="18-Band Hardware EQ, AutoEQ and MOONDROP Community Workbench" width="100%" />
</p>

### Effortless Control on iPhone & Android

<p align="center">
  <img src="docs/assets/showcase/mobile-ios-showcase.webp" alt="iPhone and Android Mobile Interface Showcase" width="100%" />
</p>

### Menu Bar Quick Popover & Acoustic Companion

<p align="center">
  <img src="docs/assets/showcase/desktop-ecosystem-showcase.webp" alt="Menu Bar Quick Popover, Acoustic Companion and Android Showcase" width="100%" />
</p>

---

## 🛡️ Built for Peace of Mind

- **Lightweight & Effortless**: Virtually zero background power draw on desktop, quick connection on launch, and fluid real-time dragging across all 18 EQ bands—with native macOS Liquid Glass, one-click Pure Monitor mode, and battery-friendly mobile apps.
- **Multi-Layer Wireless Upgrade Safety & Upstream Compatibility**: All 5 platforms support one-click anonymous fetch of the official `1.2.5` baseline with SHA-256 verification and local synthesis (zero proprietary binaries bundled, offline import fallback kept). Connection checks block risky AUX or wired USB states; tweeter crossover safety limits, anti-clipping pre-gain, and shared PEQ anti-pop safeguards across all custom tracks protect drivers; every firmware release passes offline simulation checks and restores stock in one click after automatically cleaning custom PEQ settings and returning to flat Monitor mode. Newer official firmware automatically runs in safe stock compatibility mode, backed by daily upstream catalog monitoring.
- **Read-Only AI Advisor — Suggestions Only**: Supports OpenAI, Anthropic, Gemini, and local models to explain frequency curves and diagnose muddy vocals or boomy bass; architecturally isolated from hardware writes so it only provides tuning suggestions.
- **100% Open Source, Free & Zero Telemetry**: Credentials and API keys stay encrypted in your operating system keychain and are never sent to third parties; exiting community preset previews restores your previous tuning completely; honest hardware controls with zero fake switches. _(Independent community project, not affiliated with MOONDROP.)_

---

## ☕ Support the Project

<div align="center">

If **MM3A Studio** has improved your desktop listening experience or solved daily source-switching and volume frustrations on your MM3A, consider giving the repo a **⭐ Star** or buying the author a coffee.

All source code, free installers, wireless firmware tools, and documentation remain **100% open source, forever free, with zero ads and zero telemetry**.

<br />

<img src="docs/assets/sponsor/wechat-reward.jpg" alt="WeChat Reward QR Code" width="220" />

<p><sub>Scan via WeChat to support development · Thank you to every audiophile and open-source contributor</sub></p>

</div>

---

## 🛠️ For Developers: Architecture, Verification & Docs

> This section is for contributors, security verification, and firmware researchers. Everyday listeners don't need any of these internals.

<details>
<summary><strong>System Architecture &amp; Tech Stack (Rust · Tauri 2 · Svelte 5 · Custom Firmware Toolchain)</strong></summary>

<br />

The core engine is written in **Rust Edition 2024** (`unsafe_code = "deny"`, zero `unwrap()`/`panic!`, with minimal `// SAFETY:` FFI strictly isolated inside `mm3a-macos-glass`, `mm3a-ios-tabbar`, and `mm3a-os-audio`), paired with **Tauri 2 + Svelte 5** frontends (whose WebGL2 optical liquid glass renderer and mobile tab-bar motion are ported and adapted under the MIT License from [`bilalgursen/liquid-glass`](https://github.com/bilalgursen/liquid-glass); attribution preserved in `apps/studio/src/lib/liquid-glass/LICENSE-UPSTREAM-MIT.txt`). The custom firmware toolchain builds declarative offline patches for **BT8961B (RV32IMC) + dual ACM8625S** gated by instruction-level Unicorn simulation; this repository never distributes proprietary firmware binaries (`*.fot` / `*.bin` / `*.elf`).

```mermaid
flowchart LR
  subgraph UI["Cross-Platform UI (Tauri 2 + Svelte 5)"]
    Main["Desktop Console (main)"]
    Tray["Menu Bar Popover (popover)"]
    Mascot["Transparent Companion (mascot)"]
    Mobile["iOS / Android Native Apps"]
    CLI["mm3a-cli (--json)"]
  end

  subgraph Core["Rust Edition 2024 Engine (unsafe deny / Zero panic)"]
    Daemon["mm3a-daemon (Single-Owner Arbitration)"]
    Engine["mm3a-core (Dual-Track Capabilities)"]
    Proto["mm3a-protocol & mm3a-fot (Pure Protocol)"]
    Hub["mm3a-community (Audition Sandbox)"]
    AI["mm3a-ai (Read-Only Firewall)"]
    Store["mm3a-storage (SQLite WAL + OS Keychain)"]
  end

  subgraph Hardware["MOONDROP MM3A Hardware (BT8961B + Dual ACM8625S)"]
    HID["USB-C HID / UAC1"]
    BLE["BLE GATT (GAIA / Safe Wireless OTA)"]
    FW["Stock Firmware or Custom v2"]
  end

  Main --> Engine
  Tray --> Engine
  Mascot --> Engine
  Mobile --> Engine
  CLI --> Daemon
  Daemon --> Engine
  Engine --> Proto
  Engine --> Hub
  Engine --> AI
  Engine --> Store
  Proto --> HID
  Proto --> BLE
  HID --> FW
  BLE --> FW
```

</details>

<details>
<summary><strong>Package Cryptographic Verification Commands (Sigstore / SLSA · v1.0.0)</strong></summary>

<br />

Every GitHub Release package (both stable `vX.Y.Z` and preview `vX.Y.Z-rc.N`), `latest.json`, and `SHA256SUMS.txt` ships with identical **GitHub Sigstore / SLSA Build Provenance** attestations, SHA-256 checksums, and Android release signing, verifiable via `gh`:

```bash
gh attestation verify MM3A-Studio-v1.0.0-aarch64.dmg -R awsl1414/mm3a-studio
gh attestation verify SHA256SUMS.txt -R awsl1414/mm3a-studio
```

Direct desktop installers (macOS `DMG`, Windows `.exe`, and Linux `AppImage`) include `tauri-plugin-updater` with **Ed25519 Minisign** signature-verified one-click auto-updates (equally signed on both stable and preview channels) and block app updates or restarts while a wireless firmware upgrade is in progress. Package-manager installs (Homebrew, Pacman, AUR, DEB, and RPM) are updated through their respective package managers; the app only notifies you with the matching upgrade command without overwriting managed files. See [docs/RELEASE_SIGNING.md](./docs/RELEASE_SIGNING.md) for the complete signing and verification guide.

</details>

<details>
<summary><strong>Local Development Build &amp; Verification Commands</strong></summary>

<br />

```bash
# Install Node workspace tooling (pnpm + rulesync + openspec + biome)
pnpm install

# Install isolated Python Unicorn simulation environment (.venv)
uv sync --group sim

# Sync generated multi-agent rules, skills, and hooks (never edit generated dirs by hand)
make sync

# Fast daily inner-loop test suite (Rust + Vitest + scripts + firmware)
make test-fast

# Run the CPU-budgeted 3-stage DAG verification gate (add Unicorn via make verify-unicorn)
make verify

# Run the deduplicated full pre-release gate (Unicorn + site + Studio/Site E2E + version + iOS)
make pre-release-check

# Run targeted domain checks
node scripts/verify.mjs --only agents
node scripts/verify.mjs --only spec
node scripts/verify.mjs --only api
node scripts/verify.mjs --only rust
node scripts/verify.mjs --only web
node scripts/verify.mjs --only firmware
node scripts/verify.mjs --only site
```

</details>

### Developer Documentation

| Document                                                                       | Scope                                                                                 |
| :----------------------------------------------------------------------------- | :------------------------------------------------------------------------------------ |
| [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)                                 | Monorepo layering, 3-window desktop architecture, transport arbitration & reliability |
| [docs/HARDWARE_PROTOCOL_SPEC.md](./docs/HARDWARE_PROTOCOL_SPEC.md)             | Hardware BOM, `.fot` container, HID / UAC1 / BLE GAIA protocol & errata SSOT          |
| [docs/FEATURE_TREE.md](./docs/FEATURE_TREE.md)                                 | 5-platform feature tree, dual-track capability matrix & explicit non-goals            |
| [docs/ROADMAP.md](./docs/ROADMAP.md)                                           | Phased milestones & real-hardware verification gates                                  |
| [docs/MOONDROP_COMMUNITY_API.md](./docs/MOONDROP_COMMUNITY_API.md)             | Official MOONDROP Hub API contract & regional endpoints                               |
| [docs/REAL_DEVICE_VERIFICATION_SOP.md](./docs/REAL_DEVICE_VERIFICATION_SOP.md) | Physical MM3A speaker verification SOP & bidirectional rollback sign-off              |
| [docs/RELEASE_SIGNING.md](./docs/RELEASE_SIGNING.md)                           | Release signing status, SLSA attestation commands & maintainer setup                  |
| [CONTRIBUTING.md](./CONTRIBUTING.md)                                           | Contributor guide, workflow rules & verification gates                                |
| [SECURITY.md](./SECURITY.md)                                                   | Hardware safety boundaries, OTA precautions & private vulnerability reporting         |
| [GitHub Releases](https://github.com/awsl1414/mm3a-studio/releases)            | Release installers for all 6 platforms & provenance verification                      |
| [GitHub Issues](https://github.com/awsl1414/mm3a-studio/issues)                | Bug reports, real-hardware compatibility feedback & feature requests                  |
| [CHANGELOG.md](./CHANGELOG.md)                                                 | Release history & detailed engineering changelog                                      |

<div align="center">
  <sub>Licensed under the <strong>MIT License</strong> · Liquid glass optical engine &amp; tab-bar motion adapted from <a href="https://github.com/bilalgursen/liquid-glass">bilalgursen/liquid-glass</a> (MIT) · Independent open-source community project, not affiliated with or endorsed by MOONDROP. All product names and trademarks belong to their respective owners.</sub>
</div>
