//! W170-A 亚秒级事件驱动 BLE 发现、`PoweredOn` 等待、已知外设零射频快路径、并发 Stage-2 与局部 GATT 10 s 冷却回归测试。

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};
use std::time::{Duration, Instant as StdInstant};

use btleplug::api::{CentralEvent, CentralState};
use futures_core::Stream;
use mm3a_protocol::constants::{GAIA_SERVICE_UUID, OTA_SERVICE_UUID};
use tokio::sync::mpsc;
use tokio::time::Instant as TokioInstant;

use super::adapter_pool::{
    BLE_ADAPTER_READY_POLL_INTERVAL, BLE_ADAPTER_READY_TIMEOUT, BleAdapterReadiness,
    clear_last_known_mm3a_ble_ids, last_known_mm3a_ble_ids, mm3a_retrieve_options,
    remember_verified_mm3a_ble_id, set_last_known_mm3a_ble_ids, wait_for_adapter_powered_on_with,
};
use super::negative_cache::{
    DEFAULT_NEGATIVE_PROBE_TTL, NegativeProbeCache, TRANSIENT_MM3A_NAME_NEGATIVE_PROBE_TTL,
    is_stage2_probe_negatively_cached, record_stage2_probe_negative_cache_with_ttl,
};
use super::scan::{
    BLE_SCAN_EARLY_EXIT_COALESCE, ScanEventSignal, run_event_driven_scan_window_with_guard,
};
use super::stage2::{
    BLE_STAGE2_MAX_CONCURRENCY, Stage2ProbeOutcome,
    classify_stage2_discovered_services_for_candidate, is_only_generic_gatt_services,
    probe_candidates_bounded,
};
use crate::traits::TransportError;

struct ChannelEventStream<T> {
    rx: mpsc::UnboundedReceiver<T>,
}

impl<T> Stream for ChannelEventStream<T> {
    type Item = T;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.rx.poll_recv(cx)
    }
}

#[tokio::test(start_paused = true)]
async fn event_driven_active_scan_exits_early_on_mm3a_hit_instead_of_sleeping_full_window() {
    // 模拟真机时间线：scan_duration = 1,500 ms，+20 ms 收到无关设备，+65 ms 收到 MM3A 候选广播。
    let (tx, rx) = mpsc::unbounded_channel::<&'static str>();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let _ = tx.send("other-ble");
        tokio::time::sleep(Duration::from_millis(45)).await;
        let _ = tx.send("mm3a-hit");
        // 保持发送端存活，确保退出完全由早退逻辑驱动而非流提前关闭。
        tokio::time::sleep(Duration::from_secs(5)).await;
        drop(tx);
    });

    let started = TokioInstant::now();
    let stops = Arc::new(AtomicUsize::new(0));
    let stops_c = Arc::clone(&stops);
    let early_hit = run_event_driven_scan_window_with_guard(
        Some(Box::pin(ChannelEventStream { rx })),
        || async { Ok::<(), &str>(()) },
        Duration::from_secs(3),
        Duration::from_millis(1_500),
        BLE_SCAN_EARLY_EXIT_COALESCE,
        |ev| async move {
            if ev == "mm3a-hit" {
                ScanEventSignal::CandidateHit
            } else {
                ScanEventSignal::Ignore
            }
        },
        move || {
            let s = Arc::clone(&stops_c);
            async move {
                s.fetch_add(1, Ordering::AcqRel);
            }
        },
        || {},
        |msg| TransportError::Io {
            message: msg.to_owned(),
        },
    )
    .await
    .expect("事件驱动早退扫描应正常完成");

    let elapsed = started.elapsed();
    assert!(early_hit);
    assert_eq!(stops.load(Ordering::Acquire), 1);
    assert_eq!(
        elapsed,
        Duration::from_millis(65) + BLE_SCAN_EARLY_EXIT_COALESCE,
        "命中 +65 ms 候选后应仅等 80 ms 聚合窗口即早退，不得睡满 1,500 ms"
    );

    // 零聚合窗口模式（立即早退）：应在 +65 ms 立刻停止扫描。
    let (tx2, rx2) = mpsc::unbounded_channel::<&'static str>();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(65)).await;
        let _ = tx2.send("mm3a-hit");
        tokio::time::sleep(Duration::from_secs(5)).await;
        drop(tx2);
    });
    let started2 = TokioInstant::now();
    let early_hit2 = run_event_driven_scan_window_with_guard(
        Some(Box::pin(ChannelEventStream { rx: rx2 })),
        || async { Ok::<(), &str>(()) },
        Duration::from_secs(3),
        Duration::from_millis(1_500),
        Duration::ZERO,
        |ev| async move {
            if ev == "mm3a-hit" {
                ScanEventSignal::CandidateHit
            } else {
                ScanEventSignal::Ignore
            }
        },
        || async {},
        || {},
        |msg| TransportError::Io {
            message: msg.to_owned(),
        },
    )
    .await
    .expect("立即早退模式应成功完成");
    assert!(early_hit2);
    assert_eq!(started2.elapsed(), Duration::from_millis(65));
}

