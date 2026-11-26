//! Suggestions: one expandable card per detector, with selection and actions.

use std::collections::HashSet;

use egui::{Align, CornerRadius, Layout, Margin, Sense, Ui, vec2};

use crate::fs;
use crate::model::{NodeId, Tree};
use crate::suggest::{Action, Item, Kind, Severity, Suggestion};
use crate::ui::app::ReliefApp;
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{Palette, palette, severity_color};
use crate::ui::widgets::{
    caption, card, chip, danger_button, empty_state, icon_badge, icon_button, primary_button,
    secondary_button, skeleton, title_bar, total_figure,
};
use crate::util;

/// Items listed per card (the selection and the script include all of them).
const MAX_ITEMS: usize = 300;
const ITEM_HEIGHT: f32 = 40.0;

/// What a click in a suggestion card asked for.
#[derive(Debug, PartialEq)]
enum CardAction {
    Toggle,
    Trash(Vec<NodeId>, String),
    SaveScript(String),
    /// Re-encode the videos in place, with their expected savings.
    Optimize(Vec<(NodeId, u64)>),
}

pub(crate) fn severity_label(s: Severity) -> &'static str {
    match s {
        Severity::High => "gain important",
        Severity::Medium => "gain moyen",
        Severity::Low => "gain faible",
    }
}

/// "Check all" when some are unchecked, "uncheck all" when all are checked.
pub(crate) fn toggle_all(checked: &mut HashSet<NodeId>, items: &[Item]) {
    if checked.len() == items.len() {
        checked.clear();
    } else {
        checked.extend(items.iter().map(|i| i.node));
    }
}

fn script_file_name() -> &'static str {
    if cfg!(windows) {
        "relief-optimisation.ps1"
    } else {
        "relief-optimisation.sh"
    }
}

impl ReliefApp {
    pub fn suggestions_view(&mut self, ui: &mut Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let total = (!self.analyzing).then(|| self.suggestions.iter().map(|s| s.savings).sum());
        header(ui, total);
        ui.add_space(10.0);
        self.videos_banner(ui);
        if self.autoclean.as_ref().is_some_and(|s| !s.enabled) && autoclean_reminder(ui) {
            self.set_view(crate::ui::app::View::Cleanup);
            return;
        }
        if self.analyzing {
            loading(ui, self.ffprobe);
            return;
        }
        if self.suggestions.iter().all(|s| s.items.is_empty()) {
            card(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                empty_state(
                    ui,
                    ph::CHECK_CIRCLE,
                    "Rien à optimiser ici",
                    "Cet emplacement est déjà bien rangé.",
                );
            });
            return;
        }

        let mut clicked = None;
        egui::ScrollArea::vertical()
            .id_salt("sugg")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (si, s) in self.suggestions.iter().enumerate() {
                    if s.items.is_empty() {
                        continue;
                    }
                    let open = self.open_suggestion.contains(&si);
                    let checked = self.checked.entry(si).or_default();
                    if let Some(a) = suggestion_card(ui, &tree, si, s, open, checked) {
                        clicked = Some((si, a));
                    }
                    ui.add_space(10.0);
                }
            });
        match clicked {
            Some((si, CardAction::Toggle)) => {
                if !self.open_suggestion.remove(&si) {
                    self.open_suggestion.insert(si);
                }
            }
            Some((_, CardAction::Trash(nodes, label))) => self.ask_trash(nodes, label),
            Some((_, CardAction::SaveScript(content))) => self.save_script(&content),
            Some((_, CardAction::Optimize(items))) => self.ask_batch(items),
            None => {}
        }
    }

    fn save_script(&mut self, content: &str) {
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(script_file_name())
            .save_file()
        else {
            return;
        };
        match fs::write_script(&path, content) {
            Ok(()) => self.toast(format!("Script enregistré : {}", path.display()), true),
            Err(e) => self.toast(format!("Échec de l'écriture du script — {e}"), false),
        }
    }
}

/// Title and total; `total` is `None` while the analysis runs.
fn header(ui: &mut Ui, total: Option<u64>) {
    title_bar(
        ui,
        "Suggestions",
        "Rien n'est supprimé sans confirmation : la suppression passe par la corbeille, les conversions écrivent un nouveau fichier.",
        |ui| total_figure(ui, "récupérable jusqu'à", total),
    );
}

