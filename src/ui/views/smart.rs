//! Smart cleanup banner, at the top of the main screens: Relief finds on its
//! own what can go without risk (trash, browser and developer caches), shows
//! the total, and cleans only once the user has reviewed and allowed it.

use egui::{Align, CornerRadius, Layout, Margin, Stroke, Ui};

use crate::cleanup::{Group, Target};
use crate::ui::app::{ReliefApp, View};
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::theme::{Palette, palette};
use crate::ui::widgets::{
    caption, chip, icon_badge, indeterminate_bar, primary_button, secondary_button,
};
use crate::util;

/// The smart cleanup waiting for the user's go: each proposed target with
/// its checkbox, and whether to also schedule the weekly run.
pub struct SmartPlan {
    pub items: Vec<(Target, bool)>,
    pub weekly: bool,
}

impl SmartPlan {
    pub fn selected(&self) -> impl Iterator<Item = &Target> {
        self.items.iter().filter(|(_, on)| *on).map(|(t, _)| t)
    }

    pub fn selected_size(&self) -> u64 {
        self.selected().map(|t| t.size).sum()
    }
}

/// Below this, there is nothing worth a button.
const NOTHING: u64 = 1 << 20;

/// What the banner shows.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Banner {
    Searching,
    Cleaning,
    Done {
        freed: u64,
        failed: usize,
    },
    Found {
        total: u64,
        groups: Vec<(Group, u64)>,
    },
    Clean,
}

/// What the user asked from the banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BannerAction {
    Review,
    Details,
}

/// Targets a smart cleanup proposes: readable and not already empty.
pub(crate) fn proposed(targets: &[Target]) -> Vec<Target> {
    targets
        .iter()
        .filter(|t| !t.blocked && (t.size > 0 || t.files > 0))
        .cloned()
        .collect()
}

/// Size per group, in display order, empty groups left out.
pub(crate) fn by_group(targets: &[Target]) -> Vec<(Group, u64)> {
    [Group::Trash, Group::Browser, Group::Developer]
        .into_iter()
        .map(|g| {
            (
                g,
                targets
                    .iter()
                    .filter(|t| t.group == g)
                    .map(|t| t.size)
                    .sum(),
            )
        })
        .filter(|&(_, size)| size > 0)
        .collect()
}

impl ReliefApp {
    /// Opens the permission dialog with everything proposed ticked.
    pub fn ask_smart_clean(&mut self) {
        let Some(targets) = &self.cleanup else { return };
        self.pending_smart = Some(SmartPlan {
            items: proposed(targets).into_iter().map(|t| (t, true)).collect(),
            weekly: false,
        });
    }

    /// State of the banner, from the cleanup discovery and the last run.
    pub(crate) fn banner(&self) -> Banner {
        if self.smart_cleaning {
            return Banner::Cleaning;
        }
        if let Some((freed, failed)) = self.smart_done {
            return Banner::Done { freed, failed };
        }
        match &self.cleanup {
            None => Banner::Searching,
            Some(_) if self.cleanup_busy => Banner::Searching,
            Some(targets) => {
                let proposed = proposed(targets);
                let total: u64 = proposed.iter().map(|t| t.size).sum();
                if total < NOTHING {
                    Banner::Clean
                } else {
                    Banner::Found {
                        total,
                        groups: by_group(&proposed),
                    }
                }
            }
        }
    }

    pub fn smart_banner(&mut self, ui: &mut Ui) {
        let auto = self.autoclean.as_ref().map(|s| s.enabled);
        match draw(ui, &self.banner(), auto) {
            Some(BannerAction::Review) => self.ask_smart_clean(),
            Some(BannerAction::Details) => {
                self.smart_done = None;
                self.set_view(View::Cleanup);
            }
            None => {}
        }
        ui.add_space(14.0);
    }
}

fn draw(ui: &mut Ui, banner: &Banner, auto: Option<bool>) -> Option<BannerAction> {
    let p = palette(ui.ctx());
    let mut action = None;
    egui::Frame::new()
        .fill(p.accent_soft)
        .stroke(Stroke::new(1.0, p.accent.gamma_multiply(0.25)))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::symmetric(22, 18))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (glyph, color) = match banner {
                    Banner::Done { failed: 0, .. } | Banner::Clean => (ph::CHECK_CIRCLE, p.good),
                    _ => (ph::SPARKLE, p.accent),
                };
                icon_badge(ui, glyph, color, 52.0);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    let (title, sub) = wording(banner);
                    ui.label(text(title, 19.0, Weight::Semibold).color(p.text));
                    caption(ui, sub);
                    ui.add_space(4.0);
                    details(ui, banner, &p);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    action = buttons(ui, banner);
                });
            });
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(text(ph::CALENDAR_CHECK, 14.0, Weight::Regular).color(p.muted));
                match auto {
                    Some(true) => {
                        ui.label(
                            text("Nettoyage automatique activé", 12.5, Weight::Medium)
                                .color(p.good),
                        );
                        caption(ui, "· caches de développement, chaque semaine");
                    }
                    Some(false) => {
                        caption(ui, "Nettoyage automatique désactivé");
                        if ui.link("Le programmer chaque semaine…").clicked() {
                            action = Some(BannerAction::Details);
                        }
                    }
                    None => {
                        caption(ui, "Nettoyage automatique…");
                    }
                }
            });
        });
    action
}

