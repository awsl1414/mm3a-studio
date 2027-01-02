//! 四层分级存储引擎（L2 SQLite WAL + L3 blobs/ + 脱敏整库备份 + 维护协调器）全异步 IPC 处理器。
//! 所有 SQLite 锁竞争、大 JSON 编解码、Base64 与 Blob 磁盘读写均经 `run_storage_blocking` 卸载至阻塞线程池。

use std::sync::Arc;

use mm3a_storage::{
    AiConversation, AiMessage, AiScene, AssetBlobMeta, BlobPurpose, CachedCommunityRegion,
    CommunityFavoriteCacheEntry, CustomTargetCurve, ImportMode, ImportReport, KvEntry, KvNamespace,
    MAX_ASSET_BLOB_BYTES, PeqProfile, PeqProfileKind, RoomMeasurement, StorageEngine, StorageError,
    now_unix_ms,
};
#[cfg(desktop)]
use tauri::Manager;
use tauri::{AppHandle, Emitter};

use crate::ai::AiRuntimeState;
#[cfg(desktop)]
use crate::automation_runtime::{AUTOMATION_EVENT, AutomationRuntime};
use crate::dto::{MaintenanceReportDto, StorageChangedDomainDto, StorageChangedEventDto};
use crate::error::CommandError;
use crate::services::storage_service::run_storage_blocking;
use crate::state::{StorageMaintenanceState, StudioState, VisualPreferencesDto};

use super::{
    AI_STATUS_EVENT, broadcast_preferences, broadcast_snapshot, broadcast_storage_changed,
};

fn decode_base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn invalid_asset_mime_err(message: &'static str) -> CommandError {
    CommandError::invalid_args(
        message,
        Some(serde_json::json!({ "reason": "storage_invalid_mime" })),
    )
}

/// 整库导入 JSON 的最大安全字节上限（32 MiB），防止恶意/异常超大载荷触发内存放大。
const MAX_IMPORT_BUNDLE_BYTES: usize = 32 * 1024 * 1024;

/// 校验前端 `storage_set_kv_entry` 写入权限：禁止直接覆写由 Rust 后端独占托管的 AI 与桌面自动化配置键。
pub(crate) fn validate_frontend_kv_write(
    namespace: KvNamespace,
    key: &str,
) -> Result<(), CommandError> {
    let trimmed = key.trim();
    if matches!(namespace, KvNamespace::Ai)
        || trimmed.starts_with("ai.")
        || trimmed == "desktop.automation_config"
    {
        return Err(CommandError::invalid_args(
            format!("键值 `{trimmed}` 由后端安全模块独占托管，禁止通过通用 KV 接口直接修改"),
            Some(serde_json::json!({
                "reason": "storage_reserved_kv_key",
                "key": trimmed,
            })),
        ));
    }
    Ok(())
}

