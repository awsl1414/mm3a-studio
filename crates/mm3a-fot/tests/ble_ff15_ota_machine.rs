//! `mm3a-fot` 黑盒集成测试：sans-I/O `BleFf15OtaMachine` 完整握手、1,674 块分片、终块 `90 8B FF` 保连与异常拒收。

mod common;

use mm3a_fot::{
    BleFf15OtaMachine, FOT_BLOCK_SIZE, FOT_BLOCKS, OtaAction, OtaDeviceErrorCode, OtaMachineConfig,
    OtaMachineError, OtaMachineState, build_start_reply, parse_start_reply,
};
use mm3a_protocol::constants::{
    OTA_AUTH_HANDSHAKE, OTA_FINAL_COMMIT_ACK, OTA_MIN_POST_COMMIT_HOLD_MS, OTA_VERSION_QUERY,
    OTA_VERSION_REPLY,
};

fn verify_block_fragments(
    blk: usize,
    fragments: &[Vec<u8>],
    expected_limit: usize,
    expected_frag_seq: &mut u8,
) {
    let mut total_data = 0_usize;
    for (fi, frag) in fragments.iter().enumerate() {
        assert!(frag.len() <= expected_limit);
        if fi == 0 {
            assert_eq!(frag[0], 0xA0);
            let off = u32::from_le_bytes([frag[2], frag[3], frag[4], frag[5]]);
            let len = u32::from_le_bytes([frag[6], frag[7], frag[8], frag[9]]);
            assert_eq!(off as usize, blk * FOT_BLOCK_SIZE);
            assert_eq!(len as usize, FOT_BLOCK_SIZE);
            total_data += frag.len() - 10;
        } else {
            assert_eq!(frag[0], 0x20);
            total_data += frag.len() - 2;
        }
        assert_eq!(frag[1], *expected_frag_seq);
        *expected_frag_seq = expected_frag_seq.wrapping_add(1);
    }
    assert_eq!(total_data, FOT_BLOCK_SIZE);
}

fn run_full_ota_transfer(local_mtu_payload: usize, peer_limit: u16, expected_limit: usize) {
    let fot = common::synthesize_default_fot();
    // 故意传入低于 5 s 的保连配置，验证状态机强制钳位至 >= 5_000 ms（不可取消）。
    let cfg = OtaMachineConfig {
        local_mtu_payload,
        min_post_commit_hold_ms: 1_000,
        ..OtaMachineConfig::default()
    };
    let mut fsm = BleFf15OtaMachine::new(fot, cfg).unwrap();
    assert_eq!(fsm.state(), OtaMachineState::Init);
    assert!(fsm.config().min_post_commit_hold_ms >= OTA_MIN_POST_COMMIT_HOLD_MS);

    assert_eq!(
        fsm.start().unwrap(),
        OtaAction::SendAuthAndVersion {
            auth_packet: OTA_AUTH_HANDSHAKE.to_vec(),
            version_packet: OTA_VERSION_QUERY.to_vec(),
        }
    );
    assert_eq!(
        fsm.on_notification(&OTA_VERSION_REPLY).unwrap(),
        OtaAction::SendStart {
            packet: vec![0x91, 0x01, 0x02, 0x40, 0x00, 0xFF, 0xFF, 0xFF, 0xFF],
        }
    );

    let start_rsp = build_start_reply(0, 512, peer_limit, 1);
    let parsed = parse_start_reply(&start_rsp).unwrap();
    assert_eq!(
        (parsed.cursor, parsed.block_size, parsed.ready),
        (0, 512, 1)
    );

    let mut action = fsm.on_notification(&start_rsp).unwrap();
    let mut expected_frag_seq = 2_u8;

    for blk in 0..FOT_BLOCKS {
        let OtaAction::SendBlockFragments {
            block_index,
            total_blocks,
            payload_limit,
            fragments,
        } = action
        else {
            unreachable!("第 {blk} 块必须输出 SendBlockFragments");
        };
        assert_eq!(
            (block_index, total_blocks, payload_limit),
            (blk, FOT_BLOCKS, expected_limit)
        );
        verify_block_fragments(blk, &fragments, expected_limit, &mut expected_frag_seq);

        #[allow(clippy::cast_possible_truncation)]
        let blk_seq = ((blk + 2) & 0xFF) as u8;
        let ack = if blk + 1 == FOT_BLOCKS {
            assert_eq!(blk_seq, 0x8B);
            OTA_FINAL_COMMIT_ACK.to_vec()
        } else {
            vec![0x90, blk_seq, 0x00]
        };
        action = fsm.on_notification(&ack).unwrap();
    }

    assert_eq!(
        action,
        OtaAction::HoldPostCommit {
            min_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            final_ack: OTA_FINAL_COMMIT_ACK,
        }
    );
    assert_eq!(
        fsm.state(),
        OtaMachineState::HoldingPostCommit {
            min_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            final_ack: OTA_FINAL_COMMIT_ACK,
        }
    );

    // 进入 HoldingPostCommit 后严禁再接受新通知或重复启动。
    assert!(matches!(
        fsm.on_notification(&[0x90, 0x8B, 0xFF]),
        Err(OtaMachineError::InvalidState {
            state: "HoldingPostCommit",
            ..
        })
    ));
    assert!(matches!(
        fsm.start(),
        Err(OtaMachineError::InvalidState {
            state: "HoldingPostCommit",
            ..
        })
    ));
}

