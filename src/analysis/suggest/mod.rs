//! Optimisation suggestions: the "smart" part of Marge.
//!
//! Each detector looks at the scanned tree and proposes a set of items with
//! an estimated saving and an action (move to trash or run a script).
//! Detectors are cheap heuristics ([`heuristics`]), except duplicate
//! detection ([`duplicates`], sampled hashing) and video probing ([`video`],
//! `ffprobe` when available).

mod duplicates;
mod heuristics;
pub mod video;

use std::path::Path;
use std::sync::atomic::AtomicBool;

pub use video::ffprobe_available;

use crate::analysis::model::{NodeId, ROOT, Tree};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    CompressVideo,
    Duplicates,
    BuildArtifacts,
    Forgotten,
    Outliers,
    Installers,
    UncompressedMedia,
    LargeLogs,
    TempFiles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Items can be moved to the trash.
    Trash,
    /// Each item carries a shell command (conversion / compression).
    Script,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub node: NodeId,
    pub note: String,
    pub savings: u64,
    pub command: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Suggestion {
    pub kind: Kind,
    pub title: String,
    pub detail: String,
    pub action: Action,
    pub items: Vec<Item>,
    pub savings: u64,
    pub severity: Severity,
}

impl Suggestion {
    pub fn new(kind: Kind, title: &str, detail: String, action: Action, items: Vec<Item>) -> Self {
        let savings = items.iter().map(|i| i.savings).sum();
        let mut s = Suggestion {
            kind,
            title: title.into(),
            detail,
            action,
            items,
            savings,
            severity: Severity::Low,
        };
        s.refresh();
        s
    }

    /// Recompute totals after items were removed.
    pub fn refresh(&mut self) {
        self.savings = self.items.iter().map(|i| i.savings).sum();
        self.severity = if self.savings >= 10 << 30 {
            Severity::High
        } else if self.savings >= 1 << 30 {
            Severity::Medium
        } else {
            Severity::Low
        };
    }

    /// Shell script running every item command.
    pub fn script(&self) -> String {
        let mut out = String::new();
        if cfg!(windows) {
            out.push_str("# Script PowerShell généré par Marge\n");
        } else {
            out.push_str("#!/usr/bin/env bash\n# Script généré par Marge — les originaux sont conservés.\nset -u\n");
        }
        for item in &self.items {
            if let Some(cmd) = &item.command {
                out.push_str(cmd);
                out.push('\n');
            }
        }
        out
    }
}

pub struct Config {
    pub now: i64,
    pub probe_videos: bool,
    pub hash_duplicates: bool,
}

