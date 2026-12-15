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
//! 4. after [`KEEP_DAYS`], Marge offers to empty that folder, with
//!    confirmation (a network share has no trash).
//!
//! The queue is saved after each video, so an interrupted batch resumes at
//! next launch.

use crate::i18n::{tr, trf};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use crate::analysis::suggest::video::{self, Encoder, Probe};
use crate::{Error, Result};

/// Folder receiving the originals, at the root of the optimised folder.
pub const QUARANTINE: &str = "Originaux remplacés (Marge)";
/// Days before Marge offers to empty it.
pub const KEEP_DAYS: i64 = 30;
/// A result must be at least this much smaller than its original.
const MIN_GAIN: f64 = 0.10;

/// Lines of the `.plexignore` put in the originals folder: everything in it,
/// down to a few levels of sub-folders (series / season / file).
const PLEXIGNORE: &str = "*\n*/*\n*/*/*\n*/*/*/*\n*/*/*/*/*\n";

/// Local folder where videos are encoded before being copied back.
pub fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("marge-videos")
}

/// Videos waiting to be optimised, saved between launches.
#[derive(Debug, Clone, PartialEq)]
pub struct Queue {
    /// The folder the user chose: originals go into its [`QUARANTINE`].
    pub root: PathBuf,
    pub encoder: Encoder,
    pub videos: Vec<PathBuf>,
}

impl Queue {
    fn encode(&self) -> String {
        let encoder = match self.encoder {
            Encoder::Software => "logiciel",
            Encoder::Hardware(name) => name,
        };
        serde_json::json!({
            "root": self.root.to_string_lossy(),
            "encoder": encoder,
            "videos": self.videos.iter().map(|v| v.to_string_lossy().into_owned()).collect::<Vec<_>>(),
        })
        .to_string()
    }

    fn decode(s: &str) -> Option<Queue> {
        let v: serde_json::Value = serde_json::from_str(s).ok()?;
        let encoder = match v.get("encoder")?.as_str()? {
            "logiciel" => Encoder::Software,
            name => Encoder::Hardware(
                ["hevc_videotoolbox", "hevc_nvenc", "hevc_qsv"]
                    .into_iter()
                    .find(|n| *n == name)?,
            ),
        };
        Some(Queue {
            root: PathBuf::from(v.get("root")?.as_str()?),
            encoder,
            videos: v
                .get("videos")?
                .as_array()?
                .iter()
                .filter_map(|p| p.as_str().map(PathBuf::from))
                .collect(),
        })
    }
}

/// Where the interrupted batch is saved.
pub fn queue_file() -> Option<PathBuf> {
    Some(crate::system::places::log_dir()?.join("videos-en-attente.json"))
}

/// Saves the queue in `file`, or forgets it once empty.
pub fn save_queue(q: &Queue, file: &Path) {
    if q.videos.is_empty() {
        if crate::safety::own_state_file(file) || cfg!(test) {
            let _ = std::fs::remove_file(file);
        }
        return;
    }
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, q.encode());
}

/// The batch interrupted last time, if any.
pub fn saved_queue(file: &Path) -> Option<Queue> {
    Queue::decode(&std::fs::read_to_string(file).ok()?)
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
            name: crate::util::folder_name(&input),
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
    let source = video::probe(input).ok_or_else(|| fail(tr("ffprobe ne lit pas ce fichier")))?;
    if source.dolby_vision {
        return Err(fail(tr("Dolby Vision : laissé tel quel")));
    }
    let final_path = input.with_extension(video::output_ext(Some(&source)));
    if final_path != input && final_path.exists() {
        return Err(fail(&trf(
            "{} existe déjà",
            &[&crate::util::folder_name(&final_path)],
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
    let mut child = Command::new(video::tool("ffmpeg"))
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
        .args(video::ffmpeg_args(Some(source), encoder))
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
    let out = video::probe(encoded).ok_or_else(|| Error::Video(tr("résultat illisible").into()))?;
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
                &crate::util::size(out_size),
                &crate::util::size(source_size),
            ],
        ));
    }
    Ok(source_size - out_size)
}

/// Where the original of `input` is kept: same path below the quarantine
/// folder of `root`. `None` when `input` is not below `root`, or already in
/// the quarantine.
pub fn quarantine_path(root: &Path, input: &Path) -> Option<PathBuf> {
    let rel = input.strip_prefix(root).ok()?;
    if rel.as_os_str().is_empty() || in_quarantine(input) {
        return None;
    }
    Some(root.join(QUARANTINE).join(rel))
}

