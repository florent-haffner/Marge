//! Charts: horizontal bars, donut, legend and volume capacity.

use crate::i18n::{tr, trf};
use egui::{Align2, Color32, CornerRadius, Margin, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};

use super::{card, icon_badge};
use crate::format;
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::theme::{Palette, palette};
use crate::volume::Space;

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
            format::size(slices[i].1),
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

/// One share of a volume: label, bytes, color.
#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    pub label: &'static str,
    pub value: u64,
    pub color: Color32,
}

/// Shares of a volume, in bar order: the scanned folder when given (never
/// more than the used space), the rest of the used space, then the free space.
pub fn volume_shares(space: &Space, folder: Option<u64>, p: &Palette) -> Vec<Share> {
    let used = space.used();
    let mut out = Vec::with_capacity(3);
    match folder {
        Some(f) => {
            let f = f.min(used);
            out.push(Share {
                label: tr("Ce dossier"),
                value: f,
                color: p.accent,
            });
            out.push(Share {
                label: tr("Reste du disque"),
                value: used - f,
                color: p.muted.gamma_multiply(0.55),
            });
        }
        None => out.push(Share {
            label: tr("Utilisé"),
            value: used,
            color: p.accent,
        }),
    }
    out.push(Share {
        label: tr("Libre"),
        value: space.available,
        color: p.good.gamma_multiply(0.45),
    });
    out
}

/// Card comparing used and free space of a volume, with the scanned folder's
/// share when `folder` is given.
pub fn volume_card(ui: &mut Ui, space: &Space, folder: Option<u64>) {
    let p = palette(ui.ctx());
    let tight = space.used_ratio() > 0.9;
    card(ui).inner_margin(Margin::same(16)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            icon_badge(
                ui,
                ph::HARD_DRIVES,
                if tight { p.warn } else { p.accent },
                28.0,
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(text(tr("Espace disque"), 12.0, Weight::Medium).color(p.muted));
                ui.label(
                    text(
                        trf(
                            "{} libres sur {}",
                            &[&format::size(space.available), &format::size(space.total)],
                        ),
                        17.0,
                        Weight::Semibold,
                    )
                    .color(if tight { p.warn } else { p.text }),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    text(
                        trf(
                            "{} % utilisés",
                            &[&format!("{:.0}", space.used_ratio() * 100.0)],
                        ),
                        12.0,
                        Weight::Medium,
                    )
                    .color(p.muted),
                );
            });
        });
        ui.add_space(10.0);
        let shares = volume_shares(space, folder, &p);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::same(5), p.border);
        let total = space.total.max(1) as f32;
        let mut x = rect.left();
        for s in &shares {
            let w = rect.width() * s.value as f32 / total;
            let seg = Rect::from_min_max(
                pos2(x, rect.top()),
                pos2((x + w).min(rect.right()), rect.bottom()),
            );
            painter.rect_filled(seg, CornerRadius::ZERO, s.color);
            x += w;
        }
        resp.on_hover_text(
            shares
                .iter()
                .map(|s| format!("{} : {}", s.label, format::size(s.value)))
                .collect::<Vec<_>>()
                .join("\n"),
        );
        ui.add_space(8.0);
        legend(
            ui,
            &shares
                .iter()
                .map(|s| (format!("{} · {}", s.label, format::size(s.value)), s.color))
                .collect::<Vec<_>>(),
        );
    });
}

/// Rounded progress track with a filled share, thinner and calmer than
/// egui's progress bar.
pub fn progress_track(ui: &mut Ui, fraction: f32, color: Color32) {
    let p = palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), p.border);
    let f = ui.ctx().animate_value_with_time(
        ui.scope_id().with("track"),
        fraction.clamp(0.0, 1.0),
        0.4,
    );
    if f > 0.0 {
        let mut fill = rect;
        fill.set_width((rect.width() * f).max(rect.height()));
        painter.rect_filled(fill, CornerRadius::same(4), color);
    }
}

