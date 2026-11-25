//! Custom widgets: cards, bar lists, donut chart and squarified treemap.

use egui::{
    Align2, Color32, CornerRadius, FontId, Margin, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui, pos2, vec2,
};

use super::theme::{category_color, palette, series_color};
use crate::model::{NodeId, Tree};
use crate::util;

/// Rounded surface used for every block of content.
pub fn card(ui: &Ui) -> egui::Frame {
    let p = palette(ui.ctx());
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
}

pub fn section_title(ui: &mut Ui, title: &str) {
    let p = palette(ui.ctx());
    ui.label(egui::RichText::new(title).size(15.0).strong().color(p.text));
    ui.add_space(4.0);
}

pub fn stat_card(ui: &mut Ui, label: &str, value: &str, hint: &str, accent: Color32) {
    let p = palette(ui.ctx());
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(4.0, 40.0), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::same(2), accent);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(egui::RichText::new(label).size(12.0).color(p.muted));
                ui.label(egui::RichText::new(value).size(22.0).strong().color(p.text));
                if !hint.is_empty() {
                    ui.label(egui::RichText::new(hint).size(11.5).color(p.muted));
                }
            });
        });
    });
}

pub fn chip(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let font = FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let size = galley.size() + vec2(14.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(255), color.gamma_multiply(0.15));
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
    resp
}

pub struct BarRow {
    pub label: String,
    pub value: u64,
    pub caption: String,
    pub color: Color32,
}

