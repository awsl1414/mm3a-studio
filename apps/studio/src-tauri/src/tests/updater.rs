//! 应用更新引擎、安装来源探测与包管理器 Fail-Closed 硬拦截单元测试。

use crate::error::ErrorCode;
use crate::state::StudioState;
use crate::updater::{
    GitHubReleaseAsset, GitHubReleaseRecord, ensure_not_in_ota, parse_semver_tag,
    select_latest_release, validate_allowed_update_url,
};
use crate::updater_source::{
    AppUpdateInstallSource, InstallSourceProbe, PacmanPackageKind, TargetOs,
    detect_install_source_from_probes, ensure_in_app_install_allowed,
};

fn sample_release(
    tag: &str,
    draft: bool,
    prerelease: bool,
    assets: Vec<(&str, &str)>,
) -> GitHubReleaseRecord {
    GitHubReleaseRecord {
        tag_name: tag.to_owned(),
        name: Some(format!("MM3A Studio {tag}")),
        body: Some(format!("Release notes for {tag}")),
        draft,
        prerelease,
        published_at: Some("2026-12-31T12:00:00Z".to_owned()),
        html_url: format!("https://github.com/awsl1414/mm3a-studio/releases/tag/{tag}"),
        assets: assets
            .into_iter()
            .map(|(name, url)| GitHubReleaseAsset {
                name: name.to_owned(),
                browser_download_url: url.to_owned(),
            })
            .collect(),
    }
}

fn empty_probe(target_os: TargetOs, target_arch: &str) -> InstallSourceProbe {
    InstallSourceProbe {
        target_os,
        target_arch: target_arch.to_owned(),
        exe_path: None,
        appimage_env: None,
        homebrew_caskroom_exists: false,
        linux_install_source_marker: None,
        pacman_local_entries: Vec::new(),
        dpkg_info_entries: Vec::new(),
        rpm_db_present: false,
    }
}

#[test]
fn semver_tag_parsing_and_comparison() {
    let v010 = parse_semver_tag("v0.1.0").unwrap();
    let v020_rc1 = parse_semver_tag("v0.2.0-rc.1").unwrap();
    let v020 = parse_semver_tag("0.2.0").unwrap();
    assert!(v020_rc1 > v010);
    assert!(v020 > v020_rc1);

    let err = parse_semver_tag("not-a-semver").unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArgs);
}

#[test]
fn prerelease_and_draft_filtering_behaves_deterministically() {
    let current = parse_semver_tag("0.1.0").unwrap();
    let releases = vec![
        sample_release("v0.3.0", true, false, vec![]),
        sample_release(
            "v0.2.0-rc.1",
            false,
            true,
            vec![(
                "latest.json",
                "https://github.com/awsl1414/mm3a-studio/releases/download/v0.2.0-rc.1/latest.json",
            )],
        ),
        sample_release(
            "v0.1.5",
            false,
            false,
            vec![
                (
                    "latest.json",
                    "https://github.com/awsl1414/mm3a-studio/releases/download/v0.1.5/latest.json",
                ),
                (
                    "MM3A-Studio-v0.1.5-arm64-v8a.apk",
                    "https://github.com/awsl1414/mm3a-studio/releases/download/v0.1.5/MM3A-Studio-v0.1.5-arm64-v8a.apk",
                ),
            ],
        ),
        sample_release("v0.1.0", false, true, vec![]),
    ];

    let with_pre = select_latest_release(&releases, &current, true).unwrap();
    assert_eq!(with_pre.version.to_string(), "0.2.0-rc.1");
    assert!(with_pre.is_prerelease);
    assert!(with_pre.manifest_url.is_some());

    let stable_only = select_latest_release(&releases, &current, false).unwrap();
    assert_eq!(stable_only.version.to_string(), "0.1.5");
    assert!(!stable_only.is_prerelease);
    assert!(
        stable_only
            .android_apk_url
            .as_deref()
            .is_some_and(|u| u.ends_with("arm64-v8a.apk"))
    );

    let already_latest =
        select_latest_release(&releases, &parse_semver_tag("0.2.0").unwrap(), true);
    assert!(already_latest.is_none());
}

