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
//! Strata only removes what it can attribute to the chosen application by
//! exact name or identifier: no fuzzy matching, and every path goes through
//! [`crate::safety::uninstall_allowed`]. Files go to the trash.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::cleanup::dir_size;
use crate::places::home;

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
            Source::MacBundle => "Application",
            Source::MacAppStore => "App Store",
            Source::Windows => "Programme",
            Source::Flatpak => "Flatpak",
            Source::Snap => "Snap",
            Source::SystemPackage => "Paquet système",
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
    app.id == "io.github.florent-haffner.strata" || app.name == "Strata"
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

#[cfg(target_os = "macos")]
fn platform_discover() -> Vec<App> {
    let mut roots = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/Applications/Utilities"),
    ];
    if let Some(h) = home() {
        roots.push(h.join("Applications"));
    }
    let mut out = Vec::new();
    for root in roots {
        let Ok(rd) = std::fs::read_dir(&root) else {
            continue;
        };
        for e in rd.flatten() {
            let path = e.path();
            if path.extension().is_some_and(|x| x == "app")
                && let Some(app) = mac_bundle(&path)
            {
                out.push(app);
            }
        }
    }
    out
}

/// Read a bundle's `Info.plist`. Apple's own apps are skipped: they belong to
/// the system (and are protected by it).
#[cfg(target_os = "macos")]
fn mac_bundle(path: &Path) -> Option<App> {
    let plist = plist::Value::from_file(path.join("Contents/Info.plist")).ok()?;
    let dict = plist.as_dictionary()?;
    let get = |k: &str| {
        dict.get(k)
            .and_then(|v| v.as_string())
            .unwrap_or("")
            .to_owned()
    };
    let id = get("CFBundleIdentifier");
    if id.is_empty() || id.starts_with("com.apple.") {
        return None;
    }
    // Show the name the Finder shows; keep the bundle's own names to find data.
    let name = clean_name(&path.file_stem()?.to_string_lossy());
    let aliases = [get("CFBundleName"), get("CFBundleDisplayName")]
        .into_iter()
        .map(|s| clean_name(&s))
        .filter(|s| !s.is_empty() && *s != name)
        .collect();
    let source = if path.join("Contents/_MASReceipt").exists() {
        Source::MacAppStore
    } else {
        Source::MacBundle
    };
    Some(App {
        name,
        id,
        version: get("CFBundleShortVersionString"),
        publisher: String::new(),
        aliases,
        source,
        location: Some(path.to_path_buf()),
        size: dir_size(path).map(|s| s.0).unwrap_or(0),
        removal: Removal::Trash(vec![path.to_path_buf()]),
    })
}

#[cfg(windows)]
fn platform_discover() -> Vec<App> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY};

    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut out = Vec::new();
    let hives = [
        (RegKey::predef(HKEY_CURRENT_USER), KEY_READ),
        (RegKey::predef(HKEY_LOCAL_MACHINE), KEY_READ),
        (
            RegKey::predef(HKEY_LOCAL_MACHINE),
            KEY_READ | KEY_WOW64_32KEY,
        ),
    ];
    for (hive, flags) in hives {
        let Ok(root) = hive.open_subkey_with_flags(UNINSTALL, flags) else {
            continue;
        };
        for key in root.enum_keys().flatten() {
            let Ok(k) = root.open_subkey_with_flags(&key, flags) else {
                continue;
            };
            let s = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
            let n = |n: &str| k.get_value::<u32, _>(n).unwrap_or(0);
            // Updates, components and entries without an uninstaller are not apps.
            if n("SystemComponent") == 1 || !s("ParentKeyName").is_empty() {
                continue;
            }
            let name = s("DisplayName");
            let uninstall = if !s("QuietUninstallString").is_empty() {
                s("QuietUninstallString")
            } else {
                s("UninstallString")
            };
            if name.is_empty() || uninstall.is_empty() {
                continue;
            }
            let location = Some(s("InstallLocation"))
                .filter(|l| !l.is_empty())
                .map(PathBuf::from);
            out.push(App {
                name,
                id: key,
                version: s("DisplayVersion"),
                publisher: s("Publisher"),
                aliases: Vec::new(),
                source: Source::Windows,
                location,
                size: u64::from(n("EstimatedSize")) * 1024,
                removal: Removal::Command {
                    program: "cmd".into(),
                    args: vec!["/C".into(), uninstall.clone()],
                    display: uninstall,
                },
            });
        }
    }
    out
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_discover() -> Vec<App> {
    let mut out = Vec::new();
    out.extend(flatpak_apps());
    out.extend(snap_apps());
    out.extend(desktop_apps());
    out.extend(appimages());
    out
}