#[test]
fn ble_ff15_ota_full_1674_blocks_at_standard_244b_and_min_20b_mtu() {
    run_full_ota_transfer(244, 244, 244);
    run_full_ota_transfer(20, 244, 20);
}

#[test]
fn ble_ff15_ota_rejects_bad_fot_small_mtu_and_handshake_anomalies() {
    // 1. 损坏 .fot 与 < 20 B MTU 在构造阶段即拒收。
    assert!(matches!(
        BleFf15OtaMachine::new(vec![0_u8; 64], OtaMachineConfig::default()),
        Err(OtaMachineError::InvalidFot(_))
    ));
    let fot = common::synthesize_default_fot();
    assert!(matches!(
        BleFf15OtaMachine::new(
            fot.clone(),
            OtaMachineConfig {
                local_mtu_payload: 19,
                ..OtaMachineConfig::default()
            }
        ),
        Err(OtaMachineError::PayloadLimitTooSmall { limit: 19 })
    ));

    // 2. Init 状态严禁直接喂通知；start() 严禁重复调用。
    let mut fsm = BleFf15OtaMachine::new(fot.clone(), OtaMachineConfig::default()).unwrap();
    assert!(matches!(
        fsm.on_notification(&OTA_VERSION_REPLY),
        Err(OtaMachineError::InvalidState { state: "Init", .. })
    ));
    let _ = fsm.start().unwrap();
    assert!(matches!(
        fsm.start(),
        Err(OtaMachineError::InvalidState {
            state: "AwaitingVersion",
            ..
        })
    ));

    // 3. Step 2 错误回复与 SequenceError (90 00 40) 均进入 Failed 终态。
    assert!(matches!(
        fsm.on_notification(&[0x91, 0x00, 0x01, 0x39, 0x00]),
        Err(OtaMachineError::UnexpectedVersionReply { .. })
    ));
    assert_eq!(fsm.state(), OtaMachineState::Failed);

    let mut seq_err_fsm = BleFf15OtaMachine::new(fot.clone(), OtaMachineConfig::default()).unwrap();
    let _ = seq_err_fsm.start().unwrap();
    assert!(matches!(
        seq_err_fsm.on_notification(&[0x90, 0x00, 0x40]),
        Err(OtaMachineError::DeviceError {
            block: None,
            code: OtaDeviceErrorCode::SequenceError
        })
    ));

    // 4. Step 3 Start 回复畸形 / ready==0 / block!=512 / cursor!=0 / peer_limit<20 全部拒收。
    assert!(matches!(
        parse_start_reply(&[0x91, 0x01, 0x02, 0x00]),
        Err(OtaMachineError::InvalidStartReply { .. })
    ));

    let bad_start_cases: Vec<([u8; 14], &str)> = vec![
        (build_start_reply(0, 512, 244, 0), "DeviceNotReady"),
        (build_start_reply(0, 256, 244, 1), "UnsupportedBlockSize"),
        (
            build_start_reply(512, 512, 244, 1),
            "UnexpectedResumeCursor",
        ),
        (build_start_reply(0, 512, 16, 1), "PayloadLimitTooSmall"),
    ];
    for (reply, label) in bad_start_cases {
        let mut m = BleFf15OtaMachine::new(fot.clone(), OtaMachineConfig::default()).unwrap();
        let _ = m.start().unwrap();
        let _ = m.on_notification(&OTA_VERSION_REPLY).unwrap();
        let err = m.on_notification(&reply).unwrap_err();
        assert_eq!(m.state(), OtaMachineState::Failed, "case={label}");
        match label {
            "DeviceNotReady" => assert!(matches!(err, OtaMachineError::DeviceNotReady { .. })),
            "UnsupportedBlockSize" => {
                assert!(matches!(err, OtaMachineError::UnsupportedBlockSize { .. }));
            }
            "UnexpectedResumeCursor" => {
                assert!(matches!(
                    err,
                    OtaMachineError::UnexpectedResumeCursor { cursor: 512 }
                ));
            }
            "PayloadLimitTooSmall" => {
                assert!(matches!(
                    err,
                    OtaMachineError::PayloadLimitTooSmall { limit: 16 }
                ));
            }
            _ => unreachable!(),
        }
    }

    // P1-07: 依据 E-13，即使 require_fresh_session=false 也绝不得忽略非零 cursor 硬传块 0。
    for cursor in [123_u32, 5120, u32::MAX] {
        let mut m = BleFf15OtaMachine::new(
            fot.clone(),
            OtaMachineConfig {
                require_fresh_session: false,
                ..OtaMachineConfig::default()
            },
        )
        .unwrap();
        let _ = m.start().unwrap();
        let _ = m.on_notification(&OTA_VERSION_REPLY).unwrap();
        let err = m
            .on_notification(&build_start_reply(cursor, 512, 244, 1))
            .unwrap_err();
        assert_eq!(m.state(), OtaMachineState::Failed);
        assert_eq!(err, OtaMachineError::UnexpectedResumeCursor { cursor });
    }
}

