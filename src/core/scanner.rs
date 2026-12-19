//! Unified application detection and deduplication engine.
//!
//! Combines Windows Registry Uninstall hives, WinGet (`list` + `upgrade`), and optional
//! HTTPS custom metadata feeds into a single deduplicated inventory with stable internal IDs.

use crate::core::models::{
    AppCategory, AppSource, Application, AvailableUpdate, CustomSourceConfig, WinGetStatus,
};
use crate::core::version::is_newer_version;
use crate::database::Database;
use crate::integrations::custom::{CustomUpdateCandidate, fetch_custom_source_metadata};
use crate::integrations::registry::{RegistryAppEntry, scan_installed_registry_apps};
use crate::integrations::winget::{self, WinGetListEntry, WinGetUpgradeEntry};
use crate::utils::i18n::I18n;
use crate::utils::security::{parse_safe_uninstall_command, validate_package_id};
use anyhow::Result;
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};
use tracing::{info, warn};

/// Result of a complete system scan.
#[derive(Debug, Clone)]
pub struct ScanResult {
    pub applications: Vec<Application>,
    pub updates: Vec<AvailableUpdate>,
    pub winget_status: WinGetStatus,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    pub warning: Option<String>,
}

/// Runs a full live system scan across Registry, WinGet, and enabled custom sources,
/// persists the deduplicated snapshot to SQLite, and logs the scan in `ScanHistory`.
pub async fn run_full_scan(
    db: &Database,
    custom_sources: &[CustomSourceConfig],
    i18n: I18n,
) -> Result<ScanResult> {
    let started_at = Utc::now();
    info!("Starting full system scan (Registry + WinGet + Custom sources)");

    let winget_status = winget::check_availability().await;

    // Run Registry enumeration (blocking Win32 FFI), WinGet queries, and custom HTTP feeds concurrently.
    let reg_handle = tokio::task::spawn_blocking(scan_installed_registry_apps);
    let custom_fut = fetch_custom_source_metadata(custom_sources);

    let (winget_list, winget_upgrades, winget_warning) = if winget_status.available {
        let (list_res, upg_res) = tokio::join!(winget::list_installed(), winget::list_upgrades());
        let mut warn_msg = None;
        let list = match list_res {
            Ok(v) => v,
            Err(e) => {
                warn!(error = %e, "winget list failed during scan");
                warn_msg = Some(e.user_message(i18n));
                Vec::new()
            }
        };
        let upg = match upg_res {
            Ok(v) => v,
            Err(e) => {
                warn!(error = %e, "winget upgrade check failed during scan");
                if warn_msg.is_none() {
                    warn_msg = Some(e.user_message(i18n));
                }
                Vec::new()
            }
        };
        (list, upg, warn_msg)
    } else {
        (Vec::new(), Vec::new(), winget_status.error_detail.clone())
    };

    let (reg_res, custom_candidates) = tokio::join!(reg_handle, custom_fut);
    let reg_entries = match reg_res {
        Ok(Ok(entries)) => entries,
        Ok(Err(e)) => {
            warn!(error = %e, "Registry scan failed");
            Vec::new()
        }
        Err(e) => {
            warn!(error = %e, "Registry scan task panicked");
            Vec::new()
        }
    };

    let ignored_ids = db.list_ignored_ids().unwrap_or_default();
    let now = Utc::now();
    let (applications, updates) = merge_detections(
        &reg_entries,
        &winget_list,
        &winget_upgrades,
        &custom_candidates,
        &ignored_ids,
        now,
    );

    let finished_at = Utc::now();
    db.replace_scan_snapshot(&applications, &updates)?;
    let status_label = if winget_warning.is_some() {
        "completed_with_warnings"
    } else {
        "completed"
    };
    db.record_scan_history(
        started_at,
        finished_at,
        applications.len(),
        updates.len(),
        winget_status.available,
        status_label,
        winget_warning.as_deref(),
    )?;

    info!(
        apps = applications.len(),
        updates = updates.len(),
        winget = winget_status.available,
        "Full system scan completed"
    );

    Ok(ScanResult {
        applications,
        updates,
        winget_status,
        started_at,
        finished_at,
        warning: winget_warning,
    })
}

