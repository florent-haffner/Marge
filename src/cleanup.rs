//! System cleanup: trash, browser caches and developer caches.
//!
//! Unlike suggestions, these targets do not depend on the scanned folder:
//! they are well-known locations of the current user. Emptying a target
//! permanently deletes its *content* (the folders themselves are kept), so
//! the UI always asks for confirmation first.

use std::fs;
use std::path::{Path, PathBuf};

use crate::places::home;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Trash,
    Browser,
    Developer,
}

impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Group::Trash => "Corbeille",
            Group::Browser => "Caches des navigateurs",
            Group::Developer => "Caches de développement",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Target {
    pub group: Group,
    pub label: String,
    /// Stable identifier, mapped to an icon by the UI.
    pub id: &'static str,
    pub paths: Vec<PathBuf>,
    pub size: u64,
    pub files: u64,
    /// Set when a location exists but cannot be read (e.g. macOS privacy).
    pub blocked: bool,
    pub note: &'static str,
}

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

fn candidates() -> Vec<(
    Group,
    &'static str,
    &'static str,
    Vec<PathBuf>,
    &'static str,
)> {
    let Some(h) = home() else { return Vec::new() };
    let mut out = Vec::new();
    let j = |parts: &[&str]| -> PathBuf {
        let mut p = h.clone();
        for part in parts {
            p.push(part);
        }
        p
    };
    let browser_note = "Ferme le navigateur avant de vider son cache. Les cookies, mots de passe et l'historique ne sont pas touchés.";

    if cfg!(target_os = "macos") {
        out.push((
            Group::Trash,
            "Corbeille",
            "trash",
            vec![j(&[".Trash"])],
            "Suppression définitive du contenu de la corbeille.",
        ));
        let c = |s: &str| j(&["Library", "Caches", s]);
        out.push((
            Group::Browser,
            "Google Chrome",
            "browser",
            vec![c("Google/Chrome")],
            browser_note,
        ));
        out.push((
            Group::Browser,
            "Safari",
            "safari",
            vec![c("com.apple.Safari"), c("com.apple.WebKit.Networking")],
            browser_note,
        ));
        out.push((
            Group::Browser,
            "Firefox",
            "firefox",
            vec![c("Firefox/Profiles")],
            browser_note,
        ));
        out.push((
            Group::Browser,
            "Microsoft Edge",
            "browser",
            vec![c("Microsoft Edge")],
            browser_note,
        ));
        out.push((
            Group::Browser,
            "Brave",
            "brave",
            vec![c("BraveSoftware")],
            browser_note,
        ));
        out.push((
            Group::Browser,
            "Arc",
            "arc",
            vec![c("Arc"), c("company.thebrowser.Browser")],
            browser_note,
        ));
        out.push((
            Group::Developer,
            "Homebrew",
            "homebrew",
            vec![c("Homebrew")],
            "Téléchargements de bouteilles déjà installées (brew cleanup fait pareil).",
        ));
        out.push((
            Group::Developer,
            "pip / uv",
            "python",
            vec![c("pip"), c("uv")],
            "Paquets Python téléchargés, re-téléchargés au besoin.",
        ));
        out.push((
            Group::Developer,
            "Xcode DerivedData",
            "xcode",
            vec![j(&["Library", "Developer", "Xcode", "DerivedData"])],
            "Builds intermédiaires Xcode, régénérés à la prochaine compilation.",
        ));
    } else if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| j(&["AppData", "Local"]));
        let l = |parts: &[&str]| {
            let mut p = local.clone();
            for part in parts {
                p.push(part);
            }
            p
        };
        out.push((
            Group::Browser,
            "Google Chrome",
            "browser",
            vec![
                l(&["Google", "Chrome", "User Data", "Default", "Cache"]),
                l(&["Google", "Chrome", "User Data", "Default", "Code Cache"]),
            ],
            browser_note,
        ));
        out.push((
            Group::Browser,
            "Microsoft Edge",
            "browser",
            vec![
                l(&["Microsoft", "Edge", "User Data", "Default", "Cache"]),
                l(&["Microsoft", "Edge", "User Data", "Default", "Code Cache"]),
            ],
            browser_note,
        ));
        out.push((
            Group::Browser,
            "Brave",
            "brave",
            vec![l(&[
                "BraveSoftware",
                "Brave-Browser",
                "User Data",
                "Default",
                "Cache",
            ])],
            browser_note,
        ));
        out.push((
            Group::Browser,
            "Firefox",
            "firefox",
            vec![l(&["Mozilla", "Firefox", "Profiles"])],
            browser_note,
        ));
        out.push((
            Group::Developer,
            "Fichiers temporaires",
            "temp",
            vec![l(&["Temp"])],
            "Dossier TEMP de l'utilisateur ; les fichiers en cours d'utilisation sont ignorés.",
        ));
        out.push((
            Group::Developer,
            "pip",
            "python",
            vec![l(&["pip", "Cache"])],
            "Paquets Python téléchargés.",
        ));
    } else {
        let xdg = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| j(&[".cache"]));
        let c = |s: &str| xdg.join(s);
        out.push((
            Group::Trash,
            "Corbeille",
            "trash",
            vec![
                j(&[".local", "share", "Trash", "files"]),
                j(&[".local", "share", "Trash", "info"]),
            ],
            "Suppression définitive du contenu de la corbeille.",
        ));
        out.push((
            Group::Browser,
            "Google Chrome / Chromium",
            "browser",
            vec![c("google-chrome"), c("chromium")],
            browser_note,
        ));
        out.push((
            Group::Browser,
            "Firefox",
            "firefox",
            vec![c("mozilla/firefox")],
            browser_note,
        ));
        out.push((
            Group::Browser,
            "Brave",
            "brave",
            vec![c("BraveSoftware")],
            browser_note,
        ));
        out.push((
            Group::Browser,
            "Microsoft Edge",
            "browser",
            vec![c("microsoft-edge")],
            browser_note,
        ));
        out.push((
            Group::Developer,
            "pip / uv",
            "python",
            vec![c("pip"), c("uv")],
            "Paquets Python téléchargés.",
        ));
        out.push((
            Group::Developer,
            "Miniatures",
            "thumbnails",
            vec![c("thumbnails")],
            "Vignettes d'images, recréées à l'affichage.",
        ));
    }
    out.push((
        Group::Developer,
        "npm",
        "npm",
        vec![j(&[".npm", "_cacache"])],
        "Cache de paquets npm (npm cache clean fait pareil).",
    ));
    out.push((
        Group::Developer,
        "Cargo (registre)",
        "cargo",
        vec![j(&[".cargo", "registry", "cache"])],
        "Archives .crate téléchargées, re-téléchargées au besoin.",
    ));
    out
}

