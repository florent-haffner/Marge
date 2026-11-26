//! Modal dialogs (trash, cleanup, uninstall, about) and toasts.
//!
//! The three destructive dialogs share [`widgets::confirm`]: header, body,
//! Cancel / action buttons, Escape to cancel.

use std::time::Duration;

use egui::{Align, Align2, Color32, CornerRadius, Layout, Margin, Sense, Stroke, Ui, vec2};

use super::ReliefApp;
use crate::apps::{App, Removal};
use crate::tabs::Browser;
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::palette;
use crate::ui::widgets::{self, Choice, Confirm, caption, secondary_button};
use crate::util;

/// Keyboard shortcuts listed in the About dialog.
fn shortcuts() -> [(String, &'static str); 7] {
    use crate::ui::cmd_key as cmd;
    let parent = if cfg!(target_os = "macos") {
        "⌫   ⌘↑".to_owned()
    } else {
        "Retour arrière   Ctrl+Haut".to_owned()
    };
    [
        (format!("{} … {}", cmd("1"), cmd("6")), "Changer de vue"),
        (cmd("O"), "Choisir un dossier"),
        (cmd("R"), "Réanalyser"),
        (cmd("F"), "Filtrer les fichiers"),
        (cmd("B"), "Barre latérale"),
        (parent, "Dossier parent"),
        ("Échap".to_owned(), "Désélectionner, fermer"),
    ]
}

/// Rows shown in a dialog listing many paths.
const MAX_LISTED: usize = 200;

impl ReliefApp {
    pub(super) fn trash_modal(&mut self, ctx: &egui::Context) {
        let (Some(pending), Some(tree)) = (&mut self.pending_trash, &self.tree) else {
            return;
        };
        let p = palette(ctx);
        let spec = Confirm {
            id: "trash-modal",
            width: 500.0,
            glyph: ph::TRASH,
            color: p.danger,
            title: "Mettre à la corbeille ?".into(),
            subtitle: format!(
                "{} — {} élément(s), {}",
                pending.label,
                pending.nodes.len(),
                util::size(pending.bytes)
            ),
            action: "Mettre à la corbeille",
            enabled: pending.can_confirm(),
        };
        let choice = widgets::confirm(ctx, &spec, |ui| {
            caption(
                ui,
                "Les éléments vont dans la corbeille du système : tu peux les restaurer tant qu'elle n'est pas vidée.",
            );
            ui.add_space(6.0);
            listing(ui, 200.0, |ui| {
                for &id in pending.nodes.iter().take(MAX_LISTED) {
                    ui.horizontal(|ui| {
                        let size = format!("{:>9}", util::size(tree.node(id).size));
                        ui.label(text(size, 12.0, Weight::Medium).color(p.muted));
                        ui.add(
                            egui::Label::new(text(tree.display_path(id), 12.5, Weight::Regular))
                                .truncate(),
                        );
                    });
                }
                if pending.nodes.len() > MAX_LISTED {
                    caption(
                        ui,
                        format!("… et {} autres", pending.nodes.len() - MAX_LISTED),
                    );
                }
            });
            if pending.needs_acknowledgement() {
                ui.add_space(8.0);
                let ack = format!(
                    "J'ai vérifié la liste de ces {} éléments",
                    util::count(pending.nodes.len() as u64)
                );
                ui.checkbox(&mut pending.acknowledged, text(ack, 13.0, Weight::Medium));
            }
        });
        match choice {
            Choice::Confirm => {
                if let Some(p) = self.pending_trash.take() {
                    self.do_trash(p);
                }
            }
            Choice::Cancel => self.pending_trash = None,
            Choice::Pending => {}
        }
    }

    pub(super) fn clean_modal(&mut self, ctx: &egui::Context) {
        let Some(target) = &self.pending_clean else {
            return;
        };
        let p = palette(ctx);
        let spec = Confirm {
            id: "clean-modal",
            width: 480.0,
            glyph: icons::cleanup(target.id),
            color: p.danger,
            title: format!("Vider « {} » ?", target.label),
            subtitle: format!(
                "{} fichiers, {}",
                util::count(target.files),
                util::size(target.size)
            ),
            action: "Supprimer définitivement",
            enabled: true,
        };
        let choice = widgets::confirm(ctx, &spec, |ui| {
            ui.label(
                text(
                    "Suppression définitive : ces fichiers ne passent pas par la corbeille.",
                    13.0,
                    Weight::Medium,
                )
                .color(p.danger),
            );
            caption(ui, target.note);
            for path in &target.paths {
                ui.label(text(path.display().to_string(), 11.5, Weight::Regular).color(p.faint));
            }
        });
        match choice {
            Choice::Confirm => {
                if let Some(t) = self.pending_clean.take() {
                    self.run_clean(t);
                }
            }
            Choice::Cancel => self.pending_clean = None,
            Choice::Pending => {}
        }
    }

    pub(super) fn uninstall_modal(&mut self, ctx: &egui::Context) {
        let Some((app, leftovers, running)) = &self.pending_uninstall else {
            return;
        };
        let p = palette(ctx);
        let version = if app.version.is_empty() {
            "version inconnue"
        } else {
            &app.version
        };
        let spec = Confirm {
            id: "uninstall-modal",
            width: 520.0,
            glyph: ph::APP_WINDOW,
            color: p.danger,
            title: format!("Désinstaller {} ?", app.name),
            subtitle: format!("{} · {version}", app.source.label()),
            action: "Désinstaller",
            enabled: true,
        };
        let choice = widgets::confirm(ctx, &spec, |ui| {
            uninstall_body(ui, app, leftovers, *running);
        });
        match choice {
            Choice::Confirm => {
                if let Some((app, leftovers, _)) = self.pending_uninstall.take() {
                    self.run_uninstall(app, leftovers);
                }
            }
            Choice::Cancel => self.pending_uninstall = None,
            Choice::Pending => {}
        }
    }

    /// Permission for the smart cleanup: what will be emptied, ticked by
    /// default, what never moves, and the weekly option.
    pub(super) fn smart_modal(&mut self, ctx: &egui::Context) {
        let auto_on = self.autoclean.as_ref().is_some_and(|s| s.enabled);
        let Some(plan) = &mut self.pending_smart else {
            return;
        };
        let p = palette(ctx);
        let total = plan.selected_size();
        let any = plan.selected().next().is_some();
        let spec = Confirm {
            id: "smart-modal",
            width: 540.0,
            glyph: ph::SPARKLE,
            color: p.accent,
            title: format!("Nettoyer {} ?", util::size(total)),
            subtitle: "Voici ce que Relief va faire. Décoche ce que tu veux garder.".into(),
            action: "Nettoyer",
            enabled: any,
        };
        let choice = widgets::confirm(ctx, &spec, |ui| {
            ui.label(text("Vider définitivement :", 13.0, Weight::Semibold));
            ui.add_space(2.0);
            listing(ui, 240.0, |ui| {
                for (t, on) in &mut plan.items {
                    ui.horizontal(|ui| {
                        ui.checkbox(on, "");
                        ui.label(text(icons::cleanup(t.id), 15.0, Weight::Regular).color(p.accent));
                        ui.label(text(&t.label, 13.0, Weight::Medium));
                        caption(ui, format!("· {}", t.group.label()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(text(util::size(t.size), 13.0, Weight::Semibold));
                        });
                    });
                }
            });
            ui.add_space(8.0);
            let browsers = plan
                .selected()
                .any(|t| t.group == crate::cleanup::Group::Browser);
            if browsers {
                ui.label(
                    text(
                        format!(
                            "{}  Ferme les navigateurs cochés avant de continuer.",
                            ph::WARNING
                        ),
                        12.5,
                        Weight::Medium,
                    )
                    .color(p.warn),
                );
            }
            ui.label(
                text(
                    format!(
                        "{}  Ne bougent jamais : tes documents, photos, mots de passe, cookies et historiques.",
                        ph::SHIELD_CHECK
                    ),
                    12.5,
                    Weight::Regular,
                )
                .color(p.muted),
            );
            if !auto_on {
                ui.add_space(8.0);
                ui.checkbox(
                    &mut plan.weekly,
                    text(
                        "Refaire automatiquement chaque semaine (caches de développement seulement)",
                        13.0,
                        Weight::Medium,
                    ),
                );
            }
        });
        match choice {
            Choice::Confirm => {
                if let Some(plan) = self.pending_smart.take() {
                    let weekly = plan.weekly;
                    let targets: Vec<_> = plan.selected().cloned().collect();
                    self.run_smart_clean(targets);
                    if weekly {
                        self.set_autoclean(true);
                    }
                }
            }
            Choice::Cancel => self.pending_smart = None,
            Choice::Pending => {}
        }
    }

    /// Confirmation before closing a browser's tabs: the list, where it will
    /// be saved, and how to get the tabs back.
    pub(super) fn tabs_modal(&mut self, ctx: &egui::Context) {
        let Some((browser, list)) = &self.pending_tabs else {
            return;
        };
        let p = palette(ctx);
        let spec = Confirm {
            id: "tabs-modal",
            width: 540.0,
            glyph: ph::BROWSERS,
            color: p.accent,
            title: format!(
                "Fermer {} onglet(s) de {} ?",
                util::count(list.len() as u64),
                browser.label()
            ),
            subtitle: "Leur liste est enregistrée avant : rien n'est perdu.".into(),
            action: "Enregistrer et fermer",
            enabled: true,
        };
        let choice = widgets::confirm(ctx, &spec, |ui| {
            listing(ui, 220.0, |ui| {
                for t in list.iter().take(MAX_LISTED) {
                    ui.add(egui::Label::new(text(&t.title, 12.5, Weight::Regular)).truncate())
                        .on_hover_text(&t.url);
                }
                if list.len() > MAX_LISTED {
                    caption(ui, format!("… et {} autres", list.len() - MAX_LISTED));
                }
            });
            ui.add_space(8.0);
            ui.label(
                text(
                    format!(
                        "{}  La liste sera enregistrée dans Documents › Relief › « Onglets {} ».html, un fichier de favoris à réimporter dans n'importe quel navigateur (Fichier › Importer).",
                        ph::FLOPPY_DISK,
                        util::stamp(util::now())
                    ),
                    12.5,
                    Weight::Regular,
                )
                .color(p.muted),
            );
            for note in tabs_notes(*browser) {
                ui.label(text(note, 12.5, Weight::Regular).color(p.muted));
            }
        });
        match choice {
            Choice::Confirm => {
                if let Some((b, list)) = self.pending_tabs.take() {
                    self.close_tabs(b, list);
                }
            }
            Choice::Cancel => self.pending_tabs = None,
            Choice::Pending => {}
        }
    }

    /// After a crash: the report as it would be sent, and the user's choice to
    /// report it on GitHub, copy it, or leave it. Shown once.
    pub(super) fn crash_modal(&mut self, ctx: &egui::Context) {
        let Some(report) = self.crash.clone() else {
            return;
        };
        let p = palette(ctx);
        let (mut done, mut copied) = (false, false);
        let resp = egui::Modal::new(egui::Id::unique("crash-modal")).show(ctx, |ui| {
            ui.set_width(560.0);
            widgets::dialog_header(
                ui,
                ph::BUG,
                p.warn,
                "Relief s'est fermé de façon inattendue",
                "Signaler le problème aide à le corriger. Rien n'est envoyé sans toi.",
            );
            ui.add_space(10.0);
            listing(ui, 220.0, |ui| {
                ui.add(
                    egui::Label::new(egui::RichText::new(&report.text).monospace().size(11.0))
                        .wrap(),
                );
            });
            ui.add_space(8.0);
            ui.label(
                text(
                    format!(
                        "{}  Ton dossier personnel et ton nom d'utilisateur sont masqués. « Signaler sur GitHub » ouvre un ticket prérempli que tu relis et envoies toi-même (compte GitHub requis).",
                        ph::SHIELD_CHECK
                    ),
                    12.5,
                    Weight::Regular,
                )
                .color(p.muted),
            );
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, "Signaler sur GitHub…").clicked() {
                    if let Err(e) = open::that(crate::crash::crash_issue(&report)) {
                        eprintln!("ticket impossible à ouvrir : {e}");
                    }
                    done = true;
                }
                if secondary_button(ui, ph::COPY, "Copier le rapport").clicked() {
                    ui.ctx().copy_text(report.text.clone());
                    copied = true;
                }
                if secondary_button(ui, "", "Ignorer").clicked() {
                    done = true;
                }
            });
        });
        if copied {
            self.toast("Rapport copié dans le presse-papiers", true);
        }
        if (done || resp.should_close())
            && let Some(report) = self.crash.take()
        {
            crate::crash::dismiss(&report);
        }
    }

    pub(super) fn about_modal(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let p = palette(ctx);
        let resp = egui::Modal::new(egui::Id::unique("about-modal")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.vertical_centered(|ui| {
                ui.add_space(6.0);
                let (r, _) = ui.allocate_exact_size(vec2(80.0, 80.0), Sense::hover());
                widgets::app_mark(ui.painter(), r, &self.logo);
                ui.add_space(6.0);
                ui.label(text("Relief", 22.0, Weight::Bold));
                caption(ui, format!("Version {}", env!("CARGO_PKG_VERSION")));
                if let Some(release) = &self.update {
                    ui.hyperlink_to(
                        text(
                            format!("{}  Version {} disponible", ph::ARROW_CIRCLE_UP, release.version),
                            13.0,
                            Weight::Semibold,
                        )
                        .color(p.accent),
                        release.url(),
                    );
                }
                ui.add_space(6.0);
                ui.label(
                    text(
                        "Analyse de l'espace disque, suggestions d'optimisation et nettoyage, sans jamais toucher au système.",
                        13.0,
                        Weight::Regular,
                    )
                    .color(p.muted),
                );
                ui.add_space(6.0);
                ui.hyperlink_to(
                    format!("{}  github.com/florent-haffner/Relief", ph::GITHUB_LOGO),
                    "https://github.com/florent-haffner/Relief",
                );
                ui.hyperlink_to(
                    format!("{}  Signaler un bug…", ph::BUG),
                    crate::crash::bug_issue(),
                );
            });
            ui.add_space(14.0);
            ui.label(text("Raccourcis clavier", 13.5, Weight::Semibold));
            ui.add_space(2.0);
            egui::Grid::new("shortcuts")
                .num_columns(2)
                .spacing([24.0, 6.0])
                .show(ui, |ui| {
                    for (k, v) in shortcuts() {
                        ui.label(text(k, 12.5, Weight::Semibold).color(p.accent));
                        ui.label(text(v, 12.5, Weight::Regular).color(p.muted));
                        ui.end_row();
                    }
                });
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary_button(ui, "", "Fermer").clicked() {
                    self.show_about = false;
                }
            });
        });
        if resp.should_close() {
            self.show_about = false;
        }
    }

    pub(super) fn toast_ui(&mut self, ctx: &egui::Context) {
        const LIFETIME: f32 = 6.0;
        let Some((msg, ok, at)) = &self.toast else {
            return;
        };
        let age = at.elapsed().as_secs_f32();
        if age > LIFETIME {
            self.toast = None;
            return;
        }
        let p = palette(ctx);
        let fade = (age / 0.2).min(1.0) * ((LIFETIME - age) / 0.4).min(1.0);
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -24.0 + 8.0 * (1.0 - fade)))
            .show(ctx, |ui| {
                ui.set_opacity(fade);
                egui::Frame::new()
                    .fill(Color32::from_rgb(32, 32, 42))
                    .stroke(Stroke::new(1.0, Color32::from_white_alpha(18)))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(16, 11))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (g, c) = if *ok {
                                (ph::CHECK_CIRCLE, p.good)
                            } else {
                                (ph::WARNING, p.warn)
                            };
                            ui.label(text(g, 16.0, Weight::Regular).color(c));
                            ui.label(
                                text(msg.as_str(), 13.0, Weight::Medium).color(Color32::WHITE),
                            );
                        });
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

