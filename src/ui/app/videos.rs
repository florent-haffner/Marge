//! Batch video optimisation in the interface: the confirmation, the running
//! batch, resuming an interrupted one, and emptying the originals kept aside.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{Align, Layout, Ui};

use super::ReliefApp;
use super::jobs::Msg;
use crate::model::NodeId;
use crate::suggest::video::Encoder;
use crate::transcode::{self, Control, Event, Quarantine, Queue};
use crate::ui::fonts::{Weight, icon as ph, text};
use crate::ui::theme::palette;
use crate::ui::widgets::{
    self, badge_heading, caption, card, icon_badge, primary_button, secondary_button,
};
use crate::util;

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
                ("Série - S01E01.mp4".into(), mb(812)),
                ("Série - S01E02.mp4".into(), mb(764)),
                ("Série - S01E03.mp4".into(), mb(905)),
                ("Série - S01E04.mp4".into(), mb(698)),
            ],
            saved: mb(812 + 764 + 905 + 698),
            skipped: vec![(
                "Série - S01E05.mkv".into(),
                "gain trop faible (1,1 Go au lieu de 1,2 Go) : original gardé".into(),
            )],
            left: 0,
        }
    }

    pub fn title(&self) -> String {
        match (self.done.len(), self.left) {
            (0, 0) => "Aucune vidéo remplacée".to_owned(),
            (_, 0) => "Optimisation terminée".to_owned(),
            _ => "Optimisation arrêtée".to_owned(),
        }
    }

    pub fn subtitle(&self) -> String {
        let mut parts = vec![format!(
            "{} vidéo(s) optimisée(s) · {} gagnés",
            self.done.len(),
            util::size(self.saved)
        )];
        if !self.skipped.is_empty() {
            parts.push(format!(
                "{} laissée(s) telle(s) quelle(s)",
                self.skipped.len()
            ));
        }
        if self.left > 0 {
            parts.push(format!("{} restante(s)", self.left));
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
                "display notification \"{}\" with title \"Relief\" subtitle \"{}\" sound name \"Glass\"",
                quote(body),
                quote(title)
            ))
            .spawn()
    } else if cfg!(target_os = "linux") {
        std::process::Command::new("notify-send")
            .args(["--app-name=Relief", title, body])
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

impl ReliefApp {
    /// Opens the confirmation for the videos of a suggestion.
    pub(crate) fn ask_batch(&mut self, items: Vec<(NodeId, u64)>) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        if !self.ffprobe {
            self.toast(
                "ffmpeg est introuvable : installez-le (brew install ffmpeg, winget install ffmpeg, apt install ffmpeg) puis relancez Relief.",
                false,
            );
            return;
        }
        if self.batch.is_some() {
            self.toast("Une optimisation est déjà en cours.", false);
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
                mb.send(Msg::Hardware(crate::suggest::video::hardware_encoder()))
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
        let store = transcode::queue_file();
        if let Some(file) = &store {
            transcode::save_queue(&queue, file);
        }
        self.mailbox.spawn("videos", move |mb| {
            transcode::run(queue, store.as_deref(), &control, &mut |e| {
                mb.send(Msg::Batch(e))
            });
        });
    }

    pub(crate) fn refresh_quarantines(&mut self) {
        self.mailbox.spawn("quarantines", |mb| {
            mb.send(Msg::Quarantines(transcode::quarantines()))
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
                batch.done.push((util::folder_name(&r.output), r.saved));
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
            Event::Done(Err((path, why))) => batch.skipped.push((util::folder_name(&path), why)),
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
                    self.resume_batch =
                        transcode::queue_file().and_then(|f| transcode::saved_queue(&f));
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
        let now = util::now();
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
                    && let Some(file) = transcode::queue_file()
                {
                    transcode::save_queue(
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

    /// Confirmation of a batch: the videos, the encoder, what will happen.
    pub(super) fn batch_modal(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_batch.as_mut() else {
            return;
        };
        let p = palette(ctx);
        let hw = self.hw_encoder.flatten();
        let (mut start, mut cancel) = (false, false);
        let resp = egui::Modal::new(egui::Id::unique("batch-modal")).show(ctx, |ui| {
            ui.set_width(600.0);
            let n = pending.chosen().count();
            let gain: u64 = pending.chosen().map(|v| v.2).sum();
            widgets::dialog_header(
                ui,
                ph::FILM_STRIP,
                p.accent,
                &format!("Optimiser {n} vidéo(s) ?"),
                &format!("Gain estimé : {} · encodage sur cet ordinateur", util::size(gain)),
            );
            ui.add_space(10.0);
            egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                for (path, size, saving, on) in &mut pending.videos {
                    ui.horizontal(|ui| {
                        ui.checkbox(on, "");
                        ui.add(
                            egui::Label::new(text(util::folder_name(path), 12.5, Weight::Regular))
                                .truncate(),
                        )
                        .on_hover_text(path.display().to_string());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            caption(
                                ui,
                                format!("{} → −{}", util::size(*size), util::size(*saving)),
                            );
                        });
                    });
                }
            });
            ui.add_space(10.0);
            ui.label(text("Encodage", 13.0, Weight::Semibold));
            ui.radio_value(
                &mut pending.hardware,
                false,
                "Logiciel (x265) : les fichiers les plus petits, mais lent — recommandé",
            );
            let label = match (self.hw_encoder, hw) {
                (None, _) => "Matériel : recherche de la puce graphique…".to_owned(),
                (Some(_), None) => "Matériel : aucun encodeur matériel HEVC sur cet ordinateur".to_owned(),
                (Some(_), Some(name)) => format!(
                    "Matériel ({}) : 10 à 20 fois plus rapide, fichiers 20 à 40 % plus gros",
                    name.trim_start_matches("hevc_")
                ),
            };
            ui.add_enabled_ui(hw.is_some(), |ui| {
                ui.radio_value(&mut pending.hardware, true, label);
            });
            ui.add_space(10.0);
            let kept = pending.root.join(transcode::QUARANTINE);
            for line in [
                format!(
                    "{}  Chaque vidéo est encodée sur cet ordinateur, vérifiée (même durée, toutes les pistes, au moins 10 % plus petite), puis prend la place de l'original sous le même nom en .mp4 : Plex retrouve l'épisode.",
                    ph::CHECK_CIRCLE
                ),
                format!(
                    "{}  Les originaux ne sont pas supprimés : ils vont dans « {} », que Plex ignore. Relief proposera de le vider dans {} jours.",
                    ph::ARCHIVE,
                    kept.display(),
                    transcode::KEEP_DAYS
                ),
                format!(
                    "{}  Compte souvent plusieurs heures. L'ordinateur reste éveillé ; vous pouvez arrêter à tout moment et reprendre au prochain lancement.",
                    ph::CLOCK
                ),
            ] {
                ui.label(text(line, 12.5, Weight::Regular).color(p.muted));
            }
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ok = ui.add_enabled_ui(n > 0, |ui| primary_button(ui, "Lancer l'optimisation"));
                if ok.inner.clicked() {
                    start = true;
                }
                if secondary_button(ui, "", "Annuler").clicked() {
                    cancel = true;
                }
            });
        });
        if start {
            if let Some(pending) = self.pending_batch.take() {
                let encoder = match (pending.hardware, hw) {
                    (true, Some(name)) => Encoder::Hardware(name),
                    _ => Encoder::Software,
                };
                let videos = pending.chosen().map(|v| v.0.clone()).collect();
                self.start_batch(Queue {
                    root: pending.root,
                    encoder,
                    videos,
                });
            }
        } else if cancel || resp.should_close() {
            self.pending_batch = None;
        }
    }

    /// The end of a batch: what was optimised, what was left and why, where
    /// the originals are. Stays until closed.
    pub(super) fn batch_report_modal(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.batch_report else {
            return;
        };
        let p = palette(ctx);
        let mut close = false;
        let kept = r.root.join(transcode::QUARANTINE);
        let resp = egui::Modal::new(egui::Id::unique("batch-report")).show(ctx, |ui| {
            ui.set_width(560.0);
            let (glyph, color) = if r.done.is_empty() {
                (ph::WARNING, p.warn)
            } else {
                (ph::CHECK_CIRCLE, p.good)
            };
            widgets::dialog_header(ui, glyph, color, &r.title(), &r.subtitle());
            ui.add_space(10.0);
            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for (name, saved) in &r.done {
                    ui.horizontal(|ui| {
                        ui.label(text(ph::CHECK, 13.0, Weight::Regular).color(p.good));
                        ui.add(egui::Label::new(text(name, 12.5, Weight::Regular)).truncate());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                text(format!("−{}", util::size(*saved)), 12.5, Weight::Semibold)
                                    .color(p.good),
                            );
                        });
                    });
                }
                for (name, why) in &r.skipped {
                    ui.horizontal(|ui| {
                        ui.label(text(ph::MINUS_CIRCLE, 13.0, Weight::Regular).color(p.warn));
                        ui.add(
                            egui::Label::new(text(format!("{name} — {why}"), 12.5, Weight::Regular))
                                .wrap(),
                        );
                    });
                }
            });
            ui.add_space(10.0);
            if !r.done.is_empty() {
                ui.label(
                    text(
                        format!(
                            "{}  Les originaux sont dans « {} » jusqu'au {} : vérifiez les vidéos dans Plex, Relief proposera ensuite de libérer la place.",
                            ph::ARCHIVE,
                            kept.display(),
                            util::date(util::now() + transcode::KEEP_DAYS * 86_400)
                        ),
                        12.5,
                        Weight::Regular,
                    )
                    .color(p.muted),
                );
            }
            if r.left > 0 {
                ui.label(
                    text(
                        format!(
                            "{}  Les {} vidéo(s) restante(s) peuvent être reprises depuis les Suggestions.",
                            ph::PLAY,
                            r.left
                        ),
                        12.5,
                        Weight::Regular,
                    )
                    .color(p.muted),
                );
            }
            ui.add_space(14.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Fermer").clicked() {
                    close = true;
                }
                if !r.done.is_empty()
                    && secondary_button(ui, ph::FOLDER_OPEN, "Afficher les originaux").clicked()
                {
                    crate::fs::reveal(&kept);
                }
            });
        });
        if close || resp.should_close() {
            self.batch_report = None;
        }
    }

    /// Confirmation before deleting the originals kept aside for good.
    pub(super) fn purge_modal(&mut self, ctx: &egui::Context) {
        let Some(q) = &self.pending_purge else {
            return;
        };
        let p = palette(ctx);
        let spec = widgets::Confirm {
            id: "purge-modal",
            width: 520.0,
            glyph: ph::TRASH,
            color: p.danger,
            title: format!(
                "Supprimer définitivement {} original(aux) ?",
                util::count(q.files)
            ),
            subtitle: format!("{} libérés · sans retour possible", util::size(q.size)),
            action: "Supprimer définitivement",
            enabled: true,
        };
        let choice = widgets::confirm(ctx, &spec, |ui| {
            ui.label(
                text(
                    format!(
                        "{}  Les vidéos de « {} » ont été remplacées par leur version optimisée le {}. Un partage réseau n'a pas de corbeille : ces originaux seront effacés pour de bon.",
                        ph::WARNING,
                        q.path.display(),
                        util::date(q.since)
                    ),
                    12.5,
                    Weight::Regular,
                )
                .color(p.muted),
            );
        });
        match choice {
            widgets::Choice::Confirm => {
                if let Some(q) = self.pending_purge.take() {
                    self.mailbox.spawn("purge", move |mb| {
                        let failed = transcode::purge(&q);
                        mb.send(Msg::Purged(q, failed));
                    });
                }
            }
            widgets::Choice::Cancel => self.pending_purge = None,
            widgets::Choice::Pending => {}
        }
    }
}

