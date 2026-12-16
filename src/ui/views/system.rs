//! Overview: the whole system at a glance, no folder to choose. The disk,
//! what can be freed without risk, what to do for a healthy system, and the
//! browsers. Everything here is about the machine, not a scanned location.

use crate::i18n::{tr, trf};
use egui::{Align, Layout, Margin, Ui, vec2};

use crate::cleanup::Group;
use crate::format;
use crate::places;
use crate::ui::app::{MargeApp, View};
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::theme::palette;
use crate::ui::widgets::{
    self, caption, card, chip, disk_ring, icon_badge, primary_button, secondary_button,
};

use super::smart::{Banner, proposed, wording};

/// Above this share of the disk in use, Marge suggests looking for space.
const NEARLY_FULL: f32 = 0.85;
/// A trash worth mentioning.
const BIG_TRASH: u64 = 500 << 20;

/// A step toward a healthy system, with what it does when clicked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Advice {
    pub glyph: &'static str,
    pub title: String,
    pub body: String,
    pub button: &'static str,
    pub action: AdviceAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AdviceAction {
    EmptyTrash,
    EnableAutoclean,
    AnalyseHome,
    PurgeOriginals,
    OpenSettings,
}

impl MargeApp {
    /// What Marge recommends right now, most useful first.
    pub(crate) fn advice(&mut self) -> Vec<Advice> {
        let mut out = Vec::new();
        let home_space = places::home().and_then(|h| self.volume(&h));
        if let Some(s) = home_space
            && s.used_ratio() > NEARLY_FULL
        {
            out.push(Advice {
                glyph: ph::WARNING,
                title: trf("Disque rempli à {} %", &[&format!("{:.0}", s.used_ratio() * 100.0)]),
                body: tr("En dessous de 15 % libres, le système ralentit. Analysez votre dossier personnel pour trouver les gros fichiers oubliés.").into(),
                button: tr("Analyser"),
                action: AdviceAction::AnalyseHome,
            });
        }
        if let Some(trash) = self
            .cleanup
            .as_ref()
            .and_then(|t| t.iter().find(|t| t.group == Group::Trash))
            .filter(|t| t.size > BIG_TRASH)
        {
            out.push(Advice {
                glyph: ph::TRASH,
                title: trf("La corbeille occupe {}", &[&format::size(trash.size)]),
                body: tr("Les fichiers de la corbeille prennent toujours de la place tant qu'elle n'est pas vidée.").into(),
                button: tr("Vider…"),
                action: AdviceAction::EmptyTrash,
            });
        }
        let dev_caches = self
            .cleanup
            .as_ref()
            .is_some_and(|t| !crate::autoclean::targets(t).is_empty());
        if dev_caches && self.autoclean.as_ref().is_some_and(|s| !s.enabled) {
            out.push(Advice {
                glyph: ph::CALENDAR_CHECK,
                title: tr("Les caches reviennent toujours").into(),
                body: tr("Activez le nettoyage automatique : chaque semaine, Marge vide les caches de développement, sans toucher à vos fichiers.").into(),
                button: tr("Activer"),
                action: AdviceAction::EnableAutoclean,
            });
        }
        let kept: u64 = self.quarantines.iter().map(|q| q.size).sum();
        if kept > 0 {
            out.push(Advice {
                glyph: ph::FILM_STRIP,
                title: trf("{} d'originaux de vidéos gardés de côté", &[&format::size(kept)]),
                body: tr("Les vidéos optimisées les ont remplacés. Une fois vérifiées, les originaux peuvent partir.").into(),
                button: tr("Voir…"),
                action: AdviceAction::PurgeOriginals,
            });
        }
        if let Some(r) = &self.update {
            out.push(Advice {
                glyph: ph::ARROW_CIRCLE_UP,
                title: trf("Marge {} est disponible", &[&r.version]),
                body: tr("Corrections et nouveautés : la mise à jour se télécharge depuis GitHub.")
                    .into(),
                button: tr("Voir"),
                action: AdviceAction::OpenSettings,
            });
        }
        out
    }

    fn apply_advice(&mut self, action: AdviceAction) {
        match action {
            AdviceAction::EmptyTrash => {
                self.pending_clean = self
                    .cleanup
                    .as_ref()
                    .and_then(|t| t.iter().find(|t| t.group == Group::Trash).cloned());
            }
            AdviceAction::EnableAutoclean => self.set_autoclean(true),
            AdviceAction::AnalyseHome => {
                if let Some(h) = places::home() {
                    self.start_scan(h);
                    self.set_view(View::Summary);
                }
            }
            AdviceAction::PurgeOriginals => {
                self.pending_purge = self.quarantines.first().cloned();
            }
            AdviceAction::OpenSettings => self.set_view(View::Settings),
        }
    }

