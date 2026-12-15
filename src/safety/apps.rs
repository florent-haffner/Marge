//! Applications: what uninstalling one may take away, and what an update of
//! Marge may replace.

use std::path::Path;

use super::paths::{HOME_SECRETS, normalize};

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