/// Quote a path for the shell of the current platform.
pub fn shell_quote(p: &Path) -> String {
    let s = p.display().to_string();
    if cfg!(windows) {
        format!("'{}'", s.replace('\'', "''"))
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

fn with_suffix(p: &Path, suffix: &str, ext: &str) -> std::path::PathBuf {
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    p.with_file_name(format!("{stem}{suffix}.{ext}"))
}

/// Smallest file a suggestion may propose. Small files are rarely worth the
/// risk: they are often markers, locks or caches that an application or the
/// system expects to find.
pub const MIN_ITEM_SIZE: u64 = 1 << 20;

/// Is `id` inside a hidden folder (name starting with a dot) below the scan
/// root? Hidden folders hold application state (`~/.ollama`, `~/.vagrant.d`,
/// `.git`…), never touched by suggestions. With `include_self`, the item's own
/// name counts too.
fn in_hidden_folder(tree: &Tree, id: NodeId, include_self: bool) -> bool {
    let chain = tree.ancestry(id);
    let end = if include_self {
        chain.len()
    } else {
        chain.len() - 1
    };
    chain[..end]
        .iter()
        .filter(|&&a| a != ROOT)
        .any(|&a| tree.node(a).name.starts_with('.'))
}

/// May this item be proposed at all?
fn proposable(tree: &Tree, kind: Kind, id: NodeId) -> bool {
    // Regenerable caches such as `.venv` or `.gradle` are hidden by name.
    let include_self = kind != Kind::BuildArtifacts;
    tree.node(id).size >= MIN_ITEM_SIZE
        && !in_hidden_folder(tree, id, include_self)
        && crate::safety::protected(&tree.path(id)).is_none()
        && !crate::video::transcode::in_quarantine(&tree.path(id))
}

/// Run every detector. `cancel` stops the expensive ones early.
pub fn analyze(tree: &Tree, cfg: &Config, cancel: &AtomicBool) -> Vec<Suggestion> {
    let mut out = Vec::new();
    let files = tree.files_under(ROOT);

    out.extend(video::compress_videos(tree, &files, cfg, cancel));
    if cfg.hash_duplicates {
        out.extend(duplicates::duplicates(tree, &files, cancel));
    }
    out.extend(heuristics::build_artifacts(tree, cfg));
    out.extend(heuristics::forgotten(tree, &files, cfg));
    out.extend(heuristics::outliers(tree, &files, cfg));
    out.extend(heuristics::installers(tree, &files, cfg));
    out.extend(heuristics::uncompressed_media(tree, &files));
    out.extend(heuristics::large_logs(tree, &files, cfg));
    out.extend(heuristics::temp_files(tree, &files, cfg));

    // Never propose small files, hidden application folders, or anything
    // inside system or application folders.
    for s in &mut out {
        let kind = s.kind;
        s.items.retain(|i| proposable(tree, kind, i.node));
        s.refresh();
    }
    out.retain(|s| !s.items.is_empty());
    out.sort_by_key(|s| std::cmp::Reverse(s.savings));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::scan::{ScanOptions, scan};
    use std::fs;
    use std::sync::Arc;
    use std::time::{Duration, SystemTime};

    fn age(path: &Path, days: u64) {
        let t = SystemTime::now() - Duration::from_secs(days * 86_400);
        let f = fs::File::options().write(true).open(path).unwrap();
        f.set_times(fs::FileTimes::new().set_modified(t).set_accessed(t))
            .unwrap();
    }

    #[test]
    fn detects_common_cases() {
        let dir = crate::util::test_dir();
        let r = dir.path();
        fs::create_dir_all(r.join("proj/node_modules/lib")).unwrap();
        fs::write(r.join("proj/package.json"), "{}").unwrap();
        fs::write(r.join("proj/node_modules/lib/x.js"), vec![7u8; 2 << 20]).unwrap();
        // Duplicates.
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        fs::write(r.join("a.bin"), &data).unwrap();
        fs::write(r.join("b.bin"), &data).unwrap();
        // Temp file, a week old.
        fs::write(r.join("dl.crdownload"), vec![1u8; 2 << 20]).unwrap();
        age(&r.join("dl.crdownload"), 10);

        let tree = scan(r, &ScanOptions::default(), Arc::default()).unwrap();
        let cfg = Config {
            now: crate::util::now(),
            probe_videos: false,
            hash_duplicates: true,
        };
        let s = analyze(&tree, &cfg, &AtomicBool::new(false));
        let kinds: Vec<Kind> = s.iter().map(|s| s.kind).collect();
        assert!(kinds.contains(&Kind::BuildArtifacts), "{kinds:?}");
        assert!(kinds.contains(&Kind::Duplicates), "{kinds:?}");
        assert!(kinds.contains(&Kind::TempFiles), "{kinds:?}");

        let dup = s.iter().find(|s| s.kind == Kind::Duplicates).unwrap();
        assert_eq!(dup.items.len(), 1);
        assert_eq!(dup.savings, 3_000_000);
    }

    #[test]
    fn small_files_and_hidden_folders_are_never_proposed() {
        let dir = crate::util::test_dir();
        let r = dir.path();
        // Old temporary files: one tiny, one inside a hidden app folder.
        fs::write(r.join("petit.tmp"), b"lock").unwrap();
        age(&r.join("petit.tmp"), 30);
        fs::create_dir_all(r.join(".appdata")).unwrap();
        fs::write(r.join(".appdata/gros.tmp"), vec![1u8; 2 << 20]).unwrap();
        age(&r.join(".appdata/gros.tmp"), 30);
        // Same content twice, but small: not a duplicate worth proposing.
        fs::write(r.join("a.cfg"), vec![3u8; 1000]).unwrap();
        fs::write(r.join("b.cfg"), vec![3u8; 1000]).unwrap();
        // A regenerable cache hidden by name is still proposed.
        fs::create_dir_all(r.join(".venv/lib")).unwrap();
        fs::write(r.join(".venv/lib/big.so"), vec![2u8; 60 << 20]).unwrap();

        let tree = scan(r, &ScanOptions::default(), Arc::default()).unwrap();
        let cfg = Config {
            now: crate::util::now(),
            probe_videos: false,
            hash_duplicates: true,
        };
        let s = analyze(&tree, &cfg, &AtomicBool::new(false));
        let kinds: Vec<Kind> = s.iter().map(|s| s.kind).collect();
        assert!(!kinds.contains(&Kind::TempFiles), "{kinds:?}");
        assert!(!kinds.contains(&Kind::Duplicates), "{kinds:?}");
        assert!(kinds.contains(&Kind::BuildArtifacts), "{kinds:?}");
        for sugg in &s {
            for item in &sugg.items {
                assert!(tree.node(item.node).size >= MIN_ITEM_SIZE);
            }
        }
    }

    /// With hidden entries skipped (the default), a heavy `.venv` is still
    /// scanned and offered, while other hidden folders are left out.
    #[test]
    fn hidden_skipped_but_regenerable_caches_kept() {
        let dir = crate::util::test_dir();
        let r = dir.path();
        fs::create_dir_all(r.join("projet/.venv/lib")).unwrap();
        fs::write(r.join("projet/.venv/lib/big.so"), vec![2u8; 60 << 20]).unwrap();
        fs::create_dir_all(r.join(".secret")).unwrap();
        fs::write(r.join(".secret/gros.bin"), vec![1u8; 5 << 20]).unwrap();

        let opts = ScanOptions {
            skip_hidden: true,
            ..ScanOptions::default()
        };
        let tree = scan(r, &opts, Arc::default()).unwrap();
        assert!(
            tree.find(&r.join(".secret")).is_none(),
            "hidden folder skipped"
        );
        assert!(tree.find(&r.join("projet/.venv")).is_some(), "cache kept");
        let cfg = Config {
            now: crate::util::now(),
            probe_videos: false,
            hash_duplicates: false,
        };
        let s = analyze(&tree, &cfg, &AtomicBool::new(false));
        let caches = s
            .iter()
            .find(|s| s.kind == Kind::BuildArtifacts)
            .expect("caches");
        assert_eq!(caches.items.len(), 1);
    }

    /// A share opened from GNOME Files lives under /run/user/<uid>/gvfs: its
    /// files must get the same suggestions as anywhere else.
    #[test]
    fn shares_mounted_under_run_get_suggestions() {
        let dir = crate::util::test_dir();
        let r = dir.path();
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        fs::write(r.join("a.bin"), &data).unwrap();
        fs::write(r.join("b.bin"), &data).unwrap();
        fs::write(r.join("dl.crdownload"), vec![1u8; 2 << 20]).unwrap();
        age(&r.join("dl.crdownload"), 10);

        let mut tree = scan(r, &ScanOptions::default(), Arc::default()).unwrap();
        // Same files, as seen through the share (paths only, never touched).
        tree.root_path = "/run/user/1000/gvfs/smb-share:server=nas,share=films".into();
        let cfg = Config {
            now: crate::util::now(),
            probe_videos: false,
            hash_duplicates: false,
        };
        let s = analyze(&tree, &cfg, &AtomicBool::new(false));
        let kinds: Vec<Kind> = s.iter().map(|s| s.kind).collect();
        assert!(kinds.contains(&Kind::TempFiles), "{kinds:?}");
    }

    #[test]
    fn quoting() {
        if !cfg!(windows) {
            assert_eq!(shell_quote(Path::new("/a/l'b")), r"'/a/l'\''b'");
        }
    }
}
