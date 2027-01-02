//! `mm3a-protocol` 黑盒集成测试：USB HID `0x4B` 与 BLE GAIA（`F0`/`F5`/`F14`/`F16`/`F23`/`F24`/`F30`/`F31`）帧边界与 MTU 约束。

use mm3a_protocol::constants::{
    BLE_GAIA_MAX_RX_LEN, HID_MAX_PAYLOAD_LEN, HID_OP_READ, HID_OP_WRITE, HID_REPORT_ID,
    HID_REPORT_LEN, RFCOMM_GAIA_MAX_LEN,
};
use mm3a_protocol::{
    DangerousActionConfirm, DebugCommand, EqPreset, FilterType, FirmwareTrack, GaiaFeature,
    GaiaPdu, HidCommand, InputSource, LedConfig, LedMode, PeqBand, PersistenceMode, ProtocolError,
    gaia, gaia_ops, hid,
};

#[test]
fn hid_4b_frame_boundaries_and_forbidden_commands_e11_e15() {
    // 最大载荷 60 B 允许，61 B 拦截。
    let max_ok = hid::encode_hid_frame(HID_OP_READ, 0x0C, &[0xAA; HID_MAX_PAYLOAD_LEN]).unwrap();
    assert_eq!(max_ok.len(), HID_REPORT_LEN);
    assert_eq!(max_ok[3], 60);
    assert!(matches!(
        hid::encode_hid_frame(HID_OP_READ, 0x0C, &[0xAA; HID_MAX_PAYLOAD_LEN + 1]),
        Err(ProtocolError::HidPayloadTooLarge { len: 61 })
    ));

    // HID 0x3A (USB_HID_OTA) 永久拒绝。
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

    // 原始 HID 0x05 旁路必须拒绝，仅允许显式确认凭证入口。
    assert!(matches!(
        hid::encode_hid_frame(HID_OP_WRITE, 0x05, &[0x04]),
        Err(ProtocolError::ForbiddenCommand { cmd: 0x05, .. })
    ));
    assert!(matches!(
        hid::encode_debug_hid_command(&DebugCommand::ClearBtPairAndPowerOff { confirmed: false }),
        Err(ProtocolError::DangerousActionUnconfirmed { .. })
    ));
    let confirmed = hid::encode_bt_clear_poweroff(DangerousActionConfirm::Confirmed);
    assert_eq!(&confirmed[..5], &[0x4B, 0x01, 0x05, 0x01, 0x04]);
    assert_eq!(
        hid::encode_debug_hid_command(&DebugCommand::ClearBtPairAndPowerOff { confirmed: true })
            .unwrap(),
        confirmed
    );

    // 严格四元组校验：错 Report ID、错长度、错 cmd/op/len 均拒收。
    let mut rsp = [0_u8; HID_REPORT_LEN];
    rsp[..6].copy_from_slice(&[HID_REPORT_ID, HID_OP_READ, 0x23, 0x02, 0x00, 0xFF]);
    assert_eq!(hid::decode_pre_gain_response(&rsp).unwrap(), -256);

    rsp[0] = 0x4C;
    assert!(matches!(
        hid::decode_pre_gain_response(&rsp),
        Err(ProtocolError::InvalidHidReportId {
            expected: 0x4B,
            actual: 0x4C
        })
    ));
    assert!(matches!(
        hid::decode_pre_gain_response(&[0x4B, 0x80, 0x23, 0x02]),
        Err(ProtocolError::InvalidHidReportLength {
            expected: 64,
            actual: 4
        })
    ));
}

