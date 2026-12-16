//! Squarified treemap of a folder, two levels deep.

use crate::i18n::{tr, trf};
use egui::{Align2, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::caption;
use crate::format;
use crate::model::{NodeId, Tree};
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{Palette, category_color, palette, series_color};

// Treemap

/// Top-level tiles drawn (the rest is too small to see).
const MAX_TILES: usize = 400;
/// Tiles drawn inside a folder tile.
const MAX_SUB_TILES: usize = 80;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// Tiles larger than zero below `id`, biggest first, at most `max`.
pub(crate) fn sized_children(tree: &Tree, id: NodeId, max: usize) -> Vec<NodeId> {
    tree.node(id)
        .children
        .iter()
        .copied()
        .filter(|&c| tree.node(c).size > 0)
        .take(max)
        .collect()
}

/// What a left click on `hovered` does: open the folder (or the top-level
/// folder that contains the hovered file), or select a top-level file.
pub(crate) fn click_event(tree: &Tree, focus: NodeId, hovered: NodeId) -> TreemapEvent {
    if tree.node(hovered).is_dir {
        return TreemapEvent::Focus(hovered);
    }
    let top = tree
        .ancestry(hovered)
        .into_iter()
        .find(|&a| tree.node(a).parent == Some(focus))
        .unwrap_or(hovered);
    if tree.node(top).is_dir {
        TreemapEvent::Focus(top)
    } else {
        TreemapEvent::Select(hovered)
    }
}

/// Drawing state shared by every tile of a frame.
struct Paint<'a> {
    painter: egui::Painter,
    tree: &'a Tree,
    dark: bool,
    /// Fade-in, 0..=1.
    alpha: f32,
    pointer: Option<egui::Pos2>,
}

impl Paint<'_> {
    fn hovered(&self, r: Rect) -> bool {
        self.pointer.is_some_and(|pos| r.contains(pos))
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
    let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click());
    let paint = Paint {
        painter: ui.painter_at(rect),
        tree,
        dark: ui.visuals().dark_mode,
        alpha: appear.clamp(0.0, 1.0),
        pointer: resp.hover_pos(),
    };
    paint
        .painter
        .rect_filled(rect, CornerRadius::same(12), p.surface);
    paint.painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );

    let children = sized_children(tree, focus, MAX_TILES);
    if children.is_empty() {
        let empty = trf("{}  Dossier vide", &[&ph::FOLDER_DASHED]);
        paint.painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            empty,
            font(14.0, Weight::Medium),
            p.muted,
        );
        return None;
    }
    // Grow tiles from 96 % to 100 % while fading in.
    let area = rect.shrink(6.0);
    let area = Rect::from_center_size(area.center(), area.size() * (0.96 + 0.04 * appear));
    let values: Vec<f64> = children.iter().map(|&c| tree.node(c).size as f64).collect();
    let mut hovered = None;
    for (i, (&id, r)) in children.iter().zip(squarify(&values, area)).enumerate() {
        if let Some(h) = tile(&paint, id, i, r, selected == Some(id), &p) {
            hovered = Some(h);
        }
    }

    let h = hovered?;
    resp.clone()
        .on_hover_ui_at_pointer(|ui| tooltip(ui, tree, h, focus));
    if resp.clicked() {
        Some(click_event(tree, focus, h))
    } else if resp.secondary_clicked() {
        Some(TreemapEvent::Reveal(h))
    } else {
        None
    }
}

