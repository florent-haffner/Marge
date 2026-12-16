//! Parallel file system scanner.
//!
//! The scan walks the target directory with rayon (one task per directory
//! entry), never follows symbolic links, and reports live progress through
//! atomics so the UI can display it without locking. File sizes are the
//! space really taken on disk (see [`crate::system::fs::disk_usage`]), each hard
//! linked file counted once.

use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use rayon::prelude::*;

use crate::analysis::model::{Category, Node, NodeId, Tree, extension_of};
use crate::system::fs::HardLinks;
use crate::{Error, Result};

#[derive(Debug, Clone, Default)]
pub struct ScanOptions {
    /// Do not descend into other mounted file systems (Unix only).
    pub same_filesystem: bool,
    /// Skip entries whose name starts with a dot, except the regenerable
    /// caches of [`REGENERABLE_HIDDEN`], which suggestions offer to remove.
    pub skip_hidden: bool,
}

/// Hidden folders that are regenerable build caches: still scanned when
/// hidden entries are skipped, so that their space shows up and the
/// suggestions can offer them (`suggest::heuristics::build_artifacts`).
pub const REGENERABLE_HIDDEN: [&str; 10] = [
    ".venv",
    ".tox",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".gradle",
    ".next",
    ".nuxt",
    ".parcel-cache",
    ".turbo",
];

/// Is this entry left out when hidden entries are skipped?
pub fn hidden_skipped(name: &str) -> bool {
    name.starts_with('.') && !REGENERABLE_HIDDEN.contains(&name)
}

/// Live counters shared between the scanner and the UI.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    pub bytes: AtomicU64,
    pub errors: AtomicU64,
    pub cancel: AtomicBool,
    pub current: Mutex<String>,
}

impl Progress {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Pseudo file systems and duplicated views that must never be walked
/// when they are *below* the scan root.
const EXCLUDED: &[&str] = &[
    "/proc",
    "/sys",
    "/dev",
    "/run",
    "/System/Volumes",
    "/private/var/vm",
    "/Volumes",
    "/mnt",
    "/media",
];

struct RawNode {
    name: String,
    is_dir: bool,
    size: u64,
    mtime: i64,
    atime: i64,
    children: Vec<RawNode>,
}

struct Ctx<'a> {
    progress: &'a Progress,
    opts: &'a ScanOptions,
    root: &'a Path,
    links: HardLinks,
    #[cfg_attr(not(unix), allow(dead_code))]
    root_dev: Option<u64>,
}

pub fn unix_secs(t: std::io::Result<SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(unix)]
fn device_of(md: &Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(md.dev())
}

#[cfg(not(unix))]
fn device_of(_md: &Metadata) -> Option<u64> {
    None
}

fn scan_dir(path: &Path, ctx: &Ctx<'_>) -> Vec<RawNode> {
    if ctx.progress.cancelled() {
        return Vec::new();
    }
    let entries: Vec<fs::DirEntry> = match fs::read_dir(path) {
        Ok(rd) => rd
            .filter_map(|e| match e {
                Ok(e) => Some(e),
                Err(_) => {
                    ctx.progress.errors.fetch_add(1, Ordering::Relaxed);
                    None
                }
            })
            .collect(),
        Err(_) => {
            ctx.progress.errors.fetch_add(1, Ordering::Relaxed);
            return Vec::new();
        }
    };

    if let Ok(mut cur) = ctx.progress.current.try_lock() {
        *cur = path.display().to_string();
    }

    entries
        .into_par_iter()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if ctx.opts.skip_hidden && hidden_skipped(&name) {
                return None;
            }
            // `DirEntry::metadata` does not follow symlinks.
            let md = match entry.metadata() {
                Ok(md) => md,
                Err(_) => {
                    ctx.progress.errors.fetch_add(1, Ordering::Relaxed);
                    return None;
                }
            };
            let ft = md.file_type();
            if ft.is_symlink() {
                return None;
            }
            let mtime = unix_secs(md.modified());
            let atime = unix_secs(md.accessed());
            if ft.is_dir() {
                let child_path = entry.path();
                if child_path != ctx.root && EXCLUDED.iter().any(|ex| child_path == Path::new(ex)) {
                    return None;
                }
                if ctx.opts.same_filesystem
                    && let (Some(root), Some(dev)) = (ctx.root_dev, device_of(&md))
                    && root != dev
                {
                    return None;
                }
                ctx.progress.dirs.fetch_add(1, Ordering::Relaxed);
                let children = scan_dir(&child_path, ctx);
                Some(RawNode {
                    name,
                    is_dir: true,
                    size: 0,
                    mtime,
                    atime,
                    children,
                })
            } else {
                // Disk usage, not the apparent length: a sparse VM disk
                // would otherwise outweigh the whole drive. Of several hard
                // links to one file, whichever the walk meets first carries
                // the size.
                let size = ctx.links.size(&md);
                ctx.progress.files.fetch_add(1, Ordering::Relaxed);
                ctx.progress.bytes.fetch_add(size, Ordering::Relaxed);
                Some(RawNode {
                    name,
                    is_dir: false,
                    size,
                    mtime,
                    atime,
                    children: Vec::new(),
                })
            }
        })
        .collect()
}

