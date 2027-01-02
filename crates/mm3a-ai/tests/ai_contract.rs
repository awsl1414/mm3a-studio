//! `mm3a-ai` 契约测试：4 大协议请求/响应/模型发现、脱敏安全、多模型 CRUD、JSON 导入导出与本地 Mock HTTP 端到端测试。

use std::sync::Arc;

#[cfg(feature = "client")]
use mm3a_ai::TestAiConnectionRequest;
use mm3a_ai::{
    AI_CONFIG_SCHEMA_VERSION, AI_PEQ_GAIN_MAX_DB, AI_PEQ_GAIN_MIN_DB, AI_PEQ_Q_MAX, AI_PEQ_Q_MIN,
    AiAcousticContext, AiConfig, AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest,
    AiDiscoveredModel, AiError, AiFeatureBindings, AiMascotInteractionKind, AiMascotMood,
    AiMascotPose, AiMascotReply, AiMascotRequest, AiModelDiscoveryResult, AiModelProfile,
    AiOrchestrator, AiPeqBandProposal, AiPeqGuard, AiPeqRequest, AiPeqSuggestion, AiProfileDraft,
    AiProvider, AiProviderKind, AiReplySource, AiSecretKey, BoxFuture, DEFAULT_AI_TIMEOUT_MS,
    FetchAiModelsRequest, MASCOT_REPLY_MAX_CHARS, OFFLINE_RULE_MODEL_ID, OfflineRuleProvider,
    REDACTED_API_KEY, SaveAiConfigRequest, UpsertAiProfileRequest, build_google_gemini_payload,
    build_openai_responses_payload, builtin_provider_presets, extract_json_object,
    parse_anthropic_messages_content, parse_anthropic_models_list, parse_google_gemini_content,
    parse_google_gemini_models_list, parse_mascot_json, parse_openai_chat_content,
    parse_openai_models_list, parse_openai_responses_content, parse_peq_json,
    sanitize_mascot_reply,
};
use mm3a_protocol::constants::{PEQ_BAND_COUNT, PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ};
use mm3a_protocol::{FilterType, hid};

#[test]
fn api_key_debug_serialization_and_export_never_leak_plaintext() {
    let raw_secret = "sk-live-mm3a-top-secret-9876";
    let secret = AiSecretKey::new(raw_secret);

    assert!(!secret.is_empty());
    assert_eq!(secret.masked().as_deref(), Some("****9876"));
    assert_eq!(AiSecretKey::new("abc").masked().as_deref(), Some("****"));
    assert_eq!(AiSecretKey::new("   ").masked(), None);

    let secret_debug = format!("{secret:?}");
    assert!(secret_debug.contains(REDACTED_API_KEY));
    assert!(!secret_debug.contains("top-secret"));
    assert!(!secret_debug.contains("9876"));

    let upsert_req = UpsertAiProfileRequest {
        id: None,
        name: "OpenAI Main".to_owned(),
        provider_kind: AiProviderKind::OpenAiResponses,
        base_url: "https://api.openai.com/v1".to_owned(),
        model: "gpt-5-mini".to_owned(),
        available_models: vec!["gpt-5-mini".to_owned(), "gpt-4.1-mini".to_owned()],
        timeout_ms: DEFAULT_AI_TIMEOUT_MS,
        api_key: Some(raw_secret.to_owned()),
        clear_api_key: false,
        set_active: true,
    };
    let req_debug = format!("{upsert_req:?}");
    assert!(req_debug.contains(REDACTED_API_KEY));
    assert!(!req_debug.contains("top-secret"));

    let draft_req = AiProfileDraft {
        provider_kind: AiProviderKind::GoogleGemini,
        base_url: "https://generativelanguage.googleapis.com/v1beta".to_owned(),
        model: "gemini-2.5-flash".to_owned(),
        timeout_ms: DEFAULT_AI_TIMEOUT_MS,
        api_key: Some("AIzaSy-secret-gemini-4321".to_owned()),
        inherit_key_from_profile_id: None,
    };
    assert!(!format!("{draft_req:?}").contains("AIzaSy-secret"));

    let fetch_req = FetchAiModelsRequest {
        profile_id: None,
        provider_kind: Some(AiProviderKind::GoogleGemini),
        base_url: Some("https://generativelanguage.googleapis.com/v1beta".to_owned()),
        timeout_ms: None,
        api_key: Some("AIzaSy-secret-gemini-4321".to_owned()),
    };
    assert!(!format!("{fetch_req:?}").contains("AIzaSy-secret"));

    let orch = AiOrchestrator::default();
    let status = orch.upsert_profile(upsert_req).expect("upsert profile");
    assert_eq!(status.schema_version, AI_CONFIG_SCHEMA_VERSION);
    assert!(status.enabled);
    assert_eq!(status.active_provider_kind, AiProviderKind::OpenAiResponses);
    assert_eq!(status.active_model, "gpt-5-mini");
    assert_eq!(status.profiles.len(), 1);
    assert!(status.profiles[0].has_api_key);
    assert_eq!(status.profiles[0].api_key_mask.as_deref(), Some("****9876"));

    let status_json = serde_json::to_string(&status).expect("serialize status");
    assert!(!status_json.contains("sk-live"));
    assert!(!status_json.contains("top-secret"));

    let exported = orch.export_profiles_json().expect("export json");
    assert!(!exported.contains("sk-live"));
    assert!(!exported.contains("9876"));
    assert!(!exported.contains("apiKey"));
    assert!(exported.contains("\"schemaVersion\": 2"));
}

#[test]
fn builtin_presets_cover_all_nine_templates_and_four_protocols() {
    let presets = builtin_provider_presets();
    let ids: Vec<&str> = presets.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "openai_responses",
            "openai_chat",
            "anthropic",
            "google_gemini",
            "deepseek",
            "openrouter",
            "ollama",
            "lm_studio",
            "custom",
        ]
    );
    assert!(
        presets
            .iter()
            .any(|p| p.id == "openai_responses"
                && p.provider_kind == AiProviderKind::OpenAiResponses)
    );
    assert!(presets.iter().any(|p| {
        p.id == "openai_chat" && p.provider_kind == AiProviderKind::OpenAiChatCompletions
    }));
    assert!(
        presets.iter().any(|p| {
            p.id == "anthropic" && p.provider_kind == AiProviderKind::AnthropicMessages
        })
    );
    assert!(
        presets.iter().any(|p| {
            p.id == "google_gemini" && p.provider_kind == AiProviderKind::GoogleGemini
        })
    );
}

#[test]
fn multi_model_crud_inline_model_switch_and_dedup_import_work_cleanly() {
    let orch = AiOrchestrator::default();

    // 禁止把 API Key 拼在 URL query string 里
    let bad_url = orch.upsert_profile(UpsertAiProfileRequest {
        id: None,
        name: "Bad Gemini".to_owned(),
        provider_kind: AiProviderKind::GoogleGemini,
        base_url: "https://generativelanguage.googleapis.com/v1beta?key=secret123".to_owned(),
        model: "gemini-2.5-flash".to_owned(),
        available_models: vec![],
        timeout_ms: DEFAULT_AI_TIMEOUT_MS,
        api_key: None,
        clear_api_key: false,
        set_active: false,
    });
    assert!(matches!(
        bad_url,
        Err(AiError::InvalidConfig {
            field: "base_url",
            ..
        })
    ));

    // 新建 2 个配置
    let st1 = orch
        .upsert_profile(UpsertAiProfileRequest {
            id: Some("gemini-pro".to_owned()),
            name: "Google Gemini".to_owned(),
            provider_kind: AiProviderKind::GoogleGemini,
            base_url: "https://generativelanguage.googleapis.com/v1beta/".to_owned(),
            model: "gemini-2.5-flash".to_owned(),
            available_models: vec![
                "gemini-2.5-flash".to_owned(),
                "gemini-2.5-pro".to_owned(),
                "gemini-2.5-flash".to_owned(),
            ],
            timeout_ms: 20_000,
            api_key: Some("AIzaSy-secret-1111".to_owned()),
            clear_api_key: false,
            set_active: true,
        })
        .expect("upsert gemini");
    assert_eq!(st1.active_profile_id.as_deref(), Some("gemini-pro"));
    assert_eq!(
        st1.profiles[0].base_url,
        "https://generativelanguage.googleapis.com/v1beta"
    );
    assert_eq!(
        st1.profiles[0].available_models,
        vec!["gemini-2.5-flash".to_owned(), "gemini-2.5-pro".to_owned()]
    );

    // 同一配置内一键秒切模型
    let switched = orch
        .activate_profile(Some("gemini-pro"), Some("gemini-2.5-pro"))
        .expect("switch model inline");
    assert_eq!(switched.active_model, "gemini-2.5-pro");
    assert_eq!(switched.profiles[0].model, "gemini-2.5-pro");

    // 复制配置
    let duplicated = orch.duplicate_profile("gemini-pro").expect("duplicate");
    assert_eq!(duplicated.profiles.len(), 2);
    assert!(duplicated.profiles[1].has_api_key);
    assert!(duplicated.profiles[1].name.ends_with("(Copy)"));
    let dup_id = duplicated.profiles[1].id.clone();

    // 绑定分场景模型
    let bound = orch
        .save_hub_settings(SaveAiConfigRequest {
            enabled: true,
            active_profile_id: Some("gemini-pro".to_owned()),
            feature_bindings: AiFeatureBindings {
                peq_assistant_profile_id: Some(dup_id.clone()),
                mascot_chat_profile_id: None,
                diagnostics_profile_id: None,
            },
            enable_mascot_chat: true,
            enable_peq_assistant: true,
            enable_diagnostics: true,
        })
        .expect("save feature bindings");
    assert_eq!(
        bound.feature_bindings.peq_assistant_profile_id.as_deref(),
        Some(dup_id.as_str())
    );

    // 导出再导入到自身：全部命中去重跳过
    let exported_json = orch.export_profiles_json().expect("export");
    let reimport = orch
        .import_profiles_json(&exported_json)
        .expect("reimport dedup");
    assert_eq!(reimport.imported_count, 0);
    assert_eq!(reimport.skipped_count, 2);

    // 导入到空实例：全部导入成功且不含密钥
    let fresh = AiOrchestrator::default();
    let imported = fresh
        .import_profiles_json(&exported_json)
        .expect("fresh import");
    assert_eq!(imported.imported_count, 2);
    assert_eq!(imported.skipped_count, 0);
    assert!(imported.status.profiles.iter().all(|p| !p.has_api_key));

    // 删除被绑定的配置：自动清理分场景引用
    let after_del = orch.delete_profile(&dup_id).expect("delete dup");
    assert_eq!(after_del.profiles.len(), 1);
    assert_eq!(after_del.feature_bindings.peq_assistant_profile_id, None);

    // 秒切离线规则引擎
    let offline = orch.activate_profile(None, None).expect("switch offline");
    assert!(!offline.enabled);
    assert_eq!(offline.active_profile_id, None);
    assert_eq!(offline.active_provider_kind, AiProviderKind::OfflineRule);
    assert_eq!(offline.active_model, OFFLINE_RULE_MODEL_ID);
}

