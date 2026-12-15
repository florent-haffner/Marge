//! macOS: `.app` bundles in the Applications folders, read from `Info.plist`.

use std::path::{Path, PathBuf};

use super::{App, Removal, Source, clean_name};
use crate::system::fs::dir_size;
use crate::system::places::home;

pub(super) fn platform_discover() -> Vec<App> {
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
