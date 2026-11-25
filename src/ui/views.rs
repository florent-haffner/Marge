//! The four main views: overview, explorer, file list and suggestions.

use egui::{Align, Color32, CornerRadius, Layout, RichText, Sense, Ui, vec2};
use egui_extras::{Column, TableBuilder};

use super::app::{FileFilter, SortKey, StrataApp, View};
use super::theme::{category_color, palette, series_color};
use super::widgets::{
    self, BarRow, TreemapEvent, bar_list, card, chip, donut, section_title, stat_card,
};
use crate::cleanup::Group;
use crate::model::{Category, NodeId, ROOT, Tree};
use crate::stats::DAY;
use crate::suggest::{Action, Severity};
use crate::util;

impl StrataApp {
    // ---------------------------------------------------------------------
    // Overview

    pub fn overview(&mut self, ui: &mut Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let p = palette(ui.ctx());
        let Some(stats) = self.stats().cloned() else {
            return;
        };
        let mut focus_to = None;

        egui::ScrollArea::vertical()
            .id_salt("overview")
            .show(ui, |ui| {
                ui.columns(5, |c| {
                    stat_card(
                        &mut c[0],
                        "Taille totale",
                        &util::size(stats.total_size),
                        "",
                        p.accent,
                    );
                    stat_card(
                        &mut c[1],
                        "Fichiers",
                        &util::count(stats.files),
                        &format!("{} dossiers", util::count(stats.dirs)),
                        series_color(1),
                    );
                    stat_card(
                        &mut c[2],
                        "Taille moyenne",
                        &util::size(stats.total_size.checked_div(stats.files).unwrap_or(0)),
                        "par fichier",
                        series_color(2),
                    );
                    stat_card(
                        &mut c[3],
                        "Âge médian",
                        &util::age(stats.median_age_days * DAY),
                        "pondéré par la taille",
                        series_color(3),
                    );
                    stat_card(
                        &mut c[4],
                        "Données dormantes",
                        &format!("{:.0} %", stats.stale_ratio * 100.0),
                        "non modifiées depuis 1 an",
                        if stats.stale_ratio > 0.5 {
                            p.warn
                        } else {
                            p.good
                        },
                    );
                });
                ui.add_space(8.0);

                ui.columns(2, |c| {
                    card(&c[0]).show(&mut c[0], |ui| {
                        ui.set_min_width(ui.available_width());
                        section_title(ui, "Répartition par type");
                        ui.horizontal_top(|ui| {
                            let slices: Vec<_> = stats
                                .by_category
                                .iter()
                                .map(|(cat, s, _)| {
                                    (cat.label().to_owned(), *s, category_color(*cat))
                                })
                                .collect();
                            ui.allocate_ui(vec2(220.0, 230.0), |ui| {
                                donut(ui, &slices, &util::size(stats.total_size), "au total");
                            });
                            ui.vertical(|ui| {
                                ui.add_space(8.0);
                                for (cat, size, count) in &stats.by_category {
                                    ui.horizontal(|ui| {
                                        let (r, _) = ui
                                            .allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                                        ui.painter().rect_filled(
                                            r,
                                            CornerRadius::same(3),
                                            category_color(*cat),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} {}",
                                                cat.icon(),
                                                cat.label()
                                            ))
                                            .color(p.text),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} · {}",
                                                        util::size(*size),
                                                        util::count(*count)
                                                    ))
                                                    .size(12.0)
                                                    .color(p.muted),
                                                );
                                            },
                                        );
                                    });
                                }
                            });
                        });
                    });
                    card(&c[1]).show(&mut c[1], |ui| {
                        ui.set_min_width(ui.available_width());
                        section_title(ui, "Âge des données (dernière modification)");
                        let rows: Vec<BarRow> = stats
                            .by_age
                            .iter()
                            .enumerate()
                            .map(|(i, b)| BarRow {
                                label: b.label.into(),
                                value: b.size,
                                caption: format!(
                                    "{} · {} fichiers",
                                    util::size(b.size),
                                    util::count(b.count)
                                ),
                                color: p.accent.lerp_to_gamma(p.warn, i as f32 / 5.0),
                            })
                            .collect();
                        bar_list(ui, &rows);
                        ui.add_space(4.0);
                        if let (Some(o), Some(n)) = (stats.oldest, stats.newest) {
                            ui.label(
                                RichText::new(format!(
                                    "Plus ancien : {} ({}) · plus récent : {} ({})",
                                    tree.node(o).name,
                                    util::date(tree.node(o).mtime),
                                    tree.node(n).name,
                                    util::date(tree.node(n).mtime)
                                ))
                                .size(11.5)
                                .color(p.muted),
                            );
                        }
                    });
                });
                ui.add_space(8.0);

                ui.columns(2, |c| {
                    card(&c[0]).show(&mut c[0], |ui| {
                        ui.set_min_width(ui.available_width());
                        section_title(ui, "Distribution des tailles de fichiers");
                        let rows: Vec<BarRow> = stats
                            .by_size
                            .iter()
                            .enumerate()
                            .map(|(i, b)| BarRow {
                                label: b.label.into(),
                                value: b.size,
                                caption: format!(
                                    "{} · {} fichiers",
                                    util::size(b.size),
                                    util::count(b.count)
                                ),
                                color: series_color(6)
                                    .lerp_to_gamma(series_color(4), i as f32 / 6.0),
                            })
                            .collect();
                        bar_list(ui, &rows);
                        ui.label(
                            RichText::new("Barres : volume occupé par chaque classe de taille.")
                                .size(11.5)
                                .color(p.muted),
                        );
                    });
                    card(&c[1]).show(&mut c[1], |ui| {
                        ui.set_min_width(ui.available_width());
                        section_title(ui, "Extensions les plus lourdes");
                        let rows: Vec<BarRow> = stats
                            .by_extension
                            .iter()
                            .take(8)
                            .map(|(ext, s, n)| BarRow {
                                label: format!(".{ext}"),
                                value: *s,
                                caption: format!("{} · {}", util::size(*s), util::count(*n)),
                                color: category_color(Category::from_extension(Some(ext))),
                            })
                            .collect();
                        if let Some(i) = bar_list(ui, &rows) {
                            self.filter = FileFilter {
                                text: format!(".{}", stats.by_extension[i].0),
                                ..Default::default()
                            };
                            self.view = View::Files;
                        }
                    });
                });
                ui.add_space(8.0);

                ui.columns(2, |c| {
                    card(&c[0]).show(&mut c[0], |ui| {
                        ui.set_min_width(ui.available_width());
                        section_title(ui, "Dossiers les plus lourds");
                        let rows: Vec<BarRow> = stats
                            .largest_dirs
                            .iter()
                            .enumerate()
                            .map(|(i, &id)| BarRow {
                                label: ellipsize(&tree.node(id).name, 16),
                                value: tree.node(id).size,
                                caption: format!(
                                    "{} · {}",
                                    util::size(tree.node(id).size),
                                    ellipsize(
                                        &tree.display_path(tree.node(id).parent.unwrap_or(ROOT)),
                                        18
                                    )
                                ),
                                color: series_color(i),
                            })
                            .collect();
                        if let Some(i) = bar_list(ui, &rows) {
                            focus_to = Some(stats.largest_dirs[i]);
                        }
                    });
                    card(&c[1]).show(&mut c[1], |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            section_title(ui, "Suggestions");
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Tout voir →").clicked() {
                                    self.view = View::Suggestions;
                                }
                            });
                        });
                        if self.analyzing {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    RichText::new(
                                        "Recherche de doublons, de vidéos à recompresser…",
                                    )
                                    .color(p.muted),
                                );
                            });
                        }
                        let total: u64 = self.suggestions.iter().map(|s| s.savings).sum();
                        if !self.analyzing {
                            ui.label(
                                RichText::new(format!(
                                    "Jusqu'à {} récupérables",
                                    util::size(total)
                                ))
                                .size(20.0)
                                .strong()
                                .color(p.good),
                            );
                        }
                        for s in self
                            .suggestions
                            .iter()
                            .filter(|s| !s.items.is_empty())
                            .take(5)
                        {
                            ui.horizontal(|ui| {
                                ui.label(s.kind.icon());
                                ui.label(RichText::new(&s.title).color(p.text));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(util::size(s.savings))
                                            .strong()
                                            .color(severity_color(s.severity, &p)),
                                    );
                                });
                            });
                        }
                    });
                });
            });
        if let Some(id) = focus_to {
            self.set_focus(id);
            self.view = View::Explorer;
        }
    }

    // ---------------------------------------------------------------------
    // Explorer: tree on the left, treemap on the right

    pub fn explorer(&mut self, ui: &mut Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let p = palette(ui.ctx());
        let mut action: Option<TreemapEvent> = None;

        egui::Panel::left("tree-panel")
            .resizable(true)
            .default_size(380.0)
            .size_range(260.0..=700.0)
            .frame(
                egui::Frame::new()
                    .fill(p.surface)
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(8)),
            )
            .show(ui, |ui| {
                // Flatten the expanded part of the tree.
                let mut rows: Vec<(NodeId, usize)> = Vec::new();
                let mut stack = vec![(ROOT, 0usize)];
                while let Some((id, depth)) = stack.pop() {
                    rows.push((id, depth));
                    if self.expanded.contains(&id) {
                        let kids = &tree.node(id).children;
                        for &k in kids.iter().take(500).rev() {
                            stack.push((k, depth + 1));
                        }
                    }
                }
                let row_h = 24.0;
                egui::ScrollArea::vertical()
                    .id_salt("tree")
                    .auto_shrink([false, false])
                    .show_rows(ui, row_h, rows.len(), |ui, range| {
                        for &(id, depth) in &rows[range] {
                            let n = tree.node(id);
                            let (rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), row_h),
                                Sense::click(),
                            );
                            let is_focus = id == self.focus;
                            let is_sel = Some(id) == self.selected;
                            if is_focus || is_sel {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(6),
                                    p.accent_soft,
                                );
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(6),
                                    p.surface_hover,
                                );
                            }
                            let x = rect.left() + 6.0 + depth as f32 * 14.0;
                            let painter = ui.painter_at(rect);
                            let y = rect.center().y;
                            if n.is_dir && !n.children.is_empty() {
                                let open = self.expanded.contains(&id);
                                painter.text(
                                    egui::pos2(x, y),
                                    egui::Align2::LEFT_CENTER,
                                    if open { "⏷" } else { "⏵" },
                                    egui::FontId::proportional(11.0),
                                    p.muted,
                                );
                            }
                            let icon = if n.is_dir { "📁" } else { n.category.icon() };
                            painter.text(
                                egui::pos2(x + 14.0, y),
                                egui::Align2::LEFT_CENTER,
                                icon,
                                egui::FontId::proportional(13.0),
                                p.text,
                            );
                            // Share of the parent as a thin bar.
                            let parent_size = n
                                .parent
                                .map(|pa| tree.node(pa).size)
                                .unwrap_or(n.size)
                                .max(1);
                            let frac = n.size as f32 / parent_size as f32;
                            let bar_w = 60.0;
                            let size_w = 74.0;
                            let bar = egui::Rect::from_min_size(
                                egui::pos2(rect.right() - size_w - bar_w - 6.0, y - 3.0),
                                vec2(bar_w, 6.0),
                            );
                            painter.rect_filled(bar, CornerRadius::same(3), p.border);
                            let mut fill = bar;
                            fill.set_width(bar_w * frac);
                            painter.rect_filled(
                                fill,
                                CornerRadius::same(3),
                                if n.is_dir {
                                    p.accent
                                } else {
                                    category_color(n.category)
                                },
                            );
                            painter.text(
                                egui::pos2(rect.right() - 6.0, y),
                                egui::Align2::RIGHT_CENTER,
                                util::size(n.size),
                                egui::FontId::proportional(12.0),
                                p.muted,
                            );
                            let name_clip = egui::Rect::from_min_max(
                                egui::pos2(x + 34.0, rect.top()),
                                egui::pos2(bar.left() - 6.0, rect.bottom()),
                            );
                            let name = if id == ROOT {
                                tree.root_path.display().to_string()
                            } else {
                                n.name.to_string()
                            };
                            ui.painter_at(name_clip).text(
                                egui::pos2(x + 34.0, y),
                                egui::Align2::LEFT_CENTER,
                                name,
                                egui::FontId::proportional(13.0),
                                p.text,
                            );

                            if resp.clicked() {
                                if n.is_dir {
                                    if !self.expanded.insert(id) && is_focus {
                                        self.expanded.remove(&id);
                                    }
                                    self.focus = id;
                                } else {
                                    self.selected = Some(id);
                                }
                            }
                            resp.context_menu(|ui| {
                                if ui
                                    .button("Révéler dans le gestionnaire de fichiers")
                                    .clicked()
                                {
                                    util::reveal(&tree.path(id));
                                    ui.close();
                                }
                                if ui.button("Ouvrir").clicked() {
                                    util::open(&tree.path(id));
                                    ui.close();
                                }
                                if ui.button("Copier le chemin").clicked() {
                                    ui.ctx().copy_text(tree.path(id).display().to_string());
                                    ui.close();
                                }
                                if id != ROOT && ui.button("Mettre à la corbeille…").clicked() {
                                    action = None;
                                    self.ask_trash(vec![id], format!("« {} »", n.name));
                                    ui.close();
                                }
                            });
                        }
                    });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 12,
                ..Default::default()
            }))
            .show(ui, |ui| {
                let n = tree.node(self.focus);
                ui.horizontal(|ui| {
                    if let Some(parent) = n.parent
                        && ui.button("⬆ Remonter").clicked()
                    {
                        self.focus = parent;
                    }
                    ui.label(
                        RichText::new(if self.focus == ROOT {
                            tree.root_path.display().to_string()
                        } else {
                            n.name.to_string()
                        })
                        .size(17.0)
                        .strong(),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} · {} fichiers · {} dossiers",
                            util::size(n.size),
                            util::count(n.files),
                            util::count(n.dirs)
                        ))
                        .color(p.muted),
                    );
                });
                ui.add_space(4.0);
                let details_h = if self.selected.is_some() { 64.0 } else { 0.0 };
                let avail = ui.available_size() - vec2(0.0, details_h);
                ui.allocate_ui(avail, |ui| {
                    if let Some(ev) = widgets::treemap(ui, &tree, self.focus, self.selected) {
                        action = Some(ev);
                    }
                });
                if let Some(sel) = self.selected.filter(|&s| tree.node(s).alive) {
                    let sn = tree.node(sel);
                    ui.add_space(6.0);
                    card(ui)
                        .inner_margin(egui::Margin::symmetric(14, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(sn.category.icon()).size(18.0));
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.label(RichText::new(&*sn.name).strong());
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · modifié le {} · ouvert le {}",
                                            util::size(sn.size),
                                            util::date(sn.mtime),
                                            util::date(sn.atime)
                                        ))
                                        .size(12.0)
                                        .color(p.muted),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("🗑 Corbeille…").clicked() {
                                        self.ask_trash(vec![sel], format!("« {} »", sn.name));
                                    }
                                    if ui.button("Révéler").clicked() {
                                        util::reveal(&tree.path(sel));
                                    }
                                    if ui.button("Ouvrir").clicked() {
                                        util::open(&tree.path(sel));
                                    }
                                });
                            });
                        });
                }
            });

        match action {
            Some(TreemapEvent::Focus(id)) => self.set_focus(id),
            Some(TreemapEvent::Select(id)) => self.selected = Some(id),
            Some(TreemapEvent::Reveal(id)) => util::reveal(&tree.path(id)),
            None => {}
        }
    }

    // ---------------------------------------------------------------------
    // Files: filterable, sortable table

    fn filtered_files(&mut self, tree: &Tree) -> Vec<NodeId> {
        if let Some((f, focus, v)) = &self.files_cache
            && *f == self.filter
            && *focus == self.focus
        {
            return v.clone();
        }
        let f = self.filter.clone();
        let now = util::now();
        let needle = f.text.to_lowercase();
        let mut v: Vec<NodeId> = tree
            .files_under(self.focus)
            .into_iter()
            .filter(|&id| {
                let n = tree.node(id);
                (needle.is_empty() || n.name.to_lowercase().contains(&needle))
                    && f.category.is_none_or(|c| c == n.category)
                    && n.size >= u64::from(f.min_mb) << 20
                    && (f.older_than_days == 0
                        || now - n.last_used() > i64::from(f.older_than_days) * DAY)
            })
            .collect();
        match f.sort {
            SortKey::Size => v.sort_unstable_by_key(|&id| tree.node(id).size),
            SortKey::Name => v.sort_unstable_by(|&a, &b| {
                tree.node(a)
                    .name
                    .to_lowercase()
                    .cmp(&tree.node(b).name.to_lowercase())
            }),
            SortKey::Modified => v.sort_unstable_by_key(|&id| tree.node(id).mtime),
            SortKey::Accessed => v.sort_unstable_by_key(|&id| tree.node(id).atime),
        }
        if f.desc {
            v.reverse();
        }
        self.files_cache = Some((f, self.focus, v.clone()));
        v
    }

    pub fn files(&mut self, ui: &mut Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let p = palette(ui.ctx());

        card(ui)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.filter.text)
                            .hint_text("🔍 Filtrer par nom ou extension")
                            .desired_width(240.0),
                    );
                    egui::ComboBox::from_id_salt("cat")
                        .selected_text(
                            self.filter
                                .category
                                .map(|c| format!("{} {}", c.icon(), c.label()))
                                .unwrap_or_else(|| "Toutes catégories".into()),
                        )
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.filter.category,
                                None,
                                "Toutes catégories",
                            );
                            for c in Category::ALL {
                                ui.selectable_value(
                                    &mut self.filter.category,
                                    Some(c),
                                    format!("{} {}", c.icon(), c.label()),
                                );
                            }
                        });
                    ui.label("Taille ≥");
                    ui.add(
                        egui::DragValue::new(&mut self.filter.min_mb)
                            .range(0..=100_000)
                            .suffix(" Mo")
                            .speed(5),
                    );
                    ui.label("Inutilisé depuis ≥");
                    ui.add(
                        egui::DragValue::new(&mut self.filter.older_than_days)
                            .range(0..=10_000)
                            .suffix(" j")
                            .speed(5),
                    );
                    if ui.button("Réinitialiser").clicked() {
                        self.filter = FileFilter::default();
                    }
                });
            });
        ui.add_space(6.0);

        let files = self.filtered_files(&tree);
        let total: u64 = files.iter().map(|&id| tree.node(id).size).sum();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} fichiers · {}",
                    util::count(files.len() as u64),
                    util::size(total)
                ))
                .color(p.muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !files.is_empty()
                    && ui
                        .button("🗑 Tout mettre à la corbeille…")
                        .on_hover_text("Les fichiers affichés par ce filtre")
                        .clicked()
                {
                    self.ask_trash(files.clone(), "Fichiers filtrés");
                }
            });
        });

        let mut sort_click = None;
        let mut trash = None;
        card(ui).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
            let header = |ui: &mut Ui, label: &str, key: SortKey, f: &FileFilter| -> bool {
                let arrow = if f.sort == key {
                    if f.desc { " ⏷" } else { " ⏶" }
                } else {
                    ""
                };
                ui.add(
                    egui::Button::new(RichText::new(format!("{label}{arrow}")).strong())
                        .frame(false),
                )
                .clicked()
            };
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .sense(Sense::click())
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::remainder().at_least(220.0).clip(true))
                .column(Column::initial(90.0))
                .column(Column::initial(110.0))
                .column(Column::initial(95.0))
                .column(Column::initial(95.0))
                .column(Column::initial(80.0))
                .header(28.0, |mut h| {
                    h.col(|ui| {
                        if header(ui, "Nom", SortKey::Name, &self.filter) {
                            sort_click = Some(SortKey::Name);
                        }
                    });
                    h.col(|ui| {
                        if header(ui, "Taille", SortKey::Size, &self.filter) {
                            sort_click = Some(SortKey::Size);
                        }
                    });
                    h.col(|ui| {
                        ui.label(RichText::new("Type").strong());
                    });
                    h.col(|ui| {
                        if header(ui, "Modifié", SortKey::Modified, &self.filter) {
                            sort_click = Some(SortKey::Modified);
                        }
                    });
                    h.col(|ui| {
                        if header(ui, "Ouvert", SortKey::Accessed, &self.filter) {
                            sort_click = Some(SortKey::Accessed);
                        }
                    });
                    h.col(|_| {});
                })
                .body(|body| {
                    body.rows(26.0, files.len(), |mut row| {
                        let id = files[row.index()];
                        let n = tree.node(id);
                        row.col(|ui| {
                            ui.label(n.category.icon());
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.add(
                                    egui::Label::new(RichText::new(&*n.name).color(p.text))
                                        .truncate(),
                                );
                            })
                            .response
                            .on_hover_text(tree.display_path(id));
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(util::size(n.size)).strong());
                        });
                        row.col(|ui| {
                            ui.label(
                                RichText::new(n.category.label()).color(category_color(n.category)),
                            );
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(util::date(n.mtime)).color(p.muted));
                        });
                        row.col(|ui| {
                            ui.label(RichText::new(util::date(n.atime)).color(p.muted));
                        });
                        row.col(|ui| {
                            if ui.small_button("📂").on_hover_text("Révéler").clicked() {
                                util::reveal(&tree.path(id));
                            }
                            if ui
                                .small_button("🗑")
                                .on_hover_text("Mettre à la corbeille")
                                .clicked()
                            {
                                trash = Some(id);
                            }
                        });
                        if row.response().double_clicked() {
                            util::open(&tree.path(id));
                        }
                    });
                });
        });
        if let Some(k) = sort_click {
            if self.filter.sort == k {
                self.filter.desc = !self.filter.desc;
            } else {
                self.filter.sort = k;
                self.filter.desc = !matches!(k, SortKey::Name);
            }
        }
        if let Some(id) = trash {
            self.ask_trash(vec![id], format!("« {} »", tree.node(id).name));
        }
    }

    // ---------------------------------------------------------------------
    // Suggestions

    pub fn suggestions_view(&mut self, ui: &mut Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let p = palette(ui.ctx());
        let total: u64 = self.suggestions.iter().map(|s| s.savings).sum();

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Suggestions d'optimisation").size(22.0).strong());
                ui.label(RichText::new("Rien n'est supprimé sans ta confirmation ; la suppression passe par la corbeille du système, et les conversions écrivent un nouveau fichier à côté de l'original.").size(12.5).color(p.muted));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(util::size(total)).size(26.0).strong().color(p.good));
                ui.label(RichText::new("récupérables jusqu'à").color(p.muted));
            });
        });
        ui.add_space(8.0);
        if self.analyzing {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(if self.ffprobe {
                    "Analyse en cours : empreintes des doublons, inspection des vidéos avec ffprobe…"
                } else {
                    "Analyse en cours : empreintes des doublons…"
                }).color(p.muted));
            });
        } else if self.suggestions.iter().all(|s| s.items.is_empty()) {
            ui.label(
                RichText::new("✔ Rien à signaler ici : cet emplacement est déjà bien rangé.")
                    .color(p.good),
            );
        }

        let mut to_trash: Option<(Vec<NodeId>, String)> = None;
        let mut script: Option<(String, String)> = None;
        egui::ScrollArea::vertical().id_salt("sugg").show(ui, |ui| {
            for (si, s) in self.suggestions.iter().enumerate() {
                if s.items.is_empty() {
                    continue;
                }
                let open = self.open_suggestion.contains(&si);
                card(ui).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let head = ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                        ui.painter().rect_filled(
                            r,
                            CornerRadius::same(10),
                            severity_color(s.severity, &p).gamma_multiply(0.15),
                        );
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            s.kind.icon(),
                            egui::FontId::proportional(20.0),
                            p.text,
                        );
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&s.title).size(15.5).strong());
                                let (txt, col) = match s.severity {
                                    Severity::High => ("gain important", p.danger),
                                    Severity::Medium => ("gain moyen", p.warn),
                                    Severity::Low => ("gain faible", p.muted),
                                };
                                chip(ui, txt, col);
                            });
                            ui.label(
                                RichText::new(format!(
                                    "{} élément(s)",
                                    util::count(s.items.len() as u64)
                                ))
                                .size(12.0)
                                .color(p.muted),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(if open { "⏶" } else { "⏷" }).color(p.muted));
                            ui.label(
                                RichText::new(util::size(s.savings))
                                    .size(18.0)
                                    .strong()
                                    .color(severity_color(s.severity, &p)),
                            );
                        });
                    });
                    let head_resp = head.response.interact(Sense::click());
                    if head_resp.clicked() {
                        if open {
                            self.open_suggestion.remove(&si);
                        } else {
                            self.open_suggestion.insert(si);
                        }
                    }
                    if !open {
                        return;
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new(&s.detail).size(12.5).color(p.muted));
                    ui.add_space(6.0);

                    let checked = self.checked.entry(si).or_default();
                    ui.horizontal(|ui| match s.action {
                        Action::Trash => {
                            if ui.button("Tout cocher").clicked() {
                                checked.extend(s.items.iter().map(|i| i.node));
                            }
                            if ui.button("Tout décocher").clicked() {
                                checked.clear();
                            }
                            let n = checked.len();
                            let btn = egui::Button::new(
                                RichText::new(format!("🗑 Mettre {n} élément(s) à la corbeille…"))
                                    .color(Color32::WHITE),
                            )
                            .fill(if n > 0 {
                                p.danger
                            } else {
                                p.muted
                            });
                            if ui.add_enabled(n > 0, btn).clicked() {
                                to_trash =
                                    Some((checked.iter().copied().collect(), s.title.clone()));
                            }
                        }
                        Action::Script => {
                            if ui.button("📋 Copier le script").clicked() {
                                ui.ctx().copy_text(s.script());
                            }
                            if ui.button("💾 Enregistrer le script…").clicked() {
                                let name = if cfg!(windows) {
                                    "strata-optimisation.ps1"
                                } else {
                                    "strata-optimisation.sh"
                                };
                                script = Some((s.script(), name.into()));
                            }
                        }
                    });
                    ui.add_space(4.0);

                    let rows = s.items.len().min(300);
                    egui::ScrollArea::vertical()
                        .id_salt(("items", si))
                        .max_height(320.0)
                        .show_rows(ui, 30.0, rows, |ui, range| {
                            for item in &s.items[range] {
                                ui.horizontal(|ui| {
                                    ui.set_min_height(28.0);
                                    if s.action == Action::Trash {
                                        let mut on = checked.contains(&item.node);
                                        if ui.checkbox(&mut on, "").changed() {
                                            if on {
                                                checked.insert(item.node);
                                            } else {
                                                checked.remove(&item.node);
                                            }
                                        }
                                    }
                                    ui.label(
                                        RichText::new(format!("{:>9}", util::size(item.savings)))
                                            .monospace()
                                            .color(p.good),
                                    );
                                    let path = tree.display_path(item.node);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.add(
                                            egui::Label::new(RichText::new(&path).size(13.0))
                                                .truncate(),
                                        )
                                        .on_hover_text(&path);
                                        ui.label(
                                            RichText::new(&item.note).size(11.0).color(p.muted),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.small_button("📂").on_hover_text("Révéler").clicked()
                                        {
                                            util::reveal(&tree.path(item.node));
                                        }
                                        if let Some(cmd) = &item.command
                                            && ui.small_button("📋").on_hover_text(cmd).clicked()
                                        {
                                            ui.ctx().copy_text(cmd.clone());
                                        }
                                    });
                                });
                            }
                        });
                    if s.items.len() > rows {
                        ui.label(
                            RichText::new(format!(
                                "… {} autres éléments (le script et la sélection les incluent)",
                                s.items.len() - rows
                            ))
                            .size(11.5)
                            .color(p.muted),
                        );
                    }
                });
                ui.add_space(8.0);
            }
        });

        if let Some((nodes, label)) = to_trash {
            self.ask_trash(nodes, label);
        }
        if let Some((content, name)) = script
            && let Some(path) = rfd::FileDialog::new().set_file_name(&name).save_file()
        {
            match std::fs::write(&path, content) {
                Ok(()) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ =
                            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
                    }
                    self.toast(format!("Script enregistré : {}", path.display()), true);
                }
                Err(e) => self.toast(format!("Échec de l'écriture : {e}"), false),
            }
        }
    }
}

