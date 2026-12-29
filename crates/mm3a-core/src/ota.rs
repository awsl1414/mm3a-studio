//! Safe BLE `FF15` OTA state machine enforcing pre-flight checks and the mandatory
//! `>= 5,000 ms` post-commit connection hold (ADR-005).

use std::fmt::Write as _;
use std::time::Duration;

use mm3a_fot::{FOT_BLOCK_SIZE, FOT_BLOCKS, FotError, FotInspection, inspect_fot};
use mm3a_protocol::InputSource;
use mm3a_protocol::constants::{
    OTA_AUTH_HANDSHAKE, OTA_DEFAULT_TOKEN, OTA_FINAL_COMMIT_ACK, OTA_MIN_POST_COMMIT_HOLD_MS,
};
use mm3a_transport::{BleTransport, TransportError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Configuration governing a BLE `FF15` firmware update session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OtaConfig {
    /// Resume/session token (`0xFFFF_FFFF` forces a clean fresh session; Errata E-13).
    pub token: u32,
    /// Mandatory hold duration after receiving `90 8B FF` before host may disconnect (`>= 5_000 ms`).
    pub post_commit_hold_ms: u64,
    /// Delay between consecutive ATT Write-Without-Response chunks (`4 ms` recommended on RF).
    pub packet_pacing_ms: u64,
    /// Per-block ACK read timeout (`90_000 ms` recommended vs APK's fragile 10s).
    pub ack_timeout_ms: u64,
    /// Maximum ATT payload chunk size (`240` bytes with MTU >= 244; minimum `20`).
    pub chunk_size: usize,
}

impl Default for OtaConfig {
    fn default() -> Self {
        Self {
            token: OTA_DEFAULT_TOKEN,
            post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            packet_pacing_ms: 4,
            ack_timeout_ms: 90_000,
            chunk_size: 240,
        }
    }
}

/// Device preconditions audited before transmitting the first OTA byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OtaPreFlightContext {
    pub current_source: InputSource,
    pub usb_cable_disconnected: bool,
}

/// Observable state transitions of the BLE `FF15` OTA engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum OtaState {
    PreFlightValidated,
    Authenticating,
    Handshaking,
    StreamingBlocks { sent: usize, total: usize },
    HoldingPostCommit { hold_ms: u64 },
    Completed { blocks_written: usize },
}

/// Outcome returned upon safe completion of a BLE `FF15` OTA session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OtaReport {
    pub inspection: FotInspection,
    pub blocks_written: usize,
    pub token_used: u32,
    pub post_commit_hold_ms: u64,
    pub final_ack_hex: String,
    pub state_history: Vec<OtaState>,
}

/// Errors emitted by the OTA pre-flight validator or streaming state machine.
#[derive(Debug, Error)]
pub enum OtaError {
    #[error("OTA pre-flight failed: speaker must be in Bluetooth mode (got {actual:?})")]
    NotInBluetoothMode { actual: InputSource },

    #[error("OTA pre-flight failed: unplug the USB-C cable before wireless flashing (ADR-005)")]
    UsbCableStillConnected,

