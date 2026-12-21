//! Updates Center: batch selection, individual and multi-app async updating,
//! live per-app progress, safe cancellation, readable errors, and expandable logs.

use crate::core::models::{AppSource, AvailableUpdate, UpdateProgress, UpdateStatus, WinGetStatus};
use crate::ui::components::badges::{pill_badge, update_status_badge, version_transition};
use crate::ui::components::cards::{
    alert_banner, card_frame, empty_state_card, interactive_list_card, page_header,
};
use crate::ui::components::controls::{
    danger_button, fluent_progress_bar, fluent_spinner, icon_action_button, primary_button,
    secondary_button,
};
use crate::ui::icons::Icon;
use crate::ui::theme::Palette;
use crate::utils::i18n::I18n;
use egui::{CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use std::collections::{HashMap, HashSet};

/// UI selection & expanded-log state for the Updates page.
#[derive(Default)]
pub struct UpdatesViewState {
    pub selected_ids: HashSet<String>,
    pub expanded_logs: HashSet<String>,
    pub show_ignored: bool,
    /// Caches joined log text per `app_id` + line count to avoid per-frame `Vec::join` allocations.
    joined_logs: HashMap<String, (usize, String)>,
}

/// Actions triggered by user interactions on the Updates page.
#[derive(Default)]
pub struct UpdatesActions {
    pub trigger_scan: bool,
    pub update_batch: Vec<AvailableUpdate>,
    pub cancel_update: Option<String>,
    pub cancel_all: bool,
    pub toggle_ignore: Option<(String, Option<String>, bool)>,
}

#[allow(clippy::too_many_arguments)]
pub fn show_updates(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    state: &mut UpdatesViewState,
    updates: &[AvailableUpdate],
    progress_map: &HashMap<String, UpdateProgress>,
    winget_status: &WinGetStatus,
    is_scanning: bool,
) -> UpdatesActions {
    let mut actions = UpdatesActions::default();

    page_header(
        ui,
        palette,
        i18n.updates_title(),
        i18n.updates_subtitle(),
        |ui| {
            let label = if is_scanning {
                i18n.checking()
            } else {
                i18n.check_for_updates()
            };
            if primary_button(ui, palette, label, !is_scanning).clicked() {
                actions.trigger_scan = true;
            }
            if is_scanning {
                fluent_spinner(ui, 18.0, palette.accent);
            }
        },
    );

    if !winget_status.available {
        alert_banner(
            ui,
            Icon::AlertTriangle,
            palette.warning,
            palette.warning_subtle,
            palette.text_primary,
            i18n.winget_missing_banner(),
        );
        ui.add_space(12.0);
    }

    let visible_updates: Vec<&AvailableUpdate> = updates
        .iter()
        .filter(|u| state.show_ignored || !u.is_ignored)
        .collect();

    // Prune stale selections only when at least one item is selected
    if !state.selected_ids.is_empty() {
        let valid_ids: HashSet<&str> = visible_updates.iter().map(|u| u.app_id.as_str()).collect();
        state
            .selected_ids
            .retain(|id| valid_ids.contains(id.as_str()));
    }

    let active_count = progress_map
        .values()
        .filter(|p| p.status.is_active())
        .count();
    let cancellable_count = progress_map
        .values()
        .filter(|p| p.status.is_cancellable())
        .count();

    // Batch Control Toolbar
    card_frame(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let selectable_winget: Vec<&AvailableUpdate> = visible_updates
            .iter()
            .copied()
            .filter(|u| {
                !u.is_ignored
                    && u.source == AppSource::WinGet
                    && !progress_map
                        .get(&u.app_id)
                        .is_some_and(|p| p.status.is_active())
            })
            .collect();

        let has_selectable = !selectable_winget.is_empty();
        let selected_count = state.selected_ids.len();
        let mut do_select_all = false;
        let mut do_deselect_all = false;
        let mut do_update_all = false;
        let mut do_update_selected = false;

        egui::Sides::new().shrink_left().spacing(12.0).show(
            ui,
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    if secondary_button(ui, palette, i18n.select_all(), has_selectable).clicked() {
                        do_select_all = true;
                    }

                    if secondary_button(ui, palette, i18n.deselect_all(), selected_count > 0)
                        .clicked()
                    {
                        do_deselect_all = true;
                    }

                    ui.checkbox(&mut state.show_ignored, i18n.show_ignored());
                });
            },
            |ui| {
                ui.horizontal(|ui| {
                    // RTL order: primary CTA farthest right.
                    let batch_label = if selected_count > 0 {
                        format!("{} ({selected_count})", i18n.update_selected())
                    } else {
                        i18n.update_selected().to_string()
                    };

                    if primary_button(
                        ui,
                        palette,
                        &batch_label,
                        winget_status.available && selected_count > 0,
                    )
                    .clicked()
                    {
                        do_update_selected = true;
                    }

                    if secondary_button(
                        ui,
                        palette,
                        i18n.update_all(),
                        winget_status.available && has_selectable,
                    )
                    .clicked()
                    {
                        do_update_all = true;
                    }

                    if cancellable_count > 0
                        && danger_button(ui, palette, i18n.cancel(), true).clicked()
                    {
                        actions.cancel_all = true;
                    }

                    if active_count > 0 {
                        pill_badge(
                            ui,
                            &format!("{}: {active_count}", i18n.active_operations()),
                            palette.accent,
                            palette.accent_subtle,
                        );
                    }
                });
            },
        );

        if do_select_all {
            for u in &selectable_winget {
                state.selected_ids.insert(u.app_id.clone());
            }
        }
        if do_deselect_all {
            state.selected_ids.clear();
        }
        if do_update_all {
            actions.update_batch = selectable_winget.into_iter().cloned().collect();
            state.selected_ids.clear();
        } else if do_update_selected {
            actions.update_batch = visible_updates
                .iter()
                .copied()
                .filter(|u| {
                    state.selected_ids.contains(&u.app_id)
                        && u.source == AppSource::WinGet
                        && !u.is_ignored
                        && !progress_map
                            .get(&u.app_id)
                            .is_some_and(|p| p.status.is_active())
                })
                .cloned()
                .collect();
            state.selected_ids.clear();
        }
    });

    ui.add_space(14.0);

    let recent_completed: Vec<&UpdateProgress> = if progress_map.is_empty() {
        Vec::new()
    } else {
        let pending_id_set: HashSet<&str> =
            visible_updates.iter().map(|u| u.app_id.as_str()).collect();
        progress_map
            .values()
            .filter(|p| !pending_id_set.contains(p.app_id.as_str()))
            .collect()
    };

    if visible_updates.is_empty() && recent_completed.is_empty() {
        empty_state_card(
            ui,
            palette,
            Icon::CheckCircle,
            palette.success,
            palette.success_subtle,
            i18n.all_up_to_date_title(),
            i18n.all_up_to_date_desc(),
        );
        return actions;
    }

    ScrollArea::vertical()
        .id_salt("updates_center_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // 1. Available / In-progress updates
            for upd in visible_updates {
                let progress = progress_map.get(&upd.app_id);
                let status = progress.map(|p| p.status).unwrap_or(UpdateStatus::Idle);
                let is_active = status.is_active();
                let is_winget = upd.source == AppSource::WinGet;

                interactive_list_card(ui, palette, ("upd_row", &upd.app_id), |ui| {
                    let mut remove_from_selected = false;
                    let mut toggle_select: Option<bool> = None;
                    egui::Sides::new().shrink_left().spacing(12.0).show(
                        ui,
                        |ui| {
                            ui.horizontal(|ui| {
                                let mut checked = state.selected_ids.contains(&upd.app_id);
                                ui.add_enabled_ui(!is_active && is_winget && !upd.is_ignored, |ui| {
                                    if ui.checkbox(&mut checked, "").changed() {
                                        toggle_select = Some(checked);
                                    }
                                });

                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&upd.app_name)
                                                    .size(14.5)
                                                    .strong()
                                                    .color(palette.text_primary),
                                            )
                                            .truncate(),
                                        );
                                        update_status_badge(ui, palette, status, i18n);
                                        if upd.is_ignored {
                                            pill_badge(
                                                ui,
                                                i18n.stat_ignored(),
                                                palette.text_secondary,
                                                palette.bg_elevated,
                                            );
                                        }
                                    });

                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&upd.package_id)
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(palette.text_muted),
                                            )
                                            .truncate(),
                                        );
                                        ui.label(RichText::new("•").color(palette.text_muted));
                                        ui.label(
                                            RichText::new(upd.source.display_label(i18n))
                                                .size(11.5)
                                                .color(palette.text_secondary),
                                        );
                                    });
                                });
                            });
                        },
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;

                                // RTL order: primary Update/Cancel action farthest right,
                                // then Ignore/Log icons, then `old → new` version transition.
                                if is_active {
                                    let can_cancel = status.is_cancellable();
                                    let cancel_btn =
                                        danger_button(ui, palette, i18n.cancel(), can_cancel);
                                    if cancel_btn.clicked() {
                                        actions.cancel_update = Some(upd.app_id.clone());
                                    } else if !can_cancel {
                                        cancel_btn.on_disabled_hover_text(i18n.tr(
                                            "Não é seguro cancelar enquanto o instalador grava alterações no sistema.",
                                            "Cancellation is disabled while the installer is committing changes to Windows.",
                                            "安装程序正在向 Windows 写入更改，此时无法安全取消。",
                                        ));
                                    }
                                    fluent_spinner(ui, 16.0, palette.accent);
                                } else {
                                    let btn_label = if status == UpdateStatus::Failed {
                                        i18n.retry()
                                    } else {
                                        i18n.update()
                                    };
                                    if primary_button(
                                        ui,
                                        palette,
                                        btn_label,
                                        winget_status.available && is_winget,
                                    )
                                    .clicked()
                                    {
                                        remove_from_selected = true;
                                        actions.update_batch.push(upd.clone());
                                    }

                                    let ignore_icon = if upd.is_ignored {
                                        Icon::Eye
                                    } else {
                                        Icon::EyeOff
                                    };
                                    let ignore_tip = if upd.is_ignored {
                                        i18n.unignore()
                                    } else {
                                        i18n.ignore()
                                    };
                                    if icon_action_button(
                                        ui,
                                        palette,
                                        ignore_icon,
                                        palette.text_secondary,
                                        ignore_tip,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        actions.toggle_ignore = Some((
                                            upd.app_id.clone(),
                                            Some(upd.package_id.clone()),
                                            !upd.is_ignored,
                                        ));
                                    }
                                }

                                if let Some(p) = progress
                                    && !p.log_lines.is_empty()
                                {
                                    let is_open = state.expanded_logs.contains(&upd.app_id);
                                    if icon_action_button(
                                        ui,
                                        palette,
                                        Icon::Terminal,
                                        if is_open {
                                            palette.accent
                                        } else {
                                            palette.text_secondary
                                        },
                                        if is_open {
                                            i18n.hide_log()
                                        } else {
                                            i18n.view_log()
                                        },
                                        true,
                                    )
                                    .clicked()
                                    {
                                        if is_open {
                                            state.expanded_logs.remove(&upd.app_id);
                                        } else {
                                            state.expanded_logs.insert(upd.app_id.clone());
                                        }
                                    }
                                }

                                ui.add_space(4.0);
                                version_transition(
                                    ui,
                                    palette,
                                    &upd.installed_version,
                                    &upd.available_version,
                                );
                            });
                        },
                    );

                    if let Some(checked) = toggle_select {
                        if checked {
                            state.selected_ids.insert(upd.app_id.clone());
                        } else {
                            state.selected_ids.remove(&upd.app_id);
                        }
                    }
                    if remove_from_selected {
                        state.selected_ids.remove(&upd.app_id);
                    }

                    if let Some(p) = progress {
                        render_progress_details(
                            ui,
                            palette,
                            p,
                            state.expanded_logs.contains(&upd.app_id),
                            &mut state.joined_logs,
                        );
                    }
                });
                ui.add_space(8.0);
            }

            // 2. Recently completed operations in this session
            if !recent_completed.is_empty() {
                ui.add_space(10.0);
                for p in recent_completed {
                    interactive_list_card(ui, palette, ("upd_done", &p.app_id), |ui| {
                        egui::Sides::new().shrink_left().spacing(12.0).show(
                            ui,
                            |ui| {
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&p.app_name)
                                                .size(14.0)
                                                .strong()
                                                .color(palette.text_primary),
                                        )
                                        .truncate(),
                                    );
                                    update_status_badge(ui, palette, p.status, i18n);
                                });
                            },
                            |ui| {
                                ui.horizontal(|ui| {
                                    if !p.log_lines.is_empty() {
                                        let is_open = state.expanded_logs.contains(&p.app_id);
                                        if icon_action_button(
                                            ui,
                                            palette,
                                            Icon::Terminal,
                                            if is_open {
                                                palette.accent
                                            } else {
                                                palette.text_secondary
                                            },
                                            if is_open {
                                                i18n.hide_log()
                                            } else {
                                                i18n.view_log()
                                            },
                                            true,
                                        )
                                        .clicked()
                                        {
                                            if is_open {
                                                state.expanded_logs.remove(&p.app_id);
                                            } else {
                                                state.expanded_logs.insert(p.app_id.clone());
                                            }
                                        }
                                    }
                                    version_transition(
                                        ui,
                                        palette,
                                        &p.previous_version,
                                        &p.target_version,
                                    );
                                });
                            },
                        );
                        render_progress_details(
                            ui,
                            palette,
                            p,
                            state.expanded_logs.contains(&p.app_id),
                            &mut state.joined_logs,
                        );
                    });
                    ui.add_space(6.0);
                }
            }
        });

    actions
}

