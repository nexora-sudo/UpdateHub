//! Pure-Rust self-update downloader, SHA-256 integrity verifier, ZIP extractor,
//! and atomic Windows executable swapper.

use crate::self_update::github::parse_sha256_manifest;
use crate::self_update::{SelfUpdateEvent, SelfUpdateRelease};
use crate::utils::i18n::I18n;
use crate::utils::security::validate_https_url;
use anyhow::{Context, Result};
use reqwest::Client;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::sync::mpsc;
use tracing::{info, warn};

/// Errors raised during download, SHA-256 verification, extraction, or installation.
#[derive(Debug, Error)]
pub enum SelfInstallError {
    #[error("Release does not provide a downloadable Windows x64 package")]
    MissingAsset,

    #[error("Download URL failed HTTPS validation: {0}")]
    InsecureUrl(String),

    #[error("Download failed: {0}")]
    DownloadFailed(String),

    #[error("SHA-256 integrity verification failed (expected {expected}, got {actual})")]
    ChecksumMismatch { expected: String, actual: String },

    #[error("Downloaded package does not contain a valid Windows executable")]
    InvalidExecutable,

    #[error("Filesystem error while preparing update: {0}")]
    Io(String),
}

impl SelfInstallError {
    pub fn user_message(&self, i18n: I18n) -> String {
        match self {
            Self::MissingAsset => i18n
                .tr(
                    "Esta release no GitHub não possui um pacote Windows x64 (.zip ou .exe) anexado.",
                    "This GitHub release does not include a downloadable Windows x64 (.zip or .exe) asset.",
                    "此 GitHub 版本未附带可下载的 Windows x64 安装包（.zip 或 .exe）。",
                )
                .to_string(),
            Self::InsecureUrl(u) => format!(
                "{}: {u}",
                i18n.tr(
                    "URL de download rejeitada por segurança",
                    "Download URL rejected for security",
                    "出于安全原因已拒绝该下载链接"
                )
            ),
            Self::DownloadFailed(detail) => format!(
                "{}: {detail}",
                i18n.tr(
                    "Falha ao baixar o arquivo da atualização",
                    "Failed to download update package",
                    "下载更新包失败"
                )
            ),
            Self::ChecksumMismatch { expected, actual } => format!(
                "{} ({}: {}..., {}: {}...).",
                i18n.tr(
                    "Falha na validação de integridade SHA-256 — instalação bloqueada por segurança",
                    "SHA-256 integrity verification failed — installation blocked for safety",
                    "SHA-256 完整性校验失败 — 出于安全原因已阻止安装"
                ),
                i18n.tr("esperado", "expected", "预期值"),
                &expected[..expected.len().min(12)],
                i18n.tr("obtido", "got", "实际值"),
                &actual[..actual.len().min(12)]
            ),
            Self::InvalidExecutable => i18n
                .tr(
                    "O arquivo baixado não contém um executável Windows válido (assinatura PE ausente).",
                    "Downloaded package does not contain a valid Windows executable (missing PE header).",
                    "下载的文件不包含有效的 Windows 可执行程序（缺少 PE 文件头）。",
                )
                .to_string(),
            Self::Io(detail) => format!(
                "{}: {detail}",
                i18n.tr(
                    "Erro de arquivo ao preparar a atualização",
                    "Filesystem error while staging update",
                    "准备更新文件时发生文件系统错误"
                )
            ),
        }
    }
}

/// Downloads a release artifact via HTTPS, validates its SHA-256 digest against the release's
/// `SHA256SUMS.txt` asset (when published), extracts `updatehub.exe` if archived in a `.zip`,
/// validates the Windows PE header, and stages the verified executable in `<storage_dir>/self_updates/`.
pub async fn download_and_stage_update(
    release: SelfUpdateRelease,
    storage_dir: PathBuf,
    i18n: I18n,
    tx: mpsc::UnboundedSender<SelfUpdateEvent>,
    on_wake: Arc<dyn Fn() + Send + Sync>,
) {
    match download_and_stage_inner(&release, &storage_dir, i18n, &tx, &on_wake).await {
        Ok((staged_exe, verified_sha256)) => {
            info!(
                version = %release.version,
                sha256 = %verified_sha256,
                staged = %staged_exe.display(),
                "UpdateHub self-update downloaded, verified, and staged"
            );
            let _ = tx.send(SelfUpdateEvent::ReadyToRestart {
                release,
                staged_exe,
                verified_sha256,
            });
            on_wake();
        }
        Err(err) => {
            warn!(version = %release.version, error = %err, "UpdateHub self-update failed");
            let _ = tx.send(SelfUpdateEvent::Failed(err.user_message(i18n)));
            on_wake();
        }
    }
}

