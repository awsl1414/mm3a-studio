//! Linux USB `udev` 权限精准检测与应用内 Polkit (`pkexec`) 一键授权模块。
//!
//! 安全与架构约束：
//! 1. 规则文本唯一真相源：`packaging/linux/70-mm3a-studio.rules`（编译期 `include_str!`），绝不重复硬编码；
//! 2. 检测阶段绝对只读非破坏：打开 `/dev/hidrawX` 验证权限后立即释放句柄，绝不发送任何字节；
//! 3. 提权安装使用固定脚本 + 位置参数传入受控临时文件路径，零 shell 拼接注入，结束后无条件清理临时文件；
//! 4. 非 Linux 平台编译零警告，统一返回 `LinuxUsbPermissionState::NotApplicable`。

use serde::{Deserialize, Serialize};
#[cfg(target_os = "linux")]
use serde_json::json;

use crate::error::CommandError;

/// 编译期嵌入的唯一 `udev` 规则源（前缀 `< 73`，早于 `73-seat-late.rules` 使 `TAG+="uaccess"` 生效）。
#[cfg(any(target_os = "linux", test))]
const UDEV_RULES_CONTENT: &str = include_str!("../../../../packaging/linux/70-mm3a-studio.rules");

#[cfg(target_os = "linux")]
const SYSTEM_UDEV_RULE_PATHS: &[&str] = &[
    "/etc/udev/rules.d/70-mm3a-studio.rules",
    "/usr/lib/udev/rules.d/70-mm3a-studio.rules",
];

const MANUAL_UDEV_INSTALL_COMMAND: &str = "sudo install -Dm644 packaging/linux/70-mm3a-studio.rules /etc/udev/rules.d/70-mm3a-studio.rules && sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw --subsystem-match=usb --action=change";

/// Linux USB 设备访问权限四态枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LinuxUsbPermissionState {
    NotApplicable,
    Authorized,
    PermissionDenied,
    RuleMissing,
}

/// Linux USB 权限检测快照 DTO（跨 IPC 返回给前端设置页、主控台与托盘浮窗）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LinuxUsbPermissionStatusDto {
    pub supported: bool,
    pub state: LinuxUsbPermissionState,
    pub rule_installed: bool,
    pub rule_path: Option<String>,
    pub device_detected: bool,
    pub hidraw_nodes: Vec<String>,
    pub pkexec_available: bool,
    pub manual_command: String,
}

/// Linux `pkexec` 一键授权执行结果 DTO。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "dto-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LinuxUsbAuthResultDto {
    pub authorized: bool,
    pub cancelled: bool,
    pub status: LinuxUsbPermissionStatusDto,
    pub message: Option<String>,
}

/// 校验 `udev` 规则内容是否包含 MM3A (`35d8:012e`) 与 `uaccess` 授权声明。
#[cfg(any(target_os = "linux", test))]
pub fn rule_content_matches_mm3a(content: &str) -> bool {
    let lower = content.to_ascii_lowercase();
    lower.contains("35d8") && lower.contains("012e") && lower.contains("uaccess")
}

/// 解析 `/sys/class/hidraw/hidraw*/device/uevent` 文本，判断是否匹配 MM3A USB VID/PID (`35D8:012E`)。
#[cfg(any(target_os = "linux", test))]
pub fn uevent_matches_mm3a(content: &str) -> bool {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("HID_ID=") {
            let lower = val.to_ascii_lowercase();
            // 形如 HID_ID=0003:000035D8:0000012E
            let mut parts = lower.split(':');
            let _bus = parts.next();
            let vid = parts.next();
            let pid = parts.next();
            if vid.is_some_and(|v| v.ends_with("35d8")) && pid.is_some_and(|p| p.ends_with("012e"))
            {
                return true;
            }
        } else if let Some(val) = trimmed.strip_prefix("PRODUCT=") {
            let lower = val.to_ascii_lowercase();
            // 形如 PRODUCT=35d8/12e/100 或 PRODUCT=35d8/012e/100
            let mut parts = lower.split('/');
            let vid = parts.next();
            let pid = parts.next();
            if vid.is_some_and(|v| v.trim_start_matches('0') == "35d8")
                && pid.is_some_and(|p| p.trim_start_matches('0') == "12e")
            {
                return true;
            }
        } else if let Some(val) = trimmed.strip_prefix("MODALIAS=") {
            let lower = val.to_ascii_lowercase();
            if lower.contains("v000035d8") && lower.contains("p0000012e") {
                return true;
            }
        }
    }
    false
}

