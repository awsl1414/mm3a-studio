//! `mm3a-protocol` 黑盒集成测试：24 B 原子快照、20 B 紧凑快照与 `v2_cfg_t` / `v2_cfg_ext` / `v2_peq_ext_t` NVRAM 编解码。

use mm3a_protocol::constants::{
    COMPACT_CAP_FINE_VOL_100, COMPACT_CAP_PEQ_18BAND, COMPACT_LDAC_HIRES_BIT, HID_CAP_FINE_VOL_100,
    HID_CAP_PEQ_18BAND, HID_REPORT_LEN, MASTER_VOL_MAX_FINE, MASTER_VOL_MAX_LEGACY, SYS52_RATE_96K,
};
use mm3a_protocol::{
    FilterType, FirmwareTrack, InputSource, LedConfig, LedMode, PeqBand, ProtocolError,
    STOCK_PEQ_EXT_DEFAULT_FREQS_HZ, V2_EXT_FLAG_BT_GAME_MODE, V2_EXT_FLAG_MULTIPOINT_LABS,
    V2_EXT_FLAG_VALID_MASK, V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE,
    V2_FLAG_LED_CUSTOM_RGB, V2_FLAG_LED_MODE_MASK, V2_FLAG_LED_VU_RHYTHM, V2_FLAG_LR_REVERSE,
    V2_FLAG_PROMPT_TONE_MUTED, V2_FLAG_USB_KEEPALIVE, V2_FLAG_VALID_MASK, V2_NVRAM_CRC_OFFSET,
    V2_NVRAM_EXT_CRC_OFFSET, V2_NVRAM_PEQ_EXT_CRC_OFFSET, V2NvramConfig, V2NvramExtConfig,
    V2PeqExtNvram, crc8_smbus, gaia, hid, sample_rate_from_sys52, validate_v2_flags,
};

fn build_valid_hid_snapshot_report() -> [u8; HID_REPORT_LEN] {
    let mut snap = [0_u8; HID_REPORT_LEN];
    snap[..4].copy_from_slice(&[0x4B, 0x80, 0x26, 24]);
    snap[4] = 0x20;
    snap[5] = 3; // v2-debug
    snap[6] = 1; // USB
    snap[7] = 6; // INTERNAL_MODE_USB
    snap[8] = 12; // master_volume 0..=16
    snap[9] = 0; // unmuted
    snap[10] = 63; // CustomPeq
    snap[11..13].copy_from_slice(&(-300_i16).to_be_bytes());
    snap[13] = 1; // lr_reverse
    snap[14] = V2_FLAG_LR_REVERSE
        | V2_FLAG_AUTO_SLEEP
        | V2_FLAG_LED_CUSTOM_RGB
        | V2_FLAG_BOOT_SOURCE_OVERRIDE
        | V2_FLAG_USB_KEEPALIVE;
    snap[15..17].copy_from_slice(&600_u16.to_le_bytes());
    snap[17] = 128;
    snap[18..21].copy_from_slice(&[255, 64, 32]);
    snap[21] = 10; // 96 kHz
    snap[22] = 1; // ldac
    snap[23] = 1; // prompt_tone_muted
    snap[24] = 1; // boot_default_source = USB
    snap[25] = 2; // led_state
    snap[26] = 1; // awake
    snap[27] = 1; // active_boot_slot
    snap
}

