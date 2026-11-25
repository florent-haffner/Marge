//! Application state, background jobs and the window shell
//! (sidebar, top bar, location picker, progress screen, dialogs, shortcuts).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};
use egui::{
    Align, Align2, Color32, CornerRadius, Key, KeyboardShortcut, Layout, Margin, Modifiers, Rect,
    Sense, Stroke, ThemePreference, Ui, vec2,
};

use super::fonts::{self, Weight, font, icon as ph, text};
use super::icons;
use super::theme::{self, palette};
use super::widgets::{self, caption, card, icon_button, primary_button, secondary_button};
use crate::apps::{self, App, Leftover};
use crate::cleanup::{self, Target};
use crate::model::{Category, NodeId, ROOT, Tree};
use crate::places::{self, Place};
use crate::safety;
use crate::scan::{self, Progress, ScanOptions, ScanOutcome};
use crate::stats::Stats;
use crate::suggest::{self, Suggestion};
use crate::util;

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

    /// Needs a scanned tree to be shown.
    fn needs_tree(self) -> bool {
        !matches!(self, View::Cleanup | View::Apps)
    }
}

enum Msg {
    Scan(ScanOutcome),
    Analysis(u64, Vec<Suggestion>),
    Cleanup(Vec<Target>),
    Cleaned(String, usize, u64),
    Apps(Vec<App>),
    Leftovers(String, Vec<Leftover>),
    Uninstalled(String, apps::Report),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Size,
    Name,
    Modified,
    Accessed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileFilter {
    pub text: String,
    pub category: Option<Category>,
    pub min_mb: u32,
    pub older_than_days: u32,
    pub sort: SortKey,
    pub desc: bool,
}

impl Default for FileFilter {
    fn default() -> Self {
        Self {
            text: String::new(),
            category: None,
            min_mb: 0,
            older_than_days: 0,
            sort: SortKey::Size,
            desc: true,
        }
    }
}

pub struct PendingTrash {
    pub nodes: Vec<NodeId>,
    pub bytes: u64,
    pub label: String,
}

pub struct StrataApp {
    pub view: View,
    pub phase: Phase,
    pub theme_pref: ThemePreference,
    pub opts: ScanOptions,
    pub places: Vec<Place>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub error: Option<String>,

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
    ctx: egui::Context,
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
        let (tx, rx) = unbounded();
        let mut app = StrataApp {
            view: view.unwrap_or(View::Overview),
            phase: Phase::Home,
            theme_pref,
            opts: ScanOptions::default(),
            places: places::discover(),
            tx,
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
            ctx: cc.egui_ctx.clone(),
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

    // -- background jobs -----------------------------------------------------

    pub fn start_scan(&mut self, target: PathBuf) {
        if let Phase::Scanning { progress, .. } = &self.phase {
            progress.cancel();
        }
        self.analysis_cancel.store(true, Ordering::Relaxed);
        let progress = Arc::new(Progress::default());
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        scan::spawn(
            target.clone(),
            self.opts.clone(),
            progress.clone(),
            move |out| {
                let _ = tx.send(Msg::Scan(out));
                ctx.request_repaint();
            },
        );
        self.error = None;
        self.phase = Phase::Scanning {
            target,
            progress,
            started: Instant::now(),
        };
    }

    pub fn pick_folder(&mut self) {
        let start = self
            .tree
            .as_ref()
            .map(|t| t.root_path.clone())
            .or_else(places::home)
            .unwrap_or_default();
        if let Some(dir) = rfd::FileDialog::new().set_directory(start).pick_folder() {
            self.start_scan(dir);
        }
    }

    fn start_analysis(&mut self) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        self.analysis_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.analysis_cancel = cancel.clone();
        self.analysis_gen += 1;
        let generation = self.analysis_gen;
        self.analyzing = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let cfg = suggest::Config {
            now: util::now(),
            probe_videos: self.ffprobe,
            hash_duplicates: true,
        };
        std::thread::Builder::new()
            .name("strata-analysis".into())
            .spawn(move || {
                let s = suggest::analyze(&tree, &cfg, &cancel);
                if !cancel.load(Ordering::Relaxed) {
                    let _ = tx.send(Msg::Analysis(generation, s));
                    ctx.request_repaint();
                }
            })
            .expect("failed to spawn analysis thread");
    }

