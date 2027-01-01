<div align="center">

<img src="apps/site/public/favicon.svg" alt="MM3A Studio Logo" width="76" height="76" />

<h1>MM3A Studio</h1>

<p>
  <strong>All-in-One Cross-Platform Acoustic Studio, MOONDROP Hub Client &amp; Custom Firmware v2 Platform for MOONDROP MM3A (<code>MD-SP-007</code>)</strong>
</p>

<p>
  Zero-Flash Ready · Native 18-Band Hardware PEQ &amp; AutoEQ · Dual-<code>ACM8625S</code> 0.05 dB L/R Balance · Safe BLE <code>FF15</code> Wireless OTA
</p>

<p>
  <a href="./README.md">简体中文</a> ·
  <strong>English</strong> ·
  <a href="https://awsl1414.github.io/mm3a-studio/">Official Website</a> ·
  <a href="#-feature-enhancement-matrix">Feature Comparison</a> ·
  <a href="#-quick-installation">Install</a> ·
  <a href="#-support-the-project">Sponsor</a>
</p>

<p>
  <a href="https://github.com/awsl1414/mm3a-studio/releases"><img src="https://img.shields.io/github/v/release/awsl1414/mm3a-studio?include_prereleases&style=flat-square&label=Release&color=0ea5e9" alt="GitHub Release" /></a>
  <a href="https://github.com/awsl1414/mm3a-studio/actions/workflows/ci.yml"><img src="https://github.com/awsl1414/mm3a-studio/actions/workflows/ci.yml/badge.svg" alt="CI Status" /></a>
  <img src="https://img.shields.io/badge/Platforms-macOS%20%7C%20Win%20%7C%20Linux%20%7C%20Android%20%7C%20iOS-1e293b?style=flat-square" alt="Platforms" />
  <a href="https://github.com/awsl1414/homebrew-tap"><img src="https://img.shields.io/badge/Homebrew-awsl1414%2Ftap-f59e0b?style=flat-square&logo=homebrew&logoColor=white" alt="Homebrew Tap" /></a>
  <img src="https://img.shields.io/badge/Stack-Rust%20%C2%B7%20Tauri%202%20%C2%B7%20Svelte%205-0f172a?style=flat-square" alt="Tech Stack" />
  <img src="https://img.shields.io/badge/License-MIT-10b981?style=flat-square" alt="MIT License" />
</p>

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/showcase/hero-desktop-dark.webp" />
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/showcase/hero-desktop-light.webp" />
  <img src="docs/assets/showcase/hero-desktop-dark.webp" alt="MM3A Studio Desktop Console (Adaptive Light/Dark)" width="100%" />
</picture>

</div>

---

## ✨ Feature Enhancement Matrix

> **Dual-Track Adaptive, Zero Forced Flashing**: A single binary probes your speaker's live `DeviceCapabilities` automatically. On **stock `1.2.5` firmware (zero flashing)**, you immediately get a 5-platform studio, community audition sandbox, read-only AI acoustic assistant, and SPI Flash wear protection. Whenever you want native OS volume keys, direct 5-input switching, 18-band hardware PEQ, and 0.05 dB silicon-level balance, upgrade smoothly via the built-in safe BLE `FF15` OTA wizard (`v2-lite` / `v2-full`)—with one-click rollback to stock `1.2.5` at any time.

**Legend**: `❌` Unavailable · `⚠️` Limited or Flash-wear risk · `✅` Supported · `🌟` Flagship Enhancement

