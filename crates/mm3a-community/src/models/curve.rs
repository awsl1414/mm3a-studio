//! 参考频响曲线目录、TSV 曲线解析器与官方音箱校准目标曲线元数据。

use serde::{Deserialize, Deserializer, Serialize};

use super::response::{FlexId, RawTagItem, first_non_empty};
use crate::error::CommunityError;

/// 线上 `/api/v2/refresponse/list` 返回的强类型参考曲线目录条目（对齐 `{uuid, name, file, tags, type}`）。
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ReferenceCurveCatalogItem {
    pub uuid: String,
    pub name: String,
    pub file: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub source_type: String,
}

#[derive(Deserialize)]
struct RawReferenceCurveCatalogItem {
    #[serde(default)]
    uuid: Option<String>,
    #[serde(default)]
    id: Option<FlexId>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    file: Option<String>,
    #[serde(default, rename = "fileUrl")]
    file_url: Option<String>,
    #[serde(default)]
    tags: Option<Vec<RawTagItem>>,
    #[serde(default, rename = "type")]
    item_type: Option<String>,
    #[serde(default, rename = "sourceType")]
    source_type_camel: Option<String>,
    #[serde(default)]
    source_type: Option<String>,
}

impl<'de> Deserialize<'de> for ReferenceCurveCatalogItem {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawReferenceCurveCatalogItem::deserialize(deserializer)?;
        let uuid = first_non_empty([raw.uuid, raw.id.map(|v| v.0)])
            .ok_or_else(|| serde::de::Error::missing_field("uuid / id"))?;
        let name = first_non_empty([raw.name, raw.title])
            .ok_or_else(|| serde::de::Error::missing_field("name / title"))?;
        let file = first_non_empty([raw.file, raw.file_url])
            .ok_or_else(|| serde::de::Error::missing_field("file"))?;
        let tags = raw
            .tags
            .unwrap_or_default()
            .into_iter()
            .filter_map(RawTagItem::into_label)
            .collect();
        let source_type = first_non_empty([raw.item_type, raw.source_type_camel, raw.source_type])
            .unwrap_or_default();
        Ok(Self {
            uuid,
            name,
            file,
            tags,
            source_type,
        })
    }
}

/// 单个 `(frequency_hz, spl_db)` 频响采样点。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct FrequencyResponsePoint {
    pub freq_hz: f64,
    pub db: f64,
}

/// 频响曲线（来自参考曲线库或官方 `MM3A-freq-response.txt`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct FrequencyResponseCurve {
    pub name: String,
    pub product_uuid: Option<String>,
    pub points: Vec<FrequencyResponsePoint>,
}

impl FrequencyResponseCurve {
    /// 解析官方以空白/制表符分隔的 MOONDROP 频响文本（每行 `freq_hz  db`）。
    ///
    /// 拒绝非有限数值（`NaN` / `Inf`）与非正频率值。
    pub fn parse_tsv(
        name: impl Into<String>,
        product_uuid: Option<String>,
        text: &str,
    ) -> Result<Self, CommunityError> {
        let mut points = Vec::new();
        for (idx, raw_line) in text.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('*') {
                continue;
            }
            let mut cols = line.split_whitespace();
            let Some(f_str) = cols.next() else {
                continue;
            };
            let Some(db_str) = cols.next() else {
                return Err(CommunityError::InvalidFrequencyResponse {
                    line: idx + 1,
                    reason: "期望 `<freq_hz> <db>` 两列数据".to_owned(),
                });
            };
            let freq_hz: f64 =
                f_str
                    .parse()
                    .map_err(|_| CommunityError::InvalidFrequencyResponse {
                        line: idx + 1,
                        reason: format!("无效的频率值 `{f_str}`"),
                    })?;
            if !freq_hz.is_finite() || freq_hz <= 0.0 {
                return Err(CommunityError::InvalidFrequencyResponse {
                    line: idx + 1,
                    reason: format!("频率值必须为正有限数：`{f_str}`"),
                });
            }
            let db: f64 = db_str
                .parse()
                .map_err(|_| CommunityError::InvalidFrequencyResponse {
                    line: idx + 1,
                    reason: format!("无效的 dB 值 `{db_str}`"),
                })?;
            if !db.is_finite() {
                return Err(CommunityError::InvalidFrequencyResponse {
                    line: idx + 1,
                    reason: format!("dB 值必须为有限数：`{db_str}`"),
                });
            }
            points.push(FrequencyResponsePoint { freq_hz, db });
        }
        Ok(Self {
            name: name.into(),
            product_uuid,
            points,
        })
    }
}

/// `/api/v2/refresponse/list` 返回的参考目标曲线元数据。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct ReferenceResponseEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub curve: FrequencyResponseCurve,
}

/// 官方 MOONDROP Hub 内置的 4 组音箱校准目标曲线标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum SpeakerTargetCurveId {
    /// 音乐欣赏 / `HiFi` 目标曲线（`hifi.txt`）。
    Hifi,
    /// 近场监听 / 平直参考目标曲线（`monitor.txt`）。
    Monitor,
    /// 观影 / 影院氛围目标曲线（`movie.txt`）。
    Movie,
    /// 人声 / 播客清晰度目标曲线（`vocal.txt`）。
    Vocal,
}

