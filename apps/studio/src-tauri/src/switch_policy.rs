//! 开关「临时生效 vs 持久保存」策略适配器（唯一真相源：`mm3a_protocol::switch_persistence_policy_for_track`）。
//!
//! 设计原则（Firmware-Capability-First）：
//! - 绝不维护平行策略表，所有开关的临时/持久能力严格由 `mm3a_protocol::switch_persistence_policy_for_track`
//!   按当前 `FirmwareTrack` 真实固件能力派生；
//! - `v2-lite` 下 `lr_reverse` / `prompt_tone_muted` 如实透出 `persistent_only`，绝不伪装支持临时模式；
//! - 后端 Fail-Closed 拦截与策略不兼容的持久化写入请求。

use mm3a_protocol::{
    FirmwareTrack, PersistenceMode, SwitchFeature,
    SwitchPersistencePolicy as ProtocolSwitchPersistencePolicy,
    switch_persistence_policy_for_track,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::CommandError;

/// 开关写入持久化模式：临时生效（掉电恢复）或持久保存（开机保持）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SwitchPersistenceMode {
    Temporary,
    Persistent,
}

impl SwitchPersistenceMode {
    pub const fn as_persist_bool(self) -> bool {
        matches!(self, Self::Persistent)
    }

    pub const fn into_protocol(self) -> PersistenceMode {
        match self {
            Self::Temporary => PersistenceMode::Temporary,
            Self::Persistent => PersistenceMode::Persistent,
        }
    }

    pub const fn from_protocol(mode: PersistenceMode) -> Self {
        match mode {
            PersistenceMode::Temporary => Self::Temporary,
            PersistenceMode::Persistent => Self::Persistent,
        }
    }
}

/// 单个设备开关所支持的持久化策略类别（与前端 `SwitchPersistencePolicy` 对齐）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SwitchPersistencePolicy {
    /// 支持在「临时生效」与「持久保存」之间切换。
    DualMode,
    /// 强制仅临时生效，断电或重启后自动恢复默认（如单声道监听、关机定时、调试代理）。
    TemporaryOnly,
    /// 仅支持持久保存（如 `v2-lite` 的 `lr_reverse` 与原厂/`v2-lite` 的 `prompt_tone_muted`）。
    PersistentOnly,
}

/// 受持久化策略治理的全部设备开关标识符。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SwitchControlId {
    LrReverse,
    AutoSleep,
    LedState,
    LrBalance,
    PromptToneMuted,
    PeqProfile,
    BtGameMode,
    MonoDownmix,
    OffTimer,
    DebugProxy,
    BootDefaultInput,
    MultipointLabs,
    MasterVolume,
}

impl SwitchControlId {
    pub const ALL: &[Self] = &[
        Self::LrReverse,
        Self::AutoSleep,
        Self::LedState,
        Self::LrBalance,
        Self::PromptToneMuted,
        Self::PeqProfile,
        Self::BtGameMode,
        Self::MonoDownmix,
        Self::OffTimer,
        Self::DebugProxy,
        Self::BootDefaultInput,
        Self::MultipointLabs,
        Self::MasterVolume,
    ];

    /// 1:1 映射至 `mm3a_protocol::SwitchFeature` 唯一真相源。
    pub const fn to_protocol_feature(self) -> SwitchFeature {
        match self {
            Self::LrReverse => SwitchFeature::LrReverse,
            Self::AutoSleep => SwitchFeature::AutoSleep,
            Self::LedState => SwitchFeature::LedConfig,
            Self::LrBalance => SwitchFeature::LrBalance,
            Self::PromptToneMuted => SwitchFeature::PromptToneMuted,
            Self::PeqProfile => SwitchFeature::PeqBands,
            Self::BtGameMode => SwitchFeature::BtGameMode,
            Self::MonoDownmix => SwitchFeature::MonoDownmix,
            Self::OffTimer => SwitchFeature::OffTimer,
            Self::DebugProxy => SwitchFeature::DebugAgentArm,
            Self::BootDefaultInput => SwitchFeature::BootConfig,
            Self::MultipointLabs => SwitchFeature::MultipointLabs,
            Self::MasterVolume => SwitchFeature::MasterVolume,
        }
    }
}

