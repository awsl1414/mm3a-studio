//! `mm3a-transport` 独立黑盒集成测试：`InMemoryMockTransport` 通道读写、断连/切轨、
//! `WebHID` 串包与短包/损坏报告描述符显式错误处理。

#![cfg(feature = "mock")]

use mm3a_protocol::constants::{
    GAIA_SERVICE_UUID, HID_OP_READ, HID_REPORT_ID, HID_REPORT_LEN, OTA_SERVICE_UUID,
};
use mm3a_protocol::{FirmwareTrack, HidCommand, InputSource, ProtocolError, gaia, hid};
use mm3a_transport::{
    BleTransport, GaiaTransport, HidTransport, InMemoryMockTransport, TransportError,
};

#[tokio::test]
async fn mock_hid_channel_roundtrips_snapshot_across_v2_tracks_and_drains_stale_reports() {
    let stale_frame = [0x4B_u8; HID_REPORT_LEN];
    let mock = InMemoryMockTransport::new(FirmwareTrack::V2Full);
    mock.push_stale_hid_report(stale_frame);
    mock.push_stale_hid_report(stale_frame);

    let drained = HidTransport::drain_stale_reports(&mock, 8)
        .await
        .expect("排空陈旧报告不应报错");
    assert_eq!(drained, 2);

    let req = hid::encode_status_snapshot_read(0).expect("编码快照请求应成功");
    HidTransport::write_report(&mock, &req)
        .await
        .expect("写入 HID 快照请求应成功");
    let rsp = HidTransport::read_report(&mock, 100)
        .await
        .expect("读取 HID 快照响应不应出错")
        .expect("Mock 必须返回快照响应帧");
    let snap = hid::decode_status_snapshot_response(&rsp, "1.2.5-v2-full")
        .expect("快照响应应符合协议格式");
    assert_eq!(snap.track, FirmwareTrack::V2Full);
    assert_eq!(mock.hid_tx_log(), vec![req]);

    // 切换至另一固件轨实例后能力探针返回对应轨道。
    for track in [
        FirmwareTrack::Stock125,
        FirmwareTrack::V2Lite,
        FirmwareTrack::V2Debug,
    ] {
        let switched = InMemoryMockTransport::new(track);
        let probe_req = hid::encode_status_snapshot_read(0).expect("编码快照请求应成功");
        HidTransport::write_report(&switched, &probe_req)
            .await
            .expect("写入 HID 请求应成功");
        let probe_rsp = HidTransport::read_report(&switched, 100)
            .await
            .expect("读取不应报错");
        match track {
            FirmwareTrack::V2Debug => {
                let frame = probe_rsp.expect("v2-debug 必须回传快照帧");
                let decoded = hid::decode_status_snapshot_response(&frame, "1.2.5-v2-debug")
                    .expect("v2-debug 快照解码应成功");
                assert_eq!(decoded.track, FirmwareTrack::V2Debug);
            }
            FirmwareTrack::Stock125 | FirmwareTrack::V2Lite => {
                // 原厂与 v2-lite 不支持 HID 0x26 原子快照。
                assert!(probe_rsp.is_none());
            }
            FirmwareTrack::V2Full => unreachable!(),
        }
    }
}

#[tokio::test]
async fn mock_ble_and_gaia_channels_roundtrip_and_propagate_disconnect_errors() {
    let mock = InMemoryMockTransport::new(FirmwareTrack::V2Full).with_negotiated_mtu(185);
    assert!(BleTransport::is_connected(&mock));
    assert_eq!(BleTransport::negotiated_mtu(&mock), 185);
    assert_eq!(GaiaTransport::max_rx_payload_len(&mock), 20);
    assert_eq!(GaiaTransport::negotiated_mtu(&mock), 185);

    // 验证 BLE 身份包含目标服务 UUID。
    let id = BleTransport::identity(&mock).expect("默认 Mock 应具备 BLE 身份");
    assert!(id.service_uuids.iter().any(|u| u == GAIA_SERVICE_UUID));
    assert!(id.service_uuids.iter().any(|u| u == OTA_SERVICE_UUID));

    // 通过 GaiaTransport 读写 F23 当前输入源。
    let get_src = gaia::f23_get_input_source();
    GaiaTransport::write_gaia(&mock, &get_src)
        .await
        .expect("GAIA 写入应成功");
    let rsp = GaiaTransport::read_gaia_notification(&mock, 100)
        .await
        .expect("GAIA 读取不应出错")
        .expect("应返回 F23 响应");
    assert_eq!(
        gaia::decode_f23_input_source_response(&rsp).expect("F23 解码应成功"),
        InputSource::Usb
    );

    // 断连后所有读写通道都必须显式透传 TransportError::Disconnected。
    BleTransport::disconnect(&mock)
        .await
        .expect("断连调用应幂等成功");
    assert!(!BleTransport::is_connected(&mock));
    assert_eq!(
        BleTransport::write_gaia(&mock, &get_src).await,
        Err(TransportError::Disconnected)
    );
    assert_eq!(
        BleTransport::read_gaia_notification(&mock, 10).await,
        Err(TransportError::Disconnected)
    );
    assert_eq!(
        BleTransport::write_ota(&mock, &[0x01, 0x02]).await,
        Err(TransportError::Disconnected)
    );
    assert_eq!(
        BleTransport::read_ota_notification(&mock, 10).await,
        Err(TransportError::Disconnected)
    );

    // 开启 GAIA 超时注入后返回 Ok(None) 而非伪造成功帧。
    let timeout_mock = InMemoryMockTransport::new(FirmwareTrack::V2Lite);
    timeout_mock.set_ble_gaia_timeout(true);
    BleTransport::write_gaia(&timeout_mock, &gaia::f23_get_input_source())
        .await
        .expect("写入本身应成功");
    assert_eq!(
        BleTransport::read_gaia_notification(&timeout_mock, 10).await,
        Ok(None)
    );
}

