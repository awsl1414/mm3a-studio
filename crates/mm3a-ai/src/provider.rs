//! 对象安全 AI Provider 抽象、确定性离线规则引擎与 4 大远端 HTTP 协议实现。
//!
//! - `AiProvider` 为对象安全 Trait（支持 `Arc<dyn AiProvider>`，不使用 RPITIT）；
//! - `OfflineRuleProvider` 零网络依赖、零外部 I/O，在 `--no-default-features` 下亦可完整编译运行；
//! - 4 大远端协议仅在启用 `client` feature 时编译，使用 `reqwest` + `rustls`：
//!   1. `OpenAiResponsesProvider`（`POST {base}/responses`, `GET {base}/models`）
//!   2. `OpenAiChatCompletionsProvider`（`POST {base}/chat/completions`, `GET {base}/models`）
//!   3. `AnthropicMessagesProvider`（`POST {base}/messages`, `GET {base}/models`）
//!   4. `GoogleGeminiProvider`（`POST {base}/models/{model}:generateContent`, `GET {base}/models`，严格 `x-goog-api-key` Header）

use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
#[cfg(feature = "client")]
use std::time::{Duration, Instant};

use mm3a_protocol::FilterType;
use mm3a_protocol::constants::{AUTOEQ_DEFAULT_SAMPLE_RATE_HZ, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX};
use serde_json::Value;

use crate::config::AiProviderKind;
#[cfg(feature = "client")]
use crate::config::{AiModelProfile, AiSecretKey};
use crate::error::AiError;
#[cfg(feature = "client")]
use crate::guard::sanitize_consumer_text;
use crate::guard::{
    sanitize_diagnostic_advice, sanitize_mascot_reply, sanitize_peq_suggestion_with_limit,
};
use crate::models::{
    AiConnectionTestResult, AiDiagnosticAdvice, AiDiagnosticRequest, AiDiscoveredModel,
    AiMascotInteractionKind, AiMascotMood, AiMascotPose, AiMascotReply, AiMascotRequest,
    AiModelDiscoveryResult, AiPeqBandProposal, AiPeqRequest, AiPeqSuggestion, AiReplySource,
};

/// 对象安全异步返回类型别名（对齐 `mm3a-transport::BoxFuture`）。
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// 离线规则引擎模型标识。
pub const OFFLINE_RULE_MODEL_ID: &str = "mm3a-rule-v1";
#[cfg(feature = "client")]
const DEFAULT_USER_AGENT: &str = concat!("mm3a-studio-ai/", env!("CARGO_PKG_VERSION"));
#[cfg(feature = "client")]
const ANTHROPIC_API_VERSION: &str = "2023-06-01";
#[cfg(feature = "client")]
const MAX_ERROR_BODY_PREVIEW_CHARS: usize = 240;

/// 对象安全的 AI 推理服务商抽象（支持 `Arc<dyn AiProvider>`）。
pub trait AiProvider: Send + Sync {
    fn kind(&self) -> AiProviderKind;

    fn mascot_interact<'a>(
        &'a self,
        req: &'a AiMascotRequest,
    ) -> BoxFuture<'a, Result<AiMascotReply, AiError>>;

    fn suggest_peq<'a>(
        &'a self,
        req: &'a AiPeqRequest,
    ) -> BoxFuture<'a, Result<AiPeqSuggestion, AiError>>;

    fn diagnose_issue<'a>(
        &'a self,
        req: &'a AiDiagnosticRequest,
    ) -> BoxFuture<'a, Result<AiDiagnosticAdvice, AiError>>;

    fn test_connection(&self) -> BoxFuture<'_, Result<AiConnectionTestResult, AiError>>;

    fn list_models(&self) -> BoxFuture<'_, Result<AiModelDiscoveryResult, AiError>>;
}

/// 纯本地确定性规则引擎：不开 AI、断网或远端超时时提供 100% 离线可用体验。
#[derive(Debug, Default, Clone, Copy)]
pub struct OfflineRuleProvider;

impl OfflineRuleProvider {
    pub const fn new() -> Self {
        Self
    }

    /// 同步生成桌宠互动台词与推荐姿态（零 I/O）。
    #[allow(clippy::too_many_lines)]
    pub fn generate_mascot_reply(req: &AiMascotRequest) -> AiMascotReply {
        let en = req.context.is_english();
        let hour = req.context.local_hour % 24;
        let user_msg = req.user_message.as_deref().map_or_default(str::trim);
        let lower_msg = user_msg.to_ascii_lowercase();

        let (mood, pose, candidates): (AiMascotMood, AiMascotPose, Vec<String>) = if !user_msg
            .is_empty()
            && matches!(req.interaction, AiMascotInteractionKind::Chat)
        {
            if contains_any(
                &lower_msg,
                &["eq", "peq", "调音", "均衡", "低频", "人声", "bass", "vocal"],
            ) {
                (
                    AiMascotMood::Focused,
                    AiMascotPose::Note,
                    if en {
                        vec![
                            "Try describing the sound you want in the tuning panel, and preview the curve first.".to_owned(),
                            "We can trim muddy low-mids or lift vocal clarity, then compare before applying.".to_owned(),
                            "Start with small adjustments around 200 Hz and 3 kHz to keep the monitor balance natural.".to_owned(),
                        ]
                    } else {
                        vec![
                            "可以在调音台告诉我想要的听感，先生成曲线试听对比再决定是否写入音箱。"
                                .to_owned(),
                            "微调低频收敛或人声前推时，先在调音台预览频响变化会更稳妥。".to_owned(),
                            "想让声音更通透的话，可以试试轻收中低频并搭配柔和的高频延展。"
                                .to_owned(),
                        ]
                    },
                )
            } else if contains_any(
                &lower_msg,
                &["累", "晚安", "困", "睡", "tired", "sleep", "night"],
            ) {
                (
                    AiMascotMood::Sleepy,
                    AiMascotPose::Sleep,
                    if en {
                        vec![
                            "Rest well tonight. Lowering the volume gently makes late listening much easier on the ears.".to_owned(),
                            "Take a quiet break whenever you need. Your desktop monitor will wait calmly right here.".to_owned(),
                        ]
                    } else {
                        vec![
                            "辛苦了，早点休息吧。深夜听歌时把音量调柔和一些，耳朵会更放松。"
                                .to_owned(),
                            "夜深了就让音乐慢慢淡出吧，我会在这里安静守着桌面监听状态。".to_owned(),
                        ]
                    },
                )
            } else if contains_any(
                &lower_msg,
                &["音量", "静音", "volume", "mute", "loud", "quiet"],
            ) {
                (
                    AiMascotMood::Calm,
                    AiMascotPose::Listen,
                    if en {
                        vec![
                            format!(
                                "Current level is step {} on {} input. Adjust gently to keep a comfortable nearfield balance.",
                                req.context.master_volume, req.context.input_source
                            ),
                            "Nearfield desktop listening usually feels clearest at moderate levels with relaxed dynamics.".to_owned(),
                        ]
                    } else {
                        vec![
                            format!(
                                "当前是 {} 输入、音量 {} 档，近场桌面聆听保持适中声压会更清晰耐听。",
                                req.context.input_source, req.context.master_volume
                            ),
                            "需要安静思考时可以一键静音，回来再轻轻推回熟悉的监听音量。".to_owned(),
                        ]
                    },
                )
            } else {
                (
                    AiMascotMood::Curious,
                    AiMascotPose::Nod,
                    if en {
                        vec![
                            format!(
                                "Got it. Listening on {} with {} preset right now, tell me anytime if you want a tuning idea.",
                                req.context.input_source, req.context.eq_preset
                            ),
                            "I am right here by the monitor. Ask me for a tuning direction or a quick audio check anytime.".to_owned(),
                            "Noted. Whenever you want to shape the bass, vocals, or treble, we can sketch a curve together.".to_owned(),
                        ]
                    } else {
                        vec![
                            format!(
                                "收到啦。当前在 {} 通道使用 {} 曲线，想微调听感随时和我说。",
                                req.context.input_source, req.context.eq_preset
                            ),
                            "我就在桌角陪着你呢，想换个听感方向或者检查音频状态都可以告诉我。".to_owned(),
                            "听起来不错，如果觉得这首歌低频或人声差一点感觉，随时可以一起调一组曲线。".to_owned(),
                        ]
                    },
                )
            }
        } else if matches!(req.interaction, AiMascotInteractionKind::Pat) {
            (
                AiMascotMood::Playful,
                AiMascotPose::Sparkle,
                if en {
                    vec![
                        "Hehe, head pats received. Ready to tune your next track whenever you are.".to_owned(),
                        "That feels cozy. Keeping an eye on your MM3A tone balance right now.".to_owned(),
                        "Thank you for checking in. Want to explore a warmer or brighter curve today.".to_owned(),
                    ]
                } else {
                    vec![
                        "嗯哼，摸头收到啦。今天想听偏暖润还是偏通透一点的声音呢。".to_owned(),
                        "被轻轻拍了拍，心情变好了，继续陪你守着桌面好声音。".to_owned(),
                        "嘿嘿，米娅状态满格，随时可以帮你构思下一组听感曲线。".to_owned(),
                    ]
                },
            )
        } else if !req.context.connected {
            (
                AiMascotMood::Calm,
                AiMascotPose::Idle,
                if en {
                    vec![
                        "Standing by in offline preview. Connect your MM3A via USB or Bluetooth whenever you are ready.".to_owned(),
                        "Waiting quietly for your MM3A. You can still sketch and preview EQ curves offline.".to_owned(),
                    ]
                } else {
                    vec![
                        "当前处于离线待机状态，接上 USB 或蓝牙后即可同步 MM3A 实时状态。"
                            .to_owned(),
                        "音箱暂未连接，不过你依然可以先在调音台构思并预览均衡曲线。".to_owned(),
                    ]
                },
            )
        } else if req.context.muted {
            (
                AiMascotMood::Sleepy,
                AiMascotPose::Sleep,
                if en {
                    vec![
                        "Output is muted right now. Enjoy the quiet moment and unmute whenever you want music back.".to_owned(),
                        "Quiet mode active. I will keep still until you bring the sound back.".to_owned(),
                    ]
                } else {
                    vec![
                        "当前已静音，先享受片刻安静吧，想听歌时再解除静音。".to_owned(),
                        "声音暂时歇息中，我会安静待在桌角等你恢复播放。".to_owned(),
                    ]
                },
            )
        } else if !(6..23).contains(&hour) {
            (
                AiMascotMood::Sleepy,
                AiMascotPose::Sleep,
                if en {
                    vec![
                        "Late night session. Soft volume and a gentle treble curve keep midnight listening relaxed.".to_owned(),
                        "Stars are out. A subtle low-volume balance helps details stay clear without fatigue.".to_owned(),
                    ]
                } else {
                    vec![
                        "已经很晚啦，深夜小音量聆听可以试试柔和耐听曲线，耳朵更轻松。".to_owned(),
                        "星光静谧的深夜档，保持轻柔声压也能听清细腻的细节。".to_owned(),
                    ]
                },
            )
        } else if hour < 12 {
            (
                AiMascotMood::Happy,
                AiMascotPose::Wave,
                if en {
                    vec![
                        format!(
                            "Good morning. MM3A is ready on {} input with {} preset.",
                            req.context.input_source, req.context.eq_preset
                        ),
                        "Fresh morning air and clean studio acoustics. Ready for your first playlist today.".to_owned(),
                    ]
                } else {
                    vec![
                        format!(
                            "早安，MM3A 已在 {} 输入就绪，当前为 {} 听感模式。",
                            req.context.input_source, req.context.eq_preset
                        ),
                        "清晨听一首通透的曲子很提神，今天想从哪种风格开始呢。".to_owned(),
                    ]
                },
            )
        } else if hour < 18 {
            (
                AiMascotMood::Focused,
                AiMascotPose::Listen,
                if en {
                    vec![
                        format!(
                            "Afternoon focus mode on {} input, volume step {}. Balanced tone keeps long sessions comfortable.",
                            req.context.input_source, req.context.master_volume
                        ),
                        "Steady afternoon rhythm. Let me know if vocals need a touch more clarity."
                            .to_owned(),
                    ]
                } else {
                    vec![
                        format!(
                            "午后专注时光，当前 {} 输入、音量 {} 档，均衡听感久听不易疲劳。",
                            req.context.input_source, req.context.master_volume
                        ),
                        "下午好，正在留意当前声场平衡，想微调人声或低频随时叫我。".to_owned(),
                    ]
                },
            )
        } else {
            (
                AiMascotMood::Happy,
                AiMascotPose::Note,
                if en {
                    vec![
                        format!(
                            "Good evening. {} input is active on {} preset, ideal for unwinding with music.",
                            req.context.input_source, req.context.eq_preset
                        ),
                        "Evening listening time. A warm nearfield balance makes vocals feel closer.".to_owned(),
                    ]
                } else {
                    vec![
                        format!(
                            "晚上好，当前 {} 输入使用 {} 曲线，很适合放松听几首喜欢的歌。",
                            req.context.input_source, req.context.eq_preset
                        ),
                        "夜色降临，桌面监听状态稳定，要不要试试更有氛围感的调音。".to_owned(),
                    ]
                },
            )
        };

        let chosen = pick_non_repeating(
            &candidates,
            &req.recent_lines,
            usize::from(req.context.master_volume)
                .wrapping_add(usize::from(hour))
                .wrapping_add(user_msg.len()),
        );

        sanitize_mascot_reply(AiMascotReply {
            text: chosen,
            mood,
            suggested_pose: pose,
            source: AiReplySource::LocalRuleFallback,
            fallback_reason: None,
        })
    }

