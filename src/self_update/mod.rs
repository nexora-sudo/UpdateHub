//! Standalone self-update subsystem for UpdateHub.
//!
//! Completely independent from third-party application updates (`core::updater` / `winget`).
//! Supports Stable and Experimental (pre-release) channels via GitHub Releases,
//! SHA-256 file integrity validation, and pure-Rust Windows binary staging & restart.

pub mod github;
pub mod installer;

use crate::utils::i18n::I18n;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Default GitHub repository (`owner/repo`) queried for official UpdateHub releases.
pub const DEFAULT_SELF_UPDATE_REPO: &str = "nexora-sudo/UpdateHub";

/// Release channel used exclusively by the UpdateHub self-updater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SelfUpdateChannel {
    #[default]
    Stable,
    /// Pre-release / testing channel (displayed as "Experimental" in the UI).
    Experimental,
}

impl SelfUpdateChannel {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Experimental => "experimental",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "experimental" | "debug" | "prerelease" => Self::Experimental,
            _ => Self::Stable,
        }
    }

    pub fn display_label(self, i18n: I18n) -> &'static str {
        match self {
            Self::Stable => i18n.tr("Estável", "Stable", "稳定版"),
            Self::Experimental => i18n.tr("Experimental", "Experimental", "实验版"),
        }
    }

    pub fn is_experimental(self) -> bool {
        matches!(self, Self::Experimental)
    }
}

/// Metadata for a discovered UpdateHub release from GitHub Releases.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfUpdateRelease {
    pub version: String,
    pub tag_name: String,
    pub title: String,
    pub is_prerelease: bool,
    pub channel: SelfUpdateChannel,
    pub changelog: Vec<String>,
    pub published_at: Option<String>,
    pub html_url: String,
    pub asset_name: Option<String>,
    pub asset_download_url: Option<String>,
    pub asset_size_bytes: Option<u64>,
    pub checksums_url: Option<String>,
    pub expected_sha256: Option<String>,
    #[serde(default)]
    pub is_simulated: bool,
}

/// Live UI/lifecycle state for the UpdateHub self-updater.
#[derive(Debug, Clone, Default)]
pub enum SelfUpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate {
        checked_at: DateTime<Utc>,
        latest_seen: Option<String>,
    },
    UpdateAvailable {
        release: SelfUpdateRelease,
        checked_at: DateTime<Utc>,
    },
    Downloading {
        release: SelfUpdateRelease,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    Verifying {
        release: SelfUpdateRelease,
    },
    ReadyToRestart {
        release: SelfUpdateRelease,
        staged_exe: PathBuf,
        verified_sha256: String,
    },
    Error {
        message: String,
        checked_at: DateTime<Utc>,
    },
}

impl SelfUpdateState {
    /// Returns the newly available release if one is ready for user attention.
    pub fn available_release(&self) -> Option<&SelfUpdateRelease> {
        match self {
            Self::UpdateAvailable { release, .. }
            | Self::Downloading { release, .. }
            | Self::Verifying { release }
            | Self::ReadyToRestart { release, .. } => Some(release),
            _ => None,
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading { .. } | Self::Verifying { .. }
        )
    }
}

/// Asynchronous events emitted solely by the UpdateHub self-updater.
#[derive(Debug, Clone)]
pub enum SelfUpdateEvent {
    CheckCompleted(Result<Option<SelfUpdateRelease>, String>),
    DownloadProgress {
        release: SelfUpdateRelease,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
    },
    Verifying {
        release: SelfUpdateRelease,
    },
    ReadyToRestart {
        release: SelfUpdateRelease,
        staged_exe: PathBuf,
        verified_sha256: String,
    },
    Failed(String),
}

