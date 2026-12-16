//! The three windows of a batch: confirmation, report, emptying the originals.

use crate::format;
use crate::i18n::{tr, trf};
use crate::ui::app::MargeApp;
use crate::ui::app::jobs::Msg;
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::theme::palette;
use crate::ui::widgets::{self, caption, primary_button, secondary_button};
use crate::video::{self, Encoder, Queue};
use egui::{Align, Layout};

impl MargeApp {
    /// Confirmation of a batch: the videos, the encoder, what will happen.
    pub(in crate::ui::app) fn batch_modal(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_batch.as_mut() else {
            return;
        };
        let p = palette(ctx);
        let hw = self.hw_encoder.flatten();
        let (mut start, mut cancel) = (false, false);
        let resp = egui::Modal::new(egui::Id::unique("batch-modal")).show(ctx, |ui| {
            ui.set_width(600.0);
            let n = pending.chosen().count();
            let gain: u64 = pending.chosen().map(|v| v.2).sum();
            widgets::dialog_header(
                ui,
                ph::FILM_STRIP,
                p.accent,
                &trf("Optimiser {} vidéo(s) ?", &[&n]),
                &trf("Gain estimé : {} · encodage sur cet ordinateur", &[&format::size(gain)]),
            );
            ui.add_space(10.0);
            egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                for (path, size, saving, on) in &mut pending.videos {
                    ui.horizontal(|ui| {
                        ui.checkbox(on, "");
                        ui.add(
                            egui::Label::new(text(crate::system::fs::folder_name(path), 12.5, Weight::Regular))
                                .truncate(),
                        )
                        .on_hover_text(path.display().to_string());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            caption(
                                ui,
                                format!("{} → −{}", format::size(*size), format::size(*saving)),
                            );
                        });
                    });
                }
            });
            ui.add_space(10.0);
            ui.label(text(tr("Encodage"), 13.0, Weight::Semibold));
            ui.radio_value(
                &mut pending.hardware,
                false,
                tr("Logiciel (x265) : les fichiers les plus petits, mais lent — recommandé"),
            );
            let label = match (self.hw_encoder, hw) {
                (None, _) => tr("Matériel : recherche de la puce graphique…").to_owned(),
                (Some(_), None) => tr("Matériel : aucun encodeur matériel HEVC sur cet ordinateur").to_owned(),
                (Some(_), Some(name)) => trf("Matériel ({}) : 10 à 20 fois plus rapide, fichiers 20 à 40 % plus gros", &[&name.trim_start_matches("hevc_")]),
            };
            ui.add_enabled_ui(hw.is_some(), |ui| {
                ui.radio_value(&mut pending.hardware, true, label);
            });
            ui.add_space(10.0);
            let kept = pending.root.join(video::QUARANTINE);
            for line in [
                trf("{}  Chaque vidéo est encodée sur cet ordinateur, vérifiée (même durée, toutes les pistes, au moins 10 % plus petite), puis prend la place de l'original sous le même nom en .mp4 : Plex retrouve l'épisode.", &[&ph::CHECK_CIRCLE]),
                trf("{}  Les originaux ne sont pas supprimés : ils vont dans « {} », que Plex ignore. Marge proposera de le vider dans {} jours.", &[&ph::ARCHIVE, &kept.display(), &video::KEEP_DAYS]),
                trf("{}  Compte souvent plusieurs heures. L'ordinateur reste éveillé ; vous pouvez arrêter à tout moment et reprendre au prochain lancement.", &[&ph::CLOCK]),
            ] {
                ui.label(text(line, 12.5, Weight::Regular).color(p.muted));
            }
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ok = ui.add_enabled_ui(n > 0, |ui| primary_button(ui, tr("Lancer l'optimisation")));
                if ok.inner.clicked() {
                    start = true;
                }
                if secondary_button(ui, "", tr("Annuler")).clicked() {
                    cancel = true;
                }
            });
        });
        if start {
            if let Some(pending) = self.pending_batch.take() {
                let encoder = match (pending.hardware, hw) {
                    (true, Some(name)) => Encoder::Hardware(name),
                    _ => Encoder::Software,
                };
                let videos = pending.chosen().map(|v| v.0.clone()).collect();
                self.start_batch(Queue {
                    root: pending.root,
                    encoder,
                    videos,
                });
            }
        } else if cancel || resp.should_close() {
            self.pending_batch = None;
        }
    }

    /// The end of a batch: what was optimised, what was left and why, where
    /// the originals are. Stays until closed.
    pub(in crate::ui::app) fn batch_report_modal(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.batch_report else {
            return;
        };
        let p = palette(ctx);
        let mut close = false;
        let kept = r.root.join(video::QUARANTINE);
        let resp = egui::Modal::new(egui::Id::unique("batch-report")).show(ctx, |ui| {
            ui.set_width(560.0);
            let (glyph, color) = if r.done.is_empty() {
                (ph::WARNING, p.warn)
            } else {
                (ph::CHECK_CIRCLE, p.good)
            };
            widgets::dialog_header(ui, glyph, color, &r.title(), &r.subtitle());
            ui.add_space(10.0);
            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for (name, saved) in &r.done {
                    ui.horizontal(|ui| {
                        ui.label(text(ph::CHECK, 13.0, Weight::Regular).color(p.good));
                        ui.add(egui::Label::new(text(name, 12.5, Weight::Regular)).truncate());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                text(format!("−{}", format::size(*saved)), 12.5, Weight::Semibold)
                                    .color(p.good),
                            );
                        });
                    });
                }
                for (name, why) in &r.skipped {
                    ui.horizontal(|ui| {
                        ui.label(text(ph::MINUS_CIRCLE, 13.0, Weight::Regular).color(p.warn));
                        ui.add(
                            egui::Label::new(text(format!("{name} — {why}"), 12.5, Weight::Regular))
                                .wrap(),
                        );
                    });
                }
            });
            ui.add_space(10.0);
            if !r.done.is_empty() {
                ui.label(
                    text(
                        trf("{}  Les originaux sont dans « {} » jusqu'au {} : vérifiez les vidéos dans Plex, Marge proposera ensuite de libérer la place.", &[&ph::ARCHIVE, &kept.display(), &format::date(crate::system::now() + video::KEEP_DAYS * 86_400)]),
                        12.5,
                        Weight::Regular,
                    )
                    .color(p.muted),
                );
            }
            if r.left > 0 {
                ui.label(
                    text(
                        trf("{}  Les {} vidéo(s) restante(s) peuvent être reprises depuis les Suggestions.", &[&ph::PLAY, &r.left]),
                        12.5,
                        Weight::Regular,
                    )
                    .color(p.muted),
                );
            }
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, tr("Fermer")).clicked() {
                    close = true;
                }
                if !r.done.is_empty()
                    && secondary_button(ui, ph::FOLDER_OPEN, tr("Afficher les originaux")).clicked()
                {
                    crate::fs::reveal(&kept);
                }
            });
        });
        if close || resp.should_close() {
            self.batch_report = None;
        }
    }

    /// Confirmation before deleting the originals kept aside for good.
    pub(in crate::ui::app) fn purge_modal(&mut self, ctx: &egui::Context) {
        let Some(q) = &self.pending_purge else {
            return;
        };
        let p = palette(ctx);
        let spec = widgets::Confirm {
            id: "purge-modal",
            width: 520.0,
            glyph: ph::TRASH,
            color: p.danger,
            title: trf(
                "Supprimer définitivement {} original(aux) ?",
                &[&format::count(q.files)],
            ),
            subtitle: trf(
                "{} libérés · sans retour possible",
                &[&format::size(q.size)],
            ),
            action: tr("Supprimer définitivement"),
            enabled: true,
        };
        let choice = widgets::confirm(ctx, &spec, |ui| {
            ui.label(
                text(
                    trf("{}  Les vidéos de « {} » ont été remplacées par leur version optimisée le {}. Un partage réseau n'a pas de corbeille : ces originaux seront effacés pour de bon.", &[&ph::WARNING, &q.path.display(), &format::date(q.since)]),
                    12.5,
                    Weight::Regular,
                )
                .color(p.muted),
            );
        });
        match choice {
            widgets::Choice::Confirm => {
                if let Some(q) = self.pending_purge.take() {
                    self.mailbox.spawn("purge", move |mb| {
                        let failed = video::purge(&q);
                        mb.send(Msg::Purged(q, failed));
                    });
                }
            }
            widgets::Choice::Cancel => self.pending_purge = None,
            widgets::Choice::Pending => {}
        }
    }
}
