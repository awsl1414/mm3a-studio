//! `mm3a-protocol` 黑盒集成测试：`switch_persistence_policy_for_track` 三分法策略矩阵、能力矩阵、音量命令与诊断事件。

use mm3a_protocol::constants::{BLE_GAIA_MAX_RX_LEN, MASTER_VOL_MAX_FINE, MASTER_VOL_MAX_LEGACY};
use mm3a_protocol::{
    DebugRingEvent, DebugRingLog, DeviceCapabilities, FirmwareTrack, LedMode, MuteAction,
    PersistenceMode, ProtocolError, ProtocolInfo, SwitchFeature, SwitchPersistencePolicy,
    VolumeCommand, gaia, hid, master_volume_range_db, master_volume_step_to_db,
    switch_persistence_policy, switch_persistence_policy_for_track,
};

const ALL_TRACKS: [FirmwareTrack; 4] = [
    FirmwareTrack::Stock125,
    FirmwareTrack::V2Lite,
    FirmwareTrack::V2Full,
    FirmwareTrack::V2Debug,
];

#[test]
fn switch_persistence_policy_for_track_exhaustive_matrix() {
    // 1. 默认临时、可显式持久的双模式开关（全轨道一致）。
    for feature in [SwitchFeature::MasterVolume, SwitchFeature::BtGameMode] {
        for track in ALL_TRACKS {
            let policy = switch_persistence_policy_for_track(feature, track);
            assert_eq!(
                policy,
                SwitchPersistencePolicy::DualMode {
                    default_mode: PersistenceMode::Temporary
                }
            );
            assert_eq!(policy.resolve(None).unwrap(), PersistenceMode::Temporary);
            assert_eq!(
                policy.resolve(Some(PersistenceMode::Persistent)).unwrap(),
                PersistenceMode::Persistent
            );
        }
    }

    // 2. 随轨道分化的双模式开关：
    // - LrReverse：Stock125 的 BLE GAIA F30 仅写 RAM（TemporaryOnly），V2Lite 仅持久，V2Full/V2Debug 双模式（默认持久）。
    // - PromptToneMuted：Stock125/V2Lite 仅持久，V2Full/V2Debug 支持双模式（默认持久）。
    let stock_lr =
        switch_persistence_policy_for_track(SwitchFeature::LrReverse, FirmwareTrack::Stock125);
    assert_eq!(stock_lr, SwitchPersistencePolicy::TemporaryOnly);
    assert_eq!(stock_lr.resolve(None).unwrap(), PersistenceMode::Temporary);
    assert!(stock_lr.resolve(Some(PersistenceMode::Persistent)).is_err());

    let lite_lr =
        switch_persistence_policy_for_track(SwitchFeature::LrReverse, FirmwareTrack::V2Lite);
    assert_eq!(lite_lr, SwitchPersistencePolicy::PersistentOnly);
    assert_eq!(lite_lr.resolve(None).unwrap(), PersistenceMode::Persistent);
    assert!(lite_lr.resolve(Some(PersistenceMode::Temporary)).is_err());

    for track in [FirmwareTrack::Stock125, FirmwareTrack::V2Lite] {
        let policy = switch_persistence_policy_for_track(SwitchFeature::PromptToneMuted, track);
        assert_eq!(policy, SwitchPersistencePolicy::PersistentOnly);
        assert_eq!(policy.resolve(None).unwrap(), PersistenceMode::Persistent);
        assert!(policy.resolve(Some(PersistenceMode::Temporary)).is_err());
    }

    for feature in [SwitchFeature::LrReverse, SwitchFeature::PromptToneMuted] {
        for track in [FirmwareTrack::V2Full, FirmwareTrack::V2Debug] {
            let policy = switch_persistence_policy_for_track(feature, track);
            assert_eq!(
                policy,
                SwitchPersistencePolicy::DualMode {
                    default_mode: PersistenceMode::Persistent
                }
            );
            assert_eq!(policy.resolve(None).unwrap(), PersistenceMode::Persistent);
            assert_eq!(
                policy.resolve(Some(PersistenceMode::Temporary)).unwrap(),
                PersistenceMode::Temporary
            );
        }
    }

    // 3. 配置类双模式开关（默认持久，可临时试听）。
    for feature in [
        SwitchFeature::AutoSleep,
        SwitchFeature::SleepTimeout,
        SwitchFeature::LedConfig,
        SwitchFeature::BootConfig,
        SwitchFeature::PeqBands,
        SwitchFeature::MultipointLabs,
        SwitchFeature::LrBalance,
    ] {
        for track in ALL_TRACKS {
            let policy = switch_persistence_policy_for_track(feature, track);
            assert_eq!(
                policy,
                SwitchPersistencePolicy::DualMode {
                    default_mode: PersistenceMode::Persistent
                }
            );
            assert!(policy.supports(PersistenceMode::Temporary));
            assert!(policy.supports(PersistenceMode::Persistent));
        }
    }

    // 4. 仅 RAM 临时态（严禁落盘）。
    for feature in [
        SwitchFeature::MonoDownmix,
        SwitchFeature::OffTimer,
        SwitchFeature::DebugAgentArm,
    ] {
        for track in ALL_TRACKS {
            let policy = switch_persistence_policy_for_track(feature, track);
            assert_eq!(policy, SwitchPersistencePolicy::TemporaryOnly);
            assert_eq!(policy.resolve(None).unwrap(), PersistenceMode::Temporary);
            assert!(policy.resolve(Some(PersistenceMode::Persistent)).is_err());
        }
    }

    // 5. 硬件恒定落盘态（严禁伪造临时态）。
    for feature in [
        SwitchFeature::InputSource,
        SwitchFeature::EqPreset,
        SwitchFeature::Ldac,
        SwitchFeature::PromptToneGaia,
    ] {
        for track in ALL_TRACKS {
            let policy = switch_persistence_policy_for_track(feature, track);
            assert_eq!(policy, SwitchPersistencePolicy::PersistentOnly);
            assert_eq!(policy.resolve(None).unwrap(), PersistenceMode::Persistent);
            assert!(policy.resolve(Some(PersistenceMode::Temporary)).is_err());
        }
    }

    // `switch_persistence_policy` 默认视图等价于 `V2Full`。
    assert_eq!(
        switch_persistence_policy(SwitchFeature::LrReverse),
        switch_persistence_policy_for_track(SwitchFeature::LrReverse, FirmwareTrack::V2Full)
    );
}