    /// 同步根据自然语言听感关键词生成 8 段 PEQ 建议（零 I/O，经 `AiPeqGuard` 严格钳位）。
    #[allow(clippy::too_many_lines)]
    pub fn generate_peq_suggestion(req: &AiPeqRequest) -> Result<AiPeqSuggestion, AiError> {
        let prompt = req.prompt.trim();
        let lower = prompt.to_ascii_lowercase();
        let en = req.context.is_english();

        // 固定 8 段声学锚点：[65, 130, 240, 520, 1500, 3200, 6200, 11000] Hz
        let mut bands = vec![
            AiPeqBandProposal {
                index: 0,
                freq_hz: 65,
                q: 0.72,
                gain_db: 0.0,
                filter_type: FilterType::LowShelf,
                purpose: Some(if en { "Sub-bass" } else { "超低频下潜" }.to_owned()),
            },
            AiPeqBandProposal {
                index: 1,
                freq_hz: 130,
                q: 1.4,
                gain_db: 0.0,
                filter_type: FilterType::Peaking,
                purpose: Some(if en { "Upper bass" } else { "低频厚度" }.to_owned()),
            },
            AiPeqBandProposal {
                index: 2,
                freq_hz: 240,
                q: 1.6,
                gain_db: 0.0,
                filter_type: FilterType::Peaking,
                purpose: Some(
                    if en {
                        "Desk bounce"
                    } else {
                        "桌面驻波清理"
                    }
                    .to_owned(),
                ),
            },
            AiPeqBandProposal {
                index: 3,
                freq_hz: 520,
                q: 1.2,
                gain_db: 0.0,
                filter_type: FilterType::Peaking,
                purpose: Some(if en { "Body warmth" } else { "中频形体感" }.to_owned()),
            },
            AiPeqBandProposal {
                index: 4,
                freq_hz: 1_500,
                q: 1.3,
                gain_db: 0.0,
                filter_type: FilterType::Peaking,
                purpose: Some(if en { "Vocal focus" } else { "人声结像" }.to_owned()),
            },
            AiPeqBandProposal {
                index: 5,
                freq_hz: 3_200,
                q: 1.5,
                gain_db: 0.0,
                filter_type: FilterType::Peaking,
                purpose: Some(
                    if en {
                        "Presence"
                    } else {
                        "人声前推与清晰度"
                    }
                    .to_owned(),
                ),
            },
            AiPeqBandProposal {
                index: 6,
                freq_hz: 6_200,
                q: 2.2,
                gain_db: 0.0,
                filter_type: FilterType::Peaking,
                purpose: Some(if en { "Sibilance" } else { "齿音柔化" }.to_owned()),
            },
            AiPeqBandProposal {
                index: 7,
                freq_hz: 11_000,
                q: 0.75,
                gain_db: 0.0,
                filter_type: FilterType::HighShelf,
                purpose: Some(
                    if en {
                        "Air & sparkle"
                    } else {
                        "高频空气感"
                    }
                    .to_owned(),
                ),
            },
        ];

        let mut matched_tags: Vec<&'static str> = Vec::new();

        if contains_any(
            &lower,
            &[
                "收敛",
                "收紧",
                "轰头",
                "浑浊",
                "发闷",
                "少低频",
                "减低频",
                "tight bass",
                "less bass",
                "muddy",
                "boomy",
                "clean bass",
            ],
        ) {
            bands[0].gain_db -= 1.5;
            bands[1].gain_db -= 2.2;
            bands[2].gain_db -= 2.8;
            matched_tags.push(if en { "tighter bass" } else { "低频收敛" });
        }

        if contains_any(
            &lower,
            &[
                "低频增强",
                "加强低频",
                "多一点低频",
                "下潜",
                "澎湃",
                "动次打次",
                "鼓点",
                "more bass",
                "deep bass",
                "punchy",
                "sub bass",
            ],
        ) {
            bands[0].gain_db += 3.0;
            bands[1].gain_db += 1.2;
            bands[2].gain_db -= 0.8;
            matched_tags.push(if en {
                "deeper bass"
            } else {
                "低频下潜增强"
            });
        }

        if contains_any(
            &lower,
            &[
                "人声", "靠前", "清晰", "口型", "播客", "对白", "vocal", "voice", "forward",
                "speech", "podcast",
            ],
        ) {
            bands[2].gain_db -= 1.2;
            bands[4].gain_db += 1.8;
            bands[5].gain_db += 2.2;
            matched_tags.push(if en { "forward vocals" } else { "人声前推" });
        }

        if contains_any(
            &lower,
            &[
                "柔和",
                "耐听",
                "齿音",
                "刺耳",
                "久听",
                "顺滑",
                "smooth",
                "relaxed",
                "sibilance",
                "harsh",
                "fatigue",
                "gentle",
            ],
        ) {
            bands[5].gain_db -= 0.8;
            bands[6].gain_db -= 2.4;
            bands[7].gain_db -= 1.6;
            matched_tags.push(if en {
                "smooth treble"
            } else {
                "高频柔和耐听"
            });
        }

        if contains_any(
            &lower,
            &[
                "明亮",
                "通透",
                "空气感",
                "细节",
                "解析",
                "纤细",
                "bright",
                "airy",
                "sparkle",
                "detail",
                "crisp",
                "treble",
            ],
        ) {
            bands[2].gain_db -= 1.0;
            bands[5].gain_db += 1.0;
            bands[7].gain_db += 2.4;
            matched_tags.push(if en {
                "airy clarity"
            } else {
                "通透空气感"
            });
        }

        if contains_any(
            &lower,
            &["暖", "醇厚", "温润", "模拟味", "warm", "lush", "cozy"],
        ) {
            bands[0].gain_db += 1.8;
            bands[1].gain_db += 1.4;
            bands[3].gain_db += 1.0;
            bands[6].gain_db -= 1.5;
            bands[7].gain_db -= 1.0;
            matched_tags.push(if en { "warm tone" } else { "温润暖声" });
        }

        if contains_any(
            &lower,
            &[
                "影院",
                "电影",
                "氛围",
                "声场",
                "震撼",
                "cinema",
                "movie",
                "immersive",
                "wide",
            ],
        ) {
            bands[0].gain_db += 3.2;
            bands[2].gain_db -= 1.0;
            bands[4].gain_db += 1.2;
            bands[7].gain_db += 1.6;
            matched_tags.push(if en {
                "cinema ambience"
            } else {
                "影院氛围"
            });
        }

        if contains_any(
            &lower,
            &[
                "夜间",
                "深夜",
                "小声",
                "轻听",
                "等响",
                "night",
                "quiet",
                "low volume",
                "loudness",
            ],
        ) {
            bands[0].gain_db += 2.2;
            bands[5].gain_db -= 1.0;
            bands[6].gain_db -= 1.2;
            bands[7].gain_db += 1.4;
            matched_tags.push(if en {
                "late-night contour"
            } else {
                "夜间低音量补偿"
            });
        }

        if contains_any(
            &lower,
            &[
                "监听",
                "平直",
                "还原",
                "参考",
                "中性",
                "monitor",
                "flat",
                "neutral",
                "reference",
            ],
        ) {
            bands[2].gain_db -= 1.4;
            bands[3].gain_db -= 0.6;
            bands[6].gain_db -= 0.5;
            matched_tags.push(if en {
                "nearfield monitor polish"
            } else {
                "近场监听修饰"
            });
        }

        if let Some((target_hz, is_cut)) = extract_frequency_directive(&lower)
            && let Some(nearest) = find_nearest_band_mut(&mut bands, target_hz)
        {
            nearest.freq_hz = target_hz;
            nearest.gain_db += if is_cut { -2.0 } else { 2.0 };
            matched_tags.push(if en {
                "targeted band trim"
            } else {
                "指定频点精调"
            });
        }

        if matched_tags.is_empty() {
            bands[0].gain_db = 0.8;
            bands[2].gain_db = -1.5;
            bands[5].gain_db = 1.0;
            bands[6].gain_db = -0.8;
            bands[7].gain_db = 0.8;
            matched_tags.push(if en {
                "balanced nearfield"
            } else {
                "均衡近场听感"
            });
        }

        let refine_note = if req
            .context
            .current_peq_summary
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
        {
            if en {
                " Built as a refinement pass referencing your current workbench curve."
            } else {
                " 已参考当前调音台曲线摘要生成本轮微调方案。"
            }
        } else {
            ""
        };

        let max_bands = req.context.resolved_max_peq_bands();
        if max_bands > PEQ_BAND_COUNT {
            // 面向支持 18 段硬件 PEQ 的设备，补充近场桌壁驻波与全频精修锚点（总长按 max_bands 裁剪）。
            let extra_anchors: [(u16, f32, FilterType, &str, &str); 10] = [
                (
                    35,
                    0.71,
                    FilterType::Peaking,
                    "Sub-sonic control",
                    "次声与极低频整理",
                ),
                (
                    85,
                    2.0,
                    FilterType::Peaking,
                    "Low-bass clarity",
                    "低频驻波微调",
                ),
                (
                    160,
                    2.2,
                    FilterType::Peaking,
                    "Desk resonance",
                    "160 Hz 桌面反射精修",
                ),
                (
                    340,
                    1.8,
                    FilterType::Peaking,
                    "Lower-mid contour",
                    "中低频衔接",
                ),
                (
                    800,
                    1.4,
                    FilterType::Peaking,
                    "Midrange texture",
                    "中频质感",
                ),
                (
                    2_200,
                    1.5,
                    FilterType::Peaking,
                    "Crossover smooth",
                    "分频衔接顺滑",
                ),
                (
                    4_600,
                    1.4,
                    FilterType::Peaking,
                    "Detail presence",
                    "细节解析",
                ),
                (
                    8_000,
                    1.2,
                    FilterType::Peaking,
                    "Sibilance balance",
                    "齿音平衡",
                ),
                (
                    13_500,
                    0.85,
                    FilterType::HighShelf,
                    "Upper air",
                    "极高频延展",
                ),
                (
                    16_500,
                    0.71,
                    FilterType::Peaking,
                    "Air shimmer",
                    "空气感精修",
                ),
            ];
            for (offset, &(freq_hz, q, filter_type, en_label, zh_label)) in extra_anchors
                .iter()
                .take(max_bands - PEQ_BAND_COUNT)
                .enumerate()
            {
                let idx = u8::try_from(PEQ_BAND_COUNT + offset).unwrap_or(0);
                let mut gain_db = 0.0_f32;
                if freq_hz == 160
                    && (lower.contains("浑") || lower.contains("desk") || lower.contains("boom"))
                {
                    gain_db = -1.8;
                } else if freq_hz == 85 && (lower.contains("低音") || lower.contains("bass")) {
                    gain_db = 1.2;
                } else if freq_hz == 4_600 && (lower.contains("人声") || lower.contains("vocal"))
                {
                    gain_db = 1.0;
                }
                bands.push(AiPeqBandProposal {
                    index: idx,
                    freq_hz,
                    q,
                    gain_db,
                    filter_type,
                    purpose: Some(if en { en_label } else { zh_label }.to_owned()),
                });
            }
        }
        let actual_count = bands.len();

        let tags_joined = matched_tags.join(if en { ", " } else { "、" });
        let summary = if en {
            format!("Suggested {actual_count}-band profile: {tags_joined}")
        } else {
            format!("{actual_count} 段听感建议：{tags_joined}")
        };
        let rationale = if en {
            format!(
                "Shaped a {actual_count}-band nearfield curve focused on {tags_joined} with automatic negative pre-gain headroom.{refine_note} Load into the workbench to audition and compare before writing to your speaker."
            )
        } else {
            format!(
                "围绕「{tags_joined}」构建 {actual_count} 段近场平衡曲线，并自动计算防削波前置余量。{refine_note}建议先载入调音台对比频响曲线，再由你手动决定是否写入设备。"
            )
        };

        sanitize_peq_suggestion_with_limit(
            AiPeqSuggestion {
                summary,
                rationale,
                bands,
                recommended_pre_gain_db: 0.0,
                source: AiReplySource::LocalRuleFallback,
                fallback_reason: None,
            },
            AUTOEQ_DEFAULT_SAMPLE_RATE_HZ,
            max_bands,
        )
    }

