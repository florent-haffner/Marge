//! Layout helpers: cards, responsive grid, titles and captions.

use egui::{CornerRadius, Margin, Response, Shadow, Stroke, Ui};

use crate::format;
use crate::ui::fonts::{Weight, text};
use crate::ui::theme::palette;

// Layout helpers

/// Rounded glass surface used for every block of content: a translucent
/// fill that lets the window's glow through, a hairline edge and, in light
/// mode, a soft shadow. No blur, so it looks the same on every system.
pub fn card(ui: &Ui) -> egui::Frame {
    let p = palette(ui.ctx());
    let dark = ui.visuals().dark_mode;
    egui::Frame::new()
        .fill(p.glass)
        .stroke(Stroke::new(1.0, if dark { p.highlight } else { p.border }))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(20))
        .shadow(if dark {
            Shadow::NONE
        } else {
            Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: p.shadow,
            }
        })
}

/// Number of columns that fit `available` with columns at least `min` wide.
pub fn columns_for(available: f32, min: f32, max: usize) -> usize {
    ((available / min).floor() as usize).clamp(1, max)
}

/// Lay out `n` blocks in a responsive grid.
pub fn grid(
    ui: &mut Ui,
    n: usize,
    min_width: f32,
    max_cols: usize,
    mut add: impl FnMut(&mut Ui, usize),
) {
    let cols = columns_for(ui.available_width(), min_width, max_cols);
    for row in 0..n.div_ceil(cols) {
        ui.columns(cols, |c| {
            for (k, col) in c.iter_mut().enumerate() {
                let i = row * cols + k;
                if i < n {
                    add(col, i);
                }
            }
        });
        if row + 1 < n.div_ceil(cols) {
            ui.add_space(4.0);
        }
    }
}

pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    let p = palette(ui.ctx());
    ui.label(text(title, 22.0, Weight::Bold).color(p.text));
    if !subtitle.is_empty() {
        ui.add_space(-4.0);
        ui.label(text(subtitle, 13.0, Weight::Regular).color(p.muted));
    }
}

/// Page title and subtitle on the left, `right` aligned to the right.
pub fn title_bar<R>(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    right: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.horizontal(|ui| {
        ui.vertical(|ui| page_header(ui, title, subtitle));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right)
            .inner
    })
    .inner
}

/// Big total with a caption above, right-aligned; `None` (still computing) shows "…".
pub fn total_figure(ui: &mut Ui, label: &str, bytes: Option<u64>) {
    let p = palette(ui.ctx());
    ui.vertical(|ui| {
        ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            caption(ui, label);
            let v = bytes.map_or_else(|| "…".to_owned(), format::size);
            ui.label(text(v, 26.0, Weight::Bold).color(p.good));
        });
    });
}

pub fn section_title(ui: &mut Ui, title: &str) {
    let p = palette(ui.ctx());
    ui.label(text(title, 14.5, Weight::Semibold).color(p.text));
    ui.add_space(2.0);
}

pub fn caption(ui: &mut Ui, s: impl Into<String>) -> Response {
    let p = palette(ui.ctx());
    ui.label(text(s, 12.0, Weight::Regular).color(p.muted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn responsive_columns() {
        assert_eq!(columns_for(1200.0, 220.0, 5), 5);
        assert_eq!(columns_for(700.0, 220.0, 5), 3);
        assert_eq!(columns_for(100.0, 220.0, 5), 1);
    }
}
