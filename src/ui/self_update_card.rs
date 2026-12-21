//! Dedicated Fluent UI card and popup modal ("telinha") for UpdateHub's standalone self-updater.
//!
//! Renders current & available versions without table headers ("Informação"/"Valor"),
//! clearly identifies whether the release is Stable (`Estável`) or Experimental (`Experimental`),
//! displays the structured `UPDATE LOG`, and manages download progress, SHA-256 verification,
//! and restart actions.

use crate::self_update::{SelfUpdateChannel, SelfUpdateRelease, SelfUpdateState};
use crate::ui::components::badges::{pill_badge, version_pill};
use crate::ui::components::cards::{alert_banner, card_frame};
use crate::ui::components::controls::{
    fluent_progress_bar, fluent_spinner, primary_button, secondary_button,
};
use crate::ui::dashboard::format_local_datetime;
use crate::ui::icons::{Icon, paint_icon};
use crate::ui::motion::{PresenceController, current_motion_frame, scale_around};
use crate::ui::theme::Palette;
use crate::utils::i18n::I18n;
use egui::{
    Align2, Area, Color32, CornerRadius, Frame, Key, Margin, OpenUrl, Order, RichText, ScrollArea,
    Sense, Shadow, Stroke, TextureHandle, Ui, Vec2, vec2,
};
use std::path::PathBuf;

/// Actions emitted by user interactions inside the UpdateHub self-updater card or popup modal.
#[derive(Default)]
pub struct SelfUpdateCardActions {
    pub check_now: bool,
    pub simulate_update: bool,
    pub download_and_install: Option<SelfUpdateRelease>,
    pub apply_and_restart: Option<PathBuf>,
    pub close_modal: bool,
}

pub fn show_self_update_card(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    channel: SelfUpdateChannel,
    repo: &str,
    state: &SelfUpdateState,
) -> SelfUpdateCardActions {
    let mut actions = SelfUpdateCardActions::default();

    card_frame(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());

        // Card header: title + channel pill + Check Now / Simulate CTAs
        egui::Sides::new().shrink_left().spacing(12.0).show(
            ui,
            |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(i18n.self_update_title())
                                .size(16.5)
                                .strong()
                                .color(palette.text_primary),
                        );
                        channel_badge(ui, palette, i18n, channel.is_experimental());
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(i18n.self_update_subtitle())
                                .size(12.5)
                                .color(palette.text_secondary),
                        )
                        .wrap(),
                    );
                });
            },
            |ui| {
                // RTL order inside Sides right slot: primary Check button farthest right,
                // optional Simulate button to its left, spinner leftmost.
                ui.horizontal(|ui| {
                    if secondary_button(ui, palette, i18n.self_update_check_now(), !state.is_busy())
                        .clicked()
                    {
                        actions.check_now = true;
                    }
                    if channel.is_experimental()
                        && secondary_button(
                            ui,
                            palette,
                            i18n.self_update_simulate(),
                            !state.is_busy(),
                        )
                        .clicked()
                    {
                        actions.simulate_update = true;
                    }
                    if state.is_busy() {
                        fluent_spinner(ui, 16.0, palette.accent);
                    }
                });
            },
        );

        ui.add_space(14.0);

        render_version_block(ui, palette, i18n, state.available_release());

        if let Some(release) = state.available_release() {
            render_update_log_block(
                ui,
                palette,
                i18n,
                release,
                "self_update_card_changelog",
                155.0,
            );
        }

        ui.add_space(14.0);
        render_state_footer(ui, palette, i18n, repo, state, &mut actions, false);
    });

    actions
}

