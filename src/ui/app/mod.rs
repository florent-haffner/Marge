//! Application state and the main window loop. Each part of the window lives
//! in its own submodule: background jobs, trash, sidebar, top bar, screens,
//! dialogs, shortcuts and screenshots.

mod dialogs;
mod jobs;
mod screens;
mod screenshot;
mod shortcuts;
mod sidebar;
mod topbar;
mod trash;

use jobs::{Mailbox, Msg};
use trash::PendingTrash;

use crate::ui::views::FileFilter;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use egui::{Margin, Stroke, ThemePreference, Ui};

use super::fonts::{self, icon as ph};
use super::icons;
use super::theme::{self, palette};
use crate::apps::{App, Leftover};
use crate::cleanup::Target;
use crate::model::{NodeId, ROOT, Tree};
use crate::places::{self, Place};
use crate::scan::{Progress, ScanOptions};
use crate::stats::Stats;
use crate::suggest::{self, Suggestion};
use crate::util;
use crate::volume::{self, Space};

/// How long a volume capacity is reused before being queried again.
const VOLUME_TTL: Duration = Duration::from_secs(5);

/// Space left for the macOS traffic lights when the content runs under the
/// transparent title bar.
pub const TITLEBAR_INSET: f32 = if cfg!(target_os = "macos") { 28.0 } else { 0.0 };

const SIDEBAR_WIDE: f32 = 236.0;
const SIDEBAR_NARROW: f32 = 64.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Overview,
    Explorer,
    Files,
    Suggestions,
    Cleanup,
    Apps,
}

impl View {
    pub const ALL: [View; 6] = [
        View::Overview,
        View::Explorer,
        View::Files,
        View::Suggestions,
        View::Cleanup,
        View::Apps,
    ];

    pub fn parse(s: &str) -> Option<View> {
        match s {
            "overview" => Some(View::Overview),
            "explorer" => Some(View::Explorer),
            "files" => Some(View::Files),
            "suggestions" => Some(View::Suggestions),
            "cleanup" => Some(View::Cleanup),
            "apps" => Some(View::Apps),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            View::Overview => "Vue d'ensemble",
            View::Explorer => "Explorateur",
            View::Files => "Fichiers",
            View::Suggestions => "Suggestions",
            View::Cleanup => "Nettoyage",
            View::Apps => "Applications",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            View::Overview => ph::CHART_DONUT,
            View::Explorer => ph::SQUARES_FOUR,
            View::Files => ph::LIST_BULLETS,
            View::Suggestions => ph::SPARKLE,
            View::Cleanup => ph::BROOM,
            View::Apps => ph::APP_WINDOW,
        }
    }

    /// Number of the ⌘ shortcut that opens this view (1-based).
    pub fn shortcut(self) -> usize {
        View::ALL
            .iter()
            .position(|v| *v == self)
            .map_or(0, |i| i + 1)
    }

    /// Needs a scanned tree to be shown.
    fn needs_tree(self) -> bool {
        !matches!(self, View::Cleanup | View::Apps)
    }
}

pub enum Phase {
    Home,
    Scanning {
        target: PathBuf,
        progress: Arc<Progress>,
        started: Instant,
    },
    Ready,
}

pub struct StrataApp {
    pub view: View,
    pub phase: Phase,
    pub theme_pref: ThemePreference,
    pub opts: ScanOptions,
    pub places: Vec<Place>,
    /// Recent volume capacities by path, refreshed every few seconds.
    volumes: HashMap<PathBuf, (Instant, Option<Space>)>,
    mailbox: Mailbox,
    rx: crossbeam_channel::Receiver<Msg>,
    pub error: Option<strata::Error>,

    pub tree: Option<Arc<Tree>>,
    pub scan_elapsed: Duration,
    pub focus: NodeId,
    /// When the focus last changed (drives the treemap fade-in).
    pub focus_changed: Instant,
    pub selected: Option<NodeId>,
    pub expanded: HashSet<NodeId>,
    pub stats: Option<Stats>,

