//! Core domain models for UpdateHub.

use crate::self_update::{DEFAULT_SELF_UPDATE_REPO, SelfUpdateChannel};
use crate::utils::i18n::{I18n, Language};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Origin from which an installed application or update was discovered.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AppSource {
    WinGet,
    RegistryMachine,
    RegistryUser,
    Msix,
    Custom(String),
}

impl AppSource {
    pub fn as_db_str(&self) -> String {
        match self {
            Self::WinGet => "winget".to_string(),
            Self::RegistryMachine => "registry_machine".to_string(),
            Self::RegistryUser => "registry_user".to_string(),
            Self::Msix => "msix".to_string(),
            Self::Custom(name) => format!("custom:{name}"),
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "winget" => Self::WinGet,
            "registry_machine" => Self::RegistryMachine,
            "registry_user" => Self::RegistryUser,
            "msix" => Self::Msix,
            other => {
                if let Some(name) = other.strip_prefix("custom:") {
                    Self::Custom(name.to_string())
                } else {
                    Self::RegistryMachine
                }
            }
        }
    }

    pub fn display_label(&self, i18n: I18n) -> String {
        match self {
            Self::WinGet => "WinGet".to_string(),
            Self::RegistryMachine => i18n
                .tr("Registro (Sistema)", "Registry (System)", "注册表（系统）")
                .to_string(),
            Self::RegistryUser => i18n
                .tr("Registro (Usuário)", "Registry (User)", "注册表（用户）")
                .to_string(),
            Self::Msix => "Microsoft Store / MSIX".to_string(),
            Self::Custom(name) => format!(
                "{} ({name})",
                i18n.tr("Personalizada", "Custom", "自定义来源")
            ),
        }
    }
}

/// High-level software category used for filtering in the Applications view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AppCategory {
    Development,
    Browser,
    Media,
    Communication,
    Gaming,
    Productivity,
    Utilities,
    Security,
    Runtime,
    Other,
}

