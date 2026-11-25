//! Suggestions: one expandable card per detector, with selection and actions.

use egui::{Align, CornerRadius, Layout, Margin, Sense, Ui, vec2};

use crate::fs;
use crate::model::NodeId;
use crate::suggest::{Action, Severity};
use crate::ui::app::StrataApp;
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{palette, severity_color};
use crate::ui::widgets::{
    caption, card, chip, danger_button, empty_state, icon_badge, icon_button, page_header,
    secondary_button, skeleton,
};
use crate::util;

impl StrataApp {
    pub fn suggestions_view(&mut self, ui: &mut Ui) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let p = palette(ui.ctx());
        let total: u64 = self.suggestions.iter().map(|s| s.savings).sum();

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_header(
                    ui,
                    "Suggestions",
                    "Rien n'est supprimé sans confirmation : la suppression passe par la corbeille, les conversions écrivent un nouveau fichier.",
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.with_layout(Layout::top_down(Align::Max), |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        caption(ui, "récupérable jusqu'à");
                        let v = if self.analyzing { "…".to_owned() } else { util::size(total) };
                        ui.label(text(v, 26.0, Weight::Bold).color(p.good));
                    });
                });
            });
        });
        ui.add_space(10.0);

        if self.analyzing {
            ui.horizontal(|ui| {
                ui.spinner();
                caption(
                    ui,
                    if self.ffprobe {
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

        let mut to_trash: Option<(Vec<NodeId>, String)> = None;
        let mut script: Option<(String, String)> = None;
        let mut toggle = None;
        egui::ScrollArea::vertical()
            .id_salt("sugg")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (si, s) in self.suggestions.iter().enumerate() {
                    if s.items.is_empty() {
                        continue;
                    }
                    let open = self.open_suggestion.contains(&si);
                    let sev = severity_color(s.severity, &p);
                    card(ui).inner_margin(Margin::same(16)).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let head = ui.horizontal(|ui| {
                            icon_badge(ui, icons::suggestion(s.kind), sev, 40.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.horizontal(|ui| {
                                    ui.label(text(&s.title, 15.0, Weight::Semibold));
                                    let label = match s.severity {
                                        Severity::High => "gain important",
                                        Severity::Medium => "gain moyen",
                                        Severity::Low => "gain faible",
                                    };
                                    chip(
                                        ui,
                                        label,
                                        if s.severity == Severity::Low {
                                            p.muted
                                        } else {
                                            sev
                                        },
                                    );
                                });
                                caption(
                                    ui,
                                    format!("{} élément(s)", util::count(s.items.len() as u64)),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let rot = ui.ctx().animate_bool_with_time(
                                    ui.scope_id().with(("chev", si)),
                                    open,
                                    0.15,
                                );
                                let (r, _) =
                                    ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                                ui.painter().text(
                                    r.center(),
                                    egui::Align2::CENTER_CENTER,
                                    if rot > 0.5 {
                                        ph::CARET_UP
                                    } else {
                                        ph::CARET_DOWN
                                    },
                                    font(14.0, Weight::Regular),
                                    p.muted,
                                );
                                ui.label(
                                    text(util::size(s.savings), 18.0, Weight::Bold).color(sev),
                                );
                            });
                        });
                        if head.response.interact(Sense::click()).clicked() {
                            toggle = Some(si);
                        }
                        let t = ui.ctx().animate_bool_with_time(
                            ui.scope_id().with(("open", si)),
                            open,
                            0.18,
                        );
                        if t <= 0.0 {
                            return;
                        }
                        ui.set_opacity(t);
                        ui.add_space(6.0);
                        ui.label(text(&s.detail, 12.5, Weight::Regular).color(p.muted));
                        ui.add_space(8.0);

                        let checked = self.checked.entry(si).or_default();
                        ui.horizontal(|ui| match s.action {
                            Action::Trash => {
                                let all = checked.len() == s.items.len();
                                if secondary_button(
                                    ui,
                                    if all { ph::X } else { ph::CHECK },
                                    if all { "Tout décocher" } else { "Tout cocher" },
                                )
                                .clicked()
                                {
                                    if all {
                                        checked.clear();
                                    } else {
                                        checked.extend(s.items.iter().map(|i| i.node));
                                    }
                                }
                                let n = checked.len();
                                let label = if n == 0 {
                                    "Coche des éléments à mettre à la corbeille".to_owned()
                                } else {
                                    format!("{}  Mettre {n} élément(s) à la corbeille…", ph::TRASH)
                                };
                                if danger_button(ui, &label, n > 0).clicked() {
                                    to_trash =
                                        Some((checked.iter().copied().collect(), s.title.clone()));
                                }
                            }
                            Action::Script => {
                                if secondary_button(ui, ph::CLIPBOARD_TEXT, "Copier le script")
                                    .clicked()
                                {
                                    ui.ctx().copy_text(s.script());
                                }
                                if secondary_button(ui, ph::FLOPPY_DISK, "Enregistrer le script…")
                                    .clicked()
                                {
                                    let name = if cfg!(windows) {
                                        "strata-optimisation.ps1"
                                    } else {
                                        "strata-optimisation.sh"
                                    };
                                    script = Some((s.script(), name.into()));
                                }
                            }
                        });
                        ui.add_space(6.0);

                        let rows = s.items.len().min(300);
                        egui::Frame::new()
                            .fill(p.surface_hover.gamma_multiply(0.6))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt(("items", si))
                                    .max_height(320.0)
                                    .show_rows(ui, 40.0, rows, |ui, range| {
                                        ui.set_min_width(ui.available_width());
                                        for item in &s.items[range] {
                                            ui.horizontal(|ui| {
                                                ui.set_min_height(38.0);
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
                                                let (r, _) = ui.allocate_exact_size(
                                                    vec2(72.0, 20.0),
                                                    Sense::hover(),
                                                );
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
                                                    ui.add(
                                                        egui::Label::new(text(
                                                            &path,
                                                            13.0,
                                                            Weight::Regular,
                                                        ))
                                                        .truncate(),
                                                    )
                                                    .on_hover_text(&path);
                                                    caption(ui, &item.note);
                                                });
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if icon_button(
                                                            ui,
                                                            ph::ARROW_SQUARE_OUT,
                                                            "Révéler",
                                                        )
                                                        .clicked()
                                                        {
                                                            fs::reveal(&tree.path(item.node));
                                                        }
                                                        if let Some(cmd) = &item.command
                                                            && icon_button(ui, ph::COPY, cmd)
                                                                .clicked()
                                                        {
                                                            ui.ctx().copy_text(cmd.clone());
                                                        }
                                                    },
                                                );
                                            });
                                        }
                                    });
                            });
                        if s.items.len() > rows {
                            caption(
                                ui,
                                format!(
                                    "… {} autres éléments (le script et la sélection les incluent)",
                                    s.items.len() - rows
                                ),
                            );
                        }
                    });
                    ui.add_space(10.0);
                }
            });

        if let Some(si) = toggle
            && !self.open_suggestion.remove(&si)
        {
            self.open_suggestion.insert(si);
        }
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
