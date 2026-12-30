//! 跨平台对象安全异步 `HidTransport`、`BleTransport` 与 `GaiaTransport` 抽象 trait。

use std::future::Future;
use std::pin::Pin;

use mm3a_protocol::constants::HID_REPORT_LEN;
use thiserror::Error;

use crate::identity::{BleDeviceIdentity, IdentityRejection, PhysicalDeviceIdentity};

/// 对象安全异步 trait 使用的堆分配 `Send` Future 别名。
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// 传输层 I/O 与会话错误。
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TransportError {
    #[error("传输连接已断开")]
    Disconnected,

    #[error("等待设备响应超时（{timeout_ms} ms）")]
    Timeout { timeout_ms: u64 },

    #[error("设备身份校验失败：{0}")]
    IdentityRejected(#[from] IdentityRejection),

    #[error(
        "ACM8625S I2C 写入收到硬件 NACK（chip=0x{chip_addr:02X}, page=0x{page:02X}, reg=0x{reg:02X}，固件环日志事件 0xDE）"
    )]
    AcmI2cNack { chip_addr: u8, page: u8, reg: u8 },

    #[error(
        "BLE GATT 写入被固件 Guard v2 拒绝（ATT 0x{att_error_code:02X}，操作 `{operation}`）：{hint}"
    )]
    BleAttRejected {
        att_error_code: u8,
        operation: &'static str,
        hint: &'static str,
    },

    #[error("传输 I/O 错误：{message}")]
    Io { message: String },
}

/// 对象安全的异步 `USB HID 0x4B` 中断端点传输抽象（支持 `Arc<dyn HidTransport>`）。
pub trait HidTransport: Send + Sync {
    /// 通过中断 OUT 端点（EP `0x02`）发送 64 字节 `HID 0x4B` 报告。
    fn write_report<'a>(
        &'a self,
        frame: &'a [u8; HID_REPORT_LEN],
    ) -> BoxFuture<'a, Result<(), TransportError>>;

    /// 从中断 IN 端点（EP `0x82`）读取一帧 64 字节报告，超时返回 `Ok(None)`。
    fn read_report(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<[u8; HID_REPORT_LEN]>, TransportError>>;

    /// 通过 `0 ms` 非阻塞读取排空最多 `max_reads` 条陈旧 HID 队列报告（ADR-007）。
    fn drain_stale_reports(
        &self,
        max_reads: usize,
    ) -> BoxFuture<'_, Result<usize, TransportError>> {
        Box::pin(async move {
            let mut drained = 0;
            for _ in 0..max_reads {
                match self.read_report(0).await? {
                    Some(_) => drained += 1,
                    None => break,
                }
            }
            Ok(drained)
        })
    }

    fn identity(&self) -> Option<&PhysicalDeviceIdentity>;
}

/// 对象安全的统一 `GAIA` 传输抽象（覆盖 BLE GATT `1101/1102` 与 Classic RFCOMM `1107/1101`）。
pub trait GaiaTransport: Send + Sync {
    /// 写入一条 GAIA PDU（BLE 入站上限 `20 B`，RFCOMM 上限 `240 B`）。
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>>;

    /// 读取下一条 GAIA 下行通知或响应帧，超时返回 `Ok(None)`。
    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>>;

    /// 非阻塞排空陈旧的 GAIA 下行通知，防止跨请求串包。
    fn drain_stale_notifications(
        &self,
        max_reads: usize,
    ) -> BoxFuture<'_, Result<usize, TransportError>> {
        Box::pin(async move {
            let mut drained = 0;
            for _ in 0..max_reads {
                match self.read_gaia_notification(0).await? {
                    Some(_) => drained += 1,
                    None => break,
                }
            }
            Ok(drained)
        })
    }

    /// 返回该通道允许的入站 RX 最大载荷长度（BLE 返回 `20`，RFCOMM 返回 `240`）。
    fn max_rx_payload_len(&self) -> usize;

    /// 返回当前已协商的链路 MTU（默认最小 ATT MTU 为 `23`）。
    fn negotiated_mtu(&self) -> usize;

    fn is_connected(&self) -> bool;
}

/// 对象安全的异步 BLE GATT 传输抽象（覆盖 `GAIA 00001100` 与 `FOTA 0000FF12`，支持 `Arc<dyn BleTransport>`）。
pub trait BleTransport: Send + Sync {
    /// 向特征 `1101` 写入 `GAIA` 命令 PDU（严格 `<= 20` 字节）。
    fn write_gaia<'a>(&'a self, pdu: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>>;

    /// 从特征 `1102` 读取下一条 `GAIA` 通知。
    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>>;

    /// 非阻塞排空陈旧的 `GAIA` 下行通知。
    fn drain_stale_gaia_notifications(
        &self,
        max_reads: usize,
    ) -> BoxFuture<'_, Result<usize, TransportError>> {
        Box::pin(async move {
            let mut drained = 0;
            for _ in 0..max_reads {
                match self.read_gaia_notification(0).await? {
                    Some(_) => drained += 1,
                    None => break,
                }
            }
            Ok(drained)
        })
    }

    /// 向特征 `FF15` 写入 OTA 命令或数据包。
    fn write_ota<'a>(&'a self, data: &'a [u8]) -> BoxFuture<'a, Result<(), TransportError>>;

    /// 从特征 `FF14` 读取下一条 OTA 确认或状态通知。
    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, TransportError>>;

    /// 非阻塞排空陈旧的 `FF14` OTA 通知，防止旧会话残余包干扰握手。
    fn drain_stale_ota_notifications(
        &self,
        max_reads: usize,
    ) -> BoxFuture<'_, Result<usize, TransportError>> {
        Box::pin(async move {
            let mut drained = 0;
            for _ in 0..max_reads {
                match self.read_ota_notification(0).await? {
                    Some(_) => drained += 1,
                    None => break,
                }
            }
            Ok(drained)
        })
    }

    /// 返回 BLE 外设物理身份信息（为 `None` 时核心层必须 Fail-Closed 拒绝）。
    fn identity(&self) -> Option<&BleDeviceIdentity>;

    /// 返回当前已协商的 BLE ATT MTU（默认最小为 `23`，单包最大载荷为 `mtu.saturating_sub(3)`）。
    fn negotiated_mtu(&self) -> usize;

    fn is_connected(&self) -> bool;

    fn disconnect(&self) -> BoxFuture<'_, Result<(), TransportError>>;
}
