//! Browser files: those that may be deleted, and the one edited in place.

use std::path::Path;

use super::paths::normalize;
use crate::system::places::home;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::safety::own_firefox_backup;
    use std::path::PathBuf;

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
    fn firefox_history_only_in_a_profile() {
        let dir = crate::system::fs::test_dir();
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
}
