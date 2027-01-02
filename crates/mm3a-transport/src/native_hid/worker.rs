//! 原生 USB HID 专用阻塞 I/O 工作线程、`800 ms` 有界写超时与快速失活断路器。

use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::Duration;

use hidapi::{HidApi, HidDevice};
use mm3a_protocol::constants::{HID_REPORT_LEN, HID_STALE_DRAIN_LIMIT};
use tokio::sync::oneshot;
use tokio::time::timeout;

use super::DiscoveredHidDevice;
use super::ancestor::{HID_MAX_REPORT_DESCRIPTOR_LEN, report_descriptor_has_report_4b};
use crate::identity::{IdentityRejection, PhysicalDeviceIdentity};
use crate::traits::{BoxFuture, HidTransport, TransportError};

/// USB HID 中断写入硬超时上限（`800 ms`）。
///
/// macOS `AppleUserUSBHostHIDDevice` 的内核 `IOHIDDeviceSetReport` 默认 `RequestTimeout` 为 `5,000 ms`
/// （`0xE00002D6`）；施加 `800 ms` 上界后，写挂死时调用方可在 `<= 800 ms` 内快速失败并驱逐失活句柄，
/// 避免阻塞上层会话互斥锁或让后续请求继续在卡死线程后排队。
pub const HID_WRITE_TIMEOUT_MS: u64 = 800;
/// 与 [`HID_WRITE_TIMEOUT_MS`] 对应的 `Duration` 常量。
pub const HID_WRITE_TIMEOUT: Duration = Duration::from_millis(HID_WRITE_TIMEOUT_MS);

/// 校验 HID 中断写返回值必须严格等于 64 字节完整报告长度。
pub(crate) fn validate_hid_write_len(written: usize) -> Result<(), TransportError> {
    if written == HID_REPORT_LEN {
        Ok(())
    } else {
        Err(TransportError::Io {
            message: format!("HID 短写异常：期望 {HID_REPORT_LEN} B，实际写入 {written} B"),
        })
    }
}

/// 校验 HID 中断读返回值仅允许 `0`（超时无数据）或完整 64 字节报告，严禁短读补零放行。
pub(crate) fn validate_hid_read_len(
    read_bytes: usize,
    buf: [u8; HID_REPORT_LEN],
) -> Result<Option<[u8; HID_REPORT_LEN]>, TransportError> {
    match read_bytes {
        0 => Ok(None),
        HID_REPORT_LEN => Ok(Some(buf)),
        other => Err(TransportError::Io {
            message: format!("HID 短读异常：期望 {HID_REPORT_LEN} B，实际读取 {other} B"),
        }),
    }
}

/// 供真实 `hidapi::HidDevice` 与确定性单测后端共享的最小阻塞 I/O 接口。
pub(super) trait HidDeviceIo: Send + 'static {
    fn write_frame(&self, frame: &[u8; HID_REPORT_LEN]) -> Result<usize, String>;
    fn read_frame_timeout(
        &self,
        buf: &mut [u8; HID_REPORT_LEN],
        timeout_ms: i32,
    ) -> Result<usize, String>;
}

impl HidDeviceIo for HidDevice {
    fn write_frame(&self, frame: &[u8; HID_REPORT_LEN]) -> Result<usize, String> {
        self.write(frame).map_err(|err| err.to_string())
    }

    fn read_frame_timeout(
        &self,
        buf: &mut [u8; HID_REPORT_LEN],
        timeout_ms: i32,
    ) -> Result<usize, String> {
        self.read_timeout(buf, timeout_ms)
            .map_err(|err| err.to_string())
    }
}

enum HidWorkerRequest {
    Write {
        frame: [u8; HID_REPORT_LEN],
        reply: oneshot::Sender<Result<(), TransportError>>,
    },
    Read {
        timeout_ms: u64,
        reply: oneshot::Sender<Result<Option<[u8; HID_REPORT_LEN]>, TransportError>>,
    },
    DrainStale {
        max_reads: usize,
        reply: oneshot::Sender<Result<usize, TransportError>>,
    },
}

fn run_hid_worker_loop(device: &impl HidDeviceIo, req_rx: &mpsc::Receiver<HidWorkerRequest>) {
    while let Ok(req) = req_rx.recv() {
        match req {
            HidWorkerRequest::Write { frame, reply } => {
                // 仅走中断 OUT 写入 64 B，绝不触发会 STALL 的 EP0 SET_REPORT。
                let res = device
                    .write_frame(&frame)
                    .map_err(|err| TransportError::Io {
                        message: format!("HID 写入失败：{err}"),
                    })
                    .and_then(validate_hid_write_len);
                let _ = reply.send(res);
            }
            HidWorkerRequest::Read { timeout_ms, reply } => {
                let mut buf = [0_u8; HID_REPORT_LEN];
                let timeout_i32 = i32::try_from(timeout_ms).unwrap_or(i32::MAX);
                let res = device
                    .read_frame_timeout(&mut buf, timeout_i32)
                    .map_err(|err| TransportError::Io {
                        message: format!("HID 读取失败：{err}"),
                    })
                    .and_then(|n| validate_hid_read_len(n, buf));
                let _ = reply.send(res);
            }
            HidWorkerRequest::DrainStale { max_reads, reply } => {
                let limit = max_reads.min(HID_STALE_DRAIN_LIMIT);
                let mut drained = 0_usize;
                let mut buf = [0_u8; HID_REPORT_LEN];
                let mut result = Ok(0_usize);
                for _ in 0..limit {
                    match device.read_frame_timeout(&mut buf, 0) {
                        Ok(0) => {
                            result = Ok(drained);
                            break;
                        }
                        Ok(_) => {
                            drained += 1;
                            result = Ok(drained);
                        }
                        Err(err) => {
                            result = Err(TransportError::Io {
                                message: format!("HID 排空读取失败：{err}"),
                            });
                            break;
                        }
                    }
                }
                let _ = reply.send(result);
            }
        }
    }
}

