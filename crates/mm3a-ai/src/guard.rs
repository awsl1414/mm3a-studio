//! AI 硬件安全与终端文案输出防火墙（`AiPeqGuard`）。
//!
//! 职责与硬红线：
//! - 对 1..=8 段 PEQ 建议严格钳位频率（`20..=20000 Hz`）、增益（`-12..=+12 dB`）、
//!   Q 值（`0.3..=10.0`，同时满足 AI `[0.3, 12.0]` 约束与硬件 `PEQ_Q_MAX = 10.0`）；
//! - 始终结合 `mm3a_protocol::recommended_pre_gain_db` 计算防削波安全前置衰减，
//!   强制 `recommended_pre_gain_db <= 0.0` 且位于 `[-128.0, 0.0]`；
//! - 对桌宠台词、调音解释与诊断文案自动清除感叹号（`!`/`！`）与内部工程/逆向术语，
//!   并严格限长防止撑爆气泡或卡片 UI。

use mm3a_protocol::constants::{
    AUTOEQ_DEFAULT_SAMPLE_RATE_HZ, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX, PEQ_FREQ_MAX_HZ,
    PEQ_FREQ_MIN_HZ, PEQ_Q_MAX, PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB,
};
use mm3a_protocol::{FilterType, PeqBand, recommended_pre_gain_db};

use crate::error::AiError;
use crate::models::{AiDiagnosticAdvice, AiMascotReply, AiPeqBandProposal, AiPeqSuggestion};

/// AI PEQ 建议允许的单段增益下限（dB）。
pub const AI_PEQ_GAIN_MIN_DB: f32 = -12.0;
/// AI PEQ 建议允许的单段增益上限（dB）。
pub const AI_PEQ_GAIN_MAX_DB: f32 = 12.0;
/// AI PEQ 建议允许的 Q 值下限。
pub const AI_PEQ_Q_MIN: f32 = 0.3;
/// AI PEQ 建议允许的 Q 值上限（与硬件 `PEQ_Q_MAX = 10.0` 对齐，且严格位于 `[0.3, 12.0]` 内）。
pub const AI_PEQ_Q_MAX: f32 = PEQ_Q_MAX;

/// 桌宠气泡台词最大字符数（防撑爆浮窗与聊天气泡）。
pub const MASCOT_REPLY_MAX_CHARS: usize = 88;
/// PEQ 建议摘要最大字符数。
pub const PEQ_SUMMARY_MAX_CHARS: usize = 120;
/// PEQ 建议说明最大字符数。
pub const PEQ_RATIONALE_MAX_CHARS: usize = 360;
/// 单段 PEQ 用途短标签最大字符数。
pub const PEQ_PURPOSE_MAX_CHARS: usize = 48;
/// 诊断摘要最大字符数。
pub const DIAGNOSTIC_SUMMARY_MAX_CHARS: usize = 180;
/// 单条诊断建议步骤最大字符数。
pub const DIAGNOSTIC_STEP_MAX_CHARS: usize = 160;
/// 诊断建议最多保留的步骤条数。
pub const DIAGNOSTIC_MAX_STEPS: usize = 6;

/// 需要从面向普通终端用户的 AI 文案中过滤的内部工程与黑话字面量（不区分大小写匹配）。
const FORBIDDEN_JARGON_LITERALS: &[&str] = &[
    "spi nor",
    "fail-closed",
    "ws2812b",
    "bt8961b",
    "acm8625s",
    "appuhdr5",
    "xcod",
    "uac1 fu2",
    "uac 1.0 fu2",
    "35d8:012e",
    "0xc6a3a868",
    "0xffffffff",
    "90 8b ff",
    "ble ff15",
    "mm3a-core",
    "mm3a-daemon",
    "blue-led lockup",
    "zero reckless",
    "never recklessly",
    "绝不乱写",
    "绝不会",
    "绝不落盘",
    "稳稳拦截",
    "零 flash 写入",
    "零flash写入",
    "护盘",
    "蓝灯死机",
    "必变砖",
    "硬锁止",
];

/// AI 安全防火墙门面类型（提供静态方法便于独立单测与跨模块调用）。
#[derive(Debug, Default, Clone, Copy)]
pub struct AiPeqGuard;

impl AiPeqGuard {
    /// 按设备真实段数上限（`1..=18`）对 AI 输出的 PEQ 建议执行全量安全校验与防削波前置余量计算。
    pub fn sanitize_peq_suggestion_with_limit(
        suggestion: AiPeqSuggestion,
        sample_rate_hz: f64,
        max_bands: usize,
    ) -> Result<AiPeqSuggestion, AiError> {
        sanitize_peq_suggestion_with_limit(suggestion, sample_rate_hz, max_bands)
    }

