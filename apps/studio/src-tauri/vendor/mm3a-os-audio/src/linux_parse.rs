//! Linux 音频工具（`wpctl` / `pactl` / `amixer`）纯文本输出解析器（零 `unsafe`、跨平台可单测）。

use crate::{is_mm3a_usb_audio_device, should_skip_volume_write_for_max};

/// `PulseAudio` / `PipeWire-Pulse` `PA_VOLUME_NORM` 标称满幅整数值（`0 dB` 对应 `65536`）。
pub const PA_VOLUME_NORM: u32 = 65_536;

/// 按 `PipeWire` (`wpctl`) / `PulseAudio` (`pactl`) 三次方音量律将分贝值映射为 `0.0..=1.0` 标量：
/// `scalar = 10^(dB / 60.0)`（与 `pa_sw_volume_from_dB` 完全一致）。
pub fn db_to_cubic_scalar(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.0;
    }
    if db >= 0.0 {
        return 1.0;
    }
    10_f32.powf(db / 60.0).clamp(0.0, 1.0)
}

/// 将 `PipeWire` (`wpctl`) / `PulseAudio` (`pactl`) 三次方音量标量反算为分贝值：
/// `dB = 60.0 * log10(scalar)`；当 `scalar <= 0` 或非有限值时返回 `None`。
pub fn cubic_scalar_to_db(scalar: f32) -> Option<f32> {
    if !scalar.is_finite() || scalar <= 0.0 {
        return None;
    }
    let db = 60.0 * scalar.log10();
    db.is_finite().then_some(db)
}

/// 将分贝值转换为精确的 `PulseAudio` 无符号 `pa_volume_t` 整数（`0..=65536`）。
///
/// 相比 `pactl` 负号 dB 字符串（`-22.50dB` 会被 `pactl` 当作相对衰减而非绝对值）及整数百分比
/// （低音量区间 1% 步长误差高达 ~1.8 dB），无符号 `pa_volume_t` 始终为绝对设定且精度达 `0.003 dB`。
pub fn db_to_pa_volume(db: f32) -> u32 {
    let scalar = db_to_cubic_scalar(db);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    {
        (scalar * (PA_VOLUME_NORM as f32))
            .round()
            .clamp(0.0, PA_VOLUME_NORM as f32) as u32
    }
}

/// `PipeWire` `wpctl` 三次方标量防回环判定：先将当前标量反算至 dB 域再与目标分贝比对容差。
pub fn should_skip_cubic_scalar_write_for_max(
    current_scalar: f32,
    target_db: f32,
    max_vol: u8,
) -> bool {
    cubic_scalar_to_db(current_scalar)
        .is_some_and(|cur_db| should_skip_volume_write_for_max(cur_db, target_db, max_vol))
}

/// 将 `wpctl status` 枚举出的所有 Audio Sinks 按命中概率排序：
/// 名称含 `mm3a`/`moondrop`/`35d8` 的条目优先检查，其余通用名称（如 `USB Audio Device`）保留在后段
/// 以便通过 `wpctl inspect` 读取 `device.vendor.id`/`device.product.id` 完成 VID/PID 识别。
pub fn prioritize_wpctl_sink_candidates(sinks: Vec<WpctlSinkEntry>) -> Vec<WpctlSinkEntry> {
    let (mut hinted, mut others): (Vec<_>, Vec<_>) = sinks.into_iter().partition(|entry| {
        let lower = entry.label.to_ascii_lowercase();
        lower.contains("mm3a") || lower.contains("moondrop") || lower.contains("35d8")
    });
    hinted.append(&mut others);
    hinted
}

/// `wpctl status` 中提取的候选 Sink 条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WpctlSinkEntry {
    pub id: String,
    pub label: String,
}

/// `pactl list sinks` 中解析出的 Sink 摘要。
#[derive(Debug, Clone, PartialEq)]
pub struct PactlSinkInfo {
    pub name: String,
    pub description: String,
    pub bus: String,
    pub vendor_id: String,
    pub product_id: String,
    pub muted: Option<bool>,
    pub volume_db: Option<f32>,
    pub volume_scalar: Option<f32>,
}

