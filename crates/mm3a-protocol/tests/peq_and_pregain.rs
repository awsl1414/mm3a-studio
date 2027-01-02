//! `mm3a-protocol` 黑盒集成测试：`Q8.8 ↔ 1/60 dB`、18 段 PEQ 编解码、RBJ Biquad、AutoEQ 与 APO 往返。

use std::fmt::Write as _;

use mm3a_protocol::constants::{
    BLE_GAIA_MAX_RX_LEN, HID_OP_READ, HID_REPORT_LEN, PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ,
    PEQ_GAIN_MAX_DB, PEQ_GAIN_MIN_DB, PEQ_Q_MAX, PEQ_Q_MIN, PRE_GAIN_MUTE_Q88,
};
use mm3a_protocol::{
    ApoPeqDocument, AutoEqOptions, BiquadCoeffs, FilterType, FrPoint, PeqBand, ProtocolError,
    TargetCurveProfile, canonical_pre_gain_readback_q88, cascade_magnitude_db, clamp_pre_gain_db,
    encode_pre_gain_q88_clamped, encode_pre_gain_q88_strict, encode_pre_gain_sixtieth_strict,
    export_apo_peq, format_apo_text, gaia, hid, parse_apo_peq_all_enabled,
    parse_apo_peq_with_limit, parse_apo_text, pre_gain_readback_matches, q88_to_db,
    q88_to_sixtieth_db, recommended_pre_gain_db, sixtieth_db_to_db, sixtieth_db_to_q88,
    solve_autoeq, validate_pre_gain_q88,
};

#[test]
fn errata_e02_pre_gain_q88_and_sixtieth_db_exact_unicorn_vectors() {
    let cases = [
        (-11_238_i16, -2_633_i16, -11_234_i16),
        (-11_827_i16, -2_771_i16, -11_822_i16),
        (-12_518_i16, -2_933_i16, -12_514_i16),
        (-1_280_i16, -300_i16, -1_280_i16),
        (0_i16, 0_i16, 0_i16),
    ];
    for (raw_q88, expected_60th, expected_rb) in cases {
        let stored = q88_to_sixtieth_db(raw_q88);
        assert_eq!(stored, expected_60th, "raw={raw_q88}");
        let readback = sixtieth_db_to_q88(stored);
        assert_eq!(readback, expected_rb, "stored={stored}");
        assert_eq!(canonical_pre_gain_readback_q88(raw_q88), expected_rb);
        assert!(pre_gain_readback_matches(raw_q88, readback));
        assert!((q88_to_db(raw_q88) - f32::from(raw_q88) / 256.0).abs() < 1e-6);
        assert!((sixtieth_db_to_db(stored) - f32::from(stored) / 60.0).abs() < 1e-6);
    }

    // 边界：0 dB 与 -128 dB 静音底必须精确相等；容差边界 <= 5/256 dB 通过，6/256 dB 拒收。
    assert!(pre_gain_readback_matches(
        PRE_GAIN_MUTE_Q88,
        PRE_GAIN_MUTE_Q88
    ));
    assert!(!pre_gain_readback_matches(
        PRE_GAIN_MUTE_Q88,
        PRE_GAIN_MUTE_Q88 + 1
    ));
    assert!(!pre_gain_readback_matches(0, -1));
    assert!(pre_gain_readback_matches(-1_280, -1_285));
    assert!(!pre_gain_readback_matches(-1_280, -1_286));

    // 严禁接受任意正增益回读。
    assert!(!pre_gain_readback_matches(-256, 1));
    assert!(!pre_gain_readback_matches(0, 1));
    assert!(!pre_gain_readback_matches(1, 1));
}

#[test]
fn errata_e07_positive_and_non_finite_pre_gain_strictly_clamped_and_rejected() {
    assert!((clamp_pre_gain_db(12.0) - 0.0).abs() < f32::EPSILON);
    assert!((clamp_pre_gain_db(0.01) - 0.0).abs() < f32::EPSILON);
    assert!((clamp_pre_gain_db(-200.0) - (-128.0)).abs() < f32::EPSILON);
    assert!((clamp_pre_gain_db(f32::NAN) - (-128.0)).abs() < f32::EPSILON);
    assert!((clamp_pre_gain_db(f32::NEG_INFINITY) - (-128.0)).abs() < f32::EPSILON);

    assert_eq!(encode_pre_gain_q88_clamped(6.0), 0);
    assert_eq!(encode_pre_gain_q88_clamped(-5.0), -1_280);
    assert_eq!(encode_pre_gain_q88_clamped(-128.0), PRE_GAIN_MUTE_Q88);
    assert_eq!(encode_pre_gain_sixtieth_strict(-3.5).unwrap(), -210);
    assert_eq!(encode_pre_gain_sixtieth_strict(0.0).unwrap(), 0);

    assert!(matches!(
        encode_pre_gain_q88_strict(2.0),
        Err(ProtocolError::PositivePreGainForbidden { .. })
    ));
    assert!(matches!(
        encode_pre_gain_q88_strict(f32::NAN),
        Err(ProtocolError::NonFiniteValue {
            field: "pre_gain_db"
        })
    ));
    assert!(matches!(
        encode_pre_gain_sixtieth_strict(0.1),
        Err(ProtocolError::PositivePreGainForbidden { .. })
    ));
    assert!(matches!(
        encode_pre_gain_sixtieth_strict(f32::INFINITY),
        Err(ProtocolError::NonFiniteValue {
            field: "pre_gain_db"
        })
    ));
    assert!(matches!(
        hid::encode_pre_gain_write(0.5),
        Err(ProtocolError::PositivePreGainForbidden { .. })
    ));
    assert!(matches!(
        validate_pre_gain_q88(256),
        Err(ProtocolError::PositivePreGainForbidden { .. })
    ));
    assert_eq!(validate_pre_gain_q88(0).unwrap(), 0);
    assert_eq!(
        validate_pre_gain_q88(PRE_GAIN_MUTE_Q88).unwrap(),
        PRE_GAIN_MUTE_Q88
    );
}

