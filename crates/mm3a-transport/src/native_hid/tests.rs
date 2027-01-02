//! `native_hid` 路径去重、macOS `UsagePage` 回退、800 ms 有界写超时与失活断路器回归测试。

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use mm3a_protocol::constants::{HID_REPORT_LEN, HID_USAGE_PAGE, USB_PID, USB_VID};

use super::worker::HidDeviceIo;
use super::{
    HID_USAGE_PAGE_CONSUMER_CONTROL, HID_WRITE_TIMEOUT, HID_WRITE_TIMEOUT_MS, NativeHidTransport,
    RawHidCandidate, deduplicate_mm3a_hid_candidates,
};
use crate::identity::PhysicalDeviceIdentity;
use crate::traits::{HidTransport, TransportError};

fn make_raw(path: &str, usage_page: u16, serial: Option<&str>) -> RawHidCandidate {
    RawHidCandidate {
        vendor_id: USB_VID,
        product_id: USB_PID,
        path: path.to_owned(),
        serial_number: serial.map(str::to_owned),
        product_string: Some("MOONDROP MM3A".to_owned()),
        usage_page,
        interface_number: 2,
    }
}

fn valid_usb_identity() -> PhysicalDeviceIdentity {
    PhysicalDeviceIdentity {
        usb_vid: Some(USB_VID),
        usb_pid: Some(USB_PID),
        hid_usb_ancestor_path: Some(
            "IOService:/AppleACPIPlatformExpert/PCI0/XHC1/HS02/MOONDROP MM3A@02120000".to_owned(),
        ),
        audio_usb_ancestor_path: None,
        hid_has_report_4b: true,
        usb_serial: Some("20170726905926".to_owned()),
        ble_address: None,
        advertised_name: Some("MOONDROP MM3A".to_owned()),
    }
}

#[test]
fn macos_path_dedup_prefers_0x008c_and_falls_back_to_0x000c_or_zero() {
    // 1. 同一 macOS IOKit 路径同时枚举 0x000C (PrimaryUsagePage) 与 0x008C (DeviceUsagePairs)：
    //    去重后仅保留一条记录，且优先选用 0x008C，同时合并序列号等元数据。
    let mac_path = "DevSrvsID:4294970001";
    let deduped = deduplicate_mm3a_hid_candidates([
        make_raw(mac_path, HID_USAGE_PAGE_CONSUMER_CONTROL, Some("SN-UNIT-1")),
        make_raw(mac_path, HID_USAGE_PAGE, None),
    ]);
    assert_eq!(deduped.len(), 1);
    assert_eq!(deduped[0].path, mac_path);
    assert_eq!(deduped[0].usage_page, HID_USAGE_PAGE);
    assert_eq!(deduped[0].serial_number.as_deref(), Some("SN-UNIT-1"));

    // 2. 若 DriverKit 未拆分 0x008C，仅枚举 0x000C，允许该路径作为回退候选进入 Report 0x4B 校验。
    let fallback_only = deduplicate_mm3a_hid_candidates([make_raw(
        "DevSrvsID:4294970002",
        HID_USAGE_PAGE_CONSUMER_CONTROL,
        Some("SN-UNIT-2"),
    )]);
    assert_eq!(fallback_only.len(), 1);
    assert_eq!(fallback_only[0].usage_page, HID_USAGE_PAGE_CONSUMER_CONTROL);

    // 3. Linux libusb/hidraw usage_page == 0 允许通过，无关 VID:PID 或无关 UsagePage (0x0001) 被过滤。
    let mut wrong_vid = make_raw("/dev/hidraw9", HID_USAGE_PAGE, None);
    wrong_vid.vendor_id = 0x1234;
    let mixed = deduplicate_mm3a_hid_candidates([
        wrong_vid,
        make_raw("/dev/hidraw1", 0x0001, None),
        make_raw("/dev/hidraw2", 0, None),
        make_raw("/dev/hidraw2", HID_USAGE_PAGE_CONSUMER_CONTROL, None),
    ]);
    assert_eq!(mixed.len(), 1);
    assert_eq!(mixed[0].path, "/dev/hidraw2");
    assert_eq!(mixed[0].usage_page, 0);

    // 4. 同一物理 USB 祖先已显式出现 0x008C 时，同祖先上的独立 0x000C 接口条目会被剔除；
    //    另一台不同物理 USB 祖先的设备仍保留各自的条目。
    let multi_unit = deduplicate_mm3a_hid_candidates([
        make_raw(
            "IOService:/PCI0/XHC1/HS02/MOONDROP MM3A@02120000/IOUSBHostInterface@2/col01",
            HID_USAGE_PAGE_CONSUMER_CONTROL,
            None,
        ),
        make_raw(
            "IOService:/PCI0/XHC1/HS02/MOONDROP MM3A@02120000/IOUSBHostInterface@2/col02",
            HID_USAGE_PAGE,
            None,
        ),
        make_raw(
            "IOService:/PCI0/XHC1/HS03/MOONDROP MM3A@02130000/IOUSBHostInterface@2/col01",
            HID_USAGE_PAGE_CONSUMER_CONTROL,
            None,
        ),
    ]);
    assert_eq!(multi_unit.len(), 2);
    assert_eq!(multi_unit[0].usage_page, HID_USAGE_PAGE);
    assert_eq!(multi_unit[1].usage_page, HID_USAGE_PAGE_CONSUMER_CONTROL);
}