/// Pure, deterministic deduplication and merging engine (unit-testable without OS dependencies).
pub fn merge_detections(
    registry_entries: &[RegistryAppEntry],
    winget_list: &[WinGetListEntry],
    winget_upgrades: &[WinGetUpgradeEntry],
    custom_candidates: &[CustomUpdateCandidate],
    ignored_ids: &HashSet<String>,
    now: DateTime<Utc>,
) -> (Vec<Application>, Vec<AvailableUpdate>) {
    // 1. Deduplicate raw Registry entries (e.g., identical app appearing in 32-bit + 64-bit views)
    let mut apps_by_reg_key: HashMap<String, Application> = HashMap::new();
    let mut name_to_app_id: HashMap<String, String> = HashMap::new();
    let mut apps_by_id: HashMap<String, Application> = HashMap::new();

    for reg in registry_entries {
        let norm_name = normalize_app_name(&reg.display_name);
        if norm_name.is_empty() {
            continue;
        }

        let scope = match reg.source {
            AppSource::RegistryUser => "user",
            _ => "machine",
        };
        let stable_id = format!("reg:{scope}:{}", normalize_key_token(&reg.reg_key_name));

        // Skip duplicate name+version entries already recorded from another hive
        if let Some(existing_id) = name_to_app_id.get(&norm_name)
            && let Some(existing) = apps_by_id.get_mut(existing_id)
            && existing.version.eq_ignore_ascii_case(&reg.display_version)
        {
            // Enrich missing fields instead of creating a duplicate
            if existing.install_location.is_none() {
                existing.install_location = reg.install_location.clone();
            }
            if existing.publisher.is_none() {
                existing.publisher = reg.publisher.clone();
            }
            if existing.uninstall_command.is_none() {
                existing.uninstall_command = reg.uninstall_string.clone();
                existing.can_uninstall = compute_can_uninstall(
                    existing.package_id.as_deref(),
                    existing.uninstall_command.as_deref(),
                    existing.quiet_uninstall_command.as_deref(),
                );
            }
            apps_by_reg_key.insert(reg.reg_key_name.to_ascii_lowercase(), existing.clone());
            continue;
        }

        let can_uninstall = compute_can_uninstall(
            None,
            reg.uninstall_string.as_deref(),
            reg.quiet_uninstall_string.as_deref(),
        );
        let category = AppCategory::infer(&reg.display_name, reg.publisher.as_deref(), None);

        let app = Application {
            id: stable_id.clone(),
            name: reg.display_name.clone(),
            version: reg.display_version.clone(),
            publisher: reg.publisher.clone(),
            install_location: reg.install_location.clone(),
            package_id: None,
            source: reg.source.clone(),
            uninstall_command: reg.uninstall_string.clone(),
            quiet_uninstall_command: reg.quiet_uninstall_string.clone(),
            category,
            is_ignored: ignored_ids.contains(&stable_id),
            can_uninstall,
            detected_at: now,
            updated_at: now,
        };

        name_to_app_id.insert(norm_name, stable_id.clone());
        apps_by_reg_key.insert(reg.reg_key_name.to_ascii_lowercase(), app.clone());
        apps_by_id.insert(stable_id, app);
    }

    // Build lookup from normalized WinGet package_id -> app_id
    let mut pkg_id_to_app_id: HashMap<String, String> = HashMap::new();

    // 2. Merge WinGet `list` entries onto existing Registry apps or insert WinGet-exclusive apps
    for wg in winget_list {
        let is_official_winget = wg
            .source
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("winget"))
            && validate_package_id(&wg.id).is_ok();
        let is_msix = wg.id.starts_with("MSIX\\");
        let arp_subkey = extract_arp_reg_key(&wg.id);

        // Try matching an existing Registry entry by ARP subkey or normalized display name
        let matched_existing_id = arp_subkey
            .and_then(|k| {
                apps_by_reg_key
                    .get(&k.to_ascii_lowercase())
                    .map(|a| a.id.clone())
            })
            .or_else(|| {
                let norm = normalize_app_name(&wg.name);
                name_to_app_id.get(&norm).cloned()
            });

        if let Some(old_id) = matched_existing_id
            && let Some(mut app) = apps_by_id.remove(&old_id)
        {
            if is_official_winget {
                let new_stable_id = format!("winget:{}", wg.id.to_ascii_lowercase());
                app.id = new_stable_id.clone();
                app.package_id = Some(wg.id.clone());
                app.source = AppSource::WinGet;
                app.category =
                    AppCategory::infer(&app.name, app.publisher.as_deref(), Some(&wg.id));
                app.is_ignored =
                    ignored_ids.contains(&new_stable_id) || ignored_ids.contains(&old_id);
                app.can_uninstall = compute_can_uninstall(
                    app.package_id.as_deref(),
                    app.uninstall_command.as_deref(),
                    app.quiet_uninstall_command.as_deref(),
                );
                if app.version.eq_ignore_ascii_case("unknown") && !wg.version.is_empty() {
                    app.version = wg.version.clone();
                }
                name_to_app_id.insert(normalize_app_name(&app.name), new_stable_id.clone());
                pkg_id_to_app_id.insert(wg.id.to_ascii_lowercase(), new_stable_id.clone());
                apps_by_id.insert(new_stable_id, app);
            } else {
                // ARP / MSIX entry already represented by Registry; preserve enriched Registry entry
                apps_by_id.insert(old_id, app);
            }
            continue;
        }

        // Not matched with Registry — add WinGet / MSIX entry directly (skip anonymous raw ARP duplicates)
        if is_official_winget {
            let stable_id = format!("winget:{}", wg.id.to_ascii_lowercase());
            if apps_by_id.contains_key(&stable_id) {
                continue;
            }
            let app = Application {
                id: stable_id.clone(),
                name: wg.name.clone(),
                version: wg.version.clone(),
                publisher: infer_publisher_from_pkg_id(&wg.id),
                install_location: None,
                package_id: Some(wg.id.clone()),
                source: AppSource::WinGet,
                uninstall_command: None,
                quiet_uninstall_command: None,
                category: AppCategory::infer(&wg.name, None, Some(&wg.id)),
                is_ignored: ignored_ids.contains(&stable_id),
                can_uninstall: true,
                detected_at: now,
                updated_at: now,
            };
            name_to_app_id.insert(normalize_app_name(&app.name), stable_id.clone());
            pkg_id_to_app_id.insert(wg.id.to_ascii_lowercase(), stable_id.clone());
            apps_by_id.insert(stable_id, app);
        } else if is_msix {
            let stable_id = format!("msix:{}", normalize_key_token(&wg.id));
            if apps_by_id.contains_key(&stable_id) {
                continue;
            }
            let app = Application {
                id: stable_id.clone(),
                name: wg.name.clone(),
                version: wg.version.clone(),
                publisher: infer_publisher_from_msix(&wg.id),
                install_location: None,
                package_id: None,
                source: AppSource::Msix,
                uninstall_command: None,
                quiet_uninstall_command: None,
                category: AppCategory::infer(&wg.name, None, Some(&wg.id)),
                is_ignored: ignored_ids.contains(&stable_id),
                can_uninstall: false,
                detected_at: now,
                updated_at: now,
            };
            apps_by_id.insert(stable_id, app);
        }
    }

    // 3. Build authoritative `AvailableUpdate` list from `winget upgrade`
    let mut updates_by_app_id: HashMap<String, AvailableUpdate> = HashMap::new();

    for upg in winget_upgrades {
        if validate_package_id(&upg.id).is_err() {
            continue;
        }
        if !is_newer_version(&upg.installed_version, &upg.available_version) {
            continue;
        }

        let pkg_lower = upg.id.to_ascii_lowercase();
        let stable_id = pkg_id_to_app_id
            .get(&pkg_lower)
            .cloned()
            .unwrap_or_else(|| format!("winget:{pkg_lower}"));

        // Ensure the application exists in the Applications catalog
        let app_entry = apps_by_id.entry(stable_id.clone()).or_insert_with(|| {
            let app = Application {
                id: stable_id.clone(),
                name: upg.name.clone(),
                version: upg.installed_version.clone(),
                publisher: infer_publisher_from_pkg_id(&upg.id),
                install_location: None,
                package_id: Some(upg.id.clone()),
                source: AppSource::WinGet,
                uninstall_command: None,
                quiet_uninstall_command: None,
                category: AppCategory::infer(&upg.name, None, Some(&upg.id)),
                is_ignored: ignored_ids.contains(&stable_id),
                can_uninstall: true,
                detected_at: now,
                updated_at: now,
            };
            pkg_id_to_app_id.insert(pkg_lower.clone(), stable_id.clone());
            app
        });

        let is_ignored = app_entry.is_ignored || ignored_ids.contains(&stable_id);
        updates_by_app_id.insert(
            stable_id.clone(),
            AvailableUpdate {
                app_id: stable_id,
                app_name: app_entry.name.clone(),
                package_id: upg.id.clone(),
                installed_version: upg.installed_version.clone(),
                available_version: upg.available_version.clone(),
                source: AppSource::WinGet,
                is_ignored,
                detected_at: now,
            },
        );
    }

    // 4. Check any custom HTTPS metadata candidates against installed apps
    for cand in custom_candidates {
        let pkg_lower = cand.package_id.to_ascii_lowercase();
        let matched_app = pkg_id_to_app_id
            .get(&pkg_lower)
            .and_then(|id| apps_by_id.get(id))
            .or_else(|| {
                let norm = normalize_app_name(&cand.name);
                name_to_app_id.get(&norm).and_then(|id| apps_by_id.get(id))
            });

        if let Some(app) = matched_app
            && !updates_by_app_id.contains_key(&app.id)
            && is_newer_version(&app.version, &cand.latest_version)
        {
            updates_by_app_id.insert(
                app.id.clone(),
                AvailableUpdate {
                    app_id: app.id.clone(),
                    app_name: app.name.clone(),
                    package_id: app
                        .package_id
                        .clone()
                        .unwrap_or_else(|| cand.package_id.clone()),
                    installed_version: app.version.clone(),
                    available_version: cand.latest_version.clone(),
                    source: AppSource::Custom(cand.source_name.clone()),
                    is_ignored: app.is_ignored,
                    detected_at: now,
                },
            );
        }
    }

    let mut applications: Vec<Application> = apps_by_id.into_values().collect();
    applications.sort_by_key(|a| a.name.to_lowercase());

    let mut updates: Vec<AvailableUpdate> = updates_by_app_id.into_values().collect();
    updates.sort_by_key(|a| a.app_name.to_lowercase());

    (applications, updates)
}

