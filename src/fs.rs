//! File system helpers shared by the scanner, the cleaners and the UI:
//! directory sizes, moving to the trash, revealing and opening files.

use std::fs;
use std::path::{Path, PathBuf};

use crate::Error;

/// Size and file count of a directory tree (symlinks not followed).
/// Returns `None` when the root cannot be read.
pub fn dir_size(path: &Path) -> Option<(u64, u64)> {
    let rd = fs::read_dir(path).ok()?;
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
                    size += md.len();
                    files += 1;
                }
            }
            Some(Err(_)) => {}
        }
    }
    Some((size, files))
}

/// Write a generated shell script, executable on Unix.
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
/// This is the only place where Strata moves user files to the trash: every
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refused_paths_are_never_touched() {
        let dir = crate::util::test_dir();
        let f = dir.path().join("keep.txt");
        fs::write(&f, b"x").unwrap();
        let out = trash_all([f.as_path()], |_| false);
        assert!(out.removed.is_empty());
        assert_eq!(out.failed.len(), 1);
        assert!(f.exists());
    }

    #[test]
    fn scripts_are_written_executable() {
        let dir = crate::util::test_dir();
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
        let dir = crate::util::test_dir();
        fs::create_dir_all(dir.path().join("a/b")).unwrap();
        fs::write(dir.path().join("a/b/x"), vec![0u8; 1000]).unwrap();
        fs::write(dir.path().join("y"), vec![0u8; 24]).unwrap();
        assert_eq!(dir_size(dir.path()), Some((1024, 2)));
    }
}
