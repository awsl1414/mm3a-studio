//! 独立二进制资产目录（`data_dir/blobs/`）与 `asset_blobs` 索引仓储。
//!
//! 核心安全不变量：
//! - 单文件体积硬上限 `MAX_ASSET_BLOB_BYTES`（2 MiB）；
//! - 严禁信任客户端声明的 MIME，必须通过 Magic Bytes 与安全 SVG 扫描识别真实格式；
//! - 文件路径固定为 `<sha256>.<ext>`，零用户输入路径拼接，彻底杜绝路径穿越；
//! - 写入走同目录临时文件 + `sync_all` + 原子重命名，替换或删除旧资产时在引用计数归零后自动清理孤儿文件。

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{StorageError, StorageResult};

/// 单份二进制资产允许的最大字节数（2 MiB）。
pub const MAX_ASSET_BLOB_BYTES: usize = 2 * 1024 * 1024;

/// 临时文件单调序号，避免同进程并发写入冲突。
static TEMP_BLOB_SEQ: AtomicU64 = AtomicU64::new(0);

/// 二进制资产业务用途枚举（对应 `asset_blobs.purpose` 约束）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BlobPurpose {
    AssistantAvatar,
    CustomThemeBg,
    MeasurementRaw,
}

impl BlobPurpose {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AssistantAvatar => "assistant_avatar",
            Self::CustomThemeBg => "custom_theme_bg",
            Self::MeasurementRaw => "measurement_raw",
        }
    }

    pub fn from_db_str(raw: &str) -> StorageResult<Self> {
        match raw {
            "assistant_avatar" => Ok(Self::AssistantAvatar),
            "custom_theme_bg" => Ok(Self::CustomThemeBg),
            "measurement_raw" => Ok(Self::MeasurementRaw),
            other => Err(StorageError::CorruptDatabase {
                detail: format!("asset_blobs.purpose 存在未知值 `{other}`"),
            }),
        }
    }
}

/// 经 Magic Bytes 与内容安全扫描确认的资产类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SniffedAssetType {
    pub mime_type: &'static str,
    pub extension: &'static str,
}

/// 二进制资产索引元数据（对应 `asset_blobs` 表）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct AssetBlobMeta {
    pub id: String,
    pub purpose: BlobPurpose,
    pub mime_type: String,
    pub byte_size: usize,
    pub sha256: String,
    pub rel_path: String,
    pub updated_at: i64,
}

/// 二进制物理后端：磁盘目录（生产）或内存映射（`open_in_memory` 单测）。
#[derive(Debug)]
pub(crate) enum BlobBackend {
    Disk(PathBuf),
    Memory(Mutex<BTreeMap<String, Vec<u8>>>),
}

impl BlobBackend {
    pub(crate) fn disk(dir: PathBuf) -> Self {
        Self::Disk(dir)
    }

    pub(crate) fn memory() -> Self {
        Self::Memory(Mutex::new(BTreeMap::new()))
    }

    pub(crate) fn write_if_missing(&self, rel_path: &str, bytes: &[u8]) -> StorageResult<()> {
        validate_blob_rel_path(rel_path)?;
        match self {
            Self::Disk(dir) => {
                fs::create_dir_all(dir).map_err(|err| StorageError::io("create blobs_dir", err))?;
                let target = dir.join(rel_path);
                if target.exists() {
                    return Ok(());
                }
                atomic_write_file(dir, &target, bytes)
            }
            Self::Memory(store) => {
                let mut guard = store.lock().map_err(|_| StorageError::LockPoisoned {
                    context: "in-memory blob store write",
                })?;
                guard
                    .entry(rel_path.to_owned())
                    .or_insert_with(|| bytes.to_vec());
                Ok(())
            }
        }
    }

