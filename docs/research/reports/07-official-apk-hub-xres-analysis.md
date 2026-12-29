# Official MOONDROP Link 2.0 APK, Hub v1.11.2 Protocol & `XRES.bin` Resource Analysis

> **Scope & Evidence Standard**: Static reverse-engineering report covering the three official MOONDROP artifacts archived under `/home/logan/Desktop/workspaces/test/common-test/mm3a-research/upstream/` (read-only):
> - **MOONDROP Link 2.0 Android APK** (`upstream/official/moondroplink-android-release.apk`, `110,710,316` B, SHA-256 `04756b49acfea523758d86101c96c1824b7b209ae3a8836c07837088e795d2d5`)
> - **MOONDROP Hub v1.11.2 Web App** (`upstream/official/hub/`, build `26B1228`, `2026-12-07T07:00:04.702Z`)
> - **Decrypted `XRES.bin` Resource Container** (`upstream/decoded/1.2.5/XRES.bin`, `224,768` B / `0x36E00`, SHA-256 `f44ca4d6ac450973fafebf48b82414dccbaaa86778c43e507ceb84cf986d3e5d`, byte-identical across 1.2.3/1.2.4/1.2.5)
>
> All findings are explicitly labeled **[Observed]**, **[Inferred]**, or **[Unknown]**.

---

## Executive Summary

1. **APK Bluetrum FOTA uses Classic SPP, not BLE `FF15`**: `BluetrumFotaHandler` delegates to obfuscated classes `Lux;` → `Lca4;` → `Ltx;` opening an **insecure Classic RFCOMM SPP socket** (`00001101-0000-1000-8000-00805F9B34FB`), whereas `mm3a-switch/experiments/device_ff15.py` uses **BLE GATT `FF12` (`FF15`/`FF14`)**. Both drive the **same Bluetrum OTA wire engine** (`CC AA 55 EE 12 19 E4`, `0x91`, `0x92`, `0xA0`, `0x20`, `0x90`), with two critical protocol divergences: APK defaults to `blockSize = 4096` / `packetSize = 240` and computes the 4-byte resume token with **`MD5(file)[:4]`** (JNI `CryptoUtilsNative.calculateMD5Hash4BytesFromFileNative`), whereas `device_ff15.py` uses `blockSize = 512` and **`SHA-256(image)[:4]`** (or `0xFFFFFFFF` for stock).
2. **Undocumented official MOONDROP BLE Control Protocol (`9ECA0000-...`) discovered in APK**: `classes.dex` ships a complete native Kotlin client (`com.moondroplab.moondrop.moondrop_app.native.ble.source.*`) with 20 commands covering **input source switching, device volume, preset EQ, 8+ band PEQ (config/pregain/points/commit), mic gain, power-off, capability discovery, firmware version, and earbud identity**. Its source ID numbering (`0=BT, 1=USB, 2=2.4G, 3=AUX, 4=Optical, 5=Coax, 6=HDMI_ARC, 7=Local`) differs from MM3A 1.2.5's internal `SOURCE` (`0=BT, 1=USB, 2=AUX, 3=Optical, 4=Coax`), confirming it targets newer/unified MOONDROP BLE hardware (not stock MM3A 1.2.5's `00001100` GAIA).
3. **Complete Hub v1.11.2 HID opcode audit reveals bugs in `moondrop-mm3a-tuner`**:
   - Official Hub v1.11.2 **strictly sets `preGainMax: 0`** (`[-128.0, 0.0]` dB, step `0.1`). `moondrop-mm3a-tuner/src/renderer/js/hid.js:32` sets `preGainMax: 12`, contradicting both official Hub and its own `docs/PROTOCOL.md`.
   - Hub v1.11.2 confirms **USB firmware upgrade is unimplemented** in WebHID (`BluetrumFirmwareParser` and `BluetrumUpgradeSdk` throw `"not implemented yet"`).
   - Hub v1.11.2 defines `ERASE_TARGET: { ALL: 4 }` on MM3A's `Im` driver (`{ ADC: 1, DAC: 2, EQ: 3, ALL: 4 }` on `Mm`), `duckPreGainOnEqWrite: true` (ducks to `getPreGainMin()` = `-128.0 dB` before writing bands), and `promptTone` (`CMD 43`) gated on `minFirmware: "1.2.6"` fetching voice packs from `GET /prompt-tone-otas/all`.
   - Hub v1.11.2's `tuning.worker-B6MZZOdl.js` loads a WebAssembly calibration engine (`tuning_calibration-CDpvrBru.wasm`) with 4 target curves (`hifi`, `monitor`, `movie`, `vocal`).
4. **`XRES.bin` fully parsed — 163 contiguous entries, zero gaps**: Header magic is MSB-set `"ENTR"` (`C5 CE D4 D2`) with entry count `163` (`0xA3`) at `0x1C`, base XIP flash address `0x11000000`. It holds **145 non-zero entries** (`219,168` B) and **18 zero-byte stubs**, including:
   - **32 audio/tone entries** (6 custom MOONDROP ID3v2.3 MP3 chimes tagged `TIT2="finch blue c?"`, 23 Bluetrum SDK MP3 prompts, 3 non-MP3 encoded tones `ring.mp3`/`update.mp3`/`update_done.mp3`).
   - **110 DSP filter blobs** (55 `.eq` / 18 unique, 55 `.drc` / 13 unique) + `dsp_eff_par.bin` (`1,280` B).
   - **HiFi 4 DSP firmware**: `hifi4_iram.bin` (`1,568` B) + `hifi4_sram.bin` (`108,320` B — **48.2% of `XRES.bin`**).
5. **High-value customization confirmed**: **`en_aux_mode.mp3` (`0x03240`, `160` B) is already a 0.05-second silent MP3 (`-91.0 dB`)** inside stock firmware! Replacing `en_poweron.mp3`, `en_poweroff.mp3`, `en_mode_change.mp3`, `en_connected.mp3`, `en_disconnect.mp3`, or `en_pairing.mp3` with this silent stub in `XRES.bin` (and updating directory + `XRES` sector CRCs + region table CRC + FOT header CRCs) is technically clean and low-risk because `XRES` uses LFSR key `0`.

---

## 1. MOONDROP Link 2.0 Android APK Dissection

### 1.1 Bluetrum & MM3A Markers Found

| Artifact                                 |         Size | Key Observed Symbols / Offsets                                                                                                                                                                                                                                                                                                                                                               |
| ---------------------------------------- | -----------: | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `classes.dex`                            | 10,719,312 B | 70,512 strings, 13,706 types, 11,398 classes. Contains `BluetrumFotaHandler`, `Lv0;`/`Lw0;`/`Lv73;`/`Lz73;`/`La83;` (Bluetrum OTA engine), `Lca4;`/`Ltx;`/`Lrx;`/`Lsx;` (Classic SPP transport), `BleSource*` (`9ECA0000` BLE control protocol), `SPV_*` error enums, `SetBluetrumBandGainRequest` (QTI GAIA wrapper).                                                                       |
| `classes2.dex`                           |    279,748 B | Zero Bluetrum / MM3A / `SPV_` / `FF1x` hits.                                                                                                                                                                                                                                                                                                                                                 |
| `lib/arm64-v8a/libapp.so`                | 12,649,432 B | Dart AOT snapshot. Contains `MOONDROP MM3A` (`0x00B6200`), `/bluetrumusb` (`0x006F8ED`), `BluetrumUsbSettingV2Page` (`0x00399E5`, `0x00637C3`, `0x0063C62`, `0x0076E91`, `0x00AB87A`, `0x00B8944`), `BottomBluetrumOTADialog` (`0x00A508B`, `0x00B478F`, `0x011D7C7`), `BleSourceSwitchDebugPage` (`0x0050655`, `0x008E9E0`, `0x00D7159`), and 29 `bleSource*` Flutter method-channel names. |
| `lib/arm64-v8a/libmoondrop_rust_test.so` |    309,416 B | Zero Bluetrum / MM3A / `SPV_` / `FF1x` hits.                                                                                                                                                                                                                                                                                                                                                 |

**[Observed]** `libapp.so` does **not** contain `7898e618-1559-4bf4-8edc-79924a796906`, `MD-SP-007`, or `9ECA0000` as ASCII strings (UUIDs live in `classes.dex` for native Kotlin handlers; product metadata is fetched dynamically from `cdn-service.moondroplab.tech/api/v1/products/all`).

---

### 1.2 Bluetrum FOTA Implementation (`BluetrumFotaHandler` + `Lw0` + `Lv73`) vs `device_ff15.py`

**[Observed]** Class architecture in `classes.dex`:

- `Lcom/moondroplab/moondrop/moondrop_app/native/handlers/BluetrumFotaHandler;` — Flutter `MethodChannel` bridge (`initBluetrumFota`, `getBluetrumInfo`, `startFota`, `closeBluetrumService`).
- `Lux;` extends `Lca4;` — holds `BluetoothDevice` + `Ltx;` (Bluetooth SPP service) + `Lex;` (event listener).
- `Lrx;` (connect thread) calls `BluetoothDevice.createInsecureRfcommSocketToServiceRecord(00001101-0000-1000-8000-00805F9B34FB)`.
- `Lsx;` (RX/TX thread) reads `InputStream` into a `1024`-byte buffer and writes directly via `OutputStream.write([B)` + `flush()`.
- `Lv0;` (`abOta`) → `Lw0;` (`ABOtaManager`) — Bluetrum FOTA state machine (`packetSize = 240`, `blockSize = 4096`).
- `Lv73;` — holds sequence counter `a: byte` and static 7-byte auth array `b = CC AA 55 EE 12 19 E4` (`<clinit>` code offset `0x462100`, raw bytes at `0x46212C`).
- `Lz73;` — `RandomAccessFile` wrapper (`DataReader`). Checks first 3 bytes are `POT` (`0x50 0x4F 0x54`) at `code=0x464B50` (note: `.pot` prompt-tone OTA / `.fot` firmware container — `Lz73;->d` branches on `POT` magic only for internal flag setting).
- `FlutterNative` (`code=0x5F7218`) — incoming packet dispatcher feeding `Lw0;->f(B[B)V`.

