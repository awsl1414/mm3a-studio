//! AI 对话会话（`ai_conversations`）与消息明细（`ai_messages`）仓储及防密钥泄漏护栏。
//!
//! 写入 `ai_conversations` / `ai_messages` 前必须通过高置信明文凭据扫描，确保 L2 业务数据库永不混入 L4 密钥。

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{StorageError, StorageResult};

/// 会话标题最大字符数。
pub const MAX_AI_CONVERSATION_TITLE_CHARS: usize = 120;

/// AI 对话业务场景。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AiScene {
    PeqTuning,
    MascotChat,
    Diagnostics,
}

impl AiScene {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PeqTuning => "peq_tuning",
            Self::MascotChat => "mascot_chat",
            Self::Diagnostics => "diagnostics",
        }
    }

    pub fn from_db_str(raw: &str) -> StorageResult<Self> {
        match raw {
            "peq_tuning" => Ok(Self::PeqTuning),
            "mascot_chat" => Ok(Self::MascotChat),
            "diagnostics" => Ok(Self::Diagnostics),
            other => Err(StorageError::CorruptDatabase {
                detail: format!("ai_conversations.scene 存在未知值 `{other}`"),
            }),
        }
    }
}

/// AI 消息角色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AiMessageRole {
    User,
    Assistant,
    System,
}

impl AiMessageRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::System => "system",
        }
    }

    pub fn from_db_str(raw: &str) -> StorageResult<Self> {
        match raw {
            "user" => Ok(Self::User),
            "assistant" => Ok(Self::Assistant),
            "system" => Ok(Self::System),
            other => Err(StorageError::CorruptDatabase {
                detail: format!("ai_messages.role 存在未知值 `{other}`"),
            }),
        }
    }
}

/// AI 消息来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AiMessageSource {
    RemoteLlm,
    LocalRuleFallback,
    UserInput,
}

impl AiMessageSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RemoteLlm => "remote_llm",
            Self::LocalRuleFallback => "local_rule_fallback",
            Self::UserInput => "user_input",
        }
    }

    pub fn from_db_str(raw: &str) -> StorageResult<Self> {
        match raw {
            "remote_llm" => Ok(Self::RemoteLlm),
            "local_rule_fallback" => Ok(Self::LocalRuleFallback),
            "user_input" => Ok(Self::UserInput),
            other => Err(StorageError::CorruptDatabase {
                detail: format!("ai_messages.source 存在未知值 `{other}`"),
            }),
        }
    }
}

/// AI 对话会话元数据（对应 `ai_conversations` 表）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiConversation {
    pub id: String,
    pub scene: AiScene,
    pub title: String,
    #[serde(default = "default_provider_id")]
    pub provider_id: String,
    #[serde(default)]
    pub model_id: String,
    #[serde(default)]
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

fn default_provider_id() -> String {
    "offline_rule".to_owned()
}

/// AI 对话单条消息记录（对应 `ai_messages` 表）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AiMessage {
    pub id: String,
    pub conversation_id: String,
    pub role: AiMessageRole,
    pub content: String,
    pub source: AiMessageSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structured_json: Option<Value>,
    pub created_at: i64,
}

/// 高置信明文凭据前缀清单（精确匹配前缀并要求位于词边界或行首，减少普通文本误报）。
const HIGH_CONFIDENCE_PREFIXES: &[(&str, &str)] = &[
    ("sk-ant-", "anthropic_api_key"),
    ("sk-proj-", "openai_project_api_key"),
    ("sk-svcacct-", "openai_service_account_key"),
    ("sk-admin-", "openai_admin_key"),
    ("sk-or-v1-", "openrouter_api_key"),
    ("AIzaSy", "google_api_key"),
    ("ghp_", "github_pat_classic"),
    ("gho_", "github_oauth_token"),
    ("ghu_", "github_user_token"),
    ("ghs_", "github_server_token"),
    ("github_pat_", "github_pat_fine_grained"),
    ("xoxb-", "slack_bot_token"),
    ("xoxp-", "slack_user_token"),
    ("xoxs-", "slack_session_token"),
];