/// 从 `wpctl status` 输出中提取 `Audio -> Sinks:` 区块内的所有 Sink ID 与名称。
pub fn parse_wpctl_status_sinks(output: &str) -> Vec<WpctlSinkEntry> {
    let mut in_audio = false;
    let mut in_sinks = false;
    let mut sinks = Vec::new();

    for raw_line in output.lines() {
        let trimmed = raw_line.trim();
        if trimmed == "Audio" {
            in_audio = true;
            in_sinks = false;
            continue;
        }
        if matches!(trimmed, "Video" | "Settings" | "PipeWire") {
            in_audio = false;
            in_sinks = false;
            continue;
        }
        if !in_audio {
            continue;
        }
        if trimmed.contains("Sinks:") {
            in_sinks = true;
            continue;
        }
        if in_sinks
            && (trimmed.contains("Sources:")
                || trimmed.contains("Filters:")
                || trimmed.contains("Streams:")
                || trimmed.contains("Endpoints:")
                || trimmed.contains("Devices:"))
        {
            in_sinks = false;
            continue;
        }
        if !in_sinks {
            continue;
        }

        let cleaned = raw_line
            .trim_start_matches(|c: char| {
                c.is_whitespace() || matches!(c, '│' | '├' | '└' | '─' | '*' | '|')
            })
            .trim();
        let Some((id_part, rest)) = cleaned.split_once('.') else {
            continue;
        };
        let id = id_part.trim();
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let label = rest.split('[').next().unwrap_or(rest).trim().to_owned();
        sinks.push(WpctlSinkEntry {
            id: id.to_owned(),
            label,
        });
    }
    sinks
}

/// 根据 `wpctl inspect <id>` 输出判断该 Sink 是否为 `MOONDROP MM3A` USB 输出设备。
pub fn matches_wpctl_inspect_mm3a_usb(inspect_output: &str, fallback_label: &str) -> bool {
    let mut node_name = String::new();
    let mut node_desc = String::new();
    let mut bus = String::new();
    let mut vendor_id = String::new();
    let mut product_id = String::new();
    let mut has_bluez = false;

    for line in inspect_output.lines() {
        let cleaned = line.trim().trim_start_matches('*').trim();
        let Some((key, val)) = cleaned.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim().trim_matches('"').trim();
        if key.contains("bluez") || val.to_ascii_lowercase().contains("bluez") {
            has_bluez = true;
        }
        match key {
            "node.name" => val.clone_into(&mut node_name),
            "node.description" | "device.description" | "node.nick" => {
                if node_desc.is_empty() {
                    val.clone_into(&mut node_desc);
                }
            }
            "device.bus" => val.clone_into(&mut bus),
            "device.vendor.id" => val.clone_into(&mut vendor_id),
            "device.product.id" => val.clone_into(&mut product_id),
            _ => {}
        }
    }

    if has_bluez {
        return false;
    }
    let is_usb = bus.eq_ignore_ascii_case("usb")
        || node_name
            .to_ascii_lowercase()
            .starts_with("alsa_output.usb-");
    let display_name = if node_desc.is_empty() {
        fallback_label
    } else {
        node_desc.as_str()
    };
    let uid = format!("{node_name} {vendor_id}:{product_id}");
    is_mm3a_usb_audio_device(display_name, &uid, is_usb)
}

/// 解析 `wpctl get-volume <id>` 输出（如 `Volume: 0.50` 或 `Volume: 0.50 [MUTED]`）。
pub fn parse_wpctl_get_volume(output: &str) -> Option<(f32, bool)> {
    let trimmed = output.trim();
    let rest = trimmed.strip_prefix("Volume:")?.trim();
    let scalar_str = rest.split_whitespace().next()?;
    let scalar = scalar_str.parse::<f32>().ok().filter(|v| v.is_finite())?;
    let muted = trimmed.contains("[MUTED]");
    Some((scalar, muted))
}