/// 解码前端传入的 `data:<mime>;base64,<payload>`（或原始 Base64 字节），严守 2 MiB 上限并由存储层复检 Magic Bytes。
pub(crate) fn decode_asset_data_url_bytes(data_url: &str) -> Result<Vec<u8>, CommandError> {
    let trimmed = data_url.trim();
    let encoded = if let Some(rest) = trimmed.strip_prefix("data:") {
        let (header, payload) = rest
            .split_once(',')
            .ok_or_else(|| invalid_asset_mime_err("二进制资产 Data URL 缺少逗号分隔符"))?;
        if !header.to_ascii_lowercase().ends_with(";base64") {
            return Err(invalid_asset_mime_err(
                "二进制资产 Data URL 仅接受 base64 编码",
            ));
        }
        payload
    } else {
        trimmed
    };

    let max_b64_len = MAX_ASSET_BLOB_BYTES.div_ceil(3) * 4;
    let non_ws_len = encoded.bytes().filter(|b| !b.is_ascii_whitespace()).count();
    if non_ws_len > max_b64_len {
        return Err(StorageError::BlobTooLarge {
            actual: (non_ws_len / 4).saturating_mul(3),
            max: MAX_ASSET_BLOB_BYTES,
        }
        .into());
    }

    let clean: Vec<u8> = encoded
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    let (chunks, remainder) = clean.as_chunks::<4>();
    if chunks.is_empty() || !remainder.is_empty() {
        return Err(invalid_asset_mime_err("Base64 资产编码长度无效"));
    }

    let mut out = Vec::with_capacity(chunks.len() * 3);
    let last_idx = chunks.len() - 1;
    for (idx, chunk) in chunks.iter().enumerate() {
        let is_last = idx == last_idx;
        let a = decode_base64_value(chunk[0])
            .ok_or_else(|| invalid_asset_mime_err("Base64 资产包含非法字符"))?;
        let b = decode_base64_value(chunk[1])
            .ok_or_else(|| invalid_asset_mime_err("Base64 资产包含非法字符"))?;

        if chunk[2] == b'=' {
            if !is_last || chunk[3] != b'=' {
                return Err(invalid_asset_mime_err("Base64 填充位非法"));
            }
            out.push((a << 2) | (b >> 4));
        } else if chunk[3] == b'=' {
            if !is_last {
                return Err(invalid_asset_mime_err("Base64 填充位非法"));
            }
            let c = decode_base64_value(chunk[2])
                .ok_or_else(|| invalid_asset_mime_err("Base64 资产包含非法字符"))?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
        } else {
            let c = decode_base64_value(chunk[2])
                .ok_or_else(|| invalid_asset_mime_err("Base64 资产包含非法字符"))?;
            let d = decode_base64_value(chunk[3])
                .ok_or_else(|| invalid_asset_mime_err("Base64 资产包含非法字符"))?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
            out.push((c << 6) | d);
        }
    }

    if out.len() > MAX_ASSET_BLOB_BYTES {
        return Err(StorageError::BlobTooLarge {
            actual: out.len(),
            max: MAX_ASSET_BLOB_BYTES,
        }
        .into());
    }
    Ok(out)
}

pub(super) async fn storage_list_peq_profiles(
    storage: &Arc<StorageEngine>,
    kind: Option<PeqProfileKind>,
) -> Result<Vec<PeqProfile>, CommandError> {
    run_storage_blocking(storage, "list_peq_profiles", move |engine| {
        engine.list_peq_profiles(kind).map_err(CommandError::from)
    })
    .await
}

pub(super) async fn storage_upsert_peq_profile(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    profile: PeqProfile,
) -> Result<PeqProfile, CommandError> {
    let profile_id = profile.id.clone();
    let saved = run_storage_blocking(storage, "upsert_peq_profile", move |engine| {
        engine.upsert_peq_profile(&profile)?;
        Ok(profile)
    })
    .await?;
    broadcast_storage_changed(
        app,
        &StorageChangedEventDto {
            domain: StorageChangedDomainDto::PeqProfiles,
            namespace: None,
            purpose: None,
            key: Some(profile_id),
        },
    );
    Ok(saved)
}

pub(super) async fn storage_delete_peq_profile(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    id: String,
) -> Result<bool, CommandError> {
    let id_for_db = id.clone();
    let deleted = run_storage_blocking(storage, "delete_peq_profile", move |engine| {
        engine
            .delete_peq_profile(&id_for_db)
            .map_err(CommandError::from)
    })
    .await?;
    if deleted {
        broadcast_storage_changed(
            app,
            &StorageChangedEventDto {
                domain: StorageChangedDomainDto::PeqProfiles,
                namespace: None,
                purpose: None,
                key: Some(id),
            },
        );
    }
    Ok(deleted)
}