#[test]
fn peq_guard_clamps_extreme_values_truncates_bands_and_blocks_positive_pregain() {
    let mut raw_bands = Vec::new();
    for i in 0..12_u8 {
        raw_bands.push(AiPeqBandProposal {
            index: 99,
            freq_hz: if i == 0 {
                5
            } else if i == 1 {
                30_000
            } else {
                1_000
            },
            q: if i == 0 {
                0.01
            } else if i == 1 {
                45.0
            } else if i == 2 {
                f32::NAN
            } else {
                1.5
            },
            gain_db: if i == 0 {
                25.0
            } else if i == 1 {
                -30.0
            } else if i == 2 {
                f32::INFINITY
            } else {
                6.0
            },
            filter_type: FilterType::Peaking,
            purpose: Some("测试！SPI NOR ADR-002 护盘!".to_owned()),
        });
    }

    let raw = AiPeqSuggestion {
        summary: "超高增益测试！必变砖！".to_owned(),
        rationale: "HID 0x23 绝不乱写 SPI NOR 护盘！".to_owned(),
        bands: raw_bands,
        recommended_pre_gain_db: 9.5,
        source: AiReplySource::RemoteLlm,
        fallback_reason: None,
    };

    let sanitized = AiPeqGuard::sanitize_peq_suggestion(raw, 48_000.0).expect("sanitize peq");
    assert_eq!(sanitized.bands.len(), PEQ_BAND_COUNT);
    assert!(sanitized.recommended_pre_gain_db < 0.0);
    assert!(!sanitized.summary.contains('!'));
    assert!(!sanitized.summary.contains('！'));
    assert!(!sanitized.summary.contains("必变砖"));
    assert!(!sanitized.rationale.contains("SPI NOR"));
    assert!(!sanitized.rationale.contains("HID 0x23"));
    assert!(!sanitized.rationale.contains("护盘"));

    for (idx, band) in sanitized.bands.iter().enumerate() {
        assert_eq!(usize::from(band.index), idx);
        assert!((PEQ_FREQ_MIN_HZ..=PEQ_FREQ_MAX_HZ).contains(&band.freq_hz));
        assert!((AI_PEQ_GAIN_MIN_DB..=AI_PEQ_GAIN_MAX_DB).contains(&band.gain_db));
        assert!((AI_PEQ_Q_MIN..=AI_PEQ_Q_MAX).contains(&band.q));
        assert!(hid::validate_peq_band(&band.to_peq_band()).is_ok());
    }
}

#[test]
fn mascot_guard_removes_exclamations_jargon_and_truncates_long_text() {
    let long_dirty = format!(
        "欢迎回来！正在保护 SPI NOR 和 BT8961B 与 ACM8625S！ADR-002 勘误 E-07 绝不乱写! {}",
        "星月米娅".repeat(40)
    );
    let reply = sanitize_mascot_reply(AiMascotReply {
        text: long_dirty,
        mood: AiMascotMood::Happy,
        suggested_pose: AiMascotPose::Wave,
        source: AiReplySource::RemoteLlm,
        fallback_reason: None,
    });

    assert!(!reply.text.contains('!'));
    assert!(!reply.text.contains('！'));
    assert!(!reply.text.contains("SPI NOR"));
    assert!(!reply.text.contains("BT8961B"));
    assert!(!reply.text.contains("ACM8625S"));
    assert!(reply.text.chars().count() <= MASCOT_REPLY_MAX_CHARS);
}

#[test]
#[allow(clippy::too_many_lines)]
fn all_four_protocol_parsers_and_model_discovery_parsers_work_correctly() {
    // 1. OpenAI Responses API: output_text 与 output[].content[].text 两种提取路径
    let resp_payload = build_openai_responses_payload("gpt-5-mini", "sys", "usr", 256, 0.2, true);
    assert_eq!(resp_payload["instructions"], "sys");
    assert_eq!(resp_payload["input"], "usr");

    let responses_direct = serde_json::json!({
        "model": "gpt-5-mini",
        "output_text": "{\"text\":\"午安，桌面监听一切平稳！\",\"mood\":\"happy\",\"suggestedPose\":\"wave\"}"
    });
    let (r1_text, r1_model) =
        parse_openai_responses_content(&responses_direct).expect("parse output_text");
    assert_eq!(r1_model.as_deref(), Some("gpt-5-mini"));
    assert!(parse_mascot_json(&r1_text, AiReplySource::RemoteLlm).is_ok());

    let responses_nested = serde_json::json!({
        "model": "gpt-5-mini-2026",
        "output": [{
            "type": "message",
            "content": [{
                "type": "output_text",
                "text": "{\"text\":\"曲线预览已就绪\",\"mood\":\"focused\",\"suggestedPose\":\"listen\"}"
            }]
        }]
    });
    let (r2_text, r2_model) =
        parse_openai_responses_content(&responses_nested).expect("parse nested output");
    assert_eq!(r2_model.as_deref(), Some("gpt-5-mini-2026"));
    let mascot = parse_mascot_json(&r2_text, AiReplySource::RemoteLlm).expect("parse mascot");
    assert_eq!(mascot.mood, AiMascotMood::Focused);

    // 2. OpenAI Chat Completions
    let openai_body = serde_json::json!({
        "model": "gpt-4.1-mini",
        "choices": [{
            "message": {
                "role": "assistant",
                "content": "```json\n{\"text\":\"午安，桌面监听一切平稳！\",\"mood\":\"playful\",\"suggestedPose\":\"sparkle\"}\n```"
            }
        }]
    });
    let (content, model) = parse_openai_chat_content(&openai_body).expect("parse openai chat");
    assert_eq!(model.as_deref(), Some("gpt-4.1-mini"));
    assert!(parse_mascot_json(&content, AiReplySource::RemoteLlm).is_ok());

    // 3. Anthropic Messages
    let anthropic_body = serde_json::json!({
        "model": "claude-sonnet-4-5",
        "content": [{
            "type": "text",
            "text": "Suggestion: {\"summary\":\"Warm vocal\",\"rationale\":\"Lifted mids\",\"recommendedPreGainDb\":3.0,\"bands\":[{\"freqHz\":200,\"q\":1.2,\"gainDb\":-3.0,\"filterType\":\"Peaking\"},{\"freqHz\":2500,\"q\":1.4,\"gainDb\":2.5,\"filterType\":\"PK\"}]}"
        }]
    });
    let (a_content, a_model) =
        parse_anthropic_messages_content(&anthropic_body).expect("parse anthropic");
    assert_eq!(a_model.as_deref(), Some("claude-sonnet-4-5"));
    assert!(extract_json_object(&a_content).is_ok());
    let peq = parse_peq_json(&a_content, AiReplySource::RemoteLlm).expect("parse peq");
    assert!(peq.recommended_pre_gain_db <= 0.0);

    // 4. Google Gemini generateContent + payload builder + thinking part skip
    let gemini_req = build_google_gemini_payload("sys prompt", "user prompt", 512, 0.3);
    assert_eq!(
        gemini_req["systemInstruction"]["parts"][0]["text"],
        "sys prompt"
    );
    assert_eq!(gemini_req["contents"][0]["parts"][0]["text"], "user prompt");
    assert_eq!(
        gemini_req["generationConfig"]["responseMimeType"],
        "application/json"
    );

    let gemini_resp = serde_json::json!({
        "modelVersion": "models/gemini-2.5-flash",
        "candidates": [{
            "content": {
                "parts": [
                    { "thought": true, "text": "internal reasoning" },
                    { "text": "{\"text\":\"晚风轻柔，听感很舒服。\",\"mood\":\"calm\",\"suggestedPose\":\"note\"}" }
                ]
            }
        }]
    });
    let (g_text, g_model) = parse_google_gemini_content(&gemini_resp).expect("parse gemini");
    assert_eq!(g_model.as_deref(), Some("gemini-2.5-flash"));
    let g_mascot = parse_mascot_json(&g_text, AiReplySource::RemoteLlm).expect("parse g mascot");
    assert_eq!(g_mascot.suggested_pose, AiMascotPose::Note);

    // 5. 模型发现解析：OpenAI / Anthropic / Google Gemini（严格过滤 generateContent 并剥离 models/ 前缀）
    let openai_models = parse_openai_models_list(&serde_json::json!({
        "data": [
            { "id": "gpt-5-mini", "owned_by": "openai" },
            { "id": "gpt-4.1-mini", "owned_by": "openai" },
            { "id": "gpt-5-mini", "owned_by": "openai" }
        ]
    }))
    .expect("parse openai models");
    assert_eq!(openai_models.len(), 2);
    assert_eq!(openai_models[0].id, "gpt-4.1-mini");

    let anthropic_models = parse_anthropic_models_list(&serde_json::json!({
        "data": [
            { "id": "claude-sonnet-4-5", "display_name": "Claude Sonnet 4.5" }
        ]
    }))
    .expect("parse anthropic models");
    assert_eq!(anthropic_models.len(), 1);
    assert_eq!(
        anthropic_models[0].display_name.as_deref(),
        Some("Claude Sonnet 4.5")
    );

    let gemini_models = parse_google_gemini_models_list(&serde_json::json!({
        "models": [
            {
                "name": "models/gemini-2.5-flash",
                "displayName": "Gemini 2.5 Flash",
                "supportedGenerationMethods": ["generateContent", "countTokens"]
            },
            {
                "name": "models/text-embedding-004",
                "displayName": "Text Embedding",
                "supportedGenerationMethods": ["embedContent"]
            }
        ]
    }))
    .expect("parse gemini models");
    assert_eq!(gemini_models.len(), 1);
    assert_eq!(gemini_models[0].id, "gemini-2.5-flash");
    assert_eq!(
        gemini_models[0].display_name.as_deref(),
        Some("Gemini 2.5 Flash")
    );
}

