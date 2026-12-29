//! MOONDROP MM3A command-line interface (`fot inspect`, `schema export`, `protocol info`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use mm3a_core::{OtaConfig, OtaReport};
use mm3a_fot::{FotInspection, inspect_fot};
use mm3a_protocol::{DeviceCapabilities, DeviceSnapshot, ProtocolInfo};
use schemars::schema_for;
use serde::Serialize;

#[derive(Debug, Parser)]
#[command(
    name = "mm3a-cli",
    version,
    about = "MOONDROP MM3A firmware container inspector, schema exporter, and protocol CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Bluetrum .fot firmware container inspection & integrity verification
    Fot {
        #[command(subcommand)]
        action: FotCommands,
    },
    /// API-First JSON Schema export for core device and MOONDROP Hub community DTOs
    Schema {
        #[command(subcommand)]
        action: SchemaCommands,
    },
    /// Verified MM3A USB HID, BLE GAIA, and OTA protocol metadata
    Protocol {
        #[command(subcommand)]
        action: ProtocolCommands,
    },
}

#[derive(Debug, Subcommand)]
enum FotCommands {
    /// Inspect and verify every CRC, LFSR sector, and ROM Product ID in a .fot file
    Inspect {
        /// Path to a .fot firmware image
        path: PathBuf,
        /// Emit machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Subcommand)]
enum SchemaCommands {
    /// Export JSON Schemas for `DeviceSnapshot`, `DeviceCapabilities`, `FotInspection`, and community DTOs
    Export {
        /// Target output directory (created automatically if missing)
        out_dir: PathBuf,
    },
}

#[derive(Debug, Subcommand)]
enum ProtocolCommands {
    /// Print verified MM3A protocol constants and hardware ground truth
    Info {
        /// Emit machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Serialize)]
struct SchemaIndex {
    schema_count: usize,
    files: BTreeMap<String, String>,
}

fn cmd_fot_inspect(path: &Path, json: bool) -> Result<(), String> {
    let bytes =
        fs::read(path).map_err(|err| format!("failed to read `{}`: {err}", path.display()))?;
    let report = inspect_fot(&bytes)
        .map_err(|err| format!("invalid MM3A .fot `{}`: {err}", path.display()))?;

    if json {
        let serialized = serde_json::to_string_pretty(&report)
            .map_err(|err| format!("JSON serialization failed: {err}"))?;
        println!("{serialized}");
    } else {
        let ver = report
            .known_official_version
            .as_deref()
            .unwrap_or("custom/unknown");
        println!("File:           {}", path.display());
        println!(
            "Size:           {} bytes (0x{:x}, {} x 512B blocks)",
            report.size_bytes, report.size_bytes, report.block_count
        );
        println!("FOT SHA-256:    {}  ({ver})", report.fot_sha256);
        println!("ROM Product ID: 0x{:08x}", report.rom_product_id);
        println!("Boot Tag:       {}", report.boot_tag);
        println!("Integrity:      OK");
        if let Some(count) = report.xres_entry_count {
            println!("XRES Entries:   {count}");
        }
        println!("\nRegions:");
        for r in &report.regions {
            println!(
                "  [{}] {:<4}  flash=0x{:08x}  size={:>7} (0x{:05x})  agg_crc=0x{:04x}  sha256={}",
                r.index, r.name, r.flash_addr, r.size, r.size, r.agg_crc, r.sha256
            );
        }
    }
    Ok(())
}

fn cmd_schema_export(out_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(out_dir)
        .map_err(|err| format!("failed to create `{}`: {err}", out_dir.display()))?;

    let mut all_schemas: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    all_schemas.insert(
        "DeviceSnapshot".to_owned(),
        serde_json::to_value(schema_for!(DeviceSnapshot))
            .map_err(|err| format!("schema generation failed: {err}"))?,
    );
    all_schemas.insert(
        "DeviceCapabilities".to_owned(),
        serde_json::to_value(schema_for!(DeviceCapabilities))
            .map_err(|err| format!("schema generation failed: {err}"))?,
    );
    all_schemas.insert(
        "ProtocolInfo".to_owned(),
        serde_json::to_value(schema_for!(ProtocolInfo))
            .map_err(|err| format!("schema generation failed: {err}"))?,
    );
    all_schemas.insert(
        "FotInspection".to_owned(),
        serde_json::to_value(schema_for!(FotInspection))
            .map_err(|err| format!("schema generation failed: {err}"))?,
    );
    all_schemas.insert(
        "OtaConfig".to_owned(),
        serde_json::to_value(schema_for!(OtaConfig))
            .map_err(|err| format!("schema generation failed: {err}"))?,
    );
    all_schemas.insert(
        "OtaReport".to_owned(),
        serde_json::to_value(schema_for!(OtaReport))
            .map_err(|err| format!("schema generation failed: {err}"))?,
    );
    for (name, schema) in mm3a_community::export_schemas() {
        all_schemas.insert(name, schema);
    }

    let mut files = BTreeMap::new();
    for (name, schema) in &all_schemas {
        let filename = format!("{name}.schema.json");
        let path = out_dir.join(&filename);
        let content = serde_json::to_string_pretty(schema)
            .map_err(|err| format!("JSON serialization failed for {name}: {err}"))?;
        fs::write(&path, format!("{content}\n"))
            .map_err(|err| format!("failed to write `{}`: {err}", path.display()))?;
        files.insert(name.clone(), filename);
    }

    let index = SchemaIndex {
        schema_count: files.len(),
        files,
    };
    let index_json = serde_json::to_string_pretty(&index)
        .map_err(|err| format!("failed to serialize index.json: {err}"))?;
    fs::write(out_dir.join("index.json"), format!("{index_json}\n"))
        .map_err(|err| format!("failed to write index.json: {err}"))?;

    println!(
        "Exported {} JSON Schemas into {}",
        index.schema_count,
        out_dir.display()
    );
    Ok(())
}

fn cmd_protocol_info(json: bool) -> Result<(), String> {
    let info = ProtocolInfo::default();
    if json {
        let serialized = serde_json::to_string_pretty(&info)
            .map_err(|err| format!("JSON serialization failed: {err}"))?;
        println!("{serialized}");
    } else {
        println!("Model:               {}", info.model);
        println!("Product UUID:        {}", info.product_uuid);
        println!(
            "USB VID:PID:         0x{:04X}:0x{:04X}",
            info.usb_vid, info.usb_pid
        );
        println!(
            "USB HID Report:      ID=0x{:02X}, len={} B, usage_page=0x{:04X}",
            info.hid_report_id, info.hid_report_len, info.hid_usage_page
        );
        println!("USB Audio Class:     {}", info.audio_usb_class);
        println!("Bluetooth Codec:     {}", info.bluetooth_hi_res_codec);
        println!(
            "BLE GAIA Service:    {} (RX {}, TX {}, max {} B)",
            info.gaia_service_uuid,
            info.gaia_rx_char_uuid,
            info.gaia_tx_char_uuid,
            info.ble_gaia_max_rx_len
        );
        println!(
            "BLE OTA Service:     {} (RX {}, TX {}, auth {}, hold >= {} ms)",
            info.ota_service_uuid,
            info.ota_rx_char_uuid,
            info.ota_tx_char_uuid,
            info.ota_auth_handshake_hex,
            info.ota_min_post_commit_hold_ms
        );
        println!(
            "FOT Container:       {} B, ROM Product ID 0x{:08X}",
            info.fot_container_size, info.fot_rom_product_id
        );
        println!(
            "PRE_GAIN Range:      [{:.1}, {:.1}] dB (positive forbidden)",
            info.pre_gain_min_db, info.pre_gain_max_db
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Commands::Fot { action } => match action {
            FotCommands::Inspect { path, json } => cmd_fot_inspect(&path, json),
        },
        Commands::Schema { action } => match action {
            SchemaCommands::Export { out_dir } => cmd_schema_export(&out_dir),
        },
        Commands::Protocol { action } => match action {
            ProtocolCommands::Info { json } => cmd_protocol_info(json),
        },
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}
