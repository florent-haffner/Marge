//! Explorer: expandable tree on the left, treemap of the focused folder on the right.

use egui::{Align, Align2, CornerRadius, Layout, Margin, Sense, Ui, pos2, vec2};

use crate::fs;
use crate::model::{Category, NodeId, ROOT};
use crate::ui::app::StrataApp;
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{category_color, palette};
use crate::ui::widgets::{
    self, TreemapEvent, caption, card, icon_button, legend, secondary_button,
};
use crate::util;

impl StrataApp {
    pub fn explorer(&mut self, ui: &mut Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let p = palette(ui.ctx());
        let mut action: Option<TreemapEvent> = None;
        let mut trash: Option<NodeId> = None;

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
                card(ui).inner_margin(Margin::same(6)).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    // Flatten the expanded part of the tree.
                    let mut rows: Vec<(NodeId, usize)> = Vec::new();
                    let mut stack = vec![(ROOT, 0usize)];
                    while let Some((id, depth)) = stack.pop() {
                        rows.push((id, depth));
                        if self.expanded.contains(&id) {
                            for &k in tree.node(id).children.iter().take(500).rev() {
                                stack.push((k, depth + 1));
                            }
                        }
                    }
                    let row_h = 26.0;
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
                                let painter = ui.painter_at(rect);
                                let x = rect.left() + 8.0 + depth as f32 * 14.0;
                                let y = rect.center().y;
                                if n.is_dir && !n.children.is_empty() {
                                    let open = self.expanded.contains(&id);
                                    painter.text(
                                        pos2(x + 4.0, y),
                                        Align2::CENTER_CENTER,
                                        if open {
                                            ph::CARET_DOWN
                                        } else {
                                            ph::CARET_RIGHT
                                        },
                                        font(11.0, Weight::Regular),
                                        p.faint,
                                    );
                                }
                                let (glyph, gcol) = if n.is_dir {
                                    (ph::FOLDER_SIMPLE, if is_focus { p.accent } else { p.muted })
                                } else {
                                    (icons::category(n.category), category_color(n.category))
                                };
                                painter.text(
                                    pos2(x + 20.0, y),
                                    Align2::CENTER_CENTER,
                                    glyph,
                                    font(14.0, Weight::Regular),
                                    gcol,
                                );
                                // Share of the parent as a thin bar.
                                let parent_size = n
                                    .parent
                                    .map(|pa| tree.node(pa).size)
                                    .unwrap_or(n.size)
                                    .max(1);
                                let frac = n.size as f32 / parent_size as f32;
                                let (bar_w, size_w) = (44.0, 66.0);
                                let bar = egui::Rect::from_min_size(
                                    pos2(rect.right() - size_w - bar_w - 4.0, y - 2.0),
                                    vec2(bar_w, 4.0),
                                );
                                painter.rect_filled(bar, CornerRadius::same(2), p.border);
                                let mut fill = bar;
                                fill.set_width(bar_w * frac);
                                painter.rect_filled(
                                    fill,
                                    CornerRadius::same(2),
                                    if n.is_dir {
                                        p.accent
                                    } else {
                                        category_color(n.category)
                                    },
                                );
                                painter.text(
                                    pos2(rect.right() - 6.0, y),
                                    Align2::RIGHT_CENTER,
                                    util::size(n.size),
                                    font(12.0, Weight::Regular),
                                    p.muted,
                                );
                                let name_clip = egui::Rect::from_min_max(
                                    pos2(x + 32.0, rect.top()),
                                    pos2(bar.left() - 6.0, rect.bottom()),
                                );
                                let name = if id == ROOT {
                                    root_name(&tree)
                                } else {
                                    n.name.to_string()
                                };
                                ui.painter_at(name_clip).text(
                                    pos2(x + 32.0, y),
                                    Align2::LEFT_CENTER,
                                    name,
                                    font(
                                        13.0,
                                        if is_focus {
                                            Weight::Semibold
                                        } else {
                                            Weight::Regular
                                        },
                                    ),
                                    p.text,
                                );

                                if resp.clicked() {
                                    if n.is_dir {
                                        if !self.expanded.insert(id) && is_focus {
                                            self.expanded.remove(&id);
                                        }
                                        self.set_focus(id);
                                    } else {
                                        self.selected = Some(id);
                                    }
                                }
                                resp.context_menu(|ui| {
                                    let path = tree.path(id);
                                    if ui
                                        .button(format!("{}  Révéler", ph::ARROW_SQUARE_OUT))
                                        .clicked()
                                    {
                                        fs::reveal(&path);
                                        ui.close();
                                    }
                                    if ui.button(format!("{}  Ouvrir", ph::EYE)).clicked() {
                                        fs::open(&path);
                                        ui.close();
                                    }
                                    if ui
                                        .button(format!("{}  Copier le chemin", ph::COPY))
                                        .clicked()
                                    {
                                        ui.ctx().copy_text(path.display().to_string());
                                        ui.close();
                                    }
                                    if id != ROOT {
                                        ui.separator();
                                        if ui
                                            .button(
                                                text(
                                                    format!(
                                                        "{}  Mettre à la corbeille…",
                                                        ph::TRASH
                                                    ),
                                                    13.5,
                                                    Weight::Regular,
                                                )
                                                .color(p.danger),
                                            )
                                            .clicked()
                                        {
                                            trash = Some(id);
                                            ui.close();
                                        }
                                    }
                                });
                            }
                        });
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| {
                let n = tree.node(self.focus);
                ui.horizontal(|ui| {
                    if let Some(parent) = n.parent
                        && icon_button(ui, ph::ARROW_UP_LEFT, "Dossier parent  ⌫").clicked()
                    {
                        self.set_focus(parent);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let title = if self.focus == ROOT {
                            root_name(&tree)
                        } else {
                            n.name.to_string()
                        };
                        ui.label(text(title, 17.0, Weight::Semibold));
                        caption(
                            ui,
                            format!(
                                "{} · {} fichiers · {} dossiers",
                                util::size(n.size),
                                util::count(n.files),
                                util::count(n.dirs)
                            ),
                        )
                        .on_hover_text(tree.path(self.focus).display().to_string());
                    });
                });
                ui.add_space(6.0);

                let details_h = if self.selected.is_some() { 70.0 } else { 0.0 };
                let legend_h = 34.0;
                let avail = ui.available_size() - vec2(0.0, details_h + legend_h);
                let appear = (self.focus_changed.elapsed().as_secs_f32() / 0.22).min(1.0);
                if appear < 1.0 {
                    ui.ctx().request_repaint();
                }
                // Ease out.
                let appear = 1.0 - (1.0 - appear).powi(3);
                ui.allocate_ui(avail, |ui| {
                    if let Some(ev) = widgets::treemap(ui, &tree, self.focus, self.selected, appear)
                    {
                        action = Some(ev);
                    }
                });
                ui.add_space(6.0);
                let mut items: Vec<(String, egui::Color32)> = vec![("Dossiers".into(), p.accent)];
                items.extend(
                    [
                        Category::Video,
                        Category::Image,
                        Category::Audio,
                        Category::Document,
                        Category::Archive,
                        Category::Code,
                        Category::Application,
                        Category::Other,
                    ]
                    .iter()
                    .map(|c| (c.label().to_owned(), category_color(*c))),
                );
                legend(ui, &items);

                if let Some(sel) = self.selected.filter(|&s| tree.node(s).alive) {
                    let sn = tree.node(sel);
                    ui.add_space(6.0);
                    card(ui)
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                widgets::icon_badge(
                                    ui,
                                    icons::category(sn.category),
                                    category_color(sn.category),
                                    34.0,
                                );
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.label(text(&*sn.name, 13.5, Weight::Semibold));
                                    caption(
                                        ui,
                                        format!(
                                            "{} · modifié le {} · ouvert le {}",
                                            util::size(sn.size),
                                            util::date(sn.mtime),
                                            util::date(sn.atime)
                                        ),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if icon_button(ui, ph::X, "Désélectionner  Échap").clicked()
                                    {
                                        self.selected = None;
                                    }
                                    if secondary_button(ui, ph::TRASH, "Corbeille…").clicked() {
                                        trash = Some(sel);
                                    }
                                    if secondary_button(ui, ph::ARROW_SQUARE_OUT, "Révéler")
                                        .clicked()
                                    {
                                        fs::reveal(&tree.path(sel));
                                    }
                                    if secondary_button(ui, ph::EYE, "Ouvrir").clicked() {
                                        fs::open(&tree.path(sel));
                                    }
                                });
                            });
                        });
                }
            });

        match action {
            Some(TreemapEvent::Focus(id)) => self.set_focus(id),
            Some(TreemapEvent::Select(id)) => self.selected = Some(id),
            Some(TreemapEvent::Reveal(id)) => fs::reveal(&tree.path(id)),
            None => {}
        }
        if let Some(id) = trash {
            self.ask_trash(vec![id], format!("« {} »", tree.node(id).name));
        }
    }
}

fn root_name(tree: &crate::model::Tree) -> String {
    tree.root_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| tree.root_path.display().to_string())
}
