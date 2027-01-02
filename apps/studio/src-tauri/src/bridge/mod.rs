//! 真实核心桥接模块：委托 `mm3a-protocol`（`AutoEQ` / APO）、`mm3a-fot`（`.fot` 校验与离线构建）、
//! `mm3a-community`（多区域账号与安全凭据存储）与 `mm3a-core::debug_guard`（ACM8625S I2C 护栏）。
//!
//! 生产路径严禁任何 `unsafe`、`unwrap()`、`expect()`、`panic!`，严禁静默吞错或明文输出凭据。

mod community;
mod community_media;
mod community_social;
#[cfg(any(desktop, test))]
mod debug_guard;
mod fot;
mod peq;

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub use community::CommunityBridge;
pub use community_social::open_community_web_command;
#[cfg(test)]
pub use community_social::resolve_community_web_url;
#[cfg(any(desktop, test))]
pub use debug_guard::{
    format_acm_register_snapshot, validate_acm_single_read, validate_acm_single_write,
};
#[cfg(any(desktop, test))]
pub use fot::build_offline_patch_fot_command;
pub use fot::inspect_fot_file_command;
#[cfg(test)]
pub(crate) use fot::next_atomic_temp_path;
pub(crate) use fot::{
    extract_file_name, map_detected_fot_profile, read_bounded_fot_bytes, write_bytes_atomically,
};
pub use peq::{export_apo_text_command, import_apo_text_command, solve_autoeq_command};

pub(super) fn current_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|dur| i64::try_from(dur.as_millis()).ok())
        .unwrap_or(0)
}

/// 构造 ISO-8601 UTC 时间戳字符串（零额外外部依赖，避免改动 `Cargo.toml`）。
pub fn current_iso8601_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format_unix_secs_iso8601(secs)
}

fn format_unix_secs_iso8601(total_secs: u64) -> String {
    let secs_of_day = total_secs % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Howard Hinnant civil_from_days 算法（无外部 chrono/time 依赖）。
    let days = (total_secs / 86_400).cast_signed();
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097).cast_unsigned();
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe.cast_signed() + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// 解析离线构建输出目录默认路径（L3 可重建缓存 `cache_dir/offline-builds` 或临时目录回退）。
pub fn default_offline_builds_dir(cache_dir: Option<&Path>) -> PathBuf {
    cache_dir.map_or_else(
        || std::env::temp_dir().join("mm3a-studio-offline-builds"),
        |dir| dir.join("offline-builds"),
    )
}
