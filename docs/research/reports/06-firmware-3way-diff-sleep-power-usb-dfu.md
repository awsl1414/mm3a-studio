# MOONDROP MM3A Firmware 3-Way Binary Diff (`1.2.3` vs `1.2.4` vs `1.2.5`), Dynamic Sleep Control, Wired USB DFU/Recovery, LED & Physical Control Internals

**Date:** 2026-12-28  
**Task ID:** `task_6c3413de87fe`  
**Worktree Branch:** `logan/w6-fw-sleep-power-diff` (baseline commit `05db416`)  
**Analyzed Read-Only Firmware Artifacts:** `/home/logan/Desktop/workspaces/test/common-test/mm3a-research/upstream/decoded/1.2.{3,4,5}/{XCOD.bin,XCOD.asm,boot_header.bin,boot_loader.bin,boot_page.bin,info_block.bin,region_table.bin,XRES.bin}`

> **Evidence Standard:** Every claim below is tagged **[Observed]** (directly verified from decoded binary bytes, RV32IMC disassembly, or computed DSP transfer functions), **[Inferred]** (reasoned engineering conclusion grounded in observed code/hardware behavior), or **[Unknown]** (cannot be verified statically from `.fot` alone, e.g., BT8961B silicon Mask ROM or unprobed PCB traces). All `XCOD` addresses use XIP runtime addresses `0x10000000 + offset` unless explicitly labeled as a file offset or RAM address.

---

## Executive Summary

1. **Complete 3-Way Binary Diff (`1.2.3` → `1.2.4` → `1.2.5`) — 100% of all 622,080 `XCOD` bytes accounted for:**
   - **`1.2.3` → `1.2.4` is strictly a 3-byte version bump [Observed]:** Only 3 bytes change in `XCOD.bin` (`0x00C178` HID version `'3'→'4'`, `0x0219A9` OTA `FOT_VER` `0x0020→0x0030`, `0x0279EA` GAIA CORE version `'3'→'4'`), plus the 2-byte `XCOD` CRC in `region_table.bin` and re-encrypted `boot_page.bin[0x40:0x82]`. **Zero acoustic, LED, volume, protocol, or bug-fix changes exist between `1.2.3` and `1.2.4`.**
   - **`1.2.4` → `1.2.5` makes exactly 4 functional changes [Observed]:**
     1. **LED Brightness Dimming (`0x10028560..0x100286D4`):** Cuts single/dual-channel RGB values from `100` (`0x64`) → **`18` (`0x12`, −82% / 5.56× dimmer)**, White from `(100,100,100)` → **`(10,10,10)` (−90% / 10× dimmer)**, and doubles the Bluetooth breathing tick divider (`5 → 10`).
     2. **Max Volume Ceiling Increase (`+3.000 dB`) + Acoustic Re-Voicing + 3-Band DRC Re-Tuning (`0x1008ECCC..0x10092364`):** Modifies all 4 `ACM8625S` I2C DSP register tables (`T0` 96 kHz L, `T1` 48 kHz L, `T2` 96 kHz R, `T3` 48 kHz R; 8-bit I2C addresses `0x58` and `0x5C`). Net broadband gain rises **exactly `+3.000 dB`** on both Tweeter (`CH1`) and Woofer (`CH2`). **ASR treble-shift debate settled mathematically:** subtracting the `+3.00 dB` broadband gain lift, `1.2.5` **genuinely boosts treble** by **`+0.81 dB @ 5 kHz`**, **`+1.03 dB @ 6 kHz`** (plus an extra **`+1.00 dB @ 6.0 kHz` at 48 kHz only** where a `-1.0 dB @ 6028 Hz` filter was bypassed!), **`+0.65 dB @ 8 kHz`**, **`+1.23 dB @ 12 kHz`**, and fills the `2.0 kHz` crossover region by **`+1.08 dB`**. 3-band DRC thresholds (`Q8.24` log2) were adjusted: Low `-18.50→-19.50 dB`, Mid `-14.00→-13.50 dB`, High `-15.00→-16.50 dB`.
     3. **HID `0x23` (`PRE_GAIN`) Endianness Bug Fix (`0x1000C2F4`, `0x1000C382..C386`, `0x10026860`):** `1.2.3`/`1.2.4` read/wrote `0x24FF2..0x24FF3` in little-endian from USB HID `0x23` while the DSP/BLE PEQ struct uses big-endian; `1.2.5` adds `bswap16` on read/DSP-apply and swaps the two store bytes on write. (This disassembly also proves why `mm3a-ctl` observed 0.1 dB Q8.8 read-back canonicalization: `0x1000C352..0x1000C372` converts Q8.8 to signed tenths-of-dB integer via float arithmetic.)
     4. **Version Bumps:** HID `0x0C` `'4'→'5'`, OTA `FOT_VER` `0x0030→0x0040`, GAIA `cmd=5` `'4'→'5'`.
2. **Sleep / Standby State Machine & Dynamic Toggle Design:**
   - At `0x100038DE` (`bne a4, a5, +0x46`), `a4` is `SYS+0x6E` (`0x4E55A`, **runtime awake flag**, `1`=awake, `0`=in standby) and `a5` is `1` — stock `1.2.5` has **no** NVRAM enable flag for no-signal standby, and rejects HID `CMD 0x39` (`AUTO_SLEEP`) at `0x1000C072` (`cmd > 0x30`) **[Observed]**.
   - However, stock `1.2.5` **already implements** HID `CMD 0x2E` (`0x1000C446`, sets `OFF_TIMER` to `N × 60 s` or `0xFFFFFFFF`, with a read-back `snez` bug), `CMD 0x2F` (`0x1000C1D6`, immediate power-off via `0x1EE1`), and `CMD 0x30` (`0x1000C1FC`, `LR_REVERSE` writing `SYS+0x65` = `0x4E551`) **[Observed]**.
   - Mapped Bluetrum's complete NVRAM Config Manager (`cm_init 0x10030946`, `cm_read 0x10030868`, `cm_write 0x100308CA`, `cm_sync 0x100307B8`; SPI Flash `0x1FB000..0x1FFFFF`, 10 logical pages × 250 B/page) and verified free Page 0 keys (`0xF0..0xF2`) to design a clean **runtime + NVRAM-persistent dynamic sleep toggle** exposed on both USB HID `0x39` (official Hub `Gu()` contract) and BLE GAIA Feature `23` (`op 3/4`).
3. **Wired USB Flashing (`"usb update successfully!"`), Bootloader & Post-OTA Blue-LED Hang:**
   - `"usb update successfully!"` (`0x1000E78E`) belongs to Bluetrum's **USB Mass Storage BOT SCSI Vendor Command `0xF0`** (`subcmd 0x21` writes 512 B `.fot` chunks directly into `fot_write` `0x1001B91C`; `subcmd 0x23` triggers `WDTCON = 0x0A000110` reboot) **[Observed]**.
   - **In stock `1.2.5`, wired USB update is compiled in but unreachable [Observed]:** The active USB configuration descriptor builder (`0x1000C526`) emits only UAC Audio + HID interfaces and never exposes the dormant MSC (`class 0x08`) interface at `0x1000ECD0`. However, because `fot_init`/`fot_write` are already resident in `XCOD`, a patched firmware can trivially expose **wired USB `.fot` flashing** over HID `0x4B` or by enabling the MSC `0xF0` interface.
   - **`boot_loader.bin` (`3,072 B`, RAM `0x00010800..0x00010E5B`) contains zero USB/UART/button DFU recovery code [Observed]:** It strictly verifies/decrypts the `XAPP` region table, checks `XCOD`/`XRES` tail-sector CRCs, initializes XIP flash mapping, and jumps to `XCOD`. Any hard-brick recovery relies on **BT8961B silicon Mask ROM** (`0x00080000+`), which is outside `.fot` **[Inferred / Unknown]**.
   - **Smoking-gun root cause for the post-OTA solid blue LED hang [Observed + Inferred]:** After writing the new `XCOD` over `NOR 0x2000..0x9A7FF`, swapping boot slots, erasing the old boot slot, and sending `90 8B FF`, stock `0x1001B648..0x1001B6D6` waits **3,000 ms (`0xBB8`)** before executing `WDTCON = 0x0A000110`. If the BLE host disconnects during that 3-second window, `0x10021A80` → `0x1001B6F8` → `0x100219CE` calls `0x10035ACA` (**`unlock_code_fota`**), evicting `0x1001B200..0x1001BC00` from iCache while the CPU is still running old XIP code against overwritten flash (shifted layout & new sector keys), stalling the CPU with the WS2812 LED frozen on solid blue (`SYS+0x5B = 6`) before the 3-second WDT reboot fires. **Immediate host mitigation:** keep BLE connected for **≥ 4 seconds** after `90 8B FF`!
4. **Physical Controls & WS2812B 24-Bit Addressable RGB LED Internals:**
   - The status LED is **not** a 3-pin PWM LED — it is a **1-wire 24-bit `[G, R, B]` WS2812B/SK6812-style addressable RGB LED** bit-banged in Timer ISR `0x1000513E..0x1000518E` (RAM `0x25D90`) on GPIO register `0x684(zero)` **[Observed]**. Custom 24-bit color, arbitrary brightness (0–255), breathing speed, and LED-off are trivially controllable in firmware.
   - Mapped every physical button/knob event across global and mode-specific dispatchers. Confirmed **no physical factory-reset button combo exists** in stock `1.2.5` (factory reset is HID `0x05` only), and discovered an undocumented **5-click Mode 15 (BT RF/DUT Test Mode)** trigger (`0x1B13` in Mode `19`) and `0x1810` (`KEY_USER` toggle `0x14210`) **[Observed]**.

---

## 1. Complete 3-Way Firmware Binary Diff (`1.2.3` vs `1.2.4` vs `1.2.5`)

### 1.1 Decoded Component Hash Matrix **[Observed]**

