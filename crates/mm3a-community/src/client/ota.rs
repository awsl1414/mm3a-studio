//! 官方 MM3A `.fot` 固件容器安全下载接口（勘误 E-10 Fail-Closed 门禁 + SSRF 白名单 + 双 CDN 容灾）。

use reqwest::Url;

use crate::error::CommunityError;
use crate::models::{EXPECTED_MM3A_FOT_SIZE_BYTES, OtaReleaseEntry, select_mm3a_official_release};

use super::CommunityClient;
use super::DEFAULT_OTA_DOWNLOAD_TIMEOUT;
use super::http::read_bounded_response_bytes;
use super::presets::{
    ALLOWED_OFFICIAL_CDN_HOSTS, validate_and_resolve_cdn_file_url, validate_official_cdn_parsed_url,
};

/// 官方 `.fot` 下载有界读取上限（2 MiB，防止上游异常超大文件导致 OOM）。
pub(super) const MAX_OTA_FOT_BYTES: usize = 2 * 1024 * 1024;

impl CommunityClient {
    /// 安全下载并校验官方 MM3A `.fot` 固件容器字节流。
    ///
    /// 安全门禁：
    /// 1. 复核 `entry.rejection_reason()`，命中勘误 E-10 或非 `.fot` 立即 Fail-Closed 拒绝；
    /// 2. 仅允许官方静态 CDN（`cdn.moondroplab.tech` / `kaigai.cdn.moondroplab.tech`）
    ///    或与当前客户端 `cdn_base` 严格同源的地址，且重定向落地后二次校验白名单；
    /// 3. 流式有界读取（上限 2 MiB），并校验实际字节数精确等于 `EXPECTED_MM3A_FOT_SIZE_BYTES`（`857,088 B`）；
    /// 4. 未自定义 `cdn_base` 时，若主 CDN 因网络/HTTP 错误失败，自动尝试另一官方静态 CDN 一次。
    pub async fn download_official_ota_fot(
        &self,
        entry: &OtaReleaseEntry,
    ) -> Result<Vec<u8>, CommunityError> {
        if !entry.is_mm3a_release() {
            return Err(CommunityError::InvalidPathSegment {
                param: "ota_release",
                reason: format!(
                    "拒绝下载非 MM3A 型号固件包（uuid={}, name={}）",
                    entry.uuid, entry.name
                ),
            });
        }
        if let Some(reason) = entry.rejection_reason() {
            return Err(CommunityError::InvalidPathSegment {
                param: "ota_release",
                reason,
            });
        }

        let primary_url = validate_and_resolve_cdn_file_url(&self.cdn_base, &entry.file)?;
        match self.fetch_and_verify_fot_url(&primary_url).await {
            Ok(bytes) => Ok(bytes),
            Err(err) if self.has_custom_cdn_base || is_non_retryable_fot_error(&err) => Err(err),
            Err(primary_err) => {
                let Some(fallback_url) = alternate_official_cdn_url(&primary_url) else {
                    return Err(primary_err);
                };
                self.fetch_and_verify_fot_url(&fallback_url)
                    .await
                    .map_err(|fallback_err| attach_primary_cdn_error(&primary_err, fallback_err))
            }
        }
    }

    /// 一步拉取官方 OTA 目录、执行勘误 E-10 与型号过滤、精准选中目标版本并安全下载 `.fot` 容器。
    pub async fn fetch_and_download_mm3a_official_fot(
        &self,
        target_version: &str,
    ) -> Result<(OtaReleaseEntry, Vec<u8>), CommunityError> {
        let target = target_version.trim();
        if target.is_empty() {
            return Err(CommunityError::InvalidPathSegment {
                param: "target_version",
                reason: "目标固件版本号不能为空".to_owned(),
            });
        }

        let report = self.fetch_mm3a_ota_releases().await?;
        let entry = select_mm3a_official_release(&report, target)
            .cloned()
            .ok_or_else(|| CommunityError::NotFound {
                endpoint: "GET api/v1/ota-configs/all".to_owned(),
                message: format!("官方 OTA 目录中未找到通过勘误 E-10 校验的 MM3A {target} 版本"),
            })?;
        let bytes = self.download_official_ota_fot(&entry).await?;
        Ok((entry, bytes))
    }

