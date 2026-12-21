//! Fixed Fluent Design sidebar with spring-gliding active indicator pill, smooth hover/press
//! navigation items, animated status pulse dot, live badges, and quick theme switcher.

use crate::core::models::PerformanceMode;
use crate::self_update::SelfUpdateChannel;
use crate::ui::icons::{Icon, paint_icon};
use crate::ui::motion::{
    AnimationManager, animate_badge_pop, animate_hover, animate_hover_and_press, animate_scalar,
    current_motion_frame, lerp, lerp_color, request_continuous_animation,
};
use crate::ui::theme::Palette;
use crate::utils::i18n::I18n;
use egui::{
    Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, StrokeKind, TextureHandle, Ui,
    pos2, vec2,
};

/// Top-level pages accessible from the fixed sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavPage {
    Overview,
    Applications,
    Updates,
    History,
    Settings,
    About,
}

impl NavPage {
    pub const ALL: [Self; 6] = [
        Self::Overview,
        Self::Applications,
        Self::Updates,
        Self::History,
        Self::Settings,
        Self::About,
    ];

    pub fn label(self, i18n: I18n) -> &'static str {
        match self {
            Self::Overview => i18n.nav_overview(),
            Self::Applications => i18n.nav_applications(),
            Self::Updates => i18n.nav_updates(),
            Self::History => i18n.nav_history(),
            Self::Settings => i18n.nav_settings(),
            Self::About => i18n.nav_about(),
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Overview => Icon::Overview,
            Self::Applications => Icon::Applications,
            Self::Updates => Icon::Updates,
            Self::History => Icon::History,
            Self::Settings => Icon::Settings,
            Self::About => Icon::About,
        }
    }
}

/// Actions returned by the sidebar footer controls.
pub struct SidebarOutput {
    pub toggle_theme: bool,
    pub open_performance_settings: bool,
}