    pub(crate) fn read(&self, rel_path: &str) -> StorageResult<Vec<u8>> {
        validate_blob_rel_path(rel_path)?;
        match self {
            Self::Disk(dir) => {
                let target = dir.join(rel_path);
                let meta = fs::metadata(&target).map_err(|err| {
                    if err.kind() == ErrorKind::NotFound {
                        StorageError::not_found("asset_blob_file", rel_path)
                    } else {
                        StorageError::io("stat asset blob", err)
                    }
                })?;
                let file_len = usize::try_from(meta.len()).unwrap_or(usize::MAX);
                if file_len > MAX_ASSET_BLOB_BYTES {
                    return Err(StorageError::BlobTooLarge {
                        actual: file_len,
                        max: MAX_ASSET_BLOB_BYTES,
                    });
                }
                fs::read(&target).map_err(|err| StorageError::io("read asset blob", err))
            }
            Self::Memory(store) => {
                let guard = store.lock().map_err(|_| StorageError::LockPoisoned {
                    context: "in-memory blob store read",
                })?;
                guard
                    .get(rel_path)
                    .cloned()
                    .ok_or_else(|| StorageError::not_found("asset_blob_file", rel_path))
            }
        }
    }

    pub(crate) fn remove_if_exists(&self, rel_path: &str) -> StorageResult<()> {
        validate_blob_rel_path(rel_path)?;
        match self {
            Self::Disk(dir) => {
                let target = dir.join(rel_path);
                match fs::remove_file(&target) {
                    Ok(()) => Ok(()),
                    Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
                    Err(err) => Err(StorageError::io("remove orphan asset blob", err)),
                }
            }
            Self::Memory(store) => {
                let mut guard = store.lock().map_err(|_| StorageError::LockPoisoned {
                    context: "in-memory blob store delete",
                })?;
                guard.remove(rel_path);
                Ok(())
            }
        }
    }

    pub(crate) fn in_memory_total_bytes(&self) -> StorageResult<u64> {
        match self {
            Self::Disk(_) => Ok(0),
            Self::Memory(store) => {
                let guard = store.lock().map_err(|_| StorageError::LockPoisoned {
                    context: "in-memory blob store stats",
                })?;
                let total = guard.values().fold(0_u64, |acc, bytes| {
                    acc.saturating_add(u64::try_from(bytes.len()).unwrap_or(0))
                });
                Ok(total)
            }
        }
    }
}

/// 校验资产字节并基于 Magic Bytes（或安全 SVG 内容扫描）返回可信 MIME 与扩展名。
pub fn sniff_and_validate_asset(bytes: &[u8]) -> StorageResult<SniffedAssetType> {
    if bytes.is_empty() {
        return Err(StorageError::invalid_input(
            "bytes",
            "二进制资产内容不能为空",
        ));
    }
    if bytes.len() > MAX_ASSET_BLOB_BYTES {
        return Err(StorageError::BlobTooLarge {
            actual: bytes.len(),
            max: MAX_ASSET_BLOB_BYTES,
        });
    }

    // PNG: 89 50 4E 47 0D 0A 1A 0A
    if bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        return Ok(SniffedAssetType {
            mime_type: "image/png",
            extension: "png",
        });
    }

    // JPEG: FF D8 FF
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Ok(SniffedAssetType {
            mime_type: "image/jpeg",
            extension: "jpg",
        });
    }

    // WebP: RIFF <4 bytes> WEBP
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok(SniffedAssetType {
            mime_type: "image/webp",
            extension: "webp",
        });
    }

    // 安全 SVG：合法 UTF-8 XML，且禁止脚本、javascript: 伪协议、危险嵌入标签与内联 on*= 事件属性。
    if let Ok(text) = std::str::from_utf8(bytes)
        && is_svg_document(text)
    {
        validate_safe_svg(text)?;
        return Ok(SniffedAssetType {
            mime_type: "image/svg+xml",
            extension: "svg",
        });
    }

    Err(StorageError::InvalidMime {
        reason: "无法通过 Magic Bytes 识别为受支持的图片格式（仅允许 PNG、WebP、JPEG 与安全 SVG）"
            .to_owned(),
    })
}

