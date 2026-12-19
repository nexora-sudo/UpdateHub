//! Official Windows Package Manager (`winget`) CLI integration.
//!
//! Features:
//! - Availability & version detection
//! - Locale-independent Unicode-column table parser (handles Portuguese, English, etc.)
//! - Real package enumeration (`winget list`), upgrade detection (`winget upgrade`),
//!   exact package verification (`winget list --id <id> --exact`), and streaming upgrades
//! - Official WinGet HRESULT exit code interpretation with actionable user errors

use crate::core::models::{UpdateStatus, WinGetStatus};
use crate::utils::i18n::I18n;
use crate::utils::security::validate_package_id;
use anyhow::Result;
use std::process::Stdio;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::watch;
use tracing::{debug, info, warn};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Structured errors from WinGet operations.
#[derive(Debug, Error)]
pub enum WinGetError {
    #[error("WinGet is not installed or not available on PATH")]
    NotInstalled,

    #[error("Invalid package identifier: {0}")]
    InvalidPackageId(String),

    #[error("Package '{0}' was not found in WinGet sources")]
    PackageNotFound(String),

    #[error("Network or source failure while communicating with WinGet: {0}")]
    NetworkFailure(String),

    #[error("Installer hash verification failed for '{0}'; update aborted for safety")]
    HashMismatch(String),

    #[error("Package '{0}' has no compatible installer for this system architecture")]
    IncompatiblePackage(String),

    #[error("Administrator privileges are required to update '{0}'")]
    ElevationRequired(String),

    #[error("Application '{0}' is currently running and blocked installation")]
    PackageInUse(String),

    #[error("Another Windows installer is currently running; please retry shortly")]
    InstallerBusy,

    #[error("Update cancelled before installation committed")]
    Cancelled,

    #[error("WinGet command failed (exit code {code:?}): {detail}")]
    CommandFailed { code: Option<i32>, detail: String },
}

impl WinGetError {
    /// Returns a clear, user-friendly localized explanation for UI display and history logs.
    pub fn user_message(&self, i18n: I18n) -> String {
        match self {
            Self::NotInstalled => i18n
                .tr(
                    "WinGet não está instalado neste sistema. Instale o 'Instalador de Aplicativo' na Microsoft Store.",
                    "WinGet is not installed on this system. Install 'App Installer' from the Microsoft Store.",
                    "此系统尚未安装 WinGet。请前往 Microsoft Store 安装“应用安装程序”。",
                )
                .to_string(),
            Self::InvalidPackageId(id) => format!(
                "{}: {id}",
                i18n.tr(
                    "Identificador de pacote inválido",
                    "Invalid package identifier",
                    "无效的程序包标识符"
                )
            ),
            Self::PackageNotFound(id) => format!(
                "{} ({id}).",
                i18n.tr(
                    "Pacote não encontrado nos repositórios oficiais do WinGet",
                    "Package was not found in official WinGet repositories",
                    "未在 WinGet 官方源中找到该程序包"
                )
            ),
            Self::NetworkFailure(detail) => format!(
                "{} ({detail})",
                i18n.tr(
                    "Falha de conexão ao consultar ou baixar do WinGet. Verifique sua internet.",
                    "Network failure while reaching WinGet. Check your internet connection.",
                    "访问或下载 WinGet 时发生网络错误，请检查网络连接。"
                )
            ),
            Self::HashMismatch(id) => format!(
                "{} ({id}).",
                i18n.tr(
                    "Assinatura/hash do instalador não corresponde ao manifesto oficial — atualização bloqueada por segurança",
                    "Installer hash did not match the official manifest — update aborted for security",
                    "安装程序哈希与官方清单不匹配 — 出于安全原因已中止更新"
                )
            ),
            Self::IncompatiblePackage(id) => format!(
                "{} ({id}).",
                i18n.tr(
                    "Pacote incompatível com esta arquitetura ou versão do Windows",
                    "Package is incompatible with this system architecture or Windows version",
                    "该程序包与当前系统架构或 Windows 版本不兼容"
                )
            ),
            Self::ElevationRequired(id) => format!(
                "{} ({id}).",
                i18n.tr(
                    "Esta atualização exige privilégios de administrador (UAC). Execute como administrador ou aceite o prompt do Windows",
                    "This update requires administrator privileges (UAC). Run as administrator or approve the Windows prompt",
                    "此更新需要管理员权限 (UAC)。请以管理员身份运行或允许 Windows 权限提示"
                )
            ),
            Self::PackageInUse(id) => format!(
                "{} ({id}).",
                i18n.tr(
                    "O aplicativo está em execução no momento. Feche-o antes de atualizar",
                    "The application is currently running. Close it before retrying the update",
                    "该应用程序正在运行中，请先关闭后再重试更新"
                )
            ),
            Self::InstallerBusy => i18n
                .tr(
                    "Outro instalador do Windows já está em andamento. Aguarde concluir e tente novamente.",
                    "Another Windows installer is currently running. Wait for it to finish and retry.",
                    "另一个 Windows 安装程序正在运行，请等待其完成后重试。",
                )
                .to_string(),
            Self::Cancelled => i18n
                .tr(
                    "Operação cancelada pelo usuário.",
                    "Operation cancelled by the user.",
                    "操作已由用户取消。",
                )
                .to_string(),
            Self::CommandFailed { code, detail } => {
                let code_str = code
                    .map(|c| format!("0x{:08X}", c as u32))
                    .unwrap_or_else(|| "N/A".to_string());
                format!(
                    "{} ({code_str}): {detail}",
                    i18n.tr(
                        "Erro durante a instalação via WinGet",
                        "WinGet installation error",
                        "通过 WinGet 安装时出错"
                    )
                )
            }
        }
    }
}

