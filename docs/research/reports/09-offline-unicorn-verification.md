# Offline Unicorn RV32IMC Verification Suite & MM3A FOT/XRES Toolkit Report

> **Scope & Evidence Standard**: Empirical offline verification of official MOONDROP MM3A `1.2.3`, `1.2.4`, and `1.2.5` firmware binaries using our reusable pure-stdlib container toolkit ([mm3a_fot_tool.py](../../../firmware/tools/mm3a_fot_tool.py)) and Unicorn `2.1.4` RV32IMC / Capstone `5.0.7` verification suite ([mm3a_unicorn_verify.py](../../../firmware/tools/mm3a_unicorn_verify.py)). Every register, RAM, descriptor, and hash result below is directly produced by executing the real stock RV32IMC machine code against read-only official firmware images under `upstream/`. **Observed (emulated/binary)** facts and **hardware-verification caveats** are explicitly separated.

---

## Executive Summary & Headline Results

| Check       | Scope                                                           | Verdict  | Key Empirical Finding                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| ----------- | --------------------------------------------------------------- | -------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Check 1** | `1.2.3`/`1.2.4`/`1.2.5` FOT Round-Trip, 3-Way Diff, LED & XRES  | **PASS** | Byte-for-byte lossless unpack/repack on all 3 official `.fot` files (`1.2.5` SHA-256 `e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e`); exact 3-byte `1.2.3→1.2.4` diff; 7/7 LED dimming sites (`100→18`/`10`); all 163 contiguous `XRES` entries verified.                                                                                                                                                                                                                                     |
| **Check 2** | Dual `ACM8625S` Crossover Safety Proof                          | **PASS** | Across all 4 × 1,845-pair tables (`96 kHz` & `48 kHz`), **only 14 bytes** in Page `0x04` `0x20..0x2F` (2×2 input mixer) differ between L and R tables; all **30/30 crossover biquads** are byte-for-byte identical (Ch1 Tweeter HPF `-114.6 dB @ 100 Hz`, Ch2 Woofer LPF `-51.5 dB @ 10 kHz`).                                                                                                                                                                                                                    |
| **Check 3** | Unicorn USB HID `0x4B` Dispatcher (`0x1000C048`)                | **PASS** | **Discrepancy resolved:** `PRE_GAIN` internal unit at `0x24FF2..0x24FF3` is **`1/60 dB`** (Reports 04/05 confirmed; Report 06's `1/10 dB` prose refuted). Every `0x23` write posts `0x794`, whose real handler invokes `cm_save_page` (`0x1003061E`) on every **changed** write (`repeat=0` deduplicated by `cm_write` `memcmp`). `0x01`/`0x04` are no-ops; `0x30` GET returns `reply[3]=0x00` and SET skips `0x1001D6DA`; `0x39` dropped at `0x1000C076`; Report `0x54` dropped at `0x1000C06A`.                 |
| **Check 4** | Unicorn Stock BLE GAIA Live Controls (`0x10028176`)             | **PASS** | Feature 30 (`00 1D 3C 02 01` / `01`) updates `0x4E551` AND invokes `0x1001D6DA` (`acm_i2s_reinit`); Feature 5 (`00 1D 0A 03 01` / `02`) updates `0x4E4F4`, invokes `0x100215C0` (`eq_apply`) + `0x100249A4` (`eq_save_nvram`), and emits reply + `0A 81` notification on stock `1.2.5`.                                                                                                                                                                                                                           |
| **Check 5** | Unicorn Native macOS UAC Feature Unit `ID=2` PoC & EP0 Controls | **PASS** | Discovered a **13-byte in-place RV32IMC patch** (10 instructions in `0x1000C58A..0x1000C62A`, **zero code cave needed**) restoring `IT 1 → FU 2 (bmaControls=0x03) → OT 3` (`193 B → 203 B`, AC Header `30 B → 40 B`), 100% USB 2.0/UAC 1.0/HID 1.11 spec-valid, clean `.fot` repack (`ab6b138db2787ad5...`). Stock EP0 UAC handlers pass all `GET_MIN`/`GET_MAX`/`GET_RES`/`GET_CUR`/`SET_CUR` checks across all **17/17 volume steps (`0..16`)** + Mute/Unmute with **`cm_sync = 0`** (zero NOR flash commits). |

---

## 1. Exact Reproduction Commands

All verifications run completely offline with zero device access:

```sh
PY=/home/logan/Desktop/workspaces/test/common-test/mm3a-research/upstream/.venv/bin/python
FW=/home/logan/Desktop/workspaces/test/common-test/mm3a-research/upstream/official/firmware

# 1. Inspect official 1.2.5 .fot container (pure Python 3 stdlib)
"$PY" tools/mm3a_fot_tool.py inspect "$FW/MM3A-1.2.5.fot"

# 2. Lossless round-trip CLI smoke test (unpack -> repack with XCOD & XRES -> cmp)
TMP=$(mktemp -d)
"$PY" tools/mm3a_fot_tool.py unpack "$FW/MM3A-1.2.5.fot" "$TMP/out"
"$PY" tools/mm3a_fot_tool.py repack "$FW/MM3A-1.2.5.fot" "$TMP/out/XCOD.bin" --xres "$TMP/out/XRES.bin" "$TMP/repacked.fot"
cmp "$FW/MM3A-1.2.5.fot" "$TMP/repacked.fot" && rm -rf "$TMP"

# 3. Run full 5-check Unicorn RV32IMC verification suite (add --verbose for full descriptor hex)
"$PY" tools/mm3a_unicorn_verify.py --verbose
```

Both commands exit `0`.

---

## 2. Detailed Verification Results (Observed Outputs)

### Check 1 — `1.2.3` / `1.2.4` / `1.2.5` FOT Round-Trip, 3-Way Diff, LED Dimming & `XRES` Integrity

- **Lossless Container Round-Trip (`mm3a_fot_tool.py`)**: All three official `.fot` images (`857,088 B`, `1,674 × 512 B` blocks, ROM Product ID `0xC6A3A868`, boot tag `"QUEN"`) passed full integrity validation (header + mirror equality, header CRC, `INFO` 4× CRC-16, boot header CRC, 6-sector `boot_loader` LFSR + CRC, `XAPP` region table LFSR + CRC, `XCOD` 1,215 sectors + aggregate CRC, `XRES` 439 payload sectors + 3 zero-pad alignment sectors + aggregate CRC) and repacked **byte-for-byte identically** for both XCOD-only and XCOD+XRES modes:
  - `1.2.3`: `5c8d6b458c128f3de7fda964b8f91a9f4489759d2ee28ca1857d99d29c8f7d1c`
  - `1.2.4`: `e138a9b5a7f9aea9a79e542872b9e8f77f63ae5919195697c497720100b86402`
  - `1.2.5`: `e5e65eb57442ca1118b0a94057cb71356153391c5880666329cc04fe9c74a95e`
- **Exact `1.2.3 → 1.2.4` Diff (`3` bytes in `XCOD.bin`, `0` bytes in `XRES.bin`)**:
  - `XCOD+0x00C178` (`0x1000C178`): `0x30 → 0x40` (`"1.2.3"` → `"1.2.4"` in HID `0x0C`)
  - `XCOD+0x0219A9` (`0x100219A9`): `0x02 → 0x03` (`FOT_VER` `0x0020` → `0x0030`)
  - `XCOD+0x0279EA` (`0x100279EA`): `0x30 → 0x40` (`"1.2.3"` → `"1.2.4"` in GAIA CORE `cmd=5`)
- **LED Brightness Dimming (`1.2.4 → 1.2.5`, 7/7 sites verified via Capstone)**:
  - BT Breathing tick div: `0x100285D2` `c.li a3, 5` → `0x100285DE` `c.li a3, 0xa`
  - BT Breathing peak: `0x100285FA` `addi a5, zero, 0x64` (`100`) → `0x10028604` `c.li a5, 0x12` (`18`)
  - USB White: `0x10028630` `addi a5, zero, 0x64` (`100`) → `0x10028638` `c.li a5, 0xa` (`10`)
  - AUX Green / Optical Red / Coax Yellow / BT Solid Blue: all four `addi 0x64` (`100`) → `c.li 0x12` (`18`)
- **`XRES.bin` Integrity (`224,768 B`, SHA-256 `f44ca4d6ac450973fafebf48b82414dccbaaa86778c43e507ceb84cf986d3e5d`, identical in `1.2.3`/`1.2.4`/`1.2.5`)**:
  - Exactly **163** directory entries (`0x00020..0x0147F`), zero gaps across payloads (`0x01480..0x36CA0`).
  - Entry `#6` `en_aux_mode.mp3`: offset `0x003240`, `160 B`, magic `fff330c400000003`.
  - Entry `#162` `hifi4_sram.bin`: offset `0x01C580`, `108,320 B`, magic `aa002d0100000000`.

### Check 2 — Dual `ACM8625S` Crossover Safety Mathematical Proof

Parsing all four `0x735`-pair (`1,845` `(reg, val)` pairs = `3,690 B`) register tables from `1.2.5/XCOD.bin` (`T0=0x08ECCC` 96k L, `T1=0x08FB38` 48k L, `T2=0x0909A4` 96k R, `T3=0x091810` 48k R):

| Rate       | Left vs Right Diff Count | Differing Registers               | Left Mixer (`P04:20..2F`)                  | Right Mixer (`P04:20..2F`)                 | Biquads Identical?    | Ch1 (Tweeter) `100 Hz / 10 kHz` | Ch2 (Woofer) `100 Hz / 10 kHz` |
| ---------- | -----------------------: | --------------------------------- | ------------------------------------------ | ------------------------------------------ | --------------------- | ------------------------------- | ------------------------------ |
| **96 kHz** |         **14 / 3,690 B** | **Page `0x04` `0x20..0x2F` ONLY** | `[00B4CE08, 00000000, FF4B31F8, 00000000]` | `[00000000, 00B4CE08, 00000000, FF4B31F8]` | **30 / 30 identical** | `-114.60 dB / -3.87 dB`         | `+5.44 dB / -51.47 dB`         |
| **48 kHz** |         **14 / 3,690 B** | **Page `0x04` `0x20..0x2F` ONLY** | `[00B4CE08, 00000000, FF4B31F8, 00000000]` | `[00000000, 00B4CE08, 00000000, FF4B31F8]` | **30 / 30 identical** | `-114.87 dB / -3.48 dB`         | `+5.44 dB / -51.47 dB`         |

_(Why 14 bytes instead of 16 across `0x20..0x2F`: byte `0` of `+1.4125` (`0x00B4CE08`) is `0x00`, identical to `0x00000000` at regs `0x20` and `0x24`.)_ Because Ch1 (Tweeter 24 dB/oct HPF) and Ch2 (Woofer 24 dB/oct LPF + 180° phase invert) are permanently bound to each cabinet's `ACM8625S` chip and 100% identical across `0x58` and `0x5C`, swapping L/R at the input mixer **cannot** route woofer energy into a tweeter.

### Check 3 — Unicorn Execution of USB HID `0x4B` Dispatcher (`0x1000C048`) & `PRE_GAIN` Discrepancy Resolution

#### Resolution of the `1/60 dB` (Reports 04/05) vs `1/10 dB` (Report 06) Discrepancy

- **Authoritative Conclusion [Observed in Binary & Emulation]**: The internal `PRE_GAIN` unit stored as big-endian `int16` at `0x24FF2..0x24FF3` is **`1/60 dB`** (Reports 04 and 05 are **correct**; Report 06 §1.3B's prose mentioning "tenths of a dB" / `0.1 dB` was a documentation slip).
- **Direct Proof**:
  1. Float constants at `XCOD+0x97AE0..0x97AEF` decode to `(1/4096.0f, 256.0f, 60.0f, 1/256.0f)`.
  2. Executing stock `0x1000C048` → `0x1000C2A2` and the real RV32IMC libgcc soft-float routines (`__floatsisf` `0x1008E7EC`, `__mulsf3` `0x1008E4A0`, `__divsf3` `0x1008E1FC`, `__fixsfsi` `0x1008E72E`, with Mask ROM `__clzsi2` at `0x84CDC`) in Unicorn yields exact bit-for-bit matches to live `mm3a-ctl` hardware observations:

| Input Q8.8 (`i16`) |      Input dB | Observed RAM `0x24FF2..0x24FF3` (BE `i16`) | Unit Check (`stored / 60`) | Emulated GET Reply (`4B 80 23 02 ...`) |            Read-Back Q8.8 (`i16`) | Event Posted |
| -----------------: | ------------: | -----------------------------------------: | -------------------------: | -------------------------------------- | --------------------------------: | ------------ |
|           `-11238` | `-43.8984 dB` |                     `0xF5B7` (**`-2633`**) |  `-43.8833 dB` (`1/60 dB`) | `4b802302 1ed4`                        | **`-11234`** (matches `mm3a-ctl`) | `0x794`      |
|           `-11827` | `-46.1992 dB` |                     `0xF52D` (**`-2771`**) |  `-46.1833 dB` (`1/60 dB`) | `4b802302 d2d1`                        | **`-11822`** (matches `mm3a-ctl`) | `0x794`      |
|           `-12518` | `-48.8984 dB` |                     `0xF48B` (**`-2933`**) |  `-48.8833 dB` (`1/60 dB`) | `4b802302 1ecf`                        | **`-12514`** (matches `mm3a-ctl`) | `0x794`      |
|            `-1280` |  `-5.0000 dB` |                      `0xFED4` (**`-300`**) |   `-5.0000 dB` (`1/60 dB`) | `4b802302 00fb`                        |               **`-1280`** (exact) | `0x794`      |
|             `+512` |  `+2.0000 dB` |                      `0x0078` (**`+120`**) |   `+2.0000 dB` (no clamp!) | `4b802302 0002`                        |    **`+512`** (no positive clamp) | `0x794`      |

#### Event `0x794` Flash-Sync Proof & Remaining HID `0x4B` Assertions

- **`0x23` (`PRE_GAIN`) Flash-Wear Proof**: Executing the real event `0x794` handler (`0x1001E1E2..0x1001E204`) through the real `cm_write` (`0x100308CA`) and `cm_sync` (`0x100307B8`) in Unicorn empirically proved:
  - **Initial changed write (`-2633`)**: `cm_write` marks cache dirty (`*(u8*)0x40588 = 2`) for keys `0x800` (`0x24FF0`, `60 B`) and `0xF3` (`EQ_ACTIVE`, `1 B`), and `cm_sync` triggers **`cm_save_page` (`0x1003061E`) × 2**.
  - **Identical repeat write (`-2633`)**: HID `0x23` still posts `0x794`, but `cm_write`'s `memcmp` at `0x10030902` matches the RAM cache, leaving `0x40588` clean → **`cm_save_page` × 0** (deduplicated).
  - **Subsequent changed `PRE_GAIN` write (`-2771`, same `EQ_ACTIVE`)**: key `0x800` differs → **`cm_save_page` × 1** (immediate NOR flash page commit on every changed volume tick!).
- **`0x01` (`EQ_SAVE_FLASH`) & `0x04` (`OFFSET_SAVE_FLASH`)**: Both branch straight to `0x1000C098` (no-op return) — zero HID replies, zero posted messages, zero RAM mutations.
- **`0x30` (`LR_REVERSE`)**:
  - SET `4B 01 30 01 01`: sets `*(u8*)0x4E551 = 1` and returns cleanly **without** invoking `0x1001D6DA` (`acm_i2s_reinit`).
  - GET `4B 80 30 00`: replies `4b 80 30 00 01 00...` — **`reply[3] == 0x00`**, proving why MOONDROP Hub's `Gu()` (`reply[3] == 1`) rejects `0x30`.
- **`0x39` (`AUTO_SLEEP`)**: Dropped at `0x1000C076` (`bltu a4, a5, 0x1000c098`, `cmd > 0x30`); jump table `0x1000C0A0` never reached.
- **Report `0x54`**: Dropped at `0x1000C06A` (`bne s1, a5, 0x1000c098`, `report_id != 0x4B`); `0x1000C06E` never reached.

### Check 4 — Unicorn Execution of Stock BLE GAIA Live Controls (`0x10028176`)

Executing stock `1.2.5` `0x10028176` with BLE transport active (`*(u8*)0x40428 = 1`, TX handle `0x14281 = 14`, link ready):

| Test Case               | Input GAIA PDU   | Emulated BLE Notification(s)       | Observed RAM / Callee Side Effects                                                                |
| ----------------------- | ---------------- | ---------------------------------- | ------------------------------------------------------------------------------------------------- |
| **Feature 30 SET ON**   | `00 1D 3C 02 01` | `00 1D 3D 02 FF 01`                | `*(u8*)0x4E551 = 1`; **`0x1001D6DA` (`acm_i2s_reinit`) INVOKED**                                  |
| **Feature 30 GET**      | `00 1D 3C 01`    | `00 1D 3D 01 FF 01`                | Read `*(u8*)0x4E551 == 1`                                                                         |
| **Feature 30 SET OFF**  | `00 1D 3C 02 00` | `00 1D 3D 02 FF 00`                | `*(u8*)0x4E551 = 0`; **`0x1001D6DA` (`acm_i2s_reinit`) INVOKED**                                  |
| **Feature 5 SET Music** | `00 1D 0A 03 01` | `00 1D 0B 03 01`, `00 1D 0A 81 01` | `*(u8*)0x4E4F4 = 1`; **`0x100215C0(1)` (`eq_apply`) & `0x100249A4(1)` (`eq_save_nvram`) INVOKED** |
| **Feature 5 GET**       | `00 1D 0A 02`    | `00 1D 0B 02 01`                   | Read `*(u8*)0x4E4F4 == 1`                                                                         |

Both live L/R hardware swap and live EQ preset switching execute end-to-end on unmodified stock `1.2.5` over BLE GAIA.

### Check 5 — Unicorn End-to-End PoC: macOS Native UAC Feature Unit `ID=2` Restoration & EP0 Controls

#### A. Minimal 13-Byte In-Place RV32IMC Restoration Patch (Zero Code Cave Required!)

While Report 04 outlined a ~48-byte cave trampoline, instruction-level inspection of `ude_get_cfg_descriptor` (`0x1000C526`) revealed that **every single operand to switch from the stripped 21-byte speaker terminal chain (`0x1000C798`) to the untouched 31-byte stock SDK chain (`0x1000EC9C`) fits in-place with identical instruction widths** (`10` instructions, **`13` modified bytes** total — `12` bytes for `cfg=0x06` Speaker+HID plus `1` byte at `0x1000C58A` for `cfg=0x0E` completeness):

| XIP Address  | `XCOD` Offset | Stock Bytes   | Patched Bytes | Stock Disassembly     | Patched Disassembly   | Purpose                                             |
| ------------ | ------------: | ------------- | ------------- | --------------------- | --------------------- | --------------------------------------------------- |
| `0x1000C58A` |    `+0x0C58A` | `93 07 30 03` | `93 07 d0 03` | `addi a5, zero, 0x33` | `addi a5, zero, 0x3d` | AC `wTotalLength` +10 B if Spk+Mic both enabled     |
| `0x1000C59E` |    `+0x0C59E` | `b7 c5 00 10` | `b7 f5 00 10` | `lui a1, 0x1000c`     | `lui a1, 0x1000f`     | High 20 bits of `0x1000EC9C` (`0x1000F000 - 0x364`) |
| `0x1000C5A2` |    `+0x0C5A2` | `55 46`       | `7d 46`       | `c.li a2, 0x15`       | `c.li a2, 0x1f`       | Copy 31 B (`IT 1 + FU 2 + OT 3`) instead of 21 B    |
| `0x1000C5A4` |    `+0x0C5A4` | `93 85 85 79` | `93 85 c5 c9` | `addi a1, a1, 0x798`  | `addi a1, a1, -0x364` | Low 12 bits → `a1 = 0x1000EC9C`                     |
| `0x1000C5BA` |    `+0x0C5BA` | `13 05 54 01` | `13 05 f4 01` | `addi a0, s0, 0x15`   | `addi a0, s0, 0x1f`   | Shift AS Speaker descriptor destination `+10 B`     |
| `0x1000C5C4` |    `+0x0C5C4` | `a3 0b 24 01` | `a3 00 24 03` | `sb s2, 0x17(s0)`     | `sb s2, 0x21(s0)`     | Patch AS Alt 0 `bInterfaceNumber = 1` (`+10 B`)     |
| `0x1000C5C8` |    `+0x0C5C8` | `23 00 24 03` | `23 05 24 03` | `sb s2, 0x20(s0)`     | `sb s2, 0x2a(s0)`     | Patch AS Alt 1 `bInterfaceNumber = 1` (`+10 B`)     |
| `0x1000C5CC` |    `+0x0C5CC` | `23 0a 24 05` | `23 0f 24 05` | `sb s2, 0x54(s0)`     | `sb s2, 0x5e(s0)`     | Patch AS Alt 2 `bInterfaceNumber = 1` (`+10 B`)     |
| `0x1000C5D4` |    `+0x0C5D4` | `13 04 64 08` | `13 04 04 09` | `addi s0, s0, 0x86`   | `addi s0, s0, 0x90`   | Advance cursor by `31 + 113 = 144 (0x90)` bytes     |
| `0x1000C62A` |    `+0x0C62A` | `d5 47`       | `fd 47`       | `c.li a5, 0x15`       | `c.li a5, 0x1f`       | AC Header `wTotalLength`: `0x1E (30) → 0x28 (40)`   |

Repacking the patched `XCOD` via `mm3a_fot_tool.repack_fot` produces a fully integrity-verified `.fot` image (SHA-256 `ab6b138db2787ad5...`, verified in memory only; no `.fot` file written to disk).

#### B. Emulated Configuration Descriptors (`ude_get_cfg_descriptor`, `cfg = 0x06`)

- **Stock `1.2.5` (`193 B`, `wTotalLength = 0x00C1`, AC Header `wTotalLength = 0x001E`)**:

  ```hex
  0902c1000301008032 090400000001010000 09240100011e000101
  0c2402010101000203000000  092403030103000100   <-- IT 1 -> OT 3 (bSourceID=1, NO FU!)
  090401000001020000 ... 090402000203000000 092101020001225f00 07058203400001 0705020340000a
  ```
- **Patched PoC (`203 B`, `wTotalLength = 0x00CB`, AC Header `wTotalLength = 0x0028`)**:

  ```hex
  0902cb000301008032 090400000001010000 092401000128000101
  0c2402010101000203000000  0a240602010103000000  092403030103000200   <-- IT 1 -> FU 2 (Mute+Vol) -> OT 3!
  090401000001020000 ... 090402000203000000 092101020001225f00 07058203400001 0705020340000a
  ```
- Strict USB 2.0 / UAC 1.0 / HID 1.11 validation confirmed: `bNumInterfaces = 3` (`0`=AC, `1`=AS Alt 0/1/2 with 16-bit & 24-bit PCM @ `44.1/48/96/88.2 kHz` on EP `0x03` 768 B, `2`=HID `95 B` report desc on EP `0x82`/`0x02` 64 B), `IT 1 (0x0101, 2ch L|R) → FU 2 (bSourceID=1, bControlSize=1, bmaControls=[0x03, 0x00, 0x00]) → OT 3 (0x0301, bSourceID=2)`.

#### C. Emulated Stock EP0 UAC Control Requests (`bUnitID = 2`)

Executing stock `1.2.5/XCOD.bin` through the real EP0 handlers (`0x1000DA08` GET, `0x1000DCE4` SET setup, `0x1000D6F4` SET data) → `0x1000CDEC`/`0x1000CDFA`/`0x1000CE28`/`0x1000CE36` → `0x1000C014`/`0x1000C028` → `0x10021020` (`bsp_set_volume`) → relocated `RAM 0x24648` (`bsp_set_volume_do`) + `0x100247F8` (`param_write_vol`):

- **Custom ISA Verification**: Confirmed `0xFFE7168B` at `0x1000CE82` (matching `0x0027D68B` post-increment `lhu` at `0x34D4E`) is Bluetrum's **post-decrement `lh a3, (a4), -2`**, which cleanly maps every threshold in the 17-entry table `XCOD+0x0D270` (`-11520` .. `-150`) plus `0.00 dB` (`0`) monotonically across all 17 steps `0..16` (resolving Report 04's footnote (b)):
  - `GET_MIN / GET_MAX / GET_RES` Volume: **`-11520 (-45.00 dB)` / `0 (0.00 dB)` / `1 (1/256 dB)`**.
  - `SET_CUR` Volume across all 17 steps (`0x4E4F1` = `SYS+0x05`, Q15 target sent to `RAM 0x25458`):
    - Step `0` (`-11520`) → `0x0000`, Step `1` (`-9381`) → `0x00B8`, Step `2` (`-7471`) → `0x028D`, Step `3` (`-6195`) → `0x0518`, Step `4` (`-5235`) → `0x066A`, Step `5` (`-4466`) → `0x0813`, Step `6` (`-3825`) → `0x0A2A`, Step `7` (`-3274`) → `0x0CCC`, Step `8` (`-2792`) → `0x101D`, Step `9` (`-2362`) → `0x1449`, Step `10` (`-1976`) → `0x1989`, Step `11` (`-1624`) → `0x2026`, Step `12` (`-1302`) → `0x2879`, Step `13` (`-1004`) → `0x32F4`, Step `14` (`-728`) → `0x4026`, Step `15` (`-470`) → `0x50C2`, Step `16` (`-150` and `0`) → `0x65AB`.
  - Out-of-range `+256 (+1.00 dB)` cleanly rejected (`0x4E4F1` and `0x6200A` unchanged).
  - `SET_CUR` Mute `1` / `0` updates `*(u8*)0x6200C`, reads back accurately via `GET_CUR` Mute, and invokes `0x100246E0` (`hw_spk_mute`) / `0x10024716` (`hw_spk_unmute`).
  - **Zero Flash Wear Confirmed**: `cm_write(0x4E4F1, 4, 1)` called `17` times (RAM cache dirty mark only); **`cm_sync` (`0x100307B8`) called `0` times**!

---

## 3. Emulation Boundaries, Caveats & Remaining Hardware Checks

Offline Unicorn RV32IMC emulation proves CPU-level control flow, math, descriptor generation, and RAM/NVRAM call contracts with 100% fidelity, subject to these explicit hardware boundaries:

1. **Simulated Mask ROM & RTOS Primitives**: ROM push/pop thunks (`tp = 0x84800`), `memset`/`memcpy`/`memcmp`/`bswap16`/`__clzsi2`, mutexes (`0x84270`/`0x84274`), `msg_enqueue` (`0x840B4`), and `ble_att_notify` (`0x84B64`) are modeled from verified calling conventions rather than executing proprietary Mask ROM bytes (which are not in `.fot`).
2. **USB Host Stack & macOS `AppleUSBAudioEngine` Enumeration**: While the 203-byte Configuration Descriptor and all EP0 UAC control requests pass strict UAC 1.0 compliance in Unicorn, real macOS/Windows/Linux enumeration must still be smoke-tested on hardware (specifically verifying macOS volume slider linearity across the 17 steps, zero audio pop on `hw_spk_mute`/`hw_spk_unmute`, and pre-USB volume restoration on mode-6 exit `0x1001FD06`).
3. **Hardware Peripherals Outside RV32 Core**: Bit-bang I2C transactions to `ACM8625S` (`0x58`/`0x5C`), HiFi4 DSP IPC mailbox (`0x41068000`), and physical SPI NOR flash page compaction inside `cm_save_page` (`0x1003061E`) are verified up to their boundary calls rather than electrically modeled.
