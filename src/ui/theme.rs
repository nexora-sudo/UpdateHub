//! Fluent Design-inspired color tokens, typography setup, and `egui::Visuals` builder.
//!
//! Dark Mode (default): Deep graphite surfaces with electric blue accents.
//! Light Mode: Crisp Windows 11 Mica-inspired cool light surfaces.

use crate::core::models::ThemeMode;
use crate::integrations::registry::detect_windows_dark_theme;
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, TextStyle, Visuals,
};
use std::sync::Arc;

/// Complete semantic color palette for UpdateHub.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_dark: bool,
    pub bg_canvas: Color32,
    pub bg_sidebar: Color32,
    pub bg_card: Color32,
    pub bg_card_hover: Color32,
    pub bg_input: Color32,
    pub bg_elevated: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_subtle: Color32,
    pub accent_text: Color32,
    pub success: Color32,
    pub success_subtle: Color32,
    pub warning: Color32,
    pub warning_subtle: Color32,
    pub error: Color32,
    pub error_subtle: Color32,
}

impl Palette {
    /// Graphite Dark Mode with electric blue accent (default).
    pub const DARK: Self = Self {
        is_dark: true,
        bg_canvas: Color32::from_rgb(0x11, 0x13, 0x18),
        bg_sidebar: Color32::from_rgb(0x16, 0x19, 0x20),
        bg_card: Color32::from_rgb(0x1C, 0x20, 0x29),
        bg_card_hover: Color32::from_rgb(0x23, 0x28, 0x35),
        bg_input: Color32::from_rgb(0x13, 0x16, 0x1D),
        bg_elevated: Color32::from_rgb(0x24, 0x29, 0x36),
        border: Color32::from_rgb(0x2A, 0x30, 0x3F),
        divider: Color32::from_rgb(0x22, 0x27, 0x33),
        text_primary: Color32::from_rgb(0xF3, 0xF5, 0xF9),
        text_secondary: Color32::from_rgb(0xA4, 0xAC, 0xBF),
        text_muted: Color32::from_rgb(0x6E, 0x77, 0x8B),
        accent: Color32::from_rgb(0x2F, 0x81, 0xF7),
        accent_hover: Color32::from_rgb(0x4D, 0x94, 0xFF),
        accent_subtle: Color32::from_rgba_premultiplied(0x12, 0x29, 0x4A, 0xCC),
        accent_text: Color32::WHITE,
        success: Color32::from_rgb(0x22, 0xC5, 0x5E),
        success_subtle: Color32::from_rgba_premultiplied(0x0E, 0x33, 0x20, 0xCC),
        warning: Color32::from_rgb(0xF5, 0x9E, 0x0B),
        warning_subtle: Color32::from_rgba_premultiplied(0x3B, 0x2B, 0x0A, 0xCC),
        error: Color32::from_rgb(0xEF, 0x44, 0x44),
        error_subtle: Color32::from_rgba_premultiplied(0x3D, 0x14, 0x17, 0xCC),
    };

    /// Clean Windows 11 Light Mode palette.
    pub const LIGHT: Self = Self {
        is_dark: false,
        bg_canvas: Color32::from_rgb(0xF3, 0xF5, 0xF9),
        bg_sidebar: Color32::from_rgb(0xEB, 0xEF, 0xF6),
        bg_card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        bg_card_hover: Color32::from_rgb(0xF6, 0xF8, 0xFC),
        bg_input: Color32::from_rgb(0xF0, 0xF3, 0xF8),
        bg_elevated: Color32::from_rgb(0xE8, 0xEC, 0xF4),
        border: Color32::from_rgb(0xDA, 0xE0, 0xEC),
        divider: Color32::from_rgb(0xE6, 0xEA, 0xF2),
        text_primary: Color32::from_rgb(0x11, 0x18, 0x27),
        text_secondary: Color32::from_rgb(0x4B, 0x55, 0x65),
        text_muted: Color32::from_rgb(0x7B, 0x85, 0x98),
        accent: Color32::from_rgb(0x1D, 0x6C, 0xE0),
        accent_hover: Color32::from_rgb(0x15, 0x58, 0xBE),
        accent_subtle: Color32::from_rgb(0xE4, 0xEE, 0xFD),
        accent_text: Color32::WHITE,
        success: Color32::from_rgb(0x16, 0xA3, 0x4A),
        success_subtle: Color32::from_rgb(0xE4, 0xF8, 0xEC),
        warning: Color32::from_rgb(0xD9, 0x77, 0x06),
        warning_subtle: Color32::from_rgb(0xFE, 0xF3, 0xDB),
        error: Color32::from_rgb(0xDC, 0x26, 0x26),
        error_subtle: Color32::from_rgb(0xFD, 0xE8, 0xE8),
    };

    /// Resolves the active palette from the user's [`ThemeMode`] (querying Windows theme if `System`).
    pub fn resolve(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::DARK,
            ThemeMode::Light => Self::LIGHT,
            ThemeMode::System => {
                if detect_windows_dark_theme() {
                    Self::DARK
                } else {
                    Self::LIGHT
                }
            }
        }
    }
}

