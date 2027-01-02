#![allow(unused_imports)]
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mm3a_core::{
    AmbientEffectIntensity, AmbientVisualEffect, CoreError, NotificationCategoryPreferences,
    NotificationPreferences, OtaError, StudioLocale, StudioTheme,
};
use mm3a_fot::FotError;
use mm3a_protocol::{
    DebugRingLog, DeviceCapabilities, EqPreset, FilterType, FirmwareTrack, InputSource, LedConfig,
    LedMode, PeqBand, ProtocolError, SleepConfig,
};
use serde::{Deserialize, Serialize};

use crate::dto::{
    AiStatusDto, CommunityRegionDto, CommunityRegisterResultDto, DebugRamSnapshotDto,
    DebugRingEventDto, MaintenanceReportDto, NotificationCategoryDto, NotificationPermissionDto,
    NotificationSkipReasonDto, PlatformCapabilities, PlatformFormFactor,
    SendSystemNotificationRequest,
};
use crate::error::{CommandError, ErrorCode};
use crate::notifications::{
    DEVICE_CONNECTION_COOLDOWN_MS, NotificationRuntimeState, TRAY_MINIMIZE_HINT_DEDUPE_KEY,
    evaluate_dispatch_gate,
};
use crate::prefs_store::FilePreferenceStore;
use crate::state::{
    StorageMaintenanceState, StudioSnapshotDto, StudioState, VisualPreferencesDto,
    default_peq_bands, require_daemon_rpc_bool, require_daemon_rpc_u8, require_daemon_rpc_u16,
    volume_step_to_db,
};
use crate::switch_policy::{SwitchPolicyEntry, switch_policy_table_for_track};
#[cfg(desktop)]
use crate::tray::{
    CloseOrQuitDecision, POPOVER_BLUR_DEBOUNCE, POPOVER_BLUR_DEBOUNCE_WAYLAND, POPOVER_WINDOW_SIZE,
    PopoverAction, PopoverToggleTracker, decide_close_or_quit, popover_blur_debounce, tray_strings,
};

pub(super) fn error_reason(err: &CommandError) -> Option<&str> {
    err.details.as_ref()?.get("reason")?.as_str()
}

pub(super) fn unique_temp_dir(tag: &str) -> std::path::PathBuf {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "mm3a-studio-m2-{tag}-{}-{id}-{nanos}",
        std::process::id()
    ))
}

/// 生成跨 Linux/macOS 安全的短 Unix Domain Socket 路径（< 40 B，远低于 macOS `sun_path` 104 B 上限）并在 Drop 时自动清理。
#[cfg(unix)]
pub(super) struct ShortUdsPath(std::path::PathBuf);

#[cfg(unix)]
impl ShortUdsPath {
    pub(super) fn new(tag: &str) -> Self {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::path::PathBuf::from("/tmp")
            .join(format!("m3s-{tag}-{}-{seq}.sock", std::process::id()));
        assert!(
            path.as_os_str().len() < 80,
            "UDS 路径必须远小于 macOS sun_path 104 B 上限：{path:?}"
        );
        Self(path)
    }

    pub(super) fn path(&self) -> &std::path::Path {
        &self.0
    }
}

#[cfg(unix)]
impl Drop for ShortUdsPath {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(super) fn find_local_official_125_fot() -> Option<std::path::PathBuf> {
    if let Ok(dir) = std::env::var("MM3A_OFFICIAL_FW_DIR") {
        let candidate = std::path::PathBuf::from(dir).join("MM3A-1.2.5.fot");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let repo_candidate = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../firmware/assets/official/MM3A-1.2.5.fot");
    repo_candidate.is_file().then_some(repo_candidate)
}

#[cfg(unix)]
pub(super) async fn spawn_test_daemon_uds(
    endpoint: std::path::PathBuf,
    controller: Arc<mm3a_core::Mm3aController>,
) -> (
    mm3a_daemon::DaemonRpcBackend,
    tokio::sync::watch::Sender<bool>,
    tokio::task::JoinHandle<Result<(), mm3a_daemon::DaemonError>>,
) {
    use mm3a_daemon::{DaemonConfig, DaemonRpcBackend, DaemonRuntime, DaemonServer};

    let runtime = Arc::new(DaemonRuntime::with_controller(
        DaemonConfig {
            endpoint: endpoint.clone(),
            ..DaemonConfig::default()
        },
        controller,
    ));
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let server = DaemonServer::new(runtime);
    let task = tokio::spawn(async move { server.serve_until(shutdown_rx).await });

    let backend = DaemonRpcBackend::new(&endpoint, "mm3a-studio-test");
    let mut ready = false;
    for _ in 0..80 {
        if backend.ping().await.is_ok() {
            ready = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    assert!(
        ready,
        "test daemon UDS endpoint `{}` did not become ping-ready in time",
        endpoint.display()
    );
    (backend, shutdown_tx, task)
}

pub(super) async fn read_full_http_request(stream: &mut tokio::net::TcpStream) -> String {
    use tokio::io::AsyncReadExt;

    let mut data = Vec::with_capacity(4096);
    let mut chunk = [0_u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    loop {
        let n = stream.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..n]);
        if header_end.is_none()
            && let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let end = pos + 4;
            header_end = Some(end);
            let headers = String::from_utf8_lossy(&data[..pos]);
            for line in headers.lines() {
                if let Some((k, v)) = line.split_once(':')
                    && k.trim().eq_ignore_ascii_case("content-length")
                {
                    content_length = v.trim().parse::<usize>().unwrap_or(0);
                }
            }
        }
        if let Some(end) = header_end
            && data.len() >= end + content_length
        {
            break;
        }
    }
    String::from_utf8_lossy(&data).into_owned()
}
