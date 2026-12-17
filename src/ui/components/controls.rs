//! Fluent interactive controls: primary/secondary/danger buttons, animated spinners,
//! smooth progress bars, and Windows 11 pill toggle switches.

use crate::ui::icons::{Icon, paint_icon};
use crate::ui::theme::Palette;
use egui::{
    Button, Color32, CornerRadius, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2,
    vec2,
};

/// Electric-blue primary CTA button with optional icon.
pub fn primary_button(ui: &mut Ui, palette: Palette, label: &str, enabled: bool) -> Response {
    let fill = if enabled {
        palette.accent
    } else {
        palette.bg_elevated
    };
    let text_color = if enabled {
        palette.accent_text
    } else {
        palette.text_muted
    };

    ui.add_enabled(
        enabled,
        Button::new(RichText::new(label).strong().size(13.5).color(text_color))
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(0.0, 34.0)),
    )
}

/// Subtle secondary outlined button.
pub fn secondary_button(ui: &mut Ui, palette: Palette, label: &str, enabled: bool) -> Response {
    ui.add_enabled(
        enabled,
        Button::new(RichText::new(label).size(13.0).color(if enabled {
            palette.text_primary
        } else {
            palette.text_muted
        }))
        .fill(palette.bg_elevated)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(8))
        .min_size(vec2(0.0, 32.0)),
    )
}

/// Destructive / danger outlined button (e.g., Uninstall, Cancel).
pub fn danger_button(ui: &mut Ui, palette: Palette, label: &str, enabled: bool) -> Response {
    ui.add_enabled(
        enabled,
        Button::new(RichText::new(label).size(12.5).strong().color(if enabled {
            palette.error
        } else {
            palette.text_muted
        }))
        .fill(palette.error_subtle)
        .stroke(Stroke::new(1.0, palette.error.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(8))
        .min_size(vec2(0.0, 30.0)),
    )
}

/// Compact square icon-only button with hover background and tooltip.
pub fn icon_action_button(
    ui: &mut Ui,
    palette: Palette,
    icon: Icon,
    color: Color32,
    tooltip: &str,
    enabled: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(30.0, 30.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let bg = if !enabled {
        Color32::TRANSPARENT
    } else if response.is_pointer_button_down_on() {
        palette.accent_subtle
    } else if response.hovered() {
        palette.bg_elevated
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if enabled && response.hovered() {
        Stroke::new(1.0, palette.border)
    } else {
        Stroke::NONE
    };
    ui.painter()
        .rect(rect, CornerRadius::same(7), bg, stroke, StrokeKind::Inside);

    let icon_color = if enabled { color } else { palette.text_muted };
    paint_icon(ui.painter(), rect.shrink(6.0), icon, icon_color);
    response.on_hover_text(tooltip)
}

/// Smooth Windows 11 pill toggle switch animated via `ctx.animate_bool`.
pub fn toggle_switch(ui: &mut Ui, palette: Palette, on: &mut bool) -> Response {
    let desired_size = vec2(42.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
    let radius = rect.height() * 0.5;

    let bg = egui::lerp(
        egui::Rgba::from(palette.bg_elevated)..=egui::Rgba::from(palette.accent),
        how_on,
    );
    let border_col = if *on {
        palette.accent
    } else if response.hovered() {
        palette.text_secondary
    } else {
        palette.border
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(radius as u8),
        Color32::from(bg),
        Stroke::new(1.0, border_col),
        StrokeKind::Inside,
    );

    let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
    let knob_center = pos2(knob_x, rect.center().y);
    let knob_color = if *on {
        Color32::WHITE
    } else {
        palette.text_secondary
    };
    ui.painter()
        .circle_filled(knob_center, radius - 4.0, knob_color);

    response
}

/// Smooth animated Fluent progress bar supporting both determinate (0..=1) and indeterminate modes.
pub fn fluent_progress_bar(
    ui: &mut Ui,
    palette: Palette,
    fraction: Option<f32>,
    fill_color: Color32,
) {
    let height = 7.0;
    let width = ui.available_width().max(80.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());

    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), palette.bg_elevated);

    match fraction {
        Some(f) => {
            let clamped = f.clamp(0.0, 1.0);
            if clamped > 0.0 {
                let mut bar = rect;
                bar.max.x = rect.min.x + (rect.width() * clamped).max(height);
                ui.painter()
                    .rect_filled(bar, CornerRadius::same(4), fill_color);
            }
        }
        None => {
            // Smooth continuous indeterminate slider
            let t = (ui.input(|i| i.time) as f32 * 0.85) % 1.0;
            let seg_w = rect.width() * 0.32;
            let start = rect.min.x - seg_w + (rect.width() + seg_w) * t;
            let bar = egui::Rect::from_min_max(
                pos2(start.max(rect.min.x), rect.min.y),
                pos2((start + seg_w).min(rect.max.x), rect.max.y),
            );
            if bar.width() > 1.0 {
                ui.painter()
                    .rect_filled(bar, CornerRadius::same(4), fill_color);
            }
            ui.ctx().request_repaint();
        }
    }
}

/// Smooth continuous rotating Fluent ring spinner.
pub fn fluent_spinner(ui: &mut Ui, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let center = rect.center();
    let radius = size * 0.38;
    let time = ui.input(|i| i.time) as f32;
    let start_ang = time * 4.2;
    let span = 2.6;
    let steps = 18;
    let stroke = Stroke::new((size * 0.13).clamp(1.6, 2.8), color);

    let pts: Vec<egui::Pos2> = (0..=steps)
        .map(|i| {
            let a = start_ang + (i as f32 / steps as f32) * span;
            pos2(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect();
    for pair in pts.windows(2) {
        ui.painter().line_segment([pair[0], pair[1]], stroke);
    }
    ui.ctx().request_repaint();
}