#[test]
fn peq_18band_boundary_validation_and_hid_roundtrip() {
    let valid_min = PeqBand {
        index: 0,
        freq_hz: PEQ_FREQ_MIN_HZ,
        q: PEQ_Q_MIN,
        gain_db: PEQ_GAIN_MIN_DB,
        filter_type: FilterType::LowShelf,
    };
    let valid_max = PeqBand {
        index: 17,
        freq_hz: PEQ_FREQ_MAX_HZ,
        q: PEQ_Q_MAX,
        gain_db: PEQ_GAIN_MAX_DB,
        filter_type: FilterType::HighShelf,
    };
    assert!(hid::validate_peq_band(&valid_min).is_ok());
    assert!(hid::validate_peq_band_with_limit(&valid_max, 8).is_err());
    assert!(hid::validate_peq_band_with_limit(&valid_max, 18).is_ok());

    // 越界频率 / Q / 增益 / 索引 / 非有限浮点数必须全部拦截。
    let invalid_cases = [
        PeqBand {
            index: 18,
            ..valid_max
        },
        PeqBand {
            freq_hz: 0,
            ..valid_min
        },
        PeqBand {
            freq_hz: PEQ_FREQ_MIN_HZ - 1,
            ..valid_min
        },
        PeqBand {
            freq_hz: PEQ_FREQ_MAX_HZ + 1,
            ..valid_max
        },
        PeqBand {
            q: 0.0,
            ..valid_min
        },
        PeqBand {
            q: PEQ_Q_MIN - 0.01,
            ..valid_min
        },
        PeqBand {
            q: PEQ_Q_MAX + 0.01,
            ..valid_max
        },
        PeqBand {
            q: f32::NAN,
            ..valid_min
        },
        PeqBand {
            gain_db: PEQ_GAIN_MIN_DB - 0.5,
            ..valid_min
        },
        PeqBand {
            gain_db: PEQ_GAIN_MAX_DB + 0.5,
            ..valid_max
        },
        PeqBand {
            gain_db: f32::INFINITY,
            ..valid_min
        },
    ];
    for bad in invalid_cases {
        assert!(
            hid::validate_peq_band_with_limit(&bad, 18).is_err(),
            "越界 PEQ 段必须被拦截: {bad:?}"
        );
    }

    // Off 槽不受频率/增益/Q 活跃约束（但索引仍受 max_bands 约束）。
    assert!(hid::validate_peq_band_with_limit(&PeqBand::off(17), 18).is_ok());
    assert!(hid::validate_peq_band_with_limit(&PeqBand::off(8), 8).is_err());

    // HID 0x09 读写 18 段（index = 17）与 apply_now 编解码。
    let band17 = PeqBand {
        index: 17,
        freq_hz: 155,
        q: 2.5,
        gain_db: -3.25,
        filter_type: FilterType::Peaking,
    };
    let read17 = hid::encode_peq_band_read(17).unwrap();
    assert_eq!(&read17[..6], &[0x4B, 0x80, 0x09, 0x02, 0x00, 17]);
    assert!(hid::encode_peq_band_read(18).is_err());

    let write17 = hid::encode_peq_band_write_with_apply(&band17, true).unwrap();
    assert_eq!(&write17[..7], &[0x4B, 0x01, 0x09, 0x0B, 0x00, 17, 0x01]);
    let mut rsp17 = write17;
    rsp17[1] = HID_OP_READ;
    let dec17 = hid::decode_peq_band_response(&rsp17).unwrap();
    assert_eq!(dec17.index, 17);
    assert_eq!(dec17.freq_hz, 155);
    assert!((dec17.q - 2.5).abs() < 0.01);
    assert!((dec17.gain_db - (-3.25)).abs() < 0.01);
}

