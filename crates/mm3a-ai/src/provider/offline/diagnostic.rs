//! 离线规则引擎：消费级只读设备状态诊断建议生成。

use crate::guard::sanitize_diagnostic_advice;
use crate::models::{AiDiagnosticAdvice, AiDiagnosticRequest, AiReplySource};

use super::contains_any;

pub(super) fn generate_diagnostic_advice(req: &AiDiagnosticRequest) -> AiDiagnosticAdvice {
    let en = req.context.is_english();
    let lower = req.symptom.trim().to_ascii_lowercase();
    let mut steps = Vec::new();

    collect_state_steps(req, en, &mut steps);
    collect_symptom_steps(req, &lower, en, &mut steps);

    if steps.is_empty() {
        let max_vol = req.context.resolved_master_volume_max();
        let pct = req.context.master_volume_percent();
        steps.push(if en {
            format!(
                "Current status: {} input, volume {}/{} ({pct}%), {} EQ preset.",
                req.context.input_source, req.context.master_volume, max_vol, req.context.eq_preset
            )
        } else {
            format!(
                "当前只读状态：{} 输入、音量 {}/{}（{pct}%）、{} 曲线模式。",
                req.context.input_source, req.context.master_volume, max_vol, req.context.eq_preset
            )
        });
        steps.push(if en {
            "If you hear unexpected tonal shift, compare against the Monitor flat preset to isolate the source.".to_owned()
        } else {
            "如感觉听感异常，可先切换至监听平直预设进行对比排查。".to_owned()
        });
    }

    let summary = if en {
        "Read-only acoustic status check completed with suggested next steps.".to_owned()
    } else {
        "已根据当前只读设备状态整理排查建议，可按以下顺序逐步核对。".to_owned()
    };

    sanitize_diagnostic_advice(AiDiagnosticAdvice {
        summary,
        steps,
        source: AiReplySource::LocalRuleFallback,
        fallback_reason: None,
    })
}

fn collect_state_steps(req: &AiDiagnosticRequest, en: bool, steps: &mut Vec<String>) {
    if !req.context.connected {
        steps.push(if en {
            "Confirm the MM3A speaker is powered on and connected via USB-C or paired over Bluetooth.".to_owned()
        } else {
            "请先确认 MM3A 音箱已通电开机，并已接入 USB-C 数据线或完成蓝牙配对连接。".to_owned()
        });
    }
    if req.context.muted {
        steps.push(if en {
            "Output is currently muted. Unmute in the main console or press the volume dial."
                .to_owned()
        } else {
            "当前设备处于静音状态，请在主控台解除静音或轻按音箱旋钮恢复声音。".to_owned()
        });
    }
    if req.context.master_volume == 0 {
        let max_vol = u16::from(req.context.resolved_master_volume_max());
        let low = ((max_vol * 38) / 100).max(1);
        let high = ((max_vol * 62) / 100).max(low + 1);
        steps.push(if en {
            format!(
                "Master volume is at 0. Raise volume gradually to steps {low} to {high} (~40% to 60%) for normal nearfield listening."
            )
        } else {
            format!(
                "当前主音量为 0，建议逐步调高至 {low} 至 {high} 档（约 40% 至 60%）再检查播放输出。"
            )
        });
    }
}

fn collect_symptom_steps(
    req: &AiDiagnosticRequest,
    lower: &str,
    en: bool,
    steps: &mut Vec<String>,
) {
    if contains_any(
        lower,
        &["无声", "没声音", "不出声", "silent", "no sound", "no audio"],
    ) {
        steps.push(if en {
            format!(
                "Verify the active input source ({}) matches the cable or Bluetooth host currently playing audio.",
                req.context.input_source
            )
        } else {
            format!(
                "核对当前输入通道（{}）与实际播放信号源一致，并在系统声音设置中选择 MM3A 作为默认输出。",
                req.context.input_source
            )
        });
    } else if contains_any(
        lower,
        &["破音", "失真", "爆音", "削波", "clip", "distort", "crackle"],
    ) {
        steps.push(if en {
            "Lower pre-gain below 0 dB to leave enough headroom for boosted EQ bands.".to_owned()
        } else {
            "若使用了正向均衡增益，请确认前置增益留有足够负余量（不高于 0 dB）以避免数字过载。"
                .to_owned()
        });
        steps.push(if en {
            "Check whether system player volume or extra software EQ is pushing peaks over full scale.".to_owned()
        } else {
            "检查播放器或系统端是否叠加了额外音效增强，建议保持系统端直通输出。".to_owned()
        });
    } else if contains_any(
        lower,
        &[
            "蓝牙",
            "断连",
            "卡顿",
            "ldac",
            "bluetooth",
            "stutter",
            "drop",
        ],
    ) {
        steps.push(if en {
            "Keep the Bluetooth host within close line of sight and avoid high-bitrate conflicts when dual-device mode is active.".to_owned()
        } else {
            "尽量减少蓝牙信号遮挡；若开启双设备连接，高码率蓝牙编码会自动让位以保证连接稳定。"
                .to_owned()
        });
        steps.push(if en {
            "If wireless pairing behaves unexpectedly, clear the Bluetooth pairing list and pair again cleanly.".to_owned()
        } else {
            "若多次连接异常，可在蓝牙设置中清除配对记录后重新配对连接。".to_owned()
        });
    } else if contains_any(lower, &["休眠", "关机", "sleep", "power", "standby"]) {
        steps.push(if en {
            "Review auto-sleep timeout and countdown timer settings in the Light & Sleep tab."
                .to_owned()
        } else {
            "请在「灯光与休眠」页面核对无信号自动休眠时长与倒计时关机设置。".to_owned()
        });
    }
}
