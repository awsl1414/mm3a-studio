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

pub use apo::{
    ApoPeqDocument, export_apo_peq, format_apo_text, parse_apo_peq_all_enabled,
    parse_apo_peq_with_limit, parse_apo_text,
};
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
    STOCK_PEQ_EXT_DEFAULT_FREQS_HZ, V2_EXT_FLAG_BT_GAME_MODE, V2_EXT_FLAG_MULTIPOINT_LABS,
    V2_EXT_FLAG_VALID_MASK, V2_FLAG_AUTO_SLEEP, V2_FLAG_BOOT_SOURCE_OVERRIDE,
    V2_FLAG_LED_CUSTOM_RGB, V2_FLAG_LED_MODE_MASK, V2_FLAG_LED_VU_RHYTHM, V2_FLAG_LR_REVERSE,
    V2_FLAG_PROMPT_TONE_MUTED, V2_FLAG_USB_KEEPALIVE, V2_FLAG_VALID_MASK, V2_NVRAM_CRC_OFFSET,
    V2_NVRAM_EXT_CRC_OFFSET, V2_NVRAM_PEQ_EXT_CRC_OFFSET, V2NvramConfig, V2NvramExtConfig,
    V2PeqExtNvram, crc8_smbus, validate_v2_flags,
};
pub use pregain::{
    canonical_pre_gain_readback_q88, clamp_pre_gain_db, encode_pre_gain_q88_clamped,
    encode_pre_gain_q88_strict, encode_pre_gain_sixtieth_strict, pre_gain_readback_matches,
    q88_to_db, q88_to_sixtieth_db, sixtieth_db_to_db, sixtieth_db_to_q88, validate_pre_gain_q88,
};
pub use types::{
    BootConfig, DangerousActionConfirm, DebugAgentStatus, DebugCommand, DebugRingEvent,
    DebugRingLog, DeviceCapabilities, DeviceSnapshot, EqPreset, FILTER_TYPE_TO_INTERNAL_LUT,
    FilterType, FirmwareTrack, InputSource, LedConfig, LedMode, MuteAction, PeqBand,
    PersistenceMode, SleepConfig, StereoVuTelemetry, SwitchFeature, SwitchPersistencePolicy,
    VolumeCommand, sample_rate_from_sys52, switch_persistence_policy,
    switch_persistence_policy_for_track,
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
        assert_eq!(pdu[12], 0x00); // Peaking -> 0x00 (XCOD+0x97AFC)
        assert_eq!(i16::from_be_bytes([pdu[13], pdu[14]]), 210); // +3.5 * 60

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
            notif.push(FilterType::Peaking.to_internal_byte());
            notif.extend_from_slice(&0_i16.to_be_bytes());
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
        let boot_w = hid::encode_boot_config_write_with_persistence(
            Some(InputSource::Optical),
            0x30,
            0x30,
            PersistenceMode::Persistent,
        )
        .unwrap();
        assert_eq!(
            &boot_w[..8],
            &[0x4B, 0x01, 0x29, 0x04, 0x03, 0x30, 0x30, 0x01]
        );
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
        assert!(matches!(
            gaia::decode_f23_set_input_source_response(&[0x00, 0x1D, 0x2F, 0x82, 0x07]),
            Err(ProtocolError::GaiaOperationInProgress {
                feature: 0x2E,
                op: 0x02
            })
        ));
        assert!(matches!(
            gaia::decode_f23_set_input_source_response(&[0x00, 0x1D, 0x2F, 0x82, 0x05]),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x2E,
                op: 0x02,
                code: 0x05
            })
        ));
        // F23 GET 必须携带 1 字节合法输入源载荷，拒绝空载荷或 SET 操作码。
        assert_eq!(
            gaia::decode_f23_input_source_response(&[0x00, 0x1D, 0x2F, 0x01, 0x03]).unwrap(),
            InputSource::Optical
        );
        assert!(matches!(
            gaia::decode_f23_input_source_response(&[0x00, 0x1D, 0x2F, 0x01]),
            Err(ProtocolError::InvalidGaiaPdu { .. })
        ));
        assert!(matches!(
            gaia::decode_f23_input_source_response(&[0x00, 0x1D, 0x2F, 0x02, 0x03]),
            Err(ProtocolError::InvalidGaiaPdu { .. })
        ));
        // F23 SET 接受实机 4 字节空载荷 ACK 与可选 1 字节回显，仍严格拒绝非法源值与多字节畸形载荷。
        assert_eq!(
            gaia::decode_f23_set_input_source_response(&[0x00, 0x1D, 0x2F, 0x02]).unwrap(),
            None
        );
        assert_eq!(
            gaia::decode_f23_set_input_source_response(&[0x00, 0x1D, 0x2F, 0x02, 0x02]).unwrap(),
            Some(InputSource::Aux)
        );
        assert!(matches!(
            gaia::decode_f23_set_input_source_response(&[0x00, 0x1D, 0x2F, 0x02, 0x05]),
            Err(ProtocolError::InvalidEnumValue {
                kind: "InputSource",
                value: 0x05
            })
        ));
        assert!(matches!(
            gaia::decode_f23_set_input_source_response(&[0x00, 0x1D, 0x2F, 0x02, 0x02, 0x00]),
            Err(ProtocolError::InvalidGaiaPdu { .. })
        ));
        assert!(matches!(
            gaia::decode_f23_set_input_source_response(&[0x00, 0x1D, 0x2F, 0x01, 0x02]),
            Err(ProtocolError::InvalidGaiaPdu { .. })
        ));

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
    #[allow(clippy::too_many_lines)]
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
        // 冻结固件线协议 [0x04, multipoint_en, ldac_en]：ldac_en=0 -> ldac_forced_off=true；ldac_en=1 -> ldac_forced_off=false。
        let mut mp_on_ldac_off = [0_u8; HID_REPORT_LEN];
        mp_on_ldac_off[..7].copy_from_slice(&[0x4B, 0x80, 0x3C, 0x03, 0x04, 0x01, 0x00]);
        assert_eq!(
            hid::decode_bt_multipoint_labs_response(&mp_on_ldac_off).unwrap(),
            (true, true)
        );
        let mut mp_off_ldac_on = [0_u8; HID_REPORT_LEN];
        mp_off_ldac_on[..7].copy_from_slice(&[0x4B, 0x80, 0x3C, 0x03, 0x04, 0x00, 0x01]);
        assert_eq!(
            hid::decode_bt_multipoint_labs_response(&mp_off_ldac_on).unwrap(),
            (false, false)
        );
        assert_eq!(PeqBand::off(5).filter_type, FilterType::Off);
        assert_eq!(PeqBand::off(5).index, 5);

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

        // 0 段或超过 18 段必须显式报错。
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
        // 18 段求解必须合法并通过参数校验。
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
    fn autoeq_solver_respects_min_max_freq_bounds_and_rejects_invalid_range() {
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
                let spl = 75.0 + cascade_magnitude_db(&room_bands, freq, 48_000.0);
                FrPoint {
                    freq_hz: freq,
                    spl_db: spl,
                }
            })
            .collect();

        // 限频段求解（20..500 Hz 仅修正房间低频模态，保持高音区基本不动）。
        let low_band_opts = AutoEqOptions {
            min_freq_hz: Some(20.0),
            max_freq_hz: Some(500.0),
            ..AutoEqOptions::default()
        };
        let bounded = solve_autoeq(&measured, TargetCurveProfile::Monitor, &low_band_opts).unwrap();
        assert_ne!(bounded.bands.len(), 0);
        assert!(bounded.bands.len() <= 8);
        assert!(bounded.rms_error_after_db < bounded.rms_error_before_db);
        assert!(bounded.recommended_pre_gain_db <= 0.0);
        for band in &bounded.bands {
            assert!(
                (20..=500).contains(&band.freq_hz),
                "限频段求解结果越界: {} Hz",
                band.freq_hz
            );
            assert!(hid::validate_peq_band(band).is_ok());
        }
        let high_delta_db = cascade_magnitude_db(&bounded.bands, 6_000.0, 48_000.0);
        assert!(
            high_delta_db.abs() < 0.6,
            "20..500 Hz 求解不应改动 6 kHz 直达声: {high_delta_db:.2} dB"
        );

        let inverted_opts = AutoEqOptions {
            min_freq_hz: Some(600.0),
            max_freq_hz: Some(300.0),
            ..AutoEqOptions::default()
        };
        assert!(matches!(
            solve_autoeq(&measured, TargetCurveProfile::Monitor, &inverted_opts),
            Err(ProtocolError::InvalidParameter {
                field: "options.max_freq_hz",
                ..
            })
        ));

        let out_of_range_opts = AutoEqOptions {
            min_freq_hz: Some(10.0),
            max_freq_hz: Some(500.0),
            ..AutoEqOptions::default()
        };
        assert!(matches!(
            solve_autoeq(&measured, TargetCurveProfile::Monitor, &out_of_range_opts),
            Err(ProtocolError::InvalidParameter {
                field: "options.min_freq_hz",
                ..
            })
        ));

        let nan_opts = AutoEqOptions {
            min_freq_hz: Some(f64::NAN),
            ..AutoEqOptions::default()
        };
        assert!(matches!(
            solve_autoeq(&measured, TargetCurveProfile::Monitor, &nan_opts),
            Err(ProtocolError::NonFiniteValue {
                field: "options.min_freq_hz",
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

    #[test]
    #[allow(clippy::too_many_lines)]
    fn persistence_policy_table_and_volume_command_boundary_validation() {
        // 1. 策略表默认、能力轨道感知与冲突校验
        assert_eq!(
            switch_persistence_policy(SwitchFeature::MasterVolume),
            SwitchPersistencePolicy::DualMode {
                default_mode: PersistenceMode::Temporary
            }
        );
        assert_eq!(
            switch_persistence_policy(SwitchFeature::LrReverse),
            SwitchPersistencePolicy::DualMode {
                default_mode: PersistenceMode::Persistent
            }
        );
        assert_eq!(
            switch_persistence_policy_for_track(SwitchFeature::LrReverse, FirmwareTrack::V2Lite),
            SwitchPersistencePolicy::PersistentOnly
        );
        assert_eq!(
            switch_persistence_policy_for_track(SwitchFeature::LrReverse, FirmwareTrack::Stock125),
            SwitchPersistencePolicy::PersistentOnly
        );
        assert_eq!(
            switch_persistence_policy_for_track(SwitchFeature::LrReverse, FirmwareTrack::V2Full),
            SwitchPersistencePolicy::DualMode {
                default_mode: PersistenceMode::Persistent
            }
        );
        assert_eq!(
            switch_persistence_policy_for_track(
                SwitchFeature::PromptToneMuted,
                FirmwareTrack::V2Full
            ),
            SwitchPersistencePolicy::DualMode {
                default_mode: PersistenceMode::Persistent
            }
        );
        assert_eq!(
            switch_persistence_policy_for_track(
                SwitchFeature::PromptToneMuted,
                FirmwareTrack::V2Lite
            ),
            SwitchPersistencePolicy::PersistentOnly
        );
        assert_eq!(
            switch_persistence_policy(SwitchFeature::MonoDownmix),
            SwitchPersistencePolicy::TemporaryOnly
        );
        assert_eq!(
            switch_persistence_policy(SwitchFeature::Ldac),
            SwitchPersistencePolicy::PersistentOnly
        );
        assert_eq!(
            switch_persistence_policy(SwitchFeature::MasterVolume)
                .resolve(None)
                .unwrap(),
            PersistenceMode::Temporary
        );
        assert_eq!(
            switch_persistence_policy(SwitchFeature::MasterVolume)
                .resolve(Some(PersistenceMode::Persistent))
                .unwrap(),
            PersistenceMode::Persistent
        );
        assert!(
            switch_persistence_policy(SwitchFeature::MonoDownmix)
                .resolve(Some(PersistenceMode::Persistent))
                .is_err()
        );
        assert!(
            switch_persistence_policy(SwitchFeature::Ldac)
                .resolve(Some(PersistenceMode::Temporary))
                .is_err()
        );

        // 2. VolumeCommand 边界：delta = ±16 合法，±17 拒绝；level = 0/16 合法，17 拒绝
        for delta in [-16_i8, -1, 0, 1, 16] {
            let cmd = VolumeCommand::RelativeStep {
                delta,
                unmute_on_up: true,
            };
            let hid_frame = hid::encode_master_vol_command(cmd).unwrap();
            assert_eq!(&hid_frame[..4], &[0x4B, 0x01, 0x24, 0x03]);
            assert_eq!(hid_frame[4], 0xFE);
            assert_eq!(hid_frame[5], delta.to_ne_bytes()[0]);
            assert_eq!(hid_frame[6], 1);
            assert_eq!(
                hid::decode_volume_command_payload(&hid_frame[4..7]).unwrap(),
                cmd
            );

            let f31 = gaia::f31_set_master_vol_command(cmd).unwrap();
            assert!(f31.len() <= BLE_GAIA_MAX_RX_LEN);
            assert_eq!(&f31[..4], &[0x00, 0x1D, 0x3E, 0x04]);
            assert_eq!(hid::decode_volume_command_payload(&f31[4..]).unwrap(), cmd);
        }
        for bad_delta in [-17_i8, 17, i8::MIN, i8::MAX] {
            assert!(matches!(
                hid::encode_master_vol_command(VolumeCommand::RelativeStep {
                    delta: bad_delta,
                    unmute_on_up: true
                }),
                Err(ProtocolError::InvalidParameter { field: "delta", .. })
            ));
            assert!(matches!(
                gaia::f31_set_master_vol_command(VolumeCommand::RelativeStep {
                    delta: bad_delta,
                    unmute_on_up: false
                }),
                Err(ProtocolError::InvalidParameter { field: "delta", .. })
            ));
        }

        // Absolute + persist=0/1 与 level=17 越界拒绝
        for persistence in [PersistenceMode::Temporary, PersistenceMode::Persistent] {
            let cmd = VolumeCommand::Absolute {
                level: 16,
                mute: MuteAction::Toggle,
                persistence,
            };
            let f = hid::encode_master_vol_command(cmd).unwrap();
            assert_eq!(
                &f[..7],
                &[0x4B, 0x01, 0x24, 0x03, 16, 2, persistence.as_u8()]
            );
            assert_eq!(hid::decode_volume_command_payload(&f[4..7]).unwrap(), cmd);
        }
        assert!(matches!(
            hid::encode_master_vol_command(VolumeCommand::Absolute {
                level: 17,
                mute: MuteAction::Unchanged,
                persistence: PersistenceMode::Temporary,
            }),
            Err(ProtocolError::InvalidParameter {
                field: "volume",
                ..
            })
        ));

        // MuteOnly(0xFF) 仅允许 Unmute(0)/Mute(1)/Toggle(2)，严格拒绝 Unchanged(0xFF)
        let mute_toggle = VolumeCommand::MuteOnly(MuteAction::Toggle);
        let mf = hid::encode_master_vol_command(mute_toggle).unwrap();
        assert_eq!(&mf[..6], &[0x4B, 0x01, 0x24, 0x02, 0xFF, 0x02]);
        assert_eq!(
            hid::decode_volume_command_payload(&mf[4..6]).unwrap(),
            mute_toggle
        );
        assert!(matches!(
            VolumeCommand::MuteOnly(MuteAction::Unchanged).validate(),
            Err(ProtocolError::InvalidParameter { field: "mute", .. })
        ));
        assert!(matches!(
            hid::encode_master_vol_command(VolumeCommand::MuteOnly(MuteAction::Unchanged)),
            Err(ProtocolError::InvalidParameter { field: "mute", .. })
        ));
        assert!(matches!(
            gaia::f31_set_master_vol_command(VolumeCommand::MuteOnly(MuteAction::Unchanged)),
            Err(ProtocolError::InvalidParameter { field: "mute", .. })
        ));
        assert!(matches!(
            hid::decode_volume_command_payload(&[0xFF, 0xFF]),
            Err(ProtocolError::InvalidParameter { field: "mute", .. })
        ));
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn dual_mode_switch_encoders_and_v2_nvram_ext_config_roundtrip_and_tamper_rejection() {
        // 1. 全部双模式开关 persist=0/1 线字节对齐
        for mode in [PersistenceMode::Temporary, PersistenceMode::Persistent] {
            let p = mode.as_u8();
            assert_eq!(
                &hid::encode_lr_reverse_write_with_persistence(true, mode).unwrap()[..6],
                &[0x4B, 0x01, 0x30, 0x02, 0x01, p]
            );
            assert_eq!(
                &hid::encode_auto_sleep_write_with_persistence(true, mode).unwrap()[..6],
                &[0x4B, 0x01, 0x39, 0x02, 0x01, p]
            );
            assert_eq!(
                &hid::encode_sleep_timeout_write_with_persistence(600, mode).unwrap()[..7],
                &[0x4B, 0x01, 0x2A, 0x03, 0x58, 0x02, p]
            );
            assert_eq!(
                gaia::f31_set_auto_sleep_with_persistence(true, 600, mode).unwrap(),
                vec![0x00, 0x1D, 0x3E, 0x02, 0x01, 0x58, 0x02, p]
            );
            assert_eq!(
                &hid::encode_boot_config_write_with_persistence(
                    Some(InputSource::Usb),
                    0x30,
                    0x10,
                    mode
                )
                .unwrap()[..8],
                &[0x4B, 0x01, 0x29, 0x04, 0x01, 0x30, 0x10, p]
            );
            assert_eq!(
                gaia::f31_set_boot_config_with_persistence(
                    Some(InputSource::Usb),
                    0x30,
                    0x10,
                    mode
                )
                .unwrap(),
                vec![0x00, 0x1D, 0x3E, 0x09, 0x01, 0x30, 0x10, p]
            );
            assert_eq!(
                &hid::encode_bt_game_mode_write_with_persistence(true, mode).unwrap()[..7],
                &[0x4B, 0x01, 0x3C, 0x03, 0x01, 0x01, p]
            );
            assert_eq!(
                gaia::f31_set_bt_game_mode_with_persistence(true, mode).unwrap(),
                vec![0x00, 0x1D, 0x3E, 0x0B, 0x01, p]
            );
            assert_eq!(
                &hid::encode_bt_multipoint_labs_write_with_persistence(true, true, mode).unwrap()
                    [..8],
                &[0x4B, 0x01, 0x3C, 0x04, 0x04, 0x01, 0x01, p]
            );
            assert_eq!(
                gaia::f31_set_bt_multipoint_labs_with_persistence(true, true, mode).unwrap(),
                vec![0x00, 0x1D, 0x3E, 0x0E, 0x01, 0x01, p]
            );
            assert_eq!(
                &hid::encode_lr_balance_write_with_persistence(-0.5, -1.0, mode).unwrap()[..10],
                &[0x4B, 0x01, 0x3D, 0x06, 0x01, 10, 0, 20, 0, p]
            );
            assert_eq!(
                gaia::f31_set_lr_balance_with_persistence(-0.5, -1.0, mode).unwrap(),
                vec![0x00, 0x1D, 0x3E, 0x0F, 0x01, 10, 0, 20, 0, p]
            );
        }

        // 2. V2NvramExtConfig (0xD0..0xDF, magic=0x4532, schema_ver=1, CRC-8/SMBUS)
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
        assert_eq!(encoded[2], 1);
        assert_eq!(encoded[3], 0x03); // bit0=multipoint, bit1=bt_game
        assert_eq!(&encoded[4..6], &25_u16.to_le_bytes());
        assert_eq!(&encoded[6..8], &480_u16.to_le_bytes());
        assert_eq!(&encoded[8..15], &[0_u8; 7]);
        let decoded = V2NvramExtConfig::decode(&encoded).unwrap();
        assert_eq!(decoded, ext);
        assert!(decoded.multipoint_labs());
        assert!(decoded.bt_game_mode());
        assert!((decoded.left_attenuation_db() - (-1.25)).abs() < 1e-4);
        assert!((decoded.right_attenuation_db() - (-24.0)).abs() < 1e-4);

        // 损坏拒收：CRC 翻转、未定义高位 bit2..7、非零保留字节、错误魔数、错误长度、错误版本、越界步数
        let mut bad_crc = encoded;
        bad_crc[4] ^= 0x01;
        assert!(matches!(
            V2NvramExtConfig::decode(&bad_crc),
            Err(ProtocolError::InvalidChecksum { .. })
        ));
        let bad_flags_encode = V2NvramExtConfig {
            ext_flags: 0x04,
            ..ext
        };
        assert!(matches!(
            bad_flags_encode.encode(),
            Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.ext_flags",
                ..
            })
        ));
        let mut bad_flags_raw = encoded;
        bad_flags_raw[3] = 0x08;
        bad_flags_raw[15] = crc8_smbus(&bad_flags_raw[..15]);
        assert!(matches!(
            V2NvramExtConfig::decode(&bad_flags_raw),
            Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.ext_flags",
                ..
            })
        ));
        let bad_reserved = V2NvramExtConfig {
            reserved: [0x0C, 0, 0, 0, 0, 0, 0],
            ..ext
        };
        assert!(matches!(
            bad_reserved.encode(),
            Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.reserved",
                ..
            })
        ));
        let mut bad_magic = encoded;
        bad_magic[0] = 0x00;
        assert!(matches!(
            V2NvramExtConfig::decode(&bad_magic),
            Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext.magic",
                ..
            })
        ));
        assert!(matches!(
            V2NvramExtConfig::decode(&encoded[..15]),
            Err(ProtocolError::InvalidParameter {
                field: "v2_cfg_ext",
                ..
            })
        ));
        let bad_steps = V2NvramExtConfig {
            left_trim_steps: 481,
            ..ext
        };
        assert!(bad_steps.encode().is_err());
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn gaia_f31_ack_and_error_bit_strict_decoding() {
        // 合法 F31 op 0x0C/0x0D ACK 校验
        assert!(
            gaia::decode_f31_ack_response(
                &[0x00, 0x1D, 0x3F, 0x0C, 0x01],
                gaia_ops::F31_BT_ENTER_PAIRING
            )
            .is_ok()
        );
        assert!(
            gaia::decode_f31_ack_response(
                &[0x00, 0x1D, 0x3F, 0x0D, 0x01],
                gaia_ops::F31_BT_CLEAR_PDL
            )
            .is_ok()
        );
        // op & 0x80 设备错误位必须映射为强类型 GaiaDeviceError
        assert!(matches!(
            gaia::decode_f31_ack_response(
                &[0x00, 0x1D, 0x3F, 0x8C, 0x05],
                gaia_ops::F31_BT_ENTER_PAIRING
            ),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x0C,
                code: 0x05
            })
        ));
        assert!(matches!(
            gaia::decode_f31_ack_response(
                &[0x00, 0x1D, 0x3F, 0x8D, 0x01],
                gaia_ops::F31_BT_CLEAR_PDL
            ),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x0D,
                code: 0x01
            })
        ));
        // 全部 decode_f31_* 均识别 op & 0x80
        assert!(matches!(
            gaia::decode_f31_auto_sleep_response(&[0x00, 0x1D, 0x3F, 0x82, 0x05]),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x02,
                code: 0x05
            })
        ));
        assert!(matches!(
            gaia::decode_f31_master_vol_response(&[0x00, 0x1D, 0x3F, 0x84, 0x05]),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x04,
                code: 0x05
            })
        ));
        assert!(matches!(
            gaia::decode_f31_led_ctrl_response(&[0x00, 0x1D, 0x3F, 0x86, 0x05]),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x06,
                code: 0x05
            })
        ));
        assert!(matches!(
            gaia::decode_f31_compact_snapshot_response(&[0x00, 0x1D, 0x3F, 0x87, 0x01], "1.2.5"),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x07,
                code: 0x01
            })
        ));
        assert!(matches!(
            gaia::decode_f31_boot_config_response(&[0x00, 0x1D, 0x3F, 0x89, 0x05]),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x09,
                code: 0x05
            })
        ));
        assert!(matches!(
            gaia::decode_f31_vu_telemetry_response(&[0x00, 0x1D, 0x3F, 0x8A, 0x01]),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x0A,
                code: 0x01
            })
        ));
        assert!(matches!(
            gaia::decode_f31_bt_game_mode_response(&[0x00, 0x1D, 0x3F, 0x8B, 0x05]),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x0B,
                code: 0x05
            })
        ));
        assert!(matches!(
            gaia::decode_f31_bt_multipoint_labs_response(&[0x00, 0x1D, 0x3F, 0x8E, 0x05]),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x0E,
                code: 0x05
            })
        ));
        assert!(matches!(
            gaia::decode_f31_lr_balance_response(&[0x00, 0x1D, 0x3F, 0x8F, 0x05]),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x0F,
                code: 0x05
            })
        ));
        assert!(matches!(
            gaia::decode_f31_mono_downmix_response(&[0x00, 0x1D, 0x3F, 0x8F, 0x05]),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op: 0x0F,
                code: 0x05
            })
        ));
        assert!(
            gaia::decode_f5_set_eq_preset_ack_response(&[0x00, 0x1D, 0x0B, 0x03, 0x01]).is_ok()
        );
        assert!(matches!(
            gaia::decode_f5_set_eq_preset_ack_response(&[0x00, 0x1D, 0x0B, 0x83, 0x05]),
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x0A,
                op: 0x03,
                code: 0x05
            })
        ));
    }

    #[test]
    fn hid_0x3e_debug_agent_codecs_and_whitelist_guards() {
        assert_eq!(HidCommand::DebugAgent.as_u8(), 0x3E);
        assert_eq!(
            &hid::encode_debug_agent_arm_read().unwrap()[..5],
            &[0x4B, 0x80, 0x3E, 0x01, 0x00]
        );
        assert_eq!(
            &hid::encode_debug_agent_arm_write(true).unwrap()[..6],
            &[0x4B, 0x01, 0x3E, 0x02, 0x00, 0x01]
        );
        let mut arm_rsp = [0_u8; HID_REPORT_LEN];
        arm_rsp[..7].copy_from_slice(&[0x4B, 0x80, 0x3E, 0x03, 0x00, 0x01, 0x03]);
        let st = hid::decode_debug_agent_arm_response(&arm_rsp).unwrap();
        assert!(st.armed);
        assert_eq!(st.ring_head, 3);

        assert_eq!(
            &hid::encode_debug_agent_ring_log_push(0xA5).unwrap()[..6],
            &[0x4B, 0x01, 0x3E, 0x02, 0x01, 0xA5]
        );
        let mut ring_rsp = [0_u8; HID_REPORT_LEN];
        ring_rsp[..11].copy_from_slice(&[0x4B, 0x80, 0x3E, 0x07, 0x01, 0x01, 0xA5, 0, 0, 0, 0]);
        let ring = hid::decode_debug_agent_ring_log_response(&ring_rsp).unwrap();
        assert_eq!(ring.head, 1);
        assert_eq!(ring.entries, [0xA5, 0, 0, 0, 0]);

        // RAM peek 白名单与边界长度 1..=16 校验
        let peek_req = hid::encode_debug_agent_ram_peek(0x0002_BBE0, 16).unwrap();
        assert_eq!(
            &peek_req[..10],
            &[0x4B, 0x80, 0x3E, 0x06, 0x02, 0xE0, 0xBB, 0x02, 0x00, 16]
        );
        assert!(hid::encode_debug_agent_ram_peek(0x0002_BBE0, 0).is_err());
        assert!(hid::encode_debug_agent_ram_peek(0x0002_BBE0, 17).is_err());
        // MMIO 与越出窗口边界必须拒绝
        assert!(hid::encode_debug_agent_ram_peek(0x0000_0068, 4).is_err());
        assert!(hid::encode_debug_agent_ram_peek(0x0002_BBFC, 8).is_err());

        let mut peek_rsp = [0_u8; HID_REPORT_LEN];
        peek_rsp[..10]
            .copy_from_slice(&[0x4B, 0x80, 0x3E, 0x06, 0x02, 0x04, 0x56, 0x32, 0x01, 0x00]);
        assert_eq!(
            hid::decode_debug_agent_ram_peek_response(&peek_rsp, 4).unwrap(),
            vec![0x56, 0x32, 0x01, 0x00]
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn led_mode_vu_rhythm_nvram_mutex_and_codecs() {
        assert_eq!(V2_FLAG_LED_VU_RHYTHM, 0x40);
        assert_eq!(V2_FLAG_LED_MODE_MASK, 0x44);
        assert_eq!(V2_FLAG_VALID_MASK, 0x7F);

        assert_eq!(LedMode::try_from(0).unwrap(), LedMode::Stock);
        assert_eq!(LedMode::try_from(1).unwrap(), LedMode::CustomRgb);
        assert_eq!(LedMode::try_from(2).unwrap(), LedMode::VuRhythm);
        assert!(LedMode::try_from(3).is_err());
        assert!(LedMode::try_from(0xFF).is_err());

        assert_eq!(LedMode::from_v2_flags(0x00).unwrap(), LedMode::Stock);
        assert_eq!(LedMode::from_v2_flags(0x04).unwrap(), LedMode::CustomRgb);
        assert_eq!(LedMode::from_v2_flags(0x40).unwrap(), LedMode::VuRhythm);
        assert!(LedMode::from_v2_flags(0x44).is_err());
        assert!(LedMode::from_v2_flags(0x7F).is_err());

        // NVRAM v2_cfg_t 编解码允许 bit6=0x40，拒绝 bit7=0x80 与互斥 0x44
        let vu_nv = V2NvramConfig {
            flags: V2_FLAG_LED_VU_RHYTHM | V2_FLAG_PROMPT_TONE_MUTED,
            led_brightness: 180,
            custom_rgb: [0x11, 0x22, 0x33],
            ..V2NvramConfig::default()
        };
        let encoded = vu_nv.encode().unwrap();
        let decoded = V2NvramConfig::decode(&encoded).unwrap();
        assert_eq!(decoded, vu_nv);
        assert_eq!(decoded.led_mode().unwrap(), LedMode::VuRhythm);
        assert!(decoded.led_vu_rhythm_enabled());
        assert!(!decoded.led_custom_rgb_enabled());

        assert!(
            V2NvramConfig {
                flags: V2_FLAG_LED_CUSTOM_RGB | V2_FLAG_LED_VU_RHYTHM,
                ..V2NvramConfig::default()
            }
            .encode()
            .is_err()
        );
        assert!(
            V2NvramConfig {
                flags: 0x80,
                ..V2NvramConfig::default()
            }
            .encode()
            .is_err()
        );
        let mut bad_raw = encoded;
        bad_raw[3] = 0x44;
        bad_raw[V2_NVRAM_CRC_OFFSET] = crc8_smbus(&bad_raw[..V2_NVRAM_CRC_OFFSET]);
        assert!(V2NvramConfig::decode(&bad_raw).is_err());

        // HID 0x25 & GAIA F31 op 0x05/0x06 编解码 mode=2 (VuRhythm) 并拒收 mode>=3
        let vu_cfg = LedConfig::from_mode(LedMode::VuRhythm, 200, [0xAA, 0xBB, 0xCC], false);
        let hid_req = hid::encode_led_ctrl_write(&vu_cfg).unwrap();
        assert_eq!(
            &hid_req[..10],
            &[0x4B, 0x01, 0x25, 0x06, 0x02, 200, 0xAA, 0xBB, 0xCC, 0x00]
        );
        let mut hid_rsp = [0_u8; HID_REPORT_LEN];
        hid_rsp[..9].copy_from_slice(&[0x4B, 0x80, 0x25, 0x05, 0x02, 200, 0xAA, 0xBB, 0xCC]);
        let got_hid = hid::decode_led_ctrl_response(&hid_rsp).unwrap();
        assert_eq!(got_hid.mode, LedMode::VuRhythm);
        assert!(!got_hid.custom_rgb_enabled);
        hid_rsp[4] = 0x03;
        assert!(hid::decode_led_ctrl_response(&hid_rsp).is_err());

        let gaia_req = gaia::f31_set_led_ctrl(&vu_cfg).unwrap();
        assert_eq!(
            gaia_req,
            vec![0x00, 0x1D, 0x3E, 0x06, 0x02, 200, 0xAA, 0xBB, 0xCC, 0x00]
        );
        let got_gaia = gaia::decode_f31_led_ctrl_response(&[
            0x00, 0x1D, 0x3F, 0x06, 0x02, 200, 0xAA, 0xBB, 0xCC,
        ])
        .unwrap();
        assert_eq!(got_gaia.mode, LedMode::VuRhythm);
        assert!(
            gaia::decode_f31_led_ctrl_response(&[
                0x00, 0x1D, 0x3F, 0x06, 0x03, 200, 0xAA, 0xBB, 0xCC,
            ])
            .is_err()
        );

        // boot_config 拒收同时置位 0x44 及保留位 bit7 (0x80)
        for (mask, val) in [
            (0x44_u8, 0x44_u8),
            (0x80, 0x80),
            (0xFF, 0x80),
            (0x80, 0x00),
            (0x00, 0x80),
        ] {
            assert!(
                matches!(
                    hid::encode_boot_config_write_with_persistence(
                        None,
                        mask,
                        val,
                        PersistenceMode::Persistent,
                    ),
                    Err(ProtocolError::InvalidParameter {
                        field: "boot_config.flags",
                        ..
                    })
                ),
                "HID 0x29 with_persistence 必须拒收 mask=0x{mask:02X}, val=0x{val:02X}"
            );
            assert!(
                matches!(
                    gaia::f31_set_boot_config(None, Some(mask), Some(val)),
                    Err(ProtocolError::InvalidParameter {
                        field: "boot_config.flags",
                        ..
                    })
                ),
                "GAIA F31 op 0x09 必须拒收 mask=0x{mask:02X}, val=0x{val:02X}"
            );
            assert!(
                matches!(
                    gaia::f31_set_boot_config_with_persistence(
                        None,
                        mask,
                        val,
                        PersistenceMode::Persistent,
                    ),
                    Err(ProtocolError::InvalidParameter {
                        field: "boot_config.flags",
                        ..
                    })
                ),
                "GAIA F31 op 0x09 with_persistence 必须拒收 mask=0x{mask:02X}, val=0x{val:02X}"
            );
        }
    }

    #[test]
    fn debug_ring_event_exhaustive_roundtrip_and_chronology() {
        for b in 0_u8..=255 {
            let evt = DebugRingEvent::from_byte(b);
            assert_eq!(evt.as_byte(), b, "byte=0x{b:02X}");
        }
        assert_eq!(DebugRingEvent::from_byte(0x00), DebugRingEvent::Empty);
        assert_eq!(DebugRingEvent::from_byte(0xC1), DebugRingEvent::Ep0SetMute);
        assert_eq!(DebugRingEvent::from_byte(0xC2), DebugRingEvent::Ep0SetVol);
        assert_eq!(DebugRingEvent::from_byte(0xC3), DebugRingEvent::Ep0GetCur);
        assert_eq!(DebugRingEvent::from_byte(0xC4), DebugRingEvent::Ep0GetRange);
        assert_eq!(DebugRingEvent::from_byte(0xCE), DebugRingEvent::Ep0Other);
        assert_eq!(DebugRingEvent::from_byte(0xD0), DebugRingEvent::I2cRead);
        assert_eq!(DebugRingEvent::from_byte(0xD1), DebugRingEvent::I2cWrite);
        assert_eq!(DebugRingEvent::from_byte(0xDE), DebugRingEvent::I2cNack);
        assert_eq!(DebugRingEvent::from_byte(0xDF), DebugRingEvent::I2cBlock);
        assert_eq!(DebugRingEvent::from_byte(0xE0), DebugRingEvent::Disarm);
        assert_eq!(DebugRingEvent::from_byte(0xE1), DebugRingEvent::Arm);
        assert_eq!(DebugRingEvent::from_byte(0xE2), DebugRingEvent::RamPeek);
        assert_eq!(
            DebugRingEvent::from_byte(0xA5),
            DebugRingEvent::Custom { code: 0xA5 }
        );
        assert_eq!(DebugRingEvent::Ep0SetVol.category(), "ep0");
        assert_eq!(DebugRingEvent::I2cBlock.category(), "i2c");
        assert_eq!(DebugRingEvent::Arm.category(), "agent");
        assert_eq!(DebugRingEvent::Custom { code: 0x55 }.category(), "custom");

        let log = DebugRingLog {
            head: 2,
            entries: [0xC3, 0xC4, 0xE1, 0xC1, 0xC2],
        };
        let ordered = log.chronological_entries();
        assert_eq!(
            ordered.map(|(_, _, e)| e),
            [
                DebugRingEvent::Arm,
                DebugRingEvent::Ep0SetMute,
                DebugRingEvent::Ep0SetVol,
                DebugRingEvent::Ep0GetCur,
                DebugRingEvent::Ep0GetRange,
            ]
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn peq_18band_protocol_hid_gaia_nvram_and_apo_roundtrip() {
        // 1. 能力矩阵默认 max_peq_bands 严格按轨道区分
        assert_eq!(
            DeviceCapabilities::for_track(FirmwareTrack::Stock125).max_peq_bands,
            8
        );
        assert_eq!(
            DeviceCapabilities::for_track(FirmwareTrack::V2Lite).max_peq_bands,
            8
        );
        assert_eq!(
            DeviceCapabilities::for_track(FirmwareTrack::V2Full).max_peq_bands,
            18
        );
        assert_eq!(
            DeviceCapabilities::for_track(FirmwareTrack::V2Debug).max_peq_bands,
            18
        );
        assert_eq!(ProtocolInfo::default().peq_band_count, 8);
        assert_eq!(ProtocolInfo::default().peq_band_count_max, 18);

        // 2. USB HID 0x09 0..=17 读写与 apply_now 编解码 + 边界拒绝
        let band17 = PeqBand {
            index: 17,
            freq_hz: 155,
            q: 2.5,
            gain_db: -3.25,
            filter_type: FilterType::Peaking,
        };
        assert!(hid::validate_peq_band_with_limit(&band17, 8).is_err());
        assert!(hid::validate_peq_band_with_limit(&band17, 18).is_ok());
        assert!(
            hid::validate_peq_band_with_limit(
                &PeqBand {
                    freq_hz: 0,
                    ..band17
                },
                18
            )
            .is_err()
        );
        assert!(hid::validate_peq_band_with_limit(&PeqBand { q: 0.0, ..band17 }, 18).is_err());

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

        // 3. HID 0x26 page=1 扩展能力位解析
        let mut vu_rsp = [0_u8; HID_REPORT_LEN];
        vu_rsp[..4].copy_from_slice(&[0x4B, 0x80, 0x26, 24]);
        vu_rsp[4] = 0x21;
        vu_rsp[5] = 0x01;
        vu_rsp[15] = 18;
        vu_rsp[16] = 0x01;
        vu_rsp[17] = 0x00;
        let vu = hid::decode_vu_telemetry_response(&vu_rsp).unwrap();
        assert_eq!(vu.max_peq_bands, Some(18));
        assert_eq!(vu.ext_cap_bits, Some(0x0001));

        // 4. BLE GAIA F5 0x0A05 page=0/1、0x0A06 修正字节序 + apply_now、F31 op 0x07 bit4 与 op 0x10
        assert_eq!(
            gaia::f5_get_peq_page(0).unwrap(),
            vec![0x00, 0x1D, 0x0A, 0x05, 0x00]
        );
        assert_eq!(
            gaia::f5_get_peq_page(1).unwrap(),
            vec![0x00, 0x1D, 0x0A, 0x05, 0x01]
        );
        assert!(gaia::f5_get_peq_page(2).is_err());

        let f5_17 = gaia::f5_set_peq_band_ext(&band17, -4.0, true).unwrap();
        assert_eq!(f5_17.len(), 16);
        assert!(f5_17.len() <= BLE_GAIA_MAX_RX_LEN);
        assert_eq!(&f5_17[..6], &[0x00, 0x1D, 0x0A, 0x06, 17, 17]);
        assert_eq!(f5_17[12], 0x00); // type_internal 在 +4 (PDU 偏移 12)
        assert_eq!(i16::from_be_bytes([f5_17[13], f5_17[14]]), -195); // -3.25 * 60 在 +5..6
        assert_eq!(f5_17[15], 0x01); // apply_now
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

        assert_eq!(gaia::f31_eq_save_flash(), vec![0x00, 0x1D, 0x3E, 0x10]);
        assert!(gaia::decode_f31_eq_save_flash_response(&[0x00, 0x1D, 0x3F, 0x10, 0x01]).is_ok());
        assert!(gaia::decode_f31_eq_save_flash_response(&[0x00, 0x1D, 0x3F, 0x90, 0x05]).is_err());

        let pg = (-60_i16).to_be_bytes();
        let compact_18 = [
            0x00, 0x1D, 0x3F, 0x07, 0x20, 2, 0, 4, 10, 0, 63, pg[0], pg[1], 0, 0x00, 128, 10, 10,
            10, 0x9A, // bit7=LDAC, bit4=18band, low4=10 (96kHz)
        ];
        let snap18 = gaia::decode_f31_compact_snapshot_response(&compact_18, "1.2.5-v2").unwrap();
        assert_eq!(snap18.max_peq_bands, Some(18));

        // 5. V2PeqExtNvram (76 B Page 8 0x840..0x88B) 编解码与损坏拒收
        let mut nv = V2PeqExtNvram::default();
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
        assert_eq!(nv_bytes[2], 1);
        assert_eq!(nv_bytes[3], 0);
        assert_eq!(nv_bytes[74], 0);
        let nv_dec = V2PeqExtNvram::decode(&nv_bytes).unwrap();
        assert_eq!(nv_dec.bands_ext[0].freq_hz, 62);
        assert!((nv_dec.bands_ext[0].gain_db - 4.5).abs() < 0.02);
        assert_eq!(nv_dec.bands_ext[9].filter_type, FilterType::Off);

        // 坏 CRC、非零 flags、非零 reserved、启用段 freq=0、启用段 q=0、非法 type=5 均须拒收
        let mut bad_crc = nv_bytes;
        bad_crc[75] ^= 0xFF;
        assert!(V2PeqExtNvram::decode(&bad_crc).is_err());

        let mut bad_flags = nv_bytes;
        bad_flags[3] = 0x01;
        bad_flags[75] = crc8_smbus(&bad_flags[..75]);
        assert!(V2PeqExtNvram::decode(&bad_flags).is_err());

        let mut bad_resv = nv_bytes;
        bad_resv[74] = 0x01;
        bad_resv[75] = crc8_smbus(&bad_resv[..75]);
        assert!(V2PeqExtNvram::decode(&bad_resv).is_err());

        let mut bad_freq0 = nv_bytes;
        bad_freq0[4] = 0;
        bad_freq0[5] = 0;
        bad_freq0[75] = crc8_smbus(&bad_freq0[..75]);
        assert!(V2PeqExtNvram::decode(&bad_freq0).is_err());

        let mut bad_q0 = nv_bytes;
        bad_q0[6] = 0;
        bad_q0[7] = 0;
        bad_q0[75] = crc8_smbus(&bad_q0[..75]);
        assert!(V2PeqExtNvram::decode(&bad_q0).is_err());

        let mut bad_type = nv_bytes;
        bad_type[8] = 5;
        bad_type[75] = crc8_smbus(&bad_type[..75]);
        assert!(V2PeqExtNvram::decode(&bad_type).is_err());

        // 6. 18 段 APO 导入/导出（超限拒收，绝不静默截断）
        let mut apo_12 = String::from("Preamp: -2.0 dB\n");
        for i in 1..=12 {
            let freq = 40 + i * 100;
            let _ = writeln!(apo_12, "Filter {i}: ON PK Fc {freq} Hz Gain 1.5 dB Q 1.4");
        }
        assert!(parse_apo_peq_with_limit(&apo_12, 8).is_err());
        let apo_doc_12 = parse_apo_peq_with_limit(&apo_12, 18).unwrap();
        assert_eq!(apo_doc_12.bands.len(), 12);
        let (safe18, safe_pg) = apo_doc_12.to_safe_mm3a_peq_with_limit(18).unwrap();
        assert_eq!(safe18.len(), 18);
        assert!(safe_pg <= -1.5);
        assert_eq!(safe18[12].filter_type, FilterType::Off);
        assert_eq!(safe18[17].filter_type, FilterType::Off);
        let exported = export_apo_peq(&safe18, Some(safe_pg)).unwrap();
        assert!(exported.contains("Filter 18: OFF None"));
    }

    #[test]
    fn apo_parser_strips_bom_supports_lsq_hsq_and_roundtrips_lpq_q_precision() {
        let bom_doc = "\u{FEFF}Preamp: -3.5 dB\n\
            Filter 1: ON LSQ Fc 80 Hz Gain 2.5 dB Q 0.707\n\
            Filter 2: ON HSQ Fc 8500 Hz Gain -1.5 dB Q 0.850\n\
            Filter 3: ON LPQ Fc 18000 Hz Q 0.707\n\
            Filter 4: ON HPQ Fc 35 Hz Q 0.707\n";
        let parsed =
            parse_apo_peq_with_limit(bom_doc, 8).expect("BOM + LSQ/HSQ/LPQ/HPQ must parse");
        assert_eq!(parsed.preamp_db, Some(-3.5));
        assert_eq!(parsed.bands.len(), 4);
        assert_eq!(parsed.bands[0].filter_type, FilterType::LowShelf);
        assert_eq!(parsed.bands[1].filter_type, FilterType::HighShelf);
        assert_eq!(parsed.bands[2].filter_type, FilterType::LowPass);
        assert!((parsed.bands[2].q - 0.707).abs() < 1e-4);
        assert_eq!(parsed.bands[3].filter_type, FilterType::HighPass);

        let exported = export_apo_peq(&parsed.bands, Some(-3.5)).expect("export must succeed");
        assert!(exported.contains("Filter 3: ON LPQ Fc 18000 Hz Q 0.707"));
        assert!(!exported.contains("ON LPQ Fc 18000 Hz Gain"));
        assert!(exported.contains("Filter 4: ON HPQ Fc 35 Hz Q 0.707"));
        assert!(!exported.contains("ON HPQ Fc 35 Hz Gain"));

        let reparsed = parse_apo_peq_with_limit(&exported, 8).expect("roundtrip must parse");
        assert_eq!(reparsed.bands.len(), 4);
        assert!((reparsed.bands[2].q - 0.707).abs() < 1e-4);
        assert!((reparsed.bands[3].q - 0.707).abs() < 1e-4);

        // 19 段启用滤波器应由 parse_apo_peq_all_enabled 精确计数为 19 且由 limit=18 拒绝
        let mut apo_19 = String::from("\u{FEFF}Preamp: -4.0 dB\n");
        for i in 1..=19 {
            let freq = 30 + i * 100;
            let _ = writeln!(apo_19, "Filter {i}: ON PK Fc {freq} Hz Gain 1.0 dB Q 1.414");
        }
        let all = parse_apo_peq_all_enabled(&apo_19).expect("unbounded parse counts all 19");
        assert_eq!(all.bands.len(), 19);
        let err = parse_apo_peq_with_limit(&apo_19, 18).unwrap_err();
        assert!(matches!(
            err,
            ProtocolError::InvalidParameter {
                field: "apo.bands",
                ..
            }
        ));
    }

    #[test]
    fn peq_readback_decoders_tolerate_off_erased_and_zero_blank_slots() {
        // 1. USB HID 0x09 回读：Off 零频零 Q、0xFF 擦除槽与全零空白扩展槽均安全归一化为 PeqBand::off
        let mut hid_zero_off = [0_u8; HID_REPORT_LEN];
        hid_zero_off[..6].copy_from_slice(&[0x4B, HID_OP_READ, 0x09, 11, 0x00, 9]);
        hid_zero_off[14] = 0x00; // FilterType::Off, freq=0, q=0, gain=0
        let dec_zero_off = hid::decode_peq_band_response(&hid_zero_off).unwrap();
        assert_eq!(dec_zero_off, PeqBand::off(9));

        let mut hid_erased = [0_u8; HID_REPORT_LEN];
        hid_erased[..6].copy_from_slice(&[0x4B, HID_OP_READ, 0x09, 11, 0x00, 17]);
        hid_erased[8..15].fill(0xFF); // 擦除态全 0xFF
        let dec_erased = hid::decode_peq_band_response(&hid_erased).unwrap();
        assert_eq!(dec_erased, PeqBand::off(17));

        let mut hid_zero_peaking = [0_u8; HID_REPORT_LEN];
        hid_zero_peaking[..6].copy_from_slice(&[0x4B, HID_OP_READ, 0x09, 11, 0x00, 12]);
        hid_zero_peaking[14] = 0x02; // freq=0, q=0, gain=0 未初始化空白槽
        let dec_zero_pk = hid::decode_peq_band_response(&hid_zero_peaking).unwrap();
        assert_eq!(dec_zero_pk, PeqBand::off(12));

        // 2. BLE GAIA F5 0x0A05 page=0/1 回读：混合有效段、Off(0xFF 含 0Hz/0Q)、全零空白槽与全 0xFF 擦除槽
        let mut p0_notif = vec![0x00, 0x1D, 0x0B, 0x05, 0x00, 0x07];
        p0_notif.extend_from_slice(&(-78_i16).to_be_bytes()); // -1.3 dB
        // Band 0: 有效 Peaking 120 Hz, Q=1.5, -2.5 dB
        p0_notif.extend_from_slice(&120_u16.to_be_bytes());
        p0_notif.extend_from_slice(&6144_u16.to_be_bytes());
        p0_notif.push(FilterType::Peaking.to_internal_byte());
        p0_notif.extend_from_slice(&(-150_i16).to_be_bytes());
        // Band 1: Off 且 freq=0, q=0
        p0_notif.extend_from_slice(&[0, 0, 0, 0, 0xFF, 0, 0]);
        // Band 2: 全零空白槽
        p0_notif.extend_from_slice(&[0; 7]);
        // Band 3..7: 全 0xFF 擦除槽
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
}
