//! 视觉与应用偏好校验及锁外原子持久化服务：
//! `StudioState::inner` 仅在纯内存读取/更新快照与 `revision` 时短持锁（`< 50 µs`），
//! 所有 `PreferenceStore::save`（含 `sync_all()` fsync）均在锁外经 `pref_write_lock` + `spawn_blocking` 串行落盘。

use std::sync::Arc;

use mm3a_core::{AppUpdatePreferences, StudioPreferences, StudioTheme};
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
    if let Some(active_id) = preferences.active_theme_id.as_deref() {
        let trimmed = active_id.trim();
        let active_is_custom = preferences.custom_themes.iter().any(|t| t.id == trimmed);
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
    Ok(preferences)
}

/// 偏好写入结果，附带是否发生实质变更及写前 `launch_at_login` 状态，便于调用方跳过无变更广播并原子回滚。
pub struct PreferenceUpdateOutcome {
    pub snapshot: StudioSnapshotDto,
    pub preferences: VisualPreferencesDto,
    pub changed: bool,
    #[cfg(any(desktop, test))]
    pub prev_launch_at_login: bool,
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

    /// 异步切换最小化到托盘偏好（无变化时直接短路，零写盘、零递增 `revision`、零广播）。
    pub async fn set_minimize_to_tray_with_change_async(
        &self,
        enabled: bool,
    ) -> Result<PreferenceUpdateOutcome, CommandError> {
        let _write_guard = self.pref_write_lock.lock().await;
        let (next_prefs, prev_launch_at_login) = {
            let guard = self.lock()?;
            if guard.preferences.minimize_to_tray == enabled {
                return Ok(PreferenceUpdateOutcome {
                    snapshot: guard.clone(),
                    preferences: guard.preferences.clone(),
                    changed: false,
                    #[cfg(any(desktop, test))]
                    prev_launch_at_login: guard.preferences.launch_at_login,
                });
            }
            let mut prefs = guard.preferences.clone();
            let prev_launch = prefs.launch_at_login;
            prefs.minimize_to_tray = enabled;
            (prefs, prev_launch)
        };
        #[cfg(not(any(desktop, test)))]
        let _ = prev_launch_at_login;
        self.save_preferences_off_lock_async(next_prefs.to_studio_preferences())
            .await?;
        let snapshot = {
            let mut guard = self.lock()?;
            guard.preferences = next_prefs.clone();
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        Ok(PreferenceUpdateOutcome {
            snapshot,
            preferences: next_prefs,
            changed: true,
            #[cfg(any(desktop, test))]
            prev_launch_at_login,
        })
    }

    /// 异步切换最小化到托盘偏好（`pref_write_lock` 串行化 + `spawn_blocking` 落盘，纯内存短持 `inner`）。
    #[cfg(test)]
    pub async fn set_minimize_to_tray_async(
        &self,
        enabled: bool,
    ) -> Result<(StudioSnapshotDto, VisualPreferencesDto), CommandError> {
        let outcome = self.set_minimize_to_tray_with_change_async(enabled).await?;
        Ok((outcome.snapshot, outcome.preferences))
    }

    /// 异步保存视觉与行为偏好（无变化时直接短路，零写盘、零递增 `revision`、零广播）。
    pub async fn set_visual_preferences_with_change_async(
        &self,
        preferences: VisualPreferencesDto,
    ) -> Result<PreferenceUpdateOutcome, CommandError> {
        let normalized = validate_and_normalize_visual_preferences(preferences)?;
        let _write_guard = self.pref_write_lock.lock().await;
        let prev_launch_at_login = {
            let guard = self.lock()?;
            if guard.preferences == normalized {
                return Ok(PreferenceUpdateOutcome {
                    snapshot: guard.clone(),
                    preferences: normalized,
                    changed: false,
                    #[cfg(any(desktop, test))]
                    prev_launch_at_login: guard.preferences.launch_at_login,
                });
            }
            guard.preferences.launch_at_login
        };
        #[cfg(not(any(desktop, test)))]
        let _ = prev_launch_at_login;
        self.save_preferences_off_lock_async(normalized.to_studio_preferences())
            .await?;
        let snapshot = {
            let mut guard = self.lock()?;
            guard.preferences = normalized.clone();
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        Ok(PreferenceUpdateOutcome {
            snapshot,
            preferences: normalized,
            changed: true,
            #[cfg(any(desktop, test))]
            prev_launch_at_login,
        })
    }

    /// 异步保存视觉与行为偏好（`pref_write_lock` 串行化 + `spawn_blocking` 落盘，纯内存短持 `inner`）。
    pub async fn set_visual_preferences_async(
        &self,
        preferences: VisualPreferencesDto,
    ) -> Result<(StudioSnapshotDto, VisualPreferencesDto), CommandError> {
        let outcome = self
            .set_visual_preferences_with_change_async(preferences)
            .await?;
        Ok((outcome.snapshot, outcome.preferences))
    }

    /// 开机自启系统同步失败时的窄粒度回滚：在写盘串行锁内重读最新偏好，
    /// 仅原地恢复 `launch_at_login` 单一字段，绝不覆盖期间并发写入的主题、玻璃或语言变更。
    #[cfg(any(desktop, test))]
    pub async fn rollback_launch_at_login_async(
        &self,
        prev_launch_at_login: bool,
    ) -> Result<PreferenceUpdateOutcome, CommandError> {
        let _write_guard = self.pref_write_lock.lock().await;
        let next_prefs = {
            let guard = self.lock()?;
            if guard.preferences.launch_at_login == prev_launch_at_login {
                return Ok(PreferenceUpdateOutcome {
                    snapshot: guard.clone(),
                    preferences: guard.preferences.clone(),
                    changed: false,
                    prev_launch_at_login,
                });
            }
            let mut prefs = guard.preferences.clone();
            prefs.launch_at_login = prev_launch_at_login;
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
        Ok(PreferenceUpdateOutcome {
            snapshot,
            preferences: next_prefs,
            changed: true,
            prev_launch_at_login,
        })
    }

    /// 异步保存应用自升级偏好（归一化 `skippedVersion`，无变化时短路零写盘，严格锁外原子落盘）。
    pub async fn set_app_update_preferences_with_change_async(
        &self,
        mut app_update: AppUpdatePreferences,
    ) -> Result<PreferenceUpdateOutcome, CommandError> {
        app_update.skipped_version = app_update.skipped_version.and_then(|raw| {
            let trimmed = raw.trim().trim_start_matches(['v', 'V']);
            if trimmed.is_empty() || trimmed.len() > 64 {
                None
            } else {
                Some(trimmed.to_owned())
            }
        });
        let _write_guard = self.pref_write_lock.lock().await;
        let (next_prefs, prev_launch_at_login) = {
            let guard = self.lock()?;
            if guard.preferences.app_update == app_update {
                return Ok(PreferenceUpdateOutcome {
                    snapshot: guard.clone(),
                    preferences: guard.preferences.clone(),
                    changed: false,
                    #[cfg(any(desktop, test))]
                    prev_launch_at_login: guard.preferences.launch_at_login,
                });
            }
            let mut prefs = guard.preferences.clone();
            let prev_launch = prefs.launch_at_login;
            prefs.app_update = app_update;
            (prefs, prev_launch)
        };
        #[cfg(not(any(desktop, test)))]
        let _ = prev_launch_at_login;
        self.save_preferences_off_lock_async(next_prefs.to_studio_preferences())
            .await?;
        let snapshot = {
            let mut guard = self.lock()?;
            guard.preferences = next_prefs.clone();
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        Ok(PreferenceUpdateOutcome {
            snapshot,
            preferences: next_prefs,
            changed: true,
            #[cfg(any(desktop, test))]
            prev_launch_at_login,
        })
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
