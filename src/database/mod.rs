//! SQLite database lifecycle, integrity verification, recovery, and thread-safe handle.

pub mod migrations;
pub mod repositories;

use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use tracing::{info, warn};

/// Thread-safe handle to UpdateHub's SQLite database.
#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    path: Option<PathBuf>,
}

impl Database {
    /// Opens (or creates) a persistent SQLite database at `path`, checks integrity,
    /// performs automatic backup-and-rebuild recovery if corrupted, and runs migrations.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create database directory {}", parent.display())
            })?;
        }

        match Self::open_and_initialize(path) {
            Ok(db) => Ok(db),
            Err(err) => {
                warn!(
                    path = %path.display(),
                    error = %err,
                    "SQLite database appears corrupted or unreadable; attempting recovery"
                );
                if path.exists() {
                    let backup = path.with_extension(format!(
                        "db.corrupt.{}",
                        Utc::now().format("%Y%m%d%H%M%S")
                    ));
                    let _ = std::fs::rename(path, &backup);
                    info!(backup = %backup.display(), "Backed up corrupted database file");
                }
                Self::open_and_initialize(path)
                    .context("Failed to recreate SQLite database after corruption recovery")
            }
        }
    }

    fn open_and_initialize(path: &Path) -> Result<Self> {
        let mut conn = Connection::open(path)
            .with_context(|| format!("Failed to open SQLite database at {}", path.display()))?;
        configure_connection(&conn)?;
        verify_integrity(&conn)?;
        migrations::run_migrations(&mut conn)?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path: Some(path.to_path_buf()),
        })
    }

    /// Opens an isolated in-memory SQLite database with all migrations applied (ideal for tests).
    pub fn open_in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory().context("Failed to open in-memory SQLite")?;
        configure_connection(&conn)?;
        migrations::run_migrations(&mut conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            path: None,
        })
    }

    /// Path of the underlying SQLite file, if file-backed.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Flushes all pending WAL pages into the main `.db` file so copying the database file
    /// preserves recent writes safely.
    pub fn checkpoint_wal(&self) -> Result<()> {
        let conn = self.lock_conn()?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .context("Failed to checkpoint SQLite WAL journal")?;
        Ok(())
    }

    pub(crate) fn lock_conn(&self) -> Result<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| anyhow::anyhow!("SQLite connection mutex was poisoned"))
    }
}

fn configure_connection(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;
        PRAGMA busy_timeout = 5000;
        "#,
    )
    .context("Failed to apply SQLite pragmas")?;
    Ok(())
}