/// 校验资产相对路径是否严格为 `<64 位小写 hex>.<白名单扩展名>`，杜绝路径穿越。
pub fn validate_blob_rel_path(rel_path: &str) -> StorageResult<()> {
    if rel_path.contains('/')
        || rel_path.contains('\\')
        || rel_path.contains("..")
        || rel_path.contains('\0')
    {
        return Err(StorageError::UnsafePath {
            reason: format!("资产相对路径包含非法路径分隔符或穿越片段：`{rel_path}`"),
        });
    }

    let Some((stem, ext)) = rel_path.split_once('.') else {
        return Err(StorageError::UnsafePath {
            reason: format!("资产相对路径缺少扩展名：`{rel_path}`"),
        });
    };

    if stem.len() != 64
        || !stem
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(StorageError::UnsafePath {
            reason: format!("资产文件名主体必须为 64 位小写 SHA-256 十六进制：`{rel_path}`"),
        });
    }

    if !matches!(ext, "png" | "jpg" | "webp" | "svg") {
        return Err(StorageError::UnsafePath {
            reason: format!("资产扩展名不在白名单内：`{ext}`"),
        });
    }

    Ok(())
}

/// 计算字节切片的 64 位小写 SHA-256 十六进制摘要。
pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push(char::from(HEX_LOWER[usize::from(byte >> 4)]));
        out.push(char::from(HEX_LOWER[usize::from(byte & 0x0F)]));
    }
    out
}

/// 将任意字节序列编码为标准 RFC 4648 Base64 字符串（用于前端 CSP 安全 `data:` URL）。
pub fn encode_base64_standard(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let (chunks, remainder) = input.as_chunks::<3>();

    for chunk in chunks {
        let b0 = usize::from(chunk[0]);
        let b1 = usize::from(chunk[1]);
        let b2 = usize::from(chunk[2]);
        out.push(char::from(TABLE[b0 >> 2]));
        out.push(char::from(TABLE[((b0 & 0x03) << 4) | (b1 >> 4)]));
        out.push(char::from(TABLE[((b1 & 0x0F) << 2) | (b2 >> 6)]));
        out.push(char::from(TABLE[b2 & 0x3F]));
    }

    match remainder {
        [b0] => {
            let b0 = usize::from(*b0);
            out.push(char::from(TABLE[b0 >> 2]));
            out.push(char::from(TABLE[(b0 & 0x03) << 4]));
            out.push('=');
            out.push('=');
        }
        [b0, b1] => {
            let b0 = usize::from(*b0);
            let b1 = usize::from(*b1);
            out.push(char::from(TABLE[b0 >> 2]));
            out.push(char::from(TABLE[((b0 & 0x03) << 4) | (b1 >> 4)]));
            out.push(char::from(TABLE[(b1 & 0x0F) << 2]));
            out.push('=');
        }
        _ => {}
    }

    out
}

/// 将资产元数据与真实字节格式化为可直接用于 `<img src>` 的 `data:<mime>;base64,...` 字符串。
pub fn format_blob_data_url(mime_type: &str, bytes: &[u8]) -> String {
    format!("data:{mime_type};base64,{}", encode_base64_standard(bytes))
}

pub(crate) fn get_blob_meta(conn: &Connection, id: &str) -> StorageResult<Option<AssetBlobMeta>> {
    conn.query_row(
        "SELECT id, purpose, mime_type, byte_size, sha256, rel_path, updated_at \
         FROM asset_blobs WHERE id = ?1",
        [id],
        row_to_blob_meta,
    )
    .optional()
    .map_err(|err| StorageError::from_sqlite("get asset_blob by id", err))?
    .transpose()
}

pub(crate) fn get_blob_meta_by_purpose(
    conn: &Connection,
    purpose: BlobPurpose,
) -> StorageResult<Option<AssetBlobMeta>> {
    conn.query_row(
        "SELECT id, purpose, mime_type, byte_size, sha256, rel_path, updated_at \
         FROM asset_blobs WHERE purpose = ?1 ORDER BY updated_at DESC, id ASC LIMIT 1",
        [purpose.as_str()],
        row_to_blob_meta,
    )
    .optional()
    .map_err(|err| StorageError::from_sqlite("get asset_blob by purpose", err))?
    .transpose()
}