/// 解析 `pactl list sinks` 输出并查找匹配的 `MOONDROP MM3A` USB Sink。
pub fn find_pactl_mm3a_usb_sink(output: &str) -> Option<PactlSinkInfo> {
    let mut current: Option<PactlSinkInfo> = None;
    let mut sinks = Vec::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Sink #") {
            if let Some(sink) = current.take() {
                sinks.push(sink);
            }
            current = Some(PactlSinkInfo {
                name: String::new(),
                description: String::new(),
                bus: String::new(),
                vendor_id: String::new(),
                product_id: String::new(),
                muted: None,
                volume_db: None,
                volume_scalar: None,
            });
            continue;
        }
        let Some(sink) = current.as_mut() else {
            continue;
        };
        if let Some(v) = trimmed.strip_prefix("Name:") {
            v.trim().clone_into(&mut sink.name);
        } else if let Some(v) = trimmed.strip_prefix("Description:") {
            v.trim().clone_into(&mut sink.description);
        } else if let Some(v) = trimmed.strip_prefix("Mute:") {
            sink.muted = match v.trim() {
                "yes" => Some(true),
                "no" => Some(false),
                _ => None,
            };
        } else if trimmed.starts_with("Volume:") && sink.volume_scalar.is_none() {
            let (scalar, db) = parse_pactl_volume_line(trimmed);
            sink.volume_scalar = scalar;
            sink.volume_db = db;
        } else if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            let val = v.trim().trim_matches('"').trim();
            match key {
                "device.bus" => val.clone_into(&mut sink.bus),
                "device.vendor.id" => val.clone_into(&mut sink.vendor_id),
                "device.product.id" => val.clone_into(&mut sink.product_id),
                _ => {}
            }
        }
    }
    if let Some(sink) = current {
        sinks.push(sink);
    }

    sinks.into_iter().find(|sink| {
        let is_usb = sink.bus.eq_ignore_ascii_case("usb")
            || sink
                .name
                .to_ascii_lowercase()
                .starts_with("alsa_output.usb-");
        let uid = format!("{} {}:{}", sink.name, sink.vendor_id, sink.product_id);
        is_mm3a_usb_audio_device(&sink.description, &uid, is_usb)
    })
}

fn parse_pactl_volume_line(line: &str) -> (Option<f32>, Option<f32>) {
    let mut scalar = None;
    let mut db = None;
    for part in line.split('/') {
        let part = part.trim();
        if scalar.is_none()
            && let Some(pct_str) = part.strip_suffix('%')
            && let Ok(pct) = pct_str.trim().parse::<f32>()
            && pct.is_finite()
        {
            scalar = Some((pct / 100.0).clamp(0.0, 2.0));
        }
        if db.is_none()
            && let Some(db_str) = part.strip_suffix("dB")
            && let Ok(val) = db_str.trim().parse::<f32>()
            && val.is_finite()
        {
            db = Some(val);
        }
    }
    (scalar, db)
}

/// 解析 `/proc/asound/cards` 提取 `MOONDROP MM3A` USB 声卡索引号。
pub fn parse_proc_asound_mm3a_card(proc_cards: &str) -> Option<(String, String)> {
    let lines: Vec<&str> = proc_cards.lines().collect();
    let mut idx = 0;
    while idx < lines.len() {
        let header = lines[idx].trim();
        let detail = lines.get(idx + 1).map_or("", |l| l.trim());
        if let Some((card_num_str, rest)) = header.split_once('[') {
            let card_num = card_num_str.trim();
            if !card_num.is_empty() && card_num.chars().all(|c| c.is_ascii_digit()) {
                let combined = format!("{rest} {detail}");
                let is_usb = combined.to_ascii_lowercase().contains("usb-audio")
                    || combined.to_ascii_lowercase().contains("usb");
                if is_mm3a_usb_audio_device(rest, detail, is_usb) {
                    return Some((card_num.to_owned(), combined));
                }
                idx += 2;
                continue;
            }
        }
        idx += 1;
    }
    None
}

