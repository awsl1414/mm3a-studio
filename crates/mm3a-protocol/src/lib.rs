//! 面向水月雨 MOONDROP MM3A（`MD-SP-007`）的零 I/O 纯协议单一真相源。
//!
//! 可在 macOS、Windows、Linux、Android 与 iOS 上直接编译，不依赖任何操作系统 I/O。

pub mod apo;
pub mod autoeq;
pub mod constants;
pub mod dsp;
pub mod error;
pub mod gaia;
pub mod hid;
pub mod nvram;
pub mod pregain;
pub mod types;

pub use apo::{ApoPeqDocument, format_apo_text, parse_apo_text};
pub use autoeq::{
    AutoEqOptions, AutoEqSolution, FrPoint, TargetCurveProfile, solve_autoeq,
    solve_autoeq_with_target_points,
};
pub use constants::ProtocolInfo;
pub use dsp::{BiquadCoeffs, cascade_magnitude_db, recommended_pre_gain_db};
pub use error::ProtocolError;
pub use gaia::{GaiaFeature, GaiaPdu, gaia_ops};
pub use hid::{HidCommand, HidResponse};
pub use nvram::{
    V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_LED_CUSTOM_RGB, V2_FLAG_LR_REVERSE,
    V2_FLAG_PROMPT_TONE_MUTED, V2_FLAG_USB_KEEPALIVE, V2_NVRAM_CRC_OFFSET, V2NvramConfig,
    crc8_smbus,
};
pub use pregain::{
    canonical_pre_gain_readback_q88, clamp_pre_gain_db, encode_pre_gain_q88_clamped,
    encode_pre_gain_q88_strict, encode_pre_gain_sixtieth_strict, pre_gain_readback_matches,
    q88_to_db, q88_to_sixtieth_db, sixtieth_db_to_db, sixtieth_db_to_q88, validate_pre_gain_q88,
};
pub use types::{
    BootConfig, DangerousActionConfirm, DebugCommand, DeviceCapabilities, DeviceSnapshot, EqPreset,
    FILTER_TYPE_TO_INTERNAL_LUT, FilterType, FirmwareTrack, InputSource, LedConfig, PeqBand,
    SleepConfig, StereoVuTelemetry, sample_rate_from_sys52,
};

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;
    use crate::constants::{
        BLE_GAIA_MAX_RX_LEN, HID_OP_READ, HID_OP_WRITE, HID_REPORT_ID, HID_REPORT_LEN,
        PRE_GAIN_MUTE_Q88, RFCOMM_GAIA_MAX_LEN,
    };

    #[test]
    fn errata_e02_pre_gain_sixtieth_db_exact_unicorn_vectors() {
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
            assert!(pre_gain_readback_matches(raw_q88, readback));
        }
        assert!(pre_gain_readback_matches(
            PRE_GAIN_MUTE_Q88,
            PRE_GAIN_MUTE_Q88
        ));
        assert!(!pre_gain_readback_matches(
            PRE_GAIN_MUTE_Q88,
            PRE_GAIN_MUTE_Q88 + 1
        ));
        // 严禁接受任意正增益回读。
        assert!(!pre_gain_readback_matches(-256, 1));
        assert!(!pre_gain_readback_matches(0, 1));
        assert!(!pre_gain_readback_matches(1, 1));
    }

    #[test]
    fn errata_e07_positive_pre_gain_strictly_clamped_and_rejected() {
        assert!((clamp_pre_gain_db(12.0) - 0.0).abs() < f32::EPSILON);
        assert!((clamp_pre_gain_db(0.01) - 0.0).abs() < f32::EPSILON);
        assert!((clamp_pre_gain_db(-200.0) - (-128.0)).abs() < f32::EPSILON);
        assert!((clamp_pre_gain_db(f32::NAN) - (-128.0)).abs() < f32::EPSILON);

        assert_eq!(encode_pre_gain_q88_clamped(6.0), 0);
        assert_eq!(encode_pre_gain_q88_clamped(-5.0), -1280);
        assert!(matches!(
            encode_pre_gain_q88_strict(2.0),
            Err(ProtocolError::PositivePreGainForbidden { .. })
        ));
        assert!(matches!(
            hid::encode_pre_gain_write(0.5),
            Err(ProtocolError::PositivePreGainForbidden { .. })
        ));
        assert!(matches!(
            validate_pre_gain_q88(256),
            Err(ProtocolError::PositivePreGainForbidden { .. })
        ));
    }

    #[test]
    fn errata_e15_and_e11_forbidden_hid_0x3a_and_0x05_bypass_blocked() {
        // HID 0x3A (USB_HID_OTA) 必须在任意入口被永久拒绝。
        assert!(matches!(
            hid::encode_hid_frame(HID_OP_WRITE, 0x3A, &[0x01]),
            Err(ProtocolError::ForbiddenCommand { cmd: 0x3A, .. })
        ));
        assert!(matches!(
            hid::encode_debug_hid_command(&DebugCommand::RawHid {
                op: HID_OP_WRITE,
                cmd: 0x3A,
                payload: vec![0x00],
            }),
            Err(ProtocolError::ForbiddenCommand { cmd: 0x3A, .. })
        ));

        // 原始 HID 0x05 旁路必须被拒绝，仅允许专用 DangerousActionConfirm 入口。
        assert!(matches!(
            hid::encode_hid_frame(HID_OP_WRITE, 0x05, &[0x04]),
            Err(ProtocolError::ForbiddenCommand { cmd: 0x05, .. })
        ));
        assert!(matches!(
            hid::encode_debug_hid_command(&DebugCommand::RawHid {
                op: HID_OP_WRITE,
                cmd: 0x05,
                payload: vec![0x04],
            }),
            Err(ProtocolError::ForbiddenCommand { cmd: 0x05, .. })
        ));
        assert!(matches!(
            hid::encode_debug_hid_command(&DebugCommand::ClearBtPairAndPowerOff {
                confirmed: false
            }),
            Err(ProtocolError::DangerousActionUnconfirmed { .. })
        ));

        let confirmed = hid::encode_bt_clear_poweroff(DangerousActionConfirm::Confirmed);
        assert_eq!(&confirmed[..5], &[0x4B, 0x01, 0x05, 0x01, 0x04]);
        let dbg_confirmed = hid::encode_debug_hid_command(&DebugCommand::ClearBtPairAndPowerOff {
            confirmed: true,
        })
        .unwrap();
        assert_eq!(dbg_confirmed, confirmed);
    }

    #[test]
    fn gaia_f5_wire_format_aligns_with_0x10027e60_and_lut_0x97afc() {
        // 验证 XCOD+0x97AFC 全部 6 种滤波器映射与逆映射。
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

        // 场景：频段 3、pre_gain_db = -3.5 dB (-210 in 1/60 dB)、Peaking (0x00)
        let band = PeqBand {
            index: 3,
            freq_hz: 1000,
            q: 1.0,
            gain_db: 3.5,
            filter_type: FilterType::Peaking,
        };
        let pdu = gaia::f5_set_peq_band(&band, -3.5).unwrap();
        assert_eq!(pdu.len(), 15);
        assert!(pdu.len() <= BLE_GAIA_MAX_RX_LEN);
        assert_eq!(&pdu[..4], &[0x00, 0x1D, 0x0A, 0x06]);
        assert_eq!(pdu[4], 3); // start_band
        assert_eq!(pdu[5], 3); // end_band
        assert_eq!(i16::from_be_bytes([pdu[6], pdu[7]]), -210); // -3.5 * 60
        assert_eq!(u16::from_be_bytes([pdu[8], pdu[9]]), 1000); // freq_be16
        assert_eq!(u16::from_be_bytes([pdu[10], pdu[11]]), 4096); // q_q12_be16
        assert_eq!(i16::from_be_bytes([pdu[12], pdu[13]]), 210); // +3.5 * 60
        assert_eq!(pdu[14], 0x00); // Peaking -> 0x00 (XCOD+0x97AFC)

        let (pg, decoded) = gaia::decode_f5_peq_band_request(&pdu).unwrap();
        assert!((pg - (-3.5)).abs() < 1e-4);
        assert_eq!(decoded.index, 3);
        assert_eq!(decoded.freq_hz, 1000);
        assert_eq!(decoded.filter_type, FilterType::Peaking);

        // 拒绝正值 pre_gain 与 NaN/Inf 参数。
        assert!(matches!(
            gaia::f5_set_peq_band(&band, 0.5),
            Err(ProtocolError::PositivePreGainForbidden { .. })
        ));
        assert!(matches!(
            gaia::f5_set_peq_band(&band, f32::NAN),
            Err(ProtocolError::NonFiniteValue {
                field: "pre_gain_db"
            })
        ));
        let nan_q = PeqBand {
            q: f32::INFINITY,
            ..band
        };
        assert!(matches!(
            gaia::f5_set_peq_band(&nan_q, 0.0),
            Err(ProtocolError::NonFiniteValue { field: "band.q" })
        ));
    }

    #[test]
    fn ble_tx_long_notification_and_rfcomm_240b_not_capped_at_20b() {
        // 构造 64 B 的 F5 0x0A05 全量 PEQ 下行通知。
        let mut notif = vec![0x00, 0x1D, 0x0B, 0x05, 0x00, 0x07];
        notif.extend_from_slice(&(-180_i16).to_be_bytes()); // -3.0 dB
        for i in 0..8_u16 {
            let freq = 100 * (i + 1);
            notif.extend_from_slice(&freq.to_be_bytes());
            notif.extend_from_slice(&4096_u16.to_be_bytes());
            notif.extend_from_slice(&0_i16.to_be_bytes());
            notif.push(FilterType::Peaking.to_internal_byte());
        }
        assert_eq!(notif.len(), 64);

        let (pg, bands) = gaia::decode_f5_peq_all_response(&notif).unwrap();
        assert!((pg - (-3.0)).abs() < 1e-4);
        assert_eq!(bands[0].freq_hz, 100);
        assert_eq!(bands[7].freq_hz, 800);
        assert_eq!(bands[7].filter_type, FilterType::Peaking);

        // 构造 64 B Classic RFCOMM 帧必须正常编解码，且超过 240 B 时报错。
        let big_rfcomm_pdu = GaiaPdu::request(GaiaFeature::Eq, 0x06, vec![0x11; 60]);
        assert!(matches!(
            big_rfcomm_pdu.encode_ble(),
            Err(ProtocolError::BleGaiaPduTooLarge { len: 64 })
        ));
        let rfcomm_frame = big_rfcomm_pdu.encode_rfcomm(3).unwrap();
        assert_eq!(rfcomm_frame.len(), 68);
        let (ver, decoded) = GaiaPdu::decode_rfcomm(&rfcomm_frame).unwrap();
        assert_eq!(ver, 3);
        assert_eq!(decoded, big_rfcomm_pdu);

        let oversize_rfcomm =
            GaiaPdu::request(GaiaFeature::Eq, 0x06, vec![0x22; RFCOMM_GAIA_MAX_LEN]);
        assert!(matches!(
            oversize_rfcomm.encode_rfcomm(4),
            Err(ProtocolError::RfcommGaiaPduTooLarge { len: 244, max: 240 })
        ));
    }

    #[test]
    fn v2_nvram_config_roundtrip_and_crc8_tamper_detection() {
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

        // 篡改任一字节均必须触发 CRC-8/SMBUS 校验失败。
        let mut tampered = encoded;
        tampered[7] ^= 0x01;
        assert!(matches!(
            V2NvramConfig::decode(&tampered),
            Err(ProtocolError::InvalidChecksum { .. })
        ));
    }

    #[test]
    fn hid_4b_strict_four_tuple_validation_and_extended_commands() {
        let w = hid::encode_pre_gain_write(-1.0).unwrap();
        assert_eq!(w.len(), HID_REPORT_LEN);
        assert_eq!(&w[..6], &[0x4B, 0x01, 0x23, 0x02, 0x00, 0xFF]);

        let mut rsp = [0_u8; HID_REPORT_LEN];
        rsp[..6].copy_from_slice(&[HID_REPORT_ID, HID_OP_READ, 0x23, 0x02, 0x00, 0xFF]);
        assert_eq!(hid::decode_pre_gain_response(&rsp).unwrap(), -256);

        // HID 0x29 BOOT_CONFIG 编解码。
        let boot_w = hid::encode_boot_config_write(Some(InputSource::Optical), 0x30, 0x30).unwrap();
        assert_eq!(&boot_w[..7], &[0x4B, 0x01, 0x29, 0x03, 0x03, 0x30, 0x30]);
        let mut boot_r = [0_u8; HID_REPORT_LEN];
        boot_r[..7].copy_from_slice(&[0x4B, 0x80, 0x29, 0x03, 0x03, 0x30, 0x01]);
        let boot_cfg = hid::decode_boot_config_response(&boot_r).unwrap();
        assert_eq!(boot_cfg.boot_default_source, Some(InputSource::Optical));
        assert!(boot_cfg.boot_source_override_enabled());
        assert!(boot_cfg.usb_keepalive_enabled());
        assert!(boot_cfg.prompt_tone_muted);

        // HID 0x28 / 0x2B / 0x2F。
        let mut led_r = [0_u8; HID_REPORT_LEN];
        led_r[..5].copy_from_slice(&[0x4B, 0x80, 0x28, 0x00, 0x01]);
        assert!(hid::decode_stock_led_response(&led_r).unwrap());

        let mut prompt_tone_rsp = [0_u8; HID_REPORT_LEN];
        prompt_tone_rsp[..6].copy_from_slice(&[0x4B, 0x80, 0x2B, 0x00, 0x01, 0x32]);
        assert_eq!(
            hid::decode_prompt_tone_response_stock_hid(&prompt_tone_rsp).unwrap(),
            (true, 50)
        );

        let mut power_off_rsp = [0_u8; HID_REPORT_LEN];
        power_off_rsp[..4].copy_from_slice(&[0x4B, 0x80, 0x2F, 0x00]);
        assert!(hid::decode_power_off_response(&power_off_rsp).is_ok());

        // HID 0x26 page=1 实时 VU 遥测。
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
        vu_rsp[14] = 0x02;
        let vu = hid::decode_vu_telemetry_response(&vu_rsp).unwrap();
        assert_eq!(vu.left_peak, 12_000);
        assert_eq!(vu.right_peak, 14_000);
        assert_eq!(vu.average_peak, 13_000);
        assert_eq!(vu.sample_rate_hz, Some(96_000));
        assert!(!vu.clipping);
        assert_eq!(vu.bt_state, Some(0x02));
    }

    #[test]
    fn errata_e08_off_timer_stock_bug_normalized() {
        let mut stock_bug = [0_u8; HID_REPORT_LEN];
        stock_bug[..6].copy_from_slice(&[0x4B, 0x80, 0x2E, 0x00, 0x01, 0x44]);
        assert_eq!(
            hid::decode_off_timer_response(&stock_bug, FirmwareTrack::Stock125).unwrap(),
            (false, 0)
        );

        let mut v2_disabled = [0_u8; HID_REPORT_LEN];
        v2_disabled[..6].copy_from_slice(&[0x4B, 0x80, 0x2E, 0x02, 0x00, 0x00]);
        assert_eq!(
            hid::decode_off_timer_response(&v2_disabled, FirmwareTrack::V2Full).unwrap(),
            (false, 0)
        );
    }

    #[test]
    fn errata_e16_hid_snapshot_respects_boot_flag_led_state_v2_debug_and_vol_bounds() {
        let mut snap = [0_u8; HID_REPORT_LEN];
        snap[..4].copy_from_slice(&[0x4B, 0x80, 0x26, 24]);
        snap[4] = 0x20;
        snap[5] = 3; // v2-debug
        snap[6] = 1; // USB
        snap[7] = 6;
        snap[8] = 12; // 0..=16
        snap[9] = 0;
        snap[10] = 63;
        snap[11..13].copy_from_slice(&(-300_i16).to_be_bytes());
        snap[13] = 1;
        snap[14] = V2_FLAG_LR_REVERSE
            | V2_FLAG_AUTO_SLEEP
            | V2_FLAG_LED_CUSTOM_RGB
            | V2_FLAG_BOOT_SOURCE_OVERRIDE
            | V2_FLAG_USB_KEEPALIVE;
        snap[15..17].copy_from_slice(&600_u16.to_le_bytes());
        snap[17] = 128;
        snap[18..21].copy_from_slice(&[255, 64, 32]);
        snap[21] = 10; // 96 kHz
        snap[22] = 1;
        snap[23] = 1;
        snap[24] = 1; // USB
        snap[25] = 2; // led_state
        snap[26] = 1;
        snap[27] = 1;

        let decoded = hid::decode_status_snapshot_response(&snap, "1.2.5-v2-debug").unwrap();
        assert_eq!(decoded.track, FirmwareTrack::V2Debug);
        assert_eq!(decoded.led_state, Some(2));
        assert_eq!(decoded.boot_default_source, Some(InputSource::Usb));

        // 清除 v2_flags bit 4 时 boot_default_source 必须为 None。
        let mut no_boot_ovr = snap;
        no_boot_ovr[14] &= !V2_FLAG_BOOT_SOURCE_OVERRIDE;
        let decoded_no_ovr =
            hid::decode_status_snapshot_response(&no_boot_ovr, "1.2.5-v2-debug").unwrap();
        assert_eq!(decoded_no_ovr.boot_default_source, None);

        // master_volume > 16 必须报错。
        let mut bad_vol = snap;
        bad_vol[8] = 17;
        assert!(matches!(
            hid::decode_status_snapshot_response(&bad_vol, "1.2.5-v2-debug"),
            Err(ProtocolError::InvalidParameter {
                field: "master_volume",
                ..
            })
        ));
    }

    #[test]
    fn gaia_f23_in_progress_and_f31_all_decoders() {
        // F23 0x07 IN_PROGRESS
        assert!(matches!(
            gaia::decode_f23_input_source_response(&[0x00, 0x1D, 0x2F, 0x82, 0x07]),
            Err(ProtocolError::GaiaOperationInProgress {
                feature: 0x2E,
                op: 0x02
            })
        ));
        assert_eq!(
            gaia::decode_f23_input_source_response(&[0x00, 0x1D, 0x2F, 0x01, 0x03]).unwrap(),
            InputSource::Optical
        );

        // F31 op 0x01..0x09 响应解码
        assert_eq!(
            gaia::decode_f31_auto_sleep_response(&[0x00, 0x1D, 0x3F, 0x01, 0x01, 0x58, 0x02])
                .unwrap(),
            (true, 600)
        );
        assert_eq!(
            gaia::decode_f31_master_vol_response(&[0x00, 0x1D, 0x3F, 0x03, 12, 0, 16]).unwrap(),
            (12, false, 16)
        );
        assert_eq!(
            gaia::decode_f31_master_vol_response(&[0x00, 0x1D, 0x3F, 0x04, 8, 1]).unwrap(),
            (8, true, 16)
        );
        let led = gaia::decode_f31_led_ctrl_response(&[0x00, 0x1D, 0x3F, 0x05, 1, 200, 10, 20, 30])
            .unwrap();
        assert!(led.custom_rgb_enabled);
        assert_eq!((led.brightness, led.r, led.g, led.b), (200, 10, 20, 30));

        // 20 B 紧凑快照 op 0x07
        let pg = (-120_i16).to_be_bytes(); // -2.0 dB
        let compact = [
            0x00, 0x1D, 0x3F, 0x07, // 4 B 头
            0x20, 2, 0, 4, 14, 0, 63, pg[0], pg[1], 1, 0x27, 180, 1, 2, 3, 0x8A, // 16 B
        ];
        assert_eq!(compact.len(), 20);
        let snap = gaia::decode_f31_compact_snapshot_response(&compact, "1.2.5-v2").unwrap();
        assert_eq!(snap.track, FirmwareTrack::V2Full);
        assert_eq!(snap.master_volume, 14);
        assert!((snap.pre_gain_db - (-2.0)).abs() < 1e-4);
        assert_eq!(snap.sample_rate_hz, Some(96_000));
        assert!(snap.ldac_hires);

        // F31 op 0x08/0x09 启动配置
        let boot =
            gaia::decode_f31_boot_config_response(&[0x00, 0x1D, 0x3F, 0x08, 2, 0x30, 1]).unwrap();
        assert_eq!(boot.boot_default_source, Some(InputSource::Aux));
        assert!(boot.usb_keepalive_enabled());
        assert!(boot.prompt_tone_muted);
    }

    #[test]
    fn dsp_guards_non_finite_sample_rate() {
        let band = PeqBand {
            index: 0,
            freq_hz: 1000,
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
        assert_eq!(cascade_magnitude_db(&[band], 1000.0, f64::NAN), 0.0);
    }

    #[test]
    fn errata_e12_prompt_tone_polarity_hid_vs_gaia() {
        let hid_mute = hid::encode_prompt_tone_write_stock_hid(true, 0).unwrap();
        assert_eq!(&hid_mute[..6], &[0x4B, 0x01, 0x2B, 0x02, 0x01, 0x00]);

        let gaia_mute = gaia::f14_set_prompt_tone(false, 0, 0).unwrap();
        assert_eq!(gaia_mute, vec![0x00, 0x1D, 0x1C, 0x02, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn rbj_headroom_calculator_prevents_clipping() {
        let flat = vec![PeqBand::flat(0, 1000)];
        assert!((recommended_pre_gain_db(&flat, 48_000.0) - 0.0).abs() < 1e-5);

        let boosted = vec![
            PeqBand {
                index: 0,
                freq_hz: 1000,
                q: 1.0,
                gain_db: 3.0,
                filter_type: FilterType::Peaking,
            },
            PeqBand {
                index: 1,
                freq_hz: 1000,
                q: 1.0,
                gain_db: 3.0,
                filter_type: FilterType::Peaking,
            },
        ];
        let headroom = recommended_pre_gain_db(&boosted, 48_000.0);
        assert!((-6.1..=-5.95).contains(&headroom), "got {headroom} dB");
        assert!(headroom <= 0.0);
    }

    #[test]
    fn v21_hid_0x3b_0x3c_0x3d_roundtrip_and_guards() {
        // 1. HID 0x3B VU_TELEMETRY (14 B 响应)
        let vu_req = hid::encode_vu_telemetry_v21_read().unwrap();
        assert_eq!(&vu_req[..4], &[0x4B, 0x80, 0x3B, 0x00]);
        let mut vu_rsp = [0_u8; HID_REPORT_LEN];
        vu_rsp[..4].copy_from_slice(&[0x4B, 0x80, 0x3B, 0x0E]);
        vu_rsp[4..6].copy_from_slice(&10_000_u16.to_le_bytes());
        vu_rsp[6..8].copy_from_slice(&12_000_u16.to_le_bytes());
        vu_rsp[8..10].copy_from_slice(&11_000_u16.to_le_bytes());
        vu_rsp[10] = 10; // 96 kHz
        vu_rsp[11] = 0; // clip
        vu_rsp[12] = 0x02; // bt_conn_state
        vu_rsp[13] = 1; // bt_link_count
        vu_rsp[14] = 5; // LDAC SEID 5
        vu_rsp[15..17].copy_from_slice(&60_u16.to_le_bytes()); // 60 ms
        vu_rsp[17] = 1; // game mode on
        let vu = hid::decode_vu_telemetry_v21_response(&vu_rsp).unwrap();
        assert_eq!(vu.left_peak, 10_000);
        assert_eq!(vu.right_peak, 12_000);
        assert_eq!(vu.sample_rate_hz, Some(96_000));
        assert_eq!(vu.bt_state, Some(0x02));
        assert_eq!(vu.bt_link_count, Some(1));
        assert_eq!(vu.bt_codec, Some(5));
        assert_eq!(vu.bt_latency_ms, Some(60));
        assert_eq!(vu.bt_game_mode, Some(true));

        // 2. HID 0x3C BT_CTRL (0x01..=0x04) 及一拖二 LDAC 互斥红线
        assert_eq!(
            &hid::encode_bt_game_mode_read().unwrap()[..5],
            &[0x4B, 0x80, 0x3C, 0x01, 0x01]
        );
        assert_eq!(
            &hid::encode_bt_game_mode_write(true).unwrap()[..6],
            &[0x4B, 0x01, 0x3C, 0x02, 0x01, 0x01]
        );
        let mut gm_rsp = [0_u8; HID_REPORT_LEN];
        gm_rsp[..8].copy_from_slice(&[0x4B, 0x80, 0x3C, 0x04, 0x01, 0x01, 60, 0]);
        assert_eq!(
            hid::decode_bt_game_mode_response(&gm_rsp).unwrap(),
            (true, 60)
        );

        assert_eq!(
            &hid::encode_bt_enter_pairing().unwrap()[..6],
            &[0x4B, 0x01, 0x3C, 0x02, 0x02, 0x01]
        );
        let pdl = hid::encode_bt_clear_pdl().unwrap();
        assert_eq!(&pdl[..6], &[0x4B, 0x01, 0x3C, 0x02, 0x03, 0x01]);
        assert_ne!(pdl[2], 0x05);

        assert!(matches!(
            hid::encode_bt_multipoint_labs_write(true, false),
            Err(ProtocolError::InvalidParameter {
                field: "force_disable_ldac",
                ..
            })
        ));
        assert_eq!(
            &hid::encode_bt_multipoint_labs_write(true, true).unwrap()[..7],
            &[0x4B, 0x01, 0x3C, 0x03, 0x04, 0x01, 0x01]
        );
        assert_eq!(
            &hid::encode_bt_multipoint_labs_write(false, false).unwrap()[..7],
            &[0x4B, 0x01, 0x3C, 0x03, 0x04, 0x00, 0x00]
        );

        // 3. HID 0x3D ACOUSTIC_CAL (0x01 0.05 dB 平衡仅衰减 + 0x02 单声道下混)
        assert!(matches!(
            hid::encode_lr_balance_write(0.5, 0.0, true),
            Err(ProtocolError::InvalidParameter {
                field: "left_attenuation_db",
                ..
            })
        ));
        assert!(matches!(
            hid::encode_lr_balance_write(0.0, -24.5, true),
            Err(ProtocolError::InvalidParameter {
                field: "right_attenuation_db",
                ..
            })
        ));
        let bal_w = hid::encode_lr_balance_write(-1.25, -24.0, true).unwrap();
        assert_eq!(
            &bal_w[..10],
            &[0x4B, 0x01, 0x3D, 0x06, 0x01, 25, 0, 0xE0, 0x01, 0x01]
        );
        let mut bal_r = [0_u8; HID_REPORT_LEN];
        bal_r[..9].copy_from_slice(&[0x4B, 0x80, 0x3D, 0x05, 0x01, 25, 0, 0xE0, 0x01]);
        let (l_db, r_db) = hid::decode_lr_balance_response(&bal_r).unwrap();
        assert!((l_db - (-1.25)).abs() < 1e-4);
        assert!((r_db - (-24.0)).abs() < 1e-4);

        assert_eq!(
            &hid::encode_mono_downmix_write(true).unwrap()[..6],
            &[0x4B, 0x01, 0x3D, 0x02, 0x02, 0x01]
        );
        let mut mono_r = [0_u8; HID_REPORT_LEN];
        mono_r[..6].copy_from_slice(&[0x4B, 0x80, 0x3D, 0x02, 0x02, 0x01]);
        assert!(hid::decode_mono_downmix_response(&mono_r).unwrap());
    }

    #[test]
    fn v21_gaia_f31_0x0a_to_0x0f_roundtrip_and_guards() {
        let mut vu_payload = [0_u8; 14];
        vu_payload[0..2].copy_from_slice(&10_000_u16.to_le_bytes());
        vu_payload[2..4].copy_from_slice(&12_000_u16.to_le_bytes());
        vu_payload[4..6].copy_from_slice(&11_000_u16.to_le_bytes());
        vu_payload[6] = 10; // 96 kHz
        vu_payload[7] = 0; // clip
        vu_payload[8] = 0x02; // bt_conn_state
        vu_payload[9] = 1; // bt_link_count
        vu_payload[10] = 5; // LDAC SEID 5
        vu_payload[11..13].copy_from_slice(&60_u16.to_le_bytes()); // 60 ms
        vu_payload[13] = 1; // game mode on

        // GAIA F31 op 0x0A..0x0F (全部入站 RX <= 20 B)
        assert!(gaia::f31_get_vu_telemetry().len() <= BLE_GAIA_MAX_RX_LEN);
        let mut f31_vu_rsp = vec![0x00, 0x1D, 0x3F, 0x0A];
        f31_vu_rsp.extend_from_slice(&vu_payload);
        assert_eq!(f31_vu_rsp.len(), 18);
        let decoded_vu = gaia::decode_f31_vu_telemetry_response(&f31_vu_rsp).unwrap();
        assert_eq!(decoded_vu.bt_codec, Some(5));
        assert_eq!(decoded_vu.bt_latency_ms, Some(60));
        assert_eq!(decoded_vu.bt_game_mode, Some(true));
        assert_eq!(decoded_vu.bt_link_count, Some(1));

        let f31_gm = gaia::f31_set_bt_game_mode(true).unwrap();
        assert!(f31_gm.len() <= BLE_GAIA_MAX_RX_LEN);
        assert_eq!(
            gaia::decode_f31_bt_game_mode_response(&[0x00, 0x1D, 0x3F, 0x0B, 1, 80, 0]).unwrap(),
            (true, 80)
        );
        assert!(gaia::f31_bt_enter_pairing().unwrap().len() <= BLE_GAIA_MAX_RX_LEN);
        assert!(gaia::f31_bt_clear_pdl().unwrap().len() <= BLE_GAIA_MAX_RX_LEN);
        assert!(matches!(
            gaia::f31_set_bt_multipoint_labs(true, false),
            Err(ProtocolError::InvalidParameter {
                field: "force_disable_ldac",
                ..
            })
        ));
        assert!(gaia::f31_set_bt_multipoint_labs(true, true).unwrap().len() <= BLE_GAIA_MAX_RX_LEN);
        assert_eq!(
            gaia::decode_f31_bt_multipoint_labs_response(&[0x00, 0x1D, 0x3F, 0x0E, 1, 1]).unwrap(),
            (true, true)
        );
        assert!(matches!(
            gaia::f31_set_lr_balance(0.1, 0.0, true),
            Err(ProtocolError::InvalidParameter { .. })
        ));
        let f31_bal = gaia::f31_set_lr_balance(-0.5, -1.0, true).unwrap();
        assert!(f31_bal.len() <= BLE_GAIA_MAX_RX_LEN);
        assert_eq!(
            gaia::decode_f31_lr_balance_response(&[0x00, 0x1D, 0x3F, 0x0F, 0x01, 10, 0, 20, 0])
                .unwrap(),
            (-0.5, -1.0)
        );
        assert!(gaia::f31_set_mono_downmix(true).unwrap().len() <= BLE_GAIA_MAX_RX_LEN);
        assert!(
            gaia::decode_f31_mono_downmix_response(&[0x00, 0x1D, 0x3F, 0x0F, 0x02, 1]).unwrap()
        );
    }

    #[test]
    fn autoeq_solver_reduces_room_mode_rms_and_never_outputs_positive_pre_gain() {
        // 构造带 80 Hz +7 dB 驻波峰与 250 Hz -5 dB 谷值的模拟实测频响。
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
                let spl = 75.0 + cascade_magnitude_db(&room_bands, freq, 48_000.0);
                FrPoint {
                    freq_hz: freq,
                    spl_db: spl,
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
            assert!(
                sol.rms_error_after_db < sol.rms_error_before_db,
                "profile={profile:?} before={} after={}",
                sol.rms_error_before_db,
                sol.rms_error_after_db
            );
            assert!(sol.recommended_pre_gain_db <= 0.0);
            assert!(sol.recommended_pre_gain_db >= -128.0);
            for band in &sol.bands {
                assert!(hid::validate_peq_band(band).is_ok());
            }
        }

        // 超过 8 段必须显式报错。
        let bad_opts = AutoEqOptions {
            band_count: 9,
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

    #[test]
    fn equaliser_apo_and_rew_bidirectional_roundtrip_safe_clamp_and_overflow_reject() {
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
        assert_eq!(doc.bands[0].filter_type, FilterType::Peaking);
        assert_eq!(doc.bands[1].filter_type, FilterType::LowShelf);
        assert_eq!(doc.bands[2].filter_type, FilterType::HighShelf);
        assert_eq!(doc.bands[3].filter_type, FilterType::LowPass);
        assert_eq!(doc.bands[4].filter_type, FilterType::HighPass);
        assert_eq!(doc.bands[5].filter_type, FilterType::Peaking);

        // 往返格式化与二次解析保持一致。
        let formatted = format_apo_text(&doc);
        let reparsed = parse_apo_text(&formatted).unwrap();
        assert_eq!(reparsed.preamp_db, doc.preamp_db);
        assert_eq!(reparsed.bands.len(), doc.bands.len());
        for (a, b) in doc.bands.iter().zip(&reparsed.bands) {
            assert_eq!(a.freq_hz, b.freq_hz);
            assert_eq!(a.filter_type, b.filter_type);
            assert!((a.gain_db - b.gain_db).abs() < 0.02);
            assert!((a.q - b.q).abs() < 0.002);
        }

        // 正值 Preamp 转安全 MM3A PEQ 时必须钳位 <= 0 dB 并计算防削波余量（1 kHz +1.25 dB 净峰值）。
        let (mm3a_bands, safe_pre_gain) = doc.to_safe_mm3a_peq().unwrap();
        assert_eq!(mm3a_bands.len(), 8);
        assert!(safe_pre_gain <= 0.0);
        assert!(safe_pre_gain <= -1.2, "got {safe_pre_gain}");
        assert_eq!(mm3a_bands[6].filter_type, FilterType::Off);
        assert_eq!(mm3a_bands[7].filter_type, FilterType::Off);

        // 更保守的负值 Preamp（如 -6.0 dB）必须被保留。
        let conservative = ApoPeqDocument {
            preamp_db: Some(-6.0),
            bands: doc.bands.clone(),
        };
        let (_, conservative_pg) = conservative.to_safe_mm3a_peq().unwrap();
        assert!((conservative_pg - (-6.0)).abs() < 1e-4);

        // 9 个启用段必须报错，绝不静默截断。
        let mut nine_bands = String::new();
        for i in 1..=9 {
            let freq = 100 * i;
            let _ = writeln!(
                nine_bands,
                "Filter {i}: ON PK Fc {freq} Hz Gain 1.0 dB Q 1.0"
            );
        }
        assert!(matches!(
            parse_apo_text(&nine_bands),
            Err(ProtocolError::InvalidParameter {
                field: "apo.bands",
                ..
            })
        ));
    }
}
