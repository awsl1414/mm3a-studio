use super::*;

#[test]
fn default_theme_is_sakura_sky_with_appearance_mode_system() {
    assert_eq!(StudioTheme::default(), StudioTheme::SakuraSky);
    assert_eq!(AppearanceMode::default(), AppearanceMode::System);
    let prefs = StudioPreferences::default();
    assert_eq!(prefs.theme, StudioTheme::SakuraSky);
    assert_eq!(prefs.appearance_mode, AppearanceMode::System);
    assert_eq!(prefs.active_theme_id, None);
}

#[test]
fn appearance_mode_serializes_kebab_case_and_resolves_schemes() {
    assert_eq!(
        serde_json::to_string(&AppearanceMode::Light).unwrap(),
        "\"light\""
    );
    assert_eq!(
        serde_json::to_string(&AppearanceMode::Dark).unwrap(),
        "\"dark\""
    );
    assert_eq!(
        serde_json::to_string(&AppearanceMode::System).unwrap(),
        "\"system\""
    );
    assert_eq!(AppearanceMode::Light.resolve_scheme("dark"), "light");
    assert_eq!(AppearanceMode::Dark.resolve_scheme("light"), "dark");
    assert_eq!(AppearanceMode::System.resolve_scheme("dark"), "dark");
    assert_eq!(AppearanceMode::System.resolve_scheme("light"), "light");
    assert_eq!(AppearanceMode::System.resolve_scheme(""), "light");
}

#[test]
fn studio_locale_serializes_to_bcp47_and_defaults_backward_compatibly() {
    assert_eq!(
        serde_json::to_string(&StudioLocale::ZhCn).unwrap(),
        "\"zh-CN\""
    );
    assert_eq!(
        serde_json::to_string(&StudioLocale::EnUs).unwrap(),
        "\"en-US\""
    );
    assert_eq!(
        serde_json::from_str::<StudioLocale>("\"zh-CN\"").unwrap(),
        StudioLocale::ZhCn
    );
    assert_eq!(
        serde_json::from_str::<StudioLocale>("\"en-US\"").unwrap(),
        StudioLocale::EnUs
    );

    let legacy_json = r#"{
        "theme": "sakura-sky",
        "follow_system": false,
        "pure_monitor_mode": true,
        "minimize_to_tray": false,
        "launch_at_login": true,
        "auto_reconnect_on_wake": true
    }"#;
    let parsed: StudioPreferences = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(parsed.locale, StudioLocale::ZhCn);
    assert_eq!(parsed.appearance_mode, AppearanceMode::System);
    assert_eq!(parsed.theme, StudioTheme::SakuraSky);
    assert!(parsed.pure_monitor_mode);
    assert_eq!(parsed.active_theme_id, None);
    assert_eq!(parsed.custom_themes, Vec::new());
    assert!(!StudioPreferences::default().popover_pinned);
    assert!(!parsed.popover_pinned);
    assert!(!parsed.popover_auto_hide_on_blur);
    assert_eq!(parsed.notifications, NotificationPreferences::default());
    assert!(parsed.notifications.enabled);
    assert!(parsed.notifications.categories.device_events);
    assert!(parsed.notifications.categories.ota_events);
    assert!(parsed.notifications.categories.automation_and_power);
    assert!(parsed.notifications.categories.care_greetings);
    assert!(parsed.notifications.categories.tray_hints);
    assert!(!parsed.notifications.tray_minimize_hint_shown);
    assert_eq!(parsed.notifications.last_greeting_notice_key, None);
    assert_eq!(parsed.ambient_effect, AmbientVisualEffect::Off);
    assert_eq!(
        parsed.ambient_effect_intensity,
        AmbientEffectIntensity::Balanced
    );
    assert!(parsed.festive_easter_eggs_enabled);
    assert_eq!(parsed.glass_mode, GlassSurfaceMode::Liquid);
    assert_eq!(parsed.glass_intensity, GlassIntensity::Balanced);

    let en_prefs = StudioPreferences {
        locale: StudioLocale::EnUs,
        ..StudioPreferences::default()
    };
    let encoded = serde_json::to_string(&en_prefs).unwrap();
    assert!(encoded.contains("\"locale\":\"en-US\""));
    let decoded: StudioPreferences = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, en_prefs);
}

fn sample_tokens() -> CustomThemeTokens {
    CustomThemeTokens {
        bg: "#0b0e17".to_owned(),
        surface: "#121726".to_owned(),
        panel: "#181f33".to_owned(),
        elevated: "#222b45".to_owned(),
        border: "#2c3756".to_owned(),
        ink: "#eef2ff".to_owned(),
        muted: "#98a6c7".to_owned(),
        accent_cyan: "#38bdf8".to_owned(),
        accent_rose: "#f472b6".to_owned(),
        accent_amber: "#f59e0b".to_owned(),
    }
}

