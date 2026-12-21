//! Installed Applications manager with live search, category filter, sorting,
//! folder exploration, ignore toggle, and safe confirmed uninstallation.

use crate::core::models::{AppCategory, Application, AvailableUpdate};
use crate::ui::components::badges::{pill_badge, version_pill};
use crate::ui::components::cards::{
    card_frame, empty_state_card, interactive_list_card, page_header,
};
use crate::ui::components::controls::{
    danger_button, fluent_spinner, icon_action_button, primary_button, secondary_button,
};
use crate::ui::icons::{Icon, paint_icon};
use crate::ui::motion::{PresenceController, current_motion_frame, scale_around};
use crate::ui::theme::Palette;
use crate::utils::i18n::I18n;
use egui::{ComboBox, RichText, ScrollArea, TextEdit, Ui, vec2};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppSortOrder {
    #[default]
    NameAsc,
    NameDesc,
    Source,
}

/// UI filter, cached index, & confirmation dialog state for the Applications page.
pub struct ApplicationsViewState {
    pub search_query: String,
    pub selected_category: Option<AppCategory>,
    pub sort_order: AppSortOrder,
    pub show_ignored: bool,
    pub confirm_uninstall: Option<Application>,
    /// Retains the last dialog target during the smooth exit animation.
    pub exiting_uninstall_target: Option<Application>,

    // Per-revision & filter caches avoiding per-frame allocations, lowercasing, and sorting
    cached_data_rev: u64,
    cached_query: String,
    cached_category: Option<AppCategory>,
    cached_sort: AppSortOrder,
    cached_show_ignored: bool,
    cached_filtered_indices: Vec<usize>,
    cached_updatable_ids: HashSet<String>,
}

impl Default for ApplicationsViewState {
    fn default() -> Self {
        Self {
            search_query: String::new(),
            selected_category: None,
            sort_order: AppSortOrder::default(),
            show_ignored: false,
            confirm_uninstall: None,
            exiting_uninstall_target: None,
            cached_data_rev: u64::MAX,
            cached_query: String::new(),
            cached_category: None,
            cached_sort: AppSortOrder::default(),
            cached_show_ignored: false,
            cached_filtered_indices: Vec::new(),
            cached_updatable_ids: HashSet::new(),
        }
    }
}

/// Actions emitted from the Applications page.
#[derive(Default)]
pub struct ApplicationsActions {
    pub trigger_scan: bool,
    pub open_location: Option<String>,
    pub toggle_ignore: Option<(String, Option<String>, bool)>,
    pub uninstall_app: Option<Application>,
    pub navigate_to_updates: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn show_applications(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    uninstall_modal_presence: &PresenceController,
    state: &mut ApplicationsViewState,
    applications: &[Application],
    updates: &[AvailableUpdate],
    valid_install_locations: &HashSet<String>,
    data_rev: u64,
    is_scanning: bool,
    uninstalling_app_id: Option<&str>,
) -> ApplicationsActions {
    let mut actions = ApplicationsActions::default();

    if state.cached_data_rev != data_rev {
        state.cached_updatable_ids = updates
            .iter()
            .filter(|u| !u.is_ignored)
            .map(|u| u.app_id.clone())
            .collect();
    }

    page_header(ui, palette, i18n.apps_title(), i18n.apps_subtitle(), |ui| {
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
    });

    // Search, Category Filter & Sort Toolbar
    card_frame(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            // Search input with icon
            let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
            paint_icon(ui.painter(), icon_rect, Icon::Search, palette.text_muted);

            ui.add(
                TextEdit::singleline(&mut state.search_query)
                    .hint_text(i18n.search_placeholder())
                    .desired_width(260.0),
            );

            ui.add_space(8.0);

            // Category selector
            let current_cat_label = state
                .selected_category
                .map(|c| c.label(i18n))
                .unwrap_or_else(|| i18n.all_categories());
            ComboBox::from_id_salt("apps_category_filter")
                .selected_text(current_cat_label)
                .width(175.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut state.selected_category, None, i18n.all_categories());
                    for cat in AppCategory::ALL {
                        ui.selectable_value(
                            &mut state.selected_category,
                            Some(cat),
                            cat.label(i18n),
                        );
                    }
                });

