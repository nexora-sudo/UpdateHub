//! End-to-end integration tests for UpdateHub covering detection, version comparison,
//! WinGet integration, SQLite persistence, update history, settings round-trip, and error handling.

use chrono::{Duration, Utc};
use std::collections::HashSet;
use tempfile::tempdir;
use updatehub::core::models::{
    AppSettings, AppSource, CustomSourceConfig, ThemeMode, UpdateOutcome,
};
use updatehub::core::scanner::{merge_detections, run_full_scan};
use updatehub::core::updater::verify_upgrade_outcome;
use updatehub::core::version::{compare_versions, is_newer_version};
use updatehub::database::Database;
use updatehub::integrations::custom::CustomUpdateCandidate;
use updatehub::integrations::registry::{RegistryAppEntry, scan_installed_registry_apps};
use updatehub::integrations::winget::{
    self, WinGetError, WinGetListEntry, WinGetUpgradeEntry, classify_winget_failure,
    parse_winget_list_output, parse_winget_upgrade_output,
};
use updatehub::self_update::github::{
    GitHubAssetDto, GitHubReleaseDto, parse_sha256_manifest, select_best_release,
};
use updatehub::self_update::installer::{compute_file_sha256, verify_and_extract_artifact};
use updatehub::self_update::{
    SelfUpdateChannel, SelfUpdateState, parse_update_log, validate_github_repo,
};
use updatehub::services::scheduler::compute_next_auto_scan;
use updatehub::utils::i18n::{I18n, Language};
use updatehub::utils::security::{
    is_portable_or_temp_path, parse_safe_uninstall_command, validate_https_url, validate_package_id,
};

#[test]
fn end_to_end_database_persistence_across_reopen() {
    let dir = tempdir().expect("create temp dir");
    let db_path = dir.path().join("updatehub.db");

    let settings = AppSettings {
        theme: ThemeMode::Light,
        language: Language::EnUs,
        auto_check_enabled: false,
        check_interval_minutes: 360,
        batch_max_concurrency: 2,
        notifications_enabled: false,
        custom_sources: vec![CustomSourceConfig {
            name: "InternalFeed".to_string(),
            manifest_url: "https://updates.example.org/feed.json".to_string(),
            enabled: true,
        }],
        ..Default::default()
    };

    {
        let db = Database::open(&db_path).expect("open db first time");
        db.save_settings(&settings).expect("save settings");

        let now = Utc::now();
        let reg = vec![RegistryAppEntry {
            reg_key_name: "{ABCDEF01-2345-6789-ABCD-EF0123456789}".to_string(),
            display_name: "7-Zip 24.08 (x64)".to_string(),
            display_version: "24.08".to_string(),
            publisher: Some("Igor Pavlov".to_string()),
            install_location: Some("C:\\Program Files\\7-Zip".to_string()),
            uninstall_string: Some(
                "MsiExec.exe /I{ABCDEF01-2345-6789-ABCD-EF0123456789}".to_string(),
            ),
            quiet_uninstall_string: None,
            source: AppSource::RegistryMachine,
        }];
        let wg_list = vec![WinGetListEntry {
            name: "7-Zip 24.08 (x64)".to_string(),
            id: "7zip.7zip".to_string(),
            version: "24.08".to_string(),
            available: Some("24.09".to_string()),
            source: Some("winget".to_string()),
        }];
        let wg_upg = vec![WinGetUpgradeEntry {
            name: "7-Zip 24.08 (x64)".to_string(),
            id: "7zip.7zip".to_string(),
            installed_version: "24.08".to_string(),
            available_version: "24.09".to_string(),
            source: "winget".to_string(),
        }];

        let (apps, updates) = merge_detections(&reg, &wg_list, &wg_upg, &[], &HashSet::new(), now);
        assert_eq!(apps.len(), 1);
        assert_eq!(updates.len(), 1);

        db.replace_scan_snapshot(&apps, &updates)
            .expect("persist snapshot");
        db.record_scan_history(
            now - Duration::seconds(4),
            now,
            apps.len(),
            updates.len(),
            true,
            "completed",
            None,
        )
        .expect("record scan history");
        db.record_update_history(
            &apps[0].id,
            &apps[0].name,
            "7zip.7zip",
            "24.08",
            "24.09",
            UpdateOutcome::Success,
            &AppSource::WinGet,
            None,
            Some(0),
            Some("Successfully installed"),
        )
        .expect("record update history");
    }

    // Reopen database from disk to verify true cross-restart persistence
    let reopened = Database::open(&db_path).expect("reopen db");
    let loaded_settings = reopened.load_settings().expect("load settings");
    assert_eq!(loaded_settings.theme, ThemeMode::Light);
    assert_eq!(loaded_settings.language, Language::EnUs);
    assert!(!loaded_settings.auto_check_enabled);
    assert_eq!(loaded_settings.check_interval_minutes, 360);
    assert_eq!(loaded_settings.batch_max_concurrency, 2);
    assert_eq!(loaded_settings.custom_sources.len(), 1);

    assert_eq!(reopened.list_applications().expect("apps").len(), 1);
    assert_eq!(reopened.list_updates().expect("updates").len(), 1);
    assert_eq!(reopened.list_update_history(10).expect("history").len(), 1);
    assert_eq!(reopened.list_scan_history(10).expect("scans").len(), 1);
    assert!(reopened.last_scan_time().expect("last scan").is_some());

    // Switch to Simplified Chinese (zh-CN), save, close, and reopen to verify persistence
    let mut zh_settings = loaded_settings;
    zh_settings.language = Language::ZhCn;
    reopened
        .save_settings(&zh_settings)
        .expect("save zh-CN settings");
    drop(reopened);

    let reopened_zh = Database::open(&db_path).expect("reopen db for zh-CN");
    let loaded_zh = reopened_zh.load_settings().expect("load zh-CN settings");
    assert_eq!(loaded_zh.language, Language::ZhCn);
}