#[tokio::test(start_paused = true)]
async fn adapter_readiness_waits_for_powered_on_after_transient_unknown_and_classifies_off_and_unauth()
 {
    // 1. 冷启动初始状态为 Unknown，+50 ms 后收到 StateUpdate(PoweredOn)：应等待并成功就绪。
    let (tx, rx) = mpsc::unbounded_channel::<CentralEvent>();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let _ = tx.send(CentralEvent::StateUpdate(CentralState::PoweredOn));
        tokio::time::sleep(Duration::from_secs(5)).await;
        drop(tx);
    });
    let started = TokioInstant::now();
    let readiness = wait_for_adapter_powered_on_with(
        || async { Ok(CentralState::Unknown) },
        move || async move {
            Ok(Box::pin(ChannelEventStream { rx })
                as Pin<Box<dyn Stream<Item = CentralEvent> + Send>>)
        },
        BLE_ADAPTER_READY_TIMEOUT,
        BLE_ADAPTER_READY_POLL_INTERVAL,
    )
    .await;
    assert_eq!(readiness, BleAdapterReadiness::PoweredOn);
    assert_eq!(started.elapsed(), Duration::from_millis(50));

    // 2. 蓝牙关闭（PoweredOff）：立即识别 PoweredOff 而不空等 1,500 ms。
    let off_start = TokioInstant::now();
    let off = wait_for_adapter_powered_on_with(
        || async { Ok(CentralState::PoweredOff) },
        || async {
            let (_tx, rx) = mpsc::unbounded_channel::<CentralEvent>();
            Ok(Box::pin(ChannelEventStream { rx })
                as Pin<Box<dyn Stream<Item = CentralEvent> + Send>>)
        },
        BLE_ADAPTER_READY_TIMEOUT,
        BLE_ADAPTER_READY_POLL_INTERVAL,
    )
    .await;
    assert_eq!(off, BleAdapterReadiness::PoweredOff);
    assert_eq!(off_start.elapsed(), Duration::ZERO);

    // 3. 蓝牙权限未授权（PermissionDenied）：明确返回 Unauthorized。
    let unauth = wait_for_adapter_powered_on_with(
        || async { Err(btleplug::Error::PermissionDenied) },
        || async { Err(btleplug::Error::PermissionDenied) },
        BLE_ADAPTER_READY_TIMEOUT,
        BLE_ADAPTER_READY_POLL_INTERVAL,
    )
    .await;
    assert_eq!(unauth, BleAdapterReadiness::Unauthorized);

    // 4. 一直停留在 Unknown 超过 1,500 ms：有界超时返回 NotReadyTimeout。
    let tmo_start = TokioInstant::now();
    let (_hold_tx, hold_rx) = mpsc::unbounded_channel::<CentralEvent>();
    let tmo = wait_for_adapter_powered_on_with(
        || async { Ok(CentralState::Unknown) },
        move || async move {
            Ok(Box::pin(ChannelEventStream { rx: hold_rx })
                as Pin<Box<dyn Stream<Item = CentralEvent> + Send>>)
        },
        BLE_ADAPTER_READY_TIMEOUT,
        BLE_ADAPTER_READY_POLL_INTERVAL,
    )
    .await;
    assert_eq!(tmo, BleAdapterReadiness::NotReadyTimeout);
    assert_eq!(tmo_start.elapsed(), BLE_ADAPTER_READY_TIMEOUT);
}