fn verify_integrity(conn: &Connection) -> Result<()> {
    let status: String = conn
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .context("Failed to run SQLite quick_check")?;
    if status.eq_ignore_ascii_case("ok") {
        Ok(())
    } else {
        anyhow::bail!("SQLite quick_check reported error: {status}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::models::{
        AppCategory, AppSettings, AppSource, Application, AvailableUpdate, ThemeMode, UpdateOutcome,
    };
    use crate::utils::i18n::Language;
    use tempfile::tempdir;

    #[test]
    fn persists_apps_updates_history_and_settings() {
        let db = Database::open_in_memory().expect("open in-memory db");
        let now = Utc::now();

        let app = Application {
            id: "winget:git.git".to_string(),
            name: "Git".to_string(),
            version: "2.45.0".to_string(),
            publisher: Some("The Git Development Community".to_string()),
            install_location: Some("C:\\Program Files\\Git".to_string()),
            package_id: Some("Git.Git".to_string()),
            source: AppSource::WinGet,
            uninstall_command: None,
            quiet_uninstall_command: None,
            category: AppCategory::Development,
            is_ignored: false,
            can_uninstall: true,
            detected_at: now,
            updated_at: now,
        };
        let upd = AvailableUpdate {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            package_id: "Git.Git".to_string(),
            installed_version: "2.45.0".to_string(),
            available_version: "2.47.1".to_string(),
            source: AppSource::WinGet,
            is_ignored: false,
            detected_at: now,
        };

        db.replace_scan_snapshot(std::slice::from_ref(&app), std::slice::from_ref(&upd))
            .expect("save snapshot");
        db.set_ignored(&app.id, Some("Git.Git"), true)
            .expect("ignore app");

        let apps = db.list_applications().expect("list apps");
        assert_eq!(apps.len(), 1);
        assert!(apps[0].is_ignored);

        let updates = db.list_updates().expect("list updates");
        assert_eq!(updates.len(), 1);
        assert!(updates[0].is_ignored);

        db.record_update_history(
            &app.id,
            "Git",
            "Git.Git",
            "2.45.0",
            "2.47.1",
            UpdateOutcome::Success,
            &AppSource::WinGet,
            None,
            Some(0),
            Some("Successfully installed"),
        )
        .expect("record history");
        let history = db.list_update_history(20).expect("list history");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].result, UpdateOutcome::Success);

        db.mark_application_updated(&app.id, "2.47.1")
            .expect("mark updated");
        assert!(db.list_updates().expect("list updates").is_empty());
        assert_eq!(
            db.list_applications().expect("list apps")[0].version,
            "2.47.1"
        );

        let settings = AppSettings {
            theme: ThemeMode::Light,
            language: Language::EnUs,
            check_interval_minutes: 60,
            batch_max_concurrency: 2,
            ..Default::default()
        };
        db.save_settings(&settings).expect("save settings");

        let reloaded = db.load_settings().expect("load settings");
        assert_eq!(reloaded.theme, ThemeMode::Light);
        assert_eq!(reloaded.language, Language::EnUs);
        assert_eq!(reloaded.check_interval_minutes, 60);
        assert_eq!(reloaded.batch_max_concurrency, 2);
    }

    #[test]
    fn recovers_automatically_from_corrupt_database_file() {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("updatehub.db");
        std::fs::write(&db_path, b"THIS IS NOT A VALID SQLITE DATABASE").expect("write junk");

        let db = Database::open(&db_path).expect("recover corrupt db");
        assert!(db.list_applications().expect("list empty apps").is_empty());
    }

    #[test]
    fn migration_v2_strips_legacy_winget_suffix_from_versions() {
        let dir = tempdir().expect("tempdir");
        let db_path = dir.path().join("legacy.db");

        // Simulate a v1 database containing stale `"3.15.3 winget"` rows
        {
            let conn = Connection::open(&db_path).expect("open legacy");
            configure_connection(&conn).expect("pragmas");
            conn.execute_batch(
                r#"
                CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, applied_at TEXT NOT NULL);
                INSERT INTO schema_migrations VALUES (1, 'initial_schema', '2026-12-15T00:00:00Z');
                CREATE TABLE Applications (id TEXT PRIMARY KEY, name TEXT NOT NULL, version TEXT NOT NULL, publisher TEXT, install_location TEXT, package_id TEXT, source TEXT NOT NULL, uninstall_command TEXT, quiet_uninstall_command TEXT, category TEXT NOT NULL, can_uninstall INTEGER NOT NULL DEFAULT 0, detected_at TEXT NOT NULL, updated_at TEXT NOT NULL);
                CREATE TABLE Updates (app_id TEXT PRIMARY KEY, app_name TEXT NOT NULL, package_id TEXT NOT NULL, installed_version TEXT NOT NULL, available_version TEXT NOT NULL, source TEXT NOT NULL, detected_at TEXT NOT NULL);
                CREATE TABLE UpdateHistory (id INTEGER PRIMARY KEY AUTOINCREMENT, app_id TEXT NOT NULL, app_name TEXT NOT NULL, package_id TEXT NOT NULL, previous_version TEXT NOT NULL, new_version TEXT NOT NULL, operated_at TEXT NOT NULL, result TEXT NOT NULL, source TEXT NOT NULL, error_message TEXT, exit_code INTEGER, log_excerpt TEXT);
                CREATE TABLE Settings (key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at TEXT NOT NULL);
                CREATE TABLE IgnoredUpdates (app_id TEXT PRIMARY KEY, package_id TEXT, reason TEXT, ignored_at TEXT NOT NULL);
                CREATE TABLE ScanHistory (id INTEGER PRIMARY KEY AUTOINCREMENT, started_at TEXT NOT NULL, finished_at TEXT NOT NULL, apps_detected INTEGER NOT NULL, updates_found INTEGER NOT NULL, winget_available INTEGER NOT NULL, status TEXT NOT NULL, error_message TEXT);
                INSERT INTO Applications VALUES ('winget:python.launcher', 'Python Launcher', '3.15.3 winget', 'Python', NULL, 'Python.Launcher', 'winget', NULL, NULL, 'development', 1, '2026-12-15T00:00:00Z', '2026-12-15T00:00:00Z');
                INSERT INTO UpdateHistory (app_id, app_name, package_id, previous_version, new_version, operated_at, result, source) VALUES ('winget:python.launcher', 'Python Launcher', 'Python.Launcher', '< 3.14.7', '3.15.3 winget', '2026-12-15T00:00:00Z', 'success', 'winget');
                "#,
            )
            .expect("seed v1 db");
        }

        let db = Database::open(&db_path).expect("open migrated db");
        let apps = db.list_applications().expect("apps");
        assert_eq!(apps[0].version, "3.15.3");
        let history = db.list_update_history(10).expect("history");
        assert_eq!(history[0].new_version, "3.15.3");
    }
}