fn running_card(ui: &mut Ui, b: &Batch) -> Option<BannerAction> {
    let p = palette(ui.ctx());
    let mut action = None;
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            badge_heading(
                ui,
                ph::FILM_STRIP,
                p.accent,
                36.0,
                text(
                    format!("Optimisation des vidéos · {}/{}", b.index + 1, b.total),
                    15.0,
                    Weight::Semibold,
                ),
                format!("En cours : {}", b.name),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary_button(ui, ph::STOP, "Arrêter maintenant").clicked() {
                    action = Some(BannerAction::StopNow);
                }
                let label = if b.stopping {
                    "Arrêt après celle-ci…"
                } else {
                    "Arrêter après celle-ci"
                };
                let after =
                    ui.add_enabled_ui(!b.stopping, |ui| secondary_button(ui, ph::PAUSE, label));
                if after.inner.clicked() {
                    action = Some(BannerAction::StopAfter);
                }
            });
        });
        ui.add_space(14.0);
        widgets::progress_track(ui, b.overall(), p.accent);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            caption(
                ui,
                format!(
                    "{:.0} % du lot · vidéo en cours {:.0} %",
                    b.overall() * 100.0,
                    b.fraction * 100.0
                ),
            );
        });
        ui.add_space(12.0);
        let rate = b.meter.rate();
        let processed = b.processed();
        let ratio =
            (processed > 0 && b.saved > 0).then(|| b.saved as f32 / processed as f32 * 100.0);
        ui.columns(4, |cols| {
            let eta = b.eta().map(|s| {
                let end = chrono::Local::now() + chrono::Duration::seconds(s as i64);
                (
                    super::meter::duration(s),
                    format!("fin vers {}", end.format("%H:%M")),
                )
            });
            let figures = [
                (
                    "Temps restant",
                    eta.as_ref()
                        .map_or_else(|| "estimation…".to_owned(), |e| e.0.clone()),
                    eta.map_or_else(
                        || "mesure du rythme".to_owned(),
                        |e| {
                            if b.stopping {
                                format!("{} · arrêt demandé", e.1)
                            } else {
                                e.1
                            }
                        },
                    ),
                ),
                (
                    "Débit",
                    rate.map_or_else(|| "…".to_owned(), super::meter::per_hour),
                    "de vidéos source".to_owned(),
                ),
                (
                    "Gagné",
                    util::size(b.saved),
                    format!("{} vidéo(s) remplacée(s)", b.done.len()),
                ),
                (
                    "Compression",
                    ratio.map_or_else(|| "…".to_owned(), |r| format!("−{r:.0} %")),
                    "de place économisée".to_owned(),
                ),
            ];
            for (col, (label, value, hint)) in cols.iter_mut().zip(figures) {
                col.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    caption(ui, label);
                    ui.label(text(value, 20.0, Weight::Semibold).color(p.text));
                    ui.label(text(hint, 11.5, Weight::Regular).color(p.faint));
                });
            }
        });
        if b.meter.trend.len() >= 2 {
            ui.add_space(10.0);
            caption(ui, "Débit au fil du temps");
            widgets::sparkline(ui, &b.meter.trend, 44.0, p.accent);
        }
    });
    action
}