#### Side-by-Side Comparison: Official APK vs `mm3a-switch/experiments/device_ff15.py`

| Dimension                       | Official APK (`BluetrumFotaHandler` / `Lw0` / `FlutterNative`)                                                                                                                                         | `mm3a-switch/experiments/device_ff15.py`                                                                                              | Assessment                                                                                                                                                                     |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Transport**                   | **Classic Bluetooth SPP** (`00001101-0000-1000-8000-00805F9B34FB`, insecure RFCOMM) via `Lca4` / `Ltx` / `Lrx` / `Lsx` **[Observed]**                                                                  | **BLE GATT** `0000FF12-...` (`FF15` write-without-response, `FF14` notify) **[Observed]**                                             | Different transports, same inner Bluetrum AB OTA framing. APK also lacks any `FF12`/`FF14`/`FF15` UUID strings in `classes.dex`!                                               |
| **Auth Magic**                  | `Lv73;->b` = `CC AA 55 EE 12 19 E4` (7 bytes, `0x46212C`) **[Observed]**                                                                                                                               | `AUTH = CC AA 55 EE 12 19 E4` (`device_ff15.py:21`) **[Observed]**                                                                    | **Identical.**                                                                                                                                                                 |
| **Version Query**               | `Lw0;->d()`: `91 <seq> 01` (3 B) **[Observed]**                                                                                                                                                        | `91 00 01` (`device_ff15.py:45`) **[Observed]**                                                                                       | **Identical** (APK increments `Lv73;->a` dynamically).                                                                                                                         |
| **TWS Info Query**              | `Lc83;->run()`: `92 <seq> 01 00 03 00 04 00 06 00` (queries cmd `1`, `3`, `4`, `6` via `Lv73;->a(B)`) **[Observed]**                                                                                   | Not sent (MM3A is a single master-slave speaker pair) **[Observed]**                                                                  | Extra APK step for TWS earbuds (`onReceiveTwsInfo(Boolean, Boolean)`).                                                                                                         |
| **Start / Resume Token**        | `FlutterNative` (`0x5F7218+0x107`): **`CryptoUtilsNative.calculateMD5Hash4BytesFromFileNative(path)`** (`MD5(file)[:4]`) **[Observed]**                                                                | `sha256(image)[:4]` for patched builds; `FF FF FF FF` for stock (`device_ff15.py:51`) **[Observed]**                                  | **Divergence!** Speaker treats the 4-byte token as an opaque breakpoint ID (NVRAM `0xA8`). An interrupted APK update **will not resume** from `device_ff15.py` and vice versa. |
| **Start Command**               | `91 <seq> 02` + `ver:u16 LE` + `token:4` (parsed in `FlutterNative` `0x5F7218`) **[Observed]**                                                                                                         | `91 01 02 40 00 <token:4>` (`device_ff15.py:52`) **[Observed]**                                                                       | **Identical opcode format.**                                                                                                                                                   |
| **Start Reply (11 B payload)**  | `Lw0;->f(2, payload)` (`0x1F2764+0x84`): checks `len == 11`; reads LE `cursor:i32` → `Lz73.f`, `blockSize:i32` → `Lw0.h`, `packetSize:i16` → `Lw0.i`, `ready:u8 == 1` → `Lw0.f` **[Observed]**         | Unpacks `<IIHB` from `reply[3:14]` (14 B total); requires `cursor==0`, `block_size==512`, `ready==1`, `peer_limit>=20` **[Observed]** | **Identical layout.** APK allows resume (`cursor != 0`) and dynamic `blockSize` (default `4096`); `device_ff15.py` strictly enforces fresh `cursor == 0` and `512`.            |
| **First Block Frag**            | `Lw0;->j()` (`0x1F2C00`): `A0 <seq> <startAddr:i32 LE> <totalLen:i32 LE> <data>` (`10`-byte header) **[Observed]**                                                                                     | `A0 <seq> <offset:u32 LE> <512:u32 LE> <data[:limit-10]>` (`device_ff15.py:67`) **[Observed]**                                        | **Identical opcode format.**                                                                                                                                                   |
| **Continuation Frag**           | `Lw0;->i()` (`0x1F2A08`): `20 <seq> <data>` (`2`-byte header) **[Observed]**                                                                                                                           | `20 <seq> <data[:limit-2]>` (`device_ff15.py:71`) **[Observed]**                                                                      | **Identical opcode format.**                                                                                                                                                   |
| **Default Chunk / Block**       | `Lw0.<init>`: `blockSize = 4096 (0x1000)`, `packetSize = 240 (0xF0)` (overridden by device Start Reply) **[Observed]**                                                                                 | `BLOCK = 512`, `limit = min(244, peer_limit, win_limit)` **[Observed]**                                                               | Compatible — device dictates actual `blockSize` and `peer_limit` in Start Reply.                                                                                               |
| **Pacing / Delay**              | `Lw0;->h()`: `150 ms` `postDelayed` before `sendOtaStart`; `OutputStream.write`+`flush` synchronous (no per-packet sleep) **[Observed]**                                                               | `await asyncio.sleep(0.004)` (`4 ms`) after each BLE `write-without-response` **[Observed]**                                          | SPP is stream-oriented with RFCOMM credit flow control; BLE `FF15` needs explicit 4 ms scheduling slot.                                                                        |
| **Response Timeout**            | `Lw0;->k()`: **`10,000 ms` (10 s)** `postDelayed` → `La83.TIMEOUT_RECEIVE_RESPONSE` (`2002` / `0x7D2`) **[Observed]**                                                                                  | `receive(15)` for handshake/start, `receive(90)` per block ACK **[Observed]**                                                         | `device_ff15.py`'s 90 s block timeout is much safer for NOR sector erase/readback CRC verification than 10 s.                                                                  |
| **Init / Retry Logic**          | `handleStartFota` (`0x60DCB4`): retries up to **`20 × 200 ms` (4 s)** waiting for `bluetrumBluetoothManager` init/ready, else error `0x1003` (`4099`). **No mid-transfer block retry.** **[Observed]** | Zero retries; fails fast on any unexpected ACK/timeout/disconnect **[Observed]**                                                      | Neither retries individual blocks automatically.                                                                                                                               |
| **Pre-transfer Identity Check** | Validates file exists, `size > 0`, `canRead()` (error `0x1005` / `4101`). **No pinned SHA-256 check.** **[Observed]**                                                                                  | Exact `857,088` B + pinned SHA-256 + GAIA `CORE` model `"MOONDROP MM3A"` / `"1.2.5"` + single-device BLE scan **[Observed]**          | `device_ff15.py` has far stronger pre-flight safety gates.                                                                                                                     |
| **Post-commit Handling**        | Receives `FINISH` event, updates progress `100`, calls `publishBlueOta(true)`. No special blue-LED hang workaround in `BluetrumFotaHandler`. **[Observed]**                                            | Expects `90 8B FF`, writes fsynced receipt `commit_confirmed`, waits up to `9 s` for device-initiated disconnect. **[Observed]**      | Official 1.2.5 Weibo notes warn user to manually power-cycle if LED stays solid.                                                                                               |

#### Exact APK Error Code Tables (`La83;` & `BluetrumFotaHandler.otaStatusFail`)

**[Observed]** From `La83.<clinit>` (`0x464DDC`) and `BluetrumFotaHandler.otaStatusFail(I)` (`0x60E244`):

- **Internal SDK Errors (`La83;`)**:
  - `2000` (`0x7D0`) `REPORT_FROM_DEVICE` (`"有点问题，错误代码"` + `deviceErrorCode:B`)
  - `2001` (`0x7D1`) `REFUSED_BY_DEVICE` (`"设备拒绝了升级"`, emitted when `Lw0.f == false` on cmd `2`)
  - `2002` (`0x7D2`) `TIMEOUT_RECEIVE_RESPONSE` (`"等待设备回复超时"`, 10 s timer)
  - `3000` (`0xBB8`) `DATA_READER_ERROR` (`"DataReader错误"`)
- **Flutter-Reported Error Codes (`BluetrumFotaHandler.otaStatusFail`)**:
  - `1` → `"Same firmware"`
  - `2` → `"Key not match"`
  - `11` (`0x0B`) → `"CRC error"` (matches `mm3a-switch` body readback CRC abort `status=11`!)
  - `4097` (`0x1001`) → `"Device refused"` (plus branch mapping for `"receive timeout"`, `"TWS disconnected, Stopping..."`, `"DataReader error"`, `"Unknown error"`)
  - `4099` (`0x1003`) → `"Connection not initialized/ready after 20 retries"` (`handleStartFota`)
  - `4101` (`0x1005`) → File missing / empty / unreadable / `DataReader` error (`handleStartFota`)

> **Open Question / Inference**: Why does `classes.dex` use SPP (`00001101`) while MM3A 1.2.5 `XCOD` also supports BLE `FF12`/`FF15`? Stock MM3A 1.2.5 firmware exposes the exact same `Lw0` command parser over both BLE `FF15` and its Classic SPP/alternate vendor tunnel (`0x10022648`, noted in Report 01 §4.2). The Android APK likely performs Bluetrum OTA over Classic SPP (higher throughput, no ATT MTU issues) while `mm3a-switch` uses BLE `FF15`. **Verification needed**: confirm on real hardware whether MOONDROP Link 2.0 on Android connects MM3A over Classic SPP `00001101` during official firmware updates.

---

### 1.3 New Official BLE Control Protocol (`BleSourceSwitch*`, Service `9ECA0000-...`)

**[Observed]** `classes.dex` contains a complete, un-obfuscated Kotlin package `com.moondroplab.moondrop.moondrop_app.native.ble.source.*` wired to Flutter via `BleSourceSwitchFlutterHandler` (`29` `bleSource*` method-channel names in `libapp.so`, plus `BleSourceSwitchDebugPage`).

#### GATT UUIDs (`BleSourceSwitchUuids`, `code=0x5FFD28`)

