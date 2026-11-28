//! `--screenshot`: save the window once loaded, then quit (README captures).

use std::time::{Duration, Instant};

use super::{Phase, ReliefApp, View};

impl ReliefApp {
    pub(super) fn auto_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        let settled = match self.view {
            View::Overview => {
                self.cleanup.is_some()
                    && !self.cleanup_busy
                    && self.privacy.is_some()
                    && !self.privacy_busy
                    && self.autoclean.is_some()
                    // A folder given on the command line: wait for its suggestion count too.
                    && !matches!(self.phase, Phase::Scanning { .. })
                    && !self.analyzing
            }
            View::Settings => self.autoclean.is_some() && self.cleanup.is_some(),
            View::Apps => {
                self.apps.is_some() && (self.app_selected.is_none() || self.app_leftovers.is_some())
            }
            _ if matches!(self.phase, Phase::Home) => self.cleanup.is_some(),
            _ => {
                matches!(self.phase, Phase::Ready)
                    && !self.analyzing
                    && self.cleanup.is_some()
                    && !self.cleanup_busy
                    && self.autoclean.is_some()
            }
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
                if let Err(e) = crate::ui::png::write_rgba(
                    &path,
                    img.size[0] as u32,
                    img.size[1] as u32,
                    img.as_raw(),
                ) {
                    eprintln!("capture impossible : {e}");
                }
                std::process::exit(0);
            }),
        ));
    }
}
