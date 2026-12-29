//! Pure, zero-I/O protocol single source of truth for MOONDROP MM3A (`MD-SP-007`).
//!
//! Compiles cleanly across macOS, Windows, Linux, Android, and iOS with zero OS I/O dependencies.

pub mod constants;
pub mod dsp;
pub mod error;
pub mod gaia;
pub mod hid;
pub mod pregain;
pub mod types;

pub use constants::ProtocolInfo;
pub use dsp::{BiquadCoeffs, cascade_magnitude_db, recommended_pre_gain_db};
pub use error::ProtocolError;
pub use gaia::{GaiaFeature, GaiaPdu};
pub use hid::{HidCommand, HidResponse};
pub use pregain::{
    canonical_pre_gain_readback_q88, clamp_pre_gain_db, encode_pre_gain_q88_clamped,
    encode_pre_gain_q88_strict, pre_gain_readback_matches, q88_to_db, q88_to_sixtieth_db,
    sixtieth_db_to_db, sixtieth_db_to_q88, validate_pre_gain_q88,
};
pub use types::{
    DebugCommand, DeviceCapabilities, DeviceSnapshot, EqPreset, FilterType, FirmwareTrack,
    InputSource, LedConfig, PeqBand, SleepConfig, StereoVuTelemetry, sample_rate_from_sys52,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{
        BLE_GAIA_MAX_RX_LEN, HID_OP_READ, HID_OP_WRITE, HID_REPORT_ID, HID_REPORT_LEN,
        PRE_GAIN_MUTE_Q88,
    };

    #[test]
    fn errata_e02_pre_gain_sixtieth_db_exact_unicorn_vectors() {
        // Verified against Unicorn RV32IMC Check 3 & real mm3a-ctl hardware logs.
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
    fn hid_4b_strict_four_tuple_validation_and_frames() {
        let w = hid::encode_pre_gain_write(-1.0).unwrap();
        assert_eq!(w.len(), HID_REPORT_LEN);
        assert_eq!(&w[..6], &[0x4B, 0x01, 0x23, 0x02, 0x00, 0xFF]);

        // Valid response
        let mut rsp = [0_u8; HID_REPORT_LEN];
        rsp[..6].copy_from_slice(&[HID_REPORT_ID, HID_OP_READ, 0x23, 0x02, 0x00, 0xFF]);
        assert_eq!(hid::decode_pre_gain_response(&rsp).unwrap(), -256);

        // Wrong report ID (0x54 dropped on hardware)
        let mut bad_id = rsp;
        bad_id[0] = 0x54;
        assert!(matches!(
            hid::decode_pre_gain_response(&bad_id),
            Err(ProtocolError::InvalidHidReportId {
                expected: 0x4B,
                actual: 0x54
            })
        ));

        // Wrong op
        let mut bad_op = rsp;
        bad_op[1] = HID_OP_WRITE;
        assert!(matches!(
            hid::decode_pre_gain_response(&bad_op),
            Err(ProtocolError::HidResponseMismatch { .. })
        ));

        // Wrong cmd
        let mut bad_cmd = rsp;
        bad_cmd[2] = 0x0F;
        assert!(matches!(
            hid::decode_pre_gain_response(&bad_cmd),
            Err(ProtocolError::HidResponseMismatch { .. })
        ));

        // Wrong len (e.g., stock broken 0x30 returns LEN=0 instead of Hub Gu() LEN=1)
        let mut stock_lr = [0_u8; HID_REPORT_LEN];
        stock_lr[..5].copy_from_slice(&[0x4B, 0x80, 0x30, 0x00, 0x01]);
        assert!(matches!(
            hid::decode_lr_reverse_v2_response(&stock_lr),
            Err(ProtocolError::HidResponseMismatch {
                expected_len: 1,
                actual_len: 0,
                ..
            })
        ));
        stock_lr[3] = 0x01;
        assert!(hid::decode_lr_reverse_v2_response(&stock_lr).unwrap());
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
    fn errata_e12_prompt_tone_polarity_hid_vs_gaia() {
        // HID 0x2B: 1 = muted (inverted polarity, RAM-only)
        let hid_mute = hid::encode_prompt_tone_write_stock_hid(true, 0).unwrap();
        assert_eq!(&hid_mute[..6], &[0x4B, 0x01, 0x2B, 0x02, 0x01, 0x00]);

        // BLE GAIA F14: 0 = disabled/muted (NVRAM persistent)
        let gaia_mute = gaia::f14_set_prompt_tone(false, 0, 0).unwrap();
        assert_eq!(gaia_mute, vec![0x00, 0x1D, 0x1C, 0x02, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn errata_e16_hid_snapshot_and_v2_commands_conflict_free() {
        let mut snap = [0_u8; HID_REPORT_LEN];
        snap[..4].copy_from_slice(&[0x4B, 0x80, 0x26, 24]);
        // 24B snapshot payload:
        snap[4] = 0x20; // v2.0 magic
        snap[5] = 2; // v2-full
        snap[6] = 1; // USB
        snap[7] = 6; // Mode 6
        snap[8] = 12; // master vol 12/16
        snap[9] = 0; // unmuted
        snap[10] = 63; // Custom PEQ
        snap[11..13].copy_from_slice(&(-300_i16).to_be_bytes()); // -5.0 dB in 1/60 dB
        snap[13] = 1; // L/R reversed
        snap[14] = 0b0010_0111; // lr + auto_sleep + custom_rgb + usb_keepalive
        snap[15..17].copy_from_slice(&600_u16.to_le_bytes()); // 600 s sleep timeout
        snap[17] = 128; // brightness
        snap[18..21].copy_from_slice(&[255, 64, 32]); // RGB
        snap[21] = 10; // 96 kHz
        snap[22] = 1; // LDAC hires
        snap[23] = 1; // prompt muted
        snap[24] = 1; // boot default USB
        snap[25] = 2; // LED state
        snap[26] = 1; // awake
        snap[27] = 1; // boot slot 1

        let decoded = hid::decode_status_snapshot_response(&snap, "1.2.5-v2").unwrap();
        assert_eq!(decoded.track, FirmwareTrack::V2Full);
        assert_eq!(decoded.source, InputSource::Usb);
        assert_eq!(decoded.master_volume, 12);
        assert_eq!(decoded.eq_preset, EqPreset::CustomPeq);
        assert!((decoded.pre_gain_db - (-5.0)).abs() < 1e-4);
        assert!(decoded.lr_reverse);
        assert!(decoded.sleep.auto_sleep_enabled);
        assert_eq!(decoded.sleep.timeout_sec, 600);
        assert_eq!(decoded.sample_rate_hz, Some(96_000));
        assert!(decoded.usb_keepalive_enabled);
        assert_eq!(decoded.boot_default_source, Some(InputSource::Usb));
        assert_eq!(decoded.active_boot_slot, Some(1));
    }

    #[test]
    fn peq_band_hid_roundtrip_and_gaia_20_byte_cap() {
        let band = PeqBand {
            index: 0,
            freq_hz: 100,
            q: 1.0,
            gain_db: 3.0,
            filter_type: FilterType::Peaking,
        };
        let frame = hid::encode_peq_band_write(&band).unwrap();
        assert_eq!(
            &frame[..15],
            &[
                0x4B, 0x01, 0x09, 0x0B, 0x00, 0x00, 0x00, 0x00, 0x64, 0x00, 0x00, 0x01, 0x00, 0x03,
                0x02
            ]
        );
        let mut rx = frame;
        rx[1] = HID_OP_READ;
        let decoded = hid::decode_peq_band_response(&rx).unwrap();
        assert_eq!(decoded.freq_hz, 100);
        assert_eq!(decoded.filter_type, FilterType::Peaking);
        assert!((decoded.q - 1.0).abs() < 1e-3);
        assert!((decoded.gain_db - 3.0).abs() < 1e-3);

        // BLE GAIA F5 single-band must fit in <= 20B
        let gaia_peq = gaia::f5_set_peq_band(&band).unwrap();
        assert_eq!(gaia_peq.len(), 15);
        assert!(gaia_peq.len() <= BLE_GAIA_MAX_RX_LEN);

        // Oversized BLE GAIA PDU (> 20B) must be rejected
        let too_big = GaiaPdu::request(GaiaFeature::UnifiedV2, 0x07, vec![0_u8; 17]);
        assert!(matches!(
            too_big.encode_ble(),
            Err(ProtocolError::BleGaiaPduTooLarge { len: 21 })
        ));
    }

    #[test]
    fn ble_gaia_all_features_encode_decode() {
        assert_eq!(gaia::f0_get_device_name(), vec![0x00, 0x1D, 0x00, 0x04]);
        assert_eq!(
            gaia::f0_get_firmware_version(),
            vec![0x00, 0x1D, 0x00, 0x05]
        );
        assert_eq!(
            gaia::f5_set_eq_preset(EqPreset::Music),
            vec![0x00, 0x1D, 0x0A, 0x03, 0x01]
        );
        assert_eq!(gaia::f16_set_ldac(true), vec![0x00, 0x1D, 0x20, 0x04, 0x01]);
        assert_eq!(
            gaia::f23_set_input_source(InputSource::Optical),
            vec![0x00, 0x1D, 0x2E, 0x02, 0x03]
        );
        assert_eq!(gaia::f24_power_off(), vec![0x00, 0x1D, 0x30, 0x01, 0x01]);
        assert_eq!(
            gaia::f30_set_lr_reverse(true),
            vec![0x00, 0x1D, 0x3C, 0x02, 0x01]
        );
        assert!(
            gaia::decode_f30_lr_reverse_response(&[0x00, 0x1D, 0x3D, 0x02, 0xFF, 0x01]).unwrap()
        );
        assert_eq!(
            gaia::f31_get_compact_snapshot(),
            vec![0x00, 0x1D, 0x3E, 0x07]
        );
    }

    #[test]
    fn rbj_headroom_calculator_prevents_clipping() {
        let flat = vec![PeqBand::flat(0, 1000)];
        assert!((recommended_pre_gain_db(&flat, 48_000.0) - 0.0).abs() < 1e-5);

        // Two overlapping peaking boosts at 1 kHz (+3 dB + +3 dB = +6 dB) -> headroom <= -6.0 dB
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

        // Pure cut needs 0.0 dB headroom (never positive!)
        let cut = vec![PeqBand {
            index: 0,
            freq_hz: 200,
            q: 1.4,
            gain_db: -4.0,
            filter_type: FilterType::Peaking,
        }];
        assert!((recommended_pre_gain_db(&cut, 48_000.0) - 0.0).abs() < 1e-5);
    }
}