fn sample_light_tokens() -> CustomThemeTokens {
    CustomThemeTokens {
        bg: "#f1f4f9".to_owned(),
        surface: "#eef2f7".to_owned(),
        panel: "#ffffff".to_owned(),
        elevated: "#e2e8f2".to_owned(),
        border: "#cfd8e6".to_owned(),
        ink: "#0f172a".to_owned(),
        muted: "#475569".to_owned(),
        accent_cyan: "#155eef".to_owned(),
        accent_rose: "#0284c7".to_owned(),
        accent_amber: "#d97706".to_owned(),
    }
}

fn sample_variants() -> CustomThemeVariants {
    CustomThemeVariants {
        light: sample_light_tokens(),
        dark: sample_tokens(),
    }
}

#[test]
fn hex_color_and_custom_theme_validation_rejects_css_injection_and_untrimmed_ids() {
    assert!(is_valid_hex_color("#00ffAA"));
    assert!(is_valid_hex_color("#123456"));
    assert!(!is_valid_hex_color("123456"));
    assert!(!is_valid_hex_color("#fff"));
    assert!(!is_valid_hex_color("#123456; background: red"));
    assert!(!is_valid_hex_color("#GGGGGG"));

    let valid = CustomThemeDefinition {
        id: "custom-midnight-blue".to_owned(),
        name: "午夜蓝".to_owned(),
        variants: sample_variants(),
    };
    assert!(valid.validate().is_ok());

    let mut untrimmed_id = valid.clone();
    untrimmed_id.id = " custom-midnight-blue ".to_owned();
    assert!(untrimmed_id.validate().is_err());

    let mut reserved = valid.clone();
    reserved.id = "starlight-monitor".to_owned();
    assert!(reserved.validate().is_err());

    let mut bad_name = valid.clone();
    bad_name.name = "   ".to_owned();
    assert!(bad_name.validate().is_err());

    let mut too_long_name = valid.clone();
    too_long_name.name = "a".repeat(33);
    assert!(too_long_name.validate().is_err());

    let mut bad_token = valid.clone();
    bad_token.variants.dark.accent_cyan = "url(javascript:alert(1))".to_owned();
    assert!(bad_token.validate().is_err());

    let mut bad_light_token = valid;
    bad_light_token.variants.light.bg = "javascript:alert(1)".to_owned();
    assert!(bad_light_token.validate().is_err());
}

#[test]
fn custom_themes_and_popover_prefs_roundtrip_serde_and_migrate_single_variant() {
    let prefs = StudioPreferences {
        appearance_mode: AppearanceMode::Dark,
        active_theme_id: Some("custom-nord".to_owned()),
        custom_themes: vec![CustomThemeDefinition {
            id: "custom-nord".to_owned(),
            name: "Nord Studio".to_owned(),
            variants: sample_variants(),
        }],
        popover_pinned: true,
        popover_auto_hide_on_blur: true,
        ..StudioPreferences::default()
    };
    let encoded = serde_json::to_string(&prefs).unwrap();
    assert!(encoded.contains("\"appearance_mode\":\"dark\""));
    assert!(encoded.contains("\"accentCyan\":\"#38bdf8\""));
    assert!(encoded.contains("\"variants\":{\"light\":"));
    let decoded: StudioPreferences = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, prefs);

    let legacy_single = r##"{
        "id": "custom-old",
        "name": "旧版暗色",
        "baseScheme": "dark",
        "tokens": {
            "bg": "#0b0e17",
            "surface": "#121726",
            "panel": "#181f33",
            "elevated": "#222b45",
            "border": "#2c3756",
            "ink": "#eef2ff",
            "muted": "#98a6c7",
            "accentCyan": "#38bdf8",
            "accentRose": "#f472b6",
            "accentAmber": "#f59e0b"
        }
    }"##;
    let migrated: CustomThemeDefinition = serde_json::from_str(legacy_single).unwrap();
    assert!(migrated.validate().is_ok());
    assert_eq!(migrated.variants.dark.bg, "#0b0e17");
    assert_eq!(migrated.variants.light.accent_cyan, "#38bdf8");
}