#[test]
fn hid_core_extended_and_errata_e08_e12_codecs() {
    // HID 0x29 BOOT_CONFIG 与 0x28 / 0x2B / 0x2F / 0x2E。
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

    // boot_config 拒收互斥 0x44 与保留位 bit7 0x80。
    for (mask, val) in [
        (0x44_u8, 0x44_u8),
        (0x80, 0x80),
        (0xFF, 0x80),
        (0x80, 0x00),
        (0x00, 0x80),
    ] {
        assert!(matches!(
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
        ));
    }

    let mut led_r = [0_u8; HID_REPORT_LEN];
    led_r[..5].copy_from_slice(&[0x4B, 0x80, 0x28, 0x00, 0x01]);
    assert!(hid::decode_stock_led_response(&led_r).unwrap());

    // E-12 提示音极性：HID 0x2B 为 mute=1；GAIA F14 为 enabled=0。
    let hid_mute = hid::encode_prompt_tone_write_stock_hid(true, 0).unwrap();
    assert_eq!(&hid_mute[..6], &[0x4B, 0x01, 0x2B, 0x02, 0x01, 0x00]);
    let mut pt_rsp = [0_u8; HID_REPORT_LEN];
    pt_rsp[..6].copy_from_slice(&[0x4B, 0x80, 0x2B, 0x00, 0x01, 0x32]);
    assert_eq!(
        hid::decode_prompt_tone_response_stock_hid(&pt_rsp).unwrap(),
        (true, 50)
    );
    assert_eq!(
        gaia::f14_set_prompt_tone(false, 0, 0).unwrap(),
        vec![0x00, 0x1D, 0x1C, 0x02, 0x00, 0x00, 0x00]
    );

    // E-08 原厂定时关机禁用返回 (1, 0x44) 必须归一化为 (false, 0)。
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

    let mut power_off_rsp = [0_u8; HID_REPORT_LEN];
    power_off_rsp[..4].copy_from_slice(&[0x4B, 0x80, 0x2F, 0x00]);
    assert!(hid::decode_power_off_response(&power_off_rsp).is_ok());
}