pub(super) async fn storage_reorder_peq_profiles(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    ordered_ids: Vec<String>,
) -> Result<(), CommandError> {
    run_storage_blocking(storage, "reorder_peq_profiles", move |engine| {
        engine.reorder_peq_profiles(&ordered_ids, now_unix_ms())?;
        Ok(())
    })
    .await?;
    broadcast_storage_changed(
        app,
        &StorageChangedEventDto {
            domain: StorageChangedDomainDto::PeqProfiles,
            namespace: None,
            purpose: None,
            key: None,
        },
    );
    Ok(())
}

pub(super) async fn storage_list_custom_targets(
    storage: &Arc<StorageEngine>,
) -> Result<Vec<CustomTargetCurve>, CommandError> {
    run_storage_blocking(storage, "list_custom_targets", |engine| {
        engine
            .list_custom_target_curves()
            .map_err(CommandError::from)
    })
    .await
}

pub(super) async fn storage_upsert_custom_target(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    curve: CustomTargetCurve,
) -> Result<CustomTargetCurve, CommandError> {
    let curve_id = curve.id.clone();
    let saved = run_storage_blocking(storage, "upsert_custom_target", move |engine| {
        engine.upsert_custom_target_curve(&curve)?;
        Ok(curve)
    })
    .await?;
    broadcast_storage_changed(
        app,
        &StorageChangedEventDto {
            domain: StorageChangedDomainDto::CustomTargets,
            namespace: None,
            purpose: None,
            key: Some(curve_id),
        },
    );
    Ok(saved)
}

pub(super) async fn storage_delete_custom_target(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    id: String,
) -> Result<bool, CommandError> {
    let id_for_db = id.clone();
    let deleted = run_storage_blocking(storage, "delete_custom_target", move |engine| {
        engine
            .delete_custom_target_curve(&id_for_db)
            .map_err(CommandError::from)
    })
    .await?;
    if deleted {
        broadcast_storage_changed(
            app,
            &StorageChangedEventDto {
                domain: StorageChangedDomainDto::CustomTargets,
                namespace: None,
                purpose: None,
                key: Some(id),
            },
        );
    }
    Ok(deleted)
}

pub(super) async fn storage_list_room_measurements(
    storage: &Arc<StorageEngine>,
) -> Result<Vec<RoomMeasurement>, CommandError> {
    run_storage_blocking(storage, "list_room_measurements", |engine| {
        engine.list_room_measurements().map_err(CommandError::from)
    })
    .await
}

pub(super) async fn storage_save_room_measurement(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    measurement: RoomMeasurement,
) -> Result<RoomMeasurement, CommandError> {
    let measurement_id = measurement.id.clone();
    let saved = run_storage_blocking(storage, "save_room_measurement", move |engine| {
        engine.upsert_room_measurement(&measurement)?;
        Ok(measurement)
    })
    .await?;
    broadcast_storage_changed(
        app,
        &StorageChangedEventDto {
            domain: StorageChangedDomainDto::RoomMeasurements,
            namespace: None,
            purpose: None,
            key: Some(measurement_id),
        },
    );
    Ok(saved)
}

pub(super) async fn storage_delete_room_measurement(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    id: String,
) -> Result<bool, CommandError> {
    let id_for_db = id.clone();
    let deleted = run_storage_blocking(storage, "delete_room_measurement", move |engine| {
        engine
            .delete_room_measurement(&id_for_db)
            .map_err(CommandError::from)
    })
    .await?;
    if deleted {
        broadcast_storage_changed(
            app,
            &StorageChangedEventDto {
                domain: StorageChangedDomainDto::RoomMeasurements,
                namespace: None,
                purpose: None,
                key: Some(id),
            },
        );
    }
    Ok(deleted)
}

pub(super) async fn storage_list_community_favorites(
    storage: &Arc<StorageEngine>,
    region: Option<CachedCommunityRegion>,
) -> Result<Vec<CommunityFavoriteCacheEntry>, CommandError> {
    run_storage_blocking(storage, "list_community_favorites", move |engine| {
        engine
            .list_community_favorites(region)
            .map_err(CommandError::from)
    })
    .await
}