    /// 同步生成消费级只读设备状态诊断建议（零 I/O）。
    #[allow(clippy::too_many_lines)]
    pub fn generate_diagnostic_advice(req: &AiDiagnosticRequest) -> AiDiagnosticAdvice {
        let en = req.context.is_english();
        let lower = req.symptom.trim().to_ascii_lowercase();
        let mut steps = Vec::new();

        if !req.context.connected {
            steps.push(if en {
                "Confirm the MM3A speaker is powered on and connected via USB-C or paired over Bluetooth.".to_owned()
            } else {
                "请先确认 MM3A 音箱已通电开机，并已接入 USB-C 数据线或完成蓝牙配对连接。".to_owned()
            });
        }
        if req.context.muted {
            steps.push(if en {
                "Output is currently muted. Unmute in the main console or press the volume dial."
                    .to_owned()
            } else {
                "当前设备处于静音状态，请在主控台解除静音或轻按音箱旋钮恢复声音。".to_owned()
            });
        }
        if req.context.master_volume == 0 {
            steps.push(if en {
                "Master volume is at 0. Raise volume gradually to steps 6 to 10 for normal nearfield listening.".to_owned()
            } else {
                "当前主音量为 0 档，建议逐步调高至 6 至 10 档再检查播放输出。".to_owned()
            });
        }

        if contains_any(
            &lower,
            &["无声", "没声音", "不出声", "silent", "no sound", "no audio"],
        ) {
            steps.push(if en {
                format!(
                    "Verify the active input source ({}) matches the cable or Bluetooth host currently playing audio.",
                    req.context.input_source
                )
            } else {
                format!(
                    "核对当前输入通道（{}）与实际播放信号源一致，并在系统声音设置中选择 MM3A 作为默认输出。",
                    req.context.input_source
                )
            });
        } else if contains_any(
            &lower,
            &["破音", "失真", "爆音", "削波", "clip", "distort", "crackle"],
        ) {
            steps.push(if en {
                "Lower pre-gain below 0 dB to leave enough headroom for boosted EQ bands."
                    .to_owned()
            } else {
                "若使用了正向均衡增益，请确认前置增益留有足够负余量（不高于 0 dB）以避免数字过载。"
                    .to_owned()
            });
            steps.push(if en {
                "Check whether system player volume or extra software EQ is pushing peaks over full scale.".to_owned()
            } else {
                "检查播放器或系统端是否叠加了额外音效增强，建议保持系统端直通输出。".to_owned()
            });
        } else if contains_any(
            &lower,
            &[
                "蓝牙",
                "断连",
                "卡顿",
                "ldac",
                "bluetooth",
                "stutter",
                "drop",
            ],
        ) {
            steps.push(if en {
                "Keep the Bluetooth host within close line of sight and avoid high-bitrate conflicts when dual-device mode is active.".to_owned()
            } else {
                "尽量减少蓝牙信号遮挡；若开启双设备连接，高码率蓝牙编码会自动让位以保证连接稳定。".to_owned()
            });
            steps.push(if en {
                "If wireless pairing behaves unexpectedly, clear the Bluetooth pairing list and pair again cleanly.".to_owned()
            } else {
                "若多次连接异常，可在蓝牙设置中清除配对记录后重新配对连接。".to_owned()
            });
        } else if contains_any(&lower, &["休眠", "关机", "sleep", "power", "standby"]) {
            steps.push(if en {
                "Review auto-sleep timeout and countdown timer settings in the Light & Sleep tab."
                    .to_owned()
            } else {
                "请在「灯光与休眠」页面核对无信号自动休眠时长与倒计时关机设置。".to_owned()
            });
        }

        if steps.is_empty() {
            steps.push(if en {
                format!(
                    "Current status: {} input, volume step {}, {} EQ preset.",
                    req.context.input_source, req.context.master_volume, req.context.eq_preset
                )
            } else {
                format!(
                    "当前只读状态：{} 输入、音量 {} 档、{} 曲线模式。",
                    req.context.input_source, req.context.master_volume, req.context.eq_preset
                )
            });
            steps.push(if en {
                "If you hear unexpected tonal shift, compare against the Monitor flat preset to isolate the source.".to_owned()
            } else {
                "如感觉听感异常，可先切换至监听平直预设进行对比排查。".to_owned()
            });
        }

        let summary = if en {
            "Read-only acoustic status check completed with suggested next steps.".to_owned()
        } else {
            "已根据当前只读设备状态整理排查建议，可按以下顺序逐步核对。".to_owned()
        };

        sanitize_diagnostic_advice(AiDiagnosticAdvice {
            summary,
            steps,
            source: AiReplySource::LocalRuleFallback,
            fallback_reason: None,
        })
    }
}

