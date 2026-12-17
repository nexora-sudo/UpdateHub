//! Internationalization (i18n) infrastructure supporting Portuguese (PT-BR) and English (EN-US),
//! structured for straightforward expansion to additional languages.

use serde::{Deserialize, Serialize};

/// Supported UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    PtBr,
    EnUs,
}

impl Language {
    pub const ALL: [Self; 2] = [Self::PtBr, Self::EnUs];

    pub fn code(self) -> &'static str {
        match self {
            Self::PtBr => "pt-BR",
            Self::EnUs => "en-US",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code.trim().to_ascii_lowercase().as_str() {
            "en" | "en-us" | "en_us" => Self::EnUs,
            _ => Self::PtBr,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::PtBr => "🇧🇷 Português (Brasil)",
            Self::EnUs => "🇺🇸 English (United States)",
        }
    }
}

/// Centralized translation catalog accessed via `I18n::new(lang)`.
#[derive(Debug, Clone, Copy)]
pub struct I18n {
    pub lang: Language,
}

impl I18n {
    pub const fn new(lang: Language) -> Self {
        Self { lang }
    }

    #[inline]
    pub const fn pick(&self, pt: &'static str, en: &'static str) -> &'static str {
        match self.lang {
            Language::PtBr => pt,
            Language::EnUs => en,
        }
    }

    // --- Navigation / Sidebar ---
    pub const fn app_tagline(&self) -> &'static str {
        self.pick(
            "Gerenciador Universal de Atualizações",
            "Universal Software Update Manager",
        )
    }

    pub const fn nav_overview(&self) -> &'static str {
        self.pick("Visão Geral", "Overview")
    }
    pub const fn nav_applications(&self) -> &'static str {
        self.pick("Aplicativos", "Applications")
    }
    pub const fn nav_updates(&self) -> &'static str {
        self.pick("Atualizações", "Updates")
    }
    pub const fn nav_history(&self) -> &'static str {
        self.pick("Histórico", "History")
    }
    pub const fn nav_settings(&self) -> &'static str {
        self.pick("Configurações", "Settings")
    }
    pub const fn nav_about(&self) -> &'static str {
        self.pick("Sobre", "About")
    }

    // --- Common actions ---
    pub const fn check_for_updates(&self) -> &'static str {
        self.pick("Verificar Atualizações", "Check for Updates")
    }
    pub const fn checking(&self) -> &'static str {
        self.pick("Verificando...", "Checking...")
    }
    pub const fn update(&self) -> &'static str {
        self.pick("Atualizar", "Update")
    }
    pub const fn updating(&self) -> &'static str {
        self.pick("Atualizando...", "Updating...")
    }
    pub const fn update_selected(&self) -> &'static str {
        self.pick("Atualizar Selecionados", "Update Selected")
    }
    pub const fn update_all(&self) -> &'static str {
        self.pick("Atualizar Todos", "Update All")
    }
    pub const fn cancel(&self) -> &'static str {
        self.pick("Cancelar", "Cancel")
    }
    pub const fn confirm(&self) -> &'static str {
        self.pick("Confirmar", "Confirm")
    }
    pub const fn close(&self) -> &'static str {
        self.pick("Fechar", "Close")
    }
    pub const fn save(&self) -> &'static str {
        self.pick("Salvar", "Save")
    }
    pub const fn reset_defaults(&self) -> &'static str {
        self.pick("Restaurar Padrões", "Reset Defaults")
    }
    pub const fn browse(&self) -> &'static str {
        self.pick("Selecionar Pasta", "Browse Folder")
    }
    pub const fn open_folder(&self) -> &'static str {
        self.pick("Abrir Localização", "Open Location")
    }
    pub const fn open_logs(&self) -> &'static str {
        self.pick("Abrir Pasta de Logs", "Open Logs Folder")
    }
    pub const fn uninstall(&self) -> &'static str {
        self.pick("Desinstalar", "Uninstall")
    }
    pub const fn ignore(&self) -> &'static str {
        self.pick("Ignorar", "Ignore")
    }
    pub const fn unignore(&self) -> &'static str {
        self.pick("Restaurar", "Unignore")
    }
    pub const fn retry(&self) -> &'static str {
        self.pick("Tentar Novamente", "Retry")
    }
    pub const fn details(&self) -> &'static str {
        self.pick("Detalhes", "Details")
    }
    pub const fn clear_filters(&self) -> &'static str {
        self.pick("Limpar Filtros", "Clear Filters")
    }

    // --- Dashboard / Overview ---
    pub const fn dashboard_title(&self) -> &'static str {
        self.pick("Visão Geral do Sistema", "System Overview")
    }
    pub const fn dashboard_subtitle(&self) -> &'static str {
        self.pick(
            "Acompanhe seus aplicativos instalados e mantenha seu Windows sempre atualizado.",
            "Track installed software and keep your Windows system securely up to date.",
        )
    }
    pub const fn stat_total_apps(&self) -> &'static str {
        self.pick("Aplicativos Detectados", "Detected Applications")
    }
    pub const fn stat_available_updates(&self) -> &'static str {
        self.pick("Atualizações Disponíveis", "Available Updates")
    }
    pub const fn stat_up_to_date(&self) -> &'static str {
        self.pick("Atualizados", "Up to Date")
    }
    pub const fn stat_ignored(&self) -> &'static str {
        self.pick("Ignorados", "Ignored")
    }
    pub const fn last_check(&self) -> &'static str {
        self.pick("Última verificação", "Last check")
    }
    pub const fn next_auto_check(&self) -> &'static str {
        self.pick("Próxima verificação automática", "Next automatic check")
    }
    pub const fn never(&self) -> &'static str {
        self.pick("Nunca", "Never")
    }
    pub const fn disabled(&self) -> &'static str {
        self.pick("Desativada", "Disabled")
    }
    pub const fn pending_updates_section(&self) -> &'static str {
        self.pick("Atualizações Pendentes", "Pending Updates")
    }
    pub const fn view_all_updates(&self) -> &'static str {
        self.pick("Ver Todas na Central", "View All in Updates Center")
    }
    pub const fn all_up_to_date_title(&self) -> &'static str {
        self.pick("Tudo atualizado!", "Everything is up to date!")
    }
    pub const fn all_up_to_date_desc(&self) -> &'static str {
        self.pick(
            "Nenhuma atualização pendente encontrada. Clique em \"Verificar Atualizações\" para uma nova análise.",
            "No pending updates found. Click \"Check for Updates\" to run a fresh scan.",
        )
    }
    pub const fn winget_status(&self) -> &'static str {
        self.pick("Motor WinGet", "WinGet Engine")
    }
    pub const fn winget_ready(&self) -> &'static str {
        self.pick("Operacional", "Operational")
    }
    pub const fn winget_missing(&self) -> &'static str {
        self.pick("Indisponível", "Unavailable")
    }
    pub const fn winget_missing_banner(&self) -> &'static str {
        self.pick(
            "WinGet (Windows Package Manager) não foi detectado. Instale o \"Instalador de Aplicativo\" pela Microsoft Store para habilitar atualizações automáticas.",
            "WinGet (Windows Package Manager) was not detected. Install \"App Installer\" from the Microsoft Store to enable automated updates.",
        )
    }

    // --- Applications page ---
    pub const fn apps_title(&self) -> &'static str {
        self.pick("Aplicativos Instalados", "Installed Applications")
    }
    pub const fn apps_subtitle(&self) -> &'static str {
        self.pick(
            "Inventário unificado do Registro do Windows e WinGet, sem duplicatas.",
            "Unified inventory from Windows Registry and WinGet, deduplicated automatically.",
        )
    }
    pub const fn search_placeholder(&self) -> &'static str {
        self.pick(
            "Pesquisar por nome, fabricante ou pacote...",
            "Search by name, publisher, or package ID...",
        )
    }
    pub const fn filter_category(&self) -> &'static str {
        self.pick("Categoria", "Category")
    }
    pub const fn all_categories(&self) -> &'static str {
        self.pick("Todas as Categorias", "All Categories")
    }
    pub const fn sort_label(&self) -> &'static str {
        self.pick("Ordenar", "Sort")
    }
    pub const fn sort_name_asc(&self) -> &'static str {
        self.pick("Nome (A → Z)", "Name (A → Z)")
    }
    pub const fn sort_name_desc(&self) -> &'static str {
        self.pick("Nome (Z → A)", "Name (Z → A)")
    }
    pub const fn sort_source(&self) -> &'static str {
        self.pick("Origem", "Source")
    }
    pub const fn col_program(&self) -> &'static str {
        self.pick("Programa", "Program")
    }
    pub const fn col_installed(&self) -> &'static str {
        self.pick("Versão Instalada", "Installed Version")
    }
    pub const fn col_available(&self) -> &'static str {
        self.pick("Nova Versão", "Available Version")
    }
    pub const fn col_source(&self) -> &'static str {
        self.pick("Origem", "Source")
    }
    pub const fn col_status(&self) -> &'static str {
        self.pick("Status", "Status")
    }
    pub const fn col_actions(&self) -> &'static str {
        self.pick("Ações", "Actions")
    }
    pub const fn col_date(&self) -> &'static str {
        self.pick("Data", "Date")
    }
    pub const fn uninstall_confirm_title(&self) -> &'static str {
        self.pick("Confirmar Desinstalação", "Confirm Uninstallation")
    }
    pub const fn uninstall_confirm_body(&self) -> &'static str {
        self.pick(
            "Deseja iniciar o desinstalador oficial deste aplicativo? O processo respeitará as permissões do Windows.",
            "Do you want to launch the official uninstaller for this application? Windows security prompts will be respected.",
        )
    }
    pub const fn no_apps_found(&self) -> &'static str {
        self.pick(
            "Nenhum aplicativo corresponde aos filtros atuais.",
            "No applications match the current filters.",
        )
    }
    pub const fn show_ignored(&self) -> &'static str {
        self.pick("Mostrar Ignorados", "Show Ignored")
    }

    // --- Updates Center ---
    pub const fn updates_title(&self) -> &'static str {
        self.pick("Central de Atualizações", "Updates Center")
    }
    pub const fn updates_subtitle(&self) -> &'static str {
        self.pick(
            "Selecione aplicativos para atualizar individualmente ou em lote com verificação pós-instalação.",
            "Select applications to update individually or in batch with post-install verification.",
        )
    }
    pub const fn select_all(&self) -> &'static str {
        self.pick("Selecionar Todos", "Select All")
    }
    pub const fn deselect_all(&self) -> &'static str {
        self.pick("Limpar Seleção", "Clear Selection")
    }
    pub const fn active_operations(&self) -> &'static str {
        self.pick("Operações Ativas", "Active Operations")
    }
    pub const fn view_log(&self) -> &'static str {
        self.pick("Ver Log", "View Log")
    }
    pub const fn hide_log(&self) -> &'static str {
        self.pick("Ocultar Log", "Hide Log")
    }

    // --- Update Statuses ---
    pub const fn status_idle(&self) -> &'static str {
        self.pick("Disponível", "Available")
    }
    pub const fn status_queued(&self) -> &'static str {
        self.pick("Na fila", "Queued")
    }
    pub const fn status_downloading(&self) -> &'static str {
        self.pick("Baixando", "Downloading")
    }
    pub const fn status_installing(&self) -> &'static str {
        self.pick("Instalando", "Installing")
    }
    pub const fn status_verifying(&self) -> &'static str {
        self.pick("Verificando", "Verifying")
    }
    pub const fn status_completed(&self) -> &'static str {
        self.pick("Concluída", "Completed")
    }
    pub const fn status_already_up_to_date(&self) -> &'static str {
        self.pick("Já atualizado", "Already Up to Date")
    }
    pub const fn status_failed(&self) -> &'static str {
        self.pick("Falhou", "Failed")
    }
    pub const fn status_cancelled(&self) -> &'static str {
        self.pick("Cancelada", "Cancelled")
    }

    // --- History ---
    pub const fn history_title(&self) -> &'static str {
        self.pick("Histórico de Atualizações", "Update History")
    }
    pub const fn history_subtitle(&self) -> &'static str {
        self.pick(
            "Registro auditável de todas as atualizações e verificações realizadas.",
            "Auditable log of all performed updates and system scans.",
        )
    }
    pub const fn tab_update_history(&self) -> &'static str {
        self.pick("Atualizações", "Updates")
    }
    pub const fn tab_scan_history(&self) -> &'static str {
        self.pick("Verificações", "Scans")
    }
    pub const fn filter_all(&self) -> &'static str {
        self.pick("Todos", "All")
    }
    pub const fn filter_success(&self) -> &'static str {
        self.pick("Sucesso", "Success")
    }
    pub const fn filter_failed(&self) -> &'static str {
        self.pick("Erros", "Errors")
    }
    pub const fn empty_history(&self) -> &'static str {
        self.pick(
            "Nenhuma atualização registrada até o momento.",
            "No update operations recorded yet.",
        )
    }
    pub const fn empty_scans(&self) -> &'static str {
        self.pick(
            "Nenhuma verificação registrada até o momento.",
            "No scans recorded yet.",
        )
    }

    // --- Settings ---
    pub const fn settings_title(&self) -> &'static str {
        self.pick("Configurações", "Settings")
    }
    pub const fn settings_subtitle(&self) -> &'static str {
        self.pick(
            "Personalize aparência, verificações automáticas, notificações, atualizações em lote e armazenamento.",
            "Customize appearance, automatic checks, notifications, batch updates, and storage.",
        )
    }
    pub const fn sec_appearance(&self) -> &'static str {
        self.pick("Aparência e Idioma", "Appearance & Language")
    }
    pub const fn sec_automation(&self) -> &'static str {
        self.pick(
            "Verificação Automática e Inicialização",
            "Automatic Checks & Startup",
        )
    }
    pub const fn sec_notifications(&self) -> &'static str {
        self.pick("Notificações do Windows", "Windows Notifications")
    }
    pub const fn sec_batch(&self) -> &'static str {
        self.pick(
            "Atualizações em Lote e Segurança",
            "Batch Updates & Security",
        )
    }
    pub const fn sec_storage(&self) -> &'static str {
        self.pick("Armazenamento e Logs", "Storage & Diagnostics")
    }
    pub const fn sec_custom_sources(&self) -> &'static str {
        self.pick(
            "Fontes Personalizadas (HTTPS)",
            "Custom Metadata Sources (HTTPS)",
        )
    }
    pub const fn lbl_theme(&self) -> &'static str {
        self.pick("Tema da Interface", "Interface Theme")
    }
    pub const fn theme_dark(&self) -> &'static str {
        self.pick("Escuro", "Dark")
    }
    pub const fn theme_light(&self) -> &'static str {
        self.pick("Claro", "Light")
    }
    pub const fn theme_system(&self) -> &'static str {
        self.pick("Sistema", "System")
    }
    pub const fn lbl_language(&self) -> &'static str {
        self.pick("Idioma", "Language")
    }
    pub const fn lbl_auto_check(&self) -> &'static str {
        self.pick(
            "Verificar atualizações automaticamente em segundo plano",
            "Automatically check for updates in the background",
        )
    }
    pub const fn lbl_check_interval(&self) -> &'static str {
        self.pick("Intervalo de verificação", "Check interval")
    }
    pub const fn lbl_start_with_windows(&self) -> &'static str {
        self.pick(
            "Iniciar UpdateHub com o Windows",
            "Launch UpdateHub at Windows startup",
        )
    }
    pub const fn lbl_notifications_master(&self) -> &'static str {
        self.pick(
            "Habilitar notificações nativas do Windows",
            "Enable native Windows notifications",
        )
    }
    pub const fn lbl_notify_updates(&self) -> &'static str {
        self.pick(
            "Notificar quando novas atualizações forem encontradas",
            "Notify when new updates are available",
        )
    }
    pub const fn lbl_notify_scan(&self) -> &'static str {
        self.pick(
            "Notificar ao concluir uma verificação",
            "Notify when a scan completes",
        )
    }
    pub const fn lbl_notify_result(&self) -> &'static str {
        self.pick(
            "Notificar ao concluir ou falhar uma atualização",
            "Notify when an update succeeds or fails",
        )
    }
    pub const fn test_notification(&self) -> &'static str {
        self.pick("Testar Notificação", "Test Notification")
    }
    pub const fn lbl_batch_concurrency(&self) -> &'static str {
        self.pick("Atualizações simultâneas máximas", "Max concurrent updates")
    }
    pub const fn lbl_batch_concurrency_hint(&self) -> &'static str {
        self.pick(
            "Recomendado: 1 (evita conflitos de bloqueio do Windows Installer / MSI durante instalações).",
            "Recommended: 1 (avoids Windows Installer / MSI mutex conflicts during installs).",
        )
    }
    pub const fn lbl_silent_installers(&self) -> &'static str {
        self.pick(
            "Usar modo não-interativo do WinGet quando suportado (--disable-interactivity)",
            "Use WinGet non-interactive mode when supported (--disable-interactivity)",
        )
    }
    pub const fn lbl_log_level(&self) -> &'static str {
        self.pick("Nível de detalhe dos logs", "Logging verbosity")
    }
    pub const fn lbl_storage_dir(&self) -> &'static str {
        self.pick(
            "Diretório de armazenamento (SQLite e Logs)",
            "Storage directory (SQLite & Logs)",
        )
    }
    pub const fn settings_saved_msg(&self) -> &'static str {
        self.pick(
            "Configurações salvas com sucesso.",
            "Settings saved successfully.",
        )
    }

    // --- About ---
    pub const fn about_title(&self) -> &'static str {
        self.pick("Sobre o UpdateHub", "About UpdateHub")
    }
    pub const fn about_desc(&self) -> &'static str {
        self.pick(
            "Gerenciador universal de atualizações de software para Windows, escrito 100% em Rust nativo com renderização acelerada por GPU (egui + wgpu), persistência SQLite e integração direta com Windows APIs e WinGet.",
            "Universal software update manager for Windows, built 100% in native Rust with GPU-accelerated rendering (egui + wgpu), SQLite persistence, and direct Windows API & WinGet integration.",
        )
    }
    pub const fn about_architecture(&self) -> &'static str {
        self.pick("Arquitetura e Stack", "Architecture & Stack")
    }
    pub const fn about_security(&self) -> &'static str {
        self.pick("Princípios de Segurança", "Security Principles")
    }
    pub const fn about_security_body(&self) -> &'static str {
        self.pick(
            "• Validação estrita de identificadores de pacotes antes de invocar o WinGet.\n• Nenhuma execução de comandos arbitrários ou binários de fontes desconhecidas.\n• Assinaturas digitais e prompts UAC do Windows são sempre preservados.\n• Validação pós-atualização da versão realmente instalada.",
            "• Strict package identifier validation before invoking WinGet.\n• Zero execution of arbitrary external commands or untrusted executables.\n• Windows digital signatures and UAC security prompts are always preserved.\n• Post-update verification of the actually installed version.",
        )
    }

    // --- Self-Updater (UpdateHub Own Updater) ---
    pub const fn self_update_title(&self) -> &'static str {
        self.pick("Atualização do UpdateHub", "UpdateHub Self-Update")
    }
    pub const fn self_update_subtitle(&self) -> &'static str {
        self.pick(
            "Verifique e instale novas versões oficiais do próprio UpdateHub via GitHub Releases.",
            "Check for and install official UpdateHub releases directly from GitHub Releases.",
        )
    }
    pub const fn self_update_current_version(&self) -> &'static str {
        self.pick("Versão atual", "Current version")
    }
    pub const fn self_update_new_version(&self) -> &'static str {
        self.pick("Nova versão", "New version")
    }
    pub const fn self_update_log_heading(&self) -> &'static str {
        "UPDATE LOG"
    }
    pub const fn self_update_check_now(&self) -> &'static str {
        self.pick("Verificar atualização", "Check for update")
    }
    pub const fn self_update_checking(&self) -> &'static str {
        self.pick(
            "Consultando GitHub Releases...",
            "Checking GitHub Releases...",
        )
    }
    pub const fn self_update_up_to_date(&self) -> &'static str {
        self.pick(
            "O UpdateHub já está na versão mais recente disponível para este canal.",
            "UpdateHub is already on the latest version available for this channel.",
        )
    }
    pub const fn self_update_download_install(&self) -> &'static str {
        self.pick("Baixar e Instalar", "Download & Install")
    }
    pub const fn self_update_verifying(&self) -> &'static str {
        self.pick(
            "Validando integridade SHA-256 do pacote...",
            "Validating SHA-256 package integrity...",
        )
    }
    pub const fn self_update_ready_title(&self) -> &'static str {
        self.pick(
            "Atualização verificada e pronta para aplicar.",
            "Update verified and ready to apply.",
        )
    }
    pub const fn self_update_apply_restart(&self) -> &'static str {
        self.pick("Aplicar e Reiniciar", "Apply & Restart")
    }
    pub const fn self_update_open_release(&self) -> &'static str {
        self.pick("Abrir no GitHub", "Open on GitHub")
    }
    pub const fn sec_self_updater(&self) -> &'static str {
        self.pick("Atualizador do UpdateHub", "UpdateHub Self-Updater")
    }
    pub const fn lbl_experimental_channel(&self) -> &'static str {
        self.pick(
            "Canal Experimental (Pré-lançamentos)",
            "Experimental Channel (Pre-releases)",
        )
    }
    pub const fn lbl_experimental_channel_hint(&self) -> &'static str {
        self.pick(
            "Ao ativar, consulta imediatamente pré-lançamentos (pre-releases) no GitHub Releases para testar novidades antes da versão estável.",
            "When enabled, immediately checks GitHub pre-releases so you can test upcoming updates ahead of stable.",
        )
    }
    pub const fn lbl_self_update_repo(&self) -> &'static str {
        self.pick(
            "Repositório GitHub (owner/repo)",
            "GitHub Repository (owner/repo)",
        )
    }
    pub const fn self_update_banner_available(&self) -> &'static str {
        self.pick(
            "Nova versão do UpdateHub disponível",
            "New UpdateHub version available",
        )
    }
    pub const fn self_update_view_details(&self) -> &'static str {
        self.pick("Ver atualização", "View update")
    }
    pub const fn self_update_simulate(&self) -> &'static str {
        self.pick("Simular 1.1.1", "Simulate 1.1.1")
    }
    pub const fn self_update_modal_title(&self) -> &'static str {
        self.pick("Nova atualização do UpdateHub", "New UpdateHub Update")
    }
    pub const fn self_update_channel_label(&self) -> &'static str {
        self.pick("Canal", "Channel")
    }
    pub const fn self_update_later(&self) -> &'static str {
        self.pick("Mais tarde", "Later")
    }

    /// Formats a UTC timestamp in the user's local timezone using locale-appropriate conventions.
    pub fn format_local_datetime(&self, dt: chrono::DateTime<chrono::Utc>) -> String {
        let local = dt.with_timezone(&chrono::Local);
        match self.lang {
            Language::PtBr => local.format("%d/%m/%Y %H:%M").to_string(),
            Language::EnUs => local.format("%b %d, %Y %I:%M %p").to_string(),
        }
    }

    /// Returns a localized display string for version fields (translating `"Unknown"` cleanly).
    pub fn display_version<'a>(&self, raw: &'a str) -> &'a str {
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("unknown")
            || trimmed.eq_ignore_ascii_case("desconhecida")
        {
            self.pick("Desconhecida", "Unknown")
        } else {
            trimmed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_defaults_display_names_and_codes() {
        assert_eq!(Language::default(), Language::PtBr);
        assert_eq!(Language::PtBr.code(), "pt-BR");
        assert_eq!(Language::EnUs.code(), "en-US");
        assert_eq!(Language::from_code("en-US"), Language::EnUs);
        assert_eq!(Language::from_code("pt-BR"), Language::PtBr);
        assert_eq!(Language::from_code("unknown"), Language::PtBr);
        assert_eq!(Language::PtBr.display_name(), "🇧🇷 Português (Brasil)");
        assert_eq!(Language::EnUs.display_name(), "🇺🇸 English (United States)");
    }

    #[test]
    fn english_catalog_has_no_portuguese_accent_leaks() {
        let en = I18n::new(Language::EnUs);
        let samples = [
            en.app_tagline(),
            en.nav_overview(),
            en.nav_applications(),
            en.nav_updates(),
            en.nav_history(),
            en.nav_settings(),
            en.nav_about(),
            en.check_for_updates(),
            en.dashboard_title(),
            en.dashboard_subtitle(),
            en.apps_title(),
            en.apps_subtitle(),
            en.updates_title(),
            en.updates_subtitle(),
            en.history_title(),
            en.history_subtitle(),
            en.settings_title(),
            en.settings_subtitle(),
            en.about_title(),
            en.about_desc(),
            en.about_security_body(),
            en.self_update_title(),
            en.self_update_subtitle(),
            en.self_update_modal_title(),
            en.self_update_channel_label(),
            en.self_update_later(),
            en.self_update_simulate(),
            en.lbl_experimental_channel(),
            en.lbl_experimental_channel_hint(),
            en.display_version("Unknown"),
            en.display_version("Desconhecida"),
        ];

        for text in samples {
            assert!(!text.is_empty());
            assert!(
                !text.chars().any(|c| matches!(
                    c,
                    'á' | 'à' | 'â' | 'ã' | 'é' | 'ê' | 'í' | 'ó' | 'ô' | 'õ' | 'ú' | 'ç'
                )),
                "Unexpected Portuguese character in English translation: '{text}'"
            );
        }
    }
}