#[test]
fn peq_18band_gaia_f5_pages_and_lut_roundtrip() {
    let expected_lut = [
        (FilterType::Off, 0xFF),
        (FilterType::LowShelf, 0x03),
        (FilterType::Peaking, 0x00),
        (FilterType::HighShelf, 0x04),
        (FilterType::LowPass, 0x01),
        (FilterType::HighPass, 0x02),
    ];
    for (ft, internal) in expected_lut {
        assert_eq!(ft.to_internal_byte(), internal);
        assert_eq!(FilterType::from_internal_byte(internal).unwrap(), ft);
    }
    assert!(matches!(
        FilterType::from_internal_byte(0x05),
        Err(ProtocolError::InvalidEnumValue { value: 0x05, .. })
    ));

    assert_eq!(
        gaia::f5_get_peq_page(0).unwrap(),
        vec![0x00, 0x1D, 0x0A, 0x05, 0x00]
    );
    assert_eq!(
        gaia::f5_get_peq_page(1).unwrap(),
        vec![0x00, 0x1D, 0x0A, 0x05, 0x01]
    );
    assert!(gaia::f5_get_peq_page(2).is_err());

    let band17 = PeqBand {
        index: 17,
        freq_hz: 155,
        q: 2.5,
        gain_db: -3.25,
        filter_type: FilterType::Peaking,
    };
    let f5_17 = gaia::f5_set_peq_band_ext(&band17, -4.0, true).unwrap();
    assert_eq!(f5_17.len(), 16);
    assert!(f5_17.len() <= BLE_GAIA_MAX_RX_LEN);
    assert_eq!(&f5_17[..6], &[0x00, 0x1D, 0x0A, 0x06, 17, 17]);
    assert_eq!(f5_17[12], 0x00);
    assert_eq!(i16::from_be_bytes([f5_17[13], f5_17[14]]), -195);
    assert_eq!(f5_17[15], 0x01);

    let (pg_dec, b_dec, apply_dec) = gaia::decode_f5_peq_band_request_ext(&f5_17).unwrap();
    assert!((pg_dec - (-4.0)).abs() < 1e-4);
    assert_eq!(b_dec.index, 17);
    assert_eq!(b_dec.freq_hz, 155);
    assert!(apply_dec);

    let mut ext_notif = vec![0x00, 0x1D, 0x0B, 0x05, 8, 17];
    ext_notif.extend_from_slice(&(-240_i16).to_be_bytes());
    for i in 0..10_u16 {
        let f = 200 + i * 50;
        ext_notif.extend_from_slice(&f.to_be_bytes());
        ext_notif.extend_from_slice(&0x0C00_u16.to_be_bytes());
        ext_notif.push(0x00);
        ext_notif.extend_from_slice(&0_i16.to_be_bytes());
    }
    assert_eq!(ext_notif.len(), 78);
    let (ext_pg, ext_bands) = gaia::decode_f5_peq_ext_response(&ext_notif).unwrap();
    assert!((ext_pg - (-4.0)).abs() < 1e-4);
    assert_eq!(ext_bands[0].index, 8);
    assert_eq!(ext_bands[0].freq_hz, 200);
    assert_eq!(ext_bands[9].index, 17);
    assert_eq!(ext_bands[9].freq_hz, 650);
}

#[test]
fn peq_readback_decoders_tolerate_off_erased_and_zero_blank_slots() {
    let mut hid_zero_off = [0_u8; HID_REPORT_LEN];
    hid_zero_off[..6].copy_from_slice(&[0x4B, HID_OP_READ, 0x09, 11, 0x00, 9]);
    hid_zero_off[14] = 0x00;
    assert_eq!(
        hid::decode_peq_band_response(&hid_zero_off).unwrap(),
        PeqBand::off(9)
    );

    let mut hid_erased = [0_u8; HID_REPORT_LEN];
    hid_erased[..6].copy_from_slice(&[0x4B, HID_OP_READ, 0x09, 11, 0x00, 17]);
    hid_erased[8..15].fill(0xFF);
    assert_eq!(
        hid::decode_peq_band_response(&hid_erased).unwrap(),
        PeqBand::off(17)
    );

    let mut hid_zero_peaking = [0_u8; HID_REPORT_LEN];
    hid_zero_peaking[..6].copy_from_slice(&[0x4B, HID_OP_READ, 0x09, 11, 0x00, 12]);
    hid_zero_peaking[14] = 0x02;
    assert_eq!(
        hid::decode_peq_band_response(&hid_zero_peaking).unwrap(),
        PeqBand::off(12)
    );

    let mut p0_notif = vec![0x00, 0x1D, 0x0B, 0x05, 0x00, 0x07];
    p0_notif.extend_from_slice(&(-78_i16).to_be_bytes());
    p0_notif.extend_from_slice(&120_u16.to_be_bytes());
    p0_notif.extend_from_slice(&6144_u16.to_be_bytes());
    p0_notif.push(FilterType::Peaking.to_internal_byte());
    p0_notif.extend_from_slice(&(-150_i16).to_be_bytes());
    p0_notif.extend_from_slice(&[0, 0, 0, 0, 0xFF, 0, 0]);
    p0_notif.extend_from_slice(&[0; 7]);
    for _ in 3..8 {
        p0_notif.extend_from_slice(&[0xFF; 7]);
    }
    let (pg0, bands0) = gaia::decode_f5_peq_all_response(&p0_notif).unwrap();
    assert!((pg0 - (-1.3)).abs() < 0.02);
    assert_eq!(bands0[0].filter_type, FilterType::Peaking);
    assert_eq!(bands0[0].freq_hz, 120);
    assert_eq!(bands0[1], PeqBand::off(1));
    assert_eq!(bands0[2], PeqBand::off(2));
    assert_eq!(bands0[7], PeqBand::off(7));

    let mut p1_notif = vec![0x00, 0x1D, 0x0B, 0x05, 8, 17];
    p1_notif.extend_from_slice(&(-78_i16).to_be_bytes());
    for i in 0..10 {
        if i == 0 {
            p1_notif.extend_from_slice(&[0; 7]);
        } else {
            p1_notif.extend_from_slice(&[0xFF; 7]);
        }
    }
    let (pg1, bands1) = gaia::decode_f5_peq_ext_response(&p1_notif).unwrap();
    assert!((pg1 - (-1.3)).abs() < 0.02);
    for (i, band) in bands1.iter().enumerate() {
        assert_eq!(*band, PeqBand::off(u8::try_from(8 + i).unwrap()));
    }
}

