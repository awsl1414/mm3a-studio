//! `mm3a-cli` 二进制契约集成测试：严格校验 `api/cli-json/` 信封、错误码枚举、退出码与 `api/daemon-rpc/` 请求格式。

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
#[cfg(unix)]
use serde_json::json;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mm3a-cli"))
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("mm3a-cli 必须位于 crates/mm3a-cli")
        .to_path_buf()
}

fn temp_path(name: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("mm3a-cli-it-{}-{seq}-{name}", std::process::id()))
}

fn load_error_schema() -> (BTreeSet<String>, Value) {
    let path = repo_root().join("api/cli-json/error-codes.schema.json");
    let raw = fs::read_to_string(&path).expect("读取 error-codes.schema.json 失败");
    let val: Value = serde_json::from_str(&raw).expect("解析 error-codes.schema.json 失败");
    let err_def = &val["$defs"]["ErrorCode"];
    let codes: BTreeSet<String> = err_def["enum"]
        .as_array()
        .expect("ErrorCode.enum 必须是数组")
        .iter()
        .map(|v| v.as_str().expect("错误码必须是字符串").to_owned())
        .collect();
    let exit_codes = err_def["x-exit-codes"].clone();
    (codes, exit_codes)
}

fn assert_command_pattern(cmd: &str) {
    assert!(!cmd.is_empty(), "command 不能为空");
    let mut chars = cmd.chars();
    let first = chars.next().expect("non-empty");
    assert!(
        first.is_ascii_lowercase() || first.is_ascii_digit(),
        "command 首字符非法: {cmd}"
    );
    assert!(
        chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-'),
        "command 包含非法字符: {cmd}"
    );
}

fn parse_and_validate_envelope(output: &Output) -> Value {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let env: Value = serde_json::from_str(&stdout).unwrap_or_else(|err| {
        panic!("stdout 不是合法 JSON：{err}\nstdout:\n{stdout}\nstderr:\n{stderr}")
    });
    let obj = env.as_object().expect("顶层 JSON 必须是对象");

    // 严格遵守 api/cli-json/envelope.schema.json `additionalProperties: false`。
    let allowed: BTreeSet<&str> = ["schemaVersion", "ok", "command", "data", "error"]
        .into_iter()
        .collect();
    for key in obj.keys() {
        assert!(allowed.contains(key.as_str()), "信封包含未定义字段: {key}");
    }
    assert_eq!(env["schemaVersion"], "1.0.0");
    assert_command_pattern(env["command"].as_str().expect("command 必须是字符串"));

    let ok = env["ok"].as_bool().expect("ok 必须是布尔值");
    if ok {
        assert!(obj.contains_key("data"), "ok=true 必须包含 data");
        assert!(!obj.contains_key("error"), "ok=true 不得包含 error");
        assert!(env["data"].is_object(), "data 必须是 JSON 对象");
        assert_eq!(output.status.code(), Some(0), "ok=true 时退出码必须为 0");
    } else {
        assert!(obj.contains_key("error"), "ok=false 必须包含 error");
        assert!(!obj.contains_key("data"), "ok=false 不得包含 data");

        let (valid_codes, exit_codes) = load_error_schema();
        let err_obj = env["error"].as_object().expect("error 必须是对象");
        let allowed_err: BTreeSet<&str> = ["code", "message", "recoverable", "details"]
            .into_iter()
            .collect();
        for key in err_obj.keys() {
            assert!(
                allowed_err.contains(key.as_str()),
                "error 包含未定义字段: {key}"
            );
        }
        let code = env["error"]["code"]
            .as_str()
            .expect("error.code 必须是字符串");
        assert!(valid_codes.contains(code), "未知错误码: {code}");
        assert!(
            env["error"]["message"]
                .as_str()
                .is_some_and(|s| !s.is_empty()),
            "error.message 必须是非空字符串"
        );
        assert!(
            env["error"]["recoverable"].is_boolean(),
            "error.recoverable 必须是布尔值"
        );
        let expected_exit = i32::try_from(
            exit_codes[code]
                .as_i64()
                .expect("x-exit-codes 必须定义该错误码"),
        )
        .expect("退出码必须适配 i32");
        assert_eq!(
            output.status.code(),
            Some(expected_exit),
            "错误码 {code} 的退出码不匹配"
        );
    }

    env
}