/// Entry parsed from `winget list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WinGetListEntry {
    pub name: String,
    pub id: String,
    pub version: String,
    pub available: Option<String>,
    pub source: Option<String>,
}

/// Entry parsed from `winget upgrade`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WinGetUpgradeEntry {
    pub name: String,
    pub id: String,
    pub installed_version: String,
    pub available_version: String,
    pub source: String,
}

/// Result returned by executing a real `winget upgrade` command.
#[derive(Debug, Clone)]
pub struct WinGetUpgradeExecution {
    pub exit_code: i32,
    pub already_up_to_date: bool,
    pub reboot_required: bool,
    pub logs: Vec<String>,
}

/// Progress update emitted during a streaming WinGet upgrade.
#[derive(Debug, Clone)]
pub struct WinGetStreamEvent {
    pub status: UpdateStatus,
    pub progress_fraction: Option<f32>,
    pub line: String,
}

fn new_winget_command() -> Command {
    let mut cmd = Command::new("winget");
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Detects whether `winget` is installed and retrieves its version string.
pub async fn check_availability() -> WinGetStatus {
    let output = new_winget_command()
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await;

    match output {
        Ok(out) if out.status.success() => {
            let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
            info!(version = %ver, "WinGet detected");
            WinGetStatus {
                available: true,
                version: Some(ver),
                error_detail: None,
            }
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            warn!(error = %err, "WinGet returned non-zero status on --version");
            WinGetStatus {
                available: false,
                version: None,
                error_detail: Some(if err.is_empty() {
                    format!("Exit code {:?}", out.status.code())
                } else {
                    err
                }),
            }
        }
        Err(err) => {
            warn!(error = %err, "WinGet executable not found");
            WinGetStatus {
                available: false,
                version: None,
                error_detail: Some(err.to_string()),
            }
        }
    }
}

/// Runs `winget list --accept-source-agreements --disable-interactivity` and parses all installed packages.
pub async fn list_installed() -> Result<Vec<WinGetListEntry>, WinGetError> {
    let out = new_winget_command()
        .args([
            "list",
            "--accept-source-agreements",
            "--disable-interactivity",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|_| WinGetError::NotInstalled)?;

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    if !out.status.success() && stdout.trim().is_empty() {
        return Err(classify_winget_failure(
            out.status.code(),
            "",
            &format!("{stdout}\n{stderr}"),
        ));
    }

    let entries = parse_winget_list_output(&stdout);
    debug!(count = entries.len(), "Parsed winget list entries");
    Ok(entries)
}

/// Runs `winget upgrade --accept-source-agreements --disable-interactivity` and parses pending updates.
pub async fn list_upgrades() -> Result<Vec<WinGetUpgradeEntry>, WinGetError> {
    let out = new_winget_command()
        .args([
            "upgrade",
            "--accept-source-agreements",
            "--disable-interactivity",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|_| WinGetError::NotInstalled)?;

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    let entries = parse_winget_upgrade_output(&stdout);
    if entries.is_empty() && !out.status.success() {
        // Exit code 0x8A15002B / 0x8A150063 (and 0x8A150014 on some WinGet builds)
        // simply means no applicable updates exist right now.
        let code = out.status.code().unwrap_or(-1);
        if is_no_updates_code(code) || code as u32 == 0x8A15_0014 {
            return Ok(Vec::new());
        }
        return Err(classify_winget_failure(
            out.status.code(),
            "",
            &format!("{stdout}\n{stderr}"),
        ));
    }

    debug!(count = entries.len(), "Parsed winget upgrade entries");
    Ok(entries)
}

/// Queries the real currently installed version of a specific WinGet package ID.
/// Used for post-update verification so UpdateHub confirms the upgrade actually took effect.
pub async fn query_installed_package(
    package_id: &str,
) -> Result<Option<WinGetListEntry>, WinGetError> {
    validate_package_id(package_id).map_err(|e| WinGetError::InvalidPackageId(e.to_string()))?;

    let out = new_winget_command()
        .args([
            "list",
            "--id",
            package_id,
            "--exact",
            "--accept-source-agreements",
            "--disable-interactivity",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|_| WinGetError::NotInstalled)?;

    let stdout = String::from_utf8_lossy(&out.stdout);
    let entries = parse_winget_list_output(&stdout);
    Ok(entries
        .into_iter()
        .find(|e| e.id.eq_ignore_ascii_case(package_id)))
}

/// Executes a real WinGet upgrade for `package_id`, streaming live progress events and supporting
/// safe cancellation while downloading (before installation commits).
pub async fn upgrade_package<F>(
    package_id: &str,
    non_interactive: bool,
    mut cancel_rx: watch::Receiver<bool>,
    mut on_event: F,
) -> Result<WinGetUpgradeExecution, WinGetError>
where
    F: FnMut(WinGetStreamEvent) + Send,
{
    validate_package_id(package_id).map_err(|e| WinGetError::InvalidPackageId(e.to_string()))?;

    if *cancel_rx.borrow() {
        return Err(WinGetError::Cancelled);
    }

    let mut args = vec![
        "upgrade",
        "--id",
        package_id,
        "--exact",
        "--accept-package-agreements",
        "--accept-source-agreements",
    ];
    if non_interactive {
        args.push("--disable-interactivity");
    }

    info!(
        package_id,
        non_interactive, "Executing official winget upgrade"
    );

    let mut child = new_winget_command()
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| WinGetError::NotInstalled)?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let stderr_task = tokio::spawn(async move {
        let mut buf = String::new();
        if let Some(mut err) = stderr {
            let _ = err.read_to_string(&mut buf).await;
        }
        buf
    });

    let mut logs: Vec<String> = Vec::new();
    let mut current_status = UpdateStatus::Downloading;
    let mut cancelled_safely = false;

    if let Some(stdout) = stdout {
        let mut reader = BufReader::new(stdout);
        let mut raw_buf = Vec::new();

        loop {
            raw_buf.clear();
            tokio::select! {
                read_res = read_line_or_cr(&mut reader, &mut raw_buf) => {
                    match read_res {
                        Ok(0) => break,
                        Ok(_) => {
                            let line = sanitize_console_line(&String::from_utf8_lossy(&raw_buf));
                            if line.is_empty() || is_spinner_only(&line) {
                                continue;
                            }

                            let (detected_status, frac) = infer_stage_from_line(&line, current_status);
                            current_status = detected_status;

                            if logs.len() < 400 {
                                logs.push(line.clone());
                            }
                            on_event(WinGetStreamEvent {
                                status: current_status,
                                progress_fraction: frac,
                                line,
                            });
                        }
                        Err(err) => {
                            warn!(error = %err, "Error reading winget stdout stream");
                            break;
                        }
                    }
                }
                changed = cancel_rx.changed(), if current_status == UpdateStatus::Downloading => {
                    if changed.is_ok() && *cancel_rx.borrow() {
                        warn!(package_id, "Cancelling winget process safely during download stage");
                        let _ = child.kill().await;
                        cancelled_safely = true;
                        break;
                    }
                }
            }
        }
    }

    let exit_status = child.wait().await.map_err(|e| WinGetError::CommandFailed {
        code: None,
        detail: e.to_string(),
    })?;
    let stderr_text = stderr_task.await.unwrap_or_default();
    if !stderr_text.trim().is_empty() {
        for l in stderr_text.lines() {
            let cleaned = sanitize_console_line(l);
            if !cleaned.is_empty() && logs.len() < 420 {
                logs.push(cleaned);
            }
        }
    }

    if cancelled_safely {
        return Err(WinGetError::Cancelled);
    }

    let code = exit_status.code().unwrap_or(-1);
    let combined_log = logs.join("\n");
    info!(
        package_id,
        exit_code = code,
        "WinGet upgrade process finished"
    );

    if code == 0 {
        return Ok(WinGetUpgradeExecution {
            exit_code: 0,
            already_up_to_date: false,
            reboot_required: false,
            logs,
        });
    }

    // 3010 = ERROR_SUCCESS_REBOOT_REQUIRED
    if code == 3010 {
        return Ok(WinGetUpgradeExecution {
            exit_code: 3010,
            already_up_to_date: false,
            reboot_required: true,
            logs,
        });
    }

    // Official WinGet "already installed / no applicable update found" codes
    if is_no_updates_code(code) {
        return Ok(WinGetUpgradeExecution {
            exit_code: code,
            already_up_to_date: true,
            reboot_required: false,
            logs,
        });
    }

    Err(classify_winget_failure(
        Some(code),
        package_id,
        &combined_log,
    ))
}

/// Runs `winget uninstall --id <id> --exact` (interactive so user sees normal installer/UAC prompts).
pub async fn uninstall_package(package_id: &str) -> Result<i32, WinGetError> {
    validate_package_id(package_id).map_err(|e| WinGetError::InvalidPackageId(e.to_string()))?;

    let out = new_winget_command()
        .args(["uninstall", "--id", package_id, "--exact"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|_| WinGetError::NotInstalled)?;

    let code = out.status.code().unwrap_or(-1);
    if out.status.success() {
        Ok(code)
    } else {
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        Err(classify_winget_failure(Some(code), package_id, &combined))
    }
}

fn is_no_updates_code(code: i32) -> bool {
    let u = code as u32;
    // 0x8A15002B = APPINSTALLER_CLI_ERROR_UPDATE_NOT_APPLICABLE
    // 0x8A150029 = APPINSTALLER_CLI_ERROR_NO_UPGRADE_AVAILABLE (older manifests)
    // 0x8A150011 = NO_APPLICABLE_INSTALLER (sometimes returned when already latest)
    matches!(u, 0x8A15_002B | 0x8A15_0063)
}

/// Classifies official WinGet exit codes & output text into structured [`WinGetError`] variants.
pub fn classify_winget_failure(code: Option<i32>, package_id: &str, output: &str) -> WinGetError {
    let lower = output.to_ascii_lowercase();
    let ucode = code.map(|c| c as u32);

    match ucode {
        Some(0x8A15_0014) => return WinGetError::PackageNotFound(package_id.to_string()),
        Some(0x8A15_0010) => return WinGetError::HashMismatch(package_id.to_string()),
        Some(0x8A15_0011 | 0x8A15_0029 | 0x8A15_004F) => {
            return WinGetError::IncompatiblePackage(package_id.to_string());
        }
        Some(0x8A15_0019) => return WinGetError::PackageInUse(package_id.to_string()),
        Some(0x8A15_002A | 0x8A15_0056 | 740 | 0x8007_0005) => {
            return WinGetError::ElevationRequired(package_id.to_string());
        }
        Some(0x8A15_000F | 0x8A15_0061 | 0x8007_2EE7 | 0x8007_2EFD) => {
            return WinGetError::NetworkFailure(extract_error_summary(output));
        }
        Some(1602) => return WinGetError::Cancelled,
        Some(1618) => return WinGetError::InstallerBusy,
        _ => {}
    }

    if (lower.contains("hash") && (lower.contains("mismatch") || lower.contains("não corresponde")))
        || output.contains("哈希不匹配")
        || output.contains("哈希值不匹配")
    {
        return WinGetError::HashMismatch(package_id.to_string());
    }
    if lower.contains("administrator")
        || lower.contains("administrador")
        || lower.contains("elevation")
        || lower.contains("elevação")
        || lower.contains("access is denied")
        || lower.contains("acesso negado")
        || output.contains("管理员")
        || output.contains("拒绝访问")
    {
        return WinGetError::ElevationRequired(package_id.to_string());
    }
    if lower.contains("no installed package found")
        || lower.contains("nenhum pacote instalado encontrado")
        || lower.contains("no package found")
        || output.contains("找不到已安装的程序包")
        || output.contains("找不到与输入条件匹配的已安装程序包")
    {
        return WinGetError::PackageNotFound(package_id.to_string());
    }
    if lower.contains("internet")
        || lower.contains("network")
        || lower.contains("rede")
        || lower.contains("failed to connect")
        || lower.contains("dns")
        || output.contains("网络")
        || output.contains("无法连接")
    {
        return WinGetError::NetworkFailure(extract_error_summary(output));
    }
    if lower.contains("currently running")
        || lower.contains("em execução")
        || output.contains("正在运行")
    {
        return WinGetError::PackageInUse(package_id.to_string());
    }

    WinGetError::CommandFailed {
        code,
        detail: extract_error_summary(output),
    }
}

fn extract_error_summary(output: &str) -> String {
    output
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty() && !is_spinner_only(l))
        .unwrap_or("Unknown installer error")
        .to_string()
}

/// Reads bytes until `\n` or `\r` so WinGet progress bars emit incrementally without waiting for EOF.
async fn read_line_or_cr<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
) -> std::io::Result<usize> {
    let mut total = 0;
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(total);
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n' || b == b'\r') {
            buf.extend_from_slice(&available[..=pos]);
            let consumed = pos + 1;
            reader.consume(consumed);
            total += consumed;
            return Ok(total);
        } else {
            let len = available.len();
            buf.extend_from_slice(available);
            reader.consume(len);
            total += len;
        }
    }
}

