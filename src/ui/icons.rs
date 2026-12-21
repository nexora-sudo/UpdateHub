//! Crisp vector iconography painted directly onto `egui::Painter` so icons scale
//! razor-sharp at any Windows DPI without missing glyph boxes, plus the programmatic app icon.

use egui::{Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::f32::consts::TAU;

/// Semantic vector icon catalog used consistently across UpdateHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    BrandLogo,
    Overview,
    Applications,
    Updates,
    History,
    Settings,
    About,
    Search,
    Refresh,
    Download,
    CheckCircle,
    AlertTriangle,
    XCircle,
    Folder,
    Trash,
    EyeOff,
    Eye,
    Terminal,
    Shield,
    Sun,
    Moon,
    ArrowRight,
    Gauge,
}

/// Paints a vector icon centered inside `rect` using crisp anti-aliased strokes.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let stroke = Stroke::new((s * 0.1).clamp(1.3, 2.2), color);

    match icon {
        Icon::BrandLogo => {
            // Geometric electric-blue rounded emblem with dual sync arrows
            painter.rect_filled(rect, CornerRadius::same((s * 0.26) as u8), color);
            let inner_stroke = Stroke::new((s * 0.1).clamp(1.6, 2.6), Color32::WHITE);
            let r = s * 0.27;
            draw_arc(painter, c, r, -2.5, 0.3, inner_stroke);
            draw_arc(painter, c, r, 0.65, 3.45, inner_stroke);
            // Arrowheads
            let tip1 = pos2(c.x + r * 0.3_f32.cos(), c.y + r * 0.3_f32.sin());
            painter.line_segment([tip1, tip1 + vec2(-s * 0.13, -s * 0.04)], inner_stroke);
            painter.line_segment([tip1, tip1 + vec2(-s * 0.02, -s * 0.14)], inner_stroke);

            let tip2 = pos2(c.x + r * 3.45_f32.cos(), c.y + r * 3.45_f32.sin());
            painter.line_segment([tip2, tip2 + vec2(s * 0.13, s * 0.04)], inner_stroke);
            painter.line_segment([tip2, tip2 + vec2(s * 0.02, s * 0.14)], inner_stroke);
        }
        Icon::Overview => {
            let gap = s * 0.12;
            let cell = (s * 0.72 - gap) * 0.5;
            let ox = c.x - cell - gap * 0.5;
            let oy = c.y - cell - gap * 0.5;
            let cr = CornerRadius::same((s * 0.1).max(2.0) as u8);
            for (ix, iy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let r = Rect::from_min_size(
                    pos2(ox + ix as f32 * (cell + gap), oy + iy as f32 * (cell + gap)),
                    vec2(cell, cell),
                );
                painter.rect_stroke(r, cr, stroke, StrokeKind::Inside);
            }
        }
        Icon::Applications => {
            // Isometric package / app cube
            let r = s * 0.38;
            let top = pos2(c.x, c.y - r);
            let right = pos2(c.x + r * 0.88, c.y - r * 0.45);
            let bottom_right = pos2(c.x + r * 0.88, c.y + r * 0.45);
            let bottom = pos2(c.x, c.y + r);
            let bottom_left = pos2(c.x - r * 0.88, c.y + r * 0.45);
            let left = pos2(c.x - r * 0.88, c.y - r * 0.45);
            let mid = pos2(c.x, c.y + r * 0.02);

            painter.line_segment([top, right], stroke);
            painter.line_segment([right, bottom_right], stroke);
            painter.line_segment([bottom_right, bottom], stroke);
            painter.line_segment([bottom, bottom_left], stroke);
            painter.line_segment([bottom_left, left], stroke);
            painter.line_segment([left, top], stroke);
            painter.line_segment([left, mid], stroke);
            painter.line_segment([right, mid], stroke);
            painter.line_segment([mid, bottom], stroke);
        }
        Icon::Updates | Icon::Refresh => {
            let r = s * 0.34;
            draw_arc(painter, c, r, -2.55, 0.25, stroke);
            draw_arc(painter, c, r, 0.6, 3.4, stroke);
            let tip1 = pos2(c.x + r * 0.25_f32.cos(), c.y + r * 0.25_f32.sin());
            painter.line_segment([tip1, tip1 + vec2(-s * 0.16, -s * 0.04)], stroke);
            painter.line_segment([tip1, tip1 + vec2(-s * 0.02, -s * 0.17)], stroke);

            let tip2 = pos2(c.x + r * 3.4_f32.cos(), c.y + r * 3.4_f32.sin());
            painter.line_segment([tip2, tip2 + vec2(s * 0.16, s * 0.04)], stroke);
            painter.line_segment([tip2, tip2 + vec2(s * 0.02, s * 0.17)], stroke);
        }
        Icon::History => {
            let r = s * 0.36;
            painter.circle_stroke(c, r, stroke);
            painter.line_segment([c, pos2(c.x, c.y - r * 0.58)], stroke);
            painter.line_segment([c, pos2(c.x + r * 0.45, c.y + r * 0.22)], stroke);
        }
        Icon::Settings => {
            // 3 modern horizontal equalizer / slider tracks
            let half = s * 0.36;
            let rows = [
                (c.y - s * 0.24, c.x - s * 0.12),
                (c.y, c.x + s * 0.14),
                (c.y + s * 0.24, c.x - s * 0.04),
            ];
            for (y, knob_x) in rows {
                painter.line_segment([pos2(c.x - half, y), pos2(c.x + half, y)], stroke);
                painter.circle_filled(pos2(knob_x, y), s * 0.1, color);
            }
        }
        Icon::About => {
            let r = s * 0.37;
            painter.circle_stroke(c, r, stroke);
            painter.circle_filled(pos2(c.x, c.y - r * 0.36), s * 0.075, color);
            painter.line_segment(
                [pos2(c.x, c.y - r * 0.06), pos2(c.x, c.y + r * 0.45)],
                stroke,
            );
        }
        Icon::Search => {
            let r = s * 0.26;
            let lens_c = pos2(c.x - s * 0.07, c.y - s * 0.07);
            painter.circle_stroke(lens_c, r, stroke);
            let start = lens_c + vec2(r * 0.72, r * 0.72);
            let end = c + vec2(s * 0.36, s * 0.36);
            painter.line_segment([start, end], stroke);
        }
        Icon::Download => {
            let top = pos2(c.x, c.y - s * 0.34);
            let tip = pos2(c.x, c.y + s * 0.16);
            painter.line_segment([top, tip], stroke);
            painter.line_segment([tip, tip + vec2(-s * 0.2, -s * 0.2)], stroke);
            painter.line_segment([tip, tip + vec2(s * 0.2, -s * 0.2)], stroke);
            let y = c.y + s * 0.34;
            painter.line_segment([pos2(c.x - s * 0.32, y), pos2(c.x + s * 0.32, y)], stroke);
        }
        Icon::CheckCircle => {
            let r = s * 0.38;
            painter.circle_stroke(c, r, stroke);
            let p1 = pos2(c.x - r * 0.42, c.y + r * 0.04);
            let p2 = pos2(c.x - r * 0.1, c.y + r * 0.35);
            let p3 = pos2(c.x + r * 0.46, c.y - r * 0.28);
            painter.line_segment([p1, p2], stroke);
            painter.line_segment([p2, p3], stroke);
        }
        Icon::AlertTriangle => {
            let top = pos2(c.x, c.y - s * 0.36);
            let bl = pos2(c.x - s * 0.38, c.y + s * 0.32);
            let br = pos2(c.x + s * 0.38, c.y + s * 0.32);
            painter.line_segment([top, br], stroke);
            painter.line_segment([br, bl], stroke);
            painter.line_segment([bl, top], stroke);
            painter.line_segment([pos2(c.x, c.y - s * 0.1), pos2(c.x, c.y + s * 0.1)], stroke);
            painter.circle_filled(pos2(c.x, c.y + s * 0.21), s * 0.055, color);
        }
        Icon::XCircle => {
            let r = s * 0.38;
            painter.circle_stroke(c, r, stroke);
            let d = r * 0.42;
            painter.line_segment([pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d)], stroke);
            painter.line_segment([pos2(c.x + d, c.y - d), pos2(c.x - d, c.y + d)], stroke);
        }
        Icon::Folder => {
            let body = Rect::from_min_max(
                pos2(c.x - s * 0.38, c.y - s * 0.18),
                pos2(c.x + s * 0.38, c.y + s * 0.32),
            );
            painter.rect_stroke(body, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment(
                [
                    pos2(c.x - s * 0.36, c.y - s * 0.18),
                    pos2(c.x - s * 0.28, c.y - s * 0.32),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.28, c.y - s * 0.32),
                    pos2(c.x - s * 0.02, c.y - s * 0.32),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.02, c.y - s * 0.32),
                    pos2(c.x + s * 0.06, c.y - s * 0.18),
                ],
                stroke,
            );
        }
        Icon::Trash => {
            painter.line_segment(
                [
                    pos2(c.x - s * 0.34, c.y - s * 0.22),
                    pos2(c.x + s * 0.34, c.y - s * 0.22),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x - s * 0.14, c.y - s * 0.34),
                    pos2(c.x + s * 0.14, c.y - s * 0.34),
                ],
                stroke,
            );
            let bin = Rect::from_min_max(
                pos2(c.x - s * 0.26, c.y - s * 0.22),
                pos2(c.x + s * 0.26, c.y + s * 0.34),
            );
            painter.rect_stroke(bin, CornerRadius::same(2), stroke, StrokeKind::Inside);
            painter.line_segment(
                [
                    pos2(c.x - s * 0.09, c.y - s * 0.08),
                    pos2(c.x - s * 0.09, c.y + s * 0.2),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(c.x + s * 0.09, c.y - s * 0.08),
                    pos2(c.x + s * 0.09, c.y + s * 0.2),
                ],
                stroke,
            );
        }
        Icon::Eye | Icon::EyeOff => {
            let rx = s * 0.38;
            let ry = s * 0.2;
            const EYE_STEPS: usize = 8;
            let mut prev_top = pos2(c.x - rx, c.y);
            let mut prev_bot = prev_top;
            for i in 1..=EYE_STEPS {
                let t = i as f32 / EYE_STEPS as f32;
                let x = c.x - rx + 2.0 * rx * t;
                let dy = ry * (t * std::f32::consts::PI).sin();
                let next_top = pos2(x, c.y - dy);
                let next_bot = pos2(x, c.y + dy);
                painter.line_segment([prev_top, next_top], stroke);
                painter.line_segment([prev_bot, next_bot], stroke);
                prev_top = next_top;
                prev_bot = next_bot;
            }
            painter.circle_filled(c, s * 0.1, color);
            if icon == Icon::EyeOff {
                painter.line_segment(
                    [
                        pos2(c.x - s * 0.34, c.y + s * 0.3),
                        pos2(c.x + s * 0.34, c.y - s * 0.3),
                    ],
                    stroke,
                );
            }
        }
        Icon::Terminal => {
            let box_r = Rect::from_center_size(c, vec2(s * 0.78, s * 0.62));
            painter.rect_stroke(box_r, CornerRadius::same(3), stroke, StrokeKind::Inside);
            let p1 = pos2(c.x - s * 0.22, c.y - s * 0.12);
            let p2 = pos2(c.x - s * 0.06, c.y);
            let p3 = pos2(c.x - s * 0.22, c.y + s * 0.12);
            painter.line_segment([p1, p2], stroke);
            painter.line_segment([p2, p3], stroke);
            painter.line_segment(
                [
                    pos2(c.x + s * 0.04, c.y + s * 0.12),
                    pos2(c.x + s * 0.24, c.y + s * 0.12),
                ],
                stroke,
            );
        }
        Icon::Shield => {
            let top = pos2(c.x, c.y - s * 0.38);
            let tr = pos2(c.x + s * 0.32, c.y - s * 0.24);
            let mr = pos2(c.x + s * 0.28, c.y + s * 0.08);
            let bot = pos2(c.x, c.y + s * 0.38);
            let ml = pos2(c.x - s * 0.28, c.y + s * 0.08);
            let tl = pos2(c.x - s * 0.32, c.y - s * 0.24);
            for (a, b) in [
                (top, tr),
                (tr, mr),
                (mr, bot),
                (bot, ml),
                (ml, tl),
                (tl, top),
            ] {
                painter.line_segment([a, b], stroke);
            }
        }
        Icon::Sun => {
            let r = s * 0.18;
            painter.circle_stroke(c, r, stroke);
            for i in 0..8 {
                let ang = (i as f32 / 8.0) * TAU;
                let dir = vec2(ang.cos(), ang.sin());
                painter.line_segment([c + dir * (s * 0.27), c + dir * (s * 0.39)], stroke);
            }
        }
        Icon::Moon => {
            draw_arc(painter, c, s * 0.32, 0.7, 5.2, stroke);
            draw_arc(
                painter,
                pos2(c.x + s * 0.14, c.y - s * 0.08),
                s * 0.24,
                1.2,
                4.5,
                stroke,
            );
        }
        Icon::ArrowRight => {
            let left = pos2(c.x - s * 0.3, c.y);
            let right = pos2(c.x + s * 0.3, c.y);
            painter.line_segment([left, right], stroke);
            painter.line_segment([right, right + vec2(-s * 0.18, -s * 0.18)], stroke);
            painter.line_segment([right, right + vec2(-s * 0.18, s * 0.18)], stroke);
        }
        Icon::Gauge => {
            let r = s * 0.38;
            let dial_center = pos2(c.x, c.y + s * 0.08);
            draw_arc(
                painter,
                dial_center,
                r,
                std::f32::consts::PI * 0.92,
                std::f32::consts::PI * 2.08,
                stroke,
            );
            let needle_ang = -std::f32::consts::FRAC_PI_4;
            let needle_tip = pos2(
                dial_center.x + r * 0.68 * needle_ang.cos(),
                dial_center.y + r * 0.68 * needle_ang.sin(),
            );
            painter.line_segment([dial_center, needle_tip], stroke);
            painter.circle_filled(dial_center, s * 0.09, color);
        }
    }
}

