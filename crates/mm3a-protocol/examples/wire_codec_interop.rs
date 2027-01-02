//! Rust `mm3a-protocol` ↔ Unicorn 编译固件 `.fot` 真字节契约闭环辅助驱动。
//!
//! 两种运行模式（均零外部依赖、零 `unsafe` / `unwrap` / `expect`）：
//! - `--dump-requests`：使用真实 `mm3a_protocol::{hid, gaia}` 编码全部 HID `0x24..0x3E` 与
//!   BLE GAIA `F31 op 0x01..0x0F` 请求帧，以 `key=hex` 行输出到 stdout；
//! - `--verify-responses`：从 stdin 读取 Unicorn 运行 `MM3A-v2-full.fot` / `MM3A-v2-debug.fot`
//!   捕获的真实固件响应字节（`key=hex`），逐项送入真实 `mm3a_protocol::{hid, gaia}` 解码器验证。

#![allow(clippy::too_many_lines)]

use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::io::{self, Read as _};
use std::process::ExitCode;

use mm3a_protocol::constants::{
    HID_CAP_PEQ_18BAND, HID_DEBUG_SUBOP_ACM_I2C_READ, HID_DEBUG_SUBOP_ACM_I2C_WRITE, HID_OP_READ,
    HID_SNAPSHOT_PAGE_STATUS, HID_SNAPSHOT_PAGE_VU, MASTER_VOL_MAX_FINE, MASTER_VOL_MAX_LEGACY,
    V2_COMPAT_FLAG_FINE_VOL_100, V2_COMPAT_FLAG_PEQ_18BAND,
};
use mm3a_protocol::gaia::{self, gaia_ops};
use mm3a_protocol::hid;
use mm3a_protocol::{
    DebugRingEvent, FilterType, FirmwareTrack, HidCommand, InputSource, LedConfig, LedMode,
    MuteAction, PeqBand, PersistenceMode, V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_PROMPT_TONE_MUTED,
    V2PeqExtNvram, VolumeCommand,
};