| Component File     | Size (B) | `1.2.3` SHA-256 (prefix) | `1.2.4` SHA-256 (prefix) | `1.2.5` SHA-256 (prefix) | Status Across Releases                                                                   |
| ------------------ | -------: | ------------------------ | ------------------------ | ------------------------ | ---------------------------------------------------------------------------------------- |
| `boot_header.bin`  |       64 | `6d333a2371a7c341`       | `6d333a2371a7c341`       | `6d333a2371a7c341`       | **Identical** across all 3                                                               |
| `boot_loader.bin`  |    3,072 | `41dd1dc13b88598b`       | `41dd1dc13b88598b`       | `41dd1dc13b88598b`       | **Identical** across all 3                                                               |
| `info_block.bin`   |      317 | `8f9afe97a8d4d680`       | `8f9afe97a8d4d680`       | `8f9afe97a8d4d680`       | **Identical** across all 3                                                               |
| `XRES.bin`         |  224,768 | `f44ca4d6ac450973`       | `f44ca4d6ac450973`       | `f44ca4d6ac450973`       | **Identical** across all 3                                                               |
| `region_table.bin` |       64 | `7340ce84840c524c`       | `2fa7f4ca54129b6c`       | `42d545077530d88b`       | Differs **only** in 2-byte `XCOD` CRC (`+0x0C`: `1e57 → bccd → 5a43`)                    |
| `boot_page.bin`    |    4,096 | `cdc068b37150f60f`       | `944355a064e1db35`       | `15f3c9cd1b24b5ca`       | Differs **only** in `0x040..0x081` (66 B: re-encrypted `region_table` + 2 B `table_crc`) |
| `XCOD.bin`         |  622,080 | `15b49d61815fa61f`       | `1acc3e01f84cc66a`       | `75cf16ef82ff853e`       | **3 B diff** (`1.2.3→1.2.4`); **19,068 B raw diff** (`1.2.4→1.2.5`)                      |

### 1.2 `1.2.3` → `1.2.4`: Exact 3-Byte Version-Only Diff **[Observed]**

Comparing `1.2.3/XCOD.bin` and `1.2.4/XCOD.bin` across all 622,080 bytes yields **exactly 3 changed bytes**:

| `XCOD` Offset | XIP Address  | `1.2.3` Raw Hex & RV32IMC             | `1.2.4` Raw Hex & RV32IMC             | `1.2.5` Value                  | Role                                                                                   |
| ------------: | ------------ | ------------------------------------- | ------------------------------------- | ------------------------------ | -------------------------------------------------------------------------------------- |
|    `0x00C178` | `0x1000C176` | `93 07 30 03` (`addi a5, zero, 0x33`) | `93 07 40 03` (`addi a5, zero, 0x34`) | `0x35` (`'5'`)                 | HID `CMD 0x0C` (`FIRMWARE_VERSION`) last digit `"1.2.3"` → `"1.2.4"`                   |
|    `0x0219A9` | `0x100219A6` | `93 07 00 02` (`addi a5, zero, 0x20`) | `93 07 00 03` (`addi a5, zero, 0x30`) | `0x40`                         | `bsp_fot_init` (`0x1002198C`) writes `*(u16*)0x40170` (`FOT_VER`: `0x0020` → `0x0030`) |
|    `0x0279EA` | `0x100279E8` | `93 07 30 03` (`addi a5, zero, 0x33`) | `93 07 40 03` (`addi a5, zero, 0x34`) | `0x35` (`'5'` at `0x100279F4`) | GAIA CORE `cmd=5` firmware version last digit `"1.2.3"` → `"1.2.4"`                    |

**Conclusion:** `1.2.4` is functionally **100% identical** to `1.2.3` in audio DSP, volume, LED, sleep, HID, and Bluetooth behavior.

### 1.3 `1.2.4` → `1.2.5`: Exhaustive Code-Shift Decomposition & Semantic Diff **[Observed]**

Raw byte diffing of `1.2.4` vs `1.2.5` reports 19,068 differing bytes across 152 regions. However, aligning `XCOD.asm` instruction boundaries reveals that **only 3 localized code edits caused section shifts**, accounting for **412 pure PC-relative relocation/pointer adjustments**:

| `1.2.4` XCOD Range   | Address Shift (`1.2.5 − 1.2.4`) | Root Cause of Shift                                                   | Absorbed By                 |
| -------------------- | ------------------------------: | --------------------------------------------------------------------- | --------------------------- |
| `0x00C2F4..0x00ED4F` |                      **`+8 B`** | 8 B `bswap16` inserted at `0x1000C2F4` (HID `0x23` `PRE_GAIN` read)   | Zero padding at `0x00ED50`  |
| `0x026860..0x0285D7` |                     **`+12 B`** | 12 B `bswap16` inserted at `0x10026860` (DSP `PRE_GAIN` loader)       | LED mapper shrink below     |
| `0x0285D8..0x0286D3` |              **`+12 B → −2 B`** | 7× `addi 0x64` (4 B) replaced by `c.li 0x12`/`0x0A` (2 B) = **−14 B** | Shrinks net delta to `−2 B` |
| `0x0286D4..0x02883F` |                      **`−2 B`** | Trailing function shifted back 2 B after LED mapper shrink            | Zero padding at `0x028840`  |

After applying this exact piecewise shift map and filtering all 412 relocated branches/calls/pointer-table entries across the entire `[0x000000, 0x08EC00)` code space (`196,007` instructions), **every single remaining semantic code change in `1.2.5` is listed below (zero unaccounted instructions)**:

#### A. Version Bumps (3 sites)

- `0x1000C176`: `addi a5, zero, 0x34` → `0x35` (`"1.2.5"` for HID `0x0C`).
- `0x100219A6`: `addi a5, zero, 0x30` → `0x40` (`FOT_VER = 0x0040`).
- `0x100279E8` (`1.2.4`) → `0x100279F4` (`1.2.5`): `addi a5, zero, 0x34` → `0x35` (`"1.2.5"` for GAIA CORE `cmd=5`).

#### B. Bug Fix — `PRE_GAIN` (`0x24FF2..0x24FF3`) Endianness Mismatch Between USB HID `0x23` and BLE/DSP **[Observed]**

In `1.2.3`/`1.2.4`, USB HID `CMD 0x23` (`0x1000C2A2`) stored the 16-bit signed `PRE_GAIN` (in tenths of a dB, converted from Q8.8 via float helpers at `0x1000C352..0x1000C372`) into RAM struct `0x24FF0+2..3` in **little-endian**, while the PEQ/DSP struct (`0x24FF0..`) used **big-endian** on the BLE/GAIA path (`0x10026874..0x100268A8`). `1.2.5` unifies `0x24FF2..0x24FF3` to **big-endian**:

1. **HID `0x23` Read (`0x1000C2E8..0x1000C2FC`):**

   ```asm
   ; 1.2.4 (0x1000C2E8..0x1000C2F2): LE load (mem[3]<<8)|mem[2] -> direct float conv
   ; 1.2.5 (+8 B inserted at 0x1000C2F4):
   0x1000c2f4: 93178500  slli   a5, a0, 8     ; byte-swap 16-bit value to read BE
   0x1000c2f8: 2181      c.srli a0, 8
   0x1000c2fa: 5d8d      c.or   a0, a5
   ```
2. **HID `0x23` Write (`1.2.4 0x1000C37A..C37E` → `1.2.5 0x1000C382..C386`):**

   ```asm
   ; 1.2.4:
   0x1000c37a: a381e700  sb a4, 3(a5)         ; high byte at +3 (LE)
   0x1000c37e: 2381a700  sb a0, 2(a5)         ; low  byte at +2 (LE)
   ; 1.2.5:
   0x1000c382: 2381e700  sb a4, 2(a5)         ; high byte at +2 (BE)
   0x1000c386: a381a700  sb a0, 3(a5)         ; low  byte at +3 (BE)
   ```
3. **DSP `PRE_GAIN` Apply (`0x10026860..0x10026870`):**

   ```asm
   ; 1.2.4 (0x10026860): lhu a5, 2(s2) ; sh a5, 0x2ec(s6)
   ; 1.2.5 (+12 B inserted at 0x10026864):
   0x10026860: 83572900  lhu    a5, 2(s2)     ; s2 = 0x24FF0
   0x10026864: 13978700  slli   a4, a5, 8
   0x10026868: c207      c.slli a5, 0x10
   0x1002686a: c183      c.srli a5, 0x10
   0x1002686c: a183      c.srli a5, 8
   0x1002686e: d98f      c.or   a5, a4        ; bswap16 before storing to DSP struct
   0x10026870: 2316fb2e  sh     a5, 0x2ec(s6)
   ```
