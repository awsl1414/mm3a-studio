//! `FirmwareBuildInfo` 编解码单元测试（USB `HID 0x26 page=1` 与 BLE/SPP `GAIA F23 op 0x03`）。

use mm3a_protocol::constants::{
    GAIA_ERR_INVALID_PARAMETER, GAIA_ERR_NOT_SUPPORTED, HID_CAP_FINE_VOL_100, HID_OP_READ,
    HID_REPORT_ID, HID_REPORT_LEN, HID_SNAPSHOT_PAGE_VU, HID_SNAPSHOT_PAYLOAD_LEN,
    V2_COMPAT_FLAG_DEBUG_AGENT, V2_COMPAT_FLAG_FINE_VOL_100, V2_COMPAT_FLAG_PEQ_18BAND,
    V2_PROFILE_ID_DEBUG, V2_PROFILE_ID_FULL, V2_PROFILE_ID_LITE, V2_SNAPSHOT_PAGE1_MAGIC,
};
use mm3a_protocol::gaia::{
    GaiaFeature, GaiaPdu, decode_f23_build_info_response, f23_get_build_info, gaia_ops,
};
use mm3a_protocol::hid::{decode_hid26_p1_build_info, decode_vu_telemetry_response};
use mm3a_protocol::{FirmwareBuildInfo, FirmwareTrack, HidCommand, ProtocolError};

fn make_hid26_p1_frame(
    max_peq: u8,
    cap_lo: u8,
    vol_max: u8,
    build_rev: u16,
    profile_id: u8,
) -> [u8; HID_REPORT_LEN] {
    let mut buf = [0_u8; HID_REPORT_LEN];
    buf[0] = HID_REPORT_ID;
    buf[1] = HID_OP_READ;
    buf[2] = HidCommand::StatusSnapshot.as_u8();
    buf[3] = HID_SNAPSHOT_PAYLOAD_LEN;
    buf[4] = V2_SNAPSHOT_PAGE1_MAGIC;
    buf[5] = HID_SNAPSHOT_PAGE_VU;
    buf[4 + 11] = max_peq;
    buf[4 + 12] = cap_lo;
    buf[4 + 13] = vol_max;
    let rev_bytes = build_rev.to_le_bytes();
    buf[4 + 14] = rev_bytes[0];
    buf[4 + 15] = rev_bytes[1];
    buf[4 + 16] = profile_id;
    buf
}

#[test]
fn gaia_f23_build_info_request_and_response_roundtrip_all_profiles() {
    let req = f23_get_build_info();
    assert_eq!(req, vec![0x00, 0x1D, 0x2E, gaia_ops::F23_GET_BUILD_INFO]);

    let cases = [
        (
            V2_PROFILE_ID_LITE,
            2_u16,
            V2_COMPAT_FLAG_FINE_VOL_100,
            FirmwareTrack::V2Lite,
            false,
            true,
            false,
        ),
        (
            V2_PROFILE_ID_FULL,
            2_u16,
            V2_COMPAT_FLAG_PEQ_18BAND | V2_COMPAT_FLAG_FINE_VOL_100,
            FirmwareTrack::V2Full,
            true,
            true,
            false,
        ),
        (
            V2_PROFILE_ID_DEBUG,
            0x0102_u16,
            V2_COMPAT_FLAG_PEQ_18BAND | V2_COMPAT_FLAG_FINE_VOL_100 | V2_COMPAT_FLAG_DEBUG_AGENT,
            FirmwareTrack::V2Debug,
            true,
            true,
            true,
        ),
    ];

    for (pid, rev, flags, track, has_peq18, has_fine_vol, has_debug) in cases {
        let rev_le = rev.to_le_bytes();
        let rsp = [
            0x00,
            0x1D,
            GaiaFeature::AudioResource.response_byte(),
            gaia_ops::F23_GET_BUILD_INFO,
            pid,
            rev_le[0],
            rev_le[1],
            flags,
        ];
        let info = decode_f23_build_info_response(&rsp).unwrap();
        assert_eq!(
            info,
            FirmwareBuildInfo {
                track,
                build_revision: rev,
                compat_flags: flags,
            }
        );
        assert_eq!(info.supports_peq_18band(), has_peq18);
        assert_eq!(info.supports_fine_vol_100(), has_fine_vol);
        assert_eq!(info.supports_debug_agent(), has_debug);

        // Classic RFCOMM 封包往返同样一致。
        let rfcomm = GaiaPdu::decode_ble(&rsp).unwrap().encode_rfcomm(4).unwrap();
        let (ver, decoded_pdu) = GaiaPdu::decode_rfcomm(&rfcomm).unwrap();
        assert_eq!(ver, 4);
        let raw_inner = decoded_pdu.encode_ble().unwrap();
        assert_eq!(decode_f23_build_info_response(&raw_inner).unwrap(), info);
    }
}