/// Title and subtitle of each state.
pub(crate) fn wording(banner: &Banner) -> (String, String) {
    match banner {
        Banner::Searching => (
            "Recherche de ce qui peut être libéré…".into(),
            "Corbeille, caches des navigateurs et des outils de développement.".into(),
        ),
        Banner::Cleaning => (
            "Nettoyage en cours…".into(),
            "Les fichiers en cours d'utilisation sont laissés en place.".into(),
        ),
        Banner::Done { freed, failed: 0 } => (
            format!("{} libérés", util::size(*freed)),
            "Tout est propre. Les caches se reconstruiront au besoin.".into(),
        ),
        Banner::Done { freed, failed } => (
            format!("{} libérés", util::size(*freed)),
            format!("{failed} fichier(s) en cours d'utilisation laissés en place."),
        ),
        Banner::Found { total, groups } => (
            format!("{} peuvent être libérés sans risque", util::size(*total)),
            if groups.iter().any(|(g, _)| *g == Group::Trash) {
                "Des caches qui se reconstruisent seuls et la corbeille. Jamais tes documents ni tes photos."
            } else {
                "Des caches qui se reconstruisent seuls. Jamais tes documents ni tes photos."
            }
            .into(),
        ),
        Banner::Clean => (
            "Ton système est propre".into(),
            "Rien d'important à nettoyer pour l'instant.".into(),
        ),
    }
}

fn details(ui: &mut Ui, banner: &Banner, p: &Palette) {
    match banner {
        Banner::Searching | Banner::Cleaning => {
            indeterminate_bar(ui, ui.available_width().min(320.0));
        }
        Banner::Found { groups, .. } => {
            ui.horizontal_wrapped(|ui| {
                for (group, size) in groups {
                    chip(
                        ui,
                        &format!("{} · {}", group.label(), util::size(*size)),
                        p.accent,
                    );
                }
            });
        }
        Banner::Done { .. } | Banner::Clean => {}
    }
}

fn buttons(ui: &mut Ui, banner: &Banner) -> Option<BannerAction> {
    let mut action = None;
    match banner {
        Banner::Found { total, .. } => {
            if primary_button(
                ui,
                &format!("{}  Nettoyer {}…", ph::BROOM, util::size(*total)),
            )
            .clicked()
            {
                action = Some(BannerAction::Review);
            }
            if secondary_button(ui, "", "Voir le détail").clicked() {
                action = Some(BannerAction::Details);
            }
        }
        Banner::Done { .. } | Banner::Clean => {
            if secondary_button(ui, "", "Voir le détail").clicked() {
                action = Some(BannerAction::Details);
            }
        }
        Banner::Searching | Banner::Cleaning => {}
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(group: Group, size: u64, blocked: bool) -> Target {
        Target {
            group,
            label: String::new(),
            id: "x",
            paths: Vec::new(),
            size,
            files: u64::from(size > 0),
            blocked,
            note: "",
        }
    }

    #[test]
    fn proposes_only_readable_non_empty_targets() {
        let all = [
            target(Group::Trash, 5, false),
            target(Group::Browser, 0, false),
            target(Group::Developer, 9, true),
            target(Group::Developer, 7, false),
        ];
        let p = proposed(&all);
        assert_eq!(p.len(), 2);
        assert_eq!(by_group(&p), [(Group::Trash, 5), (Group::Developer, 7)]);
    }

    #[test]
    fn wording_says_what_happens() {
        let found = Banner::Found {
            total: 3 << 30,
            groups: Vec::new(),
        };
        assert!(
            wording(&found)
                .0
                .contains("peuvent être libérés sans risque")
        );
        assert!(wording(&found).1.contains("Jamais tes documents"));
        let done = Banner::Done {
            freed: 1 << 30,
            failed: 2,
        };
        assert!(wording(&done).1.contains("2 fichier(s)"));
    }
}