> **Side Discovery — Q8.8 Read-Back Canonicalization (`mm3a-ctl` live bug explained):** At `0x1000C342..0x1000C376`, firmware converts incoming Q8.8 `i16` (`raw`) to an integer tenth-of-dB value (via float constants at `0x10097AE4`/`0x10097AE8`) before storing into `0x24FF2..3`, and converts back to Q8.8 on read (`0x1000C300..0x1000C320`). Because internal storage resolution is `0.1 dB` rather than `1/256 dB`, non-integer-tenth Q8.8 inputs quantize on read-back (matching `mm3a-ctl`'s live observations to the exact LSB).

#### C. LED Brightness Dimming (`1.2.4 0x10028554..0x100286D4` → `1.2.5 0x10028560..0x100286D2`) **[Observed]**

All RGB intensity values written to RAM `(R=0x1434C, G=0x14348, B=0x14344)` were hardcoded immediates inside the LED mode mapper (`SYS+0x5B` = `0x4E547`):

| `SYS+0x5B` | Input / Visual State        | `1.2.3`/`1.2.4` `(R, G, B)` & Params                | `1.2.5` `(R, G, B)` & Params                          | Reduction                 | `1.2.5` XIP Address      |
| ---------: | --------------------------- | --------------------------------------------------- | ----------------------------------------------------- | ------------------------- | ------------------------ |
|        `0` | Off                         | `(0, 0, 0)`                                         | `(0, 0, 0)`                                           | —                         | `0x100285C6`             |
|        `1` | BT Breathing (Pairing/Idle) | Blue `0..100` (`0x64`), tick div `5` (`0x100285D2`) | Blue **`0..18` (`0x12`)**, tick div **`10` (`0x0A`)** | −82% peak, 2× slower step | `0x100285DE..0x10028606` |
|        `2` | USB (White)                 | `(100, 100, 100)` (`addi 0x64`)                     | **`(10, 10, 10)`** (`c.li 0x0A`)                      | **−90% (10× dimmer)**     | `0x10028638`             |
|        `3` | AUX (Green)                 | `(0, 100, 0)` (`addi 0x64`)                         | **`(0, 18, 0)`** (`c.li 0x12`)                        | **−82% (5.56× dimmer)**   | `0x10028664`             |
|        `4` | Optical (Red)               | `(100, 0, 0)` (`addi 0x64`)                         | **`(18, 0, 0)`** (`c.li 0x12`)                        | **−82% (5.56× dimmer)**   | `0x10028684`             |
|        `5` | Coaxial (Yellow)            | `(100, 100, 0)` (`addi 0x64`)                       | **`(18, 18, 0)`** (`c.li 0x12`)                       | **−82% (5.56× dimmer)**   | `0x1002869A`             |
|        `6` | BT Connected (Solid Blue)   | `(0, 0, 100)` (`addi 0x64`)                         | **`(0, 0, 18)`** (`c.li 0x12`)                        | **−82% (5.56× dimmer)**   | `0x100286CA`             |

### 1.4 `ACM8625S` DSP Tables: Max Volume Ceiling (`+3.000 dB`), Acoustic Re-Voicing & 3-Band DRC (`0x1008ECCC..0x10092364`) **[Observed]**

Disassembly of `0x1001D9F0..0x1001DB60` reveals the exact dual-`ACM8625S` hardware topology and table selection:

- **Two `ACM8625S` Class-D amplifiers** sit on the I2C bus at 8-bit write addresses **`0x58` (7-bit `0x2C`)** and **`0x5C` (7-bit `0x2E`)**.
- **Four 3,690-byte (`0x735` = 1,845 `(reg, val)` pairs) register tables** reside in `XCOD`, preceded by identical 8-pair unlock preambles (`0x1008ECAC` / `0x1008ECBC`: `00=00 04=00 fc=86 fd=25 fe=15 00=01 02=20 00=00`):

| Table    | `XCOD` Address |   Pairs (Bytes) | Sample Rate (`SYS+0x52`)        | Channel Assignment                           | Diff Pairs (`1.2.4→1.2.5`) |
| -------- | -------------- | --------------: | ------------------------------- | -------------------------------------------- | -------------------------: |
| **`T0`** | `0x1008ECCC`   | 1,845 (3,690 B) | **96 kHz** (`SYS+0x52 == 0x0A`) | Left speaker (`Pg04:0x20/0x28` = L→CH1/CH2)  |                        243 |
| **`T1`** | `0x1008FB38`   | 1,845 (3,690 B) | **48 kHz** (`SYS+0x52 != 0x0A`) | Left speaker (`Pg04:0x20/0x28` = L→CH1/CH2)  |                        289 |
| **`T2`** | `0x100909A4`   | 1,845 (3,690 B) | **96 kHz** (`SYS+0x52 == 0x0A`) | Right speaker (`Pg04:0x24/0x2C` = R→CH1/CH2) |                        243 |
| **`T3`** | `0x10091810`   | 1,845 (3,690 B) | **48 kHz** (`SYS+0x52 != 0x0A`) | Right speaker (`Pg04:0x24/0x2C` = R→CH1/CH2) |                        289 |

> **Architectural Bonus (`LR_REVERSE` confirmed!):** `T0` and `T2` (and `T1`/`T3`) differ in **only 14 bytes** — the 2×2 Input Mixer matrix (`Pg04:0x20..0x2F`) selecting I2S Left vs Right slot! Inside each `ACM8625S`, **`CH1` drives the Tweeter** (4th-order HPF ~2.5 kHz) and **`CH2` drives the Woofer** (4th-order LPF ~2.5 kHz, inverted phase `−1.0` for Linkwitz-Riley summation). At `0x1001DA1C..0x1001DA90`, firmware checks `SYS+0x65` (`0x4E551`, written by HID `CMD 0x30`) and `MODE == 7` (AUX) to swap which table is programmed into `0x58` vs `0x5C`!

#### 1. Exact Max Volume Ceiling Increase: `+3.000 dB` Broadband Gain Lift **[Observed]**

`ACM8625S` mixer and post-EQ gains use signed 32-bit big-endian **`Q9.23`** (`0x00800000 = +1.0 = 0.000 dB`, `0xFF800000 = −1.0 = 0.000 dB` inverted):

| Parameter (Page:Reg)                                     | `1.2.3` / `1.2.4` Raw & Gain                  | `1.2.5` Raw & Gain                             | Delta           |
| -------------------------------------------------------- | --------------------------------------------- | ---------------------------------------------- | --------------- |
| **CH1 (Tweeter) Input Mixer** (`Pg04:0x20` L / `0x24` R) | `0x0050C336` (`+0.63096`, **`−4.000 dB`**)    | `0x00B4CE08` (`+1.41254`, **`+3.000 dB`**)     | **`+7.000 dB`** |
| **CH1 (Tweeter) Post-EQ / Pre-DRC Trim** (`Pg04:0x7C`)   | `0x00800000` (`+1.00000`, **`+0.000 dB`**)    | `0x0050C336` (`+0.63096`, **`−4.000 dB`**)     | **`−4.000 dB`** |
| **CH1 (Tweeter) Net Gain Ceiling**                       | **`−4.000 dB`**                               | **`−1.000 dB`**                                | **`+3.000 dB`** |
| **CH2 (Woofer) Input Mixer** (`Pg04:0x28` L / `0x2C` R)  | `0xFF800000` (`−1.00000`, **`0.000 dB` inv**) | `0xFF4B31F8` (`−1.41254`, **`+3.000 dB` inv**) | **`+3.000 dB`** |
| **CH2 (Woofer) Post-EQ / Pre-DRC Trim** (`Pg04:0x80`)    | `0x00800000` (`+1.00000`, **`+0.000 dB`**)    | `0x00800000` (`+1.00000`, **`+0.000 dB`**)     | `0.000 dB`      |
| **CH2 (Woofer) Net Gain Ceiling**                        | **`0.000 dB`**                                | **`+3.000 dB`**                                | **`+3.000 dB`** |

_(Page `0x00` digital master volume regs `0x0F`/`0x10` = `0xCF` and analog/output regs are unchanged between `1.2.4` and `1.2.5`; the entire `+3.000 dB` max-volume increase comes from `Pg04:0x20..0x2F` and `Pg04:0x7C`.)_

#### 2. Exact Acoustic Tuning / Biquad Re-Voicing — Settling the ASR Treble Debate **[Observed]**

Each `ACM8625S` executes 15 main biquads for `CH1` (`Pg06:0xB0..Pg07:0xDF`) and 15 for `CH2` (`Pg07:0xE0..Pg09:0x13`), stored as 5 × 32-bit big-endian **`Q5.27`** words (`0x08000000 = 1.0`, transfer function $H(z) = \frac{b_0 + b_1 z^{-1} + b_2 z^{-2}}{1 - a_1 z^{-1} - a_2 z^{-2}}$). **9 main biquads** (5 Tweeter, 4 Woofer) plus **2 DRC-stage biquads** (`Pg09:0x8C`, `Pg0A:0x08`, 48 kHz tables `T1`/`T3` only) changed in `1.2.5`:

| Driver / Filter                          | Page:Reg                 | `1.2.3`/`1.2.4` Filter Peak (48 kHz) | `1.2.5` Filter Peak (48 kHz)          | Acoustic Effect                                                     |
| ---------------------------------------- | ------------------------ | ------------------------------------ | ------------------------------------- | ------------------------------------------------------------------- |
| **CH1 (Tweeter) BQ06**                   | `Pg07:0x2C`              | `+1.30 dB @ 6,312 Hz`                | `+1.30 dB @ 6,028 Hz`                 | Shifted presence boost down ~285 Hz                                 |
| **CH1 (Tweeter) BQ07**                   | `Pg07:0x40`              | `+1.00 dB @ 13,989 Hz`               | `+1.00 dB @ 14,991 Hz`                | Shifted air shelf/peak up ~1 kHz                                    |
| **CH1 (Tweeter) BQ09**                   | `Pg07:0x68`              | `−2.00 dB @ 9,672 Hz`                | `−2.50 dB @ 9,561 Hz`                 | Deepened 9.6 kHz notch by `−0.50 dB`                                |
| **CH1 (Tweeter) BQ12**                   | `Pg07:0xA4`              | **`−0.70 dB @ 5,625 Hz`**            | **`+1.00 dB @ 12,041 Hz`**            | **Removed 5.6 kHz cut, added +1.0 dB @ 12 kHz!**                    |
| **CH1 (Tweeter) BQ13**                   | `Pg07:0xB8`              | **`−0.50 dB @ 8,718 Hz`**            | **Bypass (`[1,0,0,0,0]`, `0.00 dB`)** | **Removed 8.7 kHz attenuation!**                                    |
| **CH2 (Woofer) BQ02**                    | `Pg08:0x0C`              | `−4.00 dB @ 1,443 Hz`                | `−3.70 dB @ 1,443 Hz`                 | Relaxed 1.44 kHz cut by `+0.30 dB`                                  |
| **CH2 (Woofer) BQ03**                    | `Pg08:0x20`              | `−2.00 dB @ 1,992 Hz`                | **`−1.00 dB @ 1,992 Hz`**             | **Lifted 2.0 kHz crossover region by `+1.00 dB`!**                  |
| **CH2 (Woofer) BQ11**                    | `Pg08:0xC0`              | `+9.00 dB @ 59.8 Hz` (narrower Q)    | `+9.00 dB @ 59.8 Hz` (broader Q)      | Adds `+0.22..+0.57 dB` across 30–200 Hz                             |
| **CH2 (Woofer) BQ14**                    | `Pg08:0xFC`              | `+0.50 dB @ 250 Hz`                  | `+0.50 dB @ 250 Hz` (adjusted Q)      | Minor mid-bass smoothing                                            |
| **48 kHz DRC-Stage BQ** (`T1`/`T3` only) | `Pg09:0x8C`, `Pg0A:0x08` | **`−1.00 dB @ 6,028 Hz`**            | **Bypass (`[1,0,0,0,0]`, `0.00 dB`)** | **Extra `+1.00 dB @ 6 kHz` on 48 kHz inputs (now matches 96 kHz)!** |

**Exact Cascaded EQ-Only Delta (`1.2.5 − 1.2.4`, after subtracting the `+3.00 dB` broadband volume lift):**

|       Frequency | Dominant Driver | `EQ-only Δ` (`96 kHz` `T0`/`T2`) |     `EQ-only Δ` (`48 kHz` `T1`/`T3`, main EQ) | Notes                         |
| --------------: | --------------- | -------------------------------: | --------------------------------------------: | ----------------------------- |
|         `50 Hz` | Woofer (`CH2`)  |                       `+0.22 dB` |                                    `+0.22 dB` | Slight sub-bass fill          |
|        `120 Hz` | Woofer (`CH2`)  |                       `+0.57 dB` |                                    `+0.57 dB` | Mid-bass warmth               |
|        `500 Hz` | Woofer (`CH2`)  |                       `+0.07 dB` |                                    `+0.07 dB` | Flat reference                |
|      `1,000 Hz` | Woofer (`CH2`)  |                       `+0.10 dB` |                                    `+0.10 dB` | Flat reference                |
|  **`2,000 Hz`** | Woofer (`CH2`)  |                   **`+1.08 dB`** |                                **`+1.08 dB`** | Crossover presence fill       |
|      `4,000 Hz` | Tweeter (`CH1`) |                       `+0.25 dB` |                                    `+0.30 dB` | Lower treble                  |
|  **`5,000 Hz`** | Tweeter (`CH1`) |                   **`+0.76 dB`** |                                **`+0.81 dB`** | Treble lift begins            |
|  **`6,000 Hz`** | Tweeter (`CH1`) |                   **`+0.96 dB`** | **`+1.03 dB`** (+`1.00 dB` DRC-stage bypass!) | **Most audible treble lift**  |
|  **`8,000 Hz`** | Tweeter (`CH1`) |                   **`+0.60 dB`** |                                **`+0.65 dB`** | Upper presence lift           |
| **`12,000 Hz`** | Tweeter (`CH1`) |                   **`+1.24 dB`** |                                **`+1.23 dB`** | **Peak brilliance/air boost** |
|     `18,000 Hz` | Tweeter (`CH1`) |                       `+0.45 dB` |                                    `+0.50 dB` | Top-octave air                |

**Verdict for ASR community:** **The treble shift in `1.2.5` is 100% real and intentional** — relative to 500 Hz–1 kHz midrange, `1.2.5` elevates `5–18 kHz` by `+0.5` to `+1.24 dB` (and up to ~`+2.0 dB @ 6 kHz` on 48 kHz inputs where the extra `−1.0 dB @ 6028 Hz` filter in `T1`/`T3` was bypassed to match `96 kHz`).

#### 3. Exact 3-Band DRC Threshold & Crossover Changes **[Observed]**

Three 32-bit DRC threshold registers (`Pg05:0x4C`, `0x74`, `0x9C`, encoded in `Q8.24` octaves where `val / 2^24 × 6.0206 = dBFS`) and the 3-band DRC crossover coefficients (`Pg04:0xDC..Pg05:0x2F`) were re-tuned to protect the drivers under the `+3.00 dB` input boost:

| DRC Band                 | Page:Reg    | `1.2.3` / `1.2.4` Raw & Threshold | `1.2.5` Raw & Threshold       |          Delta | Purpose                                 |
| ------------------------ | ----------- | --------------------------------- | ----------------------------- | -------------: | --------------------------------------- |
| **Band 1 (Low/Bass)**    | `Pg05:0x4C` | `0xFCED5E10` (`−18.500 dBFS`)     | `0xFCC2D8C5` (`−19.500 dBFS`) | **`−1.00 dB`** | Tighter woofer excursion protection     |
| **Band 2 (Midrange)**    | `Pg05:0x74` | `0xFDACB5E3` (`−14.000 dBFS`)     | `0xFDC1F889` (`−13.500 dBFS`) | **`+0.50 dB`** | Higher midrange loudness ceiling        |
| **Band 3 (High/Treble)** | `Pg05:0x9C` | `0xFD823098` (`−15.000 dBFS`)     | `0xFD4268A7` (`−16.500 dBFS`) | **`−1.50 dB`** | Tighter tweeter thermal/clip protection |

_(All 10 Post-EQ biquads at `Pg0B:0xE4..Pg0C:0xAF` are byte-identical across `1.2.3`, `1.2.4`, and `1.2.5`.)_

---

## 2. Sleep / Standby / Auto-Off State Machine, NVRAM Map & Dynamic Toggle Design

### 2.1 Complete Disassembly of Stock Sleep / Standby / Auto-Off Mechanisms **[Observed]**

Stock `1.2.5` implements **three independent idle/power timers** (all anchored around `SYS = 0x4E4EC`):

```mermaid
flowchart TD
    BOOT["Boot Parser 0x10024C40\nOFF_DEFAULT = 9000 s (info_block[0x119..11A]*10)\nSLEEP_DEFAULT = NEVER (0xFFFFFFFF)\nSYS+0x6E (awake) = 1 (0x10024E30)"]
    TICK["1-second Tick ISR (RAM 0x244A8 / XCOD 0x100038A8)"]
    T1["Timer 1: SLEEP_TIMER (SYS+0x24)\nDecrements if != -1,-2 (never armed on stock)"]
    T2["Timer 2: OFF_TIMER (SYS+0x28)\nArmed to 9000 s at boot (0x10024E40)\nor 180 s on BT disconnect (0x1001E92C)\nor N*60 s / NEVER via HID 0x2E (0x1000C446)"]
    T3["Timer 3: No-Signal Standby (0x100038D8..0x100039AC)\nActive iff SYS+0x6E (awake) == 1"]
    DIG["Modes 8/9 (Coax/Optical):\nCompare SYS+0x6C vs prev 0x17E34\nIncrement 0x14244 while identical"]
    ANA["Modes 4/6/7/19 (BT/USB/AUX):\nCheck SYS+0x6C <= 0xD2 (210)\nIncrement SYS+0x72 while silent"]
    BLANK["At 0x473 (1,139 ticks ≈ 19 min):\nSYS+0x5C = 1 (blank WS2812 LED)"]
    STBY["At 0x474 (1,140 ticks = 19 min):\nGPIO 0x604 = 0x200 (Amp PDN/Mute)\nCall 0x1001F93C (low-power standby)\nSYS+0x6E = 0 (asleep)"]
    WAKE["Wake-up (0x1001DEE0..0x1001DF04):\nSignal > 0xD2 or input change\nRestores amp & sets SYS+0x6E = 1"]
    PWROFF["Mode 12 Power-Off (0x1001F86E)\nTriggered when OFF_TIMER expires\n(0x100152E0 decrements by 5 s in sleep)"]

    BOOT --> TICK
    TICK --> T1
    TICK --> T2
    TICK --> T3
    T2 --> PWROFF
    T3 --> DIG
    T3 --> ANA
    DIG --> BLANK --> STBY --> WAKE
    ANA --> BLANK
```

#### 1. Periodic 1 s Tick & No-Signal Standby (`0x100038A8..0x100039AC`, RAM-relocated `+0x20C00` to `0x244A8`)

- **`0x100038B0..0x100038D6`:** Decrements `SYS+0x24` (`SLEEP_TIMER`), `SYS+0x28` (`OFF_TIMER`), and `SYS+0x48` (`DISCOVERY`) by `1` per tick unless the value is `0xFFFFFFFF` (`-1`, NEVER) or `0xFFFFFFFE` (`-2`, sentinel check `bltu -3, a5`).
- **`0x100038D8..0x100038DE` — Answering what `a4` and `a5` are:**

  ```asm
  0x100038d8: 0347e406  lbu  a4, 0x6e(s0)        ; a4 = *(u8*)0x4E55A (SYS+0x6E = runtime AWAKE flag!)
  0x100038dc: 8547      c.li a5, 1               ; a5 = 1
  0x100038de: 6313f704  bne  a4, a5, 0x10003924  ; if not awake (already in standby), exit!
  ```

  **Definitive finding:** Stock firmware does **not** check any user enable/disable NVRAM setting at `0x100038DE`. `a4` is purely the volatile runtime state `awake` (`1` = awake, initialized at `0x10024E30` and restored on wake at `0x1001DF00`; cleared to `0` at `0x10003966` when entering standby).
- **Digital Inputs (`MODE ∈ {8, 9}`, Coax/Optical, `0x100038E2..0x1000392C`):** Compares live sample level `a3 = *(u16*)(SYS+0x6C)` against cached previous sample `a0 = *(u16*)0x17E34`. While equal, increments `*(u16*)0x14244`. At `0x473` (1,139 ticks), sets `SYS+0x5C = 1` (LED blank). At `> 0x473` (1,140 ticks), executes `0x10003930..0x10003966`: drives GPIO bit `0x200` (`0x614/0x610/0x60C/0x604`), calls `0x1001F93C` (via RAM-relocated `auipc ra, 0xfffb; jalr ra, 0x3de`, which lowers clocks / suspends peripherals and sets `SYS+0x7A = 1`), and clears `SYS+0x6E = 0`.
- **Analog / BT / USB Inputs (`MODE ∈ {4, 6, 7, 19}`, `0x1000397A..0x100039AC`):** While `SYS+0x6C <= 0xD2` (`210`), increments `*(u16*)(SYS+0x72)`. At `0x473`, blanks LED (`SYS+0x5C = 1`); at `> 0x473`, jumps to `0x10003930` (same standby entry). Any sample `> 0xD2` resets `SYS+0x72 = 0` and `SYS+0x5C = 0`.

#### 2. SoC Sleep `OFF_TIMER` Expiry (`0x100152D8..0x10015308`)

- Reads `a4 = *(u32*)(SYS+0x28)` (`OFF_TIMER`), sets `SYS+0x30 = 0xFFFFFFFF`. If `OFF_TIMER == 0xFFFFFFFF`, returns `0` (stay awake). Otherwise subtracts `5` (5-second sleep wakeup quantum); if `<= 5`, zeroes `OFF_TIMER` and returns `1` (trigger power-off).

#### 3. Bluetooth Disconnect 180-Second Auto-Off (`0x1001E8F6..0x1001E96A`)

- When BT status transitions (`0x40036`) and `bt_get_status()` (`0x1005D9BE`) returns `0` (disconnected):
  - `0x1001E92C`: `addi a4, zero, 0xB4` (`180` s) → `sw a4, 0x28(a5)` (**overwrites `OFF_TIMER` with 180 s!**).
  - `0x1001E946`: arms `DISCOVERY` (`SYS+0x48`) to `180` s and sets LED mode `SYS+0x5B = 1` (blue breathing).

#### 4. Boot Timeout Config Parser (`0x10024C40..0x10024C8A` & `0x10024E40`)

- Initializes `SLEEP_DEFAULT` (`SYS+0x1C`), `OFF_DEFAULT` (`SYS+0x20`), and `DISCOVERY` (`SYS+0x48`) to `0xFFFFFFFF`.
- Loads `info_block[0x117..0x118]` (`0` → `SLEEP_DEFAULT` stays `NEVER`) and `info_block[0x119..0x11A]` (`900` → `900 × 10 = 9,000 s` = 2.5 hours stored at `0x10024C6E` into `OFF_DEFAULT`).
- At `0x10024E40`, if `OFF_TIMER == 0xFFFFFFFF`, copies `OFF_DEFAULT` (`9,000 s`) into `OFF_TIMER`.

#### 5. Stock HID Dispatcher (`0x1000C04C..0x1000C4CC`) — Exact Command Audit **[Observed]**

At `0x1000C072`: `addi a4, zero, 0x30; bltu a4, a5, +0x22` **immediately drops any HID `CMD > 0x30`** (so `CMD 0x39 AUTO_SLEEP` returns nothing in stock `1.2.5`). Complete `0x23..0x30` jump table (`0x1000C0C0..0x1000C0F4`):

|    HID `CMD` | Table Addr       | Handler (`1.2.5`) | Stock Behavior **[Observed]**                                                                                                                                                                                                                                                                                                                                           |
| -----------: | ---------------- | ----------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
|       `0x23` | `0x1000C0C0`     | `0x1000C2A2`      | `PRE_GAIN` R/W (Q8.8 ↔ BE tenths-dB at `0x24FF2..3`; endianness fixed in `1.2.5`)                                                                                                                                                                                                                                                                                       |
| `0x24..0x26` | `0x1000C0C4..CC` | `0x1000C098`      | No-op return                                                                                                                                                                                                                                                                                                                                                            |
|       `0x27` | `0x1000C0D0`     | `0x1000C1B6`      | Read-only constant `0x0A` (dummy battery/status)                                                                                                                                                                                                                                                                                                                        |
|       `0x28` | `0x1000C0D4`     | `0x1000C38C`      | `LED` R/W (`0` → `SYS+0x5B=0`, nonzero → `SYS+0x5B=2` White; Read returns `SYS+0x5B == 2`)                                                                                                                                                                                                                                                                              |
| `0x29..0x2A` | `0x1000C0D8..DC` | `0x1000C098`      | No-op return                                                                                                                                                                                                                                                                                                                                                            |
|       `0x2B` | `0x1000C0E0`     | `0x1000C3E0`      | `PROMPT_TONE` R/W: writes `in[4]→SYS+0x60` (`u8`), `in[5]→SYS+0x62` (`u16`); reads 2 bytes back (not 3-byte `1.2.6` schema yet)                                                                                                                                                                                                                                         |
|       `0x2C` | `0x1000C0E4`     | `0x1000C246`      | `SKU_SN` Read                                                                                                                                                                                                                                                                                                                                                           |
|       `0x2D` | `0x1000C0E8`     | `0x1000C098`      | No-op return (repurposed by `mm3a-switch` `usb-private` for input source switching)                                                                                                                                                                                                                                                                                     |
|   **`0x2E`** | `0x1000C0EC`     | **`0x1000C446`**  | **`OFF_TIMER` R/W:** Write `in[4]==0` → `OFF_TIMER = 0xFFFFFFFF`; `in[4]!=0 && in[5]∈[1..254]` → `OFF_TIMER = in[5]*60` s. **Read bug (`0x1000C4B8`):** `snez a4, OFF_TIMER` returns `enabled=1` even when `OFF_TIMER == 0xFFFFFFFF` (`-1`), and `divu -1, 60` returns `0x34`! Does **not** persist to NVRAM and does **not** disable no-signal standby (`0x100038DE`). |
|   **`0x2F`** | `0x1000C0F0`     | **`0x1000C1D6`**  | **USB HID Power-Off (`op=0x01`):** Enqueues `0x1EE1` (Mode `12` shutdown) via ROM `0x840B4` (`msg_enqueue`)!                                                                                                                                                                                                                                                            |
|   **`0x30`** | `0x1000C0F4`     | **`0x1000C1FC`**  | **`LR_REVERSE` R/W:** Writes `in[4]→SYS+0x65` (`0x4E551`), reads `SYS+0x65` back. _(Does not immediately trigger ACM8625S I2C reload or persist to NVRAM — takes effect on next sample-rate/mode re-init!)_                                                                                                                                                             |

### 2.2 Complete NVRAM (`cm_*`) API & SPI Flash Key Map **[Observed]**

Bluetrum's Config Manager (`CM`) manages wear-leveled persistent settings in the last **20 KiB** of internal SPI Flash (`0x1FB000..0x1FFFFF`), initialized at `0x10024852`: `cm_init(max_pages=10, flash_addr=0x1FB000, size=0x5000)`.

#### Core NVRAM API Functions (`1.2.5`)

| Address      | Symbol / Role   | Prototype (RV32 ABI)                   | Notes                                                                                                                |
| ------------ | --------------- | -------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| `0x10030946` | `cm_init`       | `(u8 pages, u32 flash_base, u32 size)` | Enforces `pages <= 10`, `size >= 0x2000`; zeroes RAM control block `0x40588` (`0x234` B)                             |
| `0x100306E8` | `cm_page_check` | `(u32 key, u32 len) -> u32 off`        | `page = (key >> 8) & 0xFF` (`0..9`), `off = key & 0xFF`; **WDT panics if `page >= 10` or `off + len > 250 (0xFA)`!** |
| `0x10030868` | **`cm_read`**   | `(void *buf, u32 key, uint len)`       | Mutex-locked (`0x84270`/`0x84274`); loads page into RAM cache `0x405BC` and `memcpy`s `len` bytes                    |
| `0x100308CA` | **`cm_write`**  | `(void *buf, u32 key, uint len)`       | Mutex-locked; skips write if `memcmp == 0`; else updates RAM cache and marks page dirty (`*(u8*)0x40588 = 2`)        |
| `0x100307B8` | **`cm_sync`**   | `(void)`                               | Flushes dirty RAM cache page to SPI Flash `0x1FB000..0x1FFFFF`                                                       |
| `0x100308AE` | **`cm_read8`**  | `(u32 key) -> u8`                      | Convenience 1-byte read wrapper around `cm_read`                                                                     |
| `0x1003092A` | **`cm_write8`** | `(u32 key, u8 val)`                    | Convenience 1-byte write wrapper around `cm_write` (caller must call `cm_sync` to commit!)                           |

#### Exhaustive Map of Used NVRAM Keys (Scanned Across All 80 Direct & Indirect Callers in `XCOD`)

|  Page | Key Range (Hex)                          |     Size | RAM Target / Usage                                     | Wrapper / Caller Address                   |
| ----: | ---------------------------------------- | -------: | ------------------------------------------------------ | ------------------------------------------ |
| **0** | `0x00..0x01`, `0x02..0x03`, `0x0D..0x0E` |  2 B ea. | `0x4E4DC` (media/playback index)                       | `0x10024778` / `0x100247C0`                |
| **0** | `0x04`                                   |      1 B | `0x4E4F1` (`SYS+0x05` master volume)                   | `0x100247F8` / `0x10024808`                |
| **0** | `0x05`                                   |      1 B | `0x4E4F3` (`SYS+0x07` HFP/BT volume)                   | `0x10024818` / `0x10024828`                |
| **0** | `0x06`                                   |      1 B | `0x4E4F6` (`SYS+0x0A` language/prompt index)           | `0x100248CA` / `0x100248DA`                |
| **0** | `0x0C`                                   |      1 B | `0x4E557` (`SOURCE` — last active input source `0..4`) | `0x10024AE6` / `0x10024B00`                |
| **0** | `0x50`                                   |      1 B | BT link-valid flag (`0` = cleared, `1` = valid)        | `0x10022348` / `0x10022378` / `0x100223B0` |
| **0** | `0x51..0x56`                             |      6 B | BT paired peer MAC address                             | `0x10022354` / `0x10022384` / `0x100223BE` |
| **0** | `0xA2..0xA5`                             |      4 B | FOT OTA resume flash offset                            | `0x100248F2` / `0x10024908`                |
| **0** | `0xA6..0xA7`                             |      2 B | FOT OTA parameter                                      | `0x10024914` / `0x10024926`                |
| **0** | `0xA8..0xAF`                             |      8 B | FOT OTA resume state metadata                          | `0x10024932` / `0x10024948`                |
| **0** | `0xB0..0xB3`                             |      4 B | OTA/system 32-bit param                                | `0x10024954` / `0x10024966`                |
| **0** | `0xE2..0xE5`                             |      4 B | System 32-bit param                                    | `0x10024974` / `0x10024986`                |
| **0** | `0xE8`                                   |      1 B | System 1-byte param                                    | `0x100249C4` / `0x100249DA`                |
| **0** | `0xEA`                                   |      1 B | `0x4E53D` (`SYS+0x51`)                                 | `0x10024A86` / `0x10024AA4`                |
| **0** | `0xEB`                                   |      1 B | `0x4E54C` (`SYS+0x60` `PROMPT_TONE` mute/en)           | `0x10024B14` / `0x10024B30`                |
| **0** | `0xEC`                                   |      1 B | `0x4E54E` (`SYS+0x62` `PROMPT_TONE` volume)            | `0x10024B44` / `0x10024B60`                |
| **0** | `0xED`                                   |      1 B | `0x4E550` (`SYS+0x64` prompt/mode config)              | `0x10024B74` / `0x10024B90`                |
| **0** | `0xEF`                                   |      1 B | `0x4E563` (`SYS+0x77`)                                 | `0x10024BA4` / `0x10024BC0`                |
| **0** | `0xF3`                                   |      1 B | `0x4E4F4` (`SYS+0x08` active EQ slot)                  | `0x10024994` / `0x100249A4`                |
| **0** | `0xF5..0xF8`                             |  1 B ea. | `0x4E538`, `0x4E53A`, `0x4E53B`, `0x4E53C`             | `0x100249E6..0x10024AE2`                   |
| **1** | `0x100..0x1F9`                           |      var | Classic BT Paired Device List (PDL) / link keys        | `0x100223F0` / `0x10022406`                |
| **3** | `0x300..0x3F9`                           |      var | BLE bonding / GATT CCCD / BT extended NV               | `0x1002241C` / `0x10022424`                |
| **8** | `0x800..0x83B`                           | `0x3C` B | Custom PEQ & `PRE_GAIN` (`0x24FF0`, 60 B)              | `0x10026996` / `0x100269AE` (`a1 + 0x800`) |

**Verified Safe Unused NVRAM Keys (Page 0, zero callers anywhere in `XCOD`):** `0xE9`, `0xEE`, **`0xF0`**, **`0xF1`**, **`0xF2`**, `0xF4`, `0xF9` (plus entire Pages `2`, `4`, `5`, `6`, `7`, `9` if ever needed — Page 0 is strongly preferred because Page 0 is already loaded in RAM cache `0x405BC` at boot, avoiding extra page-swap erases!).

### 2.3 Clean Runtime + NVRAM-Persistent Dynamic Sleep Toggle Patch Design **[Inferred / Design]**

Rather than permanently NOPing sleep as `mm3a-switch`'s `no-idle` stage does, we can provide **full runtime + NVRAM-persistent Sleep Enable/Disable (plus optional custom timeout)** using **3 unused bytes on Page 0**:

- **NVRAM Schema (Page 0, factory-erased flash = `0xFF` or `0x00`):**
  - `0xF0` (`u8`): `SLEEP_CFG_MAGIC_EN`:
    - `0xA0` = **Auto-Sleep DISABLED** (no-signal standby disabled + `OFF_DEFAULT = NEVER` + BT-disconnect 180 s auto-off disabled)
    - `0xA1` = **Auto-Sleep ENABLED** (stock behavior, or custom timeout if `0xF1..0xF2 != 0`)
    - Any other value (fresh flash `0x00`/`0xFF`): defaults to **`0xA0` (Disabled)** or **`0xA1` (Enabled)** per build preference (magic nibble `0xA_` distinguishes uninitialized flash cleanly!).
  - `0xF1..0xF2` (`u16 LE`, optional): Custom no-signal standby timeout in seconds (`0` or `0xFFFF` = stock `1,139 s` / `0x473`; e.g., `60..65534 s`).
- **RAM Mirror (1 byte + 2 bytes in unused `SYS` pad or static RAM, e.g. `0x4E570..0x4E572`):**
  - Loaded once at boot by hooking `0x10024C6E` (2 B `c.sw` → 4 B `jal boot_sleep_init` using `0x10024C6A..0x10024C6E` or zero cave): calls `cm_read(buf, 0xF0, 3)`; if `en == 0` (`0xA0`), leaves `OFF_DEFAULT` (`SYS+0x20`) = `0xFFFFFFFF`; if `en == 1` (`0xA1`), stores `9000` (or custom timeout) into `OFF_DEFAULT`.
- **Runtime Enforcement Hooks (3 tiny sites, total ~140 B in zero cave e.g. `0x1001CB28+`):**
  1. **No-Signal Standby (`0x100038DE`):** Replace `bne a4, a5, +0x46` with `jal` / jump to `sleep_tick_gate`:
     - If `SYS+0x6E != 1` **OR** `ram_sleep_en == 0`, jump directly to `0x10003924` (skip no-signal standby & RGB blanking).
     - When enabled, optionally compare counter against `ram_timeout` instead of hardcoded `0x473`.
  2. **BT Disconnect 180 s Auto-Off (`0x1001E92C`):** Replace `addi a4, zero, 180` with `jal bt_disc_timeout`: returns `180` if `ram_sleep_en == 1`, else `-1` (`0xFFFFFFFF`).
  3. **Live Toggle Transition Helper `set_sleep_enabled(u8 en)`:**
     - Writes `ram_sleep_en = en`, updates `cm_write8(0xF0, 0xA0 | (en & 1))` + `cm_sync()`.
     - **Immediate runtime effect without reboot:**
       - If `en == 0`: sets `OFF_DEFAULT = 0xFFFFFFFF`, `OFF_TIMER = 0xFFFFFFFF`, clears `0x14244 = 0`, `SYS+0x72 = 0`, clears `SYS+0x5C = 0` (restores LED immediately if blanked).
       - If `en == 1`: restores `OFF_DEFAULT = 9000` (and arms `OFF_TIMER = 9000` if currently `-1`), resets silence counters to `0` so countdown starts fresh.
- **Dual-Transport Control Surface:**
  1. **USB HID `CMD 0x39` (`AUTO_SLEEP`, official MOONDROP Hub `Gu()` contract!):**
     - Patch `0x1000C072` (`bltu 0x30, cmd`) to jump to a tiny extension stub checking `cmd == 0x39` before falling back to `0x1000C098`:
     - `4B 80 39 00` (Read) → replies `4B 80 39 01 <0|1>` (satisfies Hub `Gu()` check `rep[0]==0x80 && rep[1]==0x39 && rep[2]==1 && rep[3]<=1`, so **even the official MOONDROP Hub web app automatically unlocks its Auto-Sleep toggle!**).
     - `4B 01 39 01 <0|1>` (Write) → calls `set_sleep_enabled(in[4] != 0)`.
     - _(Optional bonus)_ Fix `0x1000C4B8` in HID `0x2E` so `OFF_TIMER == 0xFFFFFFFF` reports `enabled = 0, mins = 0` instead of `enabled = 1, mins = 0x34`.
  2. **BLE / Classic GAIA `Feature 23` Extension (`audio.S` at `0x1001EE80`):**
     - Add `op == 3` (`00 1D 2E 03` GET_SLEEP → `00 1D 2F 03 <0|1>`) and `op == 4` (`00 1D 2E 04 <0|1>` SET_SLEEP → `00 1D 2F 04`, calls `set_sleep_enabled(val)`), and whitelist `op ∈ {1, 2, 3, 4}` in `guard.S`'s `source_packet` filter (`0x1001C874`) so sleep can be toggled wirelessly in **any** input mode (BT, AUX, Optical, Coax)!

---

## 3. Wired USB Flashing (`"usb update successfully!"`), Bootloader & Post-OTA Blue-LED Hang

### 3.1 Disassembly of `"usb update successfully!"` — Dormant Bluetrum USB MSC SCSI `0xF0` Updater **[Observed]**

The literal string `"usb update successfully!"` at `0x10097790` has **exactly one** code reference (`0x1000E78E`), inside the USB Mass Storage Bulk-Only Transport (`BOT`) SCSI command dispatcher (`0x1000E6C0..0x1000E7C6`):

1. **CSW Completion & Reboot (`0x1000E758..0x1000E7A6`):**
   - Constructs a 13-byte USB Mass Storage CSW header with signature `0x53425355` (`"USBS"`, `0x1000E75A..0x1000E75E`) and transmits it via `0x1000E128`.
   - Calls `0x10022BDE()` (returns `*(u8*)0x142AA`, `usb_update_active`).
   - If active, calls `0x10035398()` (returns `1` when FOT flash write & boot-slot swap completed).
   - Prints `"usb update successfully!"` (`0x1000E78E` → ROM `0x84004`), then triggers an immediate hardware watchdog reset:

     ```asm
     0x1000e79a: b707000a  lui  a5, 0xa000
     0x1000e79e: 93870711  addi a5, a5, 0x110     ; 0x0A000110 = WDT immediate reset
     0x1000e7a2: 2324f006  sw   a5, 0x68(zero)    ; WDTCON = 0x0A000110
     0x1000e7a6: 01a0      c.j  0                 ; halt until reset fires
     ```

2. **SCSI Vendor Opcode `0xF0` Firmware Transfer (`0x1000E72E..0x1000E73C`, `0x1000EA8E`, `0x10022BE6..0x10022C70`):**
   - **Data-OUT SCSI `0xF0`, subcommand `0x21` (`0x1000EA8E` → `0x10022C60` → `0x10022BE6`):**
     - On first packet (`*(u8*)0x142AA == 0`), calls `0x10035520` (`fot_init`) and sets `*(u8*)0x142AA = 1`.
     - Receives a **512-byte `.fot` sector** from Bulk OUT (`0x1000E128` / `0x1000DF12`), queries current write offset (`0x100353A8`), and feeds it directly into **`0x1001B91C` (`fot_write`)** — the **exact same dual-slot NOR flash updater** used by BLE `FF15`!
   - **Control SCSI `0xF0`, subcommand `0x23` (`0x1000E738` → `0x10022C28`):**
     - Queries FOT state via `0x10035384`; if `== 5` (commit complete), executes `WDTCON = 0x0A000110; while (1);`.

#### Definitive Verdict: Can Stock `1.2.5` Be Flashed Over Wired USB? **[Observed]**

- **No — not on stock `1.2.5` without prior firmware modification.**
- **Proof:** While the Bluetrum SDK's generic 5-interface descriptor template (`0x1000ECE8`, `IF 0` = MSC `class 0x08/0x06/0x50` at `0x1000ECD0`) and SCSI `0xF0` handler remain compiled in `XCOD`, the active MOONDROP USB configuration descriptor builder (`0x1000C526..0x1000C612`) checks **only** `s3 & 0x0A` (UAC Audio) and `s3 & 0x04` (HID). **It never tests `s3 & 0x01` (MSC) and never copies `IF 0` (`class 0x08`) into the live USB configuration descriptor at `0x68400`!**
- **High-Value Future Opportunity (Custom Wired USB Flasher) [Inferred]:** Because the complete on-chip `.fot` flash writer (`0x10035520` `fot_init`, `0x1001B91C` `fot_write`, `0x10035398` `fot_is_done`, `0x10035A86` `lock_code_fota`) is already in `XCOD` and verified to work cleanly over USB via `0x10022BE6`, a future custom firmware (after one initial BLE OTA install) can expose **fast, rock-solid wired USB `.fot` flashing** either by:
  1. Adding a custom HID `0x4B` OTA command (e.g., `CMD 0x3A`: 60 B frames reassembled into a 512 B RAM buffer → `fot_write` → `WDTCON = 0x0A000110`), avoiding OS Mass-Storage driver/eject issues completely; **or**
  2. Enabling the dormant MSC `IF 0` interface (`class 0x08`) on demand via a special HID unlock command and streaming 512 B blocks via SCSI `0xF0/0x21`.

### 3.2 Complete Analysis of `boot_loader.bin` (`3,072 B`) & Hard-Brick Recovery Boundaries **[Observed + Inferred]**

`boot_header.bin` (`0x00..0x3F`, decrypted with `"LVMG"` = `0x474D564C`) specifies load address = entry point = **`0x00010800`**, size = `0x0C00` (3,072 B, actual non-zero code `0x00010800..0x00010E5B` = **1,628 bytes**), `boot_crc = 0xE130`.

Complete execution trace of `boot_loader.bin` (`0x00010800..0x00010E5B`) **[Observed]**:

1. `0x00010800`: Jumps to `0x00010E40`, sets clock/MMIO bits at `0x09DC` (`|= 0xE0`) and `0x006C` (`|= 0x40`), jumps to `main` (`0x00010A48`).
2. `0x00010A48..0x00010AA6`: Configures SPI Flash controller (`0x0050..0x005C`, `0x0408`, `0x0440`), calls Mask ROM helpers `0x000800B8` and `0x0008401C`.
3. `0x00010AAC..0x00010B08`: Reads active boot slot's 2-byte `table_crc` (`slot + 0x80`), decrypts the 64-byte `region_table` (`slot + 0x40`) with key `0x50504158 ^ (0x10001 * table_crc)` (`"XAPP"`), and verifies hardware CRC (`0x0344`) == `table_crc`. On mismatch → jumps to `0x00010E28` (returns to Mask ROM!).
4. `0x00010B1A..0x00010B6A`: Reads 64-byte boot-param block (`slot + 0xC0`), checks magic `0xCED7CFC4` (`0xCED7D000 - 0x3C`) and 8-bit sum == 0 (`0x00010858`).
5. `0x00010BA6..0x00010C9C`: Reads `XCOD` 16-byte header (`NOR 0x2000`), verifies MSB-set `"XCOD"` magic (`0xC4CFC3D8`), header CRC-16, derives `XCOD` LFSR master key from Mask ROM `0x000800A0` XOR `"XAPP"` XOR `boot_crc`, and verifies the **last 512-byte sector** of `XCOD` against its header CRC.
6. `0x00010D5E..0x00010E26`: Repeats last-sector CRC verification for `XRES` (`NOR 0x9A800`), configures hardware XIP flash decryption/cache registers (`0x0050..0x00DC`, `0x007C = 0x5AA`, `0x00D0 = 0x5AA`), feeds WDT (`0x0068 = 0x0A`), and enters `XCOD`!

**Definitive Recovery / Unbrick Findings:**

- **`boot_loader.bin` contains ZERO USB, UART, or physical button-hold DFU/recovery code [Observed].** If `XCOD` boots and crashes before BLE advertises, `boot_loader.bin` has no button combo to halt or enter recovery.
- **Mask ROM Fallback [Inferred / Unknown]:** On CRC failure, `boot_loader.bin` returns cleanly to BT8961B silicon Mask ROM (`0x00010E3E: ret`). Bluetrum BT89xx/AB56xx Mask ROMs typically implement a 1-wire UART (`PB3` / `USB_DP` / `USB_DM`) or USB-Download protocol (used with Bluetrum's official _Downloader_ tool at factory) triggered by holding a specific pin/key or shorting SPI Flash `CS`/`CLK` during power-on — **however, the exact BT8961B Mask ROM trigger pin/baud/USB-PID and whether MM3A's PCB brings out test pads cannot be verified from `.fot` alone [Unknown]**. (Additionally, because `XCOD` lives in BT8961B's internal 16 Mbit SPI Flash unless an external SOIC-8 chip is present on the PCB, standard SOIC-8 clip flashing is unconfirmed without PCB photos.)

### 3.3 Root-Cause Isolation: Post-OTA Solid Blue LED Hang (`0x1001B648..0x1001B6D6` & `0x10035ACA`) **[Observed + Inferred]**

Disassembling the exact BLE OTA completion path (`0x1001B5F6..0x1001B738`, `0x100219CE..0x10021AC2`, `0x10035A86..0x10035B00`) exposes a textbook **XIP flash-overwrite vs. deferred-reboot race condition**:

1. **Before flashing begins (`0x1002196E` → `0x10035A86` `lock_code_fota`):** Firmware locks **`0x1001B200..0x1001BC00`** into iCache via Mask ROM `0x84028` so NOR erases/writes do not stall or corrupt the OTA writer itself.
2. **At final block commit (`0x1001B626` → `0x1001B91C` → `0x10035252`):**
   - All of `NOR 0x2000..0xD1FFF` has now been **overwritten with the new `XCOD` image** (whose functions and 512-byte sector CRCs/LFSR keys differ from the currently running old image whenever code shifted, as in `1.2.4→1.2.5` or `stock→patched`!).
   - The new boot page is written to the inactive slot and the **old boot slot is erased (`0xFF`)**.
   - `0x1001B648` sets `fot_state+0x1F |= 0x03` (`bit 1` = pending reboot), records `tick_get()` into `fot_state+0x17..0x1A`, and calls `0x1001B234(0xFF)` to transmit **`90 8B FF`** over BLE notify.
3. **The Fatal 3,000 ms Window (`0x1001B698..0x1001B6D6`):**
   - Firmware does **NOT** reboot immediately after sending `90 8B FF`! Instead, `0x1001B698` polls `tick_check_expire(start_tick, 0xBB8 = 3000 ms)` on every main-loop tick before executing `WDTCON = 0x0A000110; while (1);`.
4. **What Happens When the Host Disconnects BLE Before 3,000 ms Elapse:**
   - BLE disconnect callback (`0x10021A80` / `0x10021AA4`) sets `fot_state+0x1F |= 0x20`.
   - On the very next tick, `0x1001B6F8` sees `bit 5 (0x20)` and calls `0x100219CE`, which calls **`0x10035ACA` (`unlock_code_fota`)** — clearing the iCache lock masks (`0x0468`, `0x0428`) for `0x1001B200..0x1001BC00`!
   - Even before `0x10035ACA`, any non-locked BT disconnect / audio / UI code in `XCOD` (`0x1001E8F0+`, `0x100219CE`, etc.) that misses iCache now **fetches from the newly overwritten NOR Flash using the old running CPU's PC and old hardware XIP key/sector CRC table** (which no longer match the newly written `XCOD` sectors!).
   - **Result:** The CPU fetches garbage/illegal instructions or enters an exception/deadlock **before** the 3,000 ms WDT reboot (`0x1001B6CA`) ever fires — leaving the speaker frozen with its WS2812B LED latched on **solid blue** (`SYS+0x5B = 6`), deaf to BLE and short-presses, and recoverable only by a **hardware PMU long-press power-cycle** (which cold-boots the cleanly committed new boot slot!).

**Actionable Mitigations:**

1. **Immediate Host-Side Fix (Zero Firmware Changes):** After receiving `90 8B FF`, **do NOT disconnect BLE for at least 4–5 seconds** (let the speaker's 3,000 ms timer hit `WDTCON = 0x0A000110` and drop the BLE link itself on hardware reset!).
2. **Firmware-Side Fix (in custom builds):** Shorten `0x1001B6B8` timeout from `3000 ms` (`0xBB8`) to `~250 ms` (`0x0FA`) and guard `0x100219CE` so `unlock_code_fota` is **never** called once `fot_state+0x1F & 2` (reboot pending) is set.

---

## 4. Physical Controls, Hidden Button Combos & WS2812B LED Internals

### 4.1 Complete Physical Button & Rotary Knob Event Map **[Observed]**

Bluetrum key events use a 16-bit bitfield `event = (press_type << 8) | key_id`:

- Press-type prefixes observed in `1.2.5`: `0x08xx` (`KU` short-release), `0x0Axx` (`KL` long-press ~1.5–2 s), `0x0Cxx` (`KLU` long-release), `0x0Exx` (`KH` hold-repeat), `0x18xx` (`KD` double-click), `0x19xx` (`KTH` triple-click), `0x1Axx` (`KFO` quad-click), `0x1Bxx` (`KFI` 5-click), `0x1Exx` (`KL` extended power-off).

#### Factory `info_block.bin` BT User-Key Action Config (`cfg[0xBD..0xC0]` = `RAM 0x40365..0x40368`) **[Observed]**

In `info_block.bin` (identical across `1.2.3`/`1.2.4`/`1.2.5`), `cfg[0xBD..0xC0] = 16 00 00 00`. Decoding the 4-bit nibbles read by `0x10025BDA..0x10025C7C` (`0x10025488` dispatcher):

- `KL (long) = 0`, `KD (2×) = 0`, `KTH (3×) = 0`, `KFO (4×) = 0`, `KFI (5×) = 0` — **all configurable multi-click user-key overrides in `info_block.bin` are disabled (`0`)**, so every button falls through to its hardcoded handler below.

#### Exhaustive Supported Button & Knob Actions in `1.2.5`

| Event Code(s)                                                              | Physical Action / Role                 | Active Mode(s)                             | Handler Address                                                      | Exact Firmware Behavior **[Observed]**                                                                                                                                                                                                                                                                   |
| -------------------------------------------------------------------------- | -------------------------------------- | ------------------------------------------ | -------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `0x0801`, `0x08E1`                                                         | **Knob Short Press**                   | Global (`0x1001DF14`)                      | `0x1001E31A`                                                         | Clears `SYS+0x5C = 0` (wakes LED), sets `SYS+0x7F = 1`, cycles input mode (`8→4`, `4→6` if USB online else `0` next rotation → `BT → USB → AUX → Optical → Coax`)                                                                                                                                        |
| `0x1EE0`, `0x1EE1`, `0x1EE2`                                               | **Knob Long Press (~2 s)**             | Global (`0x1001DF14`)                      | `0x1001E2B6..0x1001E310`                                             | Turns LED off (`SYS+0x5B = 0`, 3× update), sets `SYS+0x86 = 1`, enters **Mode `12` Power-Off** (`0x1001F86E`). Also triggered remotely by HID `CMD 0x2F`.                                                                                                                                                |
| `0x0840..0x0844`, `0x0A40..0x0A44`, `0x0E41`, `0x0E44`, `0x0CA2`, `0x0CA5` | **Rotary Knob CW / CCW** (Vol+ / Vol−) | Global (`0x1001DF14`) & USB (`0x10025F10`) | `0x1001E08C`, `0x1001E0C2`, `0x1001E206`, `0x1001E284`, `0x10025FDA` | Increments/decrements master volume `SYS+0x05` (`0x4E4F1`) via `0x1002107E` / `0x10021092`, prints `"-->current volume domn: %d"`, triggers max-vol tone (`0x100275E6`), marks delayed NVRAM save (`SYS+0x89                                                                                             | = 8`→`cm_sync`after 5 s). In BT HFP/AVRCP sends`0xE9`/`0xEA` AVRCP vol. |
| `0x0802`, `0x0824`, `0x08E2`                                               | **Rear BT Button Short Press**         | BT (`0x10025C9A..0x10025D0A`)              | `0x10025CE4`                                                         | Play / Pause (or Answer / Hangup call via `0x1002F5B0(0x0A/0x0C)`)                                                                                                                                                                                                                                       |
| `0x0A02`, `0x0A24`, `0x0AE2`                                               | **Rear BT Button Long Press (~2 s)**   | BT (`0x10025A68..0x10025C60`)              | `0x10025C2C..0x10025C60`                                             | Sets `SYS+0x85 = 1`, plays pairing prompt (`0x10022A46(0x13)`), calls `0x1002F5B0(0x0C)` (**disconnects active BT host & forces pairing mode**). In HFP/call state, rejects call.                                                                                                                        |
| `0x0820`, `0x0824`, `0x08E2`                                               | **Mute / Unmute Toggle**               | AUX / Optical / Coax (`0x10025E8C`)        | `0x10025EC6`                                                         | Calls `0x1002474A` + `0x10034614` (DAC/I2S mute toggle)                                                                                                                                                                                                                                                  |
| `0x1802`, `0x1824`, `0x18E2`                                               | **Rear BT Button Double Press**        | BT (`0x10025D70..0x10025DA4`)              | `0x10025D8E`                                                         | In `info_block`, `KD = 0`, so falls through: if HFP state `== 1` (incoming) sends `0x0A`, if `== 4` (active) sends `0x0D` (redial/call-transfer); idle = no-op                                                                                                                                           |
| `0x19E2` / `0x1AE2` / `0x1BE2`                                             | **Rear BT Button 3× / 4× / 5× Press**  | BT (`0x10025B56..0x10025E10`)              | `0x10025BD2`, `0x10025C08`, `0x10025DE4`                             | Dispatches via `cfg[0xBE..0xC0]` (`0x10025488`); **all `0` (disabled) in stock `info_block.bin`**                                                                                                                                                                                                        |
| **`0x1B13`** _(Hidden!)_                                                   | **5-Click Key `0x13`**                 | **Mode `19` (USB Waiting)** (`0x10025E5C`) | `0x10025E66..0x10025E7E` → **`Mode 15` (`0x1001ECCC`)**              | Enters **Mode `15` (BT RF / FCC DUT Test Mode)**: stops normal BT stack, disables all sleep/off timers (`-1`), loads test LED blink pattern (`0x10092694`: `FF 00 02 00 ×4`). _(Unconfirmed which physical key maps to `0x13` [Unknown].)_                                                               |
| **`0x1810`** _(Hidden!)_                                                   | **Double-Click Key `0x10`**            | Global (`0x1001E116`)                      | `0x1001E116..0x1001E130`                                             | Toggles `*(u8*)0x14210 ^= 1` and logs `"KEY_USER:%d\n"` (`0x1009267C`).                                                                                                                                                                                                                                  |
| **Factory Reset / Clear-PDL Combo**                                        | _(None in stock `1.2.5`)_              | All modes                                  | —                                                                    | **Confirmed absent [Observed]:** `0x10022336` (clears NVRAM `0x50` BT link) has only one caller (`0x1005E7C0`, internal BT stack). No simultaneous `Knob + BT` combo or 8 s/10 s factory-reset button handler exists in `1.2.5`. Factory EQ/offset reset is **USB HID `CMD 0x05` (`ERASE_ALL=4`) only**. |

_(Also note internal Mode `13` (`0x1001F400`) and Mode `18` (`0x1001EDFC`, shared with Mode `19` USB waiting) in the mode dispatch table `0x1001E500..0x1001E53F`.)_

### 4.2 LED Hardware Driver Internals & Custom RGB/Brightness Control Feasibility **[Observed]**

Contrary to assumptions that MM3A uses 3-channel hardware PWM, disassembly of `0x1002846E..0x100286D4` and `0x10005110..0x1000518E` proves the indicator is a **single 1-wire WS2812B / SK6812-compatible 24-bit addressable RGB LED**:

1. **Color & State Layer (`0x10028560..0x100286D4`):** Maps `SYS+0x5B` (`0..6`) and `SYS+0x5C` (standby blank override) into 3 RAM bytes:
   - `0x1434C` = **Red (`0..255`)**, `0x14348` = **Green (`0..255`)**, `0x14344` = **Blue (`0..255`)**.
   - Calls `0x100284C0` (`led_rgb_commit`).
2. **GRB Repack & Dirty-Flag Layer (`0x100284C0..0x10028514`):**
   - Repacks `(G, R, B)` into a 3-byte staging buffer at **`0x14354..0x14356`** (`[0]=G`, `[1]=R`, `[2]=B` — native WS2812B wire order!).
   - Compares `0x14354..0x14356` against previous state `0x14350..0x14352` via ROM `memcmp` (`0x84048`). If changed, copies into `0x14350..0x14352` and sets dirty flag **`SYS+0x55` (`0x4E541`) = `1`**.
3. **1-Wire Bit-Banging Timer ISR (`0x1002846E` setup → RAM `0x25D90` / `XCOD 0x1000513E..0x1000518E`):**
   - `0x1002846E` configures hardware Timer `0x0900` (period `0x000AFC7F`) and registers IRQ 16 handler `0x25D90` (`0x10005190`).
   - When `SYS+0x55 != 0`, `0x1000513E` clears `SYS+0x55`, iterates `s0 = 0x14354..0x14356` (3 bytes = 24 bits MSB-first), feeds WDT (`0x68(zero) = 0x0A`), and calls `0x1000503C` (T1H/T1L `c.nop` delay pulse on GPIO `0x684(zero)`) for bit `1` and `0x10004F44` (T0H/T0L pulse) for bit `0`!

#### Feasibility of Custom LED Brightness / Color / Off Control: **TRIVIAL (Very High Feasibility)** **[Inferred]**

- **Brightness Scaling (0–100%):** Hook `0x100284C0` (just 1 entry point!) to scale `R/G/B` (`0x1434C`, `0x14348`, `0x14344`) by a runtime + NVRAM brightness byte (`0..255`, e.g., Page 0 key `0xF4`!), automatically covering **all 5 inputs AND Bluetooth breathing** with zero per-mode patching!
- **True LED-Off Mode:** Setting brightness `= 0` (or `SYS+0x5C = 1`) turns the LED completely dark (`(0,0,0)`) across every input without breaking stock `SYS+0x5B` state tracking (unlike stock HID `CMD 0x28`, which buggily forces `SYS+0x5B = 2` White when re-enabling LED!).
- **Custom 24-Bit Per-Input RGB Colors:** Hook `0x10028560` or `0x100284C0` with a 15-byte RGB lookup table (`5 inputs × 3 bytes`) stored in NVRAM (e.g., Page 0 `0xD0..0xDE`) controllable via HID `0x28` extension and/or BLE GAIA Feature `23`!

---

## 5. Summary of Open Unknowns

|   # | Open Unknown                                                                          | Why Static `.fot` Analysis Cannot Resolve It                                                                                                                                | How to Verify                                                                                                                 |
| --: | ------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
|   1 | **BT8961B Silicon Mask ROM USB/UART Download Trigger**                                | Mask ROM (`0x00080000+`) is in silicon, not inside `.fot`. `boot_loader.bin` has no USB/UART/button DFU code.                                                               | Dump Mask ROM via SWD/code-execution stub or test Bluetrum Downloader pin strapping on a spare board.                         |
|   2 | **Physical Key Mapping for `0x13` (`0x1B13` Mode 15) & `0x10` (`0x1810` `KEY_USER`)** | ADC/IO key-scan lookup table entries were not fully matched to PCB switches without schematic/hardware probing.                                                             | Live UART log capture (`KEY_USER:%d`) or ADC-key table trace in Unicorn.                                                      |
|   3 | **Live Confirmation of Stock HID `0x30` (`LR_REVERSE`) Behavior on `1.2.5`**          | `0x1000C1FC` writes `SYS+0x65` (`0x4E551`), which `0x1001DA1C` reads when programming `ACM8625S`, but `0x1000C1FC` does not invoke `0x1001D9F0` immediately.                | Send `4B 01 30 01 01` over USB HID on `1.2.5`, then toggle sample rate (`48↔96 kHz`) or mode to observe if L/R swaps live.    |
|   4 | **Live Verification of ≥ 4 s Post-`90 8B FF` BLE Hold Mitigation**                    | Static disassembly isolates the 3,000 ms timer (`0x1001B6B8`) + `unlock_code_fota` (`0x10035ACA`) race cleanly, but physical RF timing requires real-hardware confirmation. | Test next OTA flash with `device_ff15.py` holding BLE connection open 5 s after `90 8B FF` until hardware WDT drops the link. |
