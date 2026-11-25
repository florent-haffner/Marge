//! Squarified treemap of a folder, two levels deep.

use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::caption;
use crate::model::{NodeId, Tree};
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{category_color, palette, series_color};
use crate::util;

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

fn tile_base(tree: &Tree, id: NodeId, index: usize) -> Color32 {
    let n = tree.node(id);
    if n.is_dir {
        series_color(index)
    } else {
        category_color(n.category)
    }
}

fn tile_fill(base: Color32, dark: bool, hovered: bool) -> Color32 {
    let c = if dark {
        base.gamma_multiply(0.62)
    } else {
        base.gamma_multiply(0.9)
    };
    if hovered { base } else { c }
}

fn tile_label(painter: &egui::Painter, r: Rect, title: &str, size: Option<String>) {
    if r.width() < 46.0 || r.height() < 18.0 {
        return;
    }
    let tp = painter.with_clip_rect(r.shrink(3.0));
    tp.text(
        r.left_top() + vec2(7.0, 5.0),
        Align2::LEFT_TOP,
        title,
        font(12.0, Weight::Semibold),
        Color32::WHITE,
    );
    if let Some(size) = size
        && r.height() > 34.0
    {
        tp.text(
            r.left_top() + vec2(7.0, 21.0),
            Align2::LEFT_TOP,
            size,
            font(11.0, Weight::Regular),
            Color32::from_white_alpha(210),
        );
    }
}

/// Draw the treemap of `focus`'s children (two levels deep).
/// `appear` in 0..=1 fades the tiles in after a focus change.
pub fn treemap(
    ui: &mut Ui,
    tree: &Tree,
    focus: NodeId,
    selected: Option<NodeId>,
    appear: f32,
) -> Option<TreemapEvent> {
    let p = palette(ui.ctx());
    let dark = ui.visuals().dark_mode;
    let size = ui.available_size();
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(12), p.surface);
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );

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
            format!("{}  Dossier vide", ph::FOLDER_DASHED),
            font(14.0, Weight::Medium),
            p.muted,
        );
        return None;
    }
    // Grow tiles from 96 % to 100 % while fading in.
    let area = rect.shrink(6.0);
    let area = Rect::from_center_size(area.center(), area.size() * (0.96 + 0.04 * appear));
    let values: Vec<f64> = children.iter().map(|&c| tree.node(c).size as f64).collect();
    let rects = squarify(&values, area);
    let hover_pos = resp.hover_pos();
    let mut hovered: Option<NodeId> = None;
    let alpha = appear.clamp(0.0, 1.0);

    for (i, (&id, r)) in children.iter().zip(&rects).enumerate() {
        if !r.is_positive() {
            continue;
        }
        let r = r.shrink(1.5);
        if r.width() < 1.0 || r.height() < 1.0 {
            continue;
        }
        let n = tree.node(id);
        let base = tile_base(tree, id, i);
        let is_hover = hover_pos.is_some_and(|pos| r.contains(pos));
        painter.rect_filled(
            r,
            CornerRadius::same(6),
            tile_fill(base, dark, false).gamma_multiply(alpha),
        );

        let mut inner_hover = None;
        if n.is_dir && r.width() > 90.0 && r.height() > 70.0 {
            let header = 36.0;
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
                let kr = kr.shrink(1.0);
                let kn = tree.node(kid);
                let col = if kn.is_dir {
                    base.lerp_to_gamma(series_color(i + j + 1), 0.3)
                } else {
                    category_color(kn.category)
                };
                let kh = hover_pos.is_some_and(|pos| kr.contains(pos));
                if kh {
                    inner_hover = Some(kid);
                }
                painter.rect_filled(
                    kr,
                    CornerRadius::same(4),
                    tile_fill(col, dark, kh).gamma_multiply(alpha),
                );
                if kr.width() > 70.0 && kr.height() > 20.0 {
                    let tp = painter.with_clip_rect(kr.shrink(2.0));
                    tp.text(
                        kr.left_top() + vec2(6.0, 4.0),
                        Align2::LEFT_TOP,
                        &*kn.name,
                        font(10.5, Weight::Medium),
                        Color32::from_white_alpha(235),
                    );
                }
            }
        }
        if is_hover {
            painter.rect_stroke(
                r,
                CornerRadius::same(6),
                Stroke::new(2.0, Color32::WHITE.gamma_multiply(0.9)),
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
        let title = if n.is_dir {
            format!("{}  {}", ph::FOLDER_SIMPLE, n.name)
        } else {
            n.name.to_string()
        };
        tile_label(
            &painter,
            r,
            &title,
            (r.width() > 80.0).then(|| util::size(n.size)),
        );
    }

    let mut event = None;
    if let Some(h) = hovered {
        let n = tree.node(h);
        let total = tree.node(focus).size.max(1);
        resp.clone().on_hover_ui_at_pointer(|ui| {
            ui.set_max_width(320.0);
            let p = palette(ui.ctx());
            ui.horizontal(|ui| {
                let glyph = if n.is_dir {
                    ph::FOLDER_SIMPLE
                } else {
                    icons::category(n.category)
                };
                ui.label(text(glyph, 15.0, Weight::Regular).color(p.muted));
                ui.label(text(&*n.name, 13.5, Weight::Semibold));
            });
            ui.label(text(
                format!(
                    "{} · {:.1} % de ce dossier",
                    util::size(n.size),
                    n.size as f64 * 100.0 / total as f64
                ),
                12.5,
                Weight::Regular,
            ));
            if n.is_dir {
                caption(
                    ui,
                    format!(
                        "{} fichiers · modifié le {}",
                        util::count(n.files),
                        util::date(n.mtime)
                    ),
                );
            } else {
                caption(
                    ui,
                    format!(
                        "{} · modifié le {}",
                        n.category.label(),
                        util::date(n.mtime)
                    ),
                );
            }
            ui.add_space(2.0);
            caption(ui, "Clic : ouvrir · clic droit : révéler dans le Finder");
        });
        if resp.clicked() {
            let top = tree
                .ancestry(h)
                .into_iter()
                .find(|&a| tree.node(a).parent == Some(focus))
                .unwrap_or(h);
            event = Some(if tree.node(h).is_dir {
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
        assert!((rects[0].area() / rects[6].area() - 6.0).abs() < 0.01);
    }
}
