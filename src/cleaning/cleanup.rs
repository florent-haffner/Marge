//! System cleanup: trash, browser caches, developer caches and old temporary
//! files.
//!
//! Unlike suggestions, these targets do not depend on the scanned folder:
//! they are well-known locations of the current user. Emptying a target
//! permanently deletes its *content* (the folders themselves are kept), so
//! the UI always asks for confirmation first. Temporary folders are the
//! exception: only what [`crate::cleaning::temp`] finds old and safe goes.

use crate::i18n::tr;
use std::fs;
use std::path::{Path, PathBuf};

use crate::Error;

use crate::system::places::home;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Trash,
    Browser,
    Developer,
    Temp,
}

impl Group {
    /// Every group, in display order.
    pub const ALL: [Group; 4] = [Group::Trash, Group::Browser, Group::Developer, Group::Temp];

    pub fn label(self) -> &'static str {
        match self {
            Group::Trash => tr("Corbeille"),
            Group::Browser => tr("Caches des navigateurs"),
            Group::Developer => tr("Caches de développement"),
            Group::Temp => tr("Fichiers temporaires"),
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

/// A cache location before measuring: group, label, icon id, paths, note.
type Candidate = (
    Group,
    &'static str,
    &'static str,
    Vec<PathBuf>,
    &'static str,
);

fn trash_note() -> &'static str {
    tr("Suppression définitive du contenu de la corbeille.")
}

fn browser_note() -> &'static str {
    tr(
        "Fermez le navigateur avant de vider son cache. Les cookies, mots de passe et l'historique ne sont pas touchés.",
    )
}

/// `base` followed by each of `parts`.
fn join(base: &Path, parts: &[&str]) -> PathBuf {
    let mut p = base.to_path_buf();
    p.extend(parts);
    p
}

fn browser(label: &'static str, id: &'static str, paths: Vec<PathBuf>) -> Candidate {
    (Group::Browser, label, id, paths, browser_note())
}

fn developer(
    label: &'static str,
    id: &'static str,
    paths: Vec<PathBuf>,
    note: &'static str,
) -> Candidate {
    (Group::Developer, label, id, paths, note)
}

fn candidates() -> Vec<Candidate> {
    let Some(h) = home() else { return Vec::new() };
    let mut out = if cfg!(target_os = "macos") {
        macos_candidates(&h)
    } else if cfg!(windows) {
        windows_candidates(&h)
    } else {
        linux_candidates(&h)
    };
    out.extend(shared_candidates(&h));
    out
}

/// Trash, browser and developer caches of macOS.
fn macos_candidates(h: &Path) -> Vec<Candidate> {
    let j = |parts: &[&str]| join(h, parts);
    let mut out = Vec::new();
    let c = |s: &str| j(&["Library", "Caches", s]);
    out.extend([
        (
            Group::Trash,
            tr("Corbeille"),
            "trash",
            vec![j(&[".Trash"])],
            trash_note(),
        ),
        browser("Google Chrome", "browser", vec![c("Google/Chrome")]),
        browser(
            "Safari",
            "safari",
            vec![c("com.apple.Safari"), c("com.apple.WebKit.Networking")],
        ),
        browser("Firefox", "firefox", vec![c("Firefox/Profiles")]),
        browser("Microsoft Edge", "browser", vec![c("Microsoft Edge")]),
        browser("Brave", "brave", vec![c("BraveSoftware")]),
        browser(
            "Arc",
            "arc",
            vec![c("Arc"), c("company.thebrowser.Browser")],
        ),
        developer(
            "Homebrew",
            "homebrew",
            vec![c("Homebrew")],
            tr("Téléchargements de bouteilles déjà installées (brew cleanup fait pareil)."),
        ),
        developer(
            "pip / uv",
            "python",
            vec![c("pip"), c("uv")],
            tr("Paquets Python téléchargés, re-téléchargés au besoin."),
        ),
        developer(
            "Xcode DerivedData",
            "xcode",
            vec![j(&["Library", "Developer", "Xcode", "DerivedData"])],
            tr("Builds intermédiaires Xcode, régénérés à la prochaine compilation."),
        ),
    ]);
    out
}

