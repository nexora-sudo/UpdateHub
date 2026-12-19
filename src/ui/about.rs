//! About page displaying product identity, live diagnostics, security guarantees, and tech stack.

use crate::core::models::WinGetStatus;
use crate::self_update::{SelfUpdateChannel, SelfUpdateState};
use crate::ui::components::badges::pill_badge;
use crate::ui::components::cards::{card_frame, page_header};
use crate::ui::icons::{Icon, paint_icon};
use crate::ui::self_update_card::{SelfUpdateCardActions, show_self_update_card};
use crate::ui::theme::Palette;
use crate::utils::i18n::I18n;
use egui::{RichText, ScrollArea, TextureHandle, Ui, vec2};
use std::path::Path;

#[allow(clippy::too_many_arguments)]
pub fn show_about(
    ui: &mut Ui,
    palette: Palette,
    i18n: I18n,
    brand_logo: Option<&TextureHandle>,
    winget_status: &WinGetStatus,
    storage_dir: &Path,
    gpu_renderer_info: &str,
    self_update_channel: SelfUpdateChannel,
    self_update_repo: &str,
    self_update_state: &SelfUpdateState,
) -> SelfUpdateCardActions {
    let mut self_update_actions = SelfUpdateCardActions::default();

    page_header(ui, palette, i18n.about_title(), i18n.app_tagline(), |_| {});

    ScrollArea::vertical()
        .id_salt("about_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Standalone UpdateHub Self-Updater Card (independent from third-party apps updater)
            self_update_actions = show_self_update_card(
                ui,
                palette,
                i18n,
                self_update_channel,
                self_update_repo,
                self_update_state,
            );

            ui.add_space(14.0);

            // Hero Identity Card
            card_frame(palette).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if let Some(tex) = brand_logo {
                        ui.add(egui::Image::new(tex).fit_to_exact_size(vec2(64.0, 64.0)));
                    } else {
                        let (logo_rect, _) =
                            ui.allocate_exact_size(vec2(64.0, 64.0), egui::Sense::hover());
                        paint_icon(ui.painter(), logo_rect, Icon::BrandLogo, palette.accent);
                    }
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(crate::APP_NAME)
                                    .size(22.0)
                                    .strong()
                                    .color(palette.text_primary),
                            );
                            pill_badge(
                                ui,
                                &format!("v{}", crate::APP_VERSION),
                                palette.accent,
                                palette.accent_subtle,
                            );
                            if self_update_channel.is_experimental() {
                                pill_badge(
                                    ui,
                                    i18n.channel_experimental_label(),
                                    palette.warning,
                                    palette.warning_subtle,
                                );
                            }
                            pill_badge(
                                ui,
                                i18n.tr("100% Rust Nativo", "100% Native Rust", "100% 原生 Rust"),
                                palette.success,
                                palette.success_subtle,
                            );
                        });
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(i18n.about_desc())
                                    .size(13.5)
                                    .color(palette.text_secondary),
                            )
                            .wrap(),
                        );
                    });
                });
            });

            ui.add_space(14.0);

            // Runtime & Diagnostics Card
            card_frame(palette).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(i18n.about_architecture())
                        .size(16.0)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add_space(10.0);

                let winget_ver = if winget_status.available {
                    winget_status
                        .version
                        .clone()
                        .unwrap_or_else(|| i18n.winget_ready().to_string())
                } else {
                    i18n.winget_missing().to_string()
                };

                let rows = [
                    (
                        i18n.tr("Plataforma", "Platform", "运行平台"),
                        format!("Windows ({})", std::env::consts::ARCH),
                    ),
                    (
                        i18n.tr("Interface & GPU", "UI & GPU Renderer", "界面与 GPU 渲染"),
                        format!("egui + eframe + wgpu ({gpu_renderer_info})"),
                    ),
                    (
                        i18n.tr("Runtime Assíncrono", "Async Runtime", "异步运行时"),
                        "Tokio + Reqwest (Schannel TLS)".to_string(),
                    ),
                    (
                        i18n.tr("Persistência", "Persistence", "数据持久化"),
                        i18n.tr(
                            "SQLite (rusqlite embutido, WAL)",
                            "SQLite (bundled rusqlite, WAL)",
                            "SQLite（内置 rusqlite，WAL 模式）",
                        )
                        .to_string(),
                    ),
                    (
                        i18n.tr("Integração Windows", "Windows APIs", "Windows 集成"),
                        i18n.tr(
                            "windows-rs (Registro + WinRT Toast)",
                            "windows-rs (Registry + WinRT Toast)",
                            "windows-rs（注册表 + WinRT Toast）",
                        )
                        .to_string(),
                    ),
                    ("WinGet", winget_ver),
                    (
                        i18n.tr("Diretório de Dados", "Data Directory", "数据目录"),
                        storage_dir.display().to_string(),
                    ),
                    (
                        i18n.tr("Licença", "License", "开源协议"),
                        i18n.tr(
                            "Licença Open Source MIT",
                            "MIT Open Source License",
                            "MIT 开源协议",
                        )
                        .to_string(),
                    ),
                ];

                egui::Grid::new("about_diagnostics_grid")
                    .num_columns(2)
                    .spacing([20.0, 8.0])
                    .show(ui, |ui| {
                        for (key, val) in rows {
                            ui.label(RichText::new(key).size(13.0).color(palette.text_muted));
                            ui.add(
                                egui::Label::new(
                                    RichText::new(val)
                                        .monospace()
                                        .size(12.5)
                                        .color(palette.text_primary),
                                )
                                .wrap(),
                            );
                            ui.end_row();
                        }
                    });
            });

            ui.add_space(14.0);

            // Security Principles Card
            card_frame(palette).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
                    paint_icon(ui.painter(), rect, Icon::Shield, palette.success);
                    ui.label(
                        RichText::new(i18n.about_security())
                            .size(16.0)
                            .strong()
                            .color(palette.text_primary),
                    );
                });
                ui.add_space(8.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(i18n.about_security_body())
                            .size(13.0)
                            .color(palette.text_secondary),
                    )
                    .wrap(),
                );
            });
        });

    self_update_actions
}
