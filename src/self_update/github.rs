//! GitHub Releases API client for UpdateHub's standalone self-updater.
//!
//! Queries official GitHub Releases for both Stable (`prerelease == false`) and
//! Experimental (`prerelease == true` or newer releases) channels.

use crate::core::version::{compare_versions, is_newer_version};
use crate::self_update::{
    SelfUpdateChannel, SelfUpdateRelease, parse_update_log, validate_github_repo_localized,
};
use crate::utils::i18n::I18n;
use reqwest::Client;
use serde::Deserialize;
use std::cmp::Ordering;
use std::time::Duration;
use thiserror::Error;
use tracing::{debug, info, warn};

/// Errors specific to querying GitHub Releases for UpdateHub updates.
#[derive(Debug, Error)]
pub enum SelfUpdateCheckError {
    #[error("Invalid repository configuration: {0}")]
    InvalidRepository(String),

    #[error("No published releases found for repository '{repo}'")]
    NoReleasesFound { repo: String },

    #[error("GitHub API rate limit exceeded; please retry in a few minutes")]
    RateLimited,

    #[error("Network error while contacting GitHub Releases: {0}")]
    Network(String),

    #[error("Unexpected HTTP status {status} from GitHub Releases")]
    HttpStatus { status: u16 },

    #[error("Failed to parse GitHub Releases response: {0}")]
    Parse(String),
}

