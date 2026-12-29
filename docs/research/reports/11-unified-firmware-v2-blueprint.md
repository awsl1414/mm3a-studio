# Unified MM3A Custom Firmware Architecture v2 — Byte-Level Engineering Blueprint

- **Baseline Target**: Official MOONDROP MM3A `1.2.5` (`MD-SP-007`, Bluetrum `BT8961B` RV32IMC + HiFi4 DSP, dual `ACM8625S` Class-D/DSP amps at 8-bit I2C `0x58`/`0x5C`, `VID 0x35D8`, `PID 0x012E`)
- **Pinned Stock Digests**:
  - `MM3A-1.2.5.fot` (`857,088` B): `e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e`
  - Decrypted `XCOD.bin` (`622,080` B / `0x97E00`): `75cf16ef82ff853ea4bc63886716384945f8dbce6cd972d3caaf445ef2b0d204`
  - Decrypted `XRES.bin` (`224,768` B / `0x36E00`): `f44ca4d6ac450973fafebf48b82414dccbaaa86778c43e507ceb84cf986d3e5d`
- **Compatibility Baseline**: Zero-collision coexistence with `bobsixsixsix-boop/mm3a-switch` (`v1.1.0`, all 21 `edits.tsv` rows), official MOONDROP Hub (`v1.11.2` `Gu()` capability contract), `MM3AControl`, `mm3a-ctl`, and `moondrop-mm3a-tuner`.
- **Verification Standard**: Every `XCOD` offset, virtual address, raw byte sequence, displaced RV32IMC instruction, cave boundary, RAM address, and NVRAM key in this blueprint was directly verified against `upstream/decoded/1.2.5/{XCOD.bin,XCOD.elf,XCOD.asm}`, `upstream/repos/mm3a-switch/firmware/{edits.tsv,asm/*.S}`, and the offline Unicorn `2.1.4` verification suite in `reports/09-offline-unicorn-verification.md` (`1b347bc`). Claims are explicitly labeled **[Observed]**, **[Inferred]**, or **[Unknown]**.

---

## Executive Architecture Summary

Stock MM3A `1.2.5` already compiles in nearly every hardware building block desktop users want — UAC1 Feature Unit `ID=2` volume/mute control (`0x1000CE28`/`0x1000CE36` → `0x10021020`), dual-`ACM8625S` hardware L/R channel swap (`0x1001D6DA`/`0x1001D99C`), 24-bit WS2812B LED control (`0x100284C0`), wear-leveled NVRAM (`cm_*` at `0x10030868..0x10030946`), and on-chip dual-slot `.fot` flashing (`0x10035520`/`0x1001B91C`) — but hides or breaks them behind stripped descriptors, missing HID handlers, aggressive SPI Flash syncs, and a 3,000 ms OTA reboot race.

**Unified Firmware v2** layers four orthogonal, zero-collision modules on top of `mm3a-switch`'s verified BLE/USB control foundation while keeping `boot_loader.bin`, `INFO` (`0x100..0x23C`), and `XRES.bin` 100% untouched:

```mermaid
flowchart TB
    subgraph Transports["Dual Control & Audio Transports"]
        UAC["USB UAC1 Audio (IF 0/1)<br/>Module A: Restore Feature Unit ID=2<br/>Native macOS/Win/Linux Vol + Mute"]
        HID["USB HID 0x4B (IF 2, EP2)<br/>Module B: 0x01/0x04 Flash Commit,<br/>0x24 Vol, 0x25 LED, 0x26 Snap,<br/>0x29 Boot, 0x2A SleepTmo, 0x2D Src,<br/>0x30 L/R Fix, 0x39 Auto-Sleep"]
        GAIA["BLE / SPP GAIA (00001100)<br/>Module C: Guard v2 Allowlist<br/>F23 Src + F30 L/R + F5 EQ/PEQ<br/>+ F31 Unified Control (<=20B)"]
        OTA["OTA Engine (BLE FF15 / SPP / Exp HID 0x3A)<br/>Module D: iCache-Locked Reboot Fix<br/>(250ms WDT + Guard unlock_code_fota)"]
    end

    subgraph Core["Shared v2 State & Flash-Safe Persistence"]
        RAM["v2_cfg_ram @ RAM 0x0002BBE0 (32B RWX)<br/>Copied & zero-init at boot by 0x1003115E<br/>16B config mirror + 16B volatile flags"]
        NV["NVRAM Page 0 @ 0xC0..0xCF (16B atomic)<br/>Single cm_read/cm_write/cm_sync record<br/>Zero collision w/ stock keys"]
        FWF["HID 0x23 Flash-Wear Guard @ 0x1001E1F0<br/>Volatile RAM DSP (0x100215C0) on 0x23/0x09/0x0F<br/>cm_sync ONLY on explicit HID 0x01 / 0x04"]
    end

    subgraph HW["Verified MM3A Hardware Actuators"]
        SVOL["Soft Vol Ramp 0x14300<br/>bsp_set_volume 0x10021020 (0..16)<br/>+ UAC Mute 0x1000C014"]
        ACM["Dual ACM8625S @ I2C 0x58 / 0x5C<br/>acm_i2s_reinit 0x1001D6DA<br/>(MODE==7) ^ LR_REV safe mixer swap"]
        SLP["1s Tick Gate @ RAM 0x0002BB90<br/>Hooks 0x0038DE + 0x01E92C<br/>Dynamic enable + custom timeout"]
        LED["WS2812B Filter @ 0x100285B8<br/>0..255 brightness + custom 24b RGB<br/>-> led_rgb_commit 0x100284C0"]
    end

    UAC --> SVOL
    HID --> RAM
    GAIA --> RAM
    HID --> FWF
    RAM <--> NV
    RAM --> SVOL
    RAM --> ACM
    RAM --> SLP
    RAM --> LED
```

### Summary of Core Architectural Decisions

| Area                               | v2 Engineering Choice                                                                          | Rationale (Directly Verified in `1.2.5/XCOD.bin`)                                                                                                                                                                                                                |
| ---------------------------------- | ---------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Runtime RAM Mirror & Tick Gate** | `XCOD+0x0AF90..0x0AFFF` → **`RAM 0x0002BB90..0x0002BBFF`** (112 B)                             | `0x1003115E` executes `memcpy(0x24000, 0x10003400, 0x7C00)` at boot. `0x0AF88..0x0AFFF` (120 B after `0x1000AF86: ret`) is 100% zero, unreferenced RWX SRAM — solving the `±1 MiB` RAM→XIP jump barrier from `0x0038DE` (`RAM 0x244DE`) with zero BSS collision! |
| **OTA Fix Placement**              | `XCOD+0x01BA08..0x01BBFF` (504 B)                                                              | `lock_code_fota` (`0x10035A86`) locks `[0x1001B200, 0x1001BC00)` into iCache. Placing Module D inside `0x01BA08..0x01BBFF` guarantees it stays pinned in iCache while NOR Flash is overwritten.                                                                  |
| **NVRAM Persistence**              | Single 16-byte atomic record at **Page 0 `0xC0..0xCF`**                                        | Exhaustive scan of all `cm_*` callers proves `0xB4..0xE1` on Page 0 is completely unused; Page 0 is already cached in RAM `0x405BC` at boot, avoiding extra page-swap erases.                                                                                    |
| **Flash Wear Protection**          | Gate `msg 0x794` (`0x1001E1F0`) via `v2_flash_commit_req`                                      | Stock `HID 0x23` (`PRE_GAIN`) triggers `cm_sync()` on every step while `0x01`/`0x04` are no-ops. Gating `0x1001E1F0` restores true volatile RAM behavior and makes `0x01`/`0x04` real Flash commits.                                                             |
| **OS Native Volume**               | Restore UAC1 Feature Unit `ID=2` (`0x1000EC9C`) via **13-byte in-place patch** in `0x1000C526` | **Zero code cave needed** (`10` in-place instructions across `0x1000C58A..0x1000C62A`), already Unicorn-verified end-to-end in Report 09 Check 5 (203 B descriptor, all 17 steps `0..16` + mute/unmute, `cm_sync = 0`).                                          |

---

## 1. Zero-Collision Flash Cave & Hook Allocation Map

### 1.1 `XCOD.bin` Memory Layout & Relocation Boundaries **[Observed]**

| `XCOD` File Offset |      Size | Runtime Address                  | Relocation / Execution Rules                                                                                                                                                                                                                                                                |
| ------------------ | --------: | -------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `0x00000..0x013FF` |     5 KiB | Boot / vectors                   | Do not allocate caves here.                                                                                                                                                                                                                                                                 |
| `0x01400..0x033FF` |     8 KiB | `RAM 0x00016000..0x00017FFF`     | Copied by `0x10031144` (`memcpy(0x16000, 0x10001400, 0x2000)`). Do not allocate caves here.                                                                                                                                                                                                 |
| `0x03400..0x0AFFF` |    31 KiB | **`RAM 0x00024000..0x0002BBFF`** | Copied by `0x1003115E` (`memcpy(0x24000, 0x10003400, 0x7C00)`). **RWX SRAM** (contains both `.com_text` code like `0x0038DE`→`0x244DE` and writable globals like `0x24FF0` User EQ). Only the verified post-`ret` zero tail `0x0AF90..0x0AFFF` (`RAM 0x2BB90..0x2BBFF`) is allocated by v2. |
| `0x0B000..0x8E9FF` | 526.5 KiB | **`XIP 0x1000B000..0x1008E9FF`** | Executes in-place from SPI Flash. All RV32 `jal`/`j` (`±1 MiB` = `±0x100000`) can reach ANY address in XIP from ANY XIP hook site. **73 untouched zero caves (≥ 64 B) = 16,316 B available.**                                                                                               |
| `0x8EA00..0x97DFF` |    37 KiB | `XIP 0x1008EA00..0x10097DFF`     | `.rodata` (ACM8625S tables, strings, float constants). Do not allocate caves here.                                                                                                                                                                                                          |

> **Critical Relocation Warning (`0x00000..0x0AFFF`)**: Zero runs inside `0x03400..0x0AF87` (e.g., `0x043EE..0x04598` = `RAM 0x24FEE..0x25198`, `0x04906..0x04CD7` = `RAM 0x25506..0x258D7`) are **active zero-initialized RAM buffers** (`0x24FF0` User EQ, `0x25508` SPP GAIA queue) — **NEVER** use them as code caves. By contrast, `0x0AF88..0x0AFFF` (`120 B`) immediately follows the final `ret` (`0x1000AF86: 8082`) before the 4 KiB `.text` boundary at `0x0B000` and has **zero references** anywhere in `1.2.5/XCOD.asm`.

### 1.2 Master Cave Allocation Table (All `mm3a-switch` + v2 Regions) **[Observed]**

Every cave below was verified programmatically in `1.2.5/XCOD.bin`: `100%` `0x00` bytes, 4-byte start & end alignment, `≥ 4 B` zero guard before start, and **0 pairwise overlaps** across all 15 regions.

| ID     | Owner / Module                      | `XCOD` Range (Inclusive) | Runtime VA Range         |      Size | Zero & Align4                                          | Placement & Purpose                                                                                                                                                                                                                                                                                                                               |
| ------ | ----------------------------------- | ------------------------ | ------------------------ | --------: | ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **R0** | **v2 (Mod B — RAM Code)**           | `0x00AF90..0x00AFDF`     | `0x0002BB90..0x0002BBDF` |  **80 B** | Verified (`00`×80, 4 B guard after `0x0AF86: ret`)     | **RAM-relocated `sleep_tick_gate`** + custom digital/analog timeout loaders (reachable via single 4 B `j` from `RAM 0x244DE`/`0x24514`/`0x24586`).                                                                                                                                                                                                |
| **R1** | **v2 (Shared RAM Mirror)**          | `0x00AFE0..0x00AFFF`     | `0x0002BBE0..0x0002BBFF` |  **32 B** | Verified (`00`×32, 16 B aligned)                       | **RWX SRAM `v2_cfg_ram`**: 16 B persistent NVRAM mirror (`0x2BBE0..0x2BBEF`) + 16 B volatile runtime flags (`0x2BBF0..0x2BBFF`), pre-zeroed by `0x1003115E` at boot.                                                                                                                                                                              |
| **C1** | **v2 (Mod B Core HID)**             | `0x00BE2C..0x00BFFF`     | `0x1000BE2C..0x1000BFFF` | **468 B** | Verified (`00`×468, raw `0x0BE28..0x0C000`)            | **100% available for Module B** (Module A uses **0 cave bytes** via 13 B in-place patch!): `v2_hid_hi_dispatch` (`0x39`/`0x3A`, `~64 B` @ `0x0BE70`), `v2_hid_low_dispatch` (`0x01`/`0x04`, `~48 B` @ `0x0BEB0`), HID `0x24`/`0x25`/`0x26`/`0x29`/`0x2A`/`0x2E` handlers (`~292 B` @ `0x0BEE0..0x0BFFF`), plus `64 B` spare (`0x0BE2C..0x0BE6B`). |
| **C2** | **v2 (Mod B Boot/LED/NV)**          | `0x019A14..0x019BFF`     | `0x10019A14..0x10019BFF` | **492 B** | Verified (`00`×492, raw `0x19A0E..0x19C00`)            | `v2_msg794_guard` (`~44 B` @ `0x19A14`), `v2_bt_disc_timeout` (`~24 B` @ `0x19A44`), `v2_cfg_boot_load` (`~112 B` @ `0x19A60`), `v2_boot_src_override` (`~48 B` @ `0x19AD0`), `v2_led_filter_commit` (`~88 B` @ `0x19B00`), `v2_cfg_save_sync` + CRC8 (`~128 B` @ `0x19B58`).                                                                     |
| **C7** | **v2-exp (USB HID OTA)**            | `0x01B038..0x01B1FF`     | `0x1001B038..0x1001B1FF` | **456 B** | Verified (`00`×456, raw `0x1B032..0x1B200`)            | **`v2-exp` only**: HID `0x4B/0x3A` chunked 512 B `.fot` staging & `fot_init`/`fot_write` bridge (allocated only in `v2-exp` builds).                                                                                                                                                                                                              |
| **C3** | **v2 (Mod D — OTA Fix)**            | `0x01BA08..0x01BBFF`     | `0x1001BA08..0x1001BBFF` | **504 B** | Verified (`00`×504, raw `0x1BA02..0x1BC00`)            | **iCache-LOCKED during OTA (`[0x1001B200, 0x1001BC00)`!)**: `v2_ota_disc_guard` (`~48 B` @ `0x1BA08`) + spare iCache-locked OTA space (`456 B`).                                                                                                                                                                                                  |
| **M1** | **`mm3a-switch` (`lab/guard`)**     | `0x01C860..0x01C95B`     | `0x1001C860..0x1001C95B` | **252 B** | Occupied by `mm3a-switch`                              | `is_bt`, `source_packet` (`0x1C874`), `attr_guard` (`0x1C8C0`), `ota_guard` (`0x1C91C`), `queue_guard` (`0x1C930`), `classic_guard` (`0x1C94C`).                                                                                                                                                                                                  |
| **C4** | **v2 (Mod C — Guard v2)**           | `0x01C960..0x01C9FF`     | `0x1001C960..0x1001C9FF` | **160 B** | Verified (`00`×160, unused tail of `0x1C844..0x1CA00`) | `v2_bg_packet_allowlist` (hooked from `0x1C874`): permits F23 (`0x2E`), F30 (`0x3C`), F5 (`0x0A`), and F31 (`0x3E`) in background while enforcing USB privacy when enabled.                                                                                                                                                                       |
| **M2** | **`mm3a-switch` (`usb-private`)**   | `0x01CA60..0x01CB23`     | `0x1001CA60..0x1001CB23` | **196 B** | Occupied by `mm3a-switch`                              | `usb_source_handler` (`0x1CA60` for HID `0x2D`), `source_to_mode`, `usb_source_guard` (`0x1CAFA`).                                                                                                                                                                                                                                                |
| **C5** | **v2 (Mod B/C Shared)**             | `0x01CB28..0x01CBFF`     | `0x1001CB28..0x1001CBFF` | **216 B** | Verified (`00`×216, unused tail of `0x1CA4E..0x1CC00`) | Shared setters callable from BOTH HID & GAIA: `v2_set_lr_reverse` (`~52 B` @ `0x1CB28`, also hooked by GAIA F30 `0x27D42`), `v2_set_auto_sleep` (`~64 B`), `v2_fill_status_snapshot` (`~84 B`).                                                                                                                                                   |
| **M3** | **`mm3a-switch` (`usb-active`)**    | `0x01EE70..0x01EE7F`     | `0x1001EE70..0x1001EE7F` |  **16 B** | Occupied by `mm3a-switch`                              | `activate_if_still_waiting` (Mode `19 → 6` USB auto-activation).                                                                                                                                                                                                                                                                                  |
| **M4** | **`mm3a-switch` (`lab/gaia`)**      | `0x01EE80..0x01EFEB`     | `0x1001EE80..0x1001EFEB` | **364 B** | Occupied by `mm3a-switch`                              | `audio_feature` (GAIA F23 `0x2E`), `spp_guard` (`0x1EFA4`), `source_modes`.                                                                                                                                                                                                                                                                       |
| **M5** | **`mm3a-switch` (`lab/keepalive`)** | `0x0242E0..0x0243A5`     | `0x100242E0..0x100243A5` | **198 B** | Occupied by `mm3a-switch`                              | `is_background` (`0x242E0`, dynamically configurable in v2), `ka_mode` (`0x242F2`), `ka_exit` (`0x2431E`), `ka_tick` (`0x24350`).                                                                                                                                                                                                                 |
| **C8** | **v2 Reserve / `v2-exp` DSP**       | `0x04271C..0x0428FF`     | `0x1004271C..0x100428FF` | **484 B** | Verified (`00`×484, raw `0x42718..0x42900`)            | Reserved for `v2-exp` fast 34 B ACM8625S Page 4 hot-mixer swap, L/R balance trim, or HiFi4 soundbar effect bridges.                                                                                                                                                                                                                               |
| **C6** | **v2 (Mod C — GAIA F31)**           | `0x065BF8..0x065DFF`     | `0x10065BF8..0x10065DFF` | **520 B** | Verified (`00`×520, raw `0x65BF2..0x65E00`)            | **Feature `31` (`0x3E`/`0x3F`) unified BLE/SPP handler** (sleep, master vol/mute, LED bri/RGB, 16 B compact snapshot, boot source, prompt tone mute) + `v2_gaia_dispatch_mux`.                                                                                                                                                                    |

