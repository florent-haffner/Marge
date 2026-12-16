//! Batch video optimisation: re-encodes a list of videos one after the other
//! on this computer, then puts each result in place of its original.
//!
//! Made for libraries on a NAS (series indexed by Plex), so nothing half done
//! ever reaches the library:
//!
//! 1. the video is encoded into a local temporary folder;
//! 2. the result is checked: same length, every audio and subtitle track,
//!    and at least 10 % smaller; otherwise it is thrown away;
//! 3. it is copied next to the original under a hidden name, the original is
//!    moved into `Originaux remplacés (Marge)` at the root of the chosen
//!    folder (with a `.plexignore`, so Plex does not index it), and the copy
//!    takes the original's name (`.mp4`): Plex sees the same episode;
//! 4. after [`KEEP_DAYS`](super::KEEP_DAYS), Marge offers to empty that folder, with
//!    confirmation (a network share has no trash).
//!
//! The queue is saved after each video, so an interrupted batch resumes at
//! next launch.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use super::encoding::{Encoder, ffmpeg_args, output_ext};
use super::probe::{Probe, probe, tool};
use super::quarantine::{QUARANTINE, put_in_place, quarantine_path, record_quarantine};
use super::queue::{Queue, save_queue};
use crate::i18n::{tr, trf};
use crate::{Error, Result};

/// A result must be at least this much smaller than its original.
const MIN_GAIN: f64 = 0.10;

/// Local folder where videos are encoded before being copied back.
pub fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("marge-videos")
}

/// Lets the interface stop a running batch.
#[derive(Debug, Default)]
pub struct Control {
    stop: AtomicU8,
    /// Process id of the running ffmpeg, 0 when none.
    pid: AtomicU32,
}

const RUN: u8 = 0;

const STOP_AFTER: u8 = 1;

const STOP_NOW: u8 = 2;

impl Control {
    /// Finish the current video, then stop.
    pub fn stop_after_current(&self) {
        let _ = self
            .stop
            .compare_exchange(RUN, STOP_AFTER, Ordering::SeqCst, Ordering::SeqCst);
    }

    /// Abandon the current video (its partial file is thrown away) and stop.
    /// Also called when the window closes.
    pub fn stop_now(&self) {
        self.stop.store(STOP_NOW, Ordering::SeqCst);
        let pid = self.pid.load(Ordering::SeqCst);
        if pid != 0 {
            kill(pid);
        }
    }

    fn stopping(&self) -> bool {
        self.stop.load(Ordering::SeqCst) != RUN
    }
}

/// Ends Marge's own ffmpeg process.
fn kill(pid: u32) {
    let pid = pid.to_string();
    let _ = if cfg!(windows) {
        Command::new("taskkill").args(["/PID", &pid, "/F"]).output()
    } else {
        Command::new("kill").arg(&pid).output()
    };
}

/// What the batch reports as it goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Video `index` (0-based) of `total` starts.
    Started {
        index: usize,
        total: usize,
        name: String,
    },
    /// Share of the current video encoded, 0 to 1.
    Progress(f32),
    /// The video was replaced, or left as it was with the reason.
    Done(std::result::Result<Replaced, (PathBuf, String)>),
    /// The batch is over; the videos not processed (stop requested).
    Finished(Vec<PathBuf>),
}

/// A video put in place of its original.
#[derive(Debug, Clone, PartialEq)]
pub struct Replaced {
    pub original: PathBuf,
    /// Where the original went, in the quarantine folder.
    pub kept_at: PathBuf,
    /// The optimised file.
    pub output: PathBuf,
    /// Bytes saved.
    pub saved: u64,
}

/// Runs the queue, saving it in `store` after each video. Blocks until done
/// or stopped.
pub fn run(
    mut queue: Queue,
    store: Option<&Path>,
    control: &Control,
    on_event: &mut dyn FnMut(Event),
) {
    let save = |q: &Queue| {
        if let Some(file) = store {
            save_queue(q, file);
        }
    };
    clean_temp();
    let total = queue.videos.len();
    let mut index = 0;
    while !queue.videos.is_empty() && !control.stopping() {
        let input = queue.videos[0].clone();
        on_event(Event::Started {
            index,
            total,
            name: crate::system::fs::folder_name(&input),
        });
        let outcome = optimise(&input, &queue.root, queue.encoder, control, &mut |f| {
            on_event(Event::Progress(f))
        });
        let stopped_now = control.stop.load(Ordering::SeqCst) == STOP_NOW;
        if stopped_now && outcome.is_err() {
            // Abandoned midway: it stays in the queue for next time.
            break;
        }
        queue.videos.remove(0);
        save(&queue);
        on_event(Event::Done(outcome.map_err(|e| (input, e.to_string()))));
        index += 1;
    }
    save(&queue);
    on_event(Event::Finished(queue.videos));
}