impl SelfUpdateCheckError {
    pub fn user_message(&self, i18n: I18n) -> String {
        match self {
            Self::InvalidRepository(msg) => format!(
                "{}: {msg}",
                i18n.tr(
                    "Repositório GitHub inválido",
                    "Invalid GitHub repository",
                    "无效的 GitHub 仓库"
                )
            ),
            Self::NoReleasesFound { repo } => format!(
                "{} ({repo}).",
                i18n.tr(
                    "Nenhuma release publicada foi encontrada neste repositório GitHub",
                    "No published release was found for this GitHub repository",
                    "未在此 GitHub 仓库中找到已发布的版本"
                )
            ),
            Self::RateLimited => i18n
                .tr(
                    "Limite de consultas da API do GitHub atingido temporariamente. Tente novamente em alguns minutos.",
                    "GitHub API rate limit temporarily reached. Please try again in a few minutes.",
                    "已暂时达到 GitHub API 请求频率限制，请几分钟后重试。",
                )
                .to_string(),
            Self::Network(detail) => format!(
                "{} ({detail})",
                i18n.tr(
                    "Falha de conexão ao consultar atualizações do UpdateHub no GitHub. Verifique sua internet.",
                    "Connection error while checking GitHub Releases for UpdateHub updates. Check your internet connection.",
                    "连接 GitHub Releases 检查 UpdateHub 更新失败，请检查网络连接。"
                )
            ),
            Self::HttpStatus { status } => format!(
                "{} (HTTP {status}).",
                i18n.tr(
                    "O GitHub Releases retornou um erro inesperado",
                    "GitHub Releases returned an unexpected error",
                    "GitHub Releases 返回了意外错误"
                )
            ),
            Self::Parse(detail) => format!(
                "{}: {detail}",
                i18n.tr(
                    "Resposta inválida recebida do GitHub Releases",
                    "Invalid response payload received from GitHub Releases",
                    "收到来自 GitHub Releases 的无效响应数据"
                )
            ),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubReleaseDto {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<GitHubAssetDto>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubAssetDto {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

/// Checks GitHub Releases for a newer UpdateHub version according to the active [`SelfUpdateChannel`].
///
/// - **Stable**: considers only non-draft, non-prerelease releases newer than `current_version`.
/// - **Experimental**: considers non-draft releases including pre-releases (`prerelease == true`),
///   selecting the newest version strictly greater than `current_version`.
pub async fn check_github_releases(
    repo: &str,
    current_version: &str,
    channel: SelfUpdateChannel,
    i18n: I18n,
) -> Result<Option<SelfUpdateRelease>, SelfUpdateCheckError> {
    let valid_repo = validate_github_repo_localized(repo, i18n)
        .map_err(SelfUpdateCheckError::InvalidRepository)?;

    let client = Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(format!("UpdateHub/{current_version}"))
        .build()
        .map_err(|e| SelfUpdateCheckError::Network(e.to_string()))?;

    let api_url = format!("https://api.github.com/repos/{valid_repo}/releases?per_page=20");
    info!(repo = %valid_repo, ?channel, current_version, "Checking GitHub Releases for UpdateHub self-update");

    let resp = client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|e| SelfUpdateCheckError::Network(e.to_string()))?;

    let status = resp.status().as_u16();
    match status {
        200 => {}
        404 => {
            return Err(SelfUpdateCheckError::NoReleasesFound { repo: valid_repo });
        }
        403 | 429 => return Err(SelfUpdateCheckError::RateLimited),
        other => return Err(SelfUpdateCheckError::HttpStatus { status: other }),
    }

    let releases: Vec<GitHubReleaseDto> = resp
        .json()
        .await
        .map_err(|e| SelfUpdateCheckError::Parse(e.to_string()))?;

    if releases.is_empty() {
        return Err(SelfUpdateCheckError::NoReleasesFound { repo: valid_repo });
    }

    let selected = select_best_release(&releases, current_version, channel, i18n);
    if let Some(ref rel) = selected {
        info!(
            version = %rel.version,
            prerelease = rel.is_prerelease,
            ?channel,
            "Found UpdateHub self-update release"
        );
    } else {
        debug!(repo = %valid_repo, ?channel, "UpdateHub is up to date");
    }
    Ok(selected)
}

/// Pure, unit-testable release selection logic for Stable vs Experimental channels.
pub fn select_best_release(
    releases: &[GitHubReleaseDto],
    current_version: &str,
    channel: SelfUpdateChannel,
    i18n: I18n,
) -> Option<SelfUpdateRelease> {
    let mut candidates: Vec<(&GitHubReleaseDto, String)> = releases
        .iter()
        .filter(|r| !r.draft)
        .filter(|r| match channel {
            SelfUpdateChannel::Stable => !r.prerelease,
            SelfUpdateChannel::Experimental => true,
        })
        .map(|r| (r, normalize_tag_version(&r.tag_name)))
        .filter(|(_, ver)| !ver.is_empty() && is_newer_version(current_version, ver))
        .collect();

    if candidates.is_empty() {
        return None;
    }

    // Sort highest version first; in Experimental mode, if versions match identically prefer pre-release tag metadata.
    candidates.sort_by(|(a_dto, a_ver), (b_dto, b_ver)| {
        compare_versions(b_ver, a_ver).then_with(|| match (a_dto.prerelease, b_dto.prerelease) {
            (true, false) if channel == SelfUpdateChannel::Experimental => Ordering::Less,
            (false, true) if channel == SelfUpdateChannel::Experimental => Ordering::Greater,
            _ => Ordering::Equal,
        })
    });

    let (best, version) = candidates.into_iter().next()?;
    Some(map_dto_to_release(best, version, channel, i18n))
}

fn map_dto_to_release(
    dto: &GitHubReleaseDto,
    version: String,
    channel: SelfUpdateChannel,
    i18n: I18n,
) -> SelfUpdateRelease {
    let body = dto.body.as_deref().unwrap_or_default();
    let changelog = parse_update_log(body, i18n);
    let (pkg_asset, checksum_asset) = select_windows_assets(&dto.assets);

    let title = dto
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("UpdateHub {version}"));

    SelfUpdateRelease {
        version,
        tag_name: dto.tag_name.clone(),
        title,
        is_prerelease: dto.prerelease,
        channel,
        changelog,
        published_at: dto.published_at.clone(),
        html_url: dto.html_url.clone(),
        asset_name: pkg_asset.map(|a| a.name.clone()),
        asset_download_url: pkg_asset.map(|a| a.browser_download_url.clone()),
        asset_size_bytes: pkg_asset.map(|a| a.size),
        checksums_url: checksum_asset.map(|a| a.browser_download_url.clone()),
        expected_sha256: None,
        is_simulated: false,
    }
}

/// Picks the best Windows x64 downloadable artifact (`.zip` or `.exe`) and companion checksum file.
fn select_windows_assets(
    assets: &[GitHubAssetDto],
) -> (Option<&GitHubAssetDto>, Option<&GitHubAssetDto>) {
    let checksum = assets.iter().find(|a| {
        let lower = a.name.to_ascii_lowercase();
        lower == "sha256sums.txt" || lower.ends_with(".sha256") || lower.contains("sha256")
    });

    // Priority 1: Windows x64 ZIP (matches `.github/workflows/release.yml`)
    let pkg = assets
        .iter()
        .find(|a| {
            let l = a.name.to_ascii_lowercase();
            l.ends_with(".zip") && l.contains("win") && (l.contains("x64") || l.contains("64"))
        })
        // Priority 2: Direct Windows x64 `.exe`
        .or_else(|| {
            assets.iter().find(|a| {
                let l = a.name.to_ascii_lowercase();
                l.ends_with(".exe") && !l.contains("setup")
            })
        })
        // Priority 3: Any `.zip` archive
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".zip"))
        })
        // Priority 4: Any `.exe`
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        });

    if pkg.is_none() && !assets.is_empty() {
        warn!("GitHub release contained assets, but none matched a Windows x64 package");
    }

    (pkg, checksum)
}

/// Normalizes a GitHub release tag such as `"v0.1.1"` or `"v0.1.1-beta.1"` into `"0.1.1"` / `"0.1.1-beta.1"`.
pub fn normalize_tag_version(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).trim().to_string()
}