fn loading(ui: &mut Ui, ffprobe: bool) {
    ui.horizontal(|ui| {
        ui.spinner();
        caption(
            ui,
            if ffprobe {
                "Empreintes des doublons, inspection des vidéos avec ffprobe…"
            } else {
                "Empreintes des doublons…"
            },
        );
    });
    ui.add_space(6.0);
    for _ in 0..4 {
        card(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                skeleton(ui, 40.0, 40.0);
                ui.vertical(|ui| {
                    skeleton(ui, 260.0, 14.0);
                    skeleton(ui, 120.0, 10.0);
                });
            });
        });
        ui.add_space(8.0);
    }
}

fn suggestion_card(
    ui: &mut Ui,
    tree: &Tree,
    index: usize,
    s: &Suggestion,
    open: bool,
    checked: &mut HashSet<NodeId>,
) -> Option<CardAction> {
    let p = palette(ui.ctx());
    card(ui)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let mut action = card_head(ui, s, index, open, &p).then_some(CardAction::Toggle);
            let t =
                ui.ctx()
                    .animate_bool_with_time(ui.scope_id().with(("open", index)), open, 0.18);
            if t <= 0.0 {
                return action;
            }
            ui.set_opacity(t);
            ui.add_space(6.0);
            ui.label(text(&s.detail, 12.5, Weight::Regular).color(p.muted));
            ui.add_space(8.0);
            action = card_buttons(ui, s, checked).or(action);
            ui.add_space(6.0);
            item_list(ui, tree, index, s, checked, &p);
            if s.items.len() > MAX_ITEMS {
                let more = s.items.len() - MAX_ITEMS;
                caption(
                    ui,
                    format!("… {more} autres éléments (le script et la sélection les incluent)"),
                );
            }
            action
        })
        .inner
}

/// Icon, title, severity, count and saving. Returns `true` when clicked.
fn card_head(ui: &mut Ui, s: &Suggestion, index: usize, open: bool, p: &Palette) -> bool {
    let sev = severity_color(s.severity, p);
    let head = ui.horizontal(|ui| {
        icon_badge(ui, icons::suggestion(s.kind), sev, 40.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal(|ui| {
                ui.label(text(&s.title, 15.0, Weight::Semibold));
                let chip_color = if s.severity == Severity::Low {
                    p.muted
                } else {
                    sev
                };
                chip(ui, severity_label(s.severity), chip_color);
            });
            caption(
                ui,
                format!("{} élément(s)", util::count(s.items.len() as u64)),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let turn =
                ui.ctx()
                    .animate_bool_with_time(ui.scope_id().with(("chev", index)), open, 0.15);
            let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
            let caret = if turn > 0.5 {
                ph::CARET_UP
            } else {
                ph::CARET_DOWN
            };
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                caret,
                font(14.0, Weight::Regular),
                p.muted,
            );
            ui.label(text(util::size(s.savings), 18.0, Weight::Bold).color(sev));
        });
    });
    let resp = head.response.interact(Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &s.title));
    resp.clicked()
}

fn card_buttons(ui: &mut Ui, s: &Suggestion, checked: &mut HashSet<NodeId>) -> Option<CardAction> {
    let mut action = None;
    ui.horizontal(|ui| match s.action {
        Action::Trash => {
            let all = checked.len() == s.items.len();
            let (glyph, label) = if all {
                (ph::X, "Tout décocher")
            } else {
                (ph::CHECK, "Tout cocher")
            };
            if secondary_button(ui, glyph, label).clicked() {
                toggle_all(checked, &s.items);
            }
            let n = checked.len();
            let label = if n == 0 {
                "Coche des éléments à mettre à la corbeille".to_owned()
            } else {
                format!("{}  Mettre {n} élément(s) à la corbeille…", ph::TRASH)
            };
            if danger_button(ui, &label, n > 0).clicked() {
                action = Some(CardAction::Trash(
                    checked.iter().copied().collect(),
                    s.title.clone(),
                ));
            }
        }
        Action::Script => {
            if s.kind == Kind::CompressVideo
                && primary_button(ui, &format!("{}  Optimiser automatiquement…", ph::MAGIC_WAND))
                    .on_hover_text("Relief encode les vidéos une à une et met chacune à la place de son original, gardé de côté.")
                    .clicked()
            {
                action = Some(CardAction::Optimize(
                    s.items.iter().map(|i| (i.node, i.savings)).collect(),
                ));
            }
            if secondary_button(ui, ph::CLIPBOARD_TEXT, "Copier le script").clicked() {
                ui.ctx().copy_text(s.script());
            }
            if secondary_button(ui, ph::FLOPPY_DISK, "Enregistrer le script…").clicked() {
                action = Some(CardAction::SaveScript(s.script()));
            }
        }
    });
    action
}