    #[error(
        "OTA pre-flight failed: post_commit_hold_ms ({actual_ms} ms) is below mandatory {min_ms} ms anti-blue-LED-hang guard"
    )]
    PostCommitHoldTooShort { actual_ms: u64, min_ms: u64 },

    #[error("OTA pre-flight failed: invalid chunk_size {chunk_size} (must be >= 20)")]
    InvalidChunkSize { chunk_size: usize },

    #[error("OTA pre-flight failed: .fot image rejected: {0}")]
    InvalidFotImage(#[from] FotError),

    #[error("BLE transport error during OTA: {0}")]
    Transport(#[from] TransportError),

    #[error("device returned unexpected OTA response during {stage}: {actual:02X?}")]
    UnexpectedDeviceResponse {
        stage: &'static str,
        actual: Vec<u8>,
    },

    #[error("device reported OTA block error code 0x{code:02X} at block {block}")]
    DeviceBlockError { block: usize, code: u8 },
}

/// Validates all ADR-005 OTA pre-flight safety invariants before touching the BLE radio.
pub fn validate_ota_preflight(
    fot_bytes: &[u8],
    ctx: OtaPreFlightContext,
    cfg: &OtaConfig,
) -> Result<FotInspection, OtaError> {
    if ctx.current_source != InputSource::Bluetooth {
        return Err(OtaError::NotInBluetoothMode {
            actual: ctx.current_source,
        });
    }
    if !ctx.usb_cable_disconnected {
        return Err(OtaError::UsbCableStillConnected);
    }
    if cfg.post_commit_hold_ms < OTA_MIN_POST_COMMIT_HOLD_MS {
        return Err(OtaError::PostCommitHoldTooShort {
            actual_ms: cfg.post_commit_hold_ms,
            min_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
        });
    }
    if cfg.chunk_size < 20 {
        return Err(OtaError::InvalidChunkSize {
            chunk_size: cfg.chunk_size,
        });
    }
    let inspection = inspect_fot(fot_bytes)?;
    Ok(inspection)
}

/// Executes the full BLE `FF15` OTA update state machine against `ble`.
///
/// Guarantees:
/// 1. Full ADR-005 pre-flight validation (Bluetooth mode, USB unplugged, `857_088` B + `0xC6A3A868`, `hold >= 5s`).
/// 2. Streams all 1,674 × 512 B blocks with per-block ACK validation until `90 8B FF`.
/// 3. Holds the BLE connection open for `cfg.post_commit_hold_ms` (>= 5,000 ms) AFTER `90 8B FF`
///    before calling `ble.disconnect()`, preventing the stock `1.2.5` blue-LED hang.
#[allow(clippy::too_many_lines)]
pub async fn run_ble_ota<B: BleTransport>(
    ble: &B,
    fot_bytes: &[u8],
    ctx: OtaPreFlightContext,
    cfg: &OtaConfig,
) -> Result<OtaReport, OtaError> {
    let inspection = validate_ota_preflight(fot_bytes, ctx, cfg)?;
    let mut history = vec![OtaState::PreFlightValidated];

    if !ble.is_connected() {
        return Err(OtaError::Transport(TransportError::Disconnected));
    }

    // Step 1: 7-byte FOTA auth prelude
    history.push(OtaState::Authenticating);
    ble.write_ota(&OTA_AUTH_HANDSHAKE).await?;
    let auth_rsp =
        ble.read_ota_notification(cfg.ack_timeout_ms)
            .await?
            .ok_or(OtaError::Transport(TransportError::Timeout {
                timeout_ms: cfg.ack_timeout_ms,
            }))?;
    if auth_rsp.len() < 3 || auth_rsp[0] != 0x91 {
        return Err(OtaError::UnexpectedDeviceResponse {
            stage: "auth",
            actual: auth_rsp,
        });
    }

    // Step 2: Handshake & Start with session token (default 0xFFFFFFFF)
    history.push(OtaState::Handshaking);
    ble.write_ota(&[0x91, 0x00, 0x01]).await?;
    let hs_rsp =
        ble.read_ota_notification(cfg.ack_timeout_ms)
            .await?
            .ok_or(OtaError::Transport(TransportError::Timeout {
                timeout_ms: cfg.ack_timeout_ms,
            }))?;
    if hs_rsp.len() < 3 || hs_rsp[0] != 0x91 {
        return Err(OtaError::UnexpectedDeviceResponse {
            stage: "handshake",
            actual: hs_rsp,
        });
    }

    let mut start_pkt = Vec::with_capacity(9);
    start_pkt.extend_from_slice(&[0x91, 0x01, 0x02, 0x40, 0x00]);
    start_pkt.extend_from_slice(&cfg.token.to_le_bytes());
    ble.write_ota(&start_pkt).await?;
    let start_rsp =
        ble.read_ota_notification(cfg.ack_timeout_ms)
            .await?
            .ok_or(OtaError::Transport(TransportError::Timeout {
                timeout_ms: cfg.ack_timeout_ms,
            }))?;
    if start_rsp.is_empty() || start_rsp[0] != 0x91 {
        return Err(OtaError::UnexpectedDeviceResponse {
            stage: "start",
            actual: start_rsp,
        });
    }

    // Step 3: Stream all 1,674 x 512 B blocks
    let mut final_ack = Vec::new();
    for block_idx in 0..FOT_BLOCKS {
        #[allow(clippy::cast_possible_truncation)]
        let seq = (block_idx & 0xFF) as u8;
        let offset = block_idx * FOT_BLOCK_SIZE;
        let block = &fot_bytes[offset..offset + FOT_BLOCK_SIZE];

        // First fragment: [0xA0, seq, offset:u32 LE, len(512):u32 LE, payload...]
        let first_payload_cap = cfg.chunk_size.saturating_sub(10).min(FOT_BLOCK_SIZE);
        let mut first_pkt = Vec::with_capacity(10 + first_payload_cap);
        first_pkt.push(0xA0);
        first_pkt.push(seq);
        #[allow(clippy::cast_possible_truncation)]
        first_pkt.extend_from_slice(&(offset as u32).to_le_bytes());
        #[allow(clippy::cast_possible_truncation)]
        first_pkt.extend_from_slice(&(FOT_BLOCK_SIZE as u32).to_le_bytes());
        first_pkt.extend_from_slice(&block[..first_payload_cap]);
        ble.write_ota(&first_pkt).await?;

        let mut cursor = first_payload_cap;
        while cursor < FOT_BLOCK_SIZE {
            if cfg.packet_pacing_ms > 0 {
                tokio::time::sleep(Duration::from_millis(cfg.packet_pacing_ms)).await;
            }
            let cont_cap = cfg
                .chunk_size
                .saturating_sub(2)
                .min(FOT_BLOCK_SIZE - cursor);
            let mut cont_pkt = Vec::with_capacity(2 + cont_cap);
            cont_pkt.push(0x20);
            cont_pkt.push(seq);
            cont_pkt.extend_from_slice(&block[cursor..cursor + cont_cap]);
            ble.write_ota(&cont_pkt).await?;
            cursor += cont_cap;
        }

        let ack =
            ble.read_ota_notification(cfg.ack_timeout_ms)
                .await?
                .ok_or(OtaError::Transport(TransportError::Timeout {
                    timeout_ms: cfg.ack_timeout_ms,
                }))?;

        let is_last = block_idx + 1 == FOT_BLOCKS;
        if is_last {
            if ack != OTA_FINAL_COMMIT_ACK {
                return Err(OtaError::UnexpectedDeviceResponse {
                    stage: "final_commit",
                    actual: ack,
                });
            }
            final_ack = ack;
        } else {
            if ack.len() < 3 || ack[0] != 0x90 {
                return Err(OtaError::UnexpectedDeviceResponse {
                    stage: "block_ack",
                    actual: ack,
                });
            }
            if ack[2] != 0x00 {
                return Err(OtaError::DeviceBlockError {
                    block: block_idx,
                    code: ack[2],
                });
            }
        }
    }
    history.push(OtaState::StreamingBlocks {
        sent: FOT_BLOCKS,
        total: FOT_BLOCKS,
    });

    // Step 4: MANDATORY >= 5,000 ms post-commit connection hold (anti-blue-LED-hang guard!)
    history.push(OtaState::HoldingPostCommit {
        hold_ms: cfg.post_commit_hold_ms,
    });
    tokio::time::sleep(Duration::from_millis(cfg.post_commit_hold_ms)).await;

    // Only after the post-commit hold has elapsed may host tear down the BLE link.
    if ble.is_connected() {
        let _ = ble.disconnect().await;
    }

    history.push(OtaState::Completed {
        blocks_written: FOT_BLOCKS,
    });

    let mut final_ack_hex = String::with_capacity(final_ack.len() * 2);
    for b in &final_ack {
        let _ = write!(&mut final_ack_hex, "{b:02x}");
    }

    Ok(OtaReport {
        inspection,
        blocks_written: FOT_BLOCKS,
        token_used: cfg.token,
        post_commit_hold_ms: cfg.post_commit_hold_ms,
        final_ack_hex,
        state_history: history,
    })
}