#[test]
fn detects_updates_from_custom_metadata_without_duplicating_winget() {
    let now = Utc::now();
    let wg_list = vec![WinGetListEntry {
        name: "MyTool".to_string(),
        id: "Vendor.MyTool".to_string(),
        version: "1.0.0".to_string(),
        available: None,
        source: Some("winget".to_string()),
    }];
    let custom = vec![CustomUpdateCandidate {
        source_name: "VendorFeed".to_string(),
        package_id: "Vendor.MyTool".to_string(),
        name: "MyTool".to_string(),
        latest_version: "1.2.0".to_string(),
    }];

    let (apps, updates) = merge_detections(&[], &wg_list, &[], &custom, &HashSet::new(), now);
    assert_eq!(apps.len(), 1);
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].available_version, "1.2.0");
    assert_eq!(
        updates[0].source,
        AppSource::Custom("VendorFeed".to_string())
    );
}

#[test]
fn security_and_error_handling_boundaries() {
    // Reject unsafe package IDs, non-HTTPS URLs, portable paths, and shell-based uninstall commands
    assert!(validate_package_id("Microsoft.PowerToys").is_ok());
    assert!(validate_package_id("Bad;Id").is_err());
    assert!(validate_package_id("../escape").is_err());

    assert!(validate_https_url("https://example.com/manifest.json").is_ok());
    assert!(validate_https_url("http://example.com/manifest.json").is_err());

    assert!(is_portable_or_temp_path(
        "C:\\Users\\Alice\\Downloads\\Tool\\app.exe"
    ));
    assert!(is_portable_or_temp_path(
        "D:\\PortableApps\\FirefoxPortable"
    ));
    assert!(!is_portable_or_temp_path(
        "C:\\Program Files\\Mozilla Firefox"
    ));

    assert!(parse_safe_uninstall_command("powershell.exe -Command Remove-Item").is_none());
    assert!(parse_safe_uninstall_command("cmd.exe /C rd /s /q foo").is_none());

    // Error classification for all required WinGet failure modes
    let i18n_pt = I18n::new(Language::PtBr);
    let i18n_en = I18n::new(Language::EnUs);

    let err_not_found = classify_winget_failure(Some(0x8A15_0014_u32 as i32), "Acme.App", "");
    assert!(matches!(err_not_found, WinGetError::PackageNotFound(_)));
    assert!(!err_not_found.user_message(i18n_pt).is_empty());
    assert!(!err_not_found.user_message(i18n_en).is_empty());

    let err_net =
        classify_winget_failure(Some(0x8A15_0061_u32 as i32), "Acme.App", "Network timeout");
    assert!(matches!(err_net, WinGetError::NetworkFailure(_)));

    let err_incompat = classify_winget_failure(Some(0x8A15_0011_u32 as i32), "Acme.App", "");
    assert!(matches!(err_incompat, WinGetError::IncompatiblePackage(_)));

    let err_uac = classify_winget_failure(Some(740), "Acme.App", "Requires elevation");
    assert!(matches!(err_uac, WinGetError::ElevationRequired(_)));
}