/// Renders a sleek, centered Fluent popup modal ("telinha") when an UpdateHub release is available,
/// with smooth entrance & dismissal fade + scale animation, showing the current vs new version,
/// whether it is Experimental or Stable, the `UPDATE LOG`, and install/progress/dismiss actions.
#[allow(clippy::too_many_arguments)]
pub fn show_self_update_modal(
    ctx: &egui::Context,
    palette: Palette,
    i18n: I18n,
    presence: &PresenceController,
    brand_logo: Option<&TextureHandle>,
    _channel: SelfUpdateChannel,
    repo: &str,
    state: &SelfUpdateState,
) -> SelfUpdateCardActions {
    let mut actions = SelfUpdateCardActions::default();

    let Some(release) = state.available_release() else {
        return actions;
    };

    let opacity = presence.opacity();
    if opacity <= 0.001 {
        return actions;
    }

    if !state.is_busy() && ctx.input(|i| i.key_pressed(Key::Escape)) {
        actions.close_modal = true;
    }

    let screen_rect = ctx.content_rect();

    // Soft dimmed backdrop with smooth fade preventing background clicks while open
    Area::new(egui::Id::unique("updatehub_self_update_backdrop"))
        .order(Order::Middle)
        .fixed_pos(screen_rect.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen_rect.size(), Sense::click());
            let base_alpha = if palette.is_dark { 155.0 } else { 95.0 };
            let dim = Color32::from_black_alpha((base_alpha * opacity).round() as u8);
            ui.painter().rect_filled(rect, CornerRadius::ZERO, dim);
            if !state.is_busy() && resp.clicked() {
                actions.close_modal = true;
            }
        });

    let is_experimental_release = release.is_prerelease;
    let modal_width = (screen_rect.width() - 64.0).clamp(380.0, 520.0);
    let allow_shadows = current_motion_frame(ctx).allow_card_shadows();

    let area_resp = Area::new(egui::Id::unique("updatehub_self_update_modal"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.multiply_opacity(opacity);
            let shadow = if allow_shadows {
                Shadow {
                    offset: [0, 12],
                    blur: 32,
                    spread: 2,
                    color: Color32::from_black_alpha(
                        ((if palette.is_dark { 150.0 } else { 55.0 }) * opacity).round() as u8,
                    ),
                }
            } else {
                Shadow::NONE
            };

            Frame::new()
                .fill(palette.bg_card)
                .stroke(Stroke::new(
                    1.0,
                    if is_experimental_release {
                        palette.warning.gamma_multiply(0.55)
                    } else {
                        palette.accent.gamma_multiply(0.45)
                    },
                ))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(22))
                .shadow(shadow)
                .show(ui, |ui| {
                    ui.set_width(modal_width);

                    // Modal Header: Brand icon + Title + Stable/Experimental badge + Close button
                    egui::Sides::new().shrink_left().spacing(12.0).show(
                        ui,
                        |ui| {
                            ui.horizontal(|ui| {
                                if let Some(tex) = brand_logo {
                                    ui.add(
                                        egui::Image::new(tex).fit_to_exact_size(vec2(38.0, 38.0)),
                                    );
                                } else {
                                    let (r, _) =
                                        ui.allocate_exact_size(vec2(38.0, 38.0), Sense::hover());
                                    paint_icon(ui.painter(), r, Icon::BrandLogo, palette.accent);
                                }
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    ui.label(
                                        RichText::new(i18n.self_update_modal_title())
                                            .size(17.5)
                                            .strong()
                                            .color(palette.text_primary),
                                    );
                                    ui.horizontal(|ui| {
                                        channel_badge(ui, palette, i18n, is_experimental_release);
                                        ui.label(
                                            RichText::new(&release.tag_name)
                                                .monospace()
                                                .size(11.5)
                                                .color(palette.text_muted),
                                        );
                                    });
                                });
                            });
                        },
                        |ui| {
                            if !state.is_busy() {
                                let close_btn = ui.add(
                                    egui::Button::new(
                                        RichText::new("✕").size(14.0).color(palette.text_secondary),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(vec2(28.0, 28.0)),
                                );
                                if close_btn.clicked() {
                                    actions.close_modal = true;
                                }
                            }
                        },
                    );

                    ui.add_space(16.0);

                    // Version & Channel comparison block (no "Informação"/"Valor" headers)
                    render_version_block(ui, palette, i18n, Some(release));

                    // Structured UPDATE LOG
                    render_update_log_block(
                        ui,
                        palette,
                        i18n,
                        release,
                        "self_update_modal_changelog",
                        175.0,
                    );

                    ui.add_space(16.0);

                    // Action / Progress Footer inside modal
                    render_state_footer(ui, palette, i18n, repo, state, &mut actions, true);
                });
        });

    let modal_tf = scale_around(
        area_resp.response.rect.center(),
        presence.scale(0.94),
        vec2(0.0, presence.y_offset(14.0)),
    );
    if modal_tf != egui::emath::TSTransform::IDENTITY {
        ctx.transform_layer_shapes_after_rounding(area_resp.response.layer_id, modal_tf);
    }

    actions
}

fn channel_badge(ui: &mut Ui, palette: Palette, i18n: I18n, is_experimental: bool) {
    if is_experimental {
        pill_badge(
            ui,
            i18n.channel_experimental_badge(),
            palette.warning,
            palette.warning_subtle,
        );
    } else {
        pill_badge(
            ui,
            i18n.channel_stable_badge(),
            palette.success,
            palette.success_subtle,
        );
    }
}

