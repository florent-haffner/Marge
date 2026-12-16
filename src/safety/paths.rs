//! Protected paths: the system, what the applications need, the user's keys,
//! disks and mount points.

use std::path::{Component, Path, PathBuf};

use crate::i18n::tr;
use crate::system::places::home;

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
pub(super) const HOME_SECRETS: &[&str] = &[
    ".ssh",
    ".gnupg",
    ".aws",
    ".kube",
    ".docker",
    ".password-store",
];

/// Hidden entries of the home directory hold configuration and application
/// state (shell profiles, browser and mail profiles, toolchains…): all of
/// them are protected, except the inside of these regenerable caches and
/// trash folders, the ones the cleanup tab empties.
const HOME_HIDDEN_ALLOWED: &[&str] = &[
    ".cache",
    ".local/share/Trash",
    ".npm/_cacache",
    ".cargo/registry/cache",
    ".Trash",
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

pub(super) fn normalize(path: &Path) -> PathBuf {
    // `\\?\C:\Windows` must be recognised as `C:\Windows`.
    #[cfg(windows)]
    let path = &crate::system::fs::strip_verbatim(path.to_path_buf());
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

/// Number of components of the mount point when `path` lies in a place where
/// Linux mounts what the user plugs in or opens from the file manager:
/// - `/run/media/<user>/<volume>` (udisks2: USB drives on Fedora, Arch…);
/// - `/run/user/<uid>/gvfs/<share>` (GNOME Files: SMB, SFTP, WebDAV…);
/// - `/run/user/<uid>/kio-fuse-<id>/<protocol>/<host>/<share>` (KDE Dolphin).
fn user_mount_depth(path: &Path) -> Option<usize> {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let at = |i: usize| parts.get(i).map(String::as_str);
    if at(1) != Some("run") {
        return None;
    }
    match (at(2), at(4)) {
        (Some("media"), _) if parts.len() >= 4 => Some(5),
        (Some("user"), Some("gvfs")) => Some(6),
        (Some("user"), Some(fuse)) if fuse.starts_with("kio-fuse") => Some(8),
        _ => None,
    }
}

/// Why `path` must not be deleted, or `None` when it is user data.
pub fn protected(path: &Path) -> Option<&'static str> {
    protected_with_home(path, home().as_deref())
}

fn protected_with_home(path: &Path, home: Option<&Path>) -> Option<&'static str> {
    let path = normalize(path);
    if path.parent().is_none() || path.components().count() <= 1 {
        return Some(tr("racine d'un disque"));
    }

    // Shares and drives the user mounted live under /run on Linux: their
    // content is user data, only the mount point itself is not.
    let comps = path.components().count();
    if let Some(depth) = user_mount_depth(&path) {
        return (comps <= depth).then_some(tr("point de montage"));
    }

    #[cfg(not(windows))]
    for root in SYSTEM_ROOTS {
        if path.starts_with(root) {
            return Some(tr("dossier système"));
        }
    }
    #[cfg(windows)]
    if is_windows_system(&path) {
        return Some(tr("dossier système"));
    }

    // Mount points themselves (/Volumes/X, /mnt/x, /media/user/x).
    if (path.starts_with("/Volumes") || path.starts_with("/mnt")) && comps <= 3
        || path.starts_with("/media") && comps <= 4
    {
        return Some(tr("point de montage"));
    }

    if let Some(home) = home {
        if home.starts_with(&path) {
            return Some(tr("dossier personnel ou un de ses parents"));
        }
        if let Ok(rel) = path.strip_prefix(home) {
            let first = rel
                .components()
                .next()
                .map(|c| c.as_os_str().to_string_lossy().into_owned());
            if let Some(first) = first {
                if HOME_SECRETS.contains(&first.as_str()) {
                    return Some(tr("clés et identifiants"));
                }
                for (dir, allowed) in HOME_APP_DATA {
                    if first.eq_ignore_ascii_case(dir) {
                        let ok = allowed.iter().any(|a| {
                            let a = home.join(a);
                            path.starts_with(&a) && path != a
                        });
                        if !ok {
                            return Some(tr("données d'applications"));
                        }
                    }
                }
                if first.starts_with('.') {
                    let ok = HOME_HIDDEN_ALLOWED.iter().any(|a| {
                        let a = home.join(a);
                        path.starts_with(&a) && path != a
                    });
                    if !ok {
                        return Some(tr("configuration cachée"));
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
        return Some(tr("application installée"));
    }
    None
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    // Unix paths: under Windows, /run and /media mean nothing special.
    #[cfg(unix)]
    #[test]
    fn shares_mounted_under_run_are_user_data() {
        let p = |s: &str| protected_with_home(Path::new(s), None);
        let gvfs = "/run/user/1000/gvfs/smb-share:server=nas,share=films";
        assert_eq!(p(&format!("{gvfs}/Série/S01E01.mkv")), None);
        assert_eq!(p(gvfs), Some("point de montage"));
        assert!(p("/run/user/1000/gvfs").is_some());
        assert_eq!(p("/run/media/alice/USB/photos/a.jpg"), None);
        assert_eq!(p("/run/media/alice/USB"), Some("point de montage"));
        assert_eq!(
            p("/run/user/1000/kio-fuse-AbCdEf/smb/nas/films/a.mkv"),
            None
        );
        assert_eq!(
            p("/run/user/1000/kio-fuse-AbCdEf/smb/nas/films"),
            Some("point de montage")
        );
        // The rest of /run stays protected.
        assert_eq!(p("/run/systemd/x"), Some("dossier système"));
        assert_eq!(p("/run/user/1000/bus"), Some("dossier système"));
        assert_eq!(p("/media/alice/USB"), Some("point de montage"));
        assert_eq!(p("/media/alice/USB/a.mkv"), None);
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
    fn hidden_home_entries_are_protected() {
        let h = Path::new("/home/alice");
        let p = |s: &str| protected_with_home(Path::new(s), Some(h));
        assert!(p("/home/alice/.bashrc").is_some());
        assert!(p("/home/alice/.mozilla/firefox/abc.default").is_some());
        assert!(p("/home/alice/.thunderbird").is_some());
        assert!(p("/home/alice/.steam/steam/steamapps").is_some());
        assert!(p("/home/alice/.var/app/org.gimp.GIMP").is_some());
        assert!(p("/home/alice/.cargo/bin/rg").is_some());
        assert!(p("/home/alice/.cache").is_some(), "the folder itself stays");
        assert!(p("/home/alice/.cache/pip/http").is_none());
        assert!(p("/home/alice/.npm/_cacache/content-v2").is_none());
        assert!(p("/home/alice/.cargo/registry/cache/x.crate").is_none());
        assert!(p("/home/alice/.cache/../.bashrc").is_some());
        assert!(
            p("/home/alice/dev/app/.venv").is_none(),
            "only the home's own hidden entries"
        );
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
