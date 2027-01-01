//! 通用 API 响应信封、分页响应、产品与 OTA 固件目录（含勘误 E-10 过滤）及宽容反序列化基础件。

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use super::preset::CommunityPeqConfig;
use super::{
    EXPECTED_MM3A_FOT_SIZE_BYTES, MISLABELED_122_FILE_MARKER, MISLABELED_122_SIZE_BYTES,
    MISLABELED_122_UUID, MM3A_OFFICIAL_125_UUID,
};
use crate::region::{CDN_STATIC_BASE_URL, resolve_cdn_url};

/// 社区与认证接口通用的响应信封（`{ code, desc, message, data }`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ApiEnvelopeResponse<T> {
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub desc: Option<String>,
    pub data: Option<T>,
}

impl<T> ApiEnvelopeResponse<T> {
    /// 返回信封中的业务提示信息（优先 `message`，回退 `desc`）。
    pub fn display_message(&self) -> Option<&str> {
        self.message
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.desc.as_deref().filter(|s| !s.trim().is_empty()))
    }
}

/// 社区 PEQ 分页响应（`{ list, total }`，兼容字符串或数字 `total`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PeqConfigPageResponse {
    #[serde(default)]
    pub list: Vec<CommunityPeqConfig>,
    #[serde(default, deserialize_with = "deserialize_flexible_u64_default")]
    pub total: u64,
}

/// `POST /api/v2/file/{type}` 允许上传的社区文件类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommunityFileType {
    PeqConfigFile,
    FreqResponseFile,
}

impl CommunityFileType {
    pub const fn as_path_segment(self) -> &'static str {
        match self {
            Self::PeqConfigFile => "peq-config-file",
            Self::FreqResponseFile => "freq-response-file",
        }
    }
}

/// 来自 `cdn-service.moondroplab.tech/api/v1/products/...` 的公开产品元数据条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ProductCatalogEntry {
    pub uuid: String,
    #[serde(default)]
    pub model: String,
    pub name: String,
    #[serde(default)]
    pub is_speaker: bool,
    #[serde(default)]
    pub hasotaconfig: bool,
    #[serde(default)]
    pub eq_bands: Option<u8>,
    #[serde(default)]
    pub freq_response: Option<String>,
    #[serde(default)]
    pub chip_type: Option<String>,
}

/// 来自 `ota-configs/all` 的官方 OTA 固件目录条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OtaReleaseEntry {
    pub uuid: String,
    #[serde(default)]
    pub name: String,
    pub version: String,
    pub file: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub status: Option<i32>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
}

impl OtaReleaseEntry {
    /// 返回该 OTA 产物基于中国区 CDN 的完整下载链接。
    pub fn download_url(&self) -> String {
        resolve_cdn_url(CDN_STATIC_BASE_URL, &self.file)
    }

    /// 返回按指定 CDN 基址拼装的完整下载链接。
    pub fn download_url_for_cdn(&self, cdn_base: &str) -> String {
        resolve_cdn_url(cdn_base, &self.file)
    }

    /// 执行勘误 E-10 拒收判定；若被拦截则返回中文原因，放行则返回 `None`。
    ///
    /// 强制拦截：
    /// 1. 误标的 `MM3A 1.2.2`（UUID、文件名特征或版本号）；
    /// 2. 大小为 `1,701,412 B`（高通固件）或任何不等于 `857,088 B` 的条目；
    /// 3. 扩展名不是 `.fot`（忽略 URL 查询参数与片段后校验）。
    pub fn rejection_reason(&self) -> Option<String> {
        let file_lower = self.file.to_ascii_lowercase();
        let file_without_query = file_lower
            .split(['?', '#'])
            .next()
            .unwrap_or(file_lower.as_str());

        if self.uuid.eq_ignore_ascii_case(MISLABELED_122_UUID)
            || file_lower.contains(MISLABELED_122_FILE_MARKER)
            || self.version.trim() == "1.2.2"
        {
            return Some(
                "勘误 E-10：拦截官方目录误标的 MM3A 1.2.2 高通固件（MOONDROP littlewhite）"
                    .to_owned(),
            );
        }

        if let Some(size) = self.size_bytes {
            if size == MISLABELED_122_SIZE_BYTES {
                return Some(format!(
                    "勘误 E-10：文件大小 {size} B 匹配误标高通固件（1,701,412 B）"
                ));
            }
            if size != EXPECTED_MM3A_FOT_SIZE_BYTES {
                return Some(format!(
                    "勘误 E-10：文件大小 {size} B 与合法 MM3A .fot 容器（{EXPECTED_MM3A_FOT_SIZE_BYTES} B）不符"
                ));
            }
        }

        if !std::path::Path::new(file_without_query)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("fot"))
        {
            return Some("勘误 E-10：固件文件扩展名不是 .fot".to_owned());
        }

