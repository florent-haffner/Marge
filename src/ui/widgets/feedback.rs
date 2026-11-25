//! Key figures and loading or empty states: stat cards, skeletons, progress.

use egui::{Color32, CornerRadius, Margin, Rect, Sense, Ui, pos2, vec2};

use super::{card, icon_badge};
use crate::ui::fonts::{Weight, text};
use crate::ui::theme::palette;

// Cards

pub fn stat_card(ui: &mut Ui, glyph: &str, label: &str, value: &str, hint: &str, color: Color32) {
    let p = palette(ui.ctx());
    card(ui).inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(text(label, 12.0, Weight::Medium).color(p.muted));
                ui.label(text(value, 24.0, Weight::Semibold).color(p.text));
                ui.label(
                    text(
                        if hint.is_empty() { " " } else { hint },
                        11.5,
                        Weight::Regular,
                    )
                    .color(p.faint),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                icon_badge(ui, glyph, color, 32.0);
            });
        });
    });
}

/// Placeholder bar shown while data loads, with a soft shimmer.
pub fn skeleton(ui: &mut Ui, width: f32, height: f32) {
    let p = palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let t = ui.input(|i| i.time) as f32;
    let phase = (t * 1.6).sin() * 0.5 + 0.5;
    let base = p.border.lerp_to_gamma(p.surface_hover, phase);
    ui.painter().rect_filled(rect, CornerRadius::same(6), base);
    ui.ctx().request_repaint();
}

/// Centered illustration-less empty state.
pub fn empty_state(ui: &mut Ui, glyph: &str, title: &str, body: &str) {
    let p = palette(ui.ctx());
    ui.vertical_centered(|ui| {
        ui.add_space(28.0);
        ui.label(text(glyph, 34.0, Weight::Regular).color(p.faint));
        ui.add_space(4.0);
        ui.label(text(title, 15.0, Weight::Semibold).color(p.text));
        if !body.is_empty() {
            ui.label(text(body, 12.5, Weight::Regular).color(p.muted));
        }
        ui.add_space(8.0);
    });
}

/// Indeterminate progress bar (moving segment).
pub fn indeterminate_bar(ui: &mut Ui, width: f32) {
    let p = palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(width, 4.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(2), p.border);
    let t = (ui.input(|i| i.time) as f32 * 0.7).fract();
    let seg = rect.width() * 0.3;
    let x0 = rect.left() - seg + (rect.width() + seg) * t;
    let r = Rect::from_min_max(
        pos2(x0.max(rect.left()), rect.top()),
        pos2((x0 + seg).min(rect.right()), rect.bottom()),
    );
    if r.width() > 0.0 {
        ui.painter().rect_filled(r, CornerRadius::same(2), p.accent);
    }
    ui.ctx().request_repaint();
}
