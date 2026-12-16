//! Explorer: expandable tree on the left, treemap of the focused folder on the right.
//!
//! Every part returns an [`Action`]; [`MargeApp::apply_explorer`] applies it.

use crate::i18n::{tr, trf};
use std::collections::HashSet;

use egui::{Align, Align2, Color32, CornerRadius, Layout, Margin, Rect, Response, Ui, pos2, vec2};

use crate::format;
use crate::fs;
use crate::model::{Category, NodeId, ROOT, Tree};
use crate::ui::app::MargeApp;
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{Palette, category_color, palette};
use crate::ui::widgets::{
    self, TreemapEvent, caption, card, icon_button, legend, list_row, secondary_button,
};

const ROW_HEIGHT: f32 = 26.0;
/// Children listed per folder in the tree (the treemap shows the rest).
const MAX_CHILDREN: usize = 500;
/// Duration of the treemap fade-in after a focus change, in seconds.
const APPEAR_SECS: f32 = 0.22;

/// What the user asked for in the explorer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Click on a tree row: open a folder (or fold it again), select a file.
    Click(NodeId),
    Focus(NodeId),
    Select(NodeId),
    Deselect,
    Reveal(NodeId),
    Open(NodeId),
    Trash(NodeId),
}

impl From<TreemapEvent> for Action {
    fn from(ev: TreemapEvent) -> Self {
        match ev {
            TreemapEvent::Focus(id) => Action::Focus(id),
            TreemapEvent::Select(id) => Action::Select(id),
            TreemapEvent::Reveal(id) => Action::Reveal(id),
        }
    }
}

/// Rows of the tree: every node whose ancestors are all expanded, with its depth.
pub(crate) fn visible_rows(tree: &Tree, expanded: &HashSet<NodeId>) -> Vec<(NodeId, usize)> {
    let mut rows = Vec::new();
    let mut stack = vec![(ROOT, 0usize)];
    while let Some((id, depth)) = stack.pop() {
        rows.push((id, depth));
        if expanded.contains(&id) {
            for &k in tree.node(id).children.iter().take(MAX_CHILDREN).rev() {
                stack.push((k, depth + 1));
            }
        }
    }
    rows
}

/// Name shown for a node: the scanned folder's own name for the root.
pub(crate) fn node_title(tree: &Tree, id: NodeId) -> String {
    if id == ROOT {
        crate::system::fs::folder_name(&tree.root_path)
    } else {
        tree.node(id).name.to_string()
    }
}

impl MargeApp {
    pub fn explorer(&mut self, ui: &mut Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let mut action = None;
        egui::Panel::left("tree-panel")
            .resizable(true)
            .default_size(340.0)
            .size_range(240.0..=640.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(Margin {
                right: 14,
                ..Default::default()
            }))
            .show(ui, |ui| {
                action = tree_panel(ui, &tree, &self.expanded, self.focus, self.selected);
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| {
                let appear = (self.focus_changed.elapsed().as_secs_f32() / APPEAR_SECS).min(1.0);
                if appear < 1.0 {
                    ui.ctx().request_repaint();
                }
                let picked = map_panel(ui, &tree, self.focus, self.selected, appear);
                action = action.or(picked);
            });
        if let Some(action) = action {
            self.apply_explorer(&tree, action);
        }
    }

    fn apply_explorer(&mut self, tree: &Tree, action: Action) {
        match action {
            Action::Click(id) if tree.node(id).is_dir => {
                // A second click on the open folder folds it.
                if !self.expanded.insert(id) && id == self.focus {
                    self.expanded.remove(&id);
                }
                self.set_focus(id);
            }
            Action::Click(id) | Action::Select(id) => self.selected = Some(id),
            Action::Focus(id) => self.set_focus(id),
            Action::Deselect => self.selected = None,
            Action::Reveal(id) => fs::reveal(&tree.path(id)),
            Action::Open(id) => fs::open(&tree.path(id)),
            Action::Trash(id) => self.ask_trash(vec![id], format!("« {} »", tree.node(id).name)),
        }
    }
}

// ---------------------------------------------------------------------------
// Tree

fn tree_panel(
    ui: &mut Ui,
    tree: &Tree,
    expanded: &HashSet<NodeId>,
    focus: NodeId,
    selected: Option<NodeId>,
) -> Option<Action> {
    let rows = visible_rows(tree, expanded);
    let mut action = None;
    card(ui).inner_margin(Margin::same(6)).show(ui, |ui| {
        ui.set_min_size(ui.available_size());
        egui::ScrollArea::vertical()
            .id_salt("tree")
            .auto_shrink([false, false])
            .show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
                for &(id, depth) in &rows[range] {
                    let row = TreeRow {
                        id,
                        depth,
                        open: expanded.contains(&id),
                        focused: id == focus,
                        selected: Some(id) == selected,
                    };
                    action = action.or(tree_row(ui, tree, &row));
                }
            });
    });
    action
}

