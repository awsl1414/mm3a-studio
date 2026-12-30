//! `mm3a-ai` 契约测试：安全防火墙边界、脱敏 `Debug`、协议 JSON 解析、离线确定性引擎与本地 Mock HTTP 端到端测试。

use std::sync::Arc;

use mm3a_ai::{
    AI_PEQ_GAIN_MAX_DB, AI_PEQ_GAIN_MIN_DB, AI_PEQ_Q_MAX, AI_PEQ_Q_MIN, AiAcousticContext,
    AiConfig, AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest, AiError,
    AiMascotInteractionKind, AiMascotMood, AiMascotPose, AiMascotReply, AiMascotRequest,
    AiOrchestrator, AiPeqBandProposal, AiPeqGuard, AiPeqRequest, AiPeqSuggestion, AiProvider,
    AiProviderKind, AiReplySource, AiSecretKey, BoxFuture, MASCOT_REPLY_MAX_CHARS,
    OfflineRuleProvider, REDACTED_API_KEY, builtin_provider_presets, extract_json_object,
    parse_anthropic_messages_content, parse_mascot_json, parse_openai_chat_content, parse_peq_json,
    sanitize_mascot_reply,
};
use mm3a_protocol::constants::{PEQ_BAND_COUNT, PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ};
use mm3a_protocol::{FilterType, hid};

#[test]
fn api_key_debug_and_serialization_never_leak_plaintext() {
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

    let cfg = AiConfig {
        enabled: true,
        provider_kind: AiProviderKind::OpenAiCompatible,
        base_url: "https://api.openai.com/v1".to_owned(),
        model: "gpt-4o-mini".to_owned(),
        api_key: secret,
        ..AiConfig::default()
    };

    let cfg_debug = format!("{cfg:?}");
    assert!(!cfg_debug.contains("sk-live"));
    assert!(cfg_debug.contains(REDACTED_API_KEY));

    let serialized = serde_json::to_string(&cfg).expect("serialize AiConfig");
    assert!(!serialized.contains("sk-live"));
    assert!(!serialized.contains("9876"));

    let status = cfg.to_status_summary();
    assert!(status.has_api_key);
    assert_eq!(status.api_key_mask.as_deref(), Some("****9876"));
    let status_json = serde_json::to_string(&status).expect("serialize status");
    assert!(!status_json.contains("sk-live"));
}

#[test]
fn builtin_presets_cover_local_and_cloud_endpoints() {
    let presets = builtin_provider_presets();
    assert!(presets.iter().any(|p| p.id == "offline_rule" && p.is_local));
    assert!(
        presets
            .iter()
            .any(|p| p.id == "ollama" && p.default_base_url == "http://127.0.0.1:11434/v1")
    );
    assert!(
        presets
            .iter()
            .any(|p| p.id == "lm_studio" && p.default_base_url == "http://127.0.0.1:1234/v1")
    );
    assert!(presets.iter().any(|p| p.id == "openai"));
    assert!(presets.iter().any(|p| p.id == "deepseek"));
    assert!(
        presets
            .iter()
            .any(|p| p.id == "anthropic" && p.provider_kind == AiProviderKind::Anthropic)
    );
    assert!(presets.iter().any(|p| p.id == "custom_openai"));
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
        recommended_pre_gain_db: 9.5, // 非法正增益，必须钳位并按 DSP 峰值计算负余量
        source: AiReplySource::RemoteLlm,
        fallback_reason: None,
    };

    let sanitized = AiPeqGuard::sanitize_peq_suggestion(raw, 48_000.0).expect("sanitize peq");
    assert_eq!(sanitized.bands.len(), PEQ_BAND_COUNT);
    assert!(sanitized.recommended_pre_gain_db < 0.0);
    assert!(sanitized.recommended_pre_gain_db <= 0.0);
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

    // 空数组必须拒绝
    let empty_err = AiPeqGuard::sanitize_peq_suggestion(
        AiPeqSuggestion {
            summary: String::new(),
            rationale: String::new(),
            bands: Vec::new(),
            recommended_pre_gain_db: 0.0,
            source: AiReplySource::RemoteLlm,
            fallback_reason: None,
        },
        48_000.0,
    );
    assert!(matches!(empty_err, Err(AiError::GuardRejected { .. })));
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
    assert!(!reply.text.contains("ADR-002"));
    assert!(!reply.text.contains("E-07"));
    assert!(reply.text.chars().count() <= MASCOT_REPLY_MAX_CHARS);
}

