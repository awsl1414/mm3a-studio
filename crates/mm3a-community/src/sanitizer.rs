//! 社区 PEQ 写入 MM3A 前的本地安全钳位与勘误 E-07 校验器。

use mm3a_protocol::PeqBand;
use mm3a_protocol::constants::{PEQ_BAND_COUNT, PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB};
pub use mm3a_protocol::constants::{
    PEQ_FREQ_MAX_HZ, PEQ_FREQ_MIN_HZ, PEQ_GAIN_MAX_DB, PEQ_GAIN_MIN_DB, PEQ_Q_MAX, PEQ_Q_MIN,
};
use mm3a_protocol::pregain::clamp_pre_gain_db;

use crate::error::CommunityError;
use crate::models::CommunityPeqConfig;

/// 经过本地安全钳位、可直接交由 `mm3a-core` 写入 MM3A 的 PEQ 数据。
#[derive(Debug, Clone, PartialEq)]
pub struct SanitizedPeq {
    pub pre_gain_db: f32,
    pub bands: Vec<PeqBand>,
    pub pre_gain_clamped: bool,
    pub warnings: Vec<String>,
}

/// 将从社区拉取的 `CommunityPeqConfig` 强制安全钳位以符合 MM3A 硬件与勘误 E-07 约束：
/// - 拒绝 `NaN` / `Inf`；
/// - `pre_gain_db` 强制钳位至 `[-128.0, 0.0]` dB（严禁正值防削波）；
/// - 频段数量不得超过 8 段（`PEQ_BAND_COUNT`）；
/// - 每段频率须在 `[20, 20000]` Hz 内；
/// - `q` 钳位至 `[0.1, 10.0]`，`gain_db` 钳位至 `[-18.0, 12.0]` dB 并记录告警。
pub fn sanitize_community_peq_for_mm3a(
    config: &CommunityPeqConfig,
) -> Result<SanitizedPeq, CommunityError> {
    if !config.pre_gain_db.is_finite() {
        return Err(CommunityError::InvalidCommunityPeq {
            reason: format!("pre_gain_db 非有限数值：{:?}", config.pre_gain_db),
        });
    }
    if config.bands.len() > PEQ_BAND_COUNT {
        return Err(CommunityError::InvalidCommunityPeq {
            reason: format!(
                "频段数量 {} 超过 MM3A 硬件上限 {PEQ_BAND_COUNT} 段",
                config.bands.len()
            ),
        });
    }

    let mut warnings = Vec::new();
    let clamped_pre_gain = clamp_pre_gain_db(config.pre_gain_db);
    let pre_gain_clamped = (clamped_pre_gain - config.pre_gain_db).abs() > f32::EPSILON;
    if pre_gain_clamped {
        warnings.push(format!(
            "pre_gain_db 已按勘误 E-07 从 {:.2} dB 钳位至 {:.2} dB（安全范围 [{PRE_GAIN_MIN_DB}, {PRE_GAIN_MAX_DB}]）",
            config.pre_gain_db, clamped_pre_gain
        ));
    }

    let mut bands = Vec::with_capacity(config.bands.len());
    for (idx, band) in config.bands.iter().enumerate() {
        if band.freq_hz < PEQ_FREQ_MIN_HZ || band.freq_hz > PEQ_FREQ_MAX_HZ {
            return Err(CommunityError::InvalidCommunityPeq {
                reason: format!(
                    "第 {idx} 段频率 {} Hz 超出合法范围 [{PEQ_FREQ_MIN_HZ}, {PEQ_FREQ_MAX_HZ}] Hz",
                    band.freq_hz
                ),
            });
        }
        if !band.q.is_finite() {
            return Err(CommunityError::InvalidCommunityPeq {
                reason: format!("第 {idx} 段 Q 值非有限数值：{:?}", band.q),
            });
        }
        if !band.gain_db.is_finite() {
            return Err(CommunityError::InvalidCommunityPeq {
                reason: format!("第 {idx} 段增益非有限数值：{:?}", band.gain_db),
            });
        }

        let clamped_q = band.q.clamp(PEQ_Q_MIN, PEQ_Q_MAX);
        if (clamped_q - band.q).abs() > f32::EPSILON {
            warnings.push(format!(
                "第 {idx} 段 Q 值已从 {:.3} 钳位至 {:.3}",
                band.q, clamped_q
            ));
        }

        let clamped_gain = band.gain_db.clamp(PEQ_GAIN_MIN_DB, PEQ_GAIN_MAX_DB);
        if (clamped_gain - band.gain_db).abs() > f32::EPSILON {
            warnings.push(format!(
                "第 {idx} 段增益已从 {:.2} dB 钳位至 {:.2} dB",
                band.gain_db, clamped_gain
            ));
        }

        let band_index = u8::try_from(idx).map_err(|_| CommunityError::InvalidCommunityPeq {
            reason: format!("频段索引 {idx} 溢出 u8"),
        })?;
        bands.push(PeqBand {
            index: band_index,
            freq_hz: band.freq_hz,
            q: clamped_q,
            gain_db: clamped_gain,
            filter_type: band.filter_type,
        });
    }

    Ok(SanitizedPeq {
        pre_gain_db: clamped_pre_gain,
        bands,
        pre_gain_clamped,
        warnings,
    })
}