fn sanitize_console_line(raw: &str) -> String {
    // Strip ANSI escape codes if any appear
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\u{FEFF}' || (c.is_control() && c != '\t') {
            continue;
        }
        out.push(c);
    }
    out.trim().to_string()
}

fn is_spinner_only(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty()
        || trimmed.chars().all(|c| {
            matches!(
                c,
                '-' | '\\' | '|' | '/' | ' ' | '█' | '▒' | '░' | '▓' | '─'
            )
        })
}

fn infer_stage_from_line(line: &str, current: UpdateStatus) -> (UpdateStatus, Option<f32>) {
    let lower = line.to_ascii_lowercase();

    // Parse percentage or `12.5 MB / 50.0 MB` progress patterns emitted by WinGet
    let progress = parse_winget_progress_fraction(line);

    if lower.contains("starting package install")
        || lower.contains("iniciando a instalação")
        || lower.contains("installing")
        || lower.contains("instalando")
        || lower.contains("successfully verified installer hash")
        || lower.contains("hash do instalador verificado")
        || line.contains("正在启动程序包安装")
        || line.contains("正在安装")
        || line.contains("已成功验证安装程序哈希")
    {
        return (UpdateStatus::Installing, progress.or(Some(0.75)));
    }

    if lower.contains("downloading")
        || lower.contains("baixando")
        || lower.contains("found ")
        || lower.contains("encontrado ")
        || line.contains("正在下载")
        || line.contains("已找到")
        || progress.is_some()
    {
        let next = if current == UpdateStatus::Installing {
            UpdateStatus::Installing
        } else {
            UpdateStatus::Downloading
        };
        return (next, progress);
    }

    (current, progress)
}