#[test]
fn ble_ff15_ota_rejects_bad_block_ack_seq_device_errors_and_wrong_final_commit() {
    let fot = common::synthesize_default_fot();
    let start_rsp = build_start_reply(0, 512, 244, 1);

    let start_streaming = || {
        let mut m = BleFf15OtaMachine::new(fot.clone(), OtaMachineConfig::default()).unwrap();
        let _ = m.start().unwrap();
        let _ = m.on_notification(&OTA_VERSION_REPLY).unwrap();
        let _ = m.on_notification(&start_rsp).unwrap();
        m
    };

    // 1. 畸形 ACK 与错序 ACK。
    let mut bad_ack_m = start_streaming();
    assert!(matches!(
        bad_ack_m.on_notification(&[0x91, 0x02, 0x00]),
        Err(OtaMachineError::InvalidBlockAck { block: 0, .. })
    ));
    assert_eq!(bad_ack_m.state(), OtaMachineState::Failed);

    let mut bad_seq_m = start_streaming();
    assert!(matches!(
        bad_seq_m.on_notification(&[0x90, 0x03, 0x00]),
        Err(OtaMachineError::BlockSeqMismatch {
            block: 0,
            expected: 0x02,
            actual: 0x03
        })
    ));

    // 2. 全量设备错误码映射（0x01 / 0x03 / 0x0B / 0x40 / 未知码 0x7F）。
    let error_cases = [
        (0x01, OtaDeviceErrorCode::SameVersionRejected),
        (0x03, OtaDeviceErrorCode::HeaderCorrupted),
        (0x0B, OtaDeviceErrorCode::ReadbackCrcMismatch),
        (0x40, OtaDeviceErrorCode::SequenceError),
        (0x7F, OtaDeviceErrorCode::Unknown(0x7F)),
    ];
    for (raw, expected) in error_cases {
        assert_eq!(OtaDeviceErrorCode::from_status_byte(raw), expected);
        assert_eq!(expected.as_u8(), raw);
        let mut m = start_streaming();
        assert!(matches!(
            m.on_notification(&[0x90, 0x02, raw]),
            Err(OtaMachineError::DeviceError {
                block: Some(0),
                code
            }) if code == expected
        ));
        assert_eq!(m.state(), OtaMachineState::Failed);
    }

    // 3. 终块返回 `90 8B 00` 而非 `90 8B FF` 必须拒收（严禁误判提交成功）。
    let mut final_bad_m = start_streaming();
    for blk in 0..(FOT_BLOCKS - 1) {
        #[allow(clippy::cast_possible_truncation)]
        let blk_seq = ((blk + 2) & 0xFF) as u8;
        let _ = final_bad_m.on_notification(&[0x90, blk_seq, 0x00]).unwrap();
    }
    assert!(matches!(
        final_bad_m.on_notification(&[0x90, 0x8B, 0x00]),
        Err(OtaMachineError::UnexpectedFinalCommitAck { .. })
    ));
    assert_eq!(final_bad_m.state(), OtaMachineState::Failed);
}