#[test]
fn offline_rule_engine_covers_bilingual_mascot_peq_keywords_and_diagnostics() {
    for locale in ["zh-CN", "en-US"] {
        let ctx = AiAcousticContext {
            connected: true,
            input_source: "Usb".to_owned(),
            master_volume: 10,
            master_volume_max: None,
            muted: false,
            eq_preset: "Monitor".to_owned(),
            firmware_track: "V2Full".to_owned(),
            locale: locale.to_owned(),
            local_hour: 15,
            current_peq_summary: None,
            max_peq_bands: None,
        };
        let first = OfflineRuleProvider::generate_mascot_reply(&AiMascotRequest {
            interaction: AiMascotInteractionKind::Pat,
            user_message: None,
            recent_lines: Vec::new(),
            context: ctx.clone(),
            allow_fallback: true,
        });
        let second = OfflineRuleProvider::generate_mascot_reply(&AiMascotRequest {
            interaction: AiMascotInteractionKind::Pat,
            user_message: None,
            recent_lines: vec![first.text.clone()],
            context: ctx,
            allow_fallback: true,
        });
        assert_ne!(first.text, second.text);
        assert!(!first.text.contains('!'));
        assert!(!first.text.contains('！'));
        assert_eq!(first.source, AiReplySource::LocalRuleFallback);
    }

    let peq_req = AiPeqRequest {
        prompt: "在当前曲线基础上低频收敛一点、200Hz 减一点浑浊感、人声更靠前、高频柔和耐听"
            .to_owned(),
        context: AiAcousticContext {
            connected: true,
            locale: "zh-CN".to_owned(),
            current_peq_summary: Some("240Hz -1.0dB, 3200Hz +1.0dB".to_owned()),
            ..AiAcousticContext::default()
        },
        allow_fallback: true,
    };
    let peq = OfflineRuleProvider::generate_peq_suggestion(&peq_req).expect("offline peq");
    assert_eq!(peq.bands.len(), PEQ_BAND_COUNT);
    assert!(peq.recommended_pre_gain_db <= 0.0);

    // 18 段硬件能力上下文应生成 18 段安全 PEQ 建议且严格满足频段边界与非正 PRE_GAIN。
    let peq_18_req = AiPeqRequest {
        prompt: "桌面有点浑浊，希望人声更靠前、低频更扎实".to_owned(),
        context: AiAcousticContext {
            connected: true,
            locale: "zh-CN".to_owned(),
            max_peq_bands: Some(18),
            ..AiAcousticContext::default()
        },
        allow_fallback: true,
    };
    let peq_18 = OfflineRuleProvider::generate_peq_suggestion(&peq_18_req).expect("18-band peq");
    assert_eq!(peq_18.bands.len(), 18);
    assert!(peq_18.recommended_pre_gain_db <= 0.0);
    for (idx, band) in peq_18.bands.iter().enumerate() {
        assert_eq!(usize::from(band.index), idx);
        assert!(band.freq_hz >= PEQ_FREQ_MIN_HZ && band.freq_hz <= PEQ_FREQ_MAX_HZ);
        assert!(band.q > 0.0);
    }

    let diag = OfflineRuleProvider::generate_diagnostic_advice(&AiDiagnosticRequest {
        symptom: "蓝牙偶尔卡顿且声音发破".to_owned(),
        context: AiAcousticContext {
            connected: true,
            muted: true,
            master_volume: 0,
            master_volume_max: Some(100),
            ..AiAcousticContext::default()
        },
        allow_fallback: true,
    });
    assert_ne!(diag.steps.len(), 0);
    assert!(
        diag.steps
            .iter()
            .any(|s| s.contains("38") && s.contains("62"))
    );
}

#[test]
fn acoustic_context_normalizes_legacy_16_and_fine_100_volume_ratios() {
    let legacy_ctx = AiAcousticContext {
        master_volume: 8,
        master_volume_max: Some(16),
        ..AiAcousticContext::default()
    };
    assert_eq!(legacy_ctx.resolved_master_volume_max(), 16);
    assert_eq!(legacy_ctx.master_volume_percent(), 50);
    assert!((legacy_ctx.master_volume_ratio() - 0.5).abs() < 1e-4);

    let fine_ctx = AiAcousticContext {
        master_volume: 75,
        master_volume_max: Some(100),
        ..AiAcousticContext::default()
    };
    assert_eq!(fine_ctx.resolved_master_volume_max(), 100);
    assert_eq!(fine_ctx.master_volume_percent(), 75);
    assert!((fine_ctx.master_volume_ratio() - 0.75).abs() < 1e-4);

    let inferred_fine_ctx = AiAcousticContext {
        master_volume: 40,
        master_volume_max: None,
        ..AiAcousticContext::default()
    };
    assert_eq!(inferred_fine_ctx.resolved_master_volume_max(), 100);
    assert_eq!(inferred_fine_ctx.master_volume_percent(), 40);
}

struct FailingMockProvider;

impl AiProvider for FailingMockProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::OpenAiChatCompletions
    }

    fn mascot_interact<'a>(
        &'a self,
        _req: &'a AiMascotRequest,
    ) -> BoxFuture<'a, Result<AiMascotReply, AiError>> {
        Box::pin(async { Err(AiError::Timeout { timeout_ms: 5_000 }) })
    }

    fn suggest_peq<'a>(
        &'a self,
        _req: &'a AiPeqRequest,
    ) -> BoxFuture<'a, Result<AiPeqSuggestion, AiError>> {
        Box::pin(async { Err(AiError::Timeout { timeout_ms: 5_000 }) })
    }

    fn diagnose_issue<'a>(
        &'a self,
        _req: &'a AiDiagnosticRequest,
    ) -> BoxFuture<'a, Result<AiDiagnosticAdvice, AiError>> {
        Box::pin(async { Err(AiError::Timeout { timeout_ms: 5_000 }) })
    }

    fn test_connection(&self) -> BoxFuture<'_, Result<AiConnectionTestResult, AiError>> {
        Box::pin(async { Err(AiError::Timeout { timeout_ms: 5_000 }) })
    }

    fn list_models(&self) -> BoxFuture<'_, Result<AiModelDiscoveryResult, AiError>> {
        Box::pin(async {
            Ok(AiModelDiscoveryResult {
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: "http://127.0.0.1:11434/v1".to_owned(),
                models: vec![AiDiscoveredModel {
                    id: "qwen2.5:7b".to_owned(),
                    display_name: None,
                    owned_by: Some("local".to_owned()),
                }],
            })
        })
    }
}

#[tokio::test]
async fn orchestrator_respects_fallback_flag_and_never_swallows_errors_silently() {
    let profile = AiModelProfile {
        id: "ollama-local".to_owned(),
        name: "Ollama".to_owned(),
        provider_kind: AiProviderKind::OpenAiChatCompletions,
        base_url: "http://127.0.0.1:11434/v1".to_owned(),
        model: "qwen2.5:7b".to_owned(),
        available_models: vec!["qwen2.5:7b".to_owned()],
        api_key: AiSecretKey::default(),
        timeout_ms: DEFAULT_AI_TIMEOUT_MS,
        last_test_ok: None,
        last_latency_ms: None,
    };
    let cfg = AiConfig {
        enabled: true,
        active_profile_id: Some("ollama-local".to_owned()),
        profiles: vec![profile],
        ..AiConfig::default()
    };
    let orchestrator = AiOrchestrator::with_custom_provider(cfg, Arc::new(FailingMockProvider));

    let strict_err = orchestrator
        .suggest_peq(&AiPeqRequest {
            prompt: "人声更靠前".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: false,
        })
        .await;
    assert!(matches!(
        strict_err,
        Err(AiError::Timeout { timeout_ms: 5_000 })
    ));

    let fallback_ok = orchestrator
        .suggest_peq(&AiPeqRequest {
            prompt: "人声更靠前".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: true,
        })
        .await
        .expect("explicit fallback");
    assert_eq!(fallback_ok.source, AiReplySource::LocalRuleFallback);
    assert!(
        fallback_ok
            .fallback_reason
            .as_deref()
            .is_some_and(|r| r.contains("5000"))
    );

    assert!(matches!(
        orchestrator.test_connection().await,
        Err(AiError::Timeout { .. })
    ));
}