#[tokio::test(start_paused = true)]
async fn stage2_bounded_probe_caps_concurrency_and_stops_immediately_on_first_verified_mm3a() {
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));

    // 候选队列：前两个是慢速无关 Bluetrum 设备（6.5 s 才失败），第 3 个是真 MM3A（+60 ms 命中），第 4/5 个更慢。
    let candidates = vec![
        ("other-bluetrum-1", 6_500_u64, false),
        ("other-bluetrum-2", 6_500_u64, false),
        ("real-mm3a", 60_u64, true),
        ("other-bluetrum-3", 6_500_u64, false),
        ("other-bluetrum-4", 6_500_u64, false),
    ];

    let active_c = Arc::clone(&active);
    let peak_c = Arc::clone(&peak);
    let started = TokioInstant::now();
    let found = probe_candidates_bounded(
        candidates,
        BLE_STAGE2_MAX_CONCURRENCY,
        true,
        move |(id, delay_ms, is_mm3a)| {
            let active = Arc::clone(&active_c);
            let peak = Arc::clone(&peak_c);
            async move {
                let current = active.fetch_add(1, Ordering::AcqRel) + 1;
                peak.fetch_max(current, Ordering::AcqRel);
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                active.fetch_sub(1, Ordering::AcqRel);
                is_mm3a.then_some(id)
            }
        },
    )
    .await;

    assert_eq!(found, vec!["real-mm3a"]);
    assert!(
        peak.load(Ordering::Acquire) <= BLE_STAGE2_MAX_CONCURRENCY,
        "并发探针峰值不得超过上限 {BLE_STAGE2_MAX_CONCURRENCY}"
    );
    assert_eq!(
        started.elapsed(),
        Duration::from_millis(60),
        "首个真 MM3A 命中后必须立刻中止 6.5 s 无关探针并返回"
    );
}