fn parse_winget_progress_fraction(line: &str) -> Option<f32> {
    // Pattern 1: explicit percentage `45%`
    for token in line.split_whitespace() {
        if let Some(num_str) = token.strip_suffix('%')
            && let Ok(pct) = num_str.replace(',', ".").parse::<f32>()
            && (0.0..=100.0).contains(&pct)
        {
            return Some((pct / 100.0).clamp(0.0, 1.0));
        }
    }

    // Pattern 2: `12.4 MB / 48.0 MB`
    if let Some((left, right)) = line.split_once('/') {
        let parse_bytes = |part: &str| -> Option<f64> {
            let tokens: Vec<&str> = part.split_whitespace().collect();
            if tokens.len() < 2 {
                return None;
            }
            let unit = tokens.last()?.to_ascii_uppercase();
            let val: f64 = tokens[tokens.len() - 2].replace(',', ".").parse().ok()?;
            let mult = match unit.as_str() {
                "B" => 1.0,
                "KB" => 1_024.0,
                "MB" => 1_048_576.0,
                "GB" => 1_073_741_824.0,
                _ => return None,
            };
            Some(val * mult)
        };
        if let (Some(done), Some(total)) = (parse_bytes(left), parse_bytes(right))
            && total > 0.0
            && done <= total * 1.05
        {
            return Some(((done / total) as f32).clamp(0.0, 0.95));
        }
    }

    None
}

