# MM3A 1.2.5 `XCOD` Protocol Disassembly: USB HID (`0x4B`/`0x54`), USB UAC Descriptors & macOS Hardware Volume, BLE GAIA, and Code Caves

- **Target Binary:** Official MOONDROP MM3A `1.2.5` decrypted `XCOD.bin` (`622,080` B, SHA-256 `75cf16ef82ff853ea4bc63886716384945f8dbce6cd972d3caaf445ef2b0d204`, XIP base `0x10000000`, RV32IMC + Bluetrum custom ISA extensions)
- **Cross-Checked Builds:** `1.2.3/XCOD.bin`, `1.2.4/XCOD.bin`, `1.2.5/info_block.bin`
- **Worktree / Task:** `logan/w4-fw-hid-gaia` (`task_ce52649cb01f`)
- **Evidence Standard:** Every claim cites exact `XCOD` file offsets / XIP addresses (`0x1000xxxx`), raw hex bytes, and decoded RV32IMC instructions. Facts directly verified from `1.2.5/XCOD.bin` & `XCOD.asm` are labeled **[Observed]**, reasoned interpretations are **[Inferred]**, and unverified runtime/host details are **[Unknown]**.

---

## Executive Summary & Headline Findings

1. **Native macOS UAC Hardware Volume is a ~48-byte Firmware Patch Away (HIGHLY FEASIBLE) [Observed]:**
   - **Exact root cause:** In `ude_get_cfg_descriptor` (`0x1000C526`), MOONDROP copies a stripped 21-byte UAC speaker terminal chain from `XCOD+0x0C798` (`Input Terminal ID=1` → `Output Terminal ID=3` with `bSourceID = 1`), **deliberately omitting Feature Unit `ID=2`**. Because macOS `AppleUSBAudioEngine` sees no Feature Unit on the speaker path, it greys out system volume.
   - **Shocking discovery:** The **entire UAC Feature Unit `bUnitID = 2` control stack is STILL 100% compiled and wired in stock `1.2.5`** — EP0 `GET_CUR`/`GET_MIN`/`GET_MAX`/`GET_RES` (`0x1000DA08` → `0x1000CDEC`/`0x1000CDFA`), EP0 `SET_CUR` (`0x1000DCE4` & `0x1000D6F4` → `0x1000CE28`/`0x1000CE36`), the 17-step Q8.8 dB table (`XCOD+0x0D270`), `ude_set_spk_mute` (`0x1000C014` → `0x100246E0`/`0x10024716`), and `ude_set_spk_volume` (`0x1000C028` → `0x10021020`, which drives **`SYS+0x05` Master Volume** — the same master volume as the rear knob, NOT `PRE_GAIN`!). Even the original 31-byte SDK speaker terminal chain containing **Feature Unit `ID=2` (`bmaControls = 0x03`, Master Mute + Volume)** is still sitting verbatim at `XCOD+0x0EC9C`!
   - **Bonus benefit:** Patching `0x1000C526` to restore Feature Unit `ID=2` enables zero-app, zero-permission native macOS volume/mute keys (`F10`/`F11`/`F12`), allows raising volume **above** the rear-knob position (solving `mm3a-switch#1`), and avoids the SPI NOR flash wear bug discovered below.
2. **CRITICAL FLASH-WEAR BUG IN STOCK `1.2.5` HID `0x23` (`PRE_GAIN`) [Observed]:**
   - Contrary to `MM3AControl` and `mm3a-ctl`'s assumption that `0x23` is RAM-only until `0x04` is sent, **`0x01` (`EQ_SAVE_FLASH`) and `0x04` (`OFFSET_SAVE_FLASH`) are literal NO-OPs in stock `1.2.5`**. Instead, **every changed `0x23 PRE_GAIN` write jumps to `0x1000C11A`**, posting message `0x794` (`0x1001E1E2`), which calls `0x10026996` → `param_write` (`0x100308CA`) + **`param_sync` (`0x100307B8` → `0x1003061E`)** — immediately appending a 256-byte page to SPI NOR flash! By contrast, `ude_set_spk_volume` (`0x10021020` → `0x100247F8`) writes only the RAM cache dirty flag (`0x100308CA`) with **no** immediate `param_sync`.
3. **`0x23` (`PRE_GAIN`) Q8.8 Canonicalization & Lack of Clamping Solved Exact to the LSB [Observed]:**
   - Firmware converts Q8.8 (`raw / 256.0f`) into Bluetrum's internal **1/60 dB** `int16` unit via truncated float math (`int(raw / 256.0 * 60.0)`) stored big-endian at `0x24FF2..0x24FF3`, and reads back `int(stored / 60.0 * 256.0)`. This reproduces every `mm3a-ctl` live observation identically (`-11238 → -11234`, `-11827 → -11822`, `-12518 → -12514`). Neither `0x23` nor DSP consumer `0x1002674A` clamps `> 0 dB` (positive values compute `10^(dB/20) * 8388608` and can digitally clip).
4. **L/R Channel Swap (`0x4E551`) ALREADY Works in Hardware in Stock `1.2.5` — Over BLE GAIA `0x3C02`, While HID `0x30` Has Two Bugs [Observed]:**
   - `0x1001D99C` reads `*(u8*)0x4E551` (`SYS+0x65`) and swaps the `0x735`-byte left/right I2C register tables sent to the two `ACM8625S` Class-D amps (`0x58` and `0x5C`).
   - **BLE GAIA Feature 30 (`0x3C01` GET, `0x3C02` SET, `0x10027CAE`)** writes `0x4E551` **and** calls `0x1001D6DA()` → `0x1001D99C(0x10)`, immediately swapping L/R in hardware!
   - **USB HID `0x30` (`0x1000C1FC`)** has two stock bugs: (a) GET leaves `reply[3] = 0x00` (`LEN=0`) instead of `0x01`, causing Moondrop Hub `Gu()` and `MM3AControl` to declare it unsupported; (b) SET writes `0x4E551` and returns without calling `0x1001D6DA()`, so the swap does not take effect until a mode/rate re-init!
5. **`0x39` (`AUTO_SLEEP`) Completely Absent; `0x54` Completely Unhandled [Observed]:**
   - `0x39` is blocked at `0x1000C076` (`bltu 0x30, a5`) with zero dead code anywhere in `1.2.5`.
   - HID Report `0x54` is declared in the 95-byte HID Report Descriptor (`XCOD+0x0C67E`), but EP2 OUT (`0x1000ADBA`) only invokes `0x1000C048`, which drops any packet with `buf[0] != 0x4B`.
6. **Stock BLE GAIA Already Exposes Full 8-Band PEQ + Presets (`Feature 5`), Prompt Tone (`Feature 14`), LDAC Toggle (`Feature 16`), Power Off (`Feature 24`), and L/R Reverse (`Feature 30`) [Observed]:**
   - Only **6** feature groups are implemented in `stock_dispatch` (`0x10028176`), plus legacy `0x000A` handshake (`00 0A 03 00`). Plenty of clean unused GAIA feature IDs and **5** untouched HID jump-table slots (`0x24`, `0x25`, `0x26`, `0x29`, `0x2A`) remain free.
7. **Abundant Non-Overlapping Free Flash Space [Observed]:**
   - **73 safe XIP `.text` zero caves** (`≥ 64 B` each, 4-byte aligned, non-overlapping with `mm3a-switch`) provide **16,316 bytes (~15.9 KiB)**, all directly reachable via a single 4-byte RV32 `jal`/`j` (`±1 MiB` range across the `0x97E00`-byte `XCOD`).

---

## 1. Complete USB HID Report `0x4B` & `0x54` Protocol Disassembly

### 1.1 Ingress Path: USB EP2 Interrupt OUT → `0x1000ADBA` → `0x1000C048` **[Observed]**

`XCOD` is split at `0x0B000`: offsets `0x00000..0x0AFFF` are relocated to RAM at `+0x20C00` (`0x20C00..0x2BBFF`, confirmed by Mask ROM prologue calls `jal t0, 0x10063c7a` → runtime `0x8487A`), while `0x0B000..0x8E9FF` executes in-place from XIP flash (`0x1000B000..0x1008E9FF`).

- **USB IRQ (`0x1000DD3C`)**: When EP2 Interrupt OUT receives a packet (`s0 & 0x04` at `0x1000DDC0`), it posts USB event `0x24` via `0x1000732E` (RAM `0x27F2E`).
- **USB Event Loop (`0x10007222`)**: Jump table at `XCOD+0x07268` dispatches event `0x24` (`index 4`) to `0x10007326` → `jal 0x1000ADBA` (RAM `0x2B9BA`).
- **EP2 OUT RX Handler (`XCOD+0x0ADBA`, runtime RAM `0x2B9BA`)**:

  ```asm
  1000adbe: lui   a5, 0x4e
  1000adc2: lw    a0, 0x778(a5)       ; a0 = ep2_out struct ptr (0x4E778 -> 0x62128)
  1000adc6: lw    s1, 0x0(a0)         ; s1 = USB SIE EP2 regs
  ...
  1000add0: li    a5, 0x10
  1000add2: lw    s0, 0x5c(s1)        ; RX count high byte
  1000add4: lw    a1, 0x58(s1)        ; RX count low byte
  1000add6: sw    a5, 0x50(s1)        ; clear RX-ready & re-arm EP2 OUT BEFORE handler runs
  1000add8: slli  s0, s0, 8; or s0, s0, a1
  1000ade8: lui   a0, 0x63
  1000adec: zext.b a1, s0             ; a1 = rx_len & 0xFF
  1000adf0: addi  a0, a0, -0x7b8      ; a0 = 0x62848 (64-byte EP2 OUT DMA buffer)
  1000adf4: auipc ra, 0xffe0          ; runtime PC 0x2B9F4 + 0xFFE00000 + 0x654 = 0x1000C048!
  1000adf8: jalr  0x654(ra)           ; call hid_4b_dispatch(buf=0x62848, len=rx_len)
  ```
