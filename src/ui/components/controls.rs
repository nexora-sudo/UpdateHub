//! Fluent interactive controls with spring-driven hover/press microinteractions,
//! WinUI 3-style pill toggle switches, smooth interpolated progress bars, and breathing spinners.

use crate::ui::icons::{Icon, paint_icon};
use crate::ui::motion::{
    Easing, animate_hover_and_press, animate_scalar, current_motion_frame, lerp, lerp_color,
    request_continuous_animation,
};
use crate::ui::theme::Palette;
use egui::{
    Color32, CornerRadius, FontId, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

/// Internal shared animated button renderer with smooth hover glow, border transition,
/// subtle top bevel sheen, and tactile press compression.
#[allow(clippy::too_many_arguments)]
fn animated_fluent_button(
    ui: &mut Ui,
    label: &str,
    font_size: f32,
    strong: bool,
    min_height: f32,
    enabled: bool,
    fill_idle: Color32,
    fill_hover: Color32,
    fill_press: Color32,
    stroke_idle: Color32,
    stroke_hover: Color32,
    glow_color: Option<Color32>,
    text_color: Color32,
) -> Response {
    let font_id = FontId::proportional(font_size);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, text_color);
    let pad_x = if strong { 15.0 } else { 13.0 };
    let desired = vec2((galley.size().x + pad_x * 2.0).max(52.0), min_height);

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);

    let ctx = ui.ctx();
    let motion = current_motion_frame(ctx);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let (hover_t, press_t) = animate_hover_and_press(ctx, response.id, hovered, pressed);

    // Subtle tactile press scale (skipped when microinteractions are disabled)
    let scale = if motion.allow_microinteractions() {
        1.0 + hover_t * 0.008 - press_t * 0.032
    } else {
        1.0
    };
    let draw_rect = if (scale - 1.0).abs() > 1e-4 {
        let half = rect.size() * (0.5 * scale);
        egui::Rect::from_center_size(rect.center(), half * 2.0)
    } else {
        rect
    };

    let bg = if !enabled {
        fill_idle
    } else {
        let hovered_fill = lerp_color(fill_idle, fill_hover, hover_t);
        lerp_color(hovered_fill, fill_press, press_t)
    };
    let border = if !enabled {
        stroke_idle
    } else {
        lerp_color(stroke_idle, stroke_hover, hover_t)
    };

    // Soft outer hover halo glow for primary/danger CTAs (respects dynamic shadow/glow toggle)
    if enabled
        && motion.allow_card_shadows()
        && hover_t > 0.02
        && let Some(glow) = glow_color
    {
        let halo_alpha = (hover_t * (1.0 - press_t * 0.45) * 0.22).clamp(0.0, 0.28);
        ui.painter().rect_filled(
            draw_rect.expand(2.5 * hover_t),
            CornerRadius::same(10),
            glow.gamma_multiply(halo_alpha),
        );
    }

    let stroke = if border.a() > 0 {
        Stroke::new(1.0, border)
    } else {
        Stroke::NONE
    };
    ui.painter().rect(
        draw_rect,
        CornerRadius::same(8),
        bg,
        stroke,
        StrokeKind::Inside,
    );

    // Crisp Fluent top-edge inner highlight sheen
    if enabled && hover_t > 0.05 {
        let sheen_y = draw_rect.top() + 1.0;
        let sheen_color = Color32::WHITE.gamma_multiply(0.14 * hover_t * (1.0 - press_t * 0.6));
        ui.painter().line_segment(
            [
                pos2(draw_rect.left() + 8.0, sheen_y),
                pos2(draw_rect.right() - 8.0, sheen_y),
            ],
            Stroke::new(1.0, sheen_color),
        );
    }

    let text_pos = pos2(
        draw_rect.center().x - galley.size().x * 0.5,
        draw_rect.center().y - galley.size().y * 0.5 + press_t * 0.5,
    );
    ui.painter().galley(text_pos, galley, text_color);

    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Electric-blue primary CTA button with smooth Fluent hover glow and tactile press compression.
