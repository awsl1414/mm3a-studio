//! 水月雨官方社区多区域矩阵与统一 URL 构造器（`{host}api/{version}/{path}`）。

use serde::{Deserialize, Serialize};

/// 官方公共产品、社区 PEQ、账号认证与 OTA 元数据生产服务基址（`cdn-service`）。
pub const CDN_SERVICE_BASE_URL: &str = "https://cdn-service.moondroplab.tech";
/// 中国区静态资源 CDN 基址（PEQ `.txt` 配置文件 / 固件 / 频响曲线）。
pub const CDN_STATIC_BASE_URL: &str = "https://cdn.moondroplab.tech";
/// 海外/港澳台/日本区静态资源 CDN 基址。
pub const CDN_OVERSEAS_STATIC_BASE_URL: &str = "https://kaigai.cdn.moondroplab.tech";
/// 历史/AI 服务域名（`mitsukiai`，`/api/v2/peq-configs/*` 返回 404，保留常量以兼容旧调用方）。
pub const MITSUKIAI_BASE_URL: &str = "https://mitsukiai.moondroplab.tech";
/// 移动 App 侧历史/AI 服务域名（`mitsukiai-app`）。
pub const MITSUKIAI_APP_BASE_URL: &str = "https://mitsukiai-app.moondroplab.tech";
/// 中国区 Web Hub 站点地址。
pub const HUB_WEB_BASE_URL: &str = "https://hub.moondroplab.tech";
/// 国际/港澳台区 Web Hub 站点地址。
pub const HUB_WEB_GLOBAL_BASE_URL: &str = "https://hub.moondroplab.com";
/// 日本区 Web Hub 站点地址。
pub const HUB_WEB_JP_BASE_URL: &str = "https://hub.moondrop.co.jp";

/// 水月雨官方社区区域配置枚举，严格对齐 `api/moondrop-community/openapi.json`。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub enum CommunityRegion {
    /// 中国大陆区（`hub.moondroplab.tech`，支持邮箱与手机号登录，认证版本 `v2`）。
    #[default]
    Cn,
    /// 国际区（`hub.moondroplab.com`，仅邮箱登录，认证版本 `v1`）。
    Global,
    /// 港澳台区（`hub.moondroplab.com`，仅邮箱登录，认证版本 `v1`）。
    Hmt,
    /// 日本区（`hub.moondrop.co.jp`，仅邮箱登录，认证版本 `v1`）。
    Jp,
}

impl CommunityRegion {
    /// 全部受支持区域列表。
    pub const ALL: [Self; 4] = [Self::Cn, Self::Global, Self::Hmt, Self::Jp];

    /// 返回与 JSON / 凭据库账号键一致的小写区域标识。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cn => "cn",
            Self::Global => "global",
            Self::Hmt => "hmt",
            Self::Jp => "jp",
        }
    }

    /// 从小写区域键解析 `CommunityRegion`。
    pub fn from_region_key(raw: &str) -> Option<Self> {
        match raw {
            "cn" => Some(Self::Cn),
            "global" => Some(Self::Global),
            "hmt" => Some(Self::Hmt),
            "jp" => Some(Self::Jp),
            _ => None,
        }
    }

    /// 区域对应的 Web Hub 站点地址（带尾斜杠）。
    pub const fn hub_site(self) -> &'static str {
        match self {
            Self::Cn => "https://hub.moondroplab.tech/",
            Self::Global | Self::Hmt => "https://hub.moondroplab.com/",
            Self::Jp => "https://hub.moondrop.co.jp/",
        }
    }

    /// 区域对应的社区与账号 API 生产主站（带尾斜杠，线上实测由 `cdn-service` 统一承载）。
    pub const fn community_api_base(self) -> &'static str {
        "https://cdn-service.moondroplab.tech/"
    }

    /// 区域对应的移动 App 侧历史/AI API 主站（带尾斜杠）。
    pub const fn app_api_base(self) -> &'static str {
        "https://mitsukiai-app.moondroplab.tech/"
    }

    /// 区域对应的产品与 OTA 目录服务基址（带尾斜杠）。
    pub const fn catalog_api_base(self) -> &'static str {
        "https://cdn-service.moondroplab.tech/"
    }

    /// 区域对应的静态资源 CDN 基址（带尾斜杠）。
    pub const fn cdn_base(self) -> &'static str {
        match self {
            Self::Cn => "https://cdn.moondroplab.tech/",
            Self::Global | Self::Hmt | Self::Jp => "https://kaigai.cdn.moondroplab.tech/",
        }
    }

    /// 区域对应的静态资源 CDN 基址（`cdn_base` 语义别名，供 PEQ `.txt` 与固件下载使用）。
    pub const fn cdn_static_base(self) -> &'static str {
        self.cdn_base()
    }

    /// 区域允许的登录方式。
    pub const fn login_methods(self) -> &'static [&'static str] {
        match self {
            Self::Cn => &["email", "phone"],
            Self::Global | Self::Hmt | Self::Jp => &["email"],
        }
    }

    /// 区域对应的认证 API 版本标识（中国区为 `v2`，海外区为 `v1`）。
    pub const fn auth_api_version(self) -> &'static str {
        match self {
            Self::Cn => "v2",
            Self::Global | Self::Hmt | Self::Jp => "v1",
        }
    }

    /// 区域对应的账号登录相对路径（`api/v2/` 下）。
    pub const fn login_path(self) -> &'static str {
        match self {
            Self::Cn => "account/login",
            Self::Global | Self::Hmt | Self::Jp => "account/global/login",
        }
    }

    /// 区域对应的账号注册相对路径（`api/v2/` 下）。
    pub const fn register_path(self) -> &'static str {
        match self {
            Self::Cn => "account",
            Self::Global | Self::Hmt | Self::Jp => "account/global",
        }
    }

    /// 按 `{host}api/{version}/{path}` 规则拼装社区 API 完整 URL。
    pub fn community_api_url(self, version: &str, path: &str) -> String {
        build_api_url(self.community_api_base(), version, path)
    }

    /// 按 `{host}api/{version}/{path}` 规则拼装目录服务 API 完整 URL。
    pub fn catalog_api_url(self, version: &str, path: &str) -> String {
        build_api_url(self.catalog_api_base(), version, path)
    }

    /// 将相对文件路径拼装为该区域对应的 CDN 下载链接。
    pub fn cdn_download_url(self, file: &str) -> String {
        resolve_cdn_url(self.cdn_base(), file)
    }
}