/// PEM 私钥头特征。
const PEM_PRIVATE_KEY_MARKERS: &[&str] = &[
    "-----BEGIN PRIVATE KEY-----",
    "-----BEGIN RSA PRIVATE KEY-----",
    "-----BEGIN EC PRIVATE KEY-----",
    "-----BEGIN OPENSSH PRIVATE KEY-----",
];

/// 扫描文本是否包含高置信明文密钥或认证头特征；命中时返回规则名。
pub fn detect_secret_leak(text: &str) -> Option<&'static str> {
    if contains_authorization_bearer(text) {
        return Some("authorization_bearer");
    }
    if contains_x_api_key_header(text) {
        return Some("x_api_key_header");
    }
    for &marker in PEM_PRIVATE_KEY_MARKERS {
        if text.contains(marker) {
            return Some("pem_private_key");
        }
    }
    for &(prefix, rule) in HIGH_CONFIDENCE_PREFIXES {
        if contains_prefixed_secret(text, prefix, 1) {
            return Some(rule);
        }
    }
    if contains_aws_access_key_id(text) {
        return Some("aws_access_key_id");
    }
    if contains_legacy_sk_secret(text) {
        return Some("legacy_sk_api_key");
    }
    None
}

/// 断言文本不含疑似明文密钥或凭据。
pub fn assert_no_secret_leak(text: &str) -> StorageResult<()> {
    if let Some(rule) = detect_secret_leak(text) {
        return Err(StorageError::SecretLeakBlocked { rule });
    }
    Ok(())
}

/// 校验会话元数据（含防密钥泄漏校验）。
pub fn validate_ai_conversation(conv: &AiConversation) -> StorageResult<()> {
    if conv.id.trim().is_empty() {
        return Err(StorageError::invalid_input("id", "AI 会话 ID 不能为空"));
    }
    let title_len = conv.title.trim().chars().count();
    if title_len == 0 || title_len > MAX_AI_CONVERSATION_TITLE_CHARS {
        return Err(StorageError::invalid_input(
            "title",
            format!(
                "AI 会话标题去除首尾空白后长度必须为 1..={MAX_AI_CONVERSATION_TITLE_CHARS} 字符"
            ),
        ));
    }
    if conv.provider_id.trim().is_empty() {
        return Err(StorageError::invalid_input(
            "provider_id",
            "provider_id 不能为空",
        ));
    }
    assert_no_secret_leak(&conv.title)?;
    assert_no_secret_leak(&conv.provider_id)?;
    assert_no_secret_leak(&conv.model_id)?;
    Ok(())
}

/// 校验单条 AI 消息（含正文与可选结构化载荷防密钥泄漏校验）。
pub fn validate_ai_message(msg: &AiMessage) -> StorageResult<()> {
    if msg.id.trim().is_empty() {
        return Err(StorageError::invalid_input("id", "AI 消息 ID 不能为空"));
    }
    if msg.conversation_id.trim().is_empty() {
        return Err(StorageError::invalid_input(
            "conversation_id",
            "AI 消息关联会话 ID 不能为空",
        ));
    }
    assert_no_secret_leak(&msg.content)?;
    if let Some(structured) = &msg.structured_json {
        if json_contains_sensitive_key(structured) {
            return Err(StorageError::SecretLeakBlocked {
                rule: "sensitive_json_key",
            });
        }
        let serialized =
            serde_json::to_string(structured).map_err(|source| StorageError::Serialization {
                context: "serialize ai_messages.structured_json for secret scan",
                source,
            })?;
        assert_no_secret_leak(&serialized)?;
    }
    Ok(())
}

