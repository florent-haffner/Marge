//! Safety rules: Strata never deletes or moves system files.
//!
//! Every destructive action (trash from the explorer, the file table or a
//! suggestion, cache cleanup) goes through [`protected`]. Only user data and
//! application caches are ever touched; the OS, installed software and
//! application state stay out of reach, whatever the user clicks.

use std::path::{Component, Path, PathBuf};

use crate::places::home;

/// System locations, never touched (nor anything inside them).
#[cfg(not(windows))]
const SYSTEM_ROOTS: &[&str] = &[
    // macOS
    "/System",
    "/Library",
    "/Applications",
    "/private",
    "/cores",
    "/Network",
    // Unix / Linux
    "/bin",
    "/sbin",
    "/usr",
    "/etc",
    "/var",
    "/opt",
    "/boot",
    "/lib",
    "/lib32",
    "/lib64",
    "/libx32",
    "/proc",
    "/sys",
    "/dev",
    "/run",
    "/snap",
    "/srv",
    "/root",
    "/tmp",
    "/nix",
    "/lost+found",
];

/// Folders below the home directory that hold application state: only the
/// listed cache sub-folders may be touched.
#[cfg(target_os = "macos")]
const HOME_APP_DATA: &[(&str, &[&str])] = &[
    (
        "Library",
        &[
            "Library/Caches",
            "Library/Logs",
            "Library/Developer/Xcode/DerivedData",
        ],
    ),
    ("Applications", &[]),
];
#[cfg(windows)]
const HOME_APP_DATA: &[(&str, &[&str])] = &[(
    "AppData",
    &[
        "AppData/Local/Temp",
        "AppData/Local/Google/Chrome/User Data/Default/Cache",
        "AppData/Local/Google/Chrome/User Data/Default/Code Cache",
        "AppData/Local/Microsoft/Edge/User Data/Default/Cache",
        "AppData/Local/Microsoft/Edge/User Data/Default/Code Cache",
        "AppData/Local/BraveSoftware/Brave-Browser/User Data/Default/Cache",
        "AppData/Local/Mozilla/Firefox/Profiles",
        "AppData/Local/pip/Cache",
    ],
)];
#[cfg(not(any(target_os = "macos", windows)))]
const HOME_APP_DATA: &[(&str, &[&str])] = &[
    (".config", &[]),
    (".local", &[".local/share/Trash"]),
    (".ssh", &[]),
    (".gnupg", &[]),
];

/// Dot-folders holding keys, credentials or tool state, on every platform.
const HOME_SECRETS: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".kube",
    ".docker",
    ".password-store",
];

#[cfg(windows)]
fn is_windows_system(path: &Path) -> bool {
    let lower = path.to_string_lossy().to_lowercase().replace('/', "\\");
    // Drop the drive letter: "c:\windows\..." → "\windows\...".
    let rest = lower.get(2..).unwrap_or("");
    const SYS: &[&str] = &[
        "\\windows",
        "\\program files",
        "\\program files (x86)",
        "\\programdata",
        "\\$recycle.bin",
        "\\system volume information",
        "\\recovery",
        "\\boot",
        "\\pagefile.sys",
        "\\hiberfil.sys",
        "\\swapfile.sys",
    ];
    SYS.iter()
        .any(|s| rest == *s || rest.starts_with(&format!("{s}\\")))
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// Why `path` must not be deleted, or `None` when it is user data.
pub fn protected(path: &Path) -> Option<&'static str> {
    protected_with_home(path, home().as_deref())
}

fn protected_with_home(path: &Path, home: Option<&Path>) -> Option<&'static str> {
    let path = normalize(path);
    if path.parent().is_none() || path.components().count() <= 1 {
        return Some("racine d'un disque");
    }

    #[cfg(not(windows))]
    for root in SYSTEM_ROOTS {
        if path.starts_with(root) {
            return Some("dossier système");
        }
    }
    #[cfg(windows)]
    if is_windows_system(&path) {
        return Some("dossier système");
    }

    // Mount points themselves (/Volumes/X, /mnt/x, /media/user/x).
    let comps = path.components().count();
    if (path.starts_with("/Volumes") || path.starts_with("/mnt")) && comps <= 3
        || (path.starts_with("/media") || path.starts_with("/run/media")) && comps <= 4
    {
        return Some("point de montage");
    }

    if let Some(home) = home {
        if home.starts_with(&path) {
            return Some("dossier personnel ou un de ses parents");
        }
        if let Ok(rel) = path.strip_prefix(home) {
            let first = rel
                .components()
                .next()
                .map(|c| c.as_os_str().to_string_lossy().into_owned());
            if let Some(first) = first {
                if HOME_SECRETS.contains(&first.as_str()) {
                    return Some("clés et identifiants");
                }
                for (dir, allowed) in HOME_APP_DATA {
                    if first.eq_ignore_ascii_case(dir) {
                        let ok = allowed.iter().any(|a| {
                            let a = home.join(a);
                            path.starts_with(&a) && path != a
                        });
                        if !ok {
                            return Some("données d'applications");
                        }
                    }
                }
            }
        }
    }

    // Application bundles: removing an app is the OS installer's job.
    if path.extension().is_some_and(|e| e == "app")
        || path
            .ancestors()
            .any(|a| a.extension().is_some_and(|e| e == "app"))
    {
        return Some("application installée");
    }
    None
}

