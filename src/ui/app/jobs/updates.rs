//! Looking for a newer release, and installing it.

use super::Msg;
use crate::ui::app::{MargeApp, UpdateJob};
use crate::update;

impl MargeApp {
    /// Asks GitHub, in the background, whether a newer release exists. A
    /// failure (offline, rate limit) is silent: the check runs again at the
    /// next launch.
    pub fn check_for_update(&mut self) {
        self.mailbox.spawn("update", |mb| {
            match update::check(crate::selfupdate::published) {
                Ok(Some(release)) => mb.send(Msg::Update(release)),
                Ok(None) => {}
                Err(e) => eprintln!("mise à jour : {e}"),
            }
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
        self.mailbox.spawn("update", |mb| {
            match update::check(crate::selfupdate::published) {
                Ok(Some(release)) => mb.send(Msg::Update(release)),
                Ok(None) => mb.send(Msg::UpdateChecked(None)),
                Err(e) => mb.send(Msg::UpdateChecked(Some(e.to_string()))),
            }
        });
    }
}