fn render_version_block(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    available: Option<&SelfUpdateRelease>,
) {
    Frame::new()
        .fill(palette.bg_input)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Row 1: Versão atual -> 0.1.0
            egui::Sides::new().shrink_left().spacing(16.0).show(
                ui,
                |ui| {
                    ui.label(
                        RichText::new(i18n.self_update_current_version())
                            .size(13.5)
                            .strong()
                            .color(palette.text_primary),
                    );
                },
                |ui| {
                    version_pill(
                        ui,
                        crate::APP_VERSION,
                        palette.text_secondary,
                        palette.bg_elevated,
                    );
                },
            );

            // Row 2: Nova versão -> highlighted version pill
            if let Some(release) = available {
                let is_exp = release.is_prerelease;

                ui.add_space(8.0);
                ui.painter().hline(
                    ui.available_rect_before_wrap().x_range(),
                    ui.cursor().top(),
                    Stroke::new(1.0, palette.divider),
                );
                ui.add_space(8.0);

                egui::Sides::new().shrink_left().spacing(16.0).show(
                    ui,
                    |ui| {
                        ui.label(
                            RichText::new(i18n.self_update_new_version())
                                .size(13.5)
                                .strong()
                                .color(palette.text_primary),
                        );
                    },
                    |ui| {
                        let (fg, bg) = if is_exp {
                            (palette.warning, palette.warning_subtle)
                        } else {
                            (palette.accent, palette.accent_subtle)
                        };
                        version_pill(ui, &release.version, fg, bg);
                    },
                );

                // Row 3: Canal -> Estável / Experimental
                ui.add_space(8.0);
                ui.painter().hline(
                    ui.available_rect_before_wrap().x_range(),
                    ui.cursor().top(),
                    Stroke::new(1.0, palette.divider),
                );
                ui.add_space(8.0);

                egui::Sides::new().shrink_left().spacing(16.0).show(
                    ui,
                    |ui| {
                        ui.label(
                            RichText::new(i18n.self_update_channel_label())
                                .size(13.5)
                                .strong()
                                .color(palette.text_primary),
                        );
                    },
                    |ui| {
                        channel_badge(ui, palette, i18n, is_exp);
                    },
                );
            }
        });
}

fn render_update_log_block(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    release: &SelfUpdateRelease,
    scroll_id: &str,
    max_height: f32,
) {
    ui.add_space(16.0);
    ui.label(
        RichText::new(i18n.self_update_log_heading())
            .size(11.5)
            .strong()
            .color(palette.text_muted),
    );
    ui.add_space(6.0);

    Frame::new()
        .fill(palette.bg_input)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical()
                .id_salt(scroll_id)
                .max_height(max_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for item in &release.changelog {
                        ui.horizontal_top(|ui| {
                            ui.label(RichText::new("•").size(14.0).strong().color(
                                if release.is_prerelease {
                                    palette.warning
                                } else {
                                    palette.accent
                                },
                            ));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(item).size(13.0).color(palette.text_primary),
                                )
                                .wrap(),
                            );
                        });
                        ui.add_space(4.0);
                    }
                });
        });
}

