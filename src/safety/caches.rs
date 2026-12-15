//! Cache and temporary folders whose content may go.

use std::path::Path;

use super::paths::{normalize, protected};
use crate::system::places::home;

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