#[tokio::test]
async fn webhid_collision_and_short_packet_surface_explicit_errors() {
    let mock = InMemoryMockTransport::new(FirmwareTrack::V2Full);
    // 构造一条错误命令号（0x24 MasterVol）的串包响应，注入到 PreGain (0x23) 读取请求上。
    let mut collided = [0u8; HID_REPORT_LEN];
    collided[0] = HID_REPORT_ID;
    collided[1] = HID_OP_READ;
    collided[2] = HidCommand::MasterVol as u8;
    collided[3] = 1;
    collided[4] = 10;
    mock.inject_hid_collision(HidCommand::PreGain as u8, collided);

    let req = hid::encode_hid_read(HidCommand::PreGain, &[]).expect("编码 PreGain 读取请求应成功");
    HidTransport::write_report(&mock, &req)
        .await
        .expect("写入应成功");
    let rsp = HidTransport::read_report(&mock, 100)
        .await
        .expect("读取不应吞错")
        .expect("应返回被注入的串包帧");
    let mismatch_err = hid::decode_pre_gain_response(&rsp).expect_err("串包帧必须显式解码报错");
    assert!(matches!(
        mismatch_err,
        ProtocolError::HidResponseMismatch {
            expected_cmd,
            actual_cmd,
            ..
        } if expected_cmd == HidCommand::PreGain as u8 && actual_cmd == HidCommand::MasterVol as u8
    ));

    // 短包 / 截断载荷必须被严格解码器显式拒收。
    let mut short_frame = [0u8; HID_REPORT_LEN];
    short_frame[0] = HID_REPORT_ID;
    short_frame[1] = HID_OP_READ;
    short_frame[2] = HidCommand::PreGain as u8;
    short_frame[3] = 1; // 期望 2 字节 Q8.8，实际仅 1 字节。
    mock.push_stale_hid_report(short_frame);
    let read_short = HidTransport::read_report(&mock, 50)
        .await
        .expect("读取不应吞错")
        .expect("应返回注入的短包帧");
    let short_err = hid::decode_pre_gain_response(&read_short).expect_err("短包帧必须显式报错");
    assert!(matches!(
        short_err,
        ProtocolError::HidResponseMismatch { .. }
    ));

    // 无效报告 ID 同样必须显式报错。
    let bad_report = [0x00_u8; HID_REPORT_LEN];
    assert!(hid::decode_pre_gain_response(&bad_report).is_err());
}

#[cfg(feature = "native-hid")]
#[test]
fn hid_report_descriptor_parser_rejects_short_or_corrupted_descriptors() {
    use mm3a_transport::report_descriptor_has_report_4b;

    assert!(!report_descriptor_has_report_4b(&[]));
    // 截断的 Global Report ID item（声明 1 字节但缺失数据）。
    assert!(!report_descriptor_has_report_4b(&[0x85]));
    // 截断的 Long Item 头部。
    assert!(!report_descriptor_has_report_4b(&[0xFE, 0x02]));
    // 其他 Item 载荷中巧合出现 [0x85, 0x4B] 不得误判为匹配。
    assert!(!report_descriptor_has_report_4b(&[0x06, 0x85, 0x4B]));
    // 合法 Global Report ID 0x4B。
    assert!(report_descriptor_has_report_4b(&[0x85, 0x4B]));
}
