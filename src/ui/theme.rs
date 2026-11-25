//! Light and dark palettes. egui follows the OS theme (`ThemePreference::System`)
//! and switches between the two visuals defined here.

use egui::{Color32, CornerRadius, FontFamily, FontId, Shadow, Stroke, TextStyle, Theme, Visuals};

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
    pub faint: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub danger: Color32,
    pub shadow: Color32,
}

pub const LIGHT: Palette = Palette {
    accent: Color32::from_rgb(88, 76, 232),
    accent_soft: Color32::from_rgb(236, 234, 255),
    bg: Color32::from_rgb(248, 248, 251),
    sidebar: Color32::from_rgb(241, 241, 246),
    surface: Color32::from_rgb(255, 255, 255),
    surface_hover: Color32::from_rgb(244, 244, 249),
    border: Color32::from_rgb(229, 229, 237),
    text: Color32::from_rgb(24, 24, 32),
    muted: Color32::from_rgb(104, 106, 122),
    faint: Color32::from_rgb(150, 152, 168),
    good: Color32::from_rgb(22, 150, 100),
    warn: Color32::from_rgb(205, 125, 10),
    danger: Color32::from_rgb(214, 60, 72),
    shadow: Color32::from_black_alpha(14),
};

pub const DARK: Palette = Palette {
    accent: Color32::from_rgb(140, 128, 255),
    accent_soft: Color32::from_rgb(42, 38, 78),
    bg: Color32::from_rgb(16, 16, 21),
    sidebar: Color32::from_rgb(21, 21, 27),
    surface: Color32::from_rgb(26, 26, 34),
    surface_hover: Color32::from_rgb(34, 34, 44),
    border: Color32::from_rgb(40, 40, 52),
    text: Color32::from_rgb(236, 236, 242),
    muted: Color32::from_rgb(150, 152, 170),
    faint: Color32::from_rgb(100, 102, 120),
    good: Color32::from_rgb(72, 200, 140),
    warn: Color32::from_rgb(240, 175, 60),
    danger: Color32::from_rgb(242, 100, 112),
    shadow: Color32::from_black_alpha(60),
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
        Category::Image => Color32::from_rgb(32, 176, 160),
        Category::Audio => Color32::from_rgb(240, 150, 70),
        Category::Document => Color32::from_rgb(52, 130, 240),
        Category::Archive => Color32::from_rgb(232, 86, 120),
        Category::Code => Color32::from_rgb(52, 172, 96),
        Category::Application => Color32::from_rgb(220, 176, 60),
        Category::System => Color32::from_rgb(128, 136, 152),
        Category::Other => Color32::from_rgb(168, 174, 188),
    }
}

/// Color of a suggestion's expected gain.
pub fn severity_color(s: crate::suggest::Severity, p: &Palette) -> Color32 {
    use crate::suggest::Severity;
    match s {
        Severity::High => p.danger,
        Severity::Medium => p.warn,
        Severity::Low => p.good,
    }
}

/// A pleasant color for the n-th directory tile.
pub fn series_color(i: usize) -> Color32 {
    const SERIES: [Color32; 8] = [
        Color32::from_rgb(108, 94, 240),
        Color32::from_rgb(36, 166, 200),
        Color32::from_rgb(56, 176, 118),
        Color32::from_rgb(232, 138, 68),
        Color32::from_rgb(218, 88, 140),
        Color32::from_rgb(148, 108, 228),
        Color32::from_rgb(66, 138, 232),
        Color32::from_rgb(196, 166, 56),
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
    v.window_shadow = Shadow {
        offset: [0, 12],
        blur: 40,
        spread: 0,
        color: p.shadow.gamma_multiply(2.0),
    };
    v.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 20,
        spread: 0,
        color: p.shadow.gamma_multiply(1.5),
    };
    v.menu_corner_radius = CornerRadius::same(10);
    v.extreme_bg_color = if dark { p.sidebar } else { p.surface };
    v.faint_bg_color = p.surface_hover;
    v.code_bg_color = p.surface_hover;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent.gamma_multiply(if dark { 0.55 } else { 0.22 });
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.weak_text_color = Some(p.muted);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.surface;
    w.noninteractive.weak_bg_fill = p.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = r;

    w.inactive.bg_fill = p.surface;
    w.inactive.weak_bg_fill = p.surface;
    w.inactive.bg_stroke = Stroke::new(1.0, p.border);
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.corner_radius = r;

    w.hovered.bg_fill = p.surface_hover;
    w.hovered.weak_bg_fill = p.surface_hover;
    w.hovered.bg_stroke = Stroke::new(1.0, p.border.lerp_to_gamma(p.muted, 0.35));
    w.hovered.fg_stroke = Stroke::new(1.0, p.text);
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = p.accent_soft;
    w.active.weak_bg_fill = p.accent_soft;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    // Also used for strong text: must stay readable on the panel background.
    w.active.fg_stroke = Stroke::new(1.0, p.text);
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
            s.spacing.interact_size.y = 30.0;
            s.spacing.menu_margin = egui::Margin::same(6);
            s.text_styles = [
                (
                    TextStyle::Heading,
                    FontId::new(22.0, FontFamily::Proportional),
                ),
                (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
                (
                    TextStyle::Button,
                    FontId::new(13.5, FontFamily::Proportional),
                ),
                (
                    TextStyle::Small,
                    FontId::new(11.5, FontFamily::Proportional),
                ),
                (
                    TextStyle::Monospace,
                    FontId::new(12.5, FontFamily::Monospace),
                ),
            ]
            .into();
            s.animation_time = 0.18;
        });
    }
    ctx.set_theme(egui::ThemePreference::System);
}
