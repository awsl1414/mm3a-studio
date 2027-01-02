//! 异步 `BLE FF15 OTA` 驱动：
//! - 复用 `mm3a_fot::ota::BleFf15OtaMachine` sans-I/O 线协议状态机；
//! - 刷前核验 BLE Fail-Closed 身份、GAIA `F0 CORE` 型号/版本、蓝牙模式、拔 USB-C、交流供电稳定与 `fsync` 落盘回执；
//! - 经 `tokio::sync::watch` 实时推送块级进度；
//! - 收到 `90 8B FF` 后启动**独立不可取消的 `>= 5_000 ms` 保连守卫**（即使外层任务取消也不提前断连，ADR-005）。

use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mm3a_fot::ota::{BleFf15OtaMachine, OtaAction, OtaMachineConfig, OtaMachineError};
use mm3a_fot::{FOT_BLOCKS, FotError, FotInspection, detect_fot_profile_from_bytes, inspect_fot};
use mm3a_protocol::constants::{
    BLE_ATT_HEADER_LEN, HID_STALE_DRAIN_LIMIT, OTA_DEFAULT_TOKEN, OTA_MAX_ATT_PAYLOAD,
    OTA_MIN_ATT_PAYLOAD, OTA_MIN_POST_COMMIT_HOLD_MS,
};
use mm3a_protocol::{DeviceCapabilities, InputSource, ProtocolError, gaia};
use mm3a_transport::{BleTransport, IdentityRejection, TransportError};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::watch;
use tokio::time::Instant;

#[path = "ota_rollback.rs"]
mod rollback;

/// BLE `FF15` 相邻 Write-Without-Response 分片默认节流间隔（ms）。
///
/// 实机 macOS `CoreBluetooth` 连续 1,674 块长包流式刷写实证：
/// - `4 ms` 易顶满无回执发送队列触发 `canSendWriteWithoutResponse` 阻塞；
/// - `12 ms` 仍在约第 1,370/1,674 块处偶发 1 次超时；
/// - `20 ms` 在多次连续 1,674 块全量刷写中 100% 零超时通过。
pub const OTA_DEFAULT_PACKET_PACING_MS: u64 = 20;
/// BLE `FF15` 单块 ACK 默认等待超时（ms，避免官方 APK 10 s 脆弱超时）。
pub const OTA_DEFAULT_ACK_TIMEOUT_MS: u64 = 90_000;
/// 收到 `90 8B FF` 后保连守卫进度刷新轮询间隔（ms）。
pub const OTA_POST_COMMIT_POLL_INTERVAL_MS: u64 = 250;

/// 控制单次 `BLE FF15` 固件升级会话的参数配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct OtaConfig {
    /// 会话/续传 Token（`0xFFFF_FFFF` 强制开启全新会话，避免跨端冲突，勘误 E-13）。
    pub token: u32,
    /// 收到 `90 8B FF` 后主机必须维持 BLE 连接的最短时长（`>= 5_000 ms`）。
    pub post_commit_hold_ms: u64,
    /// 相邻 ATT Write-Without-Response 分片之间的间隔（默认 `20 ms`，实机 macOS `CoreBluetooth` 零超时）。
    pub packet_pacing_ms: u64,
    /// 单块 ACK 等待超时（建议 `90_000 ms`，避免官方 APK 10 s 脆弱超时）。
    pub ack_timeout_ms: u64,
    /// 本地期望 ATT 单包载荷上限（实际再与 `min(244, peer_limit, negotiated_mtu - 3)` 钳位；最小 `20` 字节）。
    pub chunk_size: usize,
}

impl Default for OtaConfig {
    fn default() -> Self {
        Self {
            token: OTA_DEFAULT_TOKEN,
            post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            packet_pacing_ms: OTA_DEFAULT_PACKET_PACING_MS,
            ack_timeout_ms: OTA_DEFAULT_ACK_TIMEOUT_MS,
            chunk_size: OTA_MAX_ATT_PAYLOAD,
        }
    }
}

