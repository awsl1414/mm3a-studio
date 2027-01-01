//! `protocol` 与 `schema` 子命令实现：协议常量查询、NVRAM 编解码与 JSON Schema 导出。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use mm3a_core::{OtaConfig, OtaReport};
use mm3a_fot::FotInspection;
use mm3a_protocol::constants::{V2_NVRAM_EXT_SCHEMA_VER, V2_NVRAM_SCHEMA_VER};
use mm3a_protocol::{
    DeviceCapabilities, DeviceSnapshot, InputSource, ProtocolInfo, V2_NVRAM_CRC_OFFSET,
    V2_NVRAM_EXT_CRC_OFFSET, V2NvramConfig, V2NvramExtConfig, crc8_smbus,
};
use schemars::schema_for;
use serde::Serialize;
use serde_json::{Value, json};

use super::output::{parse_hex_bytes, parse_rgb};
use crate::backend::SourceArg;
use crate::backend::transport_helpers::bytes_to_hex;
use crate::error::CliError;

#[derive(Debug, Serialize)]
struct SchemaIndex {
    schema_count: usize,
    files: BTreeMap<String, String>,
}

pub fn cmd_schema_export(out_dir: &Path) -> Result<(Value, String), CliError> {
    fs::create_dir_all(out_dir).map_err(|err| {
        CliError::internal_error(format!("创建目录 `{}` 失败：{err}", out_dir.display()))
    })?;

    let mut all_schemas: BTreeMap<String, Value> = BTreeMap::new();
    let core_entries = [
        (
            "DeviceSnapshot",
            serde_json::to_value(schema_for!(DeviceSnapshot)),
        ),
        (
            "DeviceCapabilities",
            serde_json::to_value(schema_for!(DeviceCapabilities)),
        ),
        (
            "ProtocolInfo",
            serde_json::to_value(schema_for!(ProtocolInfo)),
        ),
        (
            "FotInspection",
            serde_json::to_value(schema_for!(FotInspection)),
        ),
        (
            "V2NvramConfig",
            serde_json::to_value(schema_for!(V2NvramConfig)),
        ),
        ("OtaConfig", serde_json::to_value(schema_for!(OtaConfig))),
        ("OtaReport", serde_json::to_value(schema_for!(OtaReport))),
    ];
    for (name, res) in core_entries {
        let val =
            res.map_err(|err| CliError::internal_error(format!("{name} Schema 生成失败：{err}")))?;
        all_schemas.insert(name.to_owned(), val);
    }
    let community_schemas = mm3a_community::try_export_schemas()
        .map_err(|err| CliError::internal_error(format!("社区 Schema 生成失败：{err}")))?;
    for (name, schema) in community_schemas {
        all_schemas.insert(name, schema);
    }

    let mut files = BTreeMap::new();
    for (name, schema) in &all_schemas {
        let filename = format!("{name}.schema.json");
        let path = out_dir.join(&filename);
        let content = serde_json::to_string_pretty(schema)
            .map_err(|err| CliError::internal_error(format!("{name} 的 JSON 序列化失败：{err}")))?;
        fs::write(&path, format!("{content}\n")).map_err(|err| {
            CliError::internal_error(format!("写入 `{}` 失败：{err}", path.display()))
        })?;
        files.insert(name.clone(), filename);
    }

    let index = SchemaIndex {
        schema_count: files.len(),
        files,
    };
    let index_json = serde_json::to_string_pretty(&index)
        .map_err(|err| CliError::internal_error(format!("序列化 index.json 失败：{err}")))?;
    fs::write(out_dir.join("index.json"), format!("{index_json}\n"))
        .map_err(|err| CliError::internal_error(format!("写入 index.json 失败：{err}")))?;

    let data = json!({
        "outDir": out_dir.display().to_string(),
        "schemaCount": index.schema_count,
        "files": index.files,
    });
    let text = format!(
        "已导出 {} 个 JSON Schema 至 {}",
        index.schema_count,
        out_dir.display()
    );
    Ok((data, text))
}

pub fn cmd_protocol_info() -> Result<(Value, String), CliError> {
    let info = ProtocolInfo::default();
    let val = serde_json::to_value(&info)
        .map_err(|err| CliError::internal_error(format!("JSON 序列化失败：{err}")))?;
    let mut text = String::new();
    let _ = writeln!(text, "型号:                {}", info.model);
    let _ = writeln!(text, "产品 UUID:           {}", info.product_uuid);
    let _ = writeln!(
        text,
        "USB VID:PID:         0x{:04X}:0x{:04X}",
        info.usb_vid, info.usb_pid
    );
    let _ = writeln!(
        text,
        "USB HID 报告:        ID=0x{:02X}, len={} B, usage_page=0x{:04X}",
        info.hid_report_id, info.hid_report_len, info.hid_usage_page
    );
    let _ = writeln!(text, "USB 音频类别:        {}", info.audio_usb_class);
    let _ = writeln!(text, "蓝牙高清编解码:      {}", info.bluetooth_hi_res_codec);
    let _ = writeln!(
        text,
        "BLE GAIA 服务:       {} (RX {}, TX {}, 上限 {} B)",
        info.gaia_service_uuid,
        info.gaia_rx_char_uuid,
        info.gaia_tx_char_uuid,
        info.ble_gaia_max_rx_len
    );
    let _ = writeln!(
        text,
        "BLE OTA 服务:        {} (RX {}, TX {}, 握手 {}, 提交保持 >= {} ms)",
        info.ota_service_uuid,
        info.ota_rx_char_uuid,
        info.ota_tx_char_uuid,
        info.ota_auth_handshake_hex,
        info.ota_min_post_commit_hold_ms
    );
    let _ = writeln!(
        text,
        "FOT 容器规格:        {} B, ROM Product ID 0x{:08X}",
        info.fot_container_size, info.fot_rom_product_id
    );
    let _ = write!(
        text,
        "PRE_GAIN 范围:       [{:.1}, {:.1}] dB（严禁正值）",
        info.pre_gain_min_db, info.pre_gain_max_db
    );
    Ok((val, text))
}

