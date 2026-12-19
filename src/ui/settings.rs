//! Persistent Settings view covering Theme, Language, Auto-check, Windows Startup,
//! Notifications, Batch Concurrency, Logs, Storage Directory, and Custom HTTPS Sources.

use crate::core::models::{AppSettings, CustomSourceConfig, ThemeMode};
use crate::self_update::{SelfUpdateChannel, validate_github_repo_localized};
use crate::ui::components::cards::{alert_banner, card_frame, page_header};
use crate::ui::components::controls::{
    danger_button, primary_button, secondary_button, toggle_switch,
};
use crate::ui::icons::Icon;
use crate::ui::theme::Palette;
use crate::utils::i18n::{I18n, Language};
use crate::utils::security::validate_https_url;
use egui::{ComboBox, CornerRadius, RichText, ScrollArea, Stroke, TextEdit, Ui};
use std::path::PathBuf;

/// Local editable form state for the Settings screen.
#[derive(Default)]
pub struct SettingsViewState {
    pub new_source_name: String,
    pub new_source_url: String,
    pub source_error: Option<String>,
    pub repo_error: Option<String>,
    pub feedback_banner: Option<(bool, String)>,
}

/// Actions emitted when the user saves or triggers Settings operations.
#[derive(Default)]
pub struct SettingsActions {
    pub save_settings: Option<AppSettings>,
    pub test_notification: bool,
    pub open_logs_folder: bool,
    pub change_storage_dir: Option<PathBuf>,
    pub check_self_update: bool,
}

