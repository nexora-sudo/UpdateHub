//! Reusable Fluent card containers, interactive KPI metric tiles with subtle hover elevation,
//! section headers, animated list rows, and semantic alert banners.

use crate::ui::icons::{Icon, paint_icon};
use crate::ui::motion::{animate_hover, current_motion_frame, lerp_color, scale_around};
use crate::ui::theme::Palette;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Shadow, Stroke, Ui, vec2};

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

/// Interactive Fluent list item card with smooth spring hover border highlight,
/// subtle background elevation, and soft ambient shadow without layout shift.
pub fn interactive_list_card<R>(
    ui: &mut Ui,
    palette: Palette,
    id_salt: impl egui::AsIdSalt,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let motion = current_motion_frame(ui.ctx());
    let card_id = ui.make_persistent_id(id_salt);
    let prev_rect = ui.ctx().data(|d| d.get_temp::<egui::Rect>(card_id));
    let is_hovered =
        prev_rect.is_some_and(|r| ui.rect_contains_pointer(r) && ui.is_rect_visible(r));
    let hover_t = if motion.allow_microinteractions() {
        animate_hover(ui.ctx(), card_id, is_hovered)
    } else if is_hovered {
        1.0
    } else {
        0.0
    };

    let fill = if hover_t > 0.005 {
        lerp_color(palette.bg_card, palette.bg_card_hover, hover_t * 0.72)
    } else {
        palette.bg_card
    };
    let border = if hover_t > 0.005 {
        lerp_color(palette.border, palette.accent.gamma_multiply(0.55), hover_t)
    } else {
        palette.border
    };
    let shadow = if motion.allow_card_shadows() && hover_t > 0.02 {
        Shadow {
            offset: [0, (3.0 * hover_t).round() as i8],
            blur: (12.0 * hover_t).round() as u8,
            spread: 0,
            color: Color32::from_black_alpha(
                ((if palette.is_dark { 58.0 } else { 22.0 }) * hover_t) as u8,
            ),
        }
    } else {
        Shadow::NONE
    };

    let frame = Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(16, 12))
        .shadow(shadow);

    let inner = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        add_contents(ui)
    });

    if prev_rect != Some(inner.response.rect) {
        ui.ctx()
            .data_mut(|d| d.insert_temp(card_id, inner.response.rect));
    }
    inner.inner
}

/// Renders a dashboard KPI metric card with smooth spring hover elevation, subtle micro-scale,
/// soft accent glow border, and icon medallion pop.
pub fn kpi_card(
    ui: &mut Ui,
    palette: Palette,
    icon: Icon,
    accent: Color32,
    accent_subtle: Color32,
    label: &str,
    value: usize,
) {
    let motion = current_motion_frame(ui.ctx());
    let allow_shadows = motion.allow_card_shadows();
    let allow_micro = motion.allow_microinteractions();

    let card_id = ui.make_persistent_id(("kpi_card", label));
    let prev_rect = ui.ctx().data(|d| d.get_temp::<egui::Rect>(card_id));
    let is_hovered =
        prev_rect.is_some_and(|r| ui.rect_contains_pointer(r) && ui.is_rect_visible(r));
    let hover_t = if allow_micro {
        animate_hover(ui.ctx(), card_id, is_hovered)
    } else if is_hovered {
        1.0
    } else {
        0.0
    };

    let fill = if hover_t > 0.005 {
        lerp_color(palette.bg_card, palette.bg_card_hover, hover_t * 0.75)
    } else {
        palette.bg_card
    };
    let border = if hover_t > 0.005 {
        lerp_color(palette.border, accent.gamma_multiply(0.70), hover_t)
    } else {
        palette.border
    };
    let shadow = if allow_shadows && hover_t > 0.02 {
        Shadow {
            offset: [0, (4.0 * hover_t).round() as i8],
            blur: (16.0 * hover_t).round() as u8,
            spread: 0,
            color: Color32::from_black_alpha(
                ((if palette.is_dark { 72.0 } else { 26.0 }) * hover_t) as u8,
            ),
        }
    } else {
        Shadow::NONE
    };

    let transform = if allow_shadows
        && let Some(rect) = prev_rect
        && hover_t > 0.005
    {
        scale_around(
            rect.center(),
            1.0 + hover_t * 0.012,
            vec2(0.0, -1.5 * hover_t),
        )
    } else {
        egui::emath::TSTransform::IDENTITY
    };

    let paint_kpi = |ui: &mut Ui| -> egui::Rect {
        let resp = Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(16))
            .shadow(shadow)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(62.0);
                ui.horizontal_centered(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(vec2(42.0, 42.0), egui::Sense::hover());
                    let badge_bg = if hover_t > 0.005 {
                        lerp_color(accent_subtle, accent.gamma_multiply(0.28), hover_t)
                    } else {
                        accent_subtle
                    };
                    if allow_shadows && hover_t > 0.04 {
                        ui.painter().rect_filled(
                            icon_rect.expand(2.0 * hover_t),
                            CornerRadius::same(12),
                            accent.gamma_multiply(0.14 * hover_t),
                        );
                    }
                    ui.painter()
                        .rect_filled(icon_rect, CornerRadius::same(10), badge_bg);
                    let icon_scale = if allow_micro {
                        1.0 + hover_t * 0.08
                    } else {
                        1.0
                    };
                    let glyph_base = icon_rect.shrink(10.0);
                    let glyph_rect = egui::Rect::from_center_size(
                        glyph_base.center(),
                        glyph_base.size() * icon_scale,
                    );
                    paint_icon(ui.painter(), glyph_rect, icon, accent);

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
        resp.response.rect
    };

    let rendered_rect = if transform != egui::emath::TSTransform::IDENTITY {
        let mut out = egui::Rect::NOTHING;
        ui.with_visual_transform(transform, |ui| {
            out = paint_kpi(ui);
        });
        out
    } else {
        paint_kpi(ui)
    };

    if prev_rect != Some(rendered_rect) {
        ui.ctx().data_mut(|d| d.insert_temp(card_id, rendered_rect));
    }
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

/// Renders a semantic alert banner (warning, error, or info) with subtle accent rail and wrapping.
pub fn alert_banner(
    ui: &mut Ui,
    icon: Icon,
    accent: Color32,
    bg_fill: Color32,
    text_color: Color32,
    message: &str,
) {
    let resp = Frame::new()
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

    // Subtle Fluent semantic accent bar on the left edge
    let bar = egui::Rect::from_min_max(
        egui::pos2(
            resp.response.rect.left() + 1.0,
            resp.response.rect.top() + 7.0,
        ),
        egui::pos2(
            resp.response.rect.left() + 4.0,
            resp.response.rect.bottom() - 7.0,
        ),
    );
    if bar.height() > 2.0 {
        ui.painter().rect_filled(bar, CornerRadius::same(2), accent);
    }
}

/// Centered empty state panel with icon medallion, subtle glow halo, title, and description.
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
            ui.painter().rect_filled(
                rect.expand(4.0),
                CornerRadius::same(19),
                icon_color.gamma_multiply(0.10),
            );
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