#[inline]
fn duration_to_timeout_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// 将阻塞式 `hidapi::HidDevice` 隔离在专用操作系统线程中的对象安全异步传输包装。
///
/// 避免同步 USB 中断读阻塞 Tokio 异步调度器，打开时强制校验 Report Descriptor
/// 包含 Report ID `0x4B`，并施加 `800 ms` 有界写超时与失活断路器，防止内核写挂死拖垮上层调用。
#[derive(Debug)]
pub struct NativeHidTransport {
    identity: PhysicalDeviceIdentity,
    /// 置为 `None` 即关闭向 `mm3a-hid-io` 的请求发送端：后续请求立即返回 `Disconnected`，
    /// 且被放弃的工作线程在内核调用返回后看到通道断开即自动释放句柄退出。
    tx: Mutex<Option<mpsc::Sender<HidWorkerRequest>>>,
    healthy: AtomicBool,
    write_timeout: Duration,
}

impl NativeHidTransport {
    /// 打开由 [`super::discover_mm3a_hid_devices`] 发现并通过预检的 MM3A HID 设备。
    pub fn open_discovered(dev: &DiscoveredHidDevice) -> Result<Self, TransportError> {
        Self::open_path(&dev.info.path, dev.identity.clone())
    }

    /// 直接接管已完成 `open_path` 与 Report ID `0x4B` 校验的 `HidDevice`，
    /// 免去发现后二次打开与重复读取报告描述符。
    pub(super) fn from_verified_device(
        device: HidDevice,
        identity: PhysicalDeviceIdentity,
    ) -> Result<Self, TransportError> {
        Self::from_io_backend(device, identity, HID_WRITE_TIMEOUT)
    }

    pub(super) fn from_io_backend(
        device: impl HidDeviceIo,
        identity: PhysicalDeviceIdentity,
        write_timeout: Duration,
    ) -> Result<Self, TransportError> {
        identity.verify_usb_device_fail_closed()?;
        let (req_tx, req_rx) = mpsc::channel::<HidWorkerRequest>();
        thread::Builder::new()
            .name("mm3a-hid-io".to_owned())
            .spawn(move || {
                run_hid_worker_loop(&device, &req_rx);
            })
            .map_err(|err| TransportError::Io {
                message: format!("启动 HID 阻塞工作线程失败：{err}"),
            })?;
        Ok(Self {
            identity,
            tx: Mutex::new(Some(req_tx)),
            healthy: AtomicBool::new(true),
            write_timeout,
        })
    }

    /// 按设备路径打开物理 MM3A HID 接口，强制执行 Report Descriptor `0x4B` 校验并启动阻塞 I/O 工作线程。
    pub fn open_path(path: &str, identity: PhysicalDeviceIdentity) -> Result<Self, TransportError> {
        identity.verify_usb_device_fail_closed()?;
        tracing::info!(
            interface_path = %path,
            has_serial = identity.usb_serial.is_some(),
            "打开原生 USB HID 设备通道"
        );
        let c_path = CString::new(path).map_err(|err| TransportError::Io {
            message: format!("无效的 HID 设备路径 `{path}`：{err}"),
        })?;

        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), TransportError>>();
        let (req_tx, req_rx) = mpsc::channel::<HidWorkerRequest>();

        thread::Builder::new()
            .name("mm3a-hid-io".to_owned())
            .spawn(move || {
                let device = match HidApi::new().and_then(|api| api.open_path(&c_path)) {
                    Ok(dev) => dev,
                    Err(err) => {
                        tracing::warn!(error = %err, "打开原生 USB HID 路径失败");
                        let _ = ready_tx.send(Err(TransportError::Io {
                            message: format!("打开 HID 设备失败：{err}"),
                        }));
                        return;
                    }
                };

                // 打开后二次核验真实设备的 Report Descriptor 包含 Report ID 0x4B（Fail-Closed）。
                let mut desc_buf = [0_u8; HID_MAX_REPORT_DESCRIPTOR_LEN];
                let has_4b = match device.get_report_descriptor(&mut desc_buf) {
                    Ok(len) if len > 0 && len <= desc_buf.len() => {
                        report_descriptor_has_report_4b(&desc_buf[..len])
                    }
                    Ok(len) => {
                        tracing::warn!(desc_len = len, "打开 HID 设备后读取到异常报告描述符长度");
                        false
                    }
                    Err(err) => {
                        tracing::warn!(error = %err, "打开 HID 设备后读取报告描述符失败");
                        false
                    }
                };
                if !has_4b {
                    let _ = ready_tx.send(Err(TransportError::IdentityRejected(
                        IdentityRejection::MissingReport4b,
                    )));
                    return;
                }

                let _ = ready_tx.send(Ok(()));
                run_hid_worker_loop(&device, &req_rx);
            })
            .map_err(|err| TransportError::Io {
                message: format!("启动 HID 阻塞工作线程失败：{err}"),
            })?;

