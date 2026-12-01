//! Smart cleanup, on the overview: Relief finds on its own what can go
//! without risk (trash, browser and developer caches,
//! old temporary files), shows the total, and
//! cleans only once the user has reviewed and allowed it.

use crate::cleanup::{Group, Target};
use crate::i18n::{tr, trf};
use crate::ui::app::ReliefApp;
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

/// Below this, there is nothing worth a button: caches that rebuild within
/// seconds of a cleanup must not bring the « Nettoyer » button back.
const NOTHING: u64 = 100 << 20;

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
    Group::ALL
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
}

/// Title and subtitle of each state.
pub(crate) fn wording(banner: &Banner) -> (String, String) {
    match banner {
        Banner::Searching => (
            tr("Recherche de ce qui peut être libéré…").into(),
            tr("Corbeille, caches des navigateurs et des outils de développement, fichiers temporaires.").into(),
        ),
        Banner::Cleaning => (
            tr("Nettoyage en cours…").into(),
            tr("Les fichiers en cours d'utilisation sont laissés en place.").into(),
        ),
        Banner::Done { freed, failed: 0 } => (
            tr("Système impeccable").into(),
            trf("{} libérés à l'instant.", &[&util::size(*freed)]),
        ),
        Banner::Done { freed, failed } => (
            trf("{} libérés", &[&util::size(*freed)]),
            trf("{} fichier(s) en cours d'utilisation laissés en place.", &[&failed]),
        ),
        Banner::Found { total, groups } => (
            trf("{} peuvent être libérés sans risque", &[&util::size(*total)]),
            if groups.iter().any(|(g, _)| *g == Group::Trash) {
                tr("Des caches qui se reconstruisent seuls, de vieux fichiers temporaires et la corbeille. Jamais vos documents ni vos photos.")
            } else {
                tr("Des caches qui se reconstruisent seuls et de vieux fichiers temporaires. Jamais vos documents ni vos photos.")
            }
            .into(),
        ),
        Banner::Clean => (
            tr("Système impeccable").into(),
            tr("Rien à libérer pour l'instant.").into(),
        ),
    }
}

impl Banner {
    /// Nothing left worth cleaning: shown as a check mark, not a figure.
    pub(crate) fn is_clean(&self) -> bool {
        matches!(self, Banner::Clean | Banner::Done { failed: 0, .. })
    }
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
            target(Group::Temp, 3, false),
        ];
        let p = proposed(&all);
        assert_eq!(p.len(), 3);
        assert_eq!(
            by_group(&p),
            [(Group::Trash, 5), (Group::Developer, 7), (Group::Temp, 3)]
        );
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
        assert!(wording(&found).1.contains("Jamais vos documents"));
        let done = Banner::Done {
            freed: 1 << 30,
            failed: 2,
        };
        assert!(wording(&done).1.contains("2 fichier(s)"));
        assert!(!done.is_clean());
    }

    #[test]
    fn a_fresh_cleanup_reads_as_clean_not_as_something_left() {
        let done = Banner::Done {
            freed: 45 << 20,
            failed: 0,
        };
        assert!(done.is_clean() && Banner::Clean.is_clean());
        let (title, sub) = wording(&done);
        assert_eq!(title, "Système impeccable");
        assert!(sub.contains("libérés à l'instant"), "{sub}");
        // What regrows right after a cleanup stays below the button.
        let regrown = [target(Group::Browser, 45 << 20, false)];
        assert!(proposed(&regrown).iter().map(|t| t.size).sum::<u64>() < NOTHING);
    }
}