/// Browser and developer caches of Windows.
fn windows_candidates(h: &Path) -> Vec<Candidate> {
    let j = |parts: &[&str]| join(h, parts);
    let mut out = Vec::new();
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| j(&["AppData", "Local"]));
    let l = |parts: &[&str]| join(&local, parts);
    // Chromium browsers keep their caches in the default profile.
    let chromium = |vendor: &[&str]| {
        let profile = join(&l(vendor), &["User Data", "Default"]);
        vec![profile.join("Cache"), profile.join("Code Cache")]
    };
    out.extend([
        browser("Google Chrome", "browser", chromium(&["Google", "Chrome"])),
        browser(
            "Microsoft Edge",
            "browser",
            chromium(&["Microsoft", "Edge"]),
        ),
        browser(
            "Brave",
            "brave",
            vec![l(&[
                "BraveSoftware",
                "Brave-Browser",
                "User Data",
                "Default",
                "Cache",
            ])],
        ),
        browser(
            "Firefox",
            "firefox",
            vec![l(&["Mozilla", "Firefox", "Profiles"])],
        ),
        developer(
            "pip",
            "python",
            vec![l(&["pip", "Cache"])],
            tr("Paquets Python téléchargés."),
        ),
    ]);
    out
}

/// Trash, browser and developer caches of Linux (XDG layout).
fn linux_candidates(h: &Path) -> Vec<Candidate> {
    let j = |parts: &[&str]| join(h, parts);
    let mut out = Vec::new();
    let xdg = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| j(&[".cache"]));
    let c = |s: &str| xdg.join(s);
    out.extend([
        (
            Group::Trash,
            tr("Corbeille"),
            "trash",
            vec![
                j(&[".local", "share", "Trash", "files"]),
                j(&[".local", "share", "Trash", "info"]),
            ],
            trash_note(),
        ),
        browser(
            "Google Chrome / Chromium",
            "browser",
            vec![c("google-chrome"), c("chromium")],
        ),
        browser("Firefox", "firefox", vec![c("mozilla/firefox")]),
        browser("Brave", "brave", vec![c("BraveSoftware")]),
        browser("Microsoft Edge", "browser", vec![c("microsoft-edge")]),
        developer(
            "pip / uv",
            "python",
            vec![c("pip"), c("uv")],
            tr("Paquets Python téléchargés."),
        ),
        developer(
            tr("Miniatures"),
            "thumbnails",
            vec![c("thumbnails")],
            tr("Vignettes d'images, recréées à l'affichage."),
        ),
    ]);
    out
}

/// Developer caches and temporary files, the same on every system.
fn shared_candidates(h: &Path) -> Vec<Candidate> {
    let j = |parts: &[&str]| join(h, parts);
    let mut out = Vec::new();
    out.extend([
        developer(
            "npm",
            "npm",
            vec![j(&[".npm", "_cacache"])],
            tr("Cache de paquets npm (npm cache clean fait pareil)."),
        ),
        developer(
            tr("Cargo (registre)"),
            "cargo",
            vec![j(&[".cargo", "registry", "cache"])],
            tr("Archives .crate téléchargées, re-téléchargées au besoin."),
        ),
    ]);
    out.push((
    Group::Temp,
    tr("Fichiers temporaires"),
    "temp",
    crate::cleaning::temp::roots(),
    tr(
        "Fichiers temporaires inutilisés depuis plus d'une semaine. Les extensions et les fichiers des programmes ouverts ne sont pas touchés.",
    ),
));
    out
}

fn root_allowed(group: Group, root: &Path) -> bool {
    match group {
        Group::Temp => crate::safety::temp_root_allowed(root),
        _ => crate::safety::cache_root_allowed(root),
    }
}

/// Size and file count of what emptying `root` would delete. `None` when it
/// cannot be read.
fn measure(group: Group, root: &Path) -> Option<(u64, u64)> {
    match group {
        Group::Temp => {
            let entries = crate::cleaning::temp::removable(root, std::time::SystemTime::now())?;
            Some((
                entries.iter().map(|e| e.size).sum(),
                entries.iter().map(|e| e.files).sum(),
            ))
        }
        _ => crate::system::fs::dir_size(root),
    }
}