pub(super) async fn storage_sync_community_favorites(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    entries: Vec<CommunityFavoriteCacheEntry>,
    replace_region: Option<CachedCommunityRegion>,
) -> Result<Vec<CommunityFavoriteCacheEntry>, CommandError> {
    let synced = run_storage_blocking(storage, "sync_community_favorites", move |engine| {
        engine.sync_community_favorites(&entries, replace_region)?;
        engine
            .list_community_favorites(replace_region)
            .map_err(CommandError::from)
    })
    .await?;
    broadcast_storage_changed(
        app,
        &StorageChangedEventDto {
            domain: StorageChangedDomainDto::CommunityFavorites,
            namespace: None,
            purpose: None,
            key: None,
        },
    );
    Ok(synced)
}

pub(super) async fn storage_list_ai_conversations(
    storage: &Arc<StorageEngine>,
    scene: Option<AiScene>,
) -> Result<Vec<AiConversation>, CommandError> {
    run_storage_blocking(storage, "list_ai_conversations", move |engine| {
        engine
            .list_ai_conversations(scene)
            .map_err(CommandError::from)
    })
    .await
}

pub(super) async fn storage_get_ai_messages(
    storage: &Arc<StorageEngine>,
    conversation_id: String,
) -> Result<Vec<AiMessage>, CommandError> {
    run_storage_blocking(storage, "get_ai_messages", move |engine| {
        engine
            .list_ai_messages(&conversation_id)
            .map_err(CommandError::from)
    })
    .await
}

pub(super) async fn storage_append_ai_message(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    message: AiMessage,
    conversation: Option<AiConversation>,
) -> Result<AiMessage, CommandError> {
    let conv_id = message.conversation_id.clone();
    let saved = run_storage_blocking(storage, "append_ai_message", move |engine| {
        if let Some(conv) = conversation {
            engine.upsert_ai_conversation(&conv)?;
        }
        engine.append_ai_message(&message)?;
        Ok(message)
    })
    .await?;
    broadcast_storage_changed(
        app,
        &StorageChangedEventDto {
            domain: StorageChangedDomainDto::AiConversations,
            namespace: None,
            purpose: None,
            key: Some(conv_id),
        },
    );
    Ok(saved)
}

pub(super) async fn storage_delete_ai_conversation(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    id: String,
) -> Result<bool, CommandError> {
    let id_for_db = id.clone();
    let deleted = run_storage_blocking(storage, "delete_ai_conversation", move |engine| {
        engine
            .delete_ai_conversation(&id_for_db)
            .map_err(CommandError::from)
    })
    .await?;
    if deleted {
        broadcast_storage_changed(
            app,
            &StorageChangedEventDto {
                domain: StorageChangedDomainDto::AiConversations,
                namespace: None,
                purpose: None,
                key: Some(id),
            },
        );
    }
    Ok(deleted)
}

pub(super) async fn storage_get_kv_namespace(
    storage: &Arc<StorageEngine>,
    namespace: KvNamespace,
) -> Result<Vec<KvEntry>, CommandError> {
    run_storage_blocking(storage, "get_kv_namespace", move |engine| {
        engine
            .get_kv_namespace(namespace)
            .map_err(CommandError::from)
    })
    .await
}

pub(super) async fn storage_set_kv_entry(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    key: String,
    namespace: KvNamespace,
    value: Option<serde_json::Value>,
) -> Result<Option<KvEntry>, CommandError> {
    validate_frontend_kv_write(namespace, &key)?;
    let key_for_db = key.clone();
    let result = run_storage_blocking(storage, "set_kv_entry", move |engine| {
        if let Some(val) = value {
            let updated_at = now_unix_ms();
            engine.set_kv(&key_for_db, namespace, &val, updated_at)?;
            Ok(Some(KvEntry {
                key: key_for_db,
                namespace,
                value: val,
                updated_at,
            }))
        } else {
            engine.delete_kv(&key_for_db)?;
            Ok(None)
        }
    })
    .await?;
    broadcast_storage_changed(
        app,
        &StorageChangedEventDto {
            domain: StorageChangedDomainDto::KvState,
            namespace: Some(namespace),
            purpose: None,
            key: Some(key),
        },
    );
    Ok(result)
}

