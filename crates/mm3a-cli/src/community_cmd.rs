//! 水月雨官方社区（`mitsukiai`）子命令实现。
//!
//! 严格遵循零凭据泄露原则：密码仅从环境变量读取，所有 JSON / 文本输出与日志绝不回显密码或 Token。

use std::path::PathBuf;
use std::sync::Arc;

use clap::ValueEnum;
use mm3a_community::{
    AccountLoginRequest, CommunityClient, CommunityClientConfig, CommunityRegion, CredentialStore,
    IsolatedFileCredentialStore, LayeredCredentialStore, PeqListQuery, SystemKeyringBridge,
    UnavailableKeyringBackend, mask_account_hint,
};
use mm3a_storage::StoragePaths;
use serde_json::{Value, json};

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

/// 通过统一 `mm3a_storage::StoragePaths::resolve_shared()` 解析与 Studio/Daemon 共享的隔离凭据目录（Fail-Closed，禁止回退共享 `/tmp`）。
fn resolve_credentials_dir() -> Result<PathBuf, CliError> {
    let paths = StoragePaths::resolve_shared().map_err(|err| {
        CliError::invalid_args(
            format!("无法解析用户隔离凭据目录：{err}"),
            Some(json!({ "reason": "credentials_dir_unavailable" })),
        )
    })?;
    Ok(paths.config_dir)
}

fn build_credential_store() -> Result<Arc<dyn CredentialStore>, CliError> {
    let dir = resolve_credentials_dir()?;
    Ok(Arc::new(LayeredCredentialStore::with_keyring_and_file(
        SystemKeyringBridge::new(Arc::new(UnavailableKeyringBackend)),
        IsolatedFileCredentialStore::new(dir),
    )))
}

fn build_client(
    region: CommunityRegion,
) -> Result<(CommunityClient, Arc<dyn CredentialStore>), CliError> {
    let store = build_credential_store()?;
    let cfg = CommunityClientConfig {
        credential_store: Some(Arc::clone(&store)),
        ..CommunityClientConfig::for_region(region)
    };
    let client = CommunityClient::with_config(cfg)?;
    Ok((client, store))
}

pub fn cmd_status(region_arg: RegionArg) -> Result<(Value, String), CliError> {
    let api_region = region_arg.to_api_region();
    let store = build_credential_store()?;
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

pub async fn cmd_login(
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
    let tokens = client.login(&req).await?;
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

pub async fn cmd_logout(region_arg: RegionArg) -> Result<(Value, String), CliError> {
    let api_region = region_arg.to_api_region();
    let (client, store) = build_client(api_region)?;
    let existing = client.restore_session().await?;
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

    let logout_result = client.logout().await;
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

pub async fn cmd_list(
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
        ..PeqListQuery::default()
    };
    let resp = client.list_peq_configs(&list_query).await?;
    let count = resp.list.len();
    let total = resp.total;
    let data = serde_json::to_value(resp)
        .map_err(|err| CliError::internal_error(format!("序列化社区 PEQ 列表失败：{err}")))?;
    let text = format!("共获取 {count} 条社区 PEQ（总计 {total} 条）");
    Ok((data, text))
}

pub async fn cmd_like(region_arg: RegionArg, id: &str) -> Result<(Value, String), CliError> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Err(CliError::invalid_args("社区 PEQ 配置 ID 不能为空", None));
    }
    let api_region = region_arg.to_api_region();
    let (client, _store) = build_client(api_region)?;
    let _ = client.restore_session().await?;
    let raw = client.add_peq_like(trimmed).await?;
    let data = json!({
        "region": region_arg.as_key(),
        "id": trimmed,
        "liked": true,
        "response": raw,
    });
    Ok((data, format!("已为社区 PEQ `{trimmed}` 点赞")))
}
