//! Files: filterable, sortable table of every file below the focused folder.

use crate::i18n::{tr, trf};
use egui::{Align, Layout, Margin, Sense, Ui};
use egui_extras::{Column, TableBuilder, TableRow};

use crate::format;
use crate::fs;
use crate::model::{Category, NodeId, Tree};
use crate::ui::app::MargeApp;
use crate::ui::file_filter::{FileFilter, SortKey};
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{Palette, category_color, palette};
use crate::ui::widgets::{caption, card, empty_state, icon_button, secondary_button};

const ROW_HEIGHT: f32 = 30.0;

/// Most files that "trash them all" accepts at once: beyond, nobody really
/// checks the list.
pub const MAX_BULK_TRASH: usize = 100;

/// What a click in the table asked for.
enum TableAction {
    Sort(SortKey),
    Trash(NodeId),
}

impl MargeApp {
    /// Filtered files, cached until the filter or the focus changes.
    fn filtered_files(&mut self, tree: &Tree) -> Vec<NodeId> {
        if let Some((f, focus, v)) = &self.files_cache
            && *f == self.filter
            && *focus == self.focus
        {
            return v.clone();
        }
        let v = self.filter.apply(tree, self.focus, crate::system::now());
        self.files_cache = Some((self.filter.clone(), self.focus, v.clone()));
        v
    }

    pub fn files(&mut self, ui: &mut Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let focus_search = std::mem::take(&mut self.focus_filter);
        filter_bar(ui, &mut self.filter, focus_search);
        ui.add_space(8.0);

        let files = self.filtered_files(&tree);
        if summary(ui, &tree, &files) {
            self.ask_trash(files.clone(), tr("Fichiers filtrés"));
        }
        ui.add_space(4.0);
        if files.is_empty() {
            if no_match(ui) {
                self.filter = FileFilter::default();
            }
            return;
        }
        match table(ui, &tree, &files, &self.filter) {
            Some(TableAction::Sort(key)) => self.filter.sort_by(key),
            Some(TableAction::Trash(id)) => {
                self.ask_trash(vec![id], format!("« {} »", tree.node(id).name));
            }
            None => {}
        }
    }
}

fn filter_bar(ui: &mut Ui, filter: &mut FileFilter, focus_search: bool) {
    let p = palette(ui.ctx());
    card(ui)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut filter.text)
                        .hint_text(trf("{}  Nom ou extension   {}", &[&ph::MAGNIFYING_GLASS, &crate::ui::cmd_key("F")]))
                        .desired_width(240.0)
                        .margin(Margin::symmetric(8, 6)),
                );
                if focus_search {
                    edit.request_focus();
                }
                category_combo(ui, &mut filter.category);
                ui.add_space(6.0);
                ui.label(text(tr("Taille ≥"), 13.0, Weight::Regular).color(p.muted));
                let size = egui::DragValue::new(&mut filter.min_mb)
                    .range(0..=100_000)
                    .suffix(" Mo");
                ui.add(size.speed(5));
                ui.add_space(6.0);
                ui.label(text(tr("Inutilisé depuis ≥"), 13.0, Weight::Regular).color(p.muted));
                let idle = egui::DragValue::new(&mut filter.older_than_days)
                    .range(0..=10_000)
                    .suffix(" j");
                ui.add(idle.speed(5));
                if *filter != FileFilter::default()
                    && icon_button(
                        ui,
                        ph::ARROW_COUNTER_CLOCKWISE,
                        tr("Revenir au filtre prudent (≥ 1 Go, inutilisés depuis 1 an)"),
                    )
                    .clicked()
                {
                    *filter = FileFilter::default();
                }
            });
            if *filter == FileFilter::default() {
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    caption(
                        ui,
                        tr("Par défaut, seuls les fichiers d'au moins 1 Go inutilisés depuis un an sont listés."),
                    );
                    if ui.link(tr("Tout afficher")).clicked() {
                        *filter = FileFilter::all();
                    }
                });
            }
        });
}

/// Why "trash them all" is not offered for these files, if it is not.
pub(crate) fn bulk_trash_refusal(count: usize) -> Option<String> {
    (count > MAX_BULK_TRASH).then(|| {
        trf("{} fichiers, c'est trop pour les vérifier : affinez les filtres (au plus {} à la fois).", &[&format::count(count as u64), &MAX_BULK_TRASH])
    })
}

fn category_combo(ui: &mut Ui, category: &mut Option<Category>) {
    let label = |c: Category| format!("{}  {}", icons::category(c), c.label());
    let selected = category.map_or_else(|| trf("{}  Toutes catégories", &[&ph::FUNNEL]), label);
    egui::ComboBox::from_id_salt("cat")
        .selected_text(selected)
        .show_ui(ui, |ui| {
            ui.selectable_value(category, None, tr("Toutes catégories"));
            for c in Category::ALL {
                ui.selectable_value(category, Some(c), label(c));
            }
        })
        .response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, tr("Catégorie")));
}

