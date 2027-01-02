//! 零 I/O（sans-I/O）的 `BLE FF15` OTA 线协议状态机（`BleFf15OtaMachine`）。
//!
//! 严格对齐 `01-mm3a-switch-firmware-analysis.md` §4.3 实机逆向证据与 ADR-005 防变砖规范：
//! 1. Auth：`CC AA 55 EE 12 19 E4`（**无设备回复**）；
//! 2. Version Query：`91 00 01` → 精确校验回复 `91 00 01 40 00`；
//! 3. Start：9 B `91 01 02 40 00 <token:u32 LE>`（默认 `0xFFFFFFFF`）→ 解析 14 B
//!    `91 01 02 <cursor:u32 LE> <block:u32 LE> <peer_limit:u16 LE> <ready:u8>`；
//! 4. 1,674 × 512 B 分片：`seq` 从 `2` 起按分片 `mod 256` 递增（`A0`/`20`），每块核对
//!    `90 <blk_seq> <status>`（`blk_seq == ((block_idx + 2) & 0xFF) as u8`），终块严格匹配 `90 8B FF`；
//! 5. 进入不可跳过的 `HoldingPostCommit`（`>= 5_000 ms`）。

use mm3a_protocol::constants::{
    OTA_ACK_MIN_LEN, OTA_ACK_OPCODE, OTA_AUTH_HANDSHAKE, OTA_DATA_SEQ_START, OTA_DEFAULT_TOKEN,
    OTA_ENGINE_VERSION, OTA_FINAL_COMMIT_ACK, OTA_FRAG_CONT_HDR_LEN, OTA_FRAG_CONT_OPCODE,
    OTA_FRAG_FIRST_HDR_LEN, OTA_FRAG_FIRST_OPCODE, OTA_MAX_ATT_PAYLOAD, OTA_MIN_ATT_PAYLOAD,
    OTA_MIN_POST_COMMIT_HOLD_MS, OTA_START_PREFIX, OTA_START_REPLY_LEN, OTA_START_REQ_LEN,
    OTA_STATUS_FINAL_COMMIT, OTA_STATUS_OK, OTA_VERSION_QUERY, OTA_VERSION_REPLY,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::layout::{FOT_BLOCK_SIZE, FOT_BLOCKS, FotError, FotInspection};
use crate::unpack::inspect_fot;

/// 设备在 `FF14` 通知中上报的强类型 OTA 错误码。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub enum OtaDeviceErrorCode {
    /// `0x01`：同版本或相同镜像被固件拒收。
    SameVersionRejected,
    /// `0x03`：FOT 头部损坏或校验失败。
    HeaderCorrupted,
    /// `0x0B`：SPI NOR Flash 读回 CRC 校验失败。
    ReadbackCrcMismatch,
    /// `0x40`：协议分片或块序号错乱，会话已取消。
    SequenceError,
    /// 其他未知设备状态码。
    Unknown(u8),
}

impl OtaDeviceErrorCode {
    pub const fn from_status_byte(code: u8) -> Self {
        match code {
            0x01 => Self::SameVersionRejected,
            0x03 => Self::HeaderCorrupted,
            0x0B => Self::ReadbackCrcMismatch,
            0x40 => Self::SequenceError,
            other => Self::Unknown(other),
        }
    }

    pub const fn as_u8(self) -> u8 {
        match self {
            Self::SameVersionRejected => 0x01,
            Self::HeaderCorrupted => 0x03,
            Self::ReadbackCrcMismatch => 0x0B,
            Self::SequenceError => 0x40,
            Self::Unknown(v) => v,
        }
    }
}

