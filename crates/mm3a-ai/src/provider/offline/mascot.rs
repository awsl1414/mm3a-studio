//! 离线规则引擎：桌宠互动台词与姿态生成。

use crate::guard::sanitize_mascot_reply;
use crate::models::{
    AiMascotInteractionKind, AiMascotMood, AiMascotPose, AiMascotReply, AiMascotRequest,
    AiReplySource,
};

use super::contains_any;

pub(super) fn generate_mascot_reply(req: &AiMascotRequest) -> AiMascotReply {
    let en = req.context.is_english();
    let hour = req.context.local_hour % 24;
    let user_msg = req.user_message.as_deref().map_or_default(str::trim);
    let lower_msg = user_msg.to_ascii_lowercase();

    let (mood, pose, candidates) =
        if !user_msg.is_empty() && matches!(req.interaction, AiMascotInteractionKind::Chat) {
            chat_candidates(req, &lower_msg, en)
        } else if matches!(req.interaction, AiMascotInteractionKind::Pat) {
            pat_candidates(en)
        } else if !req.context.connected {
            offline_candidates(en)
        } else if req.context.muted {
            muted_candidates(en)
        } else {
            time_of_day_candidates(req, hour, en)
        };

    let chosen = pick_non_repeating(
        &candidates,
        &req.recent_lines,
        usize::from(req.context.master_volume)
            .wrapping_add(usize::from(hour))
            .wrapping_add(user_msg.len()),
    );

    sanitize_mascot_reply(AiMascotReply {
        text: chosen,
        mood,
        suggested_pose: pose,
        source: AiReplySource::LocalRuleFallback,
        fallback_reason: None,
    })
}

fn chat_candidates(
    req: &AiMascotRequest,
    lower_msg: &str,
    en: bool,
) -> (AiMascotMood, AiMascotPose, Vec<String>) {
    if contains_any(
        lower_msg,
        &["eq", "peq", "调音", "均衡", "低频", "人声", "bass", "vocal"],
    ) {
        (
            AiMascotMood::Focused,
            AiMascotPose::Note,
            if en {
                vec![
                    "Try describing the sound you want in the tuning panel, and preview the curve first.".to_owned(),
                    "We can trim muddy low-mids or lift vocal clarity, then compare before applying.".to_owned(),
                    "Start with small adjustments around 200 Hz and 3 kHz to keep the monitor balance natural.".to_owned(),
                ]
            } else {
                vec![
                    "可以在调音台告诉我想要的听感，先生成曲线试听对比再决定是否写入音箱。"
                        .to_owned(),
                    "微调低频收敛或人声前推时，先在调音台预览频响变化会更稳妥。".to_owned(),
                    "想让声音更通透的话，可以试试轻收中低频并搭配柔和的高频延展。".to_owned(),
                ]
            },
        )
    } else if contains_any(
        lower_msg,
        &["累", "晚安", "困", "睡", "tired", "sleep", "night"],
    ) {
        (
            AiMascotMood::Sleepy,
            AiMascotPose::Sleep,
            if en {
                vec![
                    "Rest well tonight. Lowering the volume gently makes late listening much easier on the ears.".to_owned(),
                    "Take a quiet break whenever you need. Your desktop monitor will wait calmly right here.".to_owned(),
                ]
            } else {
                vec![
                    "辛苦了，早点休息吧。深夜听歌时把音量调柔和一些，耳朵会更放松。".to_owned(),
                    "夜深了就让音乐慢慢淡出吧，我会在这里安静守着桌面监听状态。".to_owned(),
                ]
            },
        )
    } else if contains_any(
        lower_msg,
        &["音量", "静音", "volume", "mute", "loud", "quiet"],
    ) {
        let max_vol = req.context.resolved_master_volume_max();
        let pct = req.context.master_volume_percent();
        (
            AiMascotMood::Calm,
            AiMascotPose::Listen,
            if en {
                vec![
                    format!(
                        "Current level is {}/{} ({pct}%) on {} input. Adjust gently to keep a comfortable nearfield balance.",
                        req.context.master_volume, max_vol, req.context.input_source
                    ),
                    "Nearfield desktop listening usually feels clearest at moderate levels with relaxed dynamics.".to_owned(),
                ]
            } else {
                vec![
                    format!(
                        "当前是 {} 输入、音量 {}/{}（{pct}%），近场桌面聆听保持适中声压会更清晰耐听。",
                        req.context.input_source, req.context.master_volume, max_vol
                    ),
                    "需要安静思考时可以一键静音，回来再轻轻推回熟悉的监听音量。".to_owned(),
                ]
            },
        )
    } else {
        (
            AiMascotMood::Curious,
            AiMascotPose::Nod,
            if en {
                vec![
                    format!(
                        "Got it. Listening on {} with {} preset right now, tell me anytime if you want a tuning idea.",
                        req.context.input_source, req.context.eq_preset
                    ),
                    "I am right here by the monitor. Ask me for a tuning direction or a quick audio check anytime.".to_owned(),
                    "Noted. Whenever you want to shape the bass, vocals, or treble, we can sketch a curve together.".to_owned(),
                ]
            } else {
                vec![
                    format!(
                        "收到啦。当前在 {} 通道使用 {} 曲线，想微调听感随时和我说。",
                        req.context.input_source, req.context.eq_preset
                    ),
                    "我就在桌角陪着你呢，想换个听感方向或者检查音频状态都可以告诉我。".to_owned(),
                    "听起来不错，如果觉得这首歌低频或人声差一点感觉，随时可以一起调一组曲线。"
                        .to_owned(),
                ]
            },
        )
    }
}