    /// 对 AI 输出的 PEQ 建议执行全量安全校验与防削波前置余量计算（默认 8 段上限）。
    pub fn sanitize_peq_suggestion(
        suggestion: AiPeqSuggestion,
        sample_rate_hz: f64,
    ) -> Result<AiPeqSuggestion, AiError> {
        sanitize_peq_suggestion(suggestion, sample_rate_hz)
    }

    /// 对 AI 输出的桌宠台词执行感叹号清洗、术语过滤与气泡限长。
    pub fn sanitize_mascot_reply(reply: AiMascotReply) -> AiMascotReply {
        sanitize_mascot_reply(reply)
    }

    /// 对 AI 输出的诊断建议执行消费级文案清洗与条数限制。
    pub fn sanitize_diagnostic_advice(advice: AiDiagnosticAdvice) -> AiDiagnosticAdvice {
        sanitize_diagnostic_advice(advice)
    }
}

/// 严格校验并钳位 AI 建议的 `1..=max_bands`（最大 18）段 PEQ 参数，自动保证 `recommended_pre_gain_db <= 0.0`。
pub fn sanitize_peq_suggestion_with_limit(
    suggestion: AiPeqSuggestion,
    sample_rate_hz: f64,
    max_bands: usize,
) -> Result<AiPeqSuggestion, AiError> {
    if suggestion.bands.is_empty() {
        return Err(AiError::GuardRejected {
            reason: "PEQ 建议至少需包含 1 个频段".to_owned(),
        });
    }
    let effective_limit = max_bands.clamp(1, PEQ_BAND_COUNT_MAX);

    let safe_sample_rate = if sample_rate_hz.is_finite() && sample_rate_hz >= 8_000.0 {
        sample_rate_hz
    } else {
        AUTOEQ_DEFAULT_SAMPLE_RATE_HZ
    };

    let mut sanitized_bands = Vec::with_capacity(suggestion.bands.len().min(effective_limit));
    for (idx, band) in suggestion
        .bands
        .into_iter()
        .take(effective_limit)
        .enumerate()
    {
        let band_index = u8::try_from(idx).unwrap_or(0);
        let freq_hz = band.freq_hz.clamp(PEQ_FREQ_MIN_HZ, PEQ_FREQ_MAX_HZ);
        let gain_db = sanitize_gain_db(band.gain_db, band.filter_type);
        let q = sanitize_q(band.q);
        let purpose = band
            .purpose
            .map(|p| sanitize_consumer_text(&p, PEQ_PURPOSE_MAX_CHARS))
            .filter(|p| !p.is_empty());

        sanitized_bands.push(AiPeqBandProposal {
            index: band_index,
            freq_hz,
            q,
            gain_db,
            filter_type: band.filter_type,
            purpose,
        });
    }

    let protocol_bands: Vec<PeqBand> = sanitized_bands
        .iter()
        .map(AiPeqBandProposal::to_peq_band)
        .collect();
    let dsp_headroom = recommended_pre_gain_db(&protocol_bands, safe_sample_rate);
    let raw_clamped = if suggestion.recommended_pre_gain_db.is_finite() {
        suggestion
            .recommended_pre_gain_db
            .clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB)
    } else {
        PRE_GAIN_MAX_DB
    };
    // 取 DSP 扫频计算余量与建议值中的更保守（更低）值，并向下取整到 0.1 dB，绝不输出正增益。
    let safe_pre_gain =
        round_down_tenth_db(raw_clamped.min(dsp_headroom)).clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB);

    let summary = sanitize_consumer_text(&suggestion.summary, PEQ_SUMMARY_MAX_CHARS);
    let rationale = sanitize_consumer_text(&suggestion.rationale, PEQ_RATIONALE_MAX_CHARS);

    Ok(AiPeqSuggestion {
        summary: if summary.is_empty() {
            "均衡建议已生成".to_owned()
        } else {
            summary
        },
        rationale: if rationale.is_empty() {
            "参数已按安全频响与余量范围完成整理，可先载入调音台预览效果。".to_owned()
        } else {
            rationale
        },
        bands: sanitized_bands,
        recommended_pre_gain_db: if safe_pre_gain == -0.0 {
            0.0
        } else {
            safe_pre_gain
        },
        source: suggestion.source,
        fallback_reason: suggestion
            .fallback_reason
            .map(|r| sanitize_consumer_text(&r, DIAGNOSTIC_SUMMARY_MAX_CHARS))
            .filter(|r| !r.is_empty()),
    })
}

