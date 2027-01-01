//! `mm3a-core` 独立黑盒集成测试：单拥有者异步串行队列并发提交、代际围栏与 Fail-Closed 身份门控。

use std::sync::Arc;

use mm3a_core::{ControllerTiming, CoreError, Mm3aController, PreGainWritePurpose};
use mm3a_protocol::{FirmwareTrack, InputSource};
use mm3a_transport::InMemoryMockTransport;

#[tokio::test]
async fn single_owner_serial_queue_handles_concurrent_submissions_cleanly() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        ControllerTiming::fast_for_tests(),
    ));
    let caps = ctrl
        .probe_capabilities()
        .await
        .expect("v2-full 能力探测应成功");
    assert_eq!(caps.track, FirmwareTrack::V2Full);

    let mut handles = Vec::new();
    for i in 0..8_u8 {
        let c = Arc::clone(&ctrl);
        handles.push(tokio::spawn(async move {
            let db = -f32::from(i);
            c.set_pre_gain_db(db, PreGainWritePurpose::InteractiveVolume)
                .await
                .expect("并发写入预增益应在单拥有者串行锁下全部成功");
            let snap = c
                .read_device_snapshot("1.2.5-v2-full")
                .await
                .expect("并发读取快照应成功");
            assert_eq!(snap.track, FirmwareTrack::V2Full);
            c.set_input_source(if i % 2 == 0 {
                InputSource::Usb
            } else {
                InputSource::Aux
            })
            .await
            .expect("并发切源应串行完成");
        }));
    }

    for handle in handles {
        handle.await.expect("子任务不得 panic");
    }

    assert_eq!(ctrl.transport_status().await, (true, true));
}

#[tokio::test]
async fn generation_fence_blocks_stale_session_and_isolates_reconnected_handle() {
    let old_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Mm3aController::with_timing(
        Some(old_mock.clone()),
        Some(old_mock.clone()),
        ControllerTiming::fast_for_tests(),
    );
    ctrl.probe_capabilities().await.expect("初始探测应成功");
    let old_tx_before = old_mock.hid_tx_log().len();
    assert!(old_tx_before >= 1);

    let old_gen = ctrl.session_generation();
    assert_eq!(ctrl.verify_generation(old_gen).ok(), Some(()));

    // 模拟系统休眠：旧代际令牌立即失效，能力轨道标记为需复探。
    let sleep_gen = ctrl.invalidate_for_sleep();
    assert!(sleep_gen > old_gen.0);
    assert!(ctrl.needs_capability_probe());
    assert!(matches!(
        ctrl.verify_generation(old_gen),
        Err(CoreError::StaleGeneration { expected, current })
            if expected == old_gen.0 && current == sleep_gen
    ));
    assert!(matches!(
        ctrl.set_pre_gain_db_with_generation(old_gen, -3.0, PreGainWritePurpose::InteractiveVolume)
            .await,
        Err(CoreError::StaleGeneration { .. })
    ));

    // 唤醒并挂载新的设备句柄（轨道变为 v2-lite），旧代际仍不可穿透，新代际正常生效且不读旧缓存。
    let new_gen = ctrl.reactivate();
    assert!(matches!(
        ctrl.set_pre_gain_db_with_generation(old_gen, -6.0, PreGainWritePurpose::InteractiveVolume)
            .await,
        Err(CoreError::StaleGeneration { .. })
    ));
    let new_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Lite));
    ctrl.attach_hid(new_mock.clone()).await;
    ctrl.attach_ble(new_mock.clone()).await;

    let reprobed = ctrl
        .probe_capabilities_if_needed()
        .await
        .expect("唤醒重连后必须重新探测");
    assert_eq!(reprobed.track, FirmwareTrack::V2Lite);
    assert_eq!(ctrl.track(), FirmwareTrack::V2Lite);
    ctrl.set_pre_gain_db_with_generation(new_gen, -3.0, PreGainWritePurpose::InteractiveVolume)
        .await
        .expect("新代际写入必须成功");
    assert_eq!(old_mock.hid_tx_log().len(), old_tx_before);
    assert!(new_mock.hid_tx_log().len() >= 2);
}

#[tokio::test]
async fn missing_physical_identity_is_rejected_fail_closed() {
    let no_hid_id =
        Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full).with_hid_identity(None));
    let hid_ctrl =
        Mm3aController::with_timing(Some(no_hid_id), None, ControllerTiming::fast_for_tests());
    let hid_err = hid_ctrl
        .probe_capabilities()
        .await
        .expect_err("缺失 HID 身份必须 Fail-Closed 拒绝");
    assert!(hid_err.is_identity_rejected());

    let no_ble_id =
        Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full).with_ble_identity(None));
    let ble_ctrl =
        Mm3aController::with_timing(None, Some(no_ble_id), ControllerTiming::fast_for_tests());
    let ble_err = ble_ctrl
        .probe_capabilities()
        .await
        .expect_err("缺失 BLE 身份必须 Fail-Closed 拒绝");
    assert!(ble_err.is_identity_rejected());
}
