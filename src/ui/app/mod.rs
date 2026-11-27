//! Application state and the main window loop. Each part of the window lives
//! in its own submodule: background jobs, trash, sidebar, top bar, screens,
//! dialogs, shortcuts and screenshots.

mod dialogs;
mod jobs;
mod meter;
mod screens;
mod screenshot;
mod shortcuts;
mod sidebar;
mod topbar;
mod trash;
pub(crate) mod videos;

use crate::i18n::tr;
pub(crate) use dialogs::shortcuts as shortcut_list;
use jobs::{Mailbox, Msg};
pub(crate) use sidebar::open_release;
use trash::PendingTrash;

use crate::ui::views::{FileFilter, SmartPlan};

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use egui::{Margin, Stroke, ThemePreference, Ui};

use super::fonts::{self, icon as ph};
use super::icons::{self, IconStyle};
use super::theme::{self, palette};
use crate::apps::{App, Leftover};
use crate::autoclean;
use crate::cleanup::Target;
use crate::model::{NodeId, ROOT, Tree};
use crate::places::{self, Place};
use crate::prefs::ThemeChoice;
use crate::scan::{Progress, ScanOptions};
use crate::stats::Stats;
use crate::suggest::{self, Suggestion};
use crate::tabs::{Browser, Tab};
use crate::update::Release;
use crate::util;
use crate::volume::{self, Space};

/// How long a volume capacity is reused before being queried again.
const VOLUME_TTL: Duration = Duration::from_secs(5);

/// Space left for the macOS traffic lights when the content runs under the
/// transparent title bar.
pub const TITLEBAR_INSET: f32 = if cfg!(target_os = "macos") { 28.0 } else { 0.0 };

const SIDEBAR_WIDE: f32 = 236.0;
const SIDEBAR_NARROW: f32 = 64.0;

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