pub fn show_settings(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    draft: &mut AppSettings,
    saved: &AppSettings,
    state: &mut SettingsViewState,
    self_update_busy: bool,
) -> SettingsActions {
    let mut actions = SettingsActions::default();
    let is_dirty = draft != saved;

    page_header(
        ui,
        palette,
        i18n.settings_title(),
        i18n.settings_subtitle(),
        |ui| {
            // RTL order: Save farthest right, Reset Defaults to its left.
            if primary_button(ui, palette, i18n.save(), is_dirty).clicked() {
                match validate_github_repo_localized(&draft.self_update_repo, i18n) {
                    Ok(valid_repo) => {
                        draft.self_update_repo = valid_repo;
                        state.repo_error = None;
                        actions.save_settings = Some(draft.clone());
                    }
                    Err(err) => {
                        state.repo_error = Some(err);
                    }
                }
            }
            if secondary_button(ui, palette, i18n.reset_defaults(), true).clicked() {
                let current_storage = draft.storage_dir.clone();
                *draft = AppSettings::default();
                draft.storage_dir = current_storage;
                state.repo_error = None;
                state.source_error = None;
                state.new_source_name.clear();
                state.new_source_url.clear();
                actions.save_settings = Some(draft.clone());
            }
        },
    );

    ScrollArea::vertical()
        .id_salt("settings_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if let Some((ok, msg)) = &state.feedback_banner {
                let (icon, accent, bg) = if *ok {
                    (Icon::CheckCircle, palette.success, palette.success_subtle)
                } else {
                    (Icon::AlertTriangle, palette.error, palette.error_subtle)
                };
                alert_banner(ui, icon, accent, bg, palette.text_primary, msg);
                ui.add_space(12.0);
            }

            // 1. Appearance & Language
            settings_section(ui, palette, i18n.sec_appearance(), |ui| {
                setting_row(ui, palette, i18n.lbl_theme(), None, |ui| {
                    ui.horizontal(|ui| {
                        // RTL order -> visually left-to-right: Escuro | Claro | Sistema.
                        for (mode, label) in [
                            (ThemeMode::System, i18n.theme_system()),
                            (ThemeMode::Light, i18n.theme_light()),
                            (ThemeMode::Dark, i18n.theme_dark()),
                        ] {
                            let active = draft.theme == mode;
                            if segment_button(ui, palette, label, active) {
                                draft.theme = mode;
                                actions.save_settings = Some(draft.clone());
                            }
                        }
                    });
                });

                ui.add_space(8.0);
                setting_row(ui, palette, i18n.lbl_language(), None, |ui| {
                    let prev = draft.language;
                    ComboBox::from_id_salt("settings_lang_combo")
                        .selected_text(draft.language.display_name())
                        .width(280.0)
                        .show_ui(ui, |ui| {
                            for lang in Language::ALL {
                                ui.selectable_value(&mut draft.language, lang, lang.display_name());
                            }
                        });
                    if draft.language != prev {
                        actions.save_settings = Some(draft.clone());
                    }
                });
            });

            ui.add_space(14.0);

            // 2. Automatic Checks & Windows Startup
            settings_section(ui, palette, i18n.sec_automation(), |ui| {
                setting_row(ui, palette, i18n.lbl_auto_check(), None, |ui| {
                    if toggle_switch(ui, palette, &mut draft.auto_check_enabled).changed() {
                        actions.save_settings = Some(draft.clone());
                    }
                });

                ui.add_space(8.0);
                let interval_options: &[(u32, &str)] = &[
                    (
                        30,
                        i18n.tr("A cada 30 minutos", "Every 30 minutes", "每 30 分钟"),
                    ),
                    (60, i18n.tr("A cada 1 hora", "Every 1 hour", "每 1 小时")),
                    (180, i18n.tr("A cada 3 horas", "Every 3 hours", "每 3 小时")),
                    (360, i18n.tr("A cada 6 horas", "Every 6 hours", "每 6 小时")),
                    (
                        720,
                        i18n.tr("A cada 12 horas", "Every 12 hours", "每 12 小时"),
                    ),
                    (
                        1440,
                        i18n.tr("Diariamente (24 horas)", "Daily (24 hours)", "每天（24 小时）"),
                    ),
                ];
                let current_interval_label = interval_options
                    .iter()
                    .find(|(m, _)| *m == draft.check_interval_minutes)
                    .map(|(_, l)| *l)
                    .unwrap_or(interval_options[2].1);

                setting_row(ui, palette, i18n.lbl_check_interval(), None, |ui| {
                    ui.add_enabled_ui(draft.auto_check_enabled, |ui| {
                        let prev = draft.check_interval_minutes;
                        ComboBox::from_id_salt("settings_interval_combo")
                            .selected_text(current_interval_label)
                            .width(190.0)
                            .show_ui(ui, |ui| {
                                for (mins, label) in interval_options {
                                    ui.selectable_value(
                                        &mut draft.check_interval_minutes,
                                        *mins,
                                        *label,
                                    );
                                }
                            });
                        if draft.check_interval_minutes != prev {
                            actions.save_settings = Some(draft.clone());
                        }
                    });
                });

                ui.add_space(8.0);
                setting_row(ui, palette, i18n.lbl_start_with_windows(), None, |ui| {
                    if toggle_switch(ui, palette, &mut draft.start_with_windows).changed() {
                        actions.save_settings = Some(draft.clone());
                    }
                });
            });

            ui.add_space(14.0);

            // 3. Native Windows Notifications
            settings_section(ui, palette, i18n.sec_notifications(), |ui| {
                setting_row(ui, palette, i18n.lbl_notifications_master(), None, |ui| {
                    if toggle_switch(ui, palette, &mut draft.notifications_enabled).changed() {
                        actions.save_settings = Some(draft.clone());
                    }
                });

                ui.add_space(6.0);
                ui.add_enabled_ui(draft.notifications_enabled, |ui| {
                    setting_row(ui, palette, i18n.lbl_notify_updates(), None, |ui| {
                        if toggle_switch(ui, palette, &mut draft.notify_on_updates_found).changed()
                        {
                            actions.save_settings = Some(draft.clone());
                        }
                    });
                    ui.add_space(6.0);
                    setting_row(ui, palette, i18n.lbl_notify_scan(), None, |ui| {
                        if toggle_switch(ui, palette, &mut draft.notify_on_scan_complete).changed()
                        {
                            actions.save_settings = Some(draft.clone());
                        }
                    });
                    ui.add_space(6.0);
                    setting_row(ui, palette, i18n.lbl_notify_result(), None, |ui| {
                        if toggle_switch(ui, palette, &mut draft.notify_on_update_result).changed()
                        {
                            actions.save_settings = Some(draft.clone());
                        }
                    });
                });

                ui.add_space(8.0);
                if secondary_button(ui, palette, i18n.test_notification(), true).clicked() {
                    actions.test_notification = true;
                }
            });

            ui.add_space(14.0);

            // 4. UpdateHub Self-Updater (Canal Experimental + GitHub Releases Repository)
            settings_section(ui, palette, i18n.sec_self_updater(), |ui| {
                let mut is_experimental = draft.self_update_channel.is_experimental();
                setting_row(
                    ui,
                    palette,
                    i18n.lbl_experimental_channel(),
                    Some(i18n.lbl_experimental_channel_hint()),
                    |ui| {
                        if toggle_switch(ui, palette, &mut is_experimental).changed() {
                            draft.self_update_channel = if is_experimental {
                                SelfUpdateChannel::Experimental
                            } else {
                                SelfUpdateChannel::Stable
                            };
                            actions.save_settings = Some(draft.clone());
                            actions.check_self_update = true;
                        }
                    },
                );

                ui.add_space(10.0);
                setting_row(ui, palette, i18n.lbl_self_update_repo(), None, |ui| {
                    ui.horizontal(|ui| {
                        // RTL order -> input on left, button on right.
                        let check_label = if self_update_busy {
                            i18n.checking()
                        } else {
                            i18n.self_update_check_now()
                        };
                        if secondary_button(ui, palette, check_label, !self_update_busy).clicked() {
                            match validate_github_repo_localized(&draft.self_update_repo, i18n) {
                                Ok(valid) => {
                                    draft.self_update_repo = valid;
                                    state.repo_error = None;
                                    actions.save_settings = Some(draft.clone());
                                    actions.check_self_update = true;
                                }
                                Err(err) => {
                                    state.repo_error = Some(err);
                                }
                            }
                        }
                        ui.add(
                            TextEdit::singleline(&mut draft.self_update_repo)
                                .hint_text(i18n.tr(
                                    "proprietario/repositorio",
                                    "owner/repository",
                                    "所有者/仓库名",
                                ))
                                .desired_width(220.0),
                        );
                    });
                });

                if let Some(err) = &state.repo_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(12.0).color(palette.error));
                }
            });

            ui.add_space(14.0);

            // 5. Batch Updates & Security
            settings_section(ui, palette, i18n.sec_batch(), |ui| {
                setting_row(
                    ui,
                    palette,
                    i18n.lbl_batch_concurrency(),
                    Some(i18n.lbl_batch_concurrency_hint()),
                    |ui| {
                        ui.horizontal(|ui| {
                            // RTL order -> visually left-to-right: 1 | 2 | 3 | 4.
                            for n in (1..=4).rev() {
                                if segment_button(
                                    ui,
                                    palette,
                                    &n.to_string(),
                                    draft.batch_max_concurrency == n,
                                ) {
                                    draft.batch_max_concurrency = n;
                                    actions.save_settings = Some(draft.clone());
                                }
                            }
                        });
                    },
                );

                ui.add_space(8.0);
                setting_row(ui, palette, i18n.lbl_silent_installers(), None, |ui| {
                    if toggle_switch(ui, palette, &mut draft.non_interactive_winget).changed() {
                        actions.save_settings = Some(draft.clone());
                    }
                });
            });

            ui.add_space(14.0);

            // 5. Storage Directory & Logging
            settings_section(ui, palette, i18n.sec_storage(), |ui| {
                setting_row(ui, palette, i18n.lbl_log_level(), None, |ui| {
                    let prev = draft.log_level.clone();
                    ComboBox::from_id_salt("settings_log_level")
                        .selected_text(draft.log_level.to_ascii_uppercase())
                        .width(130.0)
                        .show_ui(ui, |ui| {
                            for lvl in ["error", "warn", "info", "debug"] {
                                ui.selectable_value(
                                    &mut draft.log_level,
                                    lvl.to_string(),
                                    lvl.to_ascii_uppercase(),
                                );
                            }
                        });
                    if draft.log_level != prev {
                        actions.save_settings = Some(draft.clone());
                    }
                });

                ui.add_space(10.0);
                ui.label(
                    RichText::new(i18n.lbl_storage_dir())
                        .size(13.5)
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let path_str = draft.storage_dir.to_string_lossy().to_string();
                    ui.add(
                        egui::Label::new(
                            RichText::new(path_str)
                                .monospace()
                                .size(12.0)
                                .color(palette.text_secondary),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if secondary_button(ui, palette, i18n.browse(), true).clicked()
                        && let Some(folder) = rfd::FileDialog::new()
                            .set_directory(&draft.storage_dir)
                            .pick_folder()
                    {
                        actions.change_storage_dir = Some(folder);
                    }
                    if secondary_button(ui, palette, i18n.open_logs(), true).clicked() {
                        actions.open_logs_folder = true;
                    }
                });
            });

            ui.add_space(14.0);

            // 6. Custom HTTPS Metadata Feeds
            settings_section(ui, palette, i18n.sec_custom_sources(), |ui| {
                ui.label(
                    RichText::new(i18n.tr(
                        "Adicione feeds HTTPS JSON opcionais para consultar novas versões de fontes futuras (somente metadados — nenhum executável externo é baixado).",
                        "Add optional HTTPS JSON feeds to detect versions from future sources (metadata only — no external executables are ever downloaded).",
                        "添加可选的 HTTPS JSON 元数据源以检测更多软件的新版本（仅读取版本元数据 — 绝不会下载外部可执行文件）。",
                    ))
                    .size(12.0)
                    .color(palette.text_secondary),
                );
                ui.add_space(8.0);

                let mut remove_idx = None;
                let mut changed_source = false;
                for (idx, src) in draft.custom_sources.iter_mut().enumerate() {
                    egui::Sides::new().shrink_left().spacing(12.0).show(
                        ui,
                        |ui| {
                            ui.horizontal(|ui| {
                                if toggle_switch(ui, palette, &mut src.enabled).changed() {
                                    changed_source = true;
                                }
                                ui.label(
                                    RichText::new(&src.name)
                                        .strong()
                                        .color(palette.text_primary),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&src.manifest_url)
                                            .monospace()
                                            .size(11.5)
                                            .color(palette.text_muted),
                                    )
                                    .truncate(),
                                );
                            });
                        },
                        |ui| {
                            if danger_button(
                                ui,
                                palette,
                                i18n.tr("Remover", "Remove", "移除"),
                                true,
                            )
                            .clicked()
                            {
                                remove_idx = Some(idx);
                            }
                        },
                    );
                    ui.add_space(4.0);
                }
                if let Some(idx) = remove_idx {
                    draft.custom_sources.remove(idx);
                    changed_source = true;
                }
                if changed_source {
                    actions.save_settings = Some(draft.clone());
                }

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut state.new_source_name)
                            .hint_text(i18n.tr("Nome da fonte", "Source name", "来源名称"))
                            .desired_width(150.0),
                    );
                    ui.add(
                        TextEdit::singleline(&mut state.new_source_url)
                            .hint_text("https://example.com/updates.json")
                            .desired_width(280.0),
                    );
                    if secondary_button(ui, palette, i18n.tr("Adicionar", "Add", "添加"), true)
                        .clicked()
                    {
                        let name = state.new_source_name.trim().to_string();
                        match validate_https_url(&state.new_source_url) {
                            Ok(url) if !name.is_empty() => {
                                if draft
                                    .custom_sources
                                    .iter()
                                    .any(|s| s.manifest_url.eq_ignore_ascii_case(&url))
                                {
                                    state.source_error = Some(
                                        i18n.tr(
                                            "Esta URL de fonte personalizada já foi adicionada.",
                                            "This custom source URL has already been added.",
                                            "该自定义来源链接已存在。",
                                        )
                                        .to_string(),
                                    );
                                } else {
                                    draft.custom_sources.push(CustomSourceConfig {
                                        name,
                                        manifest_url: url,
                                        enabled: true,
                                    });
                                    state.new_source_name.clear();
                                    state.new_source_url.clear();
                                    state.source_error = None;
                                    actions.save_settings = Some(draft.clone());
                                }
                            }
                            Ok(_) => {
                                state.source_error = Some(
                                    i18n.tr(
                                        "Informe um nome para a fonte.",
                                        "Please enter a name for the source.",
                                        "请输入该来源的名称。",
                                    )
                                    .to_string(),
                                );
                            }
                            Err(err) => {
                                state.source_error = Some(err.user_message(i18n));
                            }
                        }
                    }
                });

                if let Some(err) = &state.source_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(12.0).color(palette.error));
                }
            });

            ui.add_space(20.0);
        });

    actions
}