pub fn cmd_protocol_nvram_encode(
    flags: u8,
    sleep_timeout_sec: u16,
    led_brightness: u8,
    rgb_raw: &str,
    boot_source: Option<SourceArg>,
) -> Result<(Value, String), CliError> {
    let custom_rgb = parse_rgb(rgb_raw)?;
    let cfg = V2NvramConfig {
        schema_ver: V2_NVRAM_SCHEMA_VER,
        flags,
        sleep_timeout_sec,
        led_brightness,
        custom_rgb,
        boot_default_source: boot_source.map(InputSource::from),
        reserved: [0; 4],
    };
    let encoded = cfg.encode()?;
    let hex = bytes_to_hex(&encoded);
    let data = json!({
        "hex": hex,
        "sizeBytes": encoded.len(),
        "crc8SmbusHex": format!("0x{:02X}", encoded[V2_NVRAM_CRC_OFFSET]),
        "crc8Verify": crc8_smbus(&encoded[..V2_NVRAM_CRC_OFFSET]) == encoded[V2_NVRAM_CRC_OFFSET],
        "config": cfg,
    });
    let text = format!("{hex}  (crc8=0x{:02X})", encoded[V2_NVRAM_CRC_OFFSET]);
    Ok((data, text))
}

pub fn cmd_protocol_nvram_decode(raw_hex: &str) -> Result<(Value, String), CliError> {
    let bytes = parse_hex_bytes(raw_hex)?;
    let cfg = V2NvramConfig::decode(&bytes)?;
    let data = json!({
        "hex": bytes_to_hex(&bytes),
        "sizeBytes": bytes.len(),
        "crc8SmbusHex": format!("0x{:02X}", bytes[V2_NVRAM_CRC_OFFSET]),
        "integrityOk": true,
        "config": cfg,
    });
    let text = format!(
        "v2_cfg_t 有效：schema={} flags=0x{:02X} sleep={}s bri={} rgb={:?} boot={:?} crc8=0x{:02X}",
        cfg.schema_ver,
        cfg.flags,
        cfg.sleep_timeout_sec,
        cfg.led_brightness,
        cfg.custom_rgb,
        cfg.boot_default_source,
        bytes[V2_NVRAM_CRC_OFFSET],
    );
    Ok((data, text))
}

pub fn cmd_protocol_nvram_ext_encode(
    ext_flags: u8,
    left_trim_steps: u16,
    right_trim_steps: u16,
) -> Result<(Value, String), CliError> {
    let cfg = V2NvramExtConfig {
        schema_ver: V2_NVRAM_EXT_SCHEMA_VER,
        ext_flags,
        left_trim_steps,
        right_trim_steps,
        reserved: [0; 7],
    };
    let encoded = cfg.encode()?;
    let hex = bytes_to_hex(&encoded);
    let data = json!({
        "hex": hex,
        "sizeBytes": encoded.len(),
        "crc8SmbusHex": format!("0x{:02X}", encoded[V2_NVRAM_EXT_CRC_OFFSET]),
        "crc8Verify": crc8_smbus(&encoded[..V2_NVRAM_EXT_CRC_OFFSET]) == encoded[V2_NVRAM_EXT_CRC_OFFSET],
        "config": cfg,
    });
    let text = format!("{hex}  (crc8=0x{:02X})", encoded[V2_NVRAM_EXT_CRC_OFFSET]);
    Ok((data, text))
}

pub fn cmd_protocol_nvram_ext_decode(raw_hex: &str) -> Result<(Value, String), CliError> {
    let bytes = parse_hex_bytes(raw_hex)?;
    let cfg = V2NvramExtConfig::decode(&bytes)?;
    let data = json!({
        "hex": bytes_to_hex(&bytes),
        "sizeBytes": bytes.len(),
        "crc8SmbusHex": format!("0x{:02X}", bytes[V2_NVRAM_EXT_CRC_OFFSET]),
        "integrityOk": true,
        "config": cfg,
    });
    let text = format!(
        "v2_cfg_ext 有效：schema={} ext_flags=0x{:02X} left_trim={} ({:.2} dB) right_trim={} ({:.2} dB) crc8=0x{:02X}",
        cfg.schema_ver,
        cfg.ext_flags,
        cfg.left_trim_steps,
        cfg.left_attenuation_db(),
        cfg.right_trim_steps,
        cfg.right_attenuation_db(),
        bytes[V2_NVRAM_EXT_CRC_OFFSET],
    );
    Ok((data, text))
}
