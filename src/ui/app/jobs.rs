//! Background jobs (scan, analysis, cleanup, applications) and the messages
//! they send back to the UI thread.

use crate::i18n::{tr, trf};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use crossbeam_channel::{Receiver, Sender, unbounded};

use super::{Phase, ReliefApp, UpdateJob};
use crate::apps::{self, App, Leftover};
use crate::autoclean;
use crate::cleanup::{self, Target};
use crate::model::ROOT;
use crate::places;
use crate::scan::{self, Progress, ScanOutcome};
use crate::suggest::{self, Suggestion};
use crate::tabs::{self, Browser, Tab};
use crate::update::{self, Release};
use crate::util;

/// Results sent by background jobs to the UI thread.
pub(super) enum Msg {
    Scan(ScanOutcome),
    Analysis(u64, Vec<Suggestion>),
    Cleanup(Vec<Target>),
    Cleaned {
        label: String,
        failed: Vec<relief::Error>,
        freed: u64,
    },
    Apps(Vec<App>),
    Leftovers(String, Vec<Leftover>),
    Uninstalled(String, apps::Report),
    Update(Release),
    /// Manual check without a newer release: up to date, or why it failed.
    UpdateChecked(Option<String>),
    /// Share of the new version downloaded.
    UpdateProgress(f32),
    /// New version installed (what to launch), or why not.
    UpdateInstalled(Result<PathBuf, String>),
    /// Browsers open right now.
    Browsers(Vec<Browser>),
    /// Tabs of a browser, read before asking to close them.
    TabsListed(Browser, Result<Vec<Tab>, relief::Error>),
    /// Tabs saved then closed: how many, and the file holding the list.
    TabsClosed(Browser, Result<(usize, PathBuf), relief::Error>),
    /// Outcome of a smart cleanup: bytes freed, files left in place.
    SmartCleaned(u64, usize),
    /// Status of the weekly cleanup, with the message to show if it changed.
    AutoClean(autoclean::Status, Option<(String, bool)>),
    /// News of the batch video optimisation.
    Batch(crate::transcode::Event),
    /// Hardware HEVC encoder found on this machine, if any.
    Hardware(Option<&'static str>),
    /// Originals folders, measured.
    Quarantines(Vec<crate::transcode::Quarantine>),
    /// Originals deleted for good, with what could not be.
    Purged(crate::transcode::Quarantine, Vec<relief::Error>),
    /// Browser history, cookies and sessions found on disk.
    Privacy(Vec<crate::privacy::Item>, Vec<Browser>),
    /// Browser data cleared: bytes freed, what could not be removed.
    PrivacyCleared(u64, Vec<relief::Error>),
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
    pub(super) fn spawn(&self, name: &str, job: impl FnOnce(&Mailbox) + Send + 'static) {
        crate::crash::note(name);
        let mailbox = self.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("relief-{name}"))
            .spawn(move || job(&mailbox));
        if let Err(e) = spawned {
            eprintln!("tâche « {name} » impossible à lancer : {e}");
        }
    }
}

impl ReliefApp {
    // -- starting jobs ---------------------------------------------------------