/// 严格模式校验：直接拒绝任何正值 `pre_gain_db`（勘误 E-07），仅在余量 `<= 0.0 dB` 时放行并完成频段安全钳位。
pub fn sanitize_community_peq_strict(
    config: &CommunityPeqConfig,
) -> Result<SanitizedPeq, CommunityError> {
    if !config.pre_gain_db.is_finite() {
        return Err(CommunityError::InvalidCommunityPeq {
            reason: format!("pre_gain_db 非有限数值：{:?}", config.pre_gain_db),
        });
    }
    if config.pre_gain_db > PRE_GAIN_MAX_DB {
        return Err(CommunityError::InvalidCommunityPeq {
            reason: format!(
                "勘误 E-07：拒绝正值 pre_gain_db ({:.2} dB)，允许范围 [{PRE_GAIN_MIN_DB}, {PRE_GAIN_MAX_DB}] dB",
                config.pre_gain_db
            ),
        });
    }
    sanitize_community_peq_for_mm3a(config)
}

#[cfg(test)]
mod tests {
    use mm3a_protocol::FilterType;

    use super::*;
    use crate::models::CommunityPeqBand;

    fn sample_config(pre_gain_db: f32, bands: Vec<CommunityPeqBand>) -> CommunityPeqConfig {
        CommunityPeqConfig {
            id: "peq-test".to_owned(),
            product_uuid: String::new(),
            title: "测试调音".to_owned(),
            description: String::new(),
            author_name: "tester".to_owned(),
            tags: Vec::new(),
            pre_gain_db,
            bands,
            likes_count: 0,
            favorites_count: 0,
            comments_count: 0,
        }
    }

    #[test]
    fn clamps_positive_pre_gain_and_out_of_range_band_values() {
        let cfg = sample_config(
            6.5,
            vec![CommunityPeqBand {
                freq_hz: 1_000,
                q: 25.0,
                gain_db: 20.0,
                filter_type: FilterType::Peaking,
            }],
        );
        let sanitized = sanitize_community_peq_for_mm3a(&cfg).expect("应成功钳位");
        assert!((sanitized.pre_gain_db - 0.0).abs() < f32::EPSILON);
        assert!(sanitized.pre_gain_clamped);
        assert_eq!(sanitized.bands.len(), 1);
        assert!((sanitized.bands[0].q - 10.0).abs() < f32::EPSILON);
        assert!((sanitized.bands[0].gain_db - 12.0).abs() < f32::EPSILON);
        assert_eq!(sanitized.warnings.len(), 3);
    }

    #[test]
    fn rejects_nan_inf_too_many_bands_and_invalid_freq() {
        let nan_pg = sample_config(f32::NAN, Vec::new());
        assert!(matches!(
            sanitize_community_peq_for_mm3a(&nan_pg),
            Err(CommunityError::InvalidCommunityPeq { .. })
        ));

        let inf_pg = sample_config(f32::INFINITY, Vec::new());
        assert!(matches!(
            sanitize_community_peq_for_mm3a(&inf_pg),
            Err(CommunityError::InvalidCommunityPeq { .. })
        ));

        let nine_bands: Vec<CommunityPeqBand> = (0..9)
            .map(|_| CommunityPeqBand {
                freq_hz: 1_000,
                q: 1.0,
                gain_db: 0.0,
                filter_type: FilterType::Peaking,
            })
            .collect();
        assert!(matches!(
            sanitize_community_peq_for_mm3a(&sample_config(-3.0, nine_bands)),
            Err(CommunityError::InvalidCommunityPeq { .. })
        ));

        let bad_freq = sample_config(
            -3.0,
            vec![CommunityPeqBand {
                freq_hz: 10,
                q: 1.0,
                gain_db: 0.0,
                filter_type: FilterType::Peaking,
            }],
        );
        assert!(matches!(
            sanitize_community_peq_for_mm3a(&bad_freq),
            Err(CommunityError::InvalidCommunityPeq { .. })
        ));
    }

    #[test]
    fn strict_mode_rejects_positive_pre_gain_and_accepts_non_positive() {
        let pos = sample_config(1.5, Vec::new());
        assert!(matches!(
            sanitize_community_peq_strict(&pos),
            Err(CommunityError::InvalidCommunityPeq { .. })
        ));

        let neg = sample_config(-3.0, Vec::new());
        let ok = sanitize_community_peq_strict(&neg).expect("负值余量应通过严格校验");
        assert!((ok.pre_gain_db - (-3.0)).abs() < f32::EPSILON);
        assert!(!ok.pre_gain_clamped);

        let zero = sample_config(0.0, Vec::new());
        assert!(sanitize_community_peq_strict(&zero).is_ok());
    }
}
