//! Native Windows Registry integration using `windows-rs`.
//!
//! Enumerates installed software from HKLM (64-bit & 32-bit WOW6432Node) and HKCU
//! uninstall hives, reads Windows system theme preference, and manages optional
//! Windows Startup registration.

use crate::core::models::AppSource;
use crate::utils::security::is_portable_or_temp_path;
use anyhow::Result;
use tracing::{debug, warn};

/// Raw application entry discovered from a Windows Registry Uninstall key.
#[derive(Debug, Clone)]
pub struct RegistryAppEntry {
    pub reg_key_name: String,
    pub display_name: String,
    pub display_version: String,
    pub publisher: Option<String>,
    pub install_location: Option<String>,
    pub uninstall_string: Option<String>,
    pub quiet_uninstall_string: Option<String>,
    pub source: AppSource,
}

/// Enumerates installed applications from standard Windows Uninstall Registry keys.
pub fn scan_installed_registry_apps() -> Result<Vec<RegistryAppEntry>> {
    #[cfg(windows)]
    {
        windows_impl::scan_all_hives()
    }

    #[cfg(not(windows))]
    {
        Ok(Vec::new())
    }
}

/// Returns `true` when Windows is currently configured to use Dark Mode for apps.
pub fn detect_windows_dark_theme() -> bool {
    #[cfg(windows)]
    {
        windows_impl::is_system_dark_mode().unwrap_or(true)
    }

    #[cfg(not(windows))]
    {
        true
    }
}

/// Enables or disables UpdateHub auto-start in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
pub fn set_windows_startup(enabled: bool, exe_path: &std::path::Path) -> Result<()> {
    #[cfg(windows)]
    {
        windows_impl::configure_startup(enabled, exe_path)
    }

    #[cfg(not(windows))]
    {
        let _ = (enabled, exe_path);
        Ok(())
    }
}