/// 递归检测 JSON 值中是否包含非空标量叶节点（非空字符串或数值）。
fn json_has_non_empty_scalar(value: &Value) -> bool {
    match value {
        Value::String(s) => !s.trim().is_empty(),
        Value::Number(_) => true,
        Value::Array(items) => items.iter().any(json_has_non_empty_scalar),
        Value::Object(map) => map.values().any(json_has_non_empty_scalar),
        Value::Null | Value::Bool(_) => false,
    }
}

/// 递归检测 JSON 对象中是否包含带非空载荷的敏感凭据键名（如 `authorization`、`x-api-key`、`api_key`）。
pub(crate) fn json_contains_sensitive_key(value: &Value) -> bool {
    match value {
        Value::Object(map) => map.iter().any(|(k, v)| {
            if crate::export::is_sensitive_key_name(k) {
                json_has_non_empty_scalar(v)
            } else {
                json_contains_sensitive_key(v)
            }
        }),
        Value::Array(items) => items.iter().any(json_contains_sensitive_key),
        _ => false,
    }
}

pub(crate) fn list_conversations(
    conn: &Connection,
    scene: Option<AiScene>,
) -> StorageResult<Vec<AiConversation>> {
    let mut out = Vec::new();
    if let Some(filter_scene) = scene {
        let mut stmt = conn
            .prepare(
                "SELECT id, scene, title, provider_id, model_id, pinned, created_at, updated_at \
                 FROM ai_conversations \
                 WHERE scene = ?1 \
                 ORDER BY pinned DESC, updated_at DESC, id ASC",
            )
            .map_err(|err| StorageError::from_sqlite("prepare list ai_conversations", err))?;
        let rows = stmt
            .query_map([filter_scene.as_str()], row_to_conversation)
            .map_err(|err| StorageError::from_sqlite("query list ai_conversations", err))?;
        for row in rows {
            out.push(
                row.map_err(|err| StorageError::from_sqlite("map ai_conversation row", err))??,
            );
        }
    } else {
        let mut stmt = conn
            .prepare(
                "SELECT id, scene, title, provider_id, model_id, pinned, created_at, updated_at \
                 FROM ai_conversations \
                 ORDER BY scene ASC, pinned DESC, updated_at DESC, id ASC",
            )
            .map_err(|err| StorageError::from_sqlite("prepare list all ai_conversations", err))?;
        let rows = stmt
            .query_map([], row_to_conversation)
            .map_err(|err| StorageError::from_sqlite("query list all ai_conversations", err))?;
        for row in rows {
            out.push(
                row.map_err(|err| StorageError::from_sqlite("map ai_conversation row", err))??,
            );
        }
    }
    Ok(out)
}

pub(crate) fn get_conversation(
    conn: &Connection,
    id: &str,
) -> StorageResult<Option<AiConversation>> {
    conn.query_row(
        "SELECT id, scene, title, provider_id, model_id, pinned, created_at, updated_at \
         FROM ai_conversations WHERE id = ?1",
        [id],
        row_to_conversation,
    )
    .optional()
    .map_err(|err| StorageError::from_sqlite("get ai_conversation", err))?
    .transpose()
}

pub(crate) fn upsert_conversation_tx(
    tx: &Transaction<'_>,
    conv: &AiConversation,
) -> StorageResult<()> {
    validate_ai_conversation(conv)?;
    tx.execute(
        "INSERT INTO ai_conversations ( \
            id, scene, title, provider_id, model_id, pinned, created_at, updated_at \
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
         ON CONFLICT(id) DO UPDATE SET \
            scene = excluded.scene, \
            title = excluded.title, \
            provider_id = excluded.provider_id, \
            model_id = excluded.model_id, \
            pinned = excluded.pinned, \
            updated_at = excluded.updated_at",
        params![
            conv.id,
            conv.scene.as_str(),
            conv.title.trim(),
            conv.provider_id,
            conv.model_id,
            i64::from(conv.pinned),
            conv.created_at,
            conv.updated_at,
        ],
    )
    .map_err(|err| StorageError::from_sqlite("upsert ai_conversation", err))?;
    Ok(())
}

