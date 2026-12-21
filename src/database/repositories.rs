//! Typed SQLite repositories for Applications, Updates, History, Settings, IgnoredUpdates, and ScanHistory.

use crate::core::models::{
    AppCategory, AppSettings, AppSource, Application, AvailableUpdate, CustomSourceConfig,
    ScanHistoryEntry, ThemeMode, UpdateHistoryEntry, UpdateOutcome,
};
use crate::database::Database;
use crate::self_update::SelfUpdateChannel;
use crate::utils::i18n::Language;
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::{OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

fn parse_rfc3339_or_now(raw: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

impl Database {
    /// Atomically replaces the cached `Applications` and `Updates` tables with fresh scan results.
    pub fn replace_scan_snapshot(
        &self,
        apps: &[Application],
        updates: &[AvailableUpdate],
    ) -> Result<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .context("Failed to open scan snapshot transaction")?;

        tx.execute("DELETE FROM Applications", [])?;
        {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO Applications (
                    id, name, version, publisher, install_location, package_id,
                    source, uninstall_command, quiet_uninstall_command, category,
                    can_uninstall, detected_at, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                "#,
            )?;
            for app in apps {
                stmt.execute(params![
                    app.id,
                    app.name,
                    app.version,
                    app.publisher,
                    app.install_location,
                    app.package_id,
                    app.source.as_db_str(),
                    app.uninstall_command,
                    app.quiet_uninstall_command,
                    app.category.as_db_str(),
                    i32::from(app.can_uninstall),
                    app.detected_at.to_rfc3339(),
                    app.updated_at.to_rfc3339(),
                ])?;
            }
        }

        tx.execute("DELETE FROM Updates", [])?;
        {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO Updates (
                    app_id, app_name, package_id, installed_version,
                    available_version, source, detected_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                "#,
            )?;
            for upd in updates {
                stmt.execute(params![
                    upd.app_id,
                    upd.app_name,
                    upd.package_id,
                    upd.installed_version,
                    upd.available_version,
                    upd.source.as_db_str(),
                    upd.detected_at.to_rfc3339(),
                ])?;
            }
        }

        tx.commit()
            .context("Failed to commit scan snapshot transaction")?;
        Ok(())
    }

    /// Loads all persisted applications merged with current `IgnoredUpdates` flags.
    pub fn list_applications(&self) -> Result<Vec<Application>> {
        let conn = self.lock_conn()?;
        let ignored = load_ignored_set(&conn)?;

        let mut stmt = conn.prepare(
            r#"
            SELECT id, name, version, publisher, install_location, package_id,
                   source, uninstall_command, quiet_uninstall_command, category,
                   can_uninstall, detected_at, updated_at
            FROM Applications
            ORDER BY name COLLATE NOCASE ASC
            "#,
        )?;

        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let source_raw: String = row.get(6)?;
            let cat_raw: String = row.get(9)?;
            let can_uninstall: i32 = row.get(10)?;
            let detected_raw: String = row.get(11)?;
            let updated_raw: String = row.get(12)?;

            Ok(Application {
                is_ignored: ignored.contains(&id),
                id,
                name: row.get(1)?,
                version: row.get(2)?,
                publisher: row.get(3)?,
                install_location: row.get(4)?,
                package_id: row.get(5)?,
                source: AppSource::from_db_str(&source_raw),
                uninstall_command: row.get(7)?,
                quiet_uninstall_command: row.get(8)?,
                category: AppCategory::from_db_str(&cat_raw),
                can_uninstall: can_uninstall != 0,
                detected_at: parse_rfc3339_or_now(&detected_raw),
                updated_at: parse_rfc3339_or_now(&updated_raw),
            })
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Loads all detected available updates with current ignore state.
    pub fn list_updates(&self) -> Result<Vec<AvailableUpdate>> {
        let conn = self.lock_conn()?;
        let ignored = load_ignored_set(&conn)?;

        let mut stmt = conn.prepare(
            r#"
            SELECT app_id, app_name, package_id, installed_version,
                   available_version, source, detected_at
            FROM Updates
            ORDER BY app_name COLLATE NOCASE ASC
            "#,
        )?;

        let rows = stmt.query_map([], |row| {
            let app_id: String = row.get(0)?;
            let source_raw: String = row.get(5)?;
            let detected_raw: String = row.get(6)?;
            Ok(AvailableUpdate {
                is_ignored: ignored.contains(&app_id),
                app_id,
                app_name: row.get(1)?,
                package_id: row.get(2)?,
                installed_version: row.get(3)?,
                available_version: row.get(4)?,
                source: AppSource::from_db_str(&source_raw),
                detected_at: parse_rfc3339_or_now(&detected_raw),
            })
        })?;

        let mut result = Vec::new();
        for row in rows {
            result.push(row?);
        }
        Ok(result)
    }

    /// Marks an application/update as ignored or restores it.
    pub fn set_ignored(&self, app_id: &str, package_id: Option<&str>, ignored: bool) -> Result<()> {
        let conn = self.lock_conn()?;
        if ignored {
            conn.execute(
                r#"
                INSERT INTO IgnoredUpdates (app_id, package_id, reason, ignored_at)
                VALUES (?1, ?2, ?3, ?4)
                ON CONFLICT(app_id) DO UPDATE SET
                    package_id = excluded.package_id,
                    ignored_at = excluded.ignored_at
                "#,
                params![app_id, package_id, "user_ignored", Utc::now().to_rfc3339()],
            )?;
        } else {
            conn.execute(
                "DELETE FROM IgnoredUpdates WHERE app_id = ?1",
                params![app_id],
            )?;
        }
        Ok(())
    }

    /// Returns the set of ignored application IDs.
    pub fn list_ignored_ids(&self) -> Result<HashSet<String>> {
        let conn = self.lock_conn()?;
        load_ignored_set(&conn)
    }

    /// Updates a single application's version and removes its pending `Updates` row after a verified update.
    pub fn mark_application_updated(&self, app_id: &str, new_version: &str) -> Result<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE Applications SET version = ?1, updated_at = ?2 WHERE id = ?3",
            params![new_version, Utc::now().to_rfc3339(), app_id],
        )?;
        tx.execute("DELETE FROM Updates WHERE app_id = ?1", params![app_id])?;
        tx.commit()?;
        Ok(())
    }

    /// Inserts a record into `UpdateHistory` and returns the created row ID.
    #[allow(clippy::too_many_arguments)]
    pub fn record_update_history(
        &self,
        app_id: &str,
        app_name: &str,
        package_id: &str,
        previous_version: &str,
        new_version: &str,
        result: UpdateOutcome,
        source: &AppSource,
        error_message: Option<&str>,
        exit_code: Option<i32>,
        log_excerpt: Option<&str>,
    ) -> Result<i64> {
        let conn = self.lock_conn()?;
        conn.execute(
            r#"
            INSERT INTO UpdateHistory (
                app_id, app_name, package_id, previous_version, new_version,
                operated_at, result, source, error_message, exit_code, log_excerpt
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            "#,
            params![
                app_id,
                app_name,
                package_id,
                previous_version,
                new_version,
                Utc::now().to_rfc3339(),
                result.as_db_str(),
                source.as_db_str(),
                error_message,
                exit_code,
                log_excerpt,
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Returns recent update history records ordered newest first.
    pub fn list_update_history(&self, limit: usize) -> Result<Vec<UpdateHistoryEntry>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, app_id, app_name, package_id, previous_version, new_version,
                   operated_at, result, source, error_message, exit_code, log_excerpt
            FROM UpdateHistory
            ORDER BY id DESC
            LIMIT ?1
            "#,
        )?;

        let rows = stmt.query_map(params![limit as i64], |row| {
            let operated_raw: String = row.get(6)?;
            let result_raw: String = row.get(7)?;
            let source_raw: String = row.get(8)?;
            Ok(UpdateHistoryEntry {
                id: row.get(0)?,
                app_id: row.get(1)?,
                app_name: row.get(2)?,
                package_id: row.get(3)?,
                previous_version: row.get(4)?,
                new_version: row.get(5)?,
                operated_at: parse_rfc3339_or_now(&operated_raw),
                result: UpdateOutcome::from_db_str(&result_raw),
                source: AppSource::from_db_str(&source_raw),
                error_message: row.get(9)?,
                exit_code: row.get(10)?,
                log_excerpt: row.get(11)?,
            })
        })?;

        let mut list = Vec::new();
        for row in rows {
            list.push(row?);
        }
        Ok(list)
    }

    /// Records a scan execution into `ScanHistory`.
    #[allow(clippy::too_many_arguments)]
    pub fn record_scan_history(
        &self,
        started_at: DateTime<Utc>,
        finished_at: DateTime<Utc>,
        apps_detected: usize,
        updates_found: usize,
        winget_available: bool,
        status: &str,
        error_message: Option<&str>,
    ) -> Result<i64> {
        let conn = self.lock_conn()?;
        conn.execute(
            r#"
            INSERT INTO ScanHistory (
                started_at, finished_at, apps_detected, updates_found,
                winget_available, status, error_message
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            "#,
            params![
                started_at.to_rfc3339(),
                finished_at.to_rfc3339(),
                apps_detected as i64,
                updates_found as i64,
                i32::from(winget_available),
                status,
                error_message,
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Returns recent scan executions ordered newest first.
    pub fn list_scan_history(&self, limit: usize) -> Result<Vec<ScanHistoryEntry>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT id, started_at, finished_at, apps_detected, updates_found,
                   winget_available, status, error_message
            FROM ScanHistory
            ORDER BY id DESC
            LIMIT ?1
            "#,
        )?;

        let rows = stmt.query_map(params![limit as i64], |row| {
            let started_raw: String = row.get(1)?;
            let finished_raw: String = row.get(2)?;
            let apps_count: i64 = row.get(3)?;
            let updates_count: i64 = row.get(4)?;
            let winget_flag: i32 = row.get(5)?;
            Ok(ScanHistoryEntry {
                id: row.get(0)?,
                started_at: parse_rfc3339_or_now(&started_raw),
                finished_at: parse_rfc3339_or_now(&finished_raw),
                apps_detected: apps_count.max(0) as usize,
                updates_found: updates_count.max(0) as usize,
                winget_available: winget_flag != 0,
                status: row.get(6)?,
                error_message: row.get(7)?,
            })
        })?;

        let mut list = Vec::new();
        for row in rows {
            list.push(row?);
        }
        Ok(list)
    }

    /// Returns the timestamp of the most recent completed scan, if any.
    pub fn last_scan_time(&self) -> Result<Option<DateTime<Utc>>> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT finished_at FROM ScanHistory ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(raw.map(|s| parse_rfc3339_or_now(&s)))
    }

    /// Loads `AppSettings` from the `Settings` key-value table with sensible defaults.
    pub fn load_settings(&self) -> Result<AppSettings> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare("SELECT key, value FROM Settings")?;
        let mut map = HashMap::new();
        let rows = stmt.query_map([], |row| {
            let k: String = row.get(0)?;
            let v: String = row.get(1)?;
            Ok((k, v))
        })?;
        for row in rows {
            let (k, v) = row?;
            map.insert(k, v);
        }

        let mut settings = AppSettings::default();
        if let Some(v) = map.get("theme") {
            settings.theme = ThemeMode::from_str_lossy(v);
        }
        if let Some(v) = map.get("language") {
            settings.language = Language::from_code(v);
        }
        if let Some(v) = map.get("perf_gpu_backdrop") {
            settings.performance.gpu_backdrop = v == "true";
        }
        if let Some(v) = map.get("perf_background_particles") {
            settings.performance.background_particles = v == "true";
        }
        if let Some(v) = map.get("perf_pointer_ambient_light") {
            settings.performance.pointer_ambient_light = v == "true";
        }
        if let Some(v) = map.get("perf_page_transitions") {
            settings.performance.page_transitions = v == "true";
        }
        if let Some(v) = map.get("perf_widget_microinteractions") {
            settings.performance.widget_microinteractions = v == "true";
        }
        if let Some(v) = map.get("perf_card_elevation_shadows") {
            settings.performance.card_elevation_shadows = v == "true";
        }
        if let Some(v) = map.get("perf_activity_animations") {
            settings.performance.activity_animations = v == "true";
        }
        if let Some(v) = map.get("auto_check_enabled") {
            settings.auto_check_enabled = v == "true";
        }
        if let Some(v) = map.get("check_interval_minutes")
            && let Ok(mins) = v.parse::<u32>()
        {
            settings.check_interval_minutes = mins.clamp(15, 10_080);
        }
        if let Some(v) = map.get("start_with_windows") {
            settings.start_with_windows = v == "true";
        }
        if let Some(v) = map.get("notifications_enabled") {
            settings.notifications_enabled = v == "true";
        }
        if let Some(v) = map.get("notify_on_updates_found") {
            settings.notify_on_updates_found = v == "true";
        }
        if let Some(v) = map.get("notify_on_scan_complete") {
            settings.notify_on_scan_complete = v == "true";
        }
        if let Some(v) = map.get("notify_on_update_result") {
            settings.notify_on_update_result = v == "true";
        }
        if let Some(v) = map.get("batch_max_concurrency")
            && let Ok(c) = v.parse::<usize>()
        {
            settings.batch_max_concurrency = c.clamp(1, 4);
        }
        if let Some(v) = map.get("non_interactive_winget") {
            settings.non_interactive_winget = v == "true";
        }
        if let Some(v) = map.get("log_level")
            && matches!(v.as_str(), "error" | "warn" | "info" | "debug" | "trace")
        {
            settings.log_level = v.clone();
        }
        if let Some(v) = map.get("storage_dir")
            && !v.trim().is_empty()
        {
            settings.storage_dir = PathBuf::from(v);
        }
        if let Some(v) = map.get("custom_sources")
            && let Ok(sources) = serde_json::from_str::<Vec<CustomSourceConfig>>(v)
        {
            settings.custom_sources = sources;
        }
        if let Some(v) = map.get("self_update_channel") {
            settings.self_update_channel = SelfUpdateChannel::from_db_str(v);
        }
        if let Some(v) = map.get("self_update_repo")
            && !v.trim().is_empty()
        {
            let trimmed = v.trim();
            // Automatically migrate the legacy placeholder repo to the official GitHub repo.
            if trimmed.eq_ignore_ascii_case("updatehub-rs/updatehub") {
                settings.self_update_repo =
                    crate::self_update::DEFAULT_SELF_UPDATE_REPO.to_string();
            } else {
                settings.self_update_repo = trimmed.to_string();
            }
        }

        Ok(settings)
    }

    /// Persists all `AppSettings` keys transactionally into SQLite.
    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .context("Failed to start settings transaction")?;
        let now = Utc::now().to_rfc3339();

        let custom_sources_json = serde_json::to_string(&settings.custom_sources)?;
        let entries: [(&str, String); 23] = [
            ("theme", settings.theme.as_str().to_string()),
            ("language", settings.language.code().to_string()),
            (
                "perf_gpu_backdrop",
                settings.performance.gpu_backdrop.to_string(),
            ),
            (
                "perf_background_particles",
                settings.performance.background_particles.to_string(),
            ),
            (
                "perf_pointer_ambient_light",
                settings.performance.pointer_ambient_light.to_string(),
            ),
            (
                "perf_page_transitions",
                settings.performance.page_transitions.to_string(),
            ),
            (
                "perf_widget_microinteractions",
                settings.performance.widget_microinteractions.to_string(),
            ),
            (
                "perf_card_elevation_shadows",
                settings.performance.card_elevation_shadows.to_string(),
            ),
            (
                "perf_activity_animations",
                settings.performance.activity_animations.to_string(),
            ),
            (
                "auto_check_enabled",
                settings.auto_check_enabled.to_string(),
            ),
            (
                "check_interval_minutes",
                settings
                    .check_interval_minutes
                    .clamp(15, 10_080)
                    .to_string(),
            ),
            (
                "start_with_windows",
                settings.start_with_windows.to_string(),
            ),
            (
                "notifications_enabled",
                settings.notifications_enabled.to_string(),
            ),
            (
                "notify_on_updates_found",
                settings.notify_on_updates_found.to_string(),
            ),
            (
                "notify_on_scan_complete",
                settings.notify_on_scan_complete.to_string(),
            ),
            (
                "notify_on_update_result",
                settings.notify_on_update_result.to_string(),
            ),
            (
                "batch_max_concurrency",
                settings.batch_max_concurrency.clamp(1, 4).to_string(),
            ),
            (
                "non_interactive_winget",
                settings.non_interactive_winget.to_string(),
            ),
            ("log_level", settings.log_level.clone()),
            (
                "storage_dir",
                settings.storage_dir.to_string_lossy().to_string(),
            ),
            ("custom_sources", custom_sources_json),
            (
                "self_update_channel",
                settings.self_update_channel.as_db_str().to_string(),
            ),
            ("self_update_repo", settings.self_update_repo.clone()),
        ];

        {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO Settings (key, value, updated_at)
                VALUES (?1, ?2, ?3)
                ON CONFLICT(key) DO UPDATE SET
                    value = excluded.value,
                    updated_at = excluded.updated_at
                "#,
            )?;
            for (k, v) in &entries {
                stmt.execute(params![k, v, &now])?;
            }
        }

        tx.commit()
            .context("Failed to commit settings transaction")?;
        Ok(())
    }
}

fn load_ignored_set(conn: &rusqlite::Connection) -> Result<HashSet<String>> {
    let mut stmt = conn.prepare("SELECT app_id FROM IgnoredUpdates")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    let mut set = HashSet::new();
    for row in rows {
        set.insert(row?);
    }
    Ok(set)
}
