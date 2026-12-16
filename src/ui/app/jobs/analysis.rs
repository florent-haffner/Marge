//! Scanning a folder, then analysing it for suggestions.

use super::Msg;
use crate::format;
use crate::places;
use crate::scan::{self, Progress};
use crate::suggest;
use crate::ui::app::{MargeApp, Phase};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

impl MargeApp {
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

    pub(in crate::ui::app) fn start_analysis(&mut self) {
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
            now: format::now(),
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
}