#[test]
fn device_capabilities_matrix_aligns_with_all_four_tracks() {
    let stock = DeviceCapabilities::for_track(FirmwareTrack::Stock125);
    assert_eq!(stock.max_peq_bands, 8);
    assert_eq!(stock.master_vol_max, MASTER_VOL_MAX_LEGACY);
    assert!(stock.has_stock_pre_gain_flash_wear_bug);
    assert!(stock.has_stock_off_timer_readback_bug);
    assert!(!stock.supports_uac_master_vol);
    assert!(!stock.supports_ble_gaia_f23);
    assert!(!stock.supports_ble_gaia_f31);

    let lite = DeviceCapabilities::for_track(FirmwareTrack::V2Lite);
    assert_eq!(lite.max_peq_bands, 8);
    assert_eq!(lite.master_vol_max, MASTER_VOL_MAX_LEGACY);
    assert!(!lite.has_stock_pre_gain_flash_wear_bug);
    assert!(lite.has_stock_off_timer_readback_bug);
    assert!(lite.supports_uac_master_vol);
    assert!(lite.supports_ble_gaia_f23);
    assert!(!lite.supports_ble_gaia_f31);
    assert!(!lite.supports_hid_snapshot);

    for track in [FirmwareTrack::V2Full, FirmwareTrack::V2Debug] {
        let caps = DeviceCapabilities::for_track(track);
        assert_eq!(caps.max_peq_bands, 18);
        // 未经在线探测前保守为 16 档，绝不对旧版 v2.0/v2.1 固件伪造 100 档能力。
        assert_eq!(caps.master_vol_max, MASTER_VOL_MAX_LEGACY);
        assert!(!caps.has_stock_pre_gain_flash_wear_bug);
        assert!(!caps.has_stock_off_timer_readback_bug);
        assert!(caps.supports_hid_snapshot);
        assert!(caps.supports_hid_boot_config);
        assert!(caps.supports_ble_gaia_f31);
    }

    assert_eq!(ProtocolInfo::default().peq_band_count, 8);
    assert_eq!(ProtocolInfo::default().peq_band_count_max, 18);
    assert_eq!(ProtocolInfo::default().master_vol_max, 16);
    assert_eq!(ProtocolInfo::default().master_vol_max_fine, 100);

    // master_volume_step_to_db 覆盖 16 档与 100 档以及异常 0 保护。
    assert!((master_volume_range_db(16) - 45.0).abs() < 1e-4);
    assert!((master_volume_range_db(100) - 50.0).abs() < 1e-4);
    assert!((master_volume_step_to_db(0, 16) - (-45.0)).abs() < 1e-4);
    assert!((master_volume_step_to_db(16, 16) - 0.0).abs() < 1e-4);
    assert!((master_volume_step_to_db(0, 100) - (-50.0)).abs() < 1e-4);
    assert!((master_volume_step_to_db(1, 100) - (-49.5)).abs() < 1e-4);
    assert!((master_volume_step_to_db(50, 100) - (-25.0)).abs() < 1e-4);
    assert!((master_volume_step_to_db(100, 100) - 0.0).abs() < 1e-4);
    assert!((master_volume_step_to_db(120, 100) - 0.0).abs() < 1e-4);
    assert!(master_volume_step_to_db(5, 0).is_finite());
}

