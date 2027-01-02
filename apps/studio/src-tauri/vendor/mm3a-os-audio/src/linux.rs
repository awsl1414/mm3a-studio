//! Linux 纯安全命令行同步实现（按优先级回退：`wpctl` → `pactl` → `amixer`，零 `unsafe`）。

#![forbid(unsafe_code)]

use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::linux_parse::{
    cubic_scalar_to_db, db_to_cubic_scalar, db_to_pa_volume, find_pactl_mm3a_usb_sink,
    matches_wpctl_inspect_mm3a_usb, parse_amixer_sget, parse_amixer_sget_db_range,
    parse_proc_asound_mm3a_card, parse_wpctl_get_volume, parse_wpctl_status_sinks,
    prioritize_wpctl_sink_candidates, should_skip_cubic_scalar_write_for_max,
};
use crate::{
    OsAudioError, OsAudioSyncOutcome, OsAudioSyncTarget, UsbAudioEndpointProbe,
    should_skip_volume_write_for_max, step_to_target_db_for_max,
};

/// 单次 Linux 音频 CLI 子进程最大阻塞时长，防止 `PipeWire` / `PulseAudio` 守护进程挂起导致同步队列永久死锁。
const CMD_TIMEOUT: Duration = Duration::from_secs(3);
/// 单个子进程管道最大读取字节数（4 MiB），防止异常输出耗尽内存。
const MAX_CMD_OUTPUT_BYTES: u64 = 4 * 1024 * 1024;

struct CmdOutput {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn spawn_pipe_reader<R: Read + Send + 'static>(pipe: Option<R>) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(reader) = pipe {
            let _ = reader.take(MAX_CMD_OUTPUT_BYTES).read_to_end(&mut buf);
        }
        buf
    })
}

fn run_cmd_with_timeout(program: &str, args: &[&str]) -> Result<CmdOutput, OsAudioError> {
    run_cmd_with_timeout_duration(program, args, CMD_TIMEOUT)
}

fn run_cmd_with_timeout_duration(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<CmdOutput, OsAudioError> {
    let mut child = Command::new(program)
        .args(args)
        // 强制 C locale，避免 `pactl` 等工具在非英语 locale（如 `zh_CN.UTF-8`）输出本地化字段导致解析失效。
        .env("LC_ALL", "C")
        .env("LANG", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| OsAudioError::PlatformCallFailed(format!("执行 `{program}` 失败：{err}")))?;

    let stdout_handle = spawn_pipe_reader(child.stdout.take());
    let stderr_handle = spawn_pipe_reader(child.stderr.take());

    let deadline = Instant::now() + timeout;
    let mut sleep_ms = 5_u64;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let now = Instant::now();
                if now >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_handle.join();
                    let _ = stderr_handle.join();
                    return Err(OsAudioError::PlatformCallFailed(format!(
                        "执行 `{program}` 超时（>{}ms）",
                        timeout.as_millis()
                    )));
                }
                let remaining = deadline.saturating_duration_since(now);
                thread::sleep(Duration::from_millis(sleep_ms).min(remaining));
                sleep_ms = (sleep_ms * 2).min(20);
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_handle.join();
                let _ = stderr_handle.join();
                return Err(OsAudioError::PlatformCallFailed(format!(
                    "等待 `{program}` 退出失败：{err}"
                )));
            }
        }
    };

    let stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();
    Ok(CmdOutput {
        status,
        stdout,
        stderr,
    })
}

