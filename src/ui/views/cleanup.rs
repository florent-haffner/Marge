//! Cleanup: trash, browser caches and developer caches.

use egui::{Align, Layout, Ui};

use crate::autoclean::{self, Status};
use crate::cleanup::{Group, Target};
use crate::fs;
use crate::tabs::Browser;
use crate::ui::app::ReliefApp;
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{Palette, palette};
use crate::ui::widgets::{
    caption, card, chip, grid, icon_badge, icon_button, primary_button, secondary_button,
    section_title, skeleton, title_bar, total_figure,
};
use crate::util;

/// System Settings pane for Full Disk Access.
const FULL_DISK_ACCESS: &str =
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
    pub fn cleanup_view(&mut self, ui: &mut Ui) {
        let total = self
            .cleanup
            .as_ref()
            .map(|t| t.iter().map(|t| t.size).sum());
        let refresh = title_bar(
            ui,
            "Nettoyage",
            "Corbeille et caches qui se régénèrent seuls. Cookies, mots de passe et historiques ne sont jamais touchés.",
            |ui| {
                let clicked = icon_button(ui, ph::ARROWS_CLOCKWISE, "Actualiser").clicked();
                ui.add_space(8.0);
                total_figure(ui, "à libérer", total);
                clicked
            },
        );
        if refresh {
            self.refresh_cleanup();
        }
        ui.add_space(10.0);

        let Some(targets) = self.cleanup.clone() else {
            loading(ui);
            return;
        };
        let busy = self.cleanup_busy;
        let mut ask = None;
        let mut auto = None;
        let (status, auto_busy) = (self.autoclean.clone(), self.autoclean_busy);
        let (browsers, tabs_busy) = (self.browsers.clone(), self.tabs_busy);
        let mut close_tabs = None;
        egui::ScrollArea::vertical()
            .id_salt("cleanup")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let automatic = autoclean::targets(&targets);
                if let Some(status) = &status
                    && !automatic.is_empty()
                {
                    auto = autoclean_card(ui, status, &automatic, auto_busy || busy);
                    ui.add_space(8.0);
                }
                if !browsers.is_empty() {
                    close_tabs = tabs_card(ui, &browsers, tabs_busy);
                    ui.add_space(8.0);
                }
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
            });
        if ask.is_some() {
            self.pending_clean = ask;
        }
        if let Some(b) = close_tabs {
            self.ask_close_tabs(b);
        }
        match auto {
            Some(AutoAction::Enable) => self.set_autoclean(true),
            Some(AutoAction::Disable) => self.set_autoclean(false),
            Some(AutoAction::RunNow) => self.run_autoclean_now(),
            None => {}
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
            icon_badge(ui, ph::CALENDAR_CHECK, color, 36.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(text("Nettoyage automatique", 15.0, Weight::Semibold));
                caption(ui, format!("Une fois par semaine, {}", autoclean::WHEN));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if status.enabled {
                    chip(ui, "Activé", p.good);
                } else {
                    chip(ui, "Désactivé", p.muted);
                }
            });
        });
        ui.add_space(8.0);
        let intro = if status.enabled {
            "Relief vide en arrière-plan ces caches, qui se reconstruisent seuls :"
        } else {
            "Si tu l'actives, Relief videra en arrière-plan ces caches, qui se reconstruisent seuls :"
        };
        ui.label(text(intro, 13.0, Weight::Regular));
        ui.add_space(2.0);
        for t in targets {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(text(icons::cleanup(t.id), 14.0, Weight::Regular).color(p.accent));
                ui.label(text(&t.label, 13.0, Weight::Medium));
                caption(ui, format!("· {} aujourd'hui", util::size(t.size)));
            });
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(text(ph::SHIELD_CHECK, 14.0, Weight::Regular).color(p.good));
            caption(
                ui,
                "Jamais touchés : la corbeille, les navigateurs, tes documents, photos et réglages. Tu peux l'arrêter ici à tout moment.",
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
                    if primary_button(ui, "Activer le nettoyage chaque semaine").clicked() {
                        action = Some(AutoAction::Enable);
                    }
                } else {
                    if secondary_button(ui, ph::BROOM, "Nettoyer maintenant").clicked() {
                        action = Some(AutoAction::RunNow);
                    }
                    if secondary_button(ui, "", "Désactiver").clicked() {
                        action = Some(AutoAction::Disable);
                    }
                }
            });
        });
    });
    action
}

/// Open browsers, each with a button to save then close its tabs.
fn tabs_card(ui: &mut Ui, browsers: &[Browser], busy: Option<Browser>) -> Option<Browser> {
    let p = palette(ui.ctx());
    let mut pick = None;
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            icon_badge(ui, ph::BROWSERS, p.accent, 36.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(text("Onglets des navigateurs", 15.0, Weight::Semibold));
                caption(
                    ui,
                    "Trop d'onglets ouverts ralentissent l'ordinateur. Relief enregistre d'abord leur liste, puis les ferme.",
                );
            });
        });
        ui.add_space(8.0);
        for &b in browsers {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.label(text(icons::cleanup(b.icon_id()), 15.0, Weight::Regular).color(p.accent));
                ui.label(text(b.label(), 13.5, Weight::Medium));
                caption(ui, "· ouvert");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if busy == Some(b) {
                        ui.spinner();
                        return;
                    }
                    let button = ui.add_enabled_ui(busy.is_none(), |ui| {
                        secondary_button(ui, ph::BROWSERS, "Ranger les onglets…")
                    });
                    if button.inner.clicked() {
                        pick = Some(b);
                    }
                });
            });
        }
    });
    pick
}

/// "Last run: …" line of the automatic cleanup card.
pub(crate) fn last_run(status: &Status) -> String {
    match status.last {
        Some(r) => format!(
            "Dernier passage : {} · {} libérés",
            util::date(r.at),
            util::size(r.freed)
        ),
        None => "Premier passage dimanche prochain.".to_owned(),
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
        icon_badge(ui, icons::cleanup(t.id), color, 36.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(text(&t.label, 14.0, Weight::Semibold).color(p.text));
            let sub = if t.blocked {
                "accès refusé par le système".to_owned()
            } else {
                format!("{} fichiers", util::count(t.files))
            };
            caption(ui, sub);
        });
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
            let allow = secondary_button(ui, ph::LOCK, "Autoriser l'accès…").on_hover_text(
                "Réglages Système › Confidentialité › Accès complet au disque : ajoute Relief, puis actualise.",
            );
            if allow.clicked() {
                fs::open(std::path::Path::new(FULL_DISK_ACCESS));
            }
        } else {
            let can = !busy && (t.size > 0 || t.files > 0);
            let label = text(format!("{}  Vider…", ph::BROOM), 13.0, Weight::Medium);
            let button = egui::Button::new(label).min_size(egui::vec2(0.0, 30.0));
            empty = ui.add_enabled(can, button).clicked();
        }
        if let Some(path) = t.paths.first()
            && icon_button(ui, ph::ARROW_SQUARE_OUT, "Révéler").clicked()
        {
            fs::reveal(path);
        }
    });
    empty
}