#[test]
fn hid_24b_snapshot_decodes_tracks_flags_bounds_and_rejects_corrupt_fields() {
    let snap = build_valid_hid_snapshot_report();
    let decoded = hid::decode_status_snapshot_response(&snap, "1.2.5-v2-debug").unwrap();
    assert_eq!(decoded.track, FirmwareTrack::V2Debug);
    assert_eq!(decoded.source, InputSource::Usb);
    assert_eq!(decoded.master_volume, 12);
    assert_eq!(decoded.led.mode, LedMode::CustomRgb);
    assert_eq!(decoded.led_state, Some(2));
    assert_eq!(decoded.boot_default_source, Some(InputSource::Usb));
    assert_eq!(decoded.sample_rate_hz, Some(96_000));
    assert!(decoded.usb_keepalive_enabled);

    // 清除 v2_flags bit4 时 boot_default_source 必须回落为 None。
    let mut no_boot_ovr = snap;
    no_boot_ovr[14] &= !V2_FLAG_BOOT_SOURCE_OVERRIDE;
    let decoded_no_ovr =
        hid::decode_status_snapshot_response(&no_boot_ovr, "1.2.5-v2-debug").unwrap();
    assert_eq!(decoded_no_ovr.boot_default_source, None);

    // 切换 LED 模式为 VuRhythm (bit6=0x40, bit2=0) 正常解码；互斥 0x44 与保留位 0x80 必须拒收。
    let mut vu_snap = snap;
    vu_snap[14] = (vu_snap[14] & !V2_FLAG_LED_MODE_MASK) | V2_FLAG_LED_VU_RHYTHM;
    assert_eq!(
        hid::decode_status_snapshot_response(&vu_snap, "1.2.5-v2")
            .unwrap()
            .led
            .mode,
        LedMode::VuRhythm
    );

    let mut mutex_snap = snap;
    mutex_snap[14] |= V2_FLAG_LED_MODE_MASK;
    assert!(hid::decode_status_snapshot_response(&mutex_snap, "1.2.5-v2").is_err());

    // M-01: 保留位 bit7 (0x80) 在 HID 0x26 快照中必须 Fail-Closed 拒收。
    let mut reserved_flag_snap = snap;
    reserved_flag_snap[14] |= 0x80;
    assert!(matches!(
        hid::decode_status_snapshot_response(&reserved_flag_snap, "1.2.5-v2"),
        Err(ProtocolError::InvalidParameter {
            field: "v2_cfg_t.flags",
            ..
        })
    ));

    // H-05: 勘误 E-07，HID 0x26 快照中的正值 PRE_GAIN 必须拒收，0.0 dB 合法放行。
    let mut zero_pg_snap = snap;
    zero_pg_snap[11..13].copy_from_slice(&0_i16.to_be_bytes());
    assert_eq!(
        hid::decode_status_snapshot_response(&zero_pg_snap, "1.2.5-v2")
            .unwrap()
            .pre_gain_db,
        0.0
    );
    for bad_pg in [1_i16, 360_i16, i16::MAX] {
        let mut pos_pg_snap = snap;
        pos_pg_snap[11..13].copy_from_slice(&bad_pg.to_be_bytes());
        assert!(matches!(
            hid::decode_status_snapshot_response(&pos_pg_snap, "1.2.5-v2"),
            Err(ProtocolError::PositivePreGainForbidden { .. })
        ));
    }

    // 非法 v2_profile_id 与非法输入源必须 Fail-Closed 拒收。
    for bad_profile in [0_u8, 4] {
        let mut bad_prof = snap;
        bad_prof[5] = bad_profile;
        assert!(matches!(
            hid::decode_status_snapshot_response(&bad_prof, "1.2.5-v2"),
            Err(ProtocolError::InvalidEnumValue {
                kind: "v2_profile_id",
                ..
            })
        ));
    }
    let mut bad_src = snap;
    bad_src[6] = 5;
    assert!(matches!(
        hid::decode_status_snapshot_response(&bad_src, "1.2.5-v2"),
        Err(ProtocolError::InvalidEnumValue {
            kind: "InputSource",
            value: 5
        })
    ));

    // v2.2 精细音量（0..=100）合法解码；master_volume > 100 与错误 snapshot 魔数必须 Fail-Closed 拒收。
    let mut fine_vol = snap;
    fine_vol[8] = 85;
    let decoded_fine = hid::decode_status_snapshot_response(&fine_vol, "1.2.5-v2-debug").unwrap();
    assert_eq!(decoded_fine.master_volume, 85);
    assert_eq!(decoded_fine.master_volume_max, MASTER_VOL_MAX_FINE);

    let mut bad_vol = snap;
    bad_vol[8] = 101;
    assert!(matches!(
        hid::decode_status_snapshot_response(&bad_vol, "1.2.5-v2-debug"),
        Err(ProtocolError::InvalidParameter {
            field: "master_volume",
            ..
        })
    ));

    let mut bad_magic = snap;
    bad_magic[4] = 0x21;
    assert!(hid::decode_status_snapshot_response(&bad_magic, "1.2.5-v2-debug").is_err());
}

