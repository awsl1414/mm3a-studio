//! Equalizer APO 与 REW（Room EQ Wizard）参数均衡器文本格式双向解析与序列化器。
//!
//! 严格校验频段参数并将启用段数限制在当前设备真实硬件上限（`1..=18`）内（超出立即返回错误，绝不静默截断）；
//! 生成设备配置时强制将正值 `Preamp` 钳位至 `<= 0.0 dB` 并叠加 RBJ 峰值防削波保护（勘误 E-07）。

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::constants::{
    APO_DEFAULT_Q, AUTOEQ_DEFAULT_SAMPLE_RATE_HZ, PEQ_BAND_COUNT, PEQ_BAND_COUNT_MAX,
    PRE_GAIN_MAX_DB, PRE_GAIN_MIN_DB,
};
use crate::dsp::recommended_pre_gain_db;
use crate::error::ProtocolError;
use crate::hid::validate_peq_band_with_limit;
use crate::pregain::clamp_pre_gain_db;
use crate::types::{FilterType, PeqBand, sanitize_band_for_stock_shared_slot};

/// Equalizer APO / REW 文本解析或导出用的参数均衡器文档。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct ApoPeqDocument {
    /// 原始文本中声明的前置增益（dB），允许保留导入时的原始值用于展示；
    /// 转换为 MM3A 设备配置时通过 [`ApoPeqDocument::to_safe_mm3a_peq_with_limit`] 强制钳位 `<= 0.0 dB`。
    pub preamp_db: Option<f32>,
    /// 解析出的启用频段列表（长度 `<= max_bands`，最大 18 段）。
    pub bands: Vec<PeqBand>,
}

impl ApoPeqDocument {
    /// 按设备真实段数上限（`1..=18`）转换为可直接下发 MM3A 的全量频段列表与安全防削波 `PRE_GAIN`（严格 `<= 0.0 dB`）。
    ///
    /// 未用槽位在 `0..7` 补齐为安全平直 `Peaking 1000 Hz, Q=0.75, 0.0 dB`（勘误 E-20），`8..17` 补齐为 `PeqBand::off(idx)`；
    /// 超过 `max_bands` 时显式报错绝不静默截断。
    #[allow(clippy::cast_possible_truncation)]
    pub fn to_safe_mm3a_peq_with_limit(
        &self,
        max_bands: usize,
    ) -> Result<(Vec<PeqBand>, f32), ProtocolError> {
        if max_bands == 0 || max_bands > PEQ_BAND_COUNT_MAX {
            return Err(ProtocolError::InvalidParameter {
                field: "max_bands",
                reason: format!("期望范围 1..={PEQ_BAND_COUNT_MAX}，实际为 {max_bands}"),
            });
        }
        if let Some(preamp) = self.preamp_db
            && !preamp.is_finite()
        {
            return Err(ProtocolError::NonFiniteValue { field: "preamp_db" });
        }

        let enabled: Vec<&PeqBand> = self
            .bands
            .iter()
            .filter(|b| b.filter_type != FilterType::Off)
            .collect();
        if enabled.len() > max_bands {
            return Err(ProtocolError::InvalidParameter {
                field: "apo.bands",
                reason: format!(
                    "启用滤波器段数 {} 超过当前设备硬件上限 {max_bands} 段（拒绝静默截断）",
                    enabled.len()
                ),
            });
        }

        let mut out: Vec<PeqBand> = (0..max_bands)
            .map(|i| sanitize_band_for_stock_shared_slot(&PeqBand::off(i as u8)))
            .collect();

        for (slot, band) in enabled.into_iter().enumerate() {
            let mut normalized = *band;
            normalized.index = slot as u8;
            validate_peq_band_with_limit(&normalized, max_bands as u8)?;
            out[slot] = normalized;
        }

        let rbj_headroom = recommended_pre_gain_db(&out, AUTOEQ_DEFAULT_SAMPLE_RATE_HZ)
            .clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB);
        let safe_pre_gain = match self.preamp_db {
            Some(raw) => clamp_pre_gain_db(raw).min(rbj_headroom),
            None => rbj_headroom,
        }
        .clamp(PRE_GAIN_MIN_DB, PRE_GAIN_MAX_DB);