/// One top-level tile and its children. Returns the hovered node, if any.
fn tile(
    paint: &Paint<'_>,
    id: NodeId,
    index: usize,
    r: Rect,
    selected: bool,
    p: &Palette,
) -> Option<NodeId> {
    if !r.is_positive() {
        return None;
    }
    let r = r.shrink(1.5);
    if r.width() < 1.0 || r.height() < 1.0 {
        return None;
    }
    let n = paint.tree.node(id);
    let base = tile_base(paint.tree, id, index);
    paint.painter.rect_filled(
        r,
        CornerRadius::same(6),
        tile_fill(base, paint.dark, false).gamma_multiply(paint.alpha),
    );
    let inner_hover = if n.is_dir && r.width() > 90.0 && r.height() > 70.0 {
        sub_tiles(paint, id, index, base, r)
    } else {
        None
    };
    let hovered = paint.hovered(r).then(|| inner_hover.unwrap_or(id));
    if hovered.is_some() {
        let stroke = Stroke::new(2.0, Color32::WHITE.gamma_multiply(0.9));
        paint
            .painter
            .rect_stroke(r, CornerRadius::same(6), stroke, StrokeKind::Inside);
    }
    if selected {
        paint.painter.rect_stroke(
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
        &paint.painter,
        r,
        &title,
        (r.width() > 80.0).then(|| format::size(n.size)),
    );
    hovered
}

/// Second level, below the tile header. Returns the hovered child, if any.
fn sub_tiles(
    paint: &Paint<'_>,
    id: NodeId,
    index: usize,
    base: Color32,
    r: Rect,
) -> Option<NodeId> {
    const HEADER: f32 = 36.0;
    let inner = Rect::from_min_max(
        pos2(r.left() + 3.0, r.top() + HEADER),
        r.max - vec2(3.0, 3.0),
    );
    let kids = sized_children(paint.tree, id, MAX_SUB_TILES);
    let values: Vec<f64> = kids
        .iter()
        .map(|&c| paint.tree.node(c).size as f64)
        .collect();
    let mut hovered = None;
    for (j, (&kid, kr)) in kids.iter().zip(squarify(&values, inner)).enumerate() {
        if !kr.is_positive() {
            continue;
        }
        let kr = kr.shrink(1.0);
        let kn = paint.tree.node(kid);
        let color = if kn.is_dir {
            base.lerp_to_gamma(series_color(index + j + 1), 0.3)
        } else {
            category_color(kn.category)
        };
        let is_hovered = paint.hovered(kr);
        if is_hovered {
            hovered = Some(kid);
        }
        let fill = tile_fill(color, paint.dark, is_hovered).gamma_multiply(paint.alpha);
        paint.painter.rect_filled(kr, CornerRadius::same(4), fill);
        if kr.width() > 70.0 && kr.height() > 20.0 {
            paint.painter.with_clip_rect(kr.shrink(2.0)).text(
                kr.left_top() + vec2(6.0, 4.0),
                Align2::LEFT_TOP,
                &*kn.name,
                font(10.5, Weight::Medium),
                Color32::from_white_alpha(235),
            );
        }
    }
    hovered
}

fn tooltip(ui: &mut Ui, tree: &Tree, id: NodeId, focus: NodeId) {
    let n = tree.node(id);
    let total = tree.node(focus).size.max(1);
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
    let share = n.size as f64 * 100.0 / total as f64;
    ui.label(text(
        trf(
            "{} · {} % de ce dossier",
            &[&format::size(n.size), &format!("{:.1}", share)],
        ),
        12.5,
        Weight::Regular,
    ));
    let detail = if n.is_dir {
        trf(
            "{} fichiers · modifié le {}",
            &[&format::count(n.files), &format::date(n.mtime)],
        )
    } else {
        trf(
            "{} · modifié le {}",
            &[&n.category.label(), &format::date(n.mtime)],
        )
    };
    caption(ui, detail);
    ui.add_space(2.0);
    caption(
        ui,
        tr("Clic : ouvrir · clic droit : révéler dans le Finder"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// root ─┬─ dir ── inner.txt
    ///       └─ top.txt
    fn sample() -> Tree {
        use crate::model::{Category, Node};
        let node = |name: &str, parent, children: Vec<NodeId>, is_dir| Node {
            name: Box::from(name),
            parent,
            children,
            size: 1,
            files: 1,
            dirs: 0,
            mtime: 0,
            atime: 0,
            is_dir,
            category: Category::Other,
            alive: true,
        };
        Tree {
            nodes: vec![
                node("/r", None, vec![1, 3], true),
                node("dir", Some(0), vec![2], true),
                node("inner.txt", Some(1), vec![], false),
                node("top.txt", Some(0), vec![], false),
            ],
            root_path: "/r".into(),
            errors: 0,
        }
    }

    #[test]
    fn clicks_open_folders_and_select_top_level_files() {
        let tree = sample();
        assert_eq!(click_event(&tree, 0, 1), TreemapEvent::Focus(1));
        assert_eq!(
            click_event(&tree, 0, 2),
            TreemapEvent::Focus(1),
            "file inside a folder tile opens the folder"
        );
        assert_eq!(click_event(&tree, 0, 3), TreemapEvent::Select(3));
        assert_eq!(sized_children(&tree, 0, 1), vec![1]);
    }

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
