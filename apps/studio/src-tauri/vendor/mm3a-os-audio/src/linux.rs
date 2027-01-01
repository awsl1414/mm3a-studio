//! Linux 纯安全命令行同步实现（按优先级回退：`wpctl` → `pactl` → `amixer`，零 `unsafe`）。

#![forbid(unsafe_code)]

use std::process::Command;

use crate::linux_parse::{
    find_pactl_mm3a_usb_sink, matches_wpctl_inspect_mm3a_usb, parse_amixer_sget,
    parse_proc_asound_mm3a_card, parse_wpctl_get_volume, parse_wpctl_status_sinks,
};
use crate::{
    MASTER_VOL_MAX_DB, MASTER_VOL_MIN_DB, OsAudioError, OsAudioSyncOutcome, OsAudioSyncTarget,
    UsbAudioEndpointProbe, db_to_linear_scalar, should_skip_scalar_write_for_max,
    should_skip_volume_write_for_max, step_to_target_db_for_max, volume_min_db_for_max,
};

fn run_cmd_stdout(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

fn run_cmd_status(program: &str, args: &[&str]) -> Result<(), OsAudioError> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|err| OsAudioError::PlatformCallFailed(format!("执行 `{program}` 失败：{err}")))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(OsAudioError::PlatformCallFailed(format!(
            "`{program}` 返回非零状态：{}",
            stderr.trim()
        )))
    }
}

fn find_wpctl_mm3a_usb_sink() -> Option<(String, String)> {
    let status = run_cmd_stdout("wpctl", &["status"])?;
    for entry in parse_wpctl_status_sinks(&status) {
        let lower = entry.label.to_ascii_lowercase();
        if !lower.contains("mm3a") && !lower.contains("moondrop") && !lower.contains("35d8") {
            continue;
        }
        if let Some(inspect) = run_cmd_stdout("wpctl", &["inspect", &entry.id])
            && matches_wpctl_inspect_mm3a_usb(&inspect, &entry.label)
        {
            return Some((entry.id, entry.label));
        }
    }
    None
}

fn sync_via_wpctl(
    sink_id: &str,
    target: OsAudioSyncTarget,
) -> Result<OsAudioSyncOutcome, OsAudioError> {
    let current = run_cmd_stdout("wpctl", &["get-volume", sink_id])
        .and_then(|out| parse_wpctl_get_volume(&out));
    let mut outcome = OsAudioSyncOutcome::default();

    if let Some(step) = target.volume_step {
        let min_db = volume_min_db_for_max(target.max_vol);
        let target_db = step_to_target_db_for_max(step, target.max_vol);
        let target_scalar = db_to_linear_scalar(target_db, min_db, MASTER_VOL_MAX_DB);
        let skip = current.is_some_and(|(cur_scalar, _)| {
            should_skip_scalar_write_for_max(cur_scalar, target_scalar, target.max_vol)
        });
        if !skip {
            let scalar_arg = format!("{target_scalar:.3}");
            run_cmd_status("wpctl", &["set-volume", sink_id, &scalar_arg])?;
            outcome.volume_updated = true;
        }
    }

    if let Some(muted) = target.muted {
        let skip = current.is_some_and(|(_, cur_muted)| cur_muted == muted);
        if !skip {
            let flag = if muted { "1" } else { "0" };
            run_cmd_status("wpctl", &["set-mute", sink_id, flag])?;
            outcome.mute_updated = true;
        }
    }

    Ok(outcome)
}

fn sync_via_pactl(target: OsAudioSyncTarget) -> Option<Result<OsAudioSyncOutcome, OsAudioError>> {
    let list_out = run_cmd_stdout("pactl", &["list", "sinks"])?;
    let sink = find_pactl_mm3a_usb_sink(&list_out)?;
    let mut outcome = OsAudioSyncOutcome::default();

    if let Some(step) = target.volume_step {
        let min_db = volume_min_db_for_max(target.max_vol);
        let target_db = step_to_target_db_for_max(step, target.max_vol);
        let target_scalar = db_to_linear_scalar(target_db, min_db, MASTER_VOL_MAX_DB);
        let skip = sink.volume_db.map_or_else(
            || {
                sink.volume_scalar.is_some_and(|s| {
                    should_skip_scalar_write_for_max(s, target_scalar, target.max_vol)
                })
            },
            |cur_db| should_skip_volume_write_for_max(cur_db, target_db, target.max_vol),
        );
        if !skip {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let pct = (target_scalar * 100.0).round().clamp(0.0, 100.0) as u8;
            let pct_arg = format!("{pct}%");
            if let Err(err) = run_cmd_status("pactl", &["set-sink-volume", &sink.name, &pct_arg]) {
                return Some(Err(err));
            }
            outcome.volume_updated = true;
        }
    }

    if let Some(muted) = target.muted
        && sink.muted != Some(muted)
    {
        let flag = if muted { "1" } else { "0" };
        if let Err(err) = run_cmd_status("pactl", &["set-sink-mute", &sink.name, flag]) {
            return Some(Err(err));
        }
        outcome.mute_updated = true;
    }

    Some(Ok(outcome))
}