#[test]
fn hid_24b_page1_vu_and_gaia_20b_compact_snapshot_decoders() {
    let vu_req = hid::encode_status_snapshot_read(1).unwrap();
    assert_eq!(&vu_req[..5], &[0x4B, 0x80, 0x26, 0x01, 0x01]);
    let mut vu_rsp = [0_u8; HID_REPORT_LEN];
    vu_rsp[..4].copy_from_slice(&[0x4B, 0x80, 0x26, 24]);
    vu_rsp[4] = 0x21;
    vu_rsp[5] = 0x01;
    vu_rsp[6..8].copy_from_slice(&12_000_u16.to_le_bytes());
    vu_rsp[8..10].copy_from_slice(&14_000_u16.to_le_bytes());
    vu_rsp[10..12].copy_from_slice(&13_000_u16.to_le_bytes());
    vu_rsp[12] = 10; // 96 kHz
    vu_rsp[13] = 0;
    vu_rsp[14] = 0x01;
    vu_rsp[15] = 18;
    vu_rsp[16] = 0x01;
    vu_rsp[17] = 0x00;

    let vu = hid::decode_vu_telemetry_response(&vu_rsp).unwrap();
    assert_eq!(vu.left_peak, 12_000);
    assert_eq!(vu.right_peak, 14_000);
    assert_eq!(vu.average_peak, 13_000);
    assert_eq!(vu.sample_rate_hz, Some(96_000));
    assert!(!vu.clipping);
    assert_eq!(vu.bt_state, Some(0x01));
    assert_eq!(vu.max_peq_bands, Some(18));
    assert_eq!(vu.ext_cap_bits, Some(0x0001));
    assert!(!vu.supports_fine_vol_100());
    assert_eq!(vu.reported_master_vol_max(), None);

    // v2.2 HID 0x26 page=1：p[12] = PEQ_18BAND | FINE_VOL_100 (0x03)，p[13] = 100 (0x64)。
    let mut vu_fine_rsp = vu_rsp;
    #[allow(clippy::cast_possible_truncation)]
    {
        vu_fine_rsp[16] = (HID_CAP_PEQ_18BAND as u8) | HID_CAP_FINE_VOL_100;
    }
    vu_fine_rsp[17] = MASTER_VOL_MAX_FINE;
    let vu_fine = hid::decode_vu_telemetry_response(&vu_fine_rsp).unwrap();
    assert!(vu_fine.supports_fine_vol_100());
    assert_eq!(vu_fine.reported_master_vol_max(), Some(MASTER_VOL_MAX_FINE));
    assert_eq!(vu_fine.ext_cap_bits, Some(0x6403));

    // HID 0x24 GET 响应解码：16 档旧固件与 100 档 v2.2 固件均合法，vol > max_vol 或 max_vol 越界拒收。
    let mut vol16 = [0_u8; HID_REPORT_LEN];
    vol16[..7].copy_from_slice(&[0x4B, 0x80, 0x24, 3, 14, 0, MASTER_VOL_MAX_LEGACY]);
    assert_eq!(
        hid::decode_master_vol_response(&vol16).unwrap(),
        (14, false, 16)
    );
    let mut vol100 = [0_u8; HID_REPORT_LEN];
    vol100[..7].copy_from_slice(&[0x4B, 0x80, 0x24, 3, 73, 1, MASTER_VOL_MAX_FINE]);
    assert_eq!(
        hid::decode_master_vol_response(&vol100).unwrap(),
        (73, true, 100)
    );
    let mut vol_oob = [0_u8; HID_REPORT_LEN];
    vol_oob[..7].copy_from_slice(&[0x4B, 0x80, 0x24, 3, 17, 0, MASTER_VOL_MAX_LEGACY]);
    assert!(matches!(
        hid::decode_master_vol_response(&vol_oob),
        Err(ProtocolError::InvalidParameter {
            field: "master_volume",
            ..
        })
    ));
}

