//! Light and dark palettes. egui follows the OS theme (`ThemePreference::System`)
//! and switches between the two visuals defined here.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Theme, Visuals};

use crate::model::Category;

#[derive(Clone, Copy)]
pub struct Palette {
    pub accent: Color32,
    pub accent_soft: Color32,
    pub bg: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub danger: Color32,
}

pub const LIGHT: Palette = Palette {
    accent: Color32::from_rgb(91, 76, 230),
    accent_soft: Color32::from_rgb(234, 231, 255),
    bg: Color32::from_rgb(246, 247, 251),
    sidebar: Color32::from_rgb(238, 240, 246),
    surface: Color32::from_rgb(255, 255, 255),
    surface_hover: Color32::from_rgb(243, 243, 250),
    border: Color32::from_rgb(226, 228, 238),
    text: Color32::from_rgb(28, 30, 41),
    muted: Color32::from_rgb(110, 115, 135),
    good: Color32::from_rgb(30, 160, 110),
    warn: Color32::from_rgb(219, 140, 20),
    danger: Color32::from_rgb(220, 70, 80),
};

pub const DARK: Palette = Palette {
    accent: Color32::from_rgb(142, 128, 255),
    accent_soft: Color32::from_rgb(45, 40, 82),
    bg: Color32::from_rgb(17, 18, 24),
    sidebar: Color32::from_rgb(22, 23, 31),
    surface: Color32::from_rgb(28, 30, 40),
    surface_hover: Color32::from_rgb(36, 38, 51),
    border: Color32::from_rgb(44, 47, 62),
    text: Color32::from_rgb(232, 233, 240),
    muted: Color32::from_rgb(142, 147, 168),
    good: Color32::from_rgb(70, 200, 140),
    warn: Color32::from_rgb(240, 175, 60),
    danger: Color32::from_rgb(240, 100, 110),
};

pub fn palette(ctx: &egui::Context) -> Palette {
    match ctx.theme() {
        Theme::Dark => DARK,
        Theme::Light => LIGHT,
    }
}

pub fn category_color(cat: Category) -> Color32 {
    match cat {
        Category::Video => Color32::from_rgb(124, 92, 255),
        Category::Image => Color32::from_rgb(38, 180, 165),
        Category::Audio => Color32::from_rgb(242, 153, 74),
        Category::Document => Color32::from_rgb(47, 128, 237),
        Category::Archive => Color32::from_rgb(235, 87, 120),
        Category::Code => Color32::from_rgb(56, 176, 96),
        Category::Application => Color32::from_rgb(224, 179, 65),
        Category::System => Color32::from_rgb(130, 138, 153),
        Category::Other => Color32::from_rgb(170, 176, 190),
    }
}

/// A pleasant color for the n-th directory tile.
pub fn series_color(i: usize) -> Color32 {
    const SERIES: [Color32; 8] = [
        Color32::from_rgb(110, 95, 240),
        Color32::from_rgb(38, 170, 200),
        Color32::from_rgb(60, 180, 120),
        Color32::from_rgb(235, 140, 70),
        Color32::from_rgb(220, 90, 140),
        Color32::from_rgb(150, 110, 230),
        Color32::from_rgb(70, 140, 235),
        Color32::from_rgb(200, 170, 60),
    ];
    SERIES[i % SERIES.len()]
}

fn visuals(p: &Palette, dark: bool) -> Visuals {
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let r = CornerRadius::same(8);
    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.extreme_bg_color = if dark { p.sidebar } else { p.surface };
    v.faint_bg_color = p.surface_hover;
    v.code_bg_color = p.surface_hover;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent.gamma_multiply(if dark { 0.55 } else { 0.25 });
    v.selection.stroke = Stroke::new(1.0, p.accent);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.surface;
    w.noninteractive.weak_bg_fill = p.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = r;

    w.inactive.bg_fill = p.surface_hover;
    w.inactive.weak_bg_fill = p.surface_hover;
    w.inactive.bg_stroke = Stroke::new(1.0, p.border);
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.corner_radius = r;

    w.hovered.bg_fill = p.accent_soft;
    w.hovered.weak_bg_fill = p.accent_soft;
    w.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    w.hovered.fg_stroke = Stroke::new(1.5, p.text);
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = p.accent;
    w.active.weak_bg_fill = p.accent;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    // Also used for strong text: must stay readable on the panel background.
    w.active.fg_stroke = Stroke::new(1.5, p.text);
    w.active.corner_radius = r;
    w.active.expansion = 0.0;

    w.open = w.hovered;
    v
}

pub fn install(ctx: &egui::Context) {
    ctx.set_visuals_of(Theme::Light, visuals(&LIGHT, false));
    ctx.set_visuals_of(Theme::Dark, visuals(&DARK, true));
    for theme in [Theme::Light, Theme::Dark] {
        ctx.style_mut_of(theme, |s| {
            s.spacing.item_spacing = egui::vec2(8.0, 8.0);
            s.spacing.button_padding = egui::vec2(12.0, 6.0);
            s.spacing.interact_size.y = 28.0;
            s.text_styles = [
                (
                    TextStyle::Heading,
                    FontId::new(24.0, FontFamily::Proportional),
                ),
                (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
                (
                    TextStyle::Button,
                    FontId::new(14.0, FontFamily::Proportional),
                ),
                (
                    TextStyle::Small,
                    FontId::new(11.5, FontFamily::Proportional),
                ),
                (
                    TextStyle::Monospace,
                    FontId::new(13.0, FontFamily::Monospace),
                ),
            ]
            .into();
        });
    }
    ctx.set_theme(egui::ThemePreference::System);
}