pub fn primary_button(ui: &mut Ui, palette: Palette, label: &str, enabled: bool) -> Response {
    let fill_idle = if enabled {
        palette.accent
    } else {
        palette.bg_elevated
    };
    let fill_hover = palette.accent_hover;
    let fill_press = lerp_color(palette.accent, Color32::BLACK, 0.14);
    let text_color = if enabled {
        palette.accent_text
    } else {
        palette.text_muted
    };
    let stroke_idle = if enabled {
        palette.accent_hover.gamma_multiply(0.35)
    } else {
        palette.border.gamma_multiply(0.5)
    };
    let stroke_hover = Color32::WHITE.gamma_multiply(0.28);

    animated_fluent_button(
        ui,
        label,
        13.5,
        true,
        34.0,
        enabled,
        fill_idle,
        fill_hover,
        fill_press,
        stroke_idle,
        stroke_hover,
        Some(palette.accent),
        text_color,
    )
}

/// Subtle secondary outlined button with smooth spring hover elevation and accent hairline.
pub fn secondary_button(ui: &mut Ui, palette: Palette, label: &str, enabled: bool) -> Response {
    let fill_idle = palette.bg_elevated;
    let fill_hover = palette.bg_card_hover;
    let fill_press = palette.bg_input;
    let stroke_idle = palette.border;
    let stroke_hover = lerp_color(palette.border, palette.accent, 0.65);
    let text_color = if enabled {
        palette.text_primary
    } else {
        palette.text_muted
    };

    animated_fluent_button(
        ui,
        label,
        13.0,
        false,
        32.0,
        enabled,
        fill_idle,
        fill_hover,
        fill_press,
        stroke_idle,
        stroke_hover,
        None,
        text_color,
    )
}

/// Destructive / danger outlined button (e.g., Uninstall, Cancel) with smooth red aura on hover.
pub fn danger_button(ui: &mut Ui, palette: Palette, label: &str, enabled: bool) -> Response {
    let fill_idle = palette.error_subtle;
    let fill_hover = lerp_color(palette.error_subtle, palette.error, 0.18);
    let fill_press = lerp_color(palette.error_subtle, palette.error, 0.30);
    let stroke_idle = palette.error.gamma_multiply(0.45);
    let stroke_hover = palette.error.gamma_multiply(0.85);
    let text_color = if enabled {
        palette.error
    } else {
        palette.text_muted
    };

    animated_fluent_button(
        ui,
        label,
        12.5,
        true,
        30.0,
        enabled,
        fill_idle,
        fill_hover,
        fill_press,
        stroke_idle,
        stroke_hover,
        Some(palette.error),
        text_color,
    )
}

/// Compact square icon-only button with spring hover background, subtle icon pop, and tooltip.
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

    let ctx = ui.ctx();
    let motion = current_motion_frame(ctx);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let (hover_t, press_t) = animate_hover_and_press(ctx, response.id, hovered, pressed);

    let bg_idle = Color32::TRANSPARENT;
    let bg_hover = palette.bg_elevated;
    let bg_press = palette.accent_subtle;
    let bg = if !enabled {
        bg_idle
    } else {
        lerp_color(lerp_color(bg_idle, bg_hover, hover_t), bg_press, press_t)
    };
    let border_col = if enabled && hover_t > 0.02 {
        lerp_color(palette.border, color, 0.35).gamma_multiply(hover_t)
    } else {
        Color32::TRANSPARENT
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(7),
        bg,
        if border_col.a() > 0 {
            Stroke::new(1.0, border_col)
        } else {
            Stroke::NONE
        },
        StrokeKind::Inside,
    );

    // Subtle animated icon scale on hover/press
    let icon_scale = if motion.allow_microinteractions() {
        1.0 + hover_t * 0.09 - press_t * 0.12
    } else {
        1.0
    };
    let icon_base = rect.shrink(6.0);
    let icon_rect = egui::Rect::from_center_size(icon_base.center(), icon_base.size() * icon_scale);
    let icon_color = if enabled {
        lerp_color(color, Color32::WHITE, hover_t * 0.15)
    } else {
        palette.text_muted
    };
    paint_icon(ui.painter(), icon_rect, icon, icon_color);

    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.on_hover_text(tooltip)
}