impl AiProvider for OfflineRuleProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::OfflineRule
    }

    fn mascot_interact<'a>(
        &'a self,
        req: &'a AiMascotRequest,
    ) -> BoxFuture<'a, Result<AiMascotReply, AiError>> {
        let reply = Self::generate_mascot_reply(req);
        Box::pin(async move { Ok(reply) })
    }

    fn suggest_peq<'a>(
        &'a self,
        req: &'a AiPeqRequest,
    ) -> BoxFuture<'a, Result<AiPeqSuggestion, AiError>> {
        let res = Self::generate_peq_suggestion(req);
        Box::pin(async move { res })
    }

    fn diagnose_issue<'a>(
        &'a self,
        req: &'a AiDiagnosticRequest,
    ) -> BoxFuture<'a, Result<AiDiagnosticAdvice, AiError>> {
        let advice = Self::generate_diagnostic_advice(req);
        Box::pin(async move { Ok(advice) })
    }

    fn test_connection(&self) -> BoxFuture<'_, Result<AiConnectionTestResult, AiError>> {
        Box::pin(async {
            Ok(AiConnectionTestResult {
                ok: true,
                latency_ms: 0,
                model_echo: Some(OFFLINE_RULE_MODEL_ID.to_owned()),
                message: "本地确定性规则引擎就绪，离线模式无需网络连接。".to_owned(),
            })
        })
    }

    fn list_models(&self) -> BoxFuture<'_, Result<AiModelDiscoveryResult, AiError>> {
        Box::pin(async {
            Ok(AiModelDiscoveryResult {
                provider_kind: AiProviderKind::OfflineRule,
                base_url: String::new(),
                models: vec![AiDiscoveredModel {
                    id: OFFLINE_RULE_MODEL_ID.to_owned(),
                    display_name: Some("Built-in Acoustic Rule Engine".to_owned()),
                    owned_by: Some("local".to_owned()),
                }],
            })
        })
    }
}

// ============================================================================
// 4 大协议 JSON 响应解析、模型发现解析与提示词构造（零网络依赖，全 feature 编译与单测覆盖）
// ============================================================================

const REASONING_BUDGET_EXHAUSTED_MESSAGE: &str =
    "模型思考过程耗尽输出预算，未能生成最终回复，请换用更快的非思考模型或重试";

#[cfg(feature = "client")]
const MAX_TOKENS_TEST_CONNECTION: u32 = 256;
#[cfg(feature = "client")]
const MAX_TOKENS_TEST_CONNECTION_RETRY: u32 = 1024;
#[cfg(feature = "client")]
const MAX_TOKENS_MASCOT_INTERACT: u32 = 768;
#[cfg(feature = "client")]
const MAX_TOKENS_DIAGNOSE_ISSUE: u32 = 1536;
#[cfg(feature = "client")]
const MAX_TOKENS_SUGGEST_PEQ: u32 = 4096;

enum ParsedProviderText {
    Content {
        text: String,
        model_echo: Option<String>,
    },
    ReasoningBudgetExhausted {
        #[cfg_attr(not(feature = "client"), allow(dead_code))]
        model_echo: Option<String>,
    },
}

impl ParsedProviderText {
    fn into_content_result(self) -> Result<(String, Option<String>), AiError> {
        match self {
            Self::Content { text, model_echo } => Ok((text, model_echo)),
            Self::ReasoningBudgetExhausted { .. } => Err(AiError::ProtocolDecode {
                message: REASONING_BUDGET_EXHAUSTED_MESSAGE.to_owned(),
            }),
        }
    }
}

fn parse_openai_responses_detailed(body: &Value) -> Result<ParsedProviderText, AiError> {
    let model_echo = body
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    if let Some(direct) = body
        .get("output_text")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Ok(ParsedProviderText::Content {
            text: direct.to_owned(),
            model_echo,
        });
    }

    let is_incomplete_max_tokens = body.get("status").and_then(Value::as_str) == Some("incomplete")
        && body
            .get("incomplete_details")
            .and_then(|details| details.get("reason"))
            .and_then(Value::as_str)
            == Some("max_output_tokens");
    let usage_reasoning_tokens = body
        .get("usage")
        .and_then(|u| u.get("output_tokens_details"))
        .and_then(|d| d.get("reasoning_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);

    let Some(output_items) = body.get("output").and_then(Value::as_array) else {
        if is_incomplete_max_tokens || usage_reasoning_tokens > 0 {
            return Ok(ParsedProviderText::ReasoningBudgetExhausted { model_echo });
        }
        return Err(AiError::ProtocolDecode {
            message: "OpenAI Responses 响应缺少 output_text 与 output 数组".to_owned(),
        });
    };

    let mut joined = String::new();
    let mut has_reasoning_item = usage_reasoning_tokens > 0;
    for item in output_items {
        if item.get("type").and_then(Value::as_str) == Some("reasoning") {
            has_reasoning_item = true;
            continue;
        }
        if let Some(parts) = item.get("content").and_then(Value::as_array) {
            for part in parts {
                let part_type = part.get("type").and_then(Value::as_str);
                if matches!(part_type, Some("reasoning" | "thinking")) {
                    has_reasoning_item = true;
                    continue;
                }
                let is_text_part = matches!(part_type, None | Some("output_text" | "text"));
                if is_text_part
                    && let Some(text) = part.get("text").and_then(Value::as_str)
                    && !text.trim().is_empty()
                {
                    if !joined.is_empty() {
                        joined.push('\n');
                    }
                    joined.push_str(text);
                }
            }
        } else if let Some(text) = item.get("text").and_then(Value::as_str)
            && !text.trim().is_empty()
        {
            if !joined.is_empty() {
                joined.push('\n');
            }
            joined.push_str(text);
        }
    }

    if joined.trim().is_empty() {
        if has_reasoning_item || is_incomplete_max_tokens {
            return Ok(ParsedProviderText::ReasoningBudgetExhausted { model_echo });
        }
        return Err(AiError::ProtocolDecode {
            message: "OpenAI Responses 响应未包含非空输出文本".to_owned(),
        });
    }

    Ok(ParsedProviderText::Content {
        text: joined,
        model_echo,
    })
}

/// 从 `OpenAI` 新协议 `POST {base}/responses` JSON 响应中提取文本内容与回显模型名。
///
/// 同时支持顶层快捷字段 `output_text` 与标准 `output[].content[].text` 数组提取。
pub fn parse_openai_responses_content(body: &Value) -> Result<(String, Option<String>), AiError> {
    parse_openai_responses_detailed(body)?.into_content_result()
}

fn parse_openai_chat_detailed(body: &Value) -> Result<ParsedProviderText, AiError> {
    let model_echo = body
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let choice = body
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "OpenAI Chat 响应缺少 choices[0].message 字段".to_owned(),
        })?;
    let message = choice
        .get("message")
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "OpenAI Chat 响应缺少 choices[0].message 字段".to_owned(),
        })?;
    let finish_reason = choice.get("finish_reason").and_then(Value::as_str);

    let mut content_has_reasoning = false;
    let (content, has_content_field) = match message.get("content") {
        Some(Value::String(s)) => (s.clone(), true),
        Some(Value::Array(parts)) => {
            let mut joined = String::new();
            for part in parts {
                let part_type = part.get("type").and_then(Value::as_str);
                if matches!(part_type, Some("reasoning" | "thinking")) {
                    let has_text = part
                        .get("text")
                        .or_else(|| part.get("thinking"))
                        .or_else(|| part.get("reasoning"))
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.trim().is_empty());
                    if has_text {
                        content_has_reasoning = true;
                    }
                    continue;
                }
                if let Some(text) = part.get("text").and_then(Value::as_str) {
                    if !joined.is_empty() {
                        joined.push('\n');
                    }
                    joined.push_str(text);
                }
            }
            (joined, true)
        }
        None | Some(Value::Null) => (String::new(), false),
        _ => {
            return Err(AiError::ProtocolDecode {
                message: "OpenAI Chat 响应缺少文本内容".to_owned(),
            });
        }
    };

    let has_reasoning_field = message
        .get("reasoning_content")
        .or_else(|| message.get("reasoning"))
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty());
    let usage_reasoning_tokens = body
        .get("usage")
        .and_then(|u| u.get("completion_tokens_details"))
        .and_then(|d| d.get("reasoning_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let has_reasoning = content_has_reasoning || has_reasoning_field || usage_reasoning_tokens > 0;

    if content.trim().is_empty() {
        if has_reasoning || finish_reason == Some("length") {
            return Ok(ParsedProviderText::ReasoningBudgetExhausted { model_echo });
        }
        if !has_content_field {
            return Err(AiError::ProtocolDecode {
                message: "OpenAI Chat 响应缺少文本内容".to_owned(),
            });
        }
        return Err(AiError::ProtocolDecode {
            message: "OpenAI Chat 响应返回空内容".to_owned(),
        });
    }

    Ok(ParsedProviderText::Content {
        text: content,
        model_echo,
    })
}

/// 从 `OpenAI` 经典协议 `POST {base}/chat/completions` JSON 响应中提取文本内容与回显模型名。
pub fn parse_openai_chat_content(body: &Value) -> Result<(String, Option<String>), AiError> {
    parse_openai_chat_detailed(body)?.into_content_result()
}

fn parse_anthropic_messages_detailed(body: &Value) -> Result<ParsedProviderText, AiError> {
    let model_echo = body
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let blocks = body
        .get("content")
        .and_then(Value::as_array)
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "Anthropic 响应缺少 content 数组".to_owned(),
        })?;

    let mut joined = String::new();
    let mut has_thinking_block = false;
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(text) = block.get("text").and_then(Value::as_str) {
                    if !joined.is_empty() {
                        joined.push('\n');
                    }
                    joined.push_str(text);
                }
            }
            Some("thinking" | "redacted_thinking") => {
                has_thinking_block = true;
            }
            _ => {}
        }
    }

    if joined.trim().is_empty() {
        let hit_max_tokens = body.get("stop_reason").and_then(Value::as_str) == Some("max_tokens");
        if has_thinking_block || hit_max_tokens {
            return Ok(ParsedProviderText::ReasoningBudgetExhausted { model_echo });
        }
        return Err(AiError::ProtocolDecode {
            message: "Anthropic 响应未包含非空 text 块".to_owned(),
        });
    }

    Ok(ParsedProviderText::Content {
        text: joined,
        model_echo,
    })
}

