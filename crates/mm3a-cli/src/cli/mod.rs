//! CLI 顶层解析、命令路由与统一异步调度入口。

pub mod args;
mod daemon;
mod debug;
mod device;
mod fot;
mod output;
mod peq;
mod protocol;

use std::process::ExitCode;

use clap::Parser;
use serde_json::Value;

use self::args::{
    Cli, Commands, CommunityCommands, DaemonCommands, DeviceCommands, DeviceDebugCommands,
    FotCommands, PeqCommands, ProtocolCommands, SchemaCommands,
};
use self::output::{emit_command_result, handle_parse_error};
use crate::backend::{BackendMode, MockTrackArg};
use crate::community_cmd;
use crate::error::CliError;

/// `mm3a-cli` 统一顶层异步主入口。
pub async fn run() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(parsed) => parsed,
        Err(err) => return handle_parse_error(&err),
    };

    let cmd = command_name(&cli.command);
    let result = run_command(&cli).await;
    emit_command_result(cmd, cli.json, result)
}

fn resolve_effective_backend(cli: &Cli) -> (BackendMode, MockTrackArg) {
    let effective_backend = if matches!(cli.backend, BackendMode::Auto) && cli.mock_track.is_some()
    {
        BackendMode::Mock
    } else {
        cli.backend
    };
    let resolved_mock_track = cli.mock_track.unwrap_or(MockTrackArg::V2full);
    (effective_backend, resolved_mock_track)
}

async fn run_command(cli: &Cli) -> Result<(Value, String), CliError> {
    match &cli.command {
        Commands::Fot { action } => match action {
            FotCommands::Inspect { path } => fot::cmd_fot_inspect(path),
            FotCommands::Build {
                baseline,
                bundle,
                output,
                xres_silent_pack,
            } => fot::cmd_fot_build(baseline, bundle, output, *xres_silent_pack),
            FotCommands::VerifyManifest => fot::cmd_fot_verify_manifest(),
            FotCommands::BuildSyntheticTest {
                out_path,
                xcod_fill,
            } => fot::cmd_fot_build_synthetic_test(out_path, *xcod_fill),
        },
        Commands::Schema { action } => match action {
            SchemaCommands::Export { out_dir } => protocol::cmd_schema_export(out_dir),
        },
        Commands::Protocol { action } => match action {
            ProtocolCommands::Info => protocol::cmd_protocol_info(),
            ProtocolCommands::NvramEncode {
                flags,
                sleep_timeout_sec,
                led_brightness,
                rgb,
                boot_source,
            } => protocol::cmd_protocol_nvram_encode(
                *flags,
                *sleep_timeout_sec,
                *led_brightness,
                rgb,
                *boot_source,
            ),
            ProtocolCommands::NvramDecode { hex } => protocol::cmd_protocol_nvram_decode(hex),
            ProtocolCommands::NvramExtEncode {
                ext_flags,
                left_trim_steps,
                right_trim_steps,
            } => protocol::cmd_protocol_nvram_ext_encode(
                *ext_flags,
                *left_trim_steps,
                *right_trim_steps,
            ),
            ProtocolCommands::NvramExtDecode { hex } => {
                protocol::cmd_protocol_nvram_ext_decode(hex)
            }
        },
        Commands::Device { action } => {
            let (effective_backend, resolved_mock_track) = resolve_effective_backend(cli);
            device::run_device_command(
                effective_backend,
                cli.daemon_endpoint.clone(),
                resolved_mock_track,
                action,
            )
            .await
        }
        Commands::Peq { action } => {
            let (effective_backend, resolved_mock_track) = resolve_effective_backend(cli);
            peq::run_peq_command(
                effective_backend,
                cli.daemon_endpoint.clone(),
                resolved_mock_track,
                action,
            )
            .await
        }
        Commands::Community { action } => match action {
            CommunityCommands::Status { region } => community_cmd::cmd_status(*region),
            CommunityCommands::Login {
                region,
                account,
                password_env,
            } => community_cmd::cmd_login(*region, account, password_env.as_deref()).await,
            CommunityCommands::Logout { region } => community_cmd::cmd_logout(*region).await,
            CommunityCommands::List {
                region,
                query,
                page,
                page_size,
            } => community_cmd::cmd_list(*region, query.clone(), *page, *page_size).await,
            CommunityCommands::Like { id, region } => community_cmd::cmd_like(*region, id).await,
        },
        Commands::Daemon { action } => {
            daemon::run_daemon_command(cli.daemon_endpoint.clone(), action).await
        }
    }
}