| Role                       | UUID                                   |
| -------------------------- | -------------------------------------- |
| **Service**                | `9ECA0000-7F3A-4F32-9A38-A91B2C6E0100` |
| **Command (TX, H→D)**      | `9ECA0001-7F3A-4F32-9A38-A91B2C6E0100` |
| **Notification (RX, D→H)** | `9ECA0003-7F3A-4F32-9A38-A91B2C6E0100` |
| **CCCD**                   | `00002902-0000-1000-8000-00805F9B34FB` |

_(Also observed in `classes.dex`: `00001101-0000-1000-8000-00805F9B34FB` Classic SPP, `00001107-D102-11E1-9B23-00025B00A5A5` Qualcomm GAIA RFCOMM, and `0000110B-0000-1000-8000-00805F9B34FB` A2DP Sink.)_

#### Frame Format & Client Timing (`BleSourceSwitchFrames` `0x5FE904`/`0x5FEF24`, `BleSourceSwitchClient`)

- **Wire Frame**: `[0xA5][version=0x01][messageId:u8][payloadLen:u8][payload: 0..255 B]`
  - Magic byte: `0xA5` (`-91` signed)
  - Protocol version: `0x01`
  - Payload max length: `255` bytes
- **Client Parameters (`BleSourceSwitchClient`)**:
  - `REQUEST_MTU = 247`
  - `DEFAULT_OPERATION_TIMEOUT_MS = 3000`
  - `POLL_INTERVAL_MS = 200` (for `setAudioSourceAndWait`)
  - Single in-flight command mutex (`OPERATION_IN_PROGRESS`)

#### Complete Command Table (`BleSourceCommand`, `code=0x5F972C`)

| ID (hex) | ID (dec) | Command Enum          | Key Payload / Response Layout                                                          |
| -------: | -------: | --------------------- | -------------------------------------------------------------------------------------- |
|   `0x00` |        0 | `GET_FW_VERSION`      | Rsp: `[status, major, minor, patch]` (3-byte version after status)                     |
|   `0x01` |        1 | `GET_AUDIO_SOURCE`    | Rsp: `[status, sourceId:u8]`                                                           |
|   `0x02` |        2 | `SET_AUDIO_SOURCE`    | Req: `[targetSource:u8]` (`0..255`); Rsp: `[status]`                                   |
|   `0x03` |        3 | `GET_CAPABILITY`      | Rsp: `[status, capBytes...]`                                                           |
|   `0x04` |        4 | `SET_POWER_OFF`       | Req: empty; Rsp: `[status]`                                                            |
|   `0x05` |        5 | `GET_DEVICE_VOLUME`   | Rsp: `[status, vol:u8]`                                                                |
|   `0x06` |        6 | `SET_DEVICE_VOLUME`   | Req: `[vol:u8]` (`0..255`); Rsp: `[status]`                                            |
|   `0x07` |        7 | `GET_PRESET_EQ`       | Rsp (`4 B`): `[status, ...]` (`parsePresetInfo`)                                       |
|   `0x08` |        8 | `SET_PRESET_EQ`       | Rsp: `[status]`                                                                        |
|   `0x09` |        9 | `GET_PEQ_CONFIG`      | Rsp (`8 B`): `[status, u8, u8, revision:u16 LE, preGain:i16 LE, bool:u8]`              |
|   `0x0A` |       10 | `SET_PEQ_PREGAIN`     | Rsp: `[status]`                                                                        |
|   `0x0B` |       11 | `GET_PEQ_POINT`       | Rsp (`9 B`): `[status, bandIdx:u8, freq:u16 LE, gain:i16 LE, q:u16 LE, filterType:u8]` |
|   `0x0C` |       12 | `SET_PEQ_POINT`       | Same point struct                                                                      |
|   `0x0D` |       13 | `COMMIT_PEQ`          | Rsp (`5 B`): `[status, revision:u16 LE, u8, bool:u8]`                                  |
|   `0x0E` |       14 | `GET_MIC_GAIN`        | Rsp (`9 B`): `[status, 4× u16/i16]` (`BleMicGainProtocolCodec`)                        |
|   `0x0F` |       15 | `SET_MIC_GAIN`        | Same mic gain fields                                                                   |
|   `0x11` |       17 | `GET_EARBUD_COLOR`    | Rsp (`2 B`): `[status, color:u8]`                                                      |
|   `0x13` |       19 | `GET_EARBUD_LANGUAGE` | Rsp (`2 B`): `[status, lang:u8]`                                                       |
|   `0x15` |       21 | `GET_EARBUD_SN_LEFT`  | Rsp (`14 B`): `[status, offset, len, total=20, chunk[10]]`                             |
|   `0x17` |       23 | `GET_EARBUD_SN_RIGHT` | Rsp (`14 B`): same 10-byte chunked SN read                                             |

_(Note: `BlePeqFilter` enum uses `0=PEAKING, 1=LOW_SHELF, 2=HIGH_SHELF, 3=LOW_PASS, 4=HIGH_PASS, 5=BAND_PASS, 6=NOTCH, 7=ALL_PASS, 255=UNKNOWN` — **different** from USB HID `EQ_UPDATE` where `0=DISABLED, 1=LOW_SHELF_2, 2=PEAKING, 3=HIGH_SHELF_2, 4=LOW_PASS_2, 5=HIGH_PASS_2`!)_

#### Notifications (`BleSourceNotificationId`, `0x5F9D30`) & Status Codes (`BleSourceStatusCode`, `0x5FC928`)

- **Notifications**: `0x86` `PRESET_EQ_CHANGED` (`3 B`), `0x87` `PEQ_COMMITTED` (`[rev:u16 LE, u8]`), `0x88` `MIC_GAIN_CHANGED` (`8 B`).
- **Status Codes**: `0=OK`, `1=FALSE`, `2=DENIED_BY_MODE`, `3=SAME_SOURCE`, `4=REVISION_CONFLICT`, `14 (0x0E)=READ_ONLY_PRESET`, `16 (0x10)=INVALID_OFFSET`, `17 (0x11)=STORAGE_ERROR`, `18 (0x12)=INFO_UNAVAILABLE`, `255 (0xFF)=UNKNOWN`.
- **Source IDs (`BleSourceSwitchFrames$SourceId`, `0x5FE600`)**: `0=BLUETOOTH`, `1=USB_AUDIO`, `2=WIRELESS_2_4G`, `3=AUX_LINE_IN`, `4=OPTICAL_SPDIF`, `5=COAXIAL`, `6=HDMI_ARC`, `7=LOCAL_PLAYER`, `127=AUTO_SELECT`, `254=NO_SIGNAL`, `255=UNKNOWN_INVALID`.

> **[Observed vs Inferred]** Stock MM3A `1.2.5` does **not** advertise or expose `9ECA0000-...` (Report 01 confirmed MM3A 1.2.5 exposes only `00001100` GAIA and `0000FF12` OTA). Therefore `BleSourceSwitch*` is MOONDROP's next-gen BLE speaker/dongle/earbud control protocol — it could be adopted by future MM3A firmware (`1.2.6+`?) or another product, so it is a **high-value reference schema** rather than active on `1.2.5`.

#### Mobile App `BluetrumUsbSettingV2Page` & `SPV_*` / GAIA Layer

- `libapp.so` references `BluetrumUsbSettingV2Page.dart` with failure logs specifically for **LED state**, **prompt tone** (`.pot` OTA), and **sensor state**, plus `setGainIndex`.
- `classes.dex` defines **26 `SPV_*` constants** (`SPV_PEQ_BAND_COUNT`, `SPV_PRE_GAIN_ERROR`, `SPV_EQ_ERROR`, `SPV_FACTORY_SETTINGS_ERROR`, `SPV_DAC_ADC_ERROR`, `SPV_LED_ERROR`, `SPV_POWER_OFF_TIMEOUT_ERROR`, `SPV_POWER_TIMEOUT_ERROR`, `SPV_STANDBY_TIMEOUT_ERROR`, `SPV_PROMPT_TONE_ERROR`, `SPV_ADC_VOL_ERROR`, `SPV_DAC_GAIN_ERROR`, `SPV_SELECTED_EQ_ERROR`, `SPV_SELECTED_PRESET_GAIN_ERROR`, `SPV_SKU_SN_ERROR`, `SPV_SPATIAL_AUDIO_ERROR`, `SPV_HEAD_TRACKING_ERROR`, `SPV_BUTTON_ACTIONS_ERROR`, `SPV_AUDIO_RESOURCE_ERROR`, `SPV_ANC_MODE_ERROR`, `SPV_SENSOR_ERROR`, `SPV_BATTERY_ERROR`, `SPV_FW_VERSION_ERROR`, `SPV_UPDATE_ERROR`, `SPV_UPGRADE_ERROR`, `SPV_UPGRADE_INVALID_URI`) — shared across MOONDROP's SPV/FreeDSP/BluetrumUSB product line.
- `SetBluetrumBandGainRequest` (`com.qualcomm.qti.gaiaclient.core.requests.qtil.SetBluetrumBandGainRequest`) wraps `(bandStart, bandEnd, totalGain, freqs[], qs[], types[], gains[])` inside Qualcomm's QTI GAIA client SDK (`V3MusicProcessingPlugin`), used for non-MM3A or legacy Bluetrum-over-GAIA PEQ paths.

---

## 2. MOONDROP Hub v1.11.2 Complete Protocol & Calibration Audit

### 2.1 Transport, Framing & Global Defaults (`hub/index-CWAwIwfA.js`)

**[Observed]** Default configuration object `x0` (`index-CWAwIwfA.js` @ `131512..131889`):

```js
{
  adcVolumeMin: -15,   adcVolumeMax: 15,  adcVolumeStep: 1.5,
  frequencyMin: 20,    frequencyMax: 2e4, frequencyStep: 1,
  gainMin: -18,        gainMax: 12,       gainStep: 0.1,
  preGainMin: -128,    preGainMax: 0,     preGainStep: 0.1,
  globalGainMin: -18,  globalGainMax: 0,  globalGainStep: 0.1,
  digitalGainMin: 0,   digitalGainMax: 15, digitalGainStep: 0.1,
  deviceVolumeMin: 0,  deviceVolumeMax: 60, deviceVolumeStep: 1,
  qMin: 0.1,           qMax: 10,          qStep: 0.01
}
```
Default timing `vr`: `DELAY_PEQ_WRITE_MS: 25`, `DELAY_OP_MS: 50`, `DELAY_FLASH_MS: 200`, `DELAY_WRITE_EQ_MS: 150`.  
MM3A driver class **`lo extends Im`** (`reportId: 75` = `0x4B`, `openSettleDelay: 1000`).  
`Gu(view, offset, cmd)` capability check: throws unless `view.getUint8(0) === 128 (0x80) && view.getUint8(1) === cmd && view.getUint8(2) === 1` and `value <= 1`.