/// Installing a new version, from the settings.
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateJob {
    /// Share downloaded, 0‥1.
    Downloading(f32),
    /// Checked; being put in place of this version.
    Installing,
    /// In place: restart to use it (what to launch).
    Ready(PathBuf),
    Failed(String),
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

pub struct ReliefApp {
    pub view: View,
    pub phase: Phase,
    pub theme_pref: ThemePreference,
    pub opts: ScanOptions,
    pub places: Vec<Place>,
    /// Recent volume capacities by path, refreshed every few seconds.
    volumes: HashMap<PathBuf, (Instant, Option<Space>)>,
    mailbox: Mailbox,
    rx: crossbeam_channel::Receiver<Msg>,
    pub error: Option<relief::Error>,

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
    /// Weekly automatic cleanup: `None` until read.
    pub autoclean: Option<autoclean::Status>,
    pub autoclean_busy: bool,
    /// Smart cleanup: waiting for the user's go, running, or its outcome.
    pub pending_smart: Option<SmartPlan>,
    pub smart_cleaning: bool,
    pub smart_done: Option<(u64, usize)>,
    /// Browsers open right now (macOS), the one being read or closed, and
    /// the tabs waiting for the user's go.
    pub browsers: Vec<Browser>,
    pub tabs_busy: Option<Browser>,
    pub pending_tabs: Option<(Browser, Vec<Tab>)>,
    /// Crash report from a previous run, offered once to be reported.
    pub crash: Option<crate::crash::Report>,
    /// Batch video optimisation: running, being confirmed, interrupted.
    pub batch: Option<videos::Batch>,
    pub pending_batch: Option<videos::PendingBatch>,
    pub batch_report: Option<videos::BatchReport>,
    pub resume_batch: Option<crate::transcode::Queue>,
    /// Hardware HEVC encoder: `None` until looked for.
    pub hw_encoder: Option<Option<&'static str>>,
    /// Folders holding originals replaced by optimised videos.
    pub quarantines: Vec<crate::transcode::Quarantine>,
    pub pending_purge: Option<crate::transcode::Quarantine>,
    /// `--ask-clean`: open the smart cleanup dialog once caches are measured.
    pub ask_clean_on_start: bool,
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
    /// Saved between launches.
    pub prefs: crate::prefs::Prefs,
    /// Last Analysis tab shown, reopened from the sidebar.
    pub analysis_tab: View,
    /// Browser history, cookies and sessions: `None` until measured.
    pub privacy: Option<Vec<crate::privacy::Item>>,
    pub privacy_busy: bool,
    /// Browsers whose data the system keeps from Relief (macOS).
    pub privacy_blocked: Vec<Browser>,
    /// What the user ticked in the browsers card.
    pub browser_picks: crate::ui::views::BrowserPicks,
    pub pending_privacy: Option<crate::ui::views::PrivacyPlan>,
    /// The cleanup targets listed one by one on the overview.
    pub cleanup_details: bool,
    /// Newer release found on GitHub at launch.
    pub update: Option<Release>,
    pub update_job: Option<UpdateJob>,
    /// Newer release seen by a local (dev) build: shown, not offered.
    pub published: Option<Release>,
    view_changed: Instant,
    /// The mark in both styles (light, dark), shown in the current theme's.
    logo: [egui::TextureHandle; 2],
    /// The same mark drawn for small sizes (sidebar): fewer, thicker lines.
    logo_small: [egui::TextureHandle; 2],
    /// Style of the window icon last sent to the system.
    window_icon: Option<IconStyle>,
    /// `--screenshot FILE`: save the window once everything is loaded, then quit.
    pub screenshot: Option<PathBuf>,
    ready_since: Option<Instant>,
}

impl ReliefApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        target: Option<PathBuf>,
        view: Option<View>,
        theme_pref: Option<ThemePreference>,
        lang: Option<crate::i18n::Lang>,
    ) -> Self {
        let prefs = crate::prefs::Prefs::load();
        // Before anything is labelled (places, caches…).
        crate::i18n::set(lang.unwrap_or_else(|| prefs.language.resolve()));
        let theme_pref = theme_pref.unwrap_or(match prefs.theme {
            ThemeChoice::System => ThemePreference::System,
            ThemeChoice::Light => ThemePreference::Light,
            ThemeChoice::Dark => ThemePreference::Dark,
        });
        fonts::install(&cc.egui_ctx);
        theme::install(&cc.egui_ctx);
        cc.egui_ctx.set_theme(theme_pref);
        let logo_texture = |name: &str, size: usize, style: IconStyle| {
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [size, size],
                &icons::app_icon_rgba(size as u32, style),
            );
            cc.egui_ctx
                .load_texture(name, img, egui::TextureOptions::LINEAR)
        };
        let pair = |name: &str, size: usize| {
            [
                logo_texture(&format!("{name}-light"), size, IconStyle::Light),
                logo_texture(&format!("{name}-dark"), size, IconStyle::Dark),
            ]
        };
        let logo = pair("relief-logo", 256);
        // Shown at 26 points: 64 px is sharp on Retina screens and uses the
        // icon's simplified small-size drawing.
        let logo_small = pair("relief-logo-small", 64);
        let (mailbox, rx) = Mailbox::new(&cc.egui_ctx);
        let mut app = ReliefApp {
            view: view.unwrap_or(View::Overview),
            phase: Phase::Home,
            theme_pref,
            opts: ScanOptions {
                skip_hidden: prefs.skip_hidden,
                same_filesystem: prefs.same_filesystem,
            },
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
            autoclean: None,
            autoclean_busy: false,
            pending_smart: None,
            smart_cleaning: false,
            smart_done: None,
            ask_clean_on_start: false,
            browsers: Vec::new(),
            tabs_busy: None,
            pending_tabs: None,
            crash: None,
            batch: None,
            pending_batch: None,
            batch_report: None,
            resume_batch: None,
            hw_encoder: None,
            quarantines: Vec::new(),
            pending_purge: None,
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
            prefs,
            analysis_tab: View::Summary,
            privacy: None,
            privacy_busy: false,
            privacy_blocked: Vec::new(),
            browser_picks: Default::default(),
            pending_privacy: None,
            cleanup_details: false,
            update: None,
            update_job: None,
            published: None,
            view_changed: Instant::now(),
            logo,
            logo_small,
            window_icon: None,
            screenshot: None,
            ready_since: None,
        };
        // A folder given on the command line opens straight in Analysis;
        // otherwise the overview needs no scan, and Analysis asks where to look.
        if let Some(t) = target {
            if !app.view.needs_tree() && view.is_none() {
                app.view = View::Summary;
            }
            app.start_scan(t);
        }
        if app.view.needs_tree() {
            app.analysis_tab = app.view;
        }
        app.refresh_autoclean();
        // The overview shows what can be freed right away.
        app.refresh_cleanup();
        app.refresh_privacy();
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
        // Analysis tabs need a scan; without one, Analysis asks where to look.
        let view = if view.needs_tree() && self.tree.is_none() {
            View::Summary
        } else {
            view
        };
        if view != self.view {
            self.view = view;
            self.view_changed = Instant::now();
        }
        if view.needs_tree() {
            self.analysis_tab = view;
        }
        if view == View::Overview {
            if self.cleanup.is_none() {
                self.refresh_cleanup();
            }
            if self.privacy.is_none() {
                self.refresh_privacy();
            }
        }
        if view == View::Apps && self.apps.is_none() {
            self.refresh_apps();
        }
        if matches!(self.phase, Phase::Home) && self.tree.is_some() {
            self.phase = Phase::Ready;
        }
    }

    /// Opens a section of the sidebar (Analysis: on its last tab).
    pub fn open_section(&mut self, section: Section) {
        self.set_view(match section {
            Section::Overview => View::Overview,
            Section::Analysis => self.analysis_tab,
            Section::Apps => View::Apps,
            Section::Settings => View::Settings,
        });
    }

    /// Starts the installed new version once this one has quit, then quits.
    pub fn restart_into(&mut self, ctx: &egui::Context, launch: &Path) {
        match crate::selfupdate::relaunch(launch, crate::selfupdate::Kind::current()) {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => self.toast(e.to_string(), false),
        }
    }

    /// Switches the interface language now, and relabels what was computed
    /// in the previous one (places, caches, browsers, suggestions).
    pub fn set_language(&mut self, choice: crate::i18n::Choice) {
        self.prefs.language = choice;
        crate::i18n::set(choice.resolve());
        self.places = places::discover();
        self.refresh_cleanup();
        self.refresh_privacy();
        if self.apps.is_some() {
            self.refresh_apps();
        }
        if self.tree.is_some() {
            self.start_analysis();
        }
        self.invalidate();
        self.save_prefs();
    }

    /// Saves the preferences after a change in the settings.
    pub fn save_prefs(&mut self) {
        self.prefs.skip_hidden = self.opts.skip_hidden;
        self.prefs.same_filesystem = self.opts.same_filesystem;
        self.prefs.save();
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

    /// `--ask-clean` (screenshots): the dialog opens once caches are measured.
    fn ask_clean_when_ready(&mut self) {
        if self.ask_clean_on_start && self.cleanup.is_some() && !self.cleanup_busy {
            self.ask_clean_on_start = false;
            self.ask_smart_clean();
        }
    }

    /// The Relief mark in the current theme's style (`small`: the simplified
    /// drawing, for sizes under 32 points).
    pub(crate) fn logo(&self, ctx: &egui::Context, small: bool) -> &egui::TextureHandle {
        let i = usize::from(IconStyle::of(ctx.theme()) == IconStyle::Dark);
        if small {
            &self.logo_small[i]
        } else {
            &self.logo[i]
        }
    }

    /// The window (and, outside a bundle, Dock) icon follows the theme.
    fn sync_window_icon(&mut self, ctx: &egui::Context) {
        let style = IconStyle::of(ctx.theme());
        if self.window_icon.replace(style) != Some(style) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(
                icons::window_icon(style),
            ))));
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>, ok: bool) {
        self.toast = Some((msg.into(), ok, Instant::now()));
    }
}