#[test]
fn dsp_rbj_headroom_and_non_finite_sample_rate_guards() {
    let band = PeqBand {
        index: 0,
        freq_hz: 1_000,
        q: 1.0,
        gain_db: 3.0,
        filter_type: FilterType::Peaking,
    };
    assert_eq!(
        BiquadCoeffs::from_peq_band(&band, f64::NAN),
        BiquadCoeffs::BYPASS
    );
    assert_eq!(
        BiquadCoeffs::from_peq_band(&band, f64::INFINITY),
        BiquadCoeffs::BYPASS
    );
    assert_eq!(recommended_pre_gain_db(&[band], f64::NAN), 0.0);
    assert_eq!(cascade_magnitude_db(&[band], 1_000.0, f64::NAN), 0.0);

    let flat = vec![PeqBand::flat(0, 1_000)];
    assert!((recommended_pre_gain_db(&flat, 48_000.0) - 0.0).abs() < 1e-5);

    let boosted = vec![band, PeqBand { index: 1, ..band }];
    let headroom = recommended_pre_gain_db(&boosted, 48_000.0);
    assert!((-6.1..=-5.95).contains(&headroom), "got {headroom} dB");
    assert!(headroom <= 0.0);
}

#[test]
fn autoeq_solver_reduces_room_mode_rms_and_supports_8_and_18_bands() {
    let room_bands = [
        PeqBand {
            index: 0,
            freq_hz: 80,
            q: 2.5,
            gain_db: 7.0,
            filter_type: FilterType::Peaking,
        },
        PeqBand {
            index: 1,
            freq_hz: 250,
            q: 1.8,
            gain_db: -5.0,
            filter_type: FilterType::Peaking,
        },
        PeqBand {
            index: 2,
            freq_hz: 3_200,
            q: 1.5,
            gain_db: 3.5,
            filter_type: FilterType::Peaking,
        },
    ];
    let measured: Vec<FrPoint> = (0..64)
        .map(|i| {
            let frac = f64::from(i) / 63.0;
            let freq = (20.0_f64.ln() + frac * (20_000.0_f64.ln() - 20.0_f64.ln())).exp();
            FrPoint {
                freq_hz: freq,
                spl_db: 75.0 + cascade_magnitude_db(&room_bands, freq, 48_000.0),
            }
        })
        .collect();

    for profile in [
        TargetCurveProfile::Monitor,
        TargetCurveProfile::Hifi,
        TargetCurveProfile::Movie,
        TargetCurveProfile::Vocal,
    ] {
        let sol = solve_autoeq(&measured, profile, &AutoEqOptions::default()).unwrap();
        assert_ne!(sol.bands.len(), 0);
        assert!(sol.bands.len() <= 8);
        assert!(sol.rms_error_after_db < sol.rms_error_before_db);
        assert!((-128.0..=0.0).contains(&sol.recommended_pre_gain_db));
        for band in &sol.bands {
            assert!(hid::validate_peq_band(band).is_ok());
        }
    }

    for bad_count in [0_usize, 19] {
        let bad_opts = AutoEqOptions {
            band_count: bad_count,
            ..AutoEqOptions::default()
        };
        assert!(matches!(
            solve_autoeq(&measured, TargetCurveProfile::Monitor, &bad_opts),
            Err(ProtocolError::InvalidParameter {
                field: "options.band_count",
                ..
            })
        ));
    }

    let opts_18 = AutoEqOptions {
        band_count: 18,
        ..AutoEqOptions::default()
    };
    let sol_18 = solve_autoeq(&measured, TargetCurveProfile::Monitor, &opts_18).unwrap();
    assert_ne!(sol_18.bands.len(), 0);
    assert!(sol_18.bands.len() <= 18);
    assert!(sol_18.recommended_pre_gain_db <= 0.0);
    for band in &sol_18.bands {
        assert!(hid::validate_peq_band_with_limit(band, 18).is_ok());
    }
}