impl AppCategory {
    pub const ALL: [Self; 10] = [
        Self::Development,
        Self::Browser,
        Self::Media,
        Self::Communication,
        Self::Gaming,
        Self::Productivity,
        Self::Utilities,
        Self::Security,
        Self::Runtime,
        Self::Other,
    ];

    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Development => "development",
            Self::Browser => "browser",
            Self::Media => "media",
            Self::Communication => "communication",
            Self::Gaming => "gaming",
            Self::Productivity => "productivity",
            Self::Utilities => "utilities",
            Self::Security => "security",
            Self::Runtime => "runtime",
            Self::Other => "other",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "development" => Self::Development,
            "browser" => Self::Browser,
            "media" => Self::Media,
            "communication" => Self::Communication,
            "gaming" => Self::Gaming,
            "productivity" => Self::Productivity,
            "utilities" => Self::Utilities,
            "security" => Self::Security,
            "runtime" => Self::Runtime,
            _ => Self::Other,
        }
    }

    pub fn label(self, i18n: I18n) -> &'static str {
        match self {
            Self::Development => i18n.tr("Desenvolvimento", "Development", "开发工具"),
            Self::Browser => i18n.tr("Navegadores", "Browsers", "浏览器"),
            Self::Media => i18n.tr("Mídia e Design", "Media & Design", "影音与设计"),
            Self::Communication => i18n.tr("Comunicação", "Communication", "社交通讯"),
            Self::Gaming => i18n.tr("Jogos", "Gaming", "游戏娱乐"),
            Self::Productivity => i18n.tr("Produtividade", "Productivity", "效率办公"),
            Self::Utilities => i18n.tr("Utilitários", "Utilities", "实用工具"),
            Self::Security => i18n.tr("Segurança", "Security", "安全防护"),
            Self::Runtime => i18n.tr("Runtimes e Drivers", "Runtimes & Drivers", "运行库与驱动"),
            Self::Other => i18n.tr("Outros", "Other", "其他"),
        }
    }

    /// Classifies an installed application into a category using name, publisher, and package ID.
    pub fn infer(name: &str, publisher: Option<&str>, package_id: Option<&str>) -> Self {
        let combined = format!(
            "{} {} {}",
            name.to_ascii_lowercase(),
            publisher.unwrap_or_default().to_ascii_lowercase(),
            package_id.unwrap_or_default().to_ascii_lowercase()
        );

        let contains_any = |keys: &[&str]| keys.iter().any(|k| combined.contains(k));

        if contains_any(&[
            "chrome",
            "firefox",
            "edge",
            "brave",
            "opera",
            "vivaldi",
            "zen browser",
            "waterfox",
            "tor browser",
        ]) {
            Self::Browser
        } else if contains_any(&[
            "visual studio",
            "vscode",
            "git",
            "python",
            "rust",
            "node.js",
            "nodejs",
            "docker",
            "jetbrains",
            "intellij",
            "pycharm",
            "cursor",
            "antigravity",
            "postman",
            "insomnia",
            "cmake",
            "llvm",
            "go programming",
            "jdk",
            "sdk",
            "powershell",
            "windows terminal",
            "neovim",
            "sublime",
            "notepad++",
            "dbeaver",
            "pgadmin",
        ]) {
            Self::Development
        } else if contains_any(&[
            "steam",
            "epic games",
            "ubisoft",
            "ea app",
            "origin",
            "battle.net",
            "gog galaxy",
            "riot",
            "xbox",
            "minecraft",
            "roblox",
            "playnite",
        ]) {
            Self::Gaming
        } else if contains_any(&[
            "discord",
            "slack",
            "telegram",
            "whatsapp",
            "zoom",
            "teams",
            "signal",
            "skype",
            "thunderbird",
        ]) {
            Self::Communication
        } else if contains_any(&[
            "vlc",
            "spotify",
            "obs",
            "blender",
            "gimp",
            "inkscape",
            "audacity",
            "ffmpeg",
            "adobe",
            "photoshop",
            "premiere",
            "davinci",
            "handbrake",
            "mpv",
            "kdenlive",
            "figma",
            "canva",
            "paint.net",
            "itunes",
        ]) {
            Self::Media
        } else if contains_any(&[
            "redistributable",
            "vcredist",
            ".net",
            "dotnet",
            "directx",
            "vulkan",
            "webview2",
            "nvidia",
            "amd ",
            "radeon",
            "realtek",
            "intel(r)",
            "opengl",
            "java ",
            "codec",
            "extension",
            "extensão",
            "extensões",
            "runtime",
        ]) {
            Self::Runtime
        } else if contains_any(&[
            "1password",
            "bitwarden",
            "keepass",
            "malwarebytes",
            "kaspersky",
            "bitdefender",
            "norton",
            "protonvpn",
            "wireguard",
            "openvpn",
            "tailscale",
            "mullvad",
            "veracrypt",
            "gpg",
        ]) {
            Self::Security
        } else if contains_any(&[
            "office",
            "libreoffice",
            "notion",
            "obsidian",
            "evernote",
            "onenote",
            "trello",
            "acrobat",
            "foxit",
            "sumatrapdf",
            "chatgpt",
            "claude",
        ]) {
            Self::Productivity
        } else if contains_any(&[
            "7-zip",
            "7zip",
            "winrar",
            "everything",
            "powertoys",
            "rufus",
            "cpu-z",
            "hwinfo",
            "crystaldisk",
            "wiztree",
            "treesize",
            "sharex",
            "greenshot",
            "autohotkey",
            "sysinternals",
            "ccleaner",
            "bleachbit",
            "winscp",
            "putty",
            "filezilla",
        ]) {
            Self::Utilities
        } else {
            Self::Other
        }
    }
}

/// Represents a deduplicated installed software entry managed by UpdateHub.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Application {
    /// Deterministic internal identifier (derived from WinGet ID or normalized Registry identity).
    pub id: String,
    pub name: String,
    pub version: String,
    pub publisher: Option<String>,
    pub install_location: Option<String>,
    /// Official WinGet package ID when known (e.g., `Microsoft.VisualStudioCode`).
    pub package_id: Option<String>,
    pub source: AppSource,
    pub uninstall_command: Option<String>,
    pub quiet_uninstall_command: Option<String>,
    pub category: AppCategory,
    pub is_ignored: bool,
    pub can_uninstall: bool,
    pub detected_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Represents an available software update detected by WinGet or a custom metadata source.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvailableUpdate {
    pub app_id: String,
    pub app_name: String,
    pub package_id: String,
    pub installed_version: String,
    pub available_version: String,
    pub source: AppSource,
    pub is_ignored: bool,
    pub detected_at: DateTime<Utc>,
}

/// Live execution state of an individual update task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateStatus {
    Idle,
    Queued,
    Downloading,
    Installing,
    Verifying,
    Completed,
    AlreadyUpToDate,
    Failed,
    Cancelled,
}