/// Allocates a square widget space and paints an icon.
pub fn show_icon(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint_icon(ui.painter(), rect, icon, color);
}

fn draw_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start: f32,
    end: f32,
    stroke: Stroke,
) {
    const STEPS: usize = 16;
    let mut prev = pos2(
        center.x + radius * start.cos(),
        center.y + radius * start.sin(),
    );
    for i in 1..=STEPS {
        let t = i as f32 / STEPS as f32;
        let a = start + (end - start) * t;
        let next = pos2(center.x + radius * a.cos(), center.y + radius * a.sin());
        painter.line_segment([prev, next], stroke);
        prev = next;
    }
}

/// Embedded official UpdateHub PNG icon bytes (256×256 RGBA with transparent corners).
const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");

/// Uploads an already-decoded [`egui::IconData`] image as a cached GPU texture,
/// avoiding redundant PNG decompression during startup.
pub fn load_brand_logo_texture_from_icon(
    ctx: &egui::Context,
    icon_data: &egui::IconData,
) -> Option<egui::TextureHandle> {
    if icon_data.width <= 1 || icon_data.height <= 1 {
        return None;
    }
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [icon_data.width as usize, icon_data.height as usize],
        &icon_data.rgba,
    );
    Some(ctx.load_texture(
        "updatehub_brand_logo",
        color_image,
        egui::TextureOptions::LINEAR,
    ))
}

/// Loads the embedded UpdateHub icon as a cached GPU texture for the Sidebar and About hero.
pub fn load_brand_logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let icon = generate_window_icon();
    load_brand_logo_texture_from_icon(ctx, &icon)
}

/// Decodes the embedded UpdateHub PNG icon into `egui::IconData` for the native window & taskbar.
pub fn generate_window_icon() -> egui::IconData {
    if let Ok(img) = image::load_from_memory(APP_ICON_PNG) {
        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        return egui::IconData {
            rgba: rgba.into_raw(),
            width,
            height,
        };
    }

    egui::IconData {
        rgba: vec![0; 4],
        width: 1,
        height: 1,
    }
}