/// 单项开关策略元数据描述（用于跨端一致性校验与策略查询）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SwitchPolicyEntry {
    pub id: SwitchControlId,
    pub policy: SwitchPersistencePolicy,
    pub default_mode: SwitchPersistenceMode,
}

/// 从 `mm3a_protocol::switch_persistence_policy_for_track` 派生单项开关在指定固件轨道下的真实策略。
pub const fn policy_entry_for_track(
    id: SwitchControlId,
    track: FirmwareTrack,
) -> SwitchPolicyEntry {
    let proto_policy = switch_persistence_policy_for_track(id.to_protocol_feature(), track);
    let (policy, default_mode) = match proto_policy {
        ProtocolSwitchPersistencePolicy::DualMode { default_mode } => (
            SwitchPersistencePolicy::DualMode,
            SwitchPersistenceMode::from_protocol(default_mode),
        ),
        ProtocolSwitchPersistencePolicy::TemporaryOnly => (
            SwitchPersistencePolicy::TemporaryOnly,
            SwitchPersistenceMode::Temporary,
        ),
        ProtocolSwitchPersistencePolicy::PersistentOnly => (
            SwitchPersistencePolicy::PersistentOnly,
            SwitchPersistenceMode::Persistent,
        ),
    };
    SwitchPolicyEntry {
        id,
        policy,
        default_mode,
    }
}

/// 按当前固件轨道生成完整开关持久化策略表。
pub fn switch_policy_table_for_track(track: FirmwareTrack) -> Vec<SwitchPolicyEntry> {
    SwitchControlId::ALL
        .iter()
        .copied()
        .map(|id| policy_entry_for_track(id, track))
        .collect()
}

/// `v2-full` 完整能力视图下的默认策略条目（便捷入口，按轨道查询请用 [`policy_entry_for_track`]）。
#[cfg(test)]
pub const fn policy_entry_for(id: SwitchControlId) -> SwitchPolicyEntry {
    policy_entry_for_track(id, FirmwareTrack::V2Full)
}

