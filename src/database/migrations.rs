//! Versioned SQLite schema migrations for UpdateHub.

use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::Connection;
use tracing::info;

struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial_schema",
        sql: r#"
            CREATE TABLE IF NOT EXISTS Applications (
                id                      TEXT PRIMARY KEY,
                name                    TEXT NOT NULL,
                version                 TEXT NOT NULL,
                publisher               TEXT,
                install_location        TEXT,
                package_id              TEXT,
                source                  TEXT NOT NULL,
                uninstall_command       TEXT,
                quiet_uninstall_command TEXT,
                category                TEXT NOT NULL,
                can_uninstall           INTEGER NOT NULL DEFAULT 0,
                detected_at             TEXT NOT NULL,
                updated_at              TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_applications_name
                ON Applications (name COLLATE NOCASE);
            CREATE INDEX IF NOT EXISTS idx_applications_package_id
                ON Applications (package_id);

            CREATE TABLE IF NOT EXISTS Updates (
                app_id            TEXT PRIMARY KEY,
                app_name          TEXT NOT NULL,
                package_id        TEXT NOT NULL,
                installed_version TEXT NOT NULL,
                available_version TEXT NOT NULL,
                source            TEXT NOT NULL,
                detected_at       TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_updates_package_id
                ON Updates (package_id);

            CREATE TABLE IF NOT EXISTS UpdateHistory (
                id               INTEGER PRIMARY KEY AUTOINCREMENT,
                app_id           TEXT NOT NULL,
                app_name         TEXT NOT NULL,
                package_id       TEXT NOT NULL,
                previous_version TEXT NOT NULL,
                new_version      TEXT NOT NULL,
                operated_at      TEXT NOT NULL,
                result           TEXT NOT NULL,
                source           TEXT NOT NULL,
                error_message    TEXT,
                exit_code        INTEGER,
                log_excerpt      TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_update_history_operated_at
                ON UpdateHistory (operated_at DESC);

            CREATE TABLE IF NOT EXISTS Settings (
                key        TEXT PRIMARY KEY,
                value      TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS IgnoredUpdates (
                app_id     TEXT PRIMARY KEY,
                package_id TEXT,
                reason     TEXT,
                ignored_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS ScanHistory (
                id               INTEGER PRIMARY KEY AUTOINCREMENT,
                started_at       TEXT NOT NULL,
                finished_at      TEXT NOT NULL,
                apps_detected    INTEGER NOT NULL,
                updates_found    INTEGER NOT NULL,
                winget_available INTEGER NOT NULL,
                status           TEXT NOT NULL,
                error_message    TEXT
            );

            CREATE INDEX IF NOT EXISTS idx_scan_history_finished_at
                ON ScanHistory (finished_at DESC);
        "#,
    },
    Migration {
        version: 2,
        name: "strip_legacy_source_suffix_from_versions",
        sql: r#"
            UPDATE Applications
            SET version = TRIM(SUBSTR(version, 1, LENGTH(version) - 7))
            WHERE LOWER(version) LIKE '% winget';

            UPDATE Applications
            SET version = TRIM(SUBSTR(version, 1, LENGTH(version) - 8))
            WHERE LOWER(version) LIKE '% msstore';

            UPDATE Updates
            SET installed_version = TRIM(SUBSTR(installed_version, 1, LENGTH(installed_version) - 7))
            WHERE LOWER(installed_version) LIKE '% winget';

            UPDATE Updates
            SET available_version = TRIM(SUBSTR(available_version, 1, LENGTH(available_version) - 7))
            WHERE LOWER(available_version) LIKE '% winget';

            UPDATE UpdateHistory
            SET previous_version = TRIM(SUBSTR(previous_version, 1, LENGTH(previous_version) - 7))
            WHERE LOWER(previous_version) LIKE '% winget';

            UPDATE UpdateHistory
            SET new_version = TRIM(SUBSTR(new_version, 1, LENGTH(new_version) - 7))
            WHERE LOWER(new_version) LIKE '% winget';

            UPDATE UpdateHistory
            SET previous_version = TRIM(SUBSTR(previous_version, 1, LENGTH(previous_version) - 8))
            WHERE LOWER(previous_version) LIKE '% msstore';

            UPDATE UpdateHistory
            SET new_version = TRIM(SUBSTR(new_version, 1, LENGTH(new_version) - 8))
            WHERE LOWER(new_version) LIKE '% msstore';
        "#,
    },
];

/// Applies all pending schema migrations inside individual transactions.
pub fn run_migrations(conn: &mut Connection) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS schema_migrations (
            version    INTEGER PRIMARY KEY,
            name       TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );
        "#,
    )
    .context("Failed to initialize schema_migrations table")?;

    let current_version: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .context("Failed to read current schema version")?;

    for migration in MIGRATIONS {
        if migration.version > current_version {
            info!(
                version = migration.version,
                name = migration.name,
                "Applying SQLite migration"
            );
            let tx = conn
                .transaction()
                .context("Failed to begin migration transaction")?;
            tx.execute_batch(migration.sql).with_context(|| {
                format!(
                    "Failed to apply migration {} ({})",
                    migration.version, migration.name
                )
            })?;
            tx.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![migration.version, migration.name, Utc::now().to_rfc3339()],
            )?;
            tx.commit()
                .context("Failed to commit migration transaction")?;
        }
    }

    Ok(())
}
