//! Installed applications: listed, their leftovers measured, uninstalled.

use super::Msg;
use crate::apps::{self, App};
use crate::ui::app::MargeApp;
use std::path::PathBuf;

impl MargeApp {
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

    pub(in crate::ui::app) fn run_uninstall(&mut self, app: App, leftovers: Vec<PathBuf>) {
        self.uninstalling = Some(app.id.clone());
        self.mailbox.spawn("uninstall", move |mb| {
            let report = apps::uninstall(&app, &leftovers);
            mb.send(Msg::Uninstalled(app.name, report));
            mb.send(Msg::Apps(apps::discover()));
        });
    }
}