struct BlockingMockHid {
    release: Arc<(Mutex<bool>, Condvar)>,
    write_calls: Arc<AtomicUsize>,
    dropped: Arc<AtomicBool>,
}

impl HidDeviceIo for BlockingMockHid {
    fn write_frame(&self, _frame: &[u8; HID_REPORT_LEN]) -> Result<usize, String> {
        self.write_calls.fetch_add(1, Ordering::AcqRel);
        let (lock, cvar) = &*self.release;
        let mut released = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while !*released {
            let (guard, timeout_res) = cvar
                .wait_timeout(released, Duration::from_secs(5))
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            released = guard;
            if timeout_res.timed_out() {
                return Err("IOHIDDeviceSetReport failed: (0xE00002D6) I/O Timeout".to_owned());
            }
        }
        Ok(HID_REPORT_LEN)
    }

    fn read_frame_timeout(
        &self,
        _buf: &mut [u8; HID_REPORT_LEN],
        _timeout_ms: i32,
    ) -> Result<usize, String> {
        Ok(0)
    }
}

impl Drop for BlockingMockHid {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::Release);
    }
}

#[tokio::test]
async fn bounded_write_timeout_fails_fast_marks_unhealthy_and_unwinds_worker() {
    assert_eq!(HID_WRITE_TIMEOUT_MS, 800);
    assert_eq!(HID_WRITE_TIMEOUT, Duration::from_millis(800));

    let release = Arc::new((Mutex::new(false), Condvar::new()));
    let write_calls = Arc::new(AtomicUsize::new(0));
    let dropped = Arc::new(AtomicBool::new(false));
    let transport = NativeHidTransport::from_io_backend(
        BlockingMockHid {
            release: Arc::clone(&release),
            write_calls: Arc::clone(&write_calls),
            dropped: Arc::clone(&dropped),
        },
        valid_usb_identity(),
        HID_WRITE_TIMEOUT,
    )
    .expect("应成功启动受控工作线程");
    assert!(transport.is_healthy());

    // 1. 模拟内核 5,000 ms 挂死写入：调用方必须在 <= 800 ms (+调度余量) 内快速返回 Timeout。
    let started = Instant::now();
    let frame = [0x4B_u8; HID_REPORT_LEN];
    let err = transport
        .write_report(&frame)
        .await
        .expect_err("挂死写入必须触发有界超时");
    let elapsed = started.elapsed();
    assert_eq!(
        err,
        TransportError::Timeout {
            timeout_ms: HID_WRITE_TIMEOUT_MS,
        }
    );
    assert!(
        elapsed >= Duration::from_millis(750) && elapsed < Duration::from_millis(1_800),
        "有界写超时应在 ~800 ms 触发而非等待 5,000 ms 内核挂死，实测={elapsed:?}"
    );
    assert!(!transport.is_healthy());

    // 2. 失活后的后续写入、读取与排空必须立刻返回 Disconnected，绝不在挂死线程后排队。
    let fast_start = Instant::now();
    assert_eq!(
        transport.write_report(&frame).await,
        Err(TransportError::Disconnected)
    );
    assert_eq!(
        transport.read_report(500).await,
        Err(TransportError::Disconnected)
    );
    assert_eq!(
        transport.drain_stale_reports(8).await,
        Err(TransportError::Disconnected)
    );
    assert!(
        fast_start.elapsed() < Duration::from_millis(50),
        "失活后请求必须立刻失败，不得排队阻塞"
    );
    assert_eq!(write_calls.load(Ordering::Acquire), 1);

    // 3. 当内核调用最终解除阻塞时，被放弃的工作线程应看到发送端已关闭并干净退出释放设备句柄。
    {
        let (lock, cvar) = &*release;
        let mut guard = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = true;
        cvar.notify_all();
    }
    let unwind_deadline = Instant::now() + Duration::from_secs(2);
    while !dropped.load(Ordering::Acquire) && Instant::now() < unwind_deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        dropped.load(Ordering::Acquire),
        "被放弃的工作线程应在内核写入返回后立刻退出并释放 HidDevice"
    );
}

#[test]
fn single_open_backend_handoff_enforces_fail_closed_identity_without_spawning_worker() {
    let mut bad_identity = valid_usb_identity();
    bad_identity.hid_has_report_4b = false;
    let dropped = Arc::new(AtomicBool::new(false));
    let err = NativeHidTransport::from_io_backend(
        BlockingMockHid {
            release: Arc::new((Mutex::new(true), Condvar::new())),
            write_calls: Arc::new(AtomicUsize::new(0)),
            dropped: Arc::clone(&dropped),
        },
        bad_identity,
        HID_WRITE_TIMEOUT,
    )
    .expect_err("缺少 Report ID 0x4B 的身份必须被单次打开工作线程入口 Fail-Closed 拒绝");
    assert_eq!(
        err,
        TransportError::IdentityRejected(crate::identity::IdentityRejection::MissingReport4b)
    );
    assert!(dropped.load(Ordering::Acquire));
}