fn resume_card(ui: &mut Ui, q: &Queue) -> Option<BannerAction> {
    let p = palette(ui.ctx());
    let mut action = None;
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            badge_heading(
                ui,
                ph::FILM_STRIP,
                p.warn,
                36.0,
                text(
                    format!(
                        "Optimisation interrompue : {} vidéo(s) restante(s)",
                        q.videos.len()
                    ),
                    15.0,
                    Weight::Semibold,
                ),
                q.root.display().to_string(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Reprendre").clicked() {
                    action = Some(BannerAction::Resume);
                }
                if secondary_button(ui, "", "Abandonner").clicked() {
                    action = Some(BannerAction::Forget);
                }
            });
        });
    });
    action
}

fn quarantine_card(ui: &mut Ui, q: &Quarantine, now: i64) -> Option<BannerAction> {
    let p = palette(ui.ctx());
    let due = q.due(now);
    let mut action = None;
    card(ui).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            icon_badge(ui, ph::ARCHIVE, if due { p.warn } else { p.muted }, 36.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let days = (now - q.since).max(0) / 86_400;
                ui.label(text(
                    format!(
                        "Originaux remplacés : {} ({} fichier(s), depuis {days} jour(s))",
                        util::size(q.size),
                        util::count(q.files)
                    ),
                    15.0,
                    Weight::Semibold,
                ));
                caption(
                    ui,
                    if due {
                        format!(
                            "Les {} jours sont passés : vérifiez les vidéos optimisées dans Plex, puis libérez la place. {}",
                            transcode::KEEP_DAYS,
                            q.path.display()
                        )
                    } else {
                        format!(
                            "Gardés le temps de vérifier les vidéos optimisées ; vidage proposé le {}. {}",
                            util::date(q.since + transcode::KEEP_DAYS * 86_400),
                            q.path.display()
                        )
                    },
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary_button(ui, ph::TRASH, "Vider…").clicked() {
                    action = Some(BannerAction::Purge(q.clone()));
                }
            });
        });
    });
    action
}
