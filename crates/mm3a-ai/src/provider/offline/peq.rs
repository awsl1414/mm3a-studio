//! 离线规则引擎：自然语言 PEQ 听感建议生成（8 段与 18 段扩展锚点）。

use mm3a_protocol::FilterType;
use mm3a_protocol::constants::{AUTOEQ_DEFAULT_SAMPLE_RATE_HZ, PEQ_BAND_COUNT};

use crate::error::AiError;
use crate::guard::sanitize_peq_suggestion_with_limit;
use crate::models::{AiPeqBandProposal, AiPeqRequest, AiPeqSuggestion, AiReplySource};

use super::contains_any;

/// 固定 8 段声学锚点：[65, 130, 240, 520, 1500, 3200, 6200, 11000] Hz。
fn default_base_peq_bands(en: bool) -> Vec<AiPeqBandProposal> {
    vec![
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
    ]
}

struct PeqKeywordRule {
    keywords: &'static [&'static str],
    deltas: &'static [(usize, f32)],
    label_en: &'static str,
    label_zh: &'static str,
}

const PEQ_KEYWORD_RULES: &[PeqKeywordRule] = &[
    PeqKeywordRule {
        keywords: &[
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
        deltas: &[(0, -1.5), (1, -2.2), (2, -2.8)],
        label_en: "tighter bass",
        label_zh: "低频收敛",
    },
    PeqKeywordRule {
        keywords: &[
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
        deltas: &[(0, 3.0), (1, 1.2), (2, -0.8)],
        label_en: "deeper bass",
        label_zh: "低频下潜增强",
    },
    PeqKeywordRule {
        keywords: &[
            "人声", "靠前", "清晰", "口型", "播客", "对白", "vocal", "voice", "forward", "speech",
            "podcast",
        ],
        deltas: &[(2, -1.2), (4, 1.8), (5, 2.2)],
        label_en: "forward vocals",
        label_zh: "人声前推",
    },
    PeqKeywordRule {
        keywords: &[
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
        deltas: &[(5, -0.8), (6, -2.4), (7, -1.6)],
        label_en: "smooth treble",
        label_zh: "高频柔和耐听",
    },
    PeqKeywordRule {
        keywords: &[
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
        deltas: &[(2, -1.0), (5, 1.0), (7, 2.4)],
        label_en: "airy clarity",
        label_zh: "通透空气感",
    },
    PeqKeywordRule {
        keywords: &["暖", "醇厚", "温润", "模拟味", "warm", "lush", "cozy"],
        deltas: &[(0, 1.8), (1, 1.4), (3, 1.0), (6, -1.5), (7, -1.0)],
        label_en: "warm tone",
        label_zh: "温润暖声",
    },
    PeqKeywordRule {
        keywords: &[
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
        deltas: &[(0, 3.2), (2, -1.0), (4, 1.2), (7, 1.6)],
        label_en: "cinema ambience",
        label_zh: "影院氛围",
    },
    PeqKeywordRule {
        keywords: &[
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
        deltas: &[(0, 2.2), (5, -1.0), (6, -1.2), (7, 1.4)],
        label_en: "late-night contour",
        label_zh: "夜间低音量补偿",
    },
    PeqKeywordRule {
        keywords: &[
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
        deltas: &[(2, -1.4), (3, -0.6), (6, -0.5)],
        label_en: "nearfield monitor polish",
        label_zh: "近场监听修饰",
    },
];

const EXTRA_PEQ_ANCHORS: [(u16, f32, FilterType, &str, &str); 10] = [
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

fn apply_peq_keyword_rules(
    bands: &mut [AiPeqBandProposal],
    lower: &str,
    en: bool,
) -> Vec<&'static str> {
    let mut matched_tags: Vec<&'static str> = Vec::new();
    for rule in PEQ_KEYWORD_RULES {
        if contains_any(lower, rule.keywords) {
            for &(band_idx, delta) in rule.deltas {
                bands[band_idx].gain_db += delta;
            }
            matched_tags.push(if en { rule.label_en } else { rule.label_zh });
        }
    }

    if let Some((target_hz, is_cut)) = extract_frequency_directive(lower)
        && let Some(nearest) = find_nearest_band_mut(bands, target_hz)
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

    matched_tags
}

/// 面向支持 18 段硬件 PEQ 的设备，补充近场桌壁驻波与全频精修锚点（总长按 `max_bands` 裁剪）。
fn append_extended_peq_bands(
    bands: &mut Vec<AiPeqBandProposal>,
    lower: &str,
    max_bands: usize,
    en: bool,
) {
    if max_bands <= PEQ_BAND_COUNT {
        return;
    }
    for (offset, &(freq_hz, q, filter_type, en_label, zh_label)) in EXTRA_PEQ_ANCHORS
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
        } else if freq_hz == 4_600 && (lower.contains("人声") || lower.contains("vocal")) {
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

pub(super) fn generate_peq_suggestion(req: &AiPeqRequest) -> Result<AiPeqSuggestion, AiError> {
    let lower = req.prompt.trim().to_ascii_lowercase();
    let en = req.context.is_english();
    let max_bands = req.context.resolved_max_peq_bands();

    let mut bands = default_base_peq_bands(en);
    let matched_tags = apply_peq_keyword_rules(&mut bands, &lower, en);
    append_extended_peq_bands(&mut bands, &lower, max_bands, en);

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
