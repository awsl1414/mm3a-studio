//! 与平台解耦的场景自动触发引擎：支持前台进程匹配、可选音频输出过滤、优先级、防抖、冷却期与重复状态抑制。

use std::collections::HashMap;
use std::time::Instant;

use mm3a_protocol::{EqPreset, InputSource};
use serde::{Deserialize, Serialize};

use crate::Mm3aController;
use crate::error::CoreError;

/// 默认单条规则触发后的冷却期（ms）。
pub const DEFAULT_RULE_COOLDOWN_MS: u64 = 1_500;

/// 场景自动触发规则模型。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SceneRule {
    pub id: String,
    pub app_name: String,
    /// 前台进程名匹配关键字（不区分大小写子串或精确匹配）。
    pub process_hint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_source: Option<InputSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eq_preset: Option<EqPreset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bt_game_mode: Option<bool>,
    /// 可选音频输出设备名称过滤关键字（为空则不限制音频输出设备）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_output_hint: Option<String>,
    /// 优先级（数值越大越优先匹配）。
    #[serde(default)]
    pub priority: i32,
    /// 该规则两次触发之间的最小冷却间隔（ms）。
    #[serde(default = "default_rule_cooldown_ms")]
    pub cooldown_ms: u64,
    pub enabled: bool,
}

const fn default_rule_cooldown_ms() -> u64 {
    DEFAULT_RULE_COOLDOWN_MS
}

/// 场景规则命中并经过防抖、冷却与重复状态过滤后产出的待执行动作。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SceneAction {
    pub rule_id: String,
    pub app_name: String,
    pub matched_process: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_source: Option<InputSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eq_preset: Option<EqPreset>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bt_game_mode: Option<bool>,
}

impl SceneAction {
    /// 判断动作与另一动作的硬件目标状态是否完全一致（用于重复状态抑制）。
    pub const fn same_target_state(&self, other: &Self) -> bool {
        let same_input = match (self.input_source, other.input_source) {
            (None, None) => true,
            (Some(a), Some(b)) => a.as_u8() == b.as_u8(),
            _ => false,
        };
        let same_eq = match (self.eq_preset, other.eq_preset) {
            (None, None) => true,
            (Some(a), Some(b)) => a.as_u8() == b.as_u8(),
            _ => false,
        };
        let same_game = match (self.bt_game_mode, other.bt_game_mode) {
            (None, None) => true,
            (Some(a), Some(b)) => a == b,
            _ => false,
        };
        same_input && same_eq && same_game
    }

    fn effective_state_key(&self) -> (Option<InputSource>, Option<EqPreset>, Option<bool>) {
        (self.input_source, self.eq_preset, self.bt_game_mode)
    }
}

/// 供 `AutomationEngine` 求值的完整前台上下文（支持确定性时钟单测）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomationContext {
    pub process_name: String,
    pub audio_output: Option<String>,
    pub now_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingCandidate {
    rule_id: String,
    first_seen_ms: u64,
}

/// 纯逻辑场景自动触发引擎（内置优先级排序、防抖窗口、单规则冷却与重复状态抑制）。
#[derive(Debug)]
pub struct AutomationEngine {
    rules: Vec<SceneRule>,
    debounce_ms: u64,
    started_at: Instant,
    active_rule_id: Option<String>,
    active_state: Option<(Option<InputSource>, Option<EqPreset>, Option<bool>)>,
    last_triggered_ms: HashMap<String, u64>,
    pending: Option<PendingCandidate>,
}

impl AutomationEngine {
    /// 使用给定规则集构建引擎（默认 0 ms 防抖，可通过 [`Self::with_debounce_ms`] 开启）。
    pub fn new(mut rules: Vec<SceneRule>) -> Self {
        sort_rules(&mut rules);
        Self {
            rules,
            debounce_ms: 0,
            started_at: Instant::now(),
            active_rule_id: None,
            active_state: None,
            last_triggered_ms: HashMap::new(),
            pending: None,
        }
    }

