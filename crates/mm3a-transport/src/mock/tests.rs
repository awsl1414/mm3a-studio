//! `InMemoryMockTransport` 协议仿真与边界回归测试。

use mm3a_protocol::constants::{
    HID_DEBUG_SUBOP_ACM_I2C_READ, HID_DEBUG_SUBOP_ACM_I2C_WRITE, HID_REPORT_LEN, V2_DBG_EVT_ARM,
    V2_DBG_EVT_I2C_BLOCK, V2_DBG_EVT_I2C_READ, V2_DBG_EVT_I2C_WRITE, V2_DBG_EVT_PEEK,
};
use mm3a_protocol::{
    EqPreset, FilterType, FirmwareTrack, HidCommand, InputSource, MuteAction, PeqBand,
    PersistenceMode, V2_EXT_FLAG_BT_GAME_MODE, V2_EXT_FLAG_MULTIPOINT_LABS,
    V2_FLAG_BOOT_SOURCE_OVERRIDE, V2_FLAG_LR_REVERSE, V2_FLAG_PROMPT_TONE_MUTED,
    V2_FLAG_USB_KEEPALIVE, VolumeCommand, gaia, hid,
};

use super::InMemoryMockTransport;
use crate::traits::{BleTransport, GaiaTransport, HidTransport};

#[tokio::test]
async fn mock_transport_simulates_v21_hid_0x3b_0x3c_0x3d_and_f31() {
    let mock = InMemoryMockTransport::new(FirmwareTrack::V2Full);

    // HID 0x3C 游戏模式与一拖二（强制关闭 LDAC）
    mock.write_report(&hid::encode_bt_game_mode_write(true).unwrap())
        .await
        .unwrap();
    mock.write_report(&hid::encode_bt_game_mode_read().unwrap())
        .await
        .unwrap();
    let gm_rsp = mock.read_report(100).await.unwrap().unwrap();
    assert_eq!(
        hid::decode_bt_game_mode_response(&gm_rsp).unwrap(),
        (true, 60)
    );

    mock.write_report(&hid::encode_bt_enter_pairing().unwrap())
        .await
        .unwrap();
    mock.write_report(&hid::encode_bt_clear_pdl().unwrap())
        .await
        .unwrap();
    assert_eq!(mock.bt_pairing_trigger_count(), 1);
    assert_eq!(mock.bt_pdl_clear_count(), 1);

    mock.write_report(&hid::encode_bt_multipoint_labs_write(true, true).unwrap())
        .await
        .unwrap();
    mock.write_report(&hid::encode_bt_multipoint_labs_read().unwrap())
        .await
        .unwrap();
    let mp_rsp = mock.read_report(100).await.unwrap().unwrap();
    // 线协议第 3 载荷字节为 ldac_en（0=关，1=开），解码后返回 (multipoint_en=true, ldac_forced_off=true)。
    assert_eq!(mp_rsp[6], 0);
    assert_eq!(
        hid::decode_bt_multipoint_labs_response(&mp_rsp).unwrap(),
        (true, true)
    );

    // 验证 F16_SET_LDAC 更新模拟 ldac_enabled 并同步反映在 HID 0x26 与 GAIA F31 快照中。
    assert_ldac_snapshot_sync(&mock, false).await;
    assert_ldac_snapshot_sync(&mock, true).await;
    assert_ldac_snapshot_sync(&mock, false).await;

    // HID 0x3B VU 遥测应反映游戏模式=true、link_count=2、LDAC 关闭
    mock.write_report(&hid::encode_vu_telemetry_v21_read().unwrap())
        .await
        .unwrap();
    let vu = hid::decode_vu_telemetry_v21_response(&mock.read_report(100).await.unwrap().unwrap())
        .unwrap();
    assert_eq!(vu.bt_game_mode, Some(true));
    assert_eq!(vu.bt_latency_ms, Some(60));
    assert_eq!(vu.bt_link_count, Some(2));
    assert_eq!(vu.bt_codec, Some(2)); // AAC

    // HID 0x3D 0.05 dB L/R 平衡与一键单声道
    mock.write_report(&hid::encode_lr_balance_write(-1.5, -0.25, true).unwrap())
        .await
        .unwrap();
    mock.write_report(&hid::encode_lr_balance_read().unwrap())
        .await
        .unwrap();
    let (l_db, r_db) =
        hid::decode_lr_balance_response(&mock.read_report(100).await.unwrap().unwrap()).unwrap();
    assert!((l_db - (-1.5)).abs() < 1e-4);
    assert!((r_db - (-0.25)).abs() < 1e-4);

    mock.write_report(&hid::encode_mono_downmix_write(true).unwrap())
        .await
        .unwrap();
    mock.write_report(&hid::encode_mono_downmix_read().unwrap())
        .await
        .unwrap();
    assert!(
        hid::decode_mono_downmix_response(&mock.read_report(100).await.unwrap().unwrap()).unwrap()
    );

    // GAIA F31 op 0x0A..0x0F 往返
    GaiaTransport::write_gaia(&mock, &gaia::f31_get_vu_telemetry())
        .await
        .unwrap();
    let f31_vu = GaiaTransport::read_gaia_notification(&mock, 100)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(gaia::decode_f31_vu_telemetry_response(&f31_vu).unwrap(), vu);

    GaiaTransport::write_gaia(&mock, &gaia::f31_set_mono_downmix(false).unwrap())
        .await
        .unwrap();
    let f31_mono = GaiaTransport::read_gaia_notification(&mock, 100)
        .await
        .unwrap()
        .unwrap();
    assert!(!gaia::decode_f31_mono_downmix_response(&f31_mono).unwrap());
}

