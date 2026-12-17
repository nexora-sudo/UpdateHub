//! Reusable card containers, KPI metric tiles, section headers, and status banners.

use crate::ui::icons::{Icon, paint_icon};
use crate::ui::theme::Palette;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui, vec2};

/// Standard Fluent elevated card frame with rounded corners and subtle hairline stroke.
pub fn card_frame(palette: Palette) -> Frame {
    Frame::new()
        .fill(palette.bg_card)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
}

/// Compact inner row frame used for list items inside tables/sections.
pub fn list_item_frame(palette: Palette) -> Frame {
    Frame::new()
        .fill(palette.bg_card)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(16, 12))
}

/// Renders a dashboard KPI metric card with consistent width, height, and centered vertical alignment.
pub fn kpi_card(
    ui: &mut Ui,
    palette: Palette,
    icon: Icon,
    accent: Color32,
    accent_subtle: Color32,
    label: &str,
    value: usize,
) {
    card_frame(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_height(62.0);
        ui.horizontal_centered(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(vec2(42.0, 42.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(icon_rect, CornerRadius::same(10), accent_subtle);
            paint_icon(ui.painter(), icon_rect.shrink(10.0), icon, accent);

            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new(value.to_string())
                        .size(24.0)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(label)
                            .size(12.0)
                            .color(palette.text_secondary),
                    )
                    .truncate(),
                );
            });
        });
    });
}

/// Renders a page header with left-aligned title/subtitle and guaranteed unclipped right-aligned actions.
pub fn page_header(
    ui: &mut Ui,
    palette: Palette,
    title: &str,
    subtitle: &str,
    right_actions: impl FnOnce(&mut Ui),
) {
    egui::Sides::new().shrink_left().spacing(16.0).show(
        ui,
        |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(
                    RichText::new(title)
                        .size(23.0)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.label(
                    RichText::new(subtitle)
                        .size(13.0)
                        .color(palette.text_secondary),
                );
            });
        },
        |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                right_actions(ui);
            });
        },
    );
    ui.add_space(16.0);
}

/// Renders a semantic alert banner (warning, error, or info) with clean text wrapping.
pub fn alert_banner(
    ui: &mut Ui,
    icon: Icon,
    accent: Color32,
    bg_fill: Color32,
    text_color: Color32,
    message: &str,
) {
    Frame::new()
        .fill(bg_fill)
        .stroke(Stroke::new(1.0, accent.gamma_multiply(0.55)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::hover());
                paint_icon(ui.painter(), rect, icon, accent);
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(RichText::new(message).size(13.0).color(text_color)).wrap(),
                );
            });
        });
}

/// Centered empty state panel with icon medallion, title, and helpful description.
pub fn empty_state_card(
    ui: &mut Ui,
    palette: Palette,
    icon: Icon,
    icon_color: Color32,
    icon_bg: Color32,
    title: &str,
    description: &str,
) {
    card_frame(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.add_space(20.0);
            let (rect, _) = ui.allocate_exact_size(vec2(54.0, 54.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(16), icon_bg);
            paint_icon(ui.painter(), rect.shrink(14.0), icon, icon_color);
            ui.add_space(12.0);
            ui.label(
                RichText::new(title)
                    .size(16.0)
                    .strong()
                    .color(palette.text_primary),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(description)
                    .size(13.0)
                    .color(palette.text_secondary),
            );
            ui.add_space(20.0);
        });
    });
}