fn compute_can_uninstall(
    package_id: Option<&str>,
    uninstall_cmd: Option<&str>,
    quiet_cmd: Option<&str>,
) -> bool {
    if let Some(id) = package_id
        && validate_package_id(id).is_ok()
    {
        return true;
    }
    if let Some(cmd) = quiet_cmd
        && parse_safe_uninstall_command(cmd).is_some()
    {
        return true;
    }
    if let Some(cmd) = uninstall_cmd
        && parse_safe_uninstall_command(cmd).is_some()
    {
        return true;
    }
    false
}

/// Extracts the Registry subkey name from WinGet's `ARP\Machine\X64\<SubKey>` identifier format.
fn extract_arp_reg_key(winget_id: &str) -> Option<&str> {
    if !winget_id.starts_with("ARP\\") {
        return None;
    }
    winget_id.rsplit('\\').next().filter(|s| !s.is_empty())
}

fn infer_publisher_from_pkg_id(pkg_id: &str) -> Option<String> {
    let first = pkg_id.split('.').next()?.trim();
    if first.is_empty() {
        None
    } else {
        Some(first.to_string())
    }
}

fn infer_publisher_from_msix(msix_id: &str) -> Option<String> {
    let rest = msix_id.strip_prefix("MSIX\\")?;
    let first = rest.split('.').next()?.trim();
    if first.is_empty() {
        None
    } else {
        Some(first.to_string())
    }
}