fn build_valid_gaia_compact_snapshot() -> [u8; 20] {
    let pg = (-120_i16).to_be_bytes();
    [
        0x00,
        0x1D,
        0x3F,
        0x07,
        0x20,
        2,
        0,
        4,
        14,
        0,
        63,
        pg[0],
        pg[1],
        1,
        0x27,
        180,
        1,
        2,
        3,
        COMPACT_LDAC_HIRES_BIT | COMPACT_CAP_PEQ_18BAND | SYS52_RATE_96K,
    ]
}

#[test]
fn h05_m01_gaia_snapshot_and_boot_config_reject_positive_pregain_and_illegal_flags() {
    let compact = build_valid_gaia_compact_snapshot();

    // H-05: 勘误 E-07，GAIA F31 op 0x07 紧凑快照中的正值 PRE_GAIN 必须拒收，0.0 dB 合法放行。
    let mut compact_zero_pg = compact;
    compact_zero_pg[11..13].copy_from_slice(&0_i16.to_be_bytes());
    assert_eq!(
        gaia::decode_f31_compact_snapshot_response(&compact_zero_pg, "1.2.5-v2")
            .unwrap()
            .pre_gain_db,
        0.0
    );
    for bad_pg in [1_i16, 360_i16, i16::MAX] {
        let mut compact_pos_pg = compact;
        compact_pos_pg[11..13].copy_from_slice(&bad_pg.to_be_bytes());
        assert!(matches!(
            gaia::decode_f31_compact_snapshot_response(&compact_pos_pg, "1.2.5-v2"),
            Err(ProtocolError::PositivePreGainForbidden { .. })
        ));
    }

    // M-01: GAIA F31 op 0x07 与 HID 0x29 / GAIA F31 op 0x08 必须一致拒绝 0x80 保留位与 0x44 互斥位。
    for bad_flags in [0x80_u8, 0x44_u8, 0xC4_u8] {
        let mut bad_compact = compact;
        bad_compact[14] = bad_flags;
        assert!(matches!(
            gaia::decode_f31_compact_snapshot_response(&bad_compact, "1.2.5-v2"),
            Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_t.flags",
                ..
            })
        ));

        let mut bad_hid_boot = [0_u8; HID_REPORT_LEN];
        bad_hid_boot[..7].copy_from_slice(&[0x4B, 0x80, 0x29, 0x03, 0xFF, bad_flags, 0x00]);
        assert!(matches!(
            hid::decode_boot_config_response(&bad_hid_boot),
            Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_t.flags",
                ..
            })
        ));

        let bad_gaia_boot = [0x00, 0x1D, 0x3F, 0x08, 0xFF, bad_flags, 0x00];
        assert!(matches!(
            gaia::decode_f31_boot_config_response(&bad_gaia_boot),
            Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_t.flags",
                ..
            })
        ));
    }
}

