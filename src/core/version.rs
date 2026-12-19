//! Robust software version parsing and comparison tailored for Windows applications & WinGet.
//!
//! Supports SemVer 2.0 (`1.2.3-rc.1+build`), 4-part Windows file versions (`14.44.35211.0`),
//! calendar versions (`2026.12.1`), and WinGet range prefixes (`< 3.14.7`, `> 1.0`).

use std::cmp::Ordering;
use std::fmt;

/// A single component inside a pre-release tag (numeric or lexical).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreReleasePart {
    Numeric(u64),
    AlphaNumeric(String),
}

impl Ord for PreReleasePart {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Numeric(a), Self::Numeric(b)) => a.cmp(b),
            // Per SemVer 2.0: numeric identifiers always have lower precedence than non-numeric.
            (Self::Numeric(_), Self::AlphaNumeric(_)) => Ordering::Less,
            (Self::AlphaNumeric(_), Self::Numeric(_)) => Ordering::Greater,
            (Self::AlphaNumeric(a), Self::AlphaNumeric(b)) => pre_release_weight(a)
                .cmp(&pre_release_weight(b))
                .then_with(|| a.cmp(b)),
        }
    }
}

impl PartialOrd for PreReleasePart {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn pre_release_weight(token: &str) -> u8 {
    match token.to_ascii_lowercase().as_str() {
        "dev" | "nightly" => 1,
        "alpha" | "a" => 2,
        "beta" | "b" => 3,
        "preview" | "pre" => 4,
        "rc" => 5,
        _ => 6,
    }
}

/// Bound modifier emitted by WinGet when an installed version is known only as an upper/lower bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionBound {
    Exact,
    LessThan,
    GreaterThan,
}

/// Parsed software version representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppVersion {
    pub raw: String,
    pub bound: VersionBound,
    pub numeric_parts: Vec<u64>,
    pub pre_release: Vec<PreReleasePart>,
    pub build_metadata: Option<String>,
}

impl AppVersion {
    /// Attempts to parse an arbitrary version string into a structured [`AppVersion`].
    ///
    /// Returns `None` for blank or sentinel strings like `"Unknown"` / `"Desconhecida"`.
    pub fn parse(input: &str) -> Option<Self> {
        let raw = input.trim();
        if raw.is_empty() {
            return None;
        }
        let lower = raw.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "unknown" | "desconhecida" | "desconhecido" | "未知" | "n/a" | "none" | "-"
        ) {
            return None;
        }

        let (bound, rest) = if let Some(s) = raw.strip_prefix("<=") {
            (VersionBound::LessThan, s.trim())
        } else if let Some(s) = raw.strip_prefix('<') {
            (VersionBound::LessThan, s.trim())
        } else if let Some(s) = raw.strip_prefix(">=") {
            (VersionBound::GreaterThan, s.trim())
        } else if let Some(s) = raw.strip_prefix('>') {
            (VersionBound::GreaterThan, s.trim())
        } else {
            (VersionBound::Exact, raw)
        };

        let rest = rest.trim_start_matches(['v', 'V', '~', '^']).trim();

        // Separate optional build metadata (`+...`)
        let (without_build, build_metadata) = match rest.split_once('+') {
            Some((main, meta)) => (main, Some(meta.to_string())),
            None => (rest, None),
        };

