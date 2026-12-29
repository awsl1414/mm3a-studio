//! `mm3a-cli` 二进制契约集成测试：严格校验 `api/cli-json/` 信封、错误码枚举、退出码与 `api/daemon-rpc/` 请求格式。

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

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
    assert_eq!(mf_env["data"]["codeCaveCount"], 15);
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
        .args(["device", "--backend", "direct", "snapshot", "--json"])
        .output()
        .unwrap();
    let direct_env = parse_and_validate_envelope(&direct_out);
    assert_eq!(direct_env["ok"], false);
    assert_eq!(direct_env["error"]["code"], "DEVICE_NOT_FOUND");
    assert_eq!(direct_out.status.code(), Some(3));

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
