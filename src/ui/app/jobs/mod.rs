//! Background jobs (scan, analysis, cleanup, applications) and the messages
//! they send back to the UI thread. Each subject starts its jobs in its own
//! file; the results all come back through [`MargeApp::poll`].

mod analysis;
mod applications;
mod browsers;
mod cleaning;
mod models;
mod updates;

use super::{MargeApp, Phase, UpdateJob};
use crate::apps::{self, App, Leftover};
use crate::autoclean;
use crate::cleanup::Target;
use crate::format;
use crate::i18n::trf;
use crate::model::ROOT;
use crate::scan::ScanOutcome;
use crate::suggest::Suggestion;
use crate::tabs::{Browser, Tab};
use crate::update::Release;
use crossbeam_channel::{Receiver, Sender, unbounded};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// Results sent by background jobs to the UI thread.
pub(super) enum Msg {
    Scan(ScanOutcome),
    Analysis(u64, Vec<Suggestion>),
    Cleanup(Vec<Target>),
    Cleaned {
        label: String,
        failed: Vec<marge::Error>,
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
    TabsListed(Browser, Result<Vec<Tab>, marge::Error>),
    /// Tabs saved then closed: how many, and the file holding the list.
    TabsClosed(Browser, Result<(usize, PathBuf), marge::Error>),
    /// Outcome of a smart cleanup: bytes freed, files left in place.
    SmartCleaned(u64, usize),
    /// Status of the weekly cleanup, with the message to show if it changed.
    AutoClean(autoclean::Status, Option<(String, bool)>),
    /// News of the batch video optimisation.
    Batch(crate::video::Event),
    /// Hardware HEVC encoder found on this machine, if any.
    Hardware(Option<&'static str>),
    /// Originals folders, measured.
    Quarantines(Vec<crate::video::Quarantine>),
    /// Originals deleted for good, with what could not be.
    Purged(crate::video::Quarantine, Vec<marge::Error>),
    /// Browser history, cookies and sessions found on disk.
    Privacy(Vec<crate::privacy::Item>, Vec<Browser>),
    /// Browser data cleared: bytes freed, what could not be removed.
    PrivacyCleared(u64, Vec<marge::Error>),
    /// Local AI models found on disk.
    Models(crate::models::Inventory),
    /// Models removed: how many, bytes freed, what could not be removed.
    ModelsRemoved(usize, u64, Vec<marge::Error>),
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
            .name(format!("marge-{name}"))
            .spawn(move || job(&mailbox));
        if let Err(e) = spawned {
            eprintln!("tâche « {name} » impossible à lancer : {e}");
        }
    }
}

impl MargeApp {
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
                        trf("Marge {} est à jour", &[&env!("CARGO_PKG_VERSION")]),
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
                Msg::PrivacyCleared(freed, failed) => self.on_privacy_cleared(freed, &failed),
                Msg::Models(_) if self.models_demo => self.models_busy = false,
                Msg::Models(inv) => {
                    self.models = Some(inv);
                    self.models_busy = false;
                }
                Msg::ModelsRemoved(n, freed, failed) => self.on_models_removed(n, freed, &failed),
                Msg::Batch(event) => self.on_batch(event),
                Msg::Hardware(found) => self.hw_encoder = Some(found),
                Msg::Quarantines(list) => self.quarantines = list,
                Msg::Purged(q, failed) => self.on_purged(&q, &failed),
                Msg::TabsListed(b, result) => self.on_tabs_listed(b, result),
                Msg::TabsClosed(b, result) => self.on_tabs_closed(b, result),
                Msg::SmartCleaned(freed, failed) => {
                    self.smart_cleaning = false;
                    self.smart_done = Some((freed, failed));
                    self.toast(trf("{} libérés", &[&format::size(freed)]), failed == 0);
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
                    self.toast(trf("Marge {} est disponible", &[&release.version]), true);
                    self.update = Some(release);
                }
            }
        }
    }

    /// Browser data cleared: what was freed, and the first failure.
    fn on_privacy_cleared(&mut self, freed: u64, failed: &[marge::Error]) {
        self.privacy_busy = false;
        match failed.first() {
            None => self.toast(
                trf("Navigateurs nettoyés · {} libérés", &[&format::size(freed)]),
                true,
            ),
            Some(e) => self.toast(
                trf(
                    "{} libérés · {} élément(s) laissé(s) — {}",
                    &[&format::size(freed), &failed.len(), &e],
                ),
                false,
            ),
        }
    }

    /// Models removed: how many, what was freed, and the first failure.
    fn on_models_removed(&mut self, n: usize, freed: u64, failed: &[marge::Error]) {
        match failed.first() {
            None => self.toast(
                trf(
                    "{} modèle(s) supprimé(s) · {} libérés",
                    &[&n, &format::size(freed)],
                ),
                true,
            ),
            Some(e) => self.toast(
                trf(
                    "{} libérés · {} modèle(s) laissé(s) — {}",
                    &[&format::size(freed), &failed.len(), &e],
                ),
                false,
            ),
        }
    }

    /// Originals of a video batch deleted from quarantine.
    fn on_purged(&mut self, q: &crate::video::Quarantine, failed: &[marge::Error]) {
        match failed.first() {
            None => self.toast(
                trf("{} libérés : originaux supprimés", &[&format::size(q.size)]),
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

    /// Open tabs of `b`, read before closing them.
    fn on_tabs_listed(&mut self, b: Browser, result: Result<Vec<Tab>, marge::Error>) {
        self.tabs_busy = None;
        match result {
            Ok(list) if list.is_empty() => {
                self.toast(trf("{} n'a aucun onglet ouvert", &[&b.label()]), true);
            }
            Ok(list) => self.pending_tabs = Some((b, list)),
            Err(e) => self.toast(format!("{} — {e}", b.label()), false),
        }
    }

    /// Tabs of `b` closed, their list saved.
    fn on_tabs_closed(&mut self, b: Browser, result: Result<(usize, PathBuf), marge::Error>) {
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

    fn on_cleaned(&mut self, label: &str, failed: &[marge::Error], freed: u64) {
        match failed.first() {
            None => self.toast(
                trf("{} vidé · {} libérés", &[&label, &format::size(freed)]),
                true,
            ),
            Some(err) => self.toast(
                trf(
                    "{} : {} libérés, {} élément(s) en cours d'utilisation ou protégés — {}",
                    &[&label, &format::size(freed), &failed.len(), &err],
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