#[test]
fn missing_latest_json_degrades_gracefully_with_release_metadata() {
    let current = parse_semver_tag("0.1.0").unwrap();
    let releases = vec![sample_release(
        "v0.1.1",
        false,
        true,
        vec![(
            "MM3A-Studio-v0.1.1-aarch64.dmg",
            "https://github.com/awsl1414/mm3a-studio/releases/download/v0.1.1/MM3A-Studio-v0.1.1-aarch64.dmg",
        )],
    )];

    let selected = select_latest_release(&releases, &current, true).unwrap();
    assert_eq!(selected.version.to_string(), "0.1.1");
    assert_eq!(selected.manifest_url, None);
    assert_eq!(
        selected.release_url,
        "https://github.com/awsl1414/mm3a-studio/releases/tag/v0.1.1"
    );
}

#[test]
fn update_url_allowlist_blocks_ssrf_and_non_github_hosts() {
    assert!(
        validate_allowed_update_url(
            "https://api.github.com/repos/awsl1414/mm3a-studio/releases?per_page=10"
        )
        .is_ok()
    );
    assert!(
        validate_allowed_update_url(
            "https://github.com/awsl1414/mm3a-studio/releases/download/v0.2.0/latest.json"
        )
        .is_ok()
    );
    assert!(
        validate_allowed_update_url(
            "https://objects.githubusercontent.com/github-production-release-asset-2e65be/asset"
        )
        .is_ok()
    );
    assert!(
        validate_allowed_update_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset-2e65be/asset"
        )
        .is_ok()
    );

    let rejected_cases = [
        "http://github.com/awsl1414/mm3a-studio/releases",
        "https://evil.example.com/latest.json",
        "https://github.com/other-org/evil-repo/releases/download/v1.0.0/latest.json",
        "https://api.github.com/repos/other-org/evil-repo/releases",
        "https://user:pass@github.com/awsl1414/mm3a-studio/releases",
        "https://github.com:8443/awsl1414/mm3a-studio/releases",
        "https://127.0.0.1/latest.json",
        "file:///etc/passwd",
    ];
    for bad in rejected_cases {
        let err = validate_allowed_update_url(bad).unwrap_err();
        assert_eq!(
            err.code,
            ErrorCode::InvalidArgs,
            "应拒绝非法更新链接 `{bad}`"
        );
    }
}

#[test]
fn ble_ota_in_progress_blocks_install_and_restart_hard_gate() {
    let state = StudioState::default();
    assert!(!state.is_ota_in_progress());
    assert!(ensure_not_in_ota(&state, "install_app_update").is_ok());
    assert!(ensure_not_in_ota(&state, "restart_to_apply_update").is_ok());

    for active_phase in ["handshaking", "streaming", "post_commit_hold"] {
        state.set_ota_phase_for_test(active_phase);
        assert!(state.is_ota_in_progress());

        let install_err = ensure_not_in_ota(&state, "install_app_update").unwrap_err();
        assert_eq!(install_err.code, ErrorCode::OtaInProgressBlocked);
        assert_eq!(
            install_err
                .details
                .as_ref()
                .and_then(|v| v.get("reason"))
                .and_then(|v| v.as_str()),
            Some("ota_in_progress_blocked")
        );

        let restart_err = ensure_not_in_ota(&state, "restart_to_apply_update").unwrap_err();
        assert_eq!(restart_err.code, ErrorCode::OtaInProgressBlocked);
    }

    state.set_ota_phase_for_test("idle");
    assert!(!state.is_ota_in_progress());
    assert!(ensure_not_in_ota(&state, "install_app_update").is_ok());
}