    pub fn overview(&mut self, ui: &mut Ui) {
        let advice = self.advice();
        let mut chosen = None;
        egui::ScrollArea::vertical()
            .id_salt("overview")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(6.0);
                self.hero(ui);
                ui.add_space(16.0);
                if self.batch.is_some() || self.resume_batch.is_some() {
                    self.videos_banner(ui);
                    ui.add_space(6.0);
                }
                chosen = advice_card(ui, &advice);
                ui.add_space(16.0);
                self.browsers_card(ui);
                ui.add_space(16.0);
                self.models_card(ui);
                ui.add_space(16.0);
                self.details(ui);
                ui.add_space(8.0);
            });
        if let Some(a) = chosen {
            self.apply_advice(a);
        }
    }

    /// The disk and what can be freed, side by side (stacked when narrow).
    fn hero(&mut self, ui: &mut Ui) {
        let space = places::home().and_then(|h| self.volume(&h));
        let freeable = match self.banner() {
            Banner::Found { total, .. } => total,
            _ => 0,
        };
        let wide = ui.available_width() > 860.0;
        if wide {
            ui.columns(2, |cols| {
                disk_card(&mut cols[0], space, freeable);
                self.freeable_card(&mut cols[1]);
            });
        } else {
            disk_card(ui, space, freeable);
            ui.add_space(14.0);
            self.freeable_card(ui);
        }
    }

    fn freeable_card(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let banner = self.banner();
        let auto = self.autoclean.as_ref().map(|s| s.enabled);
        let mut review = false;
        let mut details = false;
        let mut enable_auto = false;
        hero_frame(ui).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(232.0);
            freeable_figure(ui, &banner);
            ui.add_space(8.0);
            if let Banner::Found { groups, .. } = &banner {
                ui.horizontal_wrapped(|ui| {
                    for (group, size) in groups {
                        chip(
                            ui,
                            &format!("{} · {}", group.label(), format::size(*size)),
                            p.accent,
                        );
                    }
                });
            }
            if matches!(banner, Banner::Searching | Banner::Cleaning) {
                widgets::indeterminate_bar(ui, ui.available_width().min(280.0));
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if let Banner::Found { total, .. } = &banner
                    && primary_button(
                        ui,
                        &trf("{}  Nettoyer {}…", &[&ph::BROOM, &format::size(*total)]),
                    )
                    .clicked()
                {
                    review = true;
                }
                let label = if self.cleanup_details {
                    tr("Masquer le détail")
                } else {
                    tr("Voir le détail")
                };
                if secondary_button(ui, "", label).clicked() {
                    details = true;
                }
            });
            ui.add_space(12.0);
            enable_auto = autoclean_line(ui, auto);
        });
        if review {
            self.ask_smart_clean();
        }
        if details {
            self.smart_done = None;
            self.cleanup_details = !self.cleanup_details;
            if self.cleanup_details && self.cleanup.is_none() {
                self.refresh_cleanup();
            }
        }
        if enable_auto {
            self.set_autoclean(true);
        }
    }

    /// Trash and caches one by one, under the hero once asked for.
    fn details(&mut self, ui: &mut Ui) {
        if !self.cleanup_details {
            return;
        }
        let p = palette(ui.ctx());
        ui.horizontal(|ui| {
            ui.label(text(tr("Détail du nettoyage"), 17.0, Weight::Semibold).color(p.text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::icon_button(ui, ph::ARROWS_CLOCKWISE, tr("Actualiser")).clicked() {
                    self.refresh_cleanup();
                }
            });
        });
        let candidates = self.cleanup.as_deref().map(proposed).unwrap_or_default();
        if candidates.is_empty() && self.cleanup.is_some() {
            caption(ui, tr("Rien à vider pour l'instant."));
        }
        self.cleanup_targets(ui);
    }
}

/// The large glass frame of the two hero cards.
fn hero_frame(ui: &Ui) -> egui::Frame {
    card(ui).inner_margin(Margin::same(26))
}

