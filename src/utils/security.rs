//! Security validation utilities for package identifiers, URLs, and uninstall commands.

use std::path::Path;
use thiserror::Error;

/// Errors raised when validating potentially untrusted inputs.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SecurityError {
    #[error("Package identifier is empty")]
    EmptyPackageId,

    #[error("Package identifier exceeds maximum allowed length ({max} characters)")]
    PackageIdTooLong { max: usize },

    #[error("Package identifier contains disallowed characters: '{id}'")]
    InvalidPackageIdChars { id: String },

    #[error("Package identifier cannot contain path traversal segments")]
    PathTraversalDetected,

    #[error("Only HTTPS URLs are permitted for remote sources: '{url}'")]
    InsecureUrlScheme { url: String },

    #[error("Invalid remote source URL: '{url}'")]
    InvalidUrl { url: String },
}

impl SecurityError {
    /// Returns a localized user-facing validation error message.
    pub fn user_message(&self, i18n: crate::utils::i18n::I18n) -> String {
        match self {
            Self::EmptyPackageId => i18n
                .tr(
                    "O identificador do pacote está vazio.",
                    "Package identifier cannot be empty.",
                    "程序包标识符不能为空。",
                )
                .to_string(),
            Self::PackageIdTooLong { max } => format!(
                "{} ({max}).",
                i18n.tr(
                    "O identificador do pacote excede o limite permitido de caracteres",
                    "Package identifier exceeds the maximum allowed character length",
                    "程序包标识符超过允许的最大字符长度"
                )
            ),
            Self::InvalidPackageIdChars { id } => format!(
                "{}: '{id}'",
                i18n.tr(
                    "O identificador do pacote contém caracteres não permitidos",
                    "Package identifier contains disallowed characters",
                    "程序包标识符包含不允许的字符"
                )
            ),
            Self::PathTraversalDetected => i18n
                .tr(
                    "O identificador do pacote não pode conter sequências de navegação de caminho.",
                    "Package identifier cannot contain path traversal segments.",
                    "程序包标识符不能包含路径遍历片段。",
                )
                .to_string(),
            Self::InsecureUrlScheme { url } => format!(
                "{}: '{url}'",
                i18n.tr(
                    "Apenas URLs HTTPS são permitidas para fontes remotas",
                    "Only HTTPS URLs are allowed for remote sources",
                    "远程来源仅允许使用 HTTPS 链接"
                )
            ),
            Self::InvalidUrl { url } => format!(
                "{}: '{url}'",
                i18n.tr(
                    "URL de fonte remota inválida",
                    "Invalid remote source URL",
                    "无效的远程来源链接"
                )
            ),
        }
    }
}

/// Validates a WinGet package identifier before passing it to any external process.
///
/// Enforces a strict allowlist of characters (`A-Z`, `a-z`, `0-9`, `.`, `_`, `-`, `+`)
/// and rejects path traversal, whitespace, quotes, or shell metacharacters.
pub fn validate_package_id(id: &str) -> Result<(), SecurityError> {
    const MAX_LEN: usize = 256;
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Err(SecurityError::EmptyPackageId);
    }
    if trimmed.len() > MAX_LEN {
        return Err(SecurityError::PackageIdTooLong { max: MAX_LEN });
    }
    if trimmed.contains("..") {
        return Err(SecurityError::PathTraversalDetected);
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
    {
        return Err(SecurityError::InvalidPackageIdChars {
            id: trimmed.to_string(),
        });
    }
    Ok(())
}

/// Validates that a custom metadata feed URL uses HTTPS and has a plausible host.
pub fn validate_https_url(url: &str) -> Result<String, SecurityError> {
    let trimmed = url.trim();
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return Err(SecurityError::InsecureUrlScheme {
            url: trimmed.to_string(),
        });
    };

    let host = rest.split('/').next().unwrap_or_default();
    if host.is_empty()
        || !host.contains('.')
        || host.contains(' ')
        || trimmed.chars().any(|c| c.is_control())
    {
        return Err(SecurityError::InvalidUrl {
            url: trimmed.to_string(),
        });
    }

    Ok(trimmed.to_string())
}

/// Heuristic to avoid misclassifying temporary/portable folders as installed programs.
pub fn is_portable_or_temp_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase().replace('/', "\\");
    let markers = [
        "\\temp\\",
        "\\tmp\\",
        "\\downloads\\",
        "\\portable\\",
        "\\portableapps\\",
        "\\desktop\\",
        "\\appdata\\local\\temp\\",
    ];
    markers.iter().any(|m| lower.contains(m))
}

