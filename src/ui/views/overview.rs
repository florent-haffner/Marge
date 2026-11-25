//! Overview: key figures and distributions of the focused folder.

use egui::{Align, CornerRadius, Layout, Sense, Ui, vec2};

use super::ellipsize;
use crate::model::{Category, ROOT};
use crate::stats::DAY;
use crate::ui::app::{FileFilter, StrataApp, View};
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{category_color, palette, series_color};
use crate::ui::widgets::{
    BarRow, bar_list, caption, card, donut, grid, section_title, severity_color, skeleton,
    stat_card,
};
use crate::util;

impl StrataApp {
    pub fn overview(&mut self, ui: &mut Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let p = palette(ui.ctx());
        let Some(stats) = self.stats().cloned() else {
            return;
        };
        let mut focus_to = None;
        let mut to_files: Option<FileFilter> = None;
        let mut to_suggestions = false;

        egui::ScrollArea::vertical()
            .id_salt("overview")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(4.0);
                // Key figures.
                let cards: [(&str, &str, String, String, egui::Color32); 5] = [
                    (
                        ph::HARD_DRIVES,
                        "Taille totale",
                        util::size(stats.total_size),
                        format!("{} dossiers", util::count(stats.dirs)),
                        p.accent,
                    ),
                    (
                        ph::FILES,
                        "Fichiers",
                        util::count(stats.files),
                        format!(
                            "{} en moyenne",
                            util::size(stats.total_size.checked_div(stats.files).unwrap_or(0))
                        ),
                        series_color(1),
                    ),
                    (
                        ph::CLOCK,
                        "Âge médian",
                        util::age(stats.median_age_days * DAY),
                        "pondéré par la taille".into(),
                        series_color(3),
                    ),
                    (
                        ph::TIMER,
                        "Données dormantes",
                        format!("{:.0} %", stats.stale_ratio * 100.0),
                        "inchangées depuis 1 an".into(),
                        if stats.stale_ratio > 0.5 {
                            p.warn
                        } else {
                            p.good
                        },
                    ),
                    (
                        ph::SPARKLE,
                        "Récupérable",
                        if self.analyzing {
                            "…".into()
                        } else {
                            util::size(self.suggestions.iter().map(|s| s.savings).sum())
                        },
                        "selon les suggestions".into(),
                        p.good,
                    ),
                ];
                grid(ui, cards.len(), 200.0, 5, |ui, i| {
                    let (g, l, v, h, c) = &cards[i];
                    stat_card(ui, g, l, v, h, *c);
                });
                ui.add_space(12.0);

                let blocks = 6;
                grid(ui, blocks, 430.0, 2, |ui, i| match i {
                    0 => {
                        card(ui).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.set_min_height(250.0);
                            section_title(ui, "Répartition par type");
                            ui.horizontal_top(|ui| {
                                let slices: Vec<_> = stats
                                    .by_category
                                    .iter()
                                    .map(|(cat, s, _)| {
                                        (cat.label().to_owned(), *s, category_color(*cat))
                                    })
                                    .collect();
                                ui.allocate_ui(vec2(190.0, 210.0), |ui| {
                                    donut(ui, &slices, &util::size(stats.total_size), "au total");
                                });
                                ui.add_space(8.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.add_space(6.0);
                                    for (cat, size, count) in &stats.by_category {
                                        let (rect, resp) = ui.allocate_exact_size(
                                            vec2(ui.available_width(), 24.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.painter().rect_filled(
                                                rect,
                                                CornerRadius::same(6),
                                                p.surface_hover,
                                            );
                                        }
                                        let painter = ui.painter_at(rect);
                                        let c = rect.left_center();
                                        painter.rect_filled(
                                            egui::Rect::from_center_size(
                                                c + vec2(8.0, 0.0),
                                                vec2(8.0, 8.0),
                                            ),
                                            CornerRadius::same(2),
                                            category_color(*cat),
                                        );
                                        painter.text(
                                            c + vec2(20.0, 0.0),
                                            egui::Align2::LEFT_CENTER,
                                            icons::category(*cat),
                                            crate::ui::fonts::font(13.0, Weight::Regular),
                                            p.muted,
                                        );
                                        painter.text(
                                            c + vec2(38.0, 0.0),
                                            egui::Align2::LEFT_CENTER,
                                            cat.label(),
                                            crate::ui::fonts::font(13.0, Weight::Regular),
                                            p.text,
                                        );
                                        painter.text(
                                            rect.right_center() - vec2(4.0, 0.0),
                                            egui::Align2::RIGHT_CENTER,
                                            format!(
                                                "{}  ·  {}",
                                                util::size(*size),
                                                util::count(*count)
                                            ),
                                            crate::ui::fonts::font(12.0, Weight::Regular),
                                            p.muted,
                                        );
                                        if resp.on_hover_text("Voir ces fichiers").clicked() {
                                            to_files = Some(FileFilter {
                                                category: Some(*cat),
                                                ..Default::default()
                                            });
                                        }
                                    }
                                });
                            });
                        });
                    }
                    1 => {
                        card(ui).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.set_min_height(250.0);
                            section_title(ui, "Âge des données");
                            caption(ui, "Volume par date de dernière modification");
                            ui.add_space(4.0);
                            let rows: Vec<BarRow> = stats
                                .by_age
                                .iter()
                                .enumerate()
                                .map(|(i, b)| BarRow {
                                    label: b.label.into(),
                                    value: b.size,
                                    caption: format!(
                                        "{} · {}",
                                        util::size(b.size),
                                        util::count(b.count)
                                    ),
                                    color: p.accent.lerp_to_gamma(p.warn, i as f32 / 5.0),
                                })
                                .collect();
                            if let Some(i) = bar_list(ui, &rows, true) {
                                const MIN_DAYS: [u32; 6] = [0, 30, 182, 365, 730, 1825];
                                to_files = Some(FileFilter {
                                    older_than_days: MIN_DAYS[i],
                                    ..Default::default()
                                });
                            }
                            if let (Some(o), Some(n)) = (stats.oldest, stats.newest) {
                                ui.add_space(2.0);
                                caption(
                                    ui,
                                    format!(
                                        "Plus ancien : {} ({}) · plus récent : {} ({})",
                                        ellipsize(&tree.node(o).name, 28),
                                        util::date(tree.node(o).mtime),
                                        ellipsize(&tree.node(n).name, 28),
                                        util::date(tree.node(n).mtime)
                                    ),
                                );
                            }
                        });
                    }
                    2 => {
                        card(ui).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            section_title(ui, "Distribution des tailles");
                            caption(ui, "Volume occupé par classe de taille de fichier");
                            ui.add_space(4.0);
                            let rows: Vec<BarRow> = stats
                                .by_size
                                .iter()
                                .enumerate()
                                .map(|(i, b)| BarRow {
                                    label: b.label.into(),
                                    value: b.size,
                                    caption: format!(
                                        "{} · {}",
                                        util::size(b.size),
                                        util::count(b.count)
                                    ),
                                    color: series_color(6)
                                        .lerp_to_gamma(series_color(4), i as f32 / 6.0),
                                })
                                .collect();
                            if let Some(i) = bar_list(ui, &rows, true) {
                                const MIN_MB: [u32; 7] = [0, 0, 1, 10, 100, 1000, 10_000];
                                to_files = Some(FileFilter {
                                    min_mb: MIN_MB[i],
                                    ..Default::default()
                                });
                            }
                        });
                    }
                    3 => {
                        card(ui).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            section_title(ui, "Extensions les plus lourdes");
                            caption(ui, "Cliquer pour lister les fichiers");
                            ui.add_space(4.0);
                            let rows: Vec<BarRow> = stats
                                .by_extension
                                .iter()
                                .take(7)
                                .map(|(ext, s, n)| BarRow {
                                    label: format!(".{ext}"),
                                    value: *s,
                                    caption: format!("{} · {}", util::size(*s), util::count(*n)),
                                    color: category_color(Category::from_extension(Some(ext))),
                                })
                                .collect();
                            if let Some(i) = bar_list(ui, &rows, true) {
                                to_files = Some(FileFilter {
                                    text: format!(".{}", stats.by_extension[i].0),
                                    ..Default::default()
                                });
                            }
                        });
                    }
                    4 => {
                        card(ui).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            section_title(ui, "Dossiers les plus lourds");
                            caption(ui, "Cliquer pour les explorer");
                            ui.add_space(4.0);
                            let rows: Vec<BarRow> = stats
                                .largest_dirs
                                .iter()
                                .take(7)
                                .enumerate()
                                .map(|(i, &id)| BarRow {
                                    label: ellipsize(&tree.node(id).name, 18),
                                    value: tree.node(id).size,
                                    caption: format!(
                                        "{} · {}",
                                        util::size(tree.node(id).size),
                                        ellipsize(
                                            &tree
                                                .display_path(tree.node(id).parent.unwrap_or(ROOT)),
                                            16
                                        )
                                    ),
                                    color: series_color(i),
                                })
                                .collect();
                            if let Some(i) = bar_list(ui, &rows, true) {
                                focus_to = Some(stats.largest_dirs[i]);
                            }
                        });
                    }
                    _ => {
                        card(ui).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                section_title(ui, "Suggestions");
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                text(
                                                    format!("Tout voir  {}", ph::ARROW_RIGHT),
                                                    12.5,
                                                    Weight::Medium,
                                                )
                                                .color(p.accent),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        to_suggestions = true;
                                    }
                                });
                            });
                            if self.analyzing {
                                caption(ui, "Recherche de doublons, de vidéos à recompresser…");
                                ui.add_space(6.0);
                                for w in [0.9, 0.7, 0.8, 0.6] {
                                    skeleton(ui, ui.available_width() * w, 14.0);
                                    ui.add_space(6.0);
                                }
                                return;
                            }
                            let shown: Vec<_> = self
                                .suggestions
                                .iter()
                                .filter(|s| !s.items.is_empty())
                                .take(5)
                                .collect();
                            if shown.is_empty() {
                                ui.label(
                                    text(
                                        format!("{}  Rien à optimiser ici", ph::CHECK_CIRCLE),
                                        13.5,
                                        Weight::Medium,
                                    )
                                    .color(p.good),
                                );
                            }
                            for s in shown {
                                let (rect, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 30.0),
                                    Sense::click(),
                                );
                                if resp.hovered() {
                                    ui.painter().rect_filled(
                                        rect.expand2(vec2(6.0, 0.0)),
                                        CornerRadius::same(6),
                                        p.surface_hover,
                                    );
                                }
                                let painter = ui.painter_at(rect.expand(2.0));
                                let c = rect.left_center();
                                painter.text(
                                    c + vec2(8.0, 0.0),
                                    egui::Align2::CENTER_CENTER,
                                    icons::suggestion(s.kind),
                                    crate::ui::fonts::font(15.0, Weight::Regular),
                                    severity_color(s.severity, &p),
                                );
                                painter.text(
                                    c + vec2(26.0, 0.0),
                                    egui::Align2::LEFT_CENTER,
                                    &s.title,
                                    crate::ui::fonts::font(13.0, Weight::Regular),
                                    p.text,
                                );
                                painter.text(
                                    rect.right_center(),
                                    egui::Align2::RIGHT_CENTER,
                                    util::size(s.savings),
                                    crate::ui::fonts::font(13.0, Weight::Semibold),
                                    severity_color(s.severity, &p),
                                );
                                if resp.clicked() {
                                    to_suggestions = true;
                                }
                            }
                        });
                    }
                });
            });

        if let Some(id) = focus_to {
            self.set_focus(id);
            self.set_view(View::Explorer);
        }
        if let Some(f) = to_files {
            self.filter = f;
            self.set_view(View::Files);
        }
        if to_suggestions {
            self.set_view(View::Suggestions);
        }
    }
}