/// Encodes one video and puts it in place of the original.
pub fn optimise(
    input: &Path,
    root: &Path,
    encoder: Encoder,
    control: &Control,
    progress: &mut dyn FnMut(f32),
) -> Result<Replaced> {
    let fail = |msg: &str| Error::Video(msg.to_owned());
    if crate::safety::protected(input).is_some() {
        return Err(Error::Protected {
            path: input.to_path_buf(),
        });
    }
    let source = probe(input).ok_or_else(|| fail(tr("ffprobe ne lit pas ce fichier")))?;
    if source.dolby_vision {
        return Err(fail(tr("Dolby Vision : laissé tel quel")));
    }
    let final_path = input.with_extension(output_ext(Some(&source)));
    if final_path != input && final_path.exists() {
        return Err(fail(&trf(
            "{} existe déjà",
            &[&crate::system::fs::folder_name(&final_path)],
        )));
    }
    let kept_at = quarantine_path(root, input).ok_or_else(|| fail(tr("hors du dossier choisi")))?;

    let temp = temp_dir();
    std::fs::create_dir_all(&temp).map_err(|e| Error::io(&temp, e))?;
    let encoded = temp.join(format!(
        "{}.{}",
        std::process::id(),
        final_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    ));
    let result = encode(input, &encoded, &source, encoder, control, progress)
        .and_then(|()| check(input, &source, &encoded))
        .and_then(|saved| {
            put_in_place(input, &encoded, &final_path, &kept_at, root).map(|()| saved)
        });
    remove_temp(&encoded);
    let saved = result?;
    record_quarantine(&root.join(QUARANTINE));
    Ok(Replaced {
        original: input.to_path_buf(),
        kept_at,
        output: final_path,
        saved,
    })
}

/// Runs ffmpeg, reporting its progress, until done or stopped.
fn encode(
    input: &Path,
    out: &Path,
    source: &Probe,
    encoder: Encoder,
    control: &Control,
    progress: &mut dyn FnMut(f32),
) -> Result<()> {
    let mut child = Command::new(tool("ffmpeg"))
        .args([
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "error",
            "-nostats",
            "-progress",
            "pipe:1",
            "-y",
            "-i",
        ])
        .arg(input)
        .args(ffmpeg_args(Some(source), encoder))
        .arg(out)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Video(trf("ffmpeg introuvable : {}", &[&e])))?;
    control.pid.store(child.id(), Ordering::SeqCst);
    keep_awake(child.id());
    // Errors are short with `-loglevel error`; read them aside so a full pipe
    // never blocks ffmpeg.
    let stderr = child.stderr.take().map(|e| {
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = std::io::Read::read_to_string(&mut BufReader::new(e), &mut s);
            s
        })
    });
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout)
            .lines()
            .map_while(std::result::Result::ok)
        {
            if let Some(f) = progress_of(&line, source.duration) {
                progress(f);
            }
        }
    }
    let status = child.wait().map_err(|e| Error::Video(e.to_string()))?;
    control.pid.store(0, Ordering::SeqCst);
    let errors = stderr.and_then(|t| t.join().ok()).unwrap_or_default();
    if control.stop.load(Ordering::SeqCst) == STOP_NOW {
        return Err(Error::Video(tr("arrêté").into()));
    }
    if !status.success() {
        let last = errors
            .lines()
            .last()
            .unwrap_or(tr("échec de l'encodage"))
            .to_owned();
        return Err(Error::Video(format!("ffmpeg : {last}")));
    }
    Ok(())
}

/// Share done, from a `-progress` line (`out_time_us=…`).
pub fn progress_of(line: &str, duration: f64) -> Option<f32> {
    let us: f64 = line.strip_prefix("out_time_us=")?.trim().parse().ok()?;
    (duration > 0.0).then(|| (us / 1e6 / duration).clamp(0.0, 1.0) as f32)
}