### 2.2 Complete Hub v1.11.2 HID Command Map (`0x00..0xFF`)

All opcodes extracted from the three command tables (`Pe` for `Im`/MM3A, `ye` for `Mm`, `Ee` for `bt`) plus all 18 `Je({...})` feature descriptors in `index-CWAwIwfA.js`:

| Cmd (hex) | Dec | Symbol / Feature Key              | Driver(s)        | Payload / Encoding                                                                                                      | Gate / Notes                                                                                                                     |
| --------: | --: | --------------------------------- | ---------------- | ----------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
|    `0x01` |   1 | `EQ_SAVE_FLASH`                   | `Im`, `Mm`, `bt` | W: empty (`flashMs=200`)                                                                                                | Commits EQ slot & bands to Flash.                                                                                                |
|    `0x02` |   2 | `ADC_OFFSET`                      | `bt` only        | Q8.8 `i16 LE` (`[-15, 15]`, step `1.5`)                                                                                 | **Not** in MM3A `Im`.                                                                                                            |
|    `0x03` |   3 | `DAC_OFFSET` (`GlobalGain`)       | `Im`, `Mm`, `bt` | Q8.8 `i16 LE` (`[-18, 0]`, step `0.1`)                                                                                  | MM3A sets `supportGlobalGain: false`.                                                                                            |
|    `0x04` |   4 | `OFFSET_SAVE_FLASH`               | `Im`, `Mm`, `bt` | W: empty (`flashMs=200`)                                                                                                | Commits `PRE_GAIN` / `DAC_OFFSET`.                                                                                               |
|    `0x05` |   5 | `FLASH_CLEAR`                     | `Im`, `Mm`, `bt` | W: `u8 target` (`Im`/`bt`: `{ALL: 4}`; `Mm`: `{ADC:1, DAC:2, EQ:3, ALL:4}`)                                             | Triggered by `FactoryReset-vf4PHjLg.js` (resets EQ first, then calls `factoryReset()` + clears `localStorage` + waits `300 ms`). |
|    `0x09` |   9 | `EQ_UPDATE`                       | `Im`, `Mm`, `bt` | R: `[0, band]`; W: `[0, band, 0, 0, freq:u16, q:i16 Q8.8, gain:i16 Q8.8, type:u8]` (`11 B`, offset `+peqPayloadOffset`) | Filter IDs: `0=DISABLED, 1=LOW_SHELF_2, 2=PEAKING, 3=HIGH_SHELF_2, 4=LOW_PASS_2, 5=HIGH_PASS_2`.                                 |
|    `0x0A` |  10 | `EQ_COEFF`                        | `Mm`, `bt`       | Raw biquad coefficients                                                                                                 | **Not** in MM3A `Im`.                                                                                                            |
|    `0x0C` |  12 | `FIRMWARE_VERSION`                | `Im`, `Mm`, `bt` | R: ASCII string (`nr()`, null-stripped)                                                                                 | Used for `forceUpgradeMinVersion: "1.2.3"` & feature `minFirmware` gates.                                                        |
|    `0x0D` |  13 | `DONGLE_FIRMWARE_VERSION`         | `Mm`             | R: ASCII                                                                                                                | Dongle devices only.                                                                                                             |
|    `0x0F` |  15 | `EQ_ACTIVE`                       | `Im`, `Mm`, `bt` | R/W: `u8` (`0..3` presets, `63=0x3F` Custom PEQ)                                                                        | `writeEqMs=150`.                                                                                                                 |
|    `0x11` |  17 | `dacFilter`                       | `Je()`           | R/W: `u8` (`1=FAST_LL, 2=FAST_PC, 3=SLOW_LL, 4=SLOW_PC, 5=NON_OS` in `dac-BTHrpc0M.js`)                                 | Not enabled on MM3A.                                                                                                             |
|    `0x18` |  24 | `led` (override)                  | `USB20`          | `Ha({command: 24})`                                                                                                     | Override command ID used by one USB20 device.                                                                                    |
|    `0x1D` |  29 | `dacMode`                         | `Je()`           | R/W: `u8` (`0=CLASS_H, 1=CLASS_AB` in `dac-BTHrpc0M.js`)                                                                | Not enabled on MM3A.                                                                                                             |
|    `0x23` |  35 | `PRE_GAIN`                        | `Im`, `Mm`, `bt` | R/W: `i16 LE` Q8.8 (`[-128.0, 0.0]` dB, step `0.1`)                                                                     | Enabled on MM3A (`supportPreGain: true`).                                                                                        |
|    `0x24` |  36 | `deviceVolume` / `touchActionsV2` | `Je()`           | `deviceVolume`: `u8` (`0..60`, step `1`); `touchActionsV2`: `5 B` nibble pairs                                          | **Shared opcode ID 36** across mutually exclusive product types! Not enabled on MM3A.                                            |
|    `0x25` |  37 | `ancModeV2` / `micMute`           | `Je()`           | `ancModeV2`: `u8` (`0..2`); `micMute`: `u8` (`0/1`)                                                                     | **Shared opcode ID 37**; not enabled on MM3A.                                                                                    |
|    `0x26` |  38 | `gainLevel`                       | `Je()`           | R/W: `u8`                                                                                                               | Not enabled on MM3A.                                                                                                             |
|    `0x27` |  39 | `batteryLevel` / `BATTERY_LEVEL`  | `Je()` / `Mm`    | R: `payload[4] !== 0 ? payload[5] : 0`                                                                                  | Battery devices only.                                                                                                            |
|    `0x28` |  40 | `led`                             | `Je()`           | R/W: `u8` (`0/1`)                                                                                                       | Not in MM3A `features[]` (though `MM3AControl` live-verified `0x28` works on MM3A 1.2.5!).                                       |
|    `0x29` |  41 | `wearDetect`                      | `Je()`           | R/W: `u8` (`0/1`)                                                                                                       | Earbuds only.                                                                                                                    |
|    `0x2B` |  43 | `promptTone`                      | `Je()`           | R/W (`3 B`): `[enabled:u8, volume:u8, conf:u8]`                                                                         | **Enabled on MM3A** with `minFirmware: "1.2.6"`.                                                                                 |
|    `0x2C` |  44 | `SKU_SN`                          | `Im`, `Mm`       | R: `[color:u8, lang:u8, sn[20]]`                                                                                        | Parsed by `Ya()`.                                                                                                                |
|    `0x30` |  48 | `lrChannelReverse`                | `Je()`           | R/W: `u8` (`0/1`), decoded via **`Gu(e, t, 48)`**                                                                       | **Enabled on MM3A**.                                                                                                             |
|    `0x31` |  49 | `DONGLE_STATUS`                   | `Mm`             | R                                                                                                                       | Dongle only.                                                                                                                     |
|    `0x32` |  50 | `ancWindNoiseV3`                  | `Je()`           | R/W: `u8` (`0/1`)                                                                                                       | ANC TWS only.                                                                                                                    |
|    `0x33` |  51 | `ancModeV3`                       | `Je()`           | R/W: `u8` (`0=OFF, 1=NC, 2=TP` / submodes `1,3,4,5`)                                                                    | ANC TWS only.                                                                                                                    |
|    `0x34` |  52 | `dualMicEnc`                      | `Je()`           | R/W: `u8` (`0/1`)                                                                                                       | TWS only.                                                                                                                        |
|    `0x35` |  53 | `ancSwitchConfV3`                 | `Je()`           | R/W (`5 B`): `[state, ancOn, ancOff, tp, order]`                                                                        | ANC TWS only. **Missing** from `moondrop-mm3a-tuner` constants.                                                                  |
|    `0x37` |  55 | `digitalGain`                     | `Je()`           | R/W (`1 B`): `round(dB * 10)` (`0.0..15.0 dB`, encoding max `25.5 dB`)                                                  | Not enabled on MM3A.                                                                                                             |
|    `0x38` |  56 | `digitalGainSwitch`               | `Je()`           | R/W: `u8` (`0/1`)                                                                                                       | Not enabled on MM3A.                                                                                                             |
|    `0x39` |  57 | `autoSleep`                       | `Je()`           | R/W: `u8` (`0/1`), decoded via **`Gu(e, t, 57)`**                                                                       | **Enabled on MM3A**.                                                                                                             |
|    `0xFF` | 255 | `UPGRADE_ENTER`                   | `bt` only        | W                                                                                                                       | **Not** in MM3A `Im`.                                                                                                            |

### 2.3 Discrepancies & Bugs Found in `moondrop-mm3a-tuner` (and Other Clients)

