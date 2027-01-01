//! 从模型响应文本中稳健提取 JSON 并执行消费级文案与声学安全钳位。

use mm3a_protocol::FilterType;
use mm3a_protocol::constants::{AUTOEQ_DEFAULT_SAMPLE_RATE_HZ, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX};
use serde_json::Value;

use crate::error::AiError;
use crate::guard::{
    sanitize_diagnostic_advice, sanitize_mascot_reply, sanitize_peq_suggestion_with_limit,
};
use crate::models::{
    AiDiagnosticAdvice, AiMascotMood, AiMascotPose, AiMascotReply, AiPeqBandProposal,
    AiPeqSuggestion, AiReplySource,
};

/// 从模型输出文本中稳健提取首个完整 JSON 对象（兼容裸 JSON 与 Markdown 代码块）。
pub fn extract_json_object(raw: &str) -> Result<Value, AiError> {
    let trimmed = raw.trim();
    if let Ok(val) = serde_json::from_str::<Value>(trimmed)
        && val.is_object()
    {
        return Ok(val);
    }

    if let Some(start_fence) = trimmed.find("```") {
        let after_fence = &trimmed[start_fence + 3..];
        let after_lang = after_fence
            .find('\n')
            .map_or(after_fence, |nl| &after_fence[nl + 1..]);
        if let Some(end_fence) = after_lang.find("```") {
            let inner = after_lang[..end_fence].trim();
            if let Ok(val) = serde_json::from_str::<Value>(inner)
                && val.is_object()
            {
                return Ok(val);
            }
        }
    }

    let mut depth = 0_usize;
    let mut in_string = false;
    let mut escape_next = false;
    let mut start_byte: Option<usize> = None;

    for (byte_idx, ch) in trimmed.char_indices() {
        if depth == 0 {
            if ch == '{' {
                start_byte = Some(byte_idx);
                depth = 1;
            }
            continue;
        }
        if escape_next {
            escape_next = false;
            continue;
        }
        if in_string {
            match ch {
                '\\' => escape_next = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0
                    && let Some(start) = start_byte
                {
                    let slice = &trimmed[start..=byte_idx];
                    if let Ok(val) = serde_json::from_str::<Value>(slice)
                        && val.is_object()
                    {
                        return Ok(val);
                    }
                }
            }
            _ => {}
        }
    }

    Err(AiError::ProtocolDecode {
        message: "无法从模型响应中提取合法 JSON 对象".to_owned(),
    })
}

/// 将模型 JSON 对象解析为经过安全清洗的 `AiMascotReply`。
pub fn parse_mascot_json(raw_text: &str, source: AiReplySource) -> Result<AiMascotReply, AiError> {
    let val = extract_json_object(raw_text)?;
    let text = val
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "桌宠响应 JSON 缺少 text 字段".to_owned(),
        })?;

    let mood = val
        .get("mood")
        .and_then(Value::as_str)
        .map_or(AiMascotMood::Calm, AiMascotMood::from_str_loose);
    let suggested_pose = val
        .get("suggestedPose")
        .or_else(|| val.get("suggested_pose"))
        .and_then(Value::as_str)
        .map_or(AiMascotPose::Idle, AiMascotPose::from_str_loose);

    Ok(sanitize_mascot_reply(AiMascotReply {
        text: text.to_owned(),
        mood,
        suggested_pose,
        source,
        fallback_reason: None,
    }))
}