pub(super) async fn storage_put_asset_blob(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    id: String,
    purpose: BlobPurpose,
    data_url: String,
) -> Result<AssetBlobMeta, CommandError> {
    let meta = run_storage_blocking(storage, "put_asset_blob", move |engine| {
        let bytes = decode_asset_data_url_bytes(&data_url)?;
        engine
            .put_blob(&id, purpose, &bytes, now_unix_ms())
            .map_err(CommandError::from)
    })
    .await?;
    broadcast_storage_changed(
        app,
        &StorageChangedEventDto {
            domain: StorageChangedDomainDto::AssetBlobs,
            namespace: None,
            purpose: Some(purpose),
            key: Some(meta.id.clone()),
        },
    );
    Ok(meta)
}

pub(super) async fn storage_get_asset_blob_data_url(
    storage: &Arc<StorageEngine>,
    purpose: BlobPurpose,
    id: Option<String>,
) -> Result<Option<String>, CommandError> {
    run_storage_blocking(storage, "get_asset_blob_data_url", move |engine| {
        if let Some(blob_id) = id {
            match engine.read_blob_data_url(&blob_id) {
                Ok(url) => Ok(Some(url)),
                Err(StorageError::NotFound { .. }) => Ok(None),
                Err(err) => Err(err.into()),
            }
        } else {
            engine
                .read_blob_data_url_by_purpose(purpose)
                .map_err(CommandError::from)
        }
    })
    .await
}

pub(super) async fn storage_delete_asset_blob(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    purpose: Option<BlobPurpose>,
    id: Option<String>,
) -> Result<bool, CommandError> {
    let deleted = run_storage_blocking(storage, "delete_asset_blob", move |engine| {
        if let Some(blob_id) = id {
            engine.delete_blob(&blob_id).map_err(CommandError::from)
        } else if let Some(target_purpose) = purpose {
            Ok(engine.delete_blobs_by_purpose(target_purpose)? > 0)
        } else {
            Err(CommandError::invalid_args(
                "删除二进制资产时必须至少指定 id 或 purpose",
                Some(serde_json::json!({ "reason": "storage_invalid_input" })),
            ))
        }
    })
    .await?;

    if deleted {
        broadcast_storage_changed(
            app,
            &StorageChangedEventDto {
                domain: StorageChangedDomainDto::AssetBlobs,
                namespace: None,
                purpose,
                key: None,
            },
        );
    }
    Ok(deleted)
}

pub(super) async fn storage_export_bundle_json(
    state: &StudioState,
    storage: &Arc<StorageEngine>,
) -> Result<String, CommandError> {
    let prefs = state.snapshot()?.preferences;
    let exported_at = crate::bridge::current_iso8601_utc();
    run_storage_blocking(storage, "export_bundle_json", move |engine| {
        let prefs_val = serde_json::to_value(&prefs)
            .map_err(|err| CommandError::internal(format!("序列化偏好摘要失败：{err}")))?;
        engine
            .export_bundle_json(env!("CARGO_PKG_VERSION"), &exported_at, Some(&prefs_val))
            .map_err(CommandError::from)
    })
    .await
}

