//! Fixed Fluent Design sidebar with instant page navigation, live updates badge,
//! real UpdateHub brand icon, and anchored UpdateHub version & theme footer.

use crate::self_update::SelfUpdateChannel;
use crate::ui::icons::{Icon, paint_icon};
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
}

/// Renders the fixed left navigation sidebar.
#[allow(clippy::too_many_arguments)]
pub fn show_sidebar(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    brand_logo: Option<&TextureHandle>,
    current_page: &mut NavPage,
    pending_updates_count: usize,
    self_update_channel: SelfUpdateChannel,
    self_update_version: Option<&str>,
    is_scanning: bool,
) -> SidebarOutput {
    let mut toggle_theme = false;

    // Brand Header
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if let Some(tex) = brand_logo {
            ui.add(egui::Image::new(tex).fit_to_exact_size(vec2(36.0, 36.0)));
        } else {
            let (logo_rect, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
            paint_icon(ui.painter(), logo_rect, Icon::BrandLogo, palette.accent);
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

    // Navigation Items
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
        if sidebar_nav_item(ui, palette, page.icon(), page.label(i18n), active, badge) {
            *current_page = page;
        }
        ui.add_space(3.0);
    }

    // Bottom-anchored compact UpdateHub Version & Quick Theme Toggle Card
    let footer_spacer = (ui.available_height() - 102.0).max(12.0);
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
                let (dot_rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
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

            ui.add_space(8.0);
            let (theme_rect, theme_resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
            let hover_bg = if theme_resp.hovered() {
                palette.bg_card_hover
            } else {
                palette.bg_elevated
            };
            ui.painter().rect(
                theme_rect,
                CornerRadius::same(7),
                hover_bg,
                Stroke::new(1.0, palette.border),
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
            let icon_rect = egui::Rect::from_center_size(
                pos2(theme_rect.left() + 18.0, theme_rect.center().y),
                vec2(14.0, 14.0),
            );
            paint_icon(ui.painter(), icon_rect, icon, palette.text_secondary);
            ui.painter().text(
                pos2(theme_rect.left() + 34.0, theme_rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(12.0),
                palette.text_primary,
            );

            if theme_resp.clicked() {
                toggle_theme = true;
            }
        });

    SidebarOutput { toggle_theme }
}

fn sidebar_nav_item(
    ui: &mut Ui,
    palette: Palette,
    icon: Icon,
    label: &str,
    active: bool,
    badge: Option<(String, Color32)>,
) -> bool {
    let desired = vec2(ui.available_width(), 38.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let anim = ui
        .ctx()
        .animate_bool_responsive(response.id.with("sel"), active);

    let fill = if active {
        palette.bg_card
    } else if response.hovered() {
        palette.bg_card.gamma_multiply(0.65)
    } else {
        Color32::TRANSPARENT
    };

    let stroke = if active {
        Stroke::new(1.0, palette.border)
    } else {
        Stroke::NONE
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(9),
        fill,
        stroke,
        StrokeKind::Inside,
    );

    // Fluent Windows 11 active left accent indicator pill
    if anim > 0.02 {
        let pill_h = 18.0 * anim;
        let pill_rect = egui::Rect::from_center_size(
            pos2(rect.left() + 3.0, rect.center().y),
            vec2(3.2, pill_h),
        );
        ui.painter()
            .rect_filled(pill_rect, CornerRadius::same(2), palette.accent);
    }

    let icon_color = if active {
        palette.accent
    } else if response.hovered() {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    let text_color = if active || response.hovered() {
        palette.text_primary
    } else {
        palette.text_secondary
    };

    let icon_rect =
        egui::Rect::from_center_size(pos2(rect.left() + 24.0, rect.center().y), vec2(17.0, 17.0));
    paint_icon(ui.painter(), icon_rect, icon, icon_color);

    ui.painter().text(
        pos2(rect.left() + 44.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.5),
        text_color,
    );

    if let Some((badge_text, badge_color)) = badge {
        let galley = ui.painter().layout_no_wrap(
            badge_text.clone(),
            egui::FontId::proportional(10.5),
            Color32::WHITE,
        );
        let badge_w = (galley.size().x + 12.0).max(22.0);
        let badge_rect = egui::Rect::from_center_size(
            pos2(rect.right() - badge_w * 0.5 - 10.0, rect.center().y),
            vec2(badge_w, 20.0),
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

    response.clicked()
}