    async fn fetch_and_verify_fot_url(&self, raw_url: &str) -> Result<Vec<u8>, CommunityError> {
        let label = "GET cdn/ota-config-file";
        let parsed = Url::parse(raw_url).map_err(|_| CommunityError::InvalidPathSegment {
            param: "file",
            reason: "OTA 固件 URL 格式非法".to_owned(),
        })?;
        validate_official_cdn_parsed_url(&parsed, &self.cdn_base, "file")?;

        let resp = self
            .send_json_request(
                self.cdn_http
                    .get(parsed)
                    .timeout(DEFAULT_OTA_DOWNLOAD_TIMEOUT),
                label,
            )
            .await?;
        // 严格收紧落地主机白名单：不允许经由 API 域名的重定向策略混入非静态 CDN 主机。
        validate_official_cdn_parsed_url(resp.url(), &self.cdn_base, "file")?;

        // CDN/WAF 拦截页常返回 HTTP 200 text/html；将其映射为可 failover 的 Transport 错误以便切换备用官方 CDN。
        let content_type_is_html = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(is_html_content_type);
        if content_type_is_html {
            return Err(CommunityError::Transport {
                endpoint: label.to_owned(),
                message: "CDN 返回非预期的 HTML 拦截页面（text/html），尝试切换备用官方 CDN"
                    .to_owned(),
            });
        }

        let bytes = read_bounded_response_bytes(resp, MAX_OTA_FOT_BYTES, label).await?;
        if looks_like_html_payload(&bytes) {
            return Err(CommunityError::Transport {
                endpoint: label.to_owned(),
                message: "CDN 响应载荷为 HTML 页面而非 .fot 二进制固件，尝试切换备用官方 CDN"
                    .to_owned(),
            });
        }
        let actual_len = bytes.len() as u64;
        if actual_len != EXPECTED_MM3A_FOT_SIZE_BYTES {
            return Err(CommunityError::Decode {
                endpoint: label.to_owned(),
                message: format!(
                    "勘误 E-10：下载的官方 .fot 文件大小 {actual_len} B 与合法 MM3A 容器精确大小 {EXPECTED_MM3A_FOT_SIZE_BYTES} B 不符"
                ),
            });
        }
        Ok(bytes)
    }
}

fn is_html_content_type(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    lower.contains("text/html") || lower.contains("application/xhtml")
}

fn looks_like_html_payload(bytes: &[u8]) -> bool {
    let trimmed = bytes.iter().copied().skip_while(u8::is_ascii_whitespace);
    let prefix: Vec<u8> = trimmed.take(16).map(|b| b.to_ascii_lowercase()).collect();
    prefix.starts_with(b"<html") || prefix.starts_with(b"<!doctype")
}

/// 安全拦截或体积/解码校验失败不得静默回退至另一 CDN，避免掩盖 E-10 或 SSRF 异常。
const fn is_non_retryable_fot_error(err: &CommunityError) -> bool {
    matches!(
        err,
        CommunityError::InvalidPathSegment { .. } | CommunityError::Decode { .. }
    )
}

/// 双官方 CDN 均失败时保留主 CDN 错误上下文，同时维持备用 CDN 的结构化错误类型。
fn attach_primary_cdn_error(
    primary_err: &CommunityError,
    fallback_err: CommunityError,
) -> CommunityError {
    match fallback_err {
        CommunityError::Transport { endpoint, message } => CommunityError::Transport {
            endpoint,
            message: format!("{message}（主官方 CDN 先前失败：{primary_err}）"),
        },
        CommunityError::ServerError {
            endpoint,
            status,
            message,
        } => CommunityError::ServerError {
            endpoint,
            status,
            message: format!("{message}（主官方 CDN 先前失败：{primary_err}）"),
        },
        CommunityError::HttpStatus {
            endpoint,
            status,
            message,
        } => CommunityError::HttpStatus {
            endpoint,
            status,
            message: format!("{message}（主官方 CDN 先前失败：{primary_err}）"),
        },
        CommunityError::NotFound { endpoint, message } => CommunityError::NotFound {
            endpoint,
            message: format!("{message}（主官方 CDN 先前失败：{primary_err}）"),
        },
        CommunityError::Decode { endpoint, message } => CommunityError::Decode {
            endpoint,
            message: format!("{message}（主官方 CDN 先前失败：{primary_err}）"),
        },
        CommunityError::InvalidPathSegment { param, reason } => {
            CommunityError::InvalidPathSegment {
                param,
                reason: format!("{reason}（主官方 CDN 先前失败：{primary_err}）"),
            }
        }
        other => CommunityError::Transport {
            endpoint: "GET cdn/ota-config-file".to_owned(),
            message: format!("备用官方 CDN 失败：{other}（主官方 CDN 先前失败：{primary_err}）"),
        },
    }
}

