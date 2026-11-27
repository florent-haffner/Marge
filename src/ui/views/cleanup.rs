//! Cleanup: trash, browser caches and developer caches.

use crate::i18n::{tr, trf};
use egui::{Align, Layout, Ui};

use crate::autoclean::{self, Status};
use crate::cleanup::{Group, Target};
use crate::fs;
use crate::ui::app::ReliefApp;
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{Palette, palette};
use crate::ui::widgets::{
    badge_heading, caption, card, chip, grid, icon_button, primary_button, secondary_button,
    section_title, skeleton,
};
use crate::util;

/// System Settings pane for Full Disk Access.
pub(crate) const FULL_DISK_ACCESS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";
/// Above this size, a cache is highlighted.
const BIG_CACHE: u64 = 1 << 30;

/// What the user asked from the automatic cleanup card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutoAction {
    Enable,
    Disable,
    RunNow,
}

/// Targets of a group, in discovery order.
pub(crate) fn in_group(targets: &[Target], group: Group) -> Vec<&Target> {
    targets.iter().filter(|t| t.group == group).collect()
}

impl ReliefApp {
    /// The weekly cleanup card, with its actions applied (Settings).
    pub(crate) fn autoclean_section(&mut self, ui: &mut Ui) {
        let Some(targets) = self.cleanup.clone() else {
            loading(ui);
            return;
        };
        let Some(status) = self.autoclean.clone() else {
            return;
        };
        let automatic = autoclean::targets(&targets);
        if automatic.is_empty() {
            caption(
                ui,
                tr("Aucun cache de développement trouvé sur cet ordinateur."),
            );
            return;
        }
        let busy = self.autoclean_busy || self.cleanup_busy;
        match autoclean_card(ui, &status, &automatic, busy) {
            Some(AutoAction::Enable) => self.set_autoclean(true),
            Some(AutoAction::Disable) => self.set_autoclean(false),
            Some(AutoAction::RunNow) => self.run_autoclean_now(),
            None => {}
        }
    }

    /// Every cache and the trash, one card each, grouped (overview details).
    pub(crate) fn cleanup_targets(&mut self, ui: &mut Ui) {
        let Some(targets) = self.cleanup.clone() else {
            loading(ui);
            return;
        };
        let busy = self.cleanup_busy;
        let mut ask = None;
        for group in [Group::Trash, Group::Browser, Group::Developer] {
            let items = in_group(&targets, group);
            if items.is_empty() {
                continue;
            }
            ui.add_space(6.0);
            section_title(ui, group.label());
            grid(ui, items.len(), 280.0, 3, |ui, i| {
                if target_card(ui, items[i], busy) {
                    ask = Some(items[i].clone());
                }
            });
            ui.add_space(8.0);
        }
        if ask.is_some() {
            self.pending_clean = ask;
        }
    }
}

/// The weekly cleanup: says exactly what it will empty before the user turns
/// it on, then how the last run went.
fn autoclean_card(
    ui: &mut Ui,
    status: &Status,
    targets: &[&Target],
    busy: bool,
) -> Option<AutoAction> {
    let p = palette(ui.ctx());
    let mut action = None;
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            let color = if status.enabled { p.good } else { p.accent };
            badge_heading(
                ui,
                ph::CALENDAR_CHECK,
                color,
                36.0,
                text(tr("Nettoyage automatique"), 15.0, Weight::Semibold),
                trf("Une fois par semaine, {}", &[&autoclean::when()]),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if status.enabled {
                    chip(ui, tr("Activé"), p.good);
                } else {
                    chip(ui, tr("Désactivé"), p.muted);
                }
            });
        });
        ui.add_space(8.0);
        let intro = if status.enabled {
            tr("Relief vide en arrière-plan ces caches, qui se reconstruisent seuls :")
        } else {
            tr("Si vous l'activez, Relief videra en arrière-plan ces caches, qui se reconstruisent seuls :")
        };
        ui.label(text(intro, 13.0, Weight::Regular));
        ui.add_space(2.0);
        for t in targets {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(text(icons::cleanup(t.id), 14.0, Weight::Regular).color(p.accent));
                ui.label(text(&t.label, 13.0, Weight::Medium));
                caption(ui, trf("· {} aujourd'hui", &[&util::size(t.size)]));
            });
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(text(ph::SHIELD_CHECK, 14.0, Weight::Regular).color(p.good));
            caption(
                ui,
                tr("Jamais touchés : la corbeille, les navigateurs, vos documents, photos et réglages. Vous pouvez l'arrêter ici à tout moment."),
            );
        });
        if status.enabled {
            ui.add_space(2.0);
            caption(ui, last_run(status));
        }
        ui.add_space(8.0);
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal(|ui| {
                if !status.enabled {
                    if primary_button(ui, tr("Activer le nettoyage chaque semaine")).clicked() {
                        action = Some(AutoAction::Enable);
                    }
                } else {
                    if secondary_button(ui, ph::BROOM, tr("Nettoyer maintenant")).clicked() {
                        action = Some(AutoAction::RunNow);
                    }
                    if secondary_button(ui, "", tr("Désactiver")).clicked() {
                        action = Some(AutoAction::Disable);
                    }
                }
            });
        });
    });
    action
}