    pub fn start_scan(&mut self, target: PathBuf) {
        if let Phase::Scanning { progress, .. } = &self.phase {
            progress.cancel();
        }
        self.analysis_cancel.store(true, Ordering::Relaxed);
        let progress = Arc::new(Progress::default());
        let mailbox = self.mailbox.clone();
        let started = scan::spawn(
            target.clone(),
            self.opts.clone(),
            progress.clone(),
            move |out| mailbox.send(Msg::Scan(out)),
        );
        if let Err(e) = started {
            self.error = Some(e);
            return;
        }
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

    /// Asks GitHub, in the background, whether a newer release exists. A
    /// failure (offline, rate limit) is silent: the check runs again at the
    /// next launch.
    pub fn check_for_update(&mut self) {
        self.mailbox.spawn("update", |mb| match update::check() {
            Ok(Some(release)) => mb.send(Msg::Update(release)),
            Ok(None) => {}
            Err(e) => eprintln!("mise à jour : {e}"),
        });
    }

    /// Downloads the new version, checks it and puts it in place of this one.
    pub fn install_update(&mut self) {
        let Some(release) = self.update.clone() else {
            return;
        };
        if matches!(
            self.update_job,
            Some(UpdateJob::Downloading(_) | UpdateJob::Installing)
        ) {
            return;
        }
        self.update_job = Some(UpdateJob::Downloading(0.0));
        self.mailbox.spawn("self-update", move |mb| {
            use crate::selfupdate::{self, Kind};
            let kind = Kind::current();
            let mut last = 0.0;
            let result = selfupdate::fetch(release.version, kind, &mut |f| {
                // A message per percent is plenty.
                if f - last >= 0.01 || f >= 1.0 {
                    last = f;
                    mb.send(Msg::UpdateProgress(f));
                }
            })
            .and_then(|file| {
                mb.send(Msg::UpdateProgress(2.0));
                let target = selfupdate::target(kind)?;
                let launch = selfupdate::install(&file, kind, &target)?;
                if kind == Kind::WindowsExe {
                    selfupdate::record_installed_version(release.version);
                }
                Ok(launch)
            })
            .map_err(|e| e.to_string());
            mb.send(Msg::UpdateInstalled(result));
        });
    }

    /// Same, asked from the settings: the answer is always shown.
    pub fn check_for_update_now(&mut self) {
        self.mailbox.spawn("update", |mb| match update::check() {
            Ok(Some(release)) => mb.send(Msg::Update(release)),
            Ok(None) => mb.send(Msg::UpdateChecked(None)),
            Err(e) => mb.send(Msg::UpdateChecked(Some(e.to_string()))),
        });
    }

    pub fn refresh_autoclean(&mut self) {
        self.mailbox.spawn("autoclean-status", |mb| {
            mb.send(Msg::AutoClean(autoclean::status(), None));
        });
    }

    /// Points an existing weekly schedule at this copy of Relief (after an
    /// update or a move), silently.
    pub fn repair_autoclean(&mut self) {
        self.mailbox.spawn("autoclean-repair", |_| {
            if let Some(exe) = autoclean::current_exe()
                && let Err(e) = autoclean::repair(&exe)
            {
                eprintln!("nettoyage automatique : {e}");
            }
        });
    }

    /// Turns the weekly cleanup on or off.
    pub fn set_autoclean(&mut self, on: bool) {
        if std::mem::replace(&mut self.autoclean_busy, true) {
            return;
        }
        self.mailbox.spawn("autoclean-set", move |mb| {
            let result = if on {
                autoclean::current_exe()
                    .ok_or(relief::Error::NoHome)
                    .and_then(|exe| autoclean::enable(&exe))
            } else {
                autoclean::disable()
            };
            let msg = match (result, on) {
                (Ok(()), true) => (
                    trf("Nettoyage automatique activé : {}", &[&autoclean::when()]),
                    true,
                ),
                (Ok(()), false) => (tr("Nettoyage automatique désactivé").to_owned(), true),
                (Err(e), _) => (trf("Nettoyage automatique — {}", &[&e]), false),
            };
            mb.send(Msg::AutoClean(autoclean::status(), Some(msg)));
        });
    }

    /// Runs the automatic cleanup now, as the scheduler would.
    pub fn run_autoclean_now(&mut self) {
        if std::mem::replace(&mut self.autoclean_busy, true) {
            return;
        }
        self.cleanup_busy = true;
        self.mailbox.spawn("autoclean-run", |mb| {
            let r = autoclean::run();
            let msg = if r.failed == 0 {
                (
                    trf("Caches vidés · {} libérés", &[&util::size(r.freed)]),
                    true,
                )
            } else {
                (
                    trf(
                        "Caches vidés · {} libérés, {} fichier(s) en cours d'utilisation laissés",
                        &[&util::size(r.freed), &r.failed],
                    ),
                    false,
                )
            };
            mb.send(Msg::AutoClean(autoclean::status(), Some(msg)));
            mb.send(Msg::Cleanup(cleanup::discover()));
        });
    }

    /// Empties every target the user allowed, one after the other.
    pub(super) fn run_smart_clean(&mut self, targets: Vec<Target>) {
        self.smart_cleaning = true;
        self.smart_done = None;
        self.cleanup_busy = true;
        self.mailbox.spawn("smart-clean", move |mb| {
            let (mut freed, mut failed) = (0, 0);
            for t in &targets {
                failed += cleanup::empty(t).len();
                let left: u64 = t
                    .paths
                    .iter()
                    .filter_map(|p| crate::fs::dir_size(p))
                    .map(|s| s.0)
                    .sum();
                freed += t.size.saturating_sub(left);
            }
            mb.send(Msg::SmartCleaned(freed, failed));
            mb.send(Msg::Cleanup(cleanup::discover()));
        });
    }

    pub fn refresh_cleanup(&mut self) {
        if std::mem::replace(&mut self.cleanup_busy, true) {
            return;
        }
        self.mailbox.spawn("cleanup", |mb| {
            mb.send(Msg::Cleanup(cleanup::discover()));
        });
        self.refresh_browsers();
    }

    /// Measures browser history, cookies and sessions.
    pub fn refresh_privacy(&mut self) {
        if std::mem::replace(&mut self.privacy_busy, true) {
            return;
        }
        self.mailbox.spawn("privacy", |mb| {
            mb.send(Msg::Privacy(
                crate::privacy::discover(),
                crate::privacy::unreadable(),
            ));
        });
    }

    /// Clears the browser data the user allowed, then the chosen caches.
    /// Browsers open at that moment are left alone.
    pub(crate) fn run_privacy_clean(
        &mut self,
        items: Vec<crate::privacy::Item>,
        caches: Vec<Target>,
    ) {
        self.privacy_busy = true;
        self.cleanup_busy = true;
        self.mailbox.spawn("privacy-clean", move |mb| {
            let running = tabs::running();
            let (mut freed, mut failed) = (0, Vec::new());
            for item in &items {
                let errs = crate::privacy::erase(item, &running);
                if errs.is_empty() {
                    freed += item.size;
                }
                failed.extend(errs);
            }
            for t in &caches {
                if running.iter().any(|b| t.label.starts_with(b.label())) {
                    failed.push(relief::Error::BrowserOpen {
                        browser: running
                            .iter()
                            .find(|b| t.label.starts_with(b.label()))
                            .map_or(tr("Le navigateur"), |b| b.label()),
                    });
                    continue;
                }
                failed.extend(cleanup::empty(t));
                let left: u64 = t
                    .paths
                    .iter()
                    .filter_map(|p| crate::fs::dir_size(p))
                    .map(|s| s.0)
                    .sum();
                freed += t.size.saturating_sub(left);
            }
            mb.send(Msg::PrivacyCleared(freed, failed));
            mb.send(Msg::Privacy(
                crate::privacy::discover(),
                crate::privacy::unreadable(),
            ));
            mb.send(Msg::Cleanup(cleanup::discover()));
            mb.send(Msg::Browsers(running));
        });
    }

    pub fn refresh_browsers(&mut self) {
        self.mailbox
            .spawn("browsers", |mb| mb.send(Msg::Browsers(tabs::running())));
    }

    /// Reads the tabs of `b` (macOS asks for permission the first time, other
    /// systems read the browser's session file),
    /// then opens the confirmation.
    pub fn ask_close_tabs(&mut self, b: Browser) {
        if self.tabs_busy.replace(b).is_some() {
            return;
        }
        self.mailbox.spawn("tabs-list", move |mb| {
            mb.send(Msg::TabsListed(b, tabs::list(b)))
        });
    }

    /// Saves the list of tabs, then closes the browser's windows.
    pub(super) fn close_tabs(&mut self, b: Browser, list: Vec<Tab>) {
        self.tabs_busy = Some(b);
        self.mailbox.spawn("tabs-close", move |mb| {
            let n = list.len();
            let result = tabs::save_dir()
                .ok_or(relief::Error::NoHome)
                .and_then(|dir| tabs::save_and_close(b, list, &dir, &util::stamp(util::now())))
                .map(|path| (n, path));
            mb.send(Msg::TabsClosed(b, result));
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
                } => self.on_cleaned(&label, &failed, freed),
                Msg::Apps(list) => self.on_apps(list),
                Msg::Leftovers(id, list) => {
                    if self.app_selected.as_deref() == Some(id.as_str()) {
                        self.leftover_checked = list.iter().map(|l| l.path.clone()).collect();
                        self.app_leftovers = Some((id, list));
                    }
                }
                Msg::Uninstalled(name, report) => self.on_uninstalled(&name, &report),
                Msg::Browsers(list) => self.browsers = list,
                Msg::UpdateChecked(None) => {
                    self.toast(
                        trf("Relief {} est à jour", &[&env!("CARGO_PKG_VERSION")]),
                        true,
                    );
                }
                Msg::UpdateProgress(f) => {
                    self.update_job = Some(if f > 1.0 {
                        UpdateJob::Installing
                    } else {
                        UpdateJob::Downloading(f)
                    });
                }
                Msg::UpdateInstalled(Ok(launch)) => {
                    self.update_job = Some(UpdateJob::Ready(launch));
                }
                Msg::UpdateInstalled(Err(e)) => {
                    self.toast(trf("Mise à jour impossible : {}", &[&e]), false);
                    self.update_job = Some(UpdateJob::Failed(e));
                }
                Msg::UpdateChecked(Some(e)) => {
                    self.toast(trf("Vérification impossible : {}", &[&e]), false)
                }
                Msg::Privacy(items, unreadable) => {
                    self.privacy = Some(items);
                    self.privacy_blocked = unreadable;
                    self.privacy_busy = false;
                }
                Msg::PrivacyCleared(freed, failed) => {
                    self.privacy_busy = false;
                    match failed.first() {
                        None => self.toast(
                            trf("Navigateurs nettoyés · {} libérés", &[&util::size(freed)]),
                            true,
                        ),
                        Some(e) => self.toast(
                            trf(
                                "{} libérés · {} élément(s) laissé(s) — {}",
                                &[&util::size(freed), &failed.len(), &e],
                            ),
                            false,
                        ),
                    }
                }
                Msg::Batch(event) => self.on_batch(event),
                Msg::Hardware(found) => self.hw_encoder = Some(found),
                Msg::Quarantines(list) => self.quarantines = list,
                Msg::Purged(q, failed) => {
                    match failed.first() {
                        None => self.toast(
                            trf("{} libérés : originaux supprimés", &[&util::size(q.size)]),
                            true,
                        ),
                        Some(e) => self.toast(
                            trf(
                                "{} original(aux) non supprimé(s) — {}",
                                &[&failed.len(), &e],
                            ),
                            false,
                        ),
                    }
                    self.refresh_quarantines();
                }
                Msg::TabsListed(b, result) => {
                    self.tabs_busy = None;
                    match result {
                        Ok(list) if list.is_empty() => {
                            self.toast(trf("{} n'a aucun onglet ouvert", &[&b.label()]), true);
                        }
                        Ok(list) => self.pending_tabs = Some((b, list)),
                        Err(e) => self.toast(format!("{} — {e}", b.label()), false),
                    }
                }
                Msg::TabsClosed(b, result) => {
                    self.tabs_busy = None;
                    match result {
                        Ok((n, path)) => self.toast(
                            trf(
                                "{} onglet(s) de {} fermés · liste enregistrée : {}",
                                &[&n, &b.label(), &path.display()],
                            ),
                            true,
                        ),
                        Err(e) => self.toast(format!("{} — {e}", b.label()), false),
                    }
                }
                Msg::SmartCleaned(freed, failed) => {
                    self.smart_cleaning = false;
                    self.smart_done = Some((freed, failed));
                    self.toast(trf("{} libérés", &[&util::size(freed)]), failed == 0);
                }
                Msg::AutoClean(status, msg) => {
                    self.autoclean = Some(status);
                    self.autoclean_busy = false;
                    if let Some((text, ok)) = msg {
                        self.toast(text, ok);
                    }
                }
                // A local build is the newest code: the release is only
                // mentioned in the settings, never offered for install.
                Msg::Update(release) if !crate::update::is_release_build() => {
                    self.published = Some(release);
                }
                Msg::Update(release) => {
                    self.toast(trf("Relief {} est disponible", &[&release.version]), true);
                    self.update = Some(release);
                }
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
                self.error = Some(e);
                self.phase = fallback;
            }
        }
    }

    fn on_cleaned(&mut self, label: &str, failed: &[relief::Error], freed: u64) {
        match failed.first() {
            None => self.toast(
                trf("{} vidé · {} libérés", &[&label, &util::size(freed)]),
                true,
            ),
            Some(err) => self.toast(
                trf(
                    "{} : {} libérés, {} élément(s) en cours d'utilisation ou protégés — {}",
                    &[&label, &util::size(freed), &failed.len(), &err],
                ),
                false,
            ),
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
        let message = match (&report.uninstaller, trash.failed.first()) {
            (Some(Err(err)), _) => Err(trf("{} : rien d'autre n'a été supprimé.", &[&err])),
            (_, Some(err)) => Err(trf(
                "{} : {} élément(s) à la corbeille, {} échec(s) — {}",
                &[&name, &trash.removed.len(), &trash.failed.len(), &err],
            )),
            _ => Ok(trf(
                "{} est désinstallée · {} élément(s) à la corbeille",
                &[&name, &trash.removed.len()],
            )),
        };
        match message {
            Ok(m) => self.toast(m, true),
            Err(m) => self.toast(m, false),
        }
    }
}