/// Checks whether UpdateHub currently has a Windows Startup entry in HKCU Run.
pub fn is_windows_startup_enabled() -> bool {
    #[cfg(windows)]
    {
        windows_impl::check_startup_enabled()
    }

    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use anyhow::Context;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WOW64_32KEY,
        KEY_WOW64_64KEY, REG_DWORD, REG_EXPAND_SZ, REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE,
        RegCloseKey, RegDeleteValueW, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW,
    };
    use windows::core::{PCWSTR, PWSTR};

    const STARTUP_RUN_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const STARTUP_VALUE_NAME: &str = "UpdateHub";

    /// RAII guard guaranteeing every opened `HKEY` is closed on drop.
    struct RegKeyGuard(HKEY);

    impl Drop for RegKeyGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: `self.0` is a valid handle acquired via `RegOpenKeyExW` and owned exclusively by this guard.
                unsafe {
                    let _ = RegCloseKey(self.0);
                }
            }
        }
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn open_key(root: HKEY, subkey: &str, access: REG_SAM_FLAGS) -> Option<RegKeyGuard> {
        let wide = to_wide_null(subkey);
        let mut hkey = HKEY::default();
        // SAFETY: `wide` is a valid null-terminated UTF-16 string and `hkey` is a valid out-pointer.
        let status = unsafe {
            RegOpenKeyExW(
                root,
                PCWSTR::from_raw(wide.as_ptr()),
                None,
                access,
                &mut hkey,
            )
        };
        if status == ERROR_SUCCESS {
            Some(RegKeyGuard(hkey))
        } else {
            None
        }
    }

    fn read_reg_string(hkey: HKEY, value_name: &str) -> Option<String> {
        let wide_name = to_wide_null(value_name);
        let mut reg_type = REG_VALUE_TYPE::default();
        let mut byte_len: u32 = 0;

        // SAFETY: First call queries required buffer size in bytes.
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR::from_raw(wide_name.as_ptr()),
                None,
                Some(&mut reg_type),
                None,
                Some(&mut byte_len),
            )
        };
        if status != ERROR_SUCCESS || byte_len == 0 {
            return None;
        }
        if reg_type != REG_SZ && reg_type != REG_EXPAND_SZ {
            return None;
        }

        let mut buffer = vec![0u8; byte_len as usize];
        // SAFETY: `buffer` has length `byte_len` bytes, matching `lpcbdata`.
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR::from_raw(wide_name.as_ptr()),
                None,
                Some(&mut reg_type),
                Some(buffer.as_mut_ptr()),
                Some(&mut byte_len),
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }

        let u16_len = (byte_len as usize) / 2;
        let mut wide_chars = Vec::with_capacity(u16_len);
        for chunk in buffer.as_chunks::<2>().0 {
            wide_chars.push(u16::from_le_bytes([chunk[0], chunk[1]]));
        }
        while wide_chars.last() == Some(&0) {
            wide_chars.pop();
        }
        let s = String::from_utf16_lossy(&wide_chars).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }

    fn read_reg_dword(hkey: HKEY, value_name: &str) -> Option<u32> {
        let wide_name = to_wide_null(value_name);
        let mut reg_type = REG_VALUE_TYPE::default();
        let mut data = [0u8; 4];
        let mut byte_len: u32 = 4;

        // SAFETY: `data` is a 4-byte buffer matching `byte_len = 4`.
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR::from_raw(wide_name.as_ptr()),
                None,
                Some(&mut reg_type),
                Some(data.as_mut_ptr()),
                Some(&mut byte_len),
            )
        };
        if status == ERROR_SUCCESS && reg_type == REG_DWORD && byte_len == 4 {
            Some(u32::from_le_bytes(data))
        } else {
            None
        }
    }

    pub fn scan_all_hives() -> Result<Vec<RegistryAppEntry>> {
        let targets: &[(HKEY, &str, REG_SAM_FLAGS, AppSource)] = &[
            (
                HKEY_LOCAL_MACHINE,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ | KEY_WOW64_64KEY,
                AppSource::RegistryMachine,
            ),
            (
                HKEY_LOCAL_MACHINE,
                "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ | KEY_WOW64_32KEY,
                AppSource::RegistryMachine,
            ),
            (
                HKEY_CURRENT_USER,
                "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
                KEY_READ,
                AppSource::RegistryUser,
            ),
        ];

        let mut results = Vec::new();
        for (root, path, access, source) in targets {
            if let Some(parent) = open_key(*root, path, *access) {
                enumerate_uninstall_key(parent.0, *access, source.clone(), &mut results);
            } else {
                debug!(
                    subkey = path,
                    "Registry uninstall hive unavailable or inaccessible"
                );
            }
        }
        Ok(results)
    }

    fn enumerate_uninstall_key(
        parent: HKEY,
        access: REG_SAM_FLAGS,
        source: AppSource,
        out: &mut Vec<RegistryAppEntry>,
    ) {
        let mut index: u32 = 0;
        let mut name_buf = vec![0u16; 512];

        loop {
            let mut name_len: u32 = name_buf.len() as u32;
            // SAFETY: `name_buf` has capacity `name_len` UTF-16 units; `RegEnumKeyExW` writes at most `name_len`.
            let status = unsafe {
                RegEnumKeyExW(
                    parent,
                    index,
                    Some(PWSTR::from_raw(name_buf.as_mut_ptr())),
                    &mut name_len,
                    None,
                    None,
                    None,
                    None,
                )
            };

            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status == ERROR_MORE_DATA {
                name_buf.resize(name_buf.len() * 2, 0);
                continue;
            }
            if status != ERROR_SUCCESS {
                warn!(
                    index,
                    code = status.0,
                    "Stopped enumerating registry key early"
                );
                break;
            }

            index += 1;
            let subkey_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            if subkey_name.is_empty() {
                continue;
            }

            let Some(subkey) = open_key(parent, &subkey_name, access) else {
                continue;
            };

            // Filter out system components, hotfixes, and nested updates.
            if read_reg_dword(subkey.0, "SystemComponent") == Some(1) {
                continue;
            }
            if read_reg_string(subkey.0, "ParentKeyName").is_some() {
                continue;
            }
            if let Some(release_type) = read_reg_string(subkey.0, "ReleaseType") {
                let lower = release_type.to_ascii_lowercase();
                if lower.contains("update") || lower.contains("hotfix") {
                    continue;
                }
            }

            let Some(display_name) = read_reg_string(subkey.0, "DisplayName") else {
                continue;
            };

            let uninstall_string = read_reg_string(subkey.0, "UninstallString");
            let quiet_uninstall_string = read_reg_string(subkey.0, "QuietUninstallString");
            if uninstall_string.is_none() && quiet_uninstall_string.is_none() {
                continue;
            }

            let install_location = read_reg_string(subkey.0, "InstallLocation")
                .map(|s| s.trim_matches('"').to_string())
                .filter(|s| !s.is_empty());

            // Avoid misclassifying portable / temp directory binaries as installed programs.
            if let Some(loc) = &install_location
                && is_portable_or_temp_path(loc)
            {
                debug!(name = %display_name, path = %loc, "Skipping portable/temp registry entry");
                continue;
            }

            let display_version = read_reg_string(subkey.0, "DisplayVersion")
                .unwrap_or_else(|| "Unknown".to_string());
            let publisher = read_reg_string(subkey.0, "Publisher");

            out.push(RegistryAppEntry {
                reg_key_name: subkey_name,
                display_name,
                display_version,
                publisher,
                install_location,
                uninstall_string,
                quiet_uninstall_string,
                source: source.clone(),
            });
        }
    }

    pub fn is_system_dark_mode() -> Option<bool> {
        let key = open_key(
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
            KEY_READ,
        )?;
        let apps_use_light = read_reg_dword(key.0, "AppsUseLightTheme")?;
        Some(apps_use_light == 0)
    }

    pub fn configure_startup(enabled: bool, exe_path: &Path) -> Result<()> {
        let key = open_key(HKEY_CURRENT_USER, STARTUP_RUN_PATH, KEY_SET_VALUE)
            .context("Failed to open HKCU Run registry key")?;
        let val_name = to_wide_null(STARTUP_VALUE_NAME);

        if enabled {
            let quoted = format!("\"{}\"", exe_path.display());
            let wide_data = to_wide_null(&quoted);
            let bytes: Vec<u8> = wide_data.iter().flat_map(|u| u.to_le_bytes()).collect();
            // SAFETY: `val_name` is null-terminated UTF-16 and `bytes` encodes a valid null-terminated REG_SZ.
            let status = unsafe {
                RegSetValueExW(
                    key.0,
                    PCWSTR::from_raw(val_name.as_ptr()),
                    None,
                    REG_SZ,
                    Some(&bytes),
                )
            };
            if status != ERROR_SUCCESS {
                anyhow::bail!("RegSetValueExW failed with error code {}", status.0);
            }
        } else {
            // SAFETY: `val_name` is null-terminated UTF-16; ignoring ERROR_FILE_NOT_FOUND when already absent.
            let _ = unsafe { RegDeleteValueW(key.0, PCWSTR::from_raw(val_name.as_ptr())) };
        }
        Ok(())
    }

    pub fn check_startup_enabled() -> bool {
        let Some(key) = open_key(HKEY_CURRENT_USER, STARTUP_RUN_PATH, KEY_READ) else {
            return false;
        };
        read_reg_string(key.0, STARTUP_VALUE_NAME).is_some()
    }
}
