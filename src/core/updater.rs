//! Asynchronous software update orchestrator with concurrency control, safe cancellation,
//! post-update version verification, audit logging, and safe uninstallation.

use crate::core::models::{
    AppSettings, AppSource, Application, AvailableUpdate, UpdateOutcome, UpdateProgress,
    UpdateStatus,
};
use crate::core::version::compare_versions;
use crate::database::Database;
use crate::integrations::winget::{self, WinGetError};
use crate::services::notifications::{NotificationKind, send_notification};
use crate::utils::i18n::I18n;
use crate::utils::security::{parse_safe_uninstall_command, validate_package_id};
use anyhow::{Context, Result};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::{Semaphore, mpsc, watch};
use tracing::{error, info, warn};

/// Events pushed from background update/uninstall tasks to the UI layer.
#[derive(Debug, Clone)]
pub enum UpdaterEvent {
    Progress(UpdateProgress),
    BatchFinished {
        succeeded: usize,
        failed: usize,
        cancelled: usize,
    },
    UninstallCompleted {
        app_id: String,
        app_name: String,
        success: bool,
        message: String,
    },
}

/// Manages active update cancellation tokens and concurrency limits.
#[derive(Clone, Default)]
pub struct UpdateCoordinator {
    cancel_tokens: Arc<Mutex<HashMap<String, watch::Sender<bool>>>>,
}

impl UpdateCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests safe cancellation for an individual queued or downloading update.
    pub fn cancel_update(&self, app_id: &str) -> bool {
        if let Ok(guard) = self.cancel_tokens.lock()
            && let Some(tx) = guard.get(app_id)
        {
            let _ = tx.send(true);
            return true;
        }
        false
    }

    /// Requests safe cancellation for all currently queued/downloading updates.
    pub fn cancel_all(&self) {
        if let Ok(guard) = self.cancel_tokens.lock() {
            for tx in guard.values() {
                let _ = tx.send(true);
            }
        }
    }

    fn register_token(&self, app_id: &str) -> watch::Receiver<bool> {
        let (tx, rx) = watch::channel(false);
        if let Ok(mut guard) = self.cancel_tokens.lock() {
            guard.insert(app_id.to_string(), tx);
        }
        rx
    }

    fn unregister_token(&self, app_id: &str) {
        if let Ok(mut guard) = self.cancel_tokens.lock() {
            guard.remove(app_id);
        }
    }

    /// Spawns asynchronous execution of one or more updates respecting configured concurrency.
    pub fn start_updates(
        &self,
        updates: Vec<AvailableUpdate>,
        db: Database,
        settings: AppSettings,
        event_tx: mpsc::UnboundedSender<UpdaterEvent>,
        on_wake: Arc<dyn Fn() + Send + Sync>,
    ) {
        if updates.is_empty() {
            return;
        }

        let coordinator = self.clone();
        let max_concurrency = settings.batch_max_concurrency.clamp(1, 4);
        let semaphore = Arc::new(Semaphore::new(max_concurrency));
        let i18n = I18n::new(settings.language);

        // Emit `Queued` immediately for every scheduled item so the UI reflects the full batch right away.
        let mut prepared = Vec::with_capacity(updates.len());
        for upd in updates {
            let cancel_rx = coordinator.register_token(&upd.app_id);
            let _ = event_tx.send(UpdaterEvent::Progress(UpdateProgress {
                app_id: upd.app_id.clone(),
                package_id: upd.package_id.clone(),
                app_name: upd.app_name.clone(),
                previous_version: upd.installed_version.clone(),
                target_version: upd.available_version.clone(),
                status: UpdateStatus::Queued,
                progress_fraction: Some(0.0),
                stage_message: i18n.status_queued().to_string(),
                log_lines: Vec::new(),
                error_message: None,
                exit_code: None,
            }));
            prepared.push((upd, cancel_rx));
        }
        on_wake();

        tokio::spawn(async move {
            let mut handles = Vec::with_capacity(prepared.len());

            for (upd, cancel_rx) in prepared {
                let sem = Arc::clone(&semaphore);
                let db_clone = db.clone();
                let settings_clone = settings.clone();
                let tx = event_tx.clone();
                let wake = Arc::clone(&on_wake);
                let coord = coordinator.clone();

                handles.push(tokio::spawn(async move {
                    let outcome = execute_single_update(
                        upd.clone(),
                        sem,
                        cancel_rx,
                        db_clone,
                        settings_clone,
                        tx,
                        wake,
                    )
                    .await;
                    coord.unregister_token(&upd.app_id);
                    outcome
                }));
            }

            let mut succeeded = 0usize;
            let mut failed = 0usize;
            let mut cancelled = 0usize;
            for h in handles {
                match h.await {
                    Ok(UpdateOutcome::Success | UpdateOutcome::AlreadyUpToDate) => succeeded += 1,
                    Ok(UpdateOutcome::Cancelled) => cancelled += 1,
                    Ok(UpdateOutcome::Failed) | Err(_) => failed += 1,
                }
            }

            let _ = event_tx.send(UpdaterEvent::BatchFinished {
                succeeded,
                failed,
                cancelled,
            });
            on_wake();
        });
    }
}

