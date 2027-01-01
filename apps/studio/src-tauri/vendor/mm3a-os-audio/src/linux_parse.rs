//! Linux 音频工具（`wpctl` / `pactl` / `amixer`）纯文本输出解析器（零 `unsafe`、跨平台可单测）。

use crate::is_mm3a_usb_audio_device;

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

/// 解析 `amixer -c <card> sget <control>` 输出中的当前分贝值与静音状态。
pub fn parse_amixer_sget(output: &str) -> (Option<f32>, Option<bool>) {
    let mut volume_db = None;
    let mut muted = None;
    for line in output.lines() {
        if !line.contains('[') {
            continue;
        }
        for segment in line.split('[') {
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
    }
}
