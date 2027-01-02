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
            // 保持在 USB 源内并发切源，验证单拥有者串行锁不破坏活跃 USB HID 通道。
            c.set_input_source(InputSource::Usb)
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

/// P0-08 / X-03：18 段 `apply_peq_bands` 多帧原子事务（含 `-128 dB` 闪避、18 段逐段等待、恢复与单次 `0x01` 刷盘）
/// 与并发 `set_master_volume` / `set_input_source(Aux)` / `read_device_snapshot` 交错压测：
/// 直接解析原始 HID 线字节，断言 duck..save 窗口内零插入任何非 PEQ 帧且绝不残留 `-128 dB`。
#[tokio::test(start_paused = true)]
async fn p0_08_multi_frame_18band_peq_transaction_is_strictly_atomic_under_concurrent_writes() {
    use mm3a_protocol::{FilterType, PeqBand};

    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let mut timing = ControllerTiming::fast_for_tests();
    timing.peq_band_delay_ms = 2;
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(mock.clone()),
        Some(mock.clone()),
        timing,
    ));
    assert_eq!(
        ctrl.probe_capabilities().await.unwrap().track,
        FirmwareTrack::V2Full
    );

    let bands: Vec<PeqBand> = (0..18_u8)
        .map(|i| PeqBand {
            index: i,
            freq_hz: 60 + u16::from(i) * 400,
            q: 1.0,
            gain_db: if i == 2 { 3.5 } else { 0.0 },
            filter_type: FilterType::Peaking,
        })
        .collect();

    let c_peq = Arc::clone(&ctrl);
    let c_vol = Arc::clone(&ctrl);
    let c_snap = Arc::clone(&ctrl);
    let c_sw = Arc::clone(&ctrl);

    let peq_task = tokio::spawn(async move {
        c_peq
            .apply_peq_bands(&bands, 48_000.0, true)
            .await
            .expect("18 段 PEQ 写入应成功")
    });
    let vol_task = tokio::spawn(async move {
        c_vol
            .set_master_volume(73, Some(false))
            .await
            .expect("并发 0..100 主音量写入应成功");
    });
    let snap_task = tokio::spawn(async move {
        c_snap
            .read_device_snapshot("1.2.5-v2-full")
            .await
            .expect("并发快照读回应成功")
    });
    let switch_task = tokio::spawn(async move {
        // 让出调度确保切源在 PEQ/音量排队期间并发争抢会话锁，随后切至 AUX 卸载 USB HID。
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        c_sw.set_input_source(InputSource::Aux)
            .await
            .expect("并发切源至 AUX 应成功");
    });

    let applied_pg = peq_task.await.unwrap();
    vol_task.await.unwrap();
    let _ = snap_task.await.unwrap();
    switch_task.await.unwrap();

    assert!(
        applied_pg > -20.0 && applied_pg <= 0.0,
        "最终预增益不应卡死在 -128 dB，实际为 {applied_pg}"
    );
    // 直接按硬件协议冻结字节核查 HID 原始发射序列（不依赖 mm3a-protocol 解码器）：
    // - HID 0x23 WRITE (op=0x01) `-128.0 dB` (Q8.8 = -32768 = 0x8000 LE = [0x00, 0x80]): [0x4B, 0x01, 0x23, 0x02, 0x00, 0x80, ...]
    // - HID 0x09 WRITE (op=0x01): [0x4B, 0x01, 0x09, ...]
    // - HID 0x01 WRITE (op=0x01, EqSaveFlash): [0x4B, 0x01, 0x01, ...]
    let tx_log = mock.hid_tx_log();
    let duck_pos = tx_log
        .iter()
        .position(|f| f[0] == 0x4B && f[1] == 0x01 && f[2] == 0x23 && f[4] == 0x00 && f[5] == 0x80)
        .expect("必须在 HID 发射日志中观察到 -128 dB 闪避帧");
    let save_pos = tx_log[duck_pos..]
        .iter()
        .position(|f| f[0] == 0x4B && f[1] == 0x01 && f[2] == 0x01)
        .map(|off| duck_pos + off)
        .expect("必须在闪避之后观察到单次 HID 0x01 EqSaveFlash 帧");

    let window = &tx_log[duck_pos..=save_pos];
    let peq_band_writes = window
        .iter()
        .filter(|f| f[0] == 0x4B && f[1] == 0x01 && f[2] == 0x09)
        .count();
    assert_eq!(peq_band_writes, 18, "闪避窗内必须完整写入 18 个 PEQ 频段");

    for frame in window {
        let cmd = frame[2];
        assert!(
            matches!(cmd, 0x23 | 0x09 | 0x01),
            "PEQ 原子事务窗内严禁插入任何非 PEQ 帧（发现 cmd=0x{cmd:02X}）"
        );
    }

    // 最终硬件 PRE_GAIN 必须已恢复（绝非 -128 dB = -7680 / 60 dB）。
    assert_ne!(mock.current_pre_gain_60th(), -7_680);
}

