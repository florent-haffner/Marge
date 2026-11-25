//! Charts: horizontal bars, donut and legend.

use egui::{Align2, Color32, CornerRadius, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};

use crate::ui::fonts::{Weight, font, text};
use crate::ui::theme::palette;
use crate::util;

// Charts

pub struct BarRow {
    pub label: String,
    pub value: u64,
    pub caption: String,
    pub color: Color32,
}

/// Horizontal bars: label, proportional bar, caption. Returns the index of
/// the clicked row, if any.
pub fn bar_list(ui: &mut Ui, rows: &[BarRow], clickable: bool) -> Option<usize> {
    let p = palette(ui.ctx());
    let max = rows.iter().map(|r| r.value).max().unwrap_or(1).max(1);
    let mut clicked = None;
    let w = ui.available_width();
    let label_w = (w * 0.28).clamp(80.0, 150.0);
    let caption_w = (w * 0.3).clamp(90.0, 160.0);
    for (i, row) in rows.iter().enumerate() {
        let sense = if clickable {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), sense);
        if clickable && resp.hovered() {
            ui.painter().rect_filled(
                rect.expand2(vec2(6.0, 1.0)),
                CornerRadius::same(6),
                p.surface_hover,
            );
        }
        let painter = ui.painter_at(rect.expand(2.0));
        painter.text(
            pos2(rect.left(), rect.center().y),
            Align2::LEFT_CENTER,
            &row.label,
            font(13.0, Weight::Regular),
            p.text,
        );
        let bar_area = Rect::from_min_max(
            pos2(rect.left() + label_w, rect.center().y - 4.0),
            pos2(
                (rect.right() - caption_w).max(rect.left() + label_w + 10.0),
                rect.center().y + 4.0,
            ),
        );
        painter.rect_filled(
            bar_area,
            CornerRadius::same(4),
            p.border.gamma_multiply(0.7),
        );
        let frac = row.value as f32 / max as f32;
        let mut bar = bar_area;
        bar.set_width((bar_area.width() * frac).max(if row.value > 0 { 4.0 } else { 0.0 }));
        painter.rect_filled(bar, CornerRadius::same(4), row.color);
        painter.text(
            pos2(rect.right(), rect.center().y),
            Align2::RIGHT_CENTER,
            &row.caption,
            font(12.0, Weight::Regular),
            p.muted,
        );
        if clickable && resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// Donut chart with the total in the middle. Returns the hovered slice.
pub fn donut(
    ui: &mut Ui,
    slices: &[(String, u64, Color32)],
    center: &str,
    sub: &str,
) -> Option<usize> {
    let p = palette(ui.ctx());
    let side = ui.available_width().min(200.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let painter = ui.painter_at(rect);
    let c = rect.center();
    let thickness = side * 0.12;
    let radius = side / 2.0 - thickness / 2.0 - 5.0;
    let total: u64 = slices.iter().map(|s| s.1).sum();
    if total == 0 {
        painter.circle_stroke(c, radius, Stroke::new(thickness, p.border));
        return None;
    }
    let tau = std::f32::consts::TAU;
    let hover = resp.hover_pos().and_then(|pos| {
        let d = pos - c;
        if (d.length() - radius).abs() > thickness / 2.0 + 3.0 {
            return None;
        }
        let mut a = d.y.atan2(d.x) + std::f32::consts::FRAC_PI_2;
        if a < 0.0 {
            a += tau;
        }
        let mut acc = 0.0;
        slices.iter().position(|s| {
            acc += s.1 as f32 / total as f32 * tau;
            a <= acc
        })
    });
    let mut start = -std::f32::consts::FRAC_PI_2;
    let gap = 0.018;
    for (i, (_, v, color)) in slices.iter().enumerate() {
        let sweep = *v as f32 / total as f32 * tau;
        if sweep <= gap * 2.0 {
            start += sweep;
            continue;
        }
        let (a0, a1) = (start + gap, start + sweep - gap);
        let steps = ((a1 - a0) / 0.025).ceil().max(2.0) as usize;
        let grow = ui
            .ctx()
            .animate_bool_responsive(ui.scope_id().with(("donut", i)), hover == Some(i));
        let r = radius + 3.0 * grow;
        let w = thickness + 4.0 * grow;
        let fade = if hover.is_some() && hover != Some(i) {
            0.45
        } else {
            1.0
        };
        let pts: Vec<_> = (0..=steps)
            .map(|k| {
                let a = a0 + (a1 - a0) * k as f32 / steps as f32;
                c + vec2(a.cos(), a.sin()) * r
            })
            .collect();
        painter.add(Shape::line(pts, Stroke::new(w, color.gamma_multiply(fade))));
        start += sweep;
    }
    let (title, subtitle) = match hover {
        Some(i) => (
            util::size(slices[i].1),
            format!(
                "{} · {:.0} %",
                slices[i].0,
                slices[i].1 as f64 * 100.0 / total as f64
            ),
        ),
        None => (center.to_owned(), sub.to_owned()),
    };
    painter.text(
        c - vec2(0.0, 8.0),
        Align2::CENTER_CENTER,
        title,
        font(20.0, Weight::Semibold),
        p.text,
    );
    painter.text(
        c + vec2(0.0, 14.0),
        Align2::CENTER_CENTER,
        subtitle,
        font(11.5, Weight::Regular),
        p.muted,
    );
    hover
}

/// Small color legend.
pub fn legend(ui: &mut Ui, items: &[(String, Color32)]) {
    let p = palette(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        for (label, color) in items {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (r, _) = ui.allocate_exact_size(vec2(9.0, 9.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(3), *color);
                ui.label(text(label.as_str(), 11.5, Weight::Regular).color(p.muted));
            });
        }
    });
}
