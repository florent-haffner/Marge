//! Installed applications: discovery, leftover data and clean uninstall.
//!
//! Each platform has its own notion of "installed application":
//! - macOS: `.app` bundles in `/Applications` and `~/Applications`, with their
//!   data in `~/Library` found by bundle identifier;
//! - Windows: programs registered for "Add or remove programs", removed by
//!   their own uninstaller, then their leftovers in `AppData`;
//! - Linux: Flatpak and Snap applications, desktop entries owned by the system
//!   package manager, and AppImages.
//!
//! Marge only removes what it can attribute to the chosen application by
//! exact name or identifier: no fuzzy matching, and every path goes through
//! [`crate::safety::uninstall_allowed`]. Files go to the trash.

use crate::i18n::tr;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(all(unix, not(target_os = "macos")))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(all(unix, not(target_os = "macos")))]
use linux::platform_discover;
#[cfg(target_os = "macos")]
use macos::platform_discover;
#[cfg(windows)]
use windows::platform_discover;

use crate::system::fs::{TrashOutcome, dir_size, trash_all};
use crate::system::places::home;
use crate::{Error, Result};

// Each platform builds only its own variants.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// macOS `.app` bundle.
    MacBundle,
    /// macOS app installed from the App Store.
    MacAppStore,
    /// Windows program with a registered uninstaller.
    Windows,
    /// Linux Flatpak application.
    Flatpak,
    /// Linux Snap package.
    Snap,
    /// Linux desktop entry owned by the system package manager.
    SystemPackage,
    /// Linux AppImage file.
    AppImage,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::MacBundle => tr("Application"),
            Source::MacAppStore => "App Store",
            Source::Windows => tr("Programme"),
            Source::Flatpak => "Flatpak",
            Source::Snap => "Snap",
            Source::SystemPackage => tr("Paquet système"),
            Source::AppImage => "AppImage",
        }
    }
}

/// How the application itself is removed.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removal {
    /// Move these paths to the trash.
    Trash(Vec<PathBuf>),
    /// Run the vendor's or package manager's uninstaller.
    Command {
        program: String,
        args: Vec<String>,
        /// Shown to the user before running.
        display: String,
    },
}

#[derive(Debug, Clone)]
pub struct App {
    pub name: String,
    /// Bundle identifier, registry key, Flatpak id, Snap or package name.
    pub id: String,
    pub version: String,
    pub publisher: String,
    /// Other exact names the app stores its data under (e.g. VS Code's
    /// internal name "Code").
    pub aliases: Vec<String>,
    pub source: Source,
    /// Install location, when known.
    pub location: Option<PathBuf>,
    /// Size of the installed application, in bytes (0 when unknown).
    pub size: u64,
    pub removal: Removal,
}

/// Data an application left in the user's folders.
#[derive(Debug, Clone)]
pub struct Leftover {
    pub path: PathBuf,
    pub size: u64,
    pub kind: &'static str,
}

// ---------------------------------------------------------------------------
// Discovery

/// Find installed applications, biggest first. Slow: call off the UI thread.
pub fn discover() -> Vec<App> {
    let mut apps = platform_discover();
    for a in &mut apps {
        a.name = clean_name(&a.name);
    }
    apps.retain(|a| !a.name.trim().is_empty() && !is_own(a));
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.id == b.id && a.source == b.source);
    apps.sort_by_key(|a| std::cmp::Reverse(a.size));
    apps
}

fn is_own(app: &App) -> bool {
    app.id == "io.github.florent-haffner.marge" || app.name == "Marge"
}

/// Drop invisible formatting characters (some bundles start with U+200E).
fn clean_name(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}' | '\u{FEFF}'))
        .collect::<String>()
        .trim()
        .to_owned()
}

/// A plain file or folder name, safe to join to a parent folder.
fn plain_name(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', ':', '\0']) && s.trim() == s
}

// ---------------------------------------------------------------------------
// Leftovers