        Ok((
            out,
            if safe_pre_gain == 0.0 {
                0.0
            } else {
                safe_pre_gain
            },
        ))
    }

    /// 转换为 8 段固定数组与安全防削波 `PRE_GAIN`（兼容 8 段设备与社区标准）。
    #[allow(clippy::cast_possible_truncation)]
    pub fn to_safe_mm3a_peq(&self) -> Result<([PeqBand; PEQ_BAND_COUNT], f32), ProtocolError> {
        let (vec_bands, safe_pre_gain) = self.to_safe_mm3a_peq_with_limit(PEQ_BAND_COUNT)?;
        let out = std::array::from_fn(|i| vec_bands[i]);
        Ok((out, safe_pre_gain))
    }
}

/// 解析 Equalizer APO / REW 文本中的全部启用滤波器与 `Preamp`（不做设备段数上限截断，供上层获取精确超限段数）。
#[allow(clippy::cast_possible_truncation)]
pub fn parse_apo_peq_all_enabled(input: &str) -> Result<ApoPeqDocument, ProtocolError> {
    let input = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    let mut preamp_db: Option<f32> = None;
    let mut bands: Vec<PeqBand> = Vec::new();

    for (line_no, raw_line) in input.lines().enumerate() {
        let no_comment = raw_line.split('#').next().unwrap_or("").trim();
        if no_comment.is_empty() {
            continue;
        }

        let lower = no_comment.to_ascii_lowercase();
        if lower.starts_with("preamp:") {
            let rest = no_comment.split_once(':').map_or("", |(_, r)| r).trim();
            let val_token = rest.split_whitespace().next().unwrap_or("");
            let parsed = parse_finite_f32(val_token, "preamp_db", line_no + 1)?;
            preamp_db = Some(parsed);
            continue;
        }

        if lower.starts_with("filter") && no_comment.contains(':') {
            if let Some(mut band) = parse_filter_line(no_comment, line_no + 1)? {
                band.index = 0;
                validate_peq_band_with_limit(&band, PEQ_BAND_COUNT_MAX as u8)?;
                let next_index =
                    u8::try_from(bands.len()).map_err(|_| ProtocolError::InvalidParameter {
                        field: "apo.bands",
                        reason: format!(
                            "启用滤波器段数超过 u8 索引上限（最多 {} 段）",
                            usize::from(u8::MAX) + 1
                        ),
                    })?;
                band.index = next_index;
                bands.push(band);
            }
            continue;
        }

        // 忽略 REW 头部信息行（如 `Filter Settings file`、`Room EQ V5.x`、`Equaliser:`、`Notes:`），
        // 其余无法识别的规则返回明确错误，防止静默丢弃用户配置。
        if is_known_rew_header_line(&lower) {
            continue;
        }
        return Err(ProtocolError::InvalidParameter {
            field: "apo.line",
            reason: format!("第 {} 行无法识别的 APO/REW 语句：{no_comment}", line_no + 1),
        });
    }

    Ok(ApoPeqDocument { preamp_db, bands })
}

/// 按指定设备段数上限（`1..=18`）解析 Equalizer APO 或 REW 导出的文本配置文件。
///
/// 超过 `max_bands` 个启用段时返回明确 `ProtocolError::InvalidParameter`，绝不静默截断。
#[allow(clippy::cast_possible_truncation)]
pub fn parse_apo_peq_with_limit(
    input: &str,
    max_bands: usize,
) -> Result<ApoPeqDocument, ProtocolError> {
    if max_bands == 0 || max_bands > PEQ_BAND_COUNT_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "max_bands",
            reason: format!("期望范围 1..={PEQ_BAND_COUNT_MAX}，实际为 {max_bands}"),
        });
    }

    let doc = parse_apo_peq_all_enabled(input)?;
    if doc.bands.len() > max_bands {
        return Err(ProtocolError::InvalidParameter {
            field: "apo.bands",
            reason: format!(
                "启用滤波器段数 {} 超过当前设备硬件上限 {max_bands} 段（拒绝静默截断）",
                doc.bands.len()
            ),
        });
    }
    Ok(doc)
}

/// 以默认 8 段上限解析 Equalizer APO 或 REW 导出的文本配置文件。
pub fn parse_apo_text(input: &str) -> Result<ApoPeqDocument, ProtocolError> {
    parse_apo_peq_with_limit(input, PEQ_BAND_COUNT)
}