#[cfg(feature = "client")]
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn local_mock_http_all_four_protocols_and_model_discovery_end_to_end() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_one_shot_json_server(
        response_json: String,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.expect("accept");
            let mut raw = Vec::new();
            let mut buf = [0_u8; 4096];
            loop {
                let n = socket.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                if let Some(header_end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    let body_start = header_end + 4;
                    let headers_text = String::from_utf8_lossy(&raw[..header_end]);
                    let content_length = headers_text
                        .lines()
                        .find_map(|line| {
                            let (k, v) = line.split_once(':')?;
                            if k.trim().eq_ignore_ascii_case("content-length") {
                                v.trim().parse::<usize>().ok()
                            } else {
                                None
                            }
                        })
                        .unwrap_or(0);
                    if raw.len() >= body_start + content_length {
                        break;
                    }
                }
            }
            let req_text = String::from_utf8_lossy(&raw).to_string();
            let http = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response_json.len(),
                response_json
            );
            let _ = socket.write_all(http.as_bytes()).await;
            let _ = socket.shutdown().await;
            req_text
        });
        (format!("http://{addr}"), handle)
    }

    // 1. OpenAI Responses API (`POST /v1/responses` + `GET /v1/models`)
    let resp_api_json = serde_json::json!({
        "model": "gpt-5-mini-mock",
        "output_text": "{\"summary\":\"清透人声！\",\"rationale\":\"轻推中高频！\",\"recommendedPreGainDb\":2.0,\"bands\":[{\"freqHz\":220,\"q\":1.4,\"gainDb\":-2.0,\"filterType\":\"Peaking\"},{\"freqHz\":3000,\"q\":1.5,\"gainDb\":2.0,\"filterType\":\"Peaking\"}]}"
    })
    .to_string();
    let (resp_base, resp_handle) = spawn_one_shot_json_server(resp_api_json).await;
    let orch = AiOrchestrator::default();
    orch.upsert_profile(UpsertAiProfileRequest {
        id: Some("p-responses".to_owned()),
        name: "OpenAI Responses".to_owned(),
        provider_kind: AiProviderKind::OpenAiResponses,
        base_url: format!("{resp_base}/v1"),
        model: "gpt-5-mini-mock".to_owned(),
        available_models: vec!["gpt-5-mini-mock".to_owned()],
        timeout_ms: DEFAULT_AI_TIMEOUT_MS,
        api_key: Some("sk-resp-key-1234".to_owned()),
        clear_api_key: false,
        set_active: true,
    })
    .expect("upsert responses");
    let peq_resp = orch
        .suggest_peq(&AiPeqRequest {
            prompt: "清透人声".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: false,
        })
        .await
        .expect("responses peq");
    assert_eq!(peq_resp.source, AiReplySource::RemoteLlm);
    assert!(peq_resp.recommended_pre_gain_db <= 0.0);
    let captured_resp = resp_handle.await.expect("join responses");
    assert!(captured_resp.contains("POST /v1/responses "));
    assert!(captured_resp.contains("\"instructions\""));
    assert!(captured_resp.contains("\"input\""));
    assert!(
        captured_resp
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-resp-key-1234")
    );

    // 2. OpenAI Chat Completions (`POST /v1/chat/completions`)
    let chat_resp_json = serde_json::json!({
        "model": "mock-qwen-7b",
        "choices": [{
            "message": {
                "content": "{\"summary\":\"柔和耐听！\",\"rationale\":\"适度收紧高频齿音！\",\"recommendedPreGainDb\":4.0,\"bands\":[{\"freqHz\":80,\"q\":0.8,\"gainDb\":2.5,\"filterType\":\"LowShelf\"},{\"freqHz\":6500,\"q\":2.5,\"gainDb\":-2.5,\"filterType\":\"Peaking\"}]}"
            }
        }]
    })
    .to_string();
    let (chat_base, chat_handle) = spawn_one_shot_json_server(chat_resp_json).await;
    orch.upsert_profile(UpsertAiProfileRequest {
        id: Some("p-chat".to_owned()),
        name: "OpenAI Chat".to_owned(),
        provider_kind: AiProviderKind::OpenAiChatCompletions,
        base_url: format!("{chat_base}/v1"),
        model: "mock-qwen-7b".to_owned(),
        available_models: vec!["mock-qwen-7b".to_owned()],
        timeout_ms: DEFAULT_AI_TIMEOUT_MS,
        api_key: Some("sk-chat-key-5678".to_owned()),
        clear_api_key: false,
        set_active: true,
    })
    .expect("upsert chat");
    let peq_chat = orch
        .suggest_peq(&AiPeqRequest {
            prompt: "柔和耐听".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: false,
        })
        .await
        .expect("chat peq");
    assert_eq!(peq_chat.source, AiReplySource::RemoteLlm);
    let captured_chat = chat_handle.await.expect("join chat");
    assert!(captured_chat.contains("POST /v1/chat/completions "));
    assert!(
        captured_chat
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-chat-key-5678")
    );

    // 3. Anthropic Messages (`POST /v1/messages` + `GET /v1/models`)
    let anthropic_resp = serde_json::json!({
        "model": "claude-mock-sonnet",
        "content": [{
            "type": "text",
            "text": "{\"text\":\"晚安！正在守护桌面声音！\",\"mood\":\"sleepy\",\"suggestedPose\":\"sleep\"}"
        }]
    })
    .to_string();
    let (anthropic_base, anthropic_handle) = spawn_one_shot_json_server(anthropic_resp).await;
    orch.upsert_profile(UpsertAiProfileRequest {
        id: Some("p-claude".to_owned()),
        name: "Anthropic".to_owned(),
        provider_kind: AiProviderKind::AnthropicMessages,
        base_url: anthropic_base,
        model: "claude-mock-sonnet".to_owned(),
        available_models: vec!["claude-mock-sonnet".to_owned()],
        timeout_ms: DEFAULT_AI_TIMEOUT_MS,
        api_key: Some("sk-ant-mock-9999".to_owned()),
        clear_api_key: false,
        set_active: true,
    })
    .expect("upsert claude");
    let mascot = orch
        .mascot_interact(&AiMascotRequest {
            interaction: AiMascotInteractionKind::Greeting,
            user_message: None,
            recent_lines: Vec::new(),
            context: AiAcousticContext {
                local_hour: 23,
                ..AiAcousticContext::default()
            },
            allow_fallback: false,
        })
        .await
        .expect("anthropic mascot");
    assert_eq!(mascot.source, AiReplySource::RemoteLlm);
    assert_eq!(mascot.mood, AiMascotMood::Sleepy);
    assert!(!mascot.text.contains('！'));
    let captured_ant = anthropic_handle.await.expect("join anthropic");
    assert!(captured_ant.contains("POST /v1/messages "));
    assert!(
        captured_ant
            .to_ascii_lowercase()
            .contains("x-api-key: sk-ant-mock-9999")
    );
    assert!(
        captured_ant
            .to_ascii_lowercase()
            .contains("anthropic-version: 2023-06-01")
    );

    // 4. Google Gemini (`POST /v1beta/models/gemini-2.5-flash:generateContent` + Header 鉴权绝无 ?key= + 草稿测试不覆盖主配置)
    let gemini_resp = serde_json::json!({
        "modelVersion": "gemini-2.5-flash",
        "candidates": [{
            "content": {
                "parts": [{ "text": "{\"ok\":true}" }]
            }
        }]
    })
    .to_string();
    let (gemini_base, gemini_handle) = spawn_one_shot_json_server(gemini_resp).await;
    let active_before = orch.status().active_profile_id;
    let (draft_test, status_opt) = orch
        .test_connection_with(Some(&TestAiConnectionRequest {
            profile_id: None,
            draft: Some(AiProfileDraft {
                provider_kind: AiProviderKind::GoogleGemini,
                base_url: format!("{gemini_base}/v1beta"),
                model: "gemini-2.5-flash".to_owned(),
                timeout_ms: DEFAULT_AI_TIMEOUT_MS,
                api_key: Some("AIzaSy-gemini-header-only".to_owned()),
                inherit_key_from_profile_id: None,
            }),
        }))
        .await
        .expect("gemini draft test");
    assert!(draft_test.ok);
    assert_eq!(draft_test.model_echo.as_deref(), Some("gemini-2.5-flash"));
    assert!(status_opt.is_none());
    // 确认草稿测试绝不覆写当前主配置
    assert_eq!(orch.status().active_profile_id, active_before);

    let captured_gemini = gemini_handle.await.expect("join gemini");
    let first_line = captured_gemini.lines().next().unwrap_or_default();
    assert!(
        first_line.contains("POST /v1beta/models/gemini-2.5-flash:generateContent HTTP/"),
        "unexpected request line: {first_line}"
    );
    assert!(
        !first_line.contains("key="),
        "Google Gemini API Key 绝不能拼入 URL query string: {first_line}"
    );
    assert!(
        captured_gemini
            .to_ascii_lowercase()
            .contains("x-goog-api-key: aizasy-gemini-header-only")
    );
    assert!(captured_gemini.contains("\"responseMimeType\":\"application/json\""));

    // 5. Google Gemini 远端模型发现 (`GET /v1beta/models`)
    let gemini_models_json = serde_json::json!({
        "models": [
            {
                "name": "models/gemini-2.5-pro",
                "displayName": "Gemini 2.5 Pro",
                "supportedGenerationMethods": ["generateContent"]
            },
            {
                "name": "models/embedding-001",
                "displayName": "Embedding",
                "supportedGenerationMethods": ["embedContent"]
            }
        ]
    })
    .to_string();
    let (gm_base, gm_handle) = spawn_one_shot_json_server(gemini_models_json).await;
    let discovered = orch
        .fetch_provider_models(&FetchAiModelsRequest {
            profile_id: None,
            provider_kind: Some(AiProviderKind::GoogleGemini),
            base_url: Some(format!("{gm_base}/v1beta")),
            timeout_ms: Some(DEFAULT_AI_TIMEOUT_MS),
            api_key: Some("AIzaSy-discovery-key".to_owned()),
        })
        .await
        .expect("discover gemini models");
    assert_eq!(discovered.models.len(), 1);
    assert_eq!(discovered.models[0].id, "gemini-2.5-pro");
    let captured_gm = gm_handle.await.expect("join gm");
    let gm_line = captured_gm.lines().next().unwrap_or_default();
    assert!(gm_line.contains("GET /v1beta/models HTTP/"));
    assert!(!gm_line.contains("key="));
    assert!(
        captured_gm
            .to_ascii_lowercase()
            .contains("x-goog-api-key: aizasy-discovery-key")
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn secret_key_zeroize_and_https_transport_enforcement() {
    use mm3a_ai::{is_loopback_base_url, validate_remote_transport_security};
    use zeroize::{Zeroize, ZeroizeOnDrop};

    fn assert_zeroize_on_drop<T: Zeroize + ZeroizeOnDrop>() {}
    assert_zeroize_on_drop::<AiSecretKey>();

    let mut key = AiSecretKey::new("  sk-zeroize-canary-123456  ");
    assert_eq!(key.expose(), "sk-zeroize-canary-123456");
    key.zeroize();
    assert!(key.is_empty());
    assert_eq!(key.expose(), "");

    // 1. 本地回环判定（严格防 userinfo @ 绕过与前缀域名绕过）
    assert!(is_loopback_base_url("http://localhost:11434/v1"));
    assert!(is_loopback_base_url("http://127.0.0.1:1234/v1"));
    assert!(is_loopback_base_url("http://[::1]:8080/v1"));
    assert!(is_loopback_base_url("http://[::1]/v1"));
    assert!(!is_loopback_base_url("http://api.example.com/v1"));
    assert!(!is_loopback_base_url("http://192.168.1.50:11434/v1"));
    assert!(!is_loopback_base_url("http://localhost@evil.com/v1"));
    assert!(!is_loopback_base_url("http://localhost.evil.com/v1"));

    // 2. 允许 http://（含局域网与自定义中转）及 https://，但仍严格拦截非法协议、userinfo 与查询参数密钥泄漏
    for allowed in [
        "https://api.openai.com/v1",
        "http://127.0.0.1:11434/v1",
        "http://localhost:11434/v1",
        "http://[::1]:11434/v1",
        "http://192.168.255.155:11434/v1",
        "http://10.0.0.2:8080/v1",
        "http://172.16.1.1:8000/v1",
        "http://server.local:11434/v1",
        "http://relay.example.com:8080/v1",
    ] {
        assert!(
            validate_remote_transport_security(allowed, true).is_ok(),
            "http/https AI endpoint must be allowed: {allowed}"
        );
        assert!(
            validate_remote_transport_security(allowed, false).is_ok(),
            "http/https AI endpoint without key must be allowed: {allowed}"
        );
    }

    for unsafe_url in [
        "ftp://relay.example.com/v1",
        "file:///etc/passwd",
        "http://localhost@evil.com/v1",
        "https://user:pass@api.openai.com/v1",
        "http://192.168.1.50:8080/v1?key=sk-leak",
        "https://api.example.com/v1?api_key=sk-leak",
    ] {
        let err = validate_remote_transport_security(unsafe_url, true)
            .expect_err("unsafe scheme, userinfo, or query-string api key must fail");
        assert!(
            matches!(
                err,
                AiError::InvalidConfig {
                    field: "base_url",
                    ..
                }
            ),
            "unexpected error for {unsafe_url}: {err:?}"
        );
    }

    // 3. 通过 Orchestrator 保存带 userinfo 的配置必被拦截，而合法 http://（含局域网）配置可直接保存
    let orch = AiOrchestrator::default();
    for bad_userinfo in [
        "https://user:pass@api.openai.com/v1",
        "http://localhost@evil.com/v1",
        "http://user@127.0.0.1:11434/v1",
    ] {
        let userinfo_err = orch
            .upsert_profile(UpsertAiProfileRequest {
                id: None,
                name: "Userinfo BaseUrl".to_owned(),
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: bad_userinfo.to_owned(),
                model: "gpt-4o-mini".to_owned(),
                available_models: vec!["gpt-4o-mini".to_owned()],
                timeout_ms: DEFAULT_AI_TIMEOUT_MS,
                api_key: None,
                clear_api_key: false,
                set_active: false,
            })
            .expect_err("saving base_url with embedded userinfo must fail");
        assert!(
            matches!(
                userinfo_err,
                AiError::InvalidConfig {
                    field: "base_url",
                    ..
                }
            ),
            "unexpected error for {bad_userinfo}: {userinfo_err:?}"
        );
    }

    let lan_status = orch
        .upsert_profile(UpsertAiProfileRequest {
            id: None,
            name: "LAN HTTP Gateway".to_owned(),
            provider_kind: AiProviderKind::OpenAiChatCompletions,
            base_url: "http://192.168.255.155:8080/v1".to_owned(),
            model: "qwen2.5:14b".to_owned(),
            available_models: vec!["qwen2.5:14b".to_owned()],
            timeout_ms: DEFAULT_AI_TIMEOUT_MS,
            api_key: Some("sk-lan-gateway-test-1234".to_owned()),
            clear_api_key: false,
            set_active: true,
        })
        .expect("saving http LAN gateway profile with api key must succeed");
    assert_eq!(lan_status.profiles.len(), 1);
    assert_eq!(
        lan_status.profiles[0].base_url,
        "http://192.168.255.155:8080/v1"
    );
    assert!(lan_status.profiles[0].has_api_key);

    let custom_http_status = orch
        .upsert_profile(UpsertAiProfileRequest {
            id: None,
            name: "Custom HTTP Relay".to_owned(),
            provider_kind: AiProviderKind::OpenAiChatCompletions,
            base_url: "http://relay.example.com:8080/v1".to_owned(),
            model: "gpt-4o-mini".to_owned(),
            available_models: vec!["gpt-4o-mini".to_owned()],
            timeout_ms: DEFAULT_AI_TIMEOUT_MS,
            api_key: Some("sk-custom-http-relay-5678".to_owned()),
            clear_api_key: false,
            set_active: false,
        })
        .expect("saving custom http relay profile with api key must succeed");
    assert_eq!(custom_http_status.profiles.len(), 2);
}

#[cfg(feature = "client")]
#[tokio::test]
async fn remote_http_client_blocks_redirects_to_prevent_auth_header_leak() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let trap_listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind trap server");
    let trap_addr = trap_listener.local_addr().expect("trap local addr");
    let trap_hits = Arc::new(AtomicUsize::new(0));
    let trap_hits_bg = Arc::clone(&trap_hits);

    let trap_task = tokio::spawn(async move {
        if let Ok((mut sock, _)) = trap_listener.accept().await {
            trap_hits_bg.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0_u8; 1024];
            let _ = sock.read(&mut buf).await;
            let _ = sock
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                .await;
        }
    });

    let redirect_listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind redirect server");
    let redirect_addr = redirect_listener.local_addr().expect("redirect local addr");
    let location = format!("http://{trap_addr}/v1/chat/completions");

    let redirect_task = tokio::spawn(async move {
        if let Ok((mut sock, _)) = redirect_listener.accept().await {
            let mut buf = [0_u8; 2048];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    let orch = AiOrchestrator::default();
    let err = orch
        .test_connection_with(Some(&TestAiConnectionRequest {
            profile_id: None,
            draft: Some(AiProfileDraft {
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: format!("http://{redirect_addr}/v1"),
                model: "gpt-4o-mini".to_owned(),
                timeout_ms: DEFAULT_AI_TIMEOUT_MS,
                api_key: Some("sk-redirect-leak-guard-9999".to_owned()),
                inherit_key_from_profile_id: None,
            }),
        }))
        .await
        .expect_err("302 redirect must not be followed");

    assert!(
        matches!(err, AiError::HttpStatus { status: 302, .. }),
        "expected HTTP 302 status error, got {err:?}"
    );
    let _ = redirect_task.await;
    trap_task.abort();
    assert_eq!(
        trap_hits.load(Ordering::SeqCst),
        0,
        "redirect target must receive 0 requests so Authorization header is never leaked"
    );
}

#[test]
fn reasoning_budget_exhaustion_produces_actionable_chinese_diagnostic_across_all_four_protocols() {
    // 1. OpenAI Chat Completions: finish_reason="length" + content="" + reasoning_content="..."
    let openai_chat_exhausted = serde_json::json!({
        "model": "hy4.1-flash-free",
        "choices": [{
            "finish_reason": "length",
            "message": {
                "role": "assistant",
                "content": "",
                "reasoning_content": "先分析用户对 200Hz 清晰度的声学需求..."
            }
        }]
    });
    let err = parse_openai_chat_content(&openai_chat_exhausted)
        .expect_err("thinking budget exhaustion must fail with clear diagnostic");
    let msg = err.to_string();
    assert!(
        msg.contains("模型思考过程耗尽输出预算"),
        "expected reasoning exhaustion diagnostic, got: {msg}"
    );
    assert!(
        !msg.contains("返回空内容"),
        "must not report generic empty-content error: {msg}"
    );

    // 2. OpenAI Responses API: status="incomplete" + max_output_tokens + reasoning item
    let openai_responses_exhausted = serde_json::json!({
        "model": "o3-mini",
        "status": "incomplete",
        "incomplete_details": { "reason": "max_output_tokens" },
        "output": [
            { "type": "reasoning", "summary": [] }
        ]
    });
    let err = parse_openai_responses_content(&openai_responses_exhausted)
        .expect_err("responses reasoning exhaustion must fail cleanly");
    assert!(
        err.to_string().contains("模型思考过程耗尽输出预算"),
        "unexpected responses error: {err}"
    );

    // 3. Anthropic Messages: stop_reason="max_tokens" + thinking block only
    let anthropic_exhausted = serde_json::json!({
        "model": "claude-sonnet-4-5",
        "stop_reason": "max_tokens",
        "content": [
            { "type": "thinking", "thinking": "Evaluating PEQ bands..." }
        ]
    });
    let err = parse_anthropic_messages_content(&anthropic_exhausted)
        .expect_err("anthropic thinking exhaustion must fail cleanly");
    assert!(
        err.to_string().contains("模型思考过程耗尽输出预算"),
        "unexpected anthropic error: {err}"
    );

    // 4. Google Gemini: finishReason="MAX_TOKENS" + thought part only
    let gemini_exhausted = serde_json::json!({
        "modelVersion": "models/gemini-2.5-flash",
        "candidates": [{
            "finishReason": "MAX_TOKENS",
            "content": {
                "parts": [
                    { "thought": true, "text": "Analyzing room modes..." }
                ]
            }
        }],
        "usageMetadata": { "thoughtsTokenCount": 256 }
    });
    let err = parse_google_gemini_content(&gemini_exhausted)
        .expect_err("gemini thinking exhaustion must fail cleanly");
    assert!(
        err.to_string().contains("模型思考过程耗尽输出预算"),
        "unexpected gemini error: {err}"
    );
}

#[cfg(feature = "client")]
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn reasoning_model_test_connection_succeeds_and_suggest_peq_reports_budget_exhaustion() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_multi_shot_json_server(
        responses: Vec<String>,
    ) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind multi-shot mock server");
        let addr = listener.local_addr().expect("mock local addr");
        let handle = tokio::spawn(async move {
            let mut captured = Vec::with_capacity(responses.len());
            for body in responses {
                let (mut socket, _) = listener.accept().await.expect("accept mock request");
                let mut raw = Vec::new();
                let mut chunk = [0_u8; 4096];
                let mut expected_total: Option<usize> = None;
                loop {
                    let n = socket.read(&mut chunk).await.expect("read mock request");
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&chunk[..n]);
                    if expected_total.is_none()
                        && let Some(header_end) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                    {
                        let header_str = String::from_utf8_lossy(&raw[..header_end]);
                        let content_len = header_str
                            .lines()
                            .find_map(|line| {
                                let (k, v) = line.split_once(':')?;
                                k.eq_ignore_ascii_case("content-length")
                                    .then(|| v.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                            .unwrap_or(0);
                        expected_total = Some(header_end + 4 + content_len);
                    }
                    if expected_total.is_some_and(|total| raw.len() >= total) {
                        break;
                    }
                }
                captured.push(String::from_utf8_lossy(&raw).into_owned());
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                socket
                    .write_all(resp.as_bytes())
                    .await
                    .expect("write mock response");
            }
            captured
        });
        (format!("http://{addr}"), handle)
    }

    let exhausted_body = serde_json::json!({
        "model": "hy4.1-flash-free",
        "choices": [{
            "finish_reason": "length",
            "message": {
                "role": "assistant",
                "content": "",
                "reasoning_content": "Thinking about how to answer ping concisely..."
            }
        }]
    })
    .to_string();

    // 1. 首次 256 token 耗尽于思考过程，自动以 1024 重试并连通成功
    let ok_retry_body = serde_json::json!({
        "model": "hy4.1-flash-free",
        "choices": [{
            "finish_reason": "stop",
            "message": {
                "role": "assistant",
                "content": "{\"ok\":true}",
                "reasoning_content": "Done thinking."
            }
        }]
    })
    .to_string();
    let (base1, handle1) =
        spawn_multi_shot_json_server(vec![exhausted_body.clone(), ok_retry_body]).await;
    let orch = AiOrchestrator::default();
    let (conn1, _) = orch
        .test_connection_with(Some(&TestAiConnectionRequest {
            profile_id: None,
            draft: Some(AiProfileDraft {
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: format!("{base1}/v1"),
                model: "hy4.1-flash-free".to_owned(),
                timeout_ms: DEFAULT_AI_TIMEOUT_MS,
                api_key: Some("sk-thinking-test-1111".to_owned()),
                inherit_key_from_profile_id: None,
            }),
        }))
        .await
        .expect("thinking model connection test must succeed after 1024 retry");
    assert!(conn1.ok);
    assert_eq!(conn1.model_echo.as_deref(), Some("hy4.1-flash-free"));
    let reqs1 = handle1.await.expect("join server 1");
    assert_eq!(reqs1.len(), 2);
    assert!(
        reqs1[0].contains("\"max_tokens\":256"),
        "first probe must use max_tokens=256: {}",
        reqs1[0]
    );
    assert!(
        reqs1[1].contains("\"max_tokens\":1024"),
        "retry probe must use max_tokens=1024: {}",
        reqs1[1]
    );

    // 2. 即使 1024 重试仍耗尽于思考过程，HTTP 200 有效推理响应仍应视为连通通过并回显模型名
    let (base2, handle2) =
        spawn_multi_shot_json_server(vec![exhausted_body.clone(), exhausted_body.clone()]).await;
    let (conn2, _) = orch
        .test_connection_with(Some(&TestAiConnectionRequest {
            profile_id: None,
            draft: Some(AiProfileDraft {
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: format!("{base2}/v1"),
                model: "hy4.1-flash-free".to_owned(),
                timeout_ms: DEFAULT_AI_TIMEOUT_MS,
                api_key: Some("sk-thinking-test-2222".to_owned()),
                inherit_key_from_profile_id: None,
            }),
        }))
        .await
        .expect("heavy thinking model returning HTTP 200 reasoning must pass connection test");
    assert!(conn2.ok);
    assert_eq!(conn2.model_echo.as_deref(), Some("hy4.1-flash-free"));
    assert!(conn2.message.contains("思考型模型"));
    let _ = handle2.await.expect("join server 2");

    // 3. suggest_peq（禁用本地回退）应发送 max_tokens=4096 并在思考耗尽时精准返回清晰错误
    let (base3, handle3) = spawn_multi_shot_json_server(vec![exhausted_body]).await;
    let orch_peq = AiOrchestrator::default();
    orch_peq
        .upsert_profile(UpsertAiProfileRequest {
            id: Some("thinking-chat".to_owned()),
            name: "Thinking Chat".to_owned(),
            provider_kind: AiProviderKind::OpenAiChatCompletions,
            base_url: format!("{base3}/v1"),
            model: "hy4.1-flash-free".to_owned(),
            available_models: vec!["hy4.1-flash-free".to_owned()],
            timeout_ms: DEFAULT_AI_TIMEOUT_MS,
            api_key: Some("sk-thinking-test-3333".to_owned()),
            clear_api_key: false,
            set_active: true,
        })
        .expect("upsert thinking profile");
    let peq_err = orch_peq
        .suggest_peq(&AiPeqRequest {
            prompt: "让低频更紧致，人声稍微靠前".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: false,
        })
        .await
        .expect_err("suggest_peq must surface reasoning exhaustion error");
    assert!(
        matches!(peq_err, AiError::ProtocolDecode { ref message } if message.contains("模型思考过程耗尽输出预算")),
        "expected ProtocolDecode with reasoning budget diagnostic, got {peq_err:?}"
    );
    let reqs3 = handle3.await.expect("join server 3");
    assert!(
        reqs3[0].contains("\"max_tokens\":4096"),
        "suggest_peq must use max_tokens=4096: {}",
        reqs3[0]
    );
}

#[test]
fn w115b_ai_url_guard_gemini_traversal_and_json_quote_regressions() {
    use mm3a_ai::{
        GoogleGeminiProvider, extract_json_object, is_loopback_base_url,
        validate_remote_transport_security,
    };

    // P1-21: 反斜杠绕过、空主机、query/fragment 必须全部拦截。
    assert!(!is_loopback_base_url("http://evil.com\\@127.0.0.1/v1"));
    assert!(!is_loopback_base_url("https://evil.com\\@localhost/v1"));
    for bad_url in [
        "https://",
        "http://",
        "https://api.openai.com/v1?x=1",
        "https://api.openai.com/v1#frag",
        "http://evil.com\\@127.0.0.1/v1",
        "https://api.openai.com:99999/v1",
    ] {
        assert!(
            validate_remote_transport_security(bad_url, false).is_err(),
            "bad base_url must be rejected: {bad_url}"
        );
    }

    // P1-22: Gemini model ID 拒绝路径穿越，保留合法斜杠/冒号模型名。
    for bad_model in [
        "../files",
        "models/../../tunedModels/target",
        "a%2f..",
        "a//b",
    ] {
        let profile = AiModelProfile {
            id: "gem".to_owned(),
            name: "Gem".to_owned(),
            provider_kind: AiProviderKind::GoogleGemini,
            base_url: "https://generativelanguage.googleapis.com/v1beta".to_owned(),
            model: bad_model.to_owned(),
            available_models: Vec::new(),
            api_key: AiSecretKey::new("AIzaTestKey1234567890"),
            timeout_ms: DEFAULT_AI_TIMEOUT_MS,
            last_test_ok: None,
            last_latency_ms: None,
        };
        assert!(
            profile.validate_for_save().is_err()
                || GoogleGeminiProvider::from_profile(&profile).is_err(),
            "traversal model ID must be rejected: {bad_model}"
        );
    }
    for ok_model in ["openai/gpt-4.1-mini", "qwen2.5:7b", "gemini-2.5-flash"] {
        let profile = AiModelProfile {
            id: "ok".to_owned(),
            name: "OK".to_owned(),
            provider_kind: AiProviderKind::OpenAiChatCompletions,
            base_url: "https://api.openai.com/v1".to_owned(),
            model: ok_model.to_owned(),
            available_models: Vec::new(),
            api_key: AiSecretKey::new("sk-test-123456"),
            timeout_ms: DEFAULT_AI_TIMEOUT_MS,
            last_test_ok: None,
            last_latency_ms: None,
        };
        assert!(
            profile.validate_for_save().is_ok(),
            "valid model ID must remain allowed: {ok_model}"
        );
    }

    // P2-10: 前置散文孤立双引号不得破坏 JSON 提取。
    let extracted =
        extract_json_object("For 5\" nearfield monitors:\n{\"ok\":true,\"note\":\"clean\"}")
            .expect("must extract JSON despite unmatched quote in prose");
    assert_eq!(extracted["ok"], true);
    assert_eq!(extracted["note"], "clean");
}

#[tokio::test]
async fn w115b_ai_cross_origin_key_isolation_and_bounded_http_body() {
    use mm3a_ai::{AiProfileDraft, FetchAiModelsRequest};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    // P1-19: 跨源 base_url 覆盖严禁继承已保存 API Key（draft / discovery / upsert）。
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind capture server");
    let addr = listener.local_addr().expect("local addr");
    let server = tokio::spawn(async move {
        let mut captured = Vec::new();
        for _ in 0..2 {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let mut buf = [0_u8; 4096];
            let n = stream.read(&mut buf).await.unwrap_or(0);
            captured.push(String::from_utf8_lossy(&buf[..n]).to_ascii_lowercase());
            let body = r#"{"choices":[{"message":{"content":"{\"text\":\"ok\"}"}}],"data":[]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
        }
        captured
    });

    let orch = AiOrchestrator::default();
    orch.upsert_profile(UpsertAiProfileRequest {
        id: Some("ai-openai".to_owned()),
        name: "OpenAI".to_owned(),
        provider_kind: AiProviderKind::OpenAiChatCompletions,
        base_url: "https://api.openai.com/v1".to_owned(),
        model: "gpt-4.1-mini".to_owned(),
        available_models: vec!["gpt-4.1-mini".to_owned()],
        timeout_ms: DEFAULT_AI_TIMEOUT_MS,
        api_key: Some("sk-super-secret-origin-key".to_owned()),
        clear_api_key: false,
        set_active: true,
    })
    .expect("seed openai profile");

    let _ = orch
        .test_connection_with(Some(&TestAiConnectionRequest {
            profile_id: None,
            draft: Some(AiProfileDraft {
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: format!("http://{addr}/v1"),
                model: "gpt-4.1-mini".to_owned(),
                timeout_ms: DEFAULT_AI_TIMEOUT_MS,
                api_key: None,
                inherit_key_from_profile_id: Some("ai-openai".to_owned()),
            }),
        }))
        .await;
    let _ = orch
        .fetch_provider_models(&FetchAiModelsRequest {
            profile_id: Some("ai-openai".to_owned()),
            provider_kind: Some(AiProviderKind::OpenAiChatCompletions),
            base_url: Some(format!("http://{addr}/v1")),
            timeout_ms: Some(DEFAULT_AI_TIMEOUT_MS),
            api_key: None,
        })
        .await;

    let captured = server.await.expect("join capture server");
    assert_eq!(captured.len(), 2);
    for req_text in captured {
        assert!(
            !req_text.contains("sk-super-secret-origin-key")
                && !req_text.contains("authorization:"),
            "cross-origin request leaked saved API key: {req_text}"
        );
    }

    let updated = orch
        .upsert_profile(UpsertAiProfileRequest {
            id: Some("ai-openai".to_owned()),
            name: "Local Relay".to_owned(),
            provider_kind: AiProviderKind::OpenAiChatCompletions,
            base_url: format!("http://{addr}/v1"),
            model: "gpt-4.1-mini".to_owned(),
            available_models: vec![],
            timeout_ms: DEFAULT_AI_TIMEOUT_MS,
            api_key: None,
            clear_api_key: false,
            set_active: true,
        })
        .expect("update profile to new origin");
    assert!(
        !updated
            .profiles
            .iter()
            .find(|p| p.id == "ai-openai")
            .expect("ai-openai profile")
            .has_api_key,
        "跨源更新后绝不得保留旧源站密钥"
    );
}

#[tokio::test]
async fn w115b_ai_bounded_http_body_and_no_url_leak() {
    use mm3a_ai::AiProfileDraft;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let orch = AiOrchestrator::default();
    // P1-20: 超限 Content-Length 必须快速失败，且截断流报错不得泄露 URL。
    let big_listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind big body server");
    let big_addr = big_listener.local_addr().expect("big local addr");
    let big_task = tokio::spawn(async move {
        let (mut stream, _) = big_listener.accept().await.expect("accept big");
        let mut buf = [0_u8; 1024];
        let _ = stream.read(&mut buf).await;
        let _ = stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 99999999\r\nConnection: close\r\n\r\n{")
            .await;
        let _ = stream.shutdown().await;
    });
    let big_err = orch
        .test_connection_with(Some(&TestAiConnectionRequest {
            profile_id: None,
            draft: Some(AiProfileDraft {
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: format!("http://{big_addr}/secret-path-token"),
                model: "gpt-4.1-mini".to_owned(),
                timeout_ms: 3_000,
                api_key: Some("sk-local".to_owned()),
                inherit_key_from_profile_id: None,
            }),
        }))
        .await
        .expect_err("oversized body must fail");
    let _ = big_task.await;
    assert!(
        matches!(big_err, AiError::ProtocolDecode { ref message } if message.contains("超出上限")),
        "expected oversized ProtocolDecode, got {big_err:?}"
    );
    assert!(
        !big_err.to_string().contains("secret-path-token"),
        "error message must not leak URL: {big_err}"
    );
}

fn assert_redacted_without_leaks(text: &str, secrets: &[&str], label: &str) {
    assert!(text.contains(mm3a_ai::REDACTED_API_KEY), "{label}: {text}");
    for secret in secrets {
        assert!(
            !text.contains(secret),
            "{label} 不得泄漏密钥 `{secret}`：{text}"
        );
    }
}

#[tokio::test]
async fn upstream_error_body_and_fallback_reason_redact_api_keys_and_bearer_tokens() {
    use mm3a_ai::{AiDiagnosticRequest, AiMascotInteractionKind, AiMascotRequest};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let secrets = [
        "custom-relay-secret-99887766",
        "sk-proj-LiveSecretKeyValue1234567890",
        "eyJhbGciOiJIUzI1NiJ9.secretpayload.sig",
        "AIzaSyDemoGeminiSecretKey123456789012345",
    ];

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let err_body = format!(
        r#"{{"error":{{"message":"Incorrect API key provided: {}; custom={}; Authorization: Bearer {}; x-goog-api-key: {}"}}}}"#,
        secrets[1], secrets[0], secrets[2], secrets[3]
    );
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let body = err_body.clone();
            tokio::spawn(async move {
                let mut buf = [0_u8; 4096];
                let _ = stream.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
                let _ = stream.shutdown().await;
            });
        }
    });

    let orch = AiOrchestrator::default();
    orch.upsert_profile(UpsertAiProfileRequest {
        id: Some("ai-redact-test".to_owned()),
        name: "Redact Test".to_owned(),
        provider_kind: AiProviderKind::OpenAiChatCompletions,
        base_url: format!("http://{addr}/v1"),
        model: "gpt-4.1-mini".to_owned(),
        available_models: vec!["gpt-4.1-mini".to_owned()],
        api_key: Some(secrets[0].to_owned()),
        clear_api_key: false,
        timeout_ms: 5_000,
        set_active: true,
    })
    .expect("upsert profile");

    let err = orch
        .suggest_peq(&AiPeqRequest {
            prompt: "柔和一点".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: false,
        })
        .await
        .expect_err("HTTP 401 必须返回错误");
    assert_redacted_without_leaks(&err.to_string(), &secrets, "AiError");

    let peq_fb = orch
        .suggest_peq(&AiPeqRequest {
            prompt: "柔和一点".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: true,
        })
        .await
        .expect("fallback peq");
    let mascot_fb = orch
        .mascot_interact(&AiMascotRequest {
            interaction: AiMascotInteractionKind::Chat,
            user_message: Some("你好".to_owned()),
            recent_lines: Vec::new(),
            context: AiAcousticContext::default(),
            allow_fallback: true,
        })
        .await
        .expect("fallback mascot");
    let diag_fb = orch
        .diagnose_issue(&AiDiagnosticRequest {
            symptom: "没有声音".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: true,
        })
        .await
        .expect("fallback diag");

    for (label, reason) in [
        ("peq fallback_reason", peq_fb.fallback_reason.as_deref()),
        (
            "mascot fallback_reason",
            mascot_fb.fallback_reason.as_deref(),
        ),
        ("diag fallback_reason", diag_fb.fallback_reason.as_deref()),
    ] {
        assert_redacted_without_leaks(reason.unwrap_or_default(), &secrets, label);
    }
}