async fn download_and_stage_inner(
    release: &SelfUpdateRelease,
    storage_dir: &Path,
    i18n: I18n,
    tx: &mpsc::UnboundedSender<SelfUpdateEvent>,
    on_wake: &Arc<dyn Fn() + Send + Sync>,
) -> Result<(PathBuf, String), SelfInstallError> {
    let download_url = release
        .asset_download_url
        .as_deref()
        .ok_or(SelfInstallError::MissingAsset)?;
    let asset_name = release
        .asset_name
        .as_deref()
        .ok_or(SelfInstallError::MissingAsset)?;

    let safe_url = validate_https_url(download_url)
        .map_err(|e| SelfInstallError::InsecureUrl(e.user_message(i18n)))?;

    let stage_dir = storage_dir
        .join("self_updates")
        .join(sanitize_dir_segment(&release.version));
    std::fs::create_dir_all(&stage_dir).map_err(|e| SelfInstallError::Io(e.to_string()))?;

    let artifact_path = stage_dir.join(sanitize_filename(asset_name));

    let client = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(45))
        .user_agent(format!("UpdateHub/{}", crate::APP_VERSION))
        .build()
        .map_err(|e| SelfInstallError::DownloadFailed(e.to_string()))?;

    let mut resp = client
        .get(&safe_url)
        .send()
        .await
        .map_err(|e| SelfInstallError::DownloadFailed(e.to_string()))?
        .error_for_status()
        .map_err(|e| SelfInstallError::DownloadFailed(e.to_string()))?;

    let total_bytes = resp.content_length().or(release.asset_size_bytes);
    let mut out_file =
        File::create(&artifact_path).map_err(|e| SelfInstallError::Io(e.to_string()))?;
    let mut downloaded: u64 = 0;

    let _ = tx.send(SelfUpdateEvent::DownloadProgress {
        release: release.clone(),
        downloaded_bytes: 0,
        total_bytes,
    });
    on_wake();

    let mut last_emit = Instant::now();
    loop {
        let next_chunk = resp
            .chunk()
            .await
            .map_err(|e| SelfInstallError::DownloadFailed(e.to_string()));
        match next_chunk {
            Ok(Some(chunk)) => {
                if let Err(err) = out_file.write_all(&chunk) {
                    drop(out_file);
                    let _ = std::fs::remove_file(&artifact_path);
                    return Err(SelfInstallError::Io(err.to_string()));
                }
                downloaded += chunk.len() as u64;
                if last_emit.elapsed() >= Duration::from_millis(64)
                    || total_bytes.is_some_and(|t| downloaded >= t)
                {
                    let _ = tx.send(SelfUpdateEvent::DownloadProgress {
                        release: release.clone(),
                        downloaded_bytes: downloaded,
                        total_bytes,
                    });
                    on_wake();
                    last_emit = Instant::now();
                }
            }
            Ok(None) => break,
            Err(err) => {
                drop(out_file);
                let _ = std::fs::remove_file(&artifact_path);
                return Err(err);
            }
        }
    }
    if let Err(err) = out_file.flush() {
        drop(out_file);
        let _ = std::fs::remove_file(&artifact_path);
        return Err(SelfInstallError::Io(err.to_string()));
    }
    drop(out_file);

    // Ensure final 100% progress snapshot is delivered before switching to Verifying.
    let _ = tx.send(SelfUpdateEvent::DownloadProgress {
        release: release.clone(),
        downloaded_bytes: downloaded,
        total_bytes: total_bytes.or(Some(downloaded)),
    });
    on_wake();

    // Emit verifying stage before hashing + extracting
    let _ = tx.send(SelfUpdateEvent::Verifying {
        release: release.clone(),
    });
    on_wake();

    // Fetch companion SHA256SUMS.txt if present on the release
    let expected_hash = if let Some(hash) = release.expected_sha256.clone() {
        Some(hash.to_ascii_lowercase())
    } else if let Some(cs_url) = release.checksums_url.as_deref() {
        let safe_cs = validate_https_url(cs_url)
            .map_err(|e| SelfInstallError::InsecureUrl(e.user_message(i18n)))?;
        let text = client
            .get(&safe_cs)
            .send()
            .await
            .map_err(|e| {
                let _ = std::fs::remove_file(&artifact_path);
                SelfInstallError::DownloadFailed(e.to_string())
            })?
            .error_for_status()
            .map_err(|e| {
                let _ = std::fs::remove_file(&artifact_path);
                SelfInstallError::DownloadFailed(e.to_string())
            })?
            .text()
            .await
            .map_err(|e| {
                let _ = std::fs::remove_file(&artifact_path);
                SelfInstallError::DownloadFailed(e.to_string())
            })?;
        match parse_sha256_manifest(&text, asset_name) {
            Some(hash) => Some(hash),
            None => {
                let _ = std::fs::remove_file(&artifact_path);
                return Err(SelfInstallError::DownloadFailed(
                    i18n.tr(
                        "O arquivo SHA256SUMS.txt não contém o hash correspondente a este pacote.",
                        "SHA256SUMS.txt does not contain a matching checksum for this asset.",
                        "SHA256SUMS.txt 中未找到此安装包的校验哈希。",
                    )
                    .to_string(),
                ));
            }
        }
    } else {
        None
    };

    let artifact_for_verify = artifact_path.clone();
    let stage_for_extract = stage_dir.clone();
    let asset_name_owned = asset_name.to_string();

    tokio::task::spawn_blocking(move || {
        verify_and_extract_artifact(
            &artifact_for_verify,
            &stage_for_extract,
            &asset_name_owned,
            expected_hash.as_deref(),
        )
    })
    .await
    .map_err(|e| SelfInstallError::Io(e.to_string()))?
}

