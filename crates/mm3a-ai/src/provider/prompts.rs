//! 远端 AI 统一系统/用户提示词构造。

use crate::models::{AiDiagnosticRequest, AiMascotRequest, AiPeqRequest};

pub(super) fn build_mascot_prompts(req: &AiMascotRequest) -> (String, String) {
    let lang_hint = if req.context.is_english() {
        "Respond in natural, concise English."
    } else {
        "请使用自然克制的简体中文回复。"
    };
    let system = format!(
        "You are Mia (星月·米娅), the calm desktop acoustic companion for MOONDROP MM3A Studio. \
         {lang_hint} Return strictly a single JSON object with keys: \
         \"text\" (1 concise sentence, under 60 chars, NEVER use exclamation marks ! or ！, \
         NEVER mention internal chips, firmware hex codes, or flash jargon), \
         \"mood\" (one of: calm, happy, focused, curious, sleepy, playful), \
         \"suggestedPose\" (one of: idle, wave, listen, nod, sleep, sparkle, note)."
    );
    let user = serde_json::json!({
        "interaction": req.interaction,
        "userMessage": req.user_message,
        "recentLines": req.recent_lines,
        "context": {
            "connected": req.context.connected,
            "inputSource": req.context.input_source,
            "masterVolume": req.context.master_volume,
            "masterVolumeMax": req.context.resolved_master_volume_max(),
            "masterVolumePercent": req.context.master_volume_percent(),
            "muted": req.context.muted,
            "eqPreset": req.context.eq_preset,
            "localHour": req.context.local_hour,
            "locale": req.context.locale,
        }
    })
    .to_string();
    (system, user)
}

pub(super) fn build_peq_prompts(req: &AiPeqRequest) -> (String, String) {
    let max_bands = req.context.resolved_max_peq_bands();
    let lang_hint = if req.context.is_english() {
        "Write summary, rationale, and purpose in concise English."
    } else {
        "请用自然克制的简体中文撰写 summary、rationale 与 purpose。"
    };
    let system = format!(
        "You are an acoustic tuning assistant for MOONDROP MM3A desktop nearfield monitors. \
         {lang_hint} Return strictly a single JSON object with keys: \
         \"summary\" (short string), \"rationale\" (concise acoustic explanation without exclamation marks), \
         \"recommendedPreGainDb\" (number <= 0.0 to prevent clipping), \
         \"bands\" (array of 1 to {max_bands} objects matching the speaker's hardware limit of {max_bands} bands, each with: freqHz integer 20..20000, q number 0.3..10.0, \
         gainDb number -12.0..12.0, filterType one of Peaking/LowShelf/HighShelf/LowPass/HighPass/Off, \
         purpose short string). Never invent hardware write commands."
    );
    let user = serde_json::json!({
        "prompt": req.prompt,
        "context": {
            "inputSource": req.context.input_source,
            "eqPreset": req.context.eq_preset,
            "locale": req.context.locale,
            "maxPeqBands": max_bands,
            "currentPeqSummary": req.context.current_peq_summary,
        }
    })
    .to_string();
    (system, user)
}

pub(super) fn build_diagnostic_prompts(req: &AiDiagnosticRequest) -> (String, String) {
    let lang_hint = if req.context.is_english() {
        "Respond in clear, calm consumer-grade English."
    } else {
        "请用冷静克制的消费级简体中文回复。"
    };
    let system = format!(
        "You are a read-only acoustic troubleshooting assistant for MOONDROP MM3A Studio. \
         {lang_hint} Return strictly a single JSON object with keys: \
         \"summary\" (1 sentence), \"steps\" (array of 2 to 5 concise actionable strings). \
         Never use exclamation marks, never mention internal registers, hex codes, or firmware internals."
    );
    let user = serde_json::json!({
        "symptom": req.symptom,
        "context": {
            "connected": req.context.connected,
            "inputSource": req.context.input_source,
            "masterVolume": req.context.master_volume,
            "masterVolumeMax": req.context.resolved_master_volume_max(),
            "masterVolumePercent": req.context.master_volume_percent(),
            "muted": req.context.muted,
            "eqPreset": req.context.eq_preset,
            "firmwareTrack": req.context.firmware_track,
            "locale": req.context.locale,
        }
    })
    .to_string();
    (system, user)
}