/// 将模型 JSON 对象按设备真实段数上限（`1..=18`）解析为经过 `AiPeqGuard` 全量钳位的 `AiPeqSuggestion`。
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn parse_peq_json_with_limit(
    raw_text: &str,
    source: AiReplySource,
    max_bands: usize,
) -> Result<AiPeqSuggestion, AiError> {
    let effective_limit = max_bands.clamp(1, PEQ_BAND_COUNT_MAX);
    let val = extract_json_object(raw_text)?;
    let bands_arr =
        val.get("bands")
            .and_then(Value::as_array)
            .ok_or_else(|| AiError::ProtocolDecode {
                message: "PEQ 响应 JSON 缺少 bands 数组".to_owned(),
            })?;

    if bands_arr.is_empty() {
        return Err(AiError::GuardRejected {
            reason: "模型返回的 PEQ 频段数组为空".to_owned(),
        });
    }

    let mut proposals = Vec::with_capacity(bands_arr.len().min(effective_limit));
    for (idx, item) in bands_arr.iter().take(effective_limit).enumerate() {
        let freq_f64 = item
            .get("freqHz")
            .or_else(|| item.get("freq_hz"))
            .or_else(|| item.get("freq"))
            .and_then(Value::as_f64)
            .ok_or_else(|| AiError::ProtocolDecode {
                message: format!("PEQ 第 {idx} 段缺少有效频率字段"),
            })?;
        let freq_clamped = freq_f64.clamp(20.0, 20_000.0).round() as u16;

        let q = item
            .get("q")
            .or_else(|| item.get("Q"))
            .and_then(Value::as_f64)
            .map_or(1.0, |v| v as f32);

        let gain_db = item
            .get("gainDb")
            .or_else(|| item.get("gain_db"))
            .or_else(|| item.get("gain"))
            .and_then(Value::as_f64)
            .map_or(0.0, |v| v as f32);

        let filter_type = item
            .get("filterType")
            .or_else(|| item.get("filter_type"))
            .or_else(|| item.get("type"))
            .and_then(Value::as_str)
            .map_or(FilterType::Peaking, parse_filter_type_loose);

        let purpose = item
            .get("purpose")
            .and_then(Value::as_str)
            .map(str::to_owned);

        proposals.push(AiPeqBandProposal {
            index: u8::try_from(idx).unwrap_or(0),
            freq_hz: freq_clamped,
            q,
            gain_db,
            filter_type,
            purpose,
        });
    }

    let summary = val
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let rationale = val
        .get("rationale")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let recommended_pre_gain_db = val
        .get("recommendedPreGainDb")
        .or_else(|| val.get("recommended_pre_gain_db"))
        .and_then(Value::as_f64)
        .map_or(0.0, |v| v as f32);

    sanitize_peq_suggestion_with_limit(
        AiPeqSuggestion {
            summary,
            rationale,
            bands: proposals,
            recommended_pre_gain_db,
            source,
            fallback_reason: None,
        },
        AUTOEQ_DEFAULT_SAMPLE_RATE_HZ,
        effective_limit,
    )
}

/// 将模型 JSON 对象按默认 8 段上限解析为经过 `AiPeqGuard` 全量钳位的 `AiPeqSuggestion`。
pub fn parse_peq_json(raw_text: &str, source: AiReplySource) -> Result<AiPeqSuggestion, AiError> {
    parse_peq_json_with_limit(raw_text, source, PEQ_BAND_COUNT)
}

/// 将模型 JSON 对象解析为经过安全清洗的 `AiDiagnosticAdvice`。
pub fn parse_diagnostic_json(
    raw_text: &str,
    source: AiReplySource,
) -> Result<AiDiagnosticAdvice, AiError> {
    let val = extract_json_object(raw_text)?;
    let summary = val
        .get("summary")
        .and_then(Value::as_str)
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "诊断响应 JSON 缺少 summary 字段".to_owned(),
        })?
        .to_owned();

    let steps = val
        .get("steps")
        .and_then(Value::as_array)
        .map_or_default(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        });

    Ok(sanitize_diagnostic_advice(AiDiagnosticAdvice {
        summary,
        steps,
        source,
        fallback_reason: None,
    }))
}

/// 宽松解析滤波器类型字符串（兼容大小写与 APO/REW 简称）。
pub fn parse_filter_type_loose(raw: &str) -> FilterType {
    match raw
        .trim()
        .to_ascii_lowercase()
        .replace(['_', '-', ' '], "")
        .as_str()
    {
        "off" | "none" | "bypass" => FilterType::Off,
        "lowshelf" | "lsc" | "ls" | "low" => FilterType::LowShelf,
        "highshelf" | "hsc" | "hs" | "high" => FilterType::HighShelf,
        "lowpass" | "lpq" | "lp" => FilterType::LowPass,
        "highpass" | "hpq" | "hp" => FilterType::HighPass,
        _ => FilterType::Peaking,
    }
}