/// Turn the recursive raw tree into a flat arena, aggregating sizes and
/// sorting children by decreasing size.
fn flatten(raw: RawNode, parent: Option<NodeId>, nodes: &mut Vec<Node>) -> NodeId {
    let id = nodes.len() as NodeId;
    let category = if raw.is_dir {
        Category::Other
    } else {
        Category::from_extension(extension_of(&raw.name).as_deref())
    };
    nodes.push(Node {
        name: raw.name.into_boxed_str(),
        parent,
        children: Vec::new(),
        size: raw.size,
        files: u64::from(!raw.is_dir),
        dirs: 0,
        mtime: raw.mtime,
        atime: raw.atime,
        is_dir: raw.is_dir,
        category,
        alive: true,
    });
    if raw.is_dir {
        let mut children = Vec::with_capacity(raw.children.len());
        let (mut size, mut files, mut dirs, mut mtime) = (0u64, 0u64, 0u64, raw.mtime);
        for child in raw.children {
            let cid = flatten(child, Some(id), nodes);
            let c = &nodes[cid as usize];
            size += c.size;
            files += c.files;
            dirs += c.dirs + u64::from(c.is_dir);
            mtime = mtime.max(c.mtime);
            children.push(cid);
        }
        children.sort_by(|&a, &b| nodes[b as usize].size.cmp(&nodes[a as usize].size));
        let n = &mut nodes[id as usize];
        n.children = children;
        n.size = size;
        n.files = files;
        n.dirs = dirs;
        n.mtime = mtime;
    }
    id
}

/// Scan `root` synchronously. Meant to be run on a background thread.
pub fn scan(root: &Path, opts: &ScanOptions, progress: Arc<Progress>) -> Result<Tree> {
    let root: PathBuf = crate::system::fs::canonical(root).unwrap_or_else(|_| root.to_path_buf());
    let md = fs::metadata(&root).map_err(|e| Error::io(&root, e))?;
    if !md.is_dir() {
        return Err(Error::NotADirectory { path: root });
    }

    // Deep trees recurse on worker threads: give them a generous stack.
    let pool = rayon::ThreadPoolBuilder::new()
        .stack_size(16 * 1024 * 1024)
        .build()
        .map_err(|e| Error::Thread(e.into()))?;

    let ctx = Ctx {
        progress: &progress,
        opts,
        root: &root,
        links: HardLinks::default(),
        root_dev: device_of(&md),
    };
    let children = pool.install(|| scan_dir(&root, &ctx));
    let raw = RawNode {
        name: root.display().to_string(),
        is_dir: true,
        size: 0,
        mtime: unix_secs(md.modified()),
        atime: unix_secs(md.accessed()),
        children,
    };
    let mut nodes = Vec::with_capacity(
        (progress.files.load(Ordering::Relaxed) + progress.dirs.load(Ordering::Relaxed) + 1)
            as usize,
    );
    flatten(raw, None, &mut nodes);

    Ok(Tree {
        nodes,
        root_path: root,
        errors: progress.errors.load(Ordering::Relaxed),
    })
}