fn settings_section(ui: &mut Ui, palette: Palette, title: &str, content: impl FnOnce(&mut Ui)) {
    card_frame(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(title)
                .size(15.5)
                .strong()
                .color(palette.text_primary),
        );
        ui.add_space(10.0);
        content(ui);
    });
}

fn setting_row(
    ui: &mut Ui,
    palette: Palette,
    label: &str,
    hint: Option<&str>,
    control: impl FnOnce(&mut Ui),
) {
    egui::Sides::new().shrink_left().spacing(16.0).show(
        ui,
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(
                    egui::Label::new(RichText::new(label).size(13.5).color(palette.text_primary))
                        .wrap(),
                );
                if let Some(h) = hint {
                    ui.add(
                        egui::Label::new(RichText::new(h).size(11.5).color(palette.text_muted))
                            .wrap(),
                    );
                }
            });
        },
        control,
    );
}

fn segment_button(ui: &mut Ui, palette: Palette, label: &str, active: bool) -> bool {
    let fill = if active {
        palette.accent
    } else {
        palette.bg_elevated
    };
    let fg = if active {
        palette.accent_text
    } else {
        palette.text_secondary
    };
    let stroke = if active {
        Stroke::NONE
    } else {
        Stroke::new(1.0, palette.border)
    };
    ui.add(
        egui::Button::new(RichText::new(label).size(12.5).strong().color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(7))
            .min_size(egui::vec2(0.0, 28.0)),
    )
    .clicked()
}