pub(crate) fn list_blob_metas(
    conn: &Connection,
    purpose: Option<BlobPurpose>,
) -> StorageResult<Vec<AssetBlobMeta>> {
    let mut out = Vec::new();
    if let Some(filter_purpose) = purpose {
        let mut stmt = conn
            .prepare(
                "SELECT id, purpose, mime_type, byte_size, sha256, rel_path, updated_at \
                 FROM asset_blobs WHERE purpose = ?1 ORDER BY updated_at DESC, id ASC",
            )
            .map_err(|err| StorageError::from_sqlite("prepare list asset_blobs", err))?;
        let rows = stmt
            .query_map([filter_purpose.as_str()], row_to_blob_meta)
            .map_err(|err| StorageError::from_sqlite("query list asset_blobs", err))?;
        for row in rows {
            out.push(row.map_err(|err| StorageError::from_sqlite("map asset_blob row", err))??);
        }
    } else {
        let mut stmt = conn
            .prepare(
                "SELECT id, purpose, mime_type, byte_size, sha256, rel_path, updated_at \
                 FROM asset_blobs ORDER BY updated_at DESC, id ASC",
            )
            .map_err(|err| StorageError::from_sqlite("prepare list all asset_blobs", err))?;
        let rows = stmt
            .query_map([], row_to_blob_meta)
            .map_err(|err| StorageError::from_sqlite("query list all asset_blobs", err))?;
        for row in rows {
            out.push(row.map_err(|err| StorageError::from_sqlite("map asset_blob row", err))??);
        }
    }
    Ok(out)
}

/// 在事务内登记资产索引，并返回事务提交后已无任何引用、应从物理目录清理的孤儿 `rel_path` 列表。
pub(crate) fn upsert_blob_meta_tx(
    tx: &Transaction<'_>,
    meta: &AssetBlobMeta,
) -> StorageResult<Vec<String>> {
    validate_blob_rel_path(&meta.rel_path)?;

    let mut replaced: Vec<(String, String)> = Vec::new();

    if let Some((old_sha, old_rel)) = tx
        .query_row(
            "SELECT sha256, rel_path FROM asset_blobs WHERE id = ?1",
            [&meta.id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|err| StorageError::from_sqlite("query existing asset_blob by id", err))?
    {
        replaced.push((old_sha, old_rel));
    }

    // `assistant_avatar` 存在全局唯一索引；用新 ID 替换头像时必须先清理旧单例行。
    if meta.purpose == BlobPurpose::AssistantAvatar {
        let old_avatars: Vec<(String, String, String)> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, sha256, rel_path FROM asset_blobs \
                     WHERE purpose = 'assistant_avatar' AND id <> ?1",
                )
                .map_err(|err| {
                    StorageError::from_sqlite("prepare query singleton assistant_avatar", err)
                })?;
            let rows = stmt
                .query_map([&meta.id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })
                .map_err(|err| {
                    StorageError::from_sqlite("query singleton assistant_avatar", err)
                })?;
            let mut items = Vec::new();
            for row in rows {
                items.push(row.map_err(|err| {
                    StorageError::from_sqlite("collect singleton assistant_avatar", err)
                })?);
            }
            items
        };

        for (old_id, old_sha, old_rel) in old_avatars {
            tx.execute("DELETE FROM asset_blobs WHERE id = ?1", [&old_id])
                .map_err(|err| {
                    StorageError::from_sqlite("delete replaced singleton assistant_avatar", err)
                })?;
            replaced.push((old_sha, old_rel));
        }
    }

    let byte_size_i64 = i64::try_from(meta.byte_size).map_err(|_| StorageError::BlobTooLarge {
        actual: meta.byte_size,
        max: MAX_ASSET_BLOB_BYTES,
    })?;

    tx.execute(
        "INSERT INTO asset_blobs ( \
            id, purpose, mime_type, byte_size, sha256, rel_path, updated_at \
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
         ON CONFLICT(id) DO UPDATE SET \
            purpose = excluded.purpose, \
            mime_type = excluded.mime_type, \
            byte_size = excluded.byte_size, \
            sha256 = excluded.sha256, \
            rel_path = excluded.rel_path, \
            updated_at = excluded.updated_at",
        params![
            meta.id,
            meta.purpose.as_str(),
            meta.mime_type,
            byte_size_i64,
            meta.sha256,
            meta.rel_path,
            meta.updated_at,
        ],
    )
    .map_err(|err| StorageError::from_sqlite("upsert asset_blob", err))?;

    collect_orphan_rel_paths(tx, replaced, Some(meta.rel_path.as_str()))
}