/// HIGH-07：高并发 `reactivate()` 压测不得出现 `bound_generation` 回退导致永久 `StaleGeneration` 活锁。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn high_07_concurrent_reactivate_never_livelocks_in_stale_generation() {
    let mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::V2Full));
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(mock.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    ));
    ctrl.probe_capabilities().await.unwrap();

    let mut tasks = Vec::new();
    for _ in 0..16 {
        let c = Arc::clone(&ctrl);
        tasks.push(tokio::spawn(async move {
            for _ in 0..200 {
                let _ = c.reactivate();
            }
        }));
    }
    for task in tasks {
        task.await.unwrap();
    }

    let bound = ctrl.session_generation().0;
    let fence_gen = ctrl.fence().state().generation;
    assert_eq!(
        bound, fence_gen,
        "并发 reactivate 后 bound_generation 必须与 fence.generation 严格一致"
    );
    ctrl.read_device_snapshot("1.2.5-v2-full")
        .await
        .expect("并发 reactivate 后控制器必须仍可正常执行命令，不得陷入 StaleGeneration 活锁");
}

/// HIGH-06：锁定前读取 `capabilities()` 的 TOCTOU 竞态修复回归测试——
/// 排队等待 `session.state` 锁的 `set_pre_gain_db(InteractiveVolume)` 在锁内被热插拔切换至 `Stock125` 后，
/// 必须使用锁内最新 `Stock125` 能力并触发 `FlashWearGuardBlocked`（绝不绕过 ADR-002 写原厂 Flash）。
#[tokio::test]
async fn high_06_capabilities_toctou_cannot_bypass_stock125_flash_wear_guard() {
    use mm3a_transport::{BoxFuture, HidTransport, PhysicalDeviceIdentity, TransportError};

    struct BlockingFirstReadHid {
        inner: InMemoryMockTransport,
        gate_notify: Arc<tokio::sync::Notify>,
        entered_notify: Arc<tokio::sync::Notify>,
        should_block: std::sync::atomic::AtomicBool,
    }

    impl HidTransport for BlockingFirstReadHid {
        fn write_report<'a>(
            &'a self,
            frame: &'a [u8; 64],
        ) -> BoxFuture<'a, Result<(), TransportError>> {
            self.inner.write_report(frame)
        }

        fn read_report(
            &self,
            timeout_ms: u64,
        ) -> BoxFuture<'_, Result<Option<[u8; 64]>, TransportError>> {
            Box::pin(async move {
                if self
                    .should_block
                    .swap(false, std::sync::atomic::Ordering::AcqRel)
                {
                    self.entered_notify.notify_one();
                    self.gate_notify.notified().await;
                }
                self.inner.read_report(timeout_ms).await
            })
        }

        fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
            HidTransport::identity(&self.inner)
        }
    }

    let gate = Arc::new(tokio::sync::Notify::new());
    let entered = Arc::new(tokio::sync::Notify::new());
    let v2_hid = Arc::new(BlockingFirstReadHid {
        inner: InMemoryMockTransport::new(FirmwareTrack::V2Full),
        gate_notify: Arc::clone(&gate),
        entered_notify: Arc::clone(&entered),
        should_block: std::sync::atomic::AtomicBool::new(false),
    });
    let ctrl = Arc::new(Mm3aController::with_timing(
        Some(v2_hid.clone()),
        None,
        ControllerTiming::fast_for_tests(),
    ));
    assert_eq!(
        ctrl.probe_capabilities().await.unwrap().track,
        FirmwareTrack::V2Full
    );

    // 1. 先让一个实机快照读（read_v2_snapshot 始终直查硬件）持住 session.state 异步锁。
    v2_hid
        .should_block
        .store(true, std::sync::atomic::Ordering::Release);
    let c_hold = Arc::clone(&ctrl);
    let holder = tokio::spawn(async move { c_hold.read_v2_snapshot("1.2.5-v2-full").await });
    entered.notified().await;

    // 2. 在锁仍被占用时先排队 attach_hid(Stock125)，再排队 InteractiveVolume 写 PRE_GAIN。
    //    tokio::sync::Mutex 公平 FIFO 保证 attach_hid 先拿到锁将能力降为 Stock125，随后写操作拿到锁。
    let stock_mock = Arc::new(InMemoryMockTransport::new(FirmwareTrack::Stock125));
    let c_attach = Arc::clone(&ctrl);
    let sm = Arc::clone(&stock_mock);
    let attach_task = tokio::spawn(async move {
        c_attach.attach_hid(sm).await;
    });
    tokio::task::yield_now().await;

    let c_write = Arc::clone(&ctrl);
    let write_task = tokio::spawn(async move {
        c_write
            .set_pre_gain_db(-6.0, PreGainWritePurpose::InteractiveVolume)
            .await
    });
    tokio::task::yield_now().await;

    // 释放持锁者。
    gate.notify_one();
    let _ = holder.await.unwrap();
    attach_task.await.unwrap();
    let write_res = write_task.await.unwrap();

    assert!(
        matches!(write_res, Err(CoreError::FlashWearGuardBlocked { .. })),
        "热插拔切回 Stock125 后排队中的 InteractiveVolume 必须被 FlashWearGuardBlocked 拦截，实际为 {write_res:?}"
    );
    assert!(
        stock_mock.hid_tx_log().is_empty(),
        "被拦截的 InteractiveVolume 绝不得向 Stock125 发送任何 HID 0x23 写帧"
    );
}