#[cfg(all(unix, not(target_os = "macos")))]
fn run(program: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(program).args(args).output().ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn flatpak_apps() -> Vec<App> {
    let Some(list) = run(
        "flatpak",
        &[
            "list",
            "--app",
            "--columns=application,name,version,installation,size",
        ],
    ) else {
        return Vec::new();
    };
    list.lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            let (id, name) = (*c.first()?, *c.get(1)?);
            let scope = if c.get(3) == Some(&"user") {
                "--user"
            } else {
                "--system"
            };
            Some(App {
                name: name.into(),
                id: id.into(),
                version: c.get(2).unwrap_or(&"").to_string(),
                publisher: String::new(),
                aliases: Vec::new(),
                source: Source::Flatpak,
                location: None,
                size: 0,
                removal: Removal::Command {
                    program: "flatpak".into(),
                    args: vec!["uninstall".into(), "-y".into(), scope.into(), id.into()],
                    display: format!("flatpak uninstall {scope} {id}"),
                },
            })
        })
        .collect()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn snap_apps() -> Vec<App> {
    let Some(list) = run("snap", &["list"]) else {
        return Vec::new();
    };
    list.lines()
        .skip(1)
        .filter_map(|l| {
            let c: Vec<&str> = l.split_whitespace().collect();
            let name = *c.first()?;
            // Base snaps, runtimes and the snap daemon itself are not apps.
            let notes = c.get(5).copied().unwrap_or("");
            if notes.contains("base") || notes.contains("snapd") || name.starts_with("core") {
                return None;
            }
            Some(App {
                name: name.into(),
                id: name.into(),
                version: c.get(1).unwrap_or(&"").to_string(),
                publisher: c.get(4).unwrap_or(&"").to_string(),
                aliases: Vec::new(),
                source: Source::Snap,
                location: Some(PathBuf::from("/snap").join(name)),
                size: 0,
                removal: Removal::Command {
                    program: "pkexec".into(),
                    args: vec!["snap".into(), "remove".into(), name.into()],
                    display: format!("snap remove {name}"),
                },
            })
        })
        .collect()
}

/// Desktop entries installed by the system package manager.
#[cfg(all(unix, not(target_os = "macos")))]
fn desktop_apps() -> Vec<App> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/usr/share/applications") else {
        return out;
    };
    let manager = ["apt-get", "dnf", "pacman", "zypper"]
        .into_iter()
        .find(|m| run("sh", &["-c", &format!("command -v {m}")]).is_some());
    for e in rd.flatten() {
        let path = e.path();
        if path.extension().is_none_or(|x| x != "desktop") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let field = |k: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(&format!("{k}=")))
                .unwrap_or("")
                .to_owned()
        };
        if field("NoDisplay") == "true" || field("Type") != "Application" {
            continue;
        }
        let Some(package) = owning_package(&path) else {
            continue;
        };
        let (program, args, display) = match manager {
            Some("apt-get") => ("pkexec", vec!["apt-get", "remove", "-y"], "apt remove"),
            Some("dnf") => ("pkexec", vec!["dnf", "remove", "-y"], "dnf remove"),
            Some("pacman") => ("pkexec", vec!["pacman", "-R", "--noconfirm"], "pacman -R"),
            Some("zypper") => (
                "pkexec",
                vec!["zypper", "--non-interactive", "remove"],
                "zypper remove",
            ),
            _ => continue,
        };
        let mut args: Vec<String> = args.into_iter().map(String::from).collect();
        args.push(package.clone());
        out.push(App {
            name: field("Name"),
            id: package.clone(),
            version: String::new(),
            publisher: String::new(),
            aliases: Vec::new(),
            source: Source::SystemPackage,
            location: None,
            size: 0,
            removal: Removal::Command {
                program: program.into(),
                args,
                display: format!("{display} {package}"),
            },
        });
    }
    out
}

#[cfg(all(unix, not(target_os = "macos")))]
fn owning_package(path: &Path) -> Option<String> {
    let p = path.to_str()?;
    // dpkg prints "package: /path", rpm and pacman print the name.
    if let Some(out) = run("dpkg", &["-S", p]) {
        return out.split(':').next().map(|s| s.trim().to_owned());
    }
    if let Some(out) = run("rpm", &["-qf", "--qf", "%{NAME}", p]) {
        return Some(out.trim().to_owned());
    }
    if let Some(out) = run("pacman", &["-Qqo", p]) {
        return Some(out.trim().to_owned());
    }
    None
}