        ready_rx
            .recv()
            .map_err(|_| TransportError::Disconnected)??;

        Ok(Self {
            identity,
            tx: Mutex::new(Some(req_tx)),
            healthy: AtomicBool::new(true),
            write_timeout: HID_WRITE_TIMEOUT,
        })
    }

    /// 返回当前 HID 传输通道是否仍处于健康可写状态（写超时或工作线程退出后立即翻转 `false`）。
    pub fn is_healthy(&self) -> bool {
        self.healthy.load(Ordering::Acquire)
    }

    fn mark_unhealthy(&self) {
        self.healthy.store(false, Ordering::Release);
        let _ = self
            .tx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
    }

    fn send_worker_request(&self, req: HidWorkerRequest) -> Result<(), TransportError> {
        if !self.healthy.load(Ordering::Acquire) {
            return Err(TransportError::Disconnected);
        }
        let guard = self
            .tx
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(sender) = guard.as_ref() else {
            return Err(TransportError::Disconnected);
        };
        if sender.send(req).is_err() {
            drop(guard);
            self.mark_unhealthy();
            return Err(TransportError::Disconnected);
        }
        Ok(())
    }
}

impl HidTransport for NativeHidTransport {
    fn write_report<'a>(
        &'a self,
        frame: &'a [u8; HID_REPORT_LEN],
    ) -> BoxFuture<'a, Result<(), TransportError>> {
        let frame_copy = *frame;
        let write_timeout = self.write_timeout;
        Box::pin(async move {
            let (reply_tx, reply_rx) = oneshot::channel();
            self.send_worker_request(HidWorkerRequest::Write {
                frame: frame_copy,
                reply: reply_tx,
            })?;

            match timeout(write_timeout, reply_rx).await {
                Ok(Ok(res)) => res,
                Ok(Err(_)) => {
                    self.mark_unhealthy();
                    Err(TransportError::Disconnected)
                }
                Err(_) => {
                    let timeout_ms = duration_to_timeout_ms(write_timeout);
                    tracing::warn!(
                        timeout_ms,
                        "USB HID 中断写入超过有界超时上限，标记通道失活并放弃挂起工作线程"
                    );
                    self.mark_unhealthy();
                    Err(TransportError::Timeout { timeout_ms })
                }
            }
        })
    }

    fn read_report(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> {
        let safety_budget = Duration::from_millis(
            timeout_ms.saturating_add(duration_to_timeout_ms(self.write_timeout)),
        );
        Box::pin(async move {
            let (reply_tx, reply_rx) = oneshot::channel();
            self.send_worker_request(HidWorkerRequest::Read {
                timeout_ms,
                reply: reply_tx,
            })?;

            match timeout(safety_budget, reply_rx).await {
                Ok(Ok(res)) => res,
                Ok(Err(_)) => {
                    self.mark_unhealthy();
                    Err(TransportError::Disconnected)
                }
                Err(_) => {
                    let reported_ms = duration_to_timeout_ms(safety_budget);
                    tracing::warn!(
                        timeout_ms = reported_ms,
                        "USB HID 中断读取等待工作线程超时，标记通道失活"
                    );
                    self.mark_unhealthy();
                    Err(TransportError::Timeout {
                        timeout_ms: reported_ms,
                    })
                }
            }
        })
    }

    fn drain_stale_reports(
        &self,
        max_reads: usize,
    ) -> BoxFuture<'_, Result<usize, TransportError>> {
        let drain_timeout = self.write_timeout;
        Box::pin(async move {
            let (reply_tx, reply_rx) = oneshot::channel();
            self.send_worker_request(HidWorkerRequest::DrainStale {
                max_reads,
                reply: reply_tx,
            })?;

            match timeout(drain_timeout, reply_rx).await {
                Ok(Ok(res)) => res,
                Ok(Err(_)) => {
                    self.mark_unhealthy();
                    Err(TransportError::Disconnected)
                }
                Err(_) => {
                    let timeout_ms = duration_to_timeout_ms(drain_timeout);
                    tracing::warn!(
                        timeout_ms,
                        "USB HID 排空陈旧报告等待工作线程超时，标记通道失活"
                    );
                    self.mark_unhealthy();
                    Err(TransportError::Timeout { timeout_ms })
                }
            }
        })
    }

    fn identity(&self) -> Option<&PhysicalDeviceIdentity> {
        Some(&self.identity)
    }
}