#[test]
fn version_comparison_and_scheduler_behavior() {
    assert!(is_newer_version("1.0.0-beta.1", "1.0.0"));
    assert!(is_newer_version("< 3.14.7", "3.15.0"));
    assert_eq!(
        compare_versions("2.4.0.0", "2.4"),
        std::cmp::Ordering::Equal
    );

    let now = Utc::now();
    let mut settings = AppSettings {
        auto_check_enabled: true,
        check_interval_minutes: 120,
        ..Default::default()
    };
    let next = compute_next_auto_scan(&settings, Some(now), now).expect("next scan");
    assert_eq!(next, now + Duration::minutes(120));

    settings.auto_check_enabled = false;
    assert!(compute_next_auto_scan(&settings, Some(now), now).is_none());
}

#[test]
fn winget_parser_handles_mixed_locale_and_post_verification() {
    let list_raw = "Nome                         ID                           Versão        Disponível  Origem\n\
-----------------------------------------------------------------------------------------------\n\
Visual Studio Code           Microsoft.VisualStudioCode   1.96.0        1.97.2      winget\n\
Bloco de notas do Windows    MSIX\\Microsoft.Notepad_11.2  11.2.0.0\n";
    let list = parse_winget_list_output(list_raw);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, "Microsoft.VisualStudioCode");
    assert_eq!(list[0].available.as_deref(), Some("1.97.2"));

    let upg_raw = "Name                         Id                           Version       Available   Source\n\
-----------------------------------------------------------------------------------------------\n\
Visual Studio Code           Microsoft.VisualStudioCode   1.96.0        1.97.2      winget\n\
1 upgrades available.\n";
    let upgs = parse_winget_upgrade_output(upg_raw);
    assert_eq!(upgs.len(), 1);
    assert_eq!(upgs[0].available_version, "1.97.2");

    let verified = WinGetListEntry {
        name: "Visual Studio Code".to_string(),
        id: "Microsoft.VisualStudioCode".to_string(),
        version: "1.97.2".to_string(),
        available: None,
        source: Some("winget".to_string()),
    };
    let (ok, new_ver, _) = verify_upgrade_outcome(
        "1.96.0",
        "1.97.2",
        Some(&verified),
        false,
        I18n::new(Language::EnUs),
    );
    assert!(ok);
    assert_eq!(new_ver, "1.97.2");
}

