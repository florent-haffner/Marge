//! Full-page screens: welcome and scan progress.

use std::sync::atomic::Ordering;
use std::time::Duration;

use egui::{Margin, Sense, Ui, vec2};

use super::{Phase, ReliefApp};
use crate::places::{self};
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::theme::palette;
use crate::ui::widgets::{self, caption, card, primary_button, secondary_button};
use crate::util;

impl ReliefApp {
    // -- screens -------------------------------------------------------------

    pub(super) fn home(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.16).max(20.0));
            let (r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
            widgets::app_mark(ui.painter(), r, &self.logo);
            ui.add_space(14.0);
            ui.label(text("Où passe ton espace disque ?", 28.0, Weight::Bold).color(p.text));
            ui.label(
                text(
                    "Choisis un dossier, un disque ou un partage réseau : Relief en dresse la carte et propose quoi optimiser.",
                    14.0,
                    Weight::Regular,
                )
                .color(p.muted),
            );
            ui.add_space(20.0);
            if let Some(err) = &self.error {
                ui.label(
                    text(format!("{}  Analyse impossible : {err}", ph::WARNING), 13.0, Weight::Medium).color(p.danger),
                );
                ui.add_space(10.0);
            }
            if primary_button(ui, &format!("{}  Choisir un dossier…", ph::FOLDER_OPEN)).clicked()
            {
                self.pick_folder();
            }
            ui.add_space(6.0);
            if let Some(h) = places::home()
                && secondary_button(ui, ph::HOUSE, "Analyser mon dossier personnel").clicked()
            {
                self.start_scan(h);
            }
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 420.0).max(0.0) / 2.0);
                ui.checkbox(&mut self.opts.skip_hidden, "Ignorer les fichiers cachés");
                if cfg!(unix) {
                    ui.checkbox(&mut self.opts.same_filesystem, "Rester sur le même volume");
                }
            });
            if let Some(space) = places::home().and_then(|h| self.volume(&h)) {
                ui.add_space(22.0);
                ui.allocate_ui(vec2(ui.available_width().min(460.0), 0.0), |ui| {
                    widgets::volume_card(ui, &space, None);
                });
            }
        });
    }

    pub(super) fn scanning(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let Phase::Scanning {
            target,
            progress,
            started,
        } = &self.phase
        else {
            return;
        };
        let (target, progress, started) = (target.clone(), progress.clone(), *started);
        let ld = |a: &std::sync::atomic::AtomicU64| a.load(Ordering::Relaxed);
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.18);
            ui.allocate_ui(vec2(ui.available_width().min(560.0), 0.0), |ui| {
                card(ui).inner_margin(Margin::same(28)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        widgets::icon_badge(ui, ph::MAGNIFYING_GLASS, p.accent, 40.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(text(
                                format!("Analyse de {}", util::folder_name(&target)),
                                17.0,
                                Weight::Semibold,
                            ));
                            caption(ui, target.display().to_string());
                        });
                    });
                    ui.add_space(18.0);
                    widgets::indeterminate_bar(ui, ui.available_width());
                    ui.add_space(18.0);
                    ui.columns(4, |cols| {
                        let items = [
                            ("Fichiers", util::count(ld(&progress.files))),
                            ("Dossiers", util::count(ld(&progress.dirs))),
                            ("Volume", util::size(ld(&progress.bytes))),
                            ("Durée", format!("{:.1} s", started.elapsed().as_secs_f32())),
                        ];
                        for (col, (k, v)) in cols.iter_mut().zip(items) {
                            col.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(text(v, 18.0, Weight::Semibold).color(p.text));
                                caption(ui, k);
                            });
                        }
                    });
                    ui.add_space(14.0);
                    let current = progress
                        .current
                        .lock()
                        .map(|c| c.clone())
                        .unwrap_or_default();
                    ui.add(
                        egui::Label::new(text(current, 11.5, Weight::Regular).color(p.faint))
                            .truncate(),
                    );
                    ui.add_space(12.0);
                    if secondary_button(ui, ph::X, "Annuler").clicked() {
                        progress.cancel();
                    }
                });
            });
        });
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
}
