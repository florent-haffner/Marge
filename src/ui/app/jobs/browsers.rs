//! Browser data and tabs.

use super::Msg;
use crate::cleanup::{self, Target};
use crate::format;
use crate::i18n::tr;
use crate::tabs::{self, Browser, Tab};
use crate::ui::app::MargeApp;

impl MargeApp {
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
    /// `quit` is asked to close first, as the confirmation said; other browsers
    /// open at that moment are left alone.
    pub(crate) fn run_privacy_clean(
        &mut self,
        items: Vec<crate::privacy::Item>,
        caches: Vec<Target>,
        quit: Option<Browser>,
    ) {
        self.privacy_busy = true;
        self.cleanup_busy = true;
        self.mailbox.spawn("privacy-clean", move |mb| {
            let (mut freed, mut failed) = (0, Vec::new());
            let mut running = tabs::running();
            if let Some(b) = quit.filter(|b| running.contains(b)) {
                match tabs::quit(b) {
                    Ok(()) => running = tabs::running(),
                    Err(e) => failed.push(e),
                }
            }
            for item in &items {
                let errs = crate::privacy::erase(item, &running);
                if errs.is_empty() {
                    freed += item.size;
                }
                failed.extend(errs);
            }
            for t in &caches {
                if running.iter().any(|b| t.label.starts_with(b.label())) {
                    failed.push(marge::Error::BrowserOpen {
                        browser: running
                            .iter()
                            .find(|b| t.label.starts_with(b.label()))
                            .map_or(tr("Le navigateur"), |b| b.label()),
                    });
                    continue;
                }
                failed.extend(cleanup::empty(t));
                freed += cleanup::freed(t);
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
    pub(in crate::ui::app) fn close_tabs(&mut self, b: Browser, list: Vec<Tab>) {
        self.tabs_busy = Some(b);
        self.mailbox.spawn("tabs-close", move |mb| {
            let n = list.len();
            let result = tabs::save_dir()
                .ok_or(marge::Error::NoHome)
                .and_then(|dir| {
                    tabs::save_and_close(b, list, &dir, &format::stamp(crate::system::now()))
                })
                .map(|path| (n, path));
            mb.send(Msg::TabsClosed(b, result));
        });
    }
}