/// Result sent back from the scan thread.
pub struct ScanOutcome {
    pub result: Result<Tree>,
    pub elapsed: std::time::Duration,
    pub cancelled: bool,
}

/// Spawn the scan on a background thread. `on_done` is called from that
/// thread once finished (used to wake the UI).
pub fn spawn(
    root: PathBuf,
    opts: ScanOptions,
    progress: Arc<Progress>,
    on_done: impl FnOnce(ScanOutcome) + Send + 'static,
) -> Result<()> {
    std::thread::Builder::new()
        .name("marge-scan".into())
        .spawn(move || {
            let start = Instant::now();
            let result = scan(&root, &opts, progress.clone());
            on_done(ScanOutcome {
                result,
                elapsed: start.elapsed(),
                cancelled: progress.cancelled(),
            });
        })
        .map(|_| ())
        .map_err(|e| Error::Thread(e.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_and_aggregates() {
        let dir = crate::system::fs::test_dir();
        let root = dir.path();
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/big.mp4"), vec![0u8; 4096]).unwrap();
        fs::write(root.join("a/small.txt"), b"hello").unwrap();
        fs::write(root.join("top.bin"), vec![1u8; 100]).unwrap();

        let tree = scan(root, &ScanOptions::default(), Arc::default()).unwrap();
        let r = tree.root();
        assert_eq!(r.size, 4096 + 5 + 100);
        assert_eq!(r.files, 3);
        assert_eq!(r.dirs, 2);
        // Children are sorted by size, biggest first.
        assert_eq!(&*tree.node(r.children[0]).name, "a");

        let video = tree.find(&tree.root_path.join("a/b/big.mp4")).unwrap();
        assert_eq!(tree.node(video).category, Category::Video);
        assert!(tree.path(video).ends_with("a/b/big.mp4"));
    }

    #[cfg(unix)]
    #[test]
    fn sparse_files_count_their_allocated_blocks() {
        let dir = crate::system::fs::test_dir();
        let root = dir.path();
        // 64 GiB announced, 4 KiB written: a VM disk image in miniature.
        let mut f = fs::File::create(root.join("disk.raw")).unwrap();
        std::io::Write::write_all(&mut f, &[1u8; 4096]).unwrap();
        f.set_len(64 << 30).unwrap();
        fs::write(root.join("real.bin"), vec![7u8; 8192]).unwrap();

        let tree = scan(root, &ScanOptions::default(), Arc::default()).unwrap();
        assert!(tree.root().size < 1 << 20, "size: {}", tree.root().size);
    }

    #[cfg(unix)]
    #[test]
    fn hard_links_are_counted_once() {
        let dir = crate::system::fs::test_dir();
        let root = dir.path();
        fs::create_dir_all(root.join("blobs")).unwrap();
        fs::create_dir_all(root.join("bundles")).unwrap();
        fs::write(root.join("blobs/model"), vec![3u8; 10_000]).unwrap();
        fs::hard_link(root.join("blobs/model"), root.join("bundles/model.gguf")).unwrap();

        let tree = scan(root, &ScanOptions::default(), Arc::default()).unwrap();
        assert_eq!(tree.root().size, 10_000);
        assert_eq!(tree.root().files, 2);
        assert_eq!(crate::system::fs::dir_size(root), Some((10_000, 2)));
    }

    #[test]
    fn remove_updates_ancestors() {
        let dir = crate::system::fs::test_dir();
        let root = dir.path();
        fs::create_dir_all(root.join("x")).unwrap();
        fs::write(root.join("x/f1"), vec![0u8; 10]).unwrap();
        fs::write(root.join("x/f2"), vec![0u8; 20]).unwrap();
        let mut tree = scan(root, &ScanOptions::default(), Arc::default()).unwrap();
        let f2 = tree.find(&tree.root_path.join("x/f2")).unwrap();
        tree.remove(f2);
        assert_eq!(tree.root().size, 10);
        assert_eq!(tree.root().files, 1);
        assert_eq!(tree.files_under(0).len(), 1);
    }
}