/// Parses a standard `SHA256SUMS.txt` file (`<64-hex>  <filename>`) and extracts the digest for `target_filename`.
pub fn parse_sha256_manifest(content: &str, target_filename: &str) -> Option<String> {
    let target_lower = target_filename.trim().to_ascii_lowercase();
    let mut single_hash_fallback: Option<String> = None;
    let mut hash_count = 0usize;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        if !is_valid_sha256_hex(hash) {
            continue;
        }
        if let Some(file_col) = parts.next() {
            let clean_name = file_col
                .trim_start_matches('*')
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(file_col)
                .to_ascii_lowercase();
            if clean_name == target_lower {
                return Some(hash.to_ascii_lowercase());
            }
            // Explicit filename present and did not match; never use as bare-hash fallback
            single_hash_fallback = None;
        } else {
            hash_count += 1;
            single_hash_fallback = Some(hash.to_ascii_lowercase());
        }
    }

    // Only accept a bare single-digest `.sha256` file that contained no explicit filename.
    if hash_count == 1 {
        return single_hash_fallback;
    }

    None
}

pub fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::i18n::Language;

    fn sample_releases() -> Vec<GitHubReleaseDto> {
        vec![
            GitHubReleaseDto {
                tag_name: "v0.1.1-rc.1".to_string(),
                name: Some("UpdateHub 0.1.1 Experimental".to_string()),
                body: Some(
                    "- Melhorias implementadas.\n- Correções realizadas.\n- Novos recursos adicionados.\n- Otimizações de desempenho."
                        .to_string(),
                ),
                draft: false,
                prerelease: true,
                published_at: Some("2026-12-16T00:00:00Z".to_string()),
                html_url: "https://github.com/updatehub-rs/updatehub/releases/tag/v0.1.1-rc.1"
                    .to_string(),
                assets: vec![
                    GitHubAssetDto {
                        name: "UpdateHub-v0.1.1-rc.1-windows-x64.zip".to_string(),
                        browser_download_url: "https://github.com/updatehub-rs/updatehub/releases/download/v0.1.1-rc.1/UpdateHub-v0.1.1-rc.1-windows-x64.zip".to_string(),
                        size: 15_400_000,
                    },
                    GitHubAssetDto {
                        name: "SHA256SUMS.txt".to_string(),
                        browser_download_url: "https://github.com/updatehub-rs/updatehub/releases/download/v0.1.1-rc.1/SHA256SUMS.txt".to_string(),
                        size: 128,
                    },
                ],
            },
            GitHubReleaseDto {
                tag_name: "v0.1.0".to_string(),
                name: Some("UpdateHub 0.1.0".to_string()),
                body: Some("- Initial release".to_string()),
                draft: false,
                prerelease: false,
                published_at: Some("2026-12-15T00:00:00Z".to_string()),
                html_url: "https://github.com/updatehub-rs/updatehub/releases/tag/v0.1.0"
                    .to_string(),
                assets: vec![],
            },
        ]
    }

    #[test]
    fn stable_channel_ignores_prereleases_while_experimental_surfaces_them() {
        let releases = sample_releases();
        let i18n = I18n::new(Language::PtBr);

        // Stable channel sees only v0.1.0 -> already up to date on 0.1.0
        let stable_res = select_best_release(&releases, "0.1.0", SelfUpdateChannel::Stable, i18n);
        assert!(stable_res.is_none());

        // Experimental channel immediately surfaces v0.1.1-rc.1 with full UPDATE LOG & assets
        let exp_res =
            select_best_release(&releases, "0.1.0", SelfUpdateChannel::Experimental, i18n)
                .expect("expected prerelease on Experimental channel");
        assert_eq!(exp_res.version, "0.1.1-rc.1");
        assert!(exp_res.is_prerelease);
        assert_eq!(exp_res.changelog.len(), 4);
        assert_eq!(
            exp_res.asset_name.as_deref(),
            Some("UpdateHub-v0.1.1-rc.1-windows-x64.zip")
        );
        assert!(exp_res.checksums_url.is_some());
    }

    #[test]
    fn stable_channel_detects_0_1_1_release() {
        let mut releases = sample_releases();
        releases.push(GitHubReleaseDto {
            tag_name: "v0.1.1".to_string(),
            name: Some("UpdateHub 0.1.1".to_string()),
            body: Some("- Correções críticas.\n- Novo motor.".to_string()),
            draft: false,
            prerelease: false,
            published_at: None,
            html_url: "https://github.com/updatehub-rs/updatehub/releases/tag/v0.1.1".to_string(),
            assets: vec![],
        });

        let res = select_best_release(
            &releases,
            "0.1.0",
            SelfUpdateChannel::Stable,
            I18n::new(Language::PtBr),
        )
        .expect("expected stable 0.1.1");
        assert_eq!(res.version, "0.1.1");
        assert!(!res.is_prerelease);
    }

    #[test]
    fn parses_sha256sums_manifest() {
        let hash = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
        let manifest = format!("{hash}  UpdateHub-v0.1.1-windows-x64.zip\n");
        assert_eq!(
            parse_sha256_manifest(&manifest, "UpdateHub-v0.1.1-windows-x64.zip").as_deref(),
            Some(hash)
        );
        assert!(parse_sha256_manifest(&manifest, "other.zip").is_none());
    }
}