/// sans-I/O `BleFf15OtaMachine` 返回的错误枚举。
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OtaMachineError {
    #[error(".fot 容器未通过 fail-closed 完整性校验：{0}")]
    InvalidFot(#[from] FotError),

    #[error("无效的状态机转换：当前状态为 {state}，无法执行 `{action}`")]
    InvalidState {
        state: &'static str,
        action: &'static str,
    },

    #[error("本端或协商后的 ATT 分片载荷上限 {limit} 字节过小（至少需要 20 字节）")]
    PayloadLimitTooSmall { limit: usize },

    #[error("Step 2 Version 回复异常：期望 91 00 01 40 00，实际 {actual:02X?}")]
    UnexpectedVersionReply { actual: Vec<u8> },

    #[error("Step 3 Start 回复格式异常（期望 14 字节 `91 01 02 ...`）：实际 {actual:02X?}")]
    InvalidStartReply { actual: Vec<u8> },

    #[error("设备报告 OTA 忙态（ready={ready}, peer_limit={peer_limit}），拒绝进入刷写")]
    DeviceNotReady { ready: u8, peer_limit: u16 },

    #[error("设备协商块大小异常：{actual} 字节（MM3A BLE FF15 仅支持 {expected} 字节）")]
    UnsupportedBlockSize { actual: u32, expected: u32 },

    #[error("MM3A BLE FF15 仅支持全新会话，禁止关闭 require_fresh_session（勘误 E-13）")]
    UnsupportedResumeMode,

    #[error("全新会话要求 cursor == 0，但设备返回续传偏移 {cursor}（勘误 E-13）")]
    UnexpectedResumeCursor { cursor: u32 },

    #[error("第 {block} 块 ACK 格式异常：{actual:02X?}")]
    InvalidBlockAck { block: usize, actual: Vec<u8> },

    #[error("第 {block} 块 ACK 序号不匹配：期望 0x{expected:02X}，实际 0x{actual:02X}")]
    BlockSeqMismatch {
        block: usize,
        expected: u8,
        actual: u8,
    },

    #[error("终块提交确认不匹配：期望 90 8B FF，实际 {actual:02X?}")]
    UnexpectedFinalCommitAck { actual: Vec<u8> },

    #[error("设备返回 OTA 错误码 {code:?}（block={block:?}）")]
    DeviceError {
        block: Option<usize>,
        code: OtaDeviceErrorCode,
    },
}

/// 解析后的 14 字节 Step 3 Start 回复。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OtaStartReply {
    pub cursor: u32,
    pub block_size: u32,
    pub peer_limit: u16,
    pub ready: u8,
}

/// `BleFf15OtaMachine` 配置参数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OtaMachineConfig {
    /// 默认 `0xFFFF_FFFF` 强制全新会话，避免与 Classic SPP 续传冲突（勘误 E-13）。
    pub token: u32,
    /// 本地 BLE 栈可发送的单包 ATT 载荷上限（如 `negotiated_mtu - 3`）。
    pub local_mtu_payload: usize,
    /// 收到 `90 8B FF` 后不可跳过的保连下限（`>= 5_000 ms`）。
    pub min_post_commit_hold_ms: u64,
    /// 是否强制要求 `cursor == 0`（桌面端全新会话默认 `true`）。
    pub require_fresh_session: bool,
}

impl Default for OtaMachineConfig {
    fn default() -> Self {
        Self {
            token: OTA_DEFAULT_TOKEN,
            local_mtu_payload: OTA_MAX_ATT_PAYLOAD,
            min_post_commit_hold_ms: OTA_MIN_POST_COMMIT_HOLD_MS,
            require_fresh_session: true,
        }
    }
}

/// `BleFf15OtaMachine` 对外可观测的当前状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtaMachineState {
    Init,
    AwaitingVersion,
    AwaitingStart,
    Streaming {
        block_index: usize,
        next_seq: u8,
        payload_limit: usize,
    },
    HoldingPostCommit {
        min_hold_ms: u64,
        final_ack: [u8; 3],
    },
    Failed,
}

impl OtaMachineState {
    const fn name(self) -> &'static str {
        match self {
            Self::Init => "Init",
            Self::AwaitingVersion => "AwaitingVersion",
            Self::AwaitingStart => "AwaitingStart",
            Self::Streaming { .. } => "Streaming",
            Self::HoldingPostCommit { .. } => "HoldingPostCommit",
            Self::Failed => "Failed",
        }
    }
}

/// 状态机输出给异步 I/O 驱动的下一步指令。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OtaAction {
    /// Step 1 + Step 2：先发送 7 B Auth（**无回复**），再发送 3 B Version Query 并等待 `FF14` 通知。
    SendAuthAndVersion {
        auth_packet: Vec<u8>,
        version_packet: Vec<u8>,
    },
    /// Step 3：发送 9 B Start 请求并等待 14 B `FF14` 通知。
    SendStart { packet: Vec<u8> },
    /// Step 4：顺序发送当前 512 B 块的全部 `A0`/`20` 分片并等待单个 `90 <blk_seq> <status>` ACK。
    SendBlockFragments {
        block_index: usize,
        total_blocks: usize,
        payload_limit: usize,
        fragments: Vec<Vec<u8>>,
    },
    /// Step 5：已收到精确 `90 8B FF`，必须不可取消地保持 BLE 连接至少 `min_hold_ms` 毫秒。
    HoldPostCommit {
        min_hold_ms: u64,
        final_ack: [u8; 3],
    },
}

