//! Cards at the top of the Suggestions: running batch, interrupted batch,
//! originals kept aside.

use super::{BannerAction, Batch};
use crate::i18n::{tr, trf};
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::theme::palette;
use crate::ui::widgets::{
    self, badge_heading, caption, card, icon_badge, primary_button, secondary_button,
};
use crate::util;
use crate::video::{self, Quarantine, Queue};
use egui::{Align, Layout, Ui};

pub(super) fn running_card(ui: &mut Ui, b: &Batch) -> Option<BannerAction> {
    let p = palette(ui.ctx());
    let mut action = None;
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            badge_heading(
                ui,
                ph::FILM_STRIP,
                p.accent,
                36.0,
                text(
                    trf(
                        "Optimisation des vidéos · {}/{}",
                        &[&(b.index + 1), &b.total],
                    ),
                    15.0,
                    Weight::Semibold,
                ),
                trf("En cours : {}", &[&b.name]),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary_button(ui, ph::STOP, tr("Arrêter maintenant")).clicked() {
                    action = Some(BannerAction::StopNow);
                }
                let label = if b.stopping {
                    tr("Arrêt après celle-ci…")
                } else {
                    tr("Arrêter après celle-ci")
                };
                let after =
                    ui.add_enabled_ui(!b.stopping, |ui| secondary_button(ui, ph::PAUSE, label));
                if after.inner.clicked() {
                    action = Some(BannerAction::StopAfter);
                }
            });
        });
        ui.add_space(14.0);
        widgets::progress_track(ui, b.overall(), p.accent);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            caption(
                ui,
                trf(
                    "{} % du lot · vidéo en cours {} %",
                    &[
                        &format!("{:.0}", b.overall() * 100.0),
                        &format!("{:.0}", b.fraction * 100.0),
                    ],
                ),
            );
        });
        ui.add_space(12.0);
        let rate = b.meter.rate();
        let processed = b.processed();
        let ratio =
            (processed > 0 && b.saved > 0).then(|| b.saved as f32 / processed as f32 * 100.0);
        ui.columns(4, |cols| {
            let eta = b.eta().map(|s| {
                let end = chrono::Local::now() + chrono::Duration::seconds(s as i64);
                (
                    crate::ui::app::meter::duration(s),
                    trf("fin vers {}", &[&end.format("%H:%M")]),
                )
            });
            let figures = [
                (
                    tr("Temps restant"),
                    eta.as_ref()
                        .map_or_else(|| tr("estimation…").to_owned(), |e| e.0.clone()),
                    eta.map_or_else(
                        || tr("mesure du rythme").to_owned(),
                        |e| {
                            if b.stopping {
                                trf("{} · arrêt demandé", &[&e.1])
                            } else {
                                e.1
                            }
                        },
                    ),
                ),
                (
                    tr("Débit"),
                    rate.map_or_else(|| "…".to_owned(), crate::ui::app::meter::per_hour),
                    tr("de vidéos source").to_owned(),
                ),
                (
                    tr("Gagné"),
                    util::size(b.saved),
                    trf("{} vidéo(s) remplacée(s)", &[&b.done.len()]),
                ),
                (
                    tr("Compression"),
                    ratio.map_or_else(|| "…".to_owned(), |r| format!("−{r:.0} %")),
                    tr("de place économisée").to_owned(),
                ),
            ];
            for (col, (label, value, hint)) in cols.iter_mut().zip(figures) {
                col.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    caption(ui, label);
                    ui.label(text(value, 20.0, Weight::Semibold).color(p.text));
                    ui.label(text(hint, 11.5, Weight::Regular).color(p.faint));
                });
            }
        });
        if b.meter.trend.len() >= 2 {
            ui.add_space(10.0);
            caption(ui, tr("Débit au fil du temps"));
            widgets::sparkline(ui, &b.meter.trend, 44.0, p.accent);
        }
    });
    action
}

pub(super) fn resume_card(ui: &mut Ui, q: &Queue) -> Option<BannerAction> {
    let p = palette(ui.ctx());
    let mut action = None;
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            badge_heading(
                ui,
                ph::FILM_STRIP,
                p.warn,
                36.0,
                text(
                    trf(
                        "Optimisation interrompue : {} vidéo(s) restante(s)",
                        &[&q.videos.len()],
                    ),
                    15.0,
                    Weight::Semibold,
                ),
                q.root.display().to_string(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, tr("Reprendre")).clicked() {
                    action = Some(BannerAction::Resume);
                }
                if secondary_button(ui, "", tr("Abandonner")).clicked() {
                    action = Some(BannerAction::Forget);
                }
            });
        });
    });
    action
}

pub(super) fn quarantine_card(ui: &mut Ui, q: &Quarantine, now: i64) -> Option<BannerAction> {
    let p = palette(ui.ctx());
    let due = q.due(now);
    let mut action = None;
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            icon_badge(ui, ph::ARCHIVE, if due { p.warn } else { p.muted }, 36.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let days = (now - q.since).max(0) / 86_400;
                ui.label(text(
                    trf("Originaux remplacés : {} ({} fichier(s), depuis {} jour(s))", &[&util::size(q.size), &util::count(q.files), &days]),
                    15.0,
                    Weight::Semibold,
                ));
                caption(
                    ui,
                    if due {
                        trf("Les {} jours sont passés : vérifiez les vidéos optimisées dans Plex, puis libérez la place. {}", &[&video::KEEP_DAYS, &q.path.display()])
                    } else {
                        trf("Gardés le temps de vérifier les vidéos optimisées ; vidage proposé le {}. {}", &[&util::date(q.since + video::KEEP_DAYS * 86_400), &q.path.display()])
                    },
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary_button(ui, ph::TRASH, tr("Vider…")).clicked() {
                    action = Some(BannerAction::Purge(q.clone()));
                }
            });
        });
    });
    action
}