        None
    }

    /// 若通过勘误 E-10 元数据门禁则返回 `true`。
    pub fn is_valid_mm3a_fot_release(&self) -> bool {
        self.rejection_reason().is_none()
    }

    /// 判断该条目是否明确属于 MM3A（`MD-SP-007`）产品线或已知 E-10 误标记录。
    ///
    /// 线上 `ota-configs/all` 返回水月雨全线产品，仅校验 `.fot` 扩展名会把
    /// `EDGE2`、`MOCA` 等其他机型固件误放入 `accepted`。
    pub fn is_mm3a_release(&self) -> bool {
        let name_lower = self.name.to_ascii_lowercase();
        let file_lower = self.file.to_ascii_lowercase();
        name_lower.contains("mm3a")
            || name_lower.contains("md-sp-007")
            || self.uuid.eq_ignore_ascii_case(MM3A_OFFICIAL_125_UUID)
            || self.uuid.eq_ignore_ascii_case(MISLABELED_122_UUID)
            || file_lower.contains(MISLABELED_122_FILE_MARKER)
    }
}

/// 经勘误 E-10 安全门控过滤后的官方 OTA 目录结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct OtaCatalogFilterReport {
    pub accepted: Vec<OtaReleaseEntry>,
    pub rejected_mislabeled: Vec<OtaReleaseEntry>,
    #[serde(default)]
    pub rejection_reasons: BTreeMap<String, String>,
}

/// 将合法 MM3A `.fot` 发布与异常/误标条目分离，并记录每条拒收原因。
///
/// 对于 `name` 非空且不匹配 MM3A / `MD-SP-007` 或已知 MM3A/E-10 UUID 的其他产品条目
/// （如 `EDGE2`、`MOCA`）直接忽略，避免污染 `accepted` 或 `rejected_mislabeled`。
pub fn filter_mm3a_ota_releases(entries: Vec<OtaReleaseEntry>) -> OtaCatalogFilterReport {
    let mut accepted = Vec::new();
    let mut rejected_mislabeled = Vec::new();
    let mut rejection_reasons = BTreeMap::new();
    for entry in entries {
        if !entry.name.trim().is_empty() && !entry.is_mm3a_release() {
            continue;
        }
        if let Some(reason) = entry.rejection_reason() {
            rejection_reasons.insert(entry.uuid.clone(), reason);
            rejected_mislabeled.push(entry);
        } else {
            accepted.push(entry);
        }
    }
    OtaCatalogFilterReport {
        accepted,
        rejected_mislabeled,
        rejection_reasons,
    }
}

/// 从已通过勘误 E-10 过滤的目录结果中精准选取目标版本的官方 MM3A 基线发布。
///
/// 在 `accepted` 中筛选 `version.trim() == target_version.trim()` 的条目，
/// 并按 `name` 含 `mm3a`、`status == Some(1)`、明确属于 MM3A 产品线的优先级返回首条最佳匹配。
pub fn select_mm3a_official_release<'a>(
    report: &'a OtaCatalogFilterReport,
    target_version: &str,
) -> Option<&'a OtaReleaseEntry> {
    let target = target_version.trim();
    if target.is_empty() {
        return None;
    }
    report
        .accepted
        .iter()
        .filter(|entry| entry.version.trim() == target)
        .min_by_key(|entry| {
            let name_has_mm3a = entry.name.to_ascii_lowercase().contains("mm3a");
            let is_active = entry.status == Some(1);
            let is_mm3a = entry.is_mm3a_release();
            (!name_has_mm3a, !is_active, !is_mm3a)
        })
}