/// 校验并导出 `1..=18` 段 PEQ 为标准 Equalizer APO / REW 兼容文本。
#[allow(clippy::cast_possible_truncation)]
pub fn export_apo_peq(
    bands: &[PeqBand],
    pre_gain_db: Option<f32>,
) -> Result<String, ProtocolError> {
    if bands.is_empty() || bands.len() > PEQ_BAND_COUNT_MAX {
        return Err(ProtocolError::InvalidParameter {
            field: "apo.bands",
            reason: format!(
                "导出 APO 仅支持 1..={PEQ_BAND_COUNT_MAX} 段 PEQ，实际传入 {} 段",
                bands.len()
            ),
        });
    }
    if let Some(pg) = pre_gain_db {
        if !pg.is_finite() {
            return Err(ProtocolError::NonFiniteValue { field: "preamp_db" });
        }
        if pg > PRE_GAIN_MAX_DB {
            return Err(ProtocolError::PositivePreGainForbidden { db: pg });
        }
    }
    let limit = bands.len() as u8;
    for band in bands {
        validate_peq_band_with_limit(band, limit.max(PEQ_BAND_COUNT_MAX as u8))?;
    }
    let doc = ApoPeqDocument {
        preamp_db: pre_gain_db,
        bands: bands.to_vec(),
    };
    Ok(format_apo_text(&doc))
}

/// 将 `ApoPeqDocument` 格式化为标准 Equalizer APO / REW 兼容文本。
pub fn format_apo_text(doc: &ApoPeqDocument) -> String {
    let mut out = String::new();
    if let Some(preamp) = doc.preamp_db {
        let _ = writeln!(&mut out, "Preamp: {preamp:.2} dB");
    }
    for (i, band) in doc.bands.iter().enumerate() {
        let num = i + 1;
        match band.filter_type {
            FilterType::Off => {
                let _ = writeln!(&mut out, "Filter {num}: OFF None");
            }
            FilterType::Peaking => {
                let _ = writeln!(
                    &mut out,
                    "Filter {num}: ON PK Fc {} Hz Gain {:.2} dB Q {:.3}",
                    band.freq_hz, band.gain_db, band.q
                );
            }
            FilterType::LowShelf => {
                let _ = writeln!(
                    &mut out,
                    "Filter {num}: ON LSC Fc {} Hz Gain {:.2} dB Q {:.3}",
                    band.freq_hz, band.gain_db, band.q
                );
            }
            FilterType::HighShelf => {
                let _ = writeln!(
                    &mut out,
                    "Filter {num}: ON HSC Fc {} Hz Gain {:.2} dB Q {:.3}",
                    band.freq_hz, band.gain_db, band.q
                );
            }
            FilterType::LowPass => {
                let _ = writeln!(
                    &mut out,
                    "Filter {num}: ON LPQ Fc {} Hz Q {:.3}",
                    band.freq_hz, band.q
                );
            }
            FilterType::HighPass => {
                let _ = writeln!(
                    &mut out,
                    "Filter {num}: ON HPQ Fc {} Hz Q {:.3}",
                    band.freq_hz, band.q
                );
            }
        }
    }
    out
}

fn is_known_rew_header_line(lower: &str) -> bool {
    lower.starts_with("filter settings file")
        || lower.starts_with("room eq")
        || lower.starts_with("dated:")
        || lower.starts_with("notes:")
        || lower.starts_with("equaliser:")
        || lower.starts_with("equalizer:")
        || lower.starts_with("channel:")
        || lower.starts_with("device:")
}