/// Whether a path lies in an originals folder (never optimised again).
pub fn in_quarantine(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str() == QUARANTINE)
}

/// Copies the result next to the original under a hidden name, moves the
/// original aside, then renames the copy. Undone if a step fails.
fn put_in_place(
    input: &Path,
    encoded: &Path,
    final_path: &Path,
    kept_at: &Path,
    root: &Path,
) -> Result<()> {
    let dir = input
        .parent()
        .ok_or_else(|| Error::Video(tr("dossier introuvable").into()))?;
    let name = final_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let part = dir.join(format!(".{name}.marge-part"));
    let copied = std::fs::copy(encoded, &part).map_err(|e| Error::io(&part, e));
    let expected = std::fs::metadata(encoded).map(|m| m.len()).ok();
    if copied.as_ref().ok() != expected.as_ref() {
        remove_part(&part);
        return Err(copied
            .err()
            .unwrap_or_else(|| Error::Video(tr("copie incomplète").into())));
    }
    let quarantine = root.join(QUARANTINE);
    let moved = kept_at
        .parent()
        .ok_or_else(|| Error::Video(tr("dossier introuvable").into()))
        .and_then(|p| std::fs::create_dir_all(p).map_err(|e| Error::io(p, e)))
        .and_then(|()| std::fs::rename(input, kept_at).map_err(|e| Error::io(input, e)));
    if let Err(e) = moved {
        remove_part(&part);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&part, final_path) {
        // Put the original back where it was.
        let _ = std::fs::rename(kept_at, input);
        remove_part(&part);
        return Err(Error::io(final_path, e));
    }
    let ignore = quarantine.join(".plexignore");
    if !ignore.exists() {
        let _ = std::fs::write(&ignore, PLEXIGNORE);
    }
    Ok(())
}