    /// 配置前台切换防抖时长（ms）：同一规则需在 `debounce_ms` 窗口内持续命中才会真正产出动作。
    #[must_use]
    pub const fn with_debounce_ms(mut self, debounce_ms: u64) -> Self {
        self.debounce_ms = debounce_ms;
        self
    }

    pub fn rules(&self) -> &[SceneRule] {
        &self.rules
    }

    pub fn set_rules(&mut self, mut rules: Vec<SceneRule>) {
        sort_rules(&mut rules);
        self.rules = rules;
        self.active_rule_id = None;
        self.active_state = None;
        self.pending = None;
    }

    pub fn active_rule_id(&self) -> Option<&str> {
        self.active_rule_id.as_deref()
    }

    /// 清空已激活状态、防抖缓存与冷却历史（例如设备重连后重新同步）。
    pub fn reset_state(&mut self) {
        self.active_rule_id = None;
        self.active_state = None;
        self.last_triggered_ms.clear();
        self.pending = None;
    }

    /// 按当前单调时钟评估前台进程名；命中且通过防抖/冷却/去重时返回 [`SceneAction`]。
    pub fn evaluate_foreground_process(&mut self, process_name: &str) -> Option<SceneAction> {
        let now_ms = u64::try_from(self.started_at.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.evaluate_foreground_process_at(process_name, now_ms)
    }

    /// 使用显式毫秒时间戳评估前台进程名（便于零延迟确定性单元测试）。
    pub fn evaluate_foreground_process_at(
        &mut self,
        process_name: &str,
        now_ms: u64,
    ) -> Option<SceneAction> {
        self.evaluate_context(&AutomationContext {
            process_name: process_name.to_owned(),
            audio_output: None,
            now_ms,
        })
    }

    /// 评估包含前台进程名、音频输出设备名与时间戳的完整上下文。
    pub fn evaluate_context(&mut self, ctx: &AutomationContext) -> Option<SceneAction> {
        let trimmed_proc = ctx.process_name.trim();
        if trimmed_proc.is_empty() {
            self.pending = None;
            return None;
        }

        let Some(matched_rule) = self
            .rules
            .iter()
            .find(|rule| rule_matches(rule, trimmed_proc, ctx.audio_output.as_deref()))
            .cloned()
        else {
            self.pending = None;
            return None;
        };

        // 若该规则没有任何实际动作（三项全为 None），清空待定防抖候选并跳过。
        if matched_rule.input_source.is_none()
            && matched_rule.eq_preset.is_none()
            && matched_rule.bt_game_mode.is_none()
        {
            self.pending = None;
            return None;
        }

        let candidate_action = SceneAction {
            rule_id: matched_rule.id.clone(),
            app_name: matched_rule.app_name.clone(),
            matched_process: trimmed_proc.to_owned(),
            input_source: matched_rule.input_source,
            eq_preset: matched_rule.eq_preset,
            bt_game_mode: matched_rule.bt_game_mode,
        };

        // 1. 重复状态抑制：已处于相同活跃规则或相同有效目标状态时不重复下发硬件写指令。
        if self.active_rule_id.as_deref() == Some(matched_rule.id.as_str())
            || self.active_state == Some(candidate_action.effective_state_key())
        {
            self.pending = None;
            return None;
        }

        // 2. 防抖窗口：连续命中同一候选规则达到 debounce_ms 后才放行。
        if self.debounce_ms > 0 {
            match &self.pending {
                Some(pending) if pending.rule_id == matched_rule.id => {
                    if ctx.now_ms.saturating_sub(pending.first_seen_ms) < self.debounce_ms {
                        return None;
                    }
                }
                _ => {
                    self.pending = Some(PendingCandidate {
                        rule_id: matched_rule.id.clone(),
                        first_seen_ms: ctx.now_ms,
                    });
                    return None;
                }
            }
        }

        // 3. 冷却期检查：单规则在 cooldown_ms 内不重复触发。
        if matched_rule.cooldown_ms > 0
            && let Some(&prev_ms) = self.last_triggered_ms.get(&matched_rule.id)
            && ctx.now_ms.saturating_sub(prev_ms) < matched_rule.cooldown_ms
        {
            return None;
        }

        self.pending = None;
        self.active_rule_id = Some(matched_rule.id.clone());
        self.active_state = Some(candidate_action.effective_state_key());
        self.last_triggered_ms.insert(matched_rule.id, ctx.now_ms);
        Some(candidate_action)
    }
}

/// 将命中的 [`SceneAction`] 经单拥有者 [`Mm3aController`] 串行下发到硬件。
pub async fn apply_scene_action(
    controller: &Mm3aController,
    action: &SceneAction,
) -> Result<(), CoreError> {
    if let Some(source) = action.input_source {
        controller.set_input_source(source).await?;
    }
    if let Some(preset) = action.eq_preset {
        controller.set_eq_preset(preset).await?;
    }
    if let Some(game_mode) = action.bt_game_mode {
        let _ = controller.set_bt_game_mode(game_mode).await?;
    }
    Ok(())
}

fn sort_rules(rules: &mut [SceneRule]) {
    rules.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
}

fn rule_matches(rule: &SceneRule, process_name: &str, audio_output: Option<&str>) -> bool {
    if !rule.enabled {
        return false;
    }
    let hint = rule.process_hint.trim();
    if hint.is_empty() {
        return false;
    }
    let proc_lower = process_name.to_ascii_lowercase();
    let hint_lower = hint.to_ascii_lowercase();
    if !proc_lower.contains(&hint_lower) {
        return false;
    }
    if let Some(out_hint) = rule.audio_output_hint.as_deref() {
        let trimmed_out = out_hint.trim();
        if !trimmed_out.is_empty() {
            let Some(actual_out) = audio_output else {
                return false;
            };
            if !actual_out
                .to_ascii_lowercase()
                .contains(&trimmed_out.to_ascii_lowercase())
            {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rules() -> Vec<SceneRule> {
        vec![
            SceneRule {
                id: "gaming".to_owned(),
                app_name: "FPS Game".to_owned(),
                process_hint: "cs2".to_owned(),
                input_source: Some(InputSource::Usb),
                eq_preset: Some(EqPreset::Game),
                bt_game_mode: Some(true),
                audio_output_hint: None,
                priority: 10,
                cooldown_ms: 1_000,
                enabled: true,
            },
            SceneRule {
                id: "music".to_owned(),
                app_name: "Music Player".to_owned(),
                process_hint: "foobar".to_owned(),
                input_source: Some(InputSource::Usb),
                eq_preset: Some(EqPreset::Music),
                bt_game_mode: Some(false),
                audio_output_hint: None,
                priority: 5,
                cooldown_ms: 1_000,
                enabled: true,
            },
            SceneRule {
                id: "disabled-rule".to_owned(),
                app_name: "Disabled".to_owned(),
                process_hint: "vlc".to_owned(),
                input_source: Some(InputSource::Aux),
                eq_preset: Some(EqPreset::Cinema),
                bt_game_mode: None,
                audio_output_hint: None,
                priority: 20,
                cooldown_ms: 0,
                enabled: false,
            },
        ]
    }

    #[test]
    fn matches_case_insensitively_suppresses_duplicates_and_respects_disabled() {
        let mut engine = AutomationEngine::new(sample_rules());

        // 禁用规则永不触发。
        assert_eq!(engine.evaluate_foreground_process_at("vlc.exe", 0), None);

        // 首次命中游戏规则。
        let first = engine
            .evaluate_foreground_process_at("CS2.exe", 100)
            .expect("应命中 gaming 规则");
        assert_eq!(first.rule_id, "gaming");
        assert_eq!(first.eq_preset, Some(EqPreset::Game));
        assert_eq!(first.bt_game_mode, Some(true));

        // 重复前台报告应被抑制。
        assert_eq!(engine.evaluate_foreground_process_at("cs2", 200), None);

        // 切换到音乐播放器。
        let second = engine
            .evaluate_foreground_process_at("foobar2000.exe", 500)
            .expect("应切换至 music 规则");
        assert_eq!(second.rule_id, "music");
        assert_eq!(second.eq_preset, Some(EqPreset::Music));

        // 冷却期内（100 -> 800 ms < 1000 ms）切回 gaming 被冷却拦截。
        assert_eq!(engine.evaluate_foreground_process_at("cs2", 800), None);

        // 超过冷却期（100 -> 1200 ms >= 1000 ms）允许再次触发。
        let third = engine
            .evaluate_foreground_process_at("cs2", 1_200)
            .expect("冷却期满应重新触发 gaming");
        assert_eq!(third.rule_id, "gaming");
    }

    #[test]
    fn debounce_and_priority_and_audio_output_filter_work_deterministically() {
        let rules = vec![
            SceneRule {
                id: "low-prio".to_owned(),
                app_name: "Generic Browser".to_owned(),
                process_hint: "chrome".to_owned(),
                input_source: None,
                eq_preset: Some(EqPreset::Monitor),
                bt_game_mode: None,
                audio_output_hint: None,
                priority: 1,
                cooldown_ms: 0,
                enabled: true,
            },
            SceneRule {
                id: "high-prio-mm3a".to_owned(),
                app_name: "Browser on MM3A".to_owned(),
                process_hint: "chrome".to_owned(),
                input_source: None,
                eq_preset: Some(EqPreset::Cinema),
                bt_game_mode: None,
                audio_output_hint: Some("MM3A".to_owned()),
                priority: 10,
                cooldown_ms: 0,
                enabled: true,
            },
        ];

        let mut engine = AutomationEngine::new(rules).with_debounce_ms(300);

        // 音频输出为 MM3A 时，高优先级规则需等待 300 ms 防抖。
        let ctx_t0 = AutomationContext {
            process_name: "google-chrome".to_owned(),
            audio_output: Some("MOONDROP MM3A Analog".to_owned()),
            now_ms: 1_000,
        };
        assert_eq!(engine.evaluate_context(&ctx_t0), None);

        let ctx_t1 = AutomationContext {
            now_ms: 1_250,
            ..ctx_t0.clone()
        };
        assert_eq!(engine.evaluate_context(&ctx_t1), None);

        let ctx_t2 = AutomationContext {
            now_ms: 1_300,
            ..ctx_t0
        };
        let fired = engine
            .evaluate_context(&ctx_t2)
            .expect("满 300 ms 防抖后应触发高优先级规则");
        assert_eq!(fired.rule_id, "high-prio-mm3a");
        assert_eq!(fired.eq_preset, Some(EqPreset::Cinema));
    }

    #[test]
    fn same_target_state_compares_all_hardware_fields_ignoring_rule_id() {
        let base = SceneAction {
            rule_id: "short".to_owned(),
            app_name: "App A".to_owned(),
            matched_process: "a.exe".to_owned(),
            input_source: Some(InputSource::Usb),
            eq_preset: Some(EqPreset::Game),
            bt_game_mode: Some(true),
        };
        let same_state_different_id = SceneAction {
            rule_id: "much-longer-rule-identifier".to_owned(),
            app_name: "App B".to_owned(),
            matched_process: "b.exe".to_owned(),
            ..base.clone()
        };
        assert!(base.same_target_state(&same_state_different_id));

        let diff_source = SceneAction {
            input_source: Some(InputSource::Optical),
            ..base.clone()
        };
        assert!(!base.same_target_state(&diff_source));

        let diff_eq = SceneAction {
            eq_preset: Some(EqPreset::Music),
            ..base.clone()
        };
        assert!(!base.same_target_state(&diff_eq));

        let diff_game_mode = SceneAction {
            bt_game_mode: Some(false),
            ..base.clone()
        };
        assert!(!base.same_target_state(&diff_game_mode));

        let none_game_mode = SceneAction {
            bt_game_mode: None,
            ..base.clone()
        };
        assert!(!base.same_target_state(&none_game_mode));
    }
}