/// 零 I/O 的 `BLE FF15` OTA 线协议状态机。
#[derive(Debug, Clone)]
pub struct BleFf15OtaMachine {
    fot_bytes: Vec<u8>,
    inspection: FotInspection,
    config: OtaMachineConfig,
    state: OtaMachineState,
}

impl BleFf15OtaMachine {
    /// 创建状态机并立即执行 `.fot` 全量四重 fail-closed 完整性校验。
    pub fn new(fot_bytes: Vec<u8>, config: OtaMachineConfig) -> Result<Self, OtaMachineError> {
        if !config.require_fresh_session {
            return Err(OtaMachineError::UnsupportedResumeMode);
        }
        if config.local_mtu_payload < OTA_MIN_ATT_PAYLOAD {
            return Err(OtaMachineError::PayloadLimitTooSmall {
                limit: config.local_mtu_payload,
            });
        }
        let inspection = inspect_fot(&fot_bytes)?;
        let normalized_cfg = OtaMachineConfig {
            min_post_commit_hold_ms: config
                .min_post_commit_hold_ms
                .max(OTA_MIN_POST_COMMIT_HOLD_MS),
            ..config
        };
        Ok(Self {
            fot_bytes,
            inspection,
            config: normalized_cfg,
            state: OtaMachineState::Init,
        })
    }

    pub fn state(&self) -> OtaMachineState {
        self.state
    }

    pub fn inspection(&self) -> &FotInspection {
        &self.inspection
    }

    pub fn config(&self) -> OtaMachineConfig {
        self.config
    }

    /// 启动握手：输出 Step 1 Auth（无回复）与 Step 2 Version Query。
    pub fn start(&mut self) -> Result<OtaAction, OtaMachineError> {
        if self.state != OtaMachineState::Init {
            return Err(OtaMachineError::InvalidState {
                state: self.state.name(),
                action: "start",
            });
        }
        self.state = OtaMachineState::AwaitingVersion;
        Ok(OtaAction::SendAuthAndVersion {
            auth_packet: OTA_AUTH_HANDSHAKE.to_vec(),
            version_packet: OTA_VERSION_QUERY.to_vec(),
        })
    }

    /// 喂入一条 `FF14` 通知，推进状态机并返回下一步动作。
    pub fn on_notification(&mut self, notification: &[u8]) -> Result<OtaAction, OtaMachineError> {
        match self.state {
            OtaMachineState::AwaitingVersion => self.handle_version_reply(notification),
            OtaMachineState::AwaitingStart => self.handle_start_reply(notification),
            OtaMachineState::Streaming {
                block_index,
                next_seq,
                payload_limit,
            } => self.handle_block_ack(notification, block_index, next_seq, payload_limit),
            other => Err(OtaMachineError::InvalidState {
                state: other.name(),
                action: "on_notification",
            }),
        }
    }

    fn handle_version_reply(&mut self, notification: &[u8]) -> Result<OtaAction, OtaMachineError> {
        if notification
            == [
                OTA_ACK_OPCODE,
                0x00,
                OtaDeviceErrorCode::SequenceError.as_u8(),
            ]
        {
            self.state = OtaMachineState::Failed;
            return Err(OtaMachineError::DeviceError {
                block: None,
                code: OtaDeviceErrorCode::SequenceError,
            });
        }
        if notification != OTA_VERSION_REPLY {
            self.state = OtaMachineState::Failed;
            return Err(OtaMachineError::UnexpectedVersionReply {
                actual: notification.to_vec(),
            });
        }

        let mut start_pkt = Vec::with_capacity(OTA_START_REQ_LEN);
        start_pkt.extend_from_slice(&OTA_START_PREFIX);
        start_pkt.extend_from_slice(&OTA_ENGINE_VERSION.to_le_bytes());
        start_pkt.extend_from_slice(&self.config.token.to_le_bytes());

        self.state = OtaMachineState::AwaitingStart;
        Ok(OtaAction::SendStart { packet: start_pkt })
    }