#[test]
fn autoeq_solver_respects_frequency_bounds_and_rejects_invalid_range() {
    let room_bands = [
        PeqBand {
            index: 0,
            freq_hz: 120,
            q: 2.2,
            gain_db: 8.0,
            filter_type: FilterType::Peaking,
        },
        PeqBand {
            index: 1,
            freq_hz: 280,
            q: 2.0,
            gain_db: -6.0,
            filter_type: FilterType::Peaking,
        },
        PeqBand {
            index: 2,
            freq_hz: 6_000,
            q: 1.8,
            gain_db: 7.0,
            filter_type: FilterType::Peaking,
        },
    ];
    let measured: Vec<FrPoint> = (0..64)
        .map(|i| {
            let frac = f64::from(i) / 63.0;
            let freq = (20.0_f64.ln() + frac * (20_000.0_f64.ln() - 20.0_f64.ln())).exp();
            FrPoint {
                freq_hz: freq,
                spl_db: 75.0 + cascade_magnitude_db(&room_bands, freq, 48_000.0),
            }
        })
        .collect();

    let low_band_opts = AutoEqOptions {
        min_freq_hz: Some(20.0),
        max_freq_hz: Some(500.0),
        ..AutoEqOptions::default()
    };
    let bounded = solve_autoeq(&measured, TargetCurveProfile::Monitor, &low_band_opts).unwrap();
    assert_ne!(bounded.bands.len(), 0);
    assert!(bounded.rms_error_after_db < bounded.rms_error_before_db);
    assert!(bounded.recommended_pre_gain_db <= 0.0);
    for band in &bounded.bands {
        assert!((20..=500).contains(&band.freq_hz));
        assert!(hid::validate_peq_band(band).is_ok());
    }
    let high_delta_db = cascade_magnitude_db(&bounded.bands, 6_000.0, 48_000.0);
    assert!(high_delta_db.abs() < 0.6);

    assert!(matches!(
        solve_autoeq(
            &measured,
            TargetCurveProfile::Monitor,
            &AutoEqOptions {
                min_freq_hz: Some(600.0),
                max_freq_hz: Some(300.0),
                ..AutoEqOptions::default()
            }
        ),
        Err(ProtocolError::InvalidParameter {
            field: "options.max_freq_hz",
            ..
        })
    ));
    assert!(matches!(
        solve_autoeq(
            &measured,
            TargetCurveProfile::Monitor,
            &AutoEqOptions {
                min_freq_hz: Some(10.0),
                max_freq_hz: Some(500.0),
                ..AutoEqOptions::default()
            }
        ),
        Err(ProtocolError::InvalidParameter {
            field: "options.min_freq_hz",
            ..
        })
    ));
    assert!(matches!(
        solve_autoeq(
            &measured,
            TargetCurveProfile::Monitor,
            &AutoEqOptions {
                min_freq_hz: Some(f64::NAN),
                ..AutoEqOptions::default()
            }
        ),
        Err(ProtocolError::NonFiniteValue {
            field: "options.min_freq_hz",
        })
    ));
}

