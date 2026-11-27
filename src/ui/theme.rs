//! Light and dark palettes. egui follows the OS theme (`ThemePreference::System`)
//! and switches between the two visuals defined here.

use egui::{Color32, CornerRadius, FontFamily, FontId, Shadow, Stroke, TextStyle, Theme, Visuals};

use crate::model::Category;

#[derive(Clone, Copy)]
pub struct Palette {
    /// Bordeaux: selection, primary buttons, key figures.
    pub accent: Color32,
    pub accent_soft: Color32,
    /// Second hue of the accent gradient (plum), for large surfaces only.
    pub accent_2: Color32,
    pub bg: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    /// Translucent fill of cards: the background glow shows through.
    pub glass: Color32,
    /// One-pixel light edge along the top of glass surfaces.
    pub highlight: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub danger: Color32,
    pub shadow: Color32,
}

/// Warm off-white paper, warm greys and a deep bordeaux.
pub const LIGHT: Palette = Palette {
    accent: Color32::from_rgb(132, 30, 58),
    accent_soft: Color32::from_rgb(244, 230, 232),
    accent_2: Color32::from_rgb(92, 52, 96),
    bg: Color32::from_rgb(246, 243, 239),
    sidebar: Color32::from_rgb(239, 235, 230),
    surface: Color32::from_rgb(253, 251, 248),
    surface_hover: Color32::from_rgb(241, 237, 232),
    glass: Color32::from_rgba_premultiplied(190, 189, 187, 190),
    highlight: Color32::from_rgba_premultiplied(255, 255, 255, 255),
    border: Color32::from_rgb(226, 220, 213),
    text: Color32::from_rgb(30, 25, 25),
    muted: Color32::from_rgb(110, 102, 98),
    faint: Color32::from_rgb(158, 150, 144),
    good: Color32::from_rgb(52, 124, 92),
    warn: Color32::from_rgb(170, 104, 28),
    danger: Color32::from_rgb(196, 44, 44),
    shadow: Color32::from_black_alpha(12),
};

/// Near black with a warm undertone, warm greys and a lifted bordeaux that
/// stays readable on the dark background.
pub const DARK: Palette = Palette {
    accent: Color32::from_rgb(200, 74, 104),
    accent_soft: Color32::from_rgb(54, 22, 32),
    accent_2: Color32::from_rgb(138, 92, 150),
    bg: Color32::from_rgb(11, 10, 11),
    sidebar: Color32::from_rgb(15, 13, 14),
    surface: Color32::from_rgb(24, 21, 22),
    surface_hover: Color32::from_rgb(34, 30, 31),
    glass: Color32::from_rgba_premultiplied(12, 11, 11, 12),
    highlight: Color32::from_rgba_premultiplied(22, 22, 22, 22),
    border: Color32::from_rgb(38, 34, 35),
    text: Color32::from_rgb(242, 238, 234),
    muted: Color32::from_rgb(160, 152, 148),
    faint: Color32::from_rgb(104, 98, 96),
    good: Color32::from_rgb(120, 196, 152),
    warn: Color32::from_rgb(226, 164, 80),
    danger: Color32::from_rgb(240, 98, 92),
    shadow: Color32::from_black_alpha(70),
};

pub fn palette(ctx: &egui::Context) -> Palette {
    match ctx.theme() {
        Theme::Dark => DARK,
        Theme::Light => LIGHT,
    }
}

/// Muted, private-bank tones: bordeaux, rosé, ochre, slate, sage, plum, sand.
pub fn category_color(cat: Category) -> Color32 {
    match cat {
        Category::Video => Color32::from_rgb(168, 44, 76),
        Category::Image => Color32::from_rgb(92, 140, 128),
        Category::Audio => Color32::from_rgb(206, 140, 72),
        Category::Document => Color32::from_rgb(92, 118, 150),
        Category::Archive => Color32::from_rgb(214, 132, 148),
        Category::Code => Color32::from_rgb(126, 92, 140),
        Category::Application => Color32::from_rgb(196, 170, 120),
        Category::System => Color32::from_rgb(128, 122, 118),
        Category::Other => Color32::from_rgb(172, 164, 158),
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
        Color32::from_rgb(150, 40, 70),
        Color32::from_rgb(92, 118, 150),
        Color32::from_rgb(196, 132, 74),
        Color32::from_rgb(126, 92, 140),
        Color32::from_rgb(92, 140, 128),
        Color32::from_rgb(206, 128, 144),
        Color32::from_rgb(140, 130, 120),
        Color32::from_rgb(186, 160, 108),
    ];
    SERIES[i % SERIES.len()]
}

/// Soft radial glow, painted behind the content: what the glass cards let
/// through. A fan of triangles fading from `color` to transparent.
pub fn glow(painter: &egui::Painter, center: egui::Pos2, radius: f32, color: Color32) {
    use egui::epaint::{Mesh, Vertex, WHITE_UV};
    const STEPS: u32 = 64;
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex {
        pos: center,
        uv: WHITE_UV,
        color,
    });
    for i in 0..=STEPS {
        let a = i as f32 / STEPS as f32 * std::f32::consts::TAU;
        mesh.vertices.push(Vertex {
            pos: center + radius * egui::vec2(a.cos(), a.sin()),
            uv: WHITE_UV,
            color: Color32::TRANSPARENT,
        });
    }
    for i in 0..STEPS {
        mesh.add_triangle(0, i + 1, i + 2);
    }
    painter.add(mesh);
}

/// The window's ambient light: two faint glows, bordeaux and plum.
pub fn backdrop(painter: &egui::Painter, rect: egui::Rect, p: &Palette, dark: bool) {
    let strength = if dark { 0.16 } else { 0.07 };
    let r = rect.width().max(rect.height()) * 0.55;
    glow(
        painter,
        rect.left_top() + egui::vec2(rect.width() * 0.18, -r * 0.25),
        r,
        p.accent.gamma_multiply(strength),
    );
    glow(
        painter,
        rect.right_bottom() + egui::vec2(-rect.width() * 0.1, r * 0.2),
        r * 0.9,
        p.accent_2.gamma_multiply(strength * 0.8),
    );
}

fn visuals(p: &Palette, dark: bool) -> Visuals {
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let r = CornerRadius::same(10);
    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(18);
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
    v.menu_corner_radius = CornerRadius::same(12);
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
            s.spacing.button_padding = egui::vec2(16.0, 6.0);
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