        // Separate optional pre-release (`-...`)
        let (core_part, pre_part) = match without_build.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (without_build, None),
        };

        let mut numeric_parts = Vec::new();
        let mut trailing_pre = Vec::new();

        for seg in core_part.split('.') {
            let seg = seg.trim();
            if seg.is_empty() {
                continue;
            }
            if let Ok(num) = seg.parse::<u64>() {
                numeric_parts.push(num);
            } else {
                // Handle attached suffixes such as `3.14rc1` or `1.0b2`
                let digits_len = seg.chars().take_while(|c| c.is_ascii_digit()).count();
                if digits_len > 0 {
                    if let Ok(num) = seg[..digits_len].parse::<u64>() {
                        numeric_parts.push(num);
                    }
                    let suffix = &seg[digits_len..];
                    if !suffix.is_empty() {
                        trailing_pre
                            .push(PreReleasePart::AlphaNumeric(suffix.to_ascii_lowercase()));
                    }
                } else {
                    trailing_pre.push(PreReleasePart::AlphaNumeric(seg.to_ascii_lowercase()));
                }
            }
        }

        if numeric_parts.is_empty() {
            return None;
        }

        let mut pre_release = trailing_pre;
        if let Some(pre) = pre_part {
            for token in pre.split(['.', '-', '_']) {
                let token = token.trim();
                if token.is_empty() {
                    continue;
                }
                if let Ok(num) = token.parse::<u64>() {
                    pre_release.push(PreReleasePart::Numeric(num));
                } else {
                    pre_release.push(PreReleasePart::AlphaNumeric(token.to_ascii_lowercase()));
                }
            }
        }

        Some(Self {
            raw: raw.to_string(),
            bound,
            numeric_parts,
            pre_release,
            build_metadata,
        })
    }

    /// Compares two parsed versions, trimming insignificant trailing zeros on numeric parts
    /// (so `1.2` == `1.2.0` == `1.2.0.0`) and handling pre-release precedence and bounds.
    pub fn cmp_version(&self, other: &Self) -> Ordering {
        let max_len = self.numeric_parts.len().max(other.numeric_parts.len());
        for i in 0..max_len {
            let a = self.numeric_parts.get(i).copied().unwrap_or(0);
            let b = other.numeric_parts.get(i).copied().unwrap_or(0);
            match a.cmp(&b) {
                Ordering::Equal => continue,
                non_eq => return non_eq,
            }
        }

        // Pre-release has lower precedence than final release (`1.0.0-rc.1` < `1.0.0`)
        match (self.pre_release.is_empty(), other.pre_release.is_empty()) {
            (true, false) => return Ordering::Greater,
            (false, true) => return Ordering::Less,
            (false, false) => {
                let ord = self.pre_release.cmp(&other.pre_release);
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (true, true) => {}
        }

        // If numeric & pre-release parts are identical, `< 3.14.7` is strictly less than `3.14.7`.
        match (self.bound, other.bound) {
            (VersionBound::LessThan, VersionBound::Exact | VersionBound::GreaterThan) => {
                Ordering::Less
            }
            (VersionBound::Exact | VersionBound::GreaterThan, VersionBound::LessThan) => {
                Ordering::Greater
            }
            (VersionBound::GreaterThan, VersionBound::Exact) => Ordering::Greater,
            (VersionBound::Exact, VersionBound::GreaterThan) => Ordering::Less,
            _ => Ordering::Equal,
        }
    }
}

impl Ord for AppVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        self.cmp_version(other)
    }
}

impl PartialOrd for AppVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for AppVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.raw)
    }
}

/// Compares two version strings. Falls back to normalized string comparison when unparseable.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    match (AppVersion::parse(a), AppVersion::parse(b)) {
        (Some(va), Some(vb)) => va.cmp_version(&vb),
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (None, None) => a.trim().cmp(b.trim()),
    }
}

/// Returns `true` when `available` is strictly newer than `installed`.
pub fn is_newer_version(installed: &str, available: &str) -> bool {
    let inst_trimmed = installed.trim();
    let avail_trimmed = available.trim();
    if avail_trimmed.is_empty() {
        return false;
    }

    match (
        AppVersion::parse(inst_trimmed),
        AppVersion::parse(avail_trimmed),
    ) {
        (Some(vi), Some(va)) => va.cmp_version(&vi) == Ordering::Greater,
        // If installed version is unknown (e.g. "Unknown"), but available is valid, treat as update
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (None, None) => !inst_trimmed.eq_ignore_ascii_case(avail_trimmed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_and_windows_four_part_versions() {
        assert!(is_newer_version("1.2.3", "1.2.4"));
        assert!(is_newer_version("1.2.3", "1.10.0"));
        assert!(is_newer_version("14.44.35211.0", "14.52.37029.0"));
        assert!(is_newer_version("0.135.0", "1.3.210.0"));
        assert!(!is_newer_version("2.0.0", "2.0"));
        assert!(!is_newer_version("2.0.0.0", "2.0.0"));
        assert!(!is_newer_version("3.5.1", "3.4.9"));
    }

    #[test]
    fn handles_winget_bound_prefixes() {
        assert!(is_newer_version("< 3.14.7", "3.15.3"));
        assert!(is_newer_version("< 3.14.7", "3.14.7"));
        assert!(!is_newer_version("3.15.3", "< 3.14.7"));
    }

    #[test]
    fn handles_prerelease_and_v_prefix() {
        assert!(is_newer_version("v1.0.0-alpha.1", "v1.0.0-beta.1"));
        assert!(is_newer_version("1.0.0-rc.1", "1.0.0"));
        assert!(!is_newer_version("1.0.0", "1.0.0-rc.1"));
        assert_eq!(
            compare_versions("1.2.3+build1", "1.2.3+build99"),
            Ordering::Equal
        );
    }

    #[test]
    fn handles_unknown_installed_version() {
        assert!(is_newer_version("Unknown", "2.1.0"));
        assert!(is_newer_version("Desconhecida", "1.0.0"));
        assert!(!is_newer_version("1.0.0", "Unknown"));
    }
}