#[test]
fn apo_and_rew_roundtrip_safe_clamp_bom_and_18band_overflow_reject() {
    let rew_text = "\
Filter Settings file
Room EQ V5.31.3
# 测试注释行
Preamp: +2.5 dB
Filter 1: ON PK Fc 80 Hz Gain -5.50 dB Q 2.400
Filter 2: ON LSC 6dB Fc 120 Hz Gain 3.00 dB Q 0.707
Filter 3: OFF PK Fc 500 Hz Gain 4.00 dB Q 1.000
Filter 4: ON HSC Fc 8000 Hz Gain -1.50 dB Q 0.800
Filter 5: ON LPQ Fc 18000 Hz Q 0.707
Filter 6: ON HPQ Fc 35 Hz Q 0.707
Filter 7: ON PEQ Fc 1000 Hz Gain 1.25 dB Q 1.500
Filter 8: ON None
";
    let doc = parse_apo_text(rew_text).unwrap();
    assert_eq!(doc.preamp_db, Some(2.5));
    assert_eq!(doc.bands.len(), 6);

    let formatted = format_apo_text(&doc);
    let reparsed = parse_apo_text(&formatted).unwrap();
    assert_eq!(reparsed.preamp_db, doc.preamp_db);
    assert_eq!(reparsed.bands.len(), doc.bands.len());

    let (mm3a_bands, safe_pre_gain) = doc.to_safe_mm3a_peq().unwrap();
    assert_eq!(mm3a_bands.len(), 8);
    assert!(safe_pre_gain <= -1.2);
    assert_eq!(mm3a_bands[6].filter_type, FilterType::Peaking);
    assert_eq!(mm3a_bands[6].freq_hz, 1_000);
    assert!((mm3a_bands[6].q - 0.75).abs() < 1e-6);
    assert_eq!(mm3a_bands[6].gain_db, 0.0);
    assert_eq!(mm3a_bands[7].filter_type, FilterType::Peaking);
    assert_eq!(mm3a_bands[7].freq_hz, 1_000);
    assert!((mm3a_bands[7].q - 0.75).abs() < 1e-6);
    assert_eq!(mm3a_bands[7].gain_db, 0.0);

    let conservative = ApoPeqDocument {
        preamp_db: Some(-6.0),
        bands: doc.bands,
    };
    let (_, conservative_pg) = conservative.to_safe_mm3a_peq().unwrap();
    assert!((conservative_pg - (-6.0)).abs() < 1e-4);

    // BOM + LSQ/HSQ/LPQ/HPQ 往返精度与 12/19 段边界拦截。
    let bom_doc = "\u{FEFF}Preamp: -3.5 dB\n\
        Filter 1: ON LSQ Fc 80 Hz Gain 2.5 dB Q 0.707\n\
        Filter 2: ON HSQ Fc 8500 Hz Gain -1.5 dB Q 0.850\n\
        Filter 3: ON LPQ Fc 18000 Hz Q 0.707\n\
        Filter 4: ON HPQ Fc 35 Hz Q 0.707\n";
    let parsed = parse_apo_peq_with_limit(bom_doc, 8).unwrap();
    let exported = export_apo_peq(&parsed.bands, Some(-3.5)).unwrap();
    assert!(exported.contains("Filter 3: ON LPQ Fc 18000 Hz Q 0.707"));
    assert!(!exported.contains("ON LPQ Fc 18000 Hz Gain"));
    let roundtripped = parse_apo_peq_with_limit(&exported, 8).unwrap();
    assert!((roundtripped.bands[2].q - 0.707).abs() < 1e-4);

    let mut apo_12 = String::from("Preamp: -2.0 dB\n");
    for i in 1..=12 {
        let _ = writeln!(
            apo_12,
            "Filter {i}: ON PK Fc {} Hz Gain 1.5 dB Q 1.4",
            40 + i * 100
        );
    }
    assert!(parse_apo_peq_with_limit(&apo_12, 8).is_err());
    let apo_doc_12 = parse_apo_peq_with_limit(&apo_12, 18).unwrap();
    let (safe18, safe_pg) = apo_doc_12.to_safe_mm3a_peq_with_limit(18).unwrap();
    assert_eq!(safe18.len(), 18);
    assert!(safe_pg <= -1.5);
    assert!(
        export_apo_peq(&safe18, Some(safe_pg))
            .unwrap()
            .contains("Filter 18: OFF None")
    );

    let mut apo_19 = String::from("\u{FEFF}Preamp: -4.0 dB\n");
    for i in 1..=19 {
        let _ = writeln!(
            apo_19,
            "Filter {i}: ON PK Fc {} Hz Gain 1.0 dB Q 1.414",
            30 + i * 100
        );
    }
    assert_eq!(parse_apo_peq_all_enabled(&apo_19).unwrap().bands.len(), 19);
    assert!(matches!(
        parse_apo_peq_with_limit(&apo_19, 18),
        Err(ProtocolError::InvalidParameter {
            field: "apo.bands",
            ..
        })
    ));
}

#[test]
fn dsp_low_sample_rate_extreme_gain_and_autoeq_cut_only_regressions() {
    // P1-04: 极低正采样率不得在 clamp(20.0, nyquist_cap) 处 panic。
    for fs in [1.0, 30.0, 40.0, 40.404] {
        let pg = recommended_pre_gain_db(&[PeqBand::flat(0, 100)], fs);
        assert!(pg.is_finite() && (-128.0..=0.0).contains(&pg));
    }

    // P1-05: 极端有限 gain_db 与极小正 Q 下 Biquad 系数与幅频必须保持有限。
    for filter_type in [
        FilterType::Peaking,
        FilterType::LowShelf,
        FilterType::HighShelf,
        FilterType::LowPass,
        FilterType::HighPass,
    ] {
        for gain_db in [-20_000.0_f32, -1_000.0, 1_000.0, 20_000.0] {
            let band = PeqBand {
                index: 0,
                freq_hz: 1_000,
                q: f32::MIN_POSITIVE,
                gain_db,
                filter_type,
            };
            let coeffs = BiquadCoeffs::from_peq_band(&band, 48_000.0);
            assert!(
                coeffs.b0.is_finite()
                    && coeffs.b1.is_finite()
                    && coeffs.b2.is_finite()
                    && coeffs.a1.is_finite()
                    && coeffs.a2.is_finite()
            );
            assert!(coeffs.magnitude_db(1_000.0, 48_000.0).is_finite());
        }
    }

    // P1-06: 纯衰减模式（max_boost_db == 0）遇更深谷值时仍应削减可衰减的峰。
    let measured = vec![
        FrPoint {
            freq_hz: 20.0,
            spl_db: 0.0,
        },
        FrPoint {
            freq_hz: 80.0,
            spl_db: 0.0,
        },
        FrPoint {
            freq_hz: 100.0,
            spl_db: 6.0,
        },
        FrPoint {
            freq_hz: 130.0,
            spl_db: 0.0,
        },
        FrPoint {
            freq_hz: 400.0,
            spl_db: 0.0,
        },
        FrPoint {
            freq_hz: 500.0,
            spl_db: -8.0,
        },
        FrPoint {
            freq_hz: 650.0,
            spl_db: 0.0,
        },
        FrPoint {
            freq_hz: 20_000.0,
            spl_db: 0.0,
        },
    ];
    let opts = AutoEqOptions {
        max_boost_db: 0.0,
        band_count: 8,
        ..AutoEqOptions::default()
    };
    let sol = solve_autoeq(&measured, TargetCurveProfile::Monitor, &opts).unwrap();
    assert!(!sol.bands.is_empty(), "纯衰减模式不得在谷值处直接 0 段中止");
    assert!(sol.bands.iter().all(|b| b.gain_db <= 0.0));
    assert!(sol.rms_error_after_db < sol.rms_error_before_db);

    // P2-06: 极大有限 spl_db 经钳位后不得产出 NaN/Inf RMS。
    let huge = vec![
        FrPoint {
            freq_hz: 20.0,
            spl_db: -1e308,
        },
        FrPoint {
            freq_hz: 1_000.0,
            spl_db: 1e308,
        },
        FrPoint {
            freq_hz: 20_000.0,
            spl_db: -1e200,
        },
    ];
    let huge_sol = solve_autoeq(&huge, TargetCurveProfile::Monitor, &opts).unwrap();
    assert!(huge_sol.rms_error_before_db.is_finite());
    assert!(huge_sol.rms_error_after_db.is_finite());
}