            // Sort selector
            let sort_label = match state.sort_order {
                AppSortOrder::NameAsc => i18n.sort_name_asc(),
                AppSortOrder::NameDesc => i18n.sort_name_desc(),
                AppSortOrder::Source => i18n.sort_source(),
            };
            ComboBox::from_id_salt("apps_sort_order")
                .selected_text(sort_label)
                .width(135.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut state.sort_order,
                        AppSortOrder::NameAsc,
                        i18n.sort_name_asc(),
                    );
                    ui.selectable_value(
                        &mut state.sort_order,
                        AppSortOrder::NameDesc,
                        i18n.sort_name_desc(),
                    );
                    ui.selectable_value(
                        &mut state.sort_order,
                        AppSortOrder::Source,
                        i18n.sort_source(),
                    );
                });

            ui.checkbox(&mut state.show_ignored, i18n.show_ignored());

            let has_filters = !state.search_query.is_empty() || state.selected_category.is_some();
            if has_filters && secondary_button(ui, palette, i18n.clear_filters(), true).clicked() {
                state.search_query.clear();
                state.selected_category = None;
            }
        });
    });

    ui.add_space(12.0);

    // Recompute filtered + sorted indices ONLY when dataset or filter controls actually change.
    let filters_dirty = state.cached_data_rev != data_rev
        || state.cached_query != state.search_query
        || state.cached_category != state.selected_category
        || state.cached_sort != state.sort_order
        || state.cached_show_ignored != state.show_ignored;

    if filters_dirty {
        let query_lower = state.search_query.trim().to_lowercase();
        let mut indices: Vec<usize> = applications
            .iter()
            .enumerate()
            .filter_map(|(idx, app)| {
                if !state.show_ignored && app.is_ignored {
                    return None;
                }
                if let Some(cat) = state.selected_category
                    && app.category != cat
                {
                    return None;
                }
                if !query_lower.is_empty() {
                    let in_name = app.name.to_lowercase().contains(&query_lower);
                    let in_pub = app
                        .publisher
                        .as_deref()
                        .is_some_and(|p| p.to_lowercase().contains(&query_lower));
                    let in_pkg = app
                        .package_id
                        .as_deref()
                        .is_some_and(|p| p.to_lowercase().contains(&query_lower));
                    if !in_name && !in_pub && !in_pkg {
                        return None;
                    }
                }
                Some(idx)
            })
            .collect();

        match state.sort_order {
            AppSortOrder::NameAsc => {
                indices.sort_by_cached_key(|&i| applications[i].name.to_lowercase());
            }
            AppSortOrder::NameDesc => {
                indices.sort_by_cached_key(|&i| {
                    std::cmp::Reverse(applications[i].name.to_lowercase())
                });
            }
            AppSortOrder::Source => {
                indices.sort_by_cached_key(|&i| {
                    (
                        applications[i].source.as_db_str(),
                        applications[i].name.to_lowercase(),
                    )
                });
            }
        }

        state.cached_data_rev = data_rev;
        state.cached_query.clear();
        state.cached_query.push_str(&state.search_query);
        state.cached_category = state.selected_category;
        state.cached_sort = state.sort_order;
        state.cached_show_ignored = state.show_ignored;
        state.cached_filtered_indices = indices;
    }

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "{} / {}",
                state.cached_filtered_indices.len(),
                applications.len()
            ))
            .size(12.0)
            .color(palette.text_muted),
        );
    });
    ui.add_space(6.0);

    if state.cached_filtered_indices.is_empty() {
        empty_state_card(
            ui,
            palette,
            Icon::Applications,
            palette.text_secondary,
            palette.bg_elevated,
            i18n.no_apps_found(),
            i18n.apps_subtitle(),
        );
    } else {
        // Virtualized list: only lays out and paints rows currently inside the visible viewport.
        let total_rows = state.cached_filtered_indices.len();
        const ROW_CARD_INNER_H: f32 = 38.0;
        const ROW_CARD_OUTER_H: f32 = 64.0; // 38 inner + 24 vertical margin + 2 border
        ui.spacing_mut().item_spacing.y = 7.0;
        ScrollArea::vertical()
            .id_salt("applications_list_scroll")
            .auto_shrink([false, false])
            .show_rows(ui, ROW_CARD_OUTER_H, total_rows, |ui, row_range| {
                for visible_pos in row_range {
                    let app = &applications[state.cached_filtered_indices[visible_pos]];
                    let has_update = state.cached_updatable_ids.contains(app.id.as_str());
                    let is_uninstalling = uninstalling_app_id == Some(app.id.as_str());

                    interactive_list_card(ui, palette, ("app_row", &app.id), |ui| {
                        ui.set_height(ROW_CARD_INNER_H);
                        egui::Sides::new().shrink_left().spacing(12.0).show(
                            ui,
                            |ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&app.name)
                                                    .size(14.5)
                                                    .strong()
                                                    .color(palette.text_primary),
                                            )
                                            .truncate(),
                                        );
                                        if app.is_ignored {
                                            pill_badge(
                                                ui,
                                                i18n.stat_ignored(),
                                                palette.text_secondary,
                                                palette.bg_elevated,
                                            );
                                        } else if has_update {
                                            pill_badge(
                                                ui,
                                                i18n.status_idle(),
                                                palette.warning,
                                                palette.warning_subtle,
                                            );
                                        }
                                    });

                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        if let Some(pub_name) = &app.publisher {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(pub_name)
                                                        .size(12.0)
                                                        .color(palette.text_secondary),
                                                )
                                                .truncate(),
                                            );
                                            ui.label(RichText::new("•").color(palette.text_muted));
                                        }
                                        ui.label(
                                            RichText::new(app.category.label(i18n))
                                                .size(11.5)
                                                .color(palette.text_muted),
                                        );
                                        if let Some(pkg) = &app.package_id {
                                            ui.label(RichText::new("•").color(palette.text_muted));
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(pkg)
                                                        .monospace()
                                                        .size(11.5)
                                                        .color(palette.text_muted),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    });
                                });
                            },
                            |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;

                                    // RTL order: Uninstall/Ignore/Folder icons farthest right,
                                    // then Source pill, Version pill, and optional Update CTA to the left.
                                    if is_uninstalling {
                                        fluent_spinner(ui, 16.0, palette.error);
                                    } else {
                                        let uninstall_tip = if app.can_uninstall {
                                            i18n.uninstall()
                                        } else {
                                            i18n.tr(
                                                "Método confiável de desinstalação indisponível",
                                                "No reliable uninstall method available",
                                                "未找到可靠的卸载方式",
                                            )
                                        };
                                        if icon_action_button(
                                            ui,
                                            palette,
                                            Icon::Trash,
                                            palette.error,
                                            uninstall_tip,
                                            app.can_uninstall && uninstalling_app_id.is_none(),
                                        )
                                        .clicked()
                                        {
                                            state.confirm_uninstall = Some(app.clone());
                                        }
                                    }

                                    let ignore_icon = if app.is_ignored {
                                        Icon::Eye
                                    } else {
                                        Icon::EyeOff
                                    };
                                    let ignore_tip = if app.is_ignored {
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
                                            app.id.clone(),
                                            app.package_id.clone(),
                                            !app.is_ignored,
                                        ));
                                    }

                                    // Uses async pre-validated path set (zero per-frame disk I/O).
                                    let valid_loc = app
                                        .install_location
                                        .as_deref()
                                        .filter(|p| valid_install_locations.contains(*p));
                                    if icon_action_button(
                                        ui,
                                        palette,
                                        Icon::Folder,
                                        palette.accent,
                                        i18n.open_folder(),
                                        valid_loc.is_some(),
                                    )
                                    .clicked()
                                        && let Some(loc) = valid_loc
                                    {
                                        actions.open_location = Some(loc.to_string());
                                    }

                                    pill_badge(
                                        ui,
                                        &app.source.display_label(i18n),
                                        palette.text_secondary,
                                        palette.bg_elevated,
                                    );
                                    version_pill(
                                        ui,
                                        i18n.display_version(&app.version),
                                        palette.text_primary,
                                        palette.bg_input,
                                    );

                                    if has_update
                                        && secondary_button(ui, palette, i18n.update(), true)
                                            .clicked()
                                    {
                                        actions.navigate_to_updates = true;
                                    }
                                });
                            },
                        );
                    });
                }
            });
    }

    // Smoothly animated confirmation modal (fade + subtle scale + dimmed backdrop)
    if let Some(active_target) = state.confirm_uninstall.clone() {
        state.exiting_uninstall_target = Some(active_target);
    } else if !uninstall_modal_presence.is_mounted() {
        state.exiting_uninstall_target = None;
    }

    if uninstall_modal_presence.is_mounted()
        && let Some(target_app) = state.exiting_uninstall_target.clone()
    {
        let ctx = ui.ctx();
        let opacity = uninstall_modal_presence.opacity();
        let is_open = state.confirm_uninstall.is_some();
        let mut close_dialog = is_open && ctx.input(|i| i.key_pressed(egui::Key::Escape));

        let screen_rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("confirm_uninstall_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen_rect.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                let base_alpha = if palette.is_dark { 145.0 } else { 90.0 };
                let dim = egui::Color32::from_black_alpha((base_alpha * opacity).round() as u8);
                ui.painter()
                    .rect_filled(rect, egui::CornerRadius::ZERO, dim);
                if is_open && resp.clicked() {
                    close_dialog = true;
                }
            });

        let allow_shadows = current_motion_frame(ctx).allow_card_shadows();
        let area_resp = egui::Area::new(egui::Id::unique("confirm_uninstall_dialog"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.multiply_opacity(opacity);
                let shadow = if allow_shadows {
                    egui::Shadow {
                        offset: [0, 10],
                        blur: 28,
                        spread: 2,
                        color: egui::Color32::from_black_alpha(
                            ((if palette.is_dark { 140.0 } else { 50.0 }) * opacity).round() as u8,
                        ),
                    }
                } else {
                    egui::Shadow::NONE
                };
                egui::Frame::new()
                    .fill(palette.bg_card)
                    .stroke(egui::Stroke::new(1.0, palette.error.gamma_multiply(0.45)))
                    .corner_radius(egui::CornerRadius::same(14))
                    .inner_margin(egui::Margin::same(22))
                    .shadow(shadow)
                    .show(ui, |ui| {
                        ui.set_width(420.0);
                        ui.horizontal(|ui| {
                            let (r, _) =
                                ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
                            paint_icon(ui.painter(), r, Icon::AlertTriangle, palette.error);
                            ui.label(
                                RichText::new(i18n.uninstall_confirm_title())
                                    .size(16.5)
                                    .strong()
                                    .color(palette.text_primary),
                            );
                        });
                        ui.add_space(10.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&target_app.name)
                                    .size(15.0)
                                    .strong()
                                    .color(palette.text_primary),
                            )
                            .wrap(),
                        );
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(i18n.uninstall_confirm_body())
                                    .size(13.0)
                                    .color(palette.text_secondary),
                            )
                            .wrap(),
                        );
                        ui.add_space(18.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if danger_button(ui, palette, i18n.uninstall(), is_open).clicked() {
                                actions.uninstall_app = Some(target_app.clone());
                                close_dialog = true;
                            }
                            if secondary_button(ui, palette, i18n.cancel(), is_open).clicked() {
                                close_dialog = true;
                            }
                        });
                    });
            });

        let modal_tf = scale_around(
            area_resp.response.rect.center(),
            uninstall_modal_presence.scale(0.94),
            vec2(0.0, uninstall_modal_presence.y_offset(12.0)),
        );
        if modal_tf != egui::emath::TSTransform::IDENTITY {
            ctx.transform_layer_shapes_after_rounding(area_resp.response.layer_id, modal_tf);
        }

        if close_dialog {
            state.confirm_uninstall = None;
        }
    }

    actions
}