#[test]
fn hid_v21_0x3b_0x3c_0x3d_0x3e_and_led_vu_rhythm_codecs() {
    // HID 0x3B VU_TELEMETRY (14 B)
    assert_eq!(
        &hid::encode_vu_telemetry_v21_read().unwrap()[..4],
        &[0x4B, 0x80, 0x3B, 0x00]
    );
    let mut vu_rsp = [0_u8; HID_REPORT_LEN];
    vu_rsp[..4].copy_from_slice(&[0x4B, 0x80, 0x3B, 0x0E]);
    vu_rsp[4..6].copy_from_slice(&10_000_u16.to_le_bytes());
    vu_rsp[6..8].copy_from_slice(&12_000_u16.to_le_bytes());
    vu_rsp[8..10].copy_from_slice(&11_000_u16.to_le_bytes());
    vu_rsp[10] = 10;
    vu_rsp[12] = 0x02;
    vu_rsp[13] = 1;
    vu_rsp[14] = 5;
    vu_rsp[15..17].copy_from_slice(&60_u16.to_le_bytes());
    vu_rsp[17] = 1;
    let vu = hid::decode_vu_telemetry_v21_response(&vu_rsp).unwrap();
    assert_eq!(
        (vu.bt_codec, vu.bt_latency_ms, vu.bt_game_mode),
        (Some(5), Some(60), Some(true))
    );

    // HID 0x3C BT_CTRL 与一拖二 LDAC 互斥红线。
    assert_eq!(
        &hid::encode_bt_game_mode_write(true).unwrap()[..6],
        &[0x4B, 0x01, 0x3C, 0x02, 0x01, 0x01]
    );
    assert_ne!(hid::encode_bt_clear_pdl().unwrap()[2], 0x05);
    assert!(matches!(
        hid::encode_bt_multipoint_labs_write(true, false),
        Err(ProtocolError::InvalidParameter {
            field: "force_disable_ldac",
            ..
        })
    ));
    let mut mp_rsp = [0_u8; HID_REPORT_LEN];
    mp_rsp[..7].copy_from_slice(&[0x4B, 0x80, 0x3C, 0x03, 0x04, 0x01, 0x00]);
    assert_eq!(
        hid::decode_bt_multipoint_labs_response(&mp_rsp).unwrap(),
        (true, true)
    );

    // HID 0x3D 仅衰减平衡与单声道下混。
    assert!(hid::encode_lr_balance_write(0.5, 0.0, true).is_err());
    assert!(hid::encode_lr_balance_write(0.0, -24.5, true).is_err());
    let bal_w = hid::encode_lr_balance_write(-1.25, -24.0, true).unwrap();
    assert_eq!(
        &bal_w[..10],
        &[0x4B, 0x01, 0x3D, 0x06, 0x01, 25, 0, 0xE0, 0x01, 0x01]
    );
    let mut mono_r = [0_u8; HID_REPORT_LEN];
    mono_r[..6].copy_from_slice(&[0x4B, 0x80, 0x3D, 0x02, 0x02, 0x01]);
    assert!(hid::decode_mono_downmix_response(&mono_r).unwrap());

    // HID 0x25 LED mode=2 (VuRhythm) 并拒收 mode>=3。
    let vu_cfg = LedConfig::from_mode(LedMode::VuRhythm, 200, [0xAA, 0xBB, 0xCC], false);
    assert_eq!(
        &hid::encode_led_ctrl_write(&vu_cfg).unwrap()[..10],
        &[0x4B, 0x01, 0x25, 0x06, 0x02, 200, 0xAA, 0xBB, 0xCC, 0x00]
    );
    let mut led_rsp = [0_u8; HID_REPORT_LEN];
    led_rsp[..9].copy_from_slice(&[0x4B, 0x80, 0x25, 0x05, 0x02, 200, 0xAA, 0xBB, 0xCC]);
    assert_eq!(
        hid::decode_led_ctrl_response(&led_rsp).unwrap().mode,
        LedMode::VuRhythm
    );
    led_rsp[4] = 0x03;
    assert!(hid::decode_led_ctrl_response(&led_rsp).is_err());

    // HID 0x3E DebugAgent 武装、环形日志与 RAM Peek 白名单边界。
    assert_eq!(HidCommand::DebugAgent.as_u8(), 0x3E);
    assert_eq!(
        &hid::encode_debug_agent_ram_peek(0x0002_BBE0, 16).unwrap()[..10],
        &[0x4B, 0x80, 0x3E, 0x06, 0x02, 0xE0, 0xBB, 0x02, 0x00, 16]
    );
    assert!(hid::encode_debug_agent_ram_peek(0x0002_BBE0, 0).is_err());
    assert!(hid::encode_debug_agent_ram_peek(0x0002_BBE0, 17).is_err());
    assert!(hid::encode_debug_agent_ram_peek(0x0000_0068, 4).is_err());
    assert!(hid::encode_debug_agent_ram_peek(0x0002_BBFC, 8).is_err());
}

#[test]
fn dual_mode_switch_encoders_align_persist_byte_across_hid_and_gaia() {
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
            gaia::f31_set_boot_config_with_persistence(Some(InputSource::Usb), 0x30, 0x10, mode)
                .unwrap(),
            vec![0x00, 0x1D, 0x3E, 0x09, 0x01, 0x30, 0x10, p]
        );
        assert_eq!(
            gaia::f31_set_bt_game_mode_with_persistence(true, mode).unwrap(),
            vec![0x00, 0x1D, 0x3E, 0x0B, 0x01, p]
        );
        assert_eq!(
            gaia::f31_set_bt_multipoint_labs_with_persistence(true, true, mode).unwrap(),
            vec![0x00, 0x1D, 0x3E, 0x0E, 0x01, 0x01, p]
        );
        assert_eq!(
            gaia::f31_set_lr_balance_with_persistence(-0.5, -1.0, mode).unwrap(),
            vec![0x00, 0x1D, 0x3E, 0x0F, 0x01, 10, 0, 20, 0, p]
        );
    }
}

