//! 水月雨官方社区（`mitsukiai`）子命令实现。
//!
//! 严格遵循零凭据泄露原则：密码仅从环境变量读取，所有 JSON / 文本输出与日志绝不回显密码或 Token。

use std::path::PathBuf;
use std::sync::Arc;

use clap::ValueEnum;
use mm3a_community::{
    AccountLoginRequest, CommunityClient, CommunityClientConfig, CommunityRegion, CredentialStore,
    IsolatedFileCredentialStore, PeqListQuery, mask_account_hint,
};
use serde_json::{Value, json};

use crate::backend::run_async;
use crate::error::CliError;

/// `community` 区域 CLI 参数。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RegionArg {
    #[default]
    Cn,
    En,
    Global,
    Hmt,
    Jp,
    Kr,
}

impl RegionArg {
    pub const fn as_key(self) -> &'static str {
        match self {
            Self::Cn => "cn",
            Self::En => "en",
            Self::Global => "global",
            Self::Hmt => "hmt",
            Self::Jp => "jp",
            Self::Kr => "kr",
        }
    }

    pub const fn to_api_region(self) -> CommunityRegion {
        match self {
            Self::Cn => CommunityRegion::Cn,
            Self::En | Self::Global | Self::Kr => CommunityRegion::Global,
            Self::Hmt => CommunityRegion::Hmt,
            Self::Jp => CommunityRegion::Jp,
        }
    }
}

/// 解析 CLI 隔离凭据存储目录（与普通偏好文件分离）。
fn resolve_credentials_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("MM3A_CONFIG_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("mm3a-studio");
    }
    if let Some(home) = std::env::var_os("HOME")
        && !home.is_empty()
    {
        return PathBuf::from(home).join(".config").join("mm3a-studio");
    }
    if let Some(appdata) = std::env::var_os("APPDATA")
        && !appdata.is_empty()
    {
        return PathBuf::from(appdata).join("mm3a-studio");
    }
    std::env::temp_dir().join("mm3a-studio")
}

fn build_client(
    region: CommunityRegion,
) -> Result<(CommunityClient, Arc<dyn CredentialStore>), CliError> {
    let store: Arc<dyn CredentialStore> =
        Arc::new(IsolatedFileCredentialStore::new(resolve_credentials_dir()));
    let cfg = CommunityClientConfig {
        credential_store: Some(Arc::clone(&store)),
        ..CommunityClientConfig::for_region(region)
    };
    let client = CommunityClient::with_config(cfg)?;
    Ok((client, store))
}

pub fn cmd_status(region_arg: RegionArg) -> Result<(Value, String), CliError> {
    let api_region = region_arg.to_api_region();
    let store = IsolatedFileCredentialStore::new(resolve_credentials_dir());
    let stored = store.load(api_region)?;
    let regions: Vec<&'static str> = store
        .list_regions()?
        .into_iter()
        .map(CommunityRegion::as_str)
        .collect();

    let (logged_in, account_hint, expires_at_unix_sec) = match stored {
        Some(creds) => (
            true,
            creds.account_hint,
            Some(creds.tokens.expires_at_unix_sec),
        ),
        None => (false, None, None),
    };

    let data = json!({
        "region": region_arg.as_key(),
        "apiRegion": api_region.as_str(),
        "loggedIn": logged_in,
        "accountHint": account_hint,
        "expiresAtUnixSec": expires_at_unix_sec,
        "savedRegions": regions,
    });
    let text = if logged_in {
        format!(
            "社区区域 {}（{}）已登录：{}",
            region_arg.as_key(),
            api_region.as_str(),
            account_hint.as_deref().unwrap_or("***")
        )
    } else {
        format!(
            "社区区域 {}（{}）未登录",
            region_arg.as_key(),
            api_region.as_str()
        )
    };
    Ok((data, text))
}