#[test]
fn volume_command_boundary_validation_across_hid_and_gaia() {
    for delta in [-100_i8, -16, -1, 0, 1, 16, 100] {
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

    // 线协议校验拒绝超出 -100..=100 的相对步进；validate_for_max(16) 额外拒绝超出 -16..=16 的相对步进。
    for bad_delta in [-101_i8, 101, i8::MIN, i8::MAX] {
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
    for legacy_bad_delta in [-17_i8, 17, 50, -100] {
        let cmd = VolumeCommand::RelativeStep {
            delta: legacy_bad_delta,
            unmute_on_up: true,
        };
        assert!(cmd.validate().is_ok());
        assert!(matches!(
            cmd.validate_for_max(MASTER_VOL_MAX_LEGACY),
            Err(ProtocolError::InvalidParameter { field: "delta", .. })
        ));
    }
}

#[test]
fn volume_command_absolute_mute_and_device_max_validation() {
    for level in [0_u8, 16, 50, MASTER_VOL_MAX_FINE] {
        for persistence in [PersistenceMode::Temporary, PersistenceMode::Persistent] {
            let cmd = VolumeCommand::Absolute {
                level,
                mute: MuteAction::Toggle,
                persistence,
            };
            let f = hid::encode_master_vol_command(cmd).unwrap();
            assert_eq!(
                &f[..7],
                &[0x4B, 0x01, 0x24, 0x03, level, 2, persistence.as_u8()]
            );
            assert_eq!(hid::decode_volume_command_payload(&f[4..7]).unwrap(), cmd);
        }
    }

    assert!(matches!(
        VolumeCommand::Absolute {
            level: 17,
            mute: MuteAction::Unchanged,
            persistence: PersistenceMode::Temporary,
        }
        .validate_for_max(MASTER_VOL_MAX_LEGACY),
        Err(ProtocolError::InvalidParameter {
            field: "volume",
            ..
        })
    ));
    assert!(matches!(
        hid::encode_master_vol_command(VolumeCommand::Absolute {
            level: 101,
            mute: MuteAction::Unchanged,
            persistence: PersistenceMode::Temporary,
        }),
        Err(ProtocolError::InvalidParameter {
            field: "volume",
            ..
        })
    ));
    assert!(matches!(
        VolumeCommand::Absolute {
            level: 0,
            mute: MuteAction::Unchanged,
            persistence: PersistenceMode::Temporary,
        }
        .validate_for_max(0),
        Err(ProtocolError::InvalidParameter {
            field: "master_vol_max",
            ..
        })
    ));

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
fn debug_ring_event_exhaustive_roundtrip_and_led_mode_flags() {
    for b in 0_u8..=255 {
        let evt = DebugRingEvent::from_byte(b);
        assert_eq!(evt.as_byte(), b, "byte=0x{b:02X}");
    }
    assert_eq!(DebugRingEvent::from_byte(0x00), DebugRingEvent::Empty);
    assert_eq!(DebugRingEvent::from_byte(0xC1), DebugRingEvent::Ep0SetMute);
    assert_eq!(DebugRingEvent::from_byte(0xC2), DebugRingEvent::Ep0SetVol);
    assert_eq!(DebugRingEvent::from_byte(0xD0), DebugRingEvent::I2cRead);
    assert_eq!(DebugRingEvent::from_byte(0xDF), DebugRingEvent::I2cBlock);
    assert_eq!(DebugRingEvent::from_byte(0xE1), DebugRingEvent::Arm);
    assert_eq!(DebugRingEvent::from_byte(0xE2), DebugRingEvent::RamPeek);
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

    assert_eq!(LedMode::try_from(0).unwrap(), LedMode::Stock);
    assert_eq!(LedMode::try_from(1).unwrap(), LedMode::CustomRgb);
    assert_eq!(LedMode::try_from(2).unwrap(), LedMode::VuRhythm);
    assert!(LedMode::try_from(3).is_err());
    assert_eq!(LedMode::from_v2_flags(0x00).unwrap(), LedMode::Stock);
    assert_eq!(LedMode::from_v2_flags(0x04).unwrap(), LedMode::CustomRgb);
    assert_eq!(LedMode::from_v2_flags(0x40).unwrap(), LedMode::VuRhythm);
    assert!(LedMode::from_v2_flags(0x44).is_err());
    assert_eq!(LedMode::VuRhythm.apply_to_v2_flags(0x04), 0x40);
    assert_eq!(LedMode::CustomRgb.apply_to_v2_flags(0x40), 0x04);
    assert_eq!(LedMode::Stock.apply_to_v2_flags(0x44), 0x00);
}
