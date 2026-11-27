//! Settings: appearance, updates, analysis options, automatic cleanup, and
//! About (version, links, shortcuts). Changes are saved at once.

use crate::i18n::{Choice, Lang, tr, trf};
use egui::{Align, Layout, Sense, ThemePreference, Ui, vec2};

use crate::prefs::ThemeChoice;
use crate::ui::app::{ReliefApp, UpdateJob};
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

/// Theme names, translated (the table above holds the French keys).
fn theme_label(fr: &str) -> &'static str {
    match fr {
        "Clair" => tr("Clair"),
        "Sombre" => tr("Sombre"),
        _ => tr("Système"),
    }
}

/// What the updates block asked for.
enum UpdateAction {
    Check,
    Install,
    Restart(std::path::PathBuf),
}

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
                block_title(ui, tr("APPARENCE"));
                card(ui).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    row(ui, tr("Thème"), tr("Clair, sombre, ou comme le système."), |ui| {
                        let tabs: Vec<(&str, &str, String)> = THEMES
                            .iter()
                            .map(|(_, _, g, l)| (*g, theme_label(l), String::new()))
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
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);
                    let choice = self.prefs.language;
                    let mut picked = None;
                    row(
                        ui,
                        tr("Langue"),
                        tr("Celle du système, ou une autre au choix."),
                        |ui| {
                            let label = |c: Choice| match c {
                                Choice::System => trf(
                                    "Système ({})",
                                    &[&crate::i18n::system().native_name()],
                                ),
                                Choice::Fixed(l) => l.native_name().to_owned(),
                            };
                            egui::ComboBox::from_id_salt("language")
                                .selected_text(label(choice))
                                .width(180.0)
                                .show_ui(ui, |ui| {
                                    let options = std::iter::once(Choice::System)
                                        .chain(Lang::ALL.into_iter().map(Choice::Fixed));
                                    for c in options {
                                        if ui.selectable_label(c == choice, label(c)).clicked() {
                                            picked = Some(c);
                                        }
                                    }
                                })
                                .response
                                .widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::Role::ComboBox,
                                        true,
                                        tr("Langue"),
                                    )
                                });
                        },
                    );
                    if let Some(c) = picked.filter(|c| *c != choice) {
                        self.set_language(c);
                    }
                });

                block_title(ui, tr("MISES À JOUR"));
                card(ui).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    let flipped = row(
                        ui,
                        tr("Rechercher les mises à jour au lancement"),
                        tr("Relief demande à GitHub s'il existe une version plus récente. Rien d'autre n'est envoyé."),
                        |ui| {
                            let label = tr("Rechercher les mises à jour au lancement");
                            widgets::switch(ui, &mut self.prefs.check_updates, label).changed()
                        },
                    );
                    changed |= flipped;
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);
                    let version = trf("Version installée : {}", &[&crate::update::build_label()]);
                    let release = self.update.clone();
                    let job = self.update_job.clone();
                    let (label, hint) = match (&release, &job) {
                        (Some(r), Some(UpdateJob::Ready(_))) => (
                            trf("Relief {} est installé", &[&r.version]),
                            tr("Redémarrez Relief pour l'utiliser.").to_owned(),
                        ),
                        (Some(r), _) => (
                            trf("Relief {} est disponible", &[&r.version]),
                            trf("{} · elle remplacera celle-ci, au même endroit", &[&version]),
                        ),
                        (None, _) if !crate::update::is_release_build() => (
                            tr("Version de développement").to_owned(),
                            match &self.published {
                                Some(p) => trf("{} · compilée sur cette machine. Relief {} est publiée : récupérez-la avec git pull puis make run.", &[&crate::update::build_label(), &p.version]),
                                None => trf("{} · compilée sur cette machine : elle se met à jour avec make run, pas depuis GitHub.", &[&crate::update::build_label()]),
                            },
                        ),
                        (None, _) => (tr("Relief est à jour").to_owned(), version),
                    };
                    let mut action = None;
                    row(ui, &label, &hint, |ui| match (&release, &job) {
                        (Some(_), Some(UpdateJob::Ready(launch))) => {
                            if widgets::primary_button(ui, &trf("{}  Redémarrer", &[&ph::ARROW_CLOCKWISE]))
                                .clicked()
                            {
                                action = Some(UpdateAction::Restart(launch.clone()));
                            }
                        }
                        (Some(_), Some(UpdateJob::Downloading(f))) => {
                            ui.label(text(trf("Téléchargement… {} %", &[&format!("{:.0}", f * 100.0)]), 12.5, Weight::Medium));
                            ui.spinner();
                        }
                        (Some(_), Some(UpdateJob::Installing)) => {
                            ui.label(text(tr("Installation…"), 12.5, Weight::Medium));
                            ui.spinner();
                        }
                        (Some(r), _) => {
                            if widgets::primary_button(ui, &trf("{}  Installer", &[&ph::ARROW_CIRCLE_DOWN]))
                                .clicked()
                            {
                                action = Some(UpdateAction::Install);
                            }
                            if secondary_button(ui, "", tr("Nouveautés")).clicked() {
                                crate::ui::app::open_release(r);
                            }
                        }
                        (None, _) => {
                            if secondary_button(ui, ph::ARROWS_CLOCKWISE, tr("Vérifier maintenant")).clicked() {
                                action = Some(UpdateAction::Check);
                            }
                        }
                    });
                    if let Some(UpdateJob::Downloading(f)) = &job {
                        ui.add_space(6.0);
                        widgets::progress_track(ui, *f, palette(ui.ctx()).accent);
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                    }
                    if let Some(UpdateJob::Failed(e)) = &job {
                        ui.add_space(4.0);
                        caption(ui, trf("Dernier essai : {}", &[&e]));
                    }
                    match action {
                        Some(UpdateAction::Check) => self.check_for_update_now(),
                        Some(UpdateAction::Install) => self.install_update(),
                        Some(UpdateAction::Restart(launch)) => self.restart_into(ui.ctx(), &launch),
                        None => {}
                    }
                });

                block_title(ui, "ANALYSE");
                card(ui).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    changed |= row(
                        ui,
                        tr("Ignorer les fichiers cachés"),
                        tr("Les fichiers et dossiers dont le nom commence par un point, sauf les caches régénérables connus (.venv, .gradle, .next…)."),
                        |ui| {
                            let label = tr("Ignorer les fichiers cachés");
                            widgets::switch(ui, &mut self.opts.skip_hidden, label).changed()
                        },
                    );
                    if cfg!(unix) {
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);
                        changed |= row(
                            ui,
                            tr("Rester sur le même volume"),
                            tr("Ne pas descendre dans les disques et partages montés à l'intérieur du dossier analysé."),
                            |ui| {
                                let label = tr("Rester sur le même volume");
                                widgets::switch(ui, &mut self.opts.same_filesystem, label).changed()
                            },
                        );
                    }
                });

                block_title(ui, tr("NETTOYAGE AUTOMATIQUE"));
                self.autoclean_section(ui);

                block_title(ui, tr("À PROPOS"));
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
                    ui.label(text(tr("Relief"), 20.0, Weight::Bold).color(p.text));
                    caption(ui, trf("Version {}", &[&crate::update::build_label()]));
                    ui.add(
                        egui::Label::new(
                            text(
                                tr("Analyse de l'espace disque, suggestions d'optimisation et nettoyage, sans jamais toucher au système."),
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
                if secondary_button(ui, ph::GITHUB_LOGO, tr("Code source")).clicked() {
                    let _ = open::that("https://github.com/florent-haffner/Relief");
                }
                if secondary_button(ui, ph::BUG, tr("Signaler un bug…")).clicked() {
                    let _ = open::that(crate::crash::bug_issue());
                }
                if secondary_button(ui, ph::SCROLL, tr("Licences des composants"))
                    .on_hover_text(tr("Les licences des logiciels libres sur lesquels Relief est construit."))
                    .clicked()
                {
                    match crate::notices::write() {
                        Ok(path) => crate::fs::open(&path),
                        Err(e) => eprintln!("licences impossibles à écrire : {e}"),
                    }
                }
            });
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);
            ui.label(text(tr("Raccourcis clavier"), 13.5, Weight::Semibold));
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