pub(crate) fn delete_blob_meta_tx(
    tx: &Transaction<'_>,
    id: &str,
) -> StorageResult<(bool, Vec<String>)> {
    let existing = tx
        .query_row(
            "SELECT sha256, rel_path FROM asset_blobs WHERE id = ?1",
            [id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|err| StorageError::from_sqlite("query asset_blob before delete", err))?;

    let Some((old_sha, old_rel)) = existing else {
        return Ok((false, Vec::new()));
    };

    tx.execute("DELETE FROM asset_blobs WHERE id = ?1", [id])
        .map_err(|err| StorageError::from_sqlite("delete asset_blob", err))?;

    let orphans = collect_orphan_rel_paths(tx, vec![(old_sha, old_rel)], None)?;
    Ok((true, orphans))
}

pub(crate) fn delete_blobs_by_purpose_tx(
    tx: &Transaction<'_>,
    purpose: BlobPurpose,
) -> StorageResult<(usize, Vec<String>)> {
    let existing: Vec<(String, String)> = {
        let mut stmt = tx
            .prepare("SELECT sha256, rel_path FROM asset_blobs WHERE purpose = ?1")
            .map_err(|err| {
                StorageError::from_sqlite("prepare select asset_blobs by purpose", err)
            })?;
        let rows = stmt
            .query_map([purpose.as_str()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|err| StorageError::from_sqlite("query select asset_blobs by purpose", err))?;
        let mut items = Vec::new();
        for row in rows {
            items.push(
                row.map_err(|err| {
                    StorageError::from_sqlite("collect asset_blobs by purpose", err)
                })?,
            );
        }
        items
    };

    let deleted = tx
        .execute(
            "DELETE FROM asset_blobs WHERE purpose = ?1",
            [purpose.as_str()],
        )
        .map_err(|err| StorageError::from_sqlite("delete asset_blobs by purpose", err))?;

    let orphans = collect_orphan_rel_paths(tx, existing, None)?;
    Ok((deleted, orphans))
}

fn collect_orphan_rel_paths(
    tx: &Transaction<'_>,
    candidates: Vec<(String, String)>,
    keep_rel_path: Option<&str>,
) -> StorageResult<Vec<String>> {
    let mut orphans = Vec::new();
    for (sha, rel_path) in candidates {
        if keep_rel_path == Some(rel_path.as_str()) {
            continue;
        }
        if orphans
            .iter()
            .any(|existing: &String| existing == &rel_path)
        {
            continue;
        }
        let ref_count: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM asset_blobs WHERE sha256 = ?1 AND rel_path = ?2",
                params![sha, rel_path],
                |row| row.get(0),
            )
            .map_err(|err| StorageError::from_sqlite("count asset_blob references", err))?;
        if ref_count == 0 {
            orphans.push(rel_path);
        }
    }
    Ok(orphans)
}

fn atomic_write_file(dir: &Path, target: &Path, bytes: &[u8]) -> StorageResult<()> {
    let seq = TEMP_BLOB_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let tmp_path = dir.join(format!(".blob-tmp-{pid}-{seq}.part"));

    let write_res = (|| -> StorageResult<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
            .map_err(|err| StorageError::io("create temp asset blob", err))?;
        file.write_all(bytes)
            .map_err(|err| StorageError::io("write temp asset blob", err))?;
        file.sync_all()
            .map_err(|err| StorageError::io("sync temp asset blob", err))?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        if target.exists() {
            // 同 SHA-256 资产由并发写入先落盘时视为幂等成功。
            return Ok(());
        }
        return Err(StorageError::io("rename temp asset blob", err));
    }

    Ok(())
}

fn row_to_blob_meta(row: &Row<'_>) -> rusqlite::Result<StorageResult<AssetBlobMeta>> {
    let id: String = row.get(0)?;
    let purpose_raw: String = row.get(1)?;
    let mime_type: String = row.get(2)?;
    let byte_size_raw: i64 = row.get(3)?;
    let sha256: String = row.get(4)?;
    let rel_path: String = row.get(5)?;
    let updated_at: i64 = row.get(6)?;

    let parsed = (|| -> StorageResult<AssetBlobMeta> {
        let purpose = BlobPurpose::from_db_str(&purpose_raw)?;
        let byte_size =
            usize::try_from(byte_size_raw).map_err(|_| StorageError::CorruptDatabase {
                detail: format!("asset_blobs.byte_size 非法：{byte_size_raw}"),
            })?;
        validate_blob_rel_path(&rel_path)?;
        Ok(AssetBlobMeta {
            id,
            purpose,
            mime_type,
            byte_size,
            sha256,
            rel_path,
            updated_at,
        })
    })();

    Ok(parsed)
}

fn is_svg_document(text: &str) -> bool {
    let mut s = text.trim_start_matches('\u{FEFF}').trim_start();
    loop {
        if let Some(rest) = s.strip_prefix("<?xml")
            && let Some(end) = rest.find("?>")
        {
            s = rest[end + 2..].trim_start();
            continue;
        }
        if let Some(rest) = s.strip_prefix("<!--")
            && let Some(end) = rest.find("-->")
        {
            s = rest[end + 3..].trim_start();
            continue;
        }
        break;
    }

    let lower_prefix: String = s.chars().take(5).collect::<String>().to_ascii_lowercase();
    if !lower_prefix.starts_with("<svg") {
        return false;
    }
    let after = s.as_bytes().get(4).copied();
    matches!(after, Some(b' ' | b'\t' | b'\r' | b'\n' | b'>' | b'/'))
}

fn validate_safe_svg(text: &str) -> StorageResult<()> {
    let lower = text.to_ascii_lowercase();

    for (needle, reason) in [
        ("<script", "SVG 禁止包含 <script 标签"),
        ("<!entity", "SVG 禁止包含 <!ENTITY 声明"),
        ("<foreignobject", "SVG 禁止包含 <foreignObject 嵌入标签"),
        ("<iframe", "SVG 禁止包含 <iframe 标签"),
        ("<object", "SVG 禁止包含 <object 标签"),
        ("<embed", "SVG 禁止包含 <embed 标签"),
        ("javascript:", "SVG 禁止包含 javascript: 伪协议"),
        ("vbscript:", "SVG 禁止包含 vbscript: 伪协议"),
        ("data:text/html", "SVG 禁止包含 data:text/html 内嵌文档"),
    ] {
        if lower.contains(needle) {
            return Err(StorageError::InvalidMime {
                reason: reason.to_owned(),
            });
        }
    }

    validate_svg_tag_attributes(&lower)?;

    Ok(())
}

/// 扫描 `<...>` 标签内的属性名与值（每轮迭代严格推进游标）：
/// 1. 精准拦截内联事件属性 `on[a-z]+\s*=`（不误伤 `font-weight` / `version` 等合法属性）；
/// 2. 拦截 `href` / `xlink:href` 中利用空白/控制字符或字符实体（`&#...`）混淆的脚本协议。
fn validate_svg_tag_attributes(lower_svg: &str) -> StorageResult<()> {
    let bytes = lower_svg.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        i += 1;
        if i >= len {
            break;
        }

        // 跳过 XML 处理指令（`<?...?>`）、注释（`<!--...-->`）与闭合标签（`</...>`）。
        if let Some(next_i) = skip_non_element_markup(lower_svg, i) {
            i = next_i;
            continue;
        }

        // 跳过开标签名称
        while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
            i += 1;
        }

        while i < len {
            while i < len && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
                i += 1;
            }
            if i >= len {
                break;
            }
            if bytes[i] == b'>' {
                i += 1;
                break;
            }

            let attr_start = i;
            while i < len
                && !bytes[i].is_ascii_whitespace()
                && bytes[i] != b'='
                && bytes[i] != b'>'
                && bytes[i] != b'/'
            {
                i += 1;
            }
            let attr_name = &lower_svg[attr_start..i];
            if attr_name.is_empty() {
                // 遇到异常孤立符号时强制前进一步，保证扫描必然终止。
                i += 1;
                continue;
            }

            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= len || bytes[i] != b'=' {
                continue;
            }
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }

            let val_str = parse_svg_attr_value(lower_svg, &mut i);
            validate_svg_attribute(attr_name, val_str)?;
        }
    }

    Ok(())
}