impl StrataApp {
    // ---------------------------------------------------------------------
    // Cleanup: trash, browser and developer caches

    pub fn cleanup_view(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let total: u64 = self.cleanup.iter().flatten().map(|t| t.size).sum();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Nettoyage du système").size(22.0).strong());
                ui.label(RichText::new("Corbeille, caches des navigateurs et des outils de développement : tout ce qui se régénère seul. Les cookies, mots de passe et historiques ne sont jamais touchés.").size(12.5).color(p.muted));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add_enabled(!self.cleanup_busy, egui::Button::new("⟳  Actualiser")).clicked() {
                    self.refresh_cleanup();
                }
                ui.label(RichText::new(util::size(total)).size(26.0).strong().color(p.good));
                ui.label(RichText::new("à libérer").color(p.muted));
            });
        });
        ui.add_space(8.0);
        if self.cleanup_busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Mesure des caches…").color(p.muted));
            });
        }
        let Some(targets) = self.cleanup.clone() else {
            return;
        };
        let mut ask = None;
        egui::ScrollArea::vertical().id_salt("cleanup").show(ui, |ui| {
            for group in [Group::Trash, Group::Browser, Group::Developer] {
                let items: Vec<_> = targets.iter().filter(|t| t.group == group).collect();
                if items.is_empty() {
                    continue;
                }
                ui.add_space(6.0);
                section_title(ui, group.label());
                for row in items.chunks(3) {
                    ui.columns(3, |cols| {
                        for (ui, t) in cols.iter_mut().zip(row) {
                            card(ui).show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.set_min_height(104.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(t.icon).size(22.0));
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.label(RichText::new(&t.label).strong().size(14.5).color(p.text));
                                        let sub = if t.blocked {
                                            "accès refusé par le système".to_string()
                                        } else {
                                            format!("{} fichiers", util::count(t.files))
                                        };
                                        ui.label(RichText::new(sub).size(11.5).color(p.muted));
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let col = if t.size > 1 << 30 { p.warn } else { p.text };
                                        ui.label(RichText::new(util::size(t.size)).size(17.0).strong().color(col));
                                    });
                                });
                                ui.add_space(2.0);
                                let note = if t.blocked && cfg!(target_os = "macos") {
                                    RichText::new("Autorise Strata dans Réglages › Confidentialité › Accès complet au disque.").color(p.warn)
                                } else {
                                    RichText::new(t.note).color(p.muted)
                                };
                                ui.add(egui::Label::new(note.size(11.5)).wrap());
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    let can = !self.cleanup_busy && (t.size > 0 || t.files > 0);
                                    if ui.add_enabled(can, egui::Button::new("🧹 Vider…")).clicked() {
                                        ask = Some((*t).clone());
                                    }
                                    if let Some(path) = t.paths.first()
                                        && ui.button("📂").on_hover_text("Révéler").clicked()
                                    {
                                        util::reveal(path);
                                    }
                                });
                            });
                        }
                    });
                    ui.add_space(4.0);
                }
            }
        });
        if ask.is_some() {
            self.pending_clean = ask;
        }
    }
}

fn severity_color(s: Severity, p: &super::theme::Palette) -> Color32 {
    match s {
        Severity::High => p.danger,
        Severity::Medium => p.warn,
        Severity::Low => p.good,
    }
}

fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let cut: String = s.chars().take(max - 1).collect();
        format!("{cut}…")
    }
}
