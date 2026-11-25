//! Background jobs (scan, analysis, cleanup, applications) and the messages
//! they send back to the UI thread.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crossbeam_channel::{Receiver, Sender, unbounded};

use super::{Phase, StrataApp};
use crate::apps::{self, App, Leftover};
use crate::cleanup::{self, Target};
use crate::model::ROOT;
use crate::places;
use crate::scan::{self, Progress, ScanOutcome};
use crate::suggest::{self, Suggestion};
use crate::util;

/// Results sent by background jobs to the UI thread.
pub(super) enum Msg {
    Scan(ScanOutcome),
    Analysis(u64, Vec<Suggestion>),
    Cleanup(Vec<Target>),
    Cleaned {
        label: String,
        failed: usize,
        freed: u64,
    },
    Apps(Vec<App>),
    Leftovers(String, Vec<Leftover>),
    Uninstalled(String, apps::Report),
}

/// Sending half of the job channel. Every message wakes the UI up.
#[derive(Clone)]
pub(super) struct Mailbox {
    tx: Sender<Msg>,
    ctx: egui::Context,
}

impl Mailbox {
    pub(super) fn new(ctx: &egui::Context) -> (Self, Receiver<Msg>) {
        let (tx, rx) = unbounded();
        let ctx = ctx.clone();
        (Self { tx, ctx }, rx)
    }

    pub(super) fn send(&self, msg: Msg) {
        // The receiver lives as long as the app: a failed send means the
        // window is closing, and the result is no longer needed.
        let _ = self.tx.send(msg);
        self.ctx.request_repaint();
    }

    /// Run `job` on a named background thread.
    fn spawn(&self, name: &str, job: impl FnOnce(&Mailbox) + Send + 'static) {
        let mailbox = self.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("strata-{name}"))
            .spawn(move || job(&mailbox));
        if let Err(e) = spawned {
            eprintln!("tâche « {name} » impossible à lancer : {e}");
        }
    }
}

impl StrataApp {
    // -- starting jobs ---------------------------------------------------------

    pub fn start_scan(&mut self, target: PathBuf) {
        if let Phase::Scanning { progress, .. } = &self.phase {
            progress.cancel();
        }
        self.analysis_cancel.store(true, Ordering::Relaxed);
        let progress = Arc::new(Progress::default());
        let mailbox = self.mailbox.clone();
        scan::spawn(
            target.clone(),
            self.opts.clone(),
            progress.clone(),
            move |out| mailbox.send(Msg::Scan(out)),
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

    pub(super) fn start_analysis(&mut self) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        self.analysis_cancel.store(true, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        self.analysis_cancel = cancel.clone();
        self.analysis_gen += 1;
        let generation = self.analysis_gen;
        self.analyzing = true;
        let cfg = suggest::Config {
            now: util::now(),
            probe_videos: self.ffprobe,
            hash_duplicates: true,
        };
        self.mailbox.spawn("analysis", move |mb| {
            let s = suggest::analyze(&tree, &cfg, &cancel);
            if !cancel.load(Ordering::Relaxed) {
                mb.send(Msg::Analysis(generation, s));
            }
        });
    }

    pub fn refresh_cleanup(&mut self) {
        if std::mem::replace(&mut self.cleanup_busy, true) {
            return;
        }
        self.mailbox.spawn("cleanup", |mb| {
            mb.send(Msg::Cleanup(cleanup::discover()));
        });
    }

    pub(super) fn run_clean(&mut self, target: Target) {
        self.cleanup_busy = true;
        self.mailbox.spawn("clean", move |mb| {
            let failed = cleanup::empty(&target);
            let left: u64 = target
                .paths
                .iter()
                .filter_map(|p| crate::fs::dir_size(p))
                .map(|s| s.0)
                .sum();
            mb.send(Msg::Cleaned {
                label: target.label.clone(),
                failed,
                freed: target.size.saturating_sub(left),
            });
            mb.send(Msg::Cleanup(cleanup::discover()));
        });
    }

    pub fn refresh_apps(&mut self) {
        if std::mem::replace(&mut self.apps_busy, true) {
            return;
        }
        self.mailbox
            .spawn("apps", |mb| mb.send(Msg::Apps(apps::discover())));
    }

    pub fn select_app(&mut self, app: &App) {
        if self.app_selected.as_deref() == Some(app.id.as_str()) {
            return;
        }
        self.app_selected = Some(app.id.clone());
        self.app_leftovers = None;
        self.leftover_checked.clear();
        let app = app.clone();
        self.mailbox.spawn("leftovers", move |mb| {
            let l = apps::leftovers(&app);
            mb.send(Msg::Leftovers(app.id, l));
        });
    }

    pub fn ask_uninstall(&mut self, app: App, leftovers: Vec<PathBuf>) {
        let running = apps::is_running(&app);
        self.pending_uninstall = Some((app, leftovers, running));
    }

    pub(super) fn run_uninstall(&mut self, app: App, leftovers: Vec<PathBuf>) {
        self.uninstalling = Some(app.id.clone());
        self.mailbox.spawn("uninstall", move |mb| {
            let report = apps::uninstall(&app, &leftovers);
            mb.send(Msg::Uninstalled(app.name, report));
            mb.send(Msg::Apps(apps::discover()));
        });
    }

    // -- receiving results -----------------------------------------------------

    pub(super) fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Scan(out) => self.on_scan(out),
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
                Msg::Cleaned {
                    label,
                    failed,
                    freed,
                } => self.on_cleaned(&label, failed, freed),
                Msg::Apps(list) => self.on_apps(list),
                Msg::Leftovers(id, list) => {
                    if self.app_selected.as_deref() == Some(id.as_str()) {
                        self.leftover_checked = list.iter().map(|l| l.path.clone()).collect();
                        self.app_leftovers = Some((id, list));
                    }
                }
                Msg::Uninstalled(name, report) => self.on_uninstalled(&name, &report),
            }
        }
    }

    fn on_scan(&mut self, out: ScanOutcome) {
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

    fn on_cleaned(&mut self, label: &str, failed: usize, freed: u64) {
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

    fn on_apps(&mut self, list: Vec<App>) {
        self.apps_busy = false;
        let preselect = self.preselect_app.take().and_then(|name| {
            list.iter()
                .find(|a| a.name.eq_ignore_ascii_case(&name))
                .cloned()
        });
        if let Some(id) = &self.app_selected
            && !list.iter().any(|a| &a.id == id)
        {
            self.app_selected = None;
            self.app_leftovers = None;
        }
        self.apps = Some(list);
        if let Some(app) = preselect {
            self.select_app(&app);
        }
    }

    fn on_uninstalled(&mut self, name: &str, report: &apps::Report) {
        self.uninstalling = None;
        self.app_selected = None;
        self.app_leftovers = None;
        let trash = &report.trash;
        match (report.command_ok, trash.failed.first()) {
            (Some(false), _) => self.toast(
                format!("Le désinstalleur de {name} a échoué ou a été annulé : rien d'autre n'a été supprimé."),
                false,
            ),
            (_, Some((p, e))) => self.toast(
                format!(
                    "{name} : {} élément(s) à la corbeille, {} échec(s) ({} : {e})",
                    trash.removed.len(),
                    trash.failed.len(),
                    p.display()
                ),
                false,
            ),
            _ => self.toast(
                format!(
                    "{name} est désinstallée · {} élément(s) à la corbeille",
                    trash.removed.len()
                ),
                true,
            ),
        }
    }
}