/// `classify_permission_state` 的输入信号集合。
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinuxUsbProbeSignals {
    pub device_detected: bool,
    pub any_permission_denied: bool,
    pub any_accessible: bool,
    pub rule_installed: bool,
}

/// 纯逻辑四态判定矩阵（便于跨平台离线单测覆盖）。
#[cfg(any(target_os = "linux", test))]
pub const fn classify_permission_state(signals: LinuxUsbProbeSignals) -> LinuxUsbPermissionState {
    if signals.device_detected && signals.any_permission_denied {
        return LinuxUsbPermissionState::PermissionDenied;
    }
    if (signals.device_detected && signals.any_accessible) || signals.rule_installed {
        return LinuxUsbPermissionState::Authorized;
    }
    LinuxUsbPermissionState::RuleMissing
}

#[cfg(target_os = "linux")]
struct TempFileGuard(std::path::PathBuf);

#[cfg(target_os = "linux")]
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(target_os = "linux")]
fn find_installed_rule_path() -> Option<String> {
    for candidate in SYSTEM_UDEV_RULE_PATHS {
        if let Ok(content) = std::fs::read_to_string(candidate)
            && rule_content_matches_mm3a(&content)
        {
            return Some((*candidate).to_owned());
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn is_executable_file(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
}

#[cfg(target_os = "linux")]
fn is_pkexec_available() -> bool {
    if is_executable_file(std::path::Path::new("/usr/bin/pkexec")) {
        return true;
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            if is_executable_file(&dir.join("pkexec")) {
                return true;
            }
        }
    }
    false
}

/// 执行只读非破坏性 Linux USB 权限检测。
pub fn inspect_linux_usb_permission() -> LinuxUsbPermissionStatusDto {
    #[cfg(not(target_os = "linux"))]
    {
        LinuxUsbPermissionStatusDto {
            supported: false,
            state: LinuxUsbPermissionState::NotApplicable,
            rule_installed: false,
            rule_path: None,
            device_detected: false,
            hidraw_nodes: Vec::new(),
            pkexec_available: false,
            manual_command: MANUAL_UDEV_INSTALL_COMMAND.to_owned(),
        }
    }

    #[cfg(target_os = "linux")]
    {
        let rule_path = find_installed_rule_path();
        let rule_installed = rule_path.is_some();
        let pkexec_available = is_pkexec_available();

        let mut hidraw_nodes = Vec::new();
        let mut any_denied = false;
        let mut any_accessible = false;

        if let Ok(entries) = std::fs::read_dir("/sys/class/hidraw") {
            let mut names: Vec<String> = entries
                .filter_map(Result::ok)
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| name.starts_with("hidraw"))
                .collect();
            names.sort();

            for name in names {
                let uevent_path = std::path::Path::new("/sys/class/hidraw")
                    .join(&name)
                    .join("device")
                    .join("uevent");
                let Ok(uevent) = std::fs::read_to_string(&uevent_path) else {
                    continue;
                };
                if !uevent_matches_mm3a(&uevent) {
                    continue;
                }

                let dev_path = format!("/dev/{name}");
                hidraw_nodes.push(dev_path.clone());

                // 仅检测内核是否授予当前会话读写句柄，打开后立即释放，绝不向设备发送任何字节。
                match std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&dev_path)
                {
                    Ok(handle) => {
                        drop(handle);
                        any_accessible = true;
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                        any_denied = true;
                    }
                    Err(_) => {}
                }
            }
        }

        let device_detected = !hidraw_nodes.is_empty();
        let state = classify_permission_state(LinuxUsbProbeSignals {
            device_detected,
            any_permission_denied: any_denied,
            any_accessible,
            rule_installed,
        });

        LinuxUsbPermissionStatusDto {
            supported: true,
            state,
            rule_installed,
            rule_path,
            device_detected,
            hidraw_nodes,
            pkexec_available,
            manual_command: MANUAL_UDEV_INSTALL_COMMAND.to_owned(),
        }
    }
}