/// Smooth Windows 11 pill toggle switch with spring knob glide and tactile WinUI 3 thumb stretch.
pub fn toggle_switch(ui: &mut Ui, palette: Palette, on: &mut bool) -> Response {
    let desired_size = vec2(42.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    let ctx = ui.ctx();
    let motion = current_motion_frame(ctx);
    let how_on =
        animate_scalar(ctx, response.id, 0x7066_1E01, if *on { 1.0 } else { 0.0 }).clamp(0.0, 1.0);
    let (hover_t, press_t) = animate_hover_and_press(
        ctx,
        response.id,
        response.hovered(),
        response.is_pointer_button_down_on(),
    );
    let radius = rect.height() * 0.5;

    let bg_off = lerp_color(palette.bg_elevated, palette.bg_card_hover, hover_t);
    let bg_on = lerp_color(palette.accent, palette.accent_hover, hover_t);
    let bg = lerp_color(bg_off, bg_on, how_on);

    let border_off = lerp_color(palette.border, palette.text_secondary, hover_t);
    let border_col = lerp_color(border_off, bg_on, how_on);

    if motion.allow_card_shadows() && hover_t > 0.02 && how_on > 0.2 {
        ui.painter().rect_filled(
            rect.expand(2.0 * hover_t),
            CornerRadius::same((radius + 2.0) as u8),
            palette.accent.gamma_multiply(0.18 * hover_t * how_on),
        );
    }

    ui.painter().rect(
        rect,
        CornerRadius::same(radius as u8),
        bg,
        Stroke::new(1.0, border_col),
        StrokeKind::Inside,
    );

    let knob_x = lerp(rect.left() + radius, rect.right() - radius, how_on);
    let knob_r = if motion.allow_microinteractions() {
        (radius - 4.0) + hover_t * 0.65
    } else {
        radius - 4.0
    };
    let stretch_x = if motion.allow_microinteractions() {
        press_t * 2.4
    } else {
        0.0
    };
    let knob_rect = egui::Rect::from_center_size(
        pos2(knob_x, rect.center().y),
        vec2((knob_r * 2.0) + stretch_x * 2.0, knob_r * 2.0),
    );
    let knob_color = lerp_color(
        lerp_color(palette.text_secondary, palette.text_primary, hover_t),
        Color32::WHITE,
        how_on,
    );
    ui.painter().rect_filled(
        knob_rect,
        CornerRadius::same(knob_r.ceil() as u8),
        knob_color,
    );

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Smooth animated Fluent progress bar supporting spring-smoothed determinate (`0..=1`)
/// with a subtle specular shimmer sweep, and eased indeterminate pulse.
pub fn fluent_progress_bar(
    ui: &mut Ui,
    palette: Palette,
    fraction: Option<f32>,
    fill_color: Color32,
) {
    let height = 7.0;
    let width = ui.available_width().max(80.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());

    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), palette.bg_elevated);

    let motion = current_motion_frame(ui.ctx());
    let allow_activity = motion.allow_activity_animations();

    match fraction {
        Some(f) => {
            let target = f.clamp(0.0, 1.0);
            let smooth = animate_scalar(ui.ctx(), response.id, 0x9001, target).clamp(0.0, 1.0);
            if smooth > 0.002 {
                let mut bar = rect;
                bar.max.x = rect.min.x + (rect.width() * smooth).max(height);
                ui.painter()
                    .rect_filled(bar, CornerRadius::same(4), fill_color);

                // Subtle moving light highlight while in progress (< 100%)
                if allow_activity && target > 0.01 && target < 0.995 {
                    let t = (ui.input(|i| i.time) as f32 * 0.75) % 1.0;
                    let shimmer_w = (bar.width() * 0.28).clamp(18.0, 72.0);
                    let sx = lerp(
                        bar.left() - shimmer_w,
                        bar.right(),
                        Easing::EaseInOutCubic.sample(t),
                    );
                    let shimmer = egui::Rect::from_min_max(
                        pos2(sx.max(bar.left()), bar.top()),
                        pos2((sx + shimmer_w).min(bar.right()), bar.bottom()),
                    );
                    if shimmer.width() > 2.0 {
                        ui.painter().rect_filled(
                            shimmer,
                            CornerRadius::same(4),
                            Color32::WHITE.gamma_multiply(0.24),
                        );
                    }
                    request_continuous_animation(ui.ctx());
                }
            }
        }
        None => {
            if !allow_activity {
                // Static calm bar when continuous activity animations are disabled
                let seg_w = rect.width() * 0.42;
                let bar = egui::Rect::from_center_size(rect.center(), vec2(seg_w, height));
                ui.painter().rect_filled(
                    bar,
                    CornerRadius::same(4),
                    fill_color.gamma_multiply(0.85),
                );
            } else {
                let raw_t = (ui.input(|i| i.time) as f32 * 0.78) % 1.0;
                let eased = Easing::FluentStandard.sample(raw_t);
                let seg_w = rect.width() * (0.24 + 0.14 * (raw_t * std::f32::consts::PI).sin());
                let start = rect.min.x - seg_w + (rect.width() + seg_w) * eased;
                let bar = egui::Rect::from_min_max(
                    pos2(start.max(rect.min.x), rect.min.y),
                    pos2((start + seg_w).min(rect.max.x), rect.max.y),
                );
                if bar.width() > 1.0 {
                    if motion.allow_card_shadows() {
                        ui.painter().rect_filled(
                            bar.expand(1.5),
                            CornerRadius::same(5),
                            fill_color.gamma_multiply(0.18),
                        );
                    }
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(4), fill_color);
                }
                request_continuous_animation(ui.ctx());
            }
        }
    }
}