#[test]
fn gaia_20b_compact_snapshot_and_f31_master_vol_decoders() {
    // BLE GAIA F31 op 0x07 20 B 紧凑快照（旧版 16 档，未置位 bit5）。
    let compact = build_valid_gaia_compact_snapshot();
    assert_eq!(compact.len(), 20);
    let snap = gaia::decode_f31_compact_snapshot_response(&compact, "1.2.5-v2").unwrap();
    assert_eq!(snap.track, FirmwareTrack::V2Full);
    assert_eq!(snap.master_volume, 14);
    assert_eq!(snap.master_volume_max, MASTER_VOL_MAX_LEGACY);
    assert!((snap.pre_gain_db - (-2.0)).abs() < 1e-4);
    assert_eq!(snap.sample_rate_hz, Some(96_000));
    assert!(snap.ldac_hires);
    assert_eq!(snap.max_peq_bands, Some(18));

    // BLE GAIA F31 op 0x07 v2.2 精细音量（置位 bit5=0x20，允许 vol=82）；未置位 bit5 时 vol=82 必拒收。
    let mut compact_fine = compact;
    compact_fine[8] = 82;
    assert!(matches!(
        gaia::decode_f31_compact_snapshot_response(&compact_fine, "1.2.5-v2"),
        Err(ProtocolError::InvalidParameter {
            field: "master_volume",
            ..
        })
    ));
    compact_fine[19] |= COMPACT_CAP_FINE_VOL_100;
    let snap_fine = gaia::decode_f31_compact_snapshot_response(&compact_fine, "1.2.5-v2").unwrap();
    assert_eq!(snap_fine.master_volume, 82);
    assert_eq!(snap_fine.master_volume_max, MASTER_VOL_MAX_FINE);

    // BLE GAIA F31 op 0x03 GET / op 0x04 SET 解码覆盖 16 档与 100 档。
    assert_eq!(
        gaia::decode_f31_master_vol_response(&[0x00, 0x1D, 0x3F, 0x03, 14, 0, 16]).unwrap(),
        (14, false, 16)
    );
    assert_eq!(
        gaia::decode_f31_master_vol_response(&[0x00, 0x1D, 0x3F, 0x03, 88, 1, 100]).unwrap(),
        (88, true, 100)
    );
    assert_eq!(
        gaia::decode_f31_master_vol_response(&[0x00, 0x1D, 0x3F, 0x04, 88, 0]).unwrap(),
        (88, false, 100)
    );
    assert!(gaia::decode_f31_master_vol_response(&[0x00, 0x1D, 0x3F, 0x03, 17, 0, 16]).is_err());

    assert_eq!(sample_rate_from_sys52(0), Some(48_000));
    assert_eq!(sample_rate_from_sys52(1), Some(44_100));
    assert_eq!(sample_rate_from_sys52(10), Some(96_000));
    assert_eq!(sample_rate_from_sys52(11), Some(88_200));
    assert_eq!(sample_rate_from_sys52(99), None);
}

#[test]
fn v2_nvram_cfg_t_roundtrip_crc8_fallback_and_illegal_bits_rejection() {
    assert_eq!(V2_FLAG_LED_VU_RHYTHM, 0x40);
    assert_eq!(V2_FLAG_LED_MODE_MASK, 0x44);
    assert_eq!(V2_FLAG_VALID_MASK, 0x7F);
    assert!(validate_v2_flags(0x00).is_ok());
    assert!(validate_v2_flags(0x40).is_ok());
    assert!(validate_v2_flags(0x44).is_err());
    assert!(validate_v2_flags(0x80).is_err());

    let cfg = V2NvramConfig {
        schema_ver: 1,
        flags: V2_FLAG_LR_REVERSE
            | V2_FLAG_AUTO_SLEEP
            | V2_FLAG_LED_CUSTOM_RGB
            | V2_FLAG_BOOT_SOURCE_OVERRIDE
            | V2_FLAG_USB_KEEPALIVE,
        sleep_timeout_sec: 900,
        led_brightness: 128,
        custom_rgb: [12, 34, 56],
        boot_default_source: Some(InputSource::Usb),
        reserved: [0; 4],
    };
    let encoded = cfg.encode().unwrap();
    assert_eq!(encoded.len(), 16);
    assert_eq!(&encoded[0..2], b"V2");
    assert_eq!(V2NvramConfig::decode(&encoded).unwrap(), cfg);

    // VU 律动模式（bit6=0x40）合法编码与解码。
    let vu_nv = V2NvramConfig {
        flags: V2_FLAG_LED_VU_RHYTHM | V2_FLAG_PROMPT_TONE_MUTED,
        led_brightness: 180,
        custom_rgb: [0x11, 0x22, 0x33],
        ..V2NvramConfig::default()
    };
    let vu_encoded = vu_nv.encode().unwrap();
    let vu_decoded = V2NvramConfig::decode(&vu_encoded).unwrap();
    assert_eq!(vu_decoded.led_mode().unwrap(), LedMode::VuRhythm);
    assert!(vu_decoded.led_vu_rhythm_enabled());
    assert!(!vu_decoded.led_custom_rgb_enabled());

    // 任一字节篡改触发 CRC-8/SMBUS 校验失败（触发冷启默认回退）。
    let mut tampered = encoded;
    tampered[7] ^= 0x01;
    assert!(matches!(
        V2NvramConfig::decode(&tampered),
        Err(ProtocolError::InvalidChecksum { .. })
    ));

    // 即使重算 CRC-8，非法互斥位 0x44、保留位 bit7 0x80、非法超时、非法版本、错魔数与截断长度均须拒收。
    for bad_flags in [0x44_u8, 0x80, 0xFF] {
        let mut raw = encoded;
        raw[3] = bad_flags;
        raw[V2_NVRAM_CRC_OFFSET] = crc8_smbus(&raw[..V2_NVRAM_CRC_OFFSET]);
        assert!(V2NvramConfig::decode(&raw).is_err());
        assert!(
            V2NvramConfig {
                flags: bad_flags,
                ..cfg
            }
            .encode()
            .is_err()
        );
    }

    let mut bad_timeout = encoded;
    bad_timeout[4..6].copy_from_slice(&59_u16.to_le_bytes());
    bad_timeout[V2_NVRAM_CRC_OFFSET] = crc8_smbus(&bad_timeout[..V2_NVRAM_CRC_OFFSET]);
    assert!(V2NvramConfig::decode(&bad_timeout).is_err());

    assert!(V2NvramConfig::decode(&encoded[..15]).is_err());
    let mut bad_magic = encoded;
    bad_magic[0] = 0x00;
    assert!(V2NvramConfig::decode(&bad_magic).is_err());
}