pub(super) fn first_non_empty(
    candidates: impl IntoIterator<Item = Option<String>>,
) -> Option<String> {
    candidates
        .into_iter()
        .flatten()
        .map(|s| s.trim().to_owned())
        .find(|s| !s.is_empty())
}

/// 兼容整数、非负浮点或数字字符串（如线上 `"0"`）的 `u64` 反序列化包装器。
#[derive(Debug, Clone, Copy)]
pub(super) struct FlexU64(pub(super) u64);

impl<'de> Deserialize<'de> for FlexU64 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexU64;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("无符号整数或数字字符串")
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(FlexU64(v))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                u64::try_from(v)
                    .map(FlexU64)
                    .map_err(|_| E::custom(format!("计数字段不能为负数：{v}")))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                let trimmed = v.trim();
                if trimmed.is_empty() {
                    return Ok(FlexU64(0));
                }
                trimmed
                    .parse::<u64>()
                    .map(FlexU64)
                    .map_err(|_| E::custom(format!("无效的无符号整数字段：`{v}`")))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

pub(super) fn deserialize_flexible_u64_default<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<FlexU64>::deserialize(deserializer)?.map_or(0, |v| v.0))
}

/// 兼容数字或数字字符串的 `f32` 反序列化包装器。
#[derive(Debug, Clone, Copy)]
pub(super) struct FlexF32(pub(super) f32);

impl<'de> Deserialize<'de> for FlexF32 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexF32;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("浮点数或数字字符串")
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
                #[allow(clippy::cast_possible_truncation)]
                Ok(FlexF32(v as f32))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                #[allow(clippy::cast_precision_loss)]
                Ok(FlexF32(v as f32))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                #[allow(clippy::cast_precision_loss)]
                Ok(FlexF32(v as f32))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                v.trim()
                    .parse::<f32>()
                    .map(FlexF32)
                    .map_err(|_| E::custom(format!("无效的浮点数值：`{v}`")))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// 兼容整数、浮点或数字字符串的频率（Hz，`u16`）反序列化包装器。
#[derive(Debug, Clone, Copy)]
pub(super) struct FlexFreqHz(pub(super) u16);