/// 发送首字节 `FF15` OTA 数据前必须审计的设备前置条件（ADR-005）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct OtaPreFlightContext {
    pub current_source: InputSource,
    pub usb_cable_disconnected: bool,
    /// 用户显式确认交流供电稳定（无内置电池，中途断电会导致单 Bank `XCOD` 硬砖）。
    pub ac_power_stable: bool,
    /// 刷前 `fsync` 落盘的刷机回执路径（必须提供，防止异常断电后无法溯源）。
    pub receipt_path: Option<PathBuf>,
}

/// `BLE FF15 OTA` 引擎对外可观测的状态迁移枚举。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum OtaState {
    PreFlightValidated,
    VerifyingGaiaCore,
    ReceiptSynced,
    Authenticating,
    Handshaking,
    StreamingBlocks { sent: usize, total: usize },
    HoldingPostCommit { hold_ms: u64 },
    Completed { blocks_written: usize },
}

/// 通过 `watch` 通道实时推送给前端/CLI 的 OTA 进度快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct OtaProgress {
    pub state: OtaState,
    pub blocks_sent: usize,
    pub total_blocks: usize,
    pub elapsed_ms: u64,
    pub hold_remaining_ms: u64,
}

impl Default for OtaProgress {
    fn default() -> Self {
        Self {
            state: OtaState::PreFlightValidated,
            blocks_sent: 0,
            total_blocks: FOT_BLOCKS,
            elapsed_ms: 0,
            hold_remaining_ms: 0,
        }
    }
}

/// 落盘 `fsync` 的刷机审计回执结构。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct OtaReceipt {
    pub state: String,
    pub device_model: String,
    pub source_firmware_version: String,
    pub fot_sha256: String,
    pub token: u32,
    pub blocks_total: usize,
}

/// `BLE FF15 OTA` 会话安全完成后返回的结果报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct OtaReport {
    pub inspection: FotInspection,
    pub device_model: String,
    pub source_firmware_version: String,
    pub blocks_written: usize,
    pub token_used: u32,
    pub post_commit_hold_ms: u64,
    pub final_ack_hex: String,
    pub receipt_path: PathBuf,
    pub state_history: Vec<OtaState>,
}

/// OTA 预检器或异步驱动返回的错误枚举。
#[derive(Debug, Error)]
pub enum OtaError {
    #[error("OTA 预检失败：音箱必须处于蓝牙模式（当前为 {actual:?}）")]
    NotInBluetoothMode { actual: InputSource },

    #[error("OTA 预检失败：无线刷写前必须拔掉 USB-C 数据线（ADR-005）")]
    UsbCableStillConnected,

