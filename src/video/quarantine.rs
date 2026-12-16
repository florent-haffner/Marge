//! Originals replaced by an optimised video: set aside in a folder next to
//! their series, remembered, then deleted when the user says so.

use std::path::{Path, PathBuf};

use crate::i18n::tr;
use crate::{Error, Result};

/// Folder receiving the originals, at the root of the optimised folder.
pub const QUARANTINE: &str = "Originaux remplacés (Marge)";

/// Days before Marge offers to empty it.
pub const KEEP_DAYS: i64 = 30;

/// Lines of the `.plexignore` put in the originals folder: everything in it,
/// down to a few levels of sub-folders (series / season / file).
const PLEXIGNORE: &str = "*\n*/*\n*/*/*\n*/*/*/*\n*/*/*/*/*\n";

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
pub(super) fn put_in_place(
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

pub(super) fn record_quarantine(dir: &Path) {
    let Some(file) = registry() else { return };
    let known = std::fs::read_to_string(&file).unwrap_or_default();
    if parse_registry(&known).iter().any(|(_, p)| p == dir) {
        return;
    }
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let line = format!("{}\t{}\n", crate::system::now(), dir.display());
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
    fn the_registry_keeps_the_oldest_date() {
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
    fn a_failed_step_puts_the_original_back() {
        let dir = crate::system::fs::test_dir();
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
}