- **USB EP0 Control `SET_REPORT` (`0x1000DCA2..0x1000DD36`)**: For `bmRequestType = 0x21` (Class Interface OUT), EP0 handles **only** `bRequest = 0x0A` (`SET_IDLE`, no data), `0x01` (UAC `SET_CUR` for `bUnitID ∈ {2, 5}`), and `0xFF` (MSC Reset). **`bRequest = 0x09` (HID `SET_REPORT`) is NOT implemented** — it falls through `0x1000DCE0` → `0x1000DB0C` → `0x1000D9FE` (`sw 0x60, 0x44(s2)` = **EP0 STALL**).
- **Low-Level HID TX (`0x1000E46E` → `0x1000E17A`)**: Checks `*(u8*)0x4E77C != 0` (enabled by `0x1000E164` when host reads HID Report Descriptor `0x22`) and `*(u8*)0x4E77D == 0` (not busy), copies `a1` (always `0x40` = 64) bytes into EP2 IN DMA buffer `0x6288C` (`0x63000 - 0x774`), arms EP2 IN (`0x1000E128`), and spins waiting for completion (`0x1000E1B0..0x1000E1DE`) with watchdog feed (`sw 0x0a, 0x68(zero)`).

### 1.2 Dispatcher Prologue & Bounds Logic (`0x1000C048..0x1000C0F7`) **[Observed]**

```asm
1000c048: jalr  t0, 0x60(tp)          ; save s0..s3, ra
1000c04c: addi  sp, sp, -0x84         ; two 64B reply buffers: sp[0..63] and sp[64..127] (used by 0x23)
1000c050: mv    s0, a0                ; s0 = rx_buf (0x62848)
1000c052: mv    s2, a1                ; s2 = rx_len (ignored by all cmds except 0x09!)
1000c054..c05e: memset(sp, 0, 64)     ; sw zero, 0(sp) + memset(sp+4, 0, 0x3c)
1000c062: lbu   s1, 0x0(s0)           ; s1 = report_id = rx_buf[0]
1000c066: li    a5, 0x4b
1000c06a: bne   s1, a5, 0x1000c098    ; ONLY Report ID 0x4B accepted (0x54 dropped here!)
1000c06e: lbu   a5, 0x2(s0)           ; a5 = cmd = rx_buf[2]
1000c072: li    a4, 0x30
1000c076: bltu  a4, a5, 0x1000c098    ; if cmd > 0x30 -> return (BLOCKS 0x39 AUTO_SLEEP!)
1000c07a: li    a4, 0x22
1000c07e: bltu  a4, a5, 0x1000c0a0    ; if 0x23 <= cmd <= 0x30 -> jump table at 0x1000C0C0
; --- Branch for cmd <= 0x22 ---
1000c082: li    s3, 0xc
1000c084: beq   a5, s3, 0x1000c150    ; cmd == 0x0C (FIRMWARE_VERSION)
1000c088: bltu  s3, a5, 0x1000c0f8    ; if 0x0D <= cmd <= 0x22 -> checks ONLY cmd == 0x0F (0x1000C0F8)
1000c08c: li    a4, 0x5
1000c08e: beq   a5, a4, 0x1000c124    ; cmd == 0x05 (BT pair clear + power-off)
1000c092: li    a4, 0x9
1000c094: beq   a5, a4, 0x1000c1ac    ; cmd == 0x09 (PEQ_BAND -> 0x1001FDDC)
1000c098: addi  sp, sp, 0x84          ; stock_return (NO-OP exit)
1000c09c: jr    0xb2(tp)
; --- Jump table dispatch for 0x23..0x30 ---
1000c0a0: addi  a5, a5, -0x23
1000c0a4: zext.b a5, a5
1000c0a8: li    a4, 0xd               ; 0x30 - 0x23 = 13 (0x0D)
1000c0aa: bltu  a4, a5, 0x1000c098
1000c0ae: lui   a4, 0x1000c; slli a5, a5, 2; addi a4, a4, 0xc0
1000c0b8: 20e7f783                    ; Bluetrum custom indexed lw: a5 = *(u32*)(a4 + a5)
1000c0bc: jr    a5
```

#### Raw Jump Table at `XCOD+0x0C0C0..0x0C0F7` (`cmd 0x23..0x30`, 14 entries) **[Observed]**

| Offset    |  `CMD` | Stored Target (LE) | Role                                                               |
| --------- | -----: | ------------------ | ------------------------------------------------------------------ |
| `0x0C0C0` | `0x23` | `0x1000C2A2`       | Active — `PRE_GAIN` R/W (with NVRAM flash sync!)                   |
| `0x0C0C4` | `0x24` | `0x1000C098`       | **No-op (`stock_return`) — FREE SLOT**                             |
| `0x0C0C8` | `0x25` | `0x1000C098`       | **No-op (`stock_return`) — FREE SLOT**                             |
| `0x0C0CC` | `0x26` | `0x1000C098`       | **No-op (`stock_return`) — FREE SLOT**                             |
| `0x0C0D0` | `0x27` | `0x1000C1B6`       | Active stub — Constant battery/dummy reply (`0x0A`)                |
| `0x0C0D4` | `0x28` | `0x1000C38C`       | Active — `LED` toggle (`SYS+0x5B` = `0x4E547`)                     |
| `0x0C0D8` | `0x29` | `0x1000C098`       | **No-op (`stock_return`) — FREE SLOT**                             |
| `0x0C0DC` | `0x2A` | `0x1000C098`       | **No-op (`stock_return`) — FREE SLOT**                             |
| `0x0C0E0` | `0x2B` | `0x1000C3E0`       | Active — `PROMPT_TONE` 2-byte R/W (`SYS+0x60`/`0x62`, RAM-only)    |
| `0x0C0E4` | `0x2C` | `0x1000C246`       | Active stub — Hardcoded `"SN1234567890"` / `"SKU001"`              |
| `0x0C0E8` | `0x2D` | `0x1000C098`       | **No-op (`stock_return`) — Used by `mm3a-switch` `usb-private`**   |
| `0x0C0EC` | `0x2E` | `0x1000C446`       | Active — `OFF_TIMER` (`SYS+0x28` = `0x4E514`, buggy GET when `-1`) |
| `0x0C0F0` | `0x2F` | `0x1000C1D6`       | Active — Explicit Power Off (posts msg `0x1EE1`)                   |
| `0x0C0F4` | `0x30` | `0x1000C1FC`       | Active (buggy) — `LR_REVERSE` (`SYS+0x65` = `0x4E551`)             |

### 1.3 Complete HID `0x4B` Command Table (Every Slot `0x00..0x30`, `0x39`, and Report `0x54`) **[Observed]**

All replies sent via `0x1000C17E` → `0x1000C334` (`jal 0x1000E46E`) are 64 bytes (`sp[0..63]`, zero-padded). Note that **every stock GET reply except `0x09` and `0x23` leaves `reply[3] = 0x00` (`LEN=0`)** while placing payload bytes at `reply[4+]`.