#[test]
fn gaia_f23_build_info_rejects_errors_and_malformed_payloads() {
    // 旧版固件不支持 op 0x03 -> 00 1D 2F 83 01
    let err_unsupported = [0x00, 0x1D, 0x2F, 0x83, GAIA_ERR_NOT_SUPPORTED];
    assert!(matches!(
        decode_f23_build_info_response(&err_unsupported),
        Err(ProtocolError::GaiaDeviceError {
            feature: 0x2E,
            op: 0x03,
            code: GAIA_ERR_NOT_SUPPORTED
        })
    ));

    // 带非法尾字节 -> 00 1D 2F 83 05
    let err_param = [0x00, 0x1D, 0x2F, 0x83, GAIA_ERR_INVALID_PARAMETER];
    assert!(matches!(
        decode_f23_build_info_response(&err_param),
        Err(ProtocolError::GaiaDeviceError {
            feature: 0x2E,
            op: 0x03,
            code: GAIA_ERR_INVALID_PARAMETER
        })
    ));

    // 长度不对、非法 profile_id、build_revision == 0、错操作码均 fail-closed 拒收
    for bad in [
        &[0x00, 0x1D, 0x2F, 0x03, 0x02, 0x02, 0x00][..],
        &[0x00, 0x1D, 0x2F, 0x03, 0x02, 0x02, 0x00, 0x03, 0x00][..],
        &[0x00, 0x1D, 0x2F, 0x03, 0x00, 0x02, 0x00, 0x03][..],
        &[0x00, 0x1D, 0x2F, 0x03, 0x04, 0x02, 0x00, 0x03][..],
        &[0x00, 0x1D, 0x2F, 0x03, 0x02, 0x00, 0x00, 0x03][..],
        &[0x00, 0x1D, 0x2F, 0x01, 0x02, 0x02, 0x00, 0x03][..],
    ] {
        assert!(decode_f23_build_info_response(bad).is_err());
    }
}

#[test]
fn hid26_p1_build_info_handles_legacy_zero_and_all_three_profiles() {
    // 1. 旧版 v2 固件 p[14..17] 全零 -> Ok(None)，不破坏既有 VU 解码
    let legacy = make_hid26_p1_frame(
        18,
        V2_COMPAT_FLAG_PEQ_18BAND | HID_CAP_FINE_VOL_100,
        100,
        0,
        0,
    );
    assert_eq!(decode_hid26_p1_build_info(&legacy).unwrap(), None);
    let vu = decode_vu_telemetry_response(&legacy).unwrap();
    assert_eq!(vu.max_peq_bands, Some(18));
    assert_eq!(vu.reported_master_vol_max(), Some(100));

    // 2. v2-lite / v2-full / v2-debug 均与 F23 op 0x03 解出完全一致的 FirmwareBuildInfo
    let lite = make_hid26_p1_frame(0, HID_CAP_FINE_VOL_100, 100, 2, V2_PROFILE_ID_LITE);
    assert_eq!(
        decode_hid26_p1_build_info(&lite).unwrap(),
        Some(FirmwareBuildInfo {
            track: FirmwareTrack::V2Lite,
            build_revision: 2,
            compat_flags: V2_COMPAT_FLAG_FINE_VOL_100,
        })
    );

    let full = make_hid26_p1_frame(
        18,
        V2_COMPAT_FLAG_PEQ_18BAND | HID_CAP_FINE_VOL_100,
        100,
        2,
        V2_PROFILE_ID_FULL,
    );
    assert_eq!(
        decode_hid26_p1_build_info(&full).unwrap(),
        Some(FirmwareBuildInfo {
            track: FirmwareTrack::V2Full,
            build_revision: 2,
            compat_flags: V2_COMPAT_FLAG_PEQ_18BAND | V2_COMPAT_FLAG_FINE_VOL_100,
        })
    );

    let debug = make_hid26_p1_frame(
        18,
        V2_COMPAT_FLAG_PEQ_18BAND | HID_CAP_FINE_VOL_100,
        100,
        2,
        V2_PROFILE_ID_DEBUG,
    );
    assert_eq!(
        decode_hid26_p1_build_info(&debug).unwrap(),
        Some(FirmwareBuildInfo {
            track: FirmwareTrack::V2Debug,
            build_revision: 2,
            compat_flags: V2_COMPAT_FLAG_PEQ_18BAND
                | V2_COMPAT_FLAG_FINE_VOL_100
                | V2_COMPAT_FLAG_DEBUG_AGENT,
        })
    );

    // 3. 畸形帧（build_revision == 0 但 profile_id != 0，或 profile_id 越界）必须 fail-closed 拒收
    let malformed_zero_rev =
        make_hid26_p1_frame(0, HID_CAP_FINE_VOL_100, 100, 0, V2_PROFILE_ID_LITE);
    assert!(decode_hid26_p1_build_info(&malformed_zero_rev).is_err());

    let malformed_pid = make_hid26_p1_frame(18, 0x03, 100, 2, 9);
    assert!(decode_hid26_p1_build_info(&malformed_pid).is_err());
}
