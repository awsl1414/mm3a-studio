//! 跨进程 `mm3a-cli ↔ mm3a-daemon` 集成测试与 `api/cli-json/` 11 个稳定错误码/退出码穷举对齐测试。

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use mm3a_fot::layout::{
    CODE_SIZE, XRES_BASE_ADDR, XRES_DIR_HEADER_SIZE, XRES_ENTRY_ADDR_OFFSET,
    XRES_ENTRY_COUNT_OFFSET, XRES_ENTRY_NAME_LEN, XRES_ENTRY_SIZE, XRES_ENTRY_SIZE_OFFSET,
    XRES_HIFI4_PROTECTED_ENTRIES, XRES_MAGIC, XRES_SILENT_TARGET_FLASH_ADDR,
    XRES_SILENT_TARGET_NAME, XRES_SILENT_TARGET_SIZE, XRES_SIZE,
};
use mm3a_fot::patcher::{PatchBundleSpec, PatchChunk};
use mm3a_fot::{baseline_manifest, build_synthetic_fot, sha256_hex};
use mm3a_protocol::dsp::cascade_magnitude_db;
use mm3a_protocol::{FilterType, PeqBand};
use serde_json::Value;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn cli_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mm3a-cli"))
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("mm3a-cli 必须位于 crates/mm3a-cli")
        .to_path_buf()
}

fn temp_path(name: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("mm3a-cli-xp-{}-{seq}-{name}", std::process::id()))
}

fn load_error_schema_map() -> BTreeMap<String, i32> {
    let path = repo_root().join("api/cli-json/error-codes.schema.json");
    let raw = fs::read_to_string(&path).expect("读取 error-codes.schema.json 失败");
    let val: Value = serde_json::from_str(&raw).expect("解析 error-codes.schema.json 失败");
    let err_def = &val["$defs"]["ErrorCode"];
    let enum_codes: BTreeSet<String> = err_def["enum"]
        .as_array()
        .expect("ErrorCode.enum 必须是数组")
        .iter()
        .map(|v| v.as_str().expect("错误码必须是字符串").to_owned())
        .collect();
    let exit_obj = err_def["x-exit-codes"]
        .as_object()
        .expect("x-exit-codes 必须是对象");

    assert_eq!(
        enum_codes.len(),
        11,
        "api/cli-json/error-codes.schema.json 必须包含全部 11 个稳定错误码"
    );
    assert_eq!(exit_obj.len(), enum_codes.len());

    let mut map = BTreeMap::new();
    for code in enum_codes {
        let exit = i32::try_from(
            exit_obj
                .get(&code)
                .and_then(Value::as_i64)
                .expect("每个错误码必须定义退出码"),
        )
        .expect("退出码必须适配 i32");
        map.insert(code, exit);
    }
    map
}

fn parse_envelope(output: &Output, expected_exit: Option<i32>) -> Value {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let env: Value = serde_json::from_str(&stdout).unwrap_or_else(|err| {
        panic!("stdout 不是合法 JSON：{err}\nstdout:\n{stdout}\nstderr:\n{stderr}")
    });
    assert_eq!(env["schemaVersion"], "1.0.0", "schemaVersion 必须为 1.0.0");
    let ok = env["ok"].as_bool().expect("ok 必须是布尔值");
    if let Some(code) = expected_exit {
        assert_eq!(
            output.status.code(),
            Some(code),
            "退出码不匹配：stdout={stdout}\nstderr={stderr}"
        );
    }
    if ok {
        assert_eq!(output.status.code(), Some(0));
        assert!(env["data"].is_object());
        assert!(env.get("error").is_none());
    } else {
        assert!(env["error"].is_object());
        assert!(env.get("data").is_none());
        let schema_map = load_error_schema_map();
        let err_code = env["error"]["code"]
            .as_str()
            .expect("error.code 必须是字符串");
        let schema_exit = schema_map
            .get(err_code)
            .copied()
            .unwrap_or_else(|| panic!("未知错误码：{err_code}"));
        assert_eq!(output.status.code(), Some(schema_exit));
    }
    env
}