    #[error(
        "OTA 预检失败：必须确认交流供电稳定后再刷写（MM3A 无内置电池且 XCOD 单 Bank 原地覆写）"
    )]
    AcPowerUnstable,

    #[error("OTA 预检失败：必须指定刷机回执路径以便刷前 fsync 落盘")]
    MissingReceiptPath,

    #[error(
        "OTA 预检失败：post_commit_hold_ms（{actual_ms} ms）低于强制防蓝灯死机下限 {min_ms} ms"
    )]
    PostCommitHoldTooShort { actual_ms: u64, min_ms: u64 },

    #[error("OTA 预检失败：chunk_size（{chunk_size}）无效，必须 >= 20")]
    InvalidChunkSize { chunk_size: usize },

    #[error("OTA 预检失败：.fot 镜像被拒收：{0}")]
    InvalidFotImage(#[from] FotError),

    #[error("OTA 预检失败：GAIA CORE 设备型号核验不匹配（期望 `MOONDROP MM3A`，实际 `{actual}`）")]
    CoreModelMismatch { actual: String },

    #[error("OTA 回滚前 NVRAM 安全清洗失败（已 Fail-Closed 中止刷机）：{reason}")]
    PreRollbackSanitizeFailed { reason: String },

    #[error("OTA 刷前协议核验错误：{0}")]
    Protocol(#[from] ProtocolError),

    #[error("OTA 刷机回执落盘 fsync 失败：{message}")]
    ReceiptIo { message: String },

    #[error("OTA 线协议状态机错误：{0}")]
    Machine(#[from] OtaMachineError),

    #[error("OTA 期间 BLE 传输错误：{0}")]
    Transport(#[from] TransportError),
}

/// 在接触 BLE 射频之前校验全部 ADR-005 OTA 安全前置不变量。
pub fn validate_ota_preflight(
    fot_bytes: &[u8],
    ctx: &OtaPreFlightContext,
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
    if !ctx.ac_power_stable {
        return Err(OtaError::AcPowerUnstable);
    }
    if ctx.receipt_path.is_none() {
        return Err(OtaError::MissingReceiptPath);
    }
    if cfg.post_commit_hold_ms < OTA_MIN_POST_COMMIT_HOLD_MS {
        return Err(OtaError::PostCommitHoldTooShort {
            actual_ms: cfg.post_commit_hold_ms,
            min_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
        });
    }
    if cfg.chunk_size < OTA_MIN_ATT_PAYLOAD {
        return Err(OtaError::InvalidChunkSize {
            chunk_size: cfg.chunk_size,
        });
    }
    let inspection = inspect_fot(fot_bytes)?;
    Ok(inspection)
}

fn write_and_fsync_receipt(path: &Path, receipt: &OtaReceipt) -> Result<(), OtaError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|err| OtaError::ReceiptIo {
            message: format!("创建回执目录失败：{err}"),
        })?;
    }
    let serialized = serde_json::to_string_pretty(receipt).map_err(|err| OtaError::ReceiptIo {
        message: format!("序列化刷机回执失败：{err}"),
    })?;
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)
        .map_err(|err| OtaError::ReceiptIo {
            message: format!("打开回执文件 `{}` 失败：{err}", path.display()),
        })?;
    file.write_all(serialized.as_bytes())
        .and_then(|()| file.write_all(b"\n"))
        .and_then(|()| file.sync_all())
        .map_err(|err| OtaError::ReceiptIo {
            message: format!("写入并 fsync 回执文件 `{}` 失败：{err}", path.display()),
        })?;
    Ok(())
}

async fn write_and_fsync_receipt_async(path: PathBuf, receipt: OtaReceipt) -> Result<(), OtaError> {
    tokio::task::spawn_blocking(move || write_and_fsync_receipt(&path, &receipt))
        .await
        .map_err(|err| OtaError::ReceiptIo {
            message: format!("异步落盘刷机回执任务异常：{err}"),
        })?
}

fn publish_progress(
    tx: Option<&watch::Sender<OtaProgress>>,
    started: Instant,
    state: OtaState,
    blocks_sent: usize,
    hold_remaining_ms: u64,
) {
    if let Some(sender) = tx {
        #[allow(clippy::cast_possible_truncation)]
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let _ = sender.send(OtaProgress {
            state,
            blocks_sent,
            total_blocks: FOT_BLOCKS,
            elapsed_ms,
            hold_remaining_ms,
        });
    }
}

/// 在 `ble` 传输层上执行完整的 `BLE FF15 OTA` 更新流程（无进度回调便捷入口）。
pub async fn run_ble_ota(
    ble: Arc<dyn BleTransport>,
    fot_bytes: &[u8],
    ctx: OtaPreFlightContext,
    cfg: &OtaConfig,
) -> Result<OtaReport, OtaError> {
    run_ble_ota_with_progress(ble, fot_bytes, ctx, cfg, None).await
}

/// 在 `ble` 传输层上执行完整的 `BLE FF15 OTA` 异步驱动并经 `watch::Sender` 实时上报进度。
///
/// 安全保证：
/// 1. 强制 BLE Fail-Closed 身份校验 + ADR-005 预检（蓝牙模式、已拔 USB-C、交流供电稳定、`.fot` 四重校验）；
/// 2. 通过 GAIA `F0 CORE` 核验目标设备型号 `"MOONDROP MM3A"` 与当前版本，并实时查核硬件输入源确为蓝牙；
/// 3. 在发送首字节 `FF15` 前经 `spawn_blocking` + `File::sync_all()`（`fsync`）落盘刷机回执；
/// 4. 收到 `90 8B FF` 后启动**独立不可取消的保连守卫任务**持有 `Arc<dyn BleTransport>` 至少 `>= 5_000 ms`，
///    即便调用方取消外部 Future 也绝不主动调用 `disconnect()`，且保连期满后必定在守卫内发布 `Completed` 终态，
///    彻底规避原厂 `1.2.5` 蓝灯死机与前端锁死在 `post_commit_hold`（ADR-005 / CRIT-03）。
pub async fn run_ble_ota_with_progress(
    ble: Arc<dyn BleTransport>,
    fot_bytes: &[u8],
    ctx: OtaPreFlightContext,
    cfg: &OtaConfig,
    progress_tx: Option<watch::Sender<OtaProgress>>,
) -> Result<OtaReport, OtaError> {
    run_ble_ota_with_progress_and_caps(ble, fot_bytes, ctx, cfg, progress_tx, None).await
}