fn find_amixer_control(card_id: &str) -> Option<(&'static str, String)> {
    for control in ["PCM", "Speaker", "Master"] {
        if let Some(out) = run_cmd_stdout("amixer", &["-c", card_id, "sget", control]) {
            return Some((control, out));
        }
    }
    None
}

fn sync_via_amixer(target: OsAudioSyncTarget) -> Option<Result<OsAudioSyncOutcome, OsAudioError>> {
    let proc_cards = std::fs::read_to_string("/proc/asound/cards").ok()?;
    let (card_id, _desc) = parse_proc_asound_mm3a_card(&proc_cards)?;
    let (control, sget_out) = find_amixer_control(&card_id)?;
    let (cur_db, cur_muted) = parse_amixer_sget(&sget_out);
    let mut outcome = OsAudioSyncOutcome::default();

    if let Some(step) = target.volume_step {
        let target_db = step_to_target_db_for_max(step, target.max_vol);
        if !cur_db.is_some_and(|db| should_skip_volume_write_for_max(db, target_db, target.max_vol))
        {
            let db_arg = format!("{target_db:.2}dB");
            if let Err(err) = run_cmd_status(
                "amixer",
                &["-c", &card_id, "-q", "sset", control, "--", &db_arg],
            ) {
                return Some(Err(err));
            }
            outcome.volume_updated = true;
        }
    }

    if let Some(muted) = target.muted
        && cur_muted != Some(muted)
    {
        let flag = if muted { "mute" } else { "unmute" };
        if let Err(err) = run_cmd_status("amixer", &["-c", &card_id, "-q", "sset", control, flag]) {
            return Some(Err(err));
        }
        outcome.mute_updated = true;
    }

    Some(Ok(outcome))
}

pub(crate) fn sync_mm3a_usb_audio(
    target: OsAudioSyncTarget,
) -> Result<OsAudioSyncOutcome, OsAudioError> {
    if let Some((sink_id, _label)) = find_wpctl_mm3a_usb_sink() {
        return sync_via_wpctl(&sink_id, target);
    }
    if let Some(res) = sync_via_pactl(target) {
        return res;
    }
    if let Some(res) = sync_via_amixer(target) {
        return res;
    }
    Err(OsAudioError::EndpointNotFound)
}

pub(crate) fn probe_mm3a_usb_audio() -> Result<UsbAudioEndpointProbe, OsAudioError> {
    if let Some((sink_id, label)) = find_wpctl_mm3a_usb_sink() {
        let current = run_cmd_stdout("wpctl", &["get-volume", &sink_id])
            .and_then(|out| parse_wpctl_get_volume(&out));
        return Ok(UsbAudioEndpointProbe {
            id: sink_id,
            name: label,
            uid: "pipewire-wpctl".to_owned(),
            volume_db: None,
            volume_scalar: current.map(|(s, _)| s),
            volume_db_range: Some((MASTER_VOL_MIN_DB, MASTER_VOL_MAX_DB)),
            muted: current.map(|(_, m)| m),
            volume_db_settable: false,
            volume_scalar_settable: true,
            mute_settable: true,
        });
    }
    if let Some(list_out) = run_cmd_stdout("pactl", &["list", "sinks"])
        && let Some(sink) = find_pactl_mm3a_usb_sink(&list_out)
    {
        return Ok(UsbAudioEndpointProbe {
            id: sink.name.clone(),
            name: sink.description,
            uid: sink.name,
            volume_db: sink.volume_db,
            volume_scalar: sink.volume_scalar,
            volume_db_range: Some((MASTER_VOL_MIN_DB, MASTER_VOL_MAX_DB)),
            muted: sink.muted,
            volume_db_settable: false,
            volume_scalar_settable: true,
            mute_settable: true,
        });
    }
    if let Ok(proc_cards) = std::fs::read_to_string("/proc/asound/cards")
        && let Some((card_id, desc)) = parse_proc_asound_mm3a_card(&proc_cards)
    {
        let (volume_db, muted) =
            find_amixer_control(&card_id).map_or((None, None), |(_, out)| parse_amixer_sget(&out));
        return Ok(UsbAudioEndpointProbe {
            id: card_id,
            name: desc,
            uid: "alsa-amixer".to_owned(),
            volume_db,
            volume_scalar: None,
            volume_db_range: Some((MASTER_VOL_MIN_DB, MASTER_VOL_MAX_DB)),
            muted,
            volume_db_settable: true,
            volume_scalar_settable: false,
            mute_settable: true,
        });
    }
    Err(OsAudioError::EndpointNotFound)
}
