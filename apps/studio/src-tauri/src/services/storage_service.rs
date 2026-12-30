//! 存储维护状态容器与 `spawn_blocking` 异步门面（物理隔离 L4 密钥库，零主线程 SQLite/Blob 阻塞）。

use std::sync::{Arc, Mutex};

use mm3a_storage::{MaintenanceReport, StorageEngine, StorageStats};

use crate::error::CommandError;

/// 最近一次存储启动/手动维护报告的状态容器（物理隔离 L4 密钥库，不持有任何凭据引用）。
#[derive(Debug)]
pub struct StorageMaintenanceState {
    last_report: Mutex<MaintenanceReport>,
}

impl StorageMaintenanceState {
    pub fn new(initial: MaintenanceReport) -> Self {
        Self {
            last_report: Mutex::new(initial),
        }
    }

    /// 构造冷启动期占位维护报告，待延迟后台任务完成首轮维护后无感刷新。
    pub fn pending_initial(current_app_version: &str) -> Self {
        Self::new(MaintenanceReport {
            ran_at_ms: 0,
            previous_app_version: None,
            current_app_version: current_app_version.to_owned(),
            schema_version: 0,
            db_integrity_ok: true,
            corrupt_db_recovered: false,
            upgrade_hooks_ran: Vec::new(),
            orphaned_blobs_removed: 0,
            stale_cache_files_removed: 0,
            stale_backups_pruned: 0,
            bytes_freed: 0,
            wal_checkpointed: false,
            storage_stats: StorageStats::default(),
        })
    }

    pub fn snapshot(&self) -> Result<MaintenanceReport, CommandError> {
        self.last_report
            .lock()
            .map(|guard| guard.clone())
            .map_err(|_| CommandError::internal("存储维护状态锁异常中断"))
    }

    pub fn update(&self, report: MaintenanceReport) -> Result<(), CommandError> {
        let mut guard = self
            .last_report
            .lock()
            .map_err(|_| CommandError::internal("存储维护状态锁异常中断"))?;
        *guard = report;
        Ok(())
    }
}

/// 在阻塞线程池中执行存储操作，避免任何 SQLite 锁竞争或大文件/Base64 处理阻塞 Tauri 主线程或 Tokio worker。
pub(crate) async fn run_storage_blocking<F, T>(
    storage: &Arc<StorageEngine>,
    task_label: &'static str,
    f: F,
) -> Result<T, CommandError>
where
    F: FnOnce(&StorageEngine) -> Result<T, CommandError> + Send + 'static,
    T: Send + 'static,
{
    let engine = Arc::clone(storage);
    tokio::task::spawn_blocking(move || f(engine.as_ref()))
        .await
        .map_err(|err| {
            CommandError::internal(format!("异步执行存储任务 `{task_label}` 异常：{err}"))
        })?
}