/// 严格校验并钳位 AI 建议的 1..=8 段 PEQ 参数，自动保证 `recommended_pre_gain_db <= 0.0`。
pub fn sanitize_peq_suggestion(
    suggestion: AiPeqSuggestion,
    sample_rate_hz: f64,
) -> Result<AiPeqSuggestion, AiError> {
    sanitize_peq_suggestion_with_limit(suggestion, sample_rate_hz, PEQ_BAND_COUNT)
}

/// 清洗桌宠台词（移除 `!`/`！`、内部工程黑话与多余换行，并限长防撑爆气泡）。
pub fn sanitize_mascot_reply(reply: AiMascotReply) -> AiMascotReply {
    let cleaned = sanitize_consumer_text(&reply.text, MASCOT_REPLY_MAX_CHARS);
    let text = if cleaned.is_empty() {
        "正在安静陪伴监听中，随时告诉我你想听的感觉。".to_owned()
    } else {
        cleaned
    };

    AiMascotReply {
        text,
        mood: reply.mood,
        suggested_pose: reply.suggested_pose,
        source: reply.source,
        fallback_reason: reply
            .fallback_reason
            .map(|r| sanitize_consumer_text(&r, DIAGNOSTIC_SUMMARY_MAX_CHARS))
            .filter(|r| !r.is_empty()),
    }
}

/// 清洗诊断建议文本并限制步骤数量，确保终端展示冷静克制且不泄露底层术语。
pub fn sanitize_diagnostic_advice(advice: AiDiagnosticAdvice) -> AiDiagnosticAdvice {
    let summary = sanitize_consumer_text(&advice.summary, DIAGNOSTIC_SUMMARY_MAX_CHARS);
    let steps: Vec<String> = advice
        .steps
        .into_iter()
        .map(|s| sanitize_consumer_text(&s, DIAGNOSTIC_STEP_MAX_CHARS))
        .filter(|s| !s.is_empty())
        .take(DIAGNOSTIC_MAX_STEPS)
        .collect();

    AiDiagnosticAdvice {
        summary: if summary.is_empty() {
            "已完成当前设备与音频状态排查建议整理。".to_owned()
        } else {
            summary
        },
        steps,
        source: advice.source,
        fallback_reason: advice
            .fallback_reason
            .map(|r| sanitize_consumer_text(&r, DIAGNOSTIC_SUMMARY_MAX_CHARS))
            .filter(|r| !r.is_empty()),
    }
}

/// 面向消费级终端界面的文本清洗管线：
/// 1. 折叠换行与控制字符为单空格；
/// 2. 剥离工程/逆向术语与感叹号（`!`/`！`）；
/// 3. 按 Unicode 标量值安全截断至 `max_chars`。
pub fn sanitize_consumer_text(raw: &str, max_chars: usize) -> String {
    let mut single_line = String::with_capacity(raw.len());
    let mut last_was_space = false;
    for ch in raw.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !last_was_space {
                single_line.push(' ');
                last_was_space = true;
            }
        } else {
            single_line.push(ch);
            last_was_space = false;
        }
    }

    let stripped_jargon = strip_forbidden_jargon(single_line.trim());
    let without_bangs = replace_exclamations(&stripped_jargon);
    let normalized = collapse_spaces_and_punctuation(&without_bangs);
    truncate_chars(&normalized, max_chars)
}

fn sanitize_gain_db(gain_db: f32, filter_type: FilterType) -> f32 {
    if matches!(
        filter_type,
        FilterType::Off | FilterType::LowPass | FilterType::HighPass
    ) {
        return 0.0;
    }
    if !gain_db.is_finite() {
        return 0.0;
    }
    let clamped = gain_db.clamp(AI_PEQ_GAIN_MIN_DB, AI_PEQ_GAIN_MAX_DB);
    let rounded = (clamped * 10.0).round() / 10.0;
    if rounded == -0.0 { 0.0 } else { rounded }
}

fn sanitize_q(q: f32) -> f32 {
    if !q.is_finite() {
        return 1.0;
    }
    let clamped = q.clamp(AI_PEQ_Q_MIN, AI_PEQ_Q_MAX);
    (clamped * 100.0).round() / 100.0
}

fn round_down_tenth_db(db: f32) -> f32 {
    if !db.is_finite() {
        return PRE_GAIN_MIN_DB;
    }
    (db * 10.0).floor() / 10.0
}