/// 经 Polkit `pkexec` 提权安装受控 `70-mm3a-studio.rules` 并触发 `udevadm` 立即生效（阻塞函数，供 `spawn_blocking` 调用）。
#[cfg_attr(not(target_os = "linux"), allow(clippy::unnecessary_wraps))]
pub fn install_linux_udev_rules_blocking() -> Result<LinuxUsbAuthResultDto, CommandError> {
    #[cfg(not(target_os = "linux"))]
    {
        Ok(LinuxUsbAuthResultDto {
            authorized: false,
            cancelled: false,
            status: inspect_linux_usb_permission(),
            message: None,
        })
    }

    #[cfg(target_os = "linux")]
    {
        use std::process::Command;
        use std::sync::atomic::{AtomicU64, Ordering};
        use std::time::{SystemTime, UNIX_EPOCH};

        static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

        if !is_pkexec_available() {
            return Err(CommandError::invalid_args(
                "当前 Linux 环境未找到 pkexec（Polkit 授权代理不可用），请使用备用终端命令完成授权",
                Some(json!({ "reason": "linux_pkexec_unavailable" })),
            ));
        }

        if !rule_content_matches_mm3a(UDEV_RULES_CONTENT) {
            return Err(CommandError::internal("内置 Linux udev 规则完整性校验失败"));
        }

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let temp_path = std::env::temp_dir().join(format!(
            "mm3a-studio-70-udev-{}-{nanos}-{seq}.rules",
            std::process::id()
        ));

        std::fs::write(&temp_path, UDEV_RULES_CONTENT).map_err(|err| {
            CommandError::transport_io(
                format!("写入临时 udev 规则文件失败：{err}"),
                Some(json!({ "reason": "linux_udev_install_failed" })),
            )
        })?;

        let _guard = TempFileGuard(temp_path.clone());

        let install_script = "install -Dm644 \"$1\" /etc/udev/rules.d/70-mm3a-studio.rules && udevadm control --reload-rules && udevadm trigger --subsystem-match=hidraw --subsystem-match=usb --action=change && udevadm settle --timeout=3";

        let output = Command::new("pkexec")
            .arg("/bin/sh")
            .arg("-c")
            .arg(install_script)
            .arg("_")
            .arg(&temp_path)
            .output()
            .map_err(|err| {
                CommandError::transport_io(
                    format!("启动 pkexec 系统授权进程失败：{err}"),
                    Some(json!({ "reason": "linux_pkexec_unavailable" })),
                )
            })?;

        let code = output.status.code().unwrap_or(-1);
        let status = inspect_linux_usb_permission();

        if code == 126 || code == 127 {
            return Ok(LinuxUsbAuthResultDto {
                authorized: false,
                cancelled: true,
                status,
                message: None,
            });
        }

        if output.status.success() {
            let authorized =
                status.state == LinuxUsbPermissionState::Authorized || status.rule_installed;
            return Ok(LinuxUsbAuthResultDto {
                authorized,
                cancelled: false,
                status,
                message: None,
            });
        }

        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Ok(LinuxUsbAuthResultDto {
            authorized: false,
            cancelled: false,
            status,
            message: if stderr.is_empty() {
                Some(format!("pkexec exited with status {code}"))
            } else {
                Some(stderr)
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_udev_rule_source_matches_mm3a_and_uaccess() {
        assert!(rule_content_matches_mm3a(UDEV_RULES_CONTENT));
        assert!(!rule_content_matches_mm3a(
            r#"KERNEL=="hidraw*", ATTRS{idVendor}=="1234", ATTRS{idProduct}=="5678""#
        ));
        assert!(!rule_content_matches_mm3a(
            r#"KERNEL=="hidraw*", ATTRS{idVendor}=="35d8", ATTRS{idProduct}=="012e", MODE="0666""#
        ));
    }

    #[test]
    fn uevent_matcher_identifies_mm3a_hid_id_and_rejects_other_devices() {
        let valid_hid_id =
            "DRIVER=hid-generic\nHID_ID=0003:000035D8:0000012E\nHID_NAME=MOONDROP MM3A\n";
        assert!(uevent_matches_mm3a(valid_hid_id));

        let valid_lowercase = "HID_ID=0003:000035d8:0000012e\n";
        assert!(uevent_matches_mm3a(valid_lowercase));

        let valid_product = "PRODUCT=35d8/12e/100\n";
        assert!(uevent_matches_mm3a(valid_product));

        let valid_modalias = "MODALIAS=hid:b0003g0001v000035D8p0000012E\n";
        assert!(uevent_matches_mm3a(valid_modalias));

        let other_device = "HID_ID=0003:0000046D:0000C52B\nHID_NAME=Logitech Receiver\n";
        assert!(!uevent_matches_mm3a(other_device));
        assert!(!uevent_matches_mm3a(""));
    }

    #[test]
    fn permission_state_classification_matrix_is_exact() {
        // 检测到物理设备且存在节点 PermissionDenied -> 始终为 PermissionDenied（即便旧规则文件存在）
        assert_eq!(
            classify_permission_state(LinuxUsbProbeSignals {
                device_detected: true,
                any_permission_denied: true,
                any_accessible: false,
                rule_installed: false,
            }),
            LinuxUsbPermissionState::PermissionDenied
        );
        assert_eq!(
            classify_permission_state(LinuxUsbProbeSignals {
                device_detected: true,
                any_permission_denied: true,
                any_accessible: true,
                rule_installed: true,
            }),
            LinuxUsbPermissionState::PermissionDenied
        );

        // 检测到物理设备且可读写 -> Authorized
        assert_eq!(
            classify_permission_state(LinuxUsbProbeSignals {
                device_detected: true,
                any_permission_denied: false,
                any_accessible: true,
                rule_installed: false,
            }),
            LinuxUsbPermissionState::Authorized
        );

        // 未插设备但已安装规则 -> Authorized
        assert_eq!(
            classify_permission_state(LinuxUsbProbeSignals {
                device_detected: false,
                any_permission_denied: false,
                any_accessible: false,
                rule_installed: true,
            }),
            LinuxUsbPermissionState::Authorized
        );

        // 未插设备且无规则 -> RuleMissing
        assert_eq!(
            classify_permission_state(LinuxUsbProbeSignals {
                device_detected: false,
                any_permission_denied: false,
                any_accessible: false,
                rule_installed: false,
            }),
            LinuxUsbPermissionState::RuleMissing
        );
    }

    #[test]
    fn inspect_linux_usb_permission_is_non_destructive_and_serializes_snake_and_camel_case() {
        let status = inspect_linux_usb_permission();
        assert_ne!(status.manual_command, "");
        assert_eq!(status.supported, cfg!(target_os = "linux"));
        if !cfg!(target_os = "linux") {
            assert_eq!(status.state, LinuxUsbPermissionState::NotApplicable);
        }

        let encoded = serde_json::to_value(&status).unwrap();
        assert!(encoded.get("ruleInstalled").is_some());
        assert!(encoded.get("deviceDetected").is_some());
        assert!(encoded.get("hidrawNodes").is_some());
        assert!(encoded.get("pkexecAvailable").is_some());
        assert!(encoded.get("manualCommand").is_some());
        let state_str = encoded.get("state").and_then(serde_json::Value::as_str);
        assert!(matches!(
            state_str,
            Some("not_applicable" | "authorized" | "permission_denied" | "rule_missing")
        ));
    }
}
