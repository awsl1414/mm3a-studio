//! `mm3a-core` 单元测试模块拆分。

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use mm3a_protocol::{FilterType, PeqBand};

mod ble_and_switch;
mod debug_and_v21;
mod ota;
mod peq_and_volume;
mod probe_and_session;
mod regressions;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(super) fn unique_receipt_path(tag: &str) -> PathBuf {
    let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "mm3a-core-ota-receipt-{}-{tag}-{id}.json",
        std::process::id()
    ))
}

pub(super) fn make_valid_bands() -> Vec<PeqBand> {
    let mut bands: Vec<PeqBand> = (0..8)
        .map(|i| PeqBand::flat(i, 100 * u16::from(i + 1)))
        .collect();
    bands[2] = PeqBand {
        index: 2,
        freq_hz: 1000,
        q: 1.0,
        gain_db: 4.0,
        filter_type: FilterType::Peaking,
    };
    bands
}
