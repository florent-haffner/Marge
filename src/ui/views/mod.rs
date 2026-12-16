//! The main views, one module each, as `impl MargeApp` blocks.
//!
//! Sub-parts of a view are plain functions that return what the user asked
//! for (a [`Nav`] request, a selection…) instead of mutating captured state:
//! the view applies it once drawing is done.

mod apps;
mod browsers;
mod cleanup;
mod explorer;
mod files;
mod models;
mod settings;
mod smart;
mod suggestions;
mod summary;
mod system;

pub use browsers::{BrowserPicks, PrivacyPlan};
pub use files::FileFilter;
pub use models::{ModelPlan, demo_models};
pub use smart::SmartPlan;

use crate::i18n::trf;
use crate::model::NodeId;
use crate::ui::app::{MargeApp, View};

/// A request to go to another view, raised by a click.
#[derive(Debug, Clone, PartialEq)]
pub enum Nav {
    /// Show the file table with this filter.
    Files(FileFilter),
    /// Open this folder in the explorer.
    Explore(NodeId),
    /// Show the suggestions.
    Suggestions,
}

impl MargeApp {
    /// Apply a navigation request.
    pub fn navigate(&mut self, nav: Nav) {
        match nav {
            Nav::Files(filter) => {
                self.filter = filter;
                self.set_view(View::Files);
            }
            Nav::Explore(id) => {
                self.set_focus(id);
                self.set_view(View::Explorer);
            }
            Nav::Suggestions => self.set_view(View::Suggestions),
        }
    }
}

/// Shorten a label to `max` characters with an ellipsis.
pub(crate) fn ellipsize(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let cut: String = s.chars().take(max.saturating_sub(1)).collect();
        trf("{}…", &[&cut])
    }
}

#[cfg(test)]
mod tests {
    use super::ellipsize;

    #[test]
    fn ellipsize_keeps_short_labels() {
        assert_eq!(ellipsize("court", 10), "court");
        assert_eq!(ellipsize("un très long nom", 8), "un très…");
        assert_eq!(ellipsize("", 0), "");
    }
}
