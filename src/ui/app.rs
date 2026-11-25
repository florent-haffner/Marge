//! Application state, background jobs and the window shell
//! (sidebar, top bar, home and progress screens).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};
use egui::{
    Align, Color32, CornerRadius, Layout, Margin, RichText, Stroke, ThemePreference, Ui, vec2,
};

use super::theme::{self, palette};
use super::widgets::card;
use crate::cleanup::{self, Target};
use crate::model::{Category, NodeId, ROOT, Tree};
use crate::places::{self, Place};
use crate::safety;
use crate::scan::{self, Progress, ScanOptions, ScanOutcome};
use crate::stats::Stats;
use crate::suggest::{self, Suggestion};
use crate::util;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Overview,
    Explorer,
    Files,
    Suggestions,
    Cleanup,
}

impl View {
    pub fn parse(s: &str) -> Option<View> {
        match s {
            "overview" => Some(View::Overview),
            "explorer" => Some(View::Explorer),
            "files" => Some(View::Files),
            "suggestions" => Some(View::Suggestions),
            "cleanup" => Some(View::Cleanup),
            _ => None,
        }
    }
}

enum Msg {
    Scan(ScanOutcome),
    Analysis(u64, Vec<Suggestion>),
    Cleanup(Vec<Target>),
    Cleaned(String, usize, u64),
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
    pub target_input: String,
    pub opts: ScanOptions,
    pub places: Vec<Place>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub error: Option<String>,

    pub tree: Option<Arc<Tree>>,
    pub scan_elapsed: Duration,
    pub focus: NodeId,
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