fn render_progress_details(
    ui: &mut Ui,
    palette: Palette,
    p: &UpdateProgress,
    log_expanded: bool,
    joined_logs: &mut HashMap<String, (usize, String)>,
) {
    if p.status.is_active() {
        ui.add_space(8.0);
        fluent_progress_bar(ui, palette, p.progress_fraction, palette.accent);
        ui.add_space(3.0);
        ui.label(
            RichText::new(&p.stage_message)
                .size(11.5)
                .color(palette.text_secondary),
        );
    }

    if let Some(err_msg) = &p.error_message {
        ui.add_space(8.0);
        alert_banner(
            ui,
            Icon::XCircle,
            palette.error,
            palette.error_subtle,
            palette.text_primary,
            err_msg,
        );
    }

    if log_expanded && !p.log_lines.is_empty() {
        let entry = joined_logs
            .entry(p.app_id.clone())
            .or_insert_with(|| (0, String::new()));
        if entry.0 != p.log_lines.len() {
            entry.1 = p.log_lines.join("\n");
            entry.0 = p.log_lines.len();
        }
        let cached_text = entry.1.as_str();

        ui.add_space(8.0);
        Frame::new()
            .fill(palette.bg_input)
            .stroke(Stroke::new(1.0, palette.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ScrollArea::vertical()
                    .id_salt(("log_viewer", &p.app_id))
                    .max_height(140.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(cached_text)
                                    .monospace()
                                    .size(11.5)
                                    .color(palette.text_secondary),
                            )
                            .wrap(),
                        );
                    });
            });
    }
}