| `CMD`                 | Status in Stock `1.2.5`                   | Handler Addr                | Write (`0x01`) Validation & Effect                                                                                                                                                                                                                                                                                                                                                                                   | Read (`0x80`) Validation & Reply (`sp[0..N]`)                                                                                                                                                                                                   | RAM / NVRAM / HW State Touched                                                                 |
| --------------------- | ----------------------------------------- | --------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| `0x00`                | No-op                                     | `0x1000C098`                | Ignored                                                                                                                                                                                                                                                                                                                                                                                                              | Ignored                                                                                                                                                                                                                                         | None                                                                                           |
| `0x01`                | **No-op** _(Hub calls `EQ_SAVE_FLASH`)_   | `0x1000C098`                | **Ignored!** (Flash save actually happens automatically via msg `0x794` on `0x0F`, `0x09` band 7, and `0x23`!)                                                                                                                                                                                                                                                                                                       | Ignored                                                                                                                                                                                                                                         | None                                                                                           |
| `0x02..0x04`          | **No-op** _(`0x03`/`0x04` Hub gain/save)_ | `0x1000C098`                | **Ignored!** (`0x04 OFFSET_SAVE_FLASH` does nothing in `1.2.5`!)                                                                                                                                                                                                                                                                                                                                                     | Ignored                                                                                                                                                                                                                                         | None                                                                                           |
| `0x05`                | **Active** _(NOT EQ reset!)_              | `0x1000C124`                | Requires `op==0x01` (ignores `in[3]`/`in[4]`). Calls `0x1005E1B4` (clears BT paired device link-key table at `0x4179A`/`0x1005067E`), sets **`*(u8*)0x4E4C0 = 12` (POWER-OFF)**, replies `4B 01 05 00 ...`!                                                                                                                                                                                                          | Ignored                                                                                                                                                                                                                                         | `0x4179A`, BT NVRAM link keys (`0x1005067E`), `MODE` (`0x4E4C0 = 12`)                          |
| `0x06..0x08`          | No-op                                     | `0x1000C098`                | Ignored                                                                                                                                                                                                                                                                                                                                                                                                              | Ignored                                                                                                                                                                                                                                         | None                                                                                           |
| `0x09`                | **Active (`PEQ_BAND`)**                   | `0x1000C1AC` → `0x1001FDDC` | Checks `a0!=0 && rx_len<=64`, `op==0x01`, `band=in[5]`. Sets `EQ_ACTIVE` (`0x4E4F4`) = `0x3F`. Stores `freq` BE at `0x24FF4+7*b`, converts `Q` (Q8.8 → Q12 `u16` BE via `0x1001FD4C`), maps filter type via LUT `XCOD+0x97AFC[in[14]]` (`{FF,03,00,04...}`), converts `gain` (Q8.8 → 1/60 dB `i16` BE via `0x1001FD92`). **Only when `band == 7`**, posts msg `0x794` (applies DSP + writes NVRAM flash!). No reply. | Checks `op==0x80` and `band=in[5] <= 7`. Copies 9B template `4B 80 09 0B 00 01 00 00 00` from `XCOD+0x926F4`, sets `sp[5]=band`, reads `0x24FF4+7*b`, converts Q12 → Q8.8, type via LUT `XCOD+0x97AF4`, 1/60 dB → Q8.8, sends 64B (`LEN=0x0B`). | `0x4E4F4`, `0x24FF4..0x2502B` (8×7 B), msg `0x794` → NVRAM key `0x800` + `0xF3` + `param_sync` |
| `0x0A..0x0B`          | No-op                                     | `0x1000C098`                | Ignored                                                                                                                                                                                                                                                                                                                                                                                                              | Ignored                                                                                                                                                                                                                                         | None                                                                                           |
| `0x0C`                | **Active (`FW_VERSION`)**                 | `0x1000C150`                | Ignored                                                                                                                                                                                                                                                                                                                                                                                                              | `op==0x80` (ignores `in[3]`). Replies `4B 80 0C 00 31 2E 32 2E 35 00...` (`"1.2.5"` hardcoded via immediates `0x2E322E31` + `0x35`).                                                                                                            | None (read-only)                                                                               |
| `0x0D..0x0E`          | No-op                                     | `0x1000C098`                | Ignored                                                                                                                                                                                                                                                                                                                                                                                                              | Ignored                                                                                                                                                                                                                                         | None                                                                                           |
| `0x0F`                | **Active (`EQ_ACTIVE`)**                  | `0x1000C0F8` / `0x1000C186` | `op==0x01`, requires `in[3] != 0`. Stores `in[4]` to `0x4E4F4` (`SYS+0x08`) and posts msg `0x794` (`0x1001E1E2`: applies EQ via `0x100215C0` + saves `0x24FF0` & `0x4E4F4` to NVRAM flash). No reply.                                                                                                                                                                                                                | `op==0x80`. Replies `4B 80 0F 00 <*(u8*)0x4E4F4>`.                                                                                                                                                                                              | `0x4E4F4`, msg `0x794` → DSP EQ + NVRAM keys `0x800`/`0xF3` + `param_sync`                     |
| `0x10..0x22`          | No-op _(`0x11`/`0x1D` absent)_            | `0x1000C098`                | Ignored                                                                                                                                                                                                                                                                                                                                                                                                              | Ignored                                                                                                                                                                                                                                         | None                                                                                           |
| `0x23`                | **Active (`PRE_GAIN`)**                   | `0x1000C2A2`                | `op==0x01`, requires `in[3] >= 2` (`bgeu 1, in[3]` skips). Converts LE `i16` Q8.8 via `int16(float(raw) * (1/256) * 60)` (no clamping!), stores BE at `0x24FF2..0x24FF3`, jumps to `0x1000C11A` (**posts msg `0x794` → immediate SPI NOR flash write!**). No reply.                                                                                                                                                  | `op==0x80`. Reads BE `i16` from `0x24FF2..0x24FF3`, converts via `int16(float(val) / 60 * 256)`, writes LE `i16` to `sp[68..69]`, sends 64B `4B 80 23 02 <lo> <hi> ...` (`LEN=0x02`).                                                           | `0x24FF2..0x24FF3`, msg `0x794` → DSP gain + NVRAM `0x800` + `param_sync`                      |
| `0x24..0x26`          | **No-op — FREE SLOTS**                    | `0x1000C098`                | Ignored (`0x24 DEVICE_VOLUME`, `0x25`, `0x26` NOT implemented)                                                                                                                                                                                                                                                                                                                                                       | Ignored                                                                                                                                                                                                                                         | None — **3 safe custom command slots**                                                         |
| `0x27`                | **Active stub**                           | `0x1000C1B6`                | **Ignores `op` completely!** Any packet (`0x01` or `0x80`) triggers reply.                                                                                                                                                                                                                                                                                                                                           | Replies `4B 80 27 00 0A 00 00 00 0A 00...` (`sp[4]=0x0A`, then jumps to `0x1000C17A` which also writes `sp[8]=0x0A`!).                                                                                                                          | None (constant dummy battery/status stub)                                                      |
| `0x28`                | **Active (`LED`)**                        | `0x1000C38C`                | `op==0x01`, requires `in[3] != 0`. Stores `(in[4] != 0 ? 2 : 0)` to `*(u8*)0x4E547` (`SYS+0x5B`, LED color ID: `0`=off/idle, `2`=White). No reply.                                                                                                                                                                                                                                                                   | `op==0x80`. Replies `4B 80 28 00 <*(u8*)0x4E547 == 2 ? 1 : 0>`.                                                                                                                                                                                 | `0x4E547` (`SYS+0x5B`, RAM-only; read by LED mapper `0x10028564`)                              |
| `0x29..0x2A`          | **No-op — FREE SLOTS**                    | `0x1000C098`                | Ignored                                                                                                                                                                                                                                                                                                                                                                                                              | Ignored                                                                                                                                                                                                                                         | None — **2 safe custom command slots**                                                         |
| `0x2B`                | **Active (`PROMPT_TONE`, 2B)**            | `0x1000C3E0`                | `op==0x01`, requires `in[3] >= 2`. Stores `*(u8*)0x4E54C = in[4]` (`SYS+0x60`) and `*(u16*)0x4E54E = in[5]` (`SYS+0x62`). **RAM-only** (no NVRAM save, unlike GAIA F14; note `SYS+0x60` polarity is `0`=enabled/`1`=muted in GAIA F14!). No reply.                                                                                                                                                                   | `op==0x80`. Replies `4B 80 2B 00 <*(u8*)0x4E54C> <*(u16*)0x4E54E & 0xFF>`. (2 bytes, not Hub v1.11.2's 3-byte `1.2.6` format!)                                                                                                                  | `0x4E54C` (`SYS+0x60`), `0x4E54E..0x4E54F` (`SYS+0x62`)                                        |
| `0x2C`                | **Active stub (`SKU_SN`)**                | `0x1000C246`                | Ignored                                                                                                                                                                                                                                                                                                                                                                                                              | `op==0x80`. If `in[3] != 0 && in[4] == 1`: replies `4B 80 2C 00 "SKU001"` (`53 4B 55 30 30 31`, hardcoded at `0x1000C27A`). Else: `memcpy` 12 bytes from `XCOD+0x926E4` → `4B 80 2C 00 "SN1234567890"`.                                         | None (hardcoded placeholders; real SN not read!)                                               |
| `0x2D`                | **No-op** _(used by `mm3a-switch`)_       | `0x1000C098`                | Ignored in stock `1.2.5`; patched to `0x1001CA60` (`usb_source_handler`) in `mm3a-switch usb-private`.                                                                                                                                                                                                                                                                                                               | Ignored in stock; returns `SOURCE` (`0x4E557`) in `usb-private`.                                                                                                                                                                                | None in stock                                                                                  |
| `0x2E`                | **Active (`OFF_TIMER`)**                  | `0x1000C446`                | `op==0x01`, requires `in[3] >= 2`. If `in[4] == 0`: writes `-1` (`0xFFFFFFFF`) to `0x4E514` (`SYS+0x28`). Else requires `1 <= in[5] <= 254` (`(in[5]-1)&0xFF <= 0xFD`) and writes `in[5] * 60` (seconds) to `0x4E514`. No reply.                                                                                                                                                                                     | `op==0x80`. Loads `v = *(u32*)0x4E514`. Replies `4B 80 2E 00 <v != 0> <(v / 60) & 0xFF>`. **Stock bug:** when disabled (`v = 0xFFFFFFFF`), returns `enabled = 1`, `minutes = 0x44` (`68`)!                                                      | `0x4E514` (`SYS+0x28`, RAM-only; does not affect 1,139 s no-signal standby `0x038DE`)          |
| `0x2F`                | **Active (`POWER_OFF`)**                  | `0x1000C1D6`                | `op==0x01` (ignores `in[3]`). Posts shutdown event `0x1EE1` (`jalr -0x74c(tp)`), replies `4B 80 2F 00 ...`.                                                                                                                                                                                                                                                                                                          | Ignored                                                                                                                                                                                                                                         | Message queue → event `0x1EE1` → `MODE = 12` (power off)                                       |
| `0x30`                | **Active (buggy `LR_REVERSE`)**           | `0x1000C1FC`                | `op==0x01`, requires `in[3] != 0`. Stores `in[4]` to `*(u8*)0x4E551` (`SYS+0x65`) and immediately returns (**BUG: never calls `0x1001D6DA()` to reprogram ACM8625S!**). No reply.                                                                                                                                                                                                                                    | `op==0x80`. Replies `4B 80 30 00 <*(u8*)0x4E551>` (**BUG: leaves `sp[3]=0x00` instead of `0x01`, breaking Hub `Gu()` and `MM3AControl`!**).                                                                                                     | `0x4E551` (`SYS+0x65`) only                                                                    |
| `0x31..0xFF` (`0x39`) | **Blocked**                               | `0x1000C076` → `0x1000C098` | Immediately rejected by `bltu 0x30, a5` at `0x1000C076`. Zero dead code for `0x39` (`AUTO_SLEEP`) exists anywhere in `1.2.5`.                                                                                                                                                                                                                                                                                        | Rejected                                                                                                                                                                                                                                        | None                                                                                           |
| Report `0x54`         | **Unhandled**                             | `0x1000C06A` → `0x1000C098` | Declared in HID Report Descriptor (`XCOD+0x0C67E`: 63B IN + 63B OUT), but `0x1000C066..0x1000C06A` rejects any `buf[0] != 0x4B`. Zero references to HID Report `0x54` exist in `XCOD` code.                                                                                                                                                                                                                          | Rejected                                                                                                                                                                                                                                        | None                                                                                           |

### 1.4 Deep-Dive Proofs on Required Commands **[Observed]**

#### A. `0x30` (`LR_REVERSE`) — Exact Disassembly & Hardware Swap Proof

Disassembly of `0x1000C1FC..0x1000C244`:

```asm
1000c1fc: lbu   a5, 0x1(s0)           ; op
1000c200: li    a4, 0x1
1000c202: bne   a5, a4, 0x1000c21c    ; if op != WRITE -> check READ
1000c206: lbu   a5, 0x3(s0)           ; len
1000c20a: beqz  a5, 0x1000c098        ; require len >= 1
1000c20e: lbu   a4, 0x4(s0)           ; value (unvalidated u8)
1000c212: lui   a5, 0x4e
1000c216: sb    a4, 0x551(a5)         ; *(u8*)0x4E551 = in[4]  (MISSING: jal 0x1001d6da!)
1000c21a: j     0x1000c098
1000c21c: li    a4, 0x80
1000c220: bne   a5, a4, 0x1000c098
1000c224..c238: sp[0]=0x4B, sp[1]=0x80, sp[2]=0x30  ; (BUG: sp[3] left 0x00, NOT 0x01!)
1000c23c: lui   a5, 0x4e
1000c240: lbu   a5, 0x551(a5)         ; a5 = *(u8*)0x4E551
1000c244: j     0x1000c1a6            ; sp[4] = a5; send 64B via 0x1000C17E
```

- **Why `MM3AControl` and MOONDROP Hub reported unsupported on `1.2.5`:** Both check `Gu()` (`rep[3] == 0x01 && rep[4] <= 1`). Because `0x1000C224..0x1000C244` leaves `sp[3] = 0x00`, every `Gu()` client rejects it!
- **Hardware L/R swap ALREADY exists in `0x1001D99C`:** At `0x1001D9FA` (`lbu a5, 0x65(s0)` where `s0 = 0x4E4EC`, so `0x4E4EC + 0x65 = 0x4E551`), `0x1001D99C` checks `a5` (XORed with `MODE == 7` AUX at `0x1001DA1C..0x1001DA92` and `0x1001DAFC..0x1001DB50`) and swaps which `ACM8625S` I2C address (`0x58` vs `0x5C`, 8-bit write addresses) receives the `0x735`-byte Left vs Right DSP/crossover configuration tables (`0x100919A4-0x1000` vs `0x1008FCCC-0x1000` for sample-rate class `0x0A`, and `0x10092810-0x1000` vs `0x10090B38-0x1000` for other rates).
- **BLE GAIA Feature 30 (`0x3C02`, `0x10027D36..0x10027D46`)** writes `0x4E551` and calls `jal 0x1001D6DA` → `jal 0x1001D99C(0x10)` + `0x10023ECA(0x1420C)` + `0x100270EC()`, proving live hardware L/R swap works on stock `1.2.5` without any new DSP code! Fixing HID `0x30` in a custom patch only requires setting `sp[3] = 1` on GET and calling `0x1001D6DA()` on SET (plus optional NVRAM persistence — `0x4E551` is currently RAM-only in stock `1.2.5`).

#### B. `0x23` (`PRE_GAIN`) — Exact Soft-Float Math, Canonicalization, No Clamping & Flash Wear

Constants at `XCOD+0x97AE0..0x97AF3`:

- `0x10097AE4` (`-0x51C(0x10098000)`): `0x43800000` = **`256.0f`**
- `0x10097AE8` (`-0x518(0x10098000)`): `0x42700000` = **`60.0f`**
- `0x10097AEC` (`-0x514(0x10098000)`): `0x3B800000` = **`1/256 = 0.00390625f`**

Custom instruction `0x10054533` at `0x1000C2FC`, `0x1000C320`, `0x1000C34E`, `0x1000C372` is `sext.h a0, a0`.

- **Write (`0x1000C33A..0x1000C38A`)**:
  1. `raw = sext16(in[4] | (in[5] << 8))` (signed Q8.8 dB; **zero range/sign check**).
  2. `f = __floatsisf(raw)` (`0x1008E7EC`) → `f = __mulsf3(f, 1/256.0f)` (`0x1008E4A0`) → `f = __mulsf3(f, 60.0f)` → `stored = sext16(__fixsfsi(f))` (`0x1008E72E`, truncates toward zero!).
  3. Writes big-endian `int16` to `0x24FF2..0x24FF3` (`*(0x24FF2) = stored >> 8`, `*(0x24FF3) = stored & 0xFF`).
  4. Jumps to `0x1000C11A` → posts msg `0x794` → `0x1001E1E2` calls `0x10026996(0x24FF0, 0, 0x3C)` (`param_write` + **`param_sync` SPI NOR flash page program!**), `0x100215C0(EQ_ACTIVE)` (applies DSP via `0x10026746`), and `0x100249A4(EQ_ACTIVE)`.
- **Read (`0x1000C2D2..0x1000C338`)**:
  1. Loads BE `int16` from `0x24FF2..0x24FF3` (`stored`), converts via `sext16(__fixsfsi(__mulsf3(__divsf3(__floatsisf(stored), 60.0f), 256.0f)))`.
  2. Writes LE `int16` to `sp[0x44..0x45]` (`sp[0x40..0x43] = 4B 80 23 02`), sends 64B via `0x1000E46E`.
- **Exact reproduction of `mm3a-ctl` live observations:**
  - `-11238` (`8%`): `trunc(-11238 / 256 * 60) = -2633` → `trunc(-2633 / 60 * 256) = -11234` (**exact match!**)
  - `-11827` (`7%`): `trunc(-11827 / 256 * 60) = -2771` → `trunc(-2771 / 60 * 256) = -11822` (**exact match!**)
  - `-12518` (`6%`): `trunc(-12518 / 256 * 60) = -2933` → `trunc(-2933 / 60 * 256) = -12514` (**exact match!**)
  - Integer dB (`k * 256`): `k * 60` is exact, round-trips with `0` error.
- **Downstream `> 0 dB` behavior (`0x100267C6..0x10026832`)**: Loads `stored` (`int16` in 1/60 dB), computes `round(10.0^((stored / 60.0) / 20.0) * 8388608.0 + 0.5)` (`Q23` fixed-point linear multiplier) using constants `60.0` (`-0x4A0`), `20.0f` (`-0x488`), `10.0` (`-0x4D0`), `8388608.0` (`-0x490`), `0.5` (`-0x4B0`), and stores to `0x2502C` before calling `0x10023166`. **Positive `PRE_GAIN` is NOT rejected or clamped** — it applies digital gain `> 1.0` (`> 0x00800000`), which will clip full-scale audio unless attenuated upstream.

#### C. `0x2E` (`OFF_TIMER`) — Exact Disassembly (`0x1000C446..0x1000C4C8`)

```asm
; WRITE (op == 0x01, len >= 2):
1000c458: lbu   a5, 0x4(s0)           ; enabled
1000c45c: beqz  a5, 0x1000c484        ; if enabled == 0 -> *(u32*)0x4E514 = 0xFFFFFFFF (-1)
1000c45e: lbu   a5, 0x5(s0)           ; minutes
1000c462..c46e: if ((minutes - 1) & 0xFF) > 0xFD -> return  ; accepts minutes in 1..254 only!
1000c472..c47e: *(u32*)0x4E514 = minutes * 60               ; SYS+0x28 (OFF_TIMER in seconds)
; READ (op == 0x80):
1000c498..c4ac: sp[0]=0x4B, sp[1]=0x80, sp[2]=0x2E          ; sp[3] = 0x00
1000c4b0..c4bc: a5 = *(u32*)0x4E514; sp[4] = (a5 != 0)      ; BUG: returns 1 when a5 == 0xFFFFFFFF!
1000c4c0..c4c8: a5 = a5 /u 60; sp[5] = a5 & 0xFF            ; BUG: 0xFFFFFFFF / 60 = 0x04444444 -> 0x44 (68)!
```

#### D. `1.2.3` vs `1.2.4` vs `1.2.5` Cross-Check **[Observed]**

In all three official builds (`1.2.3`, `1.2.4`, `1.2.5`), the `0x4B` check + `bltu 0x30, a5` bounds check at `0x0C066..0x0C085`, the 95-byte HID Report Descriptor (`0x0C660` in `1.2.3`/`1.2.4`, `0x0C668` in `1.2.5` for `05 8C...`), and the stripped 21-byte UAC speaker terminal chain (`0x0C790` in `1.2.3`/`1.2.4`, `0x0C798` in `1.2.5`) are **byte-identical**. Neither Feature Unit `ID=2` nor HID `0x39` was ever enabled in `1.2.3`–`1.2.5`.

---

## 2. Raw USB / UAC / HID Descriptors & macOS Native Hardware Volume Feasibility

### 2.1 USB Descriptor Inventory in `1.2.5/XCOD.bin` **[Observed]**

Descriptor delivery is handled by `0x1000D480` → `0x10022D02` (`GET_DESCRIPTOR` override when `*(u8*)0x17E60 != 0`) and `0x10022E2A` (String Descriptors). USB mode 6 entry (`0x1001FC9C`) calls `0x10089A50(6)`, setting `*(u8*)0x6204F = 0x06` (`bit 1 = UAC Speaker`, `bit 2 = HID`, `bit 0 = MSC OFF`, `bit 3 = UAC Mic OFF`).

| Descriptor                                                  |                              `XCOD` Offset |             Size | Raw Hex Bytes                                                                                           | Runtime Patching / Notes                                                                                                                                                                                                                                                                                                                                               |
| ----------------------------------------------------------- | -----------------------------------------: | ---------------: | ------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Device Descriptor (template)**                            |                                  `0x0C7E0` |             18 B | `12 01 00 02 00 00 00 40 87 80 24 10 00 01 01 02 03 01`                                                 | `0x10022D64..0x10022D9C` copies to `0x68400`, copies `XCOD+0x92EB8` (`d8 35 2e 01`) to `0x400D2`, and overwrites bytes `+8..+11` with `0x012E35D8` → **`idVendor = 0x35D8`, `idProduct = 0x012E`**, `bcdUSB = 2.00`, `bMaxPacketSize0 = 64`, `bcdDevice = 0x0100`, `iMfg=1, iProd=2, iSer=3, bNumCfg=1`.                                                               |
| **Config Header (template)**                                |                                  `0x0C7F4` |              9 B | `09 02 9e 00 05 01 00 80 32`                                                                            | `0x1000C526` overwrites `wTotalLength` → `0x00C1` (193 B) and `bNumInterfaces` → `3` via `0x10089AFC`; `bmAttributes=0x80` (Bus Powered), `bMaxPower=100 mA`.                                                                                                                                                                                                          |
| **UAC AC Interface + Header**                               |                                  `0x0C7B0` | 19 B (18 B used) | `09 04 01 00 00 01 01 00 00  0a 24 01 00 01 28 00 02 02 03`                                             | When `cfg = 6` (`0x1000C616`), `0x1000C526` patches `bInterfaceNumber=0`, AC Header `bLength=9`, `bcdADC=0x0100` (**UAC 1.0**), `wTotalLength=0x001E` (30 B), `bInCollection=1`, `baInterfaceNr(1)=1`.                                                                                                                                                                 |
| **UAC Speaker Terminals (ACTIVE — NO FU!)**                 |                              **`0x0C798`** |         **21 B** | `0c 24 02 01 01 01 00 02 03 00 00 00` `09 24 03 03 01 03 00 01 00`                                      | **IT `ID=1`**: USB Streaming (`0x0101`), `bNrChannels=2`, `wChannelConfig=0x0003` (L+R). **OT `ID=3`**: Speaker (`0x0301`), **`bSourceID = 1`** (**NO Feature Unit!**).                                                                                                                                                                                                |
| **Stock SDK UAC Speaker Terminals (UNUSED — HAS FU ID=2!)** |                              **`0x0EC9C`** |         **31 B** | `0c 24 02 01 01 01 00 02 03 00 00 00` `0a 24 06 02 01 01 03 00 00 00` `09 24 03 03 01 03 00 02 00`      | **IT `ID=1`** → **Feature Unit `ID=2`** (`bSourceID=1`, `bControlSize=1`, `bmaControls(0)=0x03` = **Master Mute + Volume**, `ch1=0, ch2=0`) → **OT `ID=3`** (`bSourceID=2`). Still present verbatim in `1.2.5`!                                                                                                                                                        |
| **UAC AS Speaker (Alt 0/1/2)**                              |                                  `0x0C6E4` |            113 B | `09 04 02 00 00 01 02 00 00 ...` (see §2.2)                                                             | Patched to **`bInterfaceNumber = 1`**: Alt 0 (0 EPs); Alt 1 (**16-bit** PCM, `44.1 / 48 / 96 / 88.2 kHz`, EP `0x03` Iso Adaptive OUT, `wMaxPacketSize=0x0300` = 768 B, `bInterval=1`); Alt 2 (**24-bit** PCM, same 4 rates, EP `0x03`, `wMaxPacketSize=0x0300`).                                                                                                       |
| **HID Interface + HID Desc + EP2 IN/OUT**                   |                                  `0x0C690` |             32 B | `09 04 04 00 02 03 00 00 00` `09 21 01 02 00 01 22 5f 00` `07 05 82 03 40 00 01` `07 05 02 03 40 00 0a` | Patched to **`bInterfaceNumber = 2`**: Class `0x03` (HID), `bcdHID = 2.01`, `wDescriptorLength = 0x005F` (95 B), **EP `0x82` Int IN** (`64 B`, `bInterval=1 ms`), **EP `0x02` Int OUT** (`64 B`, `bInterval=10 ms`). _(Note: `0x10022E0C` for `GET_DESCRIPTOR(0x21)` erroneously returns all 32 B from `0x0C690` starting with `09 04` instead of `0x0C699` `09 21`.)_ |
| **HID Report Descriptor**                                   |                              **`0x0C630`** |         **95 B** | `05 0c 09 01 a1 01 85 01 ... c0` `05 8c 09 01 a1 01 85 4b ... 85 54 ... c0`                             | Served verbatim by `0x10022D46` (`GET_DESCRIPTOR(0x22)`). Full decode in §2.3.                                                                                                                                                                                                                                                                                         |
| **String Descriptors**                                      | `0x0C7DC`, `0x92EE0`, `0x92F10`, `0x92F40` |              var | LangID `0x0409`; `iMfg(1) = "BAB"`, `iProd(2) = "MOONDROP MM3A"`, `iSer(3) = "20170726905926"`          | Converted ASCII → UTF-16LE USB String Descriptors at runtime by `0x10022C7E`/`0x10022CAA`/`0x10022CD6` (note `iMfg(1)` calls `0x10022CAA` → `0x92F10` `"BAB"`, `iProd(2)` calls `0x10022C7E` → `0x92EE0` `"MOONDROP MM3A"`, `iSer(3)` calls `0x10022CD6` → `0x92F40` `"20170726905926"`).                                                                              |
| **Unused Templates (MSC / Mic)**                            | `0x0C6B0`, `0x0C758`, `0x0C778`, `0x0C7C4` |                — | Present for SDK `cfg` bits `0` (MSC) and `3` (Mic); never included when `cfg = 6`.                      | Mic templates (`0x0C758`/`0x0C778`) still contain Mic Feature Unit `ID=5`.                                                                                                                                                                                                                                                                                             |

### 2.2 Reconstructed Live 193-Byte Configuration Descriptor (`cfg = 0x06`) **[Observed]**

Walking `0x1000C526` instruction-by-instruction produces exact `wTotalLength = 193 (0xC1)` bytes, `bNumInterfaces = 3`:

- `+0x00` (9 B): Configuration (`wTotalLength=0x00C1`, `bNumInterfaces=3`, `bConfigurationValue=1`, `bmAttributes=0x80`, `bMaxPower=50` = 100 mA)
- `+0x09` (9 B): **Interface 0, Alt 0** — Audio Control (`bInterfaceClass=1, Subclass=1, EPs=0`)
- `+0x12` (9 B): AC Header (`bcdADC=1.00`, `wTotalLength=30 (0x001E)`, `bInCollection=1`, `baInterfaceNr[0]=1`)
- `+0x1B` (12 B): AC Input Terminal `bTerminalID=1` (`wTerminalType=0x0101` USB Streaming, 2 ch, `L|R`)
- `+0x27` (9 B): AC Output Terminal `bTerminalID=3` (`wTerminalType=0x0301` Speaker, **`bSourceID=1`** ← **MISSING FU!**)
- `+0x30` (9 B): **Interface 1, Alt 0** — Audio Streaming zero-bandwidth (`EPs=0`)
- `+0x39` (9 B): **Interface 1, Alt 1** — Audio Streaming 16-bit (`EPs=1`)
  - `+0x42` (7 B): AS General (`bTerminalLink=1`, `bDelay=1`, `wFormatTag=0x0001` PCM)
  - `+0x49` (20 B): Format Type I (`2 ch`, `bSubframeSize=2`, `bBitResolution=16`, 4 rates: `44100`, `48000`, `96000`, `88200` Hz)
  - `+0x5D` (9 B): Endpoint `0x03` OUT Isochronous Adaptive (`wMaxPacketSize=0x0300`, `bInterval=1`) + `+0x66` (7 B) CS Endpoint (`bmAttributes=0x01` Sampling Freq Control)
- `+0x6D` (9 B): **Interface 1, Alt 2** — Audio Streaming 24-bit (`EPs=1`, `bSubframeSize=3`, `bBitResolution=24`, same 4 rates & EP `0x03`)
- `+0xA1` (9 B): **Interface 2, Alt 0** — HID (`bInterfaceClass=3`, `bNumEndpoints=2`)
  - `+0xAA` (9 B): HID Descriptor (`bcdHID=2.01`, `wDescriptorLength=95 (0x005F)`)
  - `+0xB3` (7 B): Endpoint `0x82` IN Interrupt (`wMaxPacketSize=64`, `bInterval=1`)
  - `+0xBA` (7 B): Endpoint `0x02` OUT Interrupt (`wMaxPacketSize=64`, `bInterval=10`)

### 2.3 Decoded 95-Byte HID Report Descriptor (`XCOD+0x0C630..0x0C68E`) **[Observed]**

```text
05 0C 09 01 A1 01           Usage Page (Consumer 0x0C), Usage (Consumer Control), Collection (Application)
  85 01                     Report ID (0x01)
  15 00 25 01 75 01 95 0A   Logical Min (0), Max (1), Report Size (1), Report Count (10)
  09 B5 09 B6 09 CD 09 E2   Next Track, Prev Track, Play/Pause, Mute
  09 B7 0A 5B 02 0A 5C 02   Stop, AC Next, AC Prev
  0A 62 02 09 E9 09 EA      AC Home(?), Volume Increment, Volume Decrement
  81 02                     Input (Data, Var, Abs)
  05 0B 95 01 09 21 81 02   Usage Page (Telephony), Count (1), Flash, Input (Data, Var, Abs)
  75 05 95 01 81 03         Report Size (5), Count (1), Input (Const, Var, Abs)  [2B total w/ ID 0x01]
C0                          End Collection

05 8C 09 01 A1 01           Usage Page (Barcode Scanner / Vendor 0x008C), Usage (0x01), Collection (Application)
  85 4B                     Report ID (0x4B)
  75 08 95 3F               Report Size (8), Report Count (63)                   [64B total w/ ID]
  09 01 81 03               Usage (0x01), Input  (Const, Var, Abs)  <-- NOTE: 0x03 Const instead of 0x02 Data!
  95 3F 09 02 91 02         Count (63), Usage (0x02), Output (Data, Var, Abs)
  85 54                     Report ID (0x54)                                     [DEAD / UNHANDLED!]
  75 08 95 3F               Report Size (8), Report Count (63)
  09 03 81 03               Usage (0x03), Input  (Const, Var, Abs)
  95 3F 09 04 91 02         Count (63), Usage (0x04), Output (Data, Var, Abs)
C0                          End Collection
```

### 2.4 Existing UAC Control Request Handlers in Stock `1.2.5` **[Observed]**

All UAC 1.0 Feature Unit `bUnitID = 2` (Speaker) control requests are **already compiled, active, and reachable from EP0**:

| Request (`bmRequestType`, `bRequest`, `wValue_hi`, `wIndex_hi`)               | EP0 Entry                   | Handler                                    | Exact Behavior                                                                                                                                                                                                                                                                                                                                       |
| ----------------------------------------------------------------------------- | --------------------------- | ------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `GET_CUR` Mute (`0xA1, 0x81, 0x01, ID=2, len=1`)                              | `0x1000DA08..0x1000DA48`    | `0x1000CDEC`                               | Returns `*(u8*)0x6200C` (0=unmuted, 1=muted).                                                                                                                                                                                                                                                                                                        |
| `GET_CUR` Vol (`0xA1, 0x81, 0x02, ID=2, len=2`)                               | `0x1000DA68..0x1000DA7E`    | `0x1000CDFA`                               | Returns `*(i16*)0x6200A` (initialized in `0x1000D182` from `table[cur_vol]`).                                                                                                                                                                                                                                                                        |
| `GET_MIN` / `GET_MAX` / `GET_RES` Vol (`0xA1, 0x82..0x84, 0x02, ID=2, len=2`) | `0x1000DA68..0x1000DA7E`    | `0x1000CDFA` (`0x1000CE10`)                | Reads `i16` LUT at **`XCOD+0x0D29C`**: **`MIN = 0xD300` (`-11520` = `-45.0 dB`)**, **`MAX = 0x0000` (`0.0 dB`)**, **`RES = 0x0001` (`1/256 dB`)**.                                                                                                                                                                                                   |
| `SET_CUR` Mute (`0x21, 0x01, 0x01, ID=2, len=1`)                              | `0x1000DCE4` → `0x1000D6FE` | `0x1000CE28` → `0x1000C014`                | Writes `*(u8*)0x6200C = mute`, calls `0x100246E0` (hardware mute) or `0x10024716` (unmute).                                                                                                                                                                                                                                                          |
| `SET_CUR` Vol (`0x21, 0x01, 0x02, ID=2, len=2`)                               | `0x1000DCE4` → `0x1000D72A` | `0x1000CE36` → `0x1000C028` → `0x10021020` | Rejects outside `[-45.0, 0.0]` dB (`0x1000D29C`), saves `*(i16*)0x6200A`, maps Q8.8 dB through the **17-entry table at `XCOD+0x0D270`** (selected at `0x1000D172` because boot parser `0x10024C08..0x10024C28` sets `VOL_MAX` `*(u8*)0x402B7 = 16` from `INFO+0x1F == 0`), stores `step` (`0..16`) in `*(u8*)0x6200D`, and calls `0x10021020(step)`. |
| `0x10021020(step)` (Master Volume Setter)                                     | Called by `0x1000C028`      | `0x10021020`                               | Calls HW volume setter at RAM `0x24648` (`XCOD+0x03A48`), stores **`*(u8*)0x4E4F1 = step`** (`SYS+0x05` Master Volume), marks NVRAM RAM cache dirty via `0x100247F8` (`param_write(0x4E4F1, 4, 1)` — **NO immediate flash sync!**).                                                                                                                  |

### 2.5 Definitive Answers to the Three USB / macOS Feasibility Questions

1. **Exact Root Cause of Greyed-Out macOS Native Hardware Volume [Observed]:**
   - `XCOD+0x0C798` (`21 B`, copied by `0x1000C59E`) connects Output Terminal `ID=3` (Speaker) directly to Input Terminal `ID=1` (`bSourceID = 1`), omitting Feature Unit `ID=2`. macOS `AppleUSBAudioEngine` finds no Volume/Mute Feature Unit on the output audio topology and disables native volume/mute controls.
2. **Can a Firmware Patch Enable Native macOS UAC Hardware Volume With Zero Background App / Zero Accessibility Permission? — YES (HIGHLY FEASIBLE, ~48 B PATCH) [Observed + Inferred]:**
   - **Exact patch design:** In `ude_get_cfg_descriptor` (`0x1000C526`), jump from `0x1000C59E` to a ~48-byte cave (e.g. `0x0BE2C` in the 468 B cave right before `0x0C000`) and change 1 immediate at `0x1000C62A`:
     - `0x1000C62A`: `li a5, 0x15` (`47d5`) → `li a5, 0x1F` (`47fd` — updates AC Header `wTotalLength` from `0x1E` to `0x28` = 40 B).
     - Replace `0x1000C59E..0x1000C5D8` so it copies **`0x1F` (31) bytes from `0x1000EC9C`** (the untouched stock SDK speaker terminal chain containing **Feature Unit `ID=2`, `bmaControls=0x03`**!) instead of `0x15` bytes from `0x1000C798`, copies `0x71` bytes of `AS Speaker` (`0x1000C6E4`) to **`s0 + 0x1F`**, patches `bInterfaceNumber = 1` at **`0x21(s0)`, `0x2A(s0)`, `0x5E(s0)`** (shifted `+0x0A`), and advances **`s0 += 0x90`** (instead of `0x86`).
   - **Zero EP0/UAC handler code changes required** for 16-step Master Volume + Mute (`0x1000DA08`, `0x1000DCE4`, `0x1000D6F4`, `0x1000CE28`, `0x1000CE36`, `0x10021020` already work on `bUnitID = 2`!).
   - **Why Master Volume (`0x10021020`) is strictly superior to wiring UAC to `PRE_GAIN` (`0x23`):**
     - Controls the **true master hardware volume (`SYS+0x05`, `0..16`)**, so macOS volume keys can **raise** volume above the knob's prior position, matching macOS's 16-tick volume HUD natively.
     - Zero immediate SPI NOR flash wear (`0x100247F8` skips `param_sync`).
     - Leaves `PRE_GAIN` (`0x23`) exclusively for PEQ anti-clipping headroom!
     - _(Optional enhancement: if finer >16-step resolution is ever wanted, `0x1000CE36` can be patched to use the 33-step `0x0D22C` or 51-step `0x0D1C4` table or blend `PRE_GAIN` without calling `0x100307B8`.)_
   - **Risks & USB enumeration impact:**
     - `wTotalLength` grows from `193 B (0xC1)` to `203 B (0xCB)` (fits easily inside the `0x400`-byte descriptor RAM buffers at `0x68000`/`0x68400`).
     - `bNumInterfaces` (`3`), interface numbers (`0`=AC, `1`=AS, `2`=HID), endpoints (`0x03`, `0x82`, `0x02`), VID/PID (`0x35D8:0x012E`), and HID Report Descriptor are **100% unchanged** — existing HID clients (`MM3AControl`, `moondrop-mm3a-tuner`, `mm3a-ctl`) remain fully compatible.
     - **Minor quirks to verify on hardware [Inferred/Unknown]:** (a) On mode-6 exit (`0x1001FD06`), firmware restores pre-USB `SYS+0x05` saved in `0x400D6` (prevents USB volume from surprising Bluetooth playback); (b) in `0x1000D270`, index 16 is `-0.59 dB` (`0xFF6A`) and index 17 is `0.00 dB` (`0x0000`), while `0x1000CE60` loops from `a0 = VOL_MAX = 16` down to `0` (`table[15] = -1.84 dB` maps `s0 >= -1.84 dB` to step `16`); (c) macOS/Windows USB audio drivers cache topology until USB replug / re-enumeration; (d) `0x1000C014` (`ude_set_spk_mute`) mute/unmute interaction with ACM8625S should be smoke-tested on real hardware.
3. **Why `MM3AControl` Observed `IOHIDDeviceSetReport` Wedge on 64-Byte Padded Reports [Observed + Inferred]:**
   - **[Observed]** The HID interface exposes **EP `0x02` Interrupt OUT (`wMaxPacketSize = 64`, `bInterval = 10 ms`)**, **EP0 `SET_REPORT` (`bRequest = 0x09`) is STALLed** (`0x1000DCE0` → `0x1000D9FE`), the HID Report Descriptor declares Report `0x4B` as `63 B + 1 B ID = 64 B` (with Input oddly flagged `81 03` Const), and `0x1000ADBA` → `0x1000C048` accepts ANY packet length `4..64 B` without checking `a1`.
   - **[Inferred]** `MM3AControl` calls **synchronous** `IOHIDDeviceSetReport(dev, kIOHIDReportTypeOutput, 0x4B, base, 64)` (`MM3AHIDController.swift:318`, no timeout), whereas `mm3a-ctl` uses `hidapi`'s `hid_write` (`IOHIDDeviceSetReportWithCallback` / async interrupt-pipe path). On macOS `IOUSBHostHIDDevice`, a 64-byte output report equals the exact `wMaxPacketSize = 64` of EP2 OUT (implicating ZLP / exact-MPS boundary or synchronous `SetReport` timeout/fallback onto the STALLed EP0 `SET_REPORT` path), whereas sending an unpadded `4 B` or `6 B` frame guarantees immediate USB short-packet termination on EP2 OUT and is parsed identically by `0x1000C048`.

---

## 3. Complete BLE GAIA & Vendor Protocol Disassembly

### 3.1 Ingress Paths & Transport Routing **[Observed]**

1. **BLE GATT RX (`0x10021668` → `0x10021826`)**: Enqueues up to 4 × 20-byte packets (`min(len, 0x14)` at `0x10021682`!) into ring buffer `0x4010C`, drained by `0x10021826` → sets `*(u8*)0x40428 = 1` (BLE transport) → jumps to **`stock_dispatch` (`0x10028176`)**. _(Important constraint: BLE RX ring slots truncate at `0x14` = 20 bytes in `0x10021682` unless MTU/queue code is checked — wait: `0x10021682: li a5, 0x14; min s2, a1, a5` caps each BLE GAIA RX packet at **20 bytes**!)_
2. **Classic SPP / RFCOMM RX (`0x1002788A` → `0x10028216`)**: Enqueues up to 4 × 240-byte packets (`0xF0`) into `0x25508`. `0x10028216` checks legacy SPP handshake `FF 01 00 00 00 0A 03 00` (`XCOD+0x9330C`, 7 bytes) → replies 12 bytes `FF 04 00 04 00 0A 83 00 00 04 03 01` (`XCOD+0x93318`); otherwise strips 4-byte framing header (`a0 = s0 + 4`, `a1 = s0[3]`, `a2 = 0`) and calls **`stock_dispatch` (`0x10028176`)** in a loop for coalesced frames.
3. **Alternate Classic / Vendor Tunnel (`0x10022648`)**:
   - First calls `0x10021B14(a1, a2, a3)`: if `a0 == 0`, checks OTA predicate (`0x1001B274` FF15 OTA ingress); else calls `0x10021C10`, which implements **Bluetrum online EQ tuning over SPP** (`"EQ?"` / `"EQ..."` packets copied to `0x4E7F8`, posting msg `0x7EE`!).
   - If `0x10021B14` returns `0`, checks `memcmp(buf, "GAIA", 4)` (`XCOD+0x92EAC`): if **NOT** `"GAIA"`, enqueues into SPP GAIA queue `0x1002788A`! (If it starts with `"GAIA"`, it's ignored here; note `0x10027DFE` builds `"GAIA" <len> <pdu>` packets at `0x4E7F8` for TWS/peer forwarding when `0x10027E06` returns `< 0`, which is unused on single-SoC MM3A.)
4. **Reply Writer (`stock_send` at `0x10027850`)**: Checks `*(u8*)0x40428`: `2` → no-op; `1` (BLE) → strips 4-byte RFCOMM header (`a0+4, a1-4`) and notifies via `0x100217AA` (GAIA TX handle `0x14281`); `0` (SPP) → sends framed packet via `0x10049FEE`.

### 3.2 Stock `1.2.5` GAIA Dispatcher (`0x10028176`) & Complete Command Table **[Observed]**

At `0x10028176`:

1. Checks exact 4-byte match `memcmp(pdu, 0x100932F8, 4)` = **`00 0A 03 00`** (legacy Qualcomm GAIA vendor `0x000A` API version probe): if matched, notifies 8 bytes **`00 0A 83 00 00 03 03 01`** (`XCOD+0x93300`) directly via `0x100217AA` and returns. **No other vendor `0x000A` commands exist.**
2. Note: **`stock_dispatch` does NOT even check `pdu[0..1] == 0x001D`!** It immediately masks `a5 = pdu[2] & 0xFE` (`0x100281AC..0x100281B0`) and dispatches **exactly 6 feature IDs**:

| Feature ID (`cid_hi & 0xFE`)           | Handler Addr                            | Cmd (`pdu[3] & 0x7F`) | Request Payload (`pdu[4+]`)            | Response (`pdu[2]=cid_hi\|1`)                                               | Exact Behavior & State Touched                                                                                                                                                                                                                                                                                          |
| -------------------------------------- | --------------------------------------- | --------------------: | -------------------------------------- | --------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Legacy `0x000A`**                    | `0x10028180` / `0x1002825C`             |               `03 00` | _(none)_                               | BLE: `00 0A 83 00 00 03 03 01` / SPP: `FF 04 00 04 00 0A 83 00 00 04 03 01` | Legacy GAIA v1/v2 → v3.1 version negotiation handshake.                                                                                                                                                                                                                                                                 |
| **Feature `0` (`0x00` CORE)**          | `0x100278D0` (JT `0x10027920`, `0..15`) |                `0x00` | _(none)_                               | `03 01`                                                                     | Get API Version (`v3.1`).                                                                                                                                                                                                                                                                                               |
|                                        |                                         |                `0x01` | _(none)_                               | 23 B from `XCOD+0x932A8`                                                    | Get Supported Features (advertises 11 features: `5, 20, 16, 23, 15, 14, 19, 0, 24, 25, 30` — **5 of which (`15, 19, 20, 23, 25`) are NOT implemented in `stock_dispatch`!**).                                                                                                                                           |
|                                        |                                         |                `0x03` | _(none)_                               | `"ABCDEF0123456789"` (16 B from `XCOD+0x9324C`)                             | Get Serial Number (hardcoded placeholder!).                                                                                                                                                                                                                                                                             |
|                                        |                                         |                `0x04` | _(none)_                               | `*(char*)0x402CA` (`"MOONDROP MM3A"`)                                       | Get Device Variant / Name.                                                                                                                                                                                                                                                                                              |
|                                        |                                         |                `0x05` | _(none)_                               | `"1.2.5"` (5 B hardcoded)                                                   | Get Firmware / Application Version.                                                                                                                                                                                                                                                                                     |
|                                        |                                         |                `0x07` | `<feat:u8>`                            | Empty ACK + canned notification (`XCOD+0x932C8..0x932F7`)                   | Register Notification: emits canned initial event for feature `0` (`00 80`), `3` (`06 80`), or `5` (`0A 80` + `0A 81`).                                                                                                                                                                                                 |
|                                        |                                         |                `0x0C` | `<param:u8>` (`2`, `3`, `4`)           | `02 00 00 00 30` / `03 00 00 06 40` / `04 00 00 03 52`                      | Get Transport Info (max TX/RX sizes & options).                                                                                                                                                                                                                                                                         |
|                                        |                                         |                `0x0D` | `<param:u8>` (`1`, `7`)                | `01 00 00 00 30` / `07 00 00 00 04` (`XCOD+0x932C0`)                        | Set Transport Parameter (returns fixed capabilities).                                                                                                                                                                                                                                                                   |
|                                        |                                         |                `0x0F` | _(none)_                               | 6 B BT MAC (`0x1005E20A`)                                                   | Get BT Address. _(Cmds `0x02, 0x06, 0x08..0x0B, 0x0E` are no-ops `0x1002797A`.)_                                                                                                                                                                                                                                        |
| **Feature `5` (`0x0A` EQ / PEQ)**      | `0x10027E60` (JT `0x10027EAC`, `0..6`)  |                `0x00` | _(none)_                               | `01`                                                                        | Get EQ State (always enabled = `1`).                                                                                                                                                                                                                                                                                    |
|                                        |                                         |                `0x01` | _(none)_                               | `06 00 01 02 03 04 3F`                                                      | Get Available EQ Presets (`6` presets: `0, 1, 2, 3, 4, 63`).                                                                                                                                                                                                                                                            |
|                                        |                                         |                `0x02` | _(none)_                               | `<*(u8*)0x4E4F4>`                                                           | Get Active EQ Preset (`SYS+0x08`).                                                                                                                                                                                                                                                                                      |
|                                        |                                         |                `0x03` | `<preset:u8>`                          | `01` + notify `0A 81 <preset>`                                              | **Set Active EQ Preset**: writes `0x4E4F4`, applies via `0x100215C0`, saves to NVRAM key `0xF3` (`0x100249A4`).                                                                                                                                                                                                         |
|                                        |                                         |                `0x04` | _(none)_                               | `08` + notify `0A 80 01`                                                    | Get User EQ Band Count (`8` bands).                                                                                                                                                                                                                                                                                     |
|                                        |                                         |                `0x05` | _(none)_                               | 60 B from `0x24FF0` (`00 07 <pregain_be16> <8×7B bands>`)                   | **Get Full User PEQ + Pre-Gain** (exact same `0x24FF0` struct as HID `0x09`/`0x23`! Note: exceeds 20 B ATT MTU if MTU not negotiated > 67).                                                                                                                                                                             |
|                                        |                                         |                `0x06` | `[start, end, pregain_be16, bands...]` | _(none)_                                                                    | **Set User PEQ + Pre-Gain** into `0x24FF0`; when `(start==0 && end==7)` or `(start==7 && end==7)`, saves to NVRAM `0x800` (`0x10026996`) and applies via `0x100215C0`! _(Note: BLE RX `0x10021682` caps single writes at 20 B, so multi-band writes use band-by-band `start=b, end=b` frames: `4+4+7 = 15 B <= 20 B`!)_ |
| **Feature `14` (`0x1C` Prompt Tone)**  | `0x10027B5C`                            |                `0x01` | _(none)_                               | `[!SYS[0x60], vol, conf]` (3 B)                                             | Get Prompt Tone state (`SYS+0x60` inverted via `seqz`, `SYS+0x77` if `SYS+0x64!=0`, `0x17E9A`).                                                                                                                                                                                                                         |
|                                        |                                         |                `0x02` | `[en, vol(0..100), conf]` (`len >= 3`) | `[en, vol, conf]` (or error `1`/`2`/`3`)                                    | **Set Prompt Tone**: clamps `en<=1`, `vol<=100`; writes `SYS+0x60 = !en`, `SYS+0x77 = vol`, `SYS+0x62 = (vol*16)/100`, `SYS+0x64 = 1`; persists all 4 bytes to NVRAM keys `0xEB, 0xEC, 0xED, 0xEF` (`0x10024B12..0x10024BA2`).                                                                                          |
| **Feature `16` (`0x20` LDAC / Codec)** | `0x10028064`                            |                `0x02` | _(none)_                               | `<*(u8*)0x4E53B>`                                                           | Get LDAC / High-Res A2DP codec switch (`SYS+0x4F` = `0x4E53B`; `0x10021ED6` clears A2DP cap bit `0x40` when `0`, and `0x10027698` gates custom PEQ overlay).                                                                                                                                                            |
|                                        |                                         |                `0x04` | `<en:u8>`                              | `00`                                                                        | **Set LDAC switch**: writes `SYS+0x4F = en`, `SYS+0x51 = 1`, persists NVRAM key `0xF7` (`0x10024A56`), and triggers BT link/codec renegotiation (`0x1005E66C`).                                                                                                                                                         |
| **Feature `24` (`0x30` Power Off)**    | `0x10027D66`                            |                `0x01` | `01` (`len >= 1`)                      | `FF 01` (or error `1`/`3`/`4`)                                              | **Power Off**: sends `00 1D 31 01 FF 01`, then posts shutdown message `0x1EE1` (`MODE = 12`).                                                                                                                                                                                                                           |
| **Feature `30` (`0x3C` L/R Reverse)**  | `0x10027CAE`                            |                `0x01` | _(none)_                               | `FF <*(u8*)0x4E551>`                                                        | **Get L/R Channel Reverse** (`SYS+0x65`).                                                                                                                                                                                                                                                                               |
|                                        |                                         |                `0x02` | `<rev:u8>` (`0` or `1`)                | `FF <*(u8*)0x4E551>` (or error `1`/`3`/`4`)                                 | **Set L/R Channel Reverse**: writes `SYS+0x65 = rev`, immediately calls **`0x1001D6DA()` → `0x1001D99C(0x10)`** to reprogram both `ACM8625S` amps (`0x58`/`0x5C`) over I2C! _(RAM-only in stock `1.2.5`.)_                                                                                                              |

### 3.3 Free GAIA Feature IDs & Unified BLE + USB Custom Extension Plan **[Observed + Inferred]**

- **Already natively available over BLE in stock `1.2.5` (NO firmware patch needed when in BT mode, though `mm3a-switch` `guard.S` blocks them in background modes unless allowlisted):**
  - EQ preset switch & full 8-band PEQ + `PRE_GAIN` (`Feature 5 / 0x0A`)
  - Prompt tone (`Feature 14 / 0x1C`)
  - LDAC toggle (`Feature 16 / 0x20`)
  - Power off (`Feature 24 / 0x30`)
  - **L/R channel swap (`Feature 30 / 0x3C`)**
- **Missing in stock `1.2.5` over BLE:** Input source switch (added by `mm3a-switch` as **Feature 23 / `0x2E`**), Master Volume (`SYS+0x05` / `0x10021020`), Auto-Sleep / No-Signal Standby runtime toggle, LED toggle (`SYS+0x5B`), and atomic Status Snapshot.
- **Safe Free GAIA Feature IDs:** All of `Feature 1..4 (0x02..0x08)`, `6..13 (0x0C..0x1A)`, `15 (0x1E)`, `17..22 (0x22..0x2C)`, `25..29 (0x32..0x3A)`, and `31..63 (0x3E..0x7E)` are completely unhandled in `stock_dispatch`.
  - **Recommended unified custom feature:** **Feature `31` (`0x3E` cmd / `0x3F` rsp)** — completely unused in stock `1.2.5`, not advertised in `0x100932A8` (avoids colliding with Qualcomm/MOONDROP standard features like `15/19/20/25`), and cleanly outside `mm3a-switch`'s Feature `23` (`0x2E`). Every command fits easily inside the 20-byte BLE RX slot cap (`0x10021682`)!
  - **Recommended unified USB HID `0x4B` custom slots:** Use the **5 untouched jump-table slots** (`0x24`, `0x25`, `0x26`, `0x29`, `0x2A`) + fix stock `0x30` in-place (preserving `mm3a-switch`'s `0x2D` for input source):
    - `0x24` (`DEVICE_VOLUME` — matches `moondrop-mm3a-tuner`!): R/W Master Volume `SYS+0x05` (`0..16`) via `0x10021020` (zero flash wear!).
    - `0x25`: Runtime Auto-Sleep / No-Signal Standby Toggle (RAM/NVRAM flag checked by a conditional hook at `0x100038DE` instead of `no-idle`'s hardcoded skip).
    - `0x26`: Atomic Status Snapshot (`[source, mode, vol, mute, eq_active, lr_rev, led, sleep_en, pregain_i16]`, 10 B).
    - `0x2D`: Input Source Switch (retain `mm3a-switch` `usb-private` contract).
    - `0x30`: Fix stock `LR_REVERSE` (`sp[3] = 1` on GET, call `0x1001D6DA()` on SET, optional NVRAM save).

---

## 4. Unused Zero Caves / Free Flash Code Space Map (`1.2.5/XCOD.bin`)

### 4.1 `XCOD` Section Boundaries & Reachability **[Observed]**

- `0x00000..0x0AFFF` (44 KiB): **RAM-relocated `.com_text` / `.data`** (copied to RAM `0x20C00..0x2BBFF` at boot; **AVOID** for XIP patch payloads).
- `0x0B000..0x8E9FF` (526.5 KiB): **XIP `.text`** (executes directly at `0x1000B000..0x1008E9FF`; **SAFE** for patch code & read-only descriptor data).
- `0x8EA00..0x97DFF` (37 KiB): **`.rodata`** (strings, ACM8625S tables, float constants; avoid small zero padding gaps).
- **Zero `0xFF` caves** `≥ 32 B` exist anywhere in `1.2.5/XCOD.bin`.
- **Branch reachability:** RV32 `jal`/`j` reaches **`±1 MiB`** (`±0x100000`), which covers the **entire `0x97E00`-byte `XCOD`** from any hook site with a single 4-byte instruction!

### 4.2 `mm3a-switch` Occupied Caves & Exact Unused Remainders **[Observed]**

| Original Zero Run (`XCOD`) | Raw Size | `mm3a-switch` Allocation                                            | Remaining Free Tail (4B-aligned) | Safe Tail Size |
| -------------------------- | -------: | ------------------------------------------------------------------- | -------------------------------- | -------------: |
| `0x1C844..0x1CA00`         |    444 B | `0x1C860..0x1C95B` (252 B, `lab/guard`)                             | `0x1C960..0x1CA00`               |          160 B |
| `0x1CA4E..0x1CC00`         |    434 B | `0x1CA60..0x1CB23` (196 B, `usb-private`)                           | `0x1CB28..0x1CC00`               |          216 B |
| `0x1EE70..0x1F000`         |    400 B | `0x1EE70..0x1EE7F` (`usb-active`) + `0x1EE80..0x1EFEB` (`lab/gaia`) | `0x1EFF0..0x1F000`               |           16 B |
| `0x242D6..0x24400`         |    298 B | `0x242E0..0x243A5` (198 B, `lab/keepalive`)                         | `0x243A8..0x24400`               |           88 B |

### 4.3 Top Non-Overlapping Free XIP `.text` Zero Caves **[Observed]**

Excluding all `mm3a-switch` ranges, there are **73 completely untouched XIP `.text` zero caves** (`≥ 64 B` usable each after leaving a ≥4 B guard margin + 4-byte alignment), totaling **16,316 bytes (~15.9 KiB)**. Top 25 largest caves:

|   # | Raw Zero Range (`XCOD`) | Raw Len | Safe 4B-Aligned Range (`XCOD`) | XIP Address Range        | Usable Bytes | Recommended Use                                                                                       |
| --: | ----------------------- | ------: | ------------------------------ | ------------------------ | -----------: | ----------------------------------------------------------------------------------------------------- |
|   1 | `0x65BF2..0x65E00`      |   526 B | `0x65BF8..0x65E00`             | `0x10065BF8..0x10065E00` |    **520 B** | Unified GAIA F31 + unified HID handler                                                                |
|   2 | `0x1BA02..0x1BC00`      |   510 B | `0x1BA08..0x1BC00`             | `0x1001BA08..0x1001BC00` |    **504 B** | Unified BLE/HID feature logic                                                                         |
|   3 | `0x19A0E..0x19C00`      |   498 B | `0x19A14..0x19C00`             | `0x10019A14..0x10019C00` |    **492 B** | General patch payload                                                                                 |
|   4 | `0x42718..0x42900`      |   488 B | `0x4271C..0x42900`             | `0x1004271C..0x10042900` |    **484 B** | General patch payload                                                                                 |
|   5 | `0x0BE28..0x0C000`      |   472 B | `0x0BE2C..0x0C000`             | `0x1000BE2C..0x1000C000` |    **468 B** | **Ideal for UAC FU ID=2 patch + HID `0x24..0x26`/`0x30` handlers** (adjacent to `0x0C048`/`0x0C526`!) |
|   6 | `0x4422A..0x44400`      |   470 B | `0x44230..0x44400`             | `0x10044230..0x10044400` |    **464 B** | General patch payload                                                                                 |
|   7 | `0x1B032..0x1B200`      |   462 B | `0x1B038..0x1B200`             | `0x1001B038..0x1001B200` |    **456 B** | General patch payload                                                                                 |
|   8 | `0x1BC44..0x1BE00`      |   444 B | `0x1BC48..0x1BE00`             | `0x1001BC48..0x1001BE00` |    **440 B** | General patch payload                                                                                 |
|   9 | `0x4194C..0x41B00`      |   436 B | `0x41950..0x41B00`             | `0x10041950..0x10041B00` |    **432 B** | General patch payload                                                                                 |
|  10 | `0x3EE7E..0x3F02A`      |   428 B | `0x3EE84..0x3F028`             | `0x1003EE84..0x1003F028` |    **420 B** | General patch payload                                                                                 |
|  11 | `0x63382..0x6352C`      |   426 B | `0x63388..0x6352C`             | `0x10063388..0x1006352C` |    **420 B** | General patch payload                                                                                 |
|  12 | `0x64C5C..0x64E00`      |   420 B | `0x64C60..0x64E00`             | `0x10064C60..0x10064E00` |    **416 B** | General patch payload                                                                                 |
|  13 | `0x48840..0x489C0`      |   384 B | `0x48844..0x489C0`             | `0x10048844..0x100489C0` |    **380 B** | General patch payload                                                                                 |
|  14 | `0x65E8C..0x65FFA`      |   366 B | `0x65E90..0x65FF8`             | `0x10065E90..0x10065FF8` |    **360 B** | General patch payload                                                                                 |
|  15 | `0x3EA98..0x3EC00`      |   360 B | `0x3EA9C..0x3EC00`             | `0x1003EA9C..0x1003EC00` |    **356 B** | General patch payload                                                                                 |
|  16 | `0x7609E..0x76200`      |   354 B | `0x760A4..0x76200`             | `0x100760A4..0x10076200` |    **348 B** | General patch payload                                                                                 |
|  17 | `0x30096..0x301F4`      |   350 B | `0x3009C..0x301F4`             | `0x1003009C..0x100301F4` |    **344 B** | General patch payload                                                                                 |
|  18 | `0x1C0B0..0x1C200`      |   336 B | `0x1C0B4..0x1C200`             | `0x1001C0B4..0x1001C200` |    **332 B** | General patch payload                                                                                 |
|  19 | `0x63ABA..0x63C00`      |   326 B | `0x63AC0..0x63C00`             | `0x10063AC0..0x10063C00` |    **320 B** | General patch payload                                                                                 |
|  20 | `0x1A6C4..0x1A800`      |   316 B | `0x1A6C8..0x1A800`             | `0x1001A6C8..0x1001A800` |    **312 B** | General patch payload                                                                                 |
|  21 | `0x23CB8..0x23DF4`      |   316 B | `0x23CBC..0x23DF4`             | `0x10023CBC..0x10023DF4` |    **312 B** | General patch payload                                                                                 |
|  22 | `0x244B8..0x245F4`      |   316 B | `0x244BC..0x245F4`             | `0x100244BC..0x100245F4` |    **312 B** | Adjacent to `keepalive` (`0x242E0`)                                                                   |
|  23 | `0x148D6..0x14A00`      |   298 B | `0x148DC..0x14A00`             | `0x100148DC..0x10014A00` |    **292 B** | General patch payload                                                                                 |
|  24 | `0x2FCD6..0x2FE00`      |   298 B | `0x2FCDC..0x2FE00`             | `0x1002FCDC..0x1002FE00` |    **292 B** | General patch payload                                                                                 |
|  25 | `0x194F0..0x19600`      |   272 B | `0x194F4..0x19600`             | `0x100194F4..0x10019600` |    **268 B** | General patch payload                                                                                 |

_(Plus 48 additional XIP `.text` caves of 64–252 B each, e.g., `0x12B08..0x12C00` [244 B], `0x2883E..0x28900` [188 B, adjacent to GAIA `0x28176`], `0x0ED56..0x0EE00` [164 B, adjacent to USB templates], `0x1AB45..0x1AC00` [180 B].)_

---

## 5. Open Unknowns & Recommended Hardware Verification

1. **Real-hardware UAC Feature Unit `ID=2` smoke test [Unknown]:** Although every EP0 handler (`0x1000DA08`, `0x1000DCE4`, `0x1000D6F4`), volume table (`0x1000D270`), mute handler (`0x1000C014`), and master volume setter (`0x10021020`) is verified statically in `1.2.5/XCOD.bin`, live macOS/Windows enumeration and mute/unmute behavior with `ACM8625S` must be verified on hardware (or in Unicorn + live flash).
2. **Exact macOS `IOUSBHostHIDDevice` 64B `IOHIDDeviceSetReport` driver trace [Unknown]:** Firmware-side causes (EP2 OUT `wMaxPacketSize=64`, STALLed EP0 `SET_REPORT`, `81 03` Const Input flag) are proven; confirming whether macOS actually issues a ZLP or falls back to EP0 `SET_REPORT` on synchronous 64B `IOHIDDeviceSetReport` requires a USB packet capture (Wireshark/USBPcap or `IOUSBHost` log).
3. **Exact `ACM8625S` register diffs inside the `0x735`-byte L/R swap tables (`0x1008FCCC..`, `0x10090B38..`, `0x100919A4..`, `0x10092810..`) [Unknown]:** Deferred to the dedicated audio/ACM RE worker (`w5-fw-audio-acm`), which can now use our confirmed `0x1001D99C` I2C addresses (`0x58` & `0x5C`) and `0x4E551` (`SYS+0x65`) hook.
4. **NVRAM wear-leveling ring size (`0x100303F8`/`0x10030510`) [Unknown]:** Confirmed `0x23` (`PRE_GAIN`) triggers immediate 256-byte flash writes via `0x100307B8`, but exact NVRAM partition size and erase-cycle budget were not mapped here.