pub(crate) fn delete_conversation_tx(tx: &Transaction<'_>, id: &str) -> StorageResult<bool> {
    let affected = tx
        .execute("DELETE FROM ai_conversations WHERE id = ?1", [id])
        .map_err(|err| StorageError::from_sqlite("delete ai_conversation", err))?;
    Ok(affected > 0)
}

pub(crate) fn list_messages(
    conn: &Connection,
    conversation_id: &str,
) -> StorageResult<Vec<AiMessage>> {
    let mut stmt = conn
        .prepare(
            "SELECT id, conversation_id, role, content, source, structured_json, created_at \
             FROM ai_messages \
             WHERE conversation_id = ?1 \
             ORDER BY created_at ASC, id ASC",
        )
        .map_err(|err| StorageError::from_sqlite("prepare list ai_messages", err))?;
    let rows = stmt
        .query_map([conversation_id], row_to_message)
        .map_err(|err| StorageError::from_sqlite("query list ai_messages", err))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|err| StorageError::from_sqlite("map ai_message row", err))??);
    }
    Ok(out)
}

pub(crate) fn append_message_tx(tx: &Transaction<'_>, msg: &AiMessage) -> StorageResult<()> {
    validate_ai_message(msg)?;

    let parent_exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM ai_conversations WHERE id = ?1)",
            [&msg.conversation_id],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|err| StorageError::from_sqlite("check ai_conversation exists", err))?
        != 0;
    if !parent_exists {
        return Err(StorageError::not_found(
            "ai_conversation",
            &msg.conversation_id,
        ));
    }

    let structured_str = match &msg.structured_json {
        Some(val) => {
            Some(
                serde_json::to_string(val).map_err(|source| StorageError::Serialization {
                    context: "serialize ai_messages.structured_json",
                    source,
                })?,
            )
        }
        None => None,
    };

    tx.execute(
        "INSERT INTO ai_messages ( \
            id, conversation_id, role, content, source, structured_json, created_at \
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            msg.id,
            msg.conversation_id,
            msg.role.as_str(),
            msg.content,
            msg.source.as_str(),
            structured_str,
            msg.created_at,
        ],
    )
    .map_err(|err| StorageError::from_sqlite("insert ai_message", err))?;

    tx.execute(
        "UPDATE ai_conversations SET updated_at = max(updated_at, ?1) WHERE id = ?2",
        params![msg.created_at, msg.conversation_id],
    )
    .map_err(|err| StorageError::from_sqlite("touch ai_conversation updated_at", err))?;

    Ok(())
}

fn row_to_conversation(row: &Row<'_>) -> rusqlite::Result<StorageResult<AiConversation>> {
    let id: String = row.get(0)?;
    let scene_raw: String = row.get(1)?;
    let title: String = row.get(2)?;
    let provider_id: String = row.get(3)?;
    let model_id: String = row.get(4)?;
    let pinned_raw: i64 = row.get(5)?;
    let created_at: i64 = row.get(6)?;
    let updated_at: i64 = row.get(7)?;

    let parsed = (|| -> StorageResult<AiConversation> {
        let scene = AiScene::from_db_str(&scene_raw)?;
        Ok(AiConversation {
            id,
            scene,
            title,
            provider_id,
            model_id,
            pinned: pinned_raw != 0,
            created_at,
            updated_at,
        })
    })();

    Ok(parsed)
}