#[test]
fn stock_shared_slots_never_encode_off_on_usb_or_ble_while_ext_slots_preserve_off() {
    // 段 0..7 传入 Off 时，USB HID 0x09 线字节绝不为 0x00 (Off)，BLE GAIA F5 0x0A06 线字节绝不为 0xFF (Off)，
    // 均精确编码为 Peaking 1000 Hz, Q=0.75, 0.0 dB；段 8..17 仍合法编码 Off (0x00 / 0xFF)。
    for idx in 0..8_u8 {
        let off = PeqBand::off(idx);
        let sanitized = mm3a_protocol::types::sanitize_band_for_stock_shared_slot(&off);
        assert_eq!(sanitized.index, idx);
        assert_eq!(
            sanitized.freq_hz,
            mm3a_protocol::types::STOCK_SAFE_BYPASS_FREQ_HZ
        );
        assert!((sanitized.q - mm3a_protocol::types::STOCK_SAFE_BYPASS_Q).abs() < 1e-6);
        assert_eq!(sanitized.gain_db, 0.0);
        assert_eq!(sanitized.filter_type, FilterType::Peaking);

        let hid_frame = hid::encode_peq_band_write_with_apply(&off, false).unwrap();
        assert_eq!(hid_frame[14], FilterType::Peaking.as_u8());
        assert_ne!(hid_frame[14], FilterType::Off.as_u8());
        assert_eq!(u16::from_le_bytes([hid_frame[8], hid_frame[9]]), 1_000);
        assert_eq!(i16::from_le_bytes([hid_frame[10], hid_frame[11]]), 192);
        assert_eq!(i16::from_le_bytes([hid_frame[12], hid_frame[13]]), 0);

        let gaia_frame = gaia::f5_set_peq_band_ext(&off, 0.0, false).unwrap();
        assert_eq!(gaia_frame[12], FilterType::Peaking.to_internal_byte());
        assert_ne!(gaia_frame[12], 0xFF);
        assert_eq!(u16::from_be_bytes([gaia_frame[8], gaia_frame[9]]), 1_000);
        assert_eq!(u16::from_be_bytes([gaia_frame[10], gaia_frame[11]]), 3_072);
        assert_eq!(i16::from_be_bytes([gaia_frame[13], gaia_frame[14]]), 0);
    }

    for idx in 8..18_u8 {
        let off = PeqBand::off(idx);
        let sanitized = mm3a_protocol::types::sanitize_band_for_stock_shared_slot(&off);
        assert_eq!(sanitized.filter_type, FilterType::Off);

        let hid_frame = hid::encode_peq_band_write_with_apply(&off, false).unwrap();
        assert_eq!(hid_frame[14], FilterType::Off.as_u8());

        let gaia_frame = gaia::f5_set_peq_band_ext(&off, 0.0, false).unwrap();
        assert_eq!(gaia_frame[12], 0xFF);
    }

    // APO 18 段转换：0..7 空槽使用平直 Peaking，8..17 空槽保留 Off。
    let doc = ApoPeqDocument {
        preamp_db: Some(0.0),
        bands: vec![PeqBand {
            index: 0,
            freq_hz: 120,
            q: 1.4,
            gain_db: -2.0,
            filter_type: FilterType::Peaking,
        }],
    };
    let (padded_18, _) = doc.to_safe_mm3a_peq_with_limit(18).unwrap();
    for slot in &padded_18[1..8] {
        assert_eq!(slot.filter_type, FilterType::Peaking);
        assert_eq!(slot.freq_hz, 1_000);
        assert!((slot.q - 0.75).abs() < 1e-6);
        assert_eq!(slot.gain_db, 0.0);
    }
    for slot in &padded_18[8..18] {
        assert_eq!(slot.filter_type, FilterType::Off);
    }
}