#[test]
fn protocol_json_parsers_handle_openai_anthropic_and_fenced_blocks() {
    let openai_body = serde_json::json!({
        "model": "gpt-4o-mini-2026",
        "choices": [{
            "message": {
                "role": "assistant",
                "content": "```json\n{\"text\":\"午安，桌面监听一切平稳！\",\"mood\":\"playful\",\"suggestedPose\":\"sparkle\"}\n```"
            }
        }]
    });
    let (content, model) = parse_openai_chat_content(&openai_body).expect("parse openai");
    assert_eq!(model.as_deref(), Some("gpt-4o-mini-2026"));
    let mascot = parse_mascot_json(&content, AiReplySource::RemoteLlm).expect("parse mascot");
    assert_eq!(mascot.mood, AiMascotMood::Playful);
    assert_eq!(mascot.suggested_pose, AiMascotPose::Sparkle);
    assert_eq!(mascot.source, AiReplySource::RemoteLlm);
    assert!(!mascot.text.contains('！'));

    let anthropic_body = serde_json::json!({
        "model": "claude-3-5-haiku-latest",
        "content": [
            {
                "type": "text",
                "text": "Here is the suggestion: {\"summary\":\"Warm vocal\",\"rationale\":\"Lifted mids\",\"recommendedPreGainDb\":3.0,\"bands\":[{\"freqHz\":200,\"q\":1.2,\"gainDb\":-3.0,\"filterType\":\"Peaking\"},{\"freqHz\":2500,\"q\":1.4,\"gainDb\":2.5,\"filterType\":\"PK\"}]}"
            }
        ]
    });
    let (a_content, a_model) =
        parse_anthropic_messages_content(&anthropic_body).expect("parse anthropic");
    assert_eq!(a_model.as_deref(), Some("claude-3-5-haiku-latest"));
    assert!(extract_json_object(&a_content).is_ok());
    let peq = parse_peq_json(&a_content, AiReplySource::RemoteLlm).expect("parse peq");
    assert_eq!(peq.bands.len(), 2);
    assert!(peq.recommended_pre_gain_db <= 0.0);
    assert_eq!(peq.bands[1].filter_type, FilterType::Peaking);
}