/// Scrollable, tinted box listing paths.
fn listing(ui: &mut Ui, max_height: f32, add: impl FnOnce(&mut Ui)) {
    let p = palette(ui.ctx());
    egui::Frame::new()
        .fill(p.surface_hover)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(max_height)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    add(ui);
                });
        });
}

/// What an uninstall will do: the app itself, then its data.
fn uninstall_body(ui: &mut Ui, app: &App, leftovers: &[std::path::PathBuf], running: bool) {
    let p = palette(ui.ctx());
    if running {
        let warn = format!(
            "{}  {} est ouverte : quitte-la avant de continuer.",
            ph::WARNING,
            app.name
        );
        ui.label(text(warn, 13.0, Weight::Medium).color(p.warn));
        ui.add_space(4.0);
    }
    match &app.removal {
        Removal::Trash(paths) => {
            ui.label(text(
                "L'application va dans la corbeille :",
                13.0,
                Weight::Medium,
            ));
            for path in paths {
                caption(ui, path.display().to_string());
            }
        }
        Removal::Command { display, .. } => {
            ui.label(text(
                "Le désinstalleur officiel va être lancé :",
                13.0,
                Weight::Medium,
            ));
            ui.label(text(display.as_str(), 12.0, Weight::Regular).color(p.muted));
            caption(
                ui,
                "Il peut demander une confirmation ou le mot de passe administrateur.",
            );
        }
    }
    ui.add_space(6.0);
    if leftovers.is_empty() {
        caption(ui, "Aucune donnée associée sélectionnée.");
    } else {
        let title = format!(
            "Puis {} dossier(s) de données vont dans la corbeille :",
            leftovers.len()
        );
        ui.label(text(title, 13.0, Weight::Medium));
        listing(ui, 160.0, |ui| {
            for l in leftovers {
                caption(ui, l.display().to_string());
            }
        });
    }
    ui.add_space(4.0);
    caption(
        ui,
        "Tout reste récupérable dans la corbeille tant qu'elle n'est pas vidée.",
    );
}

/// What closing does to this browser and how to get the tabs back.
pub(crate) fn tabs_notes(b: Browser) -> Vec<String> {
    let mut notes = Vec::new();
    if b.reads_session() {
        notes.push(format!(
            "{}  Liste lue dans la session que {} enregistre toutes les quelques secondes : un onglet ouvert à l'instant peut manquer.",
            ph::INFO,
            b.label()
        ));
    }
    notes.push(if b.quits() {
        format!(
            "{}  {} se ferme. S'il est réglé pour rouvrir la session précédente, il rouvrira ces onglets au prochain lancement ; sinon, son historique propose de restaurer la session précédente.",
            ph::ARROW_COUNTER_CLOCKWISE,
            b.label()
        )
    } else {
        format!(
            "{}  Ferme les fenêtres du navigateur ; {} les rouvre aussi dans la plupart des navigateurs.",
            ph::ARROW_COUNTER_CLOCKWISE,
            if cfg!(target_os = "macos") {
                "⇧⌘T"
            } else {
                "Ctrl+Maj+T"
            }
        )
    });
    notes
}