#[test]
fn ble_gaia_all_features_f0_to_f31_mtu_20b_and_rfcomm_240b_boundaries() {
    // 1. BLE RX 入站严格 <= 20 B 边界校验（20 B 通过，21 B 拦截）。
    let pdu_20 = GaiaPdu::request(GaiaFeature::UnifiedV2, 0x01, vec![0xAB; 16]);
    assert_eq!(pdu_20.encode_ble().unwrap().len(), BLE_GAIA_MAX_RX_LEN);
    let pdu_21 = GaiaPdu::request(GaiaFeature::UnifiedV2, 0x01, vec![0xAB; 17]);
    assert!(matches!(
        pdu_21.encode_ble(),
        Err(ProtocolError::BleGaiaPduTooLarge { len: 21 })
    ));

    // 2. Classic RFCOMM 允许长帧（64 B），超过 240 B 时拦截。
    let big_rfcomm = GaiaPdu::request(GaiaFeature::Eq, 0x06, vec![0x11; 60]);
    let rfcomm_frame = big_rfcomm.encode_rfcomm(3).unwrap();
    assert_eq!(
        GaiaPdu::decode_rfcomm(&rfcomm_frame).unwrap(),
        (3, big_rfcomm)
    );
    let oversize_rfcomm = GaiaPdu::request(GaiaFeature::Eq, 0x06, vec![0x22; RFCOMM_GAIA_MAX_LEN]);
    assert!(matches!(
        oversize_rfcomm.encode_rfcomm(4),
        Err(ProtocolError::RfcommGaiaPduTooLarge { len: 244, max: 240 })
    ));

    // 3. F0 / F5 / F14 / F16 / F23 / F24 / F30 / F31 全功能 BLE RX 帧均 <= 20 B。
    let band = PeqBand {
        index: 3,
        freq_hz: 1_000,
        q: 1.0,
        gain_db: 3.5,
        filter_type: FilterType::Peaking,
    };
    let all_ble_requests: Vec<Vec<u8>> = vec![
        gaia::f0_get_device_name(),
        gaia::f0_get_firmware_version(),
        gaia::f5_get_eq_preset(),
        gaia::f5_set_eq_preset(EqPreset::CustomPeq),
        gaia::f5_get_peq_all(),
        gaia::f5_get_peq_page(1).unwrap(),
        gaia::f5_set_peq_band(&band, -3.5).unwrap(),
        gaia::f14_get_prompt_tone(),
        gaia::f14_set_prompt_tone(true, 50, 0).unwrap(),
        gaia::f16_get_ldac(),
        gaia::f16_set_ldac(true),
        gaia::f23_get_input_source(),
        gaia::f23_set_input_source(InputSource::Usb),
        gaia::f24_power_off(),
        gaia::f30_get_lr_reverse(),
        gaia::f30_set_lr_reverse(true),
        gaia::f31_get_auto_sleep(),
        gaia::f31_set_auto_sleep(true, Some(600)).unwrap(),
        gaia::f31_get_master_vol(),
        gaia::f31_set_master_vol(10, Some(false)).unwrap(),
        gaia::f31_get_led_ctrl(),
        gaia::f31_set_led_ctrl(&LedConfig::from_mode(
            LedMode::VuRhythm,
            200,
            [1, 2, 3],
            false,
        ))
        .unwrap(),
        gaia::f31_get_compact_snapshot(),
        gaia::f31_get_boot_config(),
        gaia::f31_set_boot_config(Some(InputSource::Aux), Some(0x30), Some(0x10)).unwrap(),
        gaia::f31_get_vu_telemetry(),
        gaia::f31_set_bt_game_mode(true).unwrap(),
        gaia::f31_bt_enter_pairing().unwrap(),
        gaia::f31_bt_clear_pdl().unwrap(),
        gaia::f31_set_bt_multipoint_labs(true, true).unwrap(),
        gaia::f31_set_lr_balance(-0.5, -1.0, true).unwrap(),
        gaia::f31_set_mono_downmix(true).unwrap(),
        gaia::f31_eq_save_flash(),
    ];
    for req in &all_ble_requests {
        assert!(
            req.len() <= BLE_GAIA_MAX_RX_LEN,
            "BLE GAIA RX 超过 20 B 上限: {} B ({req:02X?})",
            req.len()
        );
    }
    // P2-06: 半边 flags 掩码必须显式报错，严禁静默丢弃参数。
    assert!(gaia::f31_set_boot_config(Some(InputSource::Usb), Some(0x20), None).is_err());
    assert!(gaia::f31_set_boot_config(Some(InputSource::Usb), None, Some(0x20)).is_err());

    // 4. F0 / F14 / F16 / F30 响应解码抽检。
    assert_eq!(
        gaia::decode_f0_device_name_response(&[0x00, 0x1D, 0x01, 0x04, b'M', b'M', b'3', b'A'])
            .unwrap(),
        "MM3A"
    );
    assert_eq!(
        gaia::decode_f0_firmware_version_response(&[
            0x00, 0x1D, 0x01, 0x05, b'1', b'.', b'2', b'.', b'5'
        ])
        .unwrap(),
        "1.2.5"
    );
    assert_eq!(
        gaia::decode_f14_prompt_tone_response(&[0x00, 0x1D, 0x1D, 0x01, 0x01, 0x32, 0x00]).unwrap(),
        (true, 50, 0)
    );
    assert!(gaia::decode_f16_ldac_response(&[0x00, 0x1D, 0x21, 0x02, 0x01]).unwrap());
    assert!(gaia::decode_f30_lr_reverse_response(&[0x00, 0x1D, 0x3D, 0x01, 0xFF, 0x01]).unwrap());
}