    fn handle_start_reply(&mut self, notification: &[u8]) -> Result<OtaAction, OtaMachineError> {
        let reply = parse_start_reply(notification).inspect_err(|_| {
            self.state = OtaMachineState::Failed;
        })?;

        if reply.ready != 1 {
            self.state = OtaMachineState::Failed;
            return Err(OtaMachineError::DeviceNotReady {
                ready: reply.ready,
                peer_limit: reply.peer_limit,
            });
        }
        #[allow(clippy::cast_possible_truncation)]
        let expected_block = FOT_BLOCK_SIZE as u32;
        if reply.block_size != expected_block {
            self.state = OtaMachineState::Failed;
            return Err(OtaMachineError::UnsupportedBlockSize {
                actual: reply.block_size,
                expected: expected_block,
            });
        }
        // 勘误 E-13：MM3A BLE FF15 全新会话严禁跳过或忽略非零续传游标硬传块 0。
        if reply.cursor != 0 {
            self.state = OtaMachineState::Failed;
            return Err(OtaMachineError::UnexpectedResumeCursor {
                cursor: reply.cursor,
            });
        }

        let payload_limit = OTA_MAX_ATT_PAYLOAD
            .min(usize::from(reply.peer_limit))
            .min(self.config.local_mtu_payload);
        if payload_limit < OTA_MIN_ATT_PAYLOAD {
            self.state = OtaMachineState::Failed;
            return Err(OtaMachineError::PayloadLimitTooSmall {
                limit: payload_limit,
            });
        }

        let (fragments, next_seq) =
            self.encode_block_fragments(0, OTA_DATA_SEQ_START, payload_limit);
        self.state = OtaMachineState::Streaming {
            block_index: 0,
            next_seq,
            payload_limit,
        };
        Ok(OtaAction::SendBlockFragments {
            block_index: 0,
            total_blocks: FOT_BLOCKS,
            payload_limit,
            fragments,
        })
    }

    fn handle_block_ack(
        &mut self,
        notification: &[u8],
        block_index: usize,
        next_seq: u8,
        payload_limit: usize,
    ) -> Result<OtaAction, OtaMachineError> {
        if notification.len() != OTA_ACK_MIN_LEN || notification[0] != OTA_ACK_OPCODE {
            self.state = OtaMachineState::Failed;
            return Err(OtaMachineError::InvalidBlockAck {
                block: block_index,
                actual: notification.to_vec(),
            });
        }

        #[allow(clippy::cast_possible_truncation)]
        let expected_blk_seq = ((block_index + usize::from(OTA_DATA_SEQ_START)) & 0xFF) as u8;
        let actual_blk_seq = notification[1];
        let status = notification[2];

        if actual_blk_seq != expected_blk_seq {
            self.state = OtaMachineState::Failed;
            return Err(OtaMachineError::BlockSeqMismatch {
                block: block_index,
                expected: expected_blk_seq,
                actual: actual_blk_seq,
            });
        }

        let is_final_block = block_index + 1 == FOT_BLOCKS;
        if is_final_block {
            if notification == OTA_FINAL_COMMIT_ACK {
                self.state = OtaMachineState::HoldingPostCommit {
                    min_hold_ms: self.config.min_post_commit_hold_ms,
                    final_ack: OTA_FINAL_COMMIT_ACK,
                };
                return Ok(OtaAction::HoldPostCommit {
                    min_hold_ms: self.config.min_post_commit_hold_ms,
                    final_ack: OTA_FINAL_COMMIT_ACK,
                });
            }
            self.state = OtaMachineState::Failed;
            if status != OTA_STATUS_OK && status != OTA_STATUS_FINAL_COMMIT {
                return Err(OtaMachineError::DeviceError {
                    block: Some(block_index),
                    code: OtaDeviceErrorCode::from_status_byte(status),
                });
            }
            return Err(OtaMachineError::UnexpectedFinalCommitAck {
                actual: notification.to_vec(),
            });
        }

        if status != OTA_STATUS_OK {
            self.state = OtaMachineState::Failed;
            return Err(OtaMachineError::DeviceError {
                block: Some(block_index),
                code: OtaDeviceErrorCode::from_status_byte(status),
            });
        }

        let next_block = block_index + 1;
        let (fragments, updated_seq) =
            self.encode_block_fragments(next_block, next_seq, payload_limit);
        self.state = OtaMachineState::Streaming {
            block_index: next_block,
            next_seq: updated_seq,
            payload_limit,
        };
        Ok(OtaAction::SendBlockFragments {
            block_index: next_block,
            total_blocks: FOT_BLOCKS,
            payload_limit,
            fragments,
        })
    }

