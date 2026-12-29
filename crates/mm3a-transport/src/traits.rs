//! Async cross-platform `HidTransport` and `BleTransport` traits.

use std::future::Future;

use mm3a_protocol::constants::HID_REPORT_LEN;
use thiserror::Error;

use crate::identity::{IdentityRejection, PhysicalDeviceIdentity};

/// Transport-level I/O and session errors.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum TransportError {
    #[error("transport is disconnected")]
    Disconnected,

    #[error("timed out waiting for device response after {timeout_ms} ms")]
    Timeout { timeout_ms: u64 },

    #[error("device identity verification failed: {0}")]
    IdentityRejected(#[from] IdentityRejection),

    #[error("transport I/O error: {message}")]
    Io { message: String },
}

/// Async USB HID `0x4B` interrupt-endpoint transport abstraction.
pub trait HidTransport: Send + Sync {
    /// Sends a 64-byte HID `0x4B` report over interrupt OUT (EP `0x02`).
    fn write_report(
        &self,
        frame: &[u8; HID_REPORT_LEN],
    ) -> impl Future<Output = Result<(), TransportError>> + Send;

    /// Reads one 64-byte HID report from interrupt IN (EP `0x82`), returning `Ok(None)` on timeout.
    fn read_report(
        &self,
        timeout_ms: u64,
    ) -> impl Future<Output = Result<Option<[u8; HID_REPORT_LEN]>, TransportError>> + Send;

    /// Drains up to `max_reads` stale queued HID reports using non-blocking (`0 ms`) reads (ADR-007).
    fn drain_stale_reports(
        &self,
        max_reads: usize,
    ) -> impl Future<Output = Result<usize, TransportError>> + Send {
        async move {
            let mut drained = 0;
            for _ in 0..max_reads {
                match self.read_report(0).await? {
                    Some(_) => drained += 1,
                    None => break,
                }
            }
            Ok(drained)
        }
    }

    /// Returns verified physical device identity metadata when available.
    fn identity(&self) -> Option<&PhysicalDeviceIdentity>;
}

/// Async BLE GATT transport covering GAIA (`00001100`) and FOTA (`0000FF12`).
pub trait BleTransport: Send + Sync {
    /// Writes a GAIA command PDU (strictly `<= 20` bytes) to characteristic `1101`.
    fn write_gaia(&self, pdu: &[u8]) -> impl Future<Output = Result<(), TransportError>> + Send;

    /// Reads the next GAIA notification from characteristic `1102`.
    fn read_gaia_notification(
        &self,
        timeout_ms: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, TransportError>> + Send;

    /// Writes an OTA command/data packet to characteristic `FF15`.
    fn write_ota(&self, data: &[u8]) -> impl Future<Output = Result<(), TransportError>> + Send;

    /// Reads the next OTA ACK/status notification from characteristic `FF14`.
    fn read_ota_notification(
        &self,
        timeout_ms: u64,
    ) -> impl Future<Output = Result<Option<Vec<u8>>, TransportError>> + Send;

    /// Returns whether the BLE peripheral link is currently connected.
    fn is_connected(&self) -> bool;

    /// Explicitly disconnects the BLE link.
    fn disconnect(&self) -> impl Future<Output = Result<(), TransportError>> + Send;
}