/// Normalizes an application display name for deduplication while keeping distinct architectures
/// (e.g. `x64` vs `x86` redistributables) separate.
pub fn normalize_app_name(name: &str) -> String {
    let lower = name.trim().to_ascii_lowercase();
    // Strip trailing version tokens like ` 2.41.1` or ` - 14.44.35211`
    let mut parts: Vec<&str> = lower.split_whitespace().collect();
    while let Some(last) = parts.last() {
        let stripped = last.trim_start_matches(['v', 'V', '-']);
        if !stripped.is_empty()
            && stripped.chars().next().is_some_and(|c| c.is_ascii_digit())
            && stripped.contains('.')
        {
            parts.pop();
            if parts.last() == Some(&"-") {
                parts.pop();
            }
        } else {
            break;
        }
    }
    parts.join(" ")
}

fn normalize_key_token(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicates_registry_and_winget_without_duplicates() {
        let now = Utc::now();
        let reg = vec![
            RegistryAppEntry {
                reg_key_name: "Git_is1".to_string(),
                display_name: "Git".to_string(),
                display_version: "2.45.0".to_string(),
                publisher: Some("The Git Development Community".to_string()),
                install_location: Some("C:\\Program Files\\Git".to_string()),
                uninstall_string: Some(
                    "MsiExec.exe /I{11111111-1111-1111-1111-111111111111}".to_string(),
                ),
                quiet_uninstall_string: None,
                source: AppSource::RegistryMachine,
            },
            RegistryAppEntry {
                reg_key_name: "Git_dup".to_string(),
                display_name: "Git".to_string(),
                display_version: "2.45.0".to_string(),
                publisher: None,
                install_location: None,
                uninstall_string: None,
                quiet_uninstall_string: None,
                source: AppSource::RegistryUser,
            },
        ];

        let wg_list = vec![WinGetListEntry {
            name: "Git".to_string(),
            id: "Git.Git".to_string(),
            version: "2.45.0".to_string(),
            available: Some("2.47.1".to_string()),
            source: Some("winget".to_string()),
        }];

        let wg_upgrades = vec![WinGetUpgradeEntry {
            name: "Git".to_string(),
            id: "Git.Git".to_string(),
            installed_version: "2.45.0".to_string(),
            available_version: "2.47.1".to_string(),
            source: "winget".to_string(),
        }];

        let (apps, updates) =
            merge_detections(&reg, &wg_list, &wg_upgrades, &[], &HashSet::new(), now);

        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].id, "winget:git.git");
        assert_eq!(apps[0].package_id.as_deref(), Some("Git.Git"));
        assert_eq!(
            apps[0].install_location.as_deref(),
            Some("C:\\Program Files\\Git")
        );
        assert_eq!(
            apps[0].publisher.as_deref(),
            Some("The Git Development Community")
        );
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].available_version, "2.47.1");
    }

    #[test]
    fn preserves_ignored_flag_across_scans() {
        let mut ignored = HashSet::new();
        ignored.insert("winget:python.launcher".to_string());

        let wg_upgrades = vec![WinGetUpgradeEntry {
            name: "Python Launcher".to_string(),
            id: "Python.Launcher".to_string(),
            installed_version: "< 3.14.7".to_string(),
            available_version: "3.15.3".to_string(),
            source: "winget".to_string(),
        }];

        let (apps, updates) = merge_detections(&[], &[], &wg_upgrades, &[], &ignored, Utc::now());
        assert_eq!(apps.len(), 1);
        assert!(apps[0].is_ignored);
        assert_eq!(updates.len(), 1);
        assert!(updates[0].is_ignored);
    }

    #[test]
    fn normalizes_versioned_display_names() {
        assert_eq!(normalize_app_name("Antigravity 2.41.1"), "antigravity");
        assert_eq!(
            normalize_app_name(
                "Microsoft Visual C++ 2015-2022 Redistributable (x64) - 14.44.35211"
            ),
            "microsoft visual c++ 2015-2022 redistributable (x64)"
        );
    }
}
