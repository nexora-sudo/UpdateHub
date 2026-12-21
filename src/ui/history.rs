//! Update History & Scan History audit views with filtering and expandable diagnostics.

use crate::core::models::{ScanHistoryEntry, UpdateHistoryEntry, UpdateOutcome};
use crate::ui::components::badges::{outcome_badge, pill_badge, version_transition};
use crate::ui::components::cards::{
    alert_banner, card_frame, empty_state_card, interactive_list_card, page_header,
};
use crate::ui::components::controls::{animated_tab_pill, icon_action_button, secondary_button};
use crate::ui::dashboard::format_local_datetime;
use crate::ui::icons::Icon;
use crate::ui::theme::Palette;
use crate::utils::i18n::I18n;
use egui::{CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, TextEdit, Ui};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistoryTab {
    #[default]
    Updates,
    Scans,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutcomeFilter {
    #[default]
    All,
    Success,
    Failed,
}

pub struct HistoryViewState {
    pub tab: HistoryTab,
    pub outcome_filter: OutcomeFilter,
    pub search_query: String,
    pub expanded_entries: HashSet<i64>,

    cached_data_rev: u64,
    cached_query: String,
    cached_outcome: OutcomeFilter,
    cached_filtered_indices: Vec<usize>,
}

impl Default for HistoryViewState {
    fn default() -> Self {
        Self {
            tab: HistoryTab::default(),
            outcome_filter: OutcomeFilter::default(),
            search_query: String::new(),
            expanded_entries: HashSet::new(),
            cached_data_rev: u64::MAX,
            cached_query: String::new(),
            cached_outcome: OutcomeFilter::default(),
            cached_filtered_indices: Vec::new(),
        }
    }
}

pub fn show_history(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    state: &mut HistoryViewState,
    update_history: &[UpdateHistoryEntry],
    scan_history: &[ScanHistoryEntry],
    data_rev: u64,
) {
    page_header(
        ui,
        palette,
        i18n.history_title(),
        i18n.history_subtitle(),
        |ui| {
            // RTL order: Scans farthest right, Updates to its left -> visually `[Atualizações] [Verificações]`.
            let scans_active = state.tab == HistoryTab::Scans;
            if tab_pill(ui, palette, i18n.tab_scan_history(), scans_active) {
                state.tab = HistoryTab::Scans;
            }
            let upd_active = state.tab == HistoryTab::Updates;
            if tab_pill(ui, palette, i18n.tab_update_history(), upd_active) {
                state.tab = HistoryTab::Updates;
            }
        },
    );

    match state.tab {
        HistoryTab::Updates => {
            show_update_history_tab(ui, palette, i18n, state, update_history, data_rev)
        }
        HistoryTab::Scans => show_scan_history_tab(ui, palette, i18n, scan_history),
    }
}

fn show_update_history_tab(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    state: &mut HistoryViewState,
    entries: &[UpdateHistoryEntry],
    data_rev: u64,
) {
    card_frame(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut state.search_query)
                    .hint_text(i18n.search_placeholder())
                    .desired_width(240.0),
            );
            ui.add_space(10.0);
            if tab_pill(
                ui,
                palette,
                i18n.filter_all(),
                state.outcome_filter == OutcomeFilter::All,
            ) {
                state.outcome_filter = OutcomeFilter::All;
            }
            if tab_pill(
                ui,
                palette,
                i18n.filter_success(),
                state.outcome_filter == OutcomeFilter::Success,
            ) {
                state.outcome_filter = OutcomeFilter::Success;
            }
            if tab_pill(
                ui,
                palette,
                i18n.filter_failed(),
                state.outcome_filter == OutcomeFilter::Failed,
            ) {
                state.outcome_filter = OutcomeFilter::Failed;
            }
            if !state.search_query.is_empty()
                && secondary_button(ui, palette, i18n.clear_filters(), true).clicked()
            {
                state.search_query.clear();
            }
        });
    });

    ui.add_space(12.0);

    if state.cached_data_rev != data_rev
        || state.cached_query != state.search_query
        || state.cached_outcome != state.outcome_filter
    {
        let q = state.search_query.trim().to_lowercase();
        state.cached_filtered_indices = entries
            .iter()
            .enumerate()
            .filter_map(|(idx, e)| {
                match state.outcome_filter {
                    OutcomeFilter::All => {}
                    OutcomeFilter::Success => {
                        if !matches!(
                            e.result,
                            UpdateOutcome::Success | UpdateOutcome::AlreadyUpToDate
                        ) {
                            return None;
                        }
                    }
                    OutcomeFilter::Failed => {
                        if !matches!(e.result, UpdateOutcome::Failed | UpdateOutcome::Cancelled) {
                            return None;
                        }
                    }
                }
                if !q.is_empty()
                    && !e.app_name.to_lowercase().contains(&q)
                    && !e.package_id.to_lowercase().contains(&q)
                {
                    return None;
                }
                Some(idx)
            })
            .collect();
        state.cached_data_rev = data_rev;
        state.cached_query.clear();
        state.cached_query.push_str(&state.search_query);
        state.cached_outcome = state.outcome_filter;
    }

    if state.cached_filtered_indices.is_empty() {
        empty_state_card(
            ui,
            palette,
            Icon::History,
            palette.text_secondary,
            palette.bg_elevated,
            i18n.empty_history(),
            i18n.history_subtitle(),
        );
        return;
    }

    ScrollArea::vertical()
        .id_salt("update_history_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for &idx in &state.cached_filtered_indices {
                let entry = &entries[idx];
                interactive_list_card(ui, palette, ("hist_row", entry.id), |ui| {
                    egui::Sides::new().shrink_left().spacing(12.0).show(
                        ui,
                        |ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&entry.app_name)
                                                .size(14.5)
                                                .strong()
                                                .color(palette.text_primary),
                                        )
                                        .truncate(),
                                    );
                                    outcome_badge(ui, palette, entry.result, i18n);
                                });

                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format_local_datetime(
                                            entry.operated_at,
                                            i18n,
                                        ))
                                        .size(11.5)
                                        .color(palette.text_secondary),
                                    );
                                    ui.label(RichText::new("•").color(palette.text_muted));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&entry.package_id)
                                                .monospace()
                                                .size(11.5)
                                                .color(palette.text_muted),
                                        )
                                        .truncate(),
                                    );
                                    ui.label(RichText::new("•").color(palette.text_muted));
                                    ui.label(
                                        RichText::new(entry.source.display_label(i18n))
                                            .size(11.5)
                                            .color(palette.text_muted),
                                    );
                                });
                            });
                        },
                        |ui| {
                            ui.horizontal(|ui| {
                                if entry
                                    .log_excerpt
                                    .as_deref()
                                    .is_some_and(|s| !s.trim().is_empty())
                                {
                                    let is_open = state.expanded_entries.contains(&entry.id);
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
                                            state.expanded_entries.remove(&entry.id);
                                        } else {
                                            state.expanded_entries.insert(entry.id);
                                        }
                                    }
                                }
                                version_transition(
                                    ui,
                                    palette,
                                    &entry.previous_version,
                                    &entry.new_version,
                                );
                            });
                        },
                    );

                    if let Some(err) = &entry.error_message {
                        ui.add_space(8.0);
                        alert_banner(
                            ui,
                            Icon::XCircle,
                            palette.error,
                            palette.error_subtle,
                            palette.text_primary,
                            err,
                        );
                    }

                    if state.expanded_entries.contains(&entry.id)
                        && let Some(log) = &entry.log_excerpt
                    {
                        ui.add_space(8.0);
                        Frame::new()
                            .fill(palette.bg_input)
                            .stroke(Stroke::new(1.0, palette.border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(log)
                                            .monospace()
                                            .size(11.5)
                                            .color(palette.text_secondary),
                                    )
                                    .wrap(),
                                );
                            });
                    }
                });
                ui.add_space(8.0);
            }
        });
}

