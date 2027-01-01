//! 视觉与应用偏好校验及锁外原子持久化服务：
//! `StudioState::inner` 仅在纯内存读取/更新快照与 `revision` 时短持锁（`< 50 µs`），
//! 所有 `PreferenceStore::save`（含 `sync_all()` fsync）均在锁外经 `pref_write_lock` + `spawn_blocking` 串行落盘。

use std::sync::Arc;
use std::sync::atomic::Ordering;

use mm3a_core::{AppUpdatePreferences, NotificationPreferences, StudioPreferences, StudioTheme};
use serde_json::json;

use crate::error::CommandError;
use crate::snapshot::{PREF_HISTORY_CAPACITY, StudioSnapshotDto, StudioState, VisualPreferencesDto};

/// 比较两份视觉偏好的业务字段是否完全一致（忽略单调递增的 `preferences_revision`）。
fn preferences_content_equal(a: &VisualPreferencesDto, b: &VisualPreferencesDto) -> bool {
    if a.preferences_revision == b.preferences_revision {
        return a == b;
    }
    let mut b_aligned = b.clone();
    b_aligned.preferences_revision = a.preferences_revision;
    *a == b_aligned
}

fn merge_field<T: PartialEq + Clone>(base: &T, current: &T, incoming: &T) -> T {
    if incoming != base {
        incoming.clone()
    } else {
        current.clone()
    }
}

fn three_way_merge_notifications(
    base: &NotificationPreferences,
    current: &NotificationPreferences,
    incoming: &NotificationPreferences,
) -> NotificationPreferences {
    let mut merged = current.clone();
    merged.enabled = merge_field(&base.enabled, &current.enabled, &incoming.enabled);
    merged.tray_minimize_hint_shown =
        current.tray_minimize_hint_shown || incoming.tray_minimize_hint_shown;
    merged.last_greeting_notice_key = merge_field(
        &base.last_greeting_notice_key,
        &current.last_greeting_notice_key,
        &incoming.last_greeting_notice_key,
    );
    merged.categories.device_events = merge_field(
        &base.categories.device_events,
        &current.categories.device_events,
        &incoming.categories.device_events,
    );
    merged.categories.ota_events = merge_field(
        &base.categories.ota_events,
        &current.categories.ota_events,
        &incoming.categories.ota_events,
    );
    merged.categories.automation_and_power = merge_field(
        &base.categories.automation_and_power,
        &current.categories.automation_and_power,
        &incoming.categories.automation_and_power,
    );
    merged.categories.care_greetings = merge_field(
        &base.categories.care_greetings,
        &current.categories.care_greetings,
        &incoming.categories.care_greetings,
    );
    merged.categories.tray_hints = merge_field(
        &base.categories.tray_hints,
        &current.categories.tray_hints,
        &incoming.categories.tray_hints,
    );
    merged
}

fn three_way_merge_app_update(
    base: &AppUpdatePreferences,
    current: &AppUpdatePreferences,
    incoming: &AppUpdatePreferences,
) -> AppUpdatePreferences {
    AppUpdatePreferences {
        auto_check_on_startup: merge_field(
            &base.auto_check_on_startup,
            &current.auto_check_on_startup,
            &incoming.auto_check_on_startup,
        ),
        include_prereleases: merge_field(
            &base.include_prereleases,
            &current.include_prereleases,
            &incoming.include_prereleases,
        ),
        skipped_version: merge_field(
            &base.skipped_version,
            &current.skipped_version,
            &incoming.skipped_version,
        ),
    }
}