impl UpdateStatus {
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Queued | Self::Downloading | Self::Installing | Self::Verifying
        )
    }

    pub fn is_cancellable(self) -> bool {
        // Safe to cancel while queued or downloading; never forcibly kill an active MSI/installer mid-write.
        matches!(self, Self::Queued | Self::Downloading)
    }

    pub fn label(self, i18n: I18n) -> &'static str {
        match self {
            Self::Idle => i18n.status_idle(),
            Self::Queued => i18n.status_queued(),
            Self::Downloading => i18n.status_downloading(),
            Self::Installing => i18n.status_installing(),
            Self::Verifying => i18n.status_verifying(),
            Self::Completed => i18n.status_completed(),
            Self::AlreadyUpToDate => i18n.status_already_up_to_date(),
            Self::Failed => i18n.status_failed(),
            Self::Cancelled => i18n.status_cancelled(),
        }
    }
}

/// Real-time progress snapshot for an update operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgress {
    pub app_id: String,
    pub package_id: String,
    pub app_name: String,
    pub previous_version: String,
    pub target_version: String,
    pub status: UpdateStatus,
    pub progress_fraction: Option<f32>,
    pub stage_message: String,
    pub log_lines: Vec<String>,
    pub error_message: Option<String>,
    pub exit_code: Option<i32>,
}

/// Final outcome stored in `UpdateHistory`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateOutcome {
    Success,
    AlreadyUpToDate,
    Failed,
    Cancelled,
}

impl UpdateOutcome {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::AlreadyUpToDate => "already_up_to_date",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "success" => Self::Success,
            "already_up_to_date" => Self::AlreadyUpToDate,
            "cancelled" => Self::Cancelled,
            _ => Self::Failed,
        }
    }
}

/// Persisted record of a completed/failed/cancelled update operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateHistoryEntry {
    pub id: i64,
    pub app_id: String,
    pub app_name: String,
    pub package_id: String,
    pub previous_version: String,
    pub new_version: String,
    pub operated_at: DateTime<Utc>,
    pub result: UpdateOutcome,
    pub source: AppSource,
    pub error_message: Option<String>,
    pub exit_code: Option<i32>,
    pub log_excerpt: Option<String>,
}

/// Persisted record of a system scan execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanHistoryEntry {
    pub id: i64,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    pub apps_detected: usize,
    pub updates_found: usize,
    pub winget_available: bool,
    pub status: String,
    pub error_message: Option<String>,
}

/// User interface color theme selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    System,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "system" => Self::System,
            _ => Self::Dark,
        }
    }
}

/// Optional HTTPS metadata source for future/custom software catalogs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomSourceConfig {
    pub name: String,
    pub manifest_url: String,
    pub enabled: bool,
}

/// Persistent application settings stored in SQLite (`Settings` table).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub language: Language,
    pub auto_check_enabled: bool,
    pub check_interval_minutes: u32,
    pub start_with_windows: bool,
    pub notifications_enabled: bool,
    pub notify_on_updates_found: bool,
    pub notify_on_scan_complete: bool,
    pub notify_on_update_result: bool,
    pub batch_max_concurrency: usize,
    pub non_interactive_winget: bool,
    pub log_level: String,
    pub storage_dir: PathBuf,
    pub custom_sources: Vec<CustomSourceConfig>,
    pub self_update_channel: SelfUpdateChannel,
    pub self_update_repo: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            language: Language::PtBr,
            auto_check_enabled: true,
            check_interval_minutes: 180, // 3 hours
            start_with_windows: false,
            notifications_enabled: true,
            notify_on_updates_found: true,
            notify_on_scan_complete: false,
            notify_on_update_result: true,
            batch_max_concurrency: 1,
            non_interactive_winget: true,
            log_level: "info".to_string(),
            storage_dir: crate::utils::paths::resolve_storage_dir(),
            custom_sources: Vec::new(),
            self_update_channel: SelfUpdateChannel::Experimental,
            self_update_repo: DEFAULT_SELF_UPDATE_REPO.to_string(),
        }
    }
}

/// Diagnostic availability status of WinGet on the local machine.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WinGetStatus {
    pub available: bool,
    pub version: Option<String>,
    pub error_detail: Option<String>,
}

/// Summary counters displayed on the Overview dashboard.
#[derive(Debug, Clone, Default)]
pub struct DashboardStats {
    pub total_apps: usize,
    pub available_updates: usize,
    pub up_to_date_apps: usize,
    pub ignored_apps: usize,
    pub last_scan_at: Option<DateTime<Utc>>,
    pub next_auto_scan_at: Option<DateTime<Utc>>,
}