/// 从 Anthropic `POST {base}/messages` JSON 响应中提取文本内容与回显模型名。
pub fn parse_anthropic_messages_content(body: &Value) -> Result<(String, Option<String>), AiError> {
    parse_anthropic_messages_detailed(body)?.into_content_result()
}

fn parse_google_gemini_detailed(body: &Value) -> Result<ParsedProviderText, AiError> {
    let model_echo = body
        .get("modelVersion")
        .or_else(|| body.get("model"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.strip_prefix("models/").unwrap_or(s).to_owned());

    let candidate = body
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "Google Gemini 响应缺少 candidates[0].content.parts 字段".to_owned(),
        })?;
    let finish_reason = candidate.get("finishReason").and_then(Value::as_str);
    let thoughts_token_count = body
        .get("usageMetadata")
        .and_then(|u| u.get("thoughtsTokenCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);

    let Some(parts) = candidate
        .get("content")
        .and_then(|content| content.get("parts"))
        .and_then(Value::as_array)
    else {
        if finish_reason == Some("MAX_TOKENS") || thoughts_token_count > 0 {
            return Ok(ParsedProviderText::ReasoningBudgetExhausted { model_echo });
        }
        return Err(AiError::ProtocolDecode {
            message: "Google Gemini 响应缺少 candidates[0].content.parts 字段".to_owned(),
        });
    };

    let mut answer_parts = String::new();
    let mut has_thought_parts = thoughts_token_count > 0;
    for part in parts {
        if let Some(text) = part.get("text").and_then(Value::as_str)
            && !text.trim().is_empty()
        {
            if part.get("thought").and_then(Value::as_bool) == Some(true) {
                has_thought_parts = true;
            } else {
                if !answer_parts.is_empty() {
                    answer_parts.push('\n');
                }
                answer_parts.push_str(text);
            }
        }
    }

    if answer_parts.trim().is_empty() {
        if has_thought_parts || finish_reason == Some("MAX_TOKENS") {
            return Ok(ParsedProviderText::ReasoningBudgetExhausted { model_echo });
        }
        return Err(AiError::ProtocolDecode {
            message: "Google Gemini 响应未包含非空文本内容".to_owned(),
        });
    }

    Ok(ParsedProviderText::Content {
        text: answer_parts,
        model_echo,
    })
}

/// 从 Google Gemini `POST {base}/models/{model}:generateContent` JSON 响应中提取文本内容与模型版本。
pub fn parse_google_gemini_content(body: &Value) -> Result<(String, Option<String>), AiError> {
    parse_google_gemini_detailed(body)?.into_content_result()
}

/// 从 `OpenAI` 兼容 `GET {base}/models` 响应解析可用模型列表。
pub fn parse_openai_models_list(body: &Value) -> Result<Vec<AiDiscoveredModel>, AiError> {
    let items = body
        .get("data")
        .or_else(|| body.get("models"))
        .and_then(Value::as_array)
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "OpenAI 模型列表响应缺少 data 数组".to_owned(),
        })?;

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let Some(raw_id) = item
            .get("id")
            .or_else(|| item.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if !seen.insert(raw_id.to_owned()) {
            continue;
        }
        let display_name = item
            .get("display_name")
            .or_else(|| item.get("displayName"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let owned_by = item
            .get("owned_by")
            .or_else(|| item.get("ownedBy"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        out.push(AiDiscoveredModel {
            id: raw_id.to_owned(),
            display_name,
            owned_by,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// 从 Anthropic `GET {base}/models` 响应解析可用模型列表。
pub fn parse_anthropic_models_list(body: &Value) -> Result<Vec<AiDiscoveredModel>, AiError> {
    let items =
        body.get("data")
            .and_then(Value::as_array)
            .ok_or_else(|| AiError::ProtocolDecode {
                message: "Anthropic 模型列表响应缺少 data 数组".to_owned(),
            })?;

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let Some(raw_id) = item
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if !seen.insert(raw_id.to_owned()) {
            continue;
        }
        let display_name = item
            .get("display_name")
            .or_else(|| item.get("displayName"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        out.push(AiDiscoveredModel {
            id: raw_id.to_owned(),
            display_name,
            owned_by: Some("anthropic".to_owned()),
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// 从 Google Gemini `GET {base}/models` 响应解析可用模型列表：
/// 严格过滤 `supportedGenerationMethods` 包含 `generateContent` 的条目并剥离 `models/` 前缀。
pub fn parse_google_gemini_models_list(body: &Value) -> Result<Vec<AiDiscoveredModel>, AiError> {
    let items = body
        .get("models")
        .and_then(Value::as_array)
        .ok_or_else(|| AiError::ProtocolDecode {
            message: "Google Gemini 模型列表响应缺少 models 数组".to_owned(),
        })?;

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        let supports_generate = item
            .get("supportedGenerationMethods")
            .and_then(Value::as_array)
            .is_some_and(|methods| {
                methods
                    .iter()
                    .any(|m| m.as_str() == Some("generateContent"))
            });
        if !supports_generate {
            continue;
        }
        let Some(raw_name) = item
            .get("name")
            .or_else(|| item.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let stripped = raw_name.strip_prefix("models/").unwrap_or(raw_name).trim();
        if stripped.is_empty() || !seen.insert(stripped.to_owned()) {
            continue;
        }
        let display_name = item
            .get("displayName")
            .or_else(|| item.get("display_name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        out.push(AiDiscoveredModel {
            id: stripped.to_owned(),
            display_name,
            owned_by: Some("google".to_owned()),
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// 构造 `OpenAI Responses API` 请求体（供单测与 HTTP 客户端共享）。
pub fn build_openai_responses_payload(
    model: &str,
    system: &str,
    user: &str,
    max_tokens: u32,
    temperature: f32,
    enforce_json_format: bool,
) -> Value {
    if enforce_json_format {
        serde_json::json!({
            "model": model,
            "instructions": system,
            "input": user,
            "temperature": temperature,
            "max_output_tokens": max_tokens,
            "text": { "format": { "type": "json_object" } }
        })
    } else {
        serde_json::json!({
            "model": model,
            "instructions": system,
            "input": user,
            "max_output_tokens": max_tokens
        })
    }
}

/// 构造 `Google Gemini` `generateContent` 请求体（供单测与 HTTP 客户端共享）。
pub fn build_google_gemini_payload(
    system: &str,
    user: &str,
    max_tokens: u32,
    temperature: f32,
) -> Value {
    serde_json::json!({
        "systemInstruction": {
            "parts": [{ "text": system }]
        },
        "contents": [
            {
                "role": "user",
                "parts": [{ "text": user }]
            }
        ],
        "generationConfig": {
            "temperature": temperature,
            "maxOutputTokens": max_tokens,
            "responseMimeType": "application/json"
        }
    })
}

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
            '{' => {
                if depth == 0 {
                    start_byte = Some(byte_idx);
                }
                depth += 1;
            }
            '}' if depth > 0 => {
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

#[cfg(feature = "client")]
fn build_mascot_prompts(req: &AiMascotRequest) -> (String, String) {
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
            "muted": req.context.muted,
            "eqPreset": req.context.eq_preset,
            "localHour": req.context.local_hour,
            "locale": req.context.locale,
        }
    })
    .to_string();
    (system, user)
}

#[cfg(feature = "client")]
fn build_peq_prompts(req: &AiPeqRequest) -> (String, String) {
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

#[cfg(feature = "client")]
fn build_diagnostic_prompts(req: &AiDiagnosticRequest) -> (String, String) {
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
            "muted": req.context.muted,
            "eqPreset": req.context.eq_preset,
            "firmwareTrack": req.context.firmware_track,
            "locale": req.context.locale,
        }
    })
    .to_string();
    (system, user)
}

// ============================================================================
// 4 大远端 HTTP Provider 实现（`client` feature 可选启用，`reqwest` + `rustls`）
// ============================================================================

/// 1. `OpenAI` 新协议 Responses API Provider（`POST {base}/responses`, `GET {base}/models`）。
#[cfg(feature = "client")]
pub struct OpenAiResponsesProvider {
    client: reqwest::Client,
    base_url: String,
    model: String,
    timeout_ms: u64,
    api_key: AiSecretKey,
}

#[cfg(feature = "client")]
impl std::fmt::Debug for OpenAiResponsesProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiResponsesProvider")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("timeout_ms", &self.timeout_ms)
            .field("api_key", &self.api_key)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "client")]
impl OpenAiResponsesProvider {
    pub fn from_profile(profile: &AiModelProfile) -> Result<Self, AiError> {
        profile.validate_for_remote_call()?;
        Self::new_unchecked(profile)
    }

    pub fn from_profile_for_discovery(profile: &AiModelProfile) -> Result<Self, AiError> {
        profile.validate_for_model_discovery()?;
        Self::new_unchecked(profile)
    }

    fn new_unchecked(profile: &AiModelProfile) -> Result<Self, AiError> {
        let client = build_http_client(profile.timeout_ms)?;
        Ok(Self {
            client,
            base_url: profile.base_url.trim().trim_end_matches('/').to_owned(),
            model: profile.model.trim().to_owned(),
            timeout_ms: profile.timeout_ms,
            api_key: profile.api_key.clone(),
        })
    }

    fn responses_url(&self) -> String {
        if self.base_url.ends_with("/responses") {
            self.base_url.clone()
        } else {
            format!("{}/responses", self.base_url)
        }
    }

    fn models_url(&self) -> String {
        let root = self
            .base_url
            .strip_suffix("/responses")
            .unwrap_or(&self.base_url);
        format!("{root}/models")
    }

    async fn complete_json_detailed(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<ParsedProviderText, AiError> {
        let url = self.responses_url();
        let body_with_format = build_openai_responses_payload(
            &self.model,
            system,
            user,
            max_tokens,
            temperature,
            true,
        );

        match self.post_json(&url, &body_with_format).await {
            Ok(val) => parse_openai_responses_detailed(&val),
            Err(AiError::HttpStatus {
                status: 400,
                ref body_preview,
            }) if body_preview.to_ascii_lowercase().contains("format")
                || body_preview.to_ascii_lowercase().contains("temperature") =>
            {
                let body_plain = build_openai_responses_payload(
                    &self.model,
                    system,
                    user,
                    max_tokens,
                    temperature,
                    false,
                );
                let val = self.post_json(&url, &body_plain).await?;
                parse_openai_responses_detailed(&val)
            }
            Err(err) => Err(err),
        }
    }

    async fn complete_json(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<(String, Option<String>), AiError> {
        self.complete_json_detailed(system, user, max_tokens, temperature)
            .await?
            .into_content_result()
    }

    async fn post_json(&self, url: &str, payload: &Value) -> Result<Value, AiError> {
        let mut req = self.client.post(url).json(payload);
        if !self.api_key.is_empty() {
            req = req.bearer_auth(self.api_key.expose());
        }
        send_and_decode_json(req, self.timeout_ms).await
    }
}

#[cfg(feature = "client")]
impl AiProvider for OpenAiResponsesProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::OpenAiResponses
    }

    fn mascot_interact<'a>(
        &'a self,
        req: &'a AiMascotRequest,
    ) -> BoxFuture<'a, Result<AiMascotReply, AiError>> {
        Box::pin(async move {
            let (system, user) = build_mascot_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_MASCOT_INTERACT, 0.7)
                .await?;
            parse_mascot_json(&content, AiReplySource::RemoteLlm)
        })
    }

    fn suggest_peq<'a>(
        &'a self,
        req: &'a AiPeqRequest,
    ) -> BoxFuture<'a, Result<AiPeqSuggestion, AiError>> {
        Box::pin(async move {
            let (system, user) = build_peq_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_SUGGEST_PEQ, 0.35)
                .await?;
            parse_peq_json_with_limit(
                &content,
                AiReplySource::RemoteLlm,
                req.context.resolved_max_peq_bands(),
            )
        })
    }

    fn diagnose_issue<'a>(
        &'a self,
        req: &'a AiDiagnosticRequest,
    ) -> BoxFuture<'a, Result<AiDiagnosticAdvice, AiError>> {
        Box::pin(async move {
            let (system, user) = build_diagnostic_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_DIAGNOSE_ISSUE, 0.2)
                .await?;
            parse_diagnostic_json(&content, AiReplySource::RemoteLlm)
        })
    }

    fn test_connection(&self) -> BoxFuture<'_, Result<AiConnectionTestResult, AiError>> {
        Box::pin(async move {
            let started = Instant::now();
            let (model_echo, reasoning_model) = match self
                .complete_json_detailed(
                    "Return strictly JSON {\"ok\":true}.",
                    "ping",
                    MAX_TOKENS_TEST_CONNECTION,
                    0.0,
                )
                .await?
            {
                ParsedProviderText::Content { model_echo, .. } => (model_echo, false),
                ParsedProviderText::ReasoningBudgetExhausted { model_echo } => match self
                    .complete_json_detailed(
                        "Return strictly JSON {\"ok\":true}.",
                        "ping",
                        MAX_TOKENS_TEST_CONNECTION_RETRY,
                        0.0,
                    )
                    .await
                {
                    Ok(ParsedProviderText::Content {
                        model_echo: retry_echo,
                        ..
                    }) => (retry_echo.or(model_echo), false),
                    Ok(ParsedProviderText::ReasoningBudgetExhausted {
                        model_echo: retry_echo,
                    }) => (retry_echo.or(model_echo), true),
                    Err(_) => (model_echo, true),
                },
            };
            let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            Ok(AiConnectionTestResult {
                ok: true,
                latency_ms,
                model_echo: model_echo.or_else(|| Some(self.model.clone())),
                message: if reasoning_model {
                    "OpenAI Responses 服务连接正常（检测到思考型模型响应）。".to_owned()
                } else {
                    "OpenAI Responses 服务连接正常。".to_owned()
                },
            })
        })
    }

    fn list_models(&self) -> BoxFuture<'_, Result<AiModelDiscoveryResult, AiError>> {
        Box::pin(async move {
            let url = self.models_url();
            let mut req = self.client.get(&url);
            if !self.api_key.is_empty() {
                req = req.bearer_auth(self.api_key.expose());
            }
            let val = send_and_decode_json(req, self.timeout_ms).await?;
            let models = parse_openai_models_list(&val)?;
            Ok(AiModelDiscoveryResult {
                provider_kind: AiProviderKind::OpenAiResponses,
                base_url: self.base_url.clone(),
                models,
            })
        })
    }
}

