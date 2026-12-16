//! Old temporary files: what can go from the user's temporary folder.
//!
//! Running programs work in there, so unlike a cache the folder is never
//! emptied wholesale. Each first-level entry is judged as a whole by
//! [`removable`]: one recent, foreign or precious file inside keeps all of it.
//! Kept in particular: anything that looks like an extension (browser or
//! editor package, unpacked or not), on every platform.

use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::{Error, safety};

/// Nothing used within this delay is touched.
pub const KEEP_DAYS: u64 = 7;

/// A first-level entry that can go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub size: u64,
    pub files: u64,
}

/// The temporary folders of this user that exist on this computer.
pub fn roots() -> Vec<PathBuf> {
    let candidates = if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| Some(crate::system::places::home()?.join("AppData").join("Local")));
        local.map(|l| l.join("Temp")).into_iter().collect()
    } else if cfg!(target_os = "macos") {
        // $TMPDIR, behind the /var → /private/var link.
        fs::canonicalize(std::env::temp_dir()).into_iter().collect()
    } else {
        vec![PathBuf::from("/tmp"), PathBuf::from("/var/tmp")]
    };
    candidates
        .into_iter()
        .filter(|p: &PathBuf| p.is_dir() && safety::temp_root_allowed(p))
        .collect()
}

/// First-level entries of `root` that can go at `now`. `None` when the folder
/// cannot be read.
pub fn removable(root: &Path, now: SystemTime) -> Option<Vec<Entry>> {
    Some(
        fs::read_dir(root)
            .ok()?
            .flatten()
            .filter_map(|e| judge(&e.path(), now))
            .collect(),
    )
}

/// Deletes what is removable in `root`, judged again right now. First-level
/// folders are emptied but kept: a running program may expect its own.
pub fn empty(root: &Path) -> Vec<Error> {
    if !safety::temp_root_allowed(root) {
        return vec![Error::Protected {
            path: root.to_path_buf(),
        }];
    }
    empty_at(root, SystemTime::now())
}

fn empty_at(root: &Path, now: SystemTime) -> Vec<Error> {
    let mut failed = Vec::new();
    let entries = match fs::read_dir(root) {
        Ok(rd) => rd.flatten().filter_map(|e| judge(&e.path(), now)),
        Err(e) => return vec![Error::io(root, e)],
    };
    for entry in entries {
        let doomed: Vec<PathBuf> = if entry.path.is_dir() {
            match fs::read_dir(&entry.path) {
                Ok(rd) => rd.flatten().map(|e| e.path()).collect(),
                Err(e) => {
                    failed.push(Error::io(&entry.path, e));
                    continue;
                }
            }
        } else {
            vec![entry.path]
        };
        for p in doomed {
            let res = match p.symlink_metadata() {
                Ok(m) if m.is_dir() => fs::remove_dir_all(&p),
                Ok(_) => fs::remove_file(&p),
                Err(e) => Err(e),
            };
            match res {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    failed.push(Error::io(&p, e));
                }
                _ => {}
            }
        }
    }
    failed
}

/// The entry when everything in it can go, `None` at the first doubt.
fn judge(path: &Path, now: SystemTime) -> Option<Entry> {
    // A link could lead anywhere: first-level ones are left alone.
    let top = path.symlink_metadata().ok()?;
    if top.file_type().is_symlink() {
        return None;
    }
    let links = crate::system::fs::HardLinks::default();
    let (mut size, mut files) = (0, 0);
    let mut stack = vec![(path.to_path_buf(), top)];
    while let Some((p, md)) = stack.pop() {
        if !own(&md) || !old(&p, &md, now) || safety::temp_item_kept(&p) {
            return None;
        }
        let kind = md.file_type();
        if kind.is_dir() {
            for e in fs::read_dir(&p).ok()? {
                let e = e.ok()?;
                // `DirEntry::metadata` does not follow links.
                stack.push((e.path(), e.metadata().ok()?));
            }
        } else if kind.is_file() {
            size += links.size(&md);
            files += 1;
        } else if !kind.is_symlink() {
            // Socket, pipe…: a program listens there.
            return None;
        }
    }
    // Empty files and folders free nothing and are often markers.
    (size > 0).then(|| Entry {
        path: path.to_path_buf(),
        size,
        files,
    })
}

/// Not used for [`KEEP_DAYS`]. An unpacked archive keeps old modification
/// dates: the creation, change and access dates count as well.
fn old(path: &Path, md: &Metadata, now: SystemTime) -> bool {
    let mut dates: Vec<SystemTime> = [md.modified(), md.created()]
        .into_iter()
        .flatten()
        .collect();
    // Measuring a folder counts as an access, and so does reading a manifest
    // to recognise an extension: meaningless there.
    let manifest = path.file_name().is_some_and(|n| n == "manifest.json");
    if !md.is_dir() && !manifest {
        dates.extend(md.accessed());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let changed = u64::try_from(md.ctime()).ok();
        dates.extend(changed.map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(s)));
    }
    let keep = Duration::from_secs(KEEP_DAYS * 86_400);
    dates
        .into_iter()
        .max()
        .is_some_and(|t| now.duration_since(t).is_ok_and(|age| age > keep))
}

