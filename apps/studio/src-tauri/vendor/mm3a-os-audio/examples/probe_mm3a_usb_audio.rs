//! 只读诊断工具：探测本机已连接的 `MOONDROP MM3A` USB 音频输出端点与属性可写性（绝不写入音量/静音）。

fn main() {
    match mm3a_os_audio::probe_mm3a_usb_audio() {
        Ok(probe) => {
            println!("MM3A USB audio endpoint probe (read-only):");
            println!("  id: {}", probe.id);
            println!("  name: {}", probe.name);
            println!("  uid: {}", probe.uid);
            println!("  volume_db: {:?}", probe.volume_db);
            println!("  volume_scalar: {:?}", probe.volume_scalar);
            println!("  volume_db_range: {:?}", probe.volume_db_range);
            if let Some((min_db, _max_db)) = probe.volume_db_range {
                let inferred_max_vol = if min_db <= -49.0 {
                    mm3a_os_audio::MASTER_VOL_MAX_FINE
                } else {
                    mm3a_os_audio::MASTER_VOL_MAX
                };
                println!("  inferred_uac_max_vol: {inferred_max_vol}");
            }
            println!("  muted: {:?}", probe.muted);
            println!("  volume_db_settable: {}", probe.volume_db_settable);
            println!("  volume_scalar_settable: {}", probe.volume_scalar_settable);
            println!("  mute_settable: {}", probe.mute_settable);
        }
        Err(err) => {
            eprintln!("MM3A USB audio endpoint probe failed: {err}");
            std::process::exit(1);
        }
    }
}