fn show_scan_history_tab(ui: &mut Ui, palette: Palette, i18n: I18n, scans: &[ScanHistoryEntry]) {
    if scans.is_empty() {
        empty_state_card(
            ui,
            palette,
            Icon::History,
            palette.text_secondary,
            palette.bg_elevated,
            i18n.empty_scans(),
            i18n.history_subtitle(),
        );
        return;
    }

    ScrollArea::vertical()
        .id_salt("scan_history_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for scan in scans {
                let duration_secs = scan
                    .finished_at
                    .signed_duration_since(scan.started_at)
                    .num_milliseconds() as f32
                    / 1000.0;

                interactive_list_card(ui, palette, ("scan_row", scan.id), |ui| {
                    egui::Sides::new().shrink_left().spacing(12.0).show(
                        ui,
                        |ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(format_local_datetime(scan.finished_at, i18n))
                                        .size(14.0)
                                        .strong()
                                        .color(palette.text_primary),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}  •  {}: {}  •  {:.1}s",
                                        i18n.stat_total_apps(),
                                        scan.apps_detected,
                                        i18n.stat_available_updates(),
                                        scan.updates_found,
                                        duration_secs.max(0.0)
                                    ))
                                    .size(12.0)
                                    .color(palette.text_secondary),
                                );
                            });
                        },
                        |ui| {
                            if scan.winget_available {
                                pill_badge(
                                    ui,
                                    i18n.tr("WinGet OK", "WinGet OK", "WinGet 正常"),
                                    palette.success,
                                    palette.success_subtle,
                                );
                            } else {
                                pill_badge(
                                    ui,
                                    i18n.winget_missing(),
                                    palette.warning,
                                    palette.warning_subtle,
                                );
                            }
                        },
                    );

                    if let Some(err) = &scan.error_message {
                        ui.add_space(6.0);
                        ui.label(RichText::new(err).size(11.5).color(palette.warning));
                    }
                });
                ui.add_space(7.0);
            }
        });
}

fn tab_pill(ui: &mut Ui, palette: Palette, label: &str, active: bool) -> bool {
    animated_tab_pill(ui, palette, label, active, 30.0)
}