fn parse_finite_f32(
    token: &str,
    field: &'static str,
    line_no: usize,
) -> Result<f32, ProtocolError> {
    let val = token
        .parse::<f32>()
        .map_err(|err| ProtocolError::InvalidParameter {
            field,
            reason: format!("第 {line_no} 行数值 `{token}` 解析失败：{err}"),
        })?;
    if !val.is_finite() {
        return Err(ProtocolError::NonFiniteValue { field });
    }
    Ok(val)
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]
fn parse_filter_line(line: &str, line_no: usize) -> Result<Option<PeqBand>, ProtocolError> {
    let (_, rhs) = line
        .split_once(':')
        .ok_or_else(|| ProtocolError::InvalidParameter {
            field: "apo.filter",
            reason: format!("第 {line_no} 行缺少冒号分隔符"),
        })?;
    let tokens: Vec<&str> = rhs.split_whitespace().collect();
    if tokens.is_empty() {
        return Err(ProtocolError::InvalidParameter {
            field: "apo.filter",
            reason: format!("第 {line_no} 行滤波器定义为空"),
        });
    }

    let mut pos = 0_usize;
    let enabled_tok = tokens[pos].to_ascii_uppercase();
    if enabled_tok == "OFF" {
        return Ok(None);
    }
    if enabled_tok == "ON" {
        pos += 1;
    } else {
        return Err(ProtocolError::InvalidParameter {
            field: "apo.filter.state",
            reason: format!("第 {line_no} 行期望 ON 或 OFF，实际为 `{}`", tokens[pos]),
        });
    }

    if pos >= tokens.len() {
        return Err(ProtocolError::InvalidParameter {
            field: "apo.filter.type",
            reason: format!("第 {line_no} 行缺少滤波器类型"),
        });
    }

    let type_tok = tokens[pos].to_ascii_uppercase();
    pos += 1;
    let filter_type = match type_tok.as_str() {
        "NONE" | "NO" | "OFF" => return Ok(None),
        "PK" | "PEQ" => FilterType::Peaking,
        "LS" | "LSC" | "LSQ" => {
            // 兼容 `LSC 6dB` / `LSC 12dB` 坡度后缀及 REW `LSQ` 令牌。
            if pos < tokens.len() && tokens[pos].to_ascii_lowercase().ends_with("db") {
                pos += 1;
            }
            FilterType::LowShelf
        }
        "HS" | "HSC" | "HSQ" => {
            if pos < tokens.len() && tokens[pos].to_ascii_lowercase().ends_with("db") {
                pos += 1;
            }
            FilterType::HighShelf
        }
        "LP" | "LPQ" => FilterType::LowPass,
        "HP" | "HPQ" => FilterType::HighPass,
        other => {
            return Err(ProtocolError::InvalidParameter {
                field: "apo.filter.type",
                reason: format!("第 {line_no} 行不支持的滤波器类型 `{other}`"),
            });
        }
    };

    let mut freq_hz: Option<u16> = None;
    let mut gain_db: Option<f32> = None;
    let mut q: Option<f32> = None;

    while pos < tokens.len() {
        let key = tokens[pos].to_ascii_lowercase();
        match key.as_str() {
            "fc" => {
                pos += 1;
                if pos >= tokens.len() {
                    return Err(ProtocolError::InvalidParameter {
                        field: "apo.filter.fc",
                        reason: format!("第 {line_no} 行 `Fc` 缺少频率数值"),
                    });
                }
                let f_val = parse_finite_f32(tokens[pos], "band.freq_hz", line_no)?;
                if f_val <= 0.0 || f_val > f32::from(u16::MAX) {
                    return Err(ProtocolError::InvalidParameter {
                        field: "band.freq_hz",
                        reason: format!("第 {line_no} 行频率 {f_val} Hz 超出有效范围"),
                    });
                }
                freq_hz = Some(f_val.round() as u16);
                pos += 1;
                if pos < tokens.len() && tokens[pos].eq_ignore_ascii_case("hz") {
                    pos += 1;
                }
            }
            "gain" => {
                pos += 1;
                if pos >= tokens.len() {
                    return Err(ProtocolError::InvalidParameter {
                        field: "apo.filter.gain",
                        reason: format!("第 {line_no} 行 `Gain` 缺少增益数值"),
                    });
                }
                let g_val = parse_finite_f32(tokens[pos], "band.gain_db", line_no)?;
                gain_db = Some(g_val);
                pos += 1;
                if pos < tokens.len() && tokens[pos].eq_ignore_ascii_case("db") {
                    pos += 1;
                }
            }
            "q" => {
                pos += 1;
                if pos >= tokens.len() {
                    return Err(ProtocolError::InvalidParameter {
                        field: "apo.filter.q",
                        reason: format!("第 {line_no} 行 `Q` 缺少品质因数数值"),
                    });
                }
                let q_val = parse_finite_f32(tokens[pos], "band.q", line_no)?;
                q = Some(q_val);
                pos += 1;
            }
            _ => {
                return Err(ProtocolError::InvalidParameter {
                    field: "apo.filter.token",
                    reason: format!("第 {line_no} 行包含未识别参数 `{}`", tokens[pos]),
                });
            }
        }
    }

    let freq_hz = freq_hz.ok_or_else(|| ProtocolError::InvalidParameter {
        field: "band.freq_hz",
        reason: format!("第 {line_no} 行缺少 `Fc` 中心频率"),
    })?;
    let gain_db = match filter_type {
        FilterType::LowPass | FilterType::HighPass => gain_db.unwrap_or(0.0),
        _ => gain_db.ok_or_else(|| ProtocolError::InvalidParameter {
            field: "band.gain_db",
            reason: format!("第 {line_no} 行缺少 `Gain` 增益值"),
        })?,
    };
    let q = q.unwrap_or(APO_DEFAULT_Q);

    Ok(Some(PeqBand {
        index: 0,
        freq_hz,
        q,
        gain_db,
        filter_type,
    }))
}