| #   | Area                                            | Official Hub v1.11.2 Behavior                                                                                                                                                                                                                      | `moondrop-mm3a-tuner` / Client Behavior                                                                                                                                                      | Severity                                          |
| --- | ----------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- |
| 1   | **`PRE_GAIN` max limit**                        | `x0.preGainMax = 0` (`[-128.0, 0.0]` dB).                                                                                                                                                                                                          | `hid.js:32` allows `preGainMax: 12` (`+3/+6/+9/+12 dB` buttons!), contradicting Hub v1.11.2 & its own `docs/PROTOCOL.md:29`.                                                                 | **High** (risk of clipping/undefined FW behavior) |
| 2   | **`duckPreGainOnEqWrite` write order**          | `index-ps-34gMh.js`: `setPEQMode(false)` → **`setPreGain(getPreGainMin(), false)`** (`-128 dB`) → `setPEQData(bands, false)` → `setPreGain(u, false)` → `setGlobalGain(d, false)` → `saveToFlash()`.                                               | Matches concept, though `tuner` additionally writes `OFFSET_SAVE_FLASH (0x04)` after `0x01`, whereas Hub `Im` (`MM3A`) calls `saveEQToFlash()` (`0x01`) **only** when `writeToFlash()` runs. | Low / Minor (extra flash wear)                    |
| 3   | **`PromptTone` `conf` byte & OTA flow**         | `PromptTone-CNGl0JT4.js` calls `GET /prompt-tone-otas/all?productUuid=<uuid>&sku=<sku>` (header `language`), maps `promptToneIndex → conf`, and warns user to flash prompt-tone pack when changing `conf` (not just toggling `enabled`/`volume`!). | `tuner` hardcodes `conf = 0` and has no voice-pack selection.                                                                                                                                | Medium                                            |
| 4   | **`DacFilterType` enum mismatch**               | `dac-BTHrpc0M.js`: **`1=FAST_LL, 2=FAST_PC, 3=SLOW_LL, 4=SLOW_PC, 5=NON_OS`** (1-based!).                                                                                                                                                          | `tuner` `index.html:488-494` labels `0..4` (0-based!).                                                                                                                                       | Medium (off-by-one if used on DAC devices)        |
| 5   | **`ERASE_TARGET` values**                       | `Im` (`MM3A`) defines only `{ ALL: 4 }`; `Mm` adds `{ ADC: 1, DAC: 2, EQ: 3, ALL: 4 }`.                                                                                                                                                            | `tuner` defines only `ALL: 4` (matches MM3A `Im`).                                                                                                                                           | OK                                                |
| 6   | **USB Firmware Upgrade (`BluetrumUpgradeSdk`)** | `index-CWAwIwfA.js`: `wm.parse()` and `bm.create*Request()` throw `"not implemented yet"`; `Im.enterUpgradeMode()` throws `"Bluetrum firmware upgrade protocol is not implemented yet"`.                                                           | Not implemented (consistent).                                                                                                                                                                | Info                                              |
| 7   | **`Gu()` strict check on `0x30`/`0x39`**        | Throws if `rep[0] != 0x80 \|\| rep[1] != cmd \|\| rep[2] != 1 \|\| rep[3] > 1`.                                                                                                                                                                    | `tuner` swallows errors with `.catch(() => default)`, hiding unsupported features; `MM3AControl` matches `Gu()`.                                                                             | Medium                                            |

### 2.4 `tuning.worker-B6MZZOdl.js` & Speaker Calibration Audit

**[Observed]**

- `tuning.worker-B6MZZOdl.js` (`52,787` B) is a Comlink Web Worker wrapper around **`tuning_calibration-CDpvrBru.wasm`** (Emscripten module).
- Exposes `createCalibrationContext`, `autoEQ` (`frequencies, measured, target, fs, filterCount, minFreq, maxFreq, minQ, maxQ, minGain, maxGain, smoothN, fillValley, precision`), `searchCandidates`, and `runStereoCalibration(processingConfig, eqParams)`.
- `index-ps-34gMh.js` ships 4 stereo speaker calibration target curves: `hifi.txt`, `monitor.txt`, `movie.txt`, `vocal.txt`.
- **No MM3A-specific DSP quirk or hidden HID command** exists inside `tuning.worker-B6MZZOdl.js`; all calibration results write back as standard 8-band PEQ (`0x09`) + `PRE_GAIN` (`0x23`).

---

## 3. `XRES.bin` Resource Partition Reverse Engineering

### 3.1 Binary Container Format (`224,768` B / `0x36E00`, Identical in 1.2.3 / 1.2.4 / 1.2.5)

**[Observed]** `XRES.bin` is a flat, little-endian Bluetrum resource pack mapped at XIP flash base **`0x11000000`**:

| Offset             |                   Size | Field / Value         | Notes                                                                                                                        |
| ------------------ | ---------------------: | --------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| `0x00000..0x00003` |                    4 B | `C5 CE D4 D2`         | MSB-set ASCII `"ENTR"` (`0x45\|0x80, 0x4E\|0x80, 0x54\|0x80, 0x52\|0x80`).                                                   |
| `0x00004..0x0001B` |                   24 B | `00` × 24             | Reserved / zero padding.                                                                                                     |
| `0x0001C..0x0001F` |                    4 B | `A3 00 00 00` (`163`) | `u32 LE` total directory entry count.                                                                                        |
| `0x00020..0x0147F` | `163 × 32` = `5,216` B | Directory Table       | Each 32-byte record: `char name[24]` (null-padded ASCII) + `u32 LE flash_addr` (`0x11000000 + file_offset`) + `u32 LE size`. |
| `0x01480..0x36C9F` |            `219,168` B | Contiguous Payloads   | **Zero gaps** between non-zero entries! Zero-size stubs share the next entry's offset.                                       |
| `0x36CA0..0x36DFF` |                `352` B | `00` × 352            | Zero padding to 512-byte sector boundary (`0x36E00`).                                                                        |

_(In `.fot` containers, `XRES` starts at `0x98E00` with a further `0x600` padding to 4 KiB boundary `0xD0200`, encrypted per 512 B sector with LFSR key `0x00000000 ^ sector_crc`.)_

### 3.2 Key Sub-Format Findings

1. **Custom MOONDROP Chimes (6 files, ID3v2.3 `TIT2="finch blue c?"`, MPEG2 Layer 3, `16 kbps`, `16 kHz`, mono)**:
   - `en_poweron.mp3` (`960` B, `TLEN=356 ms`, `mean -27.3 dB / max -18.0 dB`, SHA-256 `134475ecf1b1...`)
   - `en_poweroff.mp3` (`960` B, `TLEN=352 ms`, `mean -28.1 dB / max -16.7 dB`, SHA-256 `719a6d3c9a8f...`)
   - `en_mode_change.mp3` (`960` B, `TLEN=341 ms`, `mean -29.2 dB / max -15.3 dB`, SHA-256 `b174461ae84e...`)
   - `en_connected.mp3` (`1,664` B, `TLEN=720 ms`, `mean -28.3 dB / max -18.2 dB`, SHA-256 `2cfd1965917f...`)
   - `en_disconnect.mp3` (`1,440` B, `TLEN=584 ms`, `mean -28.2 dB / max -19.5 dB`, SHA-256 `525fc1cfd004...`)
   - `en_pairing.mp3` (`2,752` B, `TLEN=1240 ms`, `mean -32.2 dB / max -18.3 dB`, SHA-256 `cd5cf98d83ad...`)
2. **Pre-existing Silent MP3 Stub**:
   - **`en_aux_mode.mp3`** (`0x03240`, `160` B): MPEG2 L3, `24 kbps`, `22.05 kHz`, mono, duration **`0.05 s`**, **`mean_volume: -91.0 dB`, `max_volume: -91.0 dB`** (pure silence!). Referenced in `XCOD.asm` at `0x1001F910`.