#[test]
fn concurrent_config_mutations_preserve_all_updates_and_failed_import_is_atomic() {
    use mm3a_ai::{AI_CONFIG_SCHEMA_VERSION, AiExportedProfile, AiProfileExportBundle};

    // 1. 并发 upsert 不同 profile_id 不得出现 RwLock check-then-act 丢失更新。
    let orch = Arc::new(AiOrchestrator::default());
    let mut threads = Vec::new();
    for idx in 0..12_usize {
        let orch = Arc::clone(&orch);
        threads.push(std::thread::spawn(move || {
            orch.upsert_profile(UpsertAiProfileRequest {
                id: Some(format!("ai-concurrent-{idx}")),
                name: format!("Concurrent {idx}"),
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: "http://127.0.0.1:11434/v1".to_owned(),
                model: format!("model-{idx}"),
                available_models: vec![format!("model-{idx}")],
                api_key: None,
                clear_api_key: false,
                timeout_ms: 10_000,
                set_active: false,
            })
            .expect("并发 upsert 应全部成功");
        }));
    }
    for t in threads {
        t.join().expect("thread join");
    }
    assert_eq!(
        orch.config().profiles.len(),
        12,
        "全部 12 条并发写入的配置必须完整保留，零丢失更新"
    );

    // 2. AiConfig::import_profiles_bundle 中第 2 条校验失败时，第 1 条不得残留在 self.profiles 中。
    let mut cfg = AiConfig::default();
    let bad_bundle = AiProfileExportBundle {
        schema_version: AI_CONFIG_SCHEMA_VERSION,
        profiles: vec![
            AiExportedProfile {
                id: "good-1".to_owned(),
                name: "Good One".to_owned(),
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: "http://127.0.0.1:11434/v1".to_owned(),
                model: "qwen2.5:7b".to_owned(),
                available_models: vec!["qwen2.5:7b".to_owned()],
                timeout_ms: 10_000,
            },
            AiExportedProfile {
                id: "bad-2".to_owned(),
                name: "Bad Two".to_owned(),
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: "ftp://invalid.example.com/v1".to_owned(),
                model: "broken".to_owned(),
                available_models: Vec::new(),
                timeout_ms: 10_000,
            },
        ],
    };
    assert!(cfg.import_profiles_bundle(bad_bundle).is_err());
    assert!(
        cfg.profiles.is_empty(),
        "批量导入中途失败不得残留已通过校验的前序配置"
    );
}