/// 解析 `amixer -c <card> sget <control>` 输出中的当前播放（Playback）分贝值与静音状态。
///
/// 仅消费含 `Playback` 的通道行，排除纯 `Capture` 录音通道行；若同行同时包含 `Playback` 与 `Capture`，
/// 仅截取 `Playback` 段，避免把麦克风/录音增益误判为扬声器输出音量。
pub fn parse_amixer_sget(output: &str) -> (Option<f32>, Option<bool>) {
    let mut volume_db = None;
    let mut muted = None;
    for line in output.lines() {
        let trimmed = line.trim_start();
        if !trimmed.contains('[')
            || trimmed.starts_with("Capabilities:")
            || trimmed.starts_with("Limits:")
            || trimmed.starts_with("Playback channels:")
            || trimmed.starts_with("Capture channels:")
        {
            continue;
        }
        let Some(playback_pos) = trimmed.find("Playback") else {
            continue;
        };
        let playback_slice = &trimmed[playback_pos..];
        let playback_segment = match playback_slice.find("Capture") {
            Some(cap_pos) => &playback_slice[..cap_pos],
            None => playback_slice,
        };
        for segment in playback_segment.split('[') {
            let Some((inside, _)) = segment.split_once(']') else {
                continue;
            };
            let token = inside.trim();
            if volume_db.is_none()
                && let Some(db_str) = token.strip_suffix("dB")
                && let Ok(val) = db_str.trim().parse::<f32>()
                && val.is_finite()
            {
                volume_db = Some(val);
            }
            if muted.is_none() {
                match token {
                    "off" => muted = Some(true),
                    "on" => muted = Some(false),
                    _ => {}
                }
            }
        }
    }
    (volume_db, muted)
}

