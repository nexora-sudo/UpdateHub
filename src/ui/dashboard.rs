//! Overview / Dashboard view displaying system metrics, schedule status, and pending updates.

use crate::core::models::{
    AvailableUpdate, DashboardStats, UpdateProgress, UpdateStatus, WinGetStatus,
};
use crate::ui::components::badges::{pill_badge, update_status_badge, version_transition};
use crate::ui::components::cards::{
    alert_banner, card_frame, empty_state_card, kpi_card, list_item_frame, page_header,
};
use crate::ui::components::controls::{
    fluent_progress_bar, fluent_spinner, primary_button, secondary_button,
};
use crate::ui::icons::Icon;
use crate::ui::theme::Palette;
use crate::utils::i18n::I18n;
use chrono::{DateTime, Utc};
use egui::{RichText, ScrollArea, Ui};
use std::collections::HashMap;

/// Actions emitted by user interactions on the Dashboard page.
#[derive(Default)]
pub struct DashboardActions {
    pub trigger_scan: bool,
    pub update_single: Option<AvailableUpdate>,
    pub update_all: bool,
    pub navigate_to_updates: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn show_dashboard(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    stats: &DashboardStats,
    updates: &[AvailableUpdate],
    progress_map: &HashMap<String, UpdateProgress>,
    winget_status: &WinGetStatus,
    is_scanning: bool,
    scan_warning: Option<&str>,
) -> DashboardActions {
    let mut actions = DashboardActions::default();

    page_header(
        ui,
        palette,
        i18n.dashboard_title(),
        i18n.dashboard_subtitle(),
        |ui| {
            // Sides right slot is RTL: primary CTA farthest right, spinner cleanly to its left.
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

    ScrollArea::vertical()
        .id_salt("dashboard_main_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if !winget_status.available {
                alert_banner(
                    ui,
                    Icon::AlertTriangle,
                    palette.warning,
                    palette.warning_subtle,
                    palette.text_primary,
                    i18n.winget_missing_banner(),
                );
                ui.add_space(14.0);
            } else if let Some(warning) = scan_warning {
                alert_banner(
                    ui,
                    Icon::AlertTriangle,
                    palette.warning,
                    palette.warning_subtle,
                    palette.text_primary,
                    warning,
                );
                ui.add_space(14.0);
            }

            // Equal-width, perfectly top-aligned KPI grid (4 columns on desktop, 2x2 on narrow windows)
            let update_accent = if stats.available_updates > 0 {
                (palette.warning, palette.warning_subtle)
            } else {
                (palette.success, palette.success_subtle)
            };

            let cards = [
                (
                    Icon::Applications,
                    palette.accent,
                    palette.accent_subtle,
                    i18n.stat_total_apps(),
                    stats.total_apps,
                ),
                (
                    Icon::Download,
                    update_accent.0,
                    update_accent.1,
                    i18n.stat_available_updates(),
                    stats.available_updates,
                ),
                (
                    Icon::CheckCircle,
                    palette.success,
                    palette.success_subtle,
                    i18n.stat_up_to_date(),
                    stats.up_to_date_apps,
                ),
                (
                    Icon::EyeOff,
                    palette.text_secondary,
                    palette.bg_elevated,
                    i18n.stat_ignored(),
                    stats.ignored_apps,
                ),
            ];

            let cols = if ui.available_width() >= 820.0 { 4 } else { 2 };
            for row in cards.chunks(cols) {
                ui.columns(row.len(), |columns| {
                    for (col_ui, (icon, accent, subtle, label, value)) in
                        columns.iter_mut().zip(row.iter())
                    {
                        kpi_card(col_ui, palette, *icon, *accent, *subtle, label, *value);
                    }
                });
                ui.add_space(12.0);
            }

            // Schedule & Scan Metadata Card
            card_frame(palette).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.columns(2, |cols| {
                    cols[0].vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new(i18n.last_check())
                                .size(11.5)
                                .color(palette.text_muted),
                        );
                        let last_text = stats
                            .last_scan_at
                            .map(|dt| format_local_datetime(dt, i18n))
                            .unwrap_or_else(|| i18n.never().to_string());
                        ui.label(
                            RichText::new(last_text)
                                .size(13.5)
                                .strong()
                                .color(palette.text_primary),
                        );
                    });

                    cols[1].vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new(i18n.next_auto_check())
                                .size(11.5)
                                .color(palette.text_muted),
                        );
                        let next_text = stats
                            .next_auto_scan_at
                            .map(|dt| format_local_datetime(dt, i18n))
                            .unwrap_or_else(|| i18n.disabled().to_string());
                        ui.label(
                            RichText::new(next_text)
                                .size(13.5)
                                .strong()
                                .color(palette.text_primary),
                        );
                    });
                });

                if is_scanning {
                    ui.add_space(10.0);
                    fluent_progress_bar(ui, palette, None, palette.accent);
                }
            });

            ui.add_space(22.0);

            // Pending Updates Section Header
            let pending: Vec<&AvailableUpdate> = updates.iter().filter(|u| !u.is_ignored).collect();

            egui::Sides::new().shrink_left().spacing(12.0).show(
                ui,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(i18n.pending_updates_section())
                                .size(17.5)
                                .strong()
                                .color(palette.text_primary),
                        );
                        if !pending.is_empty() {
                            pill_badge(
                                ui,
                                &pending.len().to_string(),
                                palette.accent,
                                palette.accent_subtle,
                            );
                        }
                    });
                },
                |ui| {
                    if !pending.is_empty() {
                        ui.horizontal(|ui| {
                            // RTL order: Update All farthest right, View All to its left.
                            let any_active = progress_map.values().any(|p| p.status.is_active());
                            if primary_button(
                                ui,
                                palette,
                                i18n.update_all(),
                                winget_status.available && !any_active,
                            )
                            .clicked()
                            {
                                actions.update_all = true;
                            }
                            if secondary_button(ui, palette, i18n.view_all_updates(), true)
                                .clicked()
                            {
                                actions.navigate_to_updates = true;
                            }
                        });
                    }
                },
            );

            ui.add_space(10.0);

            if pending.is_empty() {
                empty_state_card(
                    ui,
                    palette,
                    Icon::CheckCircle,
                    palette.success,
                    palette.success_subtle,
                    i18n.all_up_to_date_title(),
                    i18n.all_up_to_date_desc(),
                );
            } else {
                for upd in pending.iter().take(10) {
                    let progress = progress_map.get(&upd.app_id);
                    let status = progress.map(|p| p.status).unwrap_or(UpdateStatus::Idle);

                    list_item_frame(palette).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::Sides::new().shrink_left().spacing(12.0).show(
                            ui,
                            |ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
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
                                        if status == UpdateStatus::Failed {
                                            update_status_badge(ui, palette, status, i18n);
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
                            },
                            |ui| {
                                ui.horizontal(|ui| {
                                    // RTL order: Update button farthest right, `old → new` cleanly to its left.
                                    if status.is_active() {
                                        update_status_badge(ui, palette, status, i18n);
                                        fluent_spinner(ui, 16.0, palette.accent);
                                    } else {
                                        let can_run = winget_status.available
                                            && upd.source == crate::core::models::AppSource::WinGet;
                                        let btn_label = if status == UpdateStatus::Failed {
                                            i18n.retry()
                                        } else {
                                            i18n.update()
                                        };
                                        if primary_button(ui, palette, btn_label, can_run).clicked()
                                        {
                                            actions.update_single = Some((*upd).clone());
                                        }
                                    }
                                    ui.add_space(6.0);
                                    version_transition(
                                        ui,
                                        palette,
                                        &upd.installed_version,
                                        &upd.available_version,
                                    );
                                });
                            },
                        );

                        if let Some(p) = progress {
                            if p.status.is_active() {
                                ui.add_space(8.0);
                                fluent_progress_bar(
                                    ui,
                                    palette,
                                    p.progress_fraction,
                                    palette.accent,
                                );
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(&p.stage_message)
                                        .size(11.5)
                                        .color(palette.text_secondary),
                                );
                            } else if p.status == UpdateStatus::Failed
                                && let Some(err_msg) = &p.error_message
                            {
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
                        }
                    });
                    ui.add_space(8.0);
                }
            }
        });

    actions
}

pub fn format_local_datetime(dt: DateTime<Utc>, i18n: I18n) -> String {
    i18n.format_local_datetime(dt)
}