#[derive(Default)]
struct RecordingBoundsProvider {
    peq_prompt_len: std::sync::Mutex<usize>,
    peq_ctx_summary_len: std::sync::Mutex<usize>,
    diag_symptom_len: std::sync::Mutex<usize>,
    mascot_msg_len: std::sync::Mutex<usize>,
    mascot_recent_count: std::sync::Mutex<usize>,
    mascot_recent_max_len: std::sync::Mutex<usize>,
}

impl mm3a_ai::AiProvider for RecordingBoundsProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::OpenAiChatCompletions
    }

    fn mascot_interact<'a>(
        &'a self,
        req: &'a mm3a_ai::AiMascotRequest,
    ) -> mm3a_ai::BoxFuture<'a, Result<mm3a_ai::AiMascotReply, AiError>> {
        Box::pin(async move {
            *self.mascot_msg_len.lock().expect("lock") =
                req.user_message.as_deref().map_or(0, |s| s.chars().count());
            *self.mascot_recent_count.lock().expect("lock") = req.recent_lines.len();
            *self.mascot_recent_max_len.lock().expect("lock") = req
                .recent_lines
                .iter()
                .map(|l| l.chars().count())
                .max()
                .unwrap_or(0);
            Ok(mm3a_ai::AiMascotReply {
                text: "收到".to_owned(),
                mood: mm3a_ai::AiMascotMood::Calm,
                suggested_pose: mm3a_ai::AiMascotPose::Idle,
                source: mm3a_ai::AiReplySource::RemoteLlm,
                fallback_reason: None,
            })
        })
    }

    fn suggest_peq<'a>(
        &'a self,
        req: &'a AiPeqRequest,
    ) -> mm3a_ai::BoxFuture<'a, Result<mm3a_ai::AiPeqSuggestion, AiError>> {
        Box::pin(async move {
            *self.peq_prompt_len.lock().expect("lock") = req.prompt.chars().count();
            *self.peq_ctx_summary_len.lock().expect("lock") = req
                .context
                .current_peq_summary
                .as_deref()
                .map_or(0, |s| s.chars().count());
            Ok(mm3a_ai::AiPeqSuggestion {
                summary: "ok".to_owned(),
                rationale: "ok".to_owned(),
                recommended_pre_gain_db: -1.0,
                bands: vec![mm3a_ai::AiPeqBandProposal {
                    index: 0,
                    freq_hz: 1_000,
                    q: 1.0,
                    gain_db: 0.0,
                    filter_type: mm3a_protocol::FilterType::Peaking,
                    purpose: Some("flat".to_owned()),
                }],
                source: mm3a_ai::AiReplySource::RemoteLlm,
                fallback_reason: None,
            })
        })
    }

    fn diagnose_issue<'a>(
        &'a self,
        req: &'a mm3a_ai::AiDiagnosticRequest,
    ) -> mm3a_ai::BoxFuture<'a, Result<mm3a_ai::AiDiagnosticAdvice, AiError>> {
        Box::pin(async move {
            *self.diag_symptom_len.lock().expect("lock") = req.symptom.chars().count();
            Ok(mm3a_ai::AiDiagnosticAdvice {
                summary: "ok".to_owned(),
                steps: vec!["step 1".to_owned()],
                source: mm3a_ai::AiReplySource::RemoteLlm,
                fallback_reason: None,
            })
        })
    }

    fn test_connection(
        &self,
    ) -> mm3a_ai::BoxFuture<'_, Result<mm3a_ai::AiConnectionTestResult, AiError>> {
        Box::pin(async move {
            Ok(mm3a_ai::AiConnectionTestResult {
                ok: true,
                latency_ms: 1,
                model_echo: Some("rec".to_owned()),
                message: "ok".to_owned(),
            })
        })
    }

    fn list_models(
        &self,
    ) -> mm3a_ai::BoxFuture<'_, Result<mm3a_ai::AiModelDiscoveryResult, AiError>> {
        Box::pin(async move {
            Ok(mm3a_ai::AiModelDiscoveryResult {
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: "http://127.0.0.1:11434/v1".to_owned(),
                models: Vec::new(),
            })
        })
    }
}