fn skip_non_element_markup(lower_svg: &str, i: usize) -> Option<usize> {
    let bytes = lower_svg.as_bytes();
    let len = bytes.len();
    if bytes[i] == b'?' {
        return Some(lower_svg[i..].find("?>").map_or(len, |end| i + end + 2));
    }
    if lower_svg[i..].starts_with("!--") {
        return Some(
            lower_svg[i + 3..]
                .find("-->")
                .map_or(len, |end| i + 3 + end + 3),
        );
    }
    if bytes[i] == b'!' || bytes[i] == b'/' {
        let mut cursor = i;
        while cursor < len && bytes[cursor] != b'>' {
            cursor += 1;
        }
        return Some(if cursor < len { cursor + 1 } else { len });
    }
    None
}

fn parse_svg_attr_value<'a>(lower_svg: &'a str, i: &mut usize) -> &'a str {
    let bytes = lower_svg.as_bytes();
    let len = bytes.len();
    if *i < len && (bytes[*i] == b'"' || bytes[*i] == b'\'') {
        let quote = bytes[*i];
        *i += 1;
        let val_start = *i;
        while *i < len && bytes[*i] != quote {
            *i += 1;
        }
        let slice = &lower_svg[val_start..*i];
        if *i < len {
            *i += 1;
        }
        slice
    } else {
        let val_start = *i;
        while *i < len && !bytes[*i].is_ascii_whitespace() && bytes[*i] != b'>' && bytes[*i] != b'/'
        {
            *i += 1;
        }
        &lower_svg[val_start..*i]
    }
}

fn validate_svg_attribute(attr_name: &str, val_str: &str) -> StorageResult<()> {
    if attr_name.len() >= 3
        && attr_name.starts_with("on")
        && attr_name.as_bytes()[2..]
            .iter()
            .all(u8::is_ascii_alphabetic)
    {
        return Err(StorageError::InvalidMime {
            reason: "SVG 禁止包含内联事件处理属性（on*=）".to_owned(),
        });
    }

    if attr_name == "href" || attr_name == "xlink:href" {
        let compact: String = val_str
            .chars()
            .filter(|c| !c.is_ascii_whitespace() && !c.is_ascii_control())
            .collect();
        if compact.starts_with("javascript:")
            || compact.starts_with("vbscript:")
            || compact.starts_with("data:text/html")
            || compact.contains("&#")
        {
            return Err(StorageError::InvalidMime {
                reason: "SVG 禁止在 href/xlink:href 中包含伪协议或字符实体混淆脚本".to_owned(),
            });
        }
    }

    Ok(())
}
