//! File system helpers shared by the scanner, the cleaners and the UI:
//! directory sizes, moving to the trash, revealing and opening files, resolved
//! paths and folder names.

use crate::i18n::tr;
use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::Error;

/// Bytes a file really takes on disk.
///
/// The apparent length overstates sparse files: a virtual machine disk such as
/// Docker's `Docker.raw` announces 1.8 TB while only its 50 GB written are
/// stored. The allocated blocks tell the truth there; taking the smaller of
/// the two keeps small files at their exact length rather than a whole block.
/// No allocated block at all is not trusted (some network file systems never
/// report them): the length is kept. Windows reports no allocation through
/// `std`, so the length is used there.
pub fn disk_usage(md: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let allocated = md.blocks().saturating_mul(512);
        if allocated > 0 {
            return md.len().min(allocated);
        }
    }
    md.len()
}

/// Files with several hard links already counted, so that data reachable
/// through several paths is counted once (Docker's model store links every
/// blob twice, for instance). Thread-safe: the scanner shares one set.
/// Outside Unix, `std` exposes no inode number: the set stays unused there.
#[derive(Debug, Default)]
#[cfg_attr(not(unix), allow(dead_code))]
pub struct HardLinks(Mutex<HashSet<(u64, u64)>>);

impl HardLinks {
    /// Size to count for this file: its [`disk_usage`] the first time its data
    /// is met, 0 for every other link to it.
    pub fn size(&self, md: &Metadata) -> u64 {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if md.nlink() > 1 {
                let first = self
                    .0
                    .lock()
                    .map(|mut seen| seen.insert((md.dev(), md.ino())))
                    .unwrap_or(true);
                if !first {
                    return 0;
                }
            }
        }
        disk_usage(md)
    }
}

/// Disk usage and file count of a directory tree (symlinks not followed,
/// hard links counted once). Returns `None` when the root cannot be read.
pub fn dir_size(path: &Path) -> Option<(u64, u64)> {
    let rd = fs::read_dir(path).ok()?;
    let links = HardLinks::default();
    let (mut size, mut files) = (0u64, 0u64);
    let mut stack: Vec<fs::ReadDir> = vec![rd];
    while let Some(rd) = stack.last_mut() {
        match rd.next() {
            None => {
                stack.pop();
            }
            Some(Ok(e)) => {
                let Ok(md) = e.metadata() else { continue };
                if md.is_dir() {
                    if let Ok(sub) = fs::read_dir(e.path()) {
                        stack.push(sub);
                    }
                } else if md.is_file() {
                    size += links.size(&md);
                    files += 1;
                }
            }
            Some(Err(_)) => {}
        }
    }
    Some((size, files))
}

/// Write a generated shell script, executable on Unix.
/// Writes `content` to a new file in `dir` named `{stem}.{ext}`, or
/// `{stem} (2).{ext}`, `(3)`… when the name is taken: never over an existing
/// file. Creates `dir` if needed.
pub fn write_new(dir: &Path, stem: &str, ext: &str, content: &str) -> crate::Result<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(dir).map_err(|e| crate::Error::io(dir, e))?;
    for n in 1..10_000 {
        let path = dir.join(if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({n}).{ext}")
        });
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                f.write_all(content.as_bytes())
                    .map_err(|e| crate::Error::io(&path, e))?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(crate::Error::io(&path, e)),
        }
    }
    Err(crate::Error::io(
        dir,
        std::io::Error::other(tr("trop de fichiers portant ce nom")),
    ))
}

pub fn write_script(path: &Path, content: &str) -> crate::Result<()> {
    fs::write(path, content).map_err(|e| Error::io(path, e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))
            .map_err(|e| Error::io(path, e))?;
    }
    Ok(())
}

/// Result of moving paths to the trash.
#[derive(Debug, Default)]
pub struct TrashOutcome {
    pub removed: Vec<PathBuf>,
    pub failed: Vec<Error>,
}

impl TrashOutcome {
    pub fn extend(&mut self, other: TrashOutcome) {
        self.removed.extend(other.removed);
        self.failed.extend(other.failed);
    }
}

