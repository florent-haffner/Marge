//! Cleanup: trash, browser caches and developer caches.

use egui::{Align, Layout, Ui};

use crate::cleanup::Group;
use crate::fs;
use crate::ui::app::StrataApp;
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::icons;
use crate::ui::theme::palette;
use crate::ui::widgets::{
    caption, card, grid, icon_badge, icon_button, page_header, secondary_button, section_title,
    skeleton,
};
use crate::util;

/// System Settings pane for Full Disk Access.
const FULL_DISK_ACCESS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";

impl StrataApp {
    pub fn cleanup_view(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let total: u64 = self.cleanup.iter().flatten().map(|t| t.size).sum();
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                page_header(
                    ui,
                    "Nettoyage",
                    "Corbeille et caches qui se régénèrent seuls. Cookies, mots de passe et historiques ne sont jamais touchés.",
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, ph::ARROWS_CLOCKWISE, "Actualiser").clicked() && !self.cleanup_busy {
                    self.refresh_cleanup();
                }
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.with_layout(Layout::top_down(Align::Max), |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        caption(ui, "à libérer");
                        let v = if self.cleanup.is_none() { "…".to_owned() } else { util::size(total) };
                        ui.label(text(v, 26.0, Weight::Bold).color(p.good));
                    });
                });
            });
        });
        ui.add_space(10.0);

        let Some(targets) = self.cleanup.clone() else {
            // Loading: skeleton cards.
            grid(ui, 6, 280.0, 3, |ui, _| {
                card(ui).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    skeleton(ui, 36.0, 36.0);
                    skeleton(ui, ui.available_width() * 0.7, 12.0);
                    skeleton(ui, ui.available_width() * 0.5, 10.0);
                });
            });
            return;
        };

        let mut ask = None;
        egui::ScrollArea::vertical()
            .id_salt("cleanup")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for group in [Group::Trash, Group::Browser, Group::Developer] {
                    let items: Vec<_> = targets.iter().filter(|t| t.group == group).collect();
                    if items.is_empty() {
                        continue;
                    }
                    ui.add_space(6.0);
                    section_title(ui, group.label());
                    grid(ui, items.len(), 280.0, 3, |ui, i| {
                        let t = items[i];
                        card(ui).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.set_min_height(118.0);
                            ui.horizontal(|ui| {
                                icon_badge(ui, icons::cleanup(t.id), if t.blocked { p.warn } else { p.accent }, 36.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 0.0;
                                    ui.label(text(&t.label, 14.0, Weight::Semibold).color(p.text));
                                    caption(ui, if t.blocked { "accès refusé par le système".to_owned() } else { format!("{} fichiers", util::count(t.files)) });
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let col = if t.size > 1 << 30 { p.warn } else { p.text };
                                    ui.label(text(util::size(t.size), 17.0, Weight::Semibold).color(col));
                                });
                            });
                            ui.add_space(4.0);
                            ui.add(egui::Label::new(text(t.note, 11.5, Weight::Regular).color(p.muted)).wrap());
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if t.blocked && cfg!(target_os = "macos") {
                                    if secondary_button(ui, ph::LOCK, "Autoriser l'accès…")
                                        .on_hover_text("Réglages Système › Confidentialité › Accès complet au disque : ajoute Strata, puis actualise.")
                                        .clicked()
                                    {
                                        fs::open(std::path::Path::new(FULL_DISK_ACCESS));
                                    }
                                } else {
                                    let can = !self.cleanup_busy && (t.size > 0 || t.files > 0);
                                    if ui.add_enabled(can, egui::Button::new(text(format!("{}  Vider…", ph::BROOM), 13.0, Weight::Medium)).min_size(egui::vec2(0.0, 30.0))).clicked() {
                                        ask = Some((*t).clone());
                                    }
                                }
                                if let Some(path) = t.paths.first()
                                    && icon_button(ui, ph::ARROW_SQUARE_OUT, "Révéler").clicked()
                                {
                                    fs::reveal(path);
                                }
                            });
                        });
                    });
                    ui.add_space(8.0);
                }
            });
        if ask.is_some() {
            self.pending_clean = ask;
        }
    }
}