fn build_reference_peq_18_bands() -> [PeqBand; 18] {
    let freqs: [u16; 18] = [
        32, 62, 125, 250, 500, 1_000, 2_500, 6_000, 62, 155, 240, 400, 800, 1_600, 3_200, 5_000,
        9_000, 14_000,
    ];
    std::array::from_fn(|i| {
        #[allow(clippy::cast_possible_truncation)]
        let idx = i as u8;
        match i {
            0 => PeqBand {
                index: idx,
                freq_hz: freqs[i],
                q: 0.75,
                gain_db: 1.5,
                filter_type: FilterType::LowShelf,
            },
            7 => PeqBand {
                index: idx,
                freq_hz: freqs[i],
                q: 1.25,
                gain_db: -2.0,
                filter_type: FilterType::Peaking,
            },
            8 => PeqBand {
                index: idx,
                freq_hz: freqs[i],
                q: 2.0,
                gain_db: 4.5,
                filter_type: FilterType::Peaking,
            },
            9 => PeqBand {
                index: idx,
                freq_hz: freqs[i],
                q: 2.5,
                gain_db: -3.0,
                filter_type: FilterType::Peaking,
            },
            15 => PeqBand::off(idx),
            17 => PeqBand {
                index: idx,
                freq_hz: freqs[i],
                q: 0.75,
                gain_db: 1.5,
                filter_type: FilterType::HighShelf,
            },
            _ => PeqBand {
                index: idx,
                freq_hz: freqs[i],
                q: 1.0,
                gain_db: 0.0,
                filter_type: FilterType::Peaking,
            },
        }
    })
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn from_hex(hex: &str) -> Result<Vec<u8>, String> {
    let clean: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    if !clean.len().is_multiple_of(2) {
        return Err(format!("奇数长度 hex 字符串: {clean}"));
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for idx in (0..clean.len()).step_by(2) {
        let b = u8::from_str_radix(&clean[idx..idx + 2], 16)
            .map_err(|e| format!("非法 hex `{}`: {e}", &clean[idx..idx + 2]))?;
        out.push(b);
    }
    Ok(out)
}

fn dump_requests() -> Result<(), String> {
    let mut rows: Vec<(String, Vec<u8>)> = Vec::new();
    let mut push_hid = |name: &str, res: Result<[u8; 64], _>| -> Result<(), String> {
        let frame = res.map_err(|e| format!("{name} 编码失败: {e}"))?;
        rows.push((name.to_owned(), frame.to_vec()));
        Ok(())
    };

    // --- USB HID 0x24..0x3D (v2-full) ---
    push_hid(
        "hid_24_set_abs",
        hid::encode_master_vol_command(VolumeCommand::Absolute {
            level: 11,
            mute: MuteAction::Unmute,
            persistence: PersistenceMode::Temporary,
        }),
    )?;
    push_hid(
        "hid_24_set_rel_up",
        hid::encode_master_vol_command(VolumeCommand::RelativeStep {
            delta: 2,
            unmute_on_up: true,
        }),
    )?;
    push_hid(
        "hid_24_set_mute_toggle",
        hid::encode_master_vol_command(VolumeCommand::MuteOnly(MuteAction::Toggle)),
    )?;
    push_hid(
        "hid_24_set_rel_down_keep_mute",
        hid::encode_master_vol_command(VolumeCommand::RelativeStep {
            delta: -1,
            unmute_on_up: true,
        }),
    )?;
    push_hid(
        "hid_24_get",
        hid::encode_hid_read(HidCommand::MasterVol, &[]),
    )?;
    // v2.2 精细主音量（0..=100）互操作向量（供 Unicorn v2.2 固件可选消费校验）
    push_hid(
        "hid_24_set_fine_abs",
        hid::encode_master_vol_command(VolumeCommand::Absolute {
            level: 75,
            mute: MuteAction::Unmute,
            persistence: PersistenceMode::Temporary,
        }),
    )?;
    push_hid(
        "hid_24_set_fine_rel_up",
        hid::encode_master_vol_command(VolumeCommand::RelativeStep {
            delta: 10,
            unmute_on_up: true,
        }),
    )?;
    push_hid(
        "hid_25_set",
        hid::encode_led_ctrl_write(&LedConfig::from_mode(
            LedMode::CustomRgb,
            180,
            [10, 20, 30],
            false,
        )),
    )?;
    push_hid(
        "hid_25_set_vu",
        hid::encode_led_ctrl_write(&LedConfig::from_mode(
            LedMode::VuRhythm,
            210,
            [0x11, 0x44, 0x99],
            false,
        )),
    )?;
    push_hid("hid_25_get", hid::encode_hid_read(HidCommand::LedCtrl, &[]))?;
    push_hid(
        "hid_26_page0",
        hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_STATUS),
    )?;
    push_hid(
        "hid_26_page1",
        hid::encode_status_snapshot_read(HID_SNAPSHOT_PAGE_VU),
    )?;
    push_hid(
        "hid_29_set",
        hid::encode_boot_config_write_with_persistence(
            Some(InputSource::Optical),
            V2_FLAG_BOOT_SOURCE_OVERRIDE | V2_FLAG_PROMPT_TONE_MUTED,
            V2_FLAG_BOOT_SOURCE_OVERRIDE | V2_FLAG_PROMPT_TONE_MUTED,
            PersistenceMode::Temporary,
        ),
    )?;
    push_hid("hid_29_get", hid::encode_boot_config_read())?;
    push_hid(
        "hid_2a_set",
        hid::encode_sleep_timeout_write_with_persistence(900, PersistenceMode::Temporary),
    )?;
    push_hid(
        "hid_2a_get",
        hid::encode_hid_read(HidCommand::SleepTimeout, &[]),
    )?;
    push_hid("hid_2e_set_on", hid::encode_off_timer_write(true, 30))?;
    push_hid(
        "hid_2e_get",
        hid::encode_hid_read(HidCommand::OffTimer, &[]),
    )?;
    push_hid("hid_2e_set_off", hid::encode_off_timer_write(false, 0))?;
    push_hid(
        "hid_30_set",
        hid::encode_lr_reverse_write_with_persistence(true, PersistenceMode::Temporary),
    )?;
    push_hid(
        "hid_30_get",
        hid::encode_hid_read(HidCommand::LrReverse, &[]),
    )?;
    push_hid(
        "hid_39_set",
        hid::encode_auto_sleep_write_with_persistence(false, PersistenceMode::Temporary),
    )?;
    push_hid(
        "hid_39_get",
        hid::encode_hid_read(HidCommand::AutoSleep, &[]),
    )?;
    push_hid("hid_3b_get", hid::encode_vu_telemetry_v21_read())?;
    push_hid(
        "hid_3c_game_set",
        hid::encode_bt_game_mode_write_with_persistence(true, PersistenceMode::Temporary),
    )?;
    push_hid("hid_3c_game_get", hid::encode_bt_game_mode_read())?;
    push_hid("hid_3c_pair", hid::encode_bt_enter_pairing())?;
    push_hid("hid_3c_clear_pdl", hid::encode_bt_clear_pdl())?;
    push_hid(
        "hid_3c_mp_set",
        hid::encode_bt_multipoint_labs_write_with_persistence(
            true,
            true,
            PersistenceMode::Temporary,
        ),
    )?;
    push_hid("hid_3c_mp_get", hid::encode_bt_multipoint_labs_read())?;
    push_hid(
        "hid_3d_bal_set",
        hid::encode_lr_balance_write_with_persistence(-1.5, 0.0, PersistenceMode::Temporary),
    )?;
    push_hid("hid_3d_bal_get", hid::encode_lr_balance_read())?;
    push_hid("hid_3d_mono_set", hid::encode_mono_downmix_write(true))?;
    push_hid("hid_3d_mono_get", hid::encode_mono_downmix_read())?;

    // --- USB HID 0x3D sub 0x80/0x81 & 0x3E sub 0/1/2 (v2-debug) ---
    push_hid("hid_3e_arm_set", hid::encode_debug_agent_arm_write(true))?;
    push_hid("hid_3e_arm_get", hid::encode_debug_agent_arm_read())?;
    push_hid("hid_3e_ring_get", hid::encode_debug_agent_ring_log_read())?;
    push_hid(
        "hid_3e_peek_v2cfg",
        hid::encode_debug_agent_ram_peek(0x0002_BBE0, 16),
    )?;
    push_hid(
        "hid_3d_i2c_write",
        hid::encode_hid_write(
            HidCommand::AcousticCalib,
            &[HID_DEBUG_SUBOP_ACM_I2C_WRITE, 0x58, 0x00, 0x07, 1, 0x42],
        ),
    )?;
    push_hid(
        "hid_3d_i2c_read",
        hid::encode_hid_read(
            HidCommand::AcousticCalib,
            &[HID_DEBUG_SUBOP_ACM_I2C_READ, 0x58, 0x00, 0x07, 1],
        ),
    )?;

    // --- BLE GAIA F31 op 0x01..0x0F ---
    let mut push_gaia = |name: &str, pdu: Vec<u8>| {
        rows.push((name.to_owned(), pdu));
    };
    push_gaia("f31_01_get", gaia::f31_get_auto_sleep());
    push_gaia(
        "f31_02_set",
        gaia::f31_set_auto_sleep_with_persistence(true, 720, PersistenceMode::Temporary)
            .map_err(|e| format!("f31_02_set: {e}"))?,
    );
    push_gaia("f31_03_get", gaia::f31_get_master_vol());
    push_gaia(
        "f31_04_abs",
        gaia::f31_set_master_vol_command(VolumeCommand::Absolute {
            level: 10,
            mute: MuteAction::Unmute,
            persistence: PersistenceMode::Temporary,
        })
        .map_err(|e| format!("f31_04_abs: {e}"))?,
    );
    push_gaia(
        "f31_04_rel",
        gaia::f31_set_master_vol_command(VolumeCommand::RelativeStep {
            delta: 2,
            unmute_on_up: true,
        })
        .map_err(|e| format!("f31_04_rel: {e}"))?,
    );
    push_gaia(
        "f31_04_toggle",
        gaia::f31_set_master_vol_command(VolumeCommand::MuteOnly(MuteAction::Toggle))
            .map_err(|e| format!("f31_04_toggle: {e}"))?,
    );
    push_gaia(
        "f31_04_fine_abs",
        gaia::f31_set_master_vol_command(VolumeCommand::Absolute {
            level: 65,
            mute: MuteAction::Unmute,
            persistence: PersistenceMode::Temporary,
        })
        .map_err(|e| format!("f31_04_fine_abs: {e}"))?,
    );
    push_gaia(
        "f31_04_fine_rel",
        gaia::f31_set_master_vol_command(VolumeCommand::RelativeStep {
            delta: -15,
            unmute_on_up: true,
        })
        .map_err(|e| format!("f31_04_fine_rel: {e}"))?,
    );
    push_gaia("f31_05_get", gaia::f31_get_led_ctrl());
    push_gaia(
        "f31_06_set",
        gaia::f31_set_led_ctrl(&LedConfig::from_mode(
            LedMode::CustomRgb,
            140,
            [1, 2, 3],
            false,
        ))
        .map_err(|e| format!("f31_06_set: {e}"))?,
    );
    push_gaia(
        "f31_06_set_vu",
        gaia::f31_set_led_ctrl(&LedConfig::from_mode(
            LedMode::VuRhythm,
            175,
            [0x22, 0x66, 0xCC],
            false,
        ))
        .map_err(|e| format!("f31_06_set_vu: {e}"))?,
    );
    push_gaia("f31_07_get", gaia::f31_get_compact_snapshot());
    push_gaia("f31_08_get", gaia::f31_get_boot_config());
    push_gaia(
        "f31_09_set",
        gaia::f31_set_boot_config_with_persistence(
            Some(InputSource::Usb),
            V2_FLAG_BOOT_SOURCE_OVERRIDE,
            V2_FLAG_BOOT_SOURCE_OVERRIDE,
            PersistenceMode::Temporary,
        )
        .map_err(|e| format!("f31_09_set: {e}"))?,
    );
    push_gaia("f31_0a_get", gaia::f31_get_vu_telemetry());
    push_gaia(
        "f31_0b_set",
        gaia::f31_set_bt_game_mode_with_persistence(true, PersistenceMode::Temporary)
            .map_err(|e| format!("f31_0b_set: {e}"))?,
    );
    push_gaia("f31_0b_get", gaia::f31_get_bt_game_mode());
    push_gaia(
        "f31_0c_pair",
        gaia::f31_bt_enter_pairing().map_err(|e| format!("f31_0c_pair: {e}"))?,
    );
    push_gaia(
        "f31_0d_clear_pdl",
        gaia::f31_bt_clear_pdl().map_err(|e| format!("f31_0d_clear_pdl: {e}"))?,
    );
    push_gaia(
        "f31_0e_set",
        gaia::f31_set_bt_multipoint_labs_with_persistence(true, true, PersistenceMode::Temporary)
            .map_err(|e| format!("f31_0e_set: {e}"))?,
    );
    push_gaia("f31_0e_get", gaia::f31_get_bt_multipoint_labs());
    push_gaia(
        "f31_0f_bal_set",
        gaia::f31_set_lr_balance_with_persistence(-1.0, 0.0, PersistenceMode::Temporary)
            .map_err(|e| format!("f31_0f_bal_set: {e}"))?,
    );
    push_gaia("f31_0f_bal_get", gaia::f31_get_lr_balance());
    push_gaia(
        "f31_0f_mono_set",
        gaia::f31_set_mono_downmix(true).map_err(|e| format!("f31_0f_mono_set: {e}"))?,
    );
    push_gaia("f31_0f_mono_get", gaia::f31_get_mono_downmix());

    // --- 18 段硬件 PEQ（USB HID 0x09 0..=17 + BLE GAIA F5 0x0A05/0x0A06 + F31 op 0x10 + V2PeqExtNvram 76 B）---
    let ref_bands = build_reference_peq_18_bands();
    for band in &ref_bands {
        push_gaia(
            &format!("f5_0a06_set_{}", band.index),
            gaia::f5_set_peq_band_ext(band, -4.5, false)
                .map_err(|e| format!("f5_0a06_set_{}: {e}", band.index))?,
        );
    }
    push_gaia(
        "f5_0a05_page0",
        gaia::f5_get_peq_page(0).map_err(|e| format!("f5_0a05_page0: {e}"))?,
    );
    push_gaia(
        "f5_0a05_page1",
        gaia::f5_get_peq_page(1).map_err(|e| format!("f5_0a05_page1: {e}"))?,
    );
    push_gaia("f31_10_eq_save", gaia::f31_eq_save_flash());
    drop(push_gaia);

    for band in &ref_bands {
        let set_frame = hid::encode_peq_band_write(band)
            .map_err(|e| format!("hid_09_set_{} 编码失败: {e}", band.index))?;
        rows.push((format!("hid_09_set_{}", band.index), set_frame.to_vec()));
        let get_frame = hid::encode_peq_band_read(band.index)
            .map_err(|e| format!("hid_09_get_{} 编码失败: {e}", band.index))?;
        rows.push((format!("hid_09_get_{}", band.index), get_frame.to_vec()));
    }
    let save_frame = hid::encode_hid_write(HidCommand::EqSaveFlash, &[])
        .map_err(|e| format!("hid_01_eq_save 编码失败: {e}"))?;
    rows.push(("hid_01_eq_save".to_owned(), save_frame.to_vec()));

    let ext_nvram = V2PeqExtNvram {
        bands_ext: std::array::from_fn(|i| ref_bands[8 + i]),
        ..V2PeqExtNvram::default()
    };
    let ext_nvram_bytes = ext_nvram
        .encode()
        .map_err(|e| format!("V2PeqExtNvram::encode 失败: {e}"))?;
    rows.push(("nvram_peq_ext_76b".to_owned(), ext_nvram_bytes.to_vec()));

    for (k, bytes) in rows {
        println!("{k}={}", to_hex(&bytes));
    }
    Ok(())
}

fn require_bytes<'a>(map: &'a BTreeMap<String, Vec<u8>>, key: &str) -> Result<&'a [u8], String> {
    map.get(key)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("缺少响应字段 `{key}`"))
}