/// 统一按 `{host}api/{version}/{path}` 构造 API URL，自动规整首尾斜杠。
pub fn build_api_url(host: &str, version: &str, path: &str) -> String {
    let normalized_host = host.trim_end_matches('/');
    let normalized_version = version.trim_matches('/');
    let normalized_path = path.trim_start_matches('/');
    format!("{normalized_host}/api/{normalized_version}/{normalized_path}")
}

/// 若 `file` 已为完整 HTTP(S) URL 则原样返回，否则拼装至指定 CDN 基址。
pub fn resolve_cdn_url(cdn_base: &str, file: &str) -> String {
    if file.starts_with("http://") || file.starts_with("https://") {
        file.to_owned()
    } else {
        format!(
            "{}/{}",
            cdn_base.trim_end_matches('/'),
            file.trim_start_matches('/')
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_urls_for_all_four_regions() {
        let cases = [
            (
                CommunityRegion::Cn,
                "https://hub.moondroplab.tech/",
                "https://cdn.moondroplab.tech/",
                "v2",
                "account/login",
            ),
            (
                CommunityRegion::Global,
                "https://hub.moondroplab.com/",
                "https://kaigai.cdn.moondroplab.tech/",
                "v1",
                "account/global/login",
            ),
            (
                CommunityRegion::Hmt,
                "https://hub.moondroplab.com/",
                "https://kaigai.cdn.moondroplab.tech/",
                "v1",
                "account/global/login",
            ),
            (
                CommunityRegion::Jp,
                "https://hub.moondrop.co.jp/",
                "https://kaigai.cdn.moondroplab.tech/",
                "v1",
                "account/global/login",
            ),
        ];

        for (region, expected_hub, expected_cdn, expected_auth_ver, expected_login_path) in cases {
            assert_eq!(region.hub_site(), expected_hub);
            assert_eq!(region.cdn_base(), expected_cdn);
            assert_eq!(region.cdn_static_base(), expected_cdn);
            assert_eq!(region.auth_api_version(), expected_auth_ver);
            assert_eq!(region.login_path(), expected_login_path);
            assert_eq!(
                region.community_api_url("v2", region.login_path()),
                format!("https://cdn-service.moondroplab.tech/api/v2/{expected_login_path}")
            );
            assert_eq!(
                region.catalog_api_url("v1", "/ota-configs/all"),
                "https://cdn-service.moondroplab.tech/api/v1/ota-configs/all"
            );
            assert_eq!(
                region.cdn_download_url("/ota-config-file/test.fot"),
                format!("{expected_cdn}ota-config-file/test.fot")
            );
        }

        assert_eq!(CommunityRegion::Cn.login_methods(), &["email", "phone"]);
        assert_eq!(CommunityRegion::Global.login_methods(), &["email"]);
        assert_eq!(CommunityRegion::Hmt.login_methods(), &["email"]);
        assert_eq!(CommunityRegion::Jp.login_methods(), &["email"]);
    }

    #[test]
    fn normalizes_slashes_in_build_api_url() {
        assert_eq!(
            build_api_url("http://127.0.0.1:8080/", "/v2/", "/peq-configs/all"),
            "http://127.0.0.1:8080/api/v2/peq-configs/all"
        );
        assert_eq!(
            build_api_url("http://127.0.0.1:8080", "v1", "products/all"),
            "http://127.0.0.1:8080/api/v1/products/all"
        );
    }
}