/// Renders the fixed left navigation sidebar with fluid spring-driven active indicator.
#[allow(clippy::too_many_arguments)]
pub fn show_sidebar(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    motion: &mut AnimationManager,
    brand_logo: Option<&TextureHandle>,
    current_page: &mut NavPage,
    pending_updates_count: usize,
    self_update_channel: SelfUpdateChannel,
    self_update_version: Option<&str>,
    is_scanning: bool,
    performance_mode: PerformanceMode,
) -> SidebarOutput {
    let mut toggle_theme = false;
    let mut open_performance_settings = false;
    let allow_micro = motion.effective_microinteractions();
    let allow_shadows = motion.effective_card_shadows();

    // Brand Header
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let (logo_rect, logo_resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
        let logo_hover = animate_hover(ui.ctx(), logo_resp.id, logo_resp.hovered());
        let logo_scale = if allow_micro {
            1.0 + logo_hover * 0.06
        } else {
            1.0
        };
        let logo_draw_rect =
            egui::Rect::from_center_size(logo_rect.center(), logo_rect.size() * logo_scale);
        if allow_shadows && logo_hover > 0.04 {
            ui.painter().circle_filled(
                logo_rect.center(),
                20.0,
                palette.accent.gamma_multiply(0.14 * logo_hover),
            );
        }
        if let Some(tex) = brand_logo {
            ui.painter().image(
                tex.id(),
                logo_draw_rect,
                egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            paint_icon(
                ui.painter(),
                logo_draw_rect,
                Icon::BrandLogo,
                palette.accent,
            );
        }
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                RichText::new(crate::APP_NAME)
                    .size(16.5)
                    .strong()
                    .color(palette.text_primary),
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new(format!("v{}", crate::APP_VERSION))
                        .size(11.0)
                        .color(palette.text_muted),
                );
                if self_update_channel.is_experimental() {
                    Frame::new()
                        .fill(palette.warning_subtle)
                        .stroke(Stroke::new(1.0, palette.warning.gamma_multiply(0.45)))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(5, 1))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(i18n.channel_experimental_badge())
                                    .size(9.5)
                                    .strong()
                                    .color(palette.warning),
                            );
                        });
                }
            });
        });
    });

    ui.add_space(18.0);

    // Navigation Items — track active row rect so the Fluent left indicator glides smoothly between items
    let mut active_item_rect: Option<egui::Rect> = None;
    for page in NavPage::ALL {
        let active = *current_page == page;
        let badge = if page == NavPage::Updates && pending_updates_count > 0 {
            let label = if pending_updates_count > 99 {
                "99+".to_string()
            } else {
                pending_updates_count.to_string()
            };
            Some((label, palette.accent))
        } else if page == NavPage::About
            && let Some(ver) = self_update_version
        {
            let col = if self_update_channel.is_experimental() {
                palette.warning
            } else {
                palette.success
            };
            Some((format!("v{ver}"), col))
        } else {
            None
        };
        let (clicked, item_rect) =
            sidebar_nav_item(ui, palette, page.icon(), page.label(i18n), active, badge);
        if clicked {
            *current_page = page;
            motion.pulse_ambient();
            active_item_rect = Some(item_rect);
        } else if active {
            active_item_rect = Some(item_rect);
        }
        ui.add_space(3.0);
    }

    // Fluidly gliding Windows 11 active left accent indicator pill with subtle glow
    if let Some(target_rect) = active_item_rect {
        let smooth_y = motion.update_sidebar_indicator(target_rect.center().y);
        let velocity_stretch = if allow_micro {
            (motion.sidebar_indicator_y.velocity.abs() * 0.008).min(8.0)
        } else {
            0.0
        };
        let pill_h = 18.0 + velocity_stretch;
        let pill_rect = egui::Rect::from_center_size(
            pos2(target_rect.left() + 3.0, smooth_y),
            vec2(3.2, pill_h),
        );
        if allow_shadows {
            ui.painter().rect_filled(
                pill_rect.expand(2.5),
                CornerRadius::same(4),
                palette.accent.gamma_multiply(0.24),
            );
        }
        ui.painter()
            .rect_filled(pill_rect, CornerRadius::same(2), palette.accent);
    }

    // Bottom-anchored compact UpdateHub Version, Active Performance Mode & Quick Theme Toggle Card
    let footer_spacer = (ui.available_height() - 134.0).max(12.0);
    ui.add_space(footer_spacer);
    Frame::new()
        .fill(palette.bg_card)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let dot_color = if is_scanning {
                    palette.accent
                } else if self_update_channel.is_experimental() {
                    palette.warning
                } else {
                    palette.success
                };
                let (dot_rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());

                // Concentric breathing ripple when actively scanning
                if is_scanning {
                    let frame = current_motion_frame(ui.ctx());
                    if frame.allow_activity_animations() {
                        let phase = (ui.input(|i| i.time) as f32 * 1.4) % 1.0;
                        let ripple_r = lerp(4.0, 8.5, phase);
                        let ripple_alpha = (1.0 - phase) * 0.45;
                        ui.painter().circle_stroke(
                            dot_rect.center(),
                            ripple_r,
                            Stroke::new(1.4, dot_color.gamma_multiply(ripple_alpha)),
                        );
                        request_continuous_animation(ui.ctx());
                    }
                }
                ui.painter()
                    .circle_filled(dot_rect.center(), 4.2, dot_color);

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        RichText::new(crate::APP_NAME)
                            .size(11.5)
                            .strong()
                            .color(palette.text_primary),
                    );
                    let sub = if is_scanning {
                        i18n.checking().to_string()
                    } else {
                        format!(
                            "v{} • {}",
                            crate::APP_VERSION,
                            self_update_channel.display_label(i18n)
                        )
                    };
                    ui.label(RichText::new(sub).size(11.0).color(palette.text_secondary));
                });
            });

            // Discreet active performance mode indicator (clickable shortcut to Settings)
            ui.add_space(7.0);
            let (perf_rect, perf_resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
            let (perf_hover, _) = animate_hover_and_press(
                ui.ctx(),
                perf_resp.id,
                perf_resp.hovered(),
                perf_resp.is_pointer_button_down_on(),
            );
            let (mode_fg, mode_bg) = match performance_mode {
                PerformanceMode::Full => (palette.accent, palette.accent_subtle),
                PerformanceMode::Balanced => (palette.success, palette.success_subtle),
                PerformanceMode::Performance => (palette.success, palette.success_subtle),
                PerformanceMode::Custom => (palette.warning, palette.warning_subtle),
            };
            let perf_bg = lerp_color(palette.bg_input, palette.bg_elevated, perf_hover);
            let perf_border = lerp_color(palette.divider, mode_fg.gamma_multiply(0.5), perf_hover);
            ui.painter().rect(
                perf_rect,
                CornerRadius::same(6),
                perf_bg,
                Stroke::new(1.0, perf_border),
                StrokeKind::Inside,
            );
            let gauge_rect = egui::Rect::from_center_size(
                pos2(perf_rect.left() + 14.0, perf_rect.center().y),
                vec2(12.0, 12.0),
            );
            paint_icon(ui.painter(), gauge_rect, Icon::Gauge, mode_fg);
            ui.painter().text(
                pos2(perf_rect.left() + 25.0, perf_rect.center().y),
                egui::Align2::LEFT_CENTER,
                i18n.perf_mode_label(),
                egui::FontId::proportional(10.5),
                palette.text_muted,
            );
            let mode_text = performance_mode.label(i18n);
            let mode_galley = ui.painter().layout_no_wrap(
                mode_text.to_string(),
                egui::FontId::proportional(10.0),
                mode_fg,
            );
            let chip_w = mode_galley.size().x + 10.0;
            let chip_rect = egui::Rect::from_center_size(
                pos2(perf_rect.right() - chip_w * 0.5 - 4.0, perf_rect.center().y),
                vec2(chip_w, 16.0),
            );
            ui.painter()
                .rect_filled(chip_rect, CornerRadius::same(8), mode_bg);
            ui.painter().galley(
                pos2(
                    chip_rect.center().x - mode_galley.size().x * 0.5,
                    chip_rect.center().y - mode_galley.size().y * 0.5,
                ),
                mode_galley,
                mode_fg,
            );
            if perf_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if perf_resp.clicked() {
                open_performance_settings = true;
            }

            ui.add_space(7.0);
            let (theme_rect, theme_resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
            let (theme_hover, theme_press) = animate_hover_and_press(
                ui.ctx(),
                theme_resp.id,
                theme_resp.hovered(),
                theme_resp.is_pointer_button_down_on(),
            );
            let draw_rect = if allow_micro && theme_press > 0.01 {
                egui::Rect::from_center_size(
                    theme_rect.center(),
                    theme_rect.size() * (1.0 - theme_press * 0.025),
                )
            } else {
                theme_rect
            };
            let hover_bg = lerp_color(palette.bg_elevated, palette.bg_card_hover, theme_hover);
            let hover_border = lerp_color(
                palette.border,
                palette.accent.gamma_multiply(0.55),
                theme_hover,
            );
            ui.painter().rect(
                draw_rect,
                CornerRadius::same(7),
                hover_bg,
                Stroke::new(1.0, hover_border),
                StrokeKind::Inside,
            );

            let icon = if palette.is_dark {
                Icon::Sun
            } else {
                Icon::Moon
            };
            let label = if palette.is_dark {
                i18n.theme_light()
            } else {
                i18n.theme_dark()
            };
            let icon_size = if allow_micro {
                14.0 * (1.0 + theme_hover * 0.12)
            } else {
                14.0
            };
            let icon_rect = egui::Rect::from_center_size(
                pos2(draw_rect.left() + 18.0, draw_rect.center().y),
                vec2(icon_size, icon_size),
            );
            let icon_tint = lerp_color(palette.text_secondary, palette.accent, theme_hover * 0.75);
            paint_icon(ui.painter(), icon_rect, icon, icon_tint);
            ui.painter().text(
                pos2(draw_rect.left() + 34.0, draw_rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(12.0),
                palette.text_primary,
            );

            if theme_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if theme_resp.clicked() {
                toggle_theme = true;
                motion.pulse_ambient();
            }
        });

    SidebarOutput {
        toggle_theme,
        open_performance_settings,
    }
}