/// Bytes freed since `target` was measured.
pub fn freed(target: &Target) -> u64 {
    let left: u64 = target
        .paths
        .iter()
        .filter_map(|p| measure(target.group, p))
        .map(|s| s.0)
        .sum();
    target.size.saturating_sub(left)
}

/// Targets a smart cleanup proposes: readable and not already empty.
pub fn proposed(targets: &[Target]) -> Vec<Target> {
    targets
        .iter()
        .filter(|t| !t.blocked && (t.size > 0 || t.files > 0))
        .cloned()
        .collect()
}

/// Find existing targets and measure them. Slow-ish: call off the UI thread.
pub fn discover() -> Vec<Target> {
    let mut out = Vec::new();
    for (group, label, id, paths, note) in candidates() {
        let existing: Vec<PathBuf> = paths
            .into_iter()
            .filter(|p| p.exists() && root_allowed(group, p))
            .collect();
        if existing.is_empty() {
            continue;
        }
        let (mut size, mut files, mut blocked) = (0, 0, false);
        for p in &existing {
            match measure(group, p) {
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
                label: tr("Corbeille").into(),
                id: "trash",
                paths: Vec::new(),
                size: 0,
                files: items.len() as u64,
                blocked: false,
                note: trash_note(),
            },
        );
    }
    out
}

/// Permanently delete the content of every path of `target`.
/// Returns what could not be removed (files in use, permissions…).
pub fn empty(target: &Target) -> Vec<Error> {
    let mut failed = Vec::new();
    #[cfg(windows)]
    if target.group == Group::Trash && target.paths.is_empty() {
        if let Err(source) = trash::os_limited::list().and_then(trash::os_limited::purge_all) {
            failed.push(Error::Trash {
                path: PathBuf::from("Corbeille"),
                source,
            });
        }
        return failed;
    }
    if target.group == Group::Temp {
        return target
            .paths
            .iter()
            .flat_map(|root| crate::cleaning::temp::empty(root))
            .collect();
    }
    for root in &target.paths {
        if !crate::safety::cache_root_allowed(root) {
            failed.push(Error::Protected { path: root.clone() });
            continue;
        }
        let rd = match fs::read_dir(root) {
            Ok(rd) => rd,
            Err(e) => {
                failed.push(Error::io(root, e));
                continue;
            }
        };
        for e in rd.flatten() {
            let p = e.path();
            let res = match e.file_type() {
                Ok(t) if t.is_dir() => fs::remove_dir_all(&p),
                _ => fs::remove_file(&p),
            };
            if let Err(err) = res {
                failed.push(Error::io(&p, err));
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
        let dir = crate::system::fs::test_dir();
        let root = dir.path().join("cache");
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/x"), vec![0u8; 1000]).unwrap();
        fs::write(root.join("y"), vec![0u8; 24]).unwrap();
        assert_eq!(crate::system::fs::dir_size(&root), Some((1024, 2)));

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
        assert!(empty(&t).is_empty());
        assert!(root.is_dir());
        assert_eq!(crate::system::fs::dir_size(&root), Some((0, 0)));
    }

    #[test]
    fn refuses_folders_outside_the_home_and_touches_nothing() {
        // The system's temporary folder is outside the home on macOS and
        // Linux; on Windows it is inside it, so the case does not apply.
        if cfg!(windows) {
            return;
        }
        let dir = tempfile::tempdir().expect("temporary folder");
        let root = dir.path().join("cache");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("keep"), b"x").unwrap();
        let t = Target {
            group: Group::Developer,
            label: "test".into(),
            id: "",
            paths: vec![root.clone()],
            size: 1,
            files: 1,
            blocked: false,
            note: "",
        };
        let failed = empty(&t);
        assert!(
            matches!(failed.as_slice(), [Error::Protected { .. }]),
            "{failed:?}"
        );
        assert!(root.join("keep").exists());
    }
}