/// Find existing targets and measure them. Slow-ish: call off the UI thread.
pub fn discover() -> Vec<Target> {
    let mut out = Vec::new();
    for (group, label, id, paths, note) in candidates() {
        let existing: Vec<PathBuf> = paths
            .into_iter()
            .filter(|p| p.exists() && crate::safety::cache_root_allowed(p))
            .collect();
        if existing.is_empty() {
            continue;
        }
        let (mut size, mut files, mut blocked) = (0, 0, false);
        for p in &existing {
            match dir_size(p) {
                Some((s, f)) => {
                    size += s;
                    files += f;
                }
                None => blocked = true,
            }
        }
        out.push(Target {
            group,
            label: label.into(),
            id,
            paths: existing,
            size,
            files,
            blocked,
            note,
        });
    }
    #[cfg(windows)]
    if let Ok(items) = trash::os_limited::list() {
        out.insert(
            0,
            Target {
                group: Group::Trash,
                label: "Corbeille".into(),
                id: "trash",
                paths: Vec::new(),
                size: 0,
                files: items.len() as u64,
                blocked: false,
                note: "Suppression définitive du contenu de la corbeille.",
            },
        );
    }
    out
}

/// Permanently delete the content of every path of `target`.
/// Returns the number of entries that could not be removed.
pub fn empty(target: &Target) -> usize {
    let mut failed = 0;
    #[cfg(windows)]
    if target.group == Group::Trash && target.paths.is_empty() {
        return match trash::os_limited::list().and_then(trash::os_limited::purge_all) {
            Ok(()) => 0,
            Err(_) => 1,
        };
    }
    for root in &target.paths {
        if !crate::safety::cache_root_allowed(root) {
            failed += 1;
            continue;
        }
        let Ok(rd) = fs::read_dir(root) else {
            failed += 1;
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let res = match e.file_type() {
                Ok(t) if t.is_dir() => fs::remove_dir_all(&p),
                _ => fs::remove_file(&p),
            };
            if res.is_err() {
                failed += 1;
            }
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empties_content_but_keeps_root() {
        let dir = crate::util::test_dir();
        let root = dir.path().join("cache");
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/x"), vec![0u8; 1000]).unwrap();
        fs::write(root.join("y"), vec![0u8; 24]).unwrap();
        assert_eq!(dir_size(&root), Some((1024, 2)));

        let t = Target {
            group: Group::Developer,
            label: "test".into(),
            id: "",
            paths: vec![root.clone()],
            size: 1024,
            files: 2,
            blocked: false,
            note: "",
        };
        assert_eq!(empty(&t), 0);
        assert!(root.is_dir());
        assert_eq!(dir_size(&root), Some((0, 0)));
    }
}