pub(super) async fn storage_import_bundle_json(
    app: &AppHandle,
    state: &StudioState,
    storage: &Arc<StorageEngine>,
    ai: &AiRuntimeState,
    json: String,
    mode: Option<ImportMode>,
) -> Result<ImportReport, CommandError> {
    if json.len() > MAX_IMPORT_BUNDLE_BYTES {
        return Err(CommandError::invalid_args(
            format!(
                "导入备份文件体积过大（{} 字节，上限 {} 字节）",
                json.len(),
                MAX_IMPORT_BUNDLE_BYTES
            ),
            Some(serde_json::json!({ "reason": "storage_import_too_large" })),
        ));
    }
    let existing_launch_at_login = state.snapshot().ok().map(|s| s.preferences.launch_at_login);
    let (report, maybe_prefs) =
        run_storage_blocking(storage, "import_bundle_json", move |engine| {
            let bundle: mm3a_storage::StorageExportBundleV1 =
                serde_json::from_str(&json).map_err(|source| StorageError::Serialization {
                    context: "deserialize StorageExportBundleV1",
                    source,
                })?;
            let report = engine.import_bundle(&bundle, mode.unwrap_or_default())?;
            let parsed_prefs = if bundle
                .preferences
                .as_object()
                .is_some_and(|obj| !obj.is_empty())
            {
                serde_json::from_value::<VisualPreferencesDto>(bundle.preferences).ok()
            } else {
                None
            };
            Ok((report, parsed_prefs))
        })
        .await?;

    if let Some(mut parsed_prefs) = maybe_prefs {
        // 导入配置不得篡改当前宿主机的开机自启注册项，保留既有 `launch_at_login`。
        if let Some(keep_autostart) = existing_launch_at_login {
            parsed_prefs.launch_at_login = keep_autostart;
        }
        if let Ok((snap, saved_prefs)) = state.set_visual_preferences_async(parsed_prefs).await {
            #[cfg(desktop)]
            {
                crate::tray::sync_desktop_locale(app, saved_prefs.locale);
                crate::tray::sync_popover_window_prefs(app, saved_prefs.popover_pinned);
                crate::liquid_glass::sync_appearance_preference_async(
                    app,
                    saved_prefs.appearance_mode,
                )
                .await;
                if saved_prefs.pure_monitor_mode {
                    crate::mascot::destroy_mascot_window(app);
                }
            }
            broadcast_snapshot(app, &snap);
            broadcast_preferences(app, &saved_prefs);
        }
    }

    if let Ok(ai_status) = ai.reload_from_storage_async().await {
        let _ = app.emit(AI_STATUS_EVENT, &ai_status);
    }
    #[cfg(desktop)]
    if let Some(automation) = app.try_state::<Arc<AutomationRuntime>>()
        && let Ok(auto_state) = automation.reload_from_storage_async().await
    {
        let _ = app.emit(AUTOMATION_EVENT, &auto_state);
    }

    broadcast_storage_changed(
        app,
        &StorageChangedEventDto {
            domain: StorageChangedDomainDto::All,
            namespace: None,
            purpose: None,
            key: None,
        },
    );
    Ok(report)
}

pub(super) async fn storage_get_maintenance_report(
    storage: &Arc<StorageEngine>,
    maintenance: &StorageMaintenanceState,
) -> Result<MaintenanceReportDto, CommandError> {
    let mut report = maintenance.snapshot()?;
    let stats = run_storage_blocking(storage, "collect_storage_stats", |engine| {
        engine.collect_storage_stats().map_err(CommandError::from)
    })
    .await?;
    report.storage_stats = stats;
    Ok(report)
}

pub(super) async fn storage_run_maintenance_now(
    app: &AppHandle,
    storage: &Arc<StorageEngine>,
    maintenance: &StorageMaintenanceState,
    aggressive_cache_cleanup: Option<bool>,
) -> Result<MaintenanceReportDto, CommandError> {
    let aggressive = aggressive_cache_cleanup.unwrap_or(true);
    let report = run_storage_blocking(storage, "run_maintenance_now", move |engine| {
        engine
            .run_maintenance_now(env!("CARGO_PKG_VERSION"), aggressive)
            .map_err(CommandError::from)
    })
    .await?;
    maintenance.update(report.clone())?;
    broadcast_storage_changed(
        app,
        &StorageChangedEventDto {
            domain: StorageChangedDomainDto::All,
            namespace: None,
            purpose: None,
            key: None,
        },
    );
    Ok(report)
}