/// Computes SHA-256 of `artifact_path`, enforces `expected_sha256` if provided,
/// extracts `updatehub.exe` from `.zip` (or uses direct `.exe`), and validates PE magic bytes (`MZ`).
pub fn verify_and_extract_artifact(
    artifact_path: &Path,
    stage_dir: &Path,
    asset_name: &str,
    expected_sha256: Option<&str>,
) -> Result<(PathBuf, String), SelfInstallError> {
    let actual_sha256 =
        compute_file_sha256(artifact_path).map_err(|e| SelfInstallError::Io(e.to_string()))?;

    if let Some(expected) = expected_sha256 {
        let norm_expected = expected.trim().to_ascii_lowercase();
        if actual_sha256 != norm_expected {
            let _ = std::fs::remove_file(artifact_path);
            return Err(SelfInstallError::ChecksumMismatch {
                expected: norm_expected,
                actual: actual_sha256,
            });
        }
    }

    let staged_exe = stage_dir.join("updatehub.exe");
    let lower_name = asset_name.to_ascii_lowercase();

    if lower_name.ends_with(".zip") {
        extract_exe_from_zip(artifact_path, &staged_exe)?;
    } else if lower_name.ends_with(".exe") {
        if artifact_path != staged_exe {
            std::fs::copy(artifact_path, &staged_exe)
                .map_err(|e| SelfInstallError::Io(e.to_string()))?;
        }
    } else {
        return Err(SelfInstallError::InvalidExecutable);
    }

    verify_windows_pe_header(&staged_exe)?;
    Ok((staged_exe, actual_sha256))
}

/// Computes lowercase hex SHA-256 digest of a file using streaming reads.
pub fn compute_file_sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path)
        .with_context(|| format!("Failed to open {} for SHA-256", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

fn extract_exe_from_zip(zip_path: &Path, dest_exe: &Path) -> Result<(), SelfInstallError> {
    let file = File::open(zip_path).map_err(|e| SelfInstallError::Io(e.to_string()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| SelfInstallError::Io(e.to_string()))?;

    let mut target_index = None;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| SelfInstallError::Io(e.to_string()))?;
        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        let file_name = enclosed
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if file_name == "updatehub.exe" {
            target_index = Some(i);
            break;
        }
        if target_index.is_none() && file_name.ends_with(".exe") {
            target_index = Some(i);
        }
    }

    let idx = target_index.ok_or(SelfInstallError::InvalidExecutable)?;
    let mut entry = archive
        .by_index(idx)
        .map_err(|e| SelfInstallError::Io(e.to_string()))?;
    let mut out = File::create(dest_exe).map_err(|e| SelfInstallError::Io(e.to_string()))?;
    std::io::copy(&mut entry, &mut out).map_err(|e| SelfInstallError::Io(e.to_string()))?;
    out.flush()
        .map_err(|e| SelfInstallError::Io(e.to_string()))?;
    Ok(())
}

fn verify_windows_pe_header(exe_path: &Path) -> Result<(), SelfInstallError> {
    let mut file = File::open(exe_path).map_err(|_| SelfInstallError::InvalidExecutable)?;
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic)
        .map_err(|_| SelfInstallError::InvalidExecutable)?;
    if &magic != b"MZ" {
        return Err(SelfInstallError::InvalidExecutable);
    }
    Ok(())
}