    pub suggestions: Vec<Suggestion>,
    pub analyzing: bool,
    analysis_gen: u64,
    analysis_cancel: Arc<AtomicBool>,
    pub ffprobe: bool,
    pub open_suggestion: HashSet<usize>,
    pub checked: HashMap<usize, HashSet<NodeId>>,

    pub filter: FileFilter,
    pub files_cache: Option<(FileFilter, NodeId, Vec<NodeId>)>,
    pub focus_filter: bool,

    pub pending_trash: Option<PendingTrash>,
    pub cleanup: Option<Vec<Target>>,
    pub cleanup_busy: bool,
    pub pending_clean: Option<Target>,
    pub apps: Option<Vec<App>>,
    pub apps_busy: bool,
    pub apps_filter: String,
    pub app_selected: Option<String>,
    /// Leftovers of the selected app: (app id, data); `None` while measuring.
    pub app_leftovers: Option<(String, Vec<Leftover>)>,
    pub leftover_checked: HashSet<PathBuf>,
    pub pending_uninstall: Option<(App, Vec<PathBuf>, bool)>,
    pub uninstalling: Option<String>,
    /// `--app NAME`: select this application once the list is loaded.
    pub preselect_app: Option<String>,
    pub toast: Option<(String, bool, Instant)>,
    pub sidebar_collapsed: bool,
    pub show_about: bool,
    view_changed: Instant,
    logo: egui::TextureHandle,
    /// `--screenshot FILE`: save the window once everything is loaded, then quit.
    pub screenshot: Option<PathBuf>,
    ready_since: Option<Instant>,
}

impl StrataApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        target: Option<PathBuf>,
        view: Option<View>,
        theme_pref: ThemePreference,
    ) -> Self {
        fonts::install(&cc.egui_ctx);
        theme::install(&cc.egui_ctx);
        cc.egui_ctx.set_theme(theme_pref);
        let logo = {
            let size = 256;
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [size, size],
                &icons::app_icon_rgba(size as u32),
            );
            cc.egui_ctx
                .load_texture("strata-logo", img, egui::TextureOptions::LINEAR)
        };
        let (mailbox, rx) = Mailbox::new(&cc.egui_ctx);
        let mut app = StrataApp {
            view: view.unwrap_or(View::Overview),
            phase: Phase::Home,
            theme_pref,
            opts: ScanOptions::default(),
            places: places::discover(),
            volumes: HashMap::new(),
            mailbox,
            rx,
            error: None,
            tree: None,
            scan_elapsed: Duration::ZERO,
            focus: ROOT,
            focus_changed: Instant::now(),
            selected: None,
            expanded: HashSet::new(),
            stats: None,
            suggestions: Vec::new(),
            analyzing: false,
            analysis_gen: 0,
            analysis_cancel: Arc::new(AtomicBool::new(false)),
            ffprobe: suggest::ffprobe_available(),
            open_suggestion: HashSet::new(),
            checked: HashMap::new(),
            filter: FileFilter::default(),
            files_cache: None,
            focus_filter: false,
            pending_trash: None,
            cleanup: None,
            cleanup_busy: false,
            pending_clean: None,
            apps: None,
            apps_busy: false,
            apps_filter: String::new(),
            app_selected: None,
            app_leftovers: None,
            leftover_checked: HashSet::new(),
            pending_uninstall: None,
            uninstalling: None,
            preselect_app: None,
            toast: None,
            sidebar_collapsed: false,
            show_about: false,
            view_changed: Instant::now(),
            logo,
            screenshot: None,
            ready_since: None,
        };
        // Start on the user's home folder unless a target was given.
        if let Some(t) = target.or_else(places::home) {
            app.start_scan(t);
        }
        if app.view == View::Cleanup {
            app.refresh_cleanup();
        }
        if app.view == View::Apps {
            app.refresh_apps();
        }
        app
    }

    // -- derived data ----------------------------------------------------------

    pub fn invalidate(&mut self) {
        self.stats = None;
        self.files_cache = None;
    }

    pub fn stats(&mut self) -> Option<&Stats> {
        let tree = self.tree.as_ref()?;
        if self.stats.as_ref().is_none_or(|s| s.focus != self.focus) {
            self.stats = Some(Stats::compute(tree, self.focus, util::now()));
        }
        self.stats.as_ref()
    }

    pub fn set_focus(&mut self, id: NodeId) {
        let Some(tree) = &self.tree else { return };
        if !tree.node(id).is_dir {
            self.selected = Some(id);
            return;
        }
        if id != self.focus {
            self.focus = id;
            self.focus_changed = Instant::now();
        }
        for a in tree.ancestry(id) {
            self.expanded.insert(a);
        }
    }

    pub fn set_view(&mut self, view: View) {
        if view.needs_tree() && self.tree.is_none() {
            return;
        }
        if view != self.view {
            self.view = view;
            self.view_changed = Instant::now();
        }
        if view == View::Cleanup && self.cleanup.is_none() {
            self.refresh_cleanup();
        }
        if view == View::Apps && self.apps.is_none() {
            self.refresh_apps();
        }
        if matches!(self.phase, Phase::Home) && self.tree.is_some() {
            self.phase = Phase::Ready;
        }
    }

    /// Capacity of the volume holding `path`, queried again after
    /// [`VOLUME_TTL`] so that freed space shows up without a rescan.
    pub fn volume(&mut self, path: &Path) -> Option<Space> {
        if let Some((at, space)) = self.volumes.get(path)
            && at.elapsed() < VOLUME_TTL
        {
            return *space;
        }
        let space = volume::space(path);
        self.volumes
            .insert(path.to_path_buf(), (Instant::now(), space));
        space
    }

    pub fn toast(&mut self, msg: impl Into<String>, ok: bool) {
        self.toast = Some((msg.into(), ok, Instant::now()));
    }
}