#[tokio::test]
async fn live_windows_read_only_scan_populates_sqlite() {
    // Non-destructive live integration test on Windows: reads Registry + WinGet into an isolated in-memory DB.
    let reg_apps = scan_installed_registry_apps().expect("scan Windows registry");
    assert!(
        !reg_apps.is_empty(),
        "Expected at least one installed Windows application from Registry"
    );

    let wg_status = winget::check_availability().await;
    let db = Database::open_in_memory().expect("open in-memory db");
    let scan = run_full_scan(&db, &[], I18n::new(Language::PtBr))
        .await
        .expect("run full live scan");

    assert_eq!(scan.winget_status.available, wg_status.available);
    assert!(!scan.applications.is_empty());

    // Confirm scan snapshot and scan history were persisted cleanly in SQLite
    let db_apps = db.list_applications().expect("read persisted apps");
    assert_eq!(db_apps.len(), scan.applications.len());
    let scans = db.list_scan_history(5).expect("read scan history");
    assert_eq!(scans.len(), 1);
    assert_eq!(scans[0].apps_detected, scan.applications.len());

    // Verify no duplicate internal application IDs exist
    let unique_ids: HashSet<&str> = db_apps.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(
        unique_ids.len(),
        db_apps.len(),
        "Duplicate application IDs found!"
    );
}

#[test]
fn self_updater_uses_1_2_0_experimental_and_github_repo() {
    assert_eq!(updatehub::APP_VERSION, "1.2.0-experimental");
    assert_eq!(
        updatehub::self_update::DEFAULT_SELF_UPDATE_REPO,
        "nexora-sudo/UpdateHub"
    );
    assert_eq!(
        AppSettings::default().self_update_channel,
        SelfUpdateChannel::Experimental
    );

    let i18n = I18n::new(Language::PtBr);
    let releases = vec![
        GitHubReleaseDto {
            tag_name: "v1.2.1-beta.1".to_string(),
            name: Some("UpdateHub 1.2.1 Experimental".to_string()),
            body: Some(
                "## Novidades\n- Melhorias implementadas.\n- Correções realizadas.\n- Novos recursos adicionados.\n- Otimizações de desempenho."
                    .to_string(),
            ),
            draft: false,
            prerelease: true,
            published_at: Some("2026-12-17T01:00:00Z".to_string()),
            html_url: "https://github.com/nexora-sudo/UpdateHub/releases/tag/v1.2.1-beta.1"
                .to_string(),
            assets: vec![
                GitHubAssetDto {
                    name: "UpdateHub-v1.2.1-beta.1-windows-x64.zip".to_string(),
                    browser_download_url: "https://github.com/nexora-sudo/UpdateHub/releases/download/v1.2.1-beta.1/UpdateHub-v1.2.1-beta.1-windows-x64.zip".to_string(),
                    size: 15_400_000,
                },
                GitHubAssetDto {
                    name: "SHA256SUMS.txt".to_string(),
                    browser_download_url: "https://github.com/nexora-sudo/UpdateHub/releases/download/v1.2.1-beta.1/SHA256SUMS.txt".to_string(),
                    size: 120,
                },
            ],
        },
        GitHubReleaseDto {
            tag_name: "v1.2.0-experimental".to_string(),
            name: Some("UpdateHub 1.2.0 Experimental".to_string()),
            body: Some("- Experimental release".to_string()),
            draft: false,
            prerelease: false,
            published_at: None,
            html_url: "https://github.com/nexora-sudo/UpdateHub/releases/tag/v1.2.0-experimental".to_string(),
            assets: vec![],
        },
    ];

    // Stable channel stays UpToDate on 1.2.0-experimental when only a pre-release exists
    let stable_check = select_best_release(
        &releases,
        updatehub::APP_VERSION,
        SelfUpdateChannel::Stable,
        i18n,
    );
    assert!(stable_check.is_none());

    // Experimental channel detects pre-release immediately with parsed UPDATE LOG
    let exp_release = select_best_release(
        &releases,
        updatehub::APP_VERSION,
        SelfUpdateChannel::Experimental,
        i18n,
    )
    .expect("Experimental channel must detect 1.2.1 pre-release");
    assert_eq!(exp_release.version, "1.2.1-beta.1");
    assert!(exp_release.is_prerelease);
    assert_eq!(
        exp_release.changelog,
        vec![
            "Melhorias implementadas.",
            "Correções realizadas.",
            "Novos recursos adicionados.",
            "Otimizações de desempenho.",
        ]
    );

    // State machine & settings persistence are completely independent from third-party `Updates` table
    let state = SelfUpdateState::UpdateAvailable {
        release: exp_release,
        checked_at: Utc::now(),
    };
    assert_eq!(
        state.available_release().map(|r| r.version.as_str()),
        Some("1.2.1-beta.1")
    );

    let db = Database::open_in_memory().expect("in-memory db");
    // Verify legacy placeholder repo migrates cleanly to nexora-sudo/UpdateHub
    let legacy_settings = AppSettings {
        self_update_repo: "updatehub-rs/updatehub".to_string(),
        ..Default::default()
    };
    db.save_settings(&legacy_settings)
        .expect("save legacy settings");
    let migrated = db.load_settings().expect("reload migrated settings");
    assert_eq!(migrated.self_update_repo, "nexora-sudo/UpdateHub");

    let settings = AppSettings {
        self_update_channel: SelfUpdateChannel::Experimental,
        self_update_repo: validate_github_repo("nexora-sudo/UpdateHub").expect("valid repo"),
        ..Default::default()
    };
    db.save_settings(&settings)
        .expect("save self-update settings");
    let reloaded = db.load_settings().expect("reload settings");
    assert_eq!(
        reloaded.self_update_channel,
        SelfUpdateChannel::Experimental
    );
    assert_eq!(reloaded.self_update_repo, "nexora-sudo/UpdateHub");

    // Simulated release carries `is_simulated = true` across all 3 languages (enables live zh-CN re-translation)
    for lang in Language::ALL {
        let sim = updatehub::self_update::simulated_experimental_release(I18n::new(lang));
        assert!(sim.is_simulated);
        assert!(sim.is_prerelease);
    }
    // Confirm third-party Updates table remains untouched (strict separation)
    assert!(db.list_updates().expect("third-party updates").is_empty());

    // Verify UPDATE LOG fallback and SHA-256 manifest + artifact validation with 0.1.1 test package
    assert!(!parse_update_log("", i18n).is_empty());
    let dir = tempdir().expect("tempdir");
    let exe_path = dir.path().join("updatehub.exe");
    std::fs::write(&exe_path, b"MZ\x90\x00UPDATEHUB_0_1_1_BINARY").expect("write test exe");
    let hash = compute_file_sha256(&exe_path).expect("compute sha256");
    let manifest = format!("{hash}  updatehub.exe\n");
    let parsed_hash = parse_sha256_manifest(&manifest, "updatehub.exe").expect("parse sha256sums");
    assert_eq!(parsed_hash, hash);

    let stage_dir = dir.path().join("staged");
    std::fs::create_dir_all(&stage_dir).expect("mkdir");
    let (staged_exe, verified) =
        verify_and_extract_artifact(&exe_path, &stage_dir, "updatehub.exe", Some(&parsed_hash))
            .expect("verify integrity");
    assert_eq!(verified, hash);
    assert!(staged_exe.is_file());
}

