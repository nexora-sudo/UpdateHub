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
}