fn pat_candidates(en: bool) -> (AiMascotMood, AiMascotPose, Vec<String>) {
    (
        AiMascotMood::Playful,
        AiMascotPose::Sparkle,
        if en {
            vec![
                "Hehe, head pats received. Ready to tune your next track whenever you are."
                    .to_owned(),
                "That feels cozy. Keeping an eye on your MM3A tone balance right now.".to_owned(),
                "Thank you for checking in. Want to explore a warmer or brighter curve today."
                    .to_owned(),
            ]
        } else {
            vec![
                "嗯哼，摸头收到啦。今天想听偏暖润还是偏通透一点的声音呢。".to_owned(),
                "被轻轻拍了拍，心情变好了，继续陪你守着桌面好声音。".to_owned(),
                "嘿嘿，米娅状态满格，随时可以帮你构思下一组听感曲线。".to_owned(),
            ]
        },
    )
}

fn offline_candidates(en: bool) -> (AiMascotMood, AiMascotPose, Vec<String>) {
    (
        AiMascotMood::Calm,
        AiMascotPose::Idle,
        if en {
            vec![
                "Standing by in offline preview. Connect your MM3A via USB or Bluetooth whenever you are ready.".to_owned(),
                "Waiting quietly for your MM3A. You can still sketch and preview EQ curves offline.".to_owned(),
            ]
        } else {
            vec![
                "当前处于离线待机状态，接上 USB 或蓝牙后即可同步 MM3A 实时状态。".to_owned(),
                "音箱暂未连接，不过你依然可以先在调音台构思并预览均衡曲线。".to_owned(),
            ]
        },
    )
}

fn muted_candidates(en: bool) -> (AiMascotMood, AiMascotPose, Vec<String>) {
    (
        AiMascotMood::Sleepy,
        AiMascotPose::Sleep,
        if en {
            vec![
                "Output is muted right now. Enjoy the quiet moment and unmute whenever you want music back.".to_owned(),
                "Quiet mode active. I will keep still until you bring the sound back.".to_owned(),
            ]
        } else {
            vec![
                "当前已静音，先享受片刻安静吧，想听歌时再解除静音。".to_owned(),
                "声音暂时歇息中，我会安静待在桌角等你恢复播放。".to_owned(),
            ]
        },
    )
}