/// "Last run: …" line of the automatic cleanup card.
pub(crate) fn last_run(status: &Status) -> String {
    match status.last {
        Some(r) => trf(
            "Dernier passage : {} · {} libérés",
            &[&util::date(r.at), &util::size(r.freed)],
        ),
        None => tr("Premier passage dimanche prochain.").to_owned(),
    }
}

fn loading(ui: &mut Ui) {
    grid(ui, 6, 280.0, 3, |ui, _| {
        card(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            skeleton(ui, 36.0, 36.0);
            skeleton(ui, ui.available_width() * 0.7, 12.0);
            skeleton(ui, ui.available_width() * 0.5, 10.0);
        });
    });
}

/// One cache or trash. Returns `true` when the user asks to empty it.
fn target_card(ui: &mut Ui, t: &Target, busy: bool) -> bool {
    let p = palette(ui.ctx());
    card(ui)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(118.0);
            target_head(ui, t, &p);
            ui.add_space(4.0);
            ui.add(egui::Label::new(text(t.note, 11.5, Weight::Regular).color(p.muted)).wrap());
            ui.add_space(6.0);
            target_buttons(ui, t, busy)
        })
        .inner
}

fn target_head(ui: &mut Ui, t: &Target, p: &Palette) {
    ui.horizontal(|ui| {
        let color = if t.blocked { p.warn } else { p.accent };
        let sub = if t.blocked {
            tr("accès refusé par le système").to_owned()
        } else {
            trf("{} fichiers", &[&util::count(t.files)])
        };
        badge_heading(
            ui,
            icons::cleanup(t.id),
            color,
            36.0,
            text(&t.label, 14.0, Weight::Semibold).color(p.text),
            sub,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let color = if t.size > BIG_CACHE { p.warn } else { p.text };
            ui.label(text(util::size(t.size), 17.0, Weight::Semibold).color(color));
        });
    });
}

/// "Empty…" (or "Allow access…" when macOS blocks reading) and "Reveal".
fn target_buttons(ui: &mut Ui, t: &Target, busy: bool) -> bool {
    let mut empty = false;
    ui.horizontal(|ui| {
        if t.blocked && cfg!(target_os = "macos") {
            let allow = secondary_button(ui, ph::LOCK, tr("Autoriser l'accès…")).on_hover_text(
                tr("Réglages Système › Confidentialité › Accès complet au disque : ajoutez Relief, puis actualisez."),
            );
            if allow.clicked() {
                fs::open(std::path::Path::new(FULL_DISK_ACCESS));
            }
        } else {
            let can = !busy && (t.size > 0 || t.files > 0);
            let label = text(trf("{}  Vider…", &[&ph::BROOM]), 13.0, Weight::Medium);
            let button = egui::Button::new(label).min_size(egui::vec2(0.0, 30.0));
            empty = ui.add_enabled(can, button).clicked();
        }
        if let Some(path) = t.paths.first()
            && icon_button(ui, ph::ARROW_SQUARE_OUT, tr("Révéler")).clicked()
        {
            fs::reveal(path);
        }
    });
    empty
}
