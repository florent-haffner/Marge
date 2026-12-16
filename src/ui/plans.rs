//! What waits for the user's go: the cleanups shown in a confirmation, and
//! the ticks of the browser card. The app state holds them, the views fill
//! and show them.

use std::collections::HashSet;

use crate::cleanup::Target;
use crate::models::Model;
use crate::privacy::{Item, Kind};
use crate::tabs::Browser;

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

/// Models waiting for the user's go.
pub struct ModelPlan {
    pub models: Vec<Model>,
    /// « J'ai vérifié la liste », needed for several models.
    pub acknowledged: bool,
}

impl ModelPlan {
    pub(crate) fn size(&self) -> u64 {
        self.models.iter().map(|m| m.size).sum()
    }

    pub(crate) fn can_confirm(&self) -> bool {
        self.models.len() < 2 || self.acknowledged
    }
}

/// What the user ticked: caches are on unless unticked, the rest off
/// unless ticked.
#[derive(Debug, Default, Clone)]
pub struct BrowserPicks {
    pub cache_off: HashSet<String>,
    pub data_on: HashSet<(Browser, Kind)>,
}

/// Browser data waiting for the user's go.
pub struct PrivacyPlan {
    pub items: Vec<Item>,
    pub caches: Vec<Target>,
    /// Open browser that Marge will close first, announced in the dialog.
    pub quit: Option<Browser>,
}

impl PrivacyPlan {
    pub(crate) fn size(&self) -> u64 {
        self.items.iter().map(|i| i.size).sum::<u64>()
            + self.caches.iter().map(|t| t.size).sum::<u64>()
    }
}