    pub pending_trash: Option<PendingTrash>,
    pub cleanup: Option<Vec<Target>>,
    pub cleanup_busy: bool,
    pub pending_clean: Option<Target>,
    pub toast: Option<(String, bool, Instant)>,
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
        theme::install(&cc.egui_ctx);
        cc.egui_ctx.set_theme(theme_pref);
        let (tx, rx) = unbounded();
        let places = places::discover();
        let target_input = target
            .clone()
            .or_else(places::home)
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let mut app = StrataApp {
            view: view.unwrap_or(View::Overview),
            phase: Phase::Home,
            theme_pref,
            target_input,
            opts: ScanOptions::default(),
            places,
            tx,
            rx,
            error: None,
            tree: None,
            scan_elapsed: Duration::ZERO,
            focus: ROOT,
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
            pending_trash: None,
            cleanup: None,
            cleanup_busy: false,
            pending_clean: None,
            toast: None,
            ctx: cc.egui_ctx.clone(),
            screenshot: None,
            ready_since: None,
        };
        if let Some(t) = target {
            app.start_scan(t);
        }
        if app.view == View::Cleanup {
            app.refresh_cleanup();
        }
        app
    }

    // -- background jobs -----------------------------------------------------

    pub fn start_scan(&mut self, target: PathBuf) {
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
        self.target_input = target.display().to_string();
        self.phase = Phase::Scanning {
            target,
            progress,
            started: Instant::now(),
        };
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

    fn run_clean(&mut self, target: Target) {
        self.cleanup_busy = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let failed = cleanup::empty(&target);
            let left: u64 = target
                .paths
                .iter()
                .filter_map(|p| cleanup::dir_size(p))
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
                    match out.result {
                        Ok(tree) if !out.cancelled => {
                            self.tree = Some(Arc::new(tree));
                            self.focus = ROOT;
                            self.selected = None;
                            self.expanded = HashSet::from([ROOT]);
                            self.invalidate();
                            self.suggestions.clear();
                            self.checked.clear();
                            self.open_suggestion.clear();
                            self.phase = Phase::Ready;
                            self.start_analysis();
                        }
                        Ok(_) => {
                            self.phase = if self.tree.is_some() {
                                Phase::Ready
                            } else {
                                Phase::Home
                            };
                        }
                        Err(e) => {
                            self.error = Some(format!("Analyse impossible : {e}"));
                            self.phase = if self.tree.is_some() {
                                Phase::Ready
                            } else {
                                Phase::Home
                            };
                        }
                    }
                }
                Msg::Analysis(generation, s) if generation == self.analysis_gen => {
                    self.suggestions = s;
                    self.analyzing = false;
                    // Drop items trashed while the analysis was running.
                    self.prune_suggestions();
                }
                Msg::Analysis(..) => {}
                Msg::Cleanup(t) => {
                    self.cleanup = Some(t);
                    self.cleanup_busy = false;
                }
                Msg::Cleaned(label, failed, freed) => {
                    if failed == 0 {
                        self.toast(
                            format!("{label} vidé · {} libérés", util::size(freed)),
                            true,
                        );
                    } else {
                        self.toast(format!("{label} : {} libérés, {failed} élément(s) en cours d'utilisation ou protégés", util::size(freed)), false);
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
        self.focus = id;
        for a in tree.ancestry(id) {
            self.expanded.insert(a);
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
            let msg = format!(
                "{} élément(s) protégé(s) exclu(s) ({why}) : Strata ne touche jamais aux fichiers système ni aux données d'applications.",
                refused.len()
            );
            self.toast(msg, false);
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
                    "{} élément(s) à la corbeille, {failed} échec(s) : {last_err}. \
                     Les volumes réseau n'ont souvent pas de corbeille.",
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
        // Indices of `checked` / `open_suggestion` stay valid because empty
        // suggestions are kept until the next analysis.
    }

    // -- shell -------------------------------------------------------------

    fn sidebar(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), egui::Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(r, CornerRadius::same(9), p.accent);
            for (k, h) in [(0, 0.45), (1, 0.7), (2, 1.0)] {
                let w = r.width() * 0.6;
                let y = r.top() + 7.0 + k as f32 * 6.0;
                let bar = egui::Rect::from_min_size(
                    egui::pos2(r.center().x - w / 2.0, y),
                    vec2(w * h, 3.5),
                );
                painter.rect_filled(bar, CornerRadius::same(2), Color32::WHITE);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("Strata").size(19.0).strong().color(p.text));
                ui.label(
                    RichText::new("analyse de stockage")
                        .size(11.0)
                        .color(p.muted),
                );
            });
        });
        ui.add_space(22.0);

        let ready = self.tree.is_some();
        let n_sugg = self
            .suggestions
            .iter()
            .filter(|s| !s.items.is_empty())
            .count();
        let items = [
            (View::Overview, "📊", "Vue d'ensemble", String::new()),
            (View::Explorer, "🗺", "Explorateur", String::new()),
            (View::Files, "📄", "Fichiers", String::new()),
            (
                View::Suggestions,
                "✨",
                "Suggestions",
                if self.analyzing {
                    "…".into()
                } else if n_sugg > 0 {
                    n_sugg.to_string()
                } else {
                    String::new()
                },
            ),
            (View::Cleanup, "🧹", "Nettoyage", String::new()),
        ];
        for (view, icon, label, badge) in items {
            let ready = ready || view == View::Cleanup;
            let active = self.view == view
                && (matches!(self.phase, Phase::Ready)
                    || view == View::Cleanup && !matches!(self.phase, Phase::Scanning { .. }));
            let (rect, resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 36.0), egui::Sense::click());
            let resp = resp.on_disabled_hover_text("Lance d'abord une analyse");
            if active {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(10), p.accent_soft);
            } else if resp.hovered() && ready {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(10), p.surface_hover);
            }
            let color = if !ready {
                p.muted.gamma_multiply(0.6)
            } else if active {
                p.accent
            } else {
                p.text
            };
            ui.painter().text(
                rect.left_center() + vec2(14.0, 0.0),
                egui::Align2::LEFT_CENTER,
                icon,
                egui::FontId::proportional(15.0),
                color,
            );
            ui.painter().text(
                rect.left_center() + vec2(40.0, 0.0),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(14.0),
                color,
            );
            if !badge.is_empty() {
                let c = rect.right_center() - vec2(22.0, 0.0);
                ui.painter().rect_filled(
                    egui::Rect::from_center_size(c, vec2(26.0, 18.0)),
                    CornerRadius::same(9),
                    p.accent,
                );
                ui.painter().text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    badge,
                    egui::FontId::proportional(11.0),
                    Color32::WHITE,
                );
            }
            if resp.clicked() && ready {
                self.view = view;
                if view == View::Cleanup && self.cleanup.is_none() {
                    self.refresh_cleanup();
                }
                if matches!(self.phase, Phase::Home) && self.tree.is_some() {
                    self.phase = Phase::Ready;
                }
            }
        }

        ui.add_space(18.0);
        ui.label(
            RichText::new("EMPLACEMENTS")
                .size(10.5)
                .color(p.muted)
                .strong(),
        );
        ui.add_space(2.0);
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .id_salt("places")
            .max_height(ui.available_height() - 120.0)
            .show(ui, |ui| {
                for place in &self.places {
                    let current = self
                        .tree
                        .as_ref()
                        .is_some_and(|t| t.root_path == place.path);
                    let (rect, resp) = ui.allocate_exact_size(
                        vec2(ui.available_width(), 28.0),
                        egui::Sense::click(),
                    );
                    if resp.hovered() {
                        ui.painter()
                            .rect_filled(rect, CornerRadius::same(8), p.surface_hover);
                    }
                    let color = if current { p.accent } else { p.text };
                    let painter = ui.painter_at(rect);
                    painter.text(
                        rect.left_center() + vec2(14.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        place.icon,
                        egui::FontId::proportional(13.0),
                        color,
                    );
                    painter.text(
                        rect.left_center() + vec2(40.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        &place.label,
                        egui::FontId::proportional(13.5),
                        color,
                    );
                    let resp = resp.on_hover_text(format!(
                        "{}{}",
                        place.path.display(),
                        if place.network {
                            "\nVolume réseau : l'analyse peut être plus lente"
                        } else {
                            ""
                        }
                    ));
                    if resp.clicked() {
                        clicked = Some(place.path.clone());
                    }
                }
            });
        if let Some(p) = clicked {
            self.start_scan(p);
        }

        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (pref, icon, tip) in [
                    (ThemePreference::System, "💻", "Suivre le système"),
                    (ThemePreference::Light, "☀", "Clair"),
                    (ThemePreference::Dark, "🌙", "Sombre"),
                ] {
                    let sel = self.theme_pref == pref;
                    if ui.selectable_label(sel, icon).on_hover_text(tip).clicked() {
                        self.theme_pref = pref;
                        ui.ctx().set_theme(pref);
                    }
                }
            });
            ui.label(RichText::new("Thème").size(10.5).color(p.muted).strong());
        });
    }

    fn topbar(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        let Some(tree) = self.tree.clone() else {
            return;
        };
        ui.horizontal(|ui| {
            ui.set_min_height(44.0);
            let chain = tree.ancestry(self.focus);
            for (i, &id) in chain.iter().enumerate() {
                if i > 0 {
                    ui.label(RichText::new("›").color(p.muted));
                }
                let name = if id == ROOT {
                    tree.root_path.display().to_string()
                } else {
                    tree.node(id).name.to_string()
                };
                let last = i + 1 == chain.len();
                let text = RichText::new(name).color(if last { p.text } else { p.muted });
                if ui
                    .add(egui::Button::new(if last { text.strong() } else { text }).frame(false))
                    .clicked()
                {
                    self.focus = id;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("⟳  Réanalyser").clicked() {
                    self.start_scan(tree.root_path.clone());
                }
                if ui.button("📂  Autre dossier…").clicked() {
                    self.phase = Phase::Home;
                }
                ui.label(
                    RichText::new(format!(
                        "{} · {} fichiers · analysé en {:.1} s{}",
                        util::size(tree.root().size),
                        util::count(tree.root().files),
                        self.scan_elapsed.as_secs_f32(),
                        if tree.errors > 0 {
                            format!(" · {} inaccessibles", util::count(tree.errors))
                        } else {
                            String::new()
                        }
                    ))
                    .size(12.0)
                    .color(p.muted),
                );
            });
        });
    }

    fn home(&mut self, ui: &mut Ui) {
        let p = palette(ui.ctx());
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.12).max(20.0));
            ui.label(RichText::new("Où passe ton espace disque ?").size(30.0).strong().color(p.text));
            ui.add_space(6.0);
            ui.label(RichText::new("Choisis un dossier, un disque ou un partage réseau : Strata en dresse la carte et propose quoi optimiser.").size(14.0).color(p.muted));
            ui.add_space(24.0);
            ui.allocate_ui(vec2(ui.available_width().min(720.0), 0.0), |ui| {
                card(ui).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let edit = ui.add_sized(
                            [ui.available_width() - 250.0, 34.0],
                            egui::TextEdit::singleline(&mut self.target_input)
                                .hint_text("/chemin/vers/un/dossier")
                                .margin(Margin::symmetric(10, 8)),
                        );
                        if ui.add_sized([110.0, 34.0], egui::Button::new("Parcourir…")).clicked()
                            && let Some(dir) = rfd::FileDialog::new().set_directory(&self.target_input).pick_folder() {
                                self.target_input = dir.display().to_string();
                            }
                        let go = ui.add_sized(
                            [120.0, 34.0],
                            egui::Button::new(RichText::new("Analyser").strong().color(Color32::WHITE)).fill(p.accent),
                        );
                        if go.clicked() || (edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                            let t = PathBuf::from(self.target_input.trim());
                            self.start_scan(t);
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.opts.skip_hidden, "Ignorer les fichiers cachés");
                        if cfg!(unix) {
                            ui.checkbox(&mut self.opts.same_filesystem, "Rester sur le même volume");
                        }
                    });
                });
                if let Some(err) = &self.error {
                    ui.add_space(8.0);
                    ui.label(RichText::new(err).color(p.danger));
                }
                ui.add_space(20.0);
                let mut clicked = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                    for place in &self.places {
                        let resp = card(ui)
                            .inner_margin(Margin::symmetric(14, 10))
                            .show(ui, |ui| {
                                ui.set_width(156.0);
                                ui.label(RichText::new(place.icon).size(20.0));
                                ui.label(RichText::new(&place.label).strong().color(p.text));
                                ui.add(egui::Label::new(RichText::new(place.path.display().to_string()).size(11.0).color(p.muted)).truncate());
                            })
                            .response
                            .interact(egui::Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_stroke(resp.rect, CornerRadius::same(14), Stroke::new(1.5, p.accent), egui::StrokeKind::Inside);
                        }
                        if resp.clicked() {
                            clicked = Some(place.path.clone());
                        }
                    }
                });
                if let Some(path) = clicked {
                    self.start_scan(path);
                }
            });
            ui.add_space(16.0);
            let ff = if self.ffprobe {
                RichText::new("✔ ffprobe détecté : analyse fine des vidéos activée").color(p.good)
            } else {
                RichText::new("ffprobe introuvable : les suggestions vidéo se basent sur l'extension (installe ffmpeg pour mieux faire)").color(p.muted)
            };
            ui.label(ff.size(12.0));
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
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.22);
            ui.add(egui::Spinner::new().size(42.0).color(p.accent));
            ui.add_space(16.0);
            ui.label(
                RichText::new(format!("Analyse de {}", target.display()))
                    .size(20.0)
                    .strong()
                    .color(p.text),
            );
            ui.add_space(14.0);
            let ld = |a: &std::sync::atomic::AtomicU64| a.load(Ordering::Relaxed);
            ui.allocate_ui(vec2(ui.available_width().min(640.0), 0.0), |ui| {
                ui.columns(4, |cols| {
                    let items = [
                        ("Fichiers", util::count(ld(&progress.files))),
                        ("Dossiers", util::count(ld(&progress.dirs))),
                        ("Volume", util::size(ld(&progress.bytes))),
                        ("Durée", format!("{:.1} s", started.elapsed().as_secs_f32())),
                    ];
                    for (col, (k, v)) in cols.iter_mut().zip(items) {
                        col.vertical_centered(|ui| {
                            ui.label(RichText::new(v).size(20.0).strong().color(p.accent));
                            ui.label(RichText::new(k).size(12.0).color(p.muted));
                        });
                    }
                });
            });
            ui.add_space(12.0);
            let current = progress
                .current
                .lock()
                .map(|c| c.clone())
                .unwrap_or_default();
            ui.add(
                egui::Label::new(RichText::new(current).size(11.5).color(p.muted).monospace())
                    .truncate(),
            );
            ui.add_space(18.0);
            if ui.button("Annuler").clicked() {
                progress.cancel();
            }
        });
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }

    fn trash_modal(&mut self, ctx: &egui::Context) {
        let Some(pending) = &self.pending_trash else {
            return;
        };
        let Some(tree) = &self.tree else { return };
        let p = palette(ctx);
        let mut confirm = false;
        let mut cancel = false;
        let resp = egui::Modal::new(egui::Id::unique("trash-modal")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.label(RichText::new("Mettre à la corbeille ?").size(18.0).strong());
            ui.add_space(4.0);
            ui.label(format!(
                "{} — {} élément(s), {}.",
                pending.label,
                pending.nodes.len(),
                util::size(pending.bytes)
            ));
            ui.label(RichText::new("Les éléments vont dans la corbeille du système : tu peux les restaurer tant qu'elle n'est pas vidée.").color(p.muted).size(12.5));
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                for &id in pending.nodes.iter().take(200) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(util::size(tree.node(id).size)).monospace().color(p.muted));
                        ui.add(egui::Label::new(tree.display_path(id)).truncate());
                    });
                }
                if pending.nodes.len() > 200 {
                    ui.label(format!("… et {} autres", pending.nodes.len() - 200));
                }
            });
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new("Mettre à la corbeille").color(Color32::WHITE).strong()).fill(p.danger)).clicked() {
                    confirm = true;
                }
                if ui.button("Annuler").clicked() {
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

    fn auto_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        let settled = match self.view {
            View::Cleanup => self.cleanup.is_some() && !self.cleanup_busy,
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

    fn clean_modal(&mut self, ctx: &egui::Context) {
        let Some(target) = &self.pending_clean else {
            return;
        };
        let p = palette(ctx);
        let (mut confirm, mut cancel) = (false, false);
        let resp = egui::Modal::new(egui::Id::unique("clean-modal")).show(ctx, |ui| {
            ui.set_width(500.0);
            ui.label(RichText::new(format!("Vider « {} » ?", target.label)).size(18.0).strong());
            ui.add_space(4.0);
            ui.label(format!("{} fichiers, {}.", util::count(target.files), util::size(target.size)));
            ui.label(RichText::new("Suppression définitive : ces fichiers ne passent pas par la corbeille et ne peuvent pas être restaurés.").color(p.danger));
            ui.label(RichText::new(target.note).size(12.5).color(p.muted));
            for path in &target.paths {
                ui.label(RichText::new(path.display().to_string()).monospace().size(11.5).color(p.muted));
            }
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new("Supprimer définitivement").color(Color32::WHITE).strong()).fill(p.danger)).clicked() {
                    confirm = true;
                }
                if ui.button("Annuler").clicked() {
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

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some((msg, ok, at)) = &self.toast else {
            return;
        };
        if at.elapsed() > Duration::from_secs(6) {
            self.toast = None;
            return;
        }
        let p = palette(ctx);
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -24.0))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(if *ok { p.good } else { p.danger })
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(RichText::new(msg).color(Color32::WHITE));
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

impl eframe::App for StrataApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.poll();
        let ctx = ui.ctx().clone();
        let p = palette(&ctx);
        if self.analyzing {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        egui::Panel::left("sidebar")
            .exact_size(232.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.sidebar)
                    .inner_margin(Margin::symmetric(12, 0))
                    .stroke(Stroke::new(1.0, p.border)),
            )
            .show(ui, |ui| self.sidebar(ui));

        let ready = matches!(self.phase, Phase::Ready) && self.tree.is_some();
        if ready {
            egui::Panel::top("topbar")
                .frame(
                    egui::Frame::new()
                        .fill(p.bg)
                        .inner_margin(Margin::symmetric(20, 4)),
                )
                .show(ui, |ui| self.topbar(ui));
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(Margin::symmetric(20, 12)),
            )
            .show(ui, |ui| match self.phase {
                _ if self.view == View::Cleanup
                    && !matches!(self.phase, Phase::Scanning { .. }) =>
                {
                    self.cleanup_view(ui)
                }
                Phase::Home => self.home(ui),
                Phase::Scanning { .. } => self.scanning(ui),
                Phase::Ready => match self.view {
                    View::Overview => self.overview(ui),
                    View::Explorer => self.explorer(ui),
                    View::Files => self.files(ui),
                    View::Suggestions => self.suggestions_view(ui),
                    View::Cleanup => self.cleanup_view(ui),
                },
            });

        self.auto_screenshot(&ctx);
        self.trash_modal(&ctx);
        self.clean_modal(&ctx);
        self.toast_ui(&ctx);
    }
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