fn row_to_message(row: &Row<'_>) -> rusqlite::Result<StorageResult<AiMessage>> {
    let id: String = row.get(0)?;
    let conversation_id: String = row.get(1)?;
    let role_raw: String = row.get(2)?;
    let content: String = row.get(3)?;
    let source_raw: String = row.get(4)?;
    let structured_raw: Option<String> = row.get(5)?;
    let created_at: i64 = row.get(6)?;

    let parsed = (|| -> StorageResult<AiMessage> {
        let role = AiMessageRole::from_db_str(&role_raw)?;
        let source = AiMessageSource::from_db_str(&source_raw)?;
        let structured_json = match structured_raw {
            Some(raw) => {
                Some(
                    serde_json::from_str(&raw).map_err(|err| StorageError::Serialization {
                        context: "deserialize ai_messages.structured_json",
                        source: err,
                    })?,
                )
            }
            None => None,
        };
        Ok(AiMessage {
            id,
            conversation_id,
            role,
            content,
            source,
            structured_json,
            created_at,
        })
    })();

    Ok(parsed)
}

fn contains_authorization_bearer(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(pos) = rest.find("authorization") {
        let after = &rest[pos + "authorization".len()..];
        let trimmed = after.trim_start_matches([' ', '\t', '"', '\'']);
        if let Some(after_colon) = trimmed.strip_prefix(':') {
            let after_ws = after_colon.trim_start_matches([' ', '\t', '"', '\'']);
            if let Some(after_bearer) = after_ws.strip_prefix("bearer")
                && after_bearer.starts_with([' ', '\t'])
                && after_bearer
                    .trim_start_matches([' ', '\t'])
                    .chars()
                    .next()
                    .is_some_and(|c| {
                        !c.is_whitespace() && !matches!(c, '"' | '\'' | ',' | '}' | ']')
                    })
            {
                return true;
            }
        }
        rest = &rest[pos + 1..];
    }
    false
}

fn contains_x_api_key_header(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(pos) = rest.find("x-api-key") {
        let after = &rest[pos + "x-api-key".len()..];
        let trimmed = after.trim_start_matches([' ', '\t', '"', '\'']);
        if let Some(after_colon) = trimmed.strip_prefix(':') {
            let val = after_colon.trim_start_matches([' ', '\t', '"', '\'']);
            let token_len = val
                .chars()
                .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | ',' | '}' | ']'))
                .count();
            if token_len >= 8 {
                return true;
            }
        }
        rest = &rest[pos + 1..];
    }
    false
}

fn is_token_boundary(prev: Option<u8>) -> bool {
    match prev {
        None => true,
        Some(b) => !b.is_ascii_alphanumeric() && b != b'_',
    }
}

fn contains_prefixed_secret(text: &str, prefix: &str, min_tail_chars: usize) -> bool {
    let bytes = text.as_bytes();
    let mut offset = 0;
    while let Some(rel) = text[offset..].find(prefix) {
        let start = offset + rel;
        let prev = if start > 0 {
            Some(bytes[start - 1])
        } else {
            None
        };
        if is_token_boundary(prev) {
            let tail = &text[start + prefix.len()..];
            let tail_len = tail
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
                .count();
            if tail_len >= min_tail_chars {
                return true;
            }
        }
        offset = start + 1;
    }
    false
}

fn contains_aws_access_key_id(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut offset = 0;
    while let Some(rel) = text[offset..].find("AKIA") {
        let start = offset + rel;
        let prev = if start > 0 {
            Some(bytes[start - 1])
        } else {
            None
        };
        if is_token_boundary(prev) && start + 20 <= bytes.len() {
            let tail = &bytes[start + 4..start + 20];
            let after_ok = start + 20 == bytes.len() || !bytes[start + 20].is_ascii_alphanumeric();
            if after_ok
                && tail
                    .iter()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            {
                return true;
            }
        }
        offset = start + 1;
    }
    false
}

fn contains_legacy_sk_secret(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut offset = 0;
    while let Some(rel) = text[offset..].find("sk-") {
        let start = offset + rel;
        let prev = if start > 0 {
            Some(bytes[start - 1])
        } else {
            None
        };
        if is_token_boundary(prev) {
            let tail = &bytes[start + 3..];
            let tail_len = tail
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric())
                .count();
            if tail_len >= 20 {
                return true;
            }
        }
        offset = start + 1;
    }
    false
}
