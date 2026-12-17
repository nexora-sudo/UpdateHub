//! Native Windows Toast Notifications implemented directly through `windows-rs` WinRT APIs.

use crate::core::models::AppSettings;
use crate::utils::i18n::I18n;
use crate::utils::security::xml_escape;
use tracing::{debug, warn};

/// Categories of notifications UpdateHub can dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    UpdatesAvailable,
    ScanCompleted,
    UpdateSucceeded,
    UpdateFailed,
    Test,
}

/// Dispatches a native Windows Toast Notification if permitted by the user's current settings.
pub fn send_notification(settings: &AppSettings, kind: NotificationKind, title: &str, body: &str) {
    if kind != NotificationKind::Test {
        if !settings.notifications_enabled {
            return;
        }
        let allowed = match kind {
            NotificationKind::UpdatesAvailable => settings.notify_on_updates_found,
            NotificationKind::ScanCompleted => settings.notify_on_scan_complete,
            NotificationKind::UpdateSucceeded | NotificationKind::UpdateFailed => {
                settings.notify_on_update_result
            }
            NotificationKind::Test => true,
        };
        if !allowed {
            return;
        }
    }

    let title_owned = title.to_string();
    let body_owned = body.to_string();

    // Dispatch on a short-lived worker thread so WinRT COM initialization never collides with the UI thread.
    std::thread::spawn(move || {
        if let Err(err) = show_native_toast(&title_owned, &body_owned) {
            warn!(error = %err, "Failed to display native Windows toast notification");
        }
    });
}

/// Helper to build a localized test notification.
pub fn send_test_notification(settings: &AppSettings) {
    let i18n = I18n::new(settings.language);
    send_notification(
        settings,
        NotificationKind::Test,
        "UpdateHub",
        i18n.tr(
            "Notificações nativas do Windows estão configuradas e funcionando corretamente.",
            "Native Windows notifications are configured and working properly.",
            "Windows 原生通知已正确配置并正常运行。",
        ),
    );
}

#[cfg(windows)]
fn show_native_toast(title: &str, body: &str) -> anyhow::Result<()> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, REG_SZ, RegCloseKey, RegCreateKeyW, RegSetValueExW,
    };
    use windows::core::{HSTRING, PCWSTR};

    const AUMID: &str = "UpdateHub.Desktop";

    // Register AppUserModelId in HKCU so Windows displays "UpdateHub" as the notification sender
    // even when running as an unpackaged standalone executable.
    let to_wide = |s: &str| -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    let subkey = to_wide(&format!("Software\\Classes\\AppUserModelId\\{AUMID}"));
    let mut hkey = HKEY::default();
    // SAFETY: Valid null-terminated UTF-16 key name and output HKEY pointer.
    let create_status = unsafe {
        RegCreateKeyW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(subkey.as_ptr()),
            &mut hkey,
        )
    };
    if create_status == ERROR_SUCCESS {
        let val_name = to_wide("DisplayName");
        let val_data = to_wide("UpdateHub");
        let bytes: Vec<u8> = val_data.iter().flat_map(|u| u.to_le_bytes()).collect();
        // SAFETY: `hkey` is open and valid; `val_name` and `bytes` are null-terminated UTF-16.
        unsafe {
            let _ = RegSetValueExW(
                hkey,
                PCWSTR::from_raw(val_name.as_ptr()),
                None,
                REG_SZ,
                Some(&bytes),
            );
            let _ = RegCloseKey(hkey);
        }
    }

    // SAFETY: Initialize COM on this dedicated notification worker thread and uninitialize on exit.
    let com_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: Matches successful `CoInitializeEx` on this same thread.
                unsafe { CoUninitialize() };
            }
        }
    }
    let _com_guard = ComGuard(com_hr.is_ok());

    let xml_payload = format!(
        r#"<toast>
  <visual>
    <binding template="ToastGeneric">
      <text>{}</text>
      <text>{}</text>
    </binding>
  </visual>
</toast>"#,
        xml_escape(title),
        xml_escape(body)
    );

    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml_payload))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID))?;
    notifier.Show(&toast)?;
    debug!(title, "Dispatched native Windows toast notification");
    Ok(())
}

#[cfg(not(windows))]
fn show_native_toast(title: &str, body: &str) -> anyhow::Result<()> {
    debug!(
        title,
        body, "Native Windows toast skipped on non-Windows target"
    );
    Ok(())
}