/// Does this belong to the user? Others share `/tmp` on Linux.
#[cfg(unix)]
fn own(md: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    crate::system::places::home()
        .and_then(|h| fs::metadata(h).ok())
        .is_some_and(|h| h.uid() == md.uid())
}

#[cfg(not(unix))]
fn own(_: &Metadata) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_days(days: u64) -> SystemTime {
        SystemTime::now() + Duration::from_secs(days * 86_400)
    }

    fn put(root: &Path, rel: &str, content: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }

    fn names(root: &Path, now: SystemTime) -> Vec<String> {
        let mut out: Vec<String> = removable(root, now)
            .unwrap()
            .iter()
            .map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        out.sort();
        out
    }

    #[test]
    fn only_what_has_not_been_used_for_a_week() {
        let dir = crate::system::fs::test_dir();
        put(dir.path(), "old.bin", "x");
        put(dir.path(), "work/a/b.o", "xy");
        put(dir.path(), "marker", "");
        fs::create_dir(dir.path().join("empty")).unwrap();
        assert!(names(dir.path(), in_days(0)).is_empty());
        assert!(names(dir.path(), in_days(KEEP_DAYS - 1)).is_empty());
        assert_eq!(names(dir.path(), in_days(8)), ["old.bin", "work"]);
    }

    #[test]
    fn one_recent_file_keeps_the_whole_folder() {
        let dir = crate::system::fs::test_dir();
        put(dir.path(), "work/old", "x");
        put(dir.path(), "work/new", "x");
        // In a week, but `new` was used in between.
        let new = fs::File::options()
            .write(true)
            .open(dir.path().join("work/new"))
            .unwrap();
        new.set_modified(in_days(5)).unwrap();
        assert!(names(dir.path(), in_days(8)).is_empty());
    }

    #[test]
    fn extensions_are_never_touched() {
        let dir = crate::system::fs::test_dir();
        put(dir.path(), "ublock.crx", "x");
        put(dir.path(), "Addon.XPI", "x");
        put(dir.path(), "rust-analyzer.vsix", "x");
        put(dir.path(), "dl/pack/addon.xpi", "x");
        put(dir.path(), "scoped_dir1/Extensions/abc/main.js", "x");
        put(
            dir.path(),
            "scoped_dir2/abc/manifest.json",
            r#"{"manifest_version": 3}"#,
        );
        // A manifest that is not an extension's.
        put(dir.path(), "web/manifest.json", r#"{"name": "site"}"#);
        assert_eq!(names(dir.path(), in_days(30)), ["web"]);

        assert!(empty_at(dir.path(), in_days(30)).is_empty());
        for kept in [
            "ublock.crx",
            "Addon.XPI",
            "rust-analyzer.vsix",
            "dl/pack/addon.xpi",
            "scoped_dir1/Extensions/abc/main.js",
            "scoped_dir2/abc/manifest.json",
        ] {
            assert!(dir.path().join(kept).exists(), "{kept}");
        }
        assert!(!dir.path().join("web/manifest.json").exists());
    }

    #[test]
    fn first_level_folders_are_emptied_but_kept() {
        let dir = crate::system::fs::test_dir();
        put(dir.path(), "file", "x");
        put(dir.path(), "work/a/b", "x");
        put(dir.path(), "busy/server.lock", "1");
        put(dir.path(), "com.apple.agent/data", "x");
        assert!(empty_at(dir.path(), in_days(30)).is_empty());
        assert!(!dir.path().join("file").exists());
        assert!(dir.path().join("work").is_dir());
        assert!(!dir.path().join("work/a").exists());
        assert!(dir.path().join("busy/server.lock").exists());
        assert!(dir.path().join("com.apple.agent/data").exists());
    }

    #[cfg(unix)]
    #[test]
    fn links_are_never_followed_and_sockets_keep_their_folder() {
        let dir = crate::system::fs::test_dir();
        let outside = crate::system::fs::test_dir();
        put(outside.path(), "precious", "x");
        let root = dir.path().join("t");
        put(&root, "work/file", "x");
        std::os::unix::fs::symlink(outside.path(), root.join("work/link")).unwrap();
        std::os::unix::fs::symlink(outside.path(), root.join("link")).unwrap();
        assert_eq!(names(&root, in_days(30)), ["work"]);
        assert!(empty_at(&root, in_days(30)).is_empty());
        assert!(outside.path().join("precious").exists());
        assert!(root.join("link").symlink_metadata().is_ok());

        // Socket paths are limited to about 100 characters: a short folder.
        let short = tempfile::tempdir().expect("temporary folder");
        put(short.path(), "w/file", "x");
        let _s = std::os::unix::net::UnixListener::bind(short.path().join("w/s")).unwrap();
        assert!(names(short.path(), in_days(30)).is_empty());
    }

    #[test]
    fn refuses_any_other_folder() {
        let dir = crate::system::fs::test_dir();
        put(dir.path(), "file", "x");
        assert!(matches!(
            empty(dir.path()).as_slice(),
            [Error::Protected { .. }]
        ));
        assert!(dir.path().join("file").exists());
    }
}
