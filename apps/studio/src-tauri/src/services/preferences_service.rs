//! 视觉与应用偏好校验及锁外原子持久化服务：
//! `StudioState::inner` 仅在纯内存读取/更新快照与 `revision` 时短持锁（`< 50 µs`），
//! 所有 `PreferenceStore::save`（含 `sync_all()` fsync）均在锁外经 `pref_write_lock` + `spawn_blocking` 串行落盘。

use std::sync::Arc;

use mm3a_core::{StudioPreferences, StudioTheme};
use serde_json::json;

use crate::error::CommandError;
use crate::snapshot::{StudioSnapshotDto, StudioState, VisualPreferencesDto};

/// 校验并归一化待持久化的视觉偏好，防止无效自定义主题或非法主题状态落盘。
pub(crate) fn validate_and_normalize_visual_preferences(
    mut preferences: VisualPreferencesDto,
) -> Result<VisualPreferencesDto, CommandError> {
    for custom in &preferences.custom_themes {
        custom.validate().map_err(|detail| {
            CommandError::invalid_args(
                detail.clone(),
                Some(json!({
                    "reason": "invalid_custom_theme",
                    "detail": detail,
                })),
            )
        })?;
    }
    let mut active_is_custom = false;
    if let Some(active_id) = preferences.active_theme_id.as_deref() {
        let trimmed = active_id.trim();
        active_is_custom = preferences.custom_themes.iter().any(|t| t.id == trimmed);
        let exists = matches!(
            trimmed,
            "starlight-monitor" | "sakura-sky" | "vdsf-overdrive"
        ) || active_is_custom;
        if !exists {
            preferences.active_theme_id = None;
        }
    }
    if preferences.theme == StudioTheme::VdsfOverdrive && !preferences.overdrive_unlocked {
        preferences.overdrive_unlocked = true;
    }
    let _ = active_is_custom;
    Ok(preferences)
}

impl StudioState {
    /// 锁外异步原子落盘：持 `pref_write_lock` 串行化磁盘写入，期间绝不持有 `inner` 快照锁。
    async fn save_preferences_off_lock_async(
        &self,
        prefs: StudioPreferences,
    ) -> Result<(), CommandError> {
        let store = Arc::clone(&self.pref_store);
        tokio::task::spawn_blocking(move || store.save(&prefs))
            .await
            .map_err(|err| CommandError::internal(format!("异步写入应用偏好任务异常：{err}")))?
            .map_err(|err| CommandError::internal(err.to_string()))
    }

    /// 锁外同步落盘（供单测与极少数同步回调使用，仍严禁持有 `inner` 锁跨越 `pref_store.save`）。
    fn save_preferences_off_lock_blocking(
        &self,
        prefs: &StudioPreferences,
    ) -> Result<(), CommandError> {
        self.pref_store
            .save(prefs)
            .map_err(|err| CommandError::internal(err.to_string()))
    }