struct TreeRow {
    id: NodeId,
    depth: usize,
    open: bool,
    focused: bool,
    selected: bool,
}

fn tree_row(ui: &mut Ui, tree: &Tree, row: &TreeRow) -> Option<Action> {
    let p = palette(ui.ctx());
    let n = tree.node(row.id);
    let (rect, resp) = list_row(ui, ROW_HEIGHT, row.focused || row.selected);
    let painter = ui.painter_at(rect);
    let x = rect.left() + 8.0 + row.depth as f32 * 14.0;
    let y = rect.center().y;
    if n.is_dir && !n.children.is_empty() {
        let caret = if row.open {
            ph::CARET_DOWN
        } else {
            ph::CARET_RIGHT
        };
        painter.text(
            pos2(x + 4.0, y),
            Align2::CENTER_CENTER,
            caret,
            font(11.0, Weight::Regular),
            p.faint,
        );
    }
    let (glyph, color) = if n.is_dir {
        (
            ph::FOLDER_SIMPLE,
            if row.focused { p.accent } else { p.muted },
        )
    } else {
        (icons::category(n.category), category_color(n.category))
    };
    painter.text(
        pos2(x + 20.0, y),
        Align2::CENTER_CENTER,
        glyph,
        font(14.0, Weight::Regular),
        color,
    );
    let bar = share_bar(&painter, tree, row.id, rect, &p);
    painter.text(
        pos2(rect.right() - 6.0, y),
        Align2::RIGHT_CENTER,
        format::size(n.size),
        font(12.0, Weight::Regular),
        p.muted,
    );
    let name_clip = Rect::from_min_max(
        pos2(x + 32.0, rect.top()),
        pos2(bar.left() - 6.0, rect.bottom()),
    );
    let weight = if row.focused {
        Weight::Semibold
    } else {
        Weight::Regular
    };
    let title = node_title(tree, row.id);
    ui.painter_at(name_clip).text(
        pos2(x + 32.0, y),
        Align2::LEFT_CENTER,
        &title,
        font(13.0, weight),
        p.text,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TreeItem, true, &title));

    let mut action = resp.clicked().then_some(Action::Click(row.id));
    resp.context_menu(|ui| action = row_menu(ui, tree, row.id, &p).or(action));
    action
}

/// Thin bar showing the node's share of its parent. Returns its rect.
fn share_bar(painter: &egui::Painter, tree: &Tree, id: NodeId, rect: Rect, p: &Palette) -> Rect {
    const BAR_W: f32 = 44.0;
    const SIZE_W: f32 = 66.0;
    let n = tree.node(id);
    let parent_size = n.parent.map_or(n.size, |pa| tree.node(pa).size).max(1);
    let y = rect.center().y;
    let bar = Rect::from_min_size(
        pos2(rect.right() - SIZE_W - BAR_W - 4.0, y - 2.0),
        vec2(BAR_W, 4.0),
    );
    painter.rect_filled(bar, CornerRadius::same(2), p.border);
    let mut fill = bar;
    fill.set_width(BAR_W * n.size as f32 / parent_size as f32);
    let color = if n.is_dir {
        p.accent
    } else {
        category_color(n.category)
    };
    painter.rect_filled(fill, CornerRadius::same(2), color);
    bar
}

fn row_menu(ui: &mut Ui, tree: &Tree, id: NodeId, p: &Palette) -> Option<Action> {
    let mut action = None;
    let mut item = |ui: &mut Ui, label: egui::RichText, a: Action| {
        if ui.button(label).clicked() {
            action = Some(a);
            ui.close();
        }
    };
    item(
        ui,
        trf("{}  Révéler", &[&ph::ARROW_SQUARE_OUT]).into(),
        Action::Reveal(id),
    );
    item(ui, trf("{}  Ouvrir", &[&ph::EYE]).into(), Action::Open(id));
    if ui
        .button(trf("{}  Copier le chemin", &[&ph::COPY]))
        .clicked()
    {
        ui.ctx().copy_text(tree.path(id).display().to_string());
        ui.close();
    }
    if id != ROOT {
        ui.separator();
        let label = text(
            trf("{}  Mettre à la corbeille…", &[&ph::TRASH]),
            13.5,
            Weight::Regular,
        )
        .color(p.danger);
        item(ui, label, Action::Trash(id));
    }
    action
}

// ---------------------------------------------------------------------------
// Treemap side