#[test]
fn v2_nvram_cfg_ext_roundtrip_crc8_and_illegal_bits_rejection() {
    assert_eq!(V2_EXT_FLAG_MULTIPOINT_LABS, 0x01);
    assert_eq!(V2_EXT_FLAG_BT_GAME_MODE, 0x02);
    assert_eq!(V2_EXT_FLAG_VALID_MASK, 0x03);

    let ext = V2NvramExtConfig {
        schema_ver: 1,
        ext_flags: V2_EXT_FLAG_MULTIPOINT_LABS | V2_EXT_FLAG_BT_GAME_MODE,
        left_trim_steps: 25,
        right_trim_steps: 480,
        reserved: [0; 7],
    };
    let encoded = ext.encode().unwrap();
    assert_eq!(encoded.len(), 16);
    assert_eq!(&encoded[0..2], &[0x32, 0x45]); // "2E" LE = 0x4532
    let decoded = V2NvramExtConfig::decode(&encoded).unwrap();
    assert_eq!(decoded, ext);
    assert!(decoded.multipoint_labs());
    assert!(decoded.bt_game_mode());
    assert!((decoded.left_attenuation_db() - (-1.25)).abs() < 1e-4);
    assert!((decoded.right_attenuation_db() - (-24.0)).abs() < 1e-4);

    // CRC 翻转拒收。
    let mut bad_crc = encoded;
    bad_crc[4] ^= 0x01;
    assert!(matches!(
        V2NvramExtConfig::decode(&bad_crc),
        Err(ProtocolError::InvalidChecksum { .. })
    ));

    // 未定义高位 bit2..7 无论编解码均拒收。
    for bit in 2..8_u8 {
        let bad_flag = 1_u8 << bit;
        assert!(matches!(
            V2NvramExtConfig {
                ext_flags: bad_flag,
                ..ext
            }
            .encode(),
            Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.ext_flags",
                ..
            })
        ));
        let mut raw = encoded;
        raw[3] = bad_flag;
        raw[V2_NVRAM_EXT_CRC_OFFSET] = crc8_smbus(&raw[..V2_NVRAM_EXT_CRC_OFFSET]);
        assert!(matches!(
            V2NvramExtConfig::decode(&raw),
            Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.ext_flags",
                ..
            })
        ));
    }

    // 非零保留字节、错魔数、错长度、错版本、越界步数 (> 480) 均拒收。
    assert!(
        V2NvramExtConfig {
            reserved: [0x0C, 0, 0, 0, 0, 0, 0],
            ..ext
        }
        .encode()
        .is_err()
    );
    assert!(
        V2NvramExtConfig {
            left_trim_steps: 481,
            ..ext
        }
        .encode()
        .is_err()
    );
    let mut bad_magic = encoded;
    bad_magic[0] = 0x00;
    assert!(V2NvramExtConfig::decode(&bad_magic).is_err());
    assert!(V2NvramExtConfig::decode(&encoded[..15]).is_err());

    // P2-06: decode 必须与 encode 对称拒绝非零 reserved 字节。
    let mut bad_reserved = encoded;
    bad_reserved[8] = 0x01;
    bad_reserved[V2_NVRAM_EXT_CRC_OFFSET] =
        mm3a_protocol::crc8_smbus(&bad_reserved[..V2_NVRAM_EXT_CRC_OFFSET]);
    assert!(matches!(
        V2NvramExtConfig::decode(&bad_reserved),
        Err(ProtocolError::InvalidParameter {
            field: "v2_cfg_ext.reserved",
            ..
        })
    ));
}