3. **Non-MP3 Encoded Tones (3 files)**: `ring.mp3` (`3,680` B, `89c2fcaa...`), `update.mp3` (`1,504` B, `9ca4e9cc...`), `update_done.mp3` (`1,152` B, `9c7ce914...`). Format **[Unknown]** (likely Bluetrum proprietary tone / scrambled MP3 / ADPCM).
4. **Bluetrum SDK Stock Voice Prompts (22 files)**: `en_bt_mode.mp3`, `en_usb_mode.mp3` (`mean -17.3 dB / max -6.2 dB`), `en_camera_*`, `en_clock_mode`, `en_fm_mode`, `en_low_battery`, `en_max_vol` (`16 kbps 16 kHz`), `en_num_0..9`, `en_pc_mode`, `en_sdcard_mode`, `en_spk_mode`. Notice `XCOD.asm` references `en_mode_change.mp3` at 3 mode-switch sites (`0x1001E704`, `0x1001EE3E`, `0x1001FC62`) rather than `en_bt_mode.mp3`/`en_usb_mode.mp3`.
5. **`dsp_eff_par.bin` (`0x01480`, `1,280` B)**: Magic `44 53 50 F9 04 00` (`"DSP"`), contains Bluetrum SDK DSP effect parameter blocks: `DSP_MIX`, `DSP_BAT`, `DSP_V3D`, `DSP_VOL`, `DSP_DELA`, `DSP_REVE`, `DSP_HOWL`, `DSP_ECHO`, `DSP_FREQ`, `DSP_PRVE`, `DSP_PITC`, `DSP_VBAS`, `DSP_VORE`, `DSP_AVOL`.
6. **Bluetrum `.eq` (55 files, 18 unique SHA-256) & `.drc` (55 files, 13 unique SHA-256)**:
   - `.eq` header: `b"Eq"`, `ver:u8`, `spr_id:u8`, `band_count:u32 BE` (`5`, `8`, `10`, or `12`), followed by filter parameter/coefficient data and 32-byte zero alignment padding. Note **19 files share one identical blob** (`9801fd38`, incl. `eq_dacl.eq`, `eq_dacr.eq`, `eq_iis_l.eq`, `eq_linein_l.eq`), and **27 `.drc` files share `bf516408`** — confirming most are default SDK templates rather than bespoke MM3A speaker tuning (MM3A's speaker crossover/tuning lives on the two external **ACM8625S** chips via `XCOD` I2C tables `ACM_HP`/`ACM_LP`/`ACM_POST`, consistent with Report 03).
7. **HiFi 4 DSP Firmware (2 non-zero entries, `109,888` B total = 48.9% of `XRES.bin`)**:
   - `hifi4_iram.bin` (`0x1BF60`, `1,568` B)
   - `hifi4_sram.bin` (`0x1C580`, `108,320` B) — contains ASCII symbols `mic_eq_drc_init`, `vol_l:`, `vol_r:`, `music_eq_drc_init`, `msc_stereo_mbdrc_eq_set_param`, `eq_param_set_by_calcula`, `ipc_pcm-`.

### 3.3 Complete `XRES.bin` Entry Table (All 163 Entries)

|   # | Name                  | Flash Addr   | File Offset | Size (B) | Magic (first 8 B)  | Format / Notes                                               | Direct `XCOD.asm` Ref (`lui 0x11000`)      |
| --: | --------------------- | ------------ | ----------- | -------: | ------------------ | ------------------------------------------------------------ | ------------------------------------------ |
|   0 | `dsp_eff_par.bin`     | `0x11001480` | `0x01480`   |    1,280 | `445350f904004453` | Bluetrum DSP effect table (`DSP`)                            | —                                          |
|   1 | `fw5000.upd`          | `0x11001980` | `0x01980`   |        0 | —                  | Empty stub (0 B)                                             | —                                          |
|   2 | `ring.mp3`            | `0x11001980` | `0x01980`   |    3,680 | `89c2fcaa17faa78b` | Encoded tone/audio (non-MP3 magic)                           | 0x10023986 (.addr)                         |
|   3 | `take_photo.mp3`      | `0x110027E0` | `0x027E0`   |        0 | —                  | Empty stub (0 B)                                             | 0x10025A42 (0 B stub)                      |
|   4 | `update.mp3`          | `0x110027E0` | `0x027E0`   |    1,504 | `9ca4e9cc029cb2ed` | Encoded tone/audio (non-MP3 magic)                           | —                                          |
|   5 | `update_done.mp3`     | `0x11002DC0` | `0x02DC0`   |    1,152 | `9c7ce9140244b235` | Encoded tone/audio (non-MP3 magic)                           | 0x10024F7C (.size)                         |
|   6 | `en_aux_mode.mp3`     | `0x11003240` | `0x03240`   |      160 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono) — **silence (-91 dB)** | 0x1001F910 (.size)                         |
|   7 | `en_bt_mode.mp3`      | `0x110032E0` | `0x032E0`   |    3,616 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | —                                          |
|   8 | `en_callout.mp3`      | `0x11004100` | `0x04100`   |        0 | —                  | Empty stub (0 B)                                             | —                                          |
|   9 | `en_call_hangup.mp3`  | `0x11004100` | `0x04100`   |        0 | —                  | Empty stub (0 B)                                             | 0x100239F2 (0 B stub)                      |
|  10 | `en_call_reject.mp3`  | `0x11004100` | `0x04100`   |        0 | —                  | Empty stub (0 B)                                             | 0x10023A02 (0 B stub)                      |
|  11 | `en_camera_mode.mp3`  | `0x11004100` | `0x04100`   |    3,296 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | —                                          |
|  12 | `en_camera_off.mp3`   | `0x11004DE0` | `0x04DE0`   |    3,552 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | —                                          |
|  13 | `en_camera_on.mp3`    | `0x11005BC0` | `0x05BC0`   |    3,456 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | —                                          |
|  14 | `en_clock_mode.mp3`   | `0x11006940` | `0x06940`   |    2,912 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | —                                          |
|  15 | `en_connected.mp3`    | `0x110074A0` | `0x074A0`   |    1,664 | `4944330300000000` | MP3 (ID3v2.3, MPEG2 L3 16 kbps 16 kHz mono)                  | 0x10023992 (.addr)                         |
|  16 | `en_conn_hid.mp3`     | `0x11007B20` | `0x07B20`   |        0 | —                  | Empty stub (0 B)                                             | —                                          |
|  17 | `en_disconnect.mp3`   | `0x11007B20` | `0x07B20`   |    1,440 | `4944330300000000` | MP3 (ID3v2.3, MPEG2 L3 16 kbps 16 kHz mono)                  | 0x100239A2 (.addr)                         |
|  18 | `en_discon_hid.mp3`   | `0x110080C0` | `0x080C0`   |        0 | —                  | Empty stub (0 B)                                             | —                                          |
|  19 | `en_fm_mode.mp3`      | `0x110080C0` | `0x080C0`   |    3,392 | `fff330c400004804` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | —                                          |
|  20 | `en_game_mode.mp3`    | `0x11008E00` | `0x08E00`   |        0 | —                  | Empty stub (0 B)                                             | 0x100239E2 (0 B stub)                      |
|  21 | `en_language.mp3`     | `0x11008E00` | `0x08E00`   |        0 | —                  | Empty stub (0 B)                                             | —                                          |
|  22 | `en_left_ch.mp3`      | `0x11008E00` | `0x08E00`   |        0 | —                  | Empty stub (0 B)                                             | —                                          |
|  23 | `en_low_battery.mp3`  | `0x11008E00` | `0x08E00`   |    6,368 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | —                                          |
|  24 | `en_max_vol.mp3`      | `0x1100A6E0` | `0x0A6E0`   |    3,264 | `fff328c400000003` | MP3 (MPEG2 L3 16 kbps 16 kHz mono)                           | 0x100239C2 (.addr), 0x10027608 (.size)     |
|  25 | `en_mode_change.mp3`  | `0x1100B3A0` | `0x0B3A0`   |      960 | `4944330300000000` | MP3 (ID3v2.3, MPEG2 L3 16 kbps 16 kHz mono)                  | 0x1001E704, 0x1001EE3E, 0x1001FC62 (.size) |
|  26 | `en_music_mode.mp3`   | `0x1100B760` | `0x0B760`   |        0 | —                  | Empty stub (0 B)                                             | 0x100239D2 (0 B stub)                      |
|  27 | `en_num_0.mp3`        | `0x1100B760` | `0x0B760`   |    3,008 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | 0x100238E4 (.addr)                         |
|  28 | `en_num_1.mp3`        | `0x1100C320` | `0x0C320`   |    2,144 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | 0x100238F6 (.addr)                         |
|  29 | `en_num_2.mp3`        | `0x1100CB80` | `0x0CB80`   |    2,368 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | 0x10023906 (.addr)                         |
|  30 | `en_num_3.mp3`        | `0x1100D4C0` | `0x0D4C0`   |    2,528 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | 0x10023916 (.addr)                         |
|  31 | `en_num_4.mp3`        | `0x1100DEA0` | `0x0DEA0`   |    2,208 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | 0x10023926 (.addr)                         |
|  32 | `en_num_5.mp3`        | `0x1100E740` | `0x0E740`   |    2,432 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | 0x10023936 (.addr)                         |
|  33 | `en_num_6.mp3`        | `0x1100F0C0` | `0x0F0C0`   |    2,304 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | 0x10023946 (.addr)                         |
|  34 | `en_num_7.mp3`        | `0x1100F9C0` | `0x0F9C0`   |    2,368 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | 0x10023956 (.addr)                         |
|  35 | `en_num_8.mp3`        | `0x11010300` | `0x10300`   |    1,888 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | 0x10023966 (.addr)                         |
|  36 | `en_num_9.mp3`        | `0x11010A60` | `0x10A60`   |    2,304 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | 0x10023976 (.addr)                         |
|  37 | `en_pairing.mp3`      | `0x11011360` | `0x11360`   |    2,752 | `4944330300000000` | MP3 (ID3v2.3, MPEG2 L3 16 kbps 16 kHz mono)                  | 0x100239B2 (.addr)                         |
|  38 | `en_pc_mode.mp3`      | `0x11011E20` | `0x11E20`   |    3,552 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | —                                          |
|  39 | `en_poweroff.mp3`     | `0x11012C00` | `0x12C00`   |      960 | `4944330300000000` | MP3 (ID3v2.3, MPEG2 L3 16 kbps 16 kHz mono)                  | 0x1001F87E (.size)                         |
|  40 | `en_poweron.mp3`      | `0x11012FC0` | `0x12FC0`   |      960 | `4944330300000000` | MP3 (ID3v2.3, MPEG2 L3 16 kbps 16 kHz mono)                  | 0x10024EAA, 0x10025094 (.addr)             |
|  41 | `en_priv_call.mp3`    | `0x11013380` | `0x13380`   |        0 | —                  | Empty stub (0 B)                                             | —                                          |
|  42 | `en_rec_start.mp3`    | `0x11013380` | `0x13380`   |        0 | —                  | Empty stub (0 B)                                             | —                                          |
|  43 | `en_redialing.mp3`    | `0x11013380` | `0x13380`   |        0 | —                  | Empty stub (0 B)                                             | 0x100254AC, 0x10025988 (0 B stub)          |
|  44 | `en_right_ch.mp3`     | `0x11013380` | `0x13380`   |        0 | —                  | Empty stub (0 B)                                             | —                                          |
|  45 | `en_sdcard_mode.mp3`  | `0x11013380` | `0x13380`   |    3,936 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | —                                          |
|  46 | `en_spk_mode.mp3`     | `0x110142E0` | `0x142E0`   |    3,456 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | —                                          |
|  47 | `en_take_photo.mp3`   | `0x11015060` | `0x15060`   |        0 | —                  | Empty stub (0 B)                                             | —                                          |
|  48 | `en_usb_mode.mp3`     | `0x11015060` | `0x15060`   |    5,280 | `fff330c400000003` | MP3 (MPEG2 L3 24 kbps 22.05 kHz mono)                        | —                                          |
|  49 | `en_wait4conn.mp3`    | `0x11016500` | `0x16500`   |        0 | —                  | Empty stub (0 B)                                             | —                                          |
|  50 | `eq_96k_classic.eq`   | `0x11016500` | `0x16500`   |      288 | `457101070000000a` | Bluetrum EQ (`Eq`, v1, spr=7, 10 bands)                      | —                                          |
|  51 | `eq_96k_country.eq`   | `0x11016620` | `0x16620`   |      288 | `457101070000000a` | Bluetrum EQ (`Eq`, v1, spr=7, 10 bands)                      | —                                          |
|  52 | `eq_96k_jazz.eq`      | `0x11016740` | `0x16740`   |      288 | `457101070000000a` | Bluetrum EQ (`Eq`, v1, spr=7, 10 bands)                      | —                                          |
|  53 | `eq_96k_normal.eq`    | `0x11016860` | `0x16860`   |      288 | `457101070000000a` | Bluetrum EQ (`Eq`, v1, spr=7, 10 bands)                      | —                                          |
|  54 | `eq_96k_pop.eq`       | `0x11016980` | `0x16980`   |      288 | `457101070000000a` | Bluetrum EQ (`Eq`, v1, spr=7, 10 bands)                      | —                                          |
|  55 | `eq_96k_rock.eq`      | `0x11016AA0` | `0x16AA0`   |      288 | `457101070000000a` | Bluetrum EQ (`Eq`, v1, spr=7, 10 bands)                      | —                                          |
|  56 | `eq_acc_12b_l.eq`     | `0x11016BC0` | `0x16BC0`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
|  57 | `eq_acc_12b_r.eq`     | `0x11016D20` | `0x16D20`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
|  58 | `eq_acc_l.drc`        | `0x11016E80` | `0x16E80`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  59 | `eq_acc_r.drc`        | `0x11016F00` | `0x16F00`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  60 | `eq_adc_eq_0.eq`      | `0x11016F80` | `0x16F80`   |      160 | `4571010100000005` | Bluetrum EQ (`Eq`, v1, spr=1, 5 bands)                       | —                                          |
|  61 | `eq_adc_eq_1.eq`      | `0x11017020` | `0x17020`   |      160 | `4571010100000005` | Bluetrum EQ (`Eq`, v1, spr=1, 5 bands)                       | —                                          |
|  62 | `eq_adc_eq_2.eq`      | `0x110170C0` | `0x170C0`   |      160 | `4571010100000005` | Bluetrum EQ (`Eq`, v1, spr=1, 5 bands)                       | —                                          |
|  63 | `eq_adc_eq_3.eq`      | `0x11017160` | `0x17160`   |      160 | `4571010100000005` | Bluetrum EQ (`Eq`, v1, spr=1, 5 bands)                       | —                                          |
|  64 | `eq_bt_mic_16k.drc`   | `0x11017200` | `0x17200`   |      128 | `4452020200000004` | Bluetrum DRC (`DR`, v2, spr=2, n=4)                          | —                                          |
|  65 | `eq_bt_mic_16k.eq`    | `0x11017280` | `0x17280`   |      256 | `4571010300000008` | Bluetrum EQ (`Eq`, v1, spr=3, 8 bands)                       | —                                          |
|  66 | `eq_bt_mic_8k.drc`    | `0x11017380` | `0x17380`   |      128 | `4452020200000004` | Bluetrum DRC (`DR`, v2, spr=2, n=4)                          | —                                          |
|  67 | `eq_bt_mic_8k.eq`     | `0x11017400` | `0x17400`   |      256 | `4571010200000008` | Bluetrum EQ (`Eq`, v1, spr=2, 8 bands)                       | —                                          |
|  68 | `eq_classic.eq`       | `0x11017500` | `0x17500`   |      288 | `457101010000000a` | Bluetrum EQ (`Eq`, v1, spr=1, 10 bands)                      | —                                          |
|  69 | `eq_country.eq`       | `0x11017620` | `0x17620`   |      288 | `457101010000000a` | Bluetrum EQ (`Eq`, v1, spr=1, 10 bands)                      | —                                          |
|  70 | `eq_dacl.eq`          | `0x11017740` | `0x17740`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
|  71 | `eq_dacl441.eq`       | `0x110178A0` | `0x178A0`   |      352 | `457101000000000c` | Bluetrum EQ (`Eq`, v1, spr=0, 12 bands)                      | —                                          |
|  72 | `eq_dacl_bp.drc`      | `0x11017A00` | `0x17A00`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  73 | `eq_dacl_bp441.drc`   | `0x11017A80` | `0x17A80`   |      128 | `4452020000000004` | Bluetrum DRC (`DR`, v2, spr=0, n=4)                          | —                                          |
|  74 | `eq_dacl_hp.drc`      | `0x11017B00` | `0x17B00`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  75 | `eq_dacl_hp441.drc`   | `0x11017B80` | `0x17B80`   |      128 | `4452020000000004` | Bluetrum DRC (`DR`, v2, spr=0, n=4)                          | —                                          |
|  76 | `eq_dacl_lp.drc`      | `0x11017C00` | `0x17C00`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  77 | `eq_dacl_lp441.drc`   | `0x11017C80` | `0x17C80`   |      128 | `4452020000000004` | Bluetrum DRC (`DR`, v2, spr=0, n=4)                          | —                                          |
|  78 | `eq_dacl_post.drc`    | `0x11017D00` | `0x17D00`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  79 | `eq_dacl_post.eq`     | `0x11017D80` | `0x17D80`   |      256 | `4571010100000008` | Bluetrum EQ (`Eq`, v1, spr=1, 8 bands)                       | —                                          |
|  80 | `eq_dacl_post441.eq`  | `0x11017E80` | `0x17E80`   |      256 | `4571010100000008` | Bluetrum EQ (`Eq`, v1, spr=1, 8 bands)                       | —                                          |
|  81 | `eq_dacm.eq`          | `0x11017F80` | `0x17F80`   |      288 | `457101010000000a` | Bluetrum EQ (`Eq`, v1, spr=1, 10 bands)                      | —                                          |
|  82 | `eq_dacm_hp.drc`      | `0x110180A0` | `0x180A0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  83 | `eq_dacm_lp.drc`      | `0x11018120` | `0x18120`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  84 | `eq_dacm_post.drc`    | `0x110181A0` | `0x181A0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  85 | `eq_dacm_post.eq`     | `0x11018220` | `0x18220`   |      256 | `4571010100000008` | Bluetrum EQ (`Eq`, v1, spr=1, 8 bands)                       | —                                          |
|  86 | `eq_dacr.eq`          | `0x11018320` | `0x18320`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
|  87 | `eq_dacr441.eq`       | `0x11018480` | `0x18480`   |      352 | `457101000000000c` | Bluetrum EQ (`Eq`, v1, spr=0, 12 bands)                      | —                                          |
|  88 | `eq_dacr_bp.drc`      | `0x110185E0` | `0x185E0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  89 | `eq_dacr_bp441.drc`   | `0x11018660` | `0x18660`   |      128 | `4452020000000004` | Bluetrum DRC (`DR`, v2, spr=0, n=4)                          | —                                          |
|  90 | `eq_dacr_hp.drc`      | `0x110186E0` | `0x186E0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  91 | `eq_dacr_hp441.drc`   | `0x11018760` | `0x18760`   |      128 | `4452020000000004` | Bluetrum DRC (`DR`, v2, spr=0, n=4)                          | —                                          |
|  92 | `eq_dacr_lp.drc`      | `0x110187E0` | `0x187E0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  93 | `eq_dacr_lp441.drc`   | `0x11018860` | `0x18860`   |      128 | `4452020000000004` | Bluetrum DRC (`DR`, v2, spr=0, n=4)                          | —                                          |
|  94 | `eq_dacr_post.drc`    | `0x110188E0` | `0x188E0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
|  95 | `eq_dacr_post.eq`     | `0x11018960` | `0x18960`   |      256 | `4571010100000008` | Bluetrum EQ (`Eq`, v1, spr=1, 8 bands)                       | —                                          |
|  96 | `eq_dacr_post441.eq`  | `0x11018A60` | `0x18A60`   |      256 | `4571010000000008` | Bluetrum EQ (`Eq`, v1, spr=0, 8 bands)                       | —                                          |
|  97 | `eq_dac_18b_l.eq`     | `0x11018B60` | `0x18B60`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
|  98 | `eq_dac_18b_r.eq`     | `0x11018CC0` | `0x18CC0`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
|  99 | `eq_dac_l.drc`        | `0x11018E20` | `0x18E20`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 100 | `eq_dac_r.drc`        | `0x11018EA0` | `0x18EA0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 101 | `eq_hires_48k.eq`     | `0x11018F20` | `0x18F20`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 102 | `eq_hires_normal.drc` | `0x11019080` | `0x19080`   |      128 | `4452020400000004` | Bluetrum DRC (`DR`, v2, spr=4, n=4)                          | —                                          |
| 103 | `eq_hires_normal.eq`  | `0x11019100` | `0x19100`   |      288 | `457101040000000a` | Bluetrum EQ (`Eq`, v1, spr=4, 10 bands)                      | —                                          |
| 104 | `eq_iis1_l.drc`       | `0x11019220` | `0x19220`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 105 | `eq_iis1_l.eq`        | `0x110192A0` | `0x192A0`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 106 | `eq_iis1_r.drc`       | `0x11019400` | `0x19400`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 107 | `eq_iis1_r.eq`        | `0x11019480` | `0x19480`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 108 | `eq_iis_l.drc`        | `0x110195E0` | `0x195E0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 109 | `eq_iis_l.eq`         | `0x11019660` | `0x19660`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 110 | `eq_iis_r.drc`        | `0x110197C0` | `0x197C0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 111 | `eq_iis_r.eq`         | `0x11019840` | `0x19840`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 112 | `eq_jazz.eq`          | `0x110199A0` | `0x199A0`   |      288 | `457101010000000a` | Bluetrum EQ (`Eq`, v1, spr=1, 10 bands)                      | —                                          |
| 113 | `eq_kara_mic0.drc`    | `0x11019AC0` | `0x19AC0`   |      128 | `4452020000000004` | Bluetrum DRC (`DR`, v2, spr=0, n=4)                          | —                                          |
| 114 | `eq_kara_mic1.drc`    | `0x11019B40` | `0x19B40`   |      128 | `4452020000000004` | Bluetrum DRC (`DR`, v2, spr=0, n=4)                          | —                                          |
| 115 | `eq_lineinl_dnr.drc`  | `0x11019BC0` | `0x19BC0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 116 | `eq_lineinr_dnr.drc`  | `0x11019C40` | `0x19C40`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 117 | `eq_linein_l.eq`      | `0x11019CC0` | `0x19CC0`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 118 | `eq_linein_l_hp.drc`  | `0x11019E20` | `0x19E20`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 119 | `eq_linein_l_lp.drc`  | `0x11019EA0` | `0x19EA0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 120 | `eq_linein_l_p.drc`   | `0x11019F20` | `0x19F20`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 121 | `eq_linein_ml.eq`     | `0x11019FA0` | `0x19FA0`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 122 | `eq_linein_mr.eq`     | `0x1101A100` | `0x1A100`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 123 | `eq_linein_pl.eq`     | `0x1101A260` | `0x1A260`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 124 | `eq_linein_pr.eq`     | `0x1101A3C0` | `0x1A3C0`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 125 | `eq_linein_r.eq`      | `0x1101A520` | `0x1A520`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 126 | `eq_linein_r_hp.drc`  | `0x1101A680` | `0x1A680`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 127 | `eq_linein_r_lp.drc`  | `0x1101A700` | `0x1A700`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 128 | `eq_linein_r_p.drc`   | `0x1101A780` | `0x1A780`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 129 | `eq_micl.eq`          | `0x1101A800` | `0x1A800`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 130 | `eq_micl_2_mdac.eq`   | `0x1101A960` | `0x1A960`   |      256 | `4571010100000008` | Bluetrum EQ (`Eq`, v1, spr=1, 8 bands)                       | —                                          |
| 131 | `eq_micl_dnr.drc`     | `0x1101AA60` | `0x1AA60`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 132 | `eq_micl_hp.drc`      | `0x1101AAE0` | `0x1AAE0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 133 | `eq_micl_lp.drc`      | `0x1101AB60` | `0x1AB60`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 134 | `eq_micl_mid.eq`      | `0x1101ABE0` | `0x1ABE0`   |      160 | `4571010100000005` | Bluetrum EQ (`Eq`, v1, spr=1, 5 bands)                       | —                                          |
| 135 | `eq_micl_post.drc`    | `0x1101AC80` | `0x1AC80`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 136 | `eq_micl_post.eq`     | `0x1101AD00` | `0x1AD00`   |      256 | `4571010100000008` | Bluetrum EQ (`Eq`, v1, spr=1, 8 bands)                       | —                                          |
| 137 | `eq_micl_rms.drc`     | `0x1101AE00` | `0x1AE00`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 138 | `eq_micr.eq`          | `0x1101AE80` | `0x1AE80`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 139 | `eq_micr_2_mdac.eq`   | `0x1101AFE0` | `0x1AFE0`   |      256 | `4571010100000008` | Bluetrum EQ (`Eq`, v1, spr=1, 8 bands)                       | —                                          |
| 140 | `eq_micr_dnr.drc`     | `0x1101B0E0` | `0x1B0E0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 141 | `eq_micr_hp.drc`      | `0x1101B160` | `0x1B160`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 142 | `eq_micr_lp.drc`      | `0x1101B1E0` | `0x1B1E0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 143 | `eq_micr_mid.eq`      | `0x1101B260` | `0x1B260`   |      160 | `4571010100000005` | Bluetrum EQ (`Eq`, v1, spr=1, 5 bands)                       | —                                          |
| 144 | `eq_micr_post.drc`    | `0x1101B300` | `0x1B300`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 145 | `eq_micr_post.eq`     | `0x1101B380` | `0x1B380`   |      256 | `4571010100000008` | Bluetrum EQ (`Eq`, v1, spr=1, 8 bands)                       | —                                          |
| 146 | `eq_micr_rms.drc`     | `0x1101B480` | `0x1B480`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 147 | `eq_msc_front.eq`     | `0x1101B500` | `0x1B500`   |      288 | `457101010000000a` | Bluetrum EQ (`Eq`, v1, spr=1, 10 bands)                      | —                                          |
| 148 | `eq_musicl_rms.drc`   | `0x1101B620` | `0x1B620`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 149 | `eq_musicm_rms.drc`   | `0x1101B6A0` | `0x1B6A0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 150 | `eq_musicr_rms.drc`   | `0x1101B720` | `0x1B720`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 151 | `eq_normal.drc`       | `0x1101B7A0` | `0x1B7A0`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 152 | `eq_normal.eq`        | `0x1101B820` | `0x1B820`   |      288 | `457101010000000a` | Bluetrum EQ (`Eq`, v1, spr=1, 10 bands)                      | —                                          |
| 153 | `eq_pop.eq`           | `0x1101B940` | `0x1B940`   |      288 | `457101010000000a` | Bluetrum EQ (`Eq`, v1, spr=1, 10 bands)                      | —                                          |
| 154 | `eq_rock.eq`          | `0x1101BA60` | `0x1BA60`   |      288 | `457101010000000a` | Bluetrum EQ (`Eq`, v1, spr=1, 10 bands)                      | —                                          |
| 155 | `eq_sdadc.drc`        | `0x1101BB80` | `0x1BB80`   |      128 | `4452020200000004` | Bluetrum DRC (`DR`, v2, spr=2, n=4)                          | —                                          |
| 156 | `eq_usb_drc.drc`      | `0x1101BC00` | `0x1BC00`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 157 | `eq_usb_eq.eq`        | `0x1101BC80` | `0x1BC80`   |      256 | `4571010100000008` | Bluetrum EQ (`Eq`, v1, spr=1, 8 bands)                       | —                                          |
| 158 | `eq_v3d_drc.drc`      | `0x1101BD80` | `0x1BD80`   |      128 | `4452020100000004` | Bluetrum DRC (`DR`, v2, spr=1, n=4)                          | —                                          |
| 159 | `eq_v3d_eq.eq`        | `0x1101BE00` | `0x1BE00`   |      352 | `457101010000000c` | Bluetrum EQ (`Eq`, v1, spr=1, 12 bands)                      | —                                          |
| 160 | `hifi4_dram.bin`      | `0x1101BF60` | `0x1BF60`   |        0 | —                  | Empty stub (0 B)                                             | —                                          |
| 161 | `hifi4_iram.bin`      | `0x1101BF60` | `0x1BF60`   |    1,568 | `00c54910d54920e5` | HiFi 4 DSP IRAM image                                        | —                                          |
| 162 | `hifi4_sram.bin`      | `0x1101C580` | `0x1C580`   |  108,320 | `aa002d0100000000` | HiFi 4 DSP SRAM firmware                                     | —                                          |

_(Note: `XCOD.asm` direct `lui 0x11000` scan catches explicit static loads only; indirect table/filename-based lookups for `.eq`/`.drc`/`hifi4_*.bin` are not resolved by this pattern.)_

### 3.4 Customization Feasibility Assessment

| Customization                                             | Mechanism                                                                                                                                                                                                                                                                                                                                                                                                                                                             | Feasibility & Risk                                                                                                                                                                                                                                                                 |
| --------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Silence startup / shutdown / mode-switch / BT prompts** | Point directory entries `#25`, `#39`, `#40`, `#15`, `#17`, `#37`, `#24` to `en_aux_mode.mp3` (`0x11003240`, `size = 160` B silent MP3) — OR overwrite their MP3 payload in-place with `en_aux_mode.mp3` bytes (keeping directory sizes/offsets untouched, or shrinking cleanly). Re-encrypt `XRES` with LFSR key `0`, update `XRES` sector CRCs (`0x98A10+`), region table entry 1 aggregate CRC (`0xD045C`), and FOT header CRCs (`0x3C`, `0xFE`, mirror `0xD0200`). | **VERY HIGH / LOW RISK.** Stock `XCOD` already plays `en_aux_mode.mp3` (160 B, `-91 dB`) cleanly. **In-place redirect to `0x11003240` avoids moving `hifi4_sram.bin`!** _(Note: validate in emulator / verify whether `update_done.mp3` etc. require distinct length.)_            |
| **Replace voice prompts with custom chimes/tones**        | Encode short mono MPEG2 L3 (`16 kbps / 16 kHz` or `24 kbps / 22.05 kHz`), keep total `XRES` payload `≤ 0x36E00` (`224,768` B; note ~352 B free tail, plus ~30 KB reclaimable from unreferenced `en_camera_*`/`en_fm_mode`/`en_clock_mode`/`en_sdcard_mode`/`en_spk_mode`!).                                                                                                                                                                                           | **HIGH / LOW–MEDIUM RISK.** Requires repackaging `XRES` and recalculating all CRCs (never alter entry count or order, since `XCOD` hardcodes byte offsets into the directory table!).                                                                                              |
| **Modify Bluetrum internal `.eq`/`.drc` tables**          | Edit `eq_*.eq`/`eq_*.drc` blobs.                                                                                                                                                                                                                                                                                                                                                                                                                                      | **LOW VALUE / UNKNOWN.** Most `.eq`/`.drc` entries are duplicated SDK defaults; MM3A speaker crossover/voicing runs on the external `ACM8625S` amps (`XCOD` `ACM_HP`/`ACM_LP`/`ACM_POST`). Only useful if confirming HiFi 4 DSP applies `eq_dacl.eq` or `eq_usb_eq.eq` at runtime. |
| **Patch `hifi4_sram.bin` DSP firmware**                   | Xtensa HiFi 4 binary (`108,320` B).                                                                                                                                                                                                                                                                                                                                                                                                                                   | **HARD / HIGH RISK.** Separate Xtensa ISA toolchain needed; only justified if L/R swap or volume cannot be done in RV32 `XCOD` or `ACM8625S` I2C.                                                                                                                                  |

