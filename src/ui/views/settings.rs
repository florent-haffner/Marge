//! Settings: appearance, updates, analysis options, automatic cleanup, and
//! About (version, links, shortcuts). Changes are saved at once.

use egui::{Align, Layout, Sense, ThemePreference, Ui, vec2};

use crate::prefs::ThemeChoice;
use crate::ui::app::ReliefApp;
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::theme::palette;
use crate::ui::widgets::{self, caption, card, secondary_button};

/// Theme choices, in display order.
const THEMES: [(ThemeChoice, ThemePreference, &str, &str); 3] = [
    (
        ThemeChoice::System,
        ThemePreference::System,
        ph::DESKTOP,
        "Système",
    ),
    (ThemeChoice::Light, ThemePreference::Light, ph::SUN, "Clair"),
    (ThemeChoice::Dark, ThemePreference::Dark, ph::MOON, "Sombre"),
];

/// Title of a settings block.
fn block_title(ui: &mut Ui, title: &str) {
    let p = palette(ui.ctx());
    ui.add_space(18.0);
    ui.label(text(title, 11.5, Weight::Semibold).color(p.muted));
    ui.add_space(6.0);
}

/// A setting: label and explanation on the left, its control on the right.
fn row<R>(ui: &mut Ui, label: &str, hint: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.set_max_width((ui.available_width() - 220.0).max(220.0));
            ui.label(text(label, 13.5, Weight::Medium));
            if !hint.is_empty() {
                ui.add(
                    egui::Label::new(
                        text(hint, 12.0, Weight::Regular).color(palette(ui.ctx()).muted),
                    )
                    .wrap(),
                );
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), control)
            .inner
    })
    .inner
}

impl ReliefApp {
    pub fn settings_view(&mut self, ui: &mut Ui) {
        let mut changed = false;
        egui::ScrollArea::vertical()
            .id_salt("settings")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(760.0));
                block_title(ui, "APPARENCE");
                card(ui).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    row(ui, "Thème", "Clair, sombre, ou comme le système.", |ui| {
                        let tabs: Vec<(&str, &str, String)> = THEMES
                            .iter()
                            .map(|(_, _, g, l)| (*g, *l, String::new()))
                            .collect();
                        let current = THEMES
                            .iter()
                            .position(|(c, ..)| *c == self.prefs.theme)
                            .unwrap_or(0);
                        if let Some(i) = widgets::tabs(ui, &tabs, current) {
                            let (choice, pref, ..) = THEMES[i];
                            self.prefs.theme = choice;
                            self.theme_pref = pref;
                            ui.ctx().set_theme(pref);
                            changed = true;
                        }
                    });
                });

                block_title(ui, "MISES À JOUR");
                card(ui).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let flipped = row(
                        ui,
                        "Rechercher les mises à jour au lancement",
                        "Relief demande à GitHub s'il existe une version plus récente. Rien d'autre n'est envoyé.",
                        |ui| {
                            let label = "Rechercher les mises à jour au lancement";
                            widgets::switch(ui, &mut self.prefs.check_updates, label).changed()
                        },
                    );
                    changed |= flipped;
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);
                    let version = format!("Version installée : {}", env!("CARGO_PKG_VERSION"));
                    let release = self.update.clone();
                    let (label, hint) = match &release {
                        Some(r) => (format!("Relief {} est disponible", r.version), version),
                        None => ("Relief est à jour".to_owned(), version),
                    };
                    let mut check = false;
                    row(ui, &label, &hint, |ui| {
                        match &release {
                            Some(r) => {
                                if widgets::primary_button(ui, &format!("{}  Télécharger", ph::ARROW_CIRCLE_DOWN)).clicked() {
                                    crate::ui::app::open_release(r);
                                }
                            }
                            None => check = secondary_button(ui, ph::ARROWS_CLOCKWISE, "Vérifier maintenant").clicked(),
                        }
                    });
                    if check {
                        self.check_for_update_now();
                    }
                });

                block_title(ui, "ANALYSE");
                card(ui).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    changed |= row(
                        ui,
                        "Ignorer les fichiers cachés",
                        "Les fichiers et dossiers dont le nom commence par un point.",
                        |ui| {
                            let label = "Ignorer les fichiers cachés";
                            widgets::switch(ui, &mut self.opts.skip_hidden, label).changed()
                        },
                    );
                    if cfg!(unix) {
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);
                        changed |= row(
                            ui,
                            "Rester sur le même volume",
                            "Ne pas descendre dans les disques et partages montés à l'intérieur du dossier analysé.",
                            |ui| {
                                let label = "Rester sur le même volume";
                                widgets::switch(ui, &mut self.opts.same_filesystem, label).changed()
                            },
                        );
                    }
                });

                block_title(ui, "NETTOYAGE AUTOMATIQUE");
                self.autoclean_section(ui);

                block_title(ui, "À PROPOS");
                self.about_card(ui);
                ui.add_space(20.0);
            });
        if changed {
            self.save_prefs();
        }
    }

    fn about_card(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        card(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
                widgets::app_mark(ui.painter(), r, self.logo(ui.ctx(), false));
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(text("Relief", 20.0, Weight::Bold).color(p.text));
                    caption(ui, format!("Version {}", env!("CARGO_PKG_VERSION")));
                    ui.add(
                        egui::Label::new(
                            text(
                                "Analyse de l'espace disque, suggestions d'optimisation et nettoyage, sans jamais toucher au système.",
                                12.5,
                                Weight::Regular,
                            )
                            .color(p.muted),
                        )
                        .wrap(),
                    );
                });
            });
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                if secondary_button(ui, ph::GITHUB_LOGO, "Code source").clicked() {
                    let _ = open::that("https://github.com/florent-haffner/Relief");
                }
                if secondary_button(ui, ph::BUG, "Signaler un bug…").clicked() {
                    let _ = open::that(crate::crash::bug_issue());
                }
            });
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);
            ui.label(text("Raccourcis clavier", 13.5, Weight::Semibold));
            ui.add_space(4.0);
            egui::Grid::new("shortcuts")
                .num_columns(2)
                .spacing([28.0, 8.0])
                .show(ui, |ui| {
                    for (k, v) in crate::ui::app::shortcut_list() {
                        ui.label(text(k, 12.5, Weight::Semibold).color(p.accent));
                        ui.label(text(v, 12.5, Weight::Regular).color(p.muted));
                        ui.end_row();
                    }
                });
        });
    }
}