fn run_cmd_stdout(program: &str, args: &[&str]) -> Option<String> {
    let output = run_cmd_with_timeout(program, args).ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

fn run_cmd_status(program: &str, args: &[&str]) -> Result<(), OsAudioError> {
    let output = run_cmd_with_timeout(program, args)?;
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
    for entry in prioritize_wpctl_sink_candidates(parse_wpctl_status_sinks(&status)) {
        if let Some(inspect) = run_cmd_stdout("wpctl", &["inspect", "--", &entry.id])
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
    let current = run_cmd_stdout("wpctl", &["get-volume", "--", sink_id])
        .and_then(|out| parse_wpctl_get_volume(&out));
    let mut outcome = OsAudioSyncOutcome::default();

    if let Some(step) = target.volume_step {
        let target_db = step_to_target_db_for_max(step, target.max_vol);
        let target_scalar = db_to_cubic_scalar(target_db);
        let skip = current.is_some_and(|(cur_scalar, _)| {
            should_skip_cubic_scalar_write_for_max(cur_scalar, target_db, target.max_vol)
        });
        if !skip {
            let scalar_arg = format!("{target_scalar:.4}");
            run_cmd_status("wpctl", &["set-volume", "--", sink_id, &scalar_arg])?;
            outcome.volume_updated = true;
        }
    }

    if let Some(muted) = target.muted {
        let skip = current.is_some_and(|(_, cur_muted)| cur_muted == muted);
        if !skip {
            let flag = if muted { "1" } else { "0" };
            run_cmd_status("wpctl", &["set-mute", "--", sink_id, flag])?;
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
        let target_db = step_to_target_db_for_max(step, target.max_vol);
        let current_db = sink
            .volume_db
            .or_else(|| sink.volume_scalar.and_then(cubic_scalar_to_db));
        let skip = current_db.is_some_and(|cur_db| {
            should_skip_volume_write_for_max(cur_db, target_db, target.max_vol)
        });
        if !skip {
            // 使用精确的无符号 `pa_volume_t`（`0..=65536`）并加 `--` 选项终止符，
            // 既满足三次方音量律（误差 < 0.01 dB），又避免 `-XdB` 被 `pactl` 误解析为相对减益或 CLI 选项。
            let pa_vol_arg = db_to_pa_volume(target_db).to_string();
            if let Err(err) =
                run_cmd_status("pactl", &["set-sink-volume", "--", &sink.name, &pa_vol_arg])
            {
                return Some(Err(err));
            }
            outcome.volume_updated = true;
        }
    }

    if let Some(muted) = target.muted
        && sink.muted != Some(muted)
    {
        let flag = if muted { "1" } else { "0" };
        if let Err(err) = run_cmd_status("pactl", &["set-sink-mute", "--", &sink.name, flag]) {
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
        let current = run_cmd_stdout("wpctl", &["get-volume", "--", &sink_id])
            .and_then(|out| parse_wpctl_get_volume(&out));
        let volume_scalar = current.map(|(s, _)| s);
        return Ok(UsbAudioEndpointProbe {
            id: sink_id,
            name: label,
            uid: "pipewire-wpctl".to_owned(),
            volume_db: volume_scalar.and_then(cubic_scalar_to_db),
            volume_scalar,
            volume_db_range: None,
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
            volume_db_range: None,
            muted: sink.muted,
            volume_db_settable: false,
            volume_scalar_settable: true,
            mute_settable: true,
        });
    }
    if let Ok(proc_cards) = std::fs::read_to_string("/proc/asound/cards")
        && let Some((card_id, desc)) = parse_proc_asound_mm3a_card(&proc_cards)
    {
        let control_out = find_amixer_control(&card_id);
        let (volume_db, muted) = control_out
            .as_ref()
            .map_or((None, None), |(_, out)| parse_amixer_sget(out));
        let volume_db_range = control_out
            .as_ref()
            .and_then(|(_, out)| parse_amixer_sget_db_range(out));
        return Ok(UsbAudioEndpointProbe {
            id: card_id,
            name: desc,
            uid: "alsa-amixer".to_owned(),
            volume_db,
            volume_scalar: None,
            volume_db_range,
            muted,
            volume_db_settable: true,
            volume_scalar_settable: false,
            mute_settable: true,
        });
    }
    Err(OsAudioError::EndpointNotFound)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_runner_enforces_c_locale_and_bounded_timeout() {
        let out = run_cmd_with_timeout_duration(
            "sh",
            &["-c", "printf '%s|%s' \"$LC_ALL\" \"$LANG\""],
            Duration::from_secs(2),
        )
        .expect("应正常执行短命令");
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout), "C|C");

        let started = Instant::now();
        let err = run_cmd_with_timeout_duration("sleep", &["10"], Duration::from_millis(120))
            .expect_err("卡死子进程必须在超时后被强杀返回错误");
        assert!(
            matches!(err, OsAudioError::PlatformCallFailed(ref msg) if msg.contains("超时")),
            "unexpected error: {err:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
