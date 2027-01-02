//! `mm3a-core` 统一强类型错误枚举。

use mm3a_protocol::constants::BLE_ATT_ERR_INSUFFICIENT_AUTH;
use mm3a_protocol::{FirmwareTrack, ProtocolError};
use mm3a_transport::{IdentityRejection, TransportError};
use thiserror::Error;

use crate::ota::OtaError;

/// 传输错误所属物理通道，供上层按通道精准驱逐失效链路而不误杀健康对端链路。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransportChannel {
    Hid,
    Ble,
}

impl TransportChannel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hid => "hid",
            Self::Ble => "ble",
        }
    }
}

/// [`crate::Mm3aController`] 返回的错误枚举。
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("未挂载 HID 传输层")]
    HidNotConnected,

    #[error("未挂载 BLE 传输层")]
    BleNotConnected,

    #[error("未挂载任何可用传输层（USB HID 或 BLE）")]
    NoTransportConnected,

    #[error(
        "会话代际已失效（期望代际 {expected}，当前围栏代际 {current}）；可能因系统休眠或设备热插拔触发，请重新激活会话"
    )]
    StaleGeneration { expected: u64, current: u64 },

    #[error(
        "检测到 USB HID 响应串包冲突（期望命令 0x{expected:02X}，实际收到 0x{actual:02X}）；请关闭浏览器版 MOONDROP Hub WebHID 页面或其他并发控制程序后重试"
    )]
    HidCommandCollision { expected: u8, actual: u8 },

    #[error("写后读回对账失败（字段 `{field}`：期望 {expected}，实际 {actual}）")]
    ReadbackVerificationFailed {
        field: &'static str,
        expected: String,
        actual: String,
    },

    #[error("等待 BLE `{operation}` 响应超时（{timeout_ms} ms）")]
    BleResponseTimeout {
        operation: &'static str,
        timeout_ms: u64,
    },

    #[error("传输层错误：{0}")]
    Transport(#[from] TransportError),

    #[error("协议错误：{0}")]
    Protocol(#[from] ProtocolError),

    #[error("OTA 错误：{0}")]
    Ota(#[from] OtaError),

    #[error(
        "SPI NOR Flash 磨损保护已拦截原厂 1.2.5 上的 HID 0x23 PRE_GAIN 写入（{reason}）；请升级至 v2-lite/v2-full 以启用零磨损音量调节（ADR-002）"
    )]
    FlashWearGuardBlocked { reason: &'static str },

    #[error("{}", format_unsupported_by_firmware_track(feature, *required, *current))]
    UnsupportedByFirmwareTrack {
        feature: &'static str,
        required: FirmwareTrack,
        current: FirmwareTrack,
    },

    #[error("PEQ 频段数量超出当前设备能力边界（期望 1..={expected} 段，实际为 {actual}）")]
    InvalidPeqBandCount { expected: usize, actual: usize },

    #[error("PEQ 频段集合校验失败：{reason}")]
    InvalidPeqBands { reason: String },
}

fn format_unsupported_by_firmware_track(
    feature: &str,
    required: FirmwareTrack,
    current: FirmwareTrack,
) -> String {
    if feature == "hid_debug_only" {
        return "免拆调试功能（HID 0x3E / ACM8625S I2C）需要 USB-C 有线连接，纯蓝牙模式下不可用"
            .to_owned();
    }
    format!("功能 `{feature}` 需要固件轨道 {required:?}（当前轨道：{current:?}）")
}

impl CoreError {
    /// 蓝牙一拖二 Labs 与 Sony LDAC 内存保护互斥冲突的强类型字段标记。
    pub const FIELD_MULTIPOINT_LDAC_CONFLICT: &'static str = "multipoint_ldac_conflict";

    /// 免拆机调试台 `ACM8625S` I2C 分频/相位/DRC 安全护栏拦截的强类型字段标记。
    pub const FIELD_DEBUG_GUARD_VIOLATION: &'static str = "acm8625s_debug_guard";

    /// 纯 USB 模式且未开启 USB 蓝牙保活时（硬件蓝牙协议栈已下电）拦截实时蓝牙栈操作的结构化字段标记。
    pub const FIELD_BT_STACK_POWERED_DOWN: &'static str = "bt_stack_powered_down";

    /// USB HID 通道传输错误的结构化前缀标记（保持 `CoreError::Transport` 变体向后兼容）。
    pub const TRANSPORT_CHANNEL_TAG_HID: &'static str = "[HID]";

    /// BLE 通道传输错误的结构化前缀标记（保持 `CoreError::Transport` 变体向后兼容）。
    pub const TRANSPORT_CHANNEL_TAG_BLE: &'static str = "[BLE]";

    /// 为底层传输错误附加显式物理通道上下文（保持 `CoreError::Transport` 变体形态对下游兼容）。
    ///
    /// - USB HID 上的 `Disconnected` 会包装为带 `[HID]` 标记的 `TransportError::Io`，
    ///   防止调用方将 HID 物理断联误判为 BLE 断连而连杀健康 BLE 句柄；
    /// - BLE 上的 `Disconnected` 保留 `TransportError::Disconnected` 原变体兼容既有断言。
    pub fn transport_on(channel: TransportChannel, err: TransportError) -> Self {
        match (channel, err) {
            (TransportChannel::Hid, TransportError::Disconnected) => {
                Self::Transport(TransportError::Io {
                    message: format!("{} USB HID 传输连接已断开", Self::TRANSPORT_CHANNEL_TAG_HID),
                })
            }
            (TransportChannel::Hid, TransportError::Io { message }) => {
                Self::Transport(TransportError::Io {
                    message: tag_channel_message(Self::TRANSPORT_CHANNEL_TAG_HID, message),
                })
            }
            (TransportChannel::Ble, TransportError::Io { message }) => {
                Self::Transport(TransportError::Io {
                    message: tag_channel_message(Self::TRANSPORT_CHANNEL_TAG_BLE, message),
                })
            }
            (TransportChannel::Ble, TransportError::Timeout { timeout_ms }) => {
                Self::Transport(TransportError::Io {
                    message: format!(
                        "{} 等待设备响应超时（{timeout_ms} ms）",
                        Self::TRANSPORT_CHANNEL_TAG_BLE
                    ),
                })
            }
            (_, other) => Self::Transport(other),
        }
    }

    /// 为已有 `CoreError` 补充通道上下文（仅对 `CoreError::Transport` 生效）。
    #[must_use]
    pub fn with_transport_channel(self, channel: TransportChannel) -> Self {
        match self {
            Self::Transport(err) => Self::transport_on(channel, err),
            other => other,
        }
    }

    /// 识别传输/连接错误所属物理通道（`Hid` 或 `Ble`）；无法唯一定位时返回 `None`。
    pub fn transport_channel(&self) -> Option<TransportChannel> {
        match self {
            Self::HidNotConnected | Self::HidCommandCollision { .. } => Some(TransportChannel::Hid),
            Self::BleNotConnected | Self::BleResponseTimeout { .. } => Some(TransportChannel::Ble),
            Self::Transport(err) => transport_error_channel(err),
            _ => None,
        }
    }

    /// 判断该错误是否明确来源于 USB HID 通道。
    pub fn is_hid_transport_error(&self) -> bool {
        self.transport_channel() == Some(TransportChannel::Hid)
    }

    /// 判断该错误是否明确来源于 BLE 通道。
    pub fn is_ble_transport_error(&self) -> bool {
        self.transport_channel() == Some(TransportChannel::Ble)
    }

    /// 构造参数/业务前置校验失败错误（保持 `CoreError` 枚举变体对下游向后兼容）。
    pub fn invalid_input(field: &'static str, reason: impl Into<String>) -> Self {
        Self::Protocol(ProtocolError::InvalidParameter {
            field,
            reason: reason.into(),
        })
    }

    /// 构造蓝牙一拖二 Labs 与 Sony LDAC 互斥冲突错误。
    pub fn multipoint_ldac_conflict(reason: impl Into<String>) -> Self {
        Self::invalid_input(Self::FIELD_MULTIPOINT_LDAC_CONFLICT, reason)
    }

    /// 构造 `ACM8625S` 受控调试 I2C 安全护栏拦截错误。
    pub fn debug_guard_violation(reason: impl Into<String>) -> Self {
        Self::invalid_input(Self::FIELD_DEBUG_GUARD_VIOLATION, reason)
    }

    /// 构造纯 USB 无保活态下硬件蓝牙协议栈已下电（`usb_keepalive == false`）拦截错误。
    pub fn bt_stack_powered_down(operation: &'static str) -> Self {
        Self::invalid_input(
            Self::FIELD_BT_STACK_POWERED_DOWN,
            format!(
                "当前处于纯 USB 有线模式且未开启 USB 蓝牙保活，硬件蓝牙协议栈已下电，无法执行实时蓝牙操作 `{operation}`；请先开启「USB 模式保持蓝牙连接」或切换至蓝牙输入源后再试"
            ),
        )
    }

    /// 构造 `ACM8625S` I2C 写入硬件 NACK 错误（固件环日志事件 `0xDE`）。
    pub fn acm_i2c_nack(chip_addr: u8, page: u8, reg: u8) -> Self {
        Self::Transport(TransportError::AcmI2cNack {
            chip_addr,
            page,
            reg,
        })
    }

    /// 构造固件 Guard v2 非蓝牙输入源背景态拒绝 BLE 控制操作错误（ATT `0x08`）。
    pub fn ble_guard_non_bt_rejected(operation: &'static str) -> Self {
        Self::Transport(TransportError::BleAttRejected {
            att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
            operation,
            hint: "设备当前处于非蓝牙输入源背景态，固件 Guard v2 拒绝经 BLE 执行蓝牙控制操作（ATT 0x08）；请先切换至蓝牙输入源，或通过 USB HID 0x3C 执行",
        })
    }

    /// 判断是否为 `ACM8625S` I2C 硬件 NACK 错误（环日志事件 `0xDE`）。
    pub fn is_acm_i2c_nack(&self) -> bool {
        matches!(self, Self::Transport(TransportError::AcmI2cNack { .. }))
    }

    /// 判断是否为固件 Guard v2 非蓝牙背景态拒绝（ATT `0x08`）。
    pub fn is_ble_guard_non_bt_rejected(&self) -> bool {
        matches!(
            self,
            Self::Transport(TransportError::BleAttRejected {
                att_error_code: BLE_ATT_ERR_INSUFFICIENT_AUTH,
                ..
            })
        )
    }

    /// 判断是否为传输层 Fail-Closed 身份校验拒绝（供上层强类型映射到 `IDENTITY_REJECTED`，避免依赖错误文案字符串）。
    pub fn is_identity_rejected(&self) -> bool {
        matches!(self, Self::Transport(TransportError::IdentityRejected(_)))
    }

    /// 判断是否为原厂 Flash 磨损防护拦截（对应 `FLASH_PROTECTION_BLOCKED`）。
    pub fn is_flash_protection_blocked(&self) -> bool {
        matches!(self, Self::FlashWearGuardBlocked { .. })
    }

    /// 判断是否为当前固件能力轨道不支持（对应 `UNSUPPORTED_CAPABILITY`）。
    pub fn is_unsupported_capability(&self) -> bool {
        matches!(self, Self::UnsupportedByFirmwareTrack { .. })
    }

    /// 判断是否为蓝牙一拖二 Labs 与 Sony LDAC 互斥冲突。
    pub fn is_multipoint_ldac_conflict(&self) -> bool {
        matches!(
            self,
            Self::Protocol(ProtocolError::InvalidParameter { field, .. })
                if *field == Self::FIELD_MULTIPOINT_LDAC_CONFLICT
        )
    }

    /// 判断是否为免拆机调试台 `ACM8625S` I2C 安全护栏拦截。
    pub fn is_debug_guard_violation(&self) -> bool {
        matches!(
            self,
            Self::Protocol(ProtocolError::InvalidParameter { field, .. })
                if *field == Self::FIELD_DEBUG_GUARD_VIOLATION
        )
    }

    /// 判断是否为纯 USB 无保活态下硬件蓝牙协议栈已下电拦截。
    pub fn is_bt_stack_powered_down(&self) -> bool {
        matches!(
            self,
            Self::Protocol(ProtocolError::InvalidParameter { field, .. })
                if *field == Self::FIELD_BT_STACK_POWERED_DOWN
        )
    }

    /// 判断是否为危险硬件操作（如 `HID 0x05`）缺少显式二次确认。
    pub fn is_dangerous_action_unconfirmed(&self) -> bool {
        matches!(
            self,
            Self::Protocol(ProtocolError::DangerousActionUnconfirmed { .. })
        )
    }

    /// 判断是否为调用方输入参数校验失败。
    pub fn is_invalid_input(&self) -> bool {
        matches!(
            self,
            Self::InvalidPeqBandCount { .. }
                | Self::InvalidPeqBands { .. }
                | Self::Protocol(
                    ProtocolError::InvalidParameter { .. }
                        | ProtocolError::PositivePreGainForbidden { .. }
                        | ProtocolError::NonFiniteValue { .. }
                        | ProtocolError::DangerousActionUnconfirmed { .. }
                )
        )
    }
}

fn tag_channel_message(tag: &'static str, message: String) -> String {
    let trimmed = message.trim_start();
    if trimmed.starts_with(CoreError::TRANSPORT_CHANNEL_TAG_HID)
        || trimmed.starts_with(CoreError::TRANSPORT_CHANNEL_TAG_BLE)
    {
        return message;
    }
    format!("{tag} {message}")
}

fn transport_error_channel(err: &TransportError) -> Option<TransportChannel> {
    match err {
        TransportError::AcmI2cNack { .. } | TransportError::Timeout { .. } => {
            Some(TransportChannel::Hid)
        }
        TransportError::BleAttRejected { .. } | TransportError::Disconnected => {
            Some(TransportChannel::Ble)
        }
        TransportError::IdentityRejected(rej) => match rej {
            IdentityRejection::MissingUsbVidPid
            | IdentityRejection::UsbVidPidMismatch { .. }
            | IdentityRejection::MissingReport4b
            | IdentityRejection::MissingPhysicalAncestorPath
            | IdentityRejection::MissingAudioAncestorPath
            | IdentityRejection::AncestorMismatch { .. } => Some(TransportChannel::Hid),
            IdentityRejection::MissingBlePeripheralId
            | IdentityRejection::MissingTargetGattService => Some(TransportChannel::Ble),
            IdentityRejection::MissingIdentity | IdentityRejection::PlaceholderSerial { .. } => {
                None
            }
        },
        TransportError::Io { message } => {
            let trimmed = message.trim_start();
            if trimmed.starts_with(CoreError::TRANSPORT_CHANNEL_TAG_HID)
                || trimmed.starts_with("HID ")
                || trimmed.starts_with("USB HID")
                || trimmed.contains("HID 写入失败")
                || trimmed.contains("HID 读取失败")
            {
                Some(TransportChannel::Hid)
            } else if trimmed.starts_with(CoreError::TRANSPORT_CHANNEL_TAG_BLE)
                || trimmed.starts_with("BLE ")
                || trimmed.starts_with("GAIA ")
                || trimmed.contains("BLE ")
                || trimmed.contains("GATT")
            {
                Some(TransportChannel::Ble)
            } else {
                None
            }
        }
    }
}