#[test]
fn v2_peq_ext_nvram_76b_roundtrip_and_corruption_rejection() {
    type PeqExtMutator = fn(&mut [u8; 76]);

    let mut nv = V2PeqExtNvram::default();
    assert_eq!(nv.bands_ext[0].freq_hz, STOCK_PEQ_EXT_DEFAULT_FREQS_HZ[0]);
    nv.bands_ext[0] = PeqBand {
        index: 8,
        freq_hz: 62,
        q: 2.0,
        gain_db: 4.5,
        filter_type: FilterType::Peaking,
    };
    nv.bands_ext[9] = PeqBand::off(17);

    let nv_bytes = nv.encode().unwrap();
    assert_eq!(nv_bytes.len(), 76);
    assert_eq!(&nv_bytes[0..2], &[0x50, 0x45]); // "PE" LE = 0x4550
    let nv_dec = V2PeqExtNvram::decode(&nv_bytes).unwrap();
    assert_eq!(nv_dec.bands_ext[0].freq_hz, 62);
    assert!((nv_dec.bands_ext[0].gain_db - 4.5).abs() < 0.02);
    assert_eq!(nv_dec.bands_ext[9].filter_type, FilterType::Off);

    // 坏 CRC、非零 flags、非零 reserved、启用段 freq=0 / q=0 / 非法 type=5 均须拒收。
    let mut bad_crc = nv_bytes;
    bad_crc[V2_NVRAM_PEQ_EXT_CRC_OFFSET] ^= 0xFF;
    assert!(V2PeqExtNvram::decode(&bad_crc).is_err());

    let mutations: [(&str, PeqExtMutator); 5] = [
        ("flags", |b| b[3] = 0x01),
        ("reserved", |b| b[74] = 0x01),
        ("freq0", |b| {
            b[4] = 0;
            b[5] = 0;
        }),
        ("q0", |b| {
            b[6] = 0;
            b[7] = 0;
        }),
        ("bad_type", |b| b[8] = 5),
    ];
    for (label, mutate) in mutations {
        let mut raw = nv_bytes;
        mutate(&mut raw);
        raw[V2_NVRAM_PEQ_EXT_CRC_OFFSET] = crc8_smbus(&raw[..V2_NVRAM_PEQ_EXT_CRC_OFFSET]);
        assert!(
            V2PeqExtNvram::decode(&raw).is_err(),
            "损坏场景 {label} 必须拒收"
        );
    }

    // LedConfig 归一化一致性检查。
    let legacy_rgb = LedConfig {
        mode: LedMode::Stock,
        custom_rgb_enabled: true,
        brightness: 128,
        r: 1,
        g: 2,
        b: 3,
        persist: false,
    };
    let normalized = legacy_rgb.normalized();
    assert_eq!(normalized.mode, LedMode::CustomRgb);
    assert!(normalized.custom_rgb_enabled);
}