/// May the *content* of this cache folder be emptied? The folder must be in
/// the user's home and not protected itself once we look inside it.
pub fn cache_root_allowed(root: &Path) -> bool {
    let Some(home) = home() else { return false };
    root.starts_with(&home) && root != home && protected(&root.join("x")).is_none()
}

/// Folders whose direct children are per-application data, relative to home.
const APP_DATA_BASES: &[&str] = &[
    // macOS
    "Library/Application Support",
    "Library/Caches",
    "Library/Logs",
    "Library/Preferences",
    "Library/Containers",
    "Library/Application Scripts",
    "Library/Saved Application State",
    "Library/HTTPStorages",
    "Library/WebKit",
    "Library/LaunchAgents",
    // Linux
    ".config",
    ".local/share",
    ".cache",
    ".var/app",
    "snap",
    // Windows
    "AppData/Roaming",
    "AppData/Local",
];

/// May this leftover of an uninstalled application go to the trash?
///
/// Only a direct child of a known per-application data folder qualifies (or a
/// grandchild under `AppData`, where data is grouped by publisher). Apple's
/// own data, the data folders themselves and anything outside the user's
/// home are refused.
pub fn uninstall_allowed(path: &Path, home: &Path) -> bool {
    let path = normalize(path);
    let Ok(rel) = path.strip_prefix(home) else {
        return false;
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.is_empty() || name.starts_with("com.apple.") || HOME_SECRETS.contains(&name.as_str()) {
        return false;
    }
    APP_DATA_BASES.iter().any(|base| {
        let base = Path::new(base);
        let parent = rel.parent();
        parent == Some(base)
            || (base.starts_with("AppData") && parent.and_then(Path::parent) == Some(base))
    })
}

/// May this installed application go to the trash? Only `.app` bundles in
/// the Applications folders, and AppImages in the user's home.
pub fn app_bundle_allowed(path: &Path, home: &Path) -> bool {
    let path = normalize(path);
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    match ext.as_str() {
        "app" => {
            parent == Path::new("/Applications")
                || parent == Path::new("/Applications/Utilities")
                || parent == home.join("Applications")
        }
        "appimage" => path.starts_with(home) && parent != *home,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_paths() {
        let h = Path::new("/Users/alice");
        let ok = |s: &str| uninstall_allowed(Path::new(s), h);
        assert!(ok("/Users/alice/Library/Application Support/Slack"));
        assert!(ok(
            "/Users/alice/Library/Preferences/com.tinyspeck.slackmacgap.plist"
        ));
        assert!(ok("/Users/alice/.config/obsidian"));
        assert!(ok("/Users/alice/AppData/Roaming/Acme/Tool"));
        assert!(
            !ok("/Users/alice/Library/Application Support"),
            "the base itself"
        );
        assert!(!ok(
            "/Users/alice/Library/Application Support/Slack/../../Mail"
        ));
        assert!(!ok("/Users/alice/Library/Containers/com.apple.Safari"));
        assert!(!ok("/Users/alice/Documents/Slack"));
        assert!(!ok("/Users/alice/.config/x/y"), "too deep");
        assert!(!ok("/Library/Application Support/Slack"), "outside home");

        let app = |s: &str| app_bundle_allowed(Path::new(s), h);
        assert!(app("/Applications/Slack.app"));
        assert!(app("/Users/alice/Applications/Tool.app"));
        assert!(!app("/System/Applications/Mail.app"));
        assert!(!app("/Applications"));
        assert!(!app("/Applications/Slack.app/Contents/MacOS/Slack"));
        assert!(app("/Users/alice/Applications/Tool.AppImage"));
    }

    #[test]
    #[cfg(not(windows))]
    fn system_paths_are_protected() {
        let h = Path::new("/Users/alice");
        let p = |s: &str| protected_with_home(Path::new(s), Some(h));
        assert!(p("/").is_some());
        assert!(p("/System/Library/Kernels").is_some());
        assert!(p("/usr/local/bin/tool").is_some());
        assert!(p("/Library/Application Support/x").is_some());
        assert!(p("/Applications/Safari.app").is_some());
        assert!(p("/Volumes/NAS").is_some());
        assert!(p("/Users").is_some());
        assert!(p("/Users/alice").is_some());
        assert!(p("/Users/alice/../../etc/passwd").is_some());
        assert!(p("/Users/alice/.ssh/id_ed25519").is_some());
        assert!(p("/Users/alice/Movies/Tools.app/Contents/x").is_some());
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn macos_library_only_caches() {
        let h = Path::new("/Users/alice");
        let p = |s: &str| protected_with_home(Path::new(s), Some(h));
        assert!(p("/Users/alice/Library/Mail/V10").is_some());
        assert!(
            p("/Users/alice/Library/Caches").is_some(),
            "the folder itself stays"
        );
        assert!(p("/Users/alice/Library/Caches/Google/Chrome").is_none());
    }

    #[test]
    #[cfg(not(windows))]
    fn user_data_is_allowed() {
        let h = Path::new("/Users/alice");
        let p = |s: &str| protected_with_home(Path::new(s), Some(h));
        assert!(p("/Users/alice/Movies/clip.mov").is_none());
        assert!(p("/Users/alice/dev/app/node_modules").is_none());
        assert!(p("/Volumes/NAS/backup/old.zip").is_none());
    }
}