const fn command_name(cmd: &Commands) -> &'static str {
    match cmd {
        Commands::Fot { action } => match action {
            FotCommands::Inspect { .. } => "fot.inspect",
            FotCommands::Build { .. } => "fot.build",
            FotCommands::VerifyManifest => "fot.verify-manifest",
            FotCommands::BuildSyntheticTest { .. } => "fot.build-synthetic-test",
        },
        Commands::Schema { action } => match action {
            SchemaCommands::Export { .. } => "schema.export",
        },
        Commands::Protocol { action } => match action {
            ProtocolCommands::Info => "protocol.info",
            ProtocolCommands::NvramEncode { .. } => "protocol.nvram-encode",
            ProtocolCommands::NvramDecode { .. } => "protocol.nvram-decode",
            ProtocolCommands::NvramExtEncode { .. } => "protocol.nvram-ext-encode",
            ProtocolCommands::NvramExtDecode { .. } => "protocol.nvram-ext-decode",
        },
        Commands::Device { action } => device_command_name(action),
        Commands::Peq { action } => match action {
            PeqCommands::Get => "peq.get",
            PeqCommands::Preset { .. } => "peq.preset",
            PeqCommands::PreGain { .. } => "peq.pre-gain",
            PeqCommands::Apply { .. } => "peq.apply",
            PeqCommands::Autoeq { .. } => "peq.autoeq",
            PeqCommands::ImportApo { .. } => "peq.import-apo",
            PeqCommands::ExportApo { .. } => "peq.export-apo",
        },
        Commands::Community { action } => match action {
            CommunityCommands::Status { .. } => "community.status",
            CommunityCommands::Login { .. } => "community.login",
            CommunityCommands::Logout { .. } => "community.logout",
            CommunityCommands::List { .. } => "community.list",
            CommunityCommands::Like { .. } => "community.like",
        },
        Commands::Daemon { action } => match action {
            DaemonCommands::Ping => "daemon.ping",
            DaemonCommands::Health => "daemon.health",
            DaemonCommands::Status => "daemon.status",
        },
    }
}

const fn device_command_name(action: &DeviceCommands) -> &'static str {
    match action {
        DeviceCommands::Probe => "device.probe",
        DeviceCommands::Status => "device.status",
        DeviceCommands::Snapshot => "device.snapshot",
        DeviceCommands::Vu => "device.vu",
        DeviceCommands::Input { .. } => "device.input",
        DeviceCommands::SetSource { .. } => "device.set-source",
        DeviceCommands::Volume { .. } => "device.volume",
        DeviceCommands::Mute { .. } => "device.mute",
        DeviceCommands::SetVolume { .. } => "device.set-volume",
        DeviceCommands::LrReverse { .. } => "device.lr-reverse",
        DeviceCommands::SetLr { .. } => "device.set-lr",
        DeviceCommands::LrBalance { .. } => "device.lr-balance",
        DeviceCommands::MonoDownmix { .. } => "device.mono-downmix",
        DeviceCommands::SetPreGain { .. } => "device.set-pre-gain",
        DeviceCommands::Sleep { .. } => "device.sleep",
        DeviceCommands::SetAutoSleep { .. } => "device.set-auto-sleep",
        DeviceCommands::Led { .. } => "device.led",
        DeviceCommands::BootConfig { .. } => "device.boot-config",
        DeviceCommands::Ldac { .. } => "device.ldac",
        DeviceCommands::BtGameMode { .. } => "device.bt-game-mode",
        DeviceCommands::BtPair => "device.bt-pair",
        DeviceCommands::BtClearPdl => "device.bt-clear-pdl",
        DeviceCommands::MultipointLabs { .. } => "device.multipoint-labs",
        DeviceCommands::PowerOff => "device.power-off",
        DeviceCommands::ClearBtPair { .. } => "device.clear-bt-pair",
        DeviceCommands::Debug { action } => match action {
            DeviceDebugCommands::Status => "device.debug.status",
            DeviceDebugCommands::Arm { .. } => "device.debug.arm",
            DeviceDebugCommands::RingLog => "device.debug.ring-log",
            DeviceDebugCommands::RamPeek { .. } => "device.debug.ram-peek",
            DeviceDebugCommands::RamSnapshot { .. } => "device.debug.ram-snapshot",
            DeviceDebugCommands::AcmRead { .. } => "device.debug.acm-read",
            DeviceDebugCommands::AcmWrite { .. } => "device.debug.acm-write",
        },
    }
}
