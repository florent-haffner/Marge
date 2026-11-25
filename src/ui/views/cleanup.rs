//! Cleanup: trash, browser caches and developer caches.

use egui::{Align, Layout, Ui};

use crate::cleanup::{Group, Target};
use crate::fs;
use crate::ui::app::StrataApp;
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::{Palette, palette};
use crate::ui::widgets::{
    caption, card, grid, icon_badge, icon_button, secondary_button, section_title, skeleton,
    title_bar, total_figure,
};
use crate::util;

/// System Settings pane for Full Disk Access.
const FULL_DISK_ACCESS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";
/// Above this size, a cache is highlighted.
const BIG_CACHE: u64 = 1 << 30;

/// Targets of a group, in discovery order.
pub(crate) fn in_group(targets: &[Target], group: Group) -> Vec<&Target> {
    targets.iter().filter(|t| t.group == group).collect()
}

impl StrataApp {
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
        egui::ScrollArea::vertical()
            .id_salt("cleanup")
            .auto_shrink([false, false])
            .show(ui, |ui| {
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
                "Réglages Système › Confidentialité › Accès complet au disque : ajoute Strata, puis actualise.",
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