fn strip_forbidden_jargon(input: &str) -> String {
    let mut current = input.to_owned();
    for literal in FORBIDDEN_JARGON_LITERALS {
        current = remove_case_insensitive(&current, literal);
    }
    current = strip_prefixed_code_token(&current, "ADR-", |c| c.is_ascii_digit());
    current = strip_prefixed_code_token(&current, "勘误 E-", |c| c.is_ascii_digit());
    current = strip_prefixed_code_token(&current, "勘误E-", |c| c.is_ascii_digit());
    current = strip_prefixed_code_token(&current, "Erratum E-", |c| c.is_ascii_digit());
    current = strip_prefixed_code_token(&current, "HID 0x", |c| c.is_ascii_hexdigit());
    current = strip_prefixed_code_token(&current, "HID0x", |c| c.is_ascii_hexdigit());
    current = strip_prefixed_code_token(&current, "GAIA F", |c| c.is_ascii_digit());
    current = strip_word_case_insensitive(&current, "brick");
    current = strip_word_case_insensitive(&current, "bricked");
    current = strip_word_case_insensitive(&current, "bricking");
    current = strip_word_case_insensitive(&current, "bricks");
    current
}

fn remove_case_insensitive(haystack: &str, needle: &str) -> String {
    if needle.is_empty() {
        return haystack.to_owned();
    }
    let hay_chars: Vec<char> = haystack.chars().collect();
    let needle_lower: Vec<char> = needle.chars().flat_map(char::to_lowercase).collect();
    if needle_lower.is_empty() || hay_chars.len() < needle_lower.len() {
        return haystack.to_owned();
    }
    let mut out = String::with_capacity(haystack.len());
    let mut i = 0;
    while i < hay_chars.len() {
        if i + needle_lower.len() <= hay_chars.len()
            && hay_chars[i..i + needle_lower.len()]
                .iter()
                .zip(&needle_lower)
                .all(|(h, n)| h.to_lowercase().next() == Some(*n))
        {
            i += needle_lower.len();
        } else {
            out.push(hay_chars[i]);
            i += 1;
        }
    }
    out
}

fn strip_prefixed_code_token<F>(input: &str, prefix: &str, is_tail: F) -> String
where
    F: Fn(char) -> bool,
{
    let chars: Vec<char> = input.chars().collect();
    let prefix_lower: Vec<char> = prefix.chars().flat_map(char::to_lowercase).collect();
    if prefix_lower.is_empty() || chars.len() <= prefix_lower.len() {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        if i + prefix_lower.len() < chars.len()
            && chars[i..i + prefix_lower.len()]
                .iter()
                .zip(&prefix_lower)
                .all(|(h, p)| h.to_lowercase().next() == Some(*p))
            && is_tail(chars[i + prefix_lower.len()])
        {
            i += prefix_lower.len();
            while i < chars.len() && is_tail(chars[i]) {
                i += 1;
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn strip_word_case_insensitive(input: &str, word: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let word_lower: Vec<char> = word.chars().flat_map(char::to_lowercase).collect();
    if word_lower.is_empty() || chars.len() < word_lower.len() {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        let prev_ok = i == 0 || !chars[i - 1].is_ascii_alphanumeric();
        let end = i + word_lower.len();
        let next_ok = chars.get(end).is_none_or(|c| !c.is_ascii_alphanumeric());
        if prev_ok
            && end <= chars.len()
            && next_ok
            && chars[i..end]
                .iter()
                .zip(&word_lower)
                .all(|(h, w)| h.to_lowercase().next() == Some(*w))
        {
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn replace_exclamations(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_was_period = false;
    for ch in input.chars() {
        match ch {
            '！' => {
                if !prev_was_period {
                    out.push('。');
                    prev_was_period = true;
                }
            }
            '!' => {
                if !prev_was_period {
                    out.push('.');
                    prev_was_period = true;
                }
            }
            '。' | '.' => {
                out.push(ch);
                prev_was_period = true;
            }
            _ => {
                out.push(ch);
                prev_was_period = false;
            }
        }
    }
    out
}

fn collapse_spaces_and_punctuation(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_space = false;
    for ch in input.chars() {
        if ch == ' ' {
            if !last_space && !out.is_empty() {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out.trim().to_owned()
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let chars: Vec<char> = input.chars().collect();
    if chars.len() <= max_chars {
        return input.to_owned();
    }
    if max_chars == 1 {
        return "…".to_owned();
    }
    let mut out: String = chars[..max_chars - 1].iter().collect();
    out.push('…');
    out
}