#[test]
fn protocol_info_and_nvram_roundtrip_conform_to_envelope() {
    let out = bin().args(["protocol", "info", "--json"]).output().unwrap();
    let env = parse_and_validate_envelope(&out);
    assert_eq!(env["ok"], true);
    assert_eq!(env["command"], "protocol.info");
    assert_eq!(env["data"]["usb_vid"], 0x35D8);
    assert_eq!(env["data"]["usb_pid"], 0x012E);
    assert_eq!(env["data"]["fot_container_size"], 857_088);
    assert_eq!(env["data"]["fot_rom_product_id"], 0xC6A3_A868_u64);

    let enc_out = bin()
        .args([
            "--json",
            "protocol",
            "nvram-encode",
            "--flags",
            "0x23",
            "--sleep-timeout-sec",
            "600",
            "--led-brightness",
            "128",
            "--rgb",
            "12,34,56",
            "--boot-source",
            "usb",
        ])
        .output()
        .unwrap();
    let enc_env = parse_and_validate_envelope(&enc_out);
    assert_eq!(enc_env["command"], "protocol.nvram-encode");
    let hex = enc_env["data"]["hex"].as_str().unwrap();
    assert_eq!(hex.len(), 32);

    let dec_out = bin()
        .args(["protocol", "nvram-decode", hex, "--json"])
        .output()
        .unwrap();
    let dec_env = parse_and_validate_envelope(&dec_out);
    assert_eq!(dec_env["ok"], true);
    assert_eq!(dec_env["data"]["config"]["flags"], 0x23);
    assert_eq!(dec_env["data"]["config"]["sleep_timeout_sec"], 600);

    // 篡改末尾 CRC-8 必须返回 PROTOCOL_ERROR (7)。
    let mut bad_hex = hex.to_owned();
    bad_hex.replace_range(30..32, if &hex[30..32] == "00" { "01" } else { "00" });
    let bad_out = bin()
        .args(["protocol", "nvram-decode", &bad_hex, "--json"])
        .output()
        .unwrap();
    let bad_env = parse_and_validate_envelope(&bad_out);
    assert_eq!(bad_env["ok"], false);
    assert_eq!(bad_env["error"]["code"], "PROTOCOL_ERROR");
    assert_eq!(bad_out.status.code(), Some(7));
}

