//! Batch video optimisation in the interface: the confirmation, the running
//! batch, resuming an interrupted one, and emptying the originals kept aside.

mod cards;
mod modals;

use cards::{quarantine_card, resume_card, running_card};

use super::MargeApp;
use super::jobs::Msg;
use crate::format;
use crate::i18n::{tr, trf};
use crate::model::NodeId;
use crate::video::{self, Control, Event, Quarantine, Queue};
use egui::Ui;
use std::path::PathBuf;
use std::sync::Arc;

/// A batch being encoded.
pub struct Batch {
    pub control: Arc<Control>,
    pub total: usize,
    /// 0-based index of the current video, its name and progress (0–1).
    pub index: usize,
    pub name: String,
    pub fraction: f32,
    /// The folder whose originals folder receives the replaced videos.
    pub root: PathBuf,
    /// Videos replaced, with the bytes saved.
    pub done: Vec<(String, u64)>,
    pub saved: u64,
    /// Videos left as they were, with the reason.
    pub skipped: Vec<(String, String)>,
    /// Stop requested after the current video.
    pub stopping: bool,
    /// Size of each video of the queue, in order: progress is in bytes.
    pub sizes: Vec<u64>,
    pub started: std::time::Instant,
    pub meter: super::meter::Meter,
}

impl Batch {
    /// Bytes of source video processed so far.
    pub fn processed(&self) -> u64 {
        let before: u64 = self.sizes.iter().take(self.index).sum();
        let current = self.sizes.get(self.index).copied().unwrap_or(0);
        before + (current as f64 * f64::from(self.fraction.clamp(0.0, 1.0))) as u64
    }

    /// Bytes still to process: the rest of the queue, or only the current
    /// video when asked to stop after it.
    pub fn remaining(&self) -> u64 {
        let current = self.sizes.get(self.index).copied().unwrap_or(0);
        let left_in_current =
            (current as f64 * f64::from(1.0 - self.fraction.clamp(0.0, 1.0))) as u64;
        if self.stopping {
            left_in_current
        } else {
            left_in_current + self.sizes.iter().skip(self.index + 1).sum::<u64>()
        }
    }

    /// Share of the whole batch done, by size.
    pub fn overall(&self) -> f32 {
        let total: u64 = self.sizes.iter().sum();
        if total == 0 {
            (self.index as f32 + self.fraction) / self.total.max(1) as f32
        } else {
            self.processed() as f32 / total as f32
        }
    }

    /// Time left, once the pace is known.
    pub fn eta(&self) -> Option<f32> {
        self.meter.eta(self.remaining())
    }

    fn sample(&mut self) {
        let t = self.started.elapsed().as_secs_f32();
        let done = self.processed();
        self.meter.record(t, done);
    }
}

/// What a finished batch did, shown until the user closes it.
pub struct BatchReport {
    pub root: PathBuf,
    pub done: Vec<(String, u64)>,
    pub saved: u64,
    pub skipped: Vec<(String, String)>,
    /// Videos not processed because the batch was stopped.
    pub left: usize,
}

impl BatchReport {
    /// Example shown by `--demo-batch-report`, for screenshots.
    pub fn demo(root: PathBuf) -> BatchReport {
        let mb = |n: u64| n << 20;
        BatchReport {
            root,
            done: vec![
                (tr("Série - S01E01.mp4").into(), mb(812)),
                (tr("Série - S01E02.mp4").into(), mb(764)),
                (tr("Série - S01E03.mp4").into(), mb(905)),
                (tr("Série - S01E04.mp4").into(), mb(698)),
            ],
            saved: mb(812 + 764 + 905 + 698),
            skipped: vec![(
                tr("Série - S01E05.mkv").into(),
                tr("gain trop faible (1,1 Go au lieu de 1,2 Go) : original gardé").into(),
            )],
            left: 0,
        }
    }

    pub fn title(&self) -> String {
        match (self.done.len(), self.left) {
            (0, 0) => tr("Aucune vidéo remplacée").to_owned(),
            (_, 0) => tr("Optimisation terminée").to_owned(),
            _ => tr("Optimisation arrêtée").to_owned(),
        }
    }

    pub fn subtitle(&self) -> String {
        let mut parts = vec![trf(
            "{} vidéo(s) optimisée(s) · {} gagnés",
            &[&self.done.len(), &format::size(self.saved)],
        )];
        if !self.skipped.is_empty() {
            parts.push(trf(
                "{} laissée(s) telle(s) quelle(s)",
                &[&self.skipped.len()],
            ));
        }
        if self.left > 0 {
            parts.push(trf("{} restante(s)", &[&self.left]));
        }
        parts.join(" · ")
    }
}

/// Tells the system the batch is over, for whoever left the computer to it.
fn notify(title: &str, body: &str) {
    if cfg!(test) {
        return;
    }
    let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let _ = if cfg!(target_os = "macos") {
        std::process::Command::new("osascript")
            .arg("-e")
            .arg(format!(
                "display notification \"{}\" with title \"Marge\" subtitle \"{}\" sound name \"Glass\"",
                quote(body),
                quote(title)
            ))
            .spawn()
    } else if cfg!(target_os = "linux") {
        std::process::Command::new("notify-send")
            .args(["--app-name=Marge", title, body])
            .spawn()
    } else {
        return;
    };
}

/// The confirmation before a batch: every video with its expected saving,
/// ticked by default, and the encoder.
pub struct PendingBatch {
    pub root: PathBuf,
    pub videos: Vec<(PathBuf, u64, u64, bool)>,
    pub hardware: bool,
}