// ============================================================================
// Locale-independent Unicode fixed-width table parser for WinGet output
// ============================================================================

#[derive(Debug, Clone)]
struct TableColumn {
    start_char: usize,
    kind: ColumnKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColumnKind {
    Name,
    Id,
    Version,
    Available,
    Source,
    Unknown,
}

fn classify_header_token(token: &str, positional_idx: usize, total_cols: usize) -> ColumnKind {
    let trimmed = token.trim();
    let lower = trimmed.to_ascii_lowercase();
    if matches!(lower.as_str(), "name" | "nome" | "nombre" | "nom")
        || matches!(trimmed, "名称" | "名稱")
    {
        return ColumnKind::Name;
    }
    if matches!(lower.as_str(), "id") {
        return ColumnKind::Id;
    }
    if lower.starts_with("vers") || trimmed == "版本" {
        return ColumnKind::Version;
    }
    if lower.starts_with("avail")
        || lower.starts_with("dispon")
        || lower.starts_with("verfüg")
        || lower.starts_with("verfug")
        || trimmed == "可用"
    {
        return ColumnKind::Available;
    }
    if matches!(lower.as_str(), "source" | "origem" | "origen" | "quelle")
        || matches!(trimmed, "源" | "來源")
    {
        return ColumnKind::Source;
    }

    // Positional fallback for any additional Windows display languages
    match (positional_idx, total_cols) {
        (0, _) => ColumnKind::Name,
        (1, _) => ColumnKind::Id,
        (2, _) => ColumnKind::Version,
        (3, 5) => ColumnKind::Available,
        (4, 5) => ColumnKind::Source,
        (3, 4) => ColumnKind::Source,
        _ => ColumnKind::Unknown,
    }
}

/// Estimates terminal display column width (`2` for East Asian wide/CJK characters, `1` otherwise)
/// so WinGet fixed-width tables stay aligned even under Chinese/Japanese/Korean Windows locales.
fn char_display_width(c: char) -> usize {
    let code = c as u32;
    if matches!(
        code,
        0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x20000..=0x2FFFD
            | 0x30000..=0x3FFFD
    ) {
        2
    } else {
        1
    }
}

/// Removes any accidental trailing WinGet source token (`winget`, `msstore`) from a version string.
pub fn sanitize_version_token(raw: &str) -> String {
    let trimmed = raw.trim();
    for suffix in [" winget", " msstore"] {
        if trimmed.len() > suffix.len()
            && trimmed[trimmed.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
        {
            return trimmed[..trimmed.len() - suffix.len()].trim().to_string();
        }
    }
    trimmed.to_string()
}

/// Parses raw console output into clean lines (handling `\r` progress spinner overwrites).
fn normalize_winget_lines(raw: &str) -> Vec<String> {
    raw.split('\n')
        .map(|line| {
            // If a line contains `\r` (spinner overwrites), keep the final non-empty segment.
            let after_cr = line
                .split('\r')
                .rev()
                .find(|seg| !seg.trim().is_empty())
                .unwrap_or("");
            after_cr.trim_start_matches('\u{FEFF}').to_string()
        })
        .collect()
}

/// Detects table column start offsets (in display columns) from the header line directly above `-----`.
fn parse_table_columns(header_line: &str) -> Vec<TableColumn> {
    let chars: Vec<char> = header_line.chars().collect();
    let mut raw_spans: Vec<(usize, String)> = Vec::new();
    let mut i = 0;
    let mut col_pos = 0;

    while i < chars.len() {
        while i < chars.len() && chars[i] == ' ' {
            col_pos += char_display_width(chars[i]);
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let start_col = col_pos;
        let mut label = String::new();
        while i < chars.len() && chars[i] != ' ' {
            let ch = chars[i];
            label.push(ch);
            col_pos += char_display_width(ch);
            i += 1;
        }
        let trimmed = label.trim().to_string();
        if !trimmed.is_empty() {
            raw_spans.push((start_col, trimmed));
        }
    }

    let total = raw_spans.len();
    raw_spans
        .into_iter()
        .enumerate()
        .map(|(idx, (start_char, label))| TableColumn {
            start_char,
            kind: classify_header_token(&label, idx, total),
        })
        .collect()
}

/// Slices a row using terminal display-column offsets so UTF-8 accented characters (`Versão`,
/// `Disponível`) and wide CJK characters (`名称`, `版本`, `可用`, `源`) never skew column boundaries.
fn slice_row_columns(line: &str, cols: &[TableColumn]) -> Vec<(ColumnKind, String)> {
    let mut values = vec![String::new(); cols.len()];
    let mut col_pos = 0;
    let mut col_idx = 0;

    for ch in line.chars() {
        let w = char_display_width(ch);
        while col_idx + 1 < cols.len() && col_pos >= cols[col_idx + 1].start_char {
            col_idx += 1;
        }
        if col_pos >= cols[col_idx].start_char {
            values[col_idx].push(ch);
        }
        col_pos += w;
    }

    cols.iter()
        .zip(values)
        .map(|(c, v)| (c.kind, v.trim().to_string()))
        .collect()
}

fn find_table_rows(raw: &str) -> Option<(Vec<TableColumn>, Vec<String>)> {
    let lines = normalize_winget_lines(raw);

    let sep_idx = lines.iter().position(|line| {
        let trimmed = line.trim();
        trimmed.len() >= 20 && trimmed.chars().all(|c| c == '-')
    })?;

    // Header is the closest non-empty line above the dashed separator
    let header_line = lines[..sep_idx]
        .iter()
        .rev()
        .find(|l| !l.trim().is_empty())?;
    let cols = parse_table_columns(header_line);
    if cols.len() < 3 {
        return None;
    }

    let mut data_rows = Vec::new();
    for line in &lines[sep_idx + 1..] {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            // Stop at blank line separating main table from footer notes (like "explicit targeting required")
            if !data_rows.is_empty() {
                break;
            }
            continue;
        }
        // Stop at summary lines like "4 atualizações disponíveis." or "4 upgrades available."
        if is_summary_footer(trimmed) {
            break;
        }
        data_rows.push(line.clone());
    }

    Some((cols, data_rows))
}

fn is_summary_footer(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let starts_with_digit = lower.chars().next().is_some_and(|c| c.is_ascii_digit());
    if starts_with_digit
        && (lower.contains("upgrades available")
            || lower.contains("atualizações disponíveis")
            || lower.contains("atualização disponível")
            || lower.contains("package(s) have version")
            || lower.contains("pacote(s) têm")
            || line.contains("个升级可用")
            || line.contains("可用的升级")
            || line.contains("个程序包"))
    {
        return true;
    }
    lower.starts_with("the following packages")
        || lower.starts_with("os seguintes pacotes")
        || lower.starts_with("no installed package")
        || lower.starts_with("nenhum pacote")
        || line.starts_with("以下程序包")
        || line.starts_with("找不到与输入条件")
}

/// Parses `winget list` tabular output (locale-independent).
pub fn parse_winget_list_output(raw: &str) -> Vec<WinGetListEntry> {
    let Some((cols, rows)) = find_table_rows(raw) else {
        return Vec::new();
    };

    let mut entries = Vec::with_capacity(rows.len());
    for row in rows {
        let fields = slice_row_columns(&row, &cols);
        let mut name = String::new();
        let mut id = String::new();
        let mut version = String::new();
        let mut available = None;
        let mut source = None;

        for (kind, value) in fields {
            match kind {
                ColumnKind::Name => name = value,
                ColumnKind::Id => id = value,
                ColumnKind::Version => version = sanitize_version_token(&value),
                ColumnKind::Available if !value.is_empty() => {
                    available = Some(sanitize_version_token(&value))
                }
                ColumnKind::Source if !value.is_empty() => source = Some(value),
                _ => {}
            }
        }

        if name.is_empty() || id.is_empty() {
            continue;
        }
        if version.is_empty() {
            version = "Unknown".to_string();
        }

        entries.push(WinGetListEntry {
            name,
            id,
            version,
            available,
            source,
        });
    }

    entries
}

/// Parses `winget upgrade` tabular output (locale-independent).
pub fn parse_winget_upgrade_output(raw: &str) -> Vec<WinGetUpgradeEntry> {
    let Some((cols, rows)) = find_table_rows(raw) else {
        return Vec::new();
    };

    let mut entries = Vec::with_capacity(rows.len());
    for row in rows {
        let fields = slice_row_columns(&row, &cols);
        let mut name = String::new();
        let mut id = String::new();
        let mut installed_version = String::new();
        let mut available_version = String::new();
        let mut source = String::new();

        for (kind, value) in fields {
            match kind {
                ColumnKind::Name => name = value,
                ColumnKind::Id => id = value,
                ColumnKind::Version => installed_version = sanitize_version_token(&value),
                ColumnKind::Available => available_version = sanitize_version_token(&value),
                ColumnKind::Source => source = value,
                _ => {}
            }
        }

        // Only keep real upgrade rows that have a valid package ID and target version.
        if name.is_empty() || id.is_empty() || available_version.is_empty() {
            continue;
        }
        // Skip rows whose ID was truncated with ellipsis (`…`) — never pass truncated IDs to WinGet.
        if id.ends_with('…') || validate_package_id(&id).is_err() {
            continue;
        }
        if source.is_empty() {
            source = "winget".to_string();
        }

        entries.push(WinGetUpgradeEntry {
            name,
            id,
            installed_version,
            available_version,
            source,
        });
    }

    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_portuguese_winget_upgrade_output() {
        let sample = "\r   - \r   \\ \rNome                                                               ID                           Versão        Disponível    Origem\r\n\
----------------------------------------------------------------------------------------------------------------------------------\r\n\
Epic Games Launcher                                                EpicGames.EpicGamesLauncher  0.135.0       1.3.210.0     winget\r\n\
Microsoft Visual C++ 2015-2022 Redistributable (x64) - 14.44.35211 Microsoft.VCRedist.2015+.x64 14.44.35211.0 14.52.37029.0 winget\r\n\
Python Launcher                                                    Python.Launcher              < 3.14.7      3.15.3        winget\r\n\
3 atualizações disponíveis.\r\n";

        let upgrades = parse_winget_upgrade_output(sample);
        assert_eq!(upgrades.len(), 3);
        assert_eq!(upgrades[0].id, "EpicGames.EpicGamesLauncher");
        assert_eq!(upgrades[0].installed_version, "0.135.0");
        assert_eq!(upgrades[0].available_version, "1.3.210.0");
        assert_eq!(upgrades[0].source, "winget");

        assert_eq!(upgrades[1].id, "Microsoft.VCRedist.2015+.x64");
        assert_eq!(upgrades[1].available_version, "14.52.37029.0");

        assert_eq!(upgrades[2].id, "Python.Launcher");
        assert_eq!(upgrades[2].installed_version, "< 3.14.7");
        assert_eq!(upgrades[2].available_version, "3.15.3");
    }

    #[test]
    fn parses_single_space_separated_winget_columns_cleanly() {
        let sample = "Nome                                  ID                          Versão  Disponível Origem\n\
-------------------------------------------------------------------------------------------\n\
Epic Games Launcher                   EpicGames.EpicGamesLauncher 0.137.0 1.3.210.0  winget\n\
Microsoft .NET Runtime - 11.0.0 (x64) Microsoft.DotNet.Runtime.11 11.0.0  11.0.1     winget\n\
2 atualizações disponíveis.\n";

        let upgrades = parse_winget_upgrade_output(sample);
        assert_eq!(upgrades.len(), 2);
        assert_eq!(upgrades[0].installed_version, "0.137.0");
        assert_eq!(upgrades[0].available_version, "1.3.210.0");
        assert_eq!(upgrades[0].source, "winget");
        assert_eq!(upgrades[1].installed_version, "11.0.0");
        assert_eq!(upgrades[1].available_version, "11.0.1");
        assert_eq!(upgrades[1].source, "winget");
    }

    #[test]
    fn parses_english_winget_list_with_accented_names() {
        let sample = "Name                             Id                              Version         Available   Source\n\
---------------------------------------------------------------------------------------------------\n\
Extensão de Imagem WebP          MSIX\\Microsoft.Webp_1.2.47      1.2.47.0\n\
Git                              Git.Git                         2.45.0          2.47.1      winget\n\
Visual Studio Code               Microsoft.VisualStudioCode      1.95.0                      winget\n";

        let list = parse_winget_list_output(sample);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].name, "Extensão de Imagem WebP");
        assert_eq!(list[0].id, "MSIX\\Microsoft.Webp_1.2.47");
        assert_eq!(list[0].version, "1.2.47.0");
        assert_eq!(list[0].source, None);

        assert_eq!(list[1].id, "Git.Git");
        assert_eq!(list[1].available.as_deref(), Some("2.47.1"));
        assert_eq!(list[1].source.as_deref(), Some("winget"));

        assert_eq!(list[2].id, "Microsoft.VisualStudioCode");
        assert_eq!(list[2].available, None);
    }