#[test]
fn ble_gaia_f23_in_progress_and_ack_decoders() {
    // F23 0x07 IN_PROGRESS、空载荷 ACK、回显 ACK 与错误码映射。
    assert!(matches!(
        gaia::decode_f23_input_source_response(&[0x00, 0x1D, 0x2F, 0x82, 0x07]),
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
    assert_eq!(
        gaia::decode_f23_input_source_response(&[0x00, 0x1D, 0x2F, 0x01, 0x03]).unwrap(),
        InputSource::Optical
    );
    assert_eq!(
        gaia::decode_f23_set_input_source_response(&[0x00, 0x1D, 0x2F, 0x02]).unwrap(),
        None
    );
    assert_eq!(
        gaia::decode_f23_set_input_source_response(&[0x00, 0x1D, 0x2F, 0x02, 0x02]).unwrap(),
        Some(InputSource::Aux)
    );
    assert!(gaia::decode_f23_set_input_source_response(&[0x00, 0x1D, 0x2F, 0x02, 0x05]).is_err());
}

#[test]
fn ble_gaia_f5_and_f31_error_bit_decoders() {
    // F5 / F31 ACK 与全量 op & 0x80 设备错误位强类型解码。
    assert!(gaia::decode_f5_set_eq_preset_ack_response(&[0x00, 0x1D, 0x0B, 0x03, 0x01]).is_ok());
    assert!(matches!(
        gaia::decode_f5_set_eq_preset_ack_response(&[0x00, 0x1D, 0x0B, 0x83, 0x05]),
        Err(ProtocolError::GaiaDeviceError {
            feature: 0x0A,
            op: 0x03,
            code: 0x05
        })
    ));
    assert!(
        gaia::decode_f31_ack_response(
            &[0x00, 0x1D, 0x3F, 0x0C, 0x01],
            gaia_ops::F31_BT_ENTER_PAIRING
        )
        .is_ok()
    );
    assert!(gaia::decode_f31_eq_save_flash_response(&[0x00, 0x1D, 0x3F, 0x10, 0x01]).is_ok());
    assert!(gaia::decode_f31_eq_save_flash_response(&[0x00, 0x1D, 0x3F, 0x90, 0x05]).is_err());

    let f31_error_cases: [(Result<(), ProtocolError>, u8, u8); 10] = [
        (
            gaia::decode_f31_auto_sleep_response(&[0x00, 0x1D, 0x3F, 0x82, 0x05]).map(|_| ()),
            0x02,
            0x05,
        ),
        (
            gaia::decode_f31_master_vol_response(&[0x00, 0x1D, 0x3F, 0x84, 0x05]).map(|_| ()),
            0x04,
            0x05,
        ),
        (
            gaia::decode_f31_led_ctrl_response(&[0x00, 0x1D, 0x3F, 0x86, 0x05]).map(|_| ()),
            0x06,
            0x05,
        ),
        (
            gaia::decode_f31_compact_snapshot_response(&[0x00, 0x1D, 0x3F, 0x87, 0x01], "1.2.5")
                .map(|_| ()),
            0x07,
            0x01,
        ),
        (
            gaia::decode_f31_boot_config_response(&[0x00, 0x1D, 0x3F, 0x89, 0x05]).map(|_| ()),
            0x09,
            0x05,
        ),
        (
            gaia::decode_f31_vu_telemetry_response(&[0x00, 0x1D, 0x3F, 0x8A, 0x01]).map(|_| ()),
            0x0A,
            0x01,
        ),
        (
            gaia::decode_f31_bt_game_mode_response(&[0x00, 0x1D, 0x3F, 0x8B, 0x05]).map(|_| ()),
            0x0B,
            0x05,
        ),
        (
            gaia::decode_f31_bt_multipoint_labs_response(&[0x00, 0x1D, 0x3F, 0x8E, 0x05])
                .map(|_| ()),
            0x0E,
            0x05,
        ),
        (
            gaia::decode_f31_lr_balance_response(&[0x00, 0x1D, 0x3F, 0x8F, 0x05]).map(|_| ()),
            0x0F,
            0x05,
        ),
        (
            gaia::decode_f31_mono_downmix_response(&[0x00, 0x1D, 0x3F, 0x8F, 0x05]).map(|_| ()),
            0x0F,
            0x05,
        ),
    ];
    for (res, expected_op, expected_code) in f31_error_cases {
        assert!(matches!(
            res,
            Err(ProtocolError::GaiaDeviceError {
                feature: 0x3E,
                op,
                code
            }) if op == expected_op && code == expected_code
        ));
    }
}

#[test]
fn m03_gaia_f0_f14_f16_f30_error_bit_decoders() {
    // M-03: F0 / F14 / F16 / F30 响应解码器必须统一解析错误位 0x80（区分 IN_PROGRESS 与其他设备错误码）。
    assert!(matches!(
        gaia::decode_f0_device_name_response(&[0x00, 0x1D, 0x01, 0x82, 0x07]),
        Err(ProtocolError::GaiaOperationInProgress {
            feature: 0x00,
            op: 0x02
        })
    ));
    assert!(matches!(
        gaia::decode_f0_firmware_version_response(&[0x00, 0x1D, 0x01, 0x85, 0x01]),
        Err(ProtocolError::GaiaDeviceError {
            feature: 0x00,
            op: 0x05,
            code: 0x01
        })
    ));
    assert!(matches!(
        gaia::decode_f14_prompt_tone_response(&[0x00, 0x1D, 0x1D, 0x81, 0x07]),
        Err(ProtocolError::GaiaOperationInProgress {
            feature: 0x1C,
            op: 0x01
        })
    ));
    assert!(matches!(
        gaia::decode_f16_ldac_response(&[0x00, 0x1D, 0x21, 0x81, 0x01]),
        Err(ProtocolError::GaiaDeviceError {
            feature: 0x20,
            op: 0x01,
            code: 0x01
        })
    ));
    assert!(matches!(
        gaia::decode_f30_lr_reverse_response(&[0x00, 0x1D, 0x3D, 0x82, 0x07]),
        Err(ProtocolError::GaiaOperationInProgress {
            feature: 0x3C,
            op: 0x02
        })
    ));
    assert!(matches!(
        gaia::decode_f30_lr_reverse_response(&[0x00, 0x1D, 0x3D, 0x81, 0x01]),
        Err(ProtocolError::GaiaDeviceError {
            feature: 0x3C,
            op: 0x01,
            code: 0x01
        })
    ));
}