/// The hero's figure: what can be freed, or a check mark once clean.
fn freeable_figure(ui: &mut Ui, banner: &Banner) {
    let p = palette(ui.ctx());
    let (title, sub) = wording(banner);
    if banner.is_clean() {
        // Nothing left to free: a check mark, never a figure that would
        // read as « still this much to clean ».
        caption(ui, tr("ÉTAT DU SYSTÈME"));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(text(ph::CHECK_CIRCLE, 72.0, Weight::Regular).color(p.good));
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.add_space(12.0);
                ui.label(text(title, 30.0, Weight::Bold).color(p.text));
                ui.label(text(sub, 13.0, Weight::Regular).color(p.muted));
            });
        });
    } else {
        caption(ui, tr("LIBÉRABLE SANS RISQUE"));
        ui.add_space(4.0);
        let big = match banner {
            Banner::Found { total, .. } => format::size(*total),
            Banner::Done { freed, .. } => format::size(*freed),
            Banner::Clean | Banner::Searching | Banner::Cleaning => "…".to_owned(),
        };
        ui.label(text(big, 46.0, Weight::Bold).color(p.text));
        ui.add(egui::Label::new(text(sub, 13.0, Weight::Regular).color(p.muted)).wrap());
    }
}

/// Whether the weekly cleanup is on (`None` while unknown); `true` once the
/// user asked to turn it on.
fn autoclean_line(ui: &mut Ui, auto: Option<bool>) -> bool {
    let p = palette(ui.ctx());
    let mut enable = false;
    ui.horizontal(|ui| {
        ui.label(text(ph::CALENDAR_CHECK, 14.0, Weight::Regular).color(p.muted));
        match auto {
            Some(true) => {
                ui.label(
                    text(
                        tr("Nettoyage automatique chaque semaine"),
                        12.5,
                        Weight::Medium,
                    )
                    .color(p.good),
                );
            }
            Some(false) => {
                caption(ui, tr("Nettoyage automatique désactivé ·"));
                if ui
                    .link(text(tr("l'activer"), 12.5, Weight::Medium))
                    .clicked()
                {
                    enable = true;
                }
            }
            None => {
                caption(ui, tr("Nettoyage automatique…"));
            }
        }
    });
    enable
}

fn disk_card(ui: &mut Ui, space: Option<crate::volume::Space>, freeable: u64) {
    let p = palette(ui.ctx());
    hero_frame(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.set_min_height(232.0);
        let Some(space) = space else {
            caption(ui, tr("Espace disque indisponible."));
            return;
        };
        ui.horizontal(|ui| {
            disk_ring(ui, &space, freeable, 180.0);
            ui.add_space(22.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space(14.0);
                caption(ui, tr("ESPACE DISQUE"));
                ui.label(text(format::size(space.available), 40.0, Weight::Bold).color(p.text));
                ui.label(
                    text(
                        trf("libres sur {}", &[&format::size(space.total)]),
                        14.0,
                        Weight::Regular,
                    )
                    .color(p.muted),
                );
                ui.add_space(14.0);
                let row = |ui: &mut Ui, color, label: &str, value: u64| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.0, color);
                        ui.label(text(label, 12.5, Weight::Regular).color(p.muted));
                        ui.label(text(format::size(value), 12.5, Weight::Semibold).color(p.text));
                    });
                };
                row(
                    ui,
                    p.accent,
                    tr("Utilisé"),
                    space.used().saturating_sub(freeable),
                );
                if freeable > 0 {
                    row(ui, p.accent_2, tr("Libérable"), freeable);
                }
                row(ui, p.faint, tr("Libre"), space.available);
            });
        });
    });
}

/// "For a healthy system": the advice, one row each. Returns what was asked.
fn advice_card(ui: &mut Ui, advice: &[Advice]) -> Option<AdviceAction> {
    let p = palette(ui.ctx());
    let mut chosen = None;
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(text(tr("Pour un système en forme"), 17.0, Weight::Semibold).color(p.text));
        ui.add_space(8.0);
        if advice.is_empty() {
            ui.horizontal(|ui| {
                icon_badge(ui, ph::CHECK_CIRCLE, p.good, 34.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(text(tr("Tout est en ordre"), 14.0, Weight::Semibold));
                    caption(
                        ui,
                        tr("Rien à faire pour l'instant : Marge vous le dira ici."),
                    );
                });
            });
            return;
        }
        for (i, a) in advice.iter().enumerate() {
            if i > 0 {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }
            ui.horizontal(|ui| {
                let color = if a.glyph == ph::WARNING {
                    p.warn
                } else {
                    p.accent
                };
                icon_badge(ui, a.glyph, color, 34.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.set_max_width((ui.available_width() - 120.0).max(200.0));
                    ui.label(text(&a.title, 14.0, Weight::Semibold));
                    ui.add(
                        egui::Label::new(text(&a.body, 12.0, Weight::Regular).color(p.muted))
                            .wrap(),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_button(ui, "", a.button).clicked() {
                        chosen = Some(a.action);
                    }
                });
            });
        }
    });
    chosen
}