fn time_of_day_candidates(
    req: &AiMascotRequest,
    hour: u8,
    en: bool,
) -> (AiMascotMood, AiMascotPose, Vec<String>) {
    if !(6..23).contains(&hour) {
        (
            AiMascotMood::Sleepy,
            AiMascotPose::Sleep,
            if en {
                vec![
                    "Late night session. Soft volume and a gentle treble curve keep midnight listening relaxed.".to_owned(),
                    "Stars are out. A subtle low-volume balance helps details stay clear without fatigue.".to_owned(),
                ]
            } else {
                vec![
                    "已经很晚啦，深夜小音量聆听可以试试柔和耐听曲线，耳朵更轻松。".to_owned(),
                    "星光静谧的深夜档，保持轻柔声压也能听清细腻的细节。".to_owned(),
                ]
            },
        )
    } else if hour < 12 {
        (
            AiMascotMood::Happy,
            AiMascotPose::Wave,
            if en {
                vec![
                    format!(
                        "Good morning. MM3A is ready on {} input with {} preset.",
                        req.context.input_source, req.context.eq_preset
                    ),
                    "Fresh morning air and clean studio acoustics. Ready for your first playlist today.".to_owned(),
                ]
            } else {
                vec![
                    format!(
                        "早安，MM3A 已在 {} 输入就绪，当前为 {} 听感模式。",
                        req.context.input_source, req.context.eq_preset
                    ),
                    "清晨听一首通透的曲子很提神，今天想从哪种风格开始呢。".to_owned(),
                ]
            },
        )
    } else if hour < 18 {
        let max_vol = req.context.resolved_master_volume_max();
        let pct = req.context.master_volume_percent();
        (
            AiMascotMood::Focused,
            AiMascotPose::Listen,
            if en {
                vec![
                    format!(
                        "Afternoon focus mode on {} input, volume {}/{} ({pct}%). Balanced tone keeps long sessions comfortable.",
                        req.context.input_source, req.context.master_volume, max_vol
                    ),
                    "Steady afternoon rhythm. Let me know if vocals need a touch more clarity."
                        .to_owned(),
                ]
            } else {
                vec![
                    format!(
                        "午后专注时光，当前 {} 输入、音量 {}/{}（{pct}%），均衡听感久听不易疲劳。",
                        req.context.input_source, req.context.master_volume, max_vol
                    ),
                    "下午好，正在留意当前声场平衡，想微调人声或低频随时叫我。".to_owned(),
                ]
            },
        )
    } else {
        (
            AiMascotMood::Happy,
            AiMascotPose::Note,
            if en {
                vec![
                    format!(
                        "Good evening. {} input is active on {} preset, ideal for unwinding with music.",
                        req.context.input_source, req.context.eq_preset
                    ),
                    "Evening listening time. A warm nearfield balance makes vocals feel closer."
                        .to_owned(),
                ]
            } else {
                vec![
                    format!(
                        "晚上好，当前 {} 输入使用 {} 曲线，很适合放松听几首喜欢的歌。",
                        req.context.input_source, req.context.eq_preset
                    ),
                    "夜色降临，桌面监听状态稳定，要不要试试更有氛围感的调音。".to_owned(),
                ]
            },
        )
    }
}

fn pick_non_repeating(candidates: &[String], recent: &[String], seed: usize) -> String {
    if candidates.is_empty() {
        return "正在安静陪伴监听中。".to_owned();
    }
    let len = candidates.len();
    for offset in 0..len {
        let idx = (seed + offset) % len;
        let candidate = &candidates[idx];
        if !recent.iter().any(|prev| prev.trim() == candidate.trim()) {
            return candidate.clone();
        }
    }
    candidates[seed % len].clone()
}