#[test]
fn notification_preferences_partial_json_and_roundtrip_backward_compatible() {
    let partial_json = r#"{"enabled":false,"categories":{"careGreetings":false}}"#;
    let parsed: NotificationPreferences = serde_json::from_str(partial_json).unwrap();
    assert!(!parsed.enabled);
    assert!(parsed.categories.device_events);
    assert!(parsed.categories.ota_events);
    assert!(parsed.categories.automation_and_power);
    assert!(!parsed.categories.care_greetings);
    assert!(parsed.categories.tray_hints);
    assert!(!parsed.tray_minimize_hint_shown);
    assert_eq!(parsed.last_greeting_notice_key, None);

    let full = NotificationPreferences {
        enabled: true,
        categories: NotificationCategoryPreferences {
            device_events: true,
            ota_events: true,
            automation_and_power: false,
            care_greetings: true,
            tray_hints: false,
        },
        tray_minimize_hint_shown: true,
        last_greeting_notice_key: Some("2026-12-30:late-night".to_owned()),
    };
    let encoded = serde_json::to_string(&full).unwrap();
    assert!(encoded.contains("\"trayMinimizeHintShown\":true"));
    assert!(encoded.contains("\"lastGreetingNoticeKey\":\"2026-12-30:late-night\""));
    let decoded: NotificationPreferences = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, full);
}

#[test]
fn ambient_visual_effect_and_intensity_roundtrip_kebab_case() {
    let cases = [
        (AmbientVisualEffect::Off, "\"off\""),
        (AmbientVisualEffect::Snowfall, "\"snowfall\""),
        (AmbientVisualEffect::SakuraPetals, "\"sakura-petals\""),
        (AmbientVisualEffect::StarlightAurora, "\"starlight-aurora\""),
        (
            AmbientVisualEffect::SoundwaveFireflies,
            "\"soundwave-fireflies\"",
        ),
        (AmbientVisualEffect::FestiveSeasonal, "\"festive-seasonal\""),
    ];
    for (variant, expected) in cases {
        assert_eq!(serde_json::to_string(&variant).unwrap(), expected);
        assert_eq!(
            serde_json::from_str::<AmbientVisualEffect>(expected).unwrap(),
            variant
        );
    }

    let intensity_cases = [
        (AmbientEffectIntensity::Subtle, "\"subtle\""),
        (AmbientEffectIntensity::Balanced, "\"balanced\""),
        (AmbientEffectIntensity::Vivid, "\"vivid\""),
    ];
    for (variant, expected) in intensity_cases {
        assert_eq!(serde_json::to_string(&variant).unwrap(), expected);
        assert_eq!(
            serde_json::from_str::<AmbientEffectIntensity>(expected).unwrap(),
            variant
        );
    }

    let prefs = StudioPreferences {
        ambient_effect: AmbientVisualEffect::SakuraPetals,
        ambient_effect_intensity: AmbientEffectIntensity::Vivid,
        festive_easter_eggs_enabled: false,
        glass_mode: GlassSurfaceMode::Frosted,
        glass_intensity: GlassIntensity::Subtle,
        ..StudioPreferences::default()
    };
    let encoded = serde_json::to_string(&prefs).unwrap();
    assert!(encoded.contains("\"glass_mode\":\"frosted\""));
    assert!(encoded.contains("\"glass_intensity\":\"subtle\""));
    let decoded: StudioPreferences = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, prefs);
}

#[test]
fn app_update_preferences_defaults_serialization_and_backward_compat() {
    assert!(default_include_prereleases_for_version("0.1.0"));
    assert!(default_include_prereleases_for_version("v0.9.3"));
    assert!(default_include_prereleases_for_version("1.0.0-rc.1"));
    assert!(!default_include_prereleases_for_version("1.0.0"));
    assert!(!default_include_prereleases_for_version("v2.3.4"));

    let defaults = AppUpdatePreferences::default();
    assert!(defaults.auto_check_on_startup);
    assert_eq!(
        defaults.include_prereleases,
        default_include_prereleases_for_version(env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(defaults.skipped_version, None);

    let partial: AppUpdatePreferences = serde_json::from_str("{}").unwrap();
    assert_eq!(partial, defaults);

    let custom = AppUpdatePreferences {
        auto_check_on_startup: false,
        include_prereleases: false,
        skipped_version: Some("0.2.0".to_owned()),
    };
    let encoded = serde_json::to_string(&custom).unwrap();
    assert!(encoded.contains("\"autoCheckOnStartup\":false"));
    assert!(encoded.contains("\"includePrereleases\":false"));
    assert!(encoded.contains("\"skippedVersion\":\"0.2.0\""));
    let decoded: AppUpdatePreferences = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, custom);

    let legacy_json = r#"{
        "theme": "sakura-sky",
        "pure_monitor_mode": false,
        "minimize_to_tray": true,
        "launch_at_login": false,
        "auto_reconnect_on_wake": true
    }"#;
    let parsed: StudioPreferences = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(parsed.app_update, AppUpdatePreferences::default());
}