fn verify_responses() -> Result<usize, String> {
    let mut raw = String::new();
    io::stdin()
        .read_to_string(&mut raw)
        .map_err(|e| format!("读取 stdin 失败: {e}"))?;

    let mut map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            return Err(format!("非法键值行: {trimmed}"));
        };
        map.insert(k.to_owned(), from_hex(v)?);
    }

    let mut checked = 0_usize;

    // 1. HID 0x24: abs(11) -> rel(+2)=13 -> toggle(muted=true) -> rel(-1, keep muted)=12
    //    兼容旧版 16 档与 v2.2 100 档固件。
    let (vol, muted, max_vol) = hid::decode_master_vol_response(require_bytes(&map, "hid_24_get")?)
        .map_err(|e| format!("hid_24_get 解码失败: {e}"))?;
    if (vol, muted) != (12, true) || !matches!(max_vol, MASTER_VOL_MAX_LEGACY | MASTER_VOL_MAX_FINE)
    {
        return Err(format!(
            "hid_24_get 状态不匹配: got=({vol}, {muted}, {max_vol}), want=(12, true, 16|100)"
        ));
    }
    checked += 1;

    if let Some(fine_bytes) = map.get("hid_24_get_fine") {
        let (fvol, fmuted, fmax) = hid::decode_master_vol_response(fine_bytes)
            .map_err(|e| format!("hid_24_get_fine 解码失败: {e}"))?;
        if (fvol, fmuted, fmax) != (85, false, MASTER_VOL_MAX_FINE) {
            return Err(format!(
                "hid_24_get_fine 状态不匹配: got=({fvol}, {fmuted}, {fmax}), want=(85, false, 100)"
            ));
        }
        checked += 1;
    }

    // 2. HID 0x25 LED
    let led = hid::decode_led_ctrl_response(require_bytes(&map, "hid_25_get")?)
        .map_err(|e| format!("hid_25_get 解码失败: {e}"))?;
    if !led.custom_rgb_enabled || led.brightness != 180 || (led.r, led.g, led.b) != (10, 20, 30) {
        return Err(format!("hid_25_get 字段不匹配: {led:?}"));
    }
    checked += 1;

    // 3. HID 0x26 page 0 (v2-full) & page 1 (VU)
    let snap_full = hid::decode_status_snapshot_response(
        require_bytes(&map, "hid_26_page0_full")?,
        "1.2.5-v2-full",
    )
    .map_err(|e| format!("hid_26_page0_full 解码失败: {e}"))?;
    if snap_full.track != FirmwareTrack::V2Full
        || snap_full.master_volume != 12
        || !snap_full.muted
        || snap_full.sleep.timeout_sec != 900
        || snap_full.boot_default_source != Some(InputSource::Optical)
    {
        return Err(format!("hid_26_page0_full 字段不匹配: {snap_full:?}"));
    }
    checked += 1;

    let hid_26_p1_raw = require_bytes(&map, "hid_26_page1")?;
    let vu_p1 = hid::decode_vu_telemetry_response(hid_26_p1_raw)
        .map_err(|e| format!("hid_26_page1 解码失败: {e}"))?;
    let fine_vol_consistent = if max_vol == MASTER_VOL_MAX_FINE {
        vu_p1.supports_fine_vol_100()
            && vu_p1.reported_master_vol_max() == Some(MASTER_VOL_MAX_FINE)
    } else {
        !vu_p1.supports_fine_vol_100()
    };
    if vu_p1.left_peak != 0xFF00
        || !vu_p1.clipping
        || vu_p1.sample_rate_hz != Some(96_000)
        || vu_p1.max_peq_bands != Some(18)
        || (vu_p1.ext_cap_bits.unwrap_or(0) & HID_CAP_PEQ_18BAND) == 0
        || !fine_vol_consistent
    {
        return Err(format!("hid_26_page1 字段不匹配: {vu_p1:?}"));
    }
    let build_info_p1 = hid::decode_hid26_p1_build_info(hid_26_p1_raw)
        .map_err(|e| format!("hid_26_page1 build_info 解码失败: {e}"))?
        .ok_or_else(|| "hid_26_page1 未上报非零 build_revision".to_owned())?;
    if build_info_p1.track != FirmwareTrack::V2Full
        || build_info_p1.build_revision < 2
        || build_info_p1.compat_flags != (V2_COMPAT_FLAG_PEQ_18BAND | V2_COMPAT_FLAG_FINE_VOL_100)
    {
        return Err(format!(
            "hid_26_page1 build_info 字段不匹配: {build_info_p1:?}"
        ));
    }
    checked += 1;

    // 4. HID 0x29 BOOT_CONFIG
    let boot = hid::decode_boot_config_response(require_bytes(&map, "hid_29_get")?)
        .map_err(|e| format!("hid_29_get 解码失败: {e}"))?;
    if boot.boot_default_source != Some(InputSource::Optical) || !boot.prompt_tone_muted {
        return Err(format!("hid_29_get 字段不匹配: {boot:?}"));
    }
    checked += 1;

    // 5. HID 0x2A SLEEP_TIMEOUT
    let (slp_en, slp_tmo) = hid::decode_sleep_timeout_response(require_bytes(&map, "hid_2a_get")?)
        .map_err(|e| format!("hid_2a_get 解码失败: {e}"))?;
    if slp_en || slp_tmo != 900 {
        return Err(format!(
            "hid_2a_get 字段不匹配: enabled={slp_en}, tmo={slp_tmo}"
        ));
    }
    checked += 1;

    // 6. HID 0x2E OFF_TIMER (enabled=true, 30m and disabled=false, 0)
    let (off_en, off_min) = hid::decode_off_timer_response(
        require_bytes(&map, "hid_2e_get_on")?,
        FirmwareTrack::V2Full,
    )
    .map_err(|e| format!("hid_2e_get_on 解码失败: {e}"))?;
    if (!off_en) || off_min != 30 {
        return Err(format!(
            "hid_2e_get_on 字段不匹配: enabled={off_en}, min={off_min}"
        ));
    }
    checked += 1;

    let (off_en2, off_min2) = hid::decode_off_timer_response(
        require_bytes(&map, "hid_2e_get_off")?,
        FirmwareTrack::V2Full,
    )
    .map_err(|e| format!("hid_2e_get_off 解码失败: {e}"))?;
    if off_en2 || off_min2 != 0 {
        return Err(format!(
            "hid_2e_get_off 字段不匹配: enabled={off_en2}, min={off_min2}"
        ));
    }
    checked += 1;

    // 7. HID 0x30 LR_REVERSE & 0x39 AUTO_SLEEP
    let lr = hid::decode_lr_reverse_v2_response(require_bytes(&map, "hid_30_get")?)
        .map_err(|e| format!("hid_30_get 解码失败: {e}"))?;
    if !lr {
        return Err("hid_30_get 期望 reversed=true".to_owned());
    }
    checked += 1;

    let auto_slp = hid::decode_auto_sleep_response(require_bytes(&map, "hid_39_get")?)
        .map_err(|e| format!("hid_39_get 解码失败: {e}"))?;
    if auto_slp {
        return Err("hid_39_get 期望 enabled=false".to_owned());
    }
    checked += 1;

    // 8. HID 0x3B VU_TELEMETRY
    let vu3b = hid::decode_vu_telemetry_v21_response(require_bytes(&map, "hid_3b_get")?)
        .map_err(|e| format!("hid_3b_get 解码失败: {e}"))?;
    if vu3b.left_peak != 0xFF00
        || !vu3b.clipping
        || vu3b.bt_latency_ms != Some(85)
        || vu3b.bt_game_mode != Some(true)
    {
        return Err(format!("hid_3b_get 字段不匹配: {vu3b:?}"));
    }
    checked += 1;

    // 9. HID 0x3C sub 1 (game) & sub 4 (multipoint)
    let (gm_en, gm_lat) =
        hid::decode_bt_game_mode_response(require_bytes(&map, "hid_3c_game_get")?)
            .map_err(|e| format!("hid_3c_game_get 解码失败: {e}"))?;
    if !gm_en || gm_lat != 85 {
        return Err(format!("hid_3c_game_get 字段不匹配: ({gm_en}, {gm_lat})"));
    }
    checked += 1;

    let (mp_en, ldac_forced_off) =
        hid::decode_bt_multipoint_labs_response(require_bytes(&map, "hid_3c_mp_get")?)
            .map_err(|e| format!("hid_3c_mp_get 解码失败: {e}"))?;
    if !mp_en || !ldac_forced_off {
        return Err(format!(
            "hid_3c_mp_get 字段不匹配: ({mp_en}, {ldac_forced_off})"
        ));
    }
    checked += 1;

    // 10. HID 0x3D sub 1 (balance) & sub 2 (mono)
    let (bal_l, bal_r) = hid::decode_lr_balance_response(require_bytes(&map, "hid_3d_bal_get")?)
        .map_err(|e| format!("hid_3d_bal_get 解码失败: {e}"))?;
    if (bal_l - (-1.5)).abs() > 0.01 || bal_r.abs() > 0.01 {
        return Err(format!("hid_3d_bal_get 字段不匹配: ({bal_l}, {bal_r})"));
    }
    checked += 1;

    let mono = hid::decode_mono_downmix_response(require_bytes(&map, "hid_3d_mono_get")?)
        .map_err(|e| format!("hid_3d_mono_get 解码失败: {e}"))?;
    if !mono {
        return Err("hid_3d_mono_get 期望 enabled=true".to_owned());
    }
    checked += 1;

    // 11. v2-debug: HID 0x26 page 0 (V2Debug), 0x3E sub 0/1/2, 0x3D sub 0x80 I2C read
    let snap_dbg = hid::decode_status_snapshot_response(
        require_bytes(&map, "hid_26_page0_debug")?,
        "1.2.5-v2-debug",
    )
    .map_err(|e| format!("hid_26_page0_debug 解码失败: {e}"))?;
    if snap_dbg.track != FirmwareTrack::V2Debug {
        return Err(format!(
            "hid_26_page0_debug 轨道不匹配: {:?}",
            snap_dbg.track
        ));
    }
    checked += 1;

    let arm = hid::decode_debug_agent_arm_response(require_bytes(&map, "hid_3e_arm_get")?)
        .map_err(|e| format!("hid_3e_arm_get 解码失败: {e}"))?;
    if !arm.armed {
        return Err(format!("hid_3e_arm_get 期望 armed=true: {arm:?}"));
    }
    checked += 1;

    let ring = hid::decode_debug_agent_ring_log_response(require_bytes(&map, "hid_3e_ring_get")?)
        .map_err(|e| format!("hid_3e_ring_get 解码失败: {e}"))?;
    if !ring.entries.contains(&0xD1) {
        return Err(format!(
            "hid_3e_ring_get 期望包含 0xD1 (I2C_WRITE): {:02X?}",
            ring.entries
        ));
    }
    checked += 1;

    let peek =
        hid::decode_debug_agent_ram_peek_response(require_bytes(&map, "hid_3e_peek_v2cfg")?, 16)
            .map_err(|e| format!("hid_3e_peek_v2cfg 解码失败: {e}"))?;
    if peek.len() != 16 || peek[0] != 0x56 || peek[1] != 0x32 {
        return Err(format!("hid_3e_peek_v2cfg 魔数不匹配: {peek:02X?}"));
    }
    checked += 1;

    let i2c_parsed = hid::decode_hid_response_strict(
        require_bytes(&map, "hid_3d_i2c_read")?,
        HID_OP_READ,
        HidCommand::AcousticCalib,
        2,
    )
    .map_err(|e| format!("hid_3d_i2c_read 解码失败: {e}"))?;
    if i2c_parsed.payload() != [HID_DEBUG_SUBOP_ACM_I2C_READ, 0x42] {
        return Err(format!(
            "hid_3d_i2c_read 载荷不匹配: {:02X?}",
            i2c_parsed.payload()
        ));
    }
    checked += 1;

    // 12. BLE GAIA F31 op 0x01..0x0F
    let (f_slp_en, f_slp_tmo) =
        gaia::decode_f31_auto_sleep_response(require_bytes(&map, "f31_02_set")?)
            .map_err(|e| format!("f31_02_set 解码失败: {e}"))?;
    if !f_slp_en || f_slp_tmo != 720 {
        return Err(format!("f31_02_set 字段不匹配: ({f_slp_en}, {f_slp_tmo})"));
    }
    checked += 1;

    let (f_slp_en1, f_slp_tmo1) =
        gaia::decode_f31_auto_sleep_response(require_bytes(&map, "f31_01_get")?)
            .map_err(|e| format!("f31_01_get 解码失败: {e}"))?;
    if (f_slp_en1, f_slp_tmo1) != (true, 720) {
        return Err(format!(
            "f31_01_get 字段不匹配: ({f_slp_en1}, {f_slp_tmo1})"
        ));
    }
    checked += 1;

    let (fv, fm, fmax) = gaia::decode_f31_master_vol_response(require_bytes(&map, "f31_03_get")?)
        .map_err(|e| format!("f31_03_get 解码失败: {e}"))?;
    if (fv, fm) != (12, true) || !matches!(fmax, MASTER_VOL_MAX_LEGACY | MASTER_VOL_MAX_FINE) {
        return Err(format!("f31_03_get 字段不匹配: ({fv}, {fm}, {fmax})"));
    }
    checked += 1;

    if let Some(f31_fine) = map.get("f31_03_get_fine") {
        let (fine_vol, fine_muted, fine_max) = gaia::decode_f31_master_vol_response(f31_fine)
            .map_err(|e| format!("f31_03_get_fine 解码失败: {e}"))?;
        if (fine_vol, fine_muted, fine_max) != (50, false, MASTER_VOL_MAX_FINE) {
            return Err(format!(
                "f31_03_get_fine 字段不匹配: ({fine_vol}, {fine_muted}, {fine_max})"
            ));
        }
        checked += 1;
    }

    let (fv4, fm4, _) = gaia::decode_f31_master_vol_response(require_bytes(&map, "f31_04_toggle")?)
        .map_err(|e| format!("f31_04_toggle 解码失败: {e}"))?;
    if (fv4, fm4) != (12, true) {
        return Err(format!("f31_04_toggle 字段不匹配: ({fv4}, {fm4})"));
    }
    checked += 1;

    let fled = gaia::decode_f31_led_ctrl_response(require_bytes(&map, "f31_05_get")?)
        .map_err(|e| format!("f31_05_get 解码失败: {e}"))?;
    if !fled.custom_rgb_enabled || fled.brightness != 140 || (fled.r, fled.g, fled.b) != (1, 2, 3) {
        return Err(format!("f31_05_get 字段不匹配: {fled:?}"));
    }
    checked += 1;

    let fsnap = gaia::decode_f31_compact_snapshot_response(
        require_bytes(&map, "f31_07_get")?,
        "1.2.5-v2-full",
    )
    .map_err(|e| format!("f31_07_get 解码失败: {e}"))?;
    if fsnap.track != FirmwareTrack::V2Full
        || fsnap.master_volume != 12
        || fsnap.master_volume_max != fmax
        || !fsnap.muted
        || fsnap.max_peq_bands != Some(18)
    {
        return Err(format!("f31_07_get 字段不匹配: {fsnap:?}"));
    }
    checked += 1;

    let fboot = gaia::decode_f31_boot_config_response(require_bytes(&map, "f31_08_get")?)
        .map_err(|e| format!("f31_08_get 解码失败: {e}"))?;
    if fboot.boot_default_source != Some(InputSource::Usb) {
        return Err(format!("f31_08_get 字段不匹配: {fboot:?}"));
    }
    checked += 1;

    let fvu = gaia::decode_f31_vu_telemetry_response(require_bytes(&map, "f31_0a_get")?)
        .map_err(|e| format!("f31_0a_get 解码失败: {e}"))?;
    if fvu.left_peak != 0xFE80 || !fvu.clipping || fvu.bt_latency_ms != Some(65) {
        return Err(format!("f31_0a_get 字段不匹配: {fvu:?}"));
    }
    checked += 1;

    let (fgm_en, fgm_lat) =
        gaia::decode_f31_bt_game_mode_response(require_bytes(&map, "f31_0b_get")?)
            .map_err(|e| format!("f31_0b_get 解码失败: {e}"))?;
    if !fgm_en || fgm_lat != 65 {
        return Err(format!("f31_0b_get 字段不匹配: ({fgm_en}, {fgm_lat})"));
    }
    checked += 1;

    gaia::decode_f31_ack_response(
        require_bytes(&map, "f31_0c_pair")?,
        gaia_ops::F31_BT_ENTER_PAIRING,
    )
    .map_err(|e| format!("f31_0c_pair 解码失败: {e}"))?;
    checked += 1;

    gaia::decode_f31_ack_response(
        require_bytes(&map, "f31_0d_clear_pdl")?,
        gaia_ops::F31_BT_CLEAR_PDL,
    )
    .map_err(|e| format!("f31_0d_clear_pdl 解码失败: {e}"))?;
    checked += 1;

    let (fmp_en, fldac_off) =
        gaia::decode_f31_bt_multipoint_labs_response(require_bytes(&map, "f31_0e_get")?)
            .map_err(|e| format!("f31_0e_get 解码失败: {e}"))?;
    if !fmp_en || !fldac_off {
        return Err(format!("f31_0e_get 字段不匹配: ({fmp_en}, {fldac_off})"));
    }
    checked += 1;

    let (fbal_l, fbal_r) =
        gaia::decode_f31_lr_balance_response(require_bytes(&map, "f31_0f_bal_get")?)
            .map_err(|e| format!("f31_0f_bal_get 解码失败: {e}"))?;
    if (fbal_l - (-1.0)).abs() > 0.01 || fbal_r.abs() > 0.01 {
        return Err(format!("f31_0f_bal_get 字段不匹配: ({fbal_l}, {fbal_r})"));
    }
    checked += 1;

    let fmono = gaia::decode_f31_mono_downmix_response(require_bytes(&map, "f31_0f_mono_get")?)
        .map_err(|e| format!("f31_0f_mono_get 解码失败: {e}"))?;
    if !fmono {
        return Err("f31_0f_mono_get 期望 enabled=true".to_owned());
    }
    checked += 1;

    // LedMode::VuRhythm (HID 0x25 + 0x26 + GAIA F31 op 0x05/0x06/0x07) 真字节解码校验
    let vu_hid = hid::decode_led_ctrl_response(require_bytes(&map, "hid_25_get_vu")?)
        .map_err(|e| format!("hid_25_get_vu 解码失败: {e}"))?;
    if vu_hid.mode != LedMode::VuRhythm
        || vu_hid.custom_rgb_enabled
        || vu_hid.brightness != 210
        || (vu_hid.r, vu_hid.g, vu_hid.b) != (0x11, 0x44, 0x99)
    {
        return Err(format!("hid_25_get_vu 字段不匹配: {vu_hid:?}"));
    }
    checked += 1;

    let vu_snap_hid =
        hid::decode_status_snapshot_response(require_bytes(&map, "hid_26_page0_vu")?, "1.2.5-v2")
            .map_err(|e| format!("hid_26_page0_vu 解码失败: {e}"))?;
    if vu_snap_hid.led.mode != LedMode::VuRhythm || vu_snap_hid.led.custom_rgb_enabled {
        return Err(format!(
            "hid_26_page0_vu LED 模式不匹配: {:?}",
            vu_snap_hid.led
        ));
    }
    checked += 1;

    let vu_gaia = gaia::decode_f31_led_ctrl_response(require_bytes(&map, "f31_05_get_vu")?)
        .map_err(|e| format!("f31_05_get_vu 解码失败: {e}"))?;
    if vu_gaia.mode != LedMode::VuRhythm
        || vu_gaia.custom_rgb_enabled
        || vu_gaia.brightness != 175
        || (vu_gaia.r, vu_gaia.g, vu_gaia.b) != (0x22, 0x66, 0xCC)
    {
        return Err(format!("f31_05_get_vu 字段不匹配: {vu_gaia:?}"));
    }
    checked += 1;

    let vu_snap_gaia = gaia::decode_f31_compact_snapshot_response(
        require_bytes(&map, "f31_07_get_vu")?,
        "1.2.5-v2",
    )
    .map_err(|e| format!("f31_07_get_vu 解码失败: {e}"))?;
    if vu_snap_gaia.led.mode != LedMode::VuRhythm || vu_snap_gaia.led.custom_rgb_enabled {
        return Err(format!(
            "f31_07_get_vu LED 模式不匹配: {:?}",
            vu_snap_gaia.led
        ));
    }
    checked += 1;

    // v2-debug UAC1 EP0 实时追踪真字节环日志 -> DebugRingEvent 强类型解码校验
    let ep0_ring =
        hid::decode_debug_agent_ring_log_response(require_bytes(&map, "hid_3e_ring_ep0")?)
            .map_err(|e| format!("hid_3e_ring_ep0 解码失败: {e}"))?;
    let ep0_events = ep0_ring.chronological_entries().map(|(_, _, evt)| evt);
    if ep0_events
        != [
            DebugRingEvent::Ep0SetMute,
            DebugRingEvent::Ep0SetVol,
            DebugRingEvent::Ep0GetCur,
            DebugRingEvent::Ep0GetRange,
            DebugRingEvent::Ep0Other,
        ]
    {
        return Err(format!("hid_3e_ring_ep0 事件序列不匹配: {ep0_events:?}"));
    }
    checked += 1;

    // 18 段硬件 PEQ 跨语言真字节闭环校验（USB HID 0x09 0..=17 + BLE F5 0x0A05 page=0/1 + F31 op 0x10 + V2PeqExtNvram 76 B）
    let expected_bands = build_reference_peq_18_bands();
    for expected in &expected_bands {
        let key = format!("hid_09_get_{}", expected.index);
        let got = hid::decode_peq_band_response(require_bytes(&map, &key)?)
            .map_err(|e| format!("{key} 解码失败: {e}"))?;
        if got.index != expected.index
            || got.freq_hz != expected.freq_hz
            || got.filter_type != expected.filter_type
            || (got.q - expected.q).abs() > 0.02
            || (got.gain_db - expected.gain_db).abs() > 0.03
        {
            return Err(format!(
                "{key} 回读不匹配: got={got:?}, expected={expected:?}"
            ));
        }
        checked += 1;
    }

    let (pg0, ble_p0) = gaia::decode_f5_peq_all_response(require_bytes(&map, "f5_0a05_page0")?)
        .map_err(|e| format!("f5_0a05_page0 解码失败: {e}"))?;
    if (pg0 - (-4.5)).abs() > 0.03 {
        return Err(format!("f5_0a05_page0 pre_gain 不匹配: {pg0}"));
    }
    for (i, got) in ble_p0.iter().enumerate() {
        let expected = &expected_bands[i];
        if got.index != expected.index
            || got.freq_hz != expected.freq_hz
            || got.filter_type != expected.filter_type
            || (got.q - expected.q).abs() > 0.02
            || (got.gain_db - expected.gain_db).abs() > 0.03
        {
            return Err(format!(
                "f5_0a05_page0 band {i} 不匹配: got={got:?}, expected={expected:?}"
            ));
        }
    }
    checked += 1;

    let (pg1, ble_p1) = gaia::decode_f5_peq_ext_response(require_bytes(&map, "f5_0a05_page1")?)
        .map_err(|e| format!("f5_0a05_page1 解码失败: {e}"))?;
    if (pg1 - (-4.5)).abs() > 0.03 {
        return Err(format!("f5_0a05_page1 pre_gain 不匹配: {pg1}"));
    }
    for (i, got) in ble_p1.iter().enumerate() {
        let expected = &expected_bands[8 + i];
        if got.index != expected.index
            || got.freq_hz != expected.freq_hz
            || got.filter_type != expected.filter_type
            || (got.q - expected.q).abs() > 0.02
            || (got.gain_db - expected.gain_db).abs() > 0.03
        {
            return Err(format!(
                "f5_0a05_page1 band {} 不匹配: got={got:?}, expected={expected:?}",
                8 + i
            ));
        }
    }
    checked += 1;

    gaia::decode_f31_eq_save_flash_response(require_bytes(&map, "f31_10_eq_save")?)
        .map_err(|e| format!("f31_10_eq_save 解码失败: {e}"))?;
    checked += 1;

    for nv_key in [
        "nvram_peq_ext_from_ble_save",
        "nvram_peq_ext_after_boot_load",
    ] {
        let nv = V2PeqExtNvram::decode(require_bytes(&map, nv_key)?)
            .map_err(|e| format!("{nv_key} 解码失败: {e}"))?;
        for (i, got) in nv.bands_ext.iter().enumerate() {
            let expected = &expected_bands[8 + i];
            if got.index != expected.index
                || got.freq_hz != expected.freq_hz
                || got.filter_type != expected.filter_type
                || (got.q - expected.q).abs() > 0.02
                || (got.gain_db - expected.gain_db).abs() > 0.03
            {
                return Err(format!(
                    "{nv_key} band {} 不匹配: got={got:?}, expected={expected:?}",
                    8 + i
                ));
            }
        }
        checked += 1;
    }

    println!("verified={checked}");
    Ok(checked)
}

fn main() -> ExitCode {
    let mode = env::args().nth(1);
    let res = match mode.as_deref() {
        Some("--dump-requests") => dump_requests().map(|()| 0),
        Some("--verify-responses") => verify_responses(),
        _ => Err("用法: wire_codec_interop <--dump-requests | --verify-responses>".to_owned()),
    };
    match res {
        Ok(_) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("wire_codec_interop 错误: {err}");
            ExitCode::FAILURE
        }
    }
}