/// 在中国区与海外官方静态 CDN 主机之间互换（`cdn.moondroplab.tech` ↔ `kaigai.cdn.moondroplab.tech`）。
fn alternate_official_cdn_url(primary_url: &str) -> Option<String> {
    let mut parsed = Url::parse(primary_url).ok()?;
    if parsed.scheme() != "https" || parsed.port().is_some_and(|p| p != 443) {
        return None;
    }
    let host = parsed.host_str()?;
    let alt_host = if host.eq_ignore_ascii_case(ALLOWED_OFFICIAL_CDN_HOSTS[0]) {
        ALLOWED_OFFICIAL_CDN_HOSTS[1]
    } else if host.eq_ignore_ascii_case(ALLOWED_OFFICIAL_CDN_HOSTS[1]) {
        ALLOWED_OFFICIAL_CDN_HOSTS[0]
    } else {
        return None;
    };
    parsed.set_host(Some(alt_host)).ok()?;
    Some(parsed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swaps_between_official_cn_and_overseas_cdn_hosts_only() {
        assert_eq!(
            alternate_official_cdn_url(
                "https://cdn.moondroplab.tech/ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot"
            )
            .as_deref(),
            Some("https://kaigai.cdn.moondroplab.tech/ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot")
        );
        assert_eq!(
            alternate_official_cdn_url(
                "https://kaigai.cdn.moondroplab.tech/ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot"
            )
            .as_deref(),
            Some("https://cdn.moondroplab.tech/ota-config-file/SUt5OPW3Gc9Ami4Xk2Kr6.fot")
        );
        assert!(
            alternate_official_cdn_url("http://127.0.0.1:8080/ota-config-file/a.fot").is_none()
        );
        assert!(
            alternate_official_cdn_url("https://cdn.moondroplab.tech:8443/ota-config-file/a.fot")
                .is_none()
        );
        assert!(
            alternate_official_cdn_url("https://evil.example.com/ota-config-file/a.fot").is_none()
        );
    }

    #[test]
    fn detects_cdn_waf_html_responses_without_matching_binary_headers() {
        assert!(is_html_content_type("text/html; charset=utf-8"));
        assert!(is_html_content_type("Application/XHTML+xml"));
        assert!(!is_html_content_type("application/octet-stream"));

        assert!(looks_like_html_payload(
            b"<!DOCTYPE html><html><body>WAF</body></html>"
        ));
        assert!(looks_like_html_payload(b"  \r\n  <html>forbidden</html>"));
        assert!(!looks_like_html_payload(b"APPUHDR5\x00\x01\x02"));
        assert!(!looks_like_html_payload(b"\x55\xaa\x01\x02"));
        assert!(!is_non_retryable_fot_error(&CommunityError::Transport {
            endpoint: "GET cdn/ota-config-file".to_owned(),
            message: "waf html".to_owned(),
        }));
        assert!(is_non_retryable_fot_error(&CommunityError::Decode {
            endpoint: "GET cdn/ota-config-file".to_owned(),
            message: "e10 wrong size".to_owned(),
        }));
    }

    #[test]
    fn failover_error_preserves_primary_cdn_failure_context() {
        let primary = CommunityError::ServerError {
            endpoint: "GET cdn/ota-config-file".to_owned(),
            status: 502,
            message: "primary waf 502".to_owned(),
        };
        let fallback = CommunityError::Transport {
            endpoint: "GET cdn/ota-config-file".to_owned(),
            message: "secondary connect reset".to_owned(),
        };
        let combined = attach_primary_cdn_error(&primary, fallback);
        let msg = combined.to_string();
        assert!(msg.contains("secondary connect reset"), "{msg}");
        assert!(msg.contains("primary waf 502"), "{msg}");
    }
}