/// Loads native Windows 11 proportional and monospace typography (`Segoe UI` + `Cascadia Mono`/`Consolas`).
/// When `include_cjk` is `false`, skips reading the ~18-22 MB Windows CJK font collection at startup
/// to minimize RAM usage and boot latency; it can be loaded lazily later via [`load_cjk_font_bytes`]
/// and [`apply_cjk_font`].
pub fn configure_fonts(ctx: &egui::Context, include_cjk: bool) -> bool {
    let (mut fonts, prop_loaded, mono_loaded) = build_base_fonts();
    let mut cjk_loaded = false;
    if include_cjk && let Some((bytes, face_index)) = load_cjk_font_bytes() {
        attach_cjk_font(&mut fonts, bytes, face_index, prop_loaded, mono_loaded);
        cjk_loaded = true;
    }
    ctx.set_fonts(fonts);
    cjk_loaded
}

/// Reads the first available Windows Simplified Chinese CJK font file from disk.
/// Designed to run off the UI thread when CJK support is needed lazily.
pub fn load_cjk_font_bytes() -> Option<(Vec<u8>, u32)> {
    // `msyh.ttc` index 1 is Microsoft YaHei UI (Windows 10/11 Fluent UI CJK font).
    let cjk_candidates: [(&str, u32); 5] = [
        ("C:\\Windows\\Fonts\\msyh.ttc", 1),
        ("C:\\Windows\\Fonts\\msyh.ttc", 0),
        ("C:\\Windows\\Fonts\\simhei.ttf", 0),
        ("C:\\Windows\\Fonts\\Deng.ttf", 0),
        ("C:\\Windows\\Fonts\\simsun.ttc", 0),
    ];
    for (path, face_index) in cjk_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            return Some((bytes, face_index));
        }
    }
    None
}

/// Installs pre-loaded CJK font bytes into `egui::Context` alongside the base Fluent fonts.
pub fn apply_cjk_font(ctx: &egui::Context, bytes: Vec<u8>, face_index: u32) {
    let (mut fonts, prop_loaded, mono_loaded) = build_base_fonts();
    attach_cjk_font(&mut fonts, bytes, face_index, prop_loaded, mono_loaded);
    ctx.set_fonts(fonts);
}

fn build_base_fonts() -> (FontDefinitions, bool, bool) {
    let mut fonts = FontDefinitions::default();

    let mut prop_loaded = false;
    let proportional_candidates = [
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\segoeuiv.ttf",
    ];
    for path in proportional_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "segoe_ui".to_string(),
                Arc::new(FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "segoe_ui".to_string());
            prop_loaded = true;
            break;
        }
    }

    let mut mono_loaded = false;
    let mono_candidates = [
        "C:\\Windows\\Fonts\\CascadiaMono.ttf",
        "C:\\Windows\\Fonts\\consola.ttf",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "win_mono".to_string(),
                Arc::new(FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "win_mono".to_string());
            mono_loaded = true;
            break;
        }
    }

    (fonts, prop_loaded, mono_loaded)
}

fn attach_cjk_font(
    fonts: &mut FontDefinitions,
    bytes: Vec<u8>,
    face_index: u32,
    prop_loaded: bool,
    mono_loaded: bool,
) {
    let mut font_data = FontData::from_owned(bytes);
    font_data.index = face_index;
    fonts
        .font_data
        .insert("win_cjk".to_string(), Arc::new(font_data));

    let prop_family = fonts.families.entry(FontFamily::Proportional).or_default();
    let prop_pos = usize::from(prop_loaded).min(prop_family.len());
    prop_family.insert(prop_pos, "win_cjk".to_string());

    let mono_family = fonts.families.entry(FontFamily::Monospace).or_default();
    let mono_pos = usize::from(mono_loaded).min(mono_family.len());
    mono_family.insert(mono_pos, "win_cjk".to_string());
}

/// Applies the Fluent Design palette, rounded corners, crisp borders, and typographic scale to `egui::Context`.
pub fn apply_theme(ctx: &egui::Context, palette: Palette) {
    let mut visuals = if palette.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = palette.bg_canvas;
    visuals.window_fill = palette.bg_card;
    visuals.extreme_bg_color = palette.bg_input;
    visuals.faint_bg_color = palette.bg_elevated;
    visuals.hyperlink_color = palette.accent;
    visuals.override_text_color = Some(palette.text_primary);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.menu_corner_radius = CornerRadius::same(8);

    visuals.selection.bg_fill = palette.accent_subtle;
    visuals.selection.stroke = Stroke::new(1.0, palette.accent);

    visuals.widgets.noninteractive.bg_fill = palette.bg_card;
    visuals.widgets.noninteractive.weak_bg_fill = palette.bg_card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text_secondary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = palette.bg_elevated;
    visuals.widgets.inactive.weak_bg_fill = palette.bg_elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, palette.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = palette.bg_card_hover;
    visuals.widgets.hovered.weak_bg_fill = palette.bg_card_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, palette.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = palette.accent_subtle;
    visuals.widgets.active.weak_bg_fill = palette.accent_subtle;
    visuals.widgets.active.bg_stroke = Stroke::new(1.25, palette.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, palette.text_primary);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.widgets.open.bg_fill = palette.bg_elevated;
    visuals.widgets.open.weak_bg_fill = palette.bg_elevated;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, palette.accent);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, palette.text_primary);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);

    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.button_padding = egui::vec2(14.0, 7.0);
        style.spacing.interact_size.y = 32.0;
        style.spacing.scroll.bar_width = 7.0;
        style.spacing.scroll.floating = true;

        style.text_styles.insert(
            TextStyle::Heading,
            egui::FontId::new(22.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Body,
            egui::FontId::new(14.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Button,
            egui::FontId::new(13.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Small,
            egui::FontId::new(12.0, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            egui::FontId::new(12.5, FontFamily::Monospace),
        );
    });
}