#[tokio::test]
async fn orchestrator_bounds_oversized_inputs_and_rejects_empty_diagnostic_symptom() {
    use mm3a_ai::{AiDiagnosticRequest, AiMascotInteractionKind, AiMascotRequest, AiProvider};

    let recorder = Arc::new(RecordingBoundsProvider::default());
    let cfg = AiConfig {
        enabled: true,
        active_profile_id: Some("rec".to_owned()),
        profiles: vec![mm3a_ai::AiModelProfile {
            id: "rec".to_owned(),
            name: "Rec".to_owned(),
            provider_kind: AiProviderKind::OpenAiChatCompletions,
            base_url: "http://127.0.0.1:11434/v1".to_owned(),
            model: "rec-model".to_owned(),
            available_models: vec!["rec-model".to_owned()],
            api_key: mm3a_ai::AiSecretKey::default(),
            timeout_ms: 10_000,
            last_test_ok: None,
            last_latency_ms: None,
        }],
        ..AiConfig::default()
    };
    let orch =
        AiOrchestrator::with_custom_provider(cfg, Arc::clone(&recorder) as Arc<dyn AiProvider>);

    // 1. 空症状必须被 diagnose_issue 拒绝。
    let empty_diag = orch
        .diagnose_issue(&AiDiagnosticRequest {
            symptom: "   ".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: true,
        })
        .await
        .expect_err("空白 symptom 必须返回 InvalidConfig");
    assert!(matches!(
        empty_diag,
        AiError::InvalidConfig {
            field: "symptom",
            ..
        }
    ));

    // 2. 超长 prompt / symptom / current_peq_summary / user_message / recent_lines 必须在派发前裁剪。
    let huge_ctx = AiAcousticContext {
        current_peq_summary: Some("a".repeat(8_000)),
        ..AiAcousticContext::default()
    };
    orch.suggest_peq(&AiPeqRequest {
        prompt: "p".repeat(8_000),
        context: huge_ctx.clone(),
        allow_fallback: false,
    })
    .await
    .expect("bounded suggest_peq");
    assert_eq!(*recorder.peq_prompt_len.lock().expect("lock"), 2_000);
    assert_eq!(*recorder.peq_ctx_summary_len.lock().expect("lock"), 2_000);

    orch.diagnose_issue(&AiDiagnosticRequest {
        symptom: "s".repeat(8_000),
        context: huge_ctx.clone(),
        allow_fallback: false,
    })
    .await
    .expect("bounded diagnose_issue");
    assert_eq!(*recorder.diag_symptom_len.lock().expect("lock"), 2_000);

    orch.mascot_interact(&AiMascotRequest {
        interaction: AiMascotInteractionKind::Chat,
        user_message: Some("m".repeat(5_000)),
        recent_lines: (0..40).map(|_| "r".repeat(500)).collect(),
        context: huge_ctx,
        allow_fallback: false,
    })
    .await
    .expect("bounded mascot_interact");
    assert_eq!(*recorder.mascot_msg_len.lock().expect("lock"), 1_000);
    assert_eq!(*recorder.mascot_recent_count.lock().expect("lock"), 16);
    assert_eq!(*recorder.mascot_recent_max_len.lock().expect("lock"), 200);
}

