//! Caches and the trash: measured, emptied on demand or every week.

use super::Msg;
use crate::autoclean;
use crate::cleanup::{self, Target};
use crate::format;
use crate::i18n::{tr, trf};
use crate::ui::app::MargeApp;

impl MargeApp {
    pub fn refresh_autoclean(&mut self) {
        self.mailbox.spawn("autoclean-status", |mb| {
            mb.send(Msg::AutoClean(autoclean::status(), None));
        });
    }

    /// Points an existing weekly schedule at this copy of Marge (after an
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
                    .ok_or(marge::Error::NoHome)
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
                    trf("Caches vidés · {} libérés", &[&format::size(r.freed)]),
                    true,
                )
            } else {
                (
                    trf(
                        "Caches vidés · {} libérés, {} fichier(s) en cours d'utilisation laissés",
                        &[&format::size(r.freed), &r.failed],
                    ),
                    false,
                )
            };
            mb.send(Msg::AutoClean(autoclean::status(), Some(msg)));
            mb.send(Msg::Cleanup(cleanup::discover()));
        });
    }

    /// Empties every target the user allowed, one after the other.
    pub(in crate::ui::app) fn run_smart_clean(&mut self, targets: Vec<Target>) {
        self.smart_cleaning = true;
        self.smart_done = None;
        self.cleanup_busy = true;
        self.mailbox.spawn("smart-clean", move |mb| {
            let (mut freed, mut failed) = (0, 0);
            for t in &targets {
                failed += cleanup::empty(t).len();
                freed += cleanup::freed(t);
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

    pub(in crate::ui::app) fn run_clean(&mut self, target: Target) {
        self.cleanup_busy = true;
        self.mailbox.spawn("clean", move |mb| {
            let failed = cleanup::empty(&target);
            mb.send(Msg::Cleaned {
                label: target.label.clone(),
                failed,
                freed: cleanup::freed(&target),
            });
            mb.send(Msg::Cleanup(cleanup::discover()));
        });
    }
}