| Dimension                                   |                      Stock App + Stock `1.2.5`                       |                                                                                                     MM3A Studio + Stock `1.2.5`<br/>`Zero-Flash Ready`                                                                                                      |                                           MM3A Studio + `v2-lite`<br/>`Clean Essential`                                           |                                                                                                     MM3A Studio + `v2-full`<br/>`Flagship Unlock`                                                                                                     |
| :------------------------------------------ | :------------------------------------------------------------------: | :---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------: | :-------------------------------------------------------------------------------------------------------------------------------: | :---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------: |
| **1. Multi-Platform & Window Architecture** |                            ❌ Mobile only                            |                                            ✅ **All 5 native platforms**: macOS / Win / Linux 3-window desktop (Main + Tray Popover + Mascot) + iOS Liquid Glass + Android BLE/OTG + `mm3a-cli` / `mm3a-daemon`                                             |                                                 ✅ All 5 platforms + CLI / Daemon                                                 |                                                                                            🌟 All 5 platforms + real-time hardware telemetry & diagnostics                                                                                            |
| **2. Connectivity & Switching Stability**   | ⚠️ Single BLE drops easily; no direct source switch; no rate readout |                                                                              ✅ Dual USB-C HID + BLE arbitration; `0.54%` idle CPU, `420 ms` cold-connect; honest input state                                                                               |            🌟 Direct 5-input switching (BT/USB/AUX/OPT/COAX) + idempotent `F23` guard preventing USB controller resets            |                                                                  🌟 Firmware-level `F23 SET USB` volatile RAM keepalive + true hardware sample rate (`44.1–96 kHz`) & 20 Hz VU meter                                                                  |
| **3. Acoustic Pop Suppression**             |          ⚠️ Pops/thumps on source switches & live EQ writes          |                                                                                  ✅ Pre-ducking (`PRE_GAIN` dip before EQ writes) + strict non-clipping headroom clamping                                                                                   |         🌟 Firmware `C18`/`C19` Soft-Mute Ramp (`0x0F→15 ms→0x0E`) + cross-mode mute preservation + zero-wait prompt skip         |                                                                                🌟 Full Soft-Mute Ramp + boot force-mute / optional `XRES` mute pack + pop-free unmute                                                                                 |
| **4. PEQ & Pro Acoustic Tooling**           |       ⚠️ 9-band mobile sliders; no FR graph; no import/export        |                                                       ✅ 8-band hardware PEQ + 60 fps overlaid FR graph + clipping guard + lossless Equalizer APO / REW `.txt` import/export + `1.43 ms` Rust AutoEQ                                                        |          ✅ 8-band zero-Flash-wear live editing (write to Flash only on explicit save) + full AutoEQ & APO/REW workflow           |                                            🌟 **Native 18-band symmetric hardware PEQ** + `HID 0x3E` volatile RAM audition + room sweep calibration wizard + `C10` 2.5 kHz active crossover tweeter guard                                             |
| **5. Hardware Precision Controls**          |  ❌ No balance/mono/direct-switch/native volume; `0x23` wears Flash  |                                        ✅ Unlocks hidden stock GAIA features (L/R swap `F30`, persistent prompt mute `F14`, Sony LDAC `F16`, remote power-off `F24`) while blocking high-frequency `0x23` Flash wear                                        |      🌟 13 B in-place **UAC1 FU2 native OS volume keys** (17 steps, zero Flash wear) + all-5-input L/R swap + static no-idle      | 🌟 Dual-`ACM8625S` **0.05 dB L/R balance** (`< 0.00003 dB` error, zero-wear live drag) + Mono `-3 dB` sum + WS2812B dimming/blackout/RGB/VU + dynamic auto-sleep timeout + 60/80 ms BT gaming latency + non-shutdown pairing clear (double-confirmed) |
| **6. MOONDROP Hub & Read-Only AI**          |     ⚠️ Official mobile browsing; no automatic state restoration      | ✅ MOONDROP Hub (`hub.moondroplab.tech`) browser & cloud sync + **Audition Sandbox** (100% lossless restore on exit) + multi-provider **Read-Only AI Acoustic Assistant** (OpenAI / Anthropic / Gemini / local models behind a physical read-only firewall) |                                 ✅ Hub Audition Sandbox + Read-Only AI Assistant (8-band solver)                                  |                                                                         🌟 Hub Audition Sandbox + Read-Only AI Assistant (full 18-band recommendations & headroom validation)                                                                         |
| **7. Safe OTA, Auto-Update & Transparency** |        ❌ Closed source; historical mis-pushed firmware risks        |                     ✅ Built-in safe BLE `FF15` OTA wizard (strict `857,088 B` + `0xC6A3A868` verification, blocks AUX/USB hazards) + Ed25519 self-updater + SLSA provenance + OS Keychain isolation + 100% open source, zero telemetry                     | 🌟 Unicorn 7+1 offline RV32IMC anti-brick simulation gate + Module D buttonless auto-reboot + one-click rollback to stock `1.2.5` |                                                                             🌟 Full anti-brick simulation gate + buttonless reboot + one-click rollback to stock `1.2.5`                                                                              |
| **8. Visual Craft, Shortcuts & Companions** |            ❌ Static mobile UI, no hotkeys or automation             |                    ✅ Native macOS Liquid Glass (3 tiers; `off` keeps 100% motion intact) + orthogonal light/dark themes & JSON Theme Studio + global hotkeys/app triggers + unobtrusive desktop companion (one-click Pure Monitor mode)                    |                                        ✅ Full 3-window materials, automation & companions                                        |                                                                                     🌟 Hardware 20 Hz live VU sync for both WS2812B LEDs and acoustic companions                                                                                      |