/// 2. `OpenAI` 经典协议 Chat Completions Provider（`POST {base}/chat/completions`, `GET {base}/models`）。
#[cfg(feature = "client")]
pub struct OpenAiChatCompletionsProvider {
    client: reqwest::Client,
    base_url: String,
    model: String,
    timeout_ms: u64,
    api_key: AiSecretKey,
}

#[cfg(feature = "client")]
impl std::fmt::Debug for OpenAiChatCompletionsProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiChatCompletionsProvider")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("timeout_ms", &self.timeout_ms)
            .field("api_key", &self.api_key)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "client")]
impl OpenAiChatCompletionsProvider {
    pub fn from_profile(profile: &AiModelProfile) -> Result<Self, AiError> {
        profile.validate_for_remote_call()?;
        Self::new_unchecked(profile)
    }

    pub fn from_profile_for_discovery(profile: &AiModelProfile) -> Result<Self, AiError> {
        profile.validate_for_model_discovery()?;
        Self::new_unchecked(profile)
    }

    fn new_unchecked(profile: &AiModelProfile) -> Result<Self, AiError> {
        let client = build_http_client(profile.timeout_ms)?;
        Ok(Self {
            client,
            base_url: profile.base_url.trim().trim_end_matches('/').to_owned(),
            model: profile.model.trim().to_owned(),
            timeout_ms: profile.timeout_ms,
            api_key: profile.api_key.clone(),
        })
    }

    fn chat_url(&self) -> String {
        if self.base_url.ends_with("/chat/completions") {
            self.base_url.clone()
        } else {
            format!("{}/chat/completions", self.base_url)
        }
    }

    fn models_url(&self) -> String {
        let root = self
            .base_url
            .strip_suffix("/chat/completions")
            .unwrap_or(&self.base_url);
        format!("{root}/models")
    }

    async fn complete_json_detailed(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<ParsedProviderText, AiError> {
        let url = self.chat_url();
        let body_with_format = serde_json::json!({
            "model": self.model,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user }
            ],
            "temperature": temperature,
            "max_tokens": max_tokens,
            "response_format": { "type": "json_object" }
        });

        match self.post_chat(&url, &body_with_format).await {
            Ok(val) => parse_openai_chat_detailed(&val),
            Err(AiError::HttpStatus {
                status: 400,
                ref body_preview,
            }) if body_preview
                .to_ascii_lowercase()
                .contains("response_format") =>
            {
                let body_plain = serde_json::json!({
                    "model": self.model,
                    "messages": [
                        { "role": "system", "content": system },
                        { "role": "user", "content": user }
                    ],
                    "temperature": temperature,
                    "max_tokens": max_tokens
                });
                let val = self.post_chat(&url, &body_plain).await?;
                parse_openai_chat_detailed(&val)
            }
            Err(err) => Err(err),
        }
    }

    async fn complete_json(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<(String, Option<String>), AiError> {
        self.complete_json_detailed(system, user, max_tokens, temperature)
            .await?
            .into_content_result()
    }

    async fn post_chat(&self, url: &str, payload: &Value) -> Result<Value, AiError> {
        let mut req = self.client.post(url).json(payload);
        if !self.api_key.is_empty() {
            req = req.bearer_auth(self.api_key.expose());
        }
        send_and_decode_json(req, self.timeout_ms).await
    }
}

#[cfg(feature = "client")]
impl AiProvider for OpenAiChatCompletionsProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::OpenAiChatCompletions
    }

    fn mascot_interact<'a>(
        &'a self,
        req: &'a AiMascotRequest,
    ) -> BoxFuture<'a, Result<AiMascotReply, AiError>> {
        Box::pin(async move {
            let (system, user) = build_mascot_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_MASCOT_INTERACT, 0.7)
                .await?;
            parse_mascot_json(&content, AiReplySource::RemoteLlm)
        })
    }

    fn suggest_peq<'a>(
        &'a self,
        req: &'a AiPeqRequest,
    ) -> BoxFuture<'a, Result<AiPeqSuggestion, AiError>> {
        Box::pin(async move {
            let (system, user) = build_peq_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_SUGGEST_PEQ, 0.35)
                .await?;
            parse_peq_json_with_limit(
                &content,
                AiReplySource::RemoteLlm,
                req.context.resolved_max_peq_bands(),
            )
        })
    }

    fn diagnose_issue<'a>(
        &'a self,
        req: &'a AiDiagnosticRequest,
    ) -> BoxFuture<'a, Result<AiDiagnosticAdvice, AiError>> {
        Box::pin(async move {
            let (system, user) = build_diagnostic_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_DIAGNOSE_ISSUE, 0.2)
                .await?;
            parse_diagnostic_json(&content, AiReplySource::RemoteLlm)
        })
    }

    fn test_connection(&self) -> BoxFuture<'_, Result<AiConnectionTestResult, AiError>> {
        Box::pin(async move {
            let started = Instant::now();
            let (model_echo, reasoning_model) = match self
                .complete_json_detailed(
                    "Return strictly JSON {\"ok\":true}.",
                    "ping",
                    MAX_TOKENS_TEST_CONNECTION,
                    0.0,
                )
                .await?
            {
                ParsedProviderText::Content { model_echo, .. } => (model_echo, false),
                ParsedProviderText::ReasoningBudgetExhausted { model_echo } => match self
                    .complete_json_detailed(
                        "Return strictly JSON {\"ok\":true}.",
                        "ping",
                        MAX_TOKENS_TEST_CONNECTION_RETRY,
                        0.0,
                    )
                    .await
                {
                    Ok(ParsedProviderText::Content {
                        model_echo: retry_echo,
                        ..
                    }) => (retry_echo.or(model_echo), false),
                    Ok(ParsedProviderText::ReasoningBudgetExhausted {
                        model_echo: retry_echo,
                    }) => (retry_echo.or(model_echo), true),
                    Err(_) => (model_echo, true),
                },
            };
            let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            Ok(AiConnectionTestResult {
                ok: true,
                latency_ms,
                model_echo: model_echo.or_else(|| Some(self.model.clone())),
                message: if reasoning_model {
                    "OpenAI Chat 兼容服务连接正常（检测到思考型模型响应）。".to_owned()
                } else {
                    "OpenAI Chat 兼容服务连接正常。".to_owned()
                },
            })
        })
    }

    fn list_models(&self) -> BoxFuture<'_, Result<AiModelDiscoveryResult, AiError>> {
        Box::pin(async move {
            let url = self.models_url();
            let mut req = self.client.get(&url);
            if !self.api_key.is_empty() {
                req = req.bearer_auth(self.api_key.expose());
            }
            let val = send_and_decode_json(req, self.timeout_ms).await?;
            let models = parse_openai_models_list(&val)?;
            Ok(AiModelDiscoveryResult {
                provider_kind: AiProviderKind::OpenAiChatCompletions,
                base_url: self.base_url.clone(),
                models,
            })
        })
    }
}

