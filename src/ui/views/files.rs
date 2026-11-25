//! Files: filterable, sortable table of every file below the focused folder.

use egui::{Align, Layout, Margin, Sense, Ui};
use egui_extras::{Column, TableBuilder};

use crate::fs;
use crate::model::{Category, NodeId, Tree};
use crate::stats::DAY;
use crate::ui::app::StrataApp;
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{category_color, palette};
use crate::ui::widgets::{caption, card, empty_state, icon_button, secondary_button};
use crate::util;

/// Sort column of the file table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Size,
    Name,
    Modified,
    Accessed,
}

/// Filters of the file table (also set by clicks in the overview).
#[derive(Debug, Clone, PartialEq)]
pub struct FileFilter {
    pub text: String,
    pub category: Option<Category>,
    pub min_mb: u32,
    pub older_than_days: u32,
    pub sort: SortKey,
    pub desc: bool,
}

impl Default for FileFilter {
    fn default() -> Self {
        Self {
            text: String::new(),
            category: None,
            min_mb: 0,
            older_than_days: 0,
            sort: SortKey::Size,
            desc: true,
        }
    }
}

impl StrataApp {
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
            SortKey::Name => v.sort_unstable_by_key(|&id| tree.node(id).name.to_lowercase()),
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

        // Filter bar.
        card(ui)
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.filter.text)
                            .hint_text(format!("{}  Nom ou extension   ⌘F", ph::MAGNIFYING_GLASS))
                            .desired_width(240.0)
                            .margin(Margin::symmetric(8, 6)),
                    );
                    if std::mem::take(&mut self.focus_filter) {
                        edit.request_focus();
                    }
                    egui::ComboBox::from_id_salt("cat")
                        .selected_text(
                            self.filter
                                .category
                                .map(|c| format!("{}  {}", icons::category(c), c.label()))
                                .unwrap_or_else(|| format!("{}  Toutes catégories", ph::FUNNEL)),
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
                                    format!("{}  {}", icons::category(c), c.label()),
                                );
                            }
                        });
                    ui.add_space(6.0);
                    ui.label(text("Taille ≥", 13.0, Weight::Regular).color(p.muted));
                    ui.add(
                        egui::DragValue::new(&mut self.filter.min_mb)
                            .range(0..=100_000)
                            .suffix(" Mo")
                            .speed(5),
                    );
                    ui.add_space(6.0);
                    ui.label(text("Inutilisé depuis ≥", 13.0, Weight::Regular).color(p.muted));
                    ui.add(
                        egui::DragValue::new(&mut self.filter.older_than_days)
                            .range(0..=10_000)
                            .suffix(" j")
                            .speed(5),
                    );
                    if self.filter != FileFilter::default()
                        && icon_button(ui, ph::ARROW_COUNTER_CLOCKWISE, "Réinitialiser les filtres")
                            .clicked()
                    {
                        self.filter = FileFilter::default();
                    }
                });
            });
        ui.add_space(8.0);

        let files = self.filtered_files(&tree);
        let total: u64 = files.iter().map(|&id| tree.node(id).size).sum();
        ui.horizontal(|ui| {
            ui.label(text(
                format!("{} fichiers", util::count(files.len() as u64)),
                13.5,
                Weight::Semibold,
            ));
            caption(ui, format!("· {}", util::size(total)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !files.is_empty()
                    && secondary_button(ui, ph::TRASH, "Tout mettre à la corbeille…")
                        .on_hover_text("Les fichiers listés par ce filtre")
                        .clicked()
                {
                    self.ask_trash(files.clone(), "Fichiers filtrés");
                }
            });
        });
        ui.add_space(4.0);

        if files.is_empty() {
            card(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                empty_state(
                    ui,
                    ph::MAGNIFYING_GLASS,
                    "Aucun fichier ne correspond",
                    "Élargis les filtres ou remonte dans l'arborescence.",
                );
                ui.vertical_centered(|ui| {
                    if secondary_button(
                        ui,
                        ph::ARROW_COUNTER_CLOCKWISE,
                        "Réinitialiser les filtres",
                    )
                    .clicked()
                    {
                        self.filter = FileFilter::default();
                    }
                });
            });
            return;
        }

        let mut sort_click = None;
        let mut trash = None;
        card(ui).inner_margin(Margin::same(6)).show(ui, |ui| {
            let header =
                |ui: &mut Ui, label: &str, key: SortKey, f: &FileFilter| -> bool {
                    let (arrow, active) = if f.sort == key {
                        (if f.desc { ph::CARET_DOWN } else { ph::CARET_UP }, true)
                    } else {
                        ("", false)
                    };
                    let t = text(format!("{label} {arrow}"), 12.0, Weight::Semibold)
                        .color(if active { p.text } else { p.muted });
                    ui.add(egui::Button::new(t).frame(false)).clicked()
                };
            TableBuilder::new(ui)
                .striped(false)
                .resizable(true)
                .sense(Sense::click())
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::remainder().at_least(220.0).clip(true))
                .column(Column::initial(90.0))
                .column(Column::initial(130.0))
                .column(Column::initial(95.0))
                .column(Column::initial(95.0))
                .column(Column::exact(72.0))
                .header(30.0, |mut h| {
                    h.col(|ui| {
                        if header(ui, "Nom", SortKey::Name, &self.filter) {
                            sort_click = Some(SortKey::Name)
                        }
                    });
                    h.col(|ui| {
                        if header(ui, "Taille", SortKey::Size, &self.filter) {
                            sort_click = Some(SortKey::Size)
                        }
                    });
                    h.col(|ui| {
                        ui.label(text("Type", 12.0, Weight::Semibold).color(p.muted));
                    });
                    h.col(|ui| {
                        if header(ui, "Modifié", SortKey::Modified, &self.filter) {
                            sort_click = Some(SortKey::Modified)
                        }
                    });
                    h.col(|ui| {
                        if header(ui, "Ouvert", SortKey::Accessed, &self.filter) {
                            sort_click = Some(SortKey::Accessed)
                        }
                    });
                    h.col(|_| {});
                })
                .body(|body| {
                    body.rows(30.0, files.len(), |mut row| {
                        let id = files[row.index()];
                        let n = tree.node(id);
                        row.col(|ui| {
                            ui.label(
                                text(icons::category(n.category), 15.0, Weight::Regular)
                                    .color(category_color(n.category)),
                            );
                            ui.add(
                                egui::Label::new(text(&*n.name, 13.0, Weight::Regular)).truncate(),
                            )
                            .on_hover_text(tree.display_path(id));
                        });
                        row.col(|ui| {
                            ui.label(text(util::size(n.size), 13.0, Weight::Semibold));
                        });
                        row.col(|ui| {
                            ui.label(
                                text(n.category.label(), 12.5, Weight::Regular).color(p.muted),
                            );
                        });
                        row.col(|ui| {
                            ui.label(
                                text(util::date(n.mtime), 12.5, Weight::Regular).color(p.muted),
                            );
                        });
                        row.col(|ui| {
                            ui.label(
                                text(util::date(n.atime), 12.5, Weight::Regular).color(p.muted),
                            );
                        });
                        let hovered = row.response().hovered();
                        row.col(|ui| {
                            if hovered || ui.ui_contains_pointer() {
                                if icon_button(ui, ph::ARROW_SQUARE_OUT, "Révéler").clicked() {
                                    fs::reveal(&tree.path(id));
                                }
                                if icon_button(ui, ph::TRASH, "Mettre à la corbeille").clicked() {
                                    trash = Some(id);
                                }
                            }
                        });
                        if row.response().double_clicked() {
                            fs::open(&tree.path(id));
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
}