async fn execute_single_update(
    upd: AvailableUpdate,
    semaphore: Arc<Semaphore>,
    cancel_rx: watch::Receiver<bool>,
    db: Database,
    settings: AppSettings,
    event_tx: mpsc::UnboundedSender<UpdaterEvent>,
    on_wake: Arc<dyn Fn() + Send + Sync>,
) -> UpdateOutcome {
    let i18n = I18n::new(settings.language);
    let mut progress = UpdateProgress {
        app_id: upd.app_id.clone(),
        package_id: upd.package_id.clone(),
        app_name: upd.app_name.clone(),
        previous_version: upd.installed_version.clone(),
        target_version: upd.available_version.clone(),
        status: UpdateStatus::Queued,
        progress_fraction: Some(0.0),
        stage_message: i18n.status_queued().to_string(),
        log_lines: Vec::new(),
        error_message: None,
        exit_code: None,
    };

    let emit = |p: &UpdateProgress| {
        let _ = event_tx.send(UpdaterEvent::Progress(p.clone()));
        on_wake();
    };

    // Wait for concurrency slot while watching cancellation
    let _permit = {
        let mut cancel_watch = cancel_rx.clone();
        tokio::select! {
            permit_res = semaphore.acquire() => {
                match permit_res {
                    Ok(p) => p,
                    Err(_) => return UpdateOutcome::Failed,
                }
            }
            changed = cancel_watch.changed() => {
                if changed.is_ok() && *cancel_watch.borrow() {
                    progress.status = UpdateStatus::Cancelled;
                    progress.stage_message = i18n.status_cancelled().to_string();
                    progress.error_message = Some(WinGetError::Cancelled.user_message(i18n));
                    emit(&progress);
                    let _ = db.record_update_history(
                        &upd.app_id,
                        &upd.app_name,
                        &upd.package_id,
                        &upd.installed_version,
                        &upd.available_version,
                        UpdateOutcome::Cancelled,
                        &upd.source,
                        progress.error_message.as_deref(),
                        None,
                        None,
                    );
                    return UpdateOutcome::Cancelled;
                }
                return UpdateOutcome::Failed;
            }
        }
    };

    if *cancel_rx.borrow() {
        progress.status = UpdateStatus::Cancelled;
        progress.stage_message = i18n.status_cancelled().to_string();
        progress.error_message = Some(WinGetError::Cancelled.user_message(i18n));
        emit(&progress);
        let _ = db.record_update_history(
            &upd.app_id,
            &upd.app_name,
            &upd.package_id,
            &upd.installed_version,
            &upd.available_version,
            UpdateOutcome::Cancelled,
            &upd.source,
            progress.error_message.as_deref(),
            None,
            None,
        );
        return UpdateOutcome::Cancelled;
    }

    // Security check: only WinGet updates with strictly validated package IDs are executed.
    if upd.source != AppSource::WinGet {
        let msg = i18n
            .tr(
                "Fontes personalizadas fornecem apenas metadados de versão; atualize pelo instalador oficial do fabricante.",
                "Custom sources provide version metadata only; please update via the vendor's official installer.",
                "自定义来源仅提供版本元数据；请通过软件官方安装程序进行更新。",
            )
            .to_string();
        progress.status = UpdateStatus::Failed;
        progress.error_message = Some(msg.clone());
        progress.stage_message = i18n.status_failed().to_string();
        emit(&progress);
        let _ = db.record_update_history(
            &upd.app_id,
            &upd.app_name,
            &upd.package_id,
            &upd.installed_version,
            &upd.available_version,
            UpdateOutcome::Failed,
            &upd.source,
            Some(&msg),
            None,
            None,
        );
        return UpdateOutcome::Failed;
    }

    if let Err(err) = validate_package_id(&upd.package_id) {
        let msg = err.user_message(i18n);
        progress.status = UpdateStatus::Failed;
        progress.error_message = Some(msg.clone());
        emit(&progress);
        let _ = db.record_update_history(
            &upd.app_id,
            &upd.app_name,
            &upd.package_id,
            &upd.installed_version,
            &upd.available_version,
            UpdateOutcome::Failed,
            &upd.source,
            Some(&msg),
            None,
            None,
        );
        return UpdateOutcome::Failed;
    }

    progress.status = UpdateStatus::Downloading;
    progress.progress_fraction = Some(0.1);
    progress.stage_message = i18n.status_downloading().to_string();
    emit(&progress);

    let tx_stream = event_tx.clone();
    let wake_stream = Arc::clone(&on_wake);
    let mut live_progress = progress.clone();

    let exec_result = winget::upgrade_package(
        &upd.package_id,
        settings.non_interactive_winget,
        cancel_rx,
        move |evt| {
            live_progress.status = evt.status;
            if let Some(frac) = evt.progress_fraction {
                live_progress.progress_fraction = Some(frac.clamp(0.05, 0.9));
            } else if evt.status == UpdateStatus::Installing {
                live_progress.progress_fraction = Some(0.75);
            }
            live_progress.stage_message = evt.line.clone();
            if live_progress.log_lines.len() < 300 {
                live_progress.log_lines.push(evt.line);
            }
            let _ = tx_stream.send(UpdaterEvent::Progress(live_progress.clone()));
            wake_stream();
        },
    )
    .await;

    match exec_result {
        Ok(exec) => {
            progress.exit_code = Some(exec.exit_code);
            progress.log_lines = exec.logs.clone();
            let log_excerpt = tail_logs(&exec.logs, 25);

            // Post-update real verification: never assume completion solely from process exit.
            progress.status = UpdateStatus::Verifying;
            progress.progress_fraction = Some(0.92);
            progress.stage_message = i18n
                .tr(
                    "Verificando versão instalada após atualização...",
                    "Verifying installed version after update...",
                    "正在验证更新后的已安装版本...",
                )
                .to_string();
            emit(&progress);

            let verified_entry = winget::query_installed_package(&upd.package_id)
                .await
                .ok()
                .flatten();

            if exec.already_up_to_date {
                let verified_version = verified_entry
                    .as_ref()
                    .map(|e| e.version.clone())
                    .unwrap_or_else(|| upd.installed_version.clone());

                progress.status = UpdateStatus::AlreadyUpToDate;
                progress.progress_fraction = Some(1.0);
                progress.stage_message = i18n.status_already_up_to_date().to_string();
                emit(&progress);

                let _ = db.mark_application_updated(&upd.app_id, &verified_version);
                let _ = db.record_update_history(
                    &upd.app_id,
                    &upd.app_name,
                    &upd.package_id,
                    &upd.installed_version,
                    &verified_version,
                    UpdateOutcome::AlreadyUpToDate,
                    &upd.source,
                    None,
                    Some(exec.exit_code),
                    Some(&log_excerpt),
                );
                return UpdateOutcome::AlreadyUpToDate;
            }

            let (verified_ok, final_version, verify_note) = verify_upgrade_outcome(
                &upd.installed_version,
                &upd.available_version,
                verified_entry.as_ref(),
                exec.reboot_required,
                i18n,
            );

            if verified_ok {
                progress.status = UpdateStatus::Completed;
                progress.progress_fraction = Some(1.0);
                progress.stage_message =
                    verify_note.unwrap_or_else(|| i18n.status_completed().to_string());
                emit(&progress);

                let _ = db.mark_application_updated(&upd.app_id, &final_version);
                let _ = db.record_update_history(
                    &upd.app_id,
                    &upd.app_name,
                    &upd.package_id,
                    &upd.installed_version,
                    &final_version,
                    UpdateOutcome::Success,
                    &upd.source,
                    None,
                    Some(exec.exit_code),
                    Some(&log_excerpt),
                );

                send_notification(
                    &settings,
                    NotificationKind::UpdateSucceeded,
                    i18n.tr("Atualização Concluída", "Update Completed", "更新已完成"),
                    &format!("{} → {}", upd.app_name, final_version),
                );
                info!(package = %upd.package_id, version = %final_version, "Verified successful update");
                UpdateOutcome::Success
            } else {
                let err_msg = verify_note.unwrap_or_else(|| {
                    i18n.tr(
                        "O instalador terminou sem erro, mas a versão instalada não mudou na verificação posterior.",
                        "Installer exited without error, but post-update verification showed the installed version did not change.",
                        "安装程序虽未报错退出，但更新后验证显示已安装版本未发生变化。",
                    )
                    .to_string()
                });
                progress.status = UpdateStatus::Failed;
                progress.error_message = Some(err_msg.clone());
                progress.stage_message = i18n.status_failed().to_string();
                emit(&progress);

                let _ = db.record_update_history(
                    &upd.app_id,
                    &upd.app_name,
                    &upd.package_id,
                    &upd.installed_version,
                    &final_version,
                    UpdateOutcome::Failed,
                    &upd.source,
                    Some(&err_msg),
                    Some(exec.exit_code),
                    Some(&log_excerpt),
                );

                send_notification(
                    &settings,
                    NotificationKind::UpdateFailed,
                    i18n.tr(
                        "Falha na Verificação da Atualização",
                        "Update Verification Failed",
                        "更新验证失败",
                    ),
                    &format!("{}: {}", upd.app_name, err_msg),
                );
                warn!(package = %upd.package_id, detail = %err_msg, "Post-update verification failed");
                UpdateOutcome::Failed
            }
        }
        Err(WinGetError::Cancelled) => {
            progress.status = UpdateStatus::Cancelled;
            progress.stage_message = i18n.status_cancelled().to_string();
            progress.error_message = Some(WinGetError::Cancelled.user_message(i18n));
            emit(&progress);

            let _ = db.record_update_history(
                &upd.app_id,
                &upd.app_name,
                &upd.package_id,
                &upd.installed_version,
                &upd.available_version,
                UpdateOutcome::Cancelled,
                &upd.source,
                progress.error_message.as_deref(),
                None,
                None,
            );
            UpdateOutcome::Cancelled
        }
        Err(err) => {
            let exit_code = match &err {
                WinGetError::CommandFailed { code, .. } => *code,
                _ => None,
            };
            let user_msg = err.user_message(i18n);
            error!(package = %upd.package_id, error = %err, "Update failed");

            progress.status = UpdateStatus::Failed;
            progress.exit_code = exit_code;
            progress.error_message = Some(user_msg.clone());
            progress.stage_message = i18n.status_failed().to_string();
            emit(&progress);

            let _ = db.record_update_history(
                &upd.app_id,
                &upd.app_name,
                &upd.package_id,
                &upd.installed_version,
                &upd.available_version,
                UpdateOutcome::Failed,
                &upd.source,
                Some(&user_msg),
                exit_code,
                None,
            );

            send_notification(
                &settings,
                NotificationKind::UpdateFailed,
                i18n.tr("Falha durante Atualização", "Update Failed", "更新失败"),
                &format!("{}: {}", upd.app_name, user_msg),
            );
            UpdateOutcome::Failed
        }
    }
}