fn map_panel(
    ui: &mut Ui,
    tree: &Tree,
    focus: NodeId,
    selected: Option<NodeId>,
    appear: f32,
) -> Option<Action> {
    let mut action = header(ui, tree, focus);
    ui.add_space(6.0);
    let selection = selected.filter(|&s| tree.node(s).alive);
    let details_h = if selection.is_some() { 70.0 } else { 0.0 };
    let legend_h = 34.0;
    let avail = ui.available_size() - vec2(0.0, details_h + legend_h);
    // Ease out.
    let appear = 1.0 - (1.0 - appear).powi(3);
    ui.allocate_ui(avail, |ui| {
        if let Some(ev) = widgets::treemap(ui, tree, focus, selected, appear) {
            action = Some(ev.into());
        }
    });
    ui.add_space(6.0);
    legend(ui, &legend_items(&palette(ui.ctx())));
    if let Some(sel) = selection {
        ui.add_space(6.0);
        action = selection_bar(ui, tree, sel).or(action);
    }
    action
}

fn header(ui: &mut Ui, tree: &Tree, focus: NodeId) -> Option<Action> {
    let n = tree.node(focus);
    let mut action = None;
    ui.horizontal(|ui| {
        if let Some(parent) = n.parent
            && icon_button(
                ui,
                ph::ARROW_UP_LEFT,
                &trf("Dossier parent  {}", &[&crate::ui::backspace()]),
            )
            .clicked()
        {
            action = Some(Action::Focus(parent));
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(text(node_title(tree, focus), 17.0, Weight::Semibold));
            let summary = trf(
                "{} · {} fichiers · {} dossiers",
                &[
                    &format::size(n.size),
                    &format::count(n.files),
                    &format::count(n.dirs),
                ],
            );
            caption(ui, summary).on_hover_text(tree.path(focus).display().to_string());
        });
    });
    action
}

fn legend_items(p: &Palette) -> Vec<(String, Color32)> {
    // System files are rare in a user folder: the legend leaves them out.
    let shown = Category::ALL.into_iter().filter(|c| *c != Category::System);
    std::iter::once((tr("Dossiers").to_owned(), p.accent))
        .chain(shown.map(|c| (c.label().to_owned(), category_color(c))))
        .collect()
}

fn selection_bar(ui: &mut Ui, tree: &Tree, sel: NodeId) -> Option<Action> {
    let n = tree.node(sel);
    let mut action = None;
    card(ui)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::icon_badge(
                    ui,
                    icons::category(n.category),
                    category_color(n.category),
                    34.0,
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(text(&*n.name, 13.5, Weight::Semibold));
                    caption(
                        ui,
                        trf(
                            "{} · modifié le {} · ouvert le {}",
                            &[
                                &format::size(n.size),
                                &format::date(n.mtime),
                                &format::date(n.atime),
                            ],
                        ),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut button = |resp: Response, a: Action| {
                        if resp.clicked() {
                            action = Some(a);
                        }
                    };
                    button(
                        icon_button(ui, ph::X, tr("Désélectionner  Échap")),
                        Action::Deselect,
                    );
                    button(
                        secondary_button(ui, ph::TRASH, tr("Corbeille…")),
                        Action::Trash(sel),
                    );
                    button(
                        secondary_button(ui, ph::ARROW_SQUARE_OUT, tr("Révéler")),
                        Action::Reveal(sel),
                    );
                    button(
                        secondary_button(ui, ph::EYE, tr("Ouvrir")),
                        Action::Open(sel),
                    );
                });
            });
        });
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Node;

    fn node(name: &str, parent: Option<NodeId>, children: Vec<NodeId>, is_dir: bool) -> Node {
        Node {
            name: name.into(),
            parent,
            children,
            size: 10,
            files: 1,
            dirs: 0,
            mtime: 0,
            atime: 0,
            is_dir,
            category: Category::Other,
            alive: true,
        }
    }

    /// root ─┬─ a ── a1
    ///       └─ b
    fn sample() -> Tree {
        Tree {
            nodes: vec![
                node("/data/projet", None, vec![1, 3], true),
                node("a", Some(0), vec![2], true),
                node("a1", Some(1), vec![], false),
                node("b", Some(0), vec![], false),
            ],
            root_path: "/data/projet".into(),
            errors: 0,
        }
    }

    #[test]
    fn rows_follow_expanded_folders() {
        let tree = sample();
        let only_root = visible_rows(&tree, &HashSet::from([ROOT]));
        assert_eq!(only_root, vec![(0, 0), (1, 1), (3, 1)]);
        let open_a = visible_rows(&tree, &HashSet::from([ROOT, 1]));
        assert_eq!(open_a, vec![(0, 0), (1, 1), (2, 2), (3, 1)]);
        assert_eq!(visible_rows(&tree, &HashSet::new()), vec![(0, 0)]);
    }

    #[test]
    fn root_is_titled_by_folder_name() {
        let tree = sample();
        assert_eq!(node_title(&tree, ROOT), "projet");
        assert_eq!(node_title(&tree, 2), "a1");
    }
}
