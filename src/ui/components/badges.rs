//! Pill badges, version tags, and semantic status chips.

use crate::core::models::{UpdateOutcome, UpdateStatus};
use crate::ui::theme::Palette;
use crate::utils::i18n::I18n;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};

/// Renders a rounded pill badge with semantic foreground and subtle fill.
pub fn pill_badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, fg.gamma_multiply(0.35)))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).strong().color(fg));
        });
}

/// Renders a monospace version pill (`1.2.3`).
pub fn version_pill(ui: &mut Ui, version: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(version).monospace().size(12.0).color(fg));
        });
}

/// Renders an upgrade version transition that ALWAYS reads `old_ver  →  new_ver` left-to-right,
/// even when placed inside a right-to-left container such as `egui::Sides`'s right slot.
pub fn version_transition(ui: &mut Ui, palette: Palette, old_ver: &str, new_ver: &str) {
    let is_rtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if is_rtl {
            version_pill(ui, new_ver, palette.accent, palette.accent_subtle);
            ui.label(RichText::new("→").size(12.5).color(palette.text_muted));
            version_pill(ui, old_ver, palette.text_secondary, palette.bg_elevated);
        } else {
            version_pill(ui, old_ver, palette.text_secondary, palette.bg_elevated);
            ui.label(RichText::new("→").size(12.5).color(palette.text_muted));
            version_pill(ui, new_ver, palette.accent, palette.accent_subtle);
        }
    });
}

/// Renders a status badge for a live [`UpdateStatus`].
pub fn update_status_badge(ui: &mut Ui, palette: Palette, status: UpdateStatus, i18n: I18n) {
    let (fg, bg) = match status {
        UpdateStatus::Idle => (palette.accent, palette.accent_subtle),
        UpdateStatus::Queued => (palette.text_secondary, palette.bg_elevated),
        UpdateStatus::Downloading | UpdateStatus::Installing | UpdateStatus::Verifying => {
            (palette.accent, palette.accent_subtle)
        }
        UpdateStatus::Completed | UpdateStatus::AlreadyUpToDate => {
            (palette.success, palette.success_subtle)
        }
        UpdateStatus::Failed => (palette.error, palette.error_subtle),
        UpdateStatus::Cancelled => (palette.warning, palette.warning_subtle),
    };
    pill_badge(ui, status.label(i18n), fg, bg);
}

/// Renders a status badge for a persisted [`UpdateOutcome`].
pub fn outcome_badge(ui: &mut Ui, palette: Palette, outcome: UpdateOutcome, i18n: I18n) {
    let (label, fg, bg) = match outcome {
        UpdateOutcome::Success => (
            i18n.status_completed(),
            palette.success,
            palette.success_subtle,
        ),
        UpdateOutcome::AlreadyUpToDate => (
            i18n.status_already_up_to_date(),
            palette.success,
            palette.success_subtle,
        ),
        UpdateOutcome::Failed => (i18n.status_failed(), palette.error, palette.error_subtle),
        UpdateOutcome::Cancelled => (
            i18n.status_cancelled(),
            palette.warning,
            palette.warning_subtle,
        ),
    };
    pill_badge(ui, label, fg, bg);
}