#[test]
fn m02_l01_l04_active_peq_decode_validation_off_canonicalization_and_apo_band_cap() {
    // M-02: HID 0x09 活跃段（非 Off）畸形 freq=0 / q<=0 / gain=+128 dB 必须拒绝。
    let hid_cases: [(u16, i16, i16, &str); 4] = [
        (0, 256, 0, "band.freq_hz"),
        (1_000, -256, 0, "band.q"),
        (1_000, 256, i16::MAX, "band.gain_db"),
        (25_000, 256, 0, "band.freq_hz"),
    ];
    for (freq_hz, q_raw, gain_raw, expected_field) in hid_cases {
        let mut rsp = [0_u8; HID_REPORT_LEN];
        rsp[..4].copy_from_slice(&[0x4B, HID_OP_READ, 0x09, 0x0B]);
        rsp[5] = 0;
        rsp[8..10].copy_from_slice(&freq_hz.to_le_bytes());
        rsp[10..12].copy_from_slice(&q_raw.to_le_bytes());
        rsp[12..14].copy_from_slice(&gain_raw.to_le_bytes());
        rsp[14] = FilterType::Peaking.as_u8();
        assert!(matches!(
            hid::decode_peq_band_response(&rsp),
            Err(ProtocolError::InvalidParameter { field, .. }) if field == expected_field
        ));
    }

    // M-02: GAIA F5 0x0A05 page=0/1 回读与 F5 0x0A06 单段请求对畸形活跃段同样拒收。
    let gaia_cases: [(u16, u16, i16, &str); 4] = [
        (0, 4_096, 0, "band.freq_hz"),
        (1_000, 0, 0, "band.q"),
        (1_000, 4_096, i16::MAX, "band.gain_db"),
        (10, 4_096, 0, "band.freq_hz"),
    ];
    for (freq_hz, q_q12, gain_60th, expected_field) in gaia_cases {
        // 1) F5 0x0A06 请求解码
        let mut req = vec![0x00, 0x1D, 0x0A, 0x06, 0, 0, 0x00, 0x00];
        req.extend_from_slice(&freq_hz.to_be_bytes());
        req.extend_from_slice(&q_q12.to_be_bytes());
        req.push(FilterType::Peaking.to_internal_byte());
        req.extend_from_slice(&gain_60th.to_be_bytes());
        assert!(matches!(
            gaia::decode_f5_peq_band_request_ext(&req),
            Err(ProtocolError::InvalidParameter { field, .. }) if field == expected_field
        ));

        // 2) F5 0x0A05 page=0 响应解码
        let mut p0 = vec![0x00, 0x1D, 0x0B, 0x05, 0, 7, 0x00, 0x00];
        p0.extend_from_slice(&freq_hz.to_be_bytes());
        p0.extend_from_slice(&q_q12.to_be_bytes());
        p0.push(FilterType::Peaking.to_internal_byte());
        p0.extend_from_slice(&gain_60th.to_be_bytes());
        for _ in 1..8 {
            p0.extend_from_slice(&1_000_u16.to_be_bytes());
            p0.extend_from_slice(&4_096_u16.to_be_bytes());
            p0.push(FilterType::Peaking.to_internal_byte());
            p0.extend_from_slice(&0_i16.to_be_bytes());
        }
        assert!(matches!(
            gaia::decode_f5_peq_all_response(&p0),
            Err(ProtocolError::InvalidParameter { field, .. }) if field == expected_field
        ));
    }

    // L-01: 扩展槽位（8..=17）FilterType::Off 携带超大 q/gain_db 编码时必须规范化为标准 Off，不得饱和截断。
    let wild_off = PeqBand {
        index: 12,
        freq_hz: 0,
        q: 99_999.0,
        gain_db: -99_999.0,
        filter_type: FilterType::Off,
    };
    let hid_off = hid::encode_peq_band_write_with_apply(&wild_off, false).unwrap();
    assert_eq!(u16::from_le_bytes([hid_off[8], hid_off[9]]), 1_000);
    assert_eq!(i16::from_le_bytes([hid_off[10], hid_off[11]]), 256);
    assert_eq!(i16::from_le_bytes([hid_off[12], hid_off[13]]), 0);
    assert_eq!(hid_off[14], FilterType::Off.as_u8());

    let gaia_off = gaia::f5_set_peq_band_ext(&wild_off, 0.0, false).unwrap();
    assert_eq!(u16::from_be_bytes([gaia_off[8], gaia_off[9]]), 1_000);
    assert_eq!(u16::from_be_bytes([gaia_off[10], gaia_off[11]]), 4_096);
    assert_eq!(gaia_off[12], 0xFF);
    assert_eq!(i16::from_be_bytes([gaia_off[13], gaia_off[14]]), 0);

    // L-04: parse_apo_peq_all_enabled 合法支持 256 段（索引 0..=255 唯一），超过 256 段显式报错。
    let build_apo = |count: usize| -> String {
        (1..=count)
            .map(|n| format!("Filter {n}: ON PK Fc 1000 Hz Gain 0.0 dB Q 1.0"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let doc_256 = mm3a_protocol::parse_apo_peq_all_enabled(&build_apo(256)).unwrap();
    assert_eq!(doc_256.bands.len(), 256);
    assert_eq!(doc_256.bands[0].index, 0);
    assert_eq!(doc_256.bands[255].index, 255);

    assert!(matches!(
        mm3a_protocol::parse_apo_peq_all_enabled(&build_apo(257)),
        Err(ProtocolError::InvalidParameter {
            field: "apo.bands",
            ..
        })
    ));
}