/// 3. Anthropic Claude Messages API Provider（`POST {base}/messages`, `GET {base}/models`）。
#[cfg(feature = "client")]
pub struct AnthropicMessagesProvider {
    client: reqwest::Client,
    base_url: String,
    model: String,
    timeout_ms: u64,
    api_key: AiSecretKey,
}

#[cfg(feature = "client")]
impl std::fmt::Debug for AnthropicMessagesProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnthropicMessagesProvider")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("timeout_ms", &self.timeout_ms)
            .field("api_key", &self.api_key)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "client")]
impl AnthropicMessagesProvider {
    pub fn from_profile(profile: &AiModelProfile) -> Result<Self, AiError> {
        profile.validate_for_remote_call()?;
        Self::new_unchecked(profile)
    }

    pub fn from_profile_for_discovery(profile: &AiModelProfile) -> Result<Self, AiError> {
        profile.validate_for_model_discovery()?;
        Self::new_unchecked(profile)
    }

    fn new_unchecked(profile: &AiModelProfile) -> Result<Self, AiError> {
        let client = build_http_client(profile.timeout_ms)?;
        Ok(Self {
            client,
            base_url: profile.base_url.trim().trim_end_matches('/').to_owned(),
            model: profile.model.trim().to_owned(),
            timeout_ms: profile.timeout_ms,
            api_key: profile.api_key.clone(),
        })
    }

    fn messages_url(&self) -> String {
        if self.base_url.ends_with("/messages") {
            self.base_url.clone()
        } else if self.base_url.ends_with("/v1") {
            format!("{}/messages", self.base_url)
        } else {
            format!("{}/v1/messages", self.base_url)
        }
    }

    fn models_url(&self) -> String {
        if let Some(root) = self.base_url.strip_suffix("/messages") {
            format!("{root}/models")
        } else if self.base_url.ends_with("/v1") {
            format!("{}/models", self.base_url)
        } else {
            format!("{}/v1/models", self.base_url)
        }
    }

    async fn complete_json_detailed(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<ParsedProviderText, AiError> {
        let url = self.messages_url();
        let payload = serde_json::json!({
            "model": self.model,
            "max_tokens": max_tokens,
            "temperature": temperature,
            "system": system,
            "messages": [
                { "role": "user", "content": user }
            ]
        });

        let mut req = self
            .client
            .post(&url)
            .header("anthropic-version", ANTHROPIC_API_VERSION)
            .json(&payload);
        if !self.api_key.is_empty() {
            req = req.header("x-api-key", self.api_key.expose());
        }

        let val = send_and_decode_json(req, self.timeout_ms).await?;
        parse_anthropic_messages_detailed(&val)
    }

    async fn complete_json(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<(String, Option<String>), AiError> {
        self.complete_json_detailed(system, user, max_tokens, temperature)
            .await?
            .into_content_result()
    }
}

#[cfg(feature = "client")]
impl AiProvider for AnthropicMessagesProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::AnthropicMessages
    }

    fn mascot_interact<'a>(
        &'a self,
        req: &'a AiMascotRequest,
    ) -> BoxFuture<'a, Result<AiMascotReply, AiError>> {
        Box::pin(async move {
            let (system, user) = build_mascot_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_MASCOT_INTERACT, 0.7)
                .await?;
            parse_mascot_json(&content, AiReplySource::RemoteLlm)
        })
    }

    fn suggest_peq<'a>(
        &'a self,
        req: &'a AiPeqRequest,
    ) -> BoxFuture<'a, Result<AiPeqSuggestion, AiError>> {
        Box::pin(async move {
            let (system, user) = build_peq_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_SUGGEST_PEQ, 0.35)
                .await?;
            parse_peq_json_with_limit(
                &content,
                AiReplySource::RemoteLlm,
                req.context.resolved_max_peq_bands(),
            )
        })
    }

    fn diagnose_issue<'a>(
        &'a self,
        req: &'a AiDiagnosticRequest,
    ) -> BoxFuture<'a, Result<AiDiagnosticAdvice, AiError>> {
        Box::pin(async move {
            let (system, user) = build_diagnostic_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_DIAGNOSE_ISSUE, 0.2)
                .await?;
            parse_diagnostic_json(&content, AiReplySource::RemoteLlm)
        })
    }

    fn test_connection(&self) -> BoxFuture<'_, Result<AiConnectionTestResult, AiError>> {
        Box::pin(async move {
            let started = Instant::now();
            let (model_echo, reasoning_model) = match self
                .complete_json_detailed(
                    "Return strictly JSON {\"ok\":true}.",
                    "ping",
                    MAX_TOKENS_TEST_CONNECTION,
                    0.0,
                )
                .await?
            {
                ParsedProviderText::Content { model_echo, .. } => (model_echo, false),
                ParsedProviderText::ReasoningBudgetExhausted { model_echo } => match self
                    .complete_json_detailed(
                        "Return strictly JSON {\"ok\":true}.",
                        "ping",
                        MAX_TOKENS_TEST_CONNECTION_RETRY,
                        0.0,
                    )
                    .await
                {
                    Ok(ParsedProviderText::Content {
                        model_echo: retry_echo,
                        ..
                    }) => (retry_echo.or(model_echo), false),
                    Ok(ParsedProviderText::ReasoningBudgetExhausted {
                        model_echo: retry_echo,
                    }) => (retry_echo.or(model_echo), true),
                    Err(_) => (model_echo, true),
                },
            };
            let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            Ok(AiConnectionTestResult {
                ok: true,
                latency_ms,
                model_echo: model_echo.or_else(|| Some(self.model.clone())),
                message: if reasoning_model {
                    "Anthropic 服务连接正常（检测到思考型模型响应）。".to_owned()
                } else {
                    "Anthropic 服务连接正常。".to_owned()
                },
            })
        })
    }

    fn list_models(&self) -> BoxFuture<'_, Result<AiModelDiscoveryResult, AiError>> {
        Box::pin(async move {
            let url = self.models_url();
            let mut req = self
                .client
                .get(&url)
                .header("anthropic-version", ANTHROPIC_API_VERSION);
            if !self.api_key.is_empty() {
                req = req.header("x-api-key", self.api_key.expose());
            }
            let val = send_and_decode_json(req, self.timeout_ms).await?;
            let models = parse_anthropic_models_list(&val)?;
            Ok(AiModelDiscoveryResult {
                provider_kind: AiProviderKind::AnthropicMessages,
                base_url: self.base_url.clone(),
                models,
            })
        })
    }
}

/// 4. Google Gemini API Provider（`POST {base}/models/{model}:generateContent`, `GET {base}/models`）。
///
/// 安全红线：API Key 严格通过 `x-goog-api-key` HTTP Header 发送，绝不拼入 URL query string。
#[cfg(feature = "client")]
pub struct GoogleGeminiProvider {
    client: reqwest::Client,
    base_url: String,
    model: String,
    timeout_ms: u64,
    api_key: AiSecretKey,
}

#[cfg(feature = "client")]
impl std::fmt::Debug for GoogleGeminiProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GoogleGeminiProvider")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("timeout_ms", &self.timeout_ms)
            .field("api_key", &self.api_key)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "client")]
impl GoogleGeminiProvider {
    pub fn from_profile(profile: &AiModelProfile) -> Result<Self, AiError> {
        profile.validate_for_remote_call()?;
        Self::new_unchecked(profile)
    }

    pub fn from_profile_for_discovery(profile: &AiModelProfile) -> Result<Self, AiError> {
        profile.validate_for_model_discovery()?;
        Self::new_unchecked(profile)
    }

    fn new_unchecked(profile: &AiModelProfile) -> Result<Self, AiError> {
        let client = build_http_client(profile.timeout_ms)?;
        Ok(Self {
            client,
            base_url: profile.base_url.trim().trim_end_matches('/').to_owned(),
            model: profile
                .model
                .trim()
                .strip_prefix("models/")
                .unwrap_or(profile.model.trim())
                .to_owned(),
            timeout_ms: profile.timeout_ms,
            api_key: profile.api_key.clone(),
        })
    }

    fn generate_content_url(&self) -> String {
        let root = self
            .base_url
            .strip_suffix("/models")
            .unwrap_or(&self.base_url);
        format!("{root}/models/{}:generateContent", self.model)
    }

    fn models_url(&self) -> String {
        if self.base_url.ends_with("/models") {
            self.base_url.clone()
        } else {
            format!("{}/models", self.base_url)
        }
    }