/// Validates a GitHub `owner/repo` slug strictly and returns a localized error message if invalid.
pub fn validate_github_repo_localized(repo: &str, i18n: I18n) -> Result<String, String> {
    let trimmed = repo.trim().trim_matches('/');
    let format_err = || {
        i18n.tr(
            "Use o formato proprietario/repositorio (ex.: nexora-sudo/UpdateHub)",
            "Use the format owner/repository (e.g., nexora-sudo/UpdateHub)",
            "请使用 所有者/仓库名 格式（例如：nexora-sudo/UpdateHub）",
        )
        .to_string()
    };
    let Some((owner, name)) = trimmed.split_once('/') else {
        return Err(format_err());
    };
    if owner.is_empty() || name.is_empty() || name.contains('/') {
        return Err(format_err());
    }
    let valid_part = |s: &str| {
        s.len() <= 100
            && !s.contains("..")
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !valid_part(owner) || !valid_part(name) {
        return Err(format!(
            "{}: '{trimmed}'",
            i18n.tr(
                "Repositório GitHub inválido",
                "Invalid GitHub repository",
                "无效的 GitHub 仓库"
            )
        ));
    }
    Ok(format!("{owner}/{name}"))
}

/// Validates a GitHub `owner/repo` slug strictly to prevent URL path injection.
pub fn validate_github_repo(repo: &str) -> Result<String, String> {
    validate_github_repo_localized(repo, I18n::new(crate::utils::i18n::Language::EnUs))
}

/// Extracts clean, concise bullet items from GitHub Release markdown notes for `UPDATE LOG`.
pub fn parse_update_log(markdown: &str, i18n: I18n) -> Vec<String> {
    let mut items = Vec::new();
    for raw_line in markdown.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Skip markdown headings, horizontal rules, HTML comments, and checksums tables
        if trimmed.starts_with('#')
            || trimmed.starts_with("---")
            || trimmed.starts_with("***")
            || trimmed.starts_with("<!--")
            || trimmed.starts_with("|")
        {
            continue;
        }

        let cleaned = trimmed
            .trim_start_matches(['-', '*', '•', '+'])
            .trim()
            .replace("**", "")
            .replace("__", "")
            .replace('`', "");

        if !cleaned.is_empty() {
            items.push(cleaned);
        }
        if items.len() >= 30 {
            break;
        }
    }

    if items.is_empty() {
        items.push(
            i18n.tr(
                "Melhorias gerais de estabilidade, desempenho e segurança.",
                "General stability, performance, and security improvements.",
                "常规稳定性、性能及安全性改进。",
            )
            .to_string(),
        );
    }

    items
}

/// Builds a clearly labeled local preview release (`1.1.1`) for testing the self-updater UI
/// inside the **Experimental** channel without publishing to GitHub Releases.
pub fn simulated_experimental_release(i18n: I18n) -> SelfUpdateRelease {
    SelfUpdateRelease {
        version: "1.1.1".to_string(),
        tag_name: i18n
            .tr(
                "v1.1.1 (simulação)",
                "v1.1.1 (simulation)",
                "v1.1.1（本地模拟）",
            )
            .to_string(),
        title: "UpdateHub 1.1.1".to_string(),
        is_prerelease: true,
        channel: SelfUpdateChannel::Experimental,
        changelog: vec![
            i18n.tr(
                "Melhorias implementadas.",
                "Improvements implemented.",
                "已完成功能改进与体验优化。",
            )
            .to_string(),
            i18n.tr(
                "Correções realizadas.",
                "Bug fixes applied.",
                "已修复已知问题。",
            )
            .to_string(),
            i18n.tr(
                "Novos recursos adicionados.",
                "New features added.",
                "已新增实用功能。",
            )
            .to_string(),
            i18n.tr(
                "Otimizações de desempenho.",
                "Performance optimizations.",
                "已提升运行与渲染性能。",
            )
            .to_string(),
        ],
        published_at: Some(Utc::now().to_rfc3339()),
        html_url: String::new(),
        asset_name: Some(
            i18n.tr(
                "Simulação local (nenhum download será feito)",
                "Local preview (no download will be performed)",
                "本地模拟预览（不会执行实际下载）",
            )
            .to_string(),
        ),
        asset_download_url: None,
        asset_size_bytes: None,
        checksums_url: None,
        expected_sha256: None,
        is_simulated: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::i18n::Language;

    #[test]
    fn validates_github_repo_slugs() {
        assert_eq!(
            validate_github_repo("updatehub-rs/updatehub").unwrap(),
            "updatehub-rs/updatehub"
        );
        assert_eq!(
            validate_github_repo("  my-org/UpdateHub.App  ").unwrap(),
            "my-org/UpdateHub.App"
        );
        assert!(validate_github_repo("no-slash").is_err());
        assert!(validate_github_repo("owner/repo/extra").is_err());
        assert!(validate_github_repo("../evil/repo").is_err());
    }

    #[test]
    fn parses_release_notes_into_clean_update_log() {
        let md = r#"
## What's Changed
- **Melhorias implementadas** no motor de detecção.
* Correções realizadas no layout.
- Novos recursos adicionados (`Canal Experimental`).
---
- Otimizações de desempenho.
"#;
        let log = parse_update_log(md, I18n::new(Language::PtBr));
        assert_eq!(log.len(), 4);
        assert_eq!(log[0], "Melhorias implementadas no motor de detecção.");
        assert_eq!(log[1], "Correções realizadas no layout.");
        assert_eq!(log[2], "Novos recursos adicionados (Canal Experimental).");
        assert_eq!(log[3], "Otimizações de desempenho.");
    }
}
