//! Applications: list of installed apps and clean uninstall with their data.

use egui::{Align, Align2, CornerRadius, Layout, Margin, Sense, Ui, vec2};

use crate::apps::{App, Removal, Source};
use crate::fs;
use crate::ui::app::StrataApp;
use crate::ui::fonts::{Weight, font, icon as ph, text};
use crate::ui::theme::{palette, series_color};
use crate::ui::widgets::{
    caption, card, chip, danger_button, empty_state, icon_button, page_header, secondary_button,
    section_title, skeleton,
};
use crate::util;

/// Round avatar with the app's initial, colored from its identifier.
fn avatar(ui: &mut Ui, app: &App, side: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let hash = app
        .id
        .bytes()
        .fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
    let color = series_color(hash);
    ui.painter()
        .rect_filled(r, CornerRadius::same((side * 0.26) as u8), color);
    let initial: String = app
        .name
        .chars()
        .find(|c| c.is_alphanumeric())
        .unwrap_or('?')
        .to_uppercase()
        .collect();
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        initial,
        font(side * 0.46, Weight::Semibold),
        egui::Color32::WHITE,
    );
}

impl StrataApp {
    pub fn apps_view(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_header(
                    ui,
                    "Applications",
                    "Désinstalle proprement une application et les données qu'elle a laissées. Les applications du système ne sont jamais proposées.",
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, ph::ARROWS_CLOCKWISE, "Actualiser").clicked() {
                    self.refresh_apps();
                }
            });
        });
        ui.add_space(10.0);

        let Some(apps) = self.apps.clone() else {
            card(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                caption(ui, "Recherche des applications installées…");
                ui.add_space(6.0);
                for _ in 0..8 {
                    ui.horizontal(|ui| {
                        skeleton(ui, 34.0, 34.0);
                        ui.vertical(|ui| {
                            skeleton(ui, 220.0, 12.0);
                            skeleton(ui, 120.0, 9.0);
                        });
                    });
                    ui.add_space(6.0);
                }
            });
            return;
        };
        if apps.is_empty() {
            card(ui).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                empty_state(
                    ui,
                    ph::APP_WINDOW,
                    "Aucune application trouvée",
                    "Les applications du système ne sont pas listées.",
                );
            });
            return;
        }

        let mut select: Option<App> = None;
        egui::Panel::left("apps-list")
            .resizable(true)
            .default_size(400.0)
            .size_range(300.0..=600.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(Margin {
                right: 14,
                ..Default::default()
            }))
            .show(ui, |ui| {
                card(ui).inner_margin(Margin::same(8)).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.apps_filter)
                            .hint_text(format!(
                                "{}  Rechercher une application",
                                ph::MAGNIFYING_GLASS
                            ))
                            .desired_width(f32::INFINITY)
                            .margin(Margin::symmetric(8, 6)),
                    );
                    ui.add_space(4.0);
                    let needle = self.apps_filter.to_lowercase();
                    let shown: Vec<&App> = apps
                        .iter()
                        .filter(|a| needle.is_empty() || a.name.to_lowercase().contains(&needle))
                        .collect();
                    let total: u64 = shown.iter().map(|a| a.size).sum();
                    caption(
                        ui,
                        format!("{} applications · {}", shown.len(), util::size(total)),
                    );
                    ui.add_space(2.0);
                    egui::ScrollArea::vertical()
                        .id_salt("apps-scroll")
                        .auto_shrink([false, false])
                        .show_rows(ui, 48.0, shown.len(), |ui, range| {
                            for app in &shown[range] {
                                let selected =
                                    self.app_selected.as_deref() == Some(app.id.as_str());
                                let (rect, resp) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 46.0),
                                    Sense::click(),
                                );
                                if selected {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(8),
                                        p.accent_soft,
                                    );
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(8),
                                        p.surface_hover,
                                    );
                                }
                                let mut child = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(rect.shrink2(vec2(8.0, 6.0)))
                                        .layout(Layout::left_to_right(Align::Center)),
                                );
                                avatar(&mut child, app, 32.0);
                                child.add_space(4.0);
                                child.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.add(
                                        egui::Label::new(text(&app.name, 13.5, Weight::Medium))
                                            .truncate(),
                                    );
                                    let sub = if app.version.is_empty() {
                                        app.source.label().to_owned()
                                    } else {
                                        format!("{} · {}", app.source.label(), app.version)
                                    };
                                    ui.add(
                                        egui::Label::new(
                                            text(sub, 11.5, Weight::Regular).color(p.muted),
                                        )
                                        .truncate(),
                                    );
                                });
                                let size = if app.size > 0 {
                                    util::size(app.size)
                                } else {
                                    "—".into()
                                };
                                ui.painter().text(
                                    rect.right_center() - vec2(10.0, 0.0),
                                    Align2::RIGHT_CENTER,
                                    size,
                                    font(12.5, Weight::Medium),
                                    p.muted,
                                );
                                if resp.clicked() {
                                    select = Some((*app).clone());
                                }
                            }
                        });
                });
            });
        if let Some(app) = select {
            self.select_app(&app);
        }

        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let Some(app) = self
                .app_selected
                .as_ref()
                .and_then(|id| apps.iter().find(|a| &a.id == id))
                .cloned()
            else {
                card(ui).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.add_space(ui.available_height() * 0.25);
                    empty_state(ui, ph::CURSOR_CLICK, "Choisis une application", "Strata montre ce qu'elle occupe et les données qu'elle a laissées dans ton dossier personnel.");
                });
                return;
            };
            self.app_detail(ui, &app);
        });
    }

    fn app_detail(&mut self, ui: &mut Ui, app: &App) {
        let p = palette(ui.ctx());
        let mut uninstall = false;
        card(ui).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.horizontal(|ui| {
                avatar(ui, app, 56.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(text(&app.name, 20.0, Weight::Bold));
                    ui.horizontal(|ui| {
                        chip(ui, app.source.label(), p.accent);
                        if !app.version.is_empty() {
                            caption(ui, format!("version {}", app.version));
                        }
                        if !app.publisher.is_empty() {
                            caption(ui, format!("· {}", app.publisher));
                        }
                    });
                    caption(ui, &app.id);
                });
            });
            ui.add_space(14.0);

            // Application itself.
            section_title(ui, "Application");
            ui.horizontal(|ui| {
                let (what, size) = match &app.removal {
                    Removal::Trash(_) => ("Mise à la corbeille", app.size),
                    Removal::Command { .. } => ("Désinstalleur officiel", app.size),
                };
                ui.label(text(what, 13.0, Weight::Regular).color(p.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(text(if size > 0 { util::size(size) } else { "taille inconnue".into() }, 13.0, Weight::Semibold));
                });
            });
            if let Some(loc) = &app.location {
                ui.horizontal(|ui| {
                    ui.add(egui::Label::new(text(loc.display().to_string(), 12.0, Weight::Regular).color(p.faint)).truncate());
                    if icon_button(ui, ph::ARROW_SQUARE_OUT, "Révéler").clicked() {
                        fs::reveal(loc);
                    }
                });
            }
            if let Removal::Command { display, .. } = &app.removal {
                caption(ui, format!("Commande : {display}"));
            }
            if app.source == Source::MacAppStore {
                caption(ui, "Installée depuis l'App Store : macOS peut demander le mot de passe administrateur.");
            }
            ui.add_space(14.0);

            // Leftovers.
            section_title(ui, "Données associées");
            let leftovers = self
                .app_leftovers
                .as_ref()
                .filter(|(id, _)| id == &app.id)
                .map(|(_, l)| l.clone());
            let Some(leftovers) = leftovers else {
                for w in [0.8, 0.6, 0.7] {
                    skeleton(ui, ui.available_width() * w, 12.0);
                    ui.add_space(4.0);
                }
                return;
            };
            if leftovers.is_empty() {
                caption(ui, "Aucune donnée trouvée dans ton dossier personnel pour cette application.");
            } else {
                caption(ui, "Retrouvées par l'identifiant exact de l'application. Décoche ce que tu veux garder.");
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(p.surface_hover.gamma_multiply(0.6))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt("leftovers").max_height(ui.available_height() - 90.0).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            for l in &leftovers {
                                ui.horizontal(|ui| {
                                    let mut on = self.leftover_checked.contains(&l.path);
                                    if ui.checkbox(&mut on, "").changed() {
                                        if on {
                                            self.leftover_checked.insert(l.path.clone());
                                        } else {
                                            self.leftover_checked.remove(&l.path);
                                        }
                                    }
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.label(text(l.kind, 13.0, Weight::Medium));
                                        ui.add(egui::Label::new(text(l.path.display().to_string(), 11.5, Weight::Regular).color(p.faint)).truncate())
                                            .on_hover_text(l.path.display().to_string());
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if icon_button(ui, ph::ARROW_SQUARE_OUT, "Révéler").clicked() {
                                            fs::reveal(&l.path);
                                        }
                                        ui.label(text(util::size(l.size), 12.5, Weight::Semibold).color(p.muted));
                                    });
                                });
                            }
                        });
                    });
            }

            // Footer: total and action.
            let data: u64 = leftovers
                .iter()
                .filter(|l| self.leftover_checked.contains(&l.path))
                .map(|l| l.size)
                .sum();
            let busy = self.uninstalling.as_deref() == Some(app.id.as_str());
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        caption(ui, "Espace libéré");
                        ui.label(text(util::size(app.size + data), 22.0, Weight::Bold).color(p.good));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if busy {
                            ui.spinner();
                            caption(ui, "Désinstallation…");
                        } else if danger_button(ui, &format!("{}  Désinstaller…", ph::TRASH), true).clicked() {
                            uninstall = true;
                        }
                        if let Some(loc) = &app.location
                            && secondary_button(ui, ph::ARROW_SQUARE_OUT, "Révéler").clicked()
                        {
                            fs::reveal(loc);
                        }
                    });
                });
                ui.separator();
            });
        });
        if uninstall {
            let selected: Vec<_> = self
                .app_leftovers
                .as_ref()
                .map(|(_, l)| {
                    l.iter()
                        .filter(|l| self.leftover_checked.contains(&l.path))
                        .map(|l| l.path.clone())
                        .collect()
                })
                .unwrap_or_default();
            self.ask_uninstall(app.clone(), selected);
        }
    }
}