#[test]
fn mm3a_name_partial_gatt_uses_10s_transient_ttl_instead_of_300s_blacklist() {
    assert_eq!(
        TRANSIENT_MM3A_NAME_NEGATIVE_PROBE_TTL,
        Duration::from_secs(10)
    );
    assert_eq!(DEFAULT_NEGATIVE_PROBE_TTL, Duration::from_secs(300));

    let generic_only = vec![
        "00001800-0000-1000-8000-00805f9b34fb".to_owned(),
        "00001801-0000-1000-8000-00805f9b34fb".to_owned(),
        "0000180a-0000-1000-8000-00805f9b34fb".to_owned(),
    ];
    let generic_refs: Vec<&str> = generic_only.iter().map(String::as_str).collect();
    assert!(is_only_generic_gatt_services(&generic_refs));

    // 1. 广播名匹配 MM3A/MOONDROP 且仅枚举通用 GATT 服务 -> TransientPartialGatt（10 s 短冷却）。
    assert_eq!(
        classify_stage2_discovered_services_for_candidate(
            generic_only.clone(),
            Some("MOONDROP MM3A")
        ),
        Stage2ProbeOutcome::TransientPartialGatt
    );
    // 2. 非 MM3A 名称仅暴露通用 GATT 服务 -> ConfirmedNotMm3a（300 s 负缓存）。
    assert_eq!(
        classify_stage2_discovered_services_for_candidate(generic_only, Some("Random Earbud")),
        Stage2ProbeOutcome::ConfirmedNotMm3a
    );
    // 3. 即使冒名 MM3A，若暴露了非通用业务服务（如鼠标 HID 0x1812）仍归为 ConfirmedNotMm3a（300 s）。
    assert_eq!(
        classify_stage2_discovered_services_for_candidate(
            vec![
                "00001800-0000-1000-8000-00805f9b34fb".to_owned(),
                "00001812-0000-1000-8000-00805f9b34fb".to_owned(),
            ],
            Some("MOONDROP MM3A"),
        ),
        Stage2ProbeOutcome::ConfirmedNotMm3a
    );
    // 4. 暴露 1100 / FF12 的真 MM3A 仍直接 Verified。
    assert_eq!(
        classify_stage2_discovered_services_for_candidate(
            vec![GAIA_SERVICE_UUID.to_owned(), OTA_SERVICE_UUID.to_owned()],
            Some("MOONDROP MM3A"),
        ),
        Stage2ProbeOutcome::Verified {
            service_uuids: vec![GAIA_SERVICE_UUID.to_owned(), OTA_SERVICE_UUID.to_owned()],
            has_gaia: true,
            has_ota: true,
        }
    );

    // 5. 验证 NegativeProbeCache 同时支持 10 s 瞬态冷却与 300 s 长期负缓存互不干扰。
    let t0 = StdInstant::now();
    let mut cache = NegativeProbeCache::default_cache();
    cache.record_failure_with_ttl_at("mm3a-rebooting", t0, TRANSIENT_MM3A_NAME_NEGATIVE_PROBE_TTL);
    cache.record_failure_at("bluetrum-other", t0);

    assert!(cache.is_blocked_at("mm3a-rebooting", t0 + Duration::from_secs(9)));
    assert!(!cache.is_blocked_at("mm3a-rebooting", t0 + Duration::from_secs(10)));
    assert!(cache.is_blocked_at("bluetrum-other", t0 + Duration::from_secs(10)));
    assert!(cache.is_blocked_at("bluetrum-other", t0 + Duration::from_secs(299)));
    assert!(!cache.is_blocked_at("bluetrum-other", t0 + Duration::from_secs(300)));

    // 6. 验证 crate 根导出的 clear_stage2_probe_negative_cache 可彻底清空进程级负缓存。
    let probe_id = "w170a-clear-neg-cache-test-id";
    record_stage2_probe_negative_cache_with_ttl(probe_id, TRANSIENT_MM3A_NAME_NEGATIVE_PROBE_TTL);
    assert!(is_stage2_probe_negatively_cached(probe_id));
    crate::clear_stage2_probe_negative_cache();
    assert!(!is_stage2_probe_negatively_cached(probe_id));
}

#[test]
fn known_mm3a_ble_ids_populate_retrieve_peripherals_options_and_filter_placeholders() {
    clear_last_known_mm3a_ble_ids();
    let empty_opts = mm3a_retrieve_options();
    assert!(empty_opts.identifiers.is_none());
    assert!(
        empty_opts
            .services
            .as_ref()
            .is_some_and(|svcs| svcs.len() == 2)
    );

    let live_uuid = "70D64800-5EDF-B48A-5575-48E927BAA8F7";
    set_last_known_mm3a_ble_ids(["SN1234567890", "", live_uuid]);
    assert_eq!(last_known_mm3a_ble_ids(), vec![live_uuid.to_owned()]);

    // 再次记住新 ID 时置于队列头部，去重且保留旧 ID。
    let second_uuid = "11223344-5566-7788-99AA-BBCCDDEEFF01";
    remember_verified_mm3a_ble_id(second_uuid);
    assert_eq!(
        last_known_mm3a_ble_ids(),
        vec![second_uuid.to_owned(), live_uuid.to_owned()]
    );

    let opts = mm3a_retrieve_options();
    assert!(opts.services.as_ref().is_some_and(|svcs| svcs.len() == 2));
    #[cfg(target_vendor = "apple")]
    {
        let ids = opts
            .identifiers
            .expect("macOS/iOS 持久化 UUID 必须注入 RetrievePeripheralsOptions.identifiers");
        assert_eq!(ids.len(), 2);
        assert!(ids[0].to_string().eq_ignore_ascii_case(second_uuid));
        assert!(ids[1].to_string().eq_ignore_ascii_case(live_uuid));
    }

    clear_last_known_mm3a_ble_ids();
    assert_eq!(last_known_mm3a_ble_ids(), Vec::<String>::new());
}
