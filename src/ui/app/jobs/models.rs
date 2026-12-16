//! Local AI models.

use super::Msg;
use crate::models::{self, Model};
use crate::ui::app::MargeApp;

impl MargeApp {
    /// Looks for local models (the home folder is walked for loose files).
    pub fn refresh_models(&mut self) {
        if std::mem::replace(&mut self.models_busy, true) {
            return;
        }
        self.mailbox
            .spawn("models", |mb| mb.send(Msg::Models(models::discover())));
    }

    /// Removes the models the user confirmed, one by one, then measures again.
    pub(crate) fn remove_models(&mut self, list: Vec<Model>) {
        self.models_busy = true;
        self.mailbox.spawn("models-remove", move |mb| {
            let (mut removed, mut freed, mut failed) = (0, 0, Vec::new());
            for m in &list {
                let errs = models::remove(m);
                if errs.is_empty() {
                    removed += 1;
                    freed += m.size;
                }
                failed.extend(errs);
            }
            mb.send(Msg::ModelsRemoved(removed, freed, failed));
            mb.send(Msg::Models(models::discover()));
        });
    }
}