impl eframe::App for StrataApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.poll();
        let ctx = ui.ctx().clone();
        self.shortcuts(&ctx);
        let p = palette(&ctx);
        if self.analyzing {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        // The sidebar folds to icons on demand, and on narrow windows.
        let narrow = ui.max_rect().width() < 1040.0;
        let target_w = if self.sidebar_collapsed || narrow {
            SIDEBAR_NARROW
        } else {
            SIDEBAR_WIDE
        };
        let w = ctx.animate_value_with_time(egui::Id::unique("sidebar-w"), target_w, 0.2);
        egui::Panel::left("sidebar")
            .exact_size(w)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.sidebar)
                    .inner_margin(Margin::symmetric(10, 0))
                    .stroke(Stroke::new(1.0, p.border)),
            )
            .show(ui, |ui| self.sidebar(ui, w < 150.0));

        egui::Panel::top("topbar")
            .exact_size(56.0 + TITLEBAR_INSET * 0.3)
            .frame(egui::Frame::new().fill(p.bg).inner_margin(Margin {
                left: 14,
                right: 20,
                top: (TITLEBAR_INSET * 0.3) as i8,
                bottom: 0,
            }))
            .show(ui, |ui| self.topbar(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(Margin {
                left: 24,
                right: 24,
                top: 8,
                bottom: 18,
            }))
            .show(ui, |ui| {
                // Gentle fade when switching views.
                let t = (self.view_changed.elapsed().as_secs_f32() / 0.16).min(1.0);
                if t < 1.0 {
                    ui.set_opacity(0.3 + 0.7 * t);
                    ui.ctx().request_repaint();
                }
                match self.view {
                    View::Cleanup => return self.cleanup_view(ui),
                    View::Apps => return self.apps_view(ui),
                    _ => {}
                }
                match self.phase {
                    Phase::Scanning { .. } => self.scanning(ui),
                    Phase::Home => self.home(ui),
                    Phase::Ready => match self.view {
                        View::Overview => self.overview(ui),
                        View::Explorer => self.explorer(ui),
                        View::Files => self.files(ui),
                        View::Suggestions => self.suggestions_view(ui),
                        View::Cleanup | View::Apps => {}
                    },
                }
            });

        self.auto_screenshot(&ctx);
        self.trash_modal(&ctx);
        self.clean_modal(&ctx);
        self.uninstall_modal(&ctx);
        self.about_modal(&ctx);
        self.toast_ui(&ctx);
    }
}