/// Atomically swaps the currently running `updatehub.exe` with `staged_exe` (pure Rust, no shell scripts)
/// and launches the updated executable.
///
/// Windows permits renaming a running `.exe` (`updatehub.exe` -> `updatehub.exe.old`),
/// allowing the new verified binary to move into place cleanly with automatic rollback on failure.
pub fn apply_staged_update_and_restart(staged_exe: &Path) -> Result<()> {
    verify_windows_pe_header(staged_exe)
        .map_err(|e| anyhow::anyhow!("Staged executable invalid: {e}"))?;

    let current_exe =
        std::env::current_exe().context("Could not resolve current executable path")?;
    let backup_exe = current_exe.with_extension("exe.old");

    if backup_exe.exists() {
        let _ = std::fs::remove_file(&backup_exe);
    }

    // Step 1: Move running binary aside
    std::fs::rename(&current_exe, &backup_exe).with_context(|| {
        format!(
            "Failed to rename current executable ({}). Check folder write permissions.",
            current_exe.display()
        )
    })?;

    // Step 2: Place new verified binary into original path (rollback if copy fails)
    if let Err(err) = std::fs::copy(staged_exe, &current_exe) {
        let _ = std::fs::rename(&backup_exe, &current_exe);
        return Err(err).context("Failed to install new executable; rolled back safely");
    }

    // Step 3: Launch updated executable
    std::process::Command::new(&current_exe)
        .spawn()
        .context("Updated binary installed, but failed to launch restarted process")?;

    Ok(())
}

/// Removes any `updatehub.exe.old` left over from a previous successful self-update.
pub fn cleanup_previous_binary() {
    if let Ok(current_exe) = std::env::current_exe() {
        let old = current_exe.with_extension("exe.old");
        if old.exists() {
            let _ = std::fs::remove_file(&old);
        }
    }
}

fn sanitize_dir_segment(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn sanitize_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("updatehub_pkg");
    sanitize_dir_segment(base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    #[test]
    fn verifies_sha256_extracts_zip_and_rejects_tampered_hash() {
        let dir = tempdir().expect("tempdir");
        let zip_path = dir.path().join("UpdateHub-v0.1.1-windows-x64.zip");

        // Build a real ZIP archive containing a minimal MZ-prefixed updatehub.exe
        {
            let file = File::create(&zip_path).expect("create zip");
            let mut writer = zip::ZipWriter::new(file);
            writer
                .start_file("updatehub.exe", SimpleFileOptions::default())
                .expect("start file");
            writer
                .write_all(b"MZ\x90\x00UPDATEHUB_0_1_1_TEST")
                .expect("write");
            writer.finish().expect("finish zip");
        }

        let valid_hash = compute_file_sha256(&zip_path).expect("sha256");
        let stage_ok = dir.path().join("stage_ok");
        std::fs::create_dir_all(&stage_ok).expect("mkdir");

        let (exe_path, verified) = verify_and_extract_artifact(
            &zip_path,
            &stage_ok,
            "UpdateHub-v0.1.1-windows-x64.zip",
            Some(&valid_hash),
        )
        .expect("should verify and extract valid package");
        assert_eq!(verified, valid_hash);
        assert!(exe_path.is_file());

        // Now verify tampered hash is strictly rejected
        let stage_bad = dir.path().join("stage_bad");
        std::fs::create_dir_all(&stage_bad).expect("mkdir");
        let wrong_hash = "0".repeat(64);
        let err = verify_and_extract_artifact(
            &zip_path,
            &stage_bad,
            "UpdateHub-v0.1.1-windows-x64.zip",
            Some(&wrong_hash),
        )
        .expect_err("must reject mismatched SHA-256");
        assert!(matches!(err, SelfInstallError::ChecksumMismatch { .. }));
    }
}
