//! `HID 0x24` 与 `BLE GAIA F31 op 0x03/0x04` 共享的主音量线协议编解码与读回校验辅助模块。

use crate::constants::{
    COMPACT_CAP_FINE_VOL_100, HID_MASTER_VOL_MUTE_ONLY_SENTINEL, HID_MASTER_VOL_RELATIVE_SENTINEL,
    MASTER_VOL_MAX_FINE, MASTER_VOL_MAX_LEGACY,
};
use crate::error::ProtocolError;
use crate::policy::PersistenceMode;
use crate::types::{MuteAction, VolumeCommand};

/// 将强类型 [`VolumeCommand`] 编码为 `HID 0x24` / `GAIA F31 op 0x04` 共享线协议载荷。
///
/// - `Absolute`: `[level, mute_action, persist]`（3 B）
/// - `RelativeStep`: `[0xFE, delta_i8_as_u8, unmute_on_up]`（3 B）
/// - `MuteOnly`: `[0xFF, mute_action]`（2 B）
pub(crate) fn encode_volume_command_payload(cmd: VolumeCommand) -> Result<Vec<u8>, ProtocolError> {
    cmd.validate()?;
    match cmd {
        VolumeCommand::Absolute {
            level,
            mute,
            persistence,
        } => Ok(vec![level, mute.as_u8(), persistence.as_u8()]),
        VolumeCommand::RelativeStep {
            delta,
            unmute_on_up,
        } => Ok(vec![
            HID_MASTER_VOL_RELATIVE_SENTINEL,
            delta.to_ne_bytes()[0],
            u8::from(unmute_on_up),
        ]),
        VolumeCommand::MuteOnly(action) => {
            Ok(vec![HID_MASTER_VOL_MUTE_ONLY_SENTINEL, action.as_u8()])
        }
    }
}

/// 解码 `HID 0x24` / `GAIA F31 op 0x04` 写入载荷为强类型 [`VolumeCommand`]（向后兼容 1..=3 B 旧格式）。
pub fn decode_volume_command_payload(payload: &[u8]) -> Result<VolumeCommand, ProtocolError> {
    if payload.is_empty() {
        return Err(ProtocolError::InvalidParameter {
            field: "master_vol_payload",
            reason: "主音量写入载荷不能为空".to_owned(),
        });
    }
    match payload[0] {
        HID_MASTER_VOL_RELATIVE_SENTINEL => {
            if payload.len() < 2 {
                return Err(ProtocolError::InvalidParameter {
                    field: "delta",
                    reason: "相对音量步进（0xFE）缺少 delta 字节".to_owned(),
                });
            }
            let delta = i8::from_ne_bytes([payload[1]]);
            let unmute_on_up = if payload.len() >= 3 {
                if payload[2] > 1 {
                    return Err(ProtocolError::InvalidEnumValue {
                        kind: "UnmuteOnUp",
                        value: payload[2],
                    });
                }
                payload[2] == 1
            } else {
                true
            };
            let cmd = VolumeCommand::RelativeStep {
                delta,
                unmute_on_up,
            };
            cmd.validate()?;
            Ok(cmd)
        }
        HID_MASTER_VOL_MUTE_ONLY_SENTINEL => {
            if payload.len() < 2 {
                return Err(ProtocolError::InvalidParameter {
                    field: "mute_action",
                    reason: "仅静音操作（0xFF）缺少 mute 动作字节".to_owned(),
                });
            }
            let action = MuteAction::try_from(payload[1])?;
            let cmd = VolumeCommand::MuteOnly(action);
            cmd.validate()?;
            Ok(cmd)
        }
        level => {
            let mute = if payload.len() >= 2 {
                MuteAction::try_from(payload[1])?
            } else {
                MuteAction::Unchanged
            };
            let persistence = if payload.len() >= 3 {
                PersistenceMode::try_from(payload[2])?
            } else {
                PersistenceMode::Temporary
            };
            let cmd = VolumeCommand::Absolute {
                level,
                mute,
                persistence,
            };
            cmd.validate()?;
            Ok(cmd)
        }
    }
}

/// 校验 `[vol, mute, max_vol]` 主音量读回三元组（`HID 0x24 GET` 与 `GAIA F31 op 0x03 GET` 共享）。
pub(crate) fn validate_master_vol_get_triplet(
    vol: u8,
    mute: u8,
    max_vol: u8,
) -> Result<(u8, bool, u8), ProtocolError> {
    if !(1..=MASTER_VOL_MAX_FINE).contains(&max_vol) {
        return Err(ProtocolError::InvalidParameter {
            field: "master_volume_max",
            reason: format!("期望范围 1..={MASTER_VOL_MAX_FINE}，实际为 {max_vol}"),
        });
    }
    if vol > max_vol {
        return Err(ProtocolError::InvalidParameter {
            field: "master_volume",
            reason: format!("期望范围 0..={max_vol}，实际为 {vol}"),
        });
    }
    Ok((vol, mute != 0, max_vol))
}

/// 校验 `GAIA F31 op 0x04 SET` 两字节响应 `[vol, mute]` 并推导不变量满足 `vol <= max` 的保守上限。
pub(crate) fn validate_master_vol_set_pair(
    vol: u8,
    mute: u8,
) -> Result<(u8, bool, u8), ProtocolError> {
    if vol > MASTER_VOL_MAX_FINE {
        return Err(ProtocolError::InvalidParameter {
            field: "master_volume",
            reason: format!("期望范围 0..={MASTER_VOL_MAX_FINE}，实际为 {vol}"),
        });
    }
    let inferred_max = if vol > MASTER_VOL_MAX_LEGACY {
        MASTER_VOL_MAX_FINE
    } else {
        MASTER_VOL_MAX_LEGACY
    };
    Ok((vol, mute != 0, inferred_max))
}

/// 校验 `GAIA F31 op 0x07` 紧凑快照中的主音量并返回固件宣告的上限（`16` 或 `100`）。
pub(crate) fn validate_compact_snapshot_vol(vol: u8, sr_ldac: u8) -> Result<u8, ProtocolError> {
    let max_vol = if (sr_ldac & COMPACT_CAP_FINE_VOL_100) != 0 {
        MASTER_VOL_MAX_FINE
    } else {
        MASTER_VOL_MAX_LEGACY
    };
    if vol > max_vol {
        return Err(ProtocolError::InvalidParameter {
            field: "master_volume",
            reason: format!("期望范围 0..={max_vol}，实际为 {vol}"),
        });
    }
    Ok(max_vol)
}