/// Small area chart of `values`, scaled to their maximum.
pub fn sparkline(ui: &mut Ui, values: &[f32], height: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let max = values.iter().copied().fold(0.0_f32, f32::max);
    if values.len() < 2 || max <= 0.0 {
        return;
    }
    let step = rect.width() / (values.len() - 1) as f32;
    let points: Vec<egui::Pos2> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            egui::pos2(
                rect.left() + i as f32 * step,
                rect.bottom() - v / max * (rect.height() - 4.0),
            )
        })
        .collect();
    let painter = ui.painter();
    // Area under the line, as vertical strips (convex pieces).
    for w in points.windows(2) {
        let quad = vec![
            w[0],
            w[1],
            egui::pos2(w[1].x, rect.bottom()),
            egui::pos2(w[0].x, rect.bottom()),
        ];
        painter.add(egui::Shape::convex_polygon(
            quad,
            color.gamma_multiply(0.12),
            Stroke::NONE,
        ));
    }
    painter.add(egui::Shape::line(points, Stroke::new(1.5, color)));
}

/// Large ring of a disk: used space in bordeaux, the part that can be freed
/// in plum at its end, free space as the track. The free share is written
/// in the middle.
pub fn disk_ring(ui: &mut Ui, space: &Space, freeable: u64, side: f32) {
    let p = palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let painter = ui.painter_at(rect.expand(4.0));
    let c = rect.center();
    let thickness = side * 0.085;
    let radius = side / 2.0 - thickness / 2.0 - 2.0;
    painter.circle_stroke(
        c,
        radius,
        Stroke::new(thickness, p.border.gamma_multiply(0.8)),
    );
    let tau = std::f32::consts::TAU;
    let appear = ui
        .ctx()
        .animate_value_with_time(ui.scope_id().with("ring"), 1.0, 0.8);
    let used = space.used_ratio() * appear;
    let free_part = (freeable as f64 / space.total.max(1) as f64) as f32 * appear;
    let arc = |from: f32, to: f32, color: Color32| {
        if to - from <= 0.0005 {
            return;
        }
        let (a0, a1) = (
            -std::f32::consts::FRAC_PI_2 + from * tau,
            -std::f32::consts::FRAC_PI_2 + to * tau,
        );
        let steps = ((a1 - a0) / 0.02).ceil().max(2.0) as usize;
        let pts: Vec<_> = (0..=steps)
            .map(|k| {
                let a = a0 + (a1 - a0) * k as f32 / steps as f32;
                c + vec2(a.cos(), a.sin()) * radius
            })
            .collect();
        painter.add(Shape::line(pts, Stroke::new(thickness, color)));
        // Rounded caps.
        painter.circle_filled(
            c + vec2(a0.cos(), a0.sin()) * radius,
            thickness / 2.0,
            color,
        );
        painter.circle_filled(
            c + vec2(a1.cos(), a1.sin()) * radius,
            thickness / 2.0,
            color,
        );
    };
    let keep = (used - free_part).max(0.0);
    arc(0.0, keep, p.accent);
    arc(keep, used, p.accent_2);
    let free = 1.0 - space.used_ratio();
    painter.text(
        c - vec2(0.0, side * 0.06),
        Align2::CENTER_CENTER,
        format!("{:.0} %", free * 100.0),
        font(side * 0.2, Weight::Bold),
        p.text,
    );
    painter.text(
        c + vec2(0.0, side * 0.1),
        Align2::CENTER_CENTER,
        crate::i18n::tr("libre"),
        font(13.0, Weight::Medium),
        p.muted,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::LIGHT;

    fn values(shares: &[Share]) -> Vec<(&'static str, u64)> {
        shares.iter().map(|s| (s.label, s.value)).collect()
    }

    #[test]
    fn volume_shares_split_used_and_free() {
        let space = Space {
            total: 1000,
            available: 400,
        };
        assert_eq!(
            values(&volume_shares(&space, None, &LIGHT)),
            [("Utilisé", 600), ("Libre", 400)]
        );
        assert_eq!(
            values(&volume_shares(&space, Some(250), &LIGHT)),
            [
                ("Ce dossier", 250),
                ("Reste du disque", 350),
                ("Libre", 400)
            ]
        );
    }

    #[test]
    fn folder_share_never_exceeds_used_space() {
        let space = Space {
            total: 1000,
            available: 900,
        };
        let shares = volume_shares(&space, Some(5000), &LIGHT);
        assert_eq!(
            values(&shares),
            [("Ce dossier", 100), ("Reste du disque", 0), ("Libre", 900)]
        );
        assert_eq!(shares.iter().map(|s| s.value).sum::<u64>(), space.total);
    }
}