impl eframe::App for ReliefApp {
    /// A running encode would go on without the window: it is stopped, and
    /// the batch resumes at next launch.
    fn on_exit(&mut self) {
        if let Some(b) = &self.batch {
            b.control.stop_now();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.poll();
        self.ask_clean_when_ready();
        let ctx = ui.ctx().clone();
        self.shortcuts(&ctx);
        self.sync_window_icon(&ctx);
        let p = palette(&ctx);
        if self.analyzing {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        // Ambient light behind everything: panels are transparent over it.
        let screen = ui.max_rect();
        ui.painter().rect_filled(screen, 0.0, p.bg);
        theme::backdrop(ui.painter(), screen, &p, ctx.theme() == egui::Theme::Dark);

        // The sidebar folds to icons on demand, and on narrow windows.
        let narrow = screen.width() < 1040.0;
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
                    .fill(p.sidebar.gamma_multiply(0.72))
                    .inner_margin(Margin::symmetric(12, 0))
                    .stroke(Stroke::new(1.0, p.border.gamma_multiply(0.7))),
            )
            .show(ui, |ui| self.sidebar(ui, w < 150.0));

        egui::Panel::top("topbar")
            .exact_size(60.0 + TITLEBAR_INSET * 0.3)
            .frame(egui::Frame::new().inner_margin(Margin {
                left: 16,
                right: 24,
                top: (TITLEBAR_INSET * 0.3) as i8,
                bottom: 0,
            }))
            .show(ui, |ui| self.topbar(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(Margin {
                left: 32,
                right: 32,
                top: 6,
                bottom: 20,
            }))
            .show(ui, |ui| {
                // Gentle fade when switching views.
                let t = (self.view_changed.elapsed().as_secs_f32() / 0.16).min(1.0);
                if t < 1.0 {
                    ui.set_opacity(0.3 + 0.7 * t);
                    ui.ctx().request_repaint();
                }
                match self.view.section() {
                    Section::Overview => self.overview(ui),
                    Section::Apps => self.apps_view(ui),
                    Section::Settings => self.settings_view(ui),
                    Section::Analysis => match self.phase {
                        Phase::Scanning { .. } => self.scanning(ui),
                        Phase::Home => self.home(ui),
                        Phase::Ready => match self.view {
                            View::Explorer => {
                                self.breadcrumb_row(ui);
                                self.explorer(ui);
                            }
                            View::Files => {
                                self.breadcrumb_row(ui);
                                self.files(ui);
                            }
                            View::Suggestions => self.suggestions_view(ui),
                            _ => self.summary(ui),
                        },
                    },
                }
            });

        self.auto_screenshot(&ctx);
        self.trash_modal(&ctx);
        self.clean_modal(&ctx);
        self.uninstall_modal(&ctx);
        self.smart_modal(&ctx);
        self.tabs_modal(&ctx);
        self.crash_modal(&ctx);
        self.batch_modal(&ctx);
        self.batch_report_modal(&ctx);
        self.purge_modal(&ctx);
        if self.batch.is_some() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        self.privacy_modal(&ctx);
        self.toast_ui(&ctx);
    }
}