/// Horizontal bars: label, proportional bar, caption. Returns the index of
/// the clicked row, if any.
pub fn bar_list(ui: &mut Ui, rows: &[BarRow]) -> Option<usize> {
    let p = palette(ui.ctx());
    let max = rows.iter().map(|r| r.value).max().unwrap_or(1).max(1);
    let mut clicked = None;
    let label_w = 120.0_f32.min(ui.available_width() * 0.35);
    let caption_w = 150.0;
    for (i, row) in rows.iter().enumerate() {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
        if resp.hovered() {
            ui.painter()
                .rect_filled(rect.expand(2.0), CornerRadius::same(6), p.surface_hover);
        }
        let painter = ui.painter_at(rect.expand(2.0));
        painter.text(
            pos2(rect.left(), rect.center().y),
            Align2::LEFT_CENTER,
            &row.label,
            FontId::proportional(13.0),
            p.text,
        );
        let bar_area = Rect::from_min_max(
            pos2(rect.left() + label_w, rect.top() + 6.0),
            pos2(
                (rect.right() - caption_w).max(rect.left() + label_w + 10.0),
                rect.bottom() - 6.0,
            ),
        );
        painter.rect_filled(
            bar_area,
            CornerRadius::same(6),
            p.border.gamma_multiply(0.6),
        );
        let frac = row.value as f32 / max as f32;
        let mut bar = bar_area;
        bar.set_width((bar_area.width() * frac).max(if row.value > 0 { 3.0 } else { 0.0 }));
        painter.rect_filled(bar, CornerRadius::same(6), row.color);
        painter.text(
            pos2(rect.right(), rect.center().y),
            Align2::RIGHT_CENTER,
            &row.caption,
            FontId::proportional(12.5),
            p.muted,
        );
        if resp.clicked() {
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
    let side = ui.available_width().min(220.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let painter = ui.painter_at(rect);
    let c = rect.center();
    let thickness = side * 0.14;
    let radius = side / 2.0 - thickness / 2.0 - 4.0;
    let total: u64 = slices.iter().map(|s| s.1).sum();
    if total == 0 {
        painter.circle_stroke(c, radius, Stroke::new(thickness, p.border));
        return None;
    }
    let hover = resp.hover_pos().and_then(|pos| {
        let d = pos - c;
        let dist = d.length();
        if (dist - radius).abs() > thickness / 2.0 + 2.0 {
            return None;
        }
        let mut a = d.y.atan2(d.x) + std::f32::consts::FRAC_PI_2;
        if a < 0.0 {
            a += std::f32::consts::TAU;
        }
        let mut acc = 0.0;
        for (i, s) in slices.iter().enumerate() {
            acc += s.1 as f32 / total as f32 * std::f32::consts::TAU;
            if a <= acc {
                return Some(i);
            }
        }
        None
    });
    let mut start = -std::f32::consts::FRAC_PI_2;
    let gap = 0.015;
    for (i, (_, v, color)) in slices.iter().enumerate() {
        let sweep = *v as f32 / total as f32 * std::f32::consts::TAU;
        if sweep <= gap * 2.0 {
            start += sweep;
            continue;
        }
        let (a0, a1) = (start + gap, start + sweep - gap);
        let steps = ((a1 - a0) / 0.03).ceil().max(2.0) as usize;
        let r = if hover == Some(i) {
            radius + 3.0
        } else {
            radius
        };
        let w = if hover == Some(i) {
            thickness + 4.0
        } else {
            thickness
        };
        let pts: Vec<_> = (0..=steps)
            .map(|k| {
                let a = a0 + (a1 - a0) * k as f32 / steps as f32;
                c + vec2(a.cos(), a.sin()) * r
            })
            .collect();
        painter.add(Shape::line(pts, Stroke::new(w, *color)));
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
        FontId::proportional(20.0),
        p.text,
    );
    painter.text(
        c + vec2(0.0, 14.0),
        Align2::CENTER_CENTER,
        subtitle,
        FontId::proportional(11.5),
        p.muted,
    );
    hover
}

// ---------------------------------------------------------------------------
// Treemap

fn worst(row: &[f64], side: f64) -> f64 {
    let sum: f64 = row.iter().sum();
    let (mut mn, mut mx) = (f64::MAX, 0.0f64);
    for &v in row {
        mn = mn.min(v);
        mx = mx.max(v);
    }
    let s2 = sum * sum;
    let w2 = side * side;
    (w2 * mx / s2).max(s2 / (w2 * mn))
}

/// Squarified treemap layout (Bruls, Huizing, van Wijk). `values` must be
/// sorted in decreasing order; zero values get an empty rect.
pub fn squarify(values: &[f64], rect: Rect) -> Vec<Rect> {
    let n = values.len();
    let mut out = vec![Rect::NOTHING; n];
    let total: f64 = values.iter().filter(|v| **v > 0.0).sum();
    if total <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return out;
    }
    let scale = (rect.width() as f64 * rect.height() as f64) / total;
    let areas: Vec<f64> = values.iter().map(|v| v.max(0.0) * scale).collect();
    let end = areas.iter().position(|a| *a <= 0.0).unwrap_or(n);
    let (mut x0, mut y0, x1, y1) = (
        rect.left() as f64,
        rect.top() as f64,
        rect.right() as f64,
        rect.bottom() as f64,
    );
    let mut i = 0;
    while i < end {
        let (w, h) = (x1 - x0, y1 - y0);
        if w <= 0.0 || h <= 0.0 {
            break;
        }
        let side = w.min(h);
        let mut j = i + 1;
        while j < end && worst(&areas[i..=j], side) <= worst(&areas[i..j], side) {
            j += 1;
        }
        let row_sum: f64 = areas[i..j].iter().sum();
        if w >= h {
            let cw = row_sum / h;
            let mut y = y0;
            for k in i..j {
                let ch = areas[k] / cw;
                out[k] = Rect::from_min_max(
                    pos2(x0 as f32, y as f32),
                    pos2((x0 + cw) as f32, (y + ch) as f32),
                );
                y += ch;
            }
            x0 += cw;
        } else {
            let ch = row_sum / w;
            let mut x = x0;
            for k in i..j {
                let cw = areas[k] / ch;
                out[k] = Rect::from_min_max(
                    pos2(x as f32, y0 as f32),
                    pos2((x + cw) as f32, (y0 + ch) as f32),
                );
                x += cw;
            }
            y0 += ch;
        }
        i = j;
    }
    out
}

pub enum TreemapEvent {
    Focus(NodeId),
    Select(NodeId),
    Reveal(NodeId),
}

fn tile_color(tree: &Tree, id: NodeId, index: usize) -> Color32 {
    let n = tree.node(id);
    if n.is_dir {
        series_color(index)
    } else {
        category_color(n.category)
    }
}

/// Draw the treemap of `focus`'s children (two levels deep).
pub fn treemap(
    ui: &mut Ui,
    tree: &Tree,
    focus: NodeId,
    selected: Option<NodeId>,
) -> Option<TreemapEvent> {
    let p = palette(ui.ctx());
    let dark = ui.visuals().dark_mode;
    let size = ui.available_size();
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(12), p.surface);

    let children: Vec<NodeId> = tree
        .node(focus)
        .children
        .iter()
        .copied()
        .filter(|&c| tree.node(c).size > 0)
        .take(400)
        .collect();
    if children.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Dossier vide",
            FontId::proportional(14.0),
            p.muted,
        );
        return None;
    }
    let values: Vec<f64> = children.iter().map(|&c| tree.node(c).size as f64).collect();
    let rects = squarify(&values, rect.shrink(6.0));
    let hover_pos = resp.hover_pos();
    let mut hovered: Option<NodeId> = None;
    let font = FontId::proportional(12.0);
    let small = FontId::proportional(10.5);

    for (i, (&id, r)) in children.iter().zip(&rects).enumerate() {
        if !r.is_positive() {
            continue;
        }
        let r = r.shrink(1.5);
        if r.width() < 1.0 || r.height() < 1.0 {
            continue;
        }
        let n = tree.node(id);
        let base = tile_color(tree, id, i);
        let is_hover = hover_pos.is_some_and(|pos| r.contains(pos));
        let fill = if dark {
            base.gamma_multiply(0.55)
        } else {
            base.gamma_multiply(0.85)
        };
        painter.rect_filled(r, CornerRadius::same(6), fill);

        let header = 20.0;
        let mut inner_hover = None;
        if n.is_dir && r.width() > 80.0 && r.height() > 60.0 {
            let inner = Rect::from_min_max(
                pos2(r.left() + 3.0, r.top() + header),
                r.max - vec2(3.0, 3.0),
            );
            let kids: Vec<NodeId> = n
                .children
                .iter()
                .copied()
                .filter(|&c| tree.node(c).size > 0)
                .take(80)
                .collect();
            let kv: Vec<f64> = kids.iter().map(|&c| tree.node(c).size as f64).collect();
            for (j, (&kid, kr)) in kids.iter().zip(squarify(&kv, inner)).enumerate() {
                if !kr.is_positive() {
                    continue;
                }
                let kr = kr.shrink(0.75);
                let kn = tree.node(kid);
                let col = if kn.is_dir {
                    base.lerp_to_gamma(series_color(i + j + 1), 0.25)
                } else {
                    category_color(kn.category)
                };
                let kh = hover_pos.is_some_and(|pos| kr.contains(pos));
                if kh {
                    inner_hover = Some(kid);
                }
                let c = if dark {
                    col.gamma_multiply(if kh { 1.0 } else { 0.8 })
                } else {
                    col.gamma_multiply(if kh { 1.0 } else { 0.75 })
                        .lerp_to_gamma(Color32::WHITE, if kh { 0.0 } else { 0.15 })
                };
                painter.rect_filled(kr, CornerRadius::same(3), c);
                if kr.width() > 70.0 && kr.height() > 18.0 {
                    let tp = painter.with_clip_rect(kr.shrink(2.0));
                    tp.text(
                        kr.left_top() + vec2(5.0, 3.0),
                        Align2::LEFT_TOP,
                        &*kn.name,
                        small.clone(),
                        Color32::WHITE,
                    );
                }
            }
        }
        if is_hover {
            painter.rect_stroke(
                r,
                CornerRadius::same(6),
                Stroke::new(2.0, p.accent),
                StrokeKind::Inside,
            );
            hovered = Some(inner_hover.unwrap_or(id));
        }
        if selected == Some(id) {
            painter.rect_stroke(
                r,
                CornerRadius::same(6),
                Stroke::new(2.5, p.text),
                StrokeKind::Inside,
            );
        }
        if r.width() > 50.0 && r.height() > 16.0 {
            let tp = painter.with_clip_rect(r.shrink(3.0));
            let label = if n.is_dir {
                format!("📁 {}", n.name)
            } else {
                n.name.to_string()
            };
            tp.text(
                r.left_top() + vec2(6.0, 3.0),
                Align2::LEFT_TOP,
                label,
                font.clone(),
                Color32::WHITE,
            );
            if r.width() > 110.0 {
                tp.text(
                    r.right_top() + vec2(-6.0, 4.0),
                    Align2::RIGHT_TOP,
                    util::size(n.size),
                    small.clone(),
                    Color32::from_white_alpha(200),
                );
            }
        }
    }

    let mut event = None;
    if let Some(h) = hovered {
        let n = tree.node(h);
        let total = tree.node(focus).size.max(1);
        resp.clone().on_hover_ui_at_pointer(|ui| {
            ui.label(egui::RichText::new(&*n.name).strong());
            ui.label(format!(
                "{} · {:.1} % du dossier",
                util::size(n.size),
                n.size as f64 * 100.0 / total as f64
            ));
            if n.is_dir {
                ui.label(format!("{} fichiers", util::count(n.files)));
            } else {
                ui.label(format!(
                    "{} · modifié le {}",
                    n.category.label(),
                    util::date(n.mtime)
                ));
            }
            ui.label(
                egui::RichText::new("Clic : ouvrir · clic droit : révéler")
                    .small()
                    .weak(),
            );
        });
        if resp.clicked() {
            // Zoom into the top-level tile that contains the hovered node.
            let top = tree
                .ancestry(h)
                .into_iter()
                .find(|&a| tree.node(a).parent == Some(focus))
                .unwrap_or(h);
            event = Some(if tree.node(top).is_dir && tree.node(h).is_dir {
                TreemapEvent::Focus(h)
            } else if tree.node(top).is_dir {
                TreemapEvent::Focus(top)
            } else {
                TreemapEvent::Select(h)
            });
        } else if resp.secondary_clicked() {
            event = Some(TreemapEvent::Reveal(h));
        }
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squarify_fills_area() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0));
        let values = [6.0, 6.0, 4.0, 3.0, 2.0, 2.0, 1.0];
        let rects = squarify(&values, rect);
        let area: f32 = rects.iter().map(|r| r.area()).sum();
        assert!((area - rect.area()).abs() < 1.0, "{area}");
        for r in &rects {
            assert!(rect.expand(0.01).contains_rect(*r));
        }
        // Area is proportional to the value.
        assert!((rects[0].area() / rects[6].area() - 6.0).abs() < 0.01);
    }
}