impl<'de> Deserialize<'de> for FlexFreqHz {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        fn from_f64<E: serde::de::Error>(v: f64) -> Result<FlexFreqHz, E> {
            if !v.is_finite() || v < 0.0 || v > f64::from(u16::MAX) {
                return Err(E::custom(format!("频率值超出 u16 合法范围：{v}")));
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            Ok(FlexFreqHz(v.round() as u16))
        }

        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexFreqHz;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("频率数值或数字字符串")
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                u16::try_from(v)
                    .map(FlexFreqHz)
                    .map_err(|_| E::custom(format!("频率值超出 u16 范围：{v}")))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                u16::try_from(v)
                    .map(FlexFreqHz)
                    .map_err(|_| E::custom(format!("频率值超出 u16 范围：{v}")))
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                from_f64(v)
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                let trimmed = v.trim();
                if let Ok(u) = trimmed.parse::<u16>() {
                    return Ok(FlexFreqHz(u));
                }
                let f = trimmed
                    .parse::<f64>()
                    .map_err(|_| E::custom(format!("无效的频率字符串：`{v}`")))?;
                from_f64(f)
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// 兼容整数、浮点或数字字符串的 `f64` 反序列化包装器。
#[derive(Debug, Clone, Copy)]
pub(super) struct FlexF64(pub(super) f64);

impl<'de> Deserialize<'de> for FlexF64 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexF64;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("浮点数或数字字符串")
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                if v.is_finite() {
                    Ok(FlexF64(v))
                } else {
                    Err(E::custom("浮点数值必须为有限数"))
                }
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                #[allow(clippy::cast_precision_loss)]
                Ok(FlexF64(v as f64))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                #[allow(clippy::cast_precision_loss)]
                Ok(FlexF64(v as f64))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                let trimmed = v.trim();
                if trimmed.is_empty() {
                    return Ok(FlexF64(0.0));
                }
                let parsed = trimmed
                    .parse::<f64>()
                    .map_err(|_| E::custom(format!("无效的浮点数值：`{v}`")))?;
                if parsed.is_finite() {
                    Ok(FlexF64(parsed))
                } else {
                    Err(E::custom("浮点数值必须为有限数"))
                }
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// 兼容整数或数字字符串的 `i32` 反序列化包装器。
#[derive(Debug, Clone, Copy)]
pub(super) struct FlexI32(pub(super) i32);

impl<'de> Deserialize<'de> for FlexI32 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexI32;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("有符号整数或数字字符串")
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                i32::try_from(v)
                    .map(FlexI32)
                    .map_err(|_| E::custom(format!("整数值超出 i32 范围：{v}")))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                i32::try_from(v)
                    .map(FlexI32)
                    .map_err(|_| E::custom(format!("整数值超出 i32 范围：{v}")))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: serde::de::Error,
            {
                let trimmed = v.trim();
                if trimmed.is_empty() {
                    return Ok(FlexI32(0));
                }
                trimmed
                    .parse::<i32>()
                    .map(FlexI32)
                    .map_err(|_| E::custom(format!("无效的有符号整数字段：`{v}`")))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// 兼容字符串或整数 ID（如详情接口返回整数 `id: 225565`）。
#[derive(Debug, Clone)]
pub(super) struct FlexId(pub(super) String);

impl<'de> Deserialize<'de> for FlexId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = FlexId;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("字符串或整数 ID")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(FlexId(v.to_owned()))
            }

            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(FlexId(v))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(FlexId(v.to_string()))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                Ok(FlexId(v.to_string()))
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

/// 兼容纯字符串标签与线上对象标签（`{ uuid, name }` / `{ uuid, title, type }`）。
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum RawTagItem {
    Plain(String),
    Object {
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        name: Option<String>,
    },
}

impl RawTagItem {
    pub(super) fn into_label(self) -> Option<String> {
        let label = match self {
            Self::Plain(s) => Some(s),
            Self::Object { title, name } => title
                .filter(|s| !s.trim().is_empty())
                .or_else(|| name.filter(|s| !s.trim().is_empty())),
        }?;
        let trimmed = label.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_out_mislabeled_122_and_bad_size_ota_entries() {
        let raw = vec![
            OtaReleaseEntry {
                uuid: "1ce5db76-aa13-4e9f-a9b6-00b756142dcb".to_owned(),
                name: "MM3A 1.2.5".to_owned(),
                version: "1.2.5".to_owned(),
                file: "ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot".to_owned(),
                desc: "Dim LED + +3dB".to_owned(),
                status: Some(1),
                size_bytes: Some(EXPECTED_MM3A_FOT_SIZE_BYTES),
            },
            OtaReleaseEntry {
                uuid: MISLABELED_122_UUID.to_owned(),
                name: "MM3A".to_owned(),
                version: "1.2.2".to_owned(),
                file: "ota-config-file/JKyA4194V462DruyI36F6.bin".to_owned(),
                desc: String::new(),
                status: Some(1),
                size_bytes: Some(MISLABELED_122_SIZE_BYTES),
            },
            OtaReleaseEntry {
                uuid: "bad-size-entry".to_owned(),
                name: "MM3A 9.9.9".to_owned(),
                version: "9.9.9".to_owned(),
                file: "ota-config-file/wrong-size.fot".to_owned(),
                desc: String::new(),
                status: Some(1),
                size_bytes: Some(123_456),
            },
            OtaReleaseEntry {
                uuid: "bad-ext-entry".to_owned(),
                name: "MM3A 1.2.6".to_owned(),
                version: "1.2.6".to_owned(),
                file: "ota-config-file/firmware.bin?sig=abc".to_owned(),
                desc: String::new(),
                status: Some(1),
                size_bytes: Some(EXPECTED_MM3A_FOT_SIZE_BYTES),
            },
            OtaReleaseEntry {
                uuid: "qualcomm-size-disguised-as-fot".to_owned(),
                name: "MM3A 1.2.6".to_owned(),
                version: "1.2.6".to_owned(),
                file: "ota-config-file/disguised.fot".to_owned(),
                desc: String::new(),
                status: Some(1),
                size_bytes: Some(MISLABELED_122_SIZE_BYTES),
            },
        ];

        let report = filter_mm3a_ota_releases(raw);
        assert_eq!(report.accepted.len(), 1);
        assert_eq!(report.accepted[0].version, "1.2.5");
        assert_eq!(
            report.accepted[0].download_url(),
            "https://cdn.moondroplab.tech/ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot"
        );
        assert_eq!(report.rejected_mislabeled.len(), 4);
        assert_eq!(report.rejection_reasons.len(), 4);
        for reason in report.rejection_reasons.values() {
            assert!(reason.contains("E-10"), "拒收原因必须标注 E-10：{reason}");
        }
    }

    #[test]
    fn filters_out_other_products_and_selects_official_mm3a_release_by_priority() {
        let raw = vec![
            OtaReleaseEntry {
                uuid: "edge2-125".to_owned(),
                name: "EDGE2 1.2.5".to_owned(),
                version: "1.2.5".to_owned(),
                file: "ota-config-file/edge2.fot".to_owned(),
                desc: String::new(),
                status: Some(1),
                size_bytes: Some(EXPECTED_MM3A_FOT_SIZE_BYTES),
            },
            OtaReleaseEntry {
                uuid: "moca-125".to_owned(),
                name: "MOCA 1.2.5".to_owned(),
                version: "1.2.5".to_owned(),
                file: "ota-config-file/moca.bin".to_owned(),
                desc: String::new(),
                status: Some(1),
                size_bytes: None,
            },
            OtaReleaseEntry {
                uuid: "mm3a-125-inactive".to_owned(),
                name: "MM3A 1.2.5 beta".to_owned(),
                version: "1.2.5".to_owned(),
                file: "ota-config-file/beta.fot".to_owned(),
                desc: String::new(),
                status: Some(0),
                size_bytes: None,
            },
            OtaReleaseEntry {
                uuid: "md-sp-007-125".to_owned(),
                name: "MD-SP-007 1.2.5".to_owned(),
                version: "1.2.5".to_owned(),
                file: "ota-config-file/mdsp007.fot".to_owned(),
                desc: String::new(),
                status: Some(1),
                size_bytes: None,
            },
            OtaReleaseEntry {
                uuid: MM3A_OFFICIAL_125_UUID.to_owned(),
                name: "MM3A 1.2.5".to_owned(),
                version: "1.2.5".to_owned(),
                file: "ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot".to_owned(),
                desc: "official".to_owned(),
                status: Some(1),
                size_bytes: None,
            },
            OtaReleaseEntry {
                uuid: "legacy-empty-name-124".to_owned(),
                name: String::new(),
                version: "1.2.4".to_owned(),
                file: "ota-config-file/legacy124.fot".to_owned(),
                desc: String::new(),
                status: Some(1),
                size_bytes: Some(EXPECTED_MM3A_FOT_SIZE_BYTES),
            },
        ];

        let report = filter_mm3a_ota_releases(raw);
        assert_eq!(report.accepted.len(), 4);
        assert_eq!(report.rejected_mislabeled.len(), 0);
        assert!(
            report
                .accepted
                .iter()
                .all(|e| !e.name.contains("EDGE2") && !e.name.contains("MOCA"))
        );

        let selected =
            select_mm3a_official_release(&report, " 1.2.5 ").expect("应精准选中 MM3A 1.2.5");
        assert_eq!(selected.uuid, MM3A_OFFICIAL_125_UUID);
        assert_eq!(
            select_mm3a_official_release(&report, "1.2.4").map(|e| e.uuid.as_str()),
            Some("legacy-empty-name-124")
        );
        assert!(select_mm3a_official_release(&report, "").is_none());
        assert!(select_mm3a_official_release(&report, "9.9.9").is_none());
    }
}