pub fn cmd_login(
    region_arg: RegionArg,
    account: &str,
    password_env: Option<&str>,
) -> Result<(Value, String), CliError> {
    let trimmed_account = account.trim();
    if trimmed_account.is_empty() {
        return Err(CliError::invalid_args("社区登录账号不能为空", None));
    }
    let env_name = password_env.unwrap_or("MM3A_COMMUNITY_PASSWORD");
    let password = std::env::var(env_name).map_err(|_| {
        CliError::invalid_args(
            format!("未找到密码环境变量 `{env_name}`，请通过 --password-env 指定非空环境变量"),
            Some(json!({ "passwordEnv": env_name })),
        )
    })?;
    if password.is_empty() {
        return Err(CliError::invalid_args(
            format!("密码环境变量 `{env_name}` 不能为空"),
            Some(json!({ "passwordEnv": env_name })),
        ));
    }

    let api_region = region_arg.to_api_region();
    let (client, _store) = build_client(api_region)?;
    let req = AccountLoginRequest {
        account: trimmed_account.to_owned(),
        password,
    };
    let tokens = run_async(client.login(&req))??;
    let hint = mask_account_hint(trimmed_account);

    // 严格脱敏：响应中绝不回显 password、accessToken 或 refreshToken。
    let data = json!({
        "region": region_arg.as_key(),
        "apiRegion": api_region.as_str(),
        "loggedIn": true,
        "accountHint": hint,
        "expiresAtUnixSec": tokens.expires_at_unix_sec,
    });
    let text = format!(
        "社区登录成功：区域 {}（{}），账号 {hint}",
        region_arg.as_key(),
        api_region.as_str()
    );
    Ok((data, text))
}

pub fn cmd_logout(region_arg: RegionArg) -> Result<(Value, String), CliError> {
    let api_region = region_arg.to_api_region();
    let (client, store) = build_client(api_region)?;
    let existing = run_async(client.restore_session())??;
    if existing.is_none() {
        store.delete(api_region)?;
        let data = json!({
            "region": region_arg.as_key(),
            "apiRegion": api_region.as_str(),
            "loggedOut": true,
            "hadSession": false,
        });
        return Ok((
            data,
            format!("区域 {} 当前无已保存会话", region_arg.as_key()),
        ));
    }

    let logout_result = run_async(client.logout())?;
    if let Err(err) = logout_result {
        let _ = store.delete(api_region);
        return Err(err.into());
    }
    let data = json!({
        "region": region_arg.as_key(),
        "apiRegion": api_region.as_str(),
        "loggedOut": true,
        "hadSession": true,
    });
    Ok((
        data,
        format!("已退出社区区域 {} 并清除本地凭据", region_arg.as_key()),
    ))
}

pub fn cmd_list(
    region_arg: RegionArg,
    query: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
) -> Result<(Value, String), CliError> {
    let api_region = region_arg.to_api_region();
    let (client, _store) = build_client(api_region)?;
    let list_query = PeqListQuery {
        page,
        page_size,
        keyword: query,
        model: Some("MM3A".to_owned()),
        tag_id: None,
    };
    let resp = run_async(client.list_peq_configs(&list_query))??;
    let count = resp.list.len();
    let total = resp.total;
    let data = serde_json::to_value(resp)
        .map_err(|err| CliError::internal_error(format!("序列化社区 PEQ 列表失败：{err}")))?;
    let text = format!("共获取 {count} 条社区 PEQ（总计 {total} 条）");
    Ok((data, text))
}

pub fn cmd_like(region_arg: RegionArg, id: &str) -> Result<(Value, String), CliError> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Err(CliError::invalid_args("社区 PEQ 配置 ID 不能为空", None));
    }
    let api_region = region_arg.to_api_region();
    let (client, _store) = build_client(api_region)?;
    let _ = run_async(client.restore_session())??;
    let raw = run_async(client.add_peq_like(trimmed))??;
    let data = json!({
        "region": region_arg.as_key(),
        "id": trimmed,
        "liked": true,
        "response": raw,
    });
    Ok((data, format!("已为社区 PEQ `{trimmed}` 点赞")))
}