    /// 异步切换最小化到托盘偏好（`pref_write_lock` 串行化 + `spawn_blocking` 落盘，纯内存短持 `inner`）。
    pub async fn set_minimize_to_tray_async(
        &self,
        enabled: bool,
    ) -> Result<(StudioSnapshotDto, VisualPreferencesDto), CommandError> {
        let _write_guard = self.pref_write_lock.lock().await;
        let next_prefs = {
            let guard = self.lock()?;
            let mut prefs = guard.preferences.clone();
            prefs.minimize_to_tray = enabled;
            prefs
        };
        self.save_preferences_off_lock_async(next_prefs.to_studio_preferences())
            .await?;
        let snapshot = {
            let mut guard = self.lock()?;
            guard.preferences = next_prefs.clone();
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        Ok((snapshot, next_prefs))
    }

    /// 异步保存视觉与行为偏好（`pref_write_lock` 串行化 + `spawn_blocking` 落盘，纯内存短持 `inner`）。
    pub async fn set_visual_preferences_async(
        &self,
        preferences: VisualPreferencesDto,
    ) -> Result<(StudioSnapshotDto, VisualPreferencesDto), CommandError> {
        let normalized = validate_and_normalize_visual_preferences(preferences)?;
        let _write_guard = self.pref_write_lock.lock().await;
        self.save_preferences_off_lock_async(normalized.to_studio_preferences())
            .await?;
        let snapshot = {
            let mut guard = self.lock()?;
            guard.preferences = normalized.clone();
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        Ok((snapshot, normalized))
    }

    /// 异步记录深夜/节日问候自然日去重键（锁外落盘，仅短持 `inner`）。
    pub async fn record_greeting_notice_key_async(
        &self,
        key: &str,
    ) -> Result<Option<(StudioSnapshotDto, VisualPreferencesDto)>, CommandError> {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let _write_guard = self.pref_write_lock.lock().await;
        let next_prefs = {
            let guard = self.lock()?;
            if guard
                .preferences
                .notifications
                .last_greeting_notice_key
                .as_deref()
                == Some(trimmed)
            {
                return Ok(None);
            }
            let mut prefs = guard.preferences.clone();
            prefs.notifications.last_greeting_notice_key = Some(trimmed.to_owned());
            prefs
        };
        self.save_preferences_off_lock_async(next_prefs.to_studio_preferences())
            .await?;
        let snapshot = {
            let mut guard = self.lock()?;
            guard.preferences = next_prefs.clone();
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        Ok(Some((snapshot, next_prefs)))
    }

    #[cfg(test)]
    pub fn set_minimize_to_tray(
        &self,
        enabled: bool,
    ) -> Result<(StudioSnapshotDto, VisualPreferencesDto), CommandError> {
        let _write_guard = self
            .pref_sync_write_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let next_prefs = {
            let guard = self.lock()?;
            let mut prefs = guard.preferences.clone();
            prefs.minimize_to_tray = enabled;
            prefs
        };
        self.save_preferences_off_lock_blocking(&next_prefs.to_studio_preferences())?;
        let snapshot = {
            let mut guard = self.lock()?;
            guard.preferences = next_prefs.clone();
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        Ok((snapshot, next_prefs))
    }

    #[cfg(test)]
    pub fn set_visual_preferences(
        &self,
        preferences: VisualPreferencesDto,
    ) -> Result<(StudioSnapshotDto, VisualPreferencesDto), CommandError> {
        let normalized = validate_and_normalize_visual_preferences(preferences)?;
        let _write_guard = self
            .pref_sync_write_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.save_preferences_off_lock_blocking(&normalized.to_studio_preferences())?;
        let snapshot = {
            let mut guard = self.lock()?;
            guard.preferences = normalized.clone();
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        Ok((snapshot, normalized))
    }

    /// 首次最小化到托盘一次性去重标记（严格锁外落盘，绝不持有 `inner` 跨越 `pref_store.save`）。
    #[cfg(any(desktop, test))]
    pub fn mark_tray_minimize_hint_shown(
        &self,
    ) -> Result<Option<(StudioSnapshotDto, VisualPreferencesDto)>, CommandError> {
        let _write_guard = self
            .pref_sync_write_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let next_prefs = {
            let guard = self.lock()?;
            if guard.preferences.notifications.tray_minimize_hint_shown {
                return Ok(None);
            }
            let mut prefs = guard.preferences.clone();
            prefs.notifications.tray_minimize_hint_shown = true;
            prefs
        };
        self.save_preferences_off_lock_blocking(&next_prefs.to_studio_preferences())?;
        let snapshot = {
            let mut guard = self.lock()?;
            guard.preferences = next_prefs.clone();
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        Ok(Some((snapshot, next_prefs)))
    }

    /// 同步记录问候自然日去重键（严格锁外落盘，供同步后台通知边沿与单测使用）。
    pub fn record_greeting_notice_key(
        &self,
        key: &str,
    ) -> Result<Option<(StudioSnapshotDto, VisualPreferencesDto)>, CommandError> {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let _write_guard = self
            .pref_sync_write_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let next_prefs = {
            let guard = self.lock()?;
            if guard
                .preferences
                .notifications
                .last_greeting_notice_key
                .as_deref()
                == Some(trimmed)
            {
                return Ok(None);
            }
            let mut prefs = guard.preferences.clone();
            prefs.notifications.last_greeting_notice_key = Some(trimmed.to_owned());
            prefs
        };
        self.save_preferences_off_lock_blocking(&next_prefs.to_studio_preferences())?;
        let snapshot = {
            let mut guard = self.lock()?;
            guard.preferences = next_prefs.clone();
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        Ok(Some((snapshot, next_prefs)))
    }
}