/// 严格按指定固件轨道的真实策略校验并解析最终生效模式；不兼容请求 Fail-Closed 拒收。
pub fn resolve_switch_persistence_for_track(
    id: SwitchControlId,
    track: FirmwareTrack,
    requested: Option<SwitchPersistenceMode>,
) -> Result<SwitchPersistenceMode, CommandError> {
    let proto_policy = switch_persistence_policy_for_track(id.to_protocol_feature(), track);
    let requested_proto = requested.map(SwitchPersistenceMode::into_protocol);
    match proto_policy.resolve(requested_proto) {
        Ok(mode) => Ok(SwitchPersistenceMode::from_protocol(mode)),
        Err(_) => match proto_policy {
            ProtocolSwitchPersistencePolicy::TemporaryOnly => Err(CommandError::invalid_args(
                format!("开关 `{id:?}` 为强制仅临时生效策略，不支持持久保存"),
                Some(json!({
                    "reason": "switch_persistence_temporary_only",
                    "switchId": id,
                    "firmwareTrack": track,
                })),
            )),
            ProtocolSwitchPersistencePolicy::PersistentOnly => Err(CommandError::invalid_args(
                format!("开关 `{id:?}` 在当前固件轨道（{track:?}）下仅支持持久保存模式"),
                Some(json!({
                    "reason": "switch_persistence_persistent_only",
                    "switchId": id,
                    "firmwareTrack": track,
                })),
            )),
            ProtocolSwitchPersistencePolicy::DualMode { default_mode } => {
                Ok(SwitchPersistenceMode::from_protocol(default_mode))
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forced_temporary_only_switches_reject_persistent_requests() {
        for id in [
            SwitchControlId::MonoDownmix,
            SwitchControlId::OffTimer,
            SwitchControlId::DebugProxy,
        ] {
            let entry = policy_entry_for(id);
            assert_eq!(entry.policy, SwitchPersistencePolicy::TemporaryOnly);
            assert_eq!(entry.default_mode, SwitchPersistenceMode::Temporary);
            assert_eq!(
                resolve_switch_persistence_for_track(id, FirmwareTrack::V2Full, None).unwrap(),
                SwitchPersistenceMode::Temporary
            );
            assert_eq!(
                resolve_switch_persistence_for_track(
                    id,
                    FirmwareTrack::V2Full,
                    Some(SwitchPersistenceMode::Temporary),
                )
                .unwrap(),
                SwitchPersistenceMode::Temporary
            );
            let err = resolve_switch_persistence_for_track(
                id,
                FirmwareTrack::V2Full,
                Some(SwitchPersistenceMode::Persistent),
            )
            .unwrap_err();
            assert_eq!(
                err.details
                    .as_ref()
                    .and_then(|d| d.get("reason"))
                    .and_then(serde_json::Value::as_str),
                Some("switch_persistence_temporary_only")
            );
        }
    }

    #[test]
    fn dual_mode_switches_accept_both_temporary_and_persistent_on_v2_full() {
        for id in [
            SwitchControlId::LrReverse,
            SwitchControlId::AutoSleep,
            SwitchControlId::LedState,
            SwitchControlId::LrBalance,
            SwitchControlId::PromptToneMuted,
            SwitchControlId::PeqProfile,
            SwitchControlId::BtGameMode,
            SwitchControlId::BootDefaultInput,
            SwitchControlId::MultipointLabs,
            SwitchControlId::MasterVolume,
        ] {
            let entry = policy_entry_for_track(id, FirmwareTrack::V2Full);
            assert_eq!(entry.policy, SwitchPersistencePolicy::DualMode);
            assert_eq!(
                resolve_switch_persistence_for_track(
                    id,
                    FirmwareTrack::V2Full,
                    Some(SwitchPersistenceMode::Temporary),
                )
                .unwrap(),
                SwitchPersistenceMode::Temporary
            );
            assert_eq!(
                resolve_switch_persistence_for_track(
                    id,
                    FirmwareTrack::V2Full,
                    Some(SwitchPersistenceMode::Persistent),
                )
                .unwrap(),
                SwitchPersistenceMode::Persistent
            );
        }
    }

    #[test]
    fn stock125_exposes_lr_reverse_as_temporary_only() {
        let entry = policy_entry_for_track(SwitchControlId::LrReverse, FirmwareTrack::Stock125);
        assert_eq!(entry.policy, SwitchPersistencePolicy::TemporaryOnly);
        assert_eq!(entry.default_mode, SwitchPersistenceMode::Temporary);
        assert_eq!(
            resolve_switch_persistence_for_track(
                SwitchControlId::LrReverse,
                FirmwareTrack::Stock125,
                None,
            )
            .unwrap(),
            SwitchPersistenceMode::Temporary
        );
        assert_eq!(
            resolve_switch_persistence_for_track(
                SwitchControlId::LrReverse,
                FirmwareTrack::Stock125,
                Some(SwitchPersistenceMode::Temporary),
            )
            .unwrap(),
            SwitchPersistenceMode::Temporary
        );
        let err = resolve_switch_persistence_for_track(
            SwitchControlId::LrReverse,
            FirmwareTrack::Stock125,
            Some(SwitchPersistenceMode::Persistent),
        )
        .unwrap_err();
        assert_eq!(
            err.details
                .as_ref()
                .and_then(|d| d.get("reason"))
                .and_then(serde_json::Value::as_str),
            Some("switch_persistence_temporary_only")
        );
    }

    #[test]
    fn v2_lite_honestly_exposes_lr_reverse_and_prompt_tone_as_persistent_only() {
        for id in [SwitchControlId::LrReverse, SwitchControlId::PromptToneMuted] {
            let entry = policy_entry_for_track(id, FirmwareTrack::V2Lite);
            assert_eq!(entry.policy, SwitchPersistencePolicy::PersistentOnly);
            assert_eq!(entry.default_mode, SwitchPersistenceMode::Persistent);
            let err = resolve_switch_persistence_for_track(
                id,
                FirmwareTrack::V2Lite,
                Some(SwitchPersistenceMode::Temporary),
            )
            .unwrap_err();
            assert_eq!(
                err.details
                    .as_ref()
                    .and_then(|d| d.get("reason"))
                    .and_then(serde_json::Value::as_str),
                Some("switch_persistence_persistent_only")
            );
        }
    }
}