#[allow(clippy::too_many_lines)]
pub(crate) async fn run_ble_ota_with_progress_and_caps(
    ble: Arc<dyn BleTransport>,
    fot_bytes: &[u8],
    ctx: OtaPreFlightContext,
    cfg: &OtaConfig,
    progress_tx: Option<watch::Sender<OtaProgress>>,
    known_caps: Option<DeviceCapabilities>,
) -> Result<OtaReport, OtaError> {
    let started = Instant::now();

    let ble_identity = ble.identity().ok_or(TransportError::IdentityRejected(
        IdentityRejection::MissingIdentity,
    ))?;
    ble_identity
        .verify_ble_fail_closed()
        .map_err(TransportError::IdentityRejected)?;

    let inspection = validate_ota_preflight(fot_bytes, &ctx, cfg)?;
    let receipt_path = ctx.receipt_path.ok_or(OtaError::MissingReceiptPath)?;

    if !ble.is_connected() {
        return Err(OtaError::Transport(TransportError::Disconnected));
    }

    let mut history = vec![OtaState::PreFlightValidated];
    publish_progress(
        progress_tx.as_ref(),
        started,
        OtaState::PreFlightValidated,
        0,
        0,
    );

    // 刷前核验 GAIA F0 CORE（设备型号与当前固件版本）。
    history.push(OtaState::VerifyingGaiaCore);
    publish_progress(
        progress_tx.as_ref(),
        started,
        OtaState::VerifyingGaiaCore,
        0,
        0,
    );
    let _ = ble
        .drain_stale_gaia_notifications(HID_STALE_DRAIN_LIMIT)
        .await?;
    let name_req = gaia::f0_get_device_name();
    let name_rsp =
        crate::session::ble_gaia_exchange_locked(ble.as_ref(), &name_req, cfg.ack_timeout_ms)
            .await
            .map_err(rollback::map_ble_core_err)?
            .ok_or(OtaError::Transport(TransportError::Timeout {
                timeout_ms: cfg.ack_timeout_ms,
            }))?;
    let device_model = gaia::decode_f0_device_name_response(&name_rsp)?;
    if device_model != "MOONDROP MM3A" {
        return Err(OtaError::CoreModelMismatch {
            actual: device_model,
        });
    }

    let ver_req = gaia::f0_get_firmware_version();
    let ver_rsp =
        crate::session::ble_gaia_exchange_locked(ble.as_ref(), &ver_req, cfg.ack_timeout_ms)
            .await
            .map_err(rollback::map_ble_core_err)?
            .ok_or(OtaError::Transport(TransportError::Timeout {
                timeout_ms: cfg.ack_timeout_ms,
            }))?;
    let source_firmware_version = gaia::decode_f0_firmware_version_response(&ver_rsp)?;

    // 刷前实时核验硬件输入源确为蓝牙（防止调用方伪造/缓存过期的 current_source 导致非 BT 态刷机）。
    let cached_f31_snap = rollback::verify_live_bluetooth_source_before_ota(
        ble.as_ref(),
        &source_firmware_version,
        known_caps.as_ref(),
        cfg.ack_timeout_ms,
    )
    .await?;

    // 目标镜像为 Stock125（或未知原厂新版）/ V2Lite 时，发首字节 FF15 前强制执行 NVRAM 安全清洗：
    // 消除共享槽位 0..7 中的 Off (0xFF) 与 -128 dB 静音 PRE_GAIN，并切回 Monitor (0x00)。
    let (detected_target, _) = detect_fot_profile_from_bytes(fot_bytes)?;
    if !matches!(detected_target, Some("v2-full" | "v2-debug")) {
        rollback::sanitize_nvram_before_rollback(
            ble.as_ref(),
            &source_firmware_version,
            known_caps.as_ref(),
            cached_f31_snap.as_ref(),
            cfg.ack_timeout_ms,
            cfg.packet_pacing_ms,
        )
        .await?;
    }

    // 首字节 FF15 写入前先在阻塞线程池 fsync 落盘 transfer_pending 刷机回执。
    let receipt = OtaReceipt {
        state: "transfer_pending".to_owned(),
        device_model: device_model.clone(),
        source_firmware_version: source_firmware_version.clone(),
        fot_sha256: inspection.fot_sha256.clone(),
        token: cfg.token,
        blocks_total: FOT_BLOCKS,
    };
    write_and_fsync_receipt_async(receipt_path.clone(), receipt.clone()).await?;
    history.push(OtaState::ReceiptSynced);
    publish_progress(progress_tx.as_ref(), started, OtaState::ReceiptSynced, 0, 0);

    // 排空旧会话可能残留的 FF14 通知。
    let _ = ble
        .drain_stale_ota_notifications(HID_STALE_DRAIN_LIMIT)
        .await?;

    let local_mtu_payload = cfg
        .chunk_size
        .min(ble.negotiated_mtu().saturating_sub(BLE_ATT_HEADER_LEN))
        .min(OTA_MAX_ATT_PAYLOAD);
    let mut machine = BleFf15OtaMachine::new(
        fot_bytes.to_vec(),
        OtaMachineConfig {
            token: cfg.token,
            local_mtu_payload,
            min_post_commit_hold_ms: cfg.post_commit_hold_ms,
            require_fresh_session: true,
        },
    )?;

    let mut action = machine.start()?;
    let final_ack: [u8; 3];
    let required_hold_ms: u64;

    loop {
        match action {
            OtaAction::SendAuthAndVersion {
                auth_packet,
                version_packet,
            } => {
                history.push(OtaState::Authenticating);
                publish_progress(
                    progress_tx.as_ref(),
                    started,
                    OtaState::Authenticating,
                    0,
                    0,
                );
                // Step 1 Auth 无设备回复，发送后直接进入 Step 2 Version Query。
                ble.write_ota(&auth_packet).await?;
                if cfg.packet_pacing_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(cfg.packet_pacing_ms)).await;
                }
                history.push(OtaState::Handshaking);
                publish_progress(progress_tx.as_ref(), started, OtaState::Handshaking, 0, 0);
                ble.write_ota(&version_packet).await?;

                let rsp = ble.read_ota_notification(cfg.ack_timeout_ms).await?.ok_or(
                    OtaError::Transport(TransportError::Timeout {
                        timeout_ms: cfg.ack_timeout_ms,
                    }),
                )?;
                action = machine.on_notification(&rsp)?;
            }
            OtaAction::SendStart { packet } => {
                ble.write_ota(&packet).await?;
                let rsp = ble.read_ota_notification(cfg.ack_timeout_ms).await?.ok_or(
                    OtaError::Transport(TransportError::Timeout {
                        timeout_ms: cfg.ack_timeout_ms,
                    }),
                )?;
                action = machine.on_notification(&rsp)?;
            }
            OtaAction::SendBlockFragments {
                block_index,
                total_blocks,
                fragments,
                ..
            } => {
                for (frag_idx, frag) in fragments.iter().enumerate() {
                    if frag_idx > 0 && cfg.packet_pacing_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(cfg.packet_pacing_ms)).await;
                    }
                    ble.write_ota(frag).await?;
                }
                let ack = ble.read_ota_notification(cfg.ack_timeout_ms).await?.ok_or(
                    OtaError::Transport(TransportError::Timeout {
                        timeout_ms: cfg.ack_timeout_ms,
                    }),
                )?;
                action = machine.on_notification(&ack)?;
                publish_progress(
                    progress_tx.as_ref(),
                    started,
                    OtaState::StreamingBlocks {
                        sent: block_index + 1,
                        total: total_blocks,
                    },
                    block_index + 1,
                    0,
                );
            }
            OtaAction::HoldPostCommit {
                min_hold_ms,
                final_ack: ack,
            } => {
                final_ack = ack;
                required_hold_ms = cfg.post_commit_hold_ms.max(min_hold_ms);
                break;
            }
        }
    }

    history.push(OtaState::StreamingBlocks {
        sent: FOT_BLOCKS,
        total: FOT_BLOCKS,
    });
    history.push(OtaState::HoldingPostCommit {
        hold_ms: required_hold_ms,
    });

    // 收到 90 8B FF 后先启动不可取消的独立保连守卫任务（再由守卫自身发布 HoldingPostCommit），
    // 确保任何观察到 HoldingPostCommit 的调用方即使立即取消/drop 外层 Future，
    // 守卫也已在运行并完整走完 >= 5_000 ms 保连、disconnect 与 Completed 终态（CRIT-03 / ADR-005）。
    let guard_ble = Arc::clone(&ble);
    let guard_progress = progress_tx;
    let guard_receipt_path = receipt_path.clone();
    let mut commit_receipt = receipt;
    "commit_confirmed".clone_into(&mut commit_receipt.state);
    let receipt_task = tokio::task::spawn_blocking(move || {
        write_and_fsync_receipt(&guard_receipt_path, &commit_receipt)
    });
    let hold_guard = tokio::spawn(async move {
        let hold_start = Instant::now();
        let target = Duration::from_millis(required_hold_ms);
        let tick = Duration::from_millis(OTA_POST_COMMIT_POLL_INTERVAL_MS);
        publish_progress(
            guard_progress.as_ref(),
            started,
            OtaState::HoldingPostCommit {
                hold_ms: required_hold_ms,
            },
            FOT_BLOCKS,
            required_hold_ms,
        );
        while hold_start.elapsed() < target {
            if !guard_ble.is_connected() {
                // 设备已自主断连冷启，立即安全退出。
                break;
            }
            let remaining = target.saturating_sub(hold_start.elapsed());
            #[allow(clippy::cast_possible_truncation)]
            let remaining_ms = remaining.as_millis() as u64;
            publish_progress(
                guard_progress.as_ref(),
                started,
                OtaState::HoldingPostCommit {
                    hold_ms: required_hold_ms,
                },
                FOT_BLOCKS,
                remaining_ms,
            );
            tokio::time::sleep(remaining.min(tick)).await;
        }
        // 保连期满（或设备已自主断连退出保连循环）后统一执行幂等断开，
        // 确保底层 CoreBluetooth 外设句柄与通知泵彻底释放，避免残留状态干扰下一次重连。
        let _ = guard_ble.disconnect().await;
        publish_progress(
            guard_progress.as_ref(),
            started,
            OtaState::Completed {
                blocks_written: FOT_BLOCKS,
            },
            FOT_BLOCKS,
            0,
        );
        receipt_task.await.map_err(|err| OtaError::ReceiptIo {
            message: format!("异步落盘刷机回执任务异常：{err}"),
        })?
    });

    // 等待保连守卫结束；即便本 .await 被取消，hold_guard 仍独立运行直至保连期满并发布 Completed。
    let receipt_result = hold_guard.await.map_err(|err| OtaError::ReceiptIo {
        message: format!("保连守卫任务异常中止：{err}"),
    })?;
    receipt_result?;

    history.push(OtaState::Completed {
        blocks_written: FOT_BLOCKS,
    });

    let mut final_ack_hex = String::with_capacity(final_ack.len() * 2);
    for b in final_ack {
        let _ = write!(&mut final_ack_hex, "{b:02x}");
    }

    Ok(OtaReport {
        inspection,
        device_model,
        source_firmware_version,
        blocks_written: FOT_BLOCKS,
        token_used: cfg.token,
        post_commit_hold_ms: required_hold_ms,
        final_ack_hex,
        receipt_path,
        state_history: history,
    })
}