fn render_state_footer(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    repo: &str,
    state: &SelfUpdateState,
    actions: &mut SelfUpdateCardActions,
    is_modal: bool,
) {
    match state {
        SelfUpdateState::Idle => {
            ui.label(
                RichText::new(format!("GitHub Releases: {repo}"))
                    .monospace()
                    .size(11.5)
                    .color(palette.text_muted),
            );
        }
        SelfUpdateState::Checking => {
            fluent_progress_bar(ui, palette, None, palette.accent);
            ui.add_space(6.0);
            ui.label(
                RichText::new(i18n.self_update_checking())
                    .size(12.5)
                    .color(palette.text_secondary),
            );
        }
        SelfUpdateState::UpToDate { checked_at, .. } => {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                paint_icon(ui.painter(), rect, Icon::CheckCircle, palette.success);
                ui.add(
                    egui::Label::new(
                        RichText::new(i18n.self_update_up_to_date())
                            .size(13.0)
                            .color(palette.text_primary),
                    )
                    .wrap(),
                );
            });
            ui.add_space(3.0);
            ui.label(
                RichText::new(format!(
                    "{}: {}  •  {}",
                    i18n.last_check(),
                    format_local_datetime(*checked_at, i18n),
                    repo
                ))
                .size(11.5)
                .color(palette.text_muted),
            );
        }
        SelfUpdateState::UpdateAvailable { release, .. } => {
            let (close_left, (close_right, start_download)) =
                egui::Sides::new().shrink_left().spacing(12.0).show(
                    ui,
                    |ui| {
                        if is_modal {
                            secondary_button(ui, palette, i18n.self_update_later(), true).clicked()
                        } else {
                            let meta = match (&release.asset_name, release.asset_size_bytes) {
                                (Some(name), Some(bytes)) if bytes > 0 => {
                                    format!("{name} ({:.2} MB)", bytes as f64 / 1_048_576.0)
                                }
                                (Some(name), _) => name.clone(),
                                _ => release.tag_name.clone(),
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(meta)
                                        .monospace()
                                        .size(11.5)
                                        .color(palette.text_muted),
                                )
                                .truncate(),
                            );
                            false
                        }
                    },
                    |ui| {
                        let mut close_clicked = false;
                        let mut download_clicked = false;
                        // RTL order: primary Download CTA farthest right, Open on GitHub to its left.
                        ui.horizontal(|ui| {
                            if release.asset_download_url.is_some()
                                && primary_button(
                                    ui,
                                    palette,
                                    i18n.self_update_download_install(),
                                    true,
                                )
                                .clicked()
                            {
                                download_clicked = true;
                            }

                            if !release.html_url.is_empty()
                                && secondary_button(
                                    ui,
                                    palette,
                                    i18n.self_update_open_release(),
                                    true,
                                )
                                .clicked()
                            {
                                ui.ctx().open_url(OpenUrl::new_tab(&release.html_url));
                            }

                            if is_modal
                                && release.asset_download_url.is_none()
                                && release.html_url.is_empty()
                                && primary_button(ui, palette, i18n.close(), true).clicked()
                            {
                                close_clicked = true;
                            }
                        });
                        (close_clicked, download_clicked)
                    },
                );
            if close_left || close_right {
                actions.close_modal = true;
            }
            if start_download {
                actions.download_and_install = Some(release.clone());
            }
        }
        SelfUpdateState::Downloading {
            downloaded_bytes,
            total_bytes,
            ..
        } => {
            let frac = total_bytes
                .filter(|&t| t > 0)
                .map(|t| (*downloaded_bytes as f32 / t as f32).clamp(0.0, 1.0));
            fluent_progress_bar(ui, palette, frac, palette.accent);
            ui.add_space(6.0);
            let progress_label = match (frac, total_bytes) {
                (Some(f), Some(total)) => format!(
                    "{}: {:.2} MB / {:.2} MB ({:.0}%)",
                    i18n.status_downloading(),
                    *downloaded_bytes as f64 / 1_048_576.0,
                    *total as f64 / 1_048_576.0,
                    f * 100.0
                ),
                _ => format!(
                    "{}: {:.2} MB",
                    i18n.status_downloading(),
                    *downloaded_bytes as f64 / 1_048_576.0
                ),
            };
            ui.label(
                RichText::new(progress_label)
                    .size(12.5)
                    .color(palette.text_secondary),
            );
        }
        SelfUpdateState::Verifying { .. } => {
            fluent_progress_bar(ui, palette, None, palette.accent);
            ui.add_space(6.0);
            ui.label(
                RichText::new(i18n.self_update_verifying())
                    .size(12.5)
                    .color(palette.text_secondary),
            );
        }
        SelfUpdateState::ReadyToRestart {
            staged_exe,
            verified_sha256,
            ..
        } => {
            egui::Sides::new().shrink_left().spacing(12.0).show(
                ui,
                |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                            paint_icon(ui.painter(), rect, Icon::CheckCircle, palette.success);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(i18n.self_update_ready_title())
                                        .size(13.0)
                                        .strong()
                                        .color(palette.text_primary),
                                )
                                .wrap(),
                            );
                        });
                        let short = &verified_sha256[..verified_sha256.len().min(16)];
                        ui.label(
                            RichText::new(format!("SHA-256: {short}..."))
                                .monospace()
                                .size(11.5)
                                .color(palette.text_muted),
                        );
                    });
                },
                |ui| {
                    if primary_button(ui, palette, i18n.self_update_apply_restart(), true).clicked()
                    {
                        actions.apply_and_restart = Some(staged_exe.clone());
                    }
                },
            );
        }
        SelfUpdateState::Error { message, .. } => {
            alert_banner(
                ui,
                Icon::XCircle,
                palette.error,
                palette.error_subtle,
                palette.text_primary,
                message,
            );
            ui.add_space(8.0);
            if secondary_button(ui, palette, i18n.retry(), true).clicked() {
                actions.check_now = true;
            }
        }
    }
}
