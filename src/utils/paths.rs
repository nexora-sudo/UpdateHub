//! Cross-session storage path resolution and Windows Explorer helpers.

use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Small bootstrap record stored in the default app config location so that
/// if the user customizes the Storage Directory in Settings, UpdateHub finds
/// the SQLite database and logs on the next launch.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct BootstrapConfig {
    storage_dir: PathBuf,
}

/// Returns the default application data directory (`%LOCALAPPDATA%\UpdateHub\data`).
pub fn default_storage_dir() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("io", "UpdateHub", "UpdateHub") {
        return proj.data_local_dir().to_path_buf();
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("updatehub_data")
}

/// Returns the bootstrap file location inside the standard config directory.
fn bootstrap_file_path() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("io", "UpdateHub", "UpdateHub") {
        return proj.config_local_dir().join("bootstrap.json");
    }
    default_storage_dir().join("bootstrap.json")
}

/// Resolves the active storage directory (custom if previously persisted, otherwise default).
pub fn resolve_storage_dir() -> PathBuf {
    let bootstrap_path = bootstrap_file_path();
    if let Ok(content) = std::fs::read_to_string(&bootstrap_path)
        && let Ok(cfg) = serde_json::from_str::<BootstrapConfig>(&content)
        && !cfg.storage_dir.as_os_str().is_empty()
    {
        return cfg.storage_dir;
    }
    default_storage_dir()
}

/// Persists the chosen storage directory pointer so future launches open the right DB.
pub fn save_storage_dir_pointer(dir: &Path) -> Result<()> {
    let bootstrap_path = bootstrap_file_path();
    if let Some(parent) = bootstrap_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create config directory {}", parent.display()))?;
    }
    std::fs::create_dir_all(dir)
        .with_context(|| format!("Failed to create storage directory {}", dir.display()))?;

    let payload = serde_json::to_string_pretty(&BootstrapConfig {
        storage_dir: dir.to_path_buf(),
    })?;
    std::fs::write(&bootstrap_path, payload).with_context(|| {
        format!(
            "Failed to write bootstrap config {}",
            bootstrap_path.display()
        )
    })?;
    Ok(())
}

/// Returns the SQLite database path inside a storage directory.
pub fn database_path(storage_dir: &Path) -> PathBuf {
    storage_dir.join("updatehub.db")
}

/// Returns the logs directory inside a storage directory.
pub fn logs_dir(storage_dir: &Path) -> PathBuf {
    storage_dir.join("logs")
}

/// Opens an existing directory or highlights a file in Windows File Explorer.
pub fn open_in_file_explorer(path: &Path) -> Result<()> {
    if !path.exists() {
        anyhow::bail!("Path does not exist: {}", path.display());
    }

    #[cfg(windows)]
    {
        use std::process::Command;
        let mut cmd = Command::new("explorer.exe");
        if path.is_file() {
            cmd.arg(format!("/select,{}", path.display()));
        } else {
            cmd.arg(path);
        }
        cmd.spawn()
            .with_context(|| format!("Failed to open Explorer for {}", path.display()))?;
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = path;
        anyhow::bail!("File Explorer is only supported on Windows");
    }
}
