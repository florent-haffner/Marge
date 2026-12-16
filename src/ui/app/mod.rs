//! Application state and the main window loop. Each part of the window lives
//! in its own submodule: background jobs, trash, sidebar, top bar, screens,
//! dialogs, shortcuts and screenshots.
//! Here: the state of the window and what changes it; `view` names the places
//! of the window, `frame` draws one frame.

mod dialogs;
mod frame;
mod jobs;
mod meter;
mod screens;
mod screenshot;
mod shortcuts;
mod sidebar;
mod topbar;
mod trash;
pub(crate) mod videos;
mod view;

use super::fonts;
use super::icons::{self, IconStyle};
use super::theme;
use crate::apps::{App, Leftover};
use crate::autoclean;
use crate::cleanup::Target;
use crate::format;
use crate::model::{NodeId, ROOT, Tree};
use crate::places::{self, Place};
use crate::prefs::ThemeChoice;
use crate::scan::{Progress, ScanOptions};
use crate::stats::Stats;
use crate::suggest::Suggestion;
use crate::tabs::{Browser, Tab};
use crate::ui::file_filter::FileFilter;
use crate::ui::plans::{BrowserPicks, ModelPlan, PrivacyPlan, SmartPlan};
use crate::update::Release;
use crate::volume::{self, Space};
pub(crate) use dialogs::shortcuts as shortcut_list;
use egui::ThemePreference;
use jobs::{Mailbox, Msg};
pub(crate) use sidebar::open_release;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use trash::PendingTrash;
pub use view::{Section, View};

/// How long a volume capacity is reused before being queried again.
const VOLUME_TTL: Duration = Duration::from_secs(5);

/// Space left for the macOS traffic lights when the content runs under the
/// transparent title bar.
pub const TITLEBAR_INSET: f32 = if cfg!(target_os = "macos") { 28.0 } else { 0.0 };

const SIDEBAR_WIDE: f32 = 236.0;

const SIDEBAR_NARROW: f32 = 64.0;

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

pub struct MargeApp {
    pub view: View,
    pub phase: Phase,
    pub theme_pref: ThemePreference,
    pub opts: ScanOptions,
    pub places: Vec<Place>,
    /// Recent volume capacities by path, refreshed every few seconds.
    volumes: HashMap<PathBuf, (Instant, Option<Space>)>,
    mailbox: Mailbox,
    rx: crossbeam_channel::Receiver<Msg>,
    pub error: Option<marge::Error>,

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
    pub resume_batch: Option<crate::video::Queue>,
    /// Hardware HEVC encoder: `None` until looked for.
    pub hw_encoder: Option<Option<&'static str>>,
    /// Folders holding originals replaced by optimised videos.
    pub quarantines: Vec<crate::video::Quarantine>,
    pub pending_purge: Option<crate::video::Quarantine>,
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
    /// Browsers whose data the system keeps from Marge (macOS).
    pub privacy_blocked: Vec<Browser>,
    /// What the user ticked in the browsers card.
    pub browser_picks: BrowserPicks,
    pub pending_privacy: Option<PrivacyPlan>,
    /// Local AI models: `None` until measured.
    pub models: Option<crate::models::Inventory>,
    pub models_busy: bool,
    /// Models ticked in their card (see `views::models::key`).
    pub model_picks: std::collections::HashSet<String>,
    /// Every model listed, not only the largest.
    pub models_all: bool,
    pub pending_models: Option<ModelPlan>,
    /// Screenshots: demo models shown, the overview scrolled to them.
    pub models_demo: bool,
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

/// What the saved theme choice asks of egui.
fn theme_preference(choice: ThemeChoice) -> ThemePreference {
    match choice {
        ThemeChoice::System => ThemePreference::System,
        ThemeChoice::Light => ThemePreference::Light,
        ThemeChoice::Dark => ThemePreference::Dark,
    }
}

/// Fonts, palettes and the theme to show: the one asked on the command line,
/// else the saved one. Returns that theme.
fn install_look(
    ctx: &egui::Context,
    asked: Option<ThemePreference>,
    saved: ThemeChoice,
) -> ThemePreference {
    let theme_pref = asked.unwrap_or_else(|| theme_preference(saved));
    fonts::install(ctx);
    theme::install(ctx);
    ctx.set_theme(theme_pref);
    theme_pref
}

/// The application icon as two textures, light and dark, `size` pixels wide.
fn logo_pair(ctx: &egui::Context, name: &str, size: usize) -> [egui::TextureHandle; 2] {
    let texture = |name: String, style: IconStyle| {
        let img = egui::ColorImage::from_rgba_unmultiplied(
            [size, size],
            &icons::app_icon_rgba(size as u32, style),
        );
        ctx.load_texture(name, img, egui::TextureOptions::LINEAR)
    };
    [
        texture(format!("{name}-light"), IconStyle::Light),
        texture(format!("{name}-dark"), IconStyle::Dark),
    ]
}

impl MargeApp {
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
        let theme_pref = install_look(&cc.egui_ctx, theme_pref, prefs.theme);
        let (mailbox, rx) = Mailbox::new(&cc.egui_ctx);
        let mut app = MargeApp {
            view: view.unwrap_or(View::Overview),
            phase: Phase::Home,
            theme_pref,
            opts: prefs.scan_options(),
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
            ffprobe: crate::video::ffprobe_available(),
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
            models: None,
            models_busy: false,
            model_picks: Default::default(),
            models_all: false,
            pending_models: None,
            models_demo: false,
            cleanup_details: false,
            update: None,
            update_job: None,
            published: None,
            view_changed: Instant::now(),
            logo: logo_pair(&cc.egui_ctx, "marge-logo", 256),
            // Shown at 26 points: 64 px is sharp on Retina screens and uses
            // the icon's simplified small-size drawing.
            logo_small: logo_pair(&cc.egui_ctx, "marge-logo-small", 64),
            window_icon: None,
            screenshot: None,
            ready_since: None,
        };
        app.open_first_view(target, view.is_some());
        app
    }

    /// Starts what the first view shows. A folder given on the command line
    /// opens straight in Analysis (unless `view_asked`); otherwise the
    /// overview needs no scan, and Analysis asks where to look.
    fn open_first_view(&mut self, target: Option<PathBuf>, view_asked: bool) {
        if let Some(t) = target {
            if !self.view.needs_tree() && !view_asked {
                self.view = View::Summary;
            }
            self.start_scan(t);
        }
        if self.view.needs_tree() {
            self.analysis_tab = self.view;
        }
        self.refresh_autoclean();
        // The overview shows what can be freed right away.
        self.refresh_cleanup();
        self.refresh_privacy();
        self.refresh_models();
        if self.view == View::Apps {
            self.refresh_apps();
        }
    }

    // -- derived data ----------------------------------------------------------

    pub fn invalidate(&mut self) {
        self.stats = None;
        self.files_cache = None;
    }

    pub fn stats(&mut self) -> Option<&Stats> {
        let tree = self.tree.as_ref()?;
        if self.stats.as_ref().is_none_or(|s| s.focus != self.focus) {
            self.stats = Some(Stats::compute(tree, self.focus, format::now()));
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

    /// The Marge mark in the current theme's style (`small`: the simplified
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