#[test]
fn motion_engine_handles_page_transitions_modals_reduced_motion_and_gpu_uniforms() {
    use updatehub::ui::components::sidebar::NavPage;
    use updatehub::ui::motion::{AnimationManager, BackdropUniforms};
    use updatehub::ui::theme::Palette;

    // 1. Standard motion: page transitions, modals, toasts animate smoothly and settle cleanly
    let mut mgr = AnimationManager::new(true, false);
    let ctx = egui::Context::default();

    // Trigger page transition Overview -> Updates, open modal, show toast
    let toast = (true, "Saved".to_string());
    mgr.begin_frame(
        &ctx,
        NavPage::Updates,
        true,
        false,
        true,
        false,
        Some(&toast),
        true,
    );
    assert!(mgr.page.is_active());
    assert!(mgr.page.slide_x() > 0.0);
    assert!(mgr.self_update_modal.is_mounted());
    assert!(mgr.toast_presence.is_mounted());
    assert!(mgr.has_active_animations());

    // Step enough frames for transitions & ambient settle window (~3s simulated) to reach idle
    for _ in 0..240 {
        mgr.dt = 1.0 / 60.0;
        mgr.page.update(NavPage::Updates, mgr.dt, false);
        mgr.self_update_modal.update(true, mgr.dt, false);
        mgr.toast_presence.update(false, mgr.dt, false);
        mgr.update_banner_presence.update(true, mgr.dt, false);
    }
    assert!(!mgr.page.is_active());
    assert!((mgr.page.opacity() - 1.0).abs() < 1e-4);
    assert!((mgr.page.slide_x() - 0.0).abs() < 1e-4);
    assert!((mgr.self_update_modal.opacity() - 1.0).abs() < 1e-4);
    assert!(!mgr.toast_presence.is_mounted());

    // 2. Reduced motion mode snaps instantaneously without active continuous animations
    let mut reduced_mgr = AnimationManager::new(false, true);
    reduced_mgr.begin_frame(
        &ctx,
        NavPage::Settings,
        true,
        false,
        true,
        false,
        None,
        false,
    );
    assert!(!reduced_mgr.page.is_active());
    assert!((reduced_mgr.page.opacity() - 1.0).abs() < 1e-4);
    assert!((reduced_mgr.self_update_modal.opacity() - 1.0).abs() < 1e-4);
    assert!(!reduced_mgr.has_active_animations());

    // 3. WGSL GPU backdrop uniform encoding works for both Dark & Light themes and sRGB/linear
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 720.0));
    let dark_u =
        BackdropUniforms::from_palette(Palette::DARK, 2.0, 1.0, 0.5, 0.2, [0.5, 0.5], rect, false);
    let light_u =
        BackdropUniforms::from_palette(Palette::LIGHT, 2.0, 0.0, 0.0, 0.0, [0.2, 0.8], rect, true);
    assert_eq!(dark_u.to_wgsl_bytes(false).len(), 80);
    assert_eq!(light_u.to_wgsl_bytes(true).len(), 80);
    assert_eq!(light_u.particle_intensity, 0.0);
    assert!(dark_u.particle_intensity > 0.5);
}