#[tokio::test]
async fn openai_chat_retries_http_400_for_temperature_and_max_completion_tokens() {
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let bodies: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let bodies_srv = Arc::clone(&bodies);

    tokio::spawn(async move {
        for idx in 0..2_usize {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let bodies_conn = Arc::clone(&bodies_srv);
            tokio::spawn(async move {
                let mut raw = Vec::new();
                let mut buf = [0_u8; 4096];
                while let Ok(n) = stream.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                        let header_str = String::from_utf8_lossy(&raw[..pos]);
                        let cl = header_str
                            .lines()
                            .find_map(|l| {
                                let (k, v) = l.split_once(':')?;
                                k.eq_ignore_ascii_case("content-length")
                                    .then(|| v.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                            .unwrap_or(0);
                        if raw.len() >= pos + 4 + cl {
                            break;
                        }
                    }
                }
                let text = String::from_utf8_lossy(&raw);
                let body = text
                    .split_once("\r\n\r\n")
                    .map_or("", |(_, b)| b)
                    .to_owned();
                bodies_conn.lock().expect("lock").push(body);

                let resp = if idx == 0 {
                    let msg = r#"{"error":{"message":"Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead; 'temperature' is not supported."}}"#;
                    format!(
                        "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        msg.len(),
                        msg
                    )
                } else {
                    let ok = r#"{"model":"o3-mini","choices":[{"message":{"content":"{\"ok\":true}"}}]}"#;
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        ok.len(),
                        ok
                    )
                };
                let _ = stream.write_all(resp.as_bytes()).await;
                let _ = stream.shutdown().await;
            });
        }
    });

    let orch = AiOrchestrator::default();
    let (res, _) = orch
        .test_connection_with(Some(&TestAiConnectionRequest {
            profile_id: None,
            draft: Some(mm3a_ai::AiProfileDraft {
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: format!("http://{addr}/v1"),
                model: "o3-mini".to_owned(),
                timeout_ms: 5_000,
                api_key: None,
                inherit_key_from_profile_id: None,
            }),
        }))
        .await
        .expect("400 重试移除 temperature 并切换 max_completion_tokens 后应成功");
    assert!(res.ok);

    let recorded = bodies.lock().expect("lock");
    assert_eq!(recorded.len(), 2);
    let second: serde_json::Value =
        serde_json::from_str(&recorded[1]).expect("第二次请求应为合法 JSON");
    assert!(second.get("response_format").is_none());
    assert!(second.get("temperature").is_none());
    assert!(second.get("max_tokens").is_none());
    assert!(second.get("max_completion_tokens").is_some());
}

#[test]
fn requires_api_key_checks_parsed_host_and_url_guard_validates_ipv6_canonicalization() {
    use mm3a_ai::{is_loopback_base_url, validate_remote_transport_security};

    let local_proxy = mm3a_ai::AiModelProfile {
        id: "proxy".to_owned(),
        name: "Local Proxy".to_owned(),
        provider_kind: AiProviderKind::OpenAiChatCompletions,
        base_url: "http://127.0.0.1:8080/proxy/api.openai.com/v1".to_owned(),
        model: "gpt-4.1-mini".to_owned(),
        available_models: Vec::new(),
        api_key: mm3a_ai::AiSecretKey::default(),
        timeout_ms: 10_000,
        last_test_ok: None,
        last_latency_ms: None,
    };
    assert!(
        !local_proxy.requires_api_key_for_endpoint(),
        "路径中包含 api.openai.com 的本地代理不得被误判为官方云端端点"
    );

    let official = mm3a_ai::AiModelProfile {
        base_url: "https://api.openai.com/v1".to_owned(),
        ..local_proxy.clone()
    };
    assert!(official.requires_api_key_for_endpoint());

    let subdomain = mm3a_ai::AiModelProfile {
        provider_kind: AiProviderKind::GoogleGemini,
        base_url: "https://generativelanguage.googleapis.com/v1beta".to_owned(),
        ..local_proxy
    };
    assert!(subdomain.requires_api_key_for_endpoint());

    // 规范化 IPv6 回环与非法 IPv6 语法校验。
    assert!(is_loopback_base_url("http://[::0:1]:11434/v1"));
    assert!(is_loopback_base_url("http://[0:0:0:0:0:0:0:1]:11434/v1"));
    assert!(!is_loopback_base_url("http://[::1::2]:11434/v1"));
    assert!(validate_remote_transport_security("http://[::1::2]:11434/v1", false).is_err());
    assert!(validate_remote_transport_security("https://evil%2e.com/v1", false).is_err());
}