/// Safely splits a Windows UninstallString into `(executable_path, arguments)` without
/// invoking a shell (`cmd.exe`), preventing command injection.
///
/// Only accepts:
/// - `msiexec` / `msiexec.exe` with safe MSI flags (`/X`, `/I`, `/qn`, `/qb`, `/passive`, `/norestart`, `{GUID}`)
/// - An explicit path to an existing local `.exe` file
pub fn parse_safe_uninstall_command(raw: &str) -> Option<(String, Vec<String>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Reject shell chaining or redirection metacharacters outright.
    if trimmed
        .chars()
        .any(|c| matches!(c, '&' | '|' | ';' | '>' | '<' | '`' | '\n' | '\r'))
    {
        return None;
    }

    let (exe, rest) = if let Some(after_quote) = trimmed.strip_prefix('"') {
        let end_quote = after_quote.find('"')?;
        let exe = after_quote[..end_quote].trim().to_string();
        let rest = after_quote[end_quote + 1..].trim();
        (exe, rest)
    } else {
        // Handle unquoted paths that may contain spaces up to `.exe`
        let lower = trimmed.to_ascii_lowercase();
        if let Some(idx) = lower.find(".exe") {
            let split_at = idx + 4;
            let exe = trimmed[..split_at].trim().to_string();
            let rest = trimmed[split_at..].trim();
            (exe, rest)
        } else {
            let mut parts = trimmed.splitn(2, char::is_whitespace);
            let exe = parts.next()?.trim().to_string();
            let rest = parts.next().unwrap_or("").trim();
            (exe, rest)
        }
    };

    if exe.is_empty() {
        return None;
    }

    let args = split_windows_args(rest);
    let exe_lower = exe.to_ascii_lowercase();

    // Case 1: MSI uninstaller
    if exe_lower == "msiexec" || exe_lower == "msiexec.exe" || exe_lower.ends_with("\\msiexec.exe")
    {
        // Convert `/I{GUID}` to `/X{GUID}` so uninstall actually removes rather than repairs.
        let mut normalized_args = Vec::with_capacity(args.len());
        let mut has_guid = false;
        for arg in args {
            let upper = arg.to_ascii_uppercase();
            if let Some(guid) = upper.strip_prefix("/I")
                && guid.starts_with('{')
                && guid.ends_with('}')
            {
                has_guid = true;
                normalized_args.push(format!("/X{}", &arg[2..]));
                continue;
            }
            if upper == "/I" {
                normalized_args.push("/X".to_string());
                continue;
            }
            if (arg.starts_with('{') && arg.ends_with('}'))
                || (upper.starts_with("/X{") && upper.ends_with('}'))
            {
                has_guid = true;
            }
            normalized_args.push(arg);
        }
        if has_guid {
            return Some(("msiexec.exe".to_string(), normalized_args));
        }
        return None;
    }

    // Case 2: Local executable file that exists on disk and is not a generic shell/script host
    let disallowed_hosts = [
        "cmd.exe",
        "powershell.exe",
        "pwsh.exe",
        "wscript.exe",
        "cscript.exe",
        "mshta.exe",
        "rundll32.exe",
    ];
    let file_name = Path::new(&exe)
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if disallowed_hosts.contains(&file_name.as_str()) {
        return None;
    }

    if exe_lower.ends_with(".exe") && Path::new(&exe).is_file() {
        return Some((exe, args));
    }

    None
}

/// Splits command-line arguments respecting double-quoted spans.
fn split_windows_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;

    for ch in input.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
            }
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

/// Escapes special XML characters for safe embedding inside Windows Toast XML templates.
pub fn xml_escape(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            c if c.is_control() && c != '\n' => {}
            c => escaped.push(c),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_legitimate_winget_ids() {
        assert!(validate_package_id("Microsoft.VisualStudioCode").is_ok());
        assert!(validate_package_id("Microsoft.VCRedist.2015+.x64").is_ok());
        assert!(validate_package_id("7zip.7zip").is_ok());
        assert!(validate_package_id("Git.Git_2").is_ok());
    }

    #[test]
    fn rejects_malicious_package_ids() {
        assert!(validate_package_id("").is_err());
        assert!(validate_package_id("foo && calc.exe").is_err());
        assert!(validate_package_id("foo;rm -rf /").is_err());
        assert!(validate_package_id("..\\Windows\\System32").is_err());
        assert!(validate_package_id("id\" --override evil").is_err());
    }

    #[test]
    fn validates_https_urls() {
        assert!(validate_https_url("https://api.github.com/repos/foo/bar/releases/latest").is_ok());
        assert!(validate_https_url("http://insecure.example.com/feed.json").is_err());
        assert!(validate_https_url("file:///C:/Windows/win.ini").is_err());
    }

    #[test]
    fn parses_msi_uninstall_commands_safely() {
        let parsed =
            parse_safe_uninstall_command("MsiExec.exe /I{12345678-ABCD-1234-ABCD-1234567890AB}");
        assert_eq!(
            parsed,
            Some((
                "msiexec.exe".to_string(),
                vec!["/X{12345678-ABCD-1234-ABCD-1234567890AB}".to_string()]
            ))
        );

        assert!(parse_safe_uninstall_command("cmd.exe /c del /f *").is_none());
        assert!(parse_safe_uninstall_command("MsiExec.exe /X{ABC} && calc.exe").is_none());
    }

    #[test]
    fn escapes_xml_safely() {
        assert_eq!(
            xml_escape("A & B <C> \"D\" 'E'"),
            "A &amp; B &lt;C&gt; &quot;D&quot; &apos;E&apos;"
        );
    }
}