/// Move each path to the system trash, if `allowed` accepts it.
///
/// This is the only place where Marge moves user files to the trash: every
/// caller passes the safety rule that applies to it.
pub fn trash_all<'a>(
    paths: impl IntoIterator<Item = &'a Path>,
    allowed: impl Fn(&Path) -> bool,
) -> TrashOutcome {
    let mut out = TrashOutcome::default();
    for p in paths {
        if !allowed(p) {
            out.failed.push(Error::Protected {
                path: p.to_path_buf(),
            });
            continue;
        }
        match trash::delete(p) {
            Ok(()) => out.removed.push(p.to_path_buf()),
            Err(source) => out.failed.push(Error::Trash {
                path: p.to_path_buf(),
                source,
            }),
        }
    }
    out
}

/// Show a file in Finder / Explorer / the default file manager.
pub fn reveal(path: &Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer")
        .arg(format!("/select,{}", path.display()))
        .spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let _ = open::that_detached(target);
    }
}

pub fn open(path: &Path) {
    let _ = open::that_detached(path);
}

/// Last component of a path, or the whole path for a root such as `/`.
pub fn folder_name(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}

/// The absolute, resolved form of `path`, without the `\\?\` prefix that
/// Windows adds: `C:\Users\…` rather than `\\?\C:\Users\…`, so that paths
/// compare, display and pass the safety rules like the ones users type.
pub fn canonical(path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let c = path.canonicalize()?;
    Ok(if cfg!(windows) { strip_verbatim(c) } else { c })
}

/// `\\?\C:\x` → `C:\x`, `\\?\UNC\server\share` → `\\server\share`.
pub(crate) fn strip_verbatim(p: std::path::PathBuf) -> std::path::PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}").into();
    }
    match s.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.into(),
        _ => p,
    }
}

/// Temporary directory for tests, inside the project when it lies in the
/// user's home (where Marge is allowed to delete), in the home otherwise
/// (a CI checkout on another drive).
#[cfg(test)]
pub fn test_dir() -> tempfile::TempDir {
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let base = match crate::system::places::home() {
        Some(h) if !project.starts_with(&h) => h.join("marge-test-tmp"),
        _ => project.join("target/test-tmp"),
    };
    std::fs::create_dir_all(&base).unwrap();
    tempfile::tempdir_in(base).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_prefixes_are_dropped() {
        use std::path::PathBuf;
        let s = |p: &str| strip_verbatim(PathBuf::from(p));
        assert_eq!(s(r"\\?\C:\Users\a"), PathBuf::from(r"C:\Users\a"));
        assert_eq!(s(r"\\?\UNC\nas\films"), PathBuf::from(r"\\nas\films"));
        assert_eq!(s(r"\\?\Volume{x}\a"), PathBuf::from(r"\\?\Volume{x}\a"));
        assert_eq!(s("/home/a"), PathBuf::from("/home/a"));
    }

    #[test]
    fn folder_name_is_the_last_component() {
        assert_eq!(folder_name(std::path::Path::new("/a/demo")), "demo");
        assert_eq!(folder_name(std::path::Path::new("/")), "/");
    }

    #[test]
    fn refused_paths_are_never_touched() {
        let dir = test_dir();
        let f = dir.path().join("keep.txt");
        fs::write(&f, b"x").unwrap();
        let out = trash_all([f.as_path()], |_| false);
        assert!(out.removed.is_empty());
        assert_eq!(out.failed.len(), 1);
        assert!(f.exists());
    }

    #[test]
    fn scripts_are_written_executable() {
        let dir = test_dir();
        let f = dir.path().join("x.sh");
        write_script(&f, "#!/bin/sh\n").unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "#!/bin/sh\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&f).unwrap().permissions().mode() & 0o111,
                0o111
            );
        }
        let missing = dir.path().join("nope/x.sh");
        assert!(matches!(write_script(&missing, ""), Err(Error::Io { .. })));
    }

    #[test]
    fn sizes_a_tree() {
        let dir = test_dir();
        fs::create_dir_all(dir.path().join("a/b")).unwrap();
        fs::write(dir.path().join("a/b/x"), vec![0u8; 1000]).unwrap();
        fs::write(dir.path().join("y"), vec![0u8; 24]).unwrap();
        assert_eq!(dir_size(dir.path()), Some((1024, 2)));
    }
}