    pub fn refresh_cleanup(&mut self) {
        if self.cleanup_busy {
            return;
        }
        self.cleanup_busy = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Cleanup(cleanup::discover()));
            ctx.request_repaint();
        });
    }

    pub fn refresh_apps(&mut self) {
        if self.apps_busy {
            return;
        }
        self.apps_busy = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Apps(apps::discover()));
            ctx.request_repaint();
        });
    }

    pub fn select_app(&mut self, app: &App) {
        if self.app_selected.as_deref() == Some(app.id.as_str()) {
            return;
        }
        self.app_selected = Some(app.id.clone());
        self.app_leftovers = None;
        self.leftover_checked.clear();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let app = app.clone();
        std::thread::spawn(move || {
            let l = apps::leftovers(&app);
            let _ = tx.send(Msg::Leftovers(app.id.clone(), l));
            ctx.request_repaint();
        });
    }

    pub fn ask_uninstall(&mut self, app: App, leftovers: Vec<PathBuf>) {
        let running = apps::is_running(&app);
        self.pending_uninstall = Some((app, leftovers, running));
    }

    fn run_uninstall(&mut self, app: App, leftovers: Vec<PathBuf>) {
        self.uninstalling = Some(app.id.clone());
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let report = apps::uninstall(&app, &leftovers);
            let _ = tx.send(Msg::Uninstalled(app.name.clone(), report));
            let _ = tx.send(Msg::Apps(apps::discover()));
            ctx.request_repaint();
        });
    }

    fn run_clean(&mut self, target: Target) {
        self.cleanup_busy = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let failed = cleanup::empty(&target);
            let left: u64 = target
                .paths
                .iter()
                .filter_map(|p| crate::fs::dir_size(p))
                .map(|s| s.0)
                .sum();
            let _ = tx.send(Msg::Cleaned(
                target.label.clone(),
                failed,
                target.size.saturating_sub(left),
            ));
            let _ = tx.send(Msg::Cleanup(cleanup::discover()));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Scan(out) => {
                    self.scan_elapsed = out.elapsed;
                    let fallback = if self.tree.is_some() {
                        Phase::Ready
                    } else {
                        Phase::Home
                    };
                    match out.result {
                        Ok(tree) if !out.cancelled => {
                            self.tree = Some(Arc::new(tree));
                            self.focus = ROOT;
                            self.focus_changed = Instant::now();
                            self.selected = None;
                            self.expanded = HashSet::from([ROOT]);
                            self.invalidate();
                            self.suggestions.clear();
                            self.checked.clear();
                            self.open_suggestion.clear();
                            self.phase = Phase::Ready;
                            self.start_analysis();
                        }
                        Ok(_) => self.phase = fallback,
                        Err(e) => {
                            self.error = Some(format!("Analyse impossible : {e}"));
                            self.phase = fallback;
                        }
                    }
                }
                Msg::Analysis(generation, s) if generation == self.analysis_gen => {
                    self.suggestions = s;
                    self.analyzing = false;
                    self.prune_suggestions();
                }
                Msg::Analysis(..) => {}
                Msg::Cleanup(t) => {
                    self.cleanup = Some(t);
                    self.cleanup_busy = false;
                }
                Msg::Apps(list) => {
                    self.apps = Some(list);
                    self.apps_busy = false;
                    if let Some(name) = self.preselect_app.take()
                        && let Some(a) = self
                            .apps
                            .iter()
                            .flatten()
                            .find(|a| a.name.eq_ignore_ascii_case(&name))
                            .cloned()
                    {
                        self.select_app(&a);
                    }
                    if let Some(id) = &self.app_selected
                        && !self.apps.iter().flatten().any(|a| &a.id == id)
                    {
                        self.app_selected = None;
                        self.app_leftovers = None;
                    }
                }
                Msg::Leftovers(id, list) => {
                    if self.app_selected.as_deref() == Some(id.as_str()) {
                        self.leftover_checked = list.iter().map(|l| l.path.clone()).collect();
                        self.app_leftovers = Some((id, list));
                    }
                }
                Msg::Uninstalled(name, report) => {
                    self.uninstalling = None;
                    self.app_selected = None;
                    self.app_leftovers = None;
                    match (report.command_ok, report.trash.failed.first()) {
                        (Some(false), _) => self.toast(
                            format!("Le désinstalleur de {name} a échoué ou a été annulé : rien d'autre n'a été supprimé."),
                            false,
                        ),
                        (_, Some((p, e))) => self.toast(
                            format!(
                                "{name} : {} élément(s) à la corbeille, {} échec(s) ({} : {e})",
                                report.trash.removed.len(),
                                report.trash.failed.len(),
                                p.display()
                            ),
                            false,
                        ),
                        _ => self.toast(
                            format!("{name} est désinstallée · {} élément(s) à la corbeille", report.trash.removed.len()),
                            true,
                        ),
                    }
                }
                Msg::Cleaned(label, failed, freed) => {
                    if failed == 0 {
                        self.toast(
                            format!("{label} vidé · {} libérés", util::size(freed)),
                            true,
                        );
                    } else {
                        self.toast(
                            format!(
                                "{label} : {} libérés, {failed} élément(s) en cours d'utilisation ou protégés",
                                util::size(freed)
                            ),
                            false,
                        );
                    }
                }
            }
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

    pub fn toast(&mut self, msg: impl Into<String>, ok: bool) {
        self.toast = Some((msg.into(), ok, Instant::now()));
    }

    // -- trash -------------------------------------------------------------

    pub fn ask_trash(&mut self, nodes: Vec<NodeId>, label: impl Into<String>) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let (nodes, refused): (Vec<NodeId>, Vec<NodeId>) = nodes
            .into_iter()
            .filter(|&n| tree.node(n).alive && n != ROOT)
            .partition(|&n| safety::protected(&tree.path(n)).is_none());
        if let Some(&first) = refused.first() {
            let why = safety::protected(&tree.path(first)).unwrap_or("protégé");
            self.toast(
                format!(
                    "{} élément(s) protégé(s) exclu(s) ({why}) : Strata ne touche jamais aux fichiers système ni aux données d'applications.",
                    refused.len()
                ),
                false,
            );
        }
        if nodes.is_empty() {
            return;
        }
        let bytes = nodes.iter().map(|&n| tree.node(n).size).sum();
        self.pending_trash = Some(PendingTrash {
            nodes,
            bytes,
            label: label.into(),
        });
    }

    fn do_trash(&mut self, pending: PendingTrash) {
        let Some(tree) = self.tree.as_mut() else {
            return;
        };
        let mut done = Vec::new();
        let mut failed = 0;
        let mut last_err = String::new();
        for &id in &pending.nodes {
            let path = tree.path(id);
            if !tree.node(id).alive || safety::protected(&path).is_some() {
                continue;
            }
            match trash::delete(path) {
                Ok(()) => done.push(id),
                Err(e) => {
                    failed += 1;
                    last_err = e.to_string();
                }
            }
        }
        let freed: u64 = done.iter().map(|&id| tree.node(id).size).sum();
        let t = Arc::make_mut(tree);
        for &id in &done {
            t.remove(id);
        }
        if !t.node(self.focus).alive {
            self.focus = ROOT;
        }
        if self.selected.is_some_and(|s| !t.node(s).alive) {
            self.selected = None;
        }
        self.invalidate();
        self.prune_suggestions();
        if failed == 0 {
            self.toast(
                format!(
                    "{} élément(s) mis à la corbeille · {} libérés",
                    done.len(),
                    util::size(freed)
                ),
                true,
            );
        } else {
            self.toast(
                format!(
                    "{} élément(s) à la corbeille, {failed} échec(s) : {last_err}. Les volumes réseau n'ont souvent pas de corbeille.",
                    done.len()
                ),
                false,
            );
        }
    }

    fn prune_suggestions(&mut self) {
        let Some(tree) = &self.tree else { return };
        for s in &mut self.suggestions {
            s.items.retain(|i| tree.node(i.node).alive);
            s.refresh();
        }
        for set in self.checked.values_mut() {
            set.retain(|&n| tree.node(n).alive);
        }
    }

    // -- shell: sidebar ------------------------------------------------------

    fn nav_item(
        &mut self,
        ui: &mut Ui,
        view: View,
        badge: &str,
        collapsed: bool,
        active_rect: &mut Option<Rect>,
    ) {
        let p = palette(ui.ctx());
        let enabled = !view.needs_tree() || self.tree.is_some();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
        let active = self.view == view
            && !matches!(self.phase, Phase::Scanning { .. } | Phase::Home)
            || self.view == view && view == View::Cleanup;
        if active {
            *active_rect = Some(rect);
        }
        let hover = ui
            .ctx()
            .animate_bool_responsive(resp.id, resp.hovered() && enabled && !active);
        if hover > 0.0 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(8),
                p.surface_hover.gamma_multiply(hover),
            );
        }
        let color = if !enabled {
            p.faint
        } else if active {
            p.accent
        } else {
            p.text
        };
        let icon_x = if collapsed {
            rect.center().x
        } else {
            rect.left() + 18.0
        };
        ui.painter().text(
            egui::pos2(icon_x, rect.center().y),
            Align2::CENTER_CENTER,
            view.icon(),
            font(17.0, Weight::Regular),
            color,
        );
        if !collapsed {
            ui.painter().text(
                rect.left_center() + vec2(36.0, 0.0),
                Align2::LEFT_CENTER,
                view.label(),
                font(
                    13.5,
                    if active {
                        Weight::Semibold
                    } else {
                        Weight::Medium
                    },
                ),
                color,
            );
        }
        if !badge.is_empty() {
            let (c, w) = if collapsed {
                (rect.center() + vec2(11.0, -9.0), 16.0)
            } else {
                (rect.right_center() - vec2(20.0, 0.0), 24.0)
            };
            ui.painter().rect_filled(
                Rect::from_center_size(c, vec2(w, 16.0)),
                CornerRadius::same(8),
                p.accent,
            );
            ui.painter().text(
                c,
                Align2::CENTER_CENTER,
                badge,
                font(10.5, Weight::Semibold),
                Color32::WHITE,
            );
        }
        let n = View::ALL.iter().position(|v| *v == view).unwrap_or(0) + 1;
        let tip = if enabled {
            format!("{}  ⌘{n}", view.label())
        } else {
            "Disponible une fois l'analyse terminée".to_owned()
        };
        if resp.on_hover_text(tip).clicked() && enabled {
            self.set_view(view);
        }
    }

    fn sidebar(&mut self, ui: &mut Ui, collapsed: bool) {
        let p = palette(ui.ctx());
        ui.add_space(TITLEBAR_INSET + 14.0);

        // Brand.
        ui.horizontal(|ui| {
            ui.add_space(if collapsed { 9.0 } else { 6.0 });
            let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
            app_mark(ui.painter(), r, &self.logo);
            if !collapsed {
                ui.add_space(2.0);
                ui.label(text("Strata", 16.0, Weight::Bold).color(p.text));
            }
        });
        ui.add_space(18.0);

        let n_sugg = self
            .suggestions
            .iter()
            .filter(|s| !s.items.is_empty())
            .count();
        let mut active_rect = None;
        // Selection pill, painted under the items and slid between them.
        let pill_slot = ui.painter().add(egui::Shape::Noop);
        let nav_top = ui.cursor().top();
        for view in View::ALL {
            let badge = match view {
                View::Suggestions if self.analyzing => "…".to_owned(),
                View::Suggestions if n_sugg > 0 => n_sugg.to_string(),
                _ => String::new(),
            };
            self.nav_item(ui, view, &badge, collapsed, &mut active_rect);
            ui.add_space(-4.0);
        }
        if let Some(r) = active_rect {
            let y = ui.ctx().animate_value_with_time(
                egui::Id::unique("nav-pill"),
                r.top() - nav_top,
                0.2,
            );
            let pill = Rect::from_min_size(egui::pos2(r.left(), nav_top + y), r.size());
            ui.painter().set(
                pill_slot,
                egui::Shape::rect_filled(pill, CornerRadius::same(8), p.accent_soft),
            );
        }

        // Places.
        ui.add_space(20.0);
        if !collapsed {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.label(text("EMPLACEMENTS", 10.5, Weight::Semibold).color(p.faint));
            });
        }
        let mut clicked = None;
        let current_root = self.tree.as_ref().map(|t| t.root_path.clone());
        egui::ScrollArea::vertical()
            .id_salt("places")
            .max_height((ui.available_height() - 70.0).max(60.0))
            .show(ui, |ui| {
                for place in &self.places {
                    let current = current_root.as_ref() == Some(&place.path);
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                    let hover = ui.ctx().animate_bool_responsive(resp.id, resp.hovered());
                    if hover > 0.0 {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(8),
                            p.surface_hover.gamma_multiply(hover),
                        );
                    }
                    let icon_x = if collapsed {
                        rect.center().x
                    } else {
                        rect.left() + 18.0
                    };
                    ui.painter().text(
                        egui::pos2(icon_x, rect.center().y),
                        Align2::CENTER_CENTER,
                        icons::place(place.kind),
                        font(16.0, Weight::Regular),
                        if current { p.accent } else { p.muted },
                    );
                    if !collapsed {
                        ui.painter_at(rect.shrink2(vec2(4.0, 0.0))).text(
                            rect.left_center() + vec2(36.0, 0.0),
                            Align2::LEFT_CENTER,
                            &place.label,
                            font(
                                13.0,
                                if current {
                                    Weight::Medium
                                } else {
                                    Weight::Regular
                                },
                            ),
                            if current { p.accent } else { p.text },
                        );
                    }
                    let tip = format!(
                        "{}{}",
                        place.path.display(),
                        if place.network {
                            "\nVolume réseau : l'analyse peut être plus lente"
                        } else {
                            ""
                        }
                    );
                    if resp.on_hover_text(tip).clicked() {
                        clicked = Some(place.path.clone());
                    }
                }
            });
        if let Some(path) = clicked {
            self.start_scan(path);
        }

        // Footer: theme and about.
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            ui.add_space(14.0);
            if collapsed {
                if icon_button(ui, ph::INFO, "À propos de Strata").clicked() {
                    self.show_about = true;
                }
                return;
            }
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                let idx = match self.theme_pref {
                    ThemePreference::System => 0,
                    ThemePreference::Light => 1,
                    ThemePreference::Dark => 2,
                };
                if let Some(i) = widgets::segmented(
                    ui,
                    &[
                        (ph::DESKTOP, "Suivre le système"),
                        (ph::SUN, "Clair"),
                        (ph::MOON, "Sombre"),
                    ],
                    idx,
                ) {
                    self.theme_pref = [
                        ThemePreference::System,
                        ThemePreference::Light,
                        ThemePreference::Dark,
                    ][i];
                    ui.ctx().set_theme(self.theme_pref);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, ph::INFO, "À propos de Strata").clicked() {
                        self.show_about = true;
                    }
                });
            });
        });
    }

    // -- shell: top bar ----------------------------------------------------------

    fn location_picker(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let (label, sub) = match (&self.phase, &self.tree) {
            (Phase::Scanning { target, .. }, _) => {
                (folder_name(target), "Analyse en cours…".to_owned())
            }
            (_, Some(t)) => (
                folder_name(&t.root_path),
                format!(
                    "{} · {} fichiers",
                    util::size(t.root().size),
                    util::count(t.root().files)
                ),
            ),
            _ => ("Choisir un dossier".to_owned(), String::new()),
        };
        let galley =
            ui.painter()
                .layout_no_wrap(label.clone(), font(13.0, Weight::Semibold), p.text);
        let sub_w = ui
            .painter()
            .layout_no_wrap(sub.clone(), font(11.0, Weight::Regular), p.muted)
            .size()
            .x;
        let width = (galley.size().x.max(sub_w) + 70.0).clamp(170.0, 340.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
        let hover = ui.ctx().animate_bool_responsive(resp.id, resp.hovered());
        ui.painter().rect(
            rect,
            CornerRadius::same(9),
            p.surface.lerp_to_gamma(p.surface_hover, hover),
            Stroke::new(1.0, p.border),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.left_center() + vec2(17.0, 0.0),
            Align2::CENTER_CENTER,
            ph::FOLDER_OPEN,
            font(17.0, Weight::Regular),
            p.accent,
        );
        let clip = ui.painter_at(rect.shrink2(vec2(28.0, 0.0)));
        let has_sub = !sub.is_empty();
        clip.text(
            rect.left_center() + vec2(34.0, if has_sub { -7.5 } else { 0.0 }),
            Align2::LEFT_CENTER,
            &label,
            font(13.0, Weight::Semibold),
            p.text,
        );
        if has_sub {
            clip.text(
                rect.left_center() + vec2(34.0, 8.0),
                Align2::LEFT_CENTER,
                &sub,
                font(11.0, Weight::Regular),
                p.muted,
            );
        }
        ui.painter().text(
            rect.right_center() - vec2(14.0, 0.0),
            Align2::CENTER_CENTER,
            ph::CARET_UP_DOWN,
            font(13.0, Weight::Regular),
            p.muted,
        );

        let mut chosen = None;
        let mut browse = false;
        egui::Popup::menu(&resp).width(300.0).show(|ui| {
            ui.set_min_width(300.0);
            ui.add_space(2.0);
            ui.label(text("  EMPLACEMENTS", 10.5, Weight::Semibold).color(p.faint));
            for place in &self.places {
                let txt = format!("{}   {}", icons::place(place.kind), place.label);
                if ui
                    .add(
                        egui::Button::new(text(txt, 13.0, Weight::Regular))
                            .frame(false)
                            .min_size(vec2(290.0, 28.0)),
                    )
                    .on_hover_text(place.path.display().to_string())
                    .clicked()
                {
                    chosen = Some(place.path.clone());
                }
            }
            ui.separator();
            if ui
                .add(
                    egui::Button::new(text(
                        format!("{}   Choisir un dossier…", ph::FOLDER_PLUS),
                        13.0,
                        Weight::Medium,
                    ))
                    .frame(false)
                    .shortcut_text("⌘O")
                    .min_size(vec2(290.0, 28.0)),
                )
                .clicked()
            {
                browse = true;
            }
        });
        if let Some(path) = chosen {
            self.start_scan(path);
        }
        if browse {
            self.pick_folder();
        }
    }

    fn topbar(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        // The empty part of the bar moves the window (transparent title bar on macOS).
        let drag = ui.interact(
            ui.max_rect(),
            egui::Id::unique("titlebar-drag"),
            Sense::click_and_drag(),
        );
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }
        ui.horizontal_centered(|ui| {
            let tip = if self.sidebar_collapsed {
                "Afficher la barre latérale  ⌘B"
            } else {
                "Masquer la barre latérale  ⌘B"
            };
            if icon_button(ui, ph::SIDEBAR_SIMPLE, tip).clicked() {
                self.sidebar_collapsed = !self.sidebar_collapsed;
            }
            ui.add_space(4.0);
            self.location_picker(ui);

            // Breadcrumb within the scanned tree.
            if let (Some(tree), Phase::Ready, true) =
                (self.tree.clone(), &self.phase, self.view.needs_tree())
            {
                let chain = tree.ancestry(self.focus);
                if chain.len() > 1 {
                    ui.add_space(6.0);
                    let shown = if chain.len() > 4 {
                        ui.label(text("›   …", 13.0, Weight::Regular).color(p.faint));
                        &chain[chain.len() - 3..]
                    } else {
                        &chain[1..]
                    };
                    for (i, &id) in shown.iter().enumerate() {
                        ui.label(text("›", 13.0, Weight::Regular).color(p.faint));
                        let last = i + 1 == shown.len();
                        let t = text(
                            tree.node(id).name.to_string(),
                            13.0,
                            if last {
                                Weight::Semibold
                            } else {
                                Weight::Regular
                            },
                        )
                        .color(if last { p.text } else { p.muted });
                        if ui.add(egui::Button::new(t).frame(false)).clicked() {
                            self.set_focus(id);
                        }
                    }
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(t) = self.tree.clone()
                    && matches!(self.phase, Phase::Ready)
                {
                    if icon_button(ui, ph::ARROWS_CLOCKWISE, "Réanalyser  ⌘R").clicked() {
                        self.start_scan(t.root_path.clone());
                    }
                    let info = format!(
                        "analysé en {:.1} s{}",
                        self.scan_elapsed.as_secs_f32(),
                        if t.errors > 0 {
                            format!(" · {} inaccessibles", util::count(t.errors))
                        } else {
                            String::new()
                        }
                    );
                    caption(ui, info).on_hover_text(
                        "Les éléments inaccessibles sont protégés par le système ou par leurs permissions.",
                    );
                }
            });
        });
    }

    // -- screens -------------------------------------------------------------

    fn home(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.16).max(20.0));
            let (r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
            app_mark(ui.painter(), r, &self.logo);
            ui.add_space(14.0);
            ui.label(text("Où passe ton espace disque ?", 28.0, Weight::Bold).color(p.text));
            ui.label(
                text(
                    "Choisis un dossier, un disque ou un partage réseau : Strata en dresse la carte et propose quoi optimiser.",
                    14.0,
                    Weight::Regular,
                )
                .color(p.muted),
            );
            ui.add_space(20.0);
            if let Some(err) = &self.error {
                ui.label(
                    text(format!("{}  {err}", ph::WARNING), 13.0, Weight::Medium).color(p.danger),
                );
                ui.add_space(10.0);
            }
            if primary_button(ui, &format!("{}  Choisir un dossier…", ph::FOLDER_OPEN)).clicked()
            {
                self.pick_folder();
            }
            ui.add_space(6.0);
            if let Some(h) = places::home()
                && secondary_button(ui, ph::HOUSE, "Analyser mon dossier personnel").clicked()
            {
                self.start_scan(h);
            }
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 420.0).max(0.0) / 2.0);
                ui.checkbox(&mut self.opts.skip_hidden, "Ignorer les fichiers cachés");
                if cfg!(unix) {
                    ui.checkbox(&mut self.opts.same_filesystem, "Rester sur le même volume");
                }
            });
        });
    }

    fn scanning(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let Phase::Scanning {
            target,
            progress,
            started,
        } = &self.phase
        else {
            return;
        };
        let (target, progress, started) = (target.clone(), progress.clone(), *started);
        let ld = |a: &std::sync::atomic::AtomicU64| a.load(Ordering::Relaxed);
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.18);
            ui.allocate_ui(vec2(ui.available_width().min(560.0), 0.0), |ui| {
                card(ui).inner_margin(Margin::same(28)).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        widgets::icon_badge(ui, ph::MAGNIFYING_GLASS, p.accent, 40.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(text(
                                format!("Analyse de {}", folder_name(&target)),
                                17.0,
                                Weight::Semibold,
                            ));
                            caption(ui, target.display().to_string());
                        });
                    });
                    ui.add_space(18.0);
                    widgets::indeterminate_bar(ui, ui.available_width());
                    ui.add_space(18.0);
                    ui.columns(4, |cols| {
                        let items = [
                            ("Fichiers", util::count(ld(&progress.files))),
                            ("Dossiers", util::count(ld(&progress.dirs))),
                            ("Volume", util::size(ld(&progress.bytes))),
                            ("Durée", format!("{:.1} s", started.elapsed().as_secs_f32())),
                        ];
                        for (col, (k, v)) in cols.iter_mut().zip(items) {
                            col.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(text(v, 18.0, Weight::Semibold).color(p.text));
                                caption(ui, k);
                            });
                        }
                    });
                    ui.add_space(14.0);
                    let current = progress
                        .current
                        .lock()
                        .map(|c| c.clone())
                        .unwrap_or_default();
                    ui.add(
                        egui::Label::new(text(current, 11.5, Weight::Regular).color(p.faint))
                            .truncate(),
                    );
                    ui.add_space(12.0);
                    if secondary_button(ui, ph::X, "Annuler").clicked() {
                        progress.cancel();
                    }
                });
            });
        });
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }

    // -- dialogs -------------------------------------------------------------

    fn dialog_header(ui: &mut Ui, glyph: &str, color: Color32, title: &str, sub: &str) {
        ui.horizontal(|ui| {
            widgets::icon_badge(ui, glyph, color, 38.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(text(title, 17.0, Weight::Semibold));
                caption(ui, sub);
            });
        });
    }

    fn trash_modal(&mut self, ctx: &egui::Context) {
        let Some(pending) = &self.pending_trash else {
            return;
        };
        let Some(tree) = &self.tree else { return };
        let p = palette(ctx);
        let (mut confirm, mut cancel) = (false, false);
        let resp = egui::Modal::new(egui::Id::unique("trash-modal")).show(ctx, |ui| {
            ui.set_width(500.0);
            Self::dialog_header(
                ui,
                ph::TRASH,
                p.danger,
                "Mettre à la corbeille ?",
                &format!(
                    "{} — {} élément(s), {}",
                    pending.label,
                    pending.nodes.len(),
                    util::size(pending.bytes)
                ),
            );
            ui.add_space(8.0);
            caption(
                ui,
                "Les éléments vont dans la corbeille du système : tu peux les restaurer tant qu'elle n'est pas vidée.",
            );
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(p.surface_hover)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        for &id in pending.nodes.iter().take(200) {
                            ui.horizontal(|ui| {
                                ui.label(
                                    text(
                                        format!("{:>9}", util::size(tree.node(id).size)),
                                        12.0,
                                        Weight::Medium,
                                    )
                                    .color(p.muted),
                                );
                                ui.add(
                                    egui::Label::new(text(
                                        tree.display_path(id),
                                        12.5,
                                        Weight::Regular,
                                    ))
                                    .truncate(),
                                );
                            });
                        }
                        if pending.nodes.len() > 200 {
                            caption(ui, format!("… et {} autres", pending.nodes.len() - 200));
                        }
                    });
                });
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::danger_button(ui, "Mettre à la corbeille", true).clicked() {
                    confirm = true;
                }
                if secondary_button(ui, "", "Annuler").clicked() {
                    cancel = true;
                }
            });
        });
        if confirm {
            if let Some(p) = self.pending_trash.take() {
                self.do_trash(p);
            }
        } else if cancel || resp.should_close() {
            self.pending_trash = None;
        }
    }

    fn clean_modal(&mut self, ctx: &egui::Context) {
        let Some(target) = &self.pending_clean else {
            return;
        };
        let p = palette(ctx);
        let (mut confirm, mut cancel) = (false, false);
        let resp = egui::Modal::new(egui::Id::unique("clean-modal")).show(ctx, |ui| {
            ui.set_width(480.0);
            Self::dialog_header(
                ui,
                icons::cleanup(target.id),
                p.danger,
                &format!("Vider « {} » ?", target.label),
                &format!(
                    "{} fichiers, {}",
                    util::count(target.files),
                    util::size(target.size)
                ),
            );
            ui.add_space(10.0);
            ui.label(
                text(
                    "Suppression définitive : ces fichiers ne passent pas par la corbeille.",
                    13.0,
                    Weight::Medium,
                )
                .color(p.danger),
            );
            caption(ui, target.note);
            for path in &target.paths {
                ui.label(text(path.display().to_string(), 11.5, Weight::Regular).color(p.faint));
            }
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::danger_button(ui, "Supprimer définitivement", true).clicked() {
                    confirm = true;
                }
                if secondary_button(ui, "", "Annuler").clicked() {
                    cancel = true;
                }
            });
        });
        if confirm {
            if let Some(t) = self.pending_clean.take() {
                self.run_clean(t);
            }
        } else if cancel || resp.should_close() {
            self.pending_clean = None;
        }
    }

    fn uninstall_modal(&mut self, ctx: &egui::Context) {
        let Some((app, leftovers, running)) = &self.pending_uninstall else {
            return;
        };
        let p = palette(ctx);
        let (mut confirm, mut cancel) = (false, false);
        let resp = egui::Modal::new(egui::Id::unique("uninstall-modal")).show(ctx, |ui| {
            ui.set_width(520.0);
            Self::dialog_header(
                ui,
                ph::APP_WINDOW,
                p.danger,
                &format!("Désinstaller {} ?", app.name),
                &format!(
                    "{} · {}",
                    app.source.label(),
                    if app.version.is_empty() {
                        "version inconnue"
                    } else {
                        &app.version
                    }
                ),
            );
            ui.add_space(10.0);
            if *running {
                ui.label(
                    text(
                        format!(
                            "{}  {} est ouverte : quitte-la avant de continuer.",
                            ph::WARNING,
                            app.name
                        ),
                        13.0,
                        Weight::Medium,
                    )
                    .color(p.warn),
                );
                ui.add_space(4.0);
            }
            match &app.removal {
                apps::Removal::Trash(paths) => {
                    ui.label(text(
                        "L'application va dans la corbeille :",
                        13.0,
                        Weight::Medium,
                    ));
                    for path in paths {
                        caption(ui, path.display().to_string());
                    }
                }
                apps::Removal::Command { display, .. } => {
                    ui.label(text(
                        "Le désinstalleur officiel va être lancé :",
                        13.0,
                        Weight::Medium,
                    ));
                    ui.label(text(display.as_str(), 12.0, Weight::Regular).color(p.muted));
                    caption(
                        ui,
                        "Il peut demander une confirmation ou le mot de passe administrateur.",
                    );
                }
            }
            ui.add_space(6.0);
            if leftovers.is_empty() {
                caption(ui, "Aucune donnée associée sélectionnée.");
            } else {
                ui.label(text(
                    format!(
                        "Puis {} dossier(s) de données vont dans la corbeille :",
                        leftovers.len()
                    ),
                    13.0,
                    Weight::Medium,
                ));
                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .show(ui, |ui| {
                        for l in leftovers {
                            caption(ui, l.display().to_string());
                        }
                    });
            }
            ui.add_space(4.0);
            caption(
                ui,
                "Tout reste récupérable dans la corbeille tant qu'elle n'est pas vidée.",
            );
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::danger_button(ui, "Désinstaller", true).clicked() {
                    confirm = true;
                }
                if secondary_button(ui, "", "Annuler").clicked() {
                    cancel = true;
                }
            });
        });
        if confirm {
            if let Some((app, leftovers, _)) = self.pending_uninstall.take() {
                self.run_uninstall(app, leftovers);
            }
        } else if cancel || resp.should_close() {
            self.pending_uninstall = None;
        }
    }

    fn about_modal(&mut self, ctx: &egui::Context) {
        if !self.show_about {
            return;
        }
        let p = palette(ctx);
        let resp = egui::Modal::new(egui::Id::unique("about-modal")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.vertical_centered(|ui| {
                ui.add_space(6.0);
                let (r, _) = ui.allocate_exact_size(vec2(80.0, 80.0), Sense::hover());
                app_mark(ui.painter(), r, &self.logo);
                ui.add_space(6.0);
                ui.label(text("Strata", 22.0, Weight::Bold));
                caption(ui, format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.add_space(6.0);
                ui.label(
                    text(
                        "Analyse de l'espace disque, suggestions d'optimisation et nettoyage, sans jamais toucher au système.",
                        13.0,
                        Weight::Regular,
                    )
                    .color(p.muted),
                );
                ui.add_space(6.0);
                ui.hyperlink_to(
                    format!("{}  github.com/florent-haffner/Strata", ph::GITHUB_LOGO),
                    "https://github.com/florent-haffner/Strata",
                );
            });
            ui.add_space(14.0);
            ui.label(text("Raccourcis clavier", 13.5, Weight::Semibold));
            ui.add_space(2.0);
            egui::Grid::new("shortcuts")
                .num_columns(2)
                .spacing([24.0, 6.0])
                .show(ui, |ui| {
                    for (k, v) in [
                        ("⌘1 … ⌘6", "Changer de vue"),
                        ("⌘O", "Choisir un dossier"),
                        ("⌘R", "Réanalyser"),
                        ("⌘F", "Filtrer les fichiers"),
                        ("⌘B", "Barre latérale"),
                        ("⌫   ⌘↑", "Dossier parent"),
                        ("Échap", "Désélectionner, fermer"),
                    ] {
                        ui.label(text(k, 12.5, Weight::Semibold).color(p.accent));
                        ui.label(text(v, 12.5, Weight::Regular).color(p.muted));
                        ui.end_row();
                    }
                });
            ui.add_space(12.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary_button(ui, "", "Fermer").clicked() {
                    self.show_about = false;
                }
            });
        });
        if resp.should_close() {
            self.show_about = false;
        }
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some((msg, ok, at)) = &self.toast else {
            return;
        };
        let age = at.elapsed().as_secs_f32();
        if age > 6.0 {
            self.toast = None;
            return;
        }
        let p = palette(ctx);
        let fade = (age / 0.2).min(1.0) * ((6.0 - age) / 0.4).min(1.0);
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -24.0 + 8.0 * (1.0 - fade)))
            .show(ctx, |ui| {
                ui.set_opacity(fade);
                egui::Frame::new()
                    .fill(Color32::from_rgb(32, 32, 42))
                    .stroke(Stroke::new(1.0, Color32::from_white_alpha(18)))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(16, 11))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (g, c) = if *ok {
                                (ph::CHECK_CIRCLE, p.good)
                            } else {
                                (ph::WARNING, p.warn)
                            };
                            ui.label(text(g, 16.0, Weight::Regular).color(c));
                            ui.label(
                                text(msg.as_str(), 13.0, Weight::Medium).color(Color32::WHITE),
                            );
                        });
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    // -- keyboard ------------------------------------------------------------

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let cmd = |k| KeyboardShortcut::new(Modifiers::COMMAND, k);
        let keys = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
        ];
        for (i, key) in keys.into_iter().enumerate() {
            if ctx.input_mut(|inp| inp.consume_shortcut(&cmd(key))) {
                self.set_view(View::ALL[i]);
            }
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::O))) {
            self.pick_folder();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::R)))
            && let Some(t) = &self.tree
        {
            let root = t.root_path.clone();
            self.start_scan(root);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::B))) {
            self.sidebar_collapsed = !self.sidebar_collapsed;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&cmd(Key::F))) && self.tree.is_some() {
            self.set_view(View::Files);
            self.focus_filter = true;
        }
        // Navigation inside the tree, unless a text field has the keyboard.
        let typing = ctx.memory(|m| m.focused().is_some());
        if !typing && matches!(self.phase, Phase::Ready) {
            let up = ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Backspace)
                    || i.consume_shortcut(&cmd(Key::ArrowUp))
            });
            if up && let Some(parent) = self.tree.as_ref().and_then(|t| t.node(self.focus).parent) {
                self.set_focus(parent);
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.selected = None;
            }
        }
    }

    fn auto_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        let settled = match self.view {
            View::Cleanup => self.cleanup.is_some() && !self.cleanup_busy,
            View::Apps => {
                self.apps.is_some() && (self.app_selected.is_none() || self.app_leftovers.is_some())
            }
            _ => matches!(self.phase, Phase::Ready) && !self.analyzing,
        };
        if !settled {
            self.ready_since = None;
            ctx.request_repaint_after(Duration::from_millis(200));
            return;
        }
        let since = *self.ready_since.get_or_insert_with(Instant::now);
        if since.elapsed() < Duration::from_millis(1500) {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        self.screenshot = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
            egui::ScreenshotCallback::new(move |img| {
                if let Err(e) = save_png(&path, &img) {
                    eprintln!("capture impossible : {e}");
                }
                std::process::exit(0);
            }),
        ));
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

/// The Strata mark, from the same drawing as the application icon.
pub fn app_mark(painter: &egui::Painter, r: Rect, logo: &egui::TextureHandle) {
    // The icon keeps a 9 % margin; enlarge so the squircle fills `r`.
    let r = r.expand(r.width() * 0.11);
    painter.image(
        logo.id(),
        r,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn folder_name(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

fn save_png(
    path: &std::path::Path,
    img: &egui::ColorImage,
) -> Result<(), Box<dyn std::error::Error>> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut enc = png::Encoder::new(file, img.size[0] as u32, img.size[1] as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(img.as_raw())?;
    Ok(())
}