/// Validates whether post-update WinGet inspection confirms that the version moved forward.
pub fn verify_upgrade_outcome(
    previous_version: &str,
    target_version: &str,
    verified_entry: Option<&winget::WinGetListEntry>,
    reboot_required: bool,
    i18n: I18n,
) -> (bool, String, Option<String>) {
    if reboot_required {
        return (
            true,
            target_version.to_string(),
            Some(
                i18n.tr(
                    "Atualização concluída (reinicialização do Windows recomendada).",
                    "Update completed (Windows reboot recommended).",
                    "更新已完成（建议重启 Windows）。",
                )
                .to_string(),
            ),
        );
    }

    match verified_entry {
        Some(entry) => {
            let no_more_available = entry.available.is_none();
            let improved = compare_versions(&entry.version, previous_version) == Ordering::Greater;
            let reached_target = compare_versions(&entry.version, target_version) != Ordering::Less;

            if improved || reached_target || no_more_available {
                (true, entry.version.clone(), None)
            } else {
                (
                    false,
                    entry.version.clone(),
                    Some(format!(
                        "{}: {} ({}: {})",
                        i18n.tr(
                            "Versão ainda permanece em",
                            "Installed version remains at",
                            "当前已安装版本仍为"
                        ),
                        entry.version,
                        i18n.tr("esperado", "expected", "预期版本"),
                        target_version
                    )),
                )
            }
        }
        // Some installers momentarily change ARP product GUIDs immediately after upgrade
        // before WinGet refreshes; exit code 0 with no conflicting old version is accepted cautiously.
        None => (
            true,
            target_version.to_string(),
            Some(
                i18n.tr(
                    "Concluída (recomendado executar nova verificação para confirmar o catálogo).",
                    "Completed (run a quick refresh to confirm catalog metadata).",
                    "已完成（建议重新检查更新以刷新软件目录信息）。",
                )
                .to_string(),
            ),
        ),
    }
}