impl PendingBatch {
    pub fn chosen(&self) -> impl Iterator<Item = &(PathBuf, u64, u64, bool)> {
        self.videos.iter().filter(|v| v.3)
    }
}

/// What the videos banner asked for.
enum BannerAction {
    StopAfter,
    StopNow,
    Resume,
    Forget,
    Purge(Quarantine),
}

impl MargeApp {
    /// Opens the confirmation for the videos of a suggestion.
    pub(crate) fn ask_batch(&mut self, items: Vec<(NodeId, u64)>) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        if !self.ffprobe {
            self.toast(
                tr("ffmpeg est introuvable : installez-le (brew install ffmpeg, winget install ffmpeg, apt install ffmpeg) puis relancez Marge."),
                false,
            );
            return;
        }
        if self.batch.is_some() {
            self.toast(tr("Une optimisation est déjà en cours."), false);
            return;
        }
        let videos = items
            .into_iter()
            .map(|(id, saving)| (tree.path(id), tree.node(id).size, saving, true))
            .collect();
        self.pending_batch = Some(PendingBatch {
            root: tree.root_path.clone(),
            videos,
            hardware: false,
        });
        if self.hw_encoder.is_none() {
            self.mailbox.spawn("hw-encoder", |mb| {
                mb.send(Msg::Hardware(crate::video::hardware_encoder()))
            });
        }
    }

    pub(crate) fn start_batch(&mut self, queue: Queue) {
        if queue.videos.is_empty() || self.batch.is_some() {
            return;
        }
        let control = Arc::new(Control::default());
        let sizes = queue
            .videos
            .iter()
            .map(|v| std::fs::metadata(v).map_or(0, |m| m.len()))
            .collect();
        self.batch = Some(Batch {
            control: control.clone(),
            total: queue.videos.len(),
            index: 0,
            name: String::new(),
            fraction: 0.0,
            root: queue.root.clone(),
            done: Vec::new(),
            saved: 0,
            skipped: Vec::new(),
            stopping: false,
            sizes,
            started: std::time::Instant::now(),
            meter: super::meter::Meter::default(),
        });
        self.resume_batch = None;
        let store = video::queue_file();
        if let Some(file) = &store {
            video::save_queue(&queue, file);
        }
        self.mailbox.spawn("videos", move |mb| {
            video::run(queue, store.as_deref(), &control, &mut |e| {
                mb.send(Msg::Batch(e))
            });
        });
    }

    pub(crate) fn refresh_quarantines(&mut self) {
        self.mailbox.spawn("quarantines", |mb| {
            mb.send(Msg::Quarantines(video::quarantines()))
        });
    }

    pub(crate) fn on_batch(&mut self, event: Event) {
        let Some(batch) = self.batch.as_mut() else {
            return;
        };
        match event {
            Event::Started { index, total, name } => {
                batch.index = index;
                batch.total = total;
                batch.name = name;
                batch.fraction = 0.0;
                batch.sample();
            }
            Event::Progress(f) => {
                batch.fraction = f;
                batch.sample();
            }
            Event::Done(Ok(r)) => {
                batch
                    .done
                    .push((crate::system::fs::folder_name(&r.output), r.saved));
                batch.saved += r.saved;
                // The original left the analysed folder.
                if let Some(tree) = self.tree.as_mut()
                    && let Some(id) = tree.find(&r.original)
                {
                    Arc::make_mut(tree).remove(id);
                    self.invalidate();
                    self.prune_suggestions();
                }
            }
            Event::Done(Err((path, why))) => batch
                .skipped
                .push((crate::system::fs::folder_name(&path), why)),
            Event::Finished(rest) => {
                if let Some(b) = self.batch.take() {
                    let report = BatchReport {
                        root: b.root,
                        done: b.done,
                        saved: b.saved,
                        skipped: b.skipped,
                        left: rest.len(),
                    };
                    notify(&report.title(), &report.subtitle());
                    self.batch_report = Some(report);
                }
                if !rest.is_empty() {
                    self.resume_batch = video::queue_file().and_then(|f| video::saved_queue(&f));
                }
                self.refresh_quarantines();
            }
        }
    }

    /// Running batch, interrupted batch, originals kept aside: one card each,
    /// at the top of the Suggestions.
    pub(crate) fn videos_banner(&mut self, ui: &mut Ui) {
        let mut action = None;
        if let Some(b) = &self.batch {
            action = running_card(ui, b);
            ui.add_space(10.0);
        } else if let Some(q) = &self.resume_batch {
            action = resume_card(ui, q);
            ui.add_space(10.0);
        }
        let now = crate::system::now();
        for q in &self.quarantines {
            if let Some(a) = quarantine_card(ui, q, now) {
                action = Some(a);
            }
            ui.add_space(10.0);
        }
        match action {
            Some(BannerAction::StopAfter) => {
                if let Some(b) = self.batch.as_mut() {
                    b.control.stop_after_current();
                    b.stopping = true;
                }
            }
            Some(BannerAction::StopNow) => {
                if let Some(b) = &self.batch {
                    b.control.stop_now();
                }
            }
            Some(BannerAction::Resume) => {
                if let Some(q) = self.resume_batch.take() {
                    let videos = q.videos.iter().filter(|v| v.exists()).cloned().collect();
                    self.start_batch(Queue { videos, ..q });
                }
            }
            Some(BannerAction::Forget) => {
                if let Some(q) = self.resume_batch.take()
                    && let Some(file) = video::queue_file()
                {
                    video::save_queue(
                        &Queue {
                            videos: Vec::new(),
                            ..q
                        },
                        &file,
                    );
                }
            }
            Some(BannerAction::Purge(q)) => self.pending_purge = Some(q),
            None => {}
        }
    }
}