> **Hardware Developer Track (`v2-debug`)**: Builds on `v2-full` to expose crossover-guarded dual `ACM8625S` I²C register peek/poke and `EP0 RingLog` ring-buffer export for non-destructive hardware diagnostics.

---

## 📊 Verified Performance Benchmarks

All numbers are measured directly on hardware and profiling runs—no synthetic estimates:

| Metric                          | Measured Result                           | Engineering Foundation                                                                             |
| :------------------------------ | :---------------------------------------- | :------------------------------------------------------------------------------------------------- |
| **macOS Background Idle CPU**   | **`0.54%`**                               | Native `NSWorkspace` event observer (zero subprocess polling), idle frame gating when muted        |
| **Cold-Start Connection**       | **`420 ms`**                              | Async-First Rust concurrent USB HID `0x4B` & BLE GATT discovery with zero UI-thread blocking       |
| **Desktop UI & 18-Band PEQ**    | **`60 fps` · `0 ms` forced reflow**       | GPU-composited layers + Canvas FR curves; 20 Hz live VU meter triggers **`0` Layout** passes       |
| **Dual `ACM8625S` L/R Balance** | **`0.05 dB` step (`< 0.00003 dB` error)** | Silicon register lookup with synchronized Ch1/Ch2 writes preserving 2.5 kHz active crossover phase |
| **18-Band AutoEQ Solver**       | **`1.43 ms`**                             | Native Rust biquad optimizer with automatic anti-clipping negative `PRE_GAIN` calculation          |
| **iOS Bundle & Idle Overhead**  | **`448 kB` gzip · `0.03%` idle CPU**      | Native iOS Liquid Glass tab-bar plugin + zero-MFi pure BLE GATT stack                              |

---

## 📸 Product Showcase

### 18-Band Hardware PEQ, AutoEQ & MOONDROP Hub Workbench

<p align="center">
  <img src="docs/assets/showcase/peq-18band-workbench.webp" alt="18-Band PEQ & AutoEQ Workbench" width="100%" />
</p>

### iOS Native Liquid Glass 4-Tab Experience (Zero-MFi Pure BLE GATT)

<p align="center">
  <img src="docs/assets/showcase/mobile-ios-showcase.webp" alt="iOS Native Liquid Glass 4-Tab Showcase" width="100%" />
</p>

### Menu Bar Popover · Acoustic Companion · Android BLE + USB OTG

<p align="center">
  <img src="docs/assets/showcase/desktop-ecosystem-showcase.webp" alt="Desktop Tray Popover, Companion Mascot, and Android Showcase" width="100%" />
</p>

---

## 🚀 Quick Installation

### Option 1: Homebrew (macOS / Linux)

```bash
# Add the official tap and install the desktop app (macOS Apple Silicon)
brew tap awsl1414/tap
brew install --cask mm3a-studio

# Install the standalone CLI & local daemon (macOS Apple Silicon / Linux x86_64)
brew install mm3a-cli

# Upgrade anytime
brew upgrade --cask mm3a-studio && brew upgrade mm3a-cli
```

### Option 2: Direct Download via GitHub Releases (6 Targets)