/// Candidate data folders of `app`, by exact identifier or name.
fn leftover_candidates(app: &App, home: &Path) -> Vec<(PathBuf, &'static str)> {
    let mut v: Vec<(PathBuf, &'static str)> = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    let candidates = [app.id.as_str(), app.name.as_str()]
        .into_iter()
        .chain(app.aliases.iter().map(String::as_str));
    for n in candidates {
        if plain_name(n) && !names.contains(&n) {
            names.push(n);
        }
    }
    let id = plain_name(&app.id).then_some(app.id.as_str());
    match app.source {
        Source::MacBundle | Source::MacAppStore => {
            let lib = home.join("Library");
            for n in &names {
                v.push((lib.join("Application Support").join(n), tr("Données")));
                v.push((lib.join("Caches").join(n), tr("Cache")));
                v.push((lib.join("Logs").join(n), tr("Journaux")));
            }
            if let Some(id) = id {
                v.push((
                    lib.join("Preferences").join(format!("{id}.plist")),
                    tr("Préférences"),
                ));
                v.push((lib.join("Containers").join(id), tr("Conteneur")));
                v.push((lib.join("Application Scripts").join(id), tr("Scripts")));
                v.push((
                    lib.join("Saved Application State")
                        .join(format!("{id}.savedState")),
                    tr("État des fenêtres"),
                ));
                v.push((lib.join("HTTPStorages").join(id), tr("Cookies de l'app")));
                v.push((lib.join("WebKit").join(id), tr("Données web")));
                v.push((
                    lib.join("LaunchAgents").join(format!("{id}.plist")),
                    tr("Lancement automatique"),
                ));
            }
        }
        Source::Windows => {
            let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
            let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
            for base in [roaming, local].into_iter().flatten() {
                if plain_name(&app.name) {
                    v.push((base.join(&app.name), tr("Données")));
                    if plain_name(&app.publisher) {
                        v.push((base.join(&app.publisher).join(&app.name), tr("Données")));
                    }
                }
            }
        }
        Source::Flatpak => {
            if let Some(id) = id {
                v.push((home.join(".var/app").join(id), tr("Données")));
            }
        }
        Source::Snap => {
            if let Some(id) = id {
                v.push((home.join("snap").join(id), tr("Données")));
            }
        }
        Source::SystemPackage | Source::AppImage => {
            for n in &names {
                v.push((home.join(".config").join(n), tr("Configuration")));
                v.push((home.join(".local/share").join(n), tr("Données")));
                v.push((home.join(".cache").join(n), tr("Cache")));
            }
        }
    }
    v
}

/// Existing leftovers of `app`, measured. Slow: call off the UI thread.
pub fn leftovers(app: &App) -> Vec<Leftover> {
    let Some(h) = home() else {
        return Vec::new();
    };
    let mut seen = Vec::new();
    leftover_candidates(app, &h)
        .into_iter()
        .filter(|(p, _)| {
            std::fs::symlink_metadata(p).is_ok() && crate::safety::uninstall_allowed(p, &h)
        })
        .filter_map(|(path, kind)| {
            if seen.contains(&path) {
                return None;
            }
            seen.push(path.clone());
            let size = if path.is_dir() {
                dir_size(&path).map(|s| s.0).unwrap_or(0)
            } else {
                std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
            };
            Some(Leftover { path, size, kind })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Uninstall

/// Is the application running? Best effort, used to warn before removal.
pub fn is_running(app: &App) -> bool {
    let Some(loc) = &app.location else {
        return false;
    };
    if cfg!(windows) {
        return false;
    }
    Command::new("pgrep")
        .arg("-f")
        .arg(loc)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[derive(Debug, Default)]
pub struct Report {
    /// What went to the trash, and what could not.
    pub trash: TrashOutcome,
    /// Outcome of the uninstaller, when one was run.
    pub uninstaller: Option<Result<()>>,
}

/// Run the uninstaller. Registry uninstall strings carry their own quoting:
/// on Windows they are handed to cmd.exe verbatim instead of re-escaped.
fn run_uninstaller(program: &str, args: &[String]) -> Result<()> {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg(args.join(" "));
    }
    #[cfg(not(windows))]
    cmd.args(args);
    let status = cmd
        .status()
        .map_err(|source| Error::UninstallerNotStarted {
            program: program.to_owned(),
            source,
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::UninstallerFailed {
            program: program.to_owned(),
            code: status.code(),
        })
    }
}

/// Remove the application, then the selected leftovers (to the trash).
pub fn uninstall(app: &App, leftovers: &[PathBuf]) -> Report {
    let mut report = Report::default();
    let Some(h) = home() else {
        return report;
    };
    match &app.removal {
        Removal::Trash(paths) => {
            report.trash = trash_all(paths.iter().map(PathBuf::as_path), |p| {
                crate::safety::app_bundle_allowed(p, &h)
            });
        }
        Removal::Command { program, args, .. } => {
            let outcome = run_uninstaller(program, args);
            let failed = outcome.is_err();
            report.uninstaller = Some(outcome);
            if failed {
                // Keep the data if the application could not be removed.
                return report;
            }
        }
    }
    report
        .trash
        .extend(trash_all(leftovers.iter().map(PathBuf::as_path), |p| {
            crate::safety::uninstall_allowed(p, &h)
        }));
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, id: &str, source: Source) -> App {
        App {
            name: name.into(),
            id: id.into(),
            version: String::new(),
            publisher: String::new(),
            aliases: Vec::new(),
            source,
            location: None,
            size: 0,
            removal: Removal::Trash(Vec::new()),
        }
    }

    #[test]
    fn plain_names_only() {
        assert!(plain_name("Visual Studio Code"));
        assert!(!plain_name(""));
        assert!(!plain_name(".."));
        assert!(!plain_name("../etc"));
        assert!(!plain_name("a/b"));
        assert!(!plain_name(" padded"));
    }

    #[test]
    fn mac_leftovers_use_exact_names() {
        let h = Path::new("/Users/alice");
        let c = leftover_candidates(
            &app("Slack", "com.tinyspeck.slackmacgap", Source::MacBundle),
            h,
        );
        // Compared as paths: Windows joins with `\`.
        let has = |s: &str| c.iter().any(|(p, _)| p == Path::new(s));
        assert!(has("/Users/alice/Library/Application Support/Slack"));
        assert!(has(
            "/Users/alice/Library/Containers/com.tinyspeck.slackmacgap"
        ));
        assert!(has(
            "/Users/alice/Library/Preferences/com.tinyspeck.slackmacgap.plist"
        ));
        // A name that would escape its folder is never used.
        let c = leftover_candidates(&app("..", "../..", Source::MacBundle), h);
        assert!(c.is_empty(), "{c:?}");
        // Internal names are used too: VS Code keeps its data under "Code".
        let mut vscode = app(
            "Visual Studio Code",
            "com.microsoft.VSCode",
            Source::MacBundle,
        );
        vscode.aliases = vec!["Code".into()];
        let c = leftover_candidates(&vscode, h);
        assert!(
            c.iter()
                .any(|(p, _)| p.ends_with("Application Support/Code"))
        );
    }

    #[test]
    fn invisible_characters_are_dropped() {
        assert_eq!(clean_name("\u{200e}WhatsApp"), "WhatsApp");
    }

    #[test]
    fn own_app_is_hidden() {
        assert!(is_own(&app(
            "Marge",
            "io.github.florent-haffner.marge",
            Source::MacBundle
        )));
    }
}