fn sidebar_nav_item(
    ui: &mut Ui,
    palette: Palette,
    icon: Icon,
    label: &str,
    active: bool,
    badge: Option<(String, Color32)>,
) -> (bool, egui::Rect) {
    let desired = vec2(ui.available_width(), 38.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    let ctx = ui.ctx();
    let motion = current_motion_frame(ctx);
    let allow_micro = motion.allow_microinteractions();
    let sel_t = animate_scalar(
        ctx,
        response.id,
        0x51DE_0001,
        if active { 1.0 } else { 0.0 },
    )
    .clamp(0.0, 1.0);
    let (hover_t, press_t) = animate_hover_and_press(
        ctx,
        response.id,
        response.hovered(),
        response.is_pointer_button_down_on(),
    );

    let hover_fill = lerp_color(
        Color32::TRANSPARENT,
        palette.bg_card.gamma_multiply(0.75),
        hover_t,
    );
    let fill = lerp_color(hover_fill, palette.bg_card, sel_t);
    let border_col = lerp_color(
        palette.border.gamma_multiply(0.35 * hover_t),
        palette.border,
        sel_t,
    );

    let draw_rect = if allow_micro && press_t > 0.01 {
        egui::Rect::from_center_size(rect.center(), rect.size() * (1.0 - press_t * 0.018))
    } else {
        rect
    };

    ui.painter().rect(
        draw_rect,
        CornerRadius::same(9),
        fill,
        if border_col.a() > 0 {
            Stroke::new(1.0, border_col)
        } else {
            Stroke::NONE
        },
        StrokeKind::Inside,
    );

    let icon_color = lerp_color(
        lerp_color(palette.text_secondary, palette.text_primary, hover_t),
        palette.accent,
        sel_t,
    );
    let text_color = lerp_color(
        palette.text_secondary,
        palette.text_primary,
        hover_t.max(sel_t),
    );

    let icon_nudge_x = if allow_micro { hover_t * 1.5 } else { 0.0 };
    let icon_scale = if allow_micro {
        1.0 + hover_t * 0.06 - press_t * 0.06
    } else {
        1.0
    };
    let icon_rect = egui::Rect::from_center_size(
        pos2(draw_rect.left() + 24.0 + icon_nudge_x, draw_rect.center().y),
        vec2(17.0 * icon_scale, 17.0 * icon_scale),
    );
    paint_icon(ui.painter(), icon_rect, icon, icon_color);

    ui.painter().text(
        pos2(
            draw_rect.left() + 44.0 + icon_nudge_x * 0.5,
            draw_rect.center().y,
        ),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.5),
        text_color,
    );

    if let Some((badge_text, badge_color)) = badge {
        let pop = animate_badge_pop(ctx, response.id.with("badge"), &badge_text);
        let badge_scale = lerp(0.86, 1.0, pop);
        let galley = ui.painter().layout_no_wrap(
            badge_text,
            egui::FontId::proportional(10.5),
            Color32::WHITE,
        );
        let badge_w = ((galley.size().x + 12.0).max(22.0)) * badge_scale;
        let badge_h = 20.0 * badge_scale;
        let badge_rect = egui::Rect::from_center_size(
            pos2(
                draw_rect.right() - badge_w * 0.5 - 10.0,
                draw_rect.center().y,
            ),
            vec2(badge_w, badge_h),
        );
        ui.painter()
            .rect_filled(badge_rect, CornerRadius::same(10), badge_color);
        ui.painter().galley(
            pos2(
                badge_rect.center().x - galley.size().x * 0.5,
                badge_rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            Color32::WHITE,
        );
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    (response.clicked(), rect)
}