#[test]
fn fot_inspect_rejects_mislabeled_122_and_accepts_synthetic_fot() {
    let bad_122 = temp_path("bad-122.bin");
    let mut fake = vec![0_u8; 1_701_412];
    fake[..8].copy_from_slice(b"APPUHDR5");
    fs::write(&bad_122, &fake).unwrap();

    let bad_out = bin()
        .args(["fot", "inspect", bad_122.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let _ = fs::remove_file(&bad_122);
    let bad_env = parse_and_validate_envelope(&bad_out);
    assert_eq!(bad_env["ok"], false);
    assert_eq!(bad_env["command"], "fot.inspect");
    assert_eq!(bad_env["error"]["code"], "FOT_VALIDATION_FAILED");
    assert_eq!(bad_env["error"]["details"]["errataRef"], "E-10");
    assert_eq!(bad_out.status.code(), Some(8));

    let syn_path = temp_path("synthetic.fot");
    let build_out = bin()
        .args([
            "fot",
            "build-synthetic-test",
            syn_path.to_str().unwrap(),
            "--xcod-fill",
            "0x5A",
            "--json",
        ])
        .output()
        .unwrap();
    let build_env = parse_and_validate_envelope(&build_out);
    assert_eq!(build_env["ok"], true);
    assert_eq!(build_env["data"]["sizeBytes"], 857_088);

    let ins_out = bin()
        .args(["fot", "inspect", syn_path.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let _ = fs::remove_file(&syn_path);
    let ins_env = parse_and_validate_envelope(&ins_out);
    assert_eq!(ins_env["ok"], true);
    assert_eq!(ins_env["data"]["integrity_ok"], true);
    assert_eq!(ins_env["data"]["size_bytes"], 857_088);
    assert_eq!(ins_env["data"]["rom_product_id"], 0xC6A3_A868_u64);

    let mf_out = bin()
        .args(["fot", "verify-manifest", "--json"])
        .output()
        .unwrap();
    let mf_env = parse_and_validate_envelope(&mf_out);
    assert_eq!(mf_env["ok"], true);
    assert_eq!(
        mf_env["data"]["codeCaveCount"],
        mm3a_fot::EXPECTED_CODE_CAVE_COUNT
    );
    assert_eq!(mf_env["data"]["forbiddenCommandCount"], 2);
}

#[test]
fn device_mock_flash_protection_and_unsupported_capability() {
    // 原厂 1.2.5 上以 volume 意图写 HID 0x23 PRE_GAIN 必须返回 FLASH_PROTECTION_BLOCKED (5)。
    let block_out = bin()
        .args([
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "stock125",
            "set-pre-gain",
            "--db",
            "-6.0",
            "--purpose",
            "volume",
            "--json",
        ])
        .output()
        .unwrap();
    let block_env = parse_and_validate_envelope(&block_out);
    assert_eq!(block_env["ok"], false);
    assert_eq!(block_env["command"], "device.set-pre-gain");
    assert_eq!(block_env["error"]["code"], "FLASH_PROTECTION_BLOCKED");
    assert_eq!(block_out.status.code(), Some(5));

    // 原厂 1.2.5 上切输入源必须返回 UNSUPPORTED_CAPABILITY (6)。
    let unsup_out = bin()
        .args([
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "stock125",
            "set-source",
            "usb",
            "--json",
        ])
        .output()
        .unwrap();
    let unsup_env = parse_and_validate_envelope(&unsup_out);
    assert_eq!(unsup_env["error"]["code"], "UNSUPPORTED_CAPABILITY");
    assert_eq!(unsup_out.status.code(), Some(6));
}

#[test]
fn device_mock_v2full_snapshot_probe_and_mutations() {
    // v2-full 完整快照与能力位图。
    let snap_out = bin()
        .args([
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "snapshot",
            "--json",
        ])
        .output()
        .unwrap();
    let snap_env = parse_and_validate_envelope(&snap_out);
    assert_eq!(snap_env["ok"], true);
    assert_eq!(snap_env["command"], "device.snapshot");
    assert_eq!(snap_env["data"]["track"], "V2Full");
    assert_eq!(snap_env["data"]["master_volume"], 10);

    let probe_out = bin()
        .args([
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "probe",
            "--json",
        ])
        .output()
        .unwrap();
    let probe_env = parse_and_validate_envelope(&probe_out);
    assert_eq!(
        probe_env["data"]["capabilities"]["supports_hid_snapshot"],
        true
    );
    assert_eq!(
        probe_env["data"]["capabilities"]["has_stock_pre_gain_flash_wear_bug"],
        false
    );

    // v2-full 控制命令。
    for args in [
        vec![
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "set-source",
            "optical",
            "--json",
        ],
        vec![
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "set-lr",
            "on",
            "--json",
        ],
        vec![
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "set-volume",
            "12",
            "--mute",
            "false",
            "--json",
        ],
        vec![
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "set-auto-sleep",
            "on",
            "--json",
        ],
    ] {
        let out = bin().args(args).output().unwrap();
        let env = parse_and_validate_envelope(&out);
        assert_eq!(env["ok"], true);
        assert_eq!(env["data"]["applied"], true);
    }
}

#[test]
fn device_daemon_unavailable_direct_not_found_and_invalid_args() {
    let missing_sock = temp_path("nonexistent.sock");
    let daemon_out = bin()
        .args([
            "device",
            "--backend",
            "daemon",
            "--daemon-endpoint",
            missing_sock.to_str().unwrap(),
            "snapshot",
            "--json",
        ])
        .output()
        .unwrap();
    let daemon_env = parse_and_validate_envelope(&daemon_out);
    assert_eq!(daemon_env["ok"], false);
    assert_eq!(daemon_env["command"], "device.snapshot");
    assert_eq!(daemon_env["error"]["code"], "DAEMON_UNAVAILABLE");
    assert_eq!(daemon_out.status.code(), Some(11));

    let direct_out = bin()
        .env("MM3A_DISABLE_NATIVE_DISCOVERY", "1")
        .args(["device", "--backend", "direct", "snapshot", "--json"])
        .output()
        .unwrap();
    let direct_env = parse_and_validate_envelope(&direct_out);
    if direct_env["ok"] == true {
        // 宿主机恰好连接了真机 MM3A：验证返回合法设备快照信封（离线未连接场景由 backend 单测确定性覆盖）。
        assert_eq!(direct_env["command"], "device.snapshot");
        assert!(direct_env["data"]["firmware_version"].is_string());
    } else {
        assert_eq!(direct_env["error"]["code"], "DEVICE_NOT_FOUND");
        assert_eq!(direct_out.status.code(), Some(3));
    }

    let bad_args_out = bin()
        .args(["--json", "device", "--backend", "invalid-mode", "snapshot"])
        .output()
        .unwrap();
    let bad_args_env = parse_and_validate_envelope(&bad_args_out);
    assert_eq!(bad_args_env["ok"], false);
    assert_eq!(bad_args_env["error"]["code"], "INVALID_ARGS");
    assert_eq!(bad_args_out.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn daemon_backend_sends_valid_rpc_schema_request_over_unix_socket() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    use std::thread;

    let sock_path = temp_path("mock-daemon.sock");
    let _ = fs::remove_file(&sock_path);
    let listener = UnixListener::bind(&sock_path).unwrap();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut req_line = String::new();
        reader.read_line(&mut req_line).unwrap();
        let req: Value = serde_json::from_str(&req_line).unwrap();
        assert_eq!(req["schemaVersion"], "1.0.0");
        assert_eq!(req["kind"], "request");
        assert_eq!(req["method"], "device.probe");
        assert_eq!(req["clientName"], "mm3a-cli");
        assert!(req["params"].is_object());

        let resp = json!({
            "schemaVersion": "1.0.0",
            "kind": "response",
            "id": req["id"],
            "ok": true,
            "revision": 3,
            "result": {
                "backend": "daemon",
                "track": "V2Full",
                "capabilities": mm3a_protocol::DeviceCapabilities::for_track(
                    mm3a_protocol::FirmwareTrack::V2Full
                ),
            }
        });
        writeln!(stream, "{resp}").unwrap();
        stream.flush().unwrap();
    });

    let out = bin()
        .args([
            "device",
            "--backend",
            "daemon",
            "--daemon-endpoint",
            sock_path.to_str().unwrap(),
            "probe",
            "--json",
        ])
        .output()
        .unwrap();
    server.join().unwrap();
    let _ = fs::remove_file(&sock_path);

    let env = parse_and_validate_envelope(&out);
    assert_eq!(env["ok"], true);
    assert_eq!(env["command"], "device.probe");
    assert_eq!(env["data"]["backend"], "daemon");
    assert_eq!(env["data"]["track"], "V2Full");
}

#[test]
fn schema_export_includes_v2_nvram_config() {
    let out_dir = temp_path("schemas");
    let out = bin()
        .args(["schema", "export", out_dir.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    let env = parse_and_validate_envelope(&out);
    assert_eq!(env["ok"], true);
    assert_eq!(env["command"], "schema.export");
    assert!(out_dir.join("V2NvramConfig.schema.json").exists());
    assert!(out_dir.join("index.json").exists());
    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
#[allow(clippy::too_many_lines)]
fn cli_volume_delta_mute_toggle_persistence_flags_and_debug_subcommands() {
    // 1. device volume --set / --delta / --mute toggle / --persist / --temporary
    for (args, expected_vol, expected_mute) in [
        (
            vec![
                "device",
                "--backend",
                "mock",
                "--mock-track",
                "v2full",
                "volume",
                "--set",
                "75",
                "--persist",
                "--json",
            ],
            75,
            false,
        ),
        (
            vec![
                "device",
                "--backend",
                "mock",
                "--mock-track",
                "v2full",
                "volume",
                "--delta",
                "-3",
                "--json",
            ],
            7,
            false,
        ),
        (
            vec![
                "device",
                "--backend",
                "mock",
                "--mock-track",
                "v2full",
                "volume",
                "--mute",
                "toggle",
                "--json",
            ],
            10,
            true,
        ),
    ] {
        let out = bin().args(args).output().unwrap();
        let env = parse_and_validate_envelope(&out);
        assert_eq!(env["ok"], true);
        assert_eq!(env["command"], "device.volume");
        assert_eq!(env["data"]["snapshot"]["master_volume"], expected_vol);
        assert_eq!(env["data"]["snapshot"]["master_volume_max"], 100);
        assert_eq!(env["data"]["snapshot"]["muted"], expected_mute);
    }

    // delta = 101 越界必须返回 INVALID_ARGS (2)
    let bad_delta = bin()
        .args([
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "volume",
            "--delta",
            "101",
            "--json",
        ])
        .output()
        .unwrap();
    let bad_delta_env = parse_and_validate_envelope(&bad_delta);
    assert_eq!(bad_delta_env["ok"], false);
    assert_eq!(bad_delta_env["error"]["code"], "INVALID_ARGS");
    assert_eq!(bad_delta.status.code(), Some(2));

    // 2. 双模式开关 --temporary / --persist
    for args in [
        vec![
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "lr-reverse",
            "on",
            "--temporary",
            "--json",
        ],
        vec![
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "bt-game-mode",
            "on",
            "--persist",
            "--json",
        ],
        vec![
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "sleep",
            "--enabled",
            "true",
            "--timeout-sec",
            "300",
            "--temporary",
            "--json",
        ],
    ] {
        let out = bin().args(args).output().unwrap();
        let env = parse_and_validate_envelope(&out);
        assert_eq!(env["ok"], true);
    }

    // 3. device debug 子命令（v2debug 放行，v2full 拒绝 UNSUPPORTED_CAPABILITY (6)）
    let dbg_status = bin()
        .args([
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2debug",
            "debug",
            "status",
            "--json",
        ])
        .output()
        .unwrap();
    let dbg_status_env = parse_and_validate_envelope(&dbg_status);
    assert_eq!(dbg_status_env["ok"], true);
    assert_eq!(dbg_status_env["command"], "device.debug.status");
    assert_eq!(dbg_status_env["data"]["armed"], false);

    let dbg_arm = bin()
        .args([
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2debug",
            "debug",
            "arm",
            "on",
            "--json",
        ])
        .output()
        .unwrap();
    let dbg_arm_env = parse_and_validate_envelope(&dbg_arm);
    assert_eq!(dbg_arm_env["ok"], true);
    assert_eq!(dbg_arm_env["data"]["armed"], true);

    let dbg_snap = bin()
        .args([
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2debug",
            "debug",
            "ram-snapshot",
            "--regions",
            "v2_cfg_ram,ring_log",
            "--json",
        ])
        .output()
        .unwrap();
    let dbg_snap_env = parse_and_validate_envelope(&dbg_snap);
    assert_eq!(dbg_snap_env["ok"], true);
    assert_eq!(dbg_snap_env["data"]["regions"].as_array().unwrap().len(), 2);

    // v2full 不允许 debug 命令 -> UNSUPPORTED_CAPABILITY (6)
    let dbg_reject = bin()
        .args([
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "debug",
            "status",
            "--json",
        ])
        .output()
        .unwrap();
    let dbg_reject_env = parse_and_validate_envelope(&dbg_reject);
    assert_eq!(dbg_reject_env["ok"], false);
    assert_eq!(dbg_reject_env["error"]["code"], "UNSUPPORTED_CAPABILITY");
    assert_eq!(dbg_reject.status.code(), Some(6));
}

#[test]
fn protocol_nvram_ext_encode_and_decode_align_with_w2_layout() {
    // 1. 正常编码与往返解码（magic=0x4532 "2E" LE, bit0=multipoint, bit1=bt_game, 7 B reserved=0）
    let enc = bin()
        .args([
            "protocol",
            "nvram-ext-encode",
            "--ext-flags",
            "0x03",
            "--left-trim-steps",
            "25",
            "--right-trim-steps",
            "480",
            "--json",
        ])
        .output()
        .unwrap();
    let enc_env = parse_and_validate_envelope(&enc);
    assert_eq!(enc_env["ok"], true);
    assert_eq!(enc_env["command"], "protocol.nvram-ext-encode");
    assert_eq!(enc_env["data"]["sizeBytes"], 16);
    assert_eq!(enc_env["data"]["crc8Verify"], true);
    let hex = enc_env["data"]["hex"].as_str().unwrap();
    assert_eq!(hex.len(), 32);
    // 32 45 (magic) | 01 (ver) | 03 (flags) | 19 00 (25 LE) | e0 01 (480 LE) | 00*7 (reserved)
    assert!(hex.starts_with("324501031900e00100000000000000"));

    let dec = bin()
        .args(["protocol", "nvram-ext-decode", hex, "--json"])
        .output()
        .unwrap();
    let dec_env = parse_and_validate_envelope(&dec);
    assert_eq!(dec_env["ok"], true);
    assert_eq!(dec_env["command"], "protocol.nvram-ext-decode");
    assert_eq!(dec_env["data"]["integrityOk"], true);
    assert_eq!(dec_env["data"]["config"]["ext_flags"], 3);
    assert_eq!(dec_env["data"]["config"]["left_trim_steps"], 25);
    assert_eq!(dec_env["data"]["config"]["right_trim_steps"], 480);

    // 2. 未定义高位 bit2..7（如 0x04）必须被 encode 拒绝
    let bad_flags = bin()
        .args([
            "protocol",
            "nvram-ext-encode",
            "--ext-flags",
            "0x04",
            "--json",
        ])
        .output()
        .unwrap();
    let bad_flags_env = parse_and_validate_envelope(&bad_flags);
    assert_eq!(bad_flags_env["ok"], false);
    assert_eq!(bad_flags_env["error"]["code"], "INVALID_ARGS");

    // 3. 篡改 CRC 必须被 decode 拒绝
    let last_byte = u8::from_str_radix(&hex[30..32], 16).unwrap() ^ 0xFF;
    let bad_hex = format!("{}{last_byte:02x}", &hex[..30]);
    let bad_crc = bin()
        .args(["protocol", "nvram-ext-decode", &bad_hex, "--json"])
        .output()
        .unwrap();
    let bad_crc_env = parse_and_validate_envelope(&bad_crc);
    assert_eq!(bad_crc_env["ok"], false);
    assert_eq!(bad_crc_env["error"]["code"], "PROTOCOL_ERROR");
}

#[test]
fn cli_stock125_mock_enforces_lr_temporary_only() {
    // 原厂 1.2.5 下 L/R 互换为 TemporaryOnly：默认与 --temporary 成功，--persist 明确拒收
    for extra in [&[][..], &["--temporary"][..]] {
        let mut args = vec![
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "stock125",
            "lr-reverse",
            "on",
        ];
        args.extend_from_slice(extra);
        args.push("--json");
        let out = bin().args(&args).output().unwrap();
        let env = parse_and_validate_envelope(&out);
        assert_eq!(env["ok"], true, "stock125 lr-reverse {extra:?} 应成功");
    }
    let stock_lr_persist = bin()
        .args([
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "stock125",
            "lr-reverse",
            "on",
            "--persist",
            "--json",
        ])
        .output()
        .unwrap();
    let stock_lr_persist_env = parse_and_validate_envelope(&stock_lr_persist);
    assert_eq!(stock_lr_persist_env["ok"], false);
    assert_eq!(
        stock_lr_persist_env["error"]["code"],
        "UNSUPPORTED_CAPABILITY"
    );
    assert_eq!(
        stock_lr_persist_env["error"]["details"]["feature"],
        "lr_reverse_persistent"
    );
}

#[test]
fn cli_v2_lite_mock_enforces_feature_matrix_and_lr_persistent_only() {
    // 1. v2lite 允许 5 路输入切换、持久 L/R 反转与易失 PRE_GAIN
    for src in ["bluetooth", "usb", "aux", "optical", "coax"] {
        let out = bin()
            .args([
                "device",
                "--backend",
                "mock",
                "--mock-track",
                "v2lite",
                "set-source",
                src,
                "--json",
            ])
            .output()
            .unwrap();
        let env = parse_and_validate_envelope(&out);
        assert_eq!(env["ok"], true, "v2lite 应支持切换至 {src}");
    }

    let lr_persist = bin()
        .args([
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2lite",
            "lr-reverse",
            "on",
            "--persist",
            "--json",
        ])
        .output()
        .unwrap();
    let lr_persist_env = parse_and_validate_envelope(&lr_persist);
    assert_eq!(lr_persist_env["ok"], true);

    // v2lite 下请求 L/R 临时模式必须被拒收（与 mm3a-core / switch_persistence_policy_for_track 对齐）
    let lr_temp = bin()
        .args([
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2lite",
            "lr-reverse",
            "on",
            "--temporary",
            "--json",
        ])
        .output()
        .unwrap();
    let lr_temp_env = parse_and_validate_envelope(&lr_temp);
    assert_eq!(lr_temp_env["ok"], false);
    assert_eq!(lr_temp_env["error"]["code"], "UNSUPPORTED_CAPABILITY");
    assert_eq!(
        lr_temp_env["error"]["details"]["feature"],
        "lr_reverse_temporary"
    );

    // 2. v2lite 下 v2-full 独占的 HID 0x24 主音量与静音必须明确返回 UNSUPPORTED_CAPABILITY
    for args in [
        vec![
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2lite",
            "volume",
            "--set",
            "10",
            "--json",
        ],
        vec![
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2lite",
            "volume",
            "--mute",
            "toggle",
            "--json",
        ],
        vec![
            "device",
            "--backend",
            "mock",
            "--mock-track",
            "v2lite",
            "set-auto-sleep",
            "off",
            "--json",
        ],
    ] {
        let out = bin().args(args).output().unwrap();
        let env = parse_and_validate_envelope(&out);
        assert_eq!(env["ok"], false);
        assert_eq!(env["error"]["code"], "UNSUPPORTED_CAPABILITY");
    }
}

fn build_apo_fixture(band_count: usize) -> String {
    use std::fmt::Write as _;
    let mut text = String::from("Preamp: 2.5 dB\n");
    for idx in 1..=band_count {
        let freq = 40 + idx * 350;
        let _ = writeln!(text, "Filter {idx}: ON PK Fc {freq} Hz Gain 1.5 dB Q 1.40");
    }
    text
}

#[test]
fn peq_import_apo_tracks_device_max_peq_bands_for_v2debug_and_stock125() {
    let apo_18_path = temp_path("apo-18-bands.txt");
    let apo_19_path = temp_path("apo-19-bands.txt");
    let apo_9_path = temp_path("apo-9-bands.txt");
    fs::write(&apo_18_path, build_apo_fixture(18)).expect("write 18-band APO");
    fs::write(&apo_19_path, build_apo_fixture(19)).expect("write 19-band APO");
    fs::write(&apo_9_path, build_apo_fixture(9)).expect("write 9-band APO");

    // 1. --mock-track v2debug 自动探测 18 段上限，接受合法 18 段 APO 文件（无需额外 --apply 或 --max-bands）
    let out_18 = bin()
        .args([
            "--mock-track",
            "v2debug",
            "peq",
            "import-apo",
            "--input",
            apo_18_path.to_str().expect("utf-8 path"),
            "--json",
        ])
        .output()
        .expect("run 18-band import-apo on v2debug");
    let env_18 = parse_and_validate_envelope(&out_18);
    assert_eq!(env_18["ok"], true);
    assert_eq!(env_18["command"], "peq.import-apo");
    assert_eq!(env_18["data"]["maxBands"], 18);
    assert_eq!(env_18["data"]["enabledBandCount"], 18);

    // 2. --mock-track v2debug 对 19 段 APO 文件报错信息准确指出上限为 18 段
    let out_19 = bin()
        .args([
            "--mock-track",
            "v2debug",
            "peq",
            "import-apo",
            "--input",
            apo_19_path.to_str().expect("utf-8 path"),
            "--json",
        ])
        .output()
        .expect("run 19-band import-apo on v2debug");
    let env_19 = parse_and_validate_envelope(&out_19);
    assert_eq!(env_19["ok"], false);
    assert_eq!(env_19["error"]["code"], "INVALID_ARGS");
    let msg_19 = env_19["error"]["message"].as_str().unwrap_or_default();
    assert!(
        msg_19.contains("18 段"),
        "v2debug 拒绝 19 段 APO 时必须明确指出上限为 18 段，实际: {msg_19}"
    );

    // 3. --mock-track stock125 仍按 8 段拦截 9 段 APO 文件
    let stock_out = bin()
        .args([
            "--mock-track",
            "stock125",
            "peq",
            "import-apo",
            "--input",
            apo_9_path.to_str().expect("utf-8 path"),
            "--json",
        ])
        .output()
        .expect("run 9-band import-apo on stock125");
    let stock_env = parse_and_validate_envelope(&stock_out);
    assert_eq!(stock_env["ok"], false);
    assert_eq!(stock_env["error"]["code"], "INVALID_ARGS");
    let stock_msg = stock_env["error"]["message"].as_str().unwrap_or_default();
    assert!(
        stock_msg.contains("8 段"),
        "stock125 拒绝 9 段 APO 时必须明确指出上限为 8 段，实际: {stock_msg}"
    );

    // 4. 显式 --max-bands 18 覆盖生效
    let out_override = bin()
        .args([
            "--mock-track",
            "stock125",
            "peq",
            "import-apo",
            "--input",
            apo_18_path.to_str().expect("utf-8 path"),
            "--max-bands",
            "18",
            "--json",
        ])
        .output()
        .expect("run import-apo with explicit --max-bands 18");
    let env_override = parse_and_validate_envelope(&out_override);
    assert_eq!(env_override["ok"], true);
    assert_eq!(env_override["data"]["maxBands"], 18);

    let _ = fs::remove_file(apo_18_path);
    let _ = fs::remove_file(apo_19_path);
    let _ = fs::remove_file(apo_9_path);
}

#[test]
fn cli_peq_import_apo_dry_run_never_applies_and_sample_rate_is_validated() {
    // P0-02: 不传 --apply 的干跑命令不得写入硬件，applyResult 必须为 null。
    let apo_path = temp_path("dry-run-apo.txt");
    fs::write(
        &apo_path,
        "Preamp: -10.0 dB\nFilter 1: ON PK Fc 1000 Hz Gain 3.0 dB Q 1.4\n",
    )
    .unwrap();
    let dry_out = bin()
        .args([
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "peq",
            "import-apo",
            "--input",
            apo_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    let dry_env = parse_and_validate_envelope(&dry_out);
    assert_eq!(dry_env["ok"], true);
    assert_eq!(dry_env["data"]["applied"], false);
    assert!(
        dry_env["data"]["applyResult"].is_null(),
        "干跑 import-apo 严禁执行设备写入，实际 applyResult={}",
        dry_env["data"]["applyResult"]
    );

    // 显式 --apply 必须透传保守的 Preamp: -10.0 dB
    let apply_out = bin()
        .args([
            "--backend",
            "mock",
            "--mock-track",
            "v2full",
            "peq",
            "import-apo",
            "--input",
            apo_path.to_str().unwrap(),
            "--apply",
            "--json",
        ])
        .output()
        .unwrap();
    let apply_env = parse_and_validate_envelope(&apply_out);
    assert_eq!(apply_env["ok"], true);
    assert_eq!(apply_env["data"]["applied"], true);
    let headroom = apply_env["data"]["applyResult"]["headroomDb"]
        .as_f64()
        .unwrap();
    assert!(
        headroom <= -10.0,
        "APO 导入 --apply 必须透传 safe_pre_gain_db <= -10.0，实际 {headroom}"
    );
    let _ = fs::remove_file(apo_path);

    // P1-14: peq apply 非法采样率（0 / 负 / NaN / Inf）必须统一返回 INVALID_ARGS（退出码 2）。
    let peq_path = temp_path("bad-sr-peq.json");
    fs::write(
        &peq_path,
        r#"[{"index":0,"freq_hz":1000,"q":1.4,"gain_db":6.0,"filter_type":"peaking"}]"#,
    )
    .unwrap();
    for bad_sr in ["0", "-48000", "NaN", "inf"] {
        let out = bin()
            .args([
                "--backend",
                "mock",
                "peq",
                "apply",
                "--input",
                peq_path.to_str().unwrap(),
                "--sample-rate-hz",
                bad_sr,
                "--json",
            ])
            .output()
            .unwrap();
        let env = parse_and_validate_envelope(&out);
        assert_eq!(env["ok"], false, "sample-rate-hz={bad_sr} 必须被拒");
        assert_eq!(env["error"]["code"], "INVALID_ARGS");
        assert_eq!(out.status.code(), Some(2));
    }
    let _ = fs::remove_file(peq_path);

    // P1-13: 偶数长度非 ASCII 十六进制输入必须返回 INVALID_ARGS（退出码 2）而非 panic 101。
    let hex_out = bin()
        .args(["protocol", "nvram-decode", "中文", "--json"])
        .output()
        .unwrap();
    let hex_env = parse_and_validate_envelope(&hex_out);
    assert_eq!(hex_env["ok"], false);
    assert_eq!(hex_env["error"]["code"], "INVALID_ARGS");
    assert_eq!(hex_out.status.code(), Some(2));
}

#[test]
fn m02_dry_run_import_apo_with_explicit_daemon_fails_closed_instead_of_swallowing() {
    let apo_path = temp_path("m02-dry-run-daemon.apo");
    fs::write(
        &apo_path,
        "Preamp: -3.0 dB\nFilter 1: ON PK Fc 1000 Hz Gain 2.0 dB Q 1.0\n",
    )
    .unwrap();
    let missing_sock = temp_path("m02-missing-daemon.sock");

    let out = bin()
        .args([
            "--backend",
            "daemon",
            "--daemon-endpoint",
            missing_sock.to_str().unwrap(),
            "peq",
            "import-apo",
            "--input",
            apo_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    let _ = fs::remove_file(&apo_path);
    let env = parse_and_validate_envelope(&out);
    assert_eq!(env["ok"], false);
    assert_eq!(env["error"]["code"], "DAEMON_UNAVAILABLE");
    assert_eq!(out.status.code(), Some(11));
}