    async fn complete_json_detailed(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<ParsedProviderText, AiError> {
        let url = self.generate_content_url();
        let payload = build_google_gemini_payload(system, user, max_tokens, temperature);
        let mut req = self.client.post(&url).json(&payload);
        if !self.api_key.is_empty() {
            // 严禁把 API Key 放入 query string，防止代理/服务端访问日志泄漏密钥。
            req = req.header("x-goog-api-key", self.api_key.expose());
        }
        let val = send_and_decode_json(req, self.timeout_ms).await?;
        parse_google_gemini_detailed(&val)
    }

    async fn complete_json(
        &self,
        system: &str,
        user: &str,
        max_tokens: u32,
        temperature: f32,
    ) -> Result<(String, Option<String>), AiError> {
        self.complete_json_detailed(system, user, max_tokens, temperature)
            .await?
            .into_content_result()
    }
}

#[cfg(feature = "client")]
impl AiProvider for GoogleGeminiProvider {
    fn kind(&self) -> AiProviderKind {
        AiProviderKind::GoogleGemini
    }

    fn mascot_interact<'a>(
        &'a self,
        req: &'a AiMascotRequest,
    ) -> BoxFuture<'a, Result<AiMascotReply, AiError>> {
        Box::pin(async move {
            let (system, user) = build_mascot_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_MASCOT_INTERACT, 0.7)
                .await?;
            parse_mascot_json(&content, AiReplySource::RemoteLlm)
        })
    }

    fn suggest_peq<'a>(
        &'a self,
        req: &'a AiPeqRequest,
    ) -> BoxFuture<'a, Result<AiPeqSuggestion, AiError>> {
        Box::pin(async move {
            let (system, user) = build_peq_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_SUGGEST_PEQ, 0.35)
                .await?;
            parse_peq_json_with_limit(
                &content,
                AiReplySource::RemoteLlm,
                req.context.resolved_max_peq_bands(),
            )
        })
    }

    fn diagnose_issue<'a>(
        &'a self,
        req: &'a AiDiagnosticRequest,
    ) -> BoxFuture<'a, Result<AiDiagnosticAdvice, AiError>> {
        Box::pin(async move {
            let (system, user) = build_diagnostic_prompts(req);
            let (content, _) = self
                .complete_json(&system, &user, MAX_TOKENS_DIAGNOSE_ISSUE, 0.2)
                .await?;
            parse_diagnostic_json(&content, AiReplySource::RemoteLlm)
        })
    }

    fn test_connection(&self) -> BoxFuture<'_, Result<AiConnectionTestResult, AiError>> {
        Box::pin(async move {
            let started = Instant::now();
            let (model_echo, reasoning_model) = match self
                .complete_json_detailed(
                    "Return strictly JSON {\"ok\":true}.",
                    "ping",
                    MAX_TOKENS_TEST_CONNECTION,
                    0.0,
                )
                .await?
            {
                ParsedProviderText::Content { model_echo, .. } => (model_echo, false),
                ParsedProviderText::ReasoningBudgetExhausted { model_echo } => match self
                    .complete_json_detailed(
                        "Return strictly JSON {\"ok\":true}.",
                        "ping",
                        MAX_TOKENS_TEST_CONNECTION_RETRY,
                        0.0,
                    )
                    .await
                {
                    Ok(ParsedProviderText::Content {
                        model_echo: retry_echo,
                        ..
                    }) => (retry_echo.or(model_echo), false),
                    Ok(ParsedProviderText::ReasoningBudgetExhausted {
                        model_echo: retry_echo,
                    }) => (retry_echo.or(model_echo), true),
                    Err(_) => (model_echo, true),
                },
            };
            let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            Ok(AiConnectionTestResult {
                ok: true,
                latency_ms,
                model_echo: model_echo.or_else(|| Some(self.model.clone())),
                message: if reasoning_model {
                    "Google Gemini 服务连接正常（检测到思考型模型响应）。".to_owned()
                } else {
                    "Google Gemini 服务连接正常。".to_owned()
                },
            })
        })
    }

    fn list_models(&self) -> BoxFuture<'_, Result<AiModelDiscoveryResult, AiError>> {
        Box::pin(async move {
            let url = self.models_url();
            let mut req = self.client.get(&url);
            if !self.api_key.is_empty() {
                req = req.header("x-goog-api-key", self.api_key.expose());
            }
            let val = send_and_decode_json(req, self.timeout_ms).await?;
            let models = parse_google_gemini_models_list(&val)?;
            Ok(AiModelDiscoveryResult {
                provider_kind: AiProviderKind::GoogleGemini,
                base_url: self.base_url.clone(),
                models,
            })
        })
    }
}

#[cfg(all(feature = "client", any(target_os = "android", test)))]
fn build_webpki_rustls_config() -> Result<rustls::ClientConfig, AiError> {
    let provider = rustls::crypto::CryptoProvider::get_default()
        .cloned()
        .unwrap_or_else(|| std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider()));
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let mut tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|err| AiError::ClientBuild {
            message: format!("初始化 rustls TLS 协议版本失败：{err}"),
        })?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.enable_sni = true;
    tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(tls)
}

#[cfg(all(feature = "client", target_os = "android"))]
fn configure_platform_tls(
    builder: reqwest::ClientBuilder,
) -> Result<reqwest::ClientBuilder, AiError> {
    let tls = build_webpki_rustls_config()?;
    Ok(builder.tls_backend_preconfigured(tls))
}

#[cfg(all(feature = "client", not(target_os = "android")))]
#[allow(clippy::unnecessary_wraps)]
fn configure_platform_tls(
    builder: reqwest::ClientBuilder,
) -> Result<reqwest::ClientBuilder, AiError> {
    Ok(builder)
}

#[cfg(feature = "client")]
fn build_http_client(timeout_ms: u64) -> Result<reqwest::Client, AiError> {
    let total_timeout = Duration::from_millis(timeout_ms);
    let connect_timeout = Duration::from_millis(timeout_ms.min(10_000));
    // 禁止自动跟随 HTTP 重定向，防止 `Authorization` / `x-api-key` / `x-goog-api-key` 跨主机泄漏；
    // Android 端经 `configure_platform_tls` 绑定 `webpki-roots` 根证书避免 `rustls-platform-verifier` 未初始化 panic。
    configure_platform_tls(
        reqwest::Client::builder()
            .connect_timeout(connect_timeout)
            .timeout(total_timeout)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(DEFAULT_USER_AGENT),
    )?
    .build()
    .map_err(|err| AiError::ClientBuild {
        message: err.to_string(),
    })
}

#[cfg(feature = "client")]
async fn send_and_decode_json(
    req: reqwest::RequestBuilder,
    timeout_ms: u64,
) -> Result<Value, AiError> {
    let response = req.send().await.map_err(|err| {
        if err.is_timeout() {
            AiError::Timeout { timeout_ms }
        } else {
            AiError::Transport {
                message: err.without_url().to_string(),
            }
        }
    })?;

    let status = response.status();
    let body_text = response.text().await.map_err(|err| {
        if err.is_timeout() {
            AiError::Timeout { timeout_ms }
        } else {
            AiError::Transport {
                message: err.to_string(),
            }
        }
    })?;

    if !status.is_success() {
        let preview = sanitize_consumer_text(&body_text, MAX_ERROR_BODY_PREVIEW_CHARS);
        return Err(AiError::HttpStatus {
            status: status.as_u16(),
            body_preview: preview,
        });
    }

    serde_json::from_str::<Value>(&body_text).map_err(|err| AiError::ProtocolDecode {
        message: format!("响应体不是合法 JSON：{err}"),
    })
}

// ============================================================================
// 离线引擎辅助函数
// ============================================================================

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

fn pick_non_repeating(candidates: &[String], recent: &[String], seed: usize) -> String {
    if candidates.is_empty() {
        return "正在安静陪伴监听中。".to_owned();
    }
    let len = candidates.len();
    for offset in 0..len {
        let idx = (seed + offset) % len;
        let candidate = &candidates[idx];
        if !recent.iter().any(|prev| prev.trim() == candidate.trim()) {
            return candidate.clone();
        }
    }
    candidates[seed % len].clone()
}

fn extract_frequency_directive(lower_prompt: &str) -> Option<(u16, bool)> {
    let bytes = lower_prompt.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let num_str = &lower_prompt[start..i];
            let rest = lower_prompt[i..].trim_start();
            let multiplier = if rest.starts_with("khz") {
                Some(1_000.0)
            } else if rest.starts_with("hz") {
                Some(1.0)
            } else {
                None
            };
            if let (Some(mult), Ok(parsed)) = (multiplier, num_str.parse::<f64>()) {
                let hz = parsed * mult;
                if (20.0..=20_000.0).contains(&hz) {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let freq_u16 = hz.round() as u16;
                    let is_cut = contains_any(
                        lower_prompt,
                        &[
                            "减", "削", "降", "收", "去", "cut", "reduce", "trim", "lower",
                        ],
                    );
                    return Some((freq_u16, is_cut));
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn find_nearest_band_mut(
    bands: &mut [AiPeqBandProposal],
    target_hz: u16,
) -> Option<&mut AiPeqBandProposal> {
    let target_log = f64::from(target_hz).ln();
    bands.iter_mut().min_by(|a, b| {
        let da = (f64::from(a.freq_hz).ln() - target_log).abs();
        let db = (f64::from(b.freq_hz).ln() - target_log).abs();
        da.total_cmp(&db)
    })
}

#[cfg(all(test, feature = "client"))]
mod android_tls_tests {
    use super::*;

    #[test]
    fn webpki_android_tls_config_builds_ai_http_client_cleanly() {
        let tls =
            build_webpki_rustls_config().expect("构建 AI Android webpki-roots TLS 配置不应失败");
        assert!(tls.enable_sni, "应启用 TLS SNI");
        assert_eq!(
            tls.alpn_protocols,
            vec![b"h2".to_vec(), b"http/1.1".to_vec()],
            "应保留 HTTP/2 与 HTTP/1.1 ALPN 协商"
        );
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(DEFAULT_USER_AGENT)
            .tls_backend_preconfigured(tls)
            .build();
        assert!(
            client.is_ok(),
            "预配置 webpki-roots rustls 后端应无 panic 且成功构建 AI reqwest::Client"
        );
    }
}
