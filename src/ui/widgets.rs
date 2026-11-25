//! Reusable widgets: cards, buttons, charts, skeletons, empty states and the
//! squarified treemap.

use egui::{
    Align2, Color32, CornerRadius, Margin, Rect, Response, Sense, Shadow, Shape, Stroke,
    StrokeKind, Ui, pos2, vec2,
};

use super::fonts::{Weight, font, icon as ph, text};
use super::icons;
use super::theme::{Palette, category_color, palette, series_color};
use crate::model::{NodeId, Tree};
use crate::util;

// ---------------------------------------------------------------------------
// Layout helpers

/// Rounded surface used for every block of content.
pub fn card(ui: &Ui) -> egui::Frame {
    let p = palette(ui.ctx());
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(18))
        .shadow(Shadow {
            offset: [0, 1],
            blur: 3,
            spread: 0,
            color: p.shadow,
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

pub fn section_title(ui: &mut Ui, title: &str) {
    let p = palette(ui.ctx());
    ui.label(text(title, 14.5, Weight::Semibold).color(p.text));
    ui.add_space(2.0);
}

pub fn caption(ui: &mut Ui, s: impl Into<String>) -> Response {
    let p = palette(ui.ctx());
    ui.label(text(s, 12.0, Weight::Regular).color(p.muted))
}

// ---------------------------------------------------------------------------
// Buttons

/// Frameless icon button with a hover background.
pub fn icon_button(ui: &mut Ui, glyph: &str, tooltip: &str) -> Response {
    let p = palette(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let t = ui.ctx().animate_bool_responsive(resp.id, resp.hovered());
    if t > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(8),
            p.surface_hover.gamma_multiply(t),
        );
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        font(17.0, Weight::Regular),
        if resp.hovered() { p.text } else { p.muted },
    );
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

pub fn primary_button(ui: &mut Ui, label: &str) -> Response {
    let p = palette(ui.ctx());
    ui.add(
        egui::Button::new(text(label, 13.5, Weight::Semibold).color(Color32::WHITE))
            .fill(p.accent)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(0.0, 32.0)),
    )
}

pub fn danger_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let p = palette(ui.ctx());
    ui.add_enabled(
        enabled,
        egui::Button::new(text(label, 13.5, Weight::Semibold).color(Color32::WHITE))
            .fill(if enabled { p.danger } else { p.faint })
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(0.0, 32.0)),
    )
}

pub fn secondary_button(ui: &mut Ui, glyph: &str, label: &str) -> Response {
    let label = if glyph.is_empty() {
        label.to_owned()
    } else {
        format!("{glyph}  {label}")
    };
    ui.add(
        egui::Button::new(text(label, 13.5, Weight::Medium))
            .corner_radius(CornerRadius::same(8))
            .min_size(vec2(0.0, 32.0)),
    )
}

/// Segmented control. Returns the index clicked, if any.
pub fn segmented(ui: &mut Ui, options: &[(&str, &str)], selected: usize) -> Option<usize> {
    let p = palette(ui.ctx());
    let item = vec2(34.0, 26.0);
    let size = vec2(item.x * options.len() as f32 + 6.0, item.y + 6.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), p.border.gamma_multiply(0.6));
    // Animated selection pill.
    let x = ui
        .ctx()
        .animate_value_with_time(ui.scope_id().with("seg"), selected as f32, 0.18);
    let pill = Rect::from_min_size(rect.min + vec2(3.0 + x * item.x, 3.0), item);
    ui.painter().rect(
        pill,
        CornerRadius::same(7),
        p.surface,
        Stroke::new(1.0, p.border),
        StrokeKind::Inside,
    );
    let mut clicked = None;
    for (i, (glyph, tip)) in options.iter().enumerate() {
        let r = Rect::from_min_size(rect.min + vec2(3.0 + i as f32 * item.x, 3.0), item);
        let resp = ui
            .interact(r, ui.scope_id().with(("seg", i)), Sense::click())
            .on_hover_text(*tip);
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            *glyph,
            font(15.0, Weight::Regular),
            if i == selected { p.text } else { p.muted },
        );
        if resp.clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

pub fn chip(ui: &mut Ui, label: &str, color: Color32) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font(11.0, Weight::Semibold), color);
    let size = galley.size() + vec2(14.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(255), color.gamma_multiply(0.14));
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
    resp
}

/// Rounded square with a tinted background and an icon.
pub fn icon_badge(ui: &mut Ui, glyph: &str, color: Color32, side: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    ui.painter().rect_filled(
        r,
        CornerRadius::same((side * 0.28) as u8),
        color.gamma_multiply(0.14),
    );
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        glyph,
        font(side * 0.5, Weight::Regular),
        color,
    );
}

// ---------------------------------------------------------------------------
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

// ---------------------------------------------------------------------------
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

pub fn severity_color(s: crate::suggest::Severity, p: &Palette) -> Color32 {
    use crate::suggest::Severity;
    match s {
        Severity::High => p.danger,
        Severity::Medium => p.warn,
        Severity::Low => p.good,
    }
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

    #[test]
    fn responsive_columns() {
        assert_eq!(columns_for(1200.0, 220.0, 5), 5);
        assert_eq!(columns_for(700.0, 220.0, 5), 3);
        assert_eq!(columns_for(100.0, 220.0, 5), 1);
    }
}