fn item_list(
    ui: &mut Ui,
    tree: &Tree,
    index: usize,
    s: &Suggestion,
    checked: &mut HashSet<NodeId>,
    p: &Palette,
) {
    let rows = s.items.len().min(MAX_ITEMS);
    egui::Frame::new()
        .fill(p.surface_hover.gamma_multiply(0.6))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("items", index))
                .max_height(320.0)
                .show_rows(ui, ITEM_HEIGHT, rows, |ui, range| {
                    ui.set_min_width(ui.available_width());
                    for item in &s.items[range] {
                        let check = (s.action == Action::Trash).then_some(&mut *checked);
                        item_row(ui, tree, item, check, p);
                    }
                });
        });
}

/// One item: checkbox (when trashable), saving, path and note, buttons.
fn item_row(
    ui: &mut Ui,
    tree: &Tree,
    item: &Item,
    checked: Option<&mut HashSet<NodeId>>,
    p: &Palette,
) {
    ui.horizontal(|ui| {
        ui.set_min_height(ITEM_HEIGHT - 2.0);
        if let Some(checked) = checked {
            let mut on = checked.contains(&item.node);
            if ui.checkbox(&mut on, "").changed() {
                if on {
                    checked.insert(item.node);
                } else {
                    checked.remove(&item.node);
                }
            }
        }
        let (r, _) = ui.allocate_exact_size(vec2(72.0, 20.0), Sense::hover());
        ui.painter().text(
            r.right_center(),
            egui::Align2::RIGHT_CENTER,
            util::size(item.savings),
            font(12.5, Weight::Semibold),
            p.good,
        );
        ui.add_space(6.0);
        let path = tree.display_path(item.node);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add(egui::Label::new(text(&path, 13.0, Weight::Regular)).truncate())
                .on_hover_text(&path);
            caption(ui, &item.note);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, ph::ARROW_SQUARE_OUT, "Révéler").clicked() {
                fs::reveal(&tree.path(item.node));
            }
            if let Some(cmd) = &item.command
                && icon_button(ui, ph::COPY, cmd).clicked()
            {
                ui.ctx().copy_text(cmd.clone());
            }
        });
    });
}

/// Reminder shown while the weekly cleanup is off. Returns `true` on click.
fn autoclean_reminder(ui: &mut Ui) -> bool {
    let p = palette(ui.ctx());
    let mut go = false;
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            icon_badge(ui, ph::CALENDAR_CHECK, p.accent, 32.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(text("Les caches reviennent toujours", 14.0, Weight::Semibold));
                caption(
                    ui,
                    "Active le nettoyage automatique : chaque semaine, Relief vide les caches qui se reconstruisent seuls, sans toucher à tes fichiers.",
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                go = secondary_button(ui, ph::BROOM, "Voir le nettoyage automatique").clicked();
            });
        });
    });
    ui.add_space(10.0);
    go
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(node: NodeId) -> Item {
        Item {
            node,
            note: String::new(),
            savings: 1,
            command: None,
        }
    }

    #[test]
    fn check_all_then_uncheck_all() {
        let items = [item(1), item(2), item(3)];
        let mut checked = HashSet::from([2]);
        toggle_all(&mut checked, &items);
        assert_eq!(checked, HashSet::from([1, 2, 3]));
        toggle_all(&mut checked, &items);
        assert!(checked.is_empty());
    }

    #[test]
    fn severities_have_french_labels() {
        assert_eq!(severity_label(Severity::High), "gain important");
        assert_eq!(severity_label(Severity::Low), "gain faible");
    }
}