---

## 4. Open Unknowns

1. **APK OTA transport on real MM3A hardware**: Verify via HCI snoop / logcat whether MOONDROP Link 2.0 on Android flashes MM3A via Classic SPP `00001101` (`BluetrumFotaHandler`) or another path.
2. **Exact `ring.mp3` / `update.mp3` / `update_done.mp3` encoding**: Non-MP3 headers (`89c2fcaa`, `9ca4e9cc`, `9c7ce914`) — identify whether Bluetrum SBC/mSBC/ADPCM or scrambled MP3.
3. **Runtime activation of `XRES` `.eq`/`.drc` entries**: Confirm via `XCOD` disassembly which (if any) of the 110 `.eq`/`.drc` blobs are actually loaded by `music_eq_drc_init` vs unused SDK templates.
4. **Whether `9ECA0000` (`BleSourceSwitch*`) appears in future MM3A `1.2.6+` firmware**: Re-check `api/v1/related-product-ota/search` for MM3A UUID `7898e618-1559-4bf4-8edc-79924a796906` when `1.2.6+` releases.
5. **Exact `BleEqProtocolCodec` request encoders & `BleSourceSwitchScanner.parseManufacturerData` company ID**: `parseManufacturerData` checks byte `0xA1` (`161`); full manufacturer ID & `buildSetPoint`/`buildSetPreGain` encoders remain in adjacent inner methods if ever implementing a `9ECA0000` client.
6. **Hardware verification of Hub `promptTone` (`CMD 43`), `PRE_GAIN > 0`, and `XRES` silent-prompt patch**: Not yet tested on physical hardware (outside static-analysis scope).