/// Count and total of the listed files. Returns `true` on "trash them all".
fn summary(ui: &mut Ui, tree: &Tree, files: &[NodeId]) -> bool {
    let total: u64 = files.iter().map(|&id| tree.node(id).size).sum();
    let mut trash_all = false;
    ui.horizontal(|ui| {
        let count = trf("{} fichiers", &[&format::count(files.len() as u64)]);
        ui.label(text(count, 13.5, Weight::Semibold));
        caption(ui, format!("· {}", format::size(total)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if files.is_empty() {
                return;
            }
            let refusal = bulk_trash_refusal(files.len());
            let button = ui.add_enabled_ui(refusal.is_none(), |ui| {
                secondary_button(ui, ph::TRASH, tr("Tout mettre à la corbeille…"))
            });
            let resp = match &refusal {
                Some(why) => button.inner.on_disabled_hover_text(why),
                None => button
                    .inner
                    .on_hover_text(tr("Les fichiers listés par ce filtre")),
            };
            trash_all = refusal.is_none() && resp.clicked();
        });
    });
    trash_all
}

/// Empty state. Returns `true` when the user resets the filters.
fn no_match(ui: &mut Ui) -> bool {
    let mut reset = false;
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        empty_state(
            ui,
            ph::MAGNIFYING_GLASS,
            tr("Aucun fichier ne correspond"),
            tr("Élargissez les filtres ou remontez dans l'arborescence."),
        );
        ui.vertical_centered(|ui| {
            reset = secondary_button(
                ui,
                ph::ARROW_COUNTER_CLOCKWISE,
                tr("Réinitialiser les filtres"),
            )
            .clicked();
        });
    });
    reset
}

fn table(ui: &mut Ui, tree: &Tree, files: &[NodeId], filter: &FileFilter) -> Option<TableAction> {
    let p = palette(ui.ctx());
    let mut action = None;
    card(ui).inner_margin(Margin::same(6)).show(ui, |ui| {
        TableBuilder::new(ui)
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
                let columns = [
                    Some((tr("Nom"), SortKey::Name)),
                    Some((tr("Taille"), SortKey::Size)),
                    None,
                    Some((tr("Modifié"), SortKey::Modified)),
                    Some((tr("Ouvert"), SortKey::Accessed)),
                ];
                for column in columns {
                    h.col(|ui| match column {
                        Some((label, key)) => {
                            if sort_header(ui, label, key, filter, &p) {
                                action = Some(TableAction::Sort(key));
                            }
                        }
                        None => {
                            ui.label(text(tr("Type"), 12.0, Weight::Semibold).color(p.muted));
                        }
                    });
                }
                h.col(|_| {});
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, files.len(), |mut row| {
                    let id = files[row.index()];
                    if let Some(a) = file_row(&mut row, tree, id, &p) {
                        action = Some(a);
                    }
                });
            });
    });
    action
}

fn sort_header(ui: &mut Ui, label: &str, key: SortKey, filter: &FileFilter, p: &Palette) -> bool {
    let active = filter.sort == key;
    let arrow = match (active, filter.desc) {
        (false, _) => "",
        (true, true) => ph::CARET_DOWN,
        (true, false) => ph::CARET_UP,
    };
    let t = text(format!("{label} {arrow}"), 12.0, Weight::Semibold).color(if active {
        p.text
    } else {
        p.muted
    });
    ui.add(egui::Button::new(t).frame(false)).clicked()
}

fn file_row(
    row: &mut TableRow<'_, '_>,
    tree: &Tree,
    id: NodeId,
    p: &Palette,
) -> Option<TableAction> {
    let n = tree.node(id);
    let muted = |s: String| text(s, 12.5, Weight::Regular).color(p.muted);
    row.col(|ui| {
        ui.label(
            text(icons::category(n.category), 15.0, Weight::Regular)
                .color(category_color(n.category)),
        );
        ui.add(egui::Label::new(text(&*n.name, 13.0, Weight::Regular)).truncate())
            .on_hover_text(tree.display_path(id));
    });
    row.col(|ui| {
        ui.label(text(format::size(n.size), 13.0, Weight::Semibold));
    });
    row.col(|ui| {
        ui.label(muted(n.category.label().into()));
    });
    row.col(|ui| {
        ui.label(muted(format::date(n.mtime)));
    });
    row.col(|ui| {
        ui.label(muted(format::date(n.atime)));
    });
    let hovered = row.response().hovered();
    let mut action = None;
    row.col(|ui| {
        if hovered || ui.ui_contains_pointer() {
            if icon_button(ui, ph::ARROW_SQUARE_OUT, tr("Révéler")).clicked() {
                fs::reveal(&tree.path(id));
            }
            if icon_button(ui, ph::TRASH, tr("Mettre à la corbeille")).clicked() {
                action = Some(TableAction::Trash(id));
            }
        }
    });
    if row.response().double_clicked() {
        fs::open(&tree.path(id));
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bulk_trash_is_refused_beyond_the_limit() {
        assert_eq!(bulk_trash_refusal(1), None);
        assert_eq!(bulk_trash_refusal(MAX_BULK_TRASH), None);
        let why = bulk_trash_refusal(250_000).expect("refused");
        assert!(why.contains("affinez les filtres"), "{why}");
    }
}
