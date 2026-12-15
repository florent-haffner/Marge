//! Safety rules: Marge never deletes or moves system files.
//!
//! Every destructive action (trash from the explorer, the file table or a
//! suggestion, cache cleanup) goes through [`protected`]. Only user data and
//! application caches are ever touched; the OS, installed software and
//! application state stay out of reach, whatever the user clicks.

use crate::i18n::tr;
use std::path::{Component, Path, PathBuf};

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
const HOME_SECRETS: &[&str] = &[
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

fn normalize(path: &Path) -> PathBuf {
    // `\\?\C:\Windows` must be recognised as `C:\Windows`.
    #[cfg(windows)]
    let path = &crate::util::strip_verbatim(path.to_path_buf());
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

/// May the *content* of this cache folder be emptied? The folder must be in
/// the user's home and not protected itself once we look inside it.
pub fn cache_root_allowed(root: &Path) -> bool {
    let Some(home) = home() else { return false };
    root.starts_with(&home) && root != home && protected(&root.join("x")).is_none()
}

/// May the old files of this temporary folder go? Only the user's own one,
/// recognised by its full path (`$TMPDIR` alone could name any folder).
/// What may go inside is decided by [`crate::cleaning::temp`] and [`temp_item_kept`].
pub fn temp_root_allowed(root: &Path) -> bool {
    let path = normalize(root);
    if cfg!(target_os = "macos") {
        // /private/var/folders/<xx>/<hash>/T
        let parts: Vec<_> = path.iter().map(|c| c.to_string_lossy()).collect();
        parts.len() == 7
            && path.starts_with("/private/var/folders")
            && parts.last().is_some_and(|l| l == "T")
    } else if cfg!(windows) {
        home().is_some_and(|h| path == normalize(&h.join("AppData").join("Local").join("Temp")))
    } else {
        path == Path::new("/tmp") || path == Path::new("/var/tmp")
    }
}

/// Packages of browser, editor and system extensions.
const EXTENSION_PACKAGES: &[&str] = &["crx", "xpi", "vsix", "safariextz", "appex", "kext", "oxt"];

/// Is this an extension, or part of one: a package, a folder named after
/// extensions, or the manifest of an unpacked one?
fn is_extension(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name.contains("extension") {
        return true;
    }
    if let Some(ext) = path.extension()
        && EXTENSION_PACKAGES.contains(&ext.to_string_lossy().to_lowercase().as_str())
    {
        return true;
    }
    name == "manifest.json"
        && path.symlink_metadata().is_ok_and(|m| m.is_file())
        // An unreadable manifest counts as an extension's.
        && std::fs::read_to_string(path).map_or(true, |s| s.contains("\"manifest_version\""))
}

/// Must this temporary item (hence the whole entry holding it) stay?
/// Extensions always; the folders of macOS and of running sessions, locks
/// and process files as well.
pub fn temp_item_kept(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    is_extension(path)
        || ["com.apple.", "systemd-private-", "ssh-", "tmux-", ".x"]
            .iter()
            .any(|p| name.starts_with(p))
        || ["lock", ".pid"].iter().any(|s| name.ends_with(s))
}

/// Is this one of the scheduler files Marge itself writes for its weekly
/// cleanup (launchd agent, systemd units)? Only those may be replaced or
/// removed when the user turns the automatic cleanup on or off.
pub fn own_schedule_file(path: &Path) -> bool {
    home().is_some_and(|h| own_schedule_file_in(path, &h))
}

fn own_schedule_file_in(path: &Path, home: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let ours = std::iter::once(crate::cleaning::autoclean::JOB)
        .chain(crate::cleaning::autoclean::LEGACY_JOBS)
        .flat_map(|job| ["plist", "service", "timer"].map(|ext| format!("{job}.{ext}")));
    let dir_ok = path.parent().is_some_and(|d| {
        d == home.join("Library/LaunchAgents") || d.ends_with("systemd/user") && d.starts_with(home)
    });
    ours.into_iter().any(|o| o == name) && dir_ok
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

/// Is this one of Marge's own state files (in its log folder)?
pub fn own_state_file(path: &Path) -> bool {
    crate::system::places::log_dir().is_some_and(|d| path.parent() == Some(d.as_path()))
}

/// Is this a video Marge is encoding in its temporary folder?
pub fn own_video_temp(path: &Path) -> bool {
    path.parent() == Some(crate::video::transcode::temp_dir().as_path())
}

/// Is this the hidden copy of an optimised video, before it takes the
/// original's name? `.relief-part` copies were left by Marge's former name.
pub fn own_video_part(path: &Path) -> bool {
    path.file_name()
        .map(|n| n.to_string_lossy())
        .is_some_and(|n| {
            n.starts_with('.') && (n.ends_with(".marge-part") || n.ends_with(".relief-part"))
        })
}

/// May the originals kept in this folder be deleted? Only a folder named as
/// Marge names them, outside protected places.
pub fn quarantine_purge_allowed(path: &Path) -> bool {
    path.file_name() == Some(std::ffi::OsStr::new(crate::video::transcode::QUARANTINE))
        && protected(path).is_none()
}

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

/// May this browser file go? Only a path listed by [`crate::browsers::privacy::rel_paths`]
/// inside a profile of that browser, itself under one of the browser's usual
/// folders in the user's home. Passwords, bookmarks and settings are never
/// in those lists, and the data of extensions never goes.
pub fn browser_data_allowed(path: &Path) -> bool {
    home().is_some_and(|h| browser_data_allowed_in(path, &h))
}

fn browser_data_allowed_in(path: &Path, home: &Path) -> bool {
    use crate::browsers::privacy::{Kind, extension_origin, origin_dirs, rel_paths};
    use crate::browsers::tabs::{Browser, session};
    let path = normalize(path);
    if !path.starts_with(home) {
        return false;
    }
    Browser::ALL.into_iter().any(|b| {
        session::roots(b, home).iter().any(|root| {
            Kind::ALL.into_iter().any(|k| {
                // In a sub-folder profile, or in the root itself (Opera).
                let listed = |path: &Path, rel: &str| {
                    let rel = Path::new(rel);
                    path.strip_prefix(root).is_ok_and(|r| {
                        r == rel
                            || r.components().count() == rel.components().count() + 1
                                && r.ends_with(rel)
                    })
                };
                rel_paths(b, k).iter().any(|rel| listed(&path, rel))
                    || path.file_name().zip(path.parent()).is_some_and(|(n, dir)| {
                        !extension_origin(&n.to_string_lossy())
                            && origin_dirs(b, k).iter().any(|rel| listed(dir, rel))
                    })
            })
        })
    })
}

/// May the history be cleared inside this database? Only the `places.sqlite`
/// of a Firefox profile, never through a link.
pub fn firefox_history_allowed(path: &Path) -> bool {
    home().is_some_and(|h| firefox_history_allowed_in(path, &h))
}

fn firefox_history_allowed_in(path: &Path, home: &Path) -> bool {
    use crate::browsers::tabs::{Browser, session};
    let path = normalize(path);
    path.starts_with(home)
        && path.file_name() == Some(std::ffi::OsStr::new(crate::browsers::firefox::PLACES))
        && path.symlink_metadata().is_ok_and(|m| m.is_file())
        && session::roots(Browser::Firefox, home)
            .iter()
            .any(|root| path.parent().and_then(Path::parent) == Some(root.as_path()))
}

/// Is this one of the copies Marge makes before clearing Firefox's history?
pub fn own_firefox_backup(path: &Path) -> bool {
    let path = normalize(path);
    path.symlink_metadata().is_ok_and(|m| m.is_dir())
        && crate::browsers::firefox::backup_dir()
            .is_some_and(|d| path.parent() == Some(d.as_path()))
}

/// May an update replace this? Only Marge itself: a `Marge.app` bundle,
/// an AppImage, or the running executable, by its own name.
pub fn update_target_allowed(path: &Path, kind: crate::release::selfupdate::Kind) -> bool {
    use crate::release::selfupdate::Kind;
    let path = normalize(path);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let running = std::env::current_exe().ok().map(|e| normalize(&e));
    match kind {
        Kind::MacBundle => name == "Marge.app",
        Kind::AppImage => name.to_lowercase().ends_with(".appimage") && path.is_file(),
        Kind::LinuxBinary => name == "Marge" && running.as_deref() == Some(path.as_path()),
        Kind::WindowsExe => {
            name.eq_ignore_ascii_case("Marge.exe") && running.as_deref() == Some(path.as_path())
        }
    }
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
    fn updates_only_replace_marge_itself() {
        use crate::release::selfupdate::Kind;
        let ok = |p: &str, k| update_target_allowed(Path::new(p), k);
        assert!(ok("/Applications/Marge.app", Kind::MacBundle));
        assert!(!ok("/Applications/Safari.app", Kind::MacBundle));
        assert!(!ok("/Applications", Kind::MacBundle));
        // Not the running executable.
        assert!(!ok("/usr/bin/Marge", Kind::LinuxBinary));
        assert!(!ok("C:\\Windows\\Marge.exe", Kind::WindowsExe));
        assert!(!ok(
            "/home/alice/Applications/ailleurs.AppImage",
            Kind::AppImage
        ));
    }

    #[test]
    fn browser_data_only_in_profiles_and_lists() {
        // The real home: under Windows the profiles come from %LOCALAPPDATA%.
        let home = home().unwrap();
        let h = home.as_path();
        let root = crate::browsers::tabs::session::roots(crate::browsers::tabs::Browser::Chrome, h)
            .into_iter()
            .next()
            .unwrap();
        let ok = |rel: &str| browser_data_allowed_in(&root.join(rel), h);
        assert!(ok("Default/History"));
        assert!(ok("Profile 2/Network/Cookies"));
        assert!(ok(
            "Default/IndexedDB/https_example.com_0.indexeddb.leveldb"
        ));
        assert!(!ok("Default/IndexedDB"), "the folder holds extensions too");
        assert!(!ok(
            "Default/IndexedDB/chrome-extension_abc_0.indexeddb.leveldb"
        ));
        assert!(!ok("Default/IndexedDB/https_example.com/deeper"));
        assert!(!ok("Default/Local Storage"));
        assert!(!ok("Default/Service Worker"));
        assert!(!ok("Default/Login Data"));
        assert!(!ok("Default/Bookmarks"));
        assert!(!ok("Default"));
        assert!(!ok("Default/sub/History"));
        assert!(!ok("Default/../../../Documents/History"));
        assert!(!browser_data_allowed_in(
            Path::new("/tmp/Default/History"),
            h
        ));
    }

    #[test]
    fn only_marge_schedule_files_are_its_own() {
        let h = Path::new("/Users/alice");
        let job = crate::cleaning::autoclean::JOB;
        let own = |s: String| own_schedule_file_in(Path::new(&s), h);
        assert!(own(format!(
            "/Users/alice/Library/LaunchAgents/{job}.plist"
        )));
        assert!(own(format!(
            "/Users/alice/.config/systemd/user/{job}.timer"
        )));
        assert!(!own(
            "/Users/alice/Library/LaunchAgents/com.other.plist".into()
        ));
        for legacy in crate::cleaning::autoclean::LEGACY_JOBS {
            assert!(own(format!(
                "/Users/alice/Library/LaunchAgents/{legacy}.plist"
            )));
        }
        assert!(!own(format!("/Library/LaunchAgents/{job}.plist")));
        assert!(!own(format!("/Users/alice/Documents/{job}.plist")));
    }

    #[test]
    fn firefox_history_only_in_a_profile() {
        let dir = crate::util::test_dir();
        let h = dir.path();
        let roots =
            crate::browsers::tabs::session::roots(crate::browsers::tabs::Browser::Firefox, h);
        let put = |p: PathBuf| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, b"x").unwrap();
            p
        };
        // Under Windows the profiles come from %APPDATA%: not the test folder.
        for root in roots.iter().filter(|r| r.starts_with(h)) {
            let ok = put(root.join("abc.default/places.sqlite"));
            assert!(firefox_history_allowed_in(&ok, h));
            let deeper = put(root.join("abc.default/x/places.sqlite"));
            assert!(!firefox_history_allowed_in(&deeper, h));
            let other = put(root.join("abc.default/key4.db"));
            assert!(!firefox_history_allowed_in(&other, h));
            assert!(!browser_data_allowed_in(&ok, h), "edited, never deleted");
        }
        let elsewhere = put(h.join("places.sqlite"));
        assert!(!firefox_history_allowed_in(&elsewhere, h));
        assert!(!own_firefox_backup(h));
    }

    #[test]
    fn only_the_users_temporary_folder() {
        let ok = |s: &str| temp_root_allowed(Path::new(s));
        assert_eq!(
            ok("/private/var/folders/s0/abc/T"),
            cfg!(target_os = "macos")
        );
        assert_eq!(ok("/tmp"), cfg!(all(unix, not(target_os = "macos"))));
        for never in [
            "/",
            "/private/var/folders/s0/abc/C",
            "/private/var/folders/s0/abc",
            "/private/var/folders/s0/abc/T/x",
            "/private/var/folders/s0/abc/T/../C",
            "/Users/alice/T",
            "/etc",
        ] {
            assert!(!ok(never), "{never}");
        }
        assert!(temp_item_kept(Path::new("/t/uBlock.CRX")));
        assert!(temp_item_kept(Path::new("/t/Extensions")));
        assert!(temp_item_kept(Path::new("/t/com.apple.mail")));
        assert!(!temp_item_kept(Path::new("/t/build.o")));
    }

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
    fn only_marge_video_files_are_its_own() {
        let q = crate::video::transcode::QUARANTINE;
        assert!(quarantine_purge_allowed(
            &Path::new("/Volumes/NAS/Séries").join(q)
        ));
        assert!(!quarantine_purge_allowed(Path::new("/Volumes/NAS/Séries")));
        assert!(!quarantine_purge_allowed(
            &Path::new("/").join(q).join("..")
        ));
        assert!(own_video_part(Path::new("/v/.ep.mp4.marge-part")));
        assert!(own_video_part(Path::new("/v/.ep.mp4.relief-part")));
        assert!(!own_video_part(Path::new("/v/ep.mp4")));
        assert!(own_video_temp(
            &crate::video::transcode::temp_dir().join("1.ep.mp4")
        ));
        assert!(!own_video_temp(Path::new("/v/ep.mp4")));
        assert!(!own_state_file(Path::new("/v/videos-en-attente.json")));
    }

    #[test]
    fn cache_roots_must_be_inside_the_home() {
        let Some(home) = crate::system::places::home() else {
            return;
        };
        assert!(!cache_root_allowed(&home), "never the whole home");
        assert!(!cache_root_allowed(&home.join(".ssh")));
        assert!(!cache_root_allowed(Path::new("/")));
        assert!(cache_root_allowed(&home.join(".cargo/registry/cache")));
        if cfg!(target_os = "macos") {
            assert!(cache_root_allowed(&home.join("Library/Caches/Homebrew")));
            assert!(!cache_root_allowed(&home.join("Library/Mail")));
        }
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