    #[test]
    fn parses_winget_progress_metrics() {
        assert_eq!(parse_winget_progress_fraction("  50%"), Some(0.5));
        let frac = parse_winget_progress_fraction("  25.0 MB / 100.0 MB").unwrap();
        assert!((frac - 0.25).abs() < 0.01);
    }

    #[test]
    fn classifies_official_winget_error_codes() {
        assert!(matches!(
            classify_winget_failure(Some(0x8A15_0014_u32 as i32), "Foo.Bar", ""),
            WinGetError::PackageNotFound(_)
        ));
        assert!(matches!(
            classify_winget_failure(Some(0x8A15_0010_u32 as i32), "Foo.Bar", ""),
            WinGetError::HashMismatch(_)
        ));
        assert!(matches!(
            classify_winget_failure(Some(740), "Foo.Bar", ""),
            WinGetError::ElevationRequired(_)
        ));
        assert!(matches!(
            classify_winget_failure(Some(1618), "Foo.Bar", ""),
            WinGetError::InstallerBusy
        ));
    }

    #[test]
    fn sanitizes_source_suffix_and_parses_chinese_winget_table() {
        assert_eq!(sanitize_version_token("3.15.3 winget"), "3.15.3");
        assert_eq!(sanitize_version_token("1.0.0 msstore"), "1.0.0");
        assert_eq!(sanitize_version_token("2.47.1"), "2.47.1");

        // Wide CJK headers/values padded by console display columns (2 cells per CJK glyph)
        let sample = "名称              ID                   版本    可用    源\n\
--------------------------------------------------------------\n\
微信              Tencent.WeChat       3.9.10  3.9.12  winget\n\
1 个可用的升级。\n";
        let upgrades = parse_winget_upgrade_output(sample);
        assert_eq!(upgrades.len(), 1);
        assert_eq!(upgrades[0].name, "微信");
        assert_eq!(upgrades[0].id, "Tencent.WeChat");
        assert_eq!(upgrades[0].installed_version, "3.9.10");
        assert_eq!(upgrades[0].available_version, "3.9.12");
        assert_eq!(upgrades[0].source, "winget");
    }
}
