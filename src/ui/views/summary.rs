//! Overview: key figures and distributions of the focused folder.
//!
//! Each card is a function returning the [`Nav`] request raised by a click.

use crate::i18n::{tr, trf};
use egui::{Align, Color32, Layout, Ui, vec2};

use super::{Nav, ellipsize};
use crate::format;
use crate::model::{Category, ROOT, Tree};
use crate::stats::{Bucket, DAY, Stats};
use crate::suggest::Suggestion;
use crate::ui::app::MargeApp;
use crate::ui::file_filter::FileFilter;
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{Palette, category_color, palette, series_color, severity_color};
use crate::ui::widgets::{
    BarRow, ValueRow, bar_list, caption, card, donut, grid, section_title, skeleton, stat_card,
    value_row, volume_card,
};

/// Minimum idle days of each age bucket (see `stats::AGE_BUCKETS`).
const AGE_FILTER_DAYS: [u32; 6] = [0, 30, 182, 365, 730, 1825];
/// Minimum size in MB of each size bucket (see `stats::SIZE_BUCKETS`).
const SIZE_FILTER_MB: [u32; 7] = [0, 0, 1, 10, 100, 1000, 10_000];
/// Rows shown in the "heaviest" cards.
const TOP_ROWS: usize = 7;

/// One of the key figures at the top of the overview.
#[derive(Debug, PartialEq)]
pub(crate) struct Figure {
    pub glyph: &'static str,
    pub label: &'static str,
    pub value: String,
    pub hint: String,
    pub color: Color32,
}

/// Key figures of a folder; `recoverable` is `None` while suggestions load.
pub(crate) fn key_figures(stats: &Stats, recoverable: Option<u64>, p: &Palette) -> [Figure; 5] {
    let average = stats.total_size.checked_div(stats.files).unwrap_or(0);
    [
        Figure {
            glyph: ph::HARD_DRIVES,
            label: tr("Taille totale"),
            value: format::size(stats.total_size),
            hint: trf("{} dossiers", &[&format::count(stats.dirs)]),
            color: p.accent,
        },
        Figure {
            glyph: ph::FILES,
            label: tr("Fichiers"),
            value: format::count(stats.files),
            hint: trf("{} en moyenne", &[&format::size(average)]),
            color: series_color(1),
        },
        Figure {
            glyph: ph::CLOCK,
            label: tr("Âge médian"),
            value: format::age(stats.median_age_days * DAY),
            hint: tr("pondéré par la taille").into(),
            color: series_color(3),
        },
        Figure {
            glyph: ph::TIMER,
            label: tr("Données dormantes"),
            value: format!("{:.0} %", stats.stale_ratio * 100.0),
            hint: tr("inchangées depuis 1 an").into(),
            color: if stats.stale_ratio > 0.5 {
                p.warn
            } else {
                p.good
            },
        },
        Figure {
            glyph: ph::SPARKLE,
            label: tr("Récupérable"),
            value: recoverable.map_or_else(|| "…".into(), format::size),
            hint: tr("selon les suggestions").into(),
            color: p.good,
        },
    ]
}

/// File filter for a click on the n-th age bucket.
pub(crate) fn age_filter(bucket: usize) -> FileFilter {
    FileFilter {
        older_than_days: AGE_FILTER_DAYS.get(bucket).copied().unwrap_or(0),
        ..FileFilter::all()
    }
}

/// File filter for a click on the n-th size bucket.
pub(crate) fn size_filter(bucket: usize) -> FileFilter {
    FileFilter {
        min_mb: SIZE_FILTER_MB.get(bucket).copied().unwrap_or(0),
        ..FileFilter::all()
    }
}

fn bucket_rows(buckets: &[Bucket], color: impl Fn(usize) -> Color32) -> Vec<BarRow> {
    buckets
        .iter()
        .enumerate()
        .map(|(i, b)| BarRow {
            label: crate::stats::bucket_label(b.label).into(),
            value: b.size,
            caption: format!("{} · {}", format::size(b.size), format::count(b.count)),
            color: color(i),
        })
        .collect()
}

