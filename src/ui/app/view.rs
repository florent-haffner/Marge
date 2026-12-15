//! The places of the window: the four sections of the sidebar, and the views
//! they open.

use crate::i18n::tr;
use crate::ui::fonts::icon as ph;

/// The four places of the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// The whole system at a glance: disk space, what can go without risk.
    Overview,
    /// A chosen location, examined in detail (tabs at the top).
    Analysis,
    Apps,
    Settings,
}

impl Section {
    pub const ALL: [Section; 4] = [
        Section::Overview,
        Section::Analysis,
        Section::Apps,
        Section::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Overview => tr("Vue d'ensemble"),
            Section::Analysis => tr("Analyse"),
            Section::Apps => tr("Applications"),
            Section::Settings => tr("Réglages"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Section::Overview => ph::GAUGE,
            Section::Analysis => ph::MAGNIFYING_GLASS,
            Section::Apps => ph::APP_WINDOW,
            Section::Settings => ph::GEAR_SIX,
        }
    }

    /// Number of the ⌘ shortcut that opens this section (1-based).
    pub fn shortcut(self) -> usize {
        Section::ALL
            .iter()
            .position(|s| *s == self)
            .map_or(0, |i| i + 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Overview,
    /// Analysis tabs, about the scanned location.
    Summary,
    Explorer,
    Files,
    Suggestions,
    Apps,
    Settings,
}

impl View {
    /// Tabs of the Analysis section, in display order.
    pub const ANALYSIS: [View; 4] = [
        View::Summary,
        View::Explorer,
        View::Files,
        View::Suggestions,
    ];

    pub fn parse(s: &str) -> Option<View> {
        match s {
            "overview" | "cleanup" => Some(View::Overview),
            "summary" | "analysis" => Some(View::Summary),
            "explorer" => Some(View::Explorer),
            "files" => Some(View::Files),
            "suggestions" => Some(View::Suggestions),
            "apps" => Some(View::Apps),
            "settings" | "about" => Some(View::Settings),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            View::Overview => tr("Vue d'ensemble"),
            View::Summary => tr("Aperçu"),
            View::Explorer => tr("Explorateur"),
            View::Files => tr("Fichiers"),
            View::Suggestions => tr("Suggestions"),
            View::Apps => tr("Applications"),
            View::Settings => tr("Réglages"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            View::Overview => ph::GAUGE,
            View::Summary => ph::CHART_DONUT,
            View::Explorer => ph::SQUARES_FOUR,
            View::Files => ph::LIST_BULLETS,
            View::Suggestions => ph::SPARKLE,
            View::Apps => ph::APP_WINDOW,
            View::Settings => ph::GEAR_SIX,
        }
    }

    pub fn section(self) -> Section {
        match self {
            View::Overview => Section::Overview,
            View::Summary | View::Explorer | View::Files | View::Suggestions => Section::Analysis,
            View::Apps => Section::Apps,
            View::Settings => Section::Settings,
        }
    }

    /// Needs a scanned tree to be shown (the Analysis tabs).
    pub fn needs_tree(self) -> bool {
        self.section() == Section::Analysis
    }
}