/// 基于调用方提交时的历史基线执行字段级三路合并：
/// 确保主窗改 `theme` 与托盘浮窗改 `popover_pinned` 并发到达时两者变更均被完整保留。
fn three_way_merge_preferences(
    base: &VisualPreferencesDto,
    current: &VisualPreferencesDto,
    incoming: &VisualPreferencesDto,
) -> VisualPreferencesDto {
    VisualPreferencesDto {
        theme: merge_field(&base.theme, &current.theme, &incoming.theme),
        appearance_mode: merge_field(
            &base.appearance_mode,
            &current.appearance_mode,
            &incoming.appearance_mode,
        ),
        locale: merge_field(&base.locale, &current.locale, &incoming.locale),
        active_theme_id: merge_field(
            &base.active_theme_id,
            &current.active_theme_id,
            &incoming.active_theme_id,
        ),
        custom_themes: merge_field(
            &base.custom_themes,
            &current.custom_themes,
            &incoming.custom_themes,
        ),
        overdrive_unlocked: current.overdrive_unlocked || incoming.overdrive_unlocked,
        pure_monitor_mode: merge_field(
            &base.pure_monitor_mode,
            &current.pure_monitor_mode,
            &incoming.pure_monitor_mode,
        ),
        minimize_to_tray: merge_field(
            &base.minimize_to_tray,
            &current.minimize_to_tray,
            &incoming.minimize_to_tray,
        ),
        launch_at_login: merge_field(
            &base.launch_at_login,
            &current.launch_at_login,
            &incoming.launch_at_login,
        ),
        auto_reconnect_on_wake: merge_field(
            &base.auto_reconnect_on_wake,
            &current.auto_reconnect_on_wake,
            &incoming.auto_reconnect_on_wake,
        ),
        popover_pinned: merge_field(
            &base.popover_pinned,
            &current.popover_pinned,
            &incoming.popover_pinned,
        ),
        popover_auto_hide_on_blur: merge_field(
            &base.popover_auto_hide_on_blur,
            &current.popover_auto_hide_on_blur,
            &incoming.popover_auto_hide_on_blur,
        ),
        notifications: three_way_merge_notifications(
            &base.notifications,
            &current.notifications,
            &incoming.notifications,
        ),
        ambient_effect: merge_field(
            &base.ambient_effect,
            &current.ambient_effect,
            &incoming.ambient_effect,
        ),
        ambient_effect_intensity: merge_field(
            &base.ambient_effect_intensity,
            &current.ambient_effect_intensity,
            &incoming.ambient_effect_intensity,
        ),
        festive_easter_eggs_enabled: merge_field(
            &base.festive_easter_eggs_enabled,
            &current.festive_easter_eggs_enabled,
            &incoming.festive_easter_eggs_enabled,
        ),
        glass_mode: merge_field(&base.glass_mode, &current.glass_mode, &incoming.glass_mode),
        glass_intensity: merge_field(
            &base.glass_intensity,
            &current.glass_intensity,
            &incoming.glass_intensity,
        ),
        app_update: three_way_merge_app_update(
            &base.app_update,
            &current.app_update,
            &incoming.app_update,
        ),
        preferences_revision: current.preferences_revision,
    }
}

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

    fn lookup_pref_baseline(&self, revision: u64) -> Option<VisualPreferencesDto> {
        self.pref_history.lock().ok().and_then(|history| {
            history
                .iter()
                .find(|item| item.preferences_revision == revision)
                .cloned()
        })
    }

    fn commit_preferences_locked(
        &self,
        mut next_prefs: VisualPreferencesDto,
        clear_history: bool,
    ) -> Result<(StudioSnapshotDto, VisualPreferencesDto), CommandError> {
        let snapshot = {
            let mut guard = self.lock()?;
            let next_pref_rev = guard
                .preferences
                .preferences_revision
                .max(self.pref_revision.load(Ordering::Acquire))
                .saturating_add(1);
            next_prefs.preferences_revision = next_pref_rev;
            self.pref_revision.store(next_pref_rev, Ordering::Release);
            guard.preferences = next_prefs.clone();
            guard.revision = guard.revision.saturating_add(1);
            guard.clone()
        };
        if let Ok(mut history) = self.pref_history.lock() {
            if clear_history {
                history.clear();
            }
            history.push_back(next_prefs.clone());
            while history.len() > PREF_HISTORY_CAPACITY {
                history.pop_front();
            }
        }
        Ok((snapshot, next_prefs))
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
        let (snapshot, committed_prefs) = self.commit_preferences_locked(next_prefs, false)?;
        Ok(PreferenceUpdateOutcome {
            snapshot,
            preferences: committed_prefs,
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
    /// 当调用方携带的 `preferences_revision` 落后于当前版本且命中历史基线时，自动执行字段级三路合并以保留并发变更。
    pub async fn set_visual_preferences_with_change_async(
        &self,
        preferences: VisualPreferencesDto,
    ) -> Result<PreferenceUpdateOutcome, CommandError> {
        let normalized = validate_and_normalize_visual_preferences(preferences)?;
        let _write_guard = self.pref_write_lock.lock().await;
        let (current_prefs, prev_launch_at_login) = {
            let guard = self.lock()?;
            (guard.preferences.clone(), guard.preferences.launch_at_login)
        };
        let merged = if normalized.preferences_revision < current_prefs.preferences_revision {
            if let Some(base) = self.lookup_pref_baseline(normalized.preferences_revision) {
                validate_and_normalize_visual_preferences(three_way_merge_preferences(
                    &base,
                    &current_prefs,
                    &normalized,
                ))?
            } else {
                normalized
            }
        } else {
            normalized
        };
        if preferences_content_equal(&current_prefs, &merged) {
            let snapshot = self.lock()?.clone();
            return Ok(PreferenceUpdateOutcome {
                snapshot,
                preferences: current_prefs,
                changed: false,
                #[cfg(any(desktop, test))]
                prev_launch_at_login,
            });
        }
        #[cfg(not(any(desktop, test)))]
        let _ = prev_launch_at_login;
        self.save_preferences_off_lock_async(merged.to_studio_preferences())
            .await?;
        let (snapshot, committed_prefs) = self.commit_preferences_locked(merged, false)?;
        Ok(PreferenceUpdateOutcome {
            snapshot,
            preferences: committed_prefs,
            changed: true,
            #[cfg(any(desktop, test))]
            prev_launch_at_login,
        })
    }

    /// 异步全量替换视觉与行为偏好（供备份恢复等全量覆盖场景使用，递增 `preferences_revision` 并重置合并基线历史）。
    pub async fn set_visual_preferences_async(
        &self,
        preferences: VisualPreferencesDto,
    ) -> Result<(StudioSnapshotDto, VisualPreferencesDto), CommandError> {
        let normalized = validate_and_normalize_visual_preferences(preferences)?;
        let _write_guard = self.pref_write_lock.lock().await;
        {
            let guard = self.lock()?;
            if preferences_content_equal(&guard.preferences, &normalized) {
                return Ok((guard.clone(), guard.preferences.clone()));
            }
        }
        self.save_preferences_off_lock_async(normalized.to_studio_preferences())
            .await?;
        self.commit_preferences_locked(normalized, true)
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
        let (snapshot, committed_prefs) = self.commit_preferences_locked(next_prefs, false)?;
        Ok(PreferenceUpdateOutcome {
            snapshot,
            preferences: committed_prefs,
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
        let (snapshot, committed_prefs) = self.commit_preferences_locked(next_prefs, false)?;
        Ok(PreferenceUpdateOutcome {
            snapshot,
            preferences: committed_prefs,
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
        let (snapshot, committed_prefs) = self.commit_preferences_locked(next_prefs, false)?;
        Ok(Some((snapshot, committed_prefs)))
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
        self.commit_preferences_locked(next_prefs, false)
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
        self.commit_preferences_locked(normalized, true)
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
        let (snapshot, committed_prefs) = self.commit_preferences_locked(next_prefs, false)?;
        Ok(Some((snapshot, committed_prefs)))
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
        let (snapshot, committed_prefs) = self.commit_preferences_locked(next_prefs, false)?;
        Ok(Some((snapshot, committed_prefs)))
    }
}