/// Keeps the computer awake while ffmpeg runs (macOS: `caffeinate` ends by
/// itself with the process).
fn keep_awake(pid: u32) {
    if cfg!(target_os = "macos") {
        let _ = Command::new("caffeinate")
            .args(["-i", "-w", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

/// Checks the encoded file against its source; returns the bytes saved.
fn check(input: &Path, source: &Probe, encoded: &Path) -> Result<u64> {
    let out = probe(encoded).ok_or_else(|| Error::Video(tr("résultat illisible").into()))?;
    let size = |p: &Path| {
        std::fs::metadata(p)
            .map(|m| m.len())
            .map_err(|e| Error::io(p, e))
    };
    verify(source, &out, size(input)?, size(encoded)?).map_err(Error::Video)
}

/// The rules a result must meet to replace its original.
pub fn verify(
    source: &Probe,
    out: &Probe,
    source_size: u64,
    out_size: u64,
) -> std::result::Result<u64, String> {
    if out.codec != "hevc" {
        return Err(trf("codec inattendu : {}", &[&out.codec]));
    }
    let tolerance = (source.duration * 0.005).max(1.0);
    if source.duration > 0.0 && (out.duration - source.duration).abs() > tolerance {
        return Err(trf(
            "durée différente ({} s au lieu de {} s)",
            &[
                &format!("{:.0}", out.duration),
                &format!("{:.0}", source.duration),
            ],
        ));
    }
    if out.audio.len() != source.audio.len() {
        return Err(trf(
            "{} piste(s) audio au lieu de {}",
            &[&out.audio.len(), &source.audio.len()],
        ));
    }
    if out.subtitles.len() != source.subtitles.len() {
        return Err(trf(
            "{} sous-titre(s) au lieu de {}",
            &[&out.subtitles.len(), &source.subtitles.len()],
        ));
    }
    if out_size as f64 > source_size as f64 * (1.0 - MIN_GAIN) {
        return Err(trf(
            "gain trop faible ({} au lieu de {}) : original gardé",
            &[
                &crate::format::size(out_size),
                &crate::format::size(source_size),
            ],
        ));
    }
    Ok(source_size - out_size)
}

fn remove_temp(path: &Path) {
    if crate::safety::own_video_temp(path) {
        let _ = std::fs::remove_file(path);
    }
}

/// Removes what an interrupted run left in the temporary folder.
pub fn clean_temp() {
    for e in std::fs::read_dir(temp_dir())
        .into_iter()
        .flatten()
        .flatten()
    {
        remove_temp(&e.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::{hardware_encoder, purge, quarantines, saved_queue};

    fn probe(duration: f64, audio: usize, subs: usize) -> Probe {
        Probe {
            codec: "hevc".into(),
            duration,
            audio: vec![("aac".into(), 2); audio],
            subtitles: vec!["mov_text".into(); subs],
            ..Probe::default()
        }
    }

    #[test]
    fn results_are_checked_before_replacing() {
        let src = Probe {
            codec: "h264".into(),
            ..probe(2_700.0, 2, 1)
        };
        assert_eq!(verify(&src, &probe(2_700.4, 2, 1), 1000, 600), Ok(400));
        assert!(
            verify(&src, &probe(2_650.0, 2, 1), 1000, 600).is_err(),
            "cut short"
        );
        assert!(
            verify(&src, &probe(2_700.0, 1, 1), 1000, 600).is_err(),
            "audio lost"
        );
        assert!(
            verify(&src, &probe(2_700.0, 2, 0), 1000, 600).is_err(),
            "subtitles lost"
        );
        assert!(
            verify(&src, &probe(2_700.0, 2, 1), 1000, 950).is_err(),
            "not worth it"
        );
        let h264 = Probe {
            codec: "h264".into(),
            ..probe(2_700.0, 2, 1)
        };
        assert!(verify(&src, &h264, 1000, 600).is_err());
    }

    #[test]
    fn progress_lines_are_read() {
        assert_eq!(progress_of("out_time_us=30000000", 60.0), Some(0.5));
        assert_eq!(progress_of("out_time_us=90000000", 60.0), Some(1.0));
        assert_eq!(progress_of("frame=12", 60.0), None);
        assert_eq!(progress_of("out_time_us=N/A", 60.0), None);
        assert_eq!(progress_of("out_time_us=1", 0.0), None);
    }

    #[test]
    fn a_stopped_batch_keeps_its_queue() {
        let dir = crate::system::fs::test_dir();
        let file = dir.path().join("queue.json");
        let queue = Queue {
            root: dir.path().to_path_buf(),
            encoder: Encoder::Software,
            videos: vec![dir.path().join("a.mkv"), dir.path().join("b.mkv")],
        };
        let control = Control::default();
        control.stop_after_current();
        let mut events = Vec::new();
        run(queue.clone(), Some(&file), &control, &mut |e| {
            events.push(e)
        });
        assert_eq!(events, [Event::Finished(queue.videos.clone())]);
        assert_eq!(saved_queue(&file), Some(queue.clone()));
        save_queue(
            &Queue {
                videos: Vec::new(),
                ..queue
            },
            &file,
        );
        assert!(!file.exists(), "forgotten once empty");
    }

    /// A small series encoded for real, in software then with the graphics
    /// chip: `cargo test real_batch -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs ffmpeg, takes a minute"]
    fn real_batch() {
        let dir = crate::system::fs::test_dir();
        let root = dir.path().join("Séries");
        let season = root.join("Show/Saison 1");
        std::fs::create_dir_all(&season).unwrap();
        let make = |name: &str, codec: &str| {
            let ok = Command::new("ffmpeg")
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=1280x720:rate=25",
                ])
                .args([
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=sample_rate=48000",
                    "-t",
                    "3",
                    "-c:v",
                    codec,
                    "-b:v",
                    "20M",
                    "-c:a",
                    "aac",
                ])
                .arg(season.join(name))
                .status()
                .is_ok_and(|s| s.success());
            assert!(ok, "{name}");
        };
        make("Show - S01E01.mkv", "libx264");
        make("Show - S01E02.mp4", "mpeg4");
        let mut encoders = vec![Encoder::Software];
        encoders.extend(hardware_encoder().map(Encoder::Hardware));
        for (i, encoder) in encoders.into_iter().enumerate() {
            if i > 0 {
                // Put the originals back for the next encoder.
                for name in ["Show - S01E01.mkv", "Show - S01E02.mp4"] {
                    let _ = std::fs::remove_file(season.join(name).with_extension("mp4"));
                    std::fs::rename(
                        root.join(QUARANTINE).join("Show/Saison 1").join(name),
                        season.join(name),
                    )
                    .unwrap();
                }
            }
            let queue = Queue {
                root: root.clone(),
                encoder,
                videos: vec![
                    season.join("Show - S01E01.mkv"),
                    season.join("Show - S01E02.mp4"),
                ],
            };
            let mut events = Vec::new();
            run(queue, None, &Control::default(), &mut |e| {
                if !matches!(e, Event::Progress(_)) {
                    events.push(e);
                }
            });
            println!("{encoder:?}: {events:#?}");
            let done: Vec<&Replaced> = events
                .iter()
                .filter_map(|e| match e {
                    Event::Done(Ok(r)) => Some(r),
                    _ => None,
                })
                .collect();
            assert_eq!(done.len(), 2, "{events:?}");
            for r in done {
                assert!(r.output.exists() && r.kept_at.exists());
                assert_eq!(r.output.extension().unwrap(), "mp4");
                let out = crate::video::probe(&r.output).unwrap();
                assert_eq!((out.codec.as_str(), out.audio.len()), ("hevc", 1));
                println!(
                    "{} : {} gagnés",
                    r.output.display(),
                    crate::format::size(r.saved)
                );
            }
            assert!(!season.join("Show - S01E01.mkv").exists(), "original moved");
            assert!(root.join(QUARANTINE).join(".plexignore").exists());
            assert_eq!(
                std::fs::read_dir(temp_dir())
                    .map(|d| d.count())
                    .unwrap_or(0),
                0,
                "temp cleaned"
            );
        }
        let q = quarantines()
            .into_iter()
            .find(|q| q.path == root.join(QUARANTINE))
            .expect("recorded");
        assert_eq!(q.files, 2);
        assert!(purge(&q).is_empty());
        assert!(quarantines().iter().all(|x| x.path != q.path), "forgotten");
        assert!(root.join(QUARANTINE).join(".plexignore").exists());
    }
}