/// 尝试从 `amixer sget` 输出的 `Limits:` 行解析硬件 Playback 分贝范围（若输出未包含 dB 范围则返回 `None`）。
pub fn parse_amixer_sget_db_range(output: &str) -> Option<(f32, f32)> {
    for line in output.lines() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with("Limits:") || !trimmed.contains("Playback") {
            continue;
        }
        let playback_slice = trimmed.split_once("Playback")?.1;
        let playback_segment = match playback_slice.find("Capture") {
            Some(cap_pos) => &playback_slice[..cap_pos],
            None => playback_slice,
        };
        let mut dbs = Vec::new();
        for segment in playback_segment.split('[') {
            let Some((inside, _)) = segment.split_once(']') else {
                continue;
            };
            for part in inside.split(" - ") {
                let token = part.trim();
                if let Some(db_str) = token.strip_suffix("dB")
                    && let Ok(val) = db_str.trim().parse::<f32>()
                    && val.is_finite()
                {
                    dbs.push(val);
                }
            }
        }
        if dbs.len() >= 2 && dbs[1] > dbs[0] {
            return Some((dbs[0], dbs[1]));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_status_and_inspect_excluding_bluez() {
        let status = r"
PipeWire 'pipewire-0' [1.0.5]
Audio
 ├─ Devices:
 │      44. MOONDROP MM3A                       [alsa]
 │
 ├─ Sinks:
 │  *   58. MOONDROP MM3A Analog Stereo         [vol: 0.50]
 │      61. MOONDROP MM3A                       [vol: 0.80]
 │      65. Built-in Audio Analog Stereo        [vol: 0.30]
 │
 ├─ Sources:
 │      70. MOONDROP MM3A Mono                  [vol: 1.00]
";
        let sinks = parse_wpctl_status_sinks(status);
        assert_eq!(sinks.len(), 3);
        assert_eq!(sinks[0].id, "58");
        assert_eq!(sinks[0].label, "MOONDROP MM3A Analog Stereo");
        assert_eq!(sinks[1].id, "61");

        let inspect_usb = r#"
id 58, type PipeWire:Interface:Node
    device.bus = "usb"
    device.vendor.id = "0x35d8"
    device.product.id = "0x012e"
    node.description = "MOONDROP MM3A Analog Stereo"
    node.name = "alsa_output.usb-BAB_MOONDROP_MM3A_20170726905926-00.analog-stereo"
"#;
        let inspect_bt = r#"
id 61, type PipeWire:Interface:Node
    api.bluez5.address = "41:42:3B:5D:4A:91"
    device.bus = "bluetooth"
    node.description = "MOONDROP MM3A"
    node.name = "bluez_output.41_42_3B_5D_4A_91.1"
"#;
        assert!(matches_wpctl_inspect_mm3a_usb(inspect_usb, &sinks[0].label));
        assert!(!matches_wpctl_inspect_mm3a_usb(inspect_bt, &sinks[1].label));
    }

    #[test]
    fn parses_wpctl_get_volume_lines() {
        assert_eq!(
            parse_wpctl_get_volume("Volume: 0.50\n"),
            Some((0.50, false))
        );
        assert_eq!(
            parse_wpctl_get_volume("Volume: 0.25 [MUTED]\n"),
            Some((0.25, true))
        );
        assert_eq!(parse_wpctl_get_volume("invalid"), None);
    }

    #[test]
    fn finds_only_usb_sink_in_pactl_list_sinks() {
        let output = r#"
Sink #1
	Name: bluez_output.41_42_3B_5D_4A_91.1
	Description: MOONDROP MM3A
	Mute: no
	Volume: front-left: 65536 / 100% / 0.00 dB
	Properties:
		device.bus = "bluetooth"

Sink #2
	Name: alsa_output.usb-BAB_MOONDROP_MM3A_20170726905926-00.analog-stereo
	Description: MOONDROP MM3A Analog Stereo
	Mute: yes
	Volume: front-left: 32768 /  50% / -18.06 dB,   front-right: 32768 /  50% / -18.06 dB
	Properties:
		device.bus = "usb"
		device.vendor.id = "0x35d8"
		device.product.id = "0x012e"
"#;
        let sink = find_pactl_mm3a_usb_sink(output).expect("应匹配 USB Sink #2");
        assert_eq!(
            sink.name,
            "alsa_output.usb-BAB_MOONDROP_MM3A_20170726905926-00.analog-stereo"
        );
        assert_eq!(sink.muted, Some(true));
        assert!((sink.volume_db.expect("应解析 dB") - (-18.06)).abs() < 1e-3);
        assert!((sink.volume_scalar.expect("应解析标量") - 0.50).abs() < 1e-3);
    }

    #[test]
    fn parses_proc_asound_cards_and_amixer_sget() {
        let cards = r" 0 [PCH            ]: HDA-Intel - HDA Intel PCH
                      HDA Intel PCH at 0xf7c30000 irq 130
 2 [MM3A           ]: USB-Audio - MOONDROP MM3A
                      BAB MOONDROP MM3A at usb-0000:00:14.0-3, full speed
";
        let (card_id, desc) = parse_proc_asound_mm3a_card(cards).expect("应匹配 ALSA USB 卡 2");
        assert_eq!(card_id, "2");
        assert!(desc.contains("MOONDROP MM3A"));

        let sget = r"Simple mixer control 'PCM',0
  Capabilities: pvolume pvolume-joined pswitch pswitch-joined
  Playback channels: Mono
  Limits: Playback 0 - 16
  Mono: Playback 8 [50%] [-22.50dB] [on]
";
        let (db, muted) = parse_amixer_sget(sget);
        assert!((db.expect("应解析 amixer dB") - (-22.5)).abs() < 1e-4);
        assert_eq!(muted, Some(false));
        assert_eq!(parse_amixer_sget_db_range(sget), None);
    }

    #[test]
    fn amixer_sget_ignores_capture_lines_and_parses_optional_db_limits() {
        let mixed = r"Simple mixer control 'Headset',0
  Capabilities: pvolume cvolume pswitch cswitch
  Playback channels: Front Left - Front Right
  Capture channels: Mono
  Limits: Playback 0 - 100 [-50.00dB - 0.00dB] Capture 0 - 30 [-12.00dB - 18.00dB]
  Mono: Capture 20 [67%] [8.00dB] [off]
  Front Left: Playback 50 [50%] [-25.00dB] [on]
  Front Right: Playback 50 [50%] [-25.00dB] [on]
";
        let (db, muted) = parse_amixer_sget(mixed);
        assert!((db.expect("应读取 Playback dB 而非 Capture") - (-25.0)).abs() < 1e-4);
        assert_eq!(muted, Some(false));
        assert_eq!(parse_amixer_sget_db_range(mixed), Some((-50.0, 0.0)));

        let capture_only = r"Simple mixer control 'Mic',0
  Capabilities: cvolume cswitch
  Capture channels: Mono
  Mono: Capture 10 [50%] [6.00dB] [off]
";
        assert_eq!(parse_amixer_sget(capture_only), (None, None));
    }

    #[test]
    fn cubic_volume_curve_and_pa_volume_roundtrip_match_pipewire_and_pulseaudio() {
        use crate::{MASTER_VOL_MAX, MASTER_VOL_MAX_FINE, step_to_target_db_for_max};

        // PulseAudio 50% (32768 / 65536) == -18.0618 dB
        assert!((cubic_scalar_to_db(0.50).expect("有效 dB") - (-18.0618)).abs() < 1e-3);
        assert!((db_to_cubic_scalar(-18.0618) - 0.50).abs() < 1e-4);
        assert_eq!(db_to_pa_volume(0.0), PA_VOLUME_NORM);
        assert_eq!(db_to_pa_volume(-18.0618), 32_768);
        assert_eq!(db_to_cubic_scalar(f32::NAN), 0.0);
        assert_eq!(cubic_scalar_to_db(0.0), None);
        assert_eq!(cubic_scalar_to_db(-0.5), None);

        // 覆盖 16 档与 100 档全部档位：写入 pa_volume_t 后反算 dB 误差 < 0.01 dB，防回环精准命中
        for max_vol in [MASTER_VOL_MAX, MASTER_VOL_MAX_FINE] {
            for step in 0..=max_vol {
                let target_db = step_to_target_db_for_max(step, max_vol);
                let pa_vol = db_to_pa_volume(target_db);
                assert!(pa_vol > 0, "最低档位 -45/-50 dB 不得被压成 0 静音");
                #[allow(clippy::cast_precision_loss)]
                let roundtrip_scalar = (pa_vol as f32) / (PA_VOLUME_NORM as f32);
                let roundtrip_db = cubic_scalar_to_db(roundtrip_scalar).expect("有效反算 dB");
                assert!(
                    (roundtrip_db - target_db).abs() < 0.01,
                    "max_vol={max_vol} step={step}: target={target_db} roundtrip={roundtrip_db}"
                );
                assert!(should_skip_cubic_scalar_write_for_max(
                    roundtrip_scalar,
                    target_db,
                    max_vol
                ));
            }
        }

        // 错误线性值 0.50（-18.06 dB）与 -22.5 dB / -25.0 dB 明显偏差，防回环必须判定需要重写
        assert!(!should_skip_cubic_scalar_write_for_max(
            0.50,
            -22.5,
            MASTER_VOL_MAX
        ));
        assert!(!should_skip_cubic_scalar_write_for_max(
            0.50,
            -25.0,
            MASTER_VOL_MAX_FINE
        ));
    }

    #[test]
    fn wpctl_sink_prioritization_retains_generic_labels_for_vid_pid_inspection() {
        let sinks = vec![
            WpctlSinkEntry {
                id: "40".to_owned(),
                label: "USB Audio Device".to_owned(),
            },
            WpctlSinkEntry {
                id: "58".to_owned(),
                label: "MOONDROP MM3A Analog Stereo".to_owned(),
            },
            WpctlSinkEntry {
                id: "65".to_owned(),
                label: "Built-in Audio".to_owned(),
            },
        ];
        let ordered = prioritize_wpctl_sink_candidates(sinks);
        assert_eq!(ordered.len(), 3);
        assert_eq!(ordered[0].id, "58");
        assert_eq!(ordered[1].id, "40");
        assert_eq!(ordered[2].id, "65");
    }
}