#[test]
fn error_code_schema_defines_exact_11_codes_and_exit_codes() {
    let schema_map = load_error_schema_map();
    let expected: BTreeMap<String, i32> = [
        ("INVALID_ARGS", 2),
        ("DEVICE_NOT_FOUND", 3),
        ("IDENTITY_REJECTED", 4),
        ("FLASH_PROTECTION_BLOCKED", 5),
        ("UNSUPPORTED_CAPABILITY", 6),
        ("PROTOCOL_ERROR", 7),
        ("FOT_VALIDATION_FAILED", 8),
        ("OTA_PREFLIGHT_FAILED", 9),
        ("TRANSPORT_IO", 10),
        ("DAEMON_UNAVAILABLE", 11),
        ("INTERNAL_ERROR", 1),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    assert_eq!(schema_map, expected);

    // 通过 CLI 源码静态确认全部 11 个退出码常量与 error-codes.schema.json 严格一致。
    let err_src = fs::read_to_string(repo_root().join("crates/mm3a-cli/src/error.rs"))
        .expect("读取 error.rs 失败");
    for (code, exit) in &schema_map {
        let const_needle = format!("pub const EXIT_CODE_{code}: u8 = {exit};");
        assert!(
            err_src.contains(&const_needle),
            "error.rs 缺少与 schema 一致的常量定义：{const_needle}"
        );
        let str_needle = format!("\"{code}\"");
        assert!(
            err_src.contains(&str_needle),
            "error.rs 缺少错误码映射字符串：{str_needle}"
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn peq_autoeq_import_export_apo_and_fot_build_work_end_to_end() {
    // 1. 生成含 80 Hz 驻波峰的实测频响文本并验证 AutoEQ 求解。
    let room_bands = [
        PeqBand {
            index: 0,
            freq_hz: 80,
            q: 2.5,
            gain_db: 7.0,
            filter_type: FilterType::Peaking,
        },
        PeqBand {
            index: 1,
            freq_hz: 250,
            q: 1.8,
            gain_db: -5.0,
            filter_type: FilterType::Peaking,
        },
    ];
    let mut fr_text = String::from("# synthetic FR measurement\nFreq\tSPL\n");
    for i in 0..48_u32 {
        let frac = f64::from(i) / 47.0;
        let freq = (20.0_f64.ln() + frac * (20_000.0_f64.ln() - 20.0_f64.ln())).exp();
        let spl = 75.0 + cascade_magnitude_db(&room_bands, freq, 48_000.0);
        let _ = writeln!(fr_text, "{freq:.2}\t{spl:.3}");
    }
    let fr_path = temp_path("room-fr.txt");
    fs::write(&fr_path, fr_text).unwrap();

    let autoeq_out = cli_bin()
        .args([
            "peq",
            "autoeq",
            "--input",
            fr_path.to_str().unwrap(),
            "--target",
            "monitor",
            "--max-boost-db",
            "4.0",
            "--json",
        ])
        .output()
        .unwrap();
    let _ = fs::remove_file(&fr_path);
    let autoeq_env = parse_envelope(&autoeq_out, Some(0));
    assert_eq!(autoeq_env["command"], "peq.autoeq");
    assert!(autoeq_env["data"]["recommendedPreGainDb"].as_f64().unwrap() <= 0.0);
    assert!(
        autoeq_env["data"]["rmsErrorAfterDb"].as_f64().unwrap()
            < autoeq_env["data"]["rmsErrorBeforeDb"].as_f64().unwrap()
    );

    // 2. APO 导入正值 Preamp 必须钳位 <= 0.0 dB（勘误 E-07）。
    let apo_in = temp_path("positive-preamp.apo");
    fs::write(
        &apo_in,
        "Preamp: +3.5 dB\nFilter 1: ON PK Fc 100 Hz Gain 4.0 dB Q 1.2\nFilter 2: ON PK Fc 3000 Hz Gain -2.0 dB Q 1.5\n",
    )
    .unwrap();
    let apo_out = cli_bin()
        .args([
            "peq",
            "import-apo",
            "--input",
            apo_in.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    let _ = fs::remove_file(&apo_in);
    let apo_env = parse_envelope(&apo_out, Some(0));
    assert_eq!(apo_env["command"], "peq.import-apo");
    assert_eq!(apo_env["data"]["preampClamped"], true);
    assert!(apo_env["data"]["safePreGainDb"].as_f64().unwrap() <= 0.0);

    // 3. peq pre-gain 正值必须拒绝（INVALID_ARGS = 2）。
    let bad_pg_out = cli_bin()
        .args(["peq", "pre-gain", "2.0", "--json"])
        .output()
        .unwrap();
    let bad_pg_env = parse_envelope(&bad_pg_out, Some(2));
    assert_eq!(bad_pg_env["error"]["code"], "INVALID_ARGS");
    assert_eq!(bad_pg_env["error"]["details"]["errataRef"], "E-07");

    // 4. peq export-apo 写出文件。
    let apo_export = temp_path("export.apo");
    let exp_out = cli_bin()
        .args([
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "peq",
            "export-apo",
            "--output",
            apo_export.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    let exp_env = parse_envelope(&exp_out, Some(0));
    assert_eq!(exp_env["command"], "peq.export-apo");
    let exported_text = fs::read_to_string(&apo_export).unwrap();
    let _ = fs::remove_file(&apo_export);
    assert!(exported_text.contains("Preamp:"));

    // 5. fot build + 可选 --xres-silent-pack 完整离线补丁构建与回读核验。
    let (baseline_fot, bundle) = build_synthetic_patch_inputs();
    let baseline_path = temp_path("baseline-125.fot");
    let bundle_path = temp_path("bundle.json");
    let output_path = temp_path("patched-v2.fot");
    fs::write(&baseline_path, &baseline_fot).unwrap();
    fs::write(&bundle_path, serde_json::to_string_pretty(&bundle).unwrap()).unwrap();

    let build_out = cli_bin()
        .args([
            "fot",
            "build",
            "--baseline",
            baseline_path.to_str().unwrap(),
            "--bundle",
            bundle_path.to_str().unwrap(),
            "--output",
            output_path.to_str().unwrap(),
            "--xres-silent-pack",
            "--json",
        ])
        .output()
        .unwrap();
    let build_env = parse_envelope(&build_out, Some(0));
    assert_eq!(build_env["command"], "fot.build");
    assert_eq!(build_env["data"]["integrityOk"], true);
    assert_eq!(build_env["data"]["xresSilentPackApplied"], true);
    assert_eq!(build_env["data"]["modifiedXcodBytes"], 13);
    assert_eq!(build_env["data"]["xresEntryCount"], 163);
    assert!(output_path.is_file());

    let ins_out = cli_bin()
        .args(["fot", "inspect", output_path.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let ins_env = parse_envelope(&ins_out, Some(0));
    assert_eq!(ins_env["data"]["integrity_ok"], true);

    let _ = fs::remove_file(&baseline_path);
    let _ = fs::remove_file(&bundle_path);
    let _ = fs::remove_file(&output_path);

    // 6. 伪造 1.2.2 Qualcomm 镜像返回 FOT_VALIDATION_FAILED (8)。
    let fake_path = temp_path("fake-122.bin");
    let mut fake = vec![0_u8; 1_701_412];
    fake[..8].copy_from_slice(b"APPUHDR5");
    fs::write(&fake_path, fake).unwrap();
    let fake_out = cli_bin()
        .args(["fot", "inspect", fake_path.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let _ = fs::remove_file(&fake_path);
    let fake_env = parse_envelope(&fake_out, Some(8));
    assert_eq!(fake_env["error"]["code"], "FOT_VALIDATION_FAILED");
}

#[test]
fn community_subcommands_handle_isolated_dir_and_never_echo_credentials() {
    let cfg_dir = temp_path("community-cfg");
    let _ = fs::create_dir_all(&cfg_dir);

    let st_out = cli_bin()
        .env("MM3A_CONFIG_DIR", &cfg_dir)
        .args(["community", "status", "--region", "cn", "--json"])
        .output()
        .unwrap();
    let st_env = parse_envelope(&st_out, Some(0));
    assert_eq!(st_env["command"], "community.status");
    assert_eq!(st_env["data"]["loggedIn"], false);

    // 缺少密码环境变量时返回 INVALID_ARGS (2)，绝不回显敏感信息。
    let login_out = cli_bin()
        .env("MM3A_CONFIG_DIR", &cfg_dir)
        .args([
            "community",
            "login",
            "--region",
            "cn",
            "--account",
            "tester@example.com",
            "--password-env",
            "MM3A_TEST_MISSING_PWD_VAR",
            "--json",
        ])
        .output()
        .unwrap();
    let login_env = parse_envelope(&login_out, Some(2));
    assert_eq!(login_env["error"]["code"], "INVALID_ARGS");

    let lo_out = cli_bin()
        .env("MM3A_CONFIG_DIR", &cfg_dir)
        .args(["community", "logout", "--region", "cn", "--json"])
        .output()
        .unwrap();
    let lo_env = parse_envelope(&lo_out, Some(0));
    assert_eq!(lo_env["command"], "community.logout");
    assert_eq!(lo_env["data"]["loggedOut"], true);
    assert_eq!(lo_env["data"]["hadSession"], false);

    let _ = fs::remove_dir_all(&cfg_dir);
}

#[test]
fn daemon_unreachable_returns_stable_exit_code_11() {
    let missing = temp_path("definitely-missing.sock");
    for sub in ["ping", "health", "status"] {
        let out = cli_bin()
            .args([
                "daemon",
                sub,
                "--daemon-endpoint",
                missing.to_str().unwrap(),
                "--json",
            ])
            .output()
            .unwrap();
        let env = parse_envelope(&out, Some(11));
        assert_eq!(env["error"]["code"], "DAEMON_UNAVAILABLE");
        assert_eq!(env["command"], format!("daemon.{sub}"));
    }
}

#[test]
fn clear_bt_pair_requires_explicit_confirmation_and_no_wired_ota_exists() {
    let unconfirmed = cli_bin()
        .args([
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "device",
            "clear-bt-pair",
            "--json",
        ])
        .output()
        .unwrap();
    let env = parse_envelope(&unconfirmed, Some(2));
    assert_eq!(env["error"]["code"], "INVALID_ARGS");
    assert_eq!(env["error"]["details"]["errataRef"], "E-11");

    // 确认 help 输出中不存在任何有线刷机（0x3A / 0xF0）子命令。
    let fot_help = cli_bin().args(["fot", "--help"]).output().unwrap();
    let help_text = String::from_utf8_lossy(&fot_help.stdout).to_ascii_lowercase();
    assert!(!help_text.contains("0x3a"));
    assert!(!help_text.contains("0xf0"));
    assert!(!help_text.contains("wired-ota"));
    assert!(!help_text.contains("usb-ota"));
}

#[cfg(unix)]
mod unix_cross_process {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use mm3a_core::{ControllerTiming, Mm3aController};
    use mm3a_daemon::{DaemonConfig, DaemonRuntime, DaemonServer};
    use mm3a_protocol::FirmwareTrack;
    use mm3a_transport::InMemoryMockTransport;
    use tokio::sync::watch;

    use super::*;

    struct RunningDaemon {
        endpoint: PathBuf,
        shutdown_tx: watch::Sender<bool>,
        join: Option<thread::JoinHandle<()>>,
    }

    impl Drop for RunningDaemon {
        fn drop(&mut self) {
            let _ = self.shutdown_tx.send(true);
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
            let _ = fs::remove_file(&self.endpoint);
        }
    }

    fn spawn_daemon_thread(track: FirmwareTrack, tag: &str) -> RunningDaemon {
        let endpoint = temp_path(tag);
        let _ = fs::remove_file(&endpoint);
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let ep_clone = endpoint.clone();

        let join = thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("创建守护进程测试运行时失败");
            rt.block_on(async move {
                let mock = Arc::new(InMemoryMockTransport::new(track));
                let ctrl = Arc::new(Mm3aController::with_timing(
                    Some(mock.clone()),
                    Some(mock),
                    ControllerTiming::fast_for_tests(),
                ));
                ctrl.probe_capabilities().await.expect("模拟设备探测失败");
                let runtime = Arc::new(DaemonRuntime::with_controller(
                    DaemonConfig {
                        endpoint: ep_clone,
                        max_clients: 8,
                    },
                    ctrl,
                ));
                let server = DaemonServer::new(runtime);
                let _ = server.serve_until(shutdown_rx).await;
            });
        });

        for _ in 0..150 {
            if endpoint.exists() && std::os::unix::net::UnixStream::connect(&endpoint).is_ok() {
                let mode = fs::metadata(&endpoint).unwrap().permissions().mode() & 0o777;
                assert_eq!(mode, 0o600, "UDS socket 权限必须为 0600");
                return RunningDaemon {
                    endpoint,
                    shutdown_tx,
                    join: Some(join),
                };
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("守护进程 socket 未在预期时间内就绪：{}", endpoint.display());
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn cli_communicates_with_real_v2full_daemon_over_uds() {
        let daemon = spawn_daemon_thread(FirmwareTrack::V2Full, "xp-v2full.sock");
        let ep = daemon.endpoint.to_str().unwrap();

        let ping_out = cli_bin()
            .args(["daemon", "ping", "--daemon-endpoint", ep, "--json"])
            .output()
            .unwrap();
        let ping_env = parse_envelope(&ping_out, Some(0));
        assert_eq!(ping_env["command"], "daemon.ping");
        assert_eq!(ping_env["data"]["pong"], true);

        let health_out = cli_bin()
            .args(["daemon", "health", "--daemon-endpoint", ep, "--json"])
            .output()
            .unwrap();
        let health_env = parse_envelope(&health_out, Some(0));
        assert_eq!(health_env["data"]["ready"], true);

        let status_out = cli_bin()
            .args(["daemon", "status", "--daemon-endpoint", ep, "--json"])
            .output()
            .unwrap();
        let status_env = parse_envelope(&status_out, Some(0));
        assert_eq!(status_env["data"]["activeTrack"], "V2Full");

        // --backend auto 探测运行中守护进程并经真实 UDS 读取快照。
        let auto_snap = cli_bin()
            .args([
                "--backend",
                "auto",
                "--daemon-endpoint",
                ep,
                "device",
                "snapshot",
                "--json",
            ])
            .output()
            .unwrap();
        let auto_env = parse_envelope(&auto_snap, Some(0));
        assert_eq!(auto_env["command"], "device.snapshot");
        assert_eq!(auto_env["data"]["track"], "V2Full");

        // 核心与 v2.1 控制指令经真实 UDS 往返成功。
        for (args, expected_cmd) in [
            (vec!["device", "status"], "device.status"),
            (vec!["device", "vu"], "device.vu"),
            (vec!["device", "input", "usb"], "device.input"),
            // 需 HID 的 pre-gain、sleep 超时与 clear-bt-pair 均须在切离 USB（释放 HID）前完成；随后切 bluetooth 测纯 BLE 路径。
            (vec!["peq", "pre-gain", "-3.0"], "peq.pre-gain"),
            (
                vec![
                    "device",
                    "sleep",
                    "--enabled",
                    "true",
                    "--timeout-sec",
                    "600",
                ],
                "device.sleep",
            ),
            (vec!["device", "volume", "12"], "device.volume"),
            (vec!["device", "mute", "on"], "device.mute"),
            (vec!["device", "lr-reverse", "on"], "device.lr-reverse"),
            (
                vec![
                    "device",
                    "lr-balance",
                    "--left-db",
                    "-1.5",
                    "--right-db",
                    "0.0",
                ],
                "device.lr-balance",
            ),
            (vec!["device", "mono-downmix", "on"], "device.mono-downmix"),
            (
                vec![
                    "device",
                    "led",
                    "--custom-rgb",
                    "true",
                    "--brightness",
                    "128",
                    "--rgb",
                    "12,34,56",
                    "--persist",
                ],
                "device.led",
            ),
            (
                vec![
                    "device",
                    "boot-config",
                    "--default-input",
                    "optical",
                    "--prompt-tone-muted",
                    "true",
                ],
                "device.boot-config",
            ),
            (vec!["device", "bt-game-mode", "on"], "device.bt-game-mode"),
            (vec!["device", "bt-pair"], "device.bt-pair"),
            (vec!["device", "bt-clear-pdl"], "device.bt-clear-pdl"),
            (vec!["peq", "preset", "music"], "peq.preset"),
            (vec!["peq", "get"], "peq.get"),
            (vec!["peq", "export-apo"], "peq.export-apo"),
        ] {
            let mut full_args = vec!["--backend", "daemon", "--daemon-endpoint", ep];
            full_args.extend(args);
            full_args.push("--json");
            let out = cli_bin().args(&full_args).output().unwrap();
            let env = parse_envelope(&out, Some(0));
            assert_eq!(env["command"], expected_cmd);
            if expected_cmd == "peq.get" {
                assert_eq!(env["data"]["bandCount"], 18);
                assert_eq!(env["data"]["bands"].as_array().unwrap().len(), 18);
            } else if expected_cmd == "peq.export-apo" {
                assert_eq!(env["data"]["bandSource"], "hardware");
                assert_eq!(env["data"]["bandCount"], 18);
            }
        }

        // HID 0x05：未确认必拒 (INVALID_ARGS=2)，显式确认放行（须在切离 USB 前经 HID 发送）。
        let unconfirmed = cli_bin()
            .args([
                "--backend",
                "daemon",
                "--daemon-endpoint",
                ep,
                "device",
                "clear-bt-pair",
                "--json",
            ])
            .output()
            .unwrap();
        let unconf_env = parse_envelope(&unconfirmed, Some(2));
        assert_eq!(unconf_env["error"]["code"], "INVALID_ARGS");

        let confirmed = cli_bin()
            .args([
                "--backend",
                "daemon",
                "--daemon-endpoint",
                ep,
                "device",
                "clear-bt-pair",
                "--confirm-clear-and-power-off",
                "--json",
            ])
            .output()
            .unwrap();
        let conf_env = parse_envelope(&confirmed, Some(0));
        assert_eq!(conf_env["data"]["cleared"], true);
        assert_eq!(conf_env["data"]["poweredOff"], true);

        // 切离 USB 至 bluetooth 会主动释放失活的 HID 句柄；后续纯 BLE 指令仍须正常往返成功。
        let to_bt = cli_bin()
            .args([
                "--backend",
                "daemon",
                "--daemon-endpoint",
                ep,
                "device",
                "input",
                "bluetooth",
                "--json",
            ])
            .output()
            .unwrap();
        let bt_env = parse_envelope(&to_bt, Some(0));
        assert_eq!(bt_env["command"], "device.input");

        // 一拖二 Labs + LDAC 互斥：默认自动关 LDAC 成功；--keep-ldac 被拒。
        let ldac_on = cli_bin()
            .args([
                "--backend",
                "daemon",
                "--daemon-endpoint",
                ep,
                "device",
                "ldac",
                "on",
                "--json",
            ])
            .output()
            .unwrap();
        let _ = parse_envelope(&ldac_on, Some(0));

        let conflict = cli_bin()
            .args([
                "--backend",
                "daemon",
                "--daemon-endpoint",
                ep,
                "device",
                "multipoint-labs",
                "on",
                "--acknowledge-labs-risk",
                "--keep-ldac",
                "--json",
            ])
            .output()
            .unwrap();
        let conflict_env = parse_envelope(&conflict, Some(6));
        assert_eq!(conflict_env["error"]["code"], "UNSUPPORTED_CAPABILITY");

        let labs_ok = cli_bin()
            .args([
                "--backend",
                "daemon",
                "--daemon-endpoint",
                ep,
                "device",
                "multipoint-labs",
                "on",
                "--acknowledge-labs-risk",
                "--json",
            ])
            .output()
            .unwrap();
        let labs_env = parse_envelope(&labs_ok, Some(0));
        assert_eq!(labs_env["data"]["enabled"], true);
    }

    #[test]
    fn cli_enforces_flash_protection_against_real_stock125_daemon() {
        let daemon = spawn_daemon_thread(FirmwareTrack::Stock125, "xp-stock125.sock");
        let ep = daemon.endpoint.to_str().unwrap();

        let vol_out = cli_bin()
            .args([
                "--backend",
                "daemon",
                "--daemon-endpoint",
                ep,
                "device",
                "volume",
                "10",
                "--json",
            ])
            .output()
            .unwrap();
        let vol_env = parse_envelope(&vol_out, Some(5));
        assert_eq!(vol_env["error"]["code"], "FLASH_PROTECTION_BLOCKED");

        let mute_out = cli_bin()
            .args([
                "--backend",
                "daemon",
                "--daemon-endpoint",
                ep,
                "device",
                "mute",
                "on",
                "--json",
            ])
            .output()
            .unwrap();
        let mute_env = parse_envelope(&mute_out, Some(5));
        assert_eq!(mute_env["error"]["code"], "FLASH_PROTECTION_BLOCKED");

        let pg_out = cli_bin()
            .args([
                "--backend",
                "daemon",
                "--daemon-endpoint",
                ep,
                "device",
                "set-pre-gain",
                "--db",
                "-6.0",
                "--purpose",
                "volume",
                "--json",
            ])
            .output()
            .unwrap();
        let pg_env = parse_envelope(&pg_out, Some(5));
        assert_eq!(pg_env["error"]["code"], "FLASH_PROTECTION_BLOCKED");
    }
}

#[allow(clippy::too_many_lines)]
fn build_synthetic_patch_inputs() -> (Vec<u8>, PatchBundleSpec) {
    let chunks = vec![
        PatchChunk {
            id: "uac1_fu2_ac_len".to_owned(),
            xcod_offset: 0x0000_C58A,
            expect_bytes: vec![0x93, 0x07, 0x30, 0x03],
            patch_bytes: vec![0x93, 0x07, 0xD0, 0x03],
        },
        PatchChunk {
            id: "uac1_fu2_lui_src".to_owned(),
            xcod_offset: 0x0000_C59E,
            expect_bytes: vec![0xB7, 0xC5, 0x00, 0x10],
            patch_bytes: vec![0xB7, 0xF5, 0x00, 0x10],
        },
        PatchChunk {
            id: "uac1_fu2_chain_len".to_owned(),
            xcod_offset: 0x0000_C5A2,
            expect_bytes: vec![0x55, 0x46],
            patch_bytes: vec![0x7D, 0x46],
        },
        PatchChunk {
            id: "uac1_fu2_src_addr".to_owned(),
            xcod_offset: 0x0000_C5A4,
            expect_bytes: vec![0x93, 0x85, 0x85, 0x79],
            patch_bytes: vec![0x93, 0x85, 0xC5, 0xC9],
        },
        PatchChunk {
            id: "uac1_fu2_as_dst".to_owned(),
            xcod_offset: 0x0000_C5BA,
            expect_bytes: vec![0x13, 0x05, 0x54, 0x01],
            patch_bytes: vec![0x13, 0x05, 0xF4, 0x01],
        },
        PatchChunk {
            id: "uac1_fu2_as_alt0_ifnum".to_owned(),
            xcod_offset: 0x0000_C5C4,
            expect_bytes: vec![0xA3, 0x0B, 0x24, 0x01],
            patch_bytes: vec![0xA3, 0x00, 0x24, 0x03],
        },
        PatchChunk {
            id: "uac1_fu2_as_alt1_ifnum".to_owned(),
            xcod_offset: 0x0000_C5C8,
            expect_bytes: vec![0x23, 0x00, 0x24, 0x03],
            patch_bytes: vec![0x23, 0x05, 0x24, 0x03],
        },
        PatchChunk {
            id: "uac1_fu2_as_alt2_ifnum".to_owned(),
            xcod_offset: 0x0000_C5CC,
            expect_bytes: vec![0x23, 0x0A, 0x24, 0x05],
            patch_bytes: vec![0x23, 0x0F, 0x24, 0x05],
        },
        PatchChunk {
            id: "uac1_fu2_cursor_advance".to_owned(),
            xcod_offset: 0x0000_C5D4,
            expect_bytes: vec![0x13, 0x04, 0x64, 0x08],
            patch_bytes: vec![0x13, 0x04, 0x04, 0x09],
        },
        PatchChunk {
            id: "uac1_fu2_ac_wtotal".to_owned(),
            xcod_offset: 0x0000_C62A,
            expect_bytes: vec![0xD5, 0x47],
            patch_bytes: vec![0xFD, 0x47],
        },
    ];

    let mut xcod = vec![0x55_u8; CODE_SIZE];
    let manifest = baseline_manifest().unwrap();
    for cave in &manifest.code_caves {
        let (s, e) = cave.xcod_range().unwrap();
        xcod[s..=e].fill(0);
    }
    for chunk in &chunks {
        let off = chunk.xcod_offset as usize;
        xcod[off..off + chunk.expect_bytes.len()].copy_from_slice(&chunk.expect_bytes);
    }

    let mut xres = vec![0_u8; XRES_SIZE];
    xres[..XRES_MAGIC.len()].copy_from_slice(&XRES_MAGIC);
    xres[XRES_ENTRY_COUNT_OFFSET..XRES_ENTRY_COUNT_OFFSET + 4]
        .copy_from_slice(&163_u32.to_le_bytes());

    let silent_off = (XRES_SILENT_TARGET_FLASH_ADDR - XRES_BASE_ADDR) as usize;
    xres[silent_off..silent_off + XRES_SILENT_TARGET_SIZE as usize].fill(0xFE);
    let iram_offset = 0x1_BF60_u32;
    let iram_len = 1_568_u32;
    xres[iram_offset as usize..(iram_offset + iram_len) as usize].fill(0x33);
    let sram_offset = 0x1_C580_u32;
    let sram_len = 108_320_u32;
    xres[sram_offset as usize..(sram_offset + sram_len) as usize].fill(0x77);

    let mut cursor = 0x0_4000_u32;
    for idx in 0..163_usize {
        let (name, flash_addr, size): (String, u32, u32) = match idx {
            6 => (
                XRES_SILENT_TARGET_NAME.to_owned(),
                XRES_SILENT_TARGET_FLASH_ADDR,
                XRES_SILENT_TARGET_SIZE,
            ),
            15 => ("en_connected.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            17 => ("en_disconnect.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            24 => ("en_max_vol.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            25 => (
                "en_mode_change.mp3".to_owned(),
                XRES_BASE_ADDR + cursor,
                256,
            ),
            37 => ("en_pairing.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            39 => ("en_poweroff.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            40 => ("en_poweron.mp3".to_owned(), XRES_BASE_ADDR + cursor, 256),
            161 => (
                XRES_HIFI4_PROTECTED_ENTRIES[0].to_owned(),
                XRES_BASE_ADDR + iram_offset,
                iram_len,
            ),
            162 => (
                XRES_HIFI4_PROTECTED_ENTRIES[1].to_owned(),
                XRES_BASE_ADDR + sram_offset,
                sram_len,
            ),
            _ => (format!("res_{idx:03}.bin"), XRES_BASE_ADDR + 0x0_2000, 32),
        };
        if matches!(idx, 15 | 17 | 24 | 25 | 37 | 39 | 40) {
            cursor += 256;
        }
        let rec_start = XRES_DIR_HEADER_SIZE + idx * XRES_ENTRY_SIZE;
        let name_bytes = name.as_bytes();
        let copy_len = name_bytes.len().min(XRES_ENTRY_NAME_LEN);
        xres[rec_start..rec_start + copy_len].copy_from_slice(&name_bytes[..copy_len]);
        xres[rec_start + XRES_ENTRY_ADDR_OFFSET..rec_start + XRES_ENTRY_ADDR_OFFSET + 4]
            .copy_from_slice(&flash_addr.to_le_bytes());
        xres[rec_start + XRES_ENTRY_SIZE_OFFSET..rec_start + XRES_ENTRY_SIZE_OFFSET + 4]
            .copy_from_slice(&size.to_le_bytes());
    }

    let stock = build_synthetic_fot(&xcod, &xres);
    let baseline_sha256 = sha256_hex(&stock);
    let bundle = PatchBundleSpec {
        profile_id: "v2-lite".to_owned(),
        v2_profile_id: 1,
        build_revision: 0,
        release_tag: String::new(),
        released_at: String::new(),
        baseline_sha256,
        required_caves: vec!["C3".to_owned()],
        patches: chunks,
        enable_xres_silent_pack: false,
    };
    (stock, bundle)
}

#[test]
fn peq_autoeq_apply_pads_short_solution_for_flat_curve_and_sleep_dispatches_timeout() {
    // 1. 平直 FR 曲线会导致 solve_autoeq 提前收敛返回 < 8 个频段；
    //    `peq autoeq --apply` 必须自动用 FilterType::Off 补齐至 8 段并成功下发！
    let mut flat_fr = String::from("# flat FR measurement\nFreq\tSPL\n");
    for i in 0..32_u32 {
        let frac = f64::from(i) / 31.0;
        let freq = (20.0_f64.ln() + frac * (20_000.0_f64.ln() - 20.0_f64.ln())).exp();
        let _ = writeln!(flat_fr, "{freq:.2}\t75.000");
    }
    let flat_path = temp_path("flat-fr.txt");
    fs::write(&flat_path, flat_fr).unwrap();

    let apply_out = cli_bin()
        .args([
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "peq",
            "autoeq",
            "--input",
            flat_path.to_str().unwrap(),
            "--target",
            "monitor",
            "--apply",
            "--json",
        ])
        .output()
        .unwrap();
    let _ = fs::remove_file(&flat_path);
    let apply_env = parse_envelope(&apply_out, Some(0));
    assert_eq!(apply_env["ok"], true);
    assert_eq!(apply_env["command"], "peq.autoeq");
    assert_eq!(apply_env["data"]["applied"], true);
    assert_eq!(apply_env["data"]["applyResult"]["applied"], true);
    assert!(
        apply_env["data"]["bands"].as_array().unwrap().len() < 8,
        "平直曲线应提前收敛返回少于 8 个有效频段以验证补齐逻辑"
    );

    // 2. device sleep --timeout-sec 必须携带真实超时参数并报告已下发。
    let sleep_out = cli_bin()
        .args([
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "device",
            "sleep",
            "--enabled",
            "true",
            "--timeout-sec",
            "900",
            "--json",
        ])
        .output()
        .unwrap();
    let sleep_env = parse_envelope(&sleep_out, Some(0));
    assert_eq!(sleep_env["data"]["timeoutSec"], 900);
    assert_eq!(sleep_env["data"]["timeoutAppliedViaHid"], true);
    assert_eq!(sleep_env["data"]["snapshot"]["sleep"]["timeout_sec"], 900);
}