/// Safely uninstalls an application ONLY when a verified WinGet ID or safe local uninstaller exists.
pub async fn run_safe_uninstall(app: &Application, i18n: I18n) -> Result<String> {
    if !app.can_uninstall {
        anyhow::bail!(
            "{}",
            i18n.tr(
                "Nenhum método confiável de desinstalação foi identificado para este aplicativo.",
                "No reliable uninstall method was identified for this application.",
                "未找到此应用程序的可靠卸载方式。"
            )
        );
    }

    if let Some(pkg_id) = &app.package_id
        && validate_package_id(pkg_id).is_ok()
    {
        info!(package_id = %pkg_id, "Launching official winget uninstall");
        winget::uninstall_package(pkg_id)
            .await
            .map_err(|e| anyhow::anyhow!(e.user_message(i18n)))?;
        return Ok(i18n
            .tr(
                "Desinstalação concluída via WinGet.",
                "Uninstallation completed via WinGet.",
                "已通过 WinGet 完成卸载。",
            )
            .to_string());
    }

    let raw_cmd = app
        .uninstall_command
        .as_deref()
        .or(app.quiet_uninstall_command.as_deref())
        .context(i18n.tr(
            "Comando de desinstalação ausente.",
            "Missing uninstall command.",
            "缺少卸载命令。",
        ))?;

    let (exe, args) = parse_safe_uninstall_command(raw_cmd).context(i18n.tr(
        "O comando de desinstalação do Registro não passou na validação de segurança.",
        "Registry uninstall command did not pass safety validation.",
        "注册表中的卸载命令未通过安全校验。",
    ))?;

    info!(exe = %exe, args = ?args, "Launching verified native uninstaller");
    let status = tokio::process::Command::new(&exe)
        .args(&args)
        .status()
        .await
        .with_context(|| {
            format!(
                "{}: '{exe}'",
                i18n.tr(
                    "Falha ao iniciar o desinstalador",
                    "Failed to start uninstaller",
                    "启动卸载程序失败"
                )
            )
        })?;

    if status.success() || status.code() == Some(3010) {
        Ok(i18n
            .tr(
                "Desinstalador concluído com sucesso.",
                "Uninstaller completed successfully.",
                "卸载程序已成功完成。",
            )
            .to_string())
    } else if status.code() == Some(1602) {
        anyhow::bail!(
            "{}",
            i18n.tr(
                "Desinstalação cancelada pelo usuário.",
                "Uninstallation cancelled by user.",
                "卸载已由用户取消。"
            )
        );
    } else {
        anyhow::bail!(
            "{} ({:?})",
            i18n.tr(
                "Desinstalador encerrou com código de erro",
                "Uninstaller exited with error code",
                "卸载程序异常退出，错误代码"
            ),
            status.code()
        );
    }
}

fn tail_logs(lines: &[String], max_lines: usize) -> String {
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::i18n::Language;

    #[test]
    fn post_update_verification_accepts_upgraded_version_and_rejects_unchanged() {
        let i18n = I18n::new(Language::EnUs);

        let upgraded = winget::WinGetListEntry {
            name: "Git".to_string(),
            id: "Git.Git".to_string(),
            version: "2.47.1".to_string(),
            available: None,
            source: Some("winget".to_string()),
        };
        let (ok, ver, _) = verify_upgrade_outcome("2.45.0", "2.47.1", Some(&upgraded), false, i18n);
        assert!(ok);
        assert_eq!(ver, "2.47.1");

        let unchanged = winget::WinGetListEntry {
            name: "Git".to_string(),
            id: "Git.Git".to_string(),
            version: "2.45.0".to_string(),
            available: Some("2.47.1".to_string()),
            source: Some("winget".to_string()),
        };
        let (ok2, ver2, msg2) =
            verify_upgrade_outcome("2.45.0", "2.47.1", Some(&unchanged), false, i18n);
        assert!(!ok2);
        assert_eq!(ver2, "2.45.0");
        assert!(msg2.is_some());
    }
}