impl MargeApp {
    /// Aperçu tab: what fills the analysed location.
    pub fn summary(&mut self, ui: &mut Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let Some(stats) = self.stats().cloned() else {
            return;
        };
        let volume = self.volume(&tree.path(self.focus));
        let p = palette(ui.ctx());
        let recoverable =
            (!self.analyzing).then(|| self.suggestions.iter().map(|s| s.savings).sum());
        let suggestions = (!self.analyzing).then_some(self.suggestions.as_slice());
        let mut nav = None;

        egui::ScrollArea::vertical()
            .id_salt("summary")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(4.0);
                if let Some(space) = &volume {
                    volume_card(ui, space, Some(stats.total_size));
                    ui.add_space(12.0);
                }
                let figures = key_figures(&stats, recoverable, &p);
                grid(ui, figures.len(), 200.0, 5, |ui, i| {
                    let f = &figures[i];
                    stat_card(ui, f.glyph, f.label, &f.value, &f.hint, f.color);
                });
                ui.add_space(12.0);
                grid(ui, 6, 430.0, 2, |ui, i| {
                    let clicked = match i {
                        0 => types_card(ui, &stats),
                        1 => age_card(ui, &stats, &tree, &p),
                        2 => sizes_card(ui, &stats),
                        3 => extensions_card(ui, &stats),
                        4 => folders_card(ui, &stats, &tree),
                        _ => suggestions_card(ui, suggestions, &p),
                    };
                    nav = nav.take().or(clicked);
                });
            });
        if let Some(nav) = nav {
            self.navigate(nav);
        }
    }
}

/// Card with a min height so that cards side by side line up.
fn block(ui: &mut Ui, min_height: f32, add: impl FnOnce(&mut Ui) -> Option<Nav>) -> Option<Nav> {
    card(ui)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(min_height);
            add(ui)
        })
        .inner
}

fn types_card(ui: &mut Ui, stats: &Stats) -> Option<Nav> {
    let p = palette(ui.ctx());
    block(ui, 250.0, |ui| {
        section_title(ui, tr("Répartition par type"));
        let mut nav = None;
        ui.horizontal_top(|ui| {
            let slices: Vec<_> = stats
                .by_category
                .iter()
                .map(|(cat, s, _)| (cat.label().to_owned(), *s, category_color(*cat)))
                .collect();
            ui.allocate_ui(vec2(190.0, 210.0), |ui| {
                donut(ui, &slices, &format::size(stats.total_size), tr("au total"));
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space(6.0);
                for (cat, size, count) in &stats.by_category {
                    let row = ValueRow {
                        swatch: Some(category_color(*cat)),
                        glyph: icons::category(*cat),
                        glyph_color: p.muted,
                        label: cat.label(),
                        value: format!("{}  ·  {}", format::size(*size), format::count(*count)),
                        value_color: p.muted,
                        value_weight: Weight::Regular,
                    };
                    if value_row(ui, 24.0, &row)
                        .on_hover_text(tr("Voir ces fichiers"))
                        .clicked()
                    {
                        nav = Some(Nav::Files(FileFilter {
                            category: Some(*cat),
                            ..FileFilter::all()
                        }));
                    }
                }
            });
        });
        nav
    })
}

fn age_card(ui: &mut Ui, stats: &Stats, tree: &Tree, p: &Palette) -> Option<Nav> {
    block(ui, 250.0, |ui| {
        section_title(ui, tr("Âge des données"));
        caption(ui, tr("Volume par date de dernière modification"));
        ui.add_space(4.0);
        let rows = bucket_rows(&stats.by_age, |i| {
            p.accent.lerp_to_gamma(p.warn, i as f32 / 5.0)
        });
        let nav = bar_list(ui, &rows, true).map(|i| Nav::Files(age_filter(i)));
        if let (Some(o), Some(n)) = (stats.oldest, stats.newest) {
            ui.add_space(2.0);
            caption(
                ui,
                trf(
                    "Plus ancien : {} ({}) · plus récent : {} ({})",
                    &[
                        &ellipsize(&tree.node(o).name, 28),
                        &format::date(tree.node(o).mtime),
                        &ellipsize(&tree.node(n).name, 28),
                        &format::date(tree.node(n).mtime),
                    ],
                ),
            );
        }
        nav
    })
}

fn sizes_card(ui: &mut Ui, stats: &Stats) -> Option<Nav> {
    block(ui, 0.0, |ui| {
        section_title(ui, tr("Distribution des tailles"));
        caption(ui, tr("Volume occupé par classe de taille de fichier"));
        ui.add_space(4.0);
        let rows = bucket_rows(&stats.by_size, |i| {
            series_color(6).lerp_to_gamma(series_color(4), i as f32 / 6.0)
        });
        bar_list(ui, &rows, true).map(|i| Nav::Files(size_filter(i)))
    })
}