fn remove_part(path: &Path) {
    if crate::safety::own_video_part(path) {
        let _ = std::fs::remove_file(path);
    }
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

// Originals folders

/// An originals folder Marge filled.
#[derive(Debug, Clone, PartialEq)]
pub struct Quarantine {
    pub path: PathBuf,
    /// When the first original went in (Unix seconds).
    pub since: i64,
    pub size: u64,
    pub files: u64,
}

impl Quarantine {
    /// Whether the [`KEEP_DAYS`] are over.
    pub fn due(&self, now: i64) -> bool {
        now - self.since >= KEEP_DAYS * 86_400
    }
}

fn registry() -> Option<PathBuf> {
    Some(crate::system::places::log_dir()?.join("originaux-remplaces.txt"))
}

/// Lines `seconds<TAB>path`, oldest date kept per folder.
fn parse_registry(s: &str) -> Vec<(i64, PathBuf)> {
    let mut out: Vec<(i64, PathBuf)> = Vec::new();
    for line in s.lines() {
        let Some((t, p)) = line.split_once('\t') else {
            continue;
        };
        let Ok(t) = t.parse() else { continue };
        let p = PathBuf::from(p);
        match out.iter_mut().find(|(_, q)| *q == p) {
            Some(entry) => entry.0 = entry.0.min(t),
            None => out.push((t, p)),
        }
    }
    out
}

fn record_quarantine(dir: &Path) {
    let Some(file) = registry() else { return };
    let known = std::fs::read_to_string(&file).unwrap_or_default();
    if parse_registry(&known).iter().any(|(_, p)| p == dir) {
        return;
    }
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let line = format!("{}\t{}\n", crate::util::now(), dir.display());
    let _ = std::fs::write(&file, known + &line);
}

/// Originals folders still holding files, measured (slow on a NAS: call it
/// in the background).
pub fn quarantines() -> Vec<Quarantine> {
    let Some(file) = registry() else {
        return Vec::new();
    };
    parse_registry(&std::fs::read_to_string(file).unwrap_or_default())
        .into_iter()
        .filter_map(|(since, path)| {
            let (size, files) = crate::system::fs::dir_size(&path)?;
            // The .plexignore alone does not count.
            (files > 1).then_some(Quarantine {
                path,
                since,
                size,
                files: files - 1,
            })
        })
        .collect()
}

/// Deletes the originals for good (a network share has no trash), keeping
/// the folder and its `.plexignore`, and forgets the folder.
pub fn purge(q: &Quarantine) -> Vec<Error> {
    if !crate::safety::quarantine_purge_allowed(&q.path) {
        return vec![Error::Protected {
            path: q.path.clone(),
        }];
    }
    let mut failed = Vec::new();
    for e in std::fs::read_dir(&q.path).into_iter().flatten().flatten() {
        let p = e.path();
        if p.file_name().is_some_and(|n| n == ".plexignore") {
            continue;
        }
        let res = match e.file_type() {
            Ok(t) if t.is_dir() => std::fs::remove_dir_all(&p),
            _ => std::fs::remove_file(&p),
        };
        if let Err(err) = res {
            failed.push(Error::io(&p, err));
        }
    }
    if failed.is_empty()
        && let Some(file) = registry()
    {
        let kept: String = parse_registry(&std::fs::read_to_string(&file).unwrap_or_default())
            .into_iter()
            .filter(|(_, p)| *p != q.path)
            .map(|(t, p)| format!("{t}\t{}\n", p.display()))
            .collect();
        let _ = std::fs::write(&file, kept);
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn originals_keep_their_place_below_the_quarantine() {
        let root = Path::new("/Volumes/NAS/Séries");
        let ep = root.join("Show/Saison 1/Show - S01E02.mkv");
        assert_eq!(
            quarantine_path(root, &ep),
            Some(
                root.join(QUARANTINE)
                    .join("Show/Saison 1/Show - S01E02.mkv")
            )
        );
        assert!(quarantine_path(root, Path::new("/ailleurs/x.mkv")).is_none());
        assert!(
            quarantine_path(root, &root.join(QUARANTINE).join("a.mkv")).is_none(),
            "never twice"
        );
        assert!(quarantine_path(root, root).is_none());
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
    fn queues_and_registry_survive_a_restart() {
        let q = Queue {
            root: PathBuf::from("/Volumes/NAS/Séries"),
            encoder: Encoder::Hardware("hevc_videotoolbox"),
            videos: vec![PathBuf::from("/Volumes/NAS/Séries/a \"b\".mkv")],
        };
        assert_eq!(Queue::decode(&q.encode()), Some(q.clone()));
        let soft = Queue {
            encoder: Encoder::Software,
            ..q
        };
        assert_eq!(Queue::decode(&soft.encode()), Some(soft));
        assert!(Queue::decode(r#"{"root":"/","encoder":"rm -rf","videos":[]}"#).is_none());

        let reg = parse_registry("200\t/a\n100\t/a\nnope\n300\t/b\n");
        assert_eq!(
            reg,
            [(100, PathBuf::from("/a")), (300, PathBuf::from("/b"))]
        );
        let q = Quarantine {
            path: "/a".into(),
            since: 0,
            size: 0,
            files: 1,
        };
        assert!(!q.due(29 * 86_400) && q.due(30 * 86_400));
    }

    #[test]
    fn a_stopped_batch_keeps_its_queue() {
        let dir = crate::util::test_dir();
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

    #[test]
    fn a_failed_step_puts_the_original_back() {
        let dir = crate::util::test_dir();
        let root = dir.path();
        let show = root.join("Show");
        std::fs::create_dir_all(&show).unwrap();
        let input = show.join("ep.mkv");
        std::fs::write(&input, b"original").unwrap();
        let encoded = dir.path().join("encoded.mp4");
        std::fs::write(&encoded, b"small").unwrap();
        let kept = quarantine_path(root, &input).unwrap();

        // The final name is taken by a folder: the rename fails.
        let blocked = show.join("ep.mp4");
        std::fs::create_dir_all(blocked.join("x")).unwrap();
        assert!(put_in_place(&input, &encoded, &blocked, &kept, root).is_err());
        assert_eq!(std::fs::read(&input).unwrap(), b"original", "back in place");
        assert!(!show.join(".ep.mp4.marge-part").exists());

        std::fs::remove_dir_all(&blocked).unwrap();
        put_in_place(&input, &encoded, &blocked, &kept, root).expect("replaced");
        assert_eq!(std::fs::read(&blocked).unwrap(), b"small");
        assert_eq!(std::fs::read(&kept).unwrap(), b"original");
        assert!(!input.exists());
        let ignore = std::fs::read_to_string(root.join(QUARANTINE).join(".plexignore")).unwrap();
        assert!(ignore.starts_with("*\n"));
    }

    /// A small series encoded for real, in software then with the graphics
    /// chip: `cargo test real_batch -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs ffmpeg, takes a minute"]
    fn real_batch() {
        let dir = crate::util::test_dir();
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
        encoders.extend(video::hardware_encoder().map(Encoder::Hardware));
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
                let out = video::probe(&r.output).unwrap();
                assert_eq!((out.codec.as_str(), out.audio.len()), ("hevc", 1));
                println!(
                    "{} : {} gagnés",
                    r.output.display(),
                    crate::util::size(r.saved)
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