#[cfg(all(unix, not(target_os = "macos")))]
fn appimages() -> Vec<App> {
    let Some(h) = home() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dir in [
        h.join("Applications"),
        h.join(".local/bin"),
        h.join("Downloads"),
    ] {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let path = e.path();
            if path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("appimage"))
            {
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                out.push(App {
                    id: name.clone(),
                    name,
                    version: String::new(),
                    publisher: String::new(),
                    aliases: Vec::new(),
                    source: Source::AppImage,
                    location: Some(path.clone()),
                    size,
                    removal: Removal::Trash(vec![path]),
                });
            }
        }
    }
    out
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
                v.push((lib.join("Application Support").join(n), "Données"));
                v.push((lib.join("Caches").join(n), "Cache"));
                v.push((lib.join("Logs").join(n), "Journaux"));
            }
            if let Some(id) = id {
                v.push((
                    lib.join("Preferences").join(format!("{id}.plist")),
                    "Préférences",
                ));
                v.push((lib.join("Containers").join(id), "Conteneur"));
                v.push((lib.join("Application Scripts").join(id), "Scripts"));
                v.push((
                    lib.join("Saved Application State")
                        .join(format!("{id}.savedState")),
                    "État des fenêtres",
                ));
                v.push((lib.join("HTTPStorages").join(id), "Cookies de l'app"));
                v.push((lib.join("WebKit").join(id), "Données web"));
                v.push((
                    lib.join("LaunchAgents").join(format!("{id}.plist")),
                    "Lancement automatique",
                ));
            }
        }
        Source::Windows => {
            let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
            let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
            for base in [roaming, local].into_iter().flatten() {
                if plain_name(&app.name) {
                    v.push((base.join(&app.name), "Données"));
                    if plain_name(&app.publisher) {
                        v.push((base.join(&app.publisher).join(&app.name), "Données"));
                    }
                }
            }
        }
        Source::Flatpak => {
            if let Some(id) = id {
                v.push((home.join(".var/app").join(id), "Données"));
            }
        }
        Source::Snap => {
            if let Some(id) = id {
                v.push((home.join("snap").join(id), "Données"));
            }
        }
        Source::SystemPackage | Source::AppImage => {
            for n in &names {
                v.push((home.join(".config").join(n), "Configuration"));
                v.push((home.join(".local/share").join(n), "Données"));
                v.push((home.join(".cache").join(n), "Cache"));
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
    pub removed: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
    pub command_ok: Option<bool>,
}

/// Remove the application, then the selected leftovers (to the trash).
pub fn uninstall(app: &App, leftovers: &[PathBuf]) -> Report {
    let mut report = Report::default();
    let Some(h) = home() else {
        return report;
    };
    match &app.removal {
        Removal::Trash(paths) => {
            for p in paths {
                if !crate::safety::app_bundle_allowed(p, &h) {
                    report.failed.push((p.clone(), "chemin protégé".into()));
                    continue;
                }
                match trash::delete(p) {
                    Ok(()) => report.removed.push(p.clone()),
                    Err(e) => report.failed.push((p.clone(), e.to_string())),
                }
            }
        }
        Removal::Command { program, args, .. } => {
            let mut cmd = Command::new(program);
            // Registry uninstall strings carry their own quoting: hand them
            // to cmd.exe verbatim instead of re-escaping them.
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.raw_arg(args.join(" "));
            }
            #[cfg(not(windows))]
            cmd.args(args);
            let ok = cmd.status().map(|s| s.success()).unwrap_or(false);
            report.command_ok = Some(ok);
            if !ok {
                // Keep the data if the application could not be removed.
                return report;
            }
        }
    }
    for p in leftovers {
        if !crate::safety::uninstall_allowed(p, &h) {
            report.failed.push((p.clone(), "chemin protégé".into()));
            continue;
        }
        match trash::delete(p) {
            Ok(()) => report.removed.push(p.clone()),
            Err(e) => report.failed.push((p.clone(), e.to_string())),
        }
    }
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
        let paths: Vec<String> = c.iter().map(|(p, _)| p.display().to_string()).collect();
        assert!(paths.contains(&"/Users/alice/Library/Application Support/Slack".to_string()));
        assert!(
            paths
                .contains(&"/Users/alice/Library/Containers/com.tinyspeck.slackmacgap".to_string())
        );
        assert!(paths.contains(
            &"/Users/alice/Library/Preferences/com.tinyspeck.slackmacgap.plist".to_string()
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
            "Strata",
            "io.github.florent-haffner.strata",
            Source::MacBundle
        )));
    }
}