fn extensions_card(ui: &mut Ui, stats: &Stats) -> Option<Nav> {
    block(ui, 0.0, |ui| {
        section_title(ui, tr("Extensions les plus lourdes"));
        caption(ui, tr("Cliquer pour lister les fichiers"));
        ui.add_space(4.0);
        let rows: Vec<BarRow> = stats
            .by_extension
            .iter()
            .take(TOP_ROWS)
            .map(|(ext, s, n)| BarRow {
                label: format!(".{ext}"),
                value: *s,
                caption: format!("{} · {}", format::size(*s), format::count(*n)),
                color: category_color(Category::from_extension(Some(ext))),
            })
            .collect();
        bar_list(ui, &rows, true).map(|i| {
            Nav::Files(FileFilter {
                text: format!(".{}", stats.by_extension[i].0),
                ..FileFilter::all()
            })
        })
    })
}

fn folders_card(ui: &mut Ui, stats: &Stats, tree: &Tree) -> Option<Nav> {
    block(ui, 0.0, |ui| {
        section_title(ui, tr("Dossiers les plus lourds"));
        caption(ui, tr("Cliquer pour les explorer"));
        ui.add_space(4.0);
        let rows: Vec<BarRow> = stats
            .largest_dirs
            .iter()
            .take(TOP_ROWS)
            .enumerate()
            .map(|(i, &id)| {
                let n = tree.node(id);
                let parent = tree.display_path(n.parent.unwrap_or(ROOT));
                BarRow {
                    label: ellipsize(&n.name, 18),
                    value: n.size,
                    caption: format!("{} · {}", format::size(n.size), ellipsize(&parent, 16)),
                    color: series_color(i),
                }
            })
            .collect();
        bar_list(ui, &rows, true).map(|i| Nav::Explore(stats.largest_dirs[i]))
    })
}

/// Top suggestions; `None` while they are still being computed.
fn suggestions_card(ui: &mut Ui, suggestions: Option<&[Suggestion]>, p: &Palette) -> Option<Nav> {
    block(ui, 0.0, |ui| {
        let mut nav = None;
        ui.horizontal(|ui| {
            section_title(ui, tr("Suggestions"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = text(
                    trf("Tout voir  {}", &[&ph::ARROW_RIGHT]),
                    12.5,
                    Weight::Medium,
                )
                .color(p.accent);
                if ui.add(egui::Button::new(label).frame(false)).clicked() {
                    nav = Some(Nav::Suggestions);
                }
            });
        });
        let Some(suggestions) = suggestions else {
            caption(ui, tr("Recherche de doublons, de vidéos à recompresser…"));
            ui.add_space(6.0);
            for w in [0.9, 0.7, 0.8, 0.6] {
                skeleton(ui, ui.available_width() * w, 14.0);
                ui.add_space(6.0);
            }
            return nav;
        };
        let shown: Vec<_> = suggestions
            .iter()
            .filter(|s| !s.items.is_empty())
            .take(5)
            .collect();
        if shown.is_empty() {
            let done = text(
                trf("{}  Rien à optimiser ici", &[&ph::CHECK_CIRCLE]),
                13.5,
                Weight::Medium,
            );
            ui.label(done.color(p.good));
        }
        for s in shown {
            let color = severity_color(s.severity, p);
            let row = ValueRow {
                swatch: None,
                glyph: icons::suggestion(s.kind),
                glyph_color: color,
                label: &s.title,
                value: format::size(s.savings),
                value_color: color,
                value_weight: Weight::Semibold,
            };
            if value_row(ui, 30.0, &row).clicked() {
                nav = Some(Nav::Suggestions);
            }
        }
        nav
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::LIGHT;

    #[test]
    fn bucket_clicks_map_to_file_filters() {
        assert_eq!(age_filter(0).older_than_days, 0);
        assert_eq!(age_filter(3).older_than_days, 365);
        assert_eq!(size_filter(4).min_mb, 100);
        // Out of range: no filter rather than a panic.
        assert_eq!(age_filter(99), FileFilter::all());
    }

    #[test]
    fn figures_show_loading_then_savings() {
        let stats = Stats {
            focus: ROOT,
            total_size: 4_000_000,
            files: 4,
            dirs: 2,
            by_category: Vec::new(),
            by_extension: Vec::new(),
            by_age: Vec::new(),
            by_size: Vec::new(),
            largest_dirs: Vec::new(),
            median_age_days: 10,
            stale_ratio: 0.75,
            oldest: None,
            newest: None,
        };
        let loading = key_figures(&stats, None, &LIGHT);
        assert_eq!(loading[4].value, "…");
        let ready = key_figures(&stats, Some(2_000_000), &LIGHT);
        assert_eq!(ready[0].value, "4,0\u{a0}Mo");
        assert_eq!(ready[1].hint, "1,0\u{a0}Mo en moyenne");
        assert_eq!(ready[3].color, LIGHT.warn, "75 % dormant is a warning");
        assert_eq!(ready[4].value, "2,0\u{a0}Mo");
    }
}