#[test]
fn offline_rule_engine_covers_bilingual_mascot_peq_keywords_and_diagnostics() {
    // 1. 中文 & 英文桌宠互动不重复且无感叹号
    for locale in ["zh-CN", "en-US"] {
        let ctx = AiAcousticContext {
            connected: true,
            input_source: "Usb".to_owned(),
            master_volume: 10,
            muted: false,
            eq_preset: "Monitor".to_owned(),
            firmware_track: "V2Full".to_owned(),
            locale: locale.to_owned(),
            local_hour: 15,
            current_peq_summary: None,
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

    // 2. PEQ 多关键词组合与指定频点精调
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
    assert!(peq.rationale.contains("参考当前调音台曲线摘要"));
    for band in &peq.bands {
        assert!(hid::validate_peq_band(&band.to_peq_band()).is_ok());
    }

    // 英文听感关键词
    let peq_en = OfflineRuleProvider::generate_peq_suggestion(&AiPeqRequest {
        prompt: "tighter bass, forward vocals, airy sparkle".to_owned(),
        context: AiAcousticContext {
            locale: "en-US".to_owned(),
            ..AiAcousticContext::default()
        },
        allow_fallback: true,
    })
    .expect("offline peq en");
    assert_eq!(peq_en.bands.len(), PEQ_BAND_COUNT);
    assert!(peq_en.recommended_pre_gain_db <= 0.0);
    assert!(peq_en.summary.is_ascii());

    // 3. 诊断建议
    let diag = OfflineRuleProvider::generate_diagnostic_advice(&AiDiagnosticRequest {
        symptom: "蓝牙偶尔卡顿且声音发破".to_owned(),
        context: AiAcousticContext {
            connected: true,
            muted: true,
            master_volume: 0,
            ..AiAcousticContext::default()
        },
        allow_fallback: true,
    });
    assert_ne!(diag.steps.len(), 0);
    assert!(!diag.summary.contains('！'));
}

struct FailingMockProvider;

impl AiProvider for FailingMockProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::OpenAiCompatible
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
}

#[tokio::test]
async fn orchestrator_respects_fallback_flag_and_never_swallows_errors_silently() {
    let cfg = AiConfig {
        enabled: true,
        provider_kind: AiProviderKind::OpenAiCompatible,
        base_url: "http://127.0.0.1:11434/v1".to_owned(),
        model: "qwen2.5:7b".to_owned(),
        ..AiConfig::default()
    };
    let orchestrator = AiOrchestrator::with_custom_provider(cfg, Arc::new(FailingMockProvider));

    // allow_fallback = false -> 严格透传 AiError::Timeout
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

    // allow_fallback = true -> 显式标注 LocalRuleFallback 且附带 fallback_reason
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

    // test_connection 永远不会假冒离线成功
    assert!(matches!(
        orchestrator.test_connection().await,
        Err(AiError::Timeout { .. })
    ));
}

#[cfg(feature = "client")]
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn local_mock_http_openai_and_anthropic_end_to_end() {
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
            let mut buf = vec![0_u8; 8192];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            let req_text = String::from_utf8_lossy(&buf[..n]).to_string();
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

    // 1. OpenAI-compatible mock server: 验证 Bearer 头与 PEQ 钳位闭环
    let openai_resp = serde_json::json!({
        "model": "mock-qwen-7b",
        "choices": [{
            "message": {
                "content": "{\"summary\":\"柔和耐听！\",\"rationale\":\"适度收紧高频齿音！\",\"recommendedPreGainDb\":4.0,\"bands\":[{\"freqHz\":80,\"q\":0.8,\"gainDb\":2.5,\"filterType\":\"LowShelf\"},{\"freqHz\":6500,\"q\":2.5,\"gainDb\":-2.5,\"filterType\":\"Peaking\"}]}"
            }
        }]
    })
    .to_string();
    let (openai_base, openai_handle) = spawn_one_shot_json_server(openai_resp).await;
    let openai_cfg = AiConfig {
        enabled: true,
        provider_kind: AiProviderKind::OpenAiCompatible,
        base_url: format!("{openai_base}/v1"),
        model: "mock-qwen-7b".to_owned(),
        api_key: AiSecretKey::new("sk-local-test-key"),
        ..AiConfig::default()
    };
    let openai_orch = AiOrchestrator::new(openai_cfg);
    let peq = openai_orch
        .suggest_peq(&AiPeqRequest {
            prompt: "柔和耐听".to_owned(),
            context: AiAcousticContext::default(),
            allow_fallback: false,
        })
        .await
        .expect("openai mock peq");
    assert_eq!(peq.source, AiReplySource::RemoteLlm);
    assert!(peq.recommended_pre_gain_db <= 0.0);
    assert!(!peq.summary.contains('！'));
    let captured_openai = openai_handle.await.expect("join openai server");
    assert!(captured_openai.contains("POST /v1/chat/completions"));
    assert!(
        captured_openai
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-local-test-key")
    );

    // 2. Anthropic mock server: 验证 x-api-key + anthropic-version 头与桌宠清洗闭环
    let anthropic_resp = serde_json::json!({
        "model": "claude-mock-haiku",
        "content": [{
            "type": "text",
            "text": "{\"text\":\"晚安！正在守护桌面声音！\",\"mood\":\"sleepy\",\"suggestedPose\":\"sleep\"}"
        }]
    })
    .to_string();
    let (anthropic_base, anthropic_handle) = spawn_one_shot_json_server(anthropic_resp).await;
    let anthropic_cfg = AiConfig {
        enabled: true,
        provider_kind: AiProviderKind::Anthropic,
        base_url: anthropic_base,
        model: "claude-mock-haiku".to_owned(),
        api_key: AiSecretKey::new("sk-ant-mock-9999"),
        ..AiConfig::default()
    };
    let anthropic_orch = AiOrchestrator::new(anthropic_cfg);
    let mascot = anthropic_orch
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
        .expect("anthropic mock mascot");
    assert_eq!(mascot.source, AiReplySource::RemoteLlm);
    assert_eq!(mascot.mood, AiMascotMood::Sleepy);
    assert_eq!(mascot.suggested_pose, AiMascotPose::Sleep);
    assert!(!mascot.text.contains('！'));
    let captured_anthropic = anthropic_handle.await.expect("join anthropic server");
    assert!(captured_anthropic.contains("POST /v1/messages"));
    assert!(
        captured_anthropic
            .to_ascii_lowercase()
            .contains("x-api-key: sk-ant-mock-9999")
    );
    assert!(
        captured_anthropic
            .to_ascii_lowercase()
            .contains("anthropic-version: 2023-06-01")
    );
}