Grab pre-built packages from [**GitHub Releases**](https://github.com/awsl1414/mm3a-studio/releases) or the [**Official Website**](https://awsl1414.github.io/mm3a-studio/):

| Platform         | Artifact                                   | Transport & Signing Notes                                                                                                                    |
| :--------------- | :----------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------- |
| **macOS**        | `MM3A-Studio-<tag>-aarch64.dmg`            | USB HID + UAC1 + BLE; built-in Ed25519 auto-updater; for Ad-hoc builds blocked by Gatekeeper run `xattr -cr "/Applications/MM3A Studio.app"` |
| **Windows**      | `MM3A-Studio-<tag>-x64-setup.exe` / `.msi` | USB HID + UAC1 + BLE; built-in Ed25519 auto-updater                                                                                          |
| **Linux**        | `.deb` / `.rpm` / `.AppImage`              | Packages auto-install `70-mm3a-studio.rules` (non-root USB HID access); XDG Portal global shortcuts                                          |
| **Android**      | `MM3A-Studio-<tag>-arm64-v8a.apk`          | **BLE GATT + USB-C OTG HID**; 4096-bit RSA release-signed with 16 KB ELF page alignment                                                      |
| **iOS**          | `MM3A-Studio-<tag>-ios*.ipa`               | **Pure BLE GATT (no MFi required)**; sideloadable with a free personal Apple ID                                                              |
| **CLI / Daemon** | `mm3a-cli-<tag>-<target>.tar.gz` / `.zip`  | Stable `--json` contract for Shell scripts, Raycast, Alfred, and Stream Deck                                                                 |

### Cryptographic Verification (Sigstore / SLSA Build Provenance)

Every GitHub Release artifact, `latest.json`, and `SHA256SUMS.txt` carries an official **GitHub Sigstore / SLSA Build Provenance** attestation:

```bash
gh attestation verify MM3A-Studio-v0.1.0-aarch64.dmg -R awsl1414/mm3a-studio
gh attestation verify SHA256SUMS.txt -R awsl1414/mm3a-studio
```

> Desktop builds ship with `tauri-plugin-updater` (**Ed25519 Minisign** signature verification, `Stable` / `Pre-release` channels) and automatically hard-block app updates or restarts while a BLE `FF15` OTA session is active. See [docs/RELEASE_SIGNING.md](./docs/RELEASE_SIGNING.md) for the complete 7-tier signing & verification guide.

<details>
<summary><strong>🛠️ Local Development & 9-Group Verification Pyramid (Expand)</strong></summary>

```bash
# Install Node workspace tooling (pnpm + rulesync + openspec + biome)
pnpm install

# Install isolated Python Unicorn simulation environment (.venv)
uv sync --group sim

# Sync generated multi-agent rules, skills, and hooks (never edit generated dirs by hand)
make sync

# Run the full parallel verification pyramid (Agents + OpenSpec + API + Rust + Web + Site + Firmware + Unicorn + Cross-Language Interop)
make verify

# Run targeted domain checks
node scripts/verify.mjs --only agents
node scripts/verify.mjs --only spec
node scripts/verify.mjs --only api
node scripts/verify.mjs --only rust
node scripts/verify.mjs --only web
node scripts/verify.mjs --only firmware
```

</details>

---

## 🏗️ System Architecture

```mermaid
flowchart LR
  subgraph UI["Cross-Platform UI (Tauri 2 + Svelte 5)"]
    Main["Desktop Console (main)"]
    Tray["Menu Bar Popover (popover)"]
    Mascot["Transparent Companion (mascot)"]
    Mobile["iOS / Android Native Apps"]
    CLI["mm3a-cli (--json)"]
  end

  subgraph Core["Rust Edition 2024 Engine (Zero unsafe / Zero panic)"]
    Daemon["mm3a-daemon (Single-Owner Arbitration)"]
    Engine["mm3a-core (Dual-Track Capabilities)"]
    Proto["mm3a-protocol & mm3a-fot (Pure Protocol)"]
    Hub["mm3a-community (Audition Sandbox)"]
    AI["mm3a-ai (Read-Only Firewall)"]
    Store["mm3a-storage (SQLite WAL + L4 Keychain)"]
  end

  subgraph Hardware["MOONDROP MM3A Hardware (BT8961B + Dual ACM8625S)"]
    HID["USB-C HID 0x4B / UAC1 FU2"]
    BLE["BLE GATT (GAIA / FF15 OTA)"]
    FW["Stock 1.2.5 or Custom v2 (Unicorn 7+1 Gate)"]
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

---

## 🛡️ Hardware Safety Guardrails & Transparent Non-Goals

- **BLE `FF15` OTA Only — Wired USB Flashing Permanently Blocked**: The BT8961B `XCOD` region is single-bank overwritten in place; wired USB flashing risks unrecoverable hard bricks via unpinned XIP iCache eviction. The built-in OTA wizard strictly requires unplugging USB-C, stable Bluetooth mode, exact stock baseline validation (`857,088 B` + ROM Product ID `0xC6A3A868`), and a mandatory ≥ 5 s BLE hold after the final `90 8B FF` completion packet.
- **Unicorn 7+1 Offline RV32IMC Simulation Gate**: Every firmware patch profile (27 code caves / 67 anchors; `62/96/101` patches across `v2-lite` / `v2-full` / `v2-debug`) must pass instruction-level Unicorn Check 1..7 + `Case U-09` (mode-switch soft-mute ramp & keepalive verification) plus Python ↔ Rust `.fot` binary interop checks.
- **Physical Read-Only AI Firewall**: `mm3a-ai` operates strictly on read-only acoustic state and outputs structured tuning advice; by design it has no dependency on `mm3a-transport` and can never write to hardware.
- **4-Tier Storage with L4 OS Keychain Isolation**: All API keys and community tokens live exclusively in native OS keychains (Keychain / Windows Credential Manager / Secret Service)—never persisted in plaintext or emitted to logs.
- **Zero Proprietary Binary Redistribution & Honest Hardware Spec**: This repository **never** distributes proprietary stock firmware (`*.fot` / `*.bin` / `*.elf`); users supply their own verified stock baseline image locally. Binary forensics confirmed MM3A hardware does **not** support LHDC, LC3, aptX, or UAC 2.0—no fake toggles will ever exist. Independent community project, unaffiliated with MOONDROP.

---

## ☕ Support the Project

<div align="center">

If **MM3A Studio** has elevated your desktop listening experience or solved daily switching and volume frustrations on your MM3A, consider giving the repo a **⭐ Star** or buying the author a coffee.

Every line of code, offline firmware patcher, Unicorn simulation suite, and protocol document remains **100% open source, forever free, with zero telemetry**.

<br />

<img src="docs/assets/sponsor/wechat-reward.jpg" alt="WeChat Reward QR Code" width="220" />

<p><sub>Scan via WeChat to support development · Thank you to every audiophile and open-source contributor</sub></p>

</div>

---

## 📚 Documentation Index

| Document                                                                       | Scope (Single Source of Truth)                                                        |
| :----------------------------------------------------------------------------- | :------------------------------------------------------------------------------------ |
| [docs/FEATURE_TREE.md](./docs/FEATURE_TREE.md)                                 | 5-platform feature tree, dual-track capability matrix & explicit non-goals            |
| [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md)                                 | Monorepo layering, 3-window desktop architecture, transport arbitration & reliability |
| [docs/HARDWARE_PROTOCOL_SPEC.md](./docs/HARDWARE_PROTOCOL_SPEC.md)             | Hardware BOM, `.fot` container, HID `0x4B`, UAC1 FU2, BLE GAIA & errata E-01..E-19    |
| [docs/MOONDROP_COMMUNITY_API.md](./docs/MOONDROP_COMMUNITY_API.md)             | Official MOONDROP Hub API contract & regional endpoints                               |
| [docs/ROADMAP.md](./docs/ROADMAP.md)                                           | Phased milestones & real-hardware verification gates                                  |
| [docs/REAL_DEVICE_VERIFICATION_SOP.md](./docs/REAL_DEVICE_VERIFICATION_SOP.md) | Physical MM3A speaker verification SOP & bidirectional rollback sign-off              |
| [docs/RELEASE_SIGNING.md](./docs/RELEASE_SIGNING.md)                           | 7-tier release signing status, SLSA attestation commands & maintainer setup           |
| [CONTRIBUTING.md](./CONTRIBUTING.md)                                           | Contributor guide, workflow rules & verification gates                                |
| [SECURITY.md](./SECURITY.md)                                                   | Hardware safety boundaries, OTA precautions & private vulnerability reporting         |
| [CHANGELOG.md](./CHANGELOG.md)                                                 | Release history & detailed engineering changelog                                      |

<div align="center">
  <sub>Licensed under the <strong>MIT License</strong> · Crafted for MOONDROP MM3A enthusiasts worldwide</sub>
</div>