    fn encode_block_fragments(
        &self,
        block_index: usize,
        start_seq: u8,
        payload_limit: usize,
    ) -> (Vec<Vec<u8>>, u8) {
        let offset = block_index * FOT_BLOCK_SIZE;
        let block = &self.fot_bytes[offset..offset + FOT_BLOCK_SIZE];
        let mut fragments = Vec::new();
        let mut seq = start_seq;

        // 首片（10 B 头）：A0 <seq> <offset:u32 LE> <512:u32 LE> <data>
        let first_cap = payload_limit
            .saturating_sub(OTA_FRAG_FIRST_HDR_LEN)
            .min(FOT_BLOCK_SIZE);
        let mut first = Vec::with_capacity(OTA_FRAG_FIRST_HDR_LEN + first_cap);
        first.push(OTA_FRAG_FIRST_OPCODE);
        first.push(seq);
        #[allow(clippy::cast_possible_truncation)]
        {
            first.extend_from_slice(&(offset as u32).to_le_bytes());
            first.extend_from_slice(&(FOT_BLOCK_SIZE as u32).to_le_bytes());
        }
        first.extend_from_slice(&block[..first_cap]);
        fragments.push(first);
        seq = seq.wrapping_add(1);

        // 续片（2 B 头）：20 <seq> <data>
        let mut cursor = first_cap;
        while cursor < FOT_BLOCK_SIZE {
            let cont_cap = payload_limit
                .saturating_sub(OTA_FRAG_CONT_HDR_LEN)
                .min(FOT_BLOCK_SIZE - cursor);
            let mut cont = Vec::with_capacity(OTA_FRAG_CONT_HDR_LEN + cont_cap);
            cont.push(OTA_FRAG_CONT_OPCODE);
            cont.push(seq);
            cont.extend_from_slice(&block[cursor..cursor + cont_cap]);
            fragments.push(cont);
            seq = seq.wrapping_add(1);
            cursor += cont_cap;
        }

        (fragments, seq)
    }
}

/// 解析 Step 3 的精确 14 字节回复：`91 01 02 <cursor:u32 LE> <block:u32 LE> <peer_limit:u16 LE> <ready:u8>`。
pub fn parse_start_reply(bytes: &[u8]) -> Result<OtaStartReply, OtaMachineError> {
    if bytes.len() != OTA_START_REPLY_LEN || bytes[0..OTA_START_PREFIX.len()] != OTA_START_PREFIX {
        return Err(OtaMachineError::InvalidStartReply {
            actual: bytes.to_vec(),
        });
    }
    let cursor = u32::from_le_bytes([bytes[3], bytes[4], bytes[5], bytes[6]]);
    let block_size = u32::from_le_bytes([bytes[7], bytes[8], bytes[9], bytes[10]]);
    let peer_limit = u16::from_le_bytes([bytes[11], bytes[12]]);
    let ready = bytes[13];
    Ok(OtaStartReply {
        cursor,
        block_size,
        peer_limit,
        ready,
    })
}

/// 构造标准 14 字节 Step 3 Start 回复（供确定性仿真器与单元测试复用）。
pub fn build_start_reply(
    cursor: u32,
    block_size: u32,
    peer_limit: u16,
    ready: u8,
) -> [u8; OTA_START_REPLY_LEN] {
    let mut out = [0_u8; OTA_START_REPLY_LEN];
    out[0..OTA_START_PREFIX.len()].copy_from_slice(&OTA_START_PREFIX);
    out[3..7].copy_from_slice(&cursor.to_le_bytes());
    out[7..11].copy_from_slice(&block_size.to_le_bytes());
    out[11..13].copy_from_slice(&peer_limit.to_le_bytes());
    out[13] = ready;
    out
}