async fn assert_ldac_snapshot_sync(mock: &InMemoryMockTransport, expected: bool) {
    GaiaTransport::write_gaia(mock, &gaia::f16_set_ldac(expected))
        .await
        .unwrap();
    let _ = GaiaTransport::read_gaia_notification(mock, 100)
        .await
        .unwrap();
    mock.write_report(&hid::encode_status_snapshot_read(0).unwrap())
        .await
        .unwrap();
    let hid_snap =
        hid::decode_status_snapshot_response(&mock.read_report(100).await.unwrap().unwrap(), "v2")
            .unwrap();
    assert_eq!(hid_snap.ldac_hires, expected);
    GaiaTransport::write_gaia(mock, &gaia::f31_get_compact_snapshot())
        .await
        .unwrap();
    let ble_snap = gaia::decode_f31_compact_snapshot_response(
        &GaiaTransport::read_gaia_notification(mock, 100)
            .await
            .unwrap()
            .unwrap(),
        "v2",
    )
    .unwrap();
    assert_eq!(ble_snap.ldac_hires, expected);
}

#[tokio::test]
async fn mock_transport_simulates_volume_commands_and_nvram_persistence() {
    let mock = InMemoryMockTransport::new(FirmwareTrack::V2Full);
    assert_eq!(mock.nvram_write_count(), 0);

    mock.write_report(
        &hid::encode_master_vol_command(VolumeCommand::RelativeStep {
            delta: 3,
            unmute_on_up: true,
        })
        .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(read_master_vol(&mock).await, (13, false));
    assert_eq!(mock.nvram_write_count(), 0);

    mock.write_report(
        &hid::encode_master_vol_command(VolumeCommand::MuteOnly(MuteAction::Toggle)).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(read_master_vol(&mock).await, (13, true));

    mock.write_report(
        &hid::encode_master_vol_command(VolumeCommand::RelativeStep {
            delta: 1,
            unmute_on_up: true,
        })
        .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(read_master_vol(&mock).await, (14, false));

    // 临时设置 LR 反转（persist=0）-> 不增加 NVRAM 写入，模拟重启后恢复 false
    mock.write_report(
        &hid::encode_lr_reverse_write_with_persistence(true, PersistenceMode::Temporary).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(mock.nvram_write_count(), 0);

    // 持久设置主音量=7 且静音（persist=1）-> 写入原厂 Page 0 0x04（nvram_master_vol），静音态绝不持久化
    mock.write_report(
        &hid::encode_master_vol_command(VolumeCommand::Absolute {
            level: 7,
            mute: MuteAction::Mute,
            persistence: PersistenceMode::Persistent,
        })
        .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(mock.nvram_write_count(), 1);
    assert_eq!(mock.nvram_master_vol(), Some(7));

    mock.simulate_reboot();
    mock.write_report(&hid::encode_hid_read(HidCommand::LrReverse, &[]).unwrap())
        .await
        .unwrap();
    assert!(
        !hid::decode_lr_reverse_v2_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap()
    );
    let (vol_after, muted_after) = read_master_vol(&mock).await;
    assert_eq!(vol_after, 7);
    assert!(!muted_after, "重启后静音态必须恒为 false（D-01/D-15）");

    // v2.2 默认 100 档精细音量：支持 0..=100 绝对设定与 -100..=+100 相对步进，并通过 HID 0x24 / 0x26 page=1 / F31 op 0x07 广播能力位。
    mock.write_report(
        &hid::encode_master_vol_command(VolumeCommand::Absolute {
            level: 85,
            mute: MuteAction::Unmute,
            persistence: PersistenceMode::Temporary,
        })
        .unwrap(),
    )
    .await
    .unwrap();
    mock.write_report(&hid::encode_hid_read(HidCommand::MasterVol, &[]).unwrap())
        .await
        .unwrap();
    let (v100, m100, max100) =
        hid::decode_master_vol_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap();
    assert_eq!((v100, m100, max100), (85, false, 100));

    // 旧版 16 档模拟固件（with_master_vol_max(16)）：HID 0x24 报 max=16 且拒收 level > 16。
    let legacy = InMemoryMockTransport::new(FirmwareTrack::V2Full).with_master_vol_max(16);
    legacy
        .write_report(
            &hid::encode_master_vol_command(VolumeCommand::Absolute {
                level: 50,
                mute: MuteAction::Unmute,
                persistence: PersistenceMode::Temporary,
            })
            .unwrap(),
        )
        .await
        .unwrap();
    legacy
        .write_report(&hid::encode_hid_read(HidCommand::MasterVol, &[]).unwrap())
        .await
        .unwrap();
    let (v16, _, max16) =
        hid::decode_master_vol_response(&legacy.read_report(50).await.unwrap().unwrap()).unwrap();
    assert_eq!((v16, max16), (10, 16));
}

async fn read_master_vol(mock: &InMemoryMockTransport) -> (u8, bool) {
    mock.write_report(&hid::encode_hid_read(HidCommand::MasterVol, &[]).unwrap())
        .await
        .unwrap();
    let (vol, muted, _) =
        hid::decode_master_vol_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap();
    (vol, muted)
}

#[tokio::test]
async fn mock_transport_simulates_0x3e_arming_ring_log_and_ram_peek() {
    let dbg_mock = InMemoryMockTransport::new(FirmwareTrack::V2Debug);
    assert!(!dbg_mock.debug_agent_armed());
    dbg_mock
        .write_report(&hid::encode_debug_agent_ram_peek(0x0002_BBE0, 16).unwrap())
        .await
        .unwrap();
    assert_eq!(dbg_mock.read_report(50).await.unwrap(), None);

    dbg_mock
        .write_report(&hid::encode_debug_agent_arm_write(true).unwrap())
        .await
        .unwrap();
    assert!(dbg_mock.debug_agent_armed());
    dbg_mock
        .write_report(&hid::encode_debug_agent_ring_log_push(0x5A).unwrap())
        .await
        .unwrap();
    dbg_mock
        .write_report(&hid::encode_debug_agent_ring_log_read().unwrap())
        .await
        .unwrap();
    let ring = hid::decode_debug_agent_ring_log_response(
        &dbg_mock.read_report(50).await.unwrap().unwrap(),
    )
    .unwrap();
    assert_eq!(ring.head, 2);
    assert_eq!(ring.entries[0], V2_DBG_EVT_ARM);
    assert_eq!(ring.entries[1], 0x5A);

    dbg_mock
        .write_report(&hid::encode_debug_agent_ram_peek(0x0002_BBF0, 16).unwrap())
        .await
        .unwrap();
    let peek = hid::decode_debug_agent_ram_peek_response(
        &dbg_mock.read_report(50).await.unwrap().unwrap(),
        16,
    )
    .unwrap();
    assert_eq!(peek[4], 1); // 0x2BBF4 == v2_debug_armed == 1
    let (head_after_peek, entries_after_peek) = dbg_mock.debug_ring_log();
    assert_eq!(head_after_peek, 3);
    assert_eq!(entries_after_peek[2], V2_DBG_EVT_PEEK);
}

#[tokio::test]
async fn mock_d15_ext_flags_and_short_f31() {
    let mock = InMemoryMockTransport::new(FirmwareTrack::V2Debug);

    // ② r1_block[17] (0x2BBF1) 映射 v2_ext_flags，而非 muted
    mock.write_report(
        &hid::encode_bt_game_mode_write_with_persistence(true, PersistenceMode::Persistent)
            .unwrap(),
    )
    .await
    .unwrap();
    mock.write_report(
        &hid::encode_bt_multipoint_labs_write_with_persistence(
            true,
            true,
            PersistenceMode::Persistent,
        )
        .unwrap(),
    )
    .await
    .unwrap();
    mock.write_report(&hid::encode_debug_agent_arm_write(true).unwrap())
        .await
        .unwrap();
    mock.write_report(&hid::encode_debug_agent_ram_peek(0x0002_BBF1, 1).unwrap())
        .await
        .unwrap();
    let ext_flags_byte =
        hid::decode_debug_agent_ram_peek_response(&mock.read_report(50).await.unwrap().unwrap(), 1)
            .unwrap();
    assert_eq!(
        ext_flags_byte,
        vec![V2_EXT_FLAG_MULTIPOINT_LABS | V2_EXT_FLAG_BT_GAME_MODE]
    );

    // ③ F31 op 0x02 支持 6 B [en, persist] 短格式（persist=0 不增加 NVRAM 写入）
    let nv_before = mock.nvram_write_count();
    BleTransport::write_gaia(&mock, &[0x00, 0x1D, 0x3E, 0x02, 0x01, 0x00])
        .await
        .unwrap();
    let rsp6 = BleTransport::read_gaia_notification(&mock, 50)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        gaia::decode_f31_auto_sleep_response(&rsp6).unwrap(),
        (true, 0)
    );
    assert_eq!(mock.nvram_write_count(), nv_before);

    // ④ HID 0x3D sub 1 (LEN=5) 与 F31 op 0x0F sub 1 (9 B) 省略 persist 默认 0
    let hid_bal_5b =
        hid::encode_hid_write(HidCommand::AcousticCalib, &[0x01, 20, 0, 10, 0]).unwrap();
    mock.write_report(&hid_bal_5b).await.unwrap();
    assert_eq!(mock.nvram_write_count(), nv_before);
    mock.write_report(&hid::encode_lr_balance_read().unwrap())
        .await
        .unwrap();
    let (l_db, r_db) =
        hid::decode_lr_balance_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap();
    assert!((l_db - (-1.0)).abs() < 1e-4);
    assert!((r_db - (-0.5)).abs() < 1e-4);

    BleTransport::write_gaia(&mock, &[0x00, 0x1D, 0x3E, 0x0F, 0x01, 40, 0, 0, 0])
        .await
        .unwrap();
    let bal9_rsp = BleTransport::read_gaia_notification(&mock, 50)
        .await
        .unwrap()
        .unwrap();
    let (l2, r2) = gaia::decode_f31_lr_balance_response(&bal9_rsp).unwrap();
    assert!((l2 - (-2.0)).abs() < 1e-4);
    assert!((r2 - 0.0).abs() < 1e-4);
    assert_eq!(mock.nvram_write_count(), nv_before);
}

#[tokio::test]
async fn mock_d15_c10_guardrails_block_and_allow() {
    let mock = InMemoryMockTransport::new(FirmwareTrack::V2Debug);
    mock.write_report(&hid::encode_debug_agent_arm_write(true).unwrap())
        .await
        .unwrap();

    // ⑤ C10 固件护栏：reg==0x00 页切换、Page 0x05..=0x09 与 DRC/平衡违例全拦截并推 0xDF
    for (page, reg, data) in [
        (0x00_u8, 0x00_u8, &[0x05_u8, 0xAA, 0xBB][..]),
        (0x04, 0x00, &[0x06]),
        (0x05, 0x00, &[0x12]),
        (0x04, 0x8C, &[0x01]),
        (0x0A, 0x00, &[0x01]),
        (0x0C, 0xD4, &[0x01]),
        (0x0D, 0x10, &[0x01]),
        (0x0E, 0x27, &[0x01]),
        (0x04, 0x7C, &[0x00, 0x80, 0x00, 0x00]),
        (
            0x04,
            0x7C,
            &[0x00, 0x90, 0x00, 0x00, 0x00, 0x90, 0x00, 0x00],
        ),
        (
            0x04,
            0x7C,
            &[0x00, 0x80, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00],
        ),
    ] {
        let mut payload = vec![
            HID_DEBUG_SUBOP_ACM_I2C_WRITE,
            0x58,
            page,
            reg,
            u8::try_from(data.len()).unwrap(),
        ];
        payload.extend_from_slice(data);
        mock.write_report(&hid::encode_hid_write(HidCommand::AcousticCalib, &payload).unwrap())
            .await
            .unwrap();
        let (h, log) = mock.debug_ring_log();
        assert_eq!(
            log[(usize::from(h) + 4) % 5],
            V2_DBG_EVT_I2C_BLOCK,
            "C10 Mock 护栏必须拦截 Page 0x{page:02X}:0x{reg:02X}"
        );
    }

    // 合法原子 8 B 等幅 <= 0 dB 平衡写与 Page 0x00:0x0F 读写必须放行
    let ok_bal = hid::encode_hid_write(
        HidCommand::AcousticCalib,
        &[
            HID_DEBUG_SUBOP_ACM_I2C_WRITE,
            0x58,
            0x04,
            0x7C,
            8,
            0x00,
            0x80,
            0x00,
            0x00,
            0x00,
            0x80,
            0x00,
            0x00,
        ],
    )
    .unwrap();
    mock.write_report(&ok_bal).await.unwrap();
    let (h_bal, log_bal) = mock.debug_ring_log();
    assert_eq!(log_bal[(usize::from(h_bal) + 4) % 5], V2_DBG_EVT_I2C_WRITE);

    let ok_p00 = hid::encode_hid_write(
        HidCommand::AcousticCalib,
        &[HID_DEBUG_SUBOP_ACM_I2C_WRITE, 0x58, 0x00, 0x0F, 1, 0xCF],
    )
    .unwrap();
    mock.write_report(&ok_p00).await.unwrap();
    let (h2, log2) = mock.debug_ring_log();
    assert_eq!(log2[(usize::from(h2) + 4) % 5], V2_DBG_EVT_I2C_WRITE);

    let rd_p00 = hid::encode_hid_read(
        HidCommand::AcousticCalib,
        &[HID_DEBUG_SUBOP_ACM_I2C_READ, 0x58, 0x00, 0x0F, 1],
    )
    .unwrap();
    mock.write_report(&rd_p00).await.unwrap();
    let _ = mock.read_report(50).await.unwrap().unwrap();
    let (h3, log3) = mock.debug_ring_log();
    assert_eq!(log3[(usize::from(h3) + 4) % 5], V2_DBG_EVT_I2C_READ);
}

#[tokio::test]
async fn mock_d15_off_timer_boot_config_and_reserved_bit_guard() {
    let mock = InMemoryMockTransport::new(FirmwareTrack::V2Debug);

    let nv_before_off = mock.nvram_write_count();
    mock.write_report(&hid::encode_off_timer_write(true, 45).unwrap())
        .await
        .unwrap();
    assert_eq!(mock.nvram_write_count(), nv_before_off);
    mock.write_report(&hid::encode_hid_read(HidCommand::OffTimer, &[]).unwrap())
        .await
        .unwrap();
    assert_eq!(
        hid::decode_off_timer_response(
            &mock.read_report(50).await.unwrap().unwrap(),
            FirmwareTrack::V2Debug
        )
        .unwrap(),
        (true, 45)
    );

    let boot_1b =
        hid::encode_hid_write(HidCommand::BootConfig, &[InputSource::Optical.as_u8()]).unwrap();
    mock.write_report(&boot_1b).await.unwrap();
    mock.write_report(&hid::encode_boot_config_read().unwrap())
        .await
        .unwrap();
    let b1 =
        hid::decode_boot_config_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap();
    assert_eq!(b1.boot_default_source, Some(InputSource::Optical));
    assert_ne!(b1.v2_flags & V2_FLAG_BOOT_SOURCE_OVERRIDE, 0);

    let flags = V2_FLAG_LR_REVERSE | V2_FLAG_PROMPT_TONE_MUTED | V2_FLAG_USB_KEEPALIVE;
    let boot_all_flags = hid::encode_boot_config_write_with_persistence(
        None,
        flags,
        flags,
        PersistenceMode::Temporary,
    )
    .unwrap();
    mock.write_report(&boot_all_flags).await.unwrap();
    mock.write_report(&hid::encode_boot_config_read().unwrap())
        .await
        .unwrap();
    let b2 =
        hid::decode_boot_config_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap();
    assert_eq!(b2.boot_default_source, None);
    assert_eq!(b2.v2_flags & V2_FLAG_BOOT_SOURCE_OVERRIDE, 0);
    assert_ne!(b2.v2_flags & V2_FLAG_LR_REVERSE, 0);
    assert!(b2.prompt_tone_muted);
    assert!(b2.usb_keepalive_enabled());

    // HID 0x29 与 GAIA F31 op 0x09 置位保留 bit7 (0x80) 必须零副作用拒收
    let nvram_before = mock.nvram_write_count();
    for (mask, val) in [(0x80_u8, 0x80_u8), (0xFF, 0x80), (0x80, 0x00)] {
        let raw_hid = hid::encode_hid_write(
            HidCommand::BootConfig,
            &[InputSource::Optical.as_u8(), mask, val, 1],
        )
        .unwrap();
        mock.write_report(&raw_hid).await.unwrap();

        let raw_gaia = [
            0x00,
            0x1D,
            0x3E,
            0x09,
            InputSource::Optical.as_u8(),
            mask,
            val,
            1,
        ];
        BleTransport::write_gaia(&mock, &raw_gaia).await.unwrap();
        let rsp = BleTransport::read_gaia_notification(&mock, 50)
            .await
            .unwrap()
            .expect("F31 op 0x09 bit7 应返回错误帧");
        assert_eq!(rsp, vec![0x00, 0x1D, 0x3F, 0x89, 0x05]);
    }
    assert_eq!(mock.nvram_write_count(), nvram_before);
    mock.write_report(&hid::encode_boot_config_read().unwrap())
        .await
        .unwrap();
    let b3 =
        hid::decode_boot_config_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap();
    assert_eq!(b3.boot_default_source, None);
    assert_eq!(b3.v2_flags, b2.v2_flags);
}

#[tokio::test]
async fn mock_hid_rejects_invalid_peq_filter_positive_pregain_and_bad_sleep_timeout() {
    let mock = InMemoryMockTransport::new(FirmwareTrack::V2Full);

    // 1. 无效 FilterType 不得提前把 eq_preset 污染为 CustomPeq。
    let mut bad_peq = [0_u8; HID_REPORT_LEN];
    bad_peq[0] = 0x4B;
    bad_peq[1] = 0x01;
    bad_peq[2] = HidCommand::PeqBand.as_u8();
    bad_peq[3] = 11;
    bad_peq[5] = 0; // band 0
    bad_peq[6] = 0; // apply_now = 0
    bad_peq[14] = 0xFE; // invalid FilterType
    mock.write_report(&bad_peq).await.unwrap();
    mock.write_report(&hid::encode_hid_read(HidCommand::EqActive, &[]).unwrap())
        .await
        .unwrap();
    assert_eq!(
        hid::decode_eq_active_response(&mock.read_report(50).await.unwrap().unwrap()).unwrap(),
        EqPreset::Monitor
    );

    // 2. 正值原始 PRE_GAIN 写帧不得写入状态。
    let raw_pos_pg = hid::encode_hid_write(HidCommand::PreGain, &256_i16.to_le_bytes()).unwrap();
    mock.write_report(&raw_pos_pg).await.unwrap();
    assert_eq!(mock.current_pre_gain_60th(), 0);

    // 3. 越界原始 SLEEP_TIMEOUT 写帧（非 0 且不在 60..=7200 或 persist > 1）不得落盘。
    let raw_bad_tmo =
        hid::encode_hid_write(HidCommand::SleepTimeout, &10_u16.to_le_bytes()).unwrap();
    mock.write_report(&raw_bad_tmo).await.unwrap();
    let raw_bad_persist =
        hid::encode_hid_write(HidCommand::SleepTimeout, &[0x3C, 0x00, 0x02]).unwrap();
    mock.write_report(&raw_bad_persist).await.unwrap();
    assert_eq!(mock.nvram_write_count(), 0);

    // 4. v2-full 18 段 PEQ 经 F5 写入/回读与 F31 op 0x10 刷盘重启后保持一致。
    let band17 = PeqBand {
        index: 17,
        freq_hz: 12_000,
        q: 1.5,
        gain_db: -3.0,
        filter_type: FilterType::Peaking,
    };
    BleTransport::write_gaia(
        &mock,
        &gaia::f5_set_peq_band_ext(&band17, -3.5, false).unwrap(),
    )
    .await
    .unwrap();
    BleTransport::write_gaia(&mock, &gaia::f31_eq_save_flash())
        .await
        .unwrap();
    let save_rsp = BleTransport::read_gaia_notification(&mock, 50)
        .await
        .unwrap()
        .unwrap();
    gaia::decode_f31_eq_save_flash_response(&save_rsp).unwrap();
    mock.simulate_reboot();

    BleTransport::write_gaia(&mock, &gaia::f5_get_peq_page(1).unwrap())
        .await
        .unwrap();
    let p1_rsp = BleTransport::read_gaia_notification(&mock, 50)
        .await
        .unwrap()
        .unwrap();
    let (pg, ext_bands) = gaia::decode_f5_peq_ext_response(&p1_rsp).unwrap();
    assert!((pg - (-3.5)).abs() < 0.05);
    assert_eq!(ext_bands[9].index, 17);
    assert_eq!(ext_bands[9].freq_hz, 12_000);
    assert!((ext_bands[9].gain_db - (-3.0)).abs() < 0.05);
}