impl SpeakerTargetCurveId {
    /// 全部受支持的官方音箱目标曲线标识。
    pub const ALL: [Self; 4] = [Self::Hifi, Self::Monitor, Self::Movie, Self::Vocal];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hifi => "hifi",
            Self::Monitor => "monitor",
            Self::Movie => "movie",
            Self::Vocal => "vocal",
        }
    }

    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Hifi => "hifi.txt",
            Self::Monitor => "monitor.txt",
            Self::Movie => "movie.txt",
            Self::Vocal => "vocal.txt",
        }
    }

    /// 返回该预设对应的完整索引元数据。
    pub const fn meta(self) -> &'static SpeakerTargetCurveMeta {
        match self {
            Self::Hifi => &OFFICIAL_SPEAKER_TARGET_CURVES[0],
            Self::Monitor => &OFFICIAL_SPEAKER_TARGET_CURVES[1],
            Self::Movie => &OFFICIAL_SPEAKER_TARGET_CURVES[2],
            Self::Vocal => &OFFICIAL_SPEAKER_TARGET_CURVES[3],
        }
    }
}

/// 官方音箱校准目标曲线索引元数据。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeakerTargetCurveMeta {
    pub id: SpeakerTargetCurveId,
    pub file_name: &'static str,
    pub display_name_zh: &'static str,
    pub display_name_en: &'static str,
    pub description_zh: &'static str,
}

/// 官方 MOONDROP Hub 内置 4 组音箱校准目标曲线完整元数据清单。
pub const OFFICIAL_SPEAKER_TARGET_CURVES: [SpeakerTargetCurveMeta; 4] = [
    SpeakerTargetCurveMeta {
        id: SpeakerTargetCurveId::Hifi,
        file_name: "hifi.txt",
        display_name_zh: "HiFi 欣赏",
        display_name_en: "HiFi",
        description_zh: "均衡耐听的桌面音乐欣赏目标曲线。",
    },
    SpeakerTargetCurveMeta {
        id: SpeakerTargetCurveId::Monitor,
        file_name: "monitor.txt",
        display_name_zh: "监听参考",
        display_name_en: "Monitor",
        description_zh: "面向混音与监听的平直低染色目标曲线。",
    },
    SpeakerTargetCurveMeta {
        id: SpeakerTargetCurveId::Movie,
        file_name: "movie.txt",
        display_name_zh: "影音影院",
        display_name_en: "Movie",
        description_zh: "适度增强低频氛围与动态冲击的观影目标曲线。",
    },
    SpeakerTargetCurveMeta {
        id: SpeakerTargetCurveId::Vocal,
        file_name: "vocal.txt",
        display_name_zh: "人声增强",
        display_name_en: "Vocal",
        description_zh: "突出中频人声与对白清晰度的目标曲线。",
    },
];

/// 返回官方内置的 4 组音箱校准目标曲线元数据列表。
pub const fn official_speaker_target_curves() -> &'static [SpeakerTargetCurveMeta; 4] {
    &OFFICIAL_SPEAKER_TARGET_CURVES
}

#[cfg(test)]
mod tests {
    use mm3a_protocol::constants::MM3A_PRODUCT_UUID;

    use super::*;

    #[test]
    fn parses_official_freq_response_tsv_and_rejects_invalid_lines() {
        let sample =
            "# MOONDROP MM3A\n20.000000\t-34.424\n1000.000000\t0.125\n20000.000000\t-2.500\n";
        let curve = FrequencyResponseCurve::parse_tsv(
            "MM3A Official",
            Some(MM3A_PRODUCT_UUID.to_owned()),
            sample,
        )
        .expect("合法 TSV 应解析成功");
        assert_eq!(curve.points.len(), 3);
        assert!((curve.points[0].freq_hz - 20.0).abs() < 1e-6);
        assert!((curve.points[1].db - 0.125).abs() < 1e-6);

        let missing_col = FrequencyResponseCurve::parse_tsv("bad", None, "1000.0\n");
        assert!(matches!(
            missing_col,
            Err(CommunityError::InvalidFrequencyResponse { line: 1, .. })
        ));

        let nan_db = FrequencyResponseCurve::parse_tsv("bad", None, "1000.0\tNaN\n");
        assert!(matches!(
            nan_db,
            Err(CommunityError::InvalidFrequencyResponse { line: 1, .. })
        ));

        let neg_freq = FrequencyResponseCurve::parse_tsv("bad", None, "-50.0\t0.0\n");
        assert!(matches!(
            neg_freq,
            Err(CommunityError::InvalidFrequencyResponse { line: 1, .. })
        ));

        let inf_freq = FrequencyResponseCurve::parse_tsv("bad", None, "inf\t0.0\n");
        assert!(matches!(
            inf_freq,
            Err(CommunityError::InvalidFrequencyResponse { line: 1, .. })
        ));
    }

    #[test]
    fn official_speaker_target_curves_cover_all_four_presets() {
        let curves = official_speaker_target_curves();
        assert_eq!(curves.len(), 4);
        assert_eq!(
            SpeakerTargetCurveId::ALL.map(SpeakerTargetCurveId::as_str),
            ["hifi", "monitor", "movie", "vocal"]
        );
        assert_eq!(
            SpeakerTargetCurveId::ALL.map(SpeakerTargetCurveId::file_name),
            ["hifi.txt", "monitor.txt", "movie.txt", "vocal.txt"]
        );
        for id in SpeakerTargetCurveId::ALL {
            assert_eq!(id.meta().id, id);
            assert_eq!(id.meta().file_name, id.file_name());
        }
    }
}