**Total Flash Budget**: `mm3a-switch` occupies `1,026 B` across 5 caves; v2 allocates `3,452 B` across 10 clean caves (`~1,620 B` used by `v2-full` — Module A uses `0` cave bytes — leaving `> 1,830 B` headroom inside allocated caves plus `> 12.8 KiB` untouched across 65 other XIP caves).

### 1.3 Master Hook Allocation Table (All 21 `mm3a-switch` Edits + All v2 Hooks) **[Observed]**

Every stock byte sequence below was directly read from `1.2.5/XCOD.bin` and verified against `1.2.5/XCOD.elf`. Every `j`/`jal` delta satisfies RV32 `[-0x100000, +0xFFFFE]` (`±1 MiB`).

|     # | `XCOD` Offset                      | Runtime VA               |         Len | Stock `1.2.5` Raw Bytes & Instruction                                                          | Relation to `mm3a-switch`          | v2 Replacement & Target                                                                                                                                                               | RV32 Jump Delta           |
| ----: | ---------------------------------- | ------------------------ | ----------: | ---------------------------------------------------------------------------------------------- | ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------- |
|     1 | `0x0038DE`                         | `0x000244DE` _(RAM)_     |           4 | `63 13 f7 04` (`bne a4, a5, +0x46`)                                                            | **Supersedes `no-idle` #13**       | `j 0x0002BB90` (`sleep_tick_gate` in RAM Cave R0)                                                                                                                                     | `+0x76B2` (`+30,386 B`)   |
|     2 | `0x003914`                         | `0x00024514` _(RAM)_     |           4 | `93 05 30 47` (`li a1, 0x473`)                                                                 | **New (Mod B)**                    | `jal t0, 0x0002BBBA` (load dynamic digital timeout into `a1`, default `0x473`)                                                                                                        | `+0x76A6` (`+30,374 B`)   |
|     3 | `0x003986`                         | `0x00024586` _(RAM)_     |           4 | `93 06 30 47` (`li a3, 0x473`)                                                                 | **New (Mod B)**                    | `jal t0, 0x0002BBCA` (load dynamic analog timeout into `a3`, default `0x473`)                                                                                                         | `+0x7644` (`+30,276 B`)   |
|     4 | `0x00C076`                         | `0x1000C076`             |           4 | `63 61 f7 02` (`bltu a4, a5, 0x1000c098`)                                                      | **New (Mod B)**                    | `j 0x1000BE70` (`v2_hid_hi_dispatch`: `0x39 AUTO_SLEEP`, `v2-exp` `0x3A`)                                                                                                             | `-0x0206` (`-518 B`)      |
|     5 | `0x00C094`                         | `0x1000C094`             |           4 | `63 8c e7 10` (`beq a5, a4, 0x1000c1ac`)                                                       | **New (Mod B)**                    | `j 0x1000BEB0` (`v2_hid_low_dispatch`: `0x09` pass-through + `0x01`/`0x04` Flash commit)                                                                                              | `-0x01E4` (`-484 B`)      |
|     6 | `0x00C0C4`                         | `0x1000C0C4`             |           4 | `98 c0 00 10` (JT `0x24` → `stock_return`)                                                     | **New (Mod B)**                    | `.word 0x1000BEE0` (`v2_hid_24_master_vol`)                                                                                                                                           | _(data ptr)_              |
|     7 | `0x00C0C8`                         | `0x1000C0C8`             |           4 | `98 c0 00 10` (JT `0x25` → `stock_return`)                                                     | **New (Mod B)**                    | `.word 0x1000BF28` (`v2_hid_25_led_ctrl`)                                                                                                                                             | _(data ptr)_              |
|     8 | `0x00C0CC`                         | `0x1000C0CC`             |           4 | `98 c0 00 10` (JT `0x26` → `stock_return`)                                                     | **New (Mod B)**                    | `.word 0x1000BF68` (`v2_hid_26_status_snap`)                                                                                                                                          | _(data ptr)_              |
|     9 | `0x00C0D8`                         | `0x1000C0D8`             |           4 | `98 c0 00 10` (JT `0x29` → `stock_return`)                                                     | **New (Mod B)**                    | `.word 0x1000BF88` (`v2_hid_29_boot_cfg`)                                                                                                                                             | _(data ptr)_              |
|    10 | `0x00C0DC`                         | `0x1000C0DC`             |           4 | `98 c0 00 10` (JT `0x2A` → `stock_return`)                                                     | **New (Mod B)**                    | `.word 0x1000BFB8` (`v2_hid_2a_sleep_tmo`)                                                                                                                                            | _(data ptr)_              |
|    11 | `0x00C0E8`                         | `0x1000C0E8`             |           4 | `98 c0 00 10` (JT `0x2D` → `stock_return`)                                                     | **Preserved (`usb-private` #18)**  | `.word 0x1001CA60` (`usb_source_handler`)                                                                                                                                             | _(data ptr)_              |
|    12 | `0x00C0EC`                         | `0x1000C0EC`             |           4 | `46 c4 00 10` (JT `0x2E` → `0x1000C446`)                                                       | **New (Mod B)**                    | `.word 0x1000BFDC` (`v2_hid_2e_off_timer_fix`, fixes `-1` GET bug)                                                                                                                    | _(data ptr)_              |
|    13 | `0x00C0F4`                         | `0x1000C0F4`             |           4 | `fc c1 00 10` (JT `0x30` → `0x1000C1FC`)                                                       | **New (Mod B)**                    | `.word 0x1001CB5C` (`v2_hid_30_lr_fix`: `LEN=1` + `0x1001D6DA` + NVRAM)                                                                                                               | _(data ptr)_              |
| 14–15 | `0x00C58A..0x00C62A` _(10 instrs)_ | `0x1000C58A..0x1000C62A` | 13 _(diff)_ | In-place UAC speaker terminal copy (`0x0C798`, `0x15` B) — see exact 10-row byte table in §3.1 | **New (Mod A — Unicorn-verified)** | **13-byte in-place patch (0 cave bytes!)** switching to `0x1000EC9C` (`0x1F` B, `IT1→FU2→OT3`), shifting AS Speaker offsets `+0x0A`, `wTotalLength` `0xC1→0xCB`, AC Hdr `0x1E→0x28`   | _(in-place, 0 jump)_      |
|    16 | `0x01B6B6`                         | `0x1001B6B6`             |           6 | `85 65 93 85 85 bb` (`lui a1, 1; addi a1, -0x448`)                                             | **New (Mod D)**                    | `01 00 93 05 a0 0f` (`c.nop; addi a1, zero, 250` — `3000 ms → 250 ms`)                                                                                                                | _(in-place imm)_          |
|    17 | `0x01B702`                         | `0x1001B702`             |           4 | `ef 60 c0 2c` (`jal 0x100219ce`)                                                               | **New (Mod D)**                    | `jal 0x1001BA08` (`v2_ota_disc_guard` inside iCache-locked C3!)                                                                                                                       | `+0x0306` (`+774 B`)      |
|    18 | `0x01C874`                         | `0x1001C874`             |           4 | `00 00 00 00` _(inside `guard.S` `source_packet`)_                                             | **Extends `usb-private` #19**      | `j 0x1001C960` (`v2_bg_packet_allowlist` in C4; checks USB privacy + F23/F30/F5/F31)                                                                                                  | `+0x00EC` (`+236 B`)      |
|    19 | `0x01DDDC`                         | `0x1001DDDC`             |           4 | `ef 30 10 4f` (`jal 0x10021acc`)                                                               | **Preserved (`keepalive` #2)**     | `jal 0x10024350` (`ka_tick`)                                                                                                                                                          | `+0x6574` (`+25,972 B`)   |
|    20 | `0x01E1F0`                         | `0x1001E1F0`             |           4 | `ef 80 60 7a` (`jal 0x10026996`)                                                               | **New (Mod B — Flash Wear)**       | `j 0x10019A14` (`v2_msg794_guard`: skip Flash writes unless `v2_flash_commit_req`)                                                                                                    | `-0x47DC` (`-18,396 B`)   |
|    21 | `0x01E4EA`                         | `0x1001E4EA`             |           4 | `83 47 09 4c` (`lbu a5, 0x4c0(s2)`)                                                            | **Preserved (`keepalive` #3)**     | `j 0x100242F2` (`ka_mode`)                                                                                                                                                            | `+0x5E08` (`+24,072 B`)   |
|    22 | `0x01E92C`                         | `0x1001E92C`             |           4 | `13 07 40 0b` (`addi a4, zero, 0xb4`)                                                          | **Supersedes `no-idle` #14**       | `jal ra, 0x10019A44` (`v2_bt_disc_timeout`: returns `180` if sleep en, else `-1`)                                                                                                     | `-0x4EE8` (`-20,200 B`)   |
|    23 | `0x01EC58`                         | `0x1001EC58`             |           4 | `ef 30 a0 36` (`jal 0x10021fc2`)                                                               | **Preserved (`keepalive` #4)**     | `j 0x1002431E` (`ka_exit`)                                                                                                                                                            | `+0x56C6` (`+22,214 B`)   |
|    24 | `0x01EE3C`                         | `0x1001EE3C`             |           2 | `09 e9` (`c.bnez a0, +0x12`)                                                                   | **Preserved (`usb-active` #16)**   | `15 e9` (`c.bnez a0, +0x34` → `0x1001EE70` Mode `19 → 6`)                                                                                                                             | `+0x0034` (`+52 B`)       |
|    25 | `0x01EE8E`                         | `0x1001EE8E`             |           4 | `6f 90 60 32` _(in `audio.S`: `j dispatch_resume`)_                                            | **Extends `lab/gaia` #5**          | `j 0x10065BF8` (`v2_gaia_f31_mux`: checks `0x3E` F31 before `dispatch_resume`)                                                                                                        | `+0x46D6A` (`+290,154 B`) |
|    26 | `0x0216B6`                         | `0x100216B6`             |           4 | `e7 02 42 08` (`jalr t0, 0x84(tp)`)                                                            | **Preserved (`guard` #6)**         | `j 0x1001C91C` (`ota_guard`)                                                                                                                                                          | `-0x4D9A` (`-19,866 B`)   |
|    27 | `0x02186A`                         | `0x1002186A`             |           4 | `23 84 c6 42` (`sb a2, 0x428(a3)`)                                                             | **Preserved (`guard` #7)**         | `j 0x1001C930` (`queue_guard`)                                                                                                                                                        | `-0x4F3A` (`-20,282 B`)   |
|    28 | `0x022648`                         | `0x10022648`             |           4 | `e7 02 a2 07` (`jalr t0, 0x7a(tp)`)                                                            | **Preserved (`guard` #8)**         | `j 0x1001C94C` (`classic_guard`)                                                                                                                                                      | `-0x5CFC` (`-23,804 B`)   |
|    29 | `0x0242E0`                         | `0x100242E0`             |          18 | _(in `keepalive.S` `is_background`)_                                                           | **Extends `usb-private` #21**      | Checks `v2_cfg_ram.flags.usb_keepalive_en`: `{7,8,9}` default, `{6,7,8,9,19}` when bit enabled!                                                                                       | _(in-place 18 B)_         |
|    30 | `0x024C6E`                         | `0x10024C6E`             |           2 | `98 d3` (`c.sw a4, 0x20(a5)`)                                                                  | **Restored stock in `v2-full`**    | Left stock (`98 d3`); `v2_cfg_boot_load` (#31) dynamically sets `OFF_DEFAULT` to `-1` or `9000` before `0x10024E40`! _(Kept `01 00` NOP only in `v2-lite` if dynamic sleep omitted.)_ | _(N/A)_                   |
|    31 | `0x024E34`                         | `0x10024E34`             |           4 | `ef f0 df cf` (`jal 0x10024b30`)                                                               | **New (Mod B — Boot)**             | `jal 0x10019A60` (`v2_cfg_boot_load`: calls `0x10024b30`, loads NVRAM `0xC0..0xCF`, restores `lr_rev`, `auto_sleep`, `prompt_mute`)                                                   | `-0xB3D4` (`-46,036 B`)   |
|    32 | `0x024EDC`                         | `0x10024EDC`             |           4 | `83 c7 b4 06` (`lbu a5, 0x6b(s1)`)                                                             | **New (Mod B — Boot Src)**         | `jal ra, 0x10019AD0` (`v2_boot_src_override`: returns `boot_default_source` if `< 5`, else stock `0x6b(s1)`)                                                                          | `-0xB40C` (`-46,092 B`)   |
|    33 | `0x027D42`                         | `0x10027D42`             |           4 | `ef 50 9f 99` (`jal 0x1001d6da`)                                                               | **New (Mod C — GAIA L/R)**         | `jal 0x1001CB28` (`v2_set_lr_reverse_from_gaia`: persists `0x4E551` to v2 NVRAM + calls `0x1001D6DA`)                                                                                 | `-0xB21A` (`-45,594 B`)   |
|    34 | `0x0281B0`                         | `0x100281B0`             |           4 | `93 f7 e7 0f` (`andi a5, a5, 0xfe`)                                                            | **Preserved (`lab/gaia` #10)**     | `j 0x1001EE80` (`audio_feature` → chains to F31 via #25)                                                                                                                              | `-0x9330` (`-37,680 B`)   |
|    35 | `0x028290`                         | `0x10028290`             |           4 | `ef f0 7f ee` (`jal 0x10028176`)                                                               | **Preserved (`lab/gaia` #11)**     | `jal 0x1001EFA4` (`spp_guard`, extended to validate `0x2E` & `0x3E`)                                                                                                                  | `-0x92EC` (`-37,612 B`)   |
|    36 | `0x0285B8`                         | `0x100285B8`             |           4 | `ef f0 9f f0` (`jal 0x100284c0`)                                                               | **New (Mod B — LED)**              | `jal 0x10019B00` (`v2_led_filter_commit`: custom RGB + `0..255` brightness scale → `0x100284C0`)                                                                                      | `-0xEAB8` (`-60,088 B`)   |
|    37 | `0x0590BC`                         | `0x100590BC`             |           4 | `e7 02 a2 02` (`jalr t0, 0x2a(tp)`)                                                            | **Preserved (`guard` #12)**        | `j 0x1001C8C0` (`attr_guard` → uses `v2_bg_packet_allowlist` via #18)                                                                                                                 | `-0x3C7FC` (`-247,804 B`) |

---

## 2. NVRAM (`cm_*`) Persistent Key Allocation, RAM Mirror & `HID 0x23` Flash-Wear Fix

### 2.1 Exhaustive Page 0 NVRAM Occupancy Audit (`0x00..0xF9`, 250 Bytes) **[Observed]**

Bluetrum's Config Manager (`0x10024852`: `cm_init(pages=10, flash_base=0x1FB000, size=0x5000)`) enforces `page < 10` and `off + len <= 250 (0xFA)` inside `cm_page_check` (`0x100306E8` — violation triggers WDT panic!). Scanning every caller of `cm_read` (`0x10030868`), `cm_write` (`0x100308CA`), `cm_read8` (`0x100308AE`), `cm_write8` (`0x1003092A`), and wrappers `0x1002476C`/`0x10024770` across `1.2.5/XCOD.asm` yields the complete Page 0 byte map:

| Page 0 Offset Range                                              | Status        | Stock Usage (Verified Callers)                                                                                                                                                                                   |
| ---------------------------------------------------------------- | ------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `0x00..0x06`, `0x0B..0x0E`                                       | **Occupied**  | `0x00..0x03`/`0x0D..0x0E` media (`0x10024792`), `0x04` master vol `0x4E4F1`, `0x05` HFP vol `0x4E4F3`, `0x06` lang `0x4E4F6`, `0x0B` (`0x100248EE`/`0x10035DFE`), `0x0C` last `SOURCE` `0x4E557` (`0x10024AE6`). |
| `0x50..0x56`                                                     | **Occupied**  | `0x50` BT link valid flag + `0x51..0x56` 6 B peer MAC (`0x10022348..0x100223BE`).                                                                                                                                |
| `0xA2..0xB3`                                                     | **Occupied**  | FOT OTA resume state: `0xA2..0xA5` offset (4 B), `0xA6..0xA7` param (2 B), `0xA8..0xAF` token/meta (8 B), `0xB0..0xB3` sys (4 B).                                                                                |
| **`0xB4..0xE1` (`46 B`)**                                        | **100% FREE** | **Zero callers anywhere in `XCOD`. Allocated **`0xC0..0xCF` (16 B)** for `v2_cfg_t`!**                                                                                                                           |
| `0xE2..0xE5`, `0xE8`, `0xEA..0xED`, `0xEF`, `0xF3`, `0xF5..0xF8` | **Occupied**  | `0xE2..0xE5` sys (4 B), `0xE8` sys (1 B), `0xEA` `SYS+0x51`, `0xEB..0xED`/`0xEF` prompt tone (`SYS+0x60/62/64/77`), `0xF3` `EQ_ACTIVE` (`0x4E4F4`), `0xF5..0xF8` `SYS+0x4C/4E/4F/50` (incl. LDAC).               |
| **`0xE9`, `0xEE`, `0xF0..0xF2`, `0xF4`, `0xF9`**                 | **100% FREE** | Verified free scalar bytes (kept unused as reserve; Report 06's `0xF0..0xF2` remain free if any single-byte compatibility key is ever needed).                                                                   |

_(Other occupied pages: Page 1 `0x100..0x1F9` Classic BT PDL, Page 3 `0x300..0x3F9` BLE bonds/CCCD, Page 8 `0x800..0x83B` 60 B User PEQ `0x24FF0`. Pages 2, 4, 5, 6, 7, 9 are unused. Storing `v2_cfg_t` on **Page 0** avoids cross-page cache evictions and uses a single atomic `cm_read(0x2BBE0, 0xC0, 16)` / `cm_write(0x2BBE0, 0xC0, 16)` transaction.)_

### 2.2 Versioned Persistent Config Struct (`v2_cfg_t`) & RWX RAM Mirror (`0x0002BBE0`) **[Design]**

#### Persistent 16-Byte Record: NVRAM Page 0 `0xC0..0xCF` ↔ RAM `0x0002BBE0..0x0002BBEF`

|  Offset | RAM Addr  | Type     | Field                 | Default (Fresh/Invalid)             | Semantics                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| ------: | --------- | -------- | --------------------- | ----------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `+0x00` | `0x2BBE0` | `u16 LE` | `magic`               | `0x3256` (`"V2"`)                   | Identifies valid v2 record (distinguishes erased `0xFF`/`0x00` flash).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `+0x02` | `0x2BBE2` | `u8`     | `schema_ver`          | `0x01`                              | Struct schema version (bump if fields expand into `0xD0..0xDF`).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `+0x03` | `0x2BBE3` | `u8`     | `flags`               | `0x00` _(or profile default)_       | Bitfield:<br>• `bit 0 (0x01)`: `lr_reverse` (`0`=normal, `1`=swapped; mirrors `0x4E551`)<br>• `bit 1 (0x02)`: `auto_sleep_enabled` (`0`=disabled, `1`=enabled; default `0` for desktop!)<br>• `bit 2 (0x04)`: `led_custom_rgb_en` (`0`=stock per-input colors, `1`=use `custom_rgb[3]`)<br>• `bit 3 (0x08)`: `prompt_tone_muted` (`0`=normal, `1`=force `SYS+0x60=1` at boot)<br>• `bit 4 (0x10)`: `boot_source_override` (`0`=stock last-used `0x0C`, `1`=force `boot_default_source`)<br>• `bit 5 (0x20)`: `usb_keepalive_en` (`0`=private USB BT teardown, `1`=retain BLE in USB modes `6/19`)<br>• `bits 6..7`: reserved (`0`) |
| `+0x04` | `0x2BBE4` | `u16 LE` | `sleep_timeout_sec`   | `0` (`0` = stock `1,139 s`)         | Custom no-signal standby threshold in seconds (`0` → `0x473` = 19 min; `60..65534` → exact seconds).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `+0x06` | `0x2BBE6` | `u8`     | `led_brightness`      | `0xFF` (`255` = 100% stock `1.2.5`) | Global WS2812B scale factor (`0` = true LED-off across ALL 5 inputs + BT breathing; `1..255` linear scale).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `+0x07` | `0x2BBE7` | `u8[3]`  | `custom_rgb[3]`       | `{10, 10, 10}`                      | `[0]=R, [1]=G, [2]=B` (`0..255`, applied when `flags.led_custom_rgb_en == 1` before `led_brightness` scaling).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `+0x0A` | `0x2BBEA` | `u8`     | `boot_default_source` | `0xFF` (last-used)                  | Forced boot source when `flags.boot_source_override == 1`: `0`=BT, `1`=USB, `2`=AUX, `3`=Optical, `4`=Coax.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `+0x0B` | `0x2BBEB` | `u8[4]`  | `reserved[4]`         | `0x00` × 4                          | Zero-padded for future v2.x fields (e.g., L/R balance trim).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `+0x0F` | `0x2BBEF` | `u8`     | `crc8`                | CRC-8/SMBUS (`poly 0x07`)           | Checksum over bytes `+0x00..+0x0E`. On boot mismatch (`magic != 0x3256` or `schema_ver != 1` or `crc8` fail), populates defaults in RAM **without** writing Flash until first user SET!                                                                                                                                                                                                                                                                                                                                                                                                                                            |

#### Volatile Runtime Control Block: RAM `0x0002BBF0..0x0002BBFF` (16 B, Auto-Zeroed on Boot)

|        Offset | RAM Addr           | Type     | Field                  | Purpose                                                                                                          |
| ------------: | ------------------ | -------- | ---------------------- | ---------------------------------------------------------------------------------------------------------------- |
|       `+0x10` | `0x2BBF0`          | `u8`     | `v2_flash_commit_req`  | `0` = volatile `msg 0x794` (skip `cm_write`/`cm_sync`); `1` = explicit `HID 0x01`/`0x04` Flash commit requested! |
|       `+0x11` | `0x2BBF1`          | `u8`     | `v2_uac_muted`         | Cached mute state mirror (`*(u8*)0x6200C` / `SYS+0x81` `0x4E56D`) for unified snapshot & HID `0x24`/GAIA F31.    |
|       `+0x12` | `0x2BBF2`          | `u8`     | `v2_patch_major_minor` | Constant `0x20` (`v2.0`) written at boot for Status Snapshot identification.                                     |
|       `+0x13` | `0x2BBF3`          | `u8`     | `v2_profile_id`        | Build profile ID (`1`=`v2-lite`, `2`=`v2-full`, `3`=`v2-exp`).                                                   |
|       `+0x14` | `0x2BBF4`          | `u8`     | `v2_ota_usb_active`    | `v2-exp` USB HID `0x3A` OTA session flag (`0`=idle, `1`=active).                                                 |
| `+0x15..0x1F` | `0x2BBF5..0x2BBFF` | `u8[11]` | `scratch`              | Reserved volatile scratch (e.g., `v2-exp` HID `0x3A` chunk counter/offset).                                      |

### 2.3 Exact `HID 0x23` (`PRE_GAIN`) Flash-Wear Fix & Real `0x01`/`0x04` Flash Commit **[Observed + Design]**

#### Root Cause Verified in Stock `1.2.5/XCOD.elf` & Unicorn (Report 09 Check 3)

- `HID 0x23` WRITE (`0x1000C382..0x1000C38A`) converts Q8.8 (`raw / 256.0f * 60.0f` using `XCOD+0x97AE0..0x97AEF`) into Bluetrum's empirically proven **`1/60 dB`** big-endian `int16` unit at `0x24FF2..0x24FF3` (confirming Reports 04/05 and resolving Report 06's `1/10 dB` prose slip; exact `mm3a-ctl` read-back canonicalization reproduced in Unicorn: `-11238 → -2633 → -11234`), then jumps to `0x1000C11A` (`li a0, 0x794; jalr -0x74c(tp)`).
- `HID 0x0F` WRITE (`0x1000C116..0x1000C11E`) stores `EQ_ACTIVE` to `0x4E4F4` and posts `0x794`.
- `HID 0x09` WRITE band 7 (`0x1001FF5A..0x1001FF62`) posts `0x794`.
- Stock `msg 0x794` handler at `0x1001E1E2..0x1001E204` unconditionally calls `cm_write` + `cm_sync()` on **both** Page 8 (`0x800`) and Page 0 (`0xF3`):

  ```asm
  1001e1e2: lui a0, 0x25; li a2, 0x3c; li a1, 0; addi a0, a0, -0x10  ; a0 = 0x24FF0
  1001e1f0: jal 0x10026996   ; cm_write(0x24FF0, 0x800, 0x3C) + cm_sync()  <-- FLASH WRITE!
  1001e1f4: lbu a0, 0x8(s1)  ; a0 = EQ_ACTIVE (0x4E4F4, s1 = 0x4E4EC)
  1001e1f8: jal 0x100215c0   ; apply HiFi4 DSP EQ/PRE_GAIN (RAM-ONLY!)
  1001e1fc: lbu a0, 0x8(s1)
  1001e200: jal 0x100249a4   ; cm_write(0x4E4F4, 0xF3, 1) + cm_sync()      <-- FLASH WRITE!
  1001e204: j   0x1001df5c
  ```
- **Empirical Unicorn Flash-Write Proof (`reports/09-offline-unicorn-verification.md` Check 3)**:
  - Initial changed `HID 0x23` write (`-2633`): `cm_save_page` (`0x1003061E`) invoked **`×2`** (keys `0x800` + `0xF3`).
  - Identical repeat write (`-2633`): `cm_write`'s `memcmp` at `0x10030902` deduplicates it → `cm_save_page` **`×0`**.
  - Every subsequent changed `PRE_GAIN` tick (`-2771`, same `EQ_ACTIVE`): key `0x800` differs → `cm_save_page` **`×1` immediate SPI NOR Flash commit per volume step!**
- Meanwhile, `HID 0x01` (`EQ_SAVE_FLASH`) and `HID 0x04` (`OFFSET_SAVE_FLASH`) both fall through `0x1000C094` to `0x1000C098` (`stock_return` no-op)! Thus, macOS volume tools (`MM3AControl`, `mm3a-ctl`) dragging `HID 0x23` cause **hundreds of unnecessary SPI NOR Flash page writes per day**.

#### Exact Two-Hook Fix (Zero Flash Wear on Volatile Writes + Real `0x01`/`0x04` Commit)

1. **Hook 1 — `msg 0x794` Flash-Write Gate (`0x1001E1F0`, 4 B)**:
   - Displaced instruction: `ef 80 60 7a` (`jal 0x10026996`).
   - Replaced with: `j 0x10019A14` (`v2_msg794_guard` in Cave C2, delta `-0x47DC`).
   - Register state on entry: `a0 = 0x24FF0`, `a1 = 0`, `a2 = 0x3C`, `s1 = 0x4E4EC` (`SYS`).

   ```asm
   v2_msg794_guard:                      # @ 0x10019A14 (~44 B)
       lui  a5, 0x2c
       lbu  a4, -0x410(a5)               # a4 = *(u8*)0x0002BBF0 (v2_flash_commit_req)
       beqz a4, .ram_only_apply          # volatile 0x23/0x09/0x0F -> ZERO Flash wear!
       sb   zero, -0x410(a5)             # clear one-shot commit request
       jal  ra, 0x10026996               # cm_write(0x24FF0, 0x800, 0x3C) + cm_sync()
       lbu  a0, 0x8(s1)
       jal  ra, 0x100215c0               # apply DSP
       lbu  a0, 0x8(s1)
       jal  ra, 0x100249a4               # cm_write(0x4E4F4, 0xF3, 1) + cm_sync()
       j    0x1001df5c
   .ram_only_apply:
       lbu  a0, 0x8(s1)                  # a0 = EQ_ACTIVE (0x4E4F4)
       jal  ra, 0x100215c0               # immediate HiFi4 DSP update, 0 Flash writes!
       j    0x1001df5c
   ```
2. **Hook 2 — Wire Explicit `HID 0x01` (`EQ_SAVE_FLASH`) & `HID 0x04` (`OFFSET_SAVE_FLASH`) (`0x1000C094`, 4 B)**:
   - Displaced instruction: `63 8c e7 10` (`beq a5, a4, 0x1000c1ac`, where `a5 = cmd`, `a4 = 9`).
   - Replaced with: `j 0x1000BEB0` (`v2_hid_low_dispatch` in Cave C1, delta `-0x01E4`).

   ```asm
   v2_hid_low_dispatch:                  # @ 0x1000BEB0 (~44 B)
       beq  a5, a4, 0x1000c1ac           # displaced: cmd == 0x09 (PEQ_BAND)
       li   a4, 0x1
       beq  a5, a4, .check_write_commit  # cmd == 0x01 (EQ_SAVE_FLASH)
       li   a4, 0x4
       bne  a5, a4, 0x1000c098           # else stock_return
   .check_write_commit:
       lbu  a4, 0x1(s0)                  # op
       li   a3, 0x1
       bne  a4, a3, 0x1000c098           # require op == 0x01 (WRITE)
       lui  a5, 0x2c
       sb   a3, -0x410(a5)               # v2_flash_commit_req = 1 (0x0002BBF0)
       j    0x1000c11a                   # post msg 0x794 -> triggers real Flash commit!
   ```
3. **Behavioral Interactions Verified**:
   - **BLE GAIA Feature 5 (`0x0A03` / `0x0A06`)** at `0x10027F38` / `0x1002800A` calls `0x100249A4` / `0x10026996` directly (not via `msg 0x794`), so explicit mobile-app saves continue persisting normally.
   - **Official Hub / `moondrop-mm3a-tuner` / `MM3AControl` compatibility**: Hub sends `0x09`/`0x23`/`0x0F` during live preview, then sends `0x01`/`0x04` only when the user clicks Save. `MM3AControl` sends `0x23` for volume keys (now truly 0 Flash wear!) and `0x04` only on its explicit "Save to Flash" button. `mm3a-ctl` never sends `0x01`/`0x04` (now truly 0 Flash wear!).
   - **Important DSP Note**: Verified at `0x100215D2..0x100215DF`: `0x100215C0` invokes `0x10026746` (`PRE_GAIN`) **only when `EQ_ACTIVE == 0x3F`** (Custom PEQ). For volume control that works across ALL EQ presets (`0..5` and `0x3F`) with zero Flash wear, clients should prefer **Module A (UAC1 Master Volume)** or **HID `0x24` / GAIA F31 Master Volume (`0x10021020`)**.

---

## 3. Module-by-Module Exact Firmware Patch Specifications

### 3.1 Module A — Native macOS / Windows / Linux UAC1 Hardware Volume + Mute

#### Root Cause & Verified Stock Readiness **[Observed]**

- `ude_get_cfg_descriptor` (`0x1000C526`, sole caller `0x10022DAA`) builds the 193-byte (`0xC1`) Configuration Descriptor for `cfg = 0x06` (UAC Speaker + HID) using the stripped 21-byte terminal chain at `0x1000C798` (`IT ID=1 → OT ID=3, bSourceID=1`, omitting Feature Unit `ID=2`).
- The exact 31-byte (`0x1F`) SDK terminal chain **containing Feature Unit `ID=2`** sits verbatim at **`XCOD+0x0EC9C`**:

  ```hex
  0c 24 02 01 01 01 00 02 03 00 00 00   # Input Terminal ID=1 (USB Streaming, 2ch L+R)
  0a 24 06 02 01 01 03 00 00 00         # Feature Unit ID=2, Source=1, Master=0x03 (Mute+Vol)
  09 24 03 03 01 03 00 02 00            # Output Terminal ID=3 (Speaker), bSourceID=2
  ```
- **All EP0 UAC1 Feature Unit `ID=2` handlers are already compiled & live in stock `1.2.5`**:
  - `GET_CUR` Mute (`0x1000DA08 → 0x1000CDEC`): returns `*(u8*)0x6200C`.
  - `GET_CUR` / `GET_MIN` / `GET_MAX` / `GET_RES` Volume (`0x1000DA68 → 0x1000CDFA`): returns `*(i16*)0x6200A` or `0x1000D29C` (`MIN = 0xD300 = -45.00 dB`, `MAX = 0x0000 = 0.00 dB`, `RES = 0x0001 = 1/256 dB`).
  - `SET_CUR` Mute (`0x1000DCE4 → 0x1000CE28 → 0x1000C014`): updates `*(u8*)0x6200C`, calls `0x100246E0` (sets `SYS+0x89 |= 2`, `SYS+0x81 = 1`, mutes via `0x000E08B8` & `0x1002DACE(0)`) or `0x10024716` (unmutes via `0x000E07D6` & `0x1002DACE(SYS+0x11)`).
  - `SET_CUR` Volume (`0x1000DCE4 → 0x1000CE36 → 0x1000C028 → 0x10021020`): maps Q8.8 dB through the 17-entry table `XCOD+0x0D270` (`-45.00 dB`..`-0.59 dB`, `0.00 dB` at idx 17) into `step ∈ 0..16`, calls `bsp_set_volume(step)` (`0x10021020` → `RAM 0x24648` smooth Q15 ramp `0x14300` + updates `*(u8*)0x4E4F1` + lazy NVRAM dirty bit `SYS+0x89 |= 8`, **zero immediate Flash sync!**).

#### Exact 13-Byte In-Place RV32IMC Patch — Zero Code Cave Needed (Unicorn-Verified in Report 09 Check 5)

Every single operand required to switch `ude_get_cfg_descriptor` (`0x1000C526`) from the stripped 21-byte speaker chain (`0x1000C798`) to the stock 31-byte SDK chain (`0x1000EC9C`) fits **100% in-place with identical RV32IMC instruction widths** (`10` instructions across `0x1000C58A..0x1000C62A`, **`13` modified bytes total** — `12` bytes for `cfg=0x06` Speaker+HID plus `1` byte at `0x1000C58A` for `cfg=0x0E` Speaker+Mic completeness). **Zero cave bytes, zero extra stack/register impact, and zero ROM-thunk changes:**

| XIP Address  | `XCOD` Offset | Stock Bytes   | Patched Bytes | Diff | Stock Disassembly     | Patched Disassembly   | Purpose                                             |
| ------------ | ------------: | ------------- | ------------- | ---: | --------------------- | --------------------- | --------------------------------------------------- |
| `0x1000C58A` |    `+0x0C58A` | `93 07 30 03` | `93 07 d0 03` |  1 B | `addi a5, zero, 0x33` | `addi a5, zero, 0x3d` | AC `wTotalLength` `+10 B` if Spk+Mic both enabled   |
| `0x1000C59E` |    `+0x0C59E` | `b7 c5 00 10` | `b7 f5 00 10` |  1 B | `lui a1, 0x1000c`     | `lui a1, 0x1000f`     | High 20 bits of `0x1000EC9C` (`0x1000F000 - 0x364`) |
| `0x1000C5A2` |    `+0x0C5A2` | `55 46`       | `7d 46`       |  1 B | `c.li a2, 0x15`       | `c.li a2, 0x1f`       | Copy 31 B (`IT 1 + FU 2 + OT 3`) instead of 21 B    |
| `0x1000C5A4` |    `+0x0C5A4` | `93 85 85 79` | `93 85 c5 c9` |  2 B | `addi a1, a1, 0x798`  | `addi a1, a1, -0x364` | Low 12 bits → `a1 = 0x1000EC9C`                     |
| `0x1000C5BA` |    `+0x0C5BA` | `13 05 54 01` | `13 05 f4 01` |  1 B | `addi a0, s0, 0x15`   | `addi a0, s0, 0x1f`   | Shift AS Speaker destination `+10 B` (`s0 + 0x1F`)  |
| `0x1000C5C4` |    `+0x0C5C4` | `a3 0b 24 01` | `a3 00 24 03` |  2 B | `sb s2, 0x17(s0)`     | `sb s2, 0x21(s0)`     | Patch AS Alt 0 `bInterfaceNumber = 1` (`+10 B`)     |
| `0x1000C5C8` |    `+0x0C5C8` | `23 00 24 03` | `23 05 24 03` |  1 B | `sb s2, 0x20(s0)`     | `sb s2, 0x2a(s0)`     | Patch AS Alt 1 `bInterfaceNumber = 1` (`+10 B`)     |
| `0x1000C5CC` |    `+0x0C5CC` | `23 0a 24 05` | `23 0f 24 05` |  1 B | `sb s2, 0x54(s0)`     | `sb s2, 0x5e(s0)`     | Patch AS Alt 2 `bInterfaceNumber = 1` (`+10 B`)     |
| `0x1000C5D4` |    `+0x0C5D4` | `13 04 64 08` | `13 04 04 09` |  2 B | `addi s0, s0, 0x86`   | `addi s0, s0, 0x90`   | Advance cursor by `31 + 113 = 144 (0x90)` bytes     |
| `0x1000C62A` |    `+0x0C62A` | `d5 47`       | `fd 47`       |  1 B | `c.li a5, 0x15`       | `c.li a5, 0x1f`       | AC Header `wTotalLength`: `0x1E (30) → 0x28 (40)`   |

#### Descriptor Math & Cross-OS Compatibility Verification (Empirical Unicorn Proof)

- **Total Config Descriptor Length (`wTotalLength`)**: `9` (Config) + `18` (AC IF + AC Hdr) + `31` (IT1+FU2+OT3) + `113` (AS Alt0/1/2) + `32` (HID IF+Desc+EP2) = **`203` B (`0x00CB`)** (well inside `0x400`-byte descriptor buffer `0x68400`). Clean `.fot` repack verified (SHA-256 `ab6b138db2787ad5...`).
- **Interface & Endpoint Stability**: `bNumInterfaces = 3` (`0`=AC, `1`=AS, `2`=HID), endpoints `0x03` / `0x82` / `0x02`, `VID:PID = 0x35D8:0x012E`, and the 95-byte HID Report Descriptor are **100% unchanged**. Existing HID tools (`MM3AControl`, `mm3a-ctl`, `moondrop-mm3a-tuner`, MOONDROP Hub) continue working without modification.
- **OS & Quirks Checklist**:
  1. **macOS (`AppleUSBAudioEngine`)**: Sees Feature Unit `ID=2` (`bmaControls(0) = 0x03` Master Mute + Volume), unlocks native `F10`/`F11`/`F12` volume HUD & Sound Settings slider with **zero apps and zero Accessibility permission**; 16-step `0..16` aligns 1:1 with macOS's 16-tick volume HUD.
  2. **Windows (`usbaudio.sys`) & Linux (`snd-usb-audio`)**: Standard UAC 1.0 Feature Unit `ID=2` with `MIN = -45.00 dB`, `MAX = 0.00 dB`, `RES = 1/256 dB`. Note Windows/macOS cache USB audio topology until USB replug or reboot.
  3. **Mode-6 Exit Volume Restore [Observed]**: On leaving USB Mode `6` (`0x1001FD06`), stock firmware restores pre-USB `SYS+0x05` saved in `0x400D6`, preventing high USB host volume from blasting Bluetooth on switch.
  4. **Exact Monotonic 17-Step Table Mapping (`0x1000CE82` Verified in Unicorn!)**: Report 09 Check 5 proved Bluetrum custom instruction `0xFFE7168B` at `0x1000CE82` is **post-decrement `lh a3, (a4), -2`**, monotonically mapping all **17/17 steps `0..16`** across `XCOD+0x0D270` (`-11520` → `step 0` / `0x0000`, ..., `-150` and `0` → `step 16` / `0x65AB`), cleanly rejecting out-of-range `+256 (+1.00 dB)`, and invoking `cm_write` without **`cm_sync`** (`cm_sync = 0`)!
  5. **Hardware Smoke-Test Item [Unknown]**: Verify `0x1000C014` (`0x100246E0`/`0x10024716`) mute/unmute cleanly mutes I2S output to `ACM8625S` without popping or leaving `SYS+0x81` out of sync.

#### Unicorn Test Criteria (Module A — ALREADY PASSING in `tools/mm3a_unicorn_verify.py` Check 5)

1. Call `0x1000C526` with `cfg = 6` (`0x10089B0E → 6`); assert returned `wTotalLength == 203 (0x00CB)`, `bNumInterfaces == 3`, AC Header `wTotalLength == 0x0028`, FU `ID=2` at `buf[0x27..0x30] == 0a 24 06 02 01 01 03 00 00 00`, OT `ID=3` `bSourceID == 2`, AS Speaker Alt 0/1/2 `bInterfaceNumber == 1` at `buf[0x3C], buf[0x45], buf[0x79]`, and HID `bInterfaceNumber == 2` at `buf[0xAD]`. (**PASS**)
2. Call `0x1000CE36` across all 17 thresholds in `XCOD+0x0D270` (`-11520`..`-150`) + `0` + out-of-range `+256`; assert `*(u8*)0x4E4F1` monotonically equals `0..16` (Q15 `0x0000..0x65AB`), `+256` rejected, and `cm_sync` (`0x100307B8`) call count == **`0`**. (**PASS**)
3. Call `0x1000CE28(1)` and `0x1000CE28(0)`; assert `*(u8*)0x6200C` toggles `1 → 0`, `GET_CUR` Mute matches, and `0x100246E0`/`0x10024716` are called cleanly. (**PASS**)

---

### 3.2 Module B — Full-Feature USB HID `0x4B` Extensions, Dynamic Auto-Sleep & WS2812B LED Control

#### Complete Module B Wire Protocol Contract (Report ID `0x4B`, 64 B Replies)

All new & fixed GET replies strictly set **`reply[3] = LEN`** (matching MOONDROP Hub `Gu()` and `mm3a-ctl` strict parsers). All writes use `OP = 0x01`, reads `OP = 0x80`.

| HID `CMD` | Name                       | Access | Request Payload (`in[3]=LEN`, `in[4+]`)                                                      | Response (`sp[0..N]`, 64 B padded)                | Persistence & Effect                                                                                                                                                                                          |
| --------: | -------------------------- | ------ | -------------------------------------------------------------------------------------------- | ------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
|    `0x01` | `EQ_SAVE_FLASH`            | W      | `LEN=0`                                                                                      | _(none)_                                          | Sets `v2_flash_commit_req=1` → posts `0x794` → **real `cm_write` + `cm_sync` for `0x24FF0` (`0x800`) + `EQ_ACTIVE` (`0xF3`)**.                                                                                |
|    `0x04` | `OFFSET_SAVE_FLASH`        | W      | `LEN=0`                                                                                      | _(none)_                                          | Same as `0x01`: real Flash commit for `PRE_GAIN` & EQ (`MM3AControl` / Hub compliant).                                                                                                                        |
|    `0x23` | `PRE_GAIN` _(fixed)_       | R/W    | Stock Q8.8 `i16 LE` (`LEN=2`)                                                                | `4B 80 23 02 <lo> <hi>`                           | **Volatile RAM DSP only** (`0x100215C0`), **0 SPI Flash writes** until `0x01`/`0x04`!                                                                                                                         |
|    `0x24` | `MASTER_VOL`               | R/W    | R: `LEN=0`; W: `[vol(0..16), mute(0\|1\|0xFF=keep)]` (`LEN=1` or `2`)                        | `4B 80 24 03 <vol> <mute> <vol_max=16>`           | Calls `0x10021020(vol)` (smooth ramp `0x14300`, global across all 5 inputs, lazy NVRAM `0x04`, **0 immediate Flash sync**); if `LEN>=2 && mute<=1`, calls `0x1000C014(mute)`.                                 |
|    `0x25` | `LED_CTRL`                 | R/W    | R: `LEN=0`; W: `[mode(0=stock\|1=custom), bri(0..255), R, G, B, persist(0\|1)]` (`LEN=2..6`) | `4B 80 25 05 <mode> <bri> <R> <G> <B>`            | `bri=0` = true LED-off across all 5 inputs + BT breathing; `mode=1` = custom 24-bit RGB. Immediate update via `0x10028560()`; persists to NVRAM `0xC0..0xCF` when `persist==1` (or `LEN<=5` default persist). |
|    `0x26` | `STATUS_SNAPSHOT`          | R      | `LEN=0`                                                                                      | `4B 80 26 18 <24 B struct>` (see below)           | Single atomic 64 B read returning complete device + v2 state (eliminates 10+ round-trip polling races!).                                                                                                      |
|    `0x29` | `BOOT_CONFIG`              | R/W    | R: `LEN=0`; W: `[boot_src(0..4\|0xFF), flags_mask, flags_val]` (`LEN=1..3`)                  | `4B 80 29 03 <boot_src> <v2_flags> <prompt_mute>` | Sets forced boot source (`0..4` or `0xFF`=last-used), `usb_keepalive_en` (`bit 5`), and `prompt_tone_muted` (`bit 3`), persisted to NVRAM `0xC0..0xCF`.                                                       |
|    `0x2A` | `SLEEP_TIMEOUT`            | R/W    | R: `LEN=0`; W: `[timeout_sec_lo, timeout_sec_hi]` (`LEN=2`, `0`=stock 1139 s, `60..65534` s) | `4B 80 2A 03 <en> <tmo_lo> <tmo_hi>`              | Configures custom no-signal standby threshold in seconds + persists to NVRAM `0xC0..0xCF`.                                                                                                                    |
|    `0x2D` | `INPUT_SOURCE`             | R/W    | `mm3a-switch` contract (`LEN=0` R / `LEN=1`, `0..4` W)                                       | `4B 80 2D 00 <src>`                               | 100% preserved `mm3a-switch` `usb-private` handler (`0x1001CA60`).                                                                                                                                            |
|    `0x2E` | `OFF_TIMER` _(fixed)_      | R/W    | Stock `[en, mins(1..254)]` (`LEN=2`)                                                         | `4B 80 2E 02 <en> <mins>`                         | Fixes stock GET bug (`0x1000C4B8`): when `OFF_TIMER == 0xFFFFFFFF`, returns `en=0, mins=0` (and sets `LEN=2`)!                                                                                                |
|    `0x30` | `LR_REVERSE` _(fixed)_     | R/W    | R: `LEN=0`; W: `[rev(0\|1)]` (`LEN=1`)                                                       | **`4B 80 30 01 <0\|1>`**                          | Fixes BOTH stock bugs: sets `LEN=1` (passes Hub `Gu()` & `MM3AControl`!), validates `<=1`, persists to NVRAM `0xC0..0xCF`, and immediately calls `0x1001D6DA()` to swap `ACM8625S` (`0x58`/`0x5C`)!           |
|    `0x39` | `AUTO_SLEEP` _(new)_       | R/W    | R: `LEN=0`; W: `[en(0\|1)]` (`LEN=1`)                                                        | **`4B 80 39 01 <0\|1>`**                          | Matches official MOONDROP Hub `Gu(e,t,57)` contract! Persists to NVRAM `0xC0..0xCF` & updates `OFF_DEFAULT`/`OFF_TIMER`/silence counters immediately without reboot!                                          |
|    `0x3A` | `USB_HID_OTA` _(`v2-exp`)_ | R/W    | Chunked `.fot` control/data frames (see §3.4)                                                | `4B 80 3A <len> ...`                              | Only present in `v2-exp` builds; rejected (`stock_return`) in `v2-lite` and `v2-full`.                                                                                                                        |

#### `HID 0x26` (`STATUS_SNAPSHOT`, 24-Byte Payload at `sp[4..27]`)

| Byte Offset (in `sp`) | Field              | Width | Source Address / Encoding                                                                              |
| --------------------: | ------------------ | ----: | ------------------------------------------------------------------------------------------------------ |
|                   `4` | `v2_magic_ver`     |   1 B | `0x20` (`v2.0`)                                                                                        |
|                   `5` | `profile_id`       |   1 B | `1`=`v2-lite`, `2`=`v2-full`, `3`=`v2-exp`                                                             |
|                   `6` | `source`           |   1 B | `*(u8*)0x4E557` (`0`=BT, `1`=USB, `2`=AUX, `3`=Opt, `4`=Coax)                                          |
|                   `7` | `mode`             |   1 B | `*(u8*)0x4E4C0` (`4, 6, 7, 8, 9, 19`)                                                                  |
|                   `8` | `master_vol`       |   1 B | `*(u8*)0x4E4F1` (`0..16`)                                                                              |
|                   `9` | `muted`            |   1 B | `(*(u8*)0x4E56D \| *(u8*)0x6200C) ? 1 : 0`                                                             |
|                  `10` | `eq_active`        |   1 B | `*(u8*)0x4E4F4` (`0..5`, `0x3F`)                                                                       |
|              `11..12` | `pre_gain_60th`    |   2 B | Raw BE `i16` from `0x24FF2..0x24FF3` (`1/60 dB` units; host divides by `60.0`)                         |
|                  `13` | `lr_reverse`       |   1 B | `*(u8*)0x4E551` (`0`/`1`)                                                                              |
|                  `14` | `v2_flags`         |   1 B | `v2_cfg_ram.flags` (`0x2BBE3`: `lr_rev`, `auto_sleep`, `led_rgb`, `prompt_mute`, `boot_ovr`, `usb_ka`) |
|              `15..16` | `sleep_tmo_sec`    |   2 B | `v2_cfg_ram.sleep_timeout_sec` (`u16 LE`, `0`=1139 s)                                                  |
|                  `17` | `led_brightness`   |   1 B | `v2_cfg_ram.led_brightness` (`0..255`)                                                                 |
|              `18..20` | `custom_rgb[3]`    |   3 B | `v2_cfg_ram.custom_rgb` (`R, G, B`)                                                                    |
|                  `21` | `sample_rate_cls`  |   1 B | `*(u8*)0x4E53E` (`0x0A`=96 kHz, else 48 kHz)                                                           |
|                  `22` | `ldac_hires`       |   1 B | `*(u8*)0x4E53B` (`SYS+0x4F`)                                                                           |
|                  `23` | `prompt_mute`      |   1 B | `*(u8*)0x4E54C` (`SYS+0x60`)                                                                           |
|                  `24` | `boot_default_src` |   1 B | `v2_cfg_ram.boot_default_source` (`0..4` or `0xFF`)                                                    |
|                  `25` | `led_state`        |   1 B | `*(u8*)0x4E547` (`SYS+0x5B`, `0..6`)                                                                   |
|                  `26` | `awake_flag`       |   1 B | `*(u8*)0x4E55A` (`SYS+0x6E`, `1`=awake, `0`=standby)                                                   |
|                  `27` | `active_boot_slot` |   1 B | `*(u8*)0x14490` (`0` or `1` — diagnostics for OTA dual-slot verification!)                             |

#### Detailed Hook Specifications for Module B

1. **Dynamic Auto-Sleep RAM Gate (`0x0038DE` → `RAM 0x0002BB90`, plus `0x003914` / `0x003986`)**:
   - **Why RAM Cave R0 (`0x00AF90..0x00AFDF` = `RAM 0x0002BB90..0x0002BBDF`) is mandatory**: `0x0038DE` executes in relocated SRAM at `0x000244DE`. A 4-byte RV32 `j` cannot reach XIP `0x100xxxxx` (`> +256 MiB`). Jumping `+0x76B2` to `RAM 0x0002BB90` stays 100% inside SRAM, runs at zero-wait-state ISR speed, and preserves `s0 = 0x4E4EC`, `a4 = SYS+0x6E`, `a5 = 1`.
   - **Hook B1a (`0x0038DE`, 4 B)**: Displaced `63 13 f7 04` (`bne a4, a5, 0x24524`) → `j 0x0002BB90` (`sleep_tick_gate`).
   - **Hook B1b (`0x003914`, 4 B)**: Displaced `93 05 30 47` (`li a1, 0x473`) → `jal t0, 0x0002BBBA` (returns dynamic digital timeout in `a1`, using `t0` link register so `ra` is untouched!).
   - **Hook B1c (`0x003986`, 4 B)**: Displaced `93 06 30 47` (`li a3, 0x473`) → `jal t0, 0x0002BBCA` (returns dynamic analog timeout in `a3`).

   ```asm
   # Located at XCOD+0x0AF90 -> RAM 0x0002BB90 (68 B used of 80 B budget)
   sleep_tick_gate:                      # @ RAM 0x0002BB90
       bne  a4, a5, .skip_standby        # displaced: if SYS+0x6E != 1 -> return
       lui  t1, 0x2c
       lbu  t2, -0x41d(t1)               # t2 = *(u8*)0x0002BBE3 (v2_cfg_ram.flags)
       andi t2, t2, 0x02                 # bit 1 = auto_sleep_enabled
       beqz t2, .skip_standby            # disabled -> skip standby & LED blanking
       j    0x000244e2                   # enabled -> resume stock standby check
   .skip_standby:
       j    0x00024524                   # stock exit (j 0x10063cbe)

   # @ RAM 0x0002BBBA (16 B): load dynamic threshold into a1 (digital path)
   load_tmo_a1:
       lui  a1, 0x2c
       lhu  a1, -0x41c(a1)               # *(u16*)0x0002BBE4 (sleep_timeout_sec)
       bnez a1, 1f
       li   a1, 0x473                    # 0 -> stock 1,139 s
   1:  jr   t0

   # @ RAM 0x0002BBCA (16 B): load dynamic threshold into a3 (analog/BT/USB path)
   load_tmo_a3:
       lui  a3, 0x2c
       lhu  a3, -0x41c(a3)
       bnez a3, 1f
       li   a3, 0x473
   1:  jr   t0
   ```

   - **Hook B2 — BT Disconnect 180 s Auto-Off (`0x1001E92C`, 4 B)**:
     - Displaced: `13 07 40 0b` (`addi a4, zero, 0xb4`). Replaced with `jal ra, 0x10019A44` (`v2_bt_disc_timeout` in Cave C2).
     - Logic (`20 B`): reads `v2_cfg_ram.flags & 0x02`; if `0`, sets `a4 = -1` (`0xFFFFFFFF`, NEVER); if `1`, sets `a4 = 180`; `ret`. (Note: `0x1001E92C` is inside a non-leaf function that already saved `ra` via ROM prologue.)

2. **Boot-Time NVRAM Restoration & Boot Source Override (`0x10024E34`, `0x10024EDC`)**:
   - **Hook B3 (`0x10024E34`, 4 B)** — executes **BEFORE** `0x10024E40` (`OFF_DEFAULT → OFF_TIMER`) and **BEFORE** `0x10024E82` (`acm_i2s_reinit`!):
     - Displaced: `ef f0 df cf` (`jal 0x10024b30`, prompt-tone NVRAM read). Replaced with `jal 0x10019A60` (`v2_cfg_boot_load` in Cave C2, `~112 B`).
     - Logic (uses `jalr t0, 0x84(tp)` / `jr 0xbe(tp)` ROM prologue/epilogue to preserve `ra` & `s0`; preserves `s1 = 0x4E4EC`):
       1. Calls displaced `0x10024B30()`.
       2. Initializes `v2_patch_major_minor = 0x20`, `v2_profile_id = PROFILE_ID`.
       3. Calls `cm_read(0x2BBE0, 0xC0, 16)` (`0x10030868`).
       4. Validates `magic == 0x3256`, `schema_ver == 1`, and `crc8(0x2BBE0, 15) == *(u8*)0x2BBEF`. If invalid (fresh flash), populates factory-safe defaults in RAM (`magic=0x3256, ver=1, flags=0x00, tmo=0, bri=0xFF, rgb={10,10,10}, boot_src=0xFF`).
       5. Applies `lr_reverse` (`flags & 1`) → `*(u8*)0x4E551` (`SYS+0x65`), so `0x10024E82` (`acm_i2s_reinit`) boots directly into the user's L/R orientation!
       6. Applies `auto_sleep_enabled` (`flags & 2`): if `0`, sets `*(u32*)(s1 + 0x20) = -1` (`OFF_DEFAULT = NEVER`); if `1`, leaves `9000 s` intact.
       7. If `flags & 0x08` (`prompt_tone_muted`), forces `*(u8*)(s1 + 0x60) = 1` (muted).
   - **Hook B4 (`0x10024EDC`, 4 B)** — Boot Default Source Override:
     - Displaced: `83 c7 b4 06` (`lbu a5, 0x6b(s1)` reading last-used `SOURCE` `0x4E557`). Replaced with `jal ra, 0x10019AD0` (`v2_boot_src_override`, `~36 B`, leaf helper using `a4/a5` only):
     - If `(v2_cfg_ram.flags & 0x10)` and `v2_cfg_ram.boot_default_source < 5`, returns `a5 = boot_default_source` (and writes `*(u8*)0x4E557 = a5`); else executes displaced `lbu a5, 0x6b(s1)` and `ret`.

3. **WS2812B LED Brightness & Custom 24-Bit RGB Hook (`0x100285B8`, 4 B)**:
   - Displaced: `ef f0 9f f0` (`jal 0x100284c0`, inside `0x10028560` right AFTER `SYS+0x5C` standby blanking zeroes `0x1434C/48/44`).
   - Replaced with: `jal 0x10019B00` (`v2_led_filter_commit` in Cave C2, `~88 B`, tail-calling `0x100284C0` with zero extra stack frame!).
   - Logic (clobbers only `a3, a4, a5, t0, t1`; `s0 = 0x4E4EC`):
     1. Read `bri = v2_cfg_ram.led_brightness`, `flags = v2_cfg_ram.flags`.
     2. If `(flags & 0x04)` (custom RGB) AND `*(u8*)(s0 + 0x5C) == 0` (not standby-blanked) AND `*(u8*)(s0 + 0x5B) != 0` (not off): load `custom_rgb[0..2]` into `(0x1434C, 0x14348, 0x14344)`.
     3. If `bri != 0xFF`: scale each channel `c ∈ {0x1434C, 0x14348, 0x14344}` via `c = (c * (bri + 1)) >> 8` (note: when `bri == 0`, `(c * 1) >> 8 == 0` for all `c ≤ 255` — **exact true LED-off with zero branching!** When `bri == 255`, bypassed cleanly for bit-exact `1.2.5` colors).
     4. `j 0x100284C0` (`led_rgb_commit`).

4. **HID `0x30` (`LR_REVERSE`) Fix & Shared Setter (`0x1000C0F4` → `0x1001CB5C`, calling `v2_set_lr_reverse` @ `0x1001CB28`)**:
   - **GET (`op == 0x80`)**: writes `sp[0..4] = {0x4B, 0x80, 0x30, 0x01, *(u8*)0x4E551}` (setting `sp[3] = 0x01` fixes Hub `Gu()` & `MM3AControl`!) and jumps to `0x1000C17E` (`stock_send`).
   - **SET (`op == 0x01`, `len >= 1`, `in[4] <= 1`)**: calls `v2_set_lr_reverse(in[4])` (`0x1001CB28`), which updates `*(u8*)0x4E551 = val`, updates `v2_cfg_ram.flags` bit 0, calls `v2_cfg_save_sync()`, and calls `0x1001D6DA()` (`acm_i2s_reinit` — guaranteed crossover-safe across all 5 inputs including AUX `(MODE==7)^LR_REV`!).
   - _(Optional `v2-exp` fast swap in Cave C8 `0x04271C`)_: Instead of `0x1001D6DA`'s ~300 ms full 1,845-pair table re-upload, a 60-byte routine calls `acm_mute()` (`0x1001D92C`), writes only the 17 `(reg, val)` pairs for Page `0x04` `0x20..0x2F` to `0x58` and `0x5C` using `(MODE == 7) ^ (LR_REV != 0)`, and calls `acm_unmute()` (`0x1001D964`) — cutting glitch time from ~300 ms to ~3 ms with identical crossover safety.

5. **HID `0x39` (`AUTO_SLEEP`) & Shared Setter (`0x1000C076` → `0x1000BE70`)**:
   - **GET (`op == 0x80`)**: writes `sp[0..4] = {0x4B, 0x80, 0x39, 0x01, (v2_cfg_ram.flags >> 1) & 1}` and jumps to `0x1000C17E`. Official MOONDROP Hub `Gu(e,t,57)` automatically unlocks its Auto-Sleep toggle!
   - **SET (`op == 0x01`, `len >= 1`, `in[4] <= 1`)**: calls `v2_set_auto_sleep(in[4])` (Cave C5):
     - Updates `v2_cfg_ram.flags` bit 1 and persists via `v2_cfg_save_sync()`.
     - **Immediate live effect (no reboot)**:
       - If `en == 0`: sets `OFF_DEFAULT` (`0x4E50C`) = `-1`, `OFF_TIMER` (`0x4E514`) = `-1`, clears digital counter `*(u16*)0x14244 = 0`, analog counter `*(u16*)0x4E55E = 0`, LED blank `*(u8*)0x4E548 = 0`.
       - If `en == 1`: sets `OFF_DEFAULT = 9000`, if `OFF_TIMER == -1` sets `OFF_TIMER = 9000`, clears `0x14244` & `0x4E55E` so countdown begins cleanly.

#### Unicorn Test Criteria (Module B)

1. **Flash-Wear Gate**: Send `HID 0x23` (`-10.0 dB`), `HID 0x0F` (`slot 2`), `HID 0x09` (band `7`) → execute `msg 0x794` (`0x1001E1E2`); assert `0x100215C0` runs, `0x24FF2..0x24FF3` updates, and `cm_sync` (`0x100307B8`) call count == **`0`**. Then send `HID 0x04` and `HID 0x01` → execute `0x794`; assert `cm_sync` call count == **`2`** (once per `0x26996` + `0x249A4` commit) and `v2_flash_commit_req` resets to `0`.
2. **HID `0x30` & `0x39` `Gu()` Compliance**: Send `4B 80 30 00` and `4B 80 39 00`; assert exact `reply[3] == 0x01` and `reply[4] <= 1`. Send `4B 01 30 01 01`; assert `0x4E551 == 1`, `0x1001D6DA` called, NVRAM `0xC0..0xCF` updated with valid CRC-8.
3. **RAM-Relocated Dynamic Standby (`0x0038DE` → `RAM 0x2BB90`)**: Map `XCOD[0x03400..0x0B000]` to `RAM 0x24000..0x2BC00`. With `auto_sleep_enabled = 0`, run `0x244A8` for `1,200` ticks → assert `0x14244 == 0`, `SYS+0x5C == 0`, `SYS+0x6E == 1`, GPIO `0x604` untouched. Toggle `4B 01 39 01 01` + `4B 01 2A 02 3C 00` (60 s) → run `61` ticks → assert LED blanks at tick `60` (`SYS+0x5C = 1`) and standby fires at tick `61` (`SYS+0x6E = 0`, `*(u32*)0x604 == 0x200`).
4. **LED Scaling (`0x100285B8`)**: With `bri = 0`, assert `(0x14354..0x14356) == {0,0,0}` for all `SYS+0x5B ∈ 1..6`. With `mode = 1, bri = 128, RGB = (200, 100, 50)`, assert GRB staging buffer `0x14354..0x14356 == {50, 100, 25}` (approx `>> 1`).
5. **HID `0x24`/`0x26`/`0x2E`**: Verify `0x24` writes `0x4E4F1` via `0x10021020` with 0 `cm_sync`; verify `0x2E` GET returns `4B 80 2E 02 00 00` when `OFF_TIMER == 0xFFFFFFFF`; verify `0x26` returns all 24 snapshot bytes accurately.

---

### 3.3 Module C — Unified BLE GAIA Control Plane (Compatible with `mm3a-switch` Guard & Keepalive)

#### Background Keepalive Policy (`0x100242E0` `is_background`, 18 B)

- **Default (`v2_cfg_ram.flags.usb_keepalive_en == 0`)**: Identical to `mm3a-switch` `usb-private` — BLE stays active in BT (`4`), AUX (`7`), Optical (`9`), Coax (`8`), and tears down BT cleanly in USB (`6`/`19`) so desktop USB stays private.
- **Optional All-5-Inputs Wireless Mode (`usb_keepalive_en == 1`, toggled via HID `0x29` or GAIA F31)**: `is_background` returns `t1 = 1` for `{6, 7, 8, 9, 19}`, allowing full phone/desktop BLE control even while on USB!
- Exact 18-byte `is_background` at `0x100242E0` (preserves `ka_mode` `0x242F2`, `ka_exit` `0x2431E`, `ka_tick` `0x24350` entry addresses verbatim — **zero changes to `keepalive.S` hooks!**):

  ```asm
  is_background:                        # @ 0x100242E0 (exact 18 B, clobbers a4, t1 only)
      addi a4, a5, -7                   # 4 B: AUX(7), Coax(8), Opt(9) -> 0..2
      sltiu t1, a4, 3                   # 4 B: t1 = 1 if mode in {7,8,9}
      bnez t1, 1f                       # 2 B (RVC): already background
      j    0x1001c9f0                   # 4 B: tail check usb_keepalive_en for {6,19} in C4!
  1:  ret                               # 2 B (RVC)
      c.nop                             # 2 B (pad to exact 18 B -> 0x242F2)
  ```

#### Background Guard v2 Allowlist (`0x1001C874` → `0x1001C960` in Cave C4, 160 B)

Hook `source_packet` inside `guard.S` at `0x1001C874` (`j 0x1001C960`, preserving `t3/t4`-only register discipline, `a4=buf`, `a5=len`, returning `t3=0` allow / `t3=1` deny via `jr t1`):

| Packet Type                                                                      | Background Policy (Non-BT Modes)                                          | Exact Wire Validation in `v2_bg_packet_allowlist`                                                                                                                                                            |
| -------------------------------------------------------------------------------- | ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Feature `23` (`0x2E`) — Source Switch**                                        | **ALLOW** _(denied in USB modes `6`/`19` unless `usb_keepalive_en == 1`)_ | `00 1D 2E 01` (`len=4`) or `00 1D 2E 02 <0..4>` (`len=5`). 100% compatible with `mm3a-switch`.                                                                                                               |
| **Feature `30` (`0x3C`) — L/R Swap**                                             | **ALLOW** _(all background inputs)_                                       | `00 1D 3C 01` (`len=4`) or `00 1D 3C 02 <0\|1>` (`len=5`). Stock `0x10027CAE` handles it; Hook #33 (`0x27D42`) also persists to NVRAM!                                                                       |
| **Feature `5` (`0x0A`) — EQ Preset & 8-Band PEQ**                                | **ALLOW** _(all background inputs)_                                       | `00 1D 0A <op>` with `op ∈ {0,1,2,4,5}` (`len=4`), `op == 3` (`len=5`, `preset ∈ {0..5, 0x3F}`), or `op == 6` (`len ∈ 15..20`, single-band `start == end <= 7` respecting 20 B BLE RX cap at `0x10021682`!). |
| **Feature `31` (`0x3E`) — Unified v2 Control**                                   | **ALLOW** _(all background inputs)_                                       | `00 1D 3E <op> [payload]` (`len ∈ 4..12`, `op ∈ 0x01..0x09`, bit 7 clear).                                                                                                                                   |
| **BLE `FF15` OTA (`0x100216B6`)**                                                | **STRICTLY BLOCKED**                                                      | `ota_guard` (`0x1001C91C`) untouched — OTA permitted **ONLY** in stable BT (`mode==4 && source==0`).                                                                                                         |
| **Feature `24` (`0x30`) — Power Off**                                            | **STRICTLY BLOCKED**                                                      | Rejected with `ATT_ERROR_INSUFFICIENT_AUTHORIZATION (0x08)` outside stable BT.                                                                                                                               |
| **Feature `16` (`0x20`) — LDAC BT Restart**                                      | **STRICTLY BLOCKED**                                                      | Rejected outside stable BT (prevents `0x1005E66C` BT stack reset during AUX/Opt/Coax).                                                                                                                       |
| **Classic Tunnel (`0x10022648`), CORE (`0x00`), Prepared Writes (`phase != 0`)** | **STRICTLY BLOCKED**                                                      | Preserves `classic_guard` (`0x1C94C`), `attr_guard` (`0x1C8C0`), and `queue_guard` (`0x1C930`) verbatim!                                                                                                     |

#### Unified Feature `31` (`0x3E` Command / `0x3F` Response) Wire Protocol (Cave C6 `0x065BF8..0x065DFF`, 520 B)

Entered by patching `audio.S`'s non-`0x2E` fallthrough `j dispatch_resume` (`0x1001EE8E`: `6f 90 60 32` → `j 0x10065BF8`, where `a5` is already restored to `pdu[2] & 0xFE` by `0x1001EE8A`). Every request and response fits strictly within **`≤ 20 bytes`** (respecting `0x10021682`'s hard `min(len, 0x14)` BLE RX queue cap AND default 23-byte ATT MTU = 20-byte ATT notification payload without requiring MTU exchange!).

|   `op` | Name             | Request PDU (`00 1D 3E <op> ...`)                              | Response PDU (`00 1D 3F <op> ...`)                                                                                                  | Max Wire Len | Shared Handler                            |
| -----: | ---------------- | -------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- | -----------: | ----------------------------------------- |
| `0x01` | `GET_AUTO_SLEEP` | `00 1D 3E 01` (4 B)                                            | `00 1D 3F 01 <en> <tmo_lo> <tmo_hi>` (7 B)                                                                                          |          7 B | Reads `v2_cfg_ram`                        |
| `0x02` | `SET_AUTO_SLEEP` | `00 1D 3E 02 <en> [<tmo_lo> <tmo_hi>]` (5 or 7 B)              | `00 1D 3F 02 <en> <tmo_lo> <tmo_hi>` (7 B)                                                                                          |          7 B | Calls `v2_set_auto_sleep` (C5)            |
| `0x03` | `GET_MASTER_VOL` | `00 1D 3E 03` (4 B)                                            | `00 1D 3F 03 <vol> <mute> <max=16>` (7 B)                                                                                           |          7 B | Reads `0x4E4F1` / `0x4E56D`               |
| `0x04` | `SET_MASTER_VOL` | `00 1D 3E 04 <vol> [<mute>]` (5 or 6 B)                        | `00 1D 3F 04 <vol> <mute>` (6 B)                                                                                                    |          6 B | Calls `0x10021020` + `0x1000C014`         |
| `0x05` | `GET_LED_CTRL`   | `00 1D 3E 05` (4 B)                                            | `00 1D 3F 05 <mode> <bri> <R> <G> <B>` (9 B)                                                                                        |          9 B | Reads `v2_cfg_ram`                        |
| `0x06` | `SET_LED_CTRL`   | `00 1D 3E 06 <mode> <bri> [<R> <G> <B> [<persist>]]` (6..10 B) | `00 1D 3F 06 <mode> <bri> <R> <G> <B>` (9 B)                                                                                        |         10 B | Updates `v2_cfg_ram` + `0x10028560()`     |
| `0x07` | `GET_SNAPSHOT`   | `00 1D 3E 07` (4 B)                                            | `00 1D 3F 07` + **16 B compact snapshot** (`[ver, prof, src, mode, vol, mute, eq, pg_hi, pg_lo, lr, flags, bri, R, G, B, sr_ldac]`) |     **20 B** | Calls `v2_fill_status_snapshot` (C5)      |
| `0x08` | `GET_BOOT_CFG`   | `00 1D 3E 08` (4 B)                                            | `00 1D 3F 08 <boot_src> <v2_flags> <prompt_mute>` (7 B)                                                                             |          7 B | Reads `v2_cfg_ram`                        |
| `0x09` | `SET_BOOT_CFG`   | `00 1D 3E 09 <boot_src> [<flags_mask> <flags_val>]` (5 or 7 B) | `00 1D 3F 09 <boot_src> <v2_flags> <prompt_mute>` (7 B)                                                                             |          7 B | Updates `v2_cfg_ram` + `v2_cfg_save_sync` |

- **SPP Framing Compatibility**: `spp_guard` (`0x1001EFA4`) is extended by 4 instructions to validate `0x3E` frames identically to `0x2E` (`FF <ver 3|4> 00 <len>`). Responses use the exact stock `stock_send` (`0x10027850`) 16+8 B stack buffer with `FF 04 00 <len> 00 1D 3F <op> ...` (automatically stripped to BLE `00 1D 3F ...` when `*(u8*)0x40428 == 1`).
- **Register & Stack Safety**: Entered inside `stock_dispatch` (`0x10028176`) with `s0 = PDU`, `s1 = len`, `s2 = transport (0=SPP, 1=BLE)`. Allocates a 32-byte local stack frame (`addi sp, sp, -32`), preserves all `s*` registers, balances `sp + 32`, and returns via `j 0x100281A0` (`stock_done`).

#### Unicorn Test Criteria (Module C)

1. **Background Guard Matrix** (in Mode `7` AUX, `source = 2`):
   - `00 1D 2E 01` (F23), `00 1D 3C 02 01` (F30 L/R), `00 1D 0A 03 02` (F5 EQ), `00 1D 3E 07` (F31 Snapshot) → ALL accepted (`attr_guard` allows; `queue_guard` allows; exact expected BLE TX reply via `0x100217AA`).
   - `FF15` write (`0x100216B6`), `00 1D 30 01 01` (F24 Power Off), `00 1D 20 04 01` (F16 LDAC), `00 1D 00 04` (CORE), `phase=1` prepared write → ALL rejected (`ATT 0x08` or consumed `0`).
2. **USB Privacy Toggle**: In Mode `6` USB with `usb_keepalive_en = 0`, `is_background(6)` returns `0` (native BT teardown) and `v2_bg_packet_allowlist` rejects queued F23/F31 packets. With `usb_keepalive_en = 1`, `is_background(6)` returns `1` and F23/F31 work over BLE in USB mode.
3. **20-Byte MTU Proof**: Assert `v2_gaia_f31` `op 0x07` emits exactly `20` bytes over BLE (`a1 = 24` to `stock_send` → `20` bytes after 4 B header strip to `0x100217AA`).

---

### 3.4 Module D — Safe OTA Reboot Fix & Wired USB Flashing Assessment

#### 1. Exact Firmware-Side Fix for the Post-OTA Solid Blue LED Hang **[Observed + Design]**

**Verified Root Cause (`1.2.5/XCOD.elf` `0x1001B648..0x1001B712`, `0x100219CE`, `0x10035A86..0x10035B00`)**:

1. `lock_code_fota` (`0x10035A86`) locks **`[0x1001B200, 0x1001BC00)`** into iCache before NOR Flash overwrite begins.
2. When final commit completes (`0x1001B648`), `NOR 0x2000..0xD1FFF` contains the **new** `XCOD` (with shifted addresses & new per-sector LFSR keys!), `*(u8*)0x14498 = 1` (`OTA_COMMITTED`), `fot_state[0x1F] |= 0x03` (`bit 1` = pending reboot), and `90 8B FF` is transmitted.
3. Stock `0x1001B6B6..0x1001B6D6` then waits **3,000 ms (`0xBB8`)** before writing `WDTCON = 0x0A000110` (hardware reset).
4. If the host disconnects BLE during those 3 seconds, `0x10021A80` sets `fot_state[0x1F] |= 0x20`. On the next tick, `0x1001B702` calls **`0x100219CE`** (OUTSIDE the iCache-locked window!) → **`0x10035ACA` (`unlock_code_fota`)**, unlocking iCache and fetching mismatched encrypted instructions from overwritten Flash — deadlocking the CPU with the WS2812B LED frozen on solid blue (`SYS+0x5B = 6`) before WDT fires!

**Exact Two-Part Firmware Fix (100% Inside the iCache-Locked `[0x1001B200, 0x1001BC00)` Window!)**:

1. **Hook D1 — Shorten Post-`90 8B FF` WDT Reboot Delay (`0x1001B6B6..0x1001B6BB`, 6 B in-place)**:
   - Displaced: `85 65 93 85 85 bb` (`c.lui a1, 0x1; addi a1, a1, -0x448` → `a1 = 3000 ms`).
   - Replaced with: **`01 00 93 05 a0 0f`** (`c.nop; addi a1, zero, 0xfa` → **`a1 = 250 ms`**).
   - _Safety rationale_: 250 ms spans 8–16 typical BLE connection intervals (15–30 ms), giving the LL stack ample time to transmit & ACK the `90 8B FF` ATT notification while collapsing the host-disconnect hazard window by **12×**.
2. **Hook D2 — iCache-Locked `unlock_code_fota` Guard (`0x1001B702`, 4 B → Cave C3 `0x1001BA08`)**:
   - Displaced: `ef 60 c0 2c` (`jal 0x100219ce`).
   - Replaced with: `jal 0x1001BA08` (`v2_ota_disc_guard`, **located at `0x1001BA08` — INSIDE `[0x1001B200, 0x1001BC00)` so it is ALREADY locked in iCache by stock `0x10035A86`!**).
   - Register state at `0x1001B702`: `s0 = 0x40170` (`fot_state`).

   ```asm
   # Located at XCOD+0x01BA08 (INSIDE iCache-locked [0x1001B200, 0x1001BC00)!)
   v2_ota_disc_guard:                    # @ 0x1001BA08 (40 B)
       lbu  a5, 0x1f(s0)                 # fot_state+0x1F
       andi a5, a5, 0x02                 # bit 1 = reboot pending after 90 8B FF
       bnez a5, .force_clean_wdt_reset
       lui  a4, 0x14
       lbu  a5, 0x498(a4)                # *(u8*)0x14498 (OTA_COMMITTED flag!)
       bnez a5, .force_clean_wdt_reset
       j    0x100219ce                   # safe abort (OTA did NOT commit; Flash intact)
   .force_clean_wdt_reset:
       # Host disconnected AFTER commit: NEVER call 0x100219CE or unlock_code_fota!
       # Trigger immediate hardware WDT reset from inside iCache-locked SRAM/cache:
       lui  a5, 0xa000
       addi a5, a5, 0x110                # 0x0A000110 = WDT immediate reset
       sw   a5, 0x68(zero)               # WDTCON = 0x0A000110
   1:  j    1b                           # halt cleanly until hardware reset
   ```

   - **Host-Side Rule (Still Mandatory for Stock `1.2.5` → v2 Initial Install)**: When flashing _from_ stock `1.2.5` (which still has the 3,000 ms bug), the flasher **must hold the BLE connection open for ≥ 4–5 seconds after `90 8B FF`** until the speaker drops BLE itself on hardware reset. Once v2 is installed, subsequent flashes are immune even to immediate host disconnect!

#### Unicorn Test Criteria (Module D)

1. Simulate final block commit (`0x1001B648` sets `fot_state[0x1F] |= 3`, `0x14498 = 1`) followed immediately by BLE disconnect (`0x10021A80` sets `bit 5 = 0x20`) and tick (`0x1001B698`). Assert:
   - `0x100219CE` and `0x10035ACA` (`unlock_code_fota`) are **NEVER** executed (0 instruction hits!).
   - `WDTCON` (`0x00000068`) receives exact `0x0A000110`.
2. Simulate mid-transfer abort (`100` blocks written, `0x14498 == 0`, `fot_state[0x1F] & 2 == 0`) followed by BLE disconnect → assert `0x100219CE` + `0x10035ACA` **ARE** called cleanly and `fot_state[0x1F]` bit 5 clears.
3. Simulate normal stay-connected commit (`0x1001B698` ticking) → assert `WDTCON = 0x0A000110` fires at `250 ms` (not `3000 ms`).

---

#### 2. Rigorous Feasibility & Brick-Risk Evaluation of Wired USB vs Wireless `.fot` Flashing

| Dimension                                    | Option 1: Dormant USB MSC SCSI `0xF0` (`0x1000ECD0` / `0x10022BE6`)                                                                                                                                                                                                                                                    | Option 2: USB HID `0x4B/0x3A` Chunked Bridge → `fot_write` (`v2-exp`)                                                                                                                                                                                                                                                                   | Option 3: Classic BT SPP (`00001101`, 4096 B, Official APK Path)                                                                                   | Option 4: BLE `FF15` (`512 B`, `device_ff15.py` + ≥4 s hold + Mod D)                                                                                      |
| -------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Works on Stock `1.2.5`?**                  | **No** (MSC `IF 0` omitted by `0x1000C526`)                                                                                                                                                                                                                                                                            | **No** (requires v2 installed first via Option 3/4)                                                                                                                                                                                                                                                                                     | **Yes** (stock `0x10022648` routes SPP FOTA; blocked outside BT by `guard.S`)                                                                      | **Yes** (proven on real MM3A hardware in `mm3a-switch`!)                                                                                                  |
| **Transfer Speed (`857 KB`)**                | **~3–5 s** (USB FS Bulk 64 B, 512 B SCSI blocks)                                                                                                                                                                                                                                                                       | **~18–25 s** (EP2 OUT 64 B @ `bInterval=10 ms`: ~14,500 frames × 1–10 ms; or **~4–6 s** if `bInterval` lowered to `1 ms`)                                                                                                                                                                                                               | **~25–45 s** (RFCOMM 240 B pkts, 4096 B blocks, credit flow control)                                                                               | **~55–90 s** (1,674 × 512 B blocks, 4 ms pacing, ATT MTU 244 B)                                                                                           |
| **OS Driver Friction (macOS / Win / Linux)** | **HIGH** — OS automounts fake mass-storage LUN; macOS `IOUSBMassStorageDriver` & Windows require raw SCSI pass-through (`IOCTL_SCSI_PASS_THROUGH` / admin privileges) or fail with "Disk Not Ejected Properly"; breaks `bInterfaceNumber` numbering (`0..3`) unless dynamic!                                           | **ZERO** — Reuses existing `VID 0x35D8:PID 0x012E` HID `0x4B` (`hidapi` / WebHID / IOKit) with **no admin rights, no driver install, no USB re-enumeration**!                                                                                                                                                                           | **MEDIUM** — Requires Classic BT pairing (OS-dependent RFCOMM APIs: Win32 Winsock, macOS `IOBluetooth`, Linux BlueZ; impossible in Web Bluetooth). | **LOW** — Cross-platform BLE (`bleak`, CoreBluetooth, WinRT, BlueZ) with zero pairing needed; works on macOS/Win/Linux.                                   |
| **Firmware Code Complexity**                 | **Medium-High** (~200 B + renumbering AC/AS/HID interfaces + verifying `0x1000EA8E` Bulk EP1 DMA buffers don't collide with audio!)                                                                                                                                                                                    | **Medium** (~360 B in Cave C7 `0x01B038` + RAM 512 B staging buffer + mandatory iCache locking of USB EP2 ISR + HID bridge!)                                                                                                                                                                                                            | **Zero** (already in stock `1.2.5`!)                                                                                                               | **Minimal** (`46 B` Module D fix in iCache-locked C3!)                                                                                                    |
| **XIP / iCache Brick Hazard**                | **HIGH during live flash**: `0x10022BE6` (`0x10022xxx`) and USB BOT stack (`0x1000E6C0..0x1000EA8E`) are **OUTSIDE** `lock_code_fota` (`0x1001B200..0x1001BC00`)! Overwriting `XCOD` at `NOR 0x2000..0x9A7FF` while running unlocked USB XIP code risks mid-flash crash if iCache evicts `0x1000E6C0` or `0x10022BE6`! | **MEDIUM-HIGH (mitigable in `v2-exp`)**: Same XIP overwrite hazard! Must either (a) verify `0x10035A86` locks `0x1000C000..0x1000E800` + `0x1001B000..0x1001BC00` (check BT8961B iCache size budget first — **[Unknown]**!), or (b) run HID `0x3A` polling loop strictly from RAM `0x24000..0x2BBFF` + locked `0x1001B200..0x1001BC00`! | **LOW** (official MOONDROP Link 2.0 production path; `lock_code_fota` designed specifically for BT/FOTA)                                           | **LOWEST** (dual-slot atomic boot swap + full body readback CRC `0x0B` + verified in `mm3a-switch` Unicorn & hardware; Module D eliminates the 3 s hang!) |
| **Verdict**                                  | **DO NOT SHIP** (high OS friction + unlocked XIP hazard + interface renumbering).                                                                                                                                                                                                                                      | **Ship ONLY in `v2-exp`** after verifying iCache lock capacity / RAM-resident EP2 polling in Unicorn & spare hardware.                                                                                                                                                                                                                  | **Recommended secondary wireless option** (useful for Android/desktop fast flash in BT mode).                                                      | **PRIMARY RECOMMENDED FLASHING METHOD** for `v2-lite` and `v2-full`!                                                                                      |

> **Critical Engineering Catch on Wired USB Flashing [Observed]**: Look closely at `lock_code_fota` (`0x10035A86` → `0x10035A9A..0x10035AAA`): it locks **only `2.5 KiB`** (`0x1001B200..0x1001BC00`)! In stock `1.2.5`, BLE/SPP RX (`0x100216B6` / `0x1001B716`) works during Flash overwrite because the core BT link layer and `0x10003400..0x1000AFFF` live in RAM (`0x24000..0x2BBFF`), and `fot_write` (`0x1001B91C`) is inside the locked window. By contrast, USB BOT (`0x1000E6C0..0x1000EA8E`) and USB HID dispatch (`0x1000C048`) execute from **unlocked XIP Flash**! Any `v2-exp` USB HID `0x3A` flasher MUST lock its USB RX/TX + `0x3A` loop in RAM/iCache before erasing sector 0 (`NOR 0x2000`) — otherwise overwriting `XCOD` while USB packets arrive will crash mid-flash (safe against hard-brick only if the old boot slot isn't erased, leaving recovery to power-cycle — wait: **NO!** Because `XCOD` at `NOR 0x2000` is written **in-place** — NOT dual-banked! Only the 4 KiB **Boot Page** is dual-slot! If a flash crashes after overwriting `NOR 0x2000` with partial `XCOD`, the speaker **WILL FAIL `boot_loader.bin` last-sector CRC and HARD-BRICK into Mask ROM**!!).
>
> **STOP-THE-LINE SAFETY FINDING [Observed]**: `XCOD` (`NOR 0x2000..0x9A7FF`) is **SINGLE-BANKED** (overwritten in-place during streaming); only the 4 KiB Boot Page (`NOR 0x0000` / `0x1000`) is ping-ponged! That makes **uninterrupted, iCache-safe execution during `NOR 0x2000..0xD1FFF` streaming non-negotiable**. Never enable wired USB flashing in `v2-lite` or `v2-full` without proving 100% RAM/iCache residency of every instruction executed during streaming!

---

## 4. Tiered Release Profiles, Unicorn CI Gates & Hard-Brick Mitigation Plan

### 4.1 Three Risk-Tiered Build Profiles

| Profile                                    | Target Audience                                                                                                                                    | Included Modules                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |               Total New Patch Code | Risk Tier      | Flashing & Compatibility                                                                                                     |
| ------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------: | -------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| **`v2-lite`** _(Safe Daily Driver)_        | Everyday macOS / Windows / Linux users wanting zero-app native volume, zero Flash wear, L/R swap, and safe OTA without touching BLE GAIA internals | • `mm3a-switch` `usb-private` base (F23 + keepalive + guard + `usb-active` + HID `0x2D`)<br>• **Module A** (UAC1 Feature Unit `ID=2` **13 B in-place**, 0 cave bytes, Unicorn-verified)<br>• **Module B (Core)**: `HID 0x23` Flash-wear fix (`0x1001E1F0`) + `0x01`/`0x04` real Flash commit + `0x30` `LR_REVERSE` fix (`LEN=1` + `0x1001D6DA`)<br>• **Module D** (Safe OTA 250 ms WDT + iCache-locked `unlock_code_fota` guard)<br>• Static `no-idle` (`0x0038DE`/`0x01E92C`/`0x024C6E`)                                                                                                                                                                                           |   ~260 B (+ `mm3a-switch` 1,026 B) | **LOW**        | BLE `FF15` (with ≥4 s hold from stock `1.2.5`). 100% compatible with official Hub, `MM3AControl`, `mm3a-ctl`, `mm3a-switch`. |
| **`v2-full`** _(Complete Unified Control)_ | Power users & unified cross-platform desktop/mobile app users                                                                                      | • Everything in **`v2-lite`** (replacing static `no-idle` with dynamic NVRAM-backed Auto-Sleep!)<br>• **NVRAM `v2_cfg_t`** (`Page 0 0xC0..0xCF` ↔ `RAM 0x2BBE0`) + boot restore (`0x024E34`) + boot source override (`0x024EDC`)<br>• **Module B (Full)**: `0x24` Master Vol/Mute, `0x25` WS2812B Brightness & 24-bit RGB (`0x0285B8`), `0x26` 24 B Snapshot, `0x29` Boot Config, `0x2A` Custom Sleep Timeout, `0x2E` GET fix, `0x39` Hub `Gu()` Auto-Sleep + RAM tick gate (`0x00AF90`)<br>• **Module C (Full)**: Guard v2 allowlist (F23 + F30 + F5 + F31 across non-BT modes) + GAIA Feature `31` (`0x3E`/`0x3F`, ≤ 20 B) + GAIA F30 NVRAM persist + optional `usb_keepalive_en` | ~1,620 B (+ `mm3a-switch` 1,026 B) | **LOW-MEDIUM** | BLE `FF15` (or Classic SPP in BT mode). Unlocks official Hub's L/R Reverse (`0x30`) AND Auto-Sleep (`0x39`) automatically!   |
| **`v2-exp`** _(Experimental)_              | Developers with a spare MM3A / UART recovery setup                                                                                                 | • Everything in **`v2-full`**<br>• **HID `0x3A` Wired USB `.fot` Bridge** (Cave C7 `0x01B038`, **gated on proving 100% RAM/iCache residency of USB EP2 polling before any flash erase!**)<br>• **Fast 3 ms ACM8625S Page 4 Hot-Mixer Swap** + **L/R Balance Trim** + **Mono Downmix** (Cave C8 `0x04271C`)                                                                                                                                                                                                                                                                                                                                                                          | ~2,390 B (+ `mm3a-switch` 1,026 B) | **HIGH**       | Experimental; never install on a single daily-driver unit until verified on a sacrifice/dev board.                           |

### 4.2 Mandatory Pre-Flash Unicorn CI Verification Gates

No `.fot` artifact may be released or flashed to hardware unless **100% of these automated gates pass** in CI (`riscv64-linux-gnu-as`/`ld.bfd` + Unicorn 2.1.4 with Bluetrum custom ISA hooks from `mm3a-switch`):

1. **Static Binary Integrity & Zero-Collision Gate**:
   - Pin stock `1.2.5` SHA-256 (`e5e65eb5...` / `XCOD` `75cf16ef...`).
   - Verify every `edits.tsv` row matches freshly assembled RV32IMC ELF sections byte-for-byte.
   - Verify every newly allocated cave was 100% `0x00` in stock `1.2.5`, 4-byte aligned, outside non-tail RAM `0x00000..0x0AF8F`, and pairwise disjoint from all `mm3a-switch` and v2 regions.
   - Verify `boot_loader.bin`, `INFO` (`0x100..0x23C`), and `XRES.bin` SHA-256 are **byte-identical** to stock `1.2.5`.
   - Verify `.fot` multi-level CRC cascade (1,215 `XCOD` sector CRCs, `region_table` CRC, 4 `INFO` container CRCs, FOT header CRC + `0xD0200` mirror) passes `ota_model.py` full decode with `0` bad sectors.
2. **Module A Gate (`verify_uac_fu2.py`)**:
   - Emulate `0x1000C526` (`cfg=6`): assert `wTotalLength == 203`, valid UAC 1.0 descriptor tree (`IT1 → FU2(0x03) → OT3`, `AS Alt 0/1/2 IF=1`, `HID IF=2`).
   - Emulate `0x1000CE36` (`-45 dB..0 dB`) and `0x1000CE28` (`0`/`1`): assert `0x4E4F1` tracks `0..16`, `0x6200C`/`0x4E56D` toggle cleanly, and `0x100307B8` (`cm_sync`) is **never called**.
3. **Module B Gate (`verify_hid_v2_and_sleep.py`)**:
   - Emulate `HID 0x23`/`0x09`/`0x0F` → `msg 0x794`: assert `0` `cm_sync` calls; then `HID 0x01`/`0x04` → `msg 0x794`: assert `cm_sync` executes and `v2_flash_commit_req` clears.
   - Emulate `HID 0x30` & `0x39` GET/SET: assert Hub `Gu()` exact bytes (`rep[3]==1`), `0x1001D6DA` invocation, and NVRAM Page 0 `0xC0..0xCF` CRC-8 round-trip.
   - Emulate `XCOD[0x03400..0x0B000]` relocated to `RAM 0x24000..0x2BC00`: test `sleep_tick_gate` enabled/disabled + custom timeout + `0x1001E92C` BT disconnect + `0x100285B8` LED `bri=0`/custom RGB + `0x10024E34`/`0x10024EDC` cold boot restore (both fresh `0xFF` NVRAM and valid `v2_cfg_t`).
4. **Module C Gate (`verify_gaia_v2_guard.py`)**:
   - Emulate ATT write (`0x100590BC`), queue drain (`0x1002186A`), OTA (`0x100216B6`), Classic (`0x10022648`), and GAIA dispatch (`0x10028176`) across BT (`4`), USB (`6`/`19`), and AUX (`7`): assert F23/F30/F5/F31 pass in background, `F31 op 0x07` ≤ 20 B, and `FF15`/F24/F16/CORE/prepared writes are **100% blocked** outside stable BT.
5. **Module D & Dual-Slot Round-Trip Gate (`verify_ota_v2_roundtrip.py`)**:
   - Emulate full 1,674-block `stock 1.2.5 → v2-full → stock 1.2.5` dual-slot NOR Flash update (`verify_stock_stream` + `verify_stock_writer`), verifying per-unit `0xE037` 6-byte ID (`0x152..0x157`) and 22-byte calibration (`0x227..0x23C`) preservation, boot-slot ping-pong (`0 ↔ 1`), and `v2_ota_disc_guard` triggering `WDTCON = 0x0A000110` with **zero** calls to `0x100219CE`/`0x10035ACA`.

### 4.3 Flashing SOP, Rollback Checklist & Hard-Brick Mitigation Notes

#### Safe Flashing & Rollback Procedure

1. **Pre-Flight**: Switch speaker to **stable Bluetooth mode** (solid or breathing blue LED, `mode == 4, source == 0`), unplug USB-C cable (eliminates accidental host-driven mode switches), confirm battery-free AC power is stable (use UPS if available!).
2. **Pre-Check**: Query GAIA CORE (`00 1D 00 04` → `"MOONDROP MM3A"`, `00 1D 00 05` → `"1.2.5"`), verify `.fot` exact size (`857,088` B) and SHA-256, record fsynced receipt before any `FF15` write.
3. **Transfer**: Stream 1,674 × 512 B blocks over BLE `FF15` (4 ms pacing, 90 s block ACK timeout). Wait for exact commit ACK `90 8B FF`.
4. **Post-Commit Hold**: **Keep BLE connected for ≥ 5 seconds after `90 8B FF`** (mandatory when upgrading from stock `1.2.5`!) until the speaker's hardware WDT drops the link and reboots. If the blue LED freezes solid despite holding, wait 10 s, then perform a **2 s long-press power-cycle** on the rear knob (the new boot slot is already committed after `90 8B FF`).
5. **Rollback to Stock `1.2.5`**: Switch to Bluetooth mode (physical knob or BLE F23 `0`), flash pinned `MM3A-1.2.5.fot` (`e5e65eb5...`) over BLE `FF15`. Because v2 stores its config exclusively in unused Page 0 `0xC0..0xCF`, stock `1.2.5` boots cleanly and ignores `0xC0..0xCF` with zero side effects.

#### Hard-Brick Boundaries & Physical Hardware Mitigation (from Report 06 & Report 08)

- **Why `XCOD`-Only Patching Minimizes Hard-Brick Risk [Observed]**: `boot_loader.bin` (`0x00010800..0x00010E5B`), `boot_header.bin`, `INFO` (`0x100..0x23C`), and `XRES.bin` are never modified. During OTA, body readback CRC (`0x1B85A`) aborts with `status = 11` (`0x0B`) before touching the inactive boot slot, and the old boot slot is erased only after the new boot page passes readback CRC (`0x35242`).
- **Residual Hard-Brick Scenario [Observed]**: Because `XCOD` (`NOR 0x2000..0x9A7FF`) is **single-banked**, power loss mid-transfer OR flashing a broken `XCOD` that crashes before BLE advertises will leave the speaker unable to accept BLE OTA (`boot_loader.bin` has **zero** USB/UART/button DFU recovery code).
- **Physical Hardware Debug & Recovery Assets on PCB `MX3-000 REV 1.1` (Report 08 [Observed])**:
  - **`CON3` (3-pin JST header, silkscreen `G`, `SDA`, `SCL`)**: Directly exposes the bit-bang I2C bus (`0x688` bits 2/3) to both `ACM8625S` amps (`0x58`/`0x5C`). Allows non-invasive logic-analyzer capture of L/R swap (`Module B/C`) and UAC mute/volume (`Module A`) I2C traffic without soldering.
  - **Rear Tinned Test Pads beneath USB-C / `U1` (`BT8961B` QFN52)**: Aligned **4-pad** and **3-pad** factory test points exist on the back of `MX3-000` (`EUT-6`), providing physical access if Bluetrum silicon Mask ROM single-wire UART (`PB3` / `USB_DP`/`USB_DM`) factory recovery is ever mapped on a spare board.

---

## 5. Open Unknowns & Live Hardware Smoke-Test Checklist

|   # | Item                                                                                                           | Status                                           | Verification Action                                                                                                                                                                  |
| --: | -------------------------------------------------------------------------------------------------------------- | ------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
|   1 | **UAC1 Mute (`0x1000C014` → `0x100246E0`/`0x10024716`) acoustic cleanliness with `ACM8625S`**                  | **[Unknown]**                                    | Smoke-test macOS `F10` mute/unmute on `v2-lite` while playing audio (and verify `CON3` I2C traffic if any pop occurs).                                                               |
|   2 | **macOS / Windows / Linux UAC1 Feature Unit `ID=2` volume curve ergonomics**                                   | **[Inferred: 16 steps match macOS HUD 1:1]**     | Verify `F11`/`F12` smooth step alignment on macOS `AppleUSBAudioEngine`, Windows `usbaudio.sys`, and Linux `snd-usb-audio` after USB replug.                                         |
|   3 | **BT8961B iCache total size & lock-capacity budget for `v2-exp` USB HID `0x3A` OTA**                           | **[Unknown]**                                    | Probe `0x00084028` (`lock_code`) return masks in Unicorn/hardware before attempting any `v2-exp` wired USB flasher; never ship `v2-exp` OTA without 100% RAM/iCache residency proof. |
|   4 | **BT8961B Mask ROM unbrick pinout on rear 4-pad + 3-pad `MX3-000` test points**                                | **[Unknown]**                                    | Requires continuity probing on an opened unit + Bluetrum factory Downloader test (not derivable from `.fot`).                                                                        |
|   5 | **Live confirmation of `Module D` (`250 ms` WDT + `v2_ota_disc_guard`) under forced immediate BLE disconnect** | **[Observed in code / Untested on RF hardware]** | Flash `v2-lite → v2-full` while intentionally dropping BLE immediately after `90 8B FF` to confirm clean automatic reboot without blue-LED hang.                                     |