/// Smooth breathing Fluent ring spinner (Windows 11 `ProgressRing`-inspired variable arc).
pub fn fluent_spinner(ui: &mut Ui, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let center = rect.center();
    let radius = size * 0.38;
    let stroke_w = (size * 0.13).clamp(1.6, 2.8);

    // Subtle background track ring
    ui.painter().circle_stroke(
        center,
        radius,
        Stroke::new(stroke_w * 0.85, color.gamma_multiply(0.16)),
    );

    let motion = current_motion_frame(ui.ctx());
    let allow_activity = motion.allow_activity_animations();
    let (start_ang, span) = if !allow_activity {
        (-std::f32::consts::FRAC_PI_2, 2.4)
    } else {
        let time = ui.input(|i| i.time) as f32;
        let breathe = 0.5 + 0.5 * (time * 2.6).sin();
        let arc_span = lerp(1.3, 3.6, breathe);
        let angle = time * 4.4 - arc_span * 0.35;
        (angle, arc_span)
    };

    const STEPS: usize = 16;
    let stroke = Stroke::new(stroke_w, color);
    let mut prev = {
        pos2(
            center.x + radius * start_ang.cos(),
            center.y + radius * start_ang.sin(),
        )
    };
    for i in 1..=STEPS {
        let a = start_ang + (i as f32 / STEPS as f32) * span;
        let next = pos2(center.x + radius * a.cos(), center.y + radius * a.sin());
        ui.painter().line_segment([prev, next], stroke);
        prev = next;
    }

    if allow_activity {
        request_continuous_animation(ui.ctx());
    }
}

/// Small pill-shaped segmented toggle button with smooth hover/active color interpolation
/// (used in Settings & History tabs).
pub fn animated_tab_pill(
    ui: &mut Ui,
    palette: Palette,
    label: &str,
    active: bool,
    min_height: f32,
) -> bool {
    let font_id = FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, Color32::PLACEHOLDER);
    let desired = vec2((galley.size().x + 24.0).max(40.0), min_height);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    let ctx = ui.ctx();
    let motion = current_motion_frame(ctx);
    let active_t = animate_scalar(
        ctx,
        response.id,
        0x7AB0_0001,
        if active { 1.0 } else { 0.0 },
    )
    .clamp(0.0, 1.0);
    let (hover_t, press_t) = animate_hover_and_press(
        ctx,
        response.id,
        response.hovered(),
        response.is_pointer_button_down_on(),
    );

    let scale = if motion.allow_microinteractions() {
        1.0 - press_t * 0.028
    } else {
        1.0
    };
    let draw_rect = if (scale - 1.0).abs() > 1e-4 {
        egui::Rect::from_center_size(rect.center(), rect.size() * scale)
    } else {
        rect
    };

    let bg_inactive = lerp_color(palette.bg_elevated, palette.bg_card_hover, hover_t);
    let bg = lerp_color(bg_inactive, palette.accent, active_t);
    let fg_inactive = lerp_color(palette.text_secondary, palette.text_primary, hover_t);
    let fg = lerp_color(fg_inactive, palette.accent_text, active_t);
    let border = lerp_color(
        lerp_color(palette.border, palette.accent.gamma_multiply(0.55), hover_t),
        Color32::TRANSPARENT,
        active_t,
    );

    if motion.allow_card_shadows() && active_t > 0.05 {
        ui.painter().rect_filled(
            draw_rect.expand(1.5 * active_t),
            CornerRadius::same(9),
            palette.accent.gamma_multiply(0.16 * active_t),
        );
    }

    ui.painter().rect(
        draw_rect,
        CornerRadius::same(8),
        bg,
        if border.a() > 0 {
            Stroke::new(1.0, border)
        } else {
            Stroke::NONE
        },
        StrokeKind::Inside,
    );
    let text_pos = pos2(
        draw_rect.center().x - galley.size().x * 0.5,
        draw_rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, galley, fg);

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}