#[test]
fn performance_settings_presets_persistence_and_motion_effects() {
    use updatehub::core::models::{PerformanceMode, PerformanceSettings};
    use updatehub::ui::components::sidebar::NavPage;
    use updatehub::ui::motion::{AnimationManager, BackdropUniforms, animate_hover_and_press};
    use updatehub::ui::theme::Palette;

    // 1. Version remains strictly 1.2.0-experimental
    assert_eq!(updatehub::APP_VERSION, "1.2.0-experimental");

    // 2. Presets and automatic mode detection
    let full = PerformanceSettings::default();
    assert_eq!(full, PerformanceSettings::full());
    assert_eq!(full.detected_mode(), PerformanceMode::Full);

    let balanced = PerformanceSettings::balanced();
    assert_eq!(balanced.detected_mode(), PerformanceMode::Balanced);
    assert!(balanced.gpu_backdrop);
    assert!(!balanced.background_particles);
    assert!(!balanced.pointer_ambient_light);
    assert!(balanced.page_transitions);
    assert!(balanced.widget_microinteractions);
    assert!(!balanced.card_elevation_shadows);
    assert!(balanced.activity_animations);

    let perf = PerformanceSettings::performance();
    assert_eq!(perf.detected_mode(), PerformanceMode::Performance);
    assert!(!perf.gpu_backdrop);
    assert!(!perf.page_transitions);
    assert!(!perf.widget_microinteractions);
    assert!(!perf.card_elevation_shadows);
    assert!(!perf.activity_animations);

    // Independent toggle produces Custom mode
    let mut custom = full;
    custom.background_particles = false;
    assert_eq!(custom.detected_mode(), PerformanceMode::Custom);

    // Effective normalization: disabling gpu_backdrop plus all non-GPU toggles resolves to Performance
    let effectively_perf = PerformanceSettings {
        gpu_backdrop: false,
        background_particles: true,
        pointer_ambient_light: true,
        page_transitions: false,
        widget_microinteractions: false,
        card_elevation_shadows: false,
        activity_animations: false,
    };
    assert!(!effectively_perf.effective_particles());
    assert!(!effectively_perf.effective_pointer_light());
    assert_eq!(
        effectively_perf.detected_mode(),
        PerformanceMode::Performance
    );

    // 3. Cross-restart SQLite persistence for presets & custom combinations
    let dir = tempdir().expect("temp dir");
    let db_path = dir.path().join("perf_settings.db");
    let custom_combo = PerformanceSettings {
        gpu_backdrop: true,
        background_particles: false,
        pointer_ambient_light: true,
        page_transitions: false,
        widget_microinteractions: true,
        card_elevation_shadows: false,
        activity_animations: false,
    };
    {
        let db = Database::open(&db_path).expect("open db");
        let settings = AppSettings {
            performance: custom_combo,
            ..Default::default()
        };
        db.save_settings(&settings).expect("save custom perf");
    }
    {
        let reopened = Database::open(&db_path).expect("reopen db");
        let loaded = reopened.load_settings().expect("load custom perf");
        assert_eq!(loaded.performance, custom_combo);
        assert_eq!(loaded.performance.detected_mode(), PerformanceMode::Custom);

        let perf_settings = AppSettings {
            performance: PerformanceSettings::performance(),
            ..loaded
        };
        reopened
            .save_settings(&perf_settings)
            .expect("save performance preset");
    }
    {
        let reopened = Database::open(&db_path).expect("reopen db second time");
        let loaded = reopened.load_settings().expect("load performance preset");
        assert_eq!(loaded.performance, PerformanceSettings::performance());
        assert_eq!(
            loaded.performance.detected_mode(),
            PerformanceMode::Performance
        );
    }

    // 4. Real runtime effect in AnimationManager & WGSL uniform encoding
    let ctx = egui::Context::default();
    let mut mgr = AnimationManager::with_performance(true, false, balanced);
    assert!(mgr.should_render_gpu_backdrop());
    assert_eq!(mgr.effective_particle_intensity(), 0.0);
    assert_eq!(mgr.effective_pointer_light_intensity(), 0.0);
    assert!(!mgr.effective_card_shadows());
    assert!(mgr.effective_page_transitions());
    assert!(mgr.effective_microinteractions());

    // Immediately switch to Performance mode at runtime: all heavy effects turn off without restart
    mgr.set_performance(PerformanceSettings::performance(), &ctx);
    mgr.begin_frame_borrowed(&ctx, NavPage::Settings, true, true, true, false, None, true);
    assert!(!mgr.should_render_gpu_backdrop());
    assert!(!mgr.page.is_active());
    assert!((mgr.page.opacity() - 1.0).abs() < 1e-4);
    assert!((mgr.self_update_modal.opacity() - 1.0).abs() < 1e-4);
    assert!(!mgr.has_active_animations());

    // Microinteractions off snaps hover/press cleanly
    let (h, p) = animate_hover_and_press(&ctx, egui::Id::unique("perf_btn"), true, false);
    assert_eq!(h, 1.0);
    assert_eq!(p, 0.0);

    // WGSL uniform serialization reflects independent particle/pointer/orb toggles
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 720.0));
    let u_balanced =
        BackdropUniforms::from_palette(Palette::DARK, 3.5, 1.0, 0.0, 0.0, [0.5, 0.5], rect, false)
            .with_effects(0.0, 0.0, false);
    let bytes = u_balanced.to_wgsl_bytes(false);
    assert_eq!(bytes.len(), 80);
    let orb_motion = f32::from_le_bytes(bytes[44..48].try_into().unwrap());
    let particle_w = f32::from_le_bytes(bytes[60..64].try_into().unwrap());
    let pointer_w = f32::from_le_bytes(bytes[76..80].try_into().unwrap());
    assert_eq!(orb_motion, 0.0);
    assert_eq!(particle_w, 0.0);
    assert_eq!(pointer_w, 0.0);
}