#[tokio::test]
async fn app_update_preferences_persist_and_normalize_off_lock() {
    let state = StudioState::default();
    let initial = state.app_update_preferences();
    assert!(initial.auto_check_on_startup);
    assert_eq!(
        initial.include_prereleases,
        mm3a_core::default_include_prereleases_for_version(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(initial.skipped_version, None);

    let outcome = state
        .set_app_update_preferences_with_change_async(mm3a_core::AppUpdatePreferences {
            auto_check_on_startup: false,
            include_prereleases: false,
            skipped_version: Some("  v0.2.0  ".to_owned()),
        })
        .await
        .unwrap();
    assert!(outcome.changed);
    assert_eq!(
        outcome.preferences.app_update.skipped_version.as_deref(),
        Some("0.2.0")
    );

    let rev_before = state.snapshot().unwrap().revision;
    let same = state
        .set_app_update_preferences_with_change_async(outcome.preferences.app_update.clone())
        .await
        .unwrap();
    assert!(!same.changed);
    assert_eq!(state.snapshot().unwrap().revision, rev_before);
}

#[test]
fn detect_macos_homebrew_cask_and_direct_dmg_paths() {
    // 1) 直接位于 Apple Silicon Caskroom 内
    let mut arm_cask = empty_probe(TargetOs::Macos, "aarch64");
    arm_cask.exe_path = Some(
        "/opt/homebrew/Caskroom/mm3a-studio/1.0.0/MM3A Studio.app/Contents/MacOS/mm3a-studio"
            .to_owned(),
    );
    let detected = detect_install_source_from_probes(&arm_cask);
    assert_eq!(detected.source, AppUpdateInstallSource::HomebrewCask);
    assert!(!detected.allows_auto_install);
    assert_eq!(
        detected.package_manager_command(Some("v1.0.0")),
        Some("brew upgrade --cask mm3a-studio".to_owned())
    );

    // 2) 直接位于 Intel Caskroom 内
    let mut intel_cask = empty_probe(TargetOs::Macos, "x86_64");
    intel_cask.exe_path = Some(
        "/usr/local/Caskroom/mm3a-studio/1.0.0/MM3A Studio.app/Contents/MacOS/mm3a-studio"
            .to_owned(),
    );
    let detected_intel = detect_install_source_from_probes(&intel_cask);
    assert_eq!(detected_intel.source, AppUpdateInstallSource::HomebrewCask);
    assert!(!detected_intel.allows_auto_install);

    // 3) 位于 /Applications/MM3A Studio.app 且检测到 Caskroom 目录
    let mut apps_with_cask = empty_probe(TargetOs::Macos, "aarch64");
    apps_with_cask.exe_path =
        Some("/Applications/MM3A Studio.app/Contents/MacOS/mm3a-studio".to_owned());
    apps_with_cask.homebrew_caskroom_exists = true;
    let detected_apps_cask = detect_install_source_from_probes(&apps_with_cask);
    assert_eq!(
        detected_apps_cask.source,
        AppUpdateInstallSource::HomebrewCask
    );
    assert!(!detected_apps_cask.allows_auto_install);

    // 4) 独立 DMG 安装于 /Applications/MM3A Studio.app（无 Caskroom 目录）
    let mut standalone_dmg = empty_probe(TargetOs::Macos, "aarch64");
    standalone_dmg.exe_path =
        Some("/Applications/MM3A Studio.app/Contents/MacOS/mm3a-studio".to_owned());
    let detected_dmg = detect_install_source_from_probes(&standalone_dmg);
    assert_eq!(detected_dmg.source, AppUpdateInstallSource::Direct);
    assert!(detected_dmg.allows_auto_install);
    assert_eq!(detected_dmg.package_manager_command(Some("v1.0.0")), None);

    // 5) 本地开发构建路径（即便系统装有 Caskroom 也不误判）
    let mut dev_build = empty_probe(TargetOs::Macos, "aarch64");
    dev_build.exe_path = Some("/Users/dev/mm3a-studio/target/debug/mm3a-studio".to_owned());
    dev_build.homebrew_caskroom_exists = true;
    let detected_dev = detect_install_source_from_probes(&dev_build);
    assert_eq!(detected_dev.source, AppUpdateInstallSource::Direct);
    assert!(detected_dev.allows_auto_install);
}

#[test]
fn detect_linux_appimage_pacman_variants_deb_rpm_and_fallback() {
    // 1) AppImage 优先识别为 Direct 且允许自升级（即便宿主机同时装过 pacman/deb）
    let mut appimage = empty_probe(TargetOs::Linux, "x86_64");
    appimage.appimage_env = Some("/home/user/MM3A-Studio-v1.0.0-amd64.AppImage".to_owned());
    appimage.pacman_local_entries = vec!["mm3a-studio-bin-1.0.0-1".to_owned()];
    let d_appimage = detect_install_source_from_probes(&appimage);
    assert_eq!(d_appimage.source, AppUpdateInstallSource::Direct);
    assert!(d_appimage.allows_auto_install);
    assert_eq!(d_appimage.package_manager_command(Some("v1.0.1")), None);

    // 2) Pacman AUR 预览包 mm3a-studio-pre-bin-*
    let mut pac_pre = empty_probe(TargetOs::Linux, "x86_64");
    pac_pre.linux_install_source_marker = Some("pacman\n".to_owned());
    pac_pre.pacman_local_entries = vec!["mm3a-studio-pre-bin-1.0.0_rc.1-1".to_owned()];
    let d_pac_pre = detect_install_source_from_probes(&pac_pre);
    assert_eq!(d_pac_pre.source, AppUpdateInstallSource::Pacman);
    assert_eq!(d_pac_pre.pacman_package, Some(PacmanPackageKind::AurPreBin));
    assert!(!d_pac_pre.allows_auto_install);
    assert_eq!(
        d_pac_pre.package_manager_command(Some("v1.0.0-rc.2")),
        Some("yay -Syu mm3a-studio-pre-bin".to_owned())
    );

    // 3) Pacman AUR 正式包 mm3a-studio-bin-*
    let mut pac_bin = empty_probe(TargetOs::Linux, "x86_64");
    pac_bin.pacman_local_entries = vec!["mm3a-studio-bin-1.0.0-1".to_owned()];
    let d_pac_bin = detect_install_source_from_probes(&pac_bin);
    assert_eq!(d_pac_bin.source, AppUpdateInstallSource::Pacman);
    assert_eq!(d_pac_bin.pacman_package, Some(PacmanPackageKind::AurBin));
    assert!(!d_pac_bin.allows_auto_install);
    assert_eq!(
        d_pac_bin.package_manager_command(Some("v1.0.1")),
        Some("yay -Syu mm3a-studio-bin".to_owned())
    );

    // 4) Pacman 标准/本地包 mm3a-studio-* 或仅 marker=pacman
    let mut pac_local = empty_probe(TargetOs::Linux, "aarch64");
    pac_local.pacman_local_entries = vec!["mm3a-studio-1.0.0-1".to_owned()];
    let d_pac_local = detect_install_source_from_probes(&pac_local);
    assert_eq!(d_pac_local.source, AppUpdateInstallSource::Pacman);
    assert_eq!(
        d_pac_local.pacman_package,
        Some(PacmanPackageKind::LocalPkg)
    );
    assert!(!d_pac_local.allows_auto_install);
    assert_eq!(
        d_pac_local.package_manager_command(Some("v1.0.1")),
        Some("sudo pacman -U ./MM3A-Studio-v1.0.1-aarch64.pkg.tar.zst".to_owned())
    );
    assert_eq!(
        d_pac_local.package_manager_command(None),
        Some("sudo pacman -U ./MM3A-Studio-<tag>-aarch64.pkg.tar.zst".to_owned())
    );

    let mut pac_marker_only = empty_probe(TargetOs::Linux, "x86_64");
    pac_marker_only.linux_install_source_marker = Some("pacman".to_owned());
    let d_pac_marker = detect_install_source_from_probes(&pac_marker_only);
    assert_eq!(d_pac_marker.source, AppUpdateInstallSource::Pacman);
    assert_eq!(
        d_pac_marker.pacman_package,
        Some(PacmanPackageKind::LocalPkg)
    );
    assert_eq!(
        d_pac_marker.package_manager_command(Some("v1.1.0")),
        Some("sudo pacman -U ./MM3A-Studio-v1.1.0-x86_64.pkg.tar.zst".to_owned())
    );

    // 5) DEB（通过 dpkg/info/*.list 与 marker 均能识别，且正确映射 amd64 / arm64）
    let mut deb_dpkg = empty_probe(TargetOs::Linux, "x86_64");
    deb_dpkg.dpkg_info_entries = vec!["mm3a-studio:amd64.list".to_owned()];
    let d_deb = detect_install_source_from_probes(&deb_dpkg);
    assert_eq!(d_deb.source, AppUpdateInstallSource::Deb);
    assert!(!d_deb.allows_auto_install);
    assert_eq!(
        d_deb.package_manager_command(Some("v1.0.2")),
        Some("sudo apt install ./MM3A-Studio-v1.0.2-amd64.deb".to_owned())
    );

    let mut deb_arm = empty_probe(TargetOs::Linux, "aarch64");
    deb_arm.linux_install_source_marker = Some("deb".to_owned());
    let d_deb_arm = detect_install_source_from_probes(&deb_arm);
    assert_eq!(d_deb_arm.source, AppUpdateInstallSource::Deb);
    assert_eq!(
        d_deb_arm.package_manager_command(Some("v1.0.2")),
        Some("sudo apt install ./MM3A-Studio-v1.0.2-arm64.deb".to_owned())
    );

    // 6) RPM（marker 或标准 /usr/bin + RPM DB 路径）
    let mut rpm_marker = empty_probe(TargetOs::Linux, "x86_64");
    rpm_marker.linux_install_source_marker = Some("rpm".to_owned());
    let d_rpm = detect_install_source_from_probes(&rpm_marker);
    assert_eq!(d_rpm.source, AppUpdateInstallSource::Rpm);
    assert!(!d_rpm.allows_auto_install);
    assert_eq!(
        d_rpm.package_manager_command(Some("v1.0.2")),
        Some("sudo dnf upgrade ./MM3A-Studio-v1.0.2-x86_64.rpm".to_owned())
    );

    let mut rpm_std = empty_probe(TargetOs::Linux, "aarch64");
    rpm_std.rpm_db_present = true;
    rpm_std.exe_path = Some("/usr/bin/mm3a-studio".to_owned());
    let d_rpm_std = detect_install_source_from_probes(&rpm_std);
    assert_eq!(d_rpm_std.source, AppUpdateInstallSource::Rpm);
    assert_eq!(
        d_rpm_std.package_manager_command(None),
        Some("sudo dnf upgrade ./MM3A-Studio-<tag>-aarch64.rpm".to_owned())
    );

    // 7) 非 AppImage 且未匹配任何包管理器的桌面 Linux 必须关闭自动安装
    let mut linux_raw = empty_probe(TargetOs::Linux, "x86_64");
    linux_raw.exe_path = Some("/home/user/dev/mm3a-studio".to_owned());
    linux_raw.rpm_db_present = true; // 非系统路径不误判 RPM
    let d_raw = detect_install_source_from_probes(&linux_raw);
    assert_eq!(d_raw.source, AppUpdateInstallSource::Direct);
    assert!(!d_raw.allows_auto_install);
    assert_eq!(d_raw.package_manager_command(Some("v1.0.2")), None);
}

#[test]
fn detect_windows_and_mobile_platforms() {
    let win = detect_install_source_from_probes(&empty_probe(TargetOs::Windows, "x86_64"));
    assert_eq!(win.source, AppUpdateInstallSource::Direct);
    assert!(win.allows_auto_install);
    assert_eq!(win.package_manager_command(Some("v1.0.0")), None);

    for mobile_os in [TargetOs::Android, TargetOs::Ios] {
        let mobile = detect_install_source_from_probes(&empty_probe(mobile_os, "aarch64"));
        assert_eq!(mobile.source, AppUpdateInstallSource::Mobile);
        assert!(!mobile.allows_auto_install);
        assert_eq!(mobile.package_manager_command(Some("v1.0.0")), None);
    }
}

#[test]
fn fail_closed_install_guard_allows_direct_and_rejects_package_managers() {
    let mut dmg_probe = empty_probe(TargetOs::Macos, "aarch64");
    dmg_probe.exe_path =
        Some("/Applications/MM3A Studio.app/Contents/MacOS/mm3a-studio".to_owned());
    assert!(
        ensure_in_app_install_allowed(
            &detect_install_source_from_probes(&dmg_probe),
            Some("v1.0.1")
        )
        .is_ok()
    );

    let win = detect_install_source_from_probes(&empty_probe(TargetOs::Windows, "x86_64"));
    assert!(ensure_in_app_install_allowed(&win, Some("v1.0.1")).is_ok());

    let mut appimage = empty_probe(TargetOs::Linux, "x86_64");
    appimage.appimage_env = Some("/tmp/MM3A.AppImage".to_owned());
    assert!(
        ensure_in_app_install_allowed(
            &detect_install_source_from_probes(&appimage),
            Some("v1.0.1")
        )
        .is_ok()
    );

    let pkg_cases = [
        (
            {
                let mut p = empty_probe(TargetOs::Macos, "aarch64");
                p.exe_path =
                    Some("/Applications/MM3A Studio.app/Contents/MacOS/mm3a-studio".to_owned());
                p.homebrew_caskroom_exists = true;
                p
            },
            "homebrew_cask",
            "brew upgrade --cask mm3a-studio",
        ),
        (
            {
                let mut p = empty_probe(TargetOs::Linux, "x86_64");
                p.pacman_local_entries = vec!["mm3a-studio-pre-bin-1.0.0_rc.1-1".to_owned()];
                p
            },
            "pacman",
            "yay -Syu mm3a-studio-pre-bin",
        ),
        (
            {
                let mut p = empty_probe(TargetOs::Linux, "x86_64");
                p.dpkg_info_entries = vec!["mm3a-studio.list".to_owned()];
                p
            },
            "deb",
            "sudo apt install ./MM3A-Studio-v1.0.1-amd64.deb",
        ),
        (
            {
                let mut p = empty_probe(TargetOs::Linux, "x86_64");
                p.linux_install_source_marker = Some("rpm".to_owned());
                p
            },
            "rpm",
            "sudo dnf upgrade ./MM3A-Studio-v1.0.1-x86_64.rpm",
        ),
    ];

    for (probe, expected_source, expected_cmd) in pkg_cases {
        let detected = detect_install_source_from_probes(&probe);
        let err = ensure_in_app_install_allowed(&detected, Some("v1.0.1")).unwrap_err();
        assert_eq!(err.code, ErrorCode::UnsupportedCapability);
        let details = err.details.expect("details must be present");
        assert_eq!(
            details.get("reason").and_then(|v| v.as_str()),
            Some("managed_by_package_manager")
        );
        assert_eq!(
            details.get("installSource").and_then(|v| v.as_str()),
            Some(expected_source)
        );
        assert_eq!(
            details
                .get("packageManagerCommand")
                .and_then(|v| v.as_str()),
            Some(expected_cmd)
        );
    }
}

#[test]
fn fail_closed_install_guard_rejects_non_appimage_linux_and_mobile() {
    let raw_linux = detect_install_source_from_probes(&empty_probe(TargetOs::Linux, "x86_64"));
    let linux_err = ensure_in_app_install_allowed(&raw_linux, Some("v1.0.1")).unwrap_err();
    assert_eq!(linux_err.code, ErrorCode::InvalidArgs);
    assert_eq!(
        linux_err
            .details
            .as_ref()
            .and_then(|v| v.get("reason"))
            .and_then(|v| v.as_str()),
        Some("app_update_unavailable")
    );

    let mobile = detect_install_source_from_probes(&empty_probe(TargetOs::Ios, "aarch64"));
    let mobile_err = ensure_in_app_install_allowed(&mobile, Some("v1.0.1")).unwrap_err();
    assert_eq!(mobile_err.code, ErrorCode::UnsupportedCapability);
    assert_eq!(
        mobile_err
            .details
            .as_ref()
            .and_then(|v| v.get("reason"))
            .and_then(|v| v.as_str()),
        Some("mobile_auto_install_unsupported")
    );
}
