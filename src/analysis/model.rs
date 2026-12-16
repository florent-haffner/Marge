//! In-memory representation of a scanned file system tree.
//!
//! Nodes live in a flat arena (`Vec<Node>`) and reference each other by index,
//! which keeps memory compact and makes subtree traversal cheap.

use crate::i18n::tr;
use std::path::{Path, PathBuf};

pub type NodeId = u32;

pub const ROOT: NodeId = 0;

/// Coarse file category, inferred from the extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Video,
    Image,
    Audio,
    Document,
    Archive,
    Code,
    Application,
    System,
    Other,
}

impl Category {
    pub const ALL: [Category; 9] = [
        Category::Video,
        Category::Image,
        Category::Audio,
        Category::Document,
        Category::Archive,
        Category::Code,
        Category::Application,
        Category::System,
        Category::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Video => tr("Vidéos"),
            Category::Image => tr("Images"),
            Category::Audio => tr("Audio"),
            Category::Document => tr("Documents"),
            Category::Archive => tr("Archives"),
            Category::Code => tr("Code & données"),
            Category::Application => tr("Applications"),
            Category::System => tr("Système & cache"),
            Category::Other => tr("Autres"),
        }
    }

    pub fn from_extension(ext: Option<&str>) -> Category {
        let Some(ext) = ext else {
            return Category::Other;
        };
        match ext {
            "mp4" | "m4v" | "mov" | "mkv" | "avi" | "wmv" | "flv" | "webm" | "mpg" | "mpeg"
            | "m2ts" | "mts" | "ts" | "3gp" | "vob" | "ogv" | "dv" | "mxf" | "braw" | "r3d" => {
                Category::Video
            }
            "jpg" | "jpeg" | "png" | "gif" | "bmp" | "tif" | "tiff" | "webp" | "heic" | "heif"
            | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "orf" | "rw2" | "psd" | "svg"
            | "ico" | "avif" | "exr" => Category::Image,
            "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "opus" | "aiff" | "aif" | "wma"
            | "alac" | "mid" | "midi" => Category::Audio,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
            | "txt" | "md" | "rtf" | "pages" | "numbers" | "key" | "epub" | "tex" => {
                Category::Document
            }
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "lz4" | "iso"
            | "dmg" | "img" | "cab" => Category::Archive,
            "rs" | "py" | "js" | "tsx" | "jsx" | "java" | "kt" | "c" | "h" | "cpp" | "hpp"
            | "go" | "rb" | "php" | "swift" | "cs" | "html" | "css" | "scss" | "json" | "yaml"
            | "yml" | "toml" | "xml" | "csv" | "parquet" | "sql" | "sh" | "ipynb" | "r" | "db"
            | "sqlite" | "npy" | "h5" | "pkl" | "pt" | "onnx" | "safetensors" => Category::Code,
            "app" | "exe" | "msi" | "pkg" | "deb" | "rpm" | "appimage" | "apk" | "ipa" | "jar"
            | "dll" | "so" | "dylib" | "bin" => Category::Application,
            "log" | "tmp" | "cache" | "bak" | "old" | "swp" | "part" | "crdownload"
            | "ds_store" | "lock" | "pid" | "dat" => Category::System,
            _ => Category::Other,
        }
    }
}

/// A file or directory.
#[derive(Debug, Clone)]
pub struct Node {
    pub name: Box<str>,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    /// Apparent size in bytes (aggregated for directories).
    pub size: u64,
    /// Number of files in the subtree (1 for a file).
    pub files: u64,
    /// Number of directories in the subtree, excluding self.
    pub dirs: u64,
    /// Last modification, unix seconds (newest in subtree for directories).
    pub mtime: i64,
    /// Last access, unix seconds (best effort: many systems mount with `noatime`).
    pub atime: i64,
    pub is_dir: bool,
    pub category: Category,
    /// `false` once the node has been moved to the trash from the app.
    pub alive: bool,
}

impl Node {
    /// Most recent "touch" of the file: max(mtime, atime).
    pub fn last_used(&self) -> i64 {
        self.mtime.max(self.atime)
    }

    pub fn extension(&self) -> Option<String> {
        extension_of(&self.name)
    }
}

pub fn extension_of(name: &str) -> Option<String> {
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() || ext.is_empty() || ext.len() > 12 {
        // Dotfiles such as `.bashrc` have no extension, except `.DS_Store`.
        return if name.eq_ignore_ascii_case(".ds_store") {
            Some("ds_store".into())
        } else {
            None
        };
    }
    Some(ext.to_ascii_lowercase())
}

/// A scanned tree rooted at `root_path`.
#[derive(Debug, Clone)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub root_path: PathBuf,
    /// Entries that could not be read (permissions, broken mounts…).
    pub errors: u64,
}

impl Tree {
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id as usize]
    }

    pub fn root(&self) -> &Node {
        self.node(ROOT)
    }

    /// Absolute path of a node.
    pub fn path(&self, id: NodeId) -> PathBuf {
        let mut parts = Vec::new();
        let mut cur = id;
        while let Some(parent) = self.node(cur).parent {
            parts.push(&*self.node(cur).name);
            cur = parent;
        }
        let mut path = self.root_path.clone();
        for p in parts.iter().rev() {
            path.push(p);
        }
        path
    }

    /// Path relative to the scan root, for compact display.
    pub fn display_path(&self, id: NodeId) -> String {
        let full = self.path(id);
        match full.strip_prefix(&self.root_path) {
            Ok(rel) if rel.as_os_str().is_empty() => self.root_path.display().to_string(),
            Ok(rel) => rel.display().to_string(),
            Err(_) => full.display().to_string(),
        }
    }

    /// Chain of ancestors from the root down to `id` (inclusive).
    pub fn ancestry(&self, id: NodeId) -> Vec<NodeId> {
        let mut chain = vec![id];
        let mut cur = id;
        while let Some(p) = self.node(cur).parent {
            chain.push(p);
            cur = p;
        }
        chain.reverse();
        chain
    }

    /// Visit every live node of the subtree rooted at `id` (pre-order).
    pub fn walk(&self, id: NodeId, mut f: impl FnMut(NodeId, &Node)) {
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            let node = self.node(cur);
            if !node.alive {
                continue;
            }
            f(cur, node);
            stack.extend(node.children.iter().rev().copied());
        }
    }

    /// Ids of every live file below `id`.
    pub fn files_under(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        self.walk(id, |nid, n| {
            if !n.is_dir {
                out.push(nid);
            }
        });
        out
    }

    /// Detach a node (after it was moved to the trash) and update the
    /// aggregated counters of its ancestors.
    pub fn remove(&mut self, id: NodeId) {
        if id == ROOT || !self.node(id).alive {
            return;
        }
        let (size, files, dirs, is_dir) = {
            let n = self.node(id);
            (n.size, n.files, n.dirs, n.is_dir)
        };
        let removed_dirs = dirs + u64::from(is_dir);
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            let node = &mut self.nodes[cur as usize];
            node.alive = false;
            stack.extend(node.children.iter().copied());
        }
        let parent = self.node(id).parent;
        if let Some(p) = parent {
            self.nodes[p as usize].children.retain(|&c| c != id);
        }
        let mut cur = parent;
        while let Some(p) = cur {
            let node = &mut self.nodes[p as usize];
            node.size = node.size.saturating_sub(size);
            node.files = node.files.saturating_sub(files);
            node.dirs = node.dirs.saturating_sub(removed_dirs);
            cur = node.parent;
        }
    }

    /// Locate a node by absolute path.
    pub fn find(&self, path: &Path) -> Option<NodeId> {
        let rel = path.strip_prefix(&self.root_path).ok()?;
        let mut cur = ROOT;
        for comp in rel.components() {
            let name = comp.as_os_str().to_string_lossy();
            cur = *self
                .node(cur)
                .children
                .iter()
                .find(|&&c| *self.node(c).name == *name)?;
        }
        Some(cur)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_round_trip_through_the_tree() {
        use crate::analysis::scan::{ScanOptions, scan};
        let dir = crate::system::fs::test_dir();
        std::fs::create_dir_all(dir.path().join("a/b")).expect("mkdir");
        std::fs::write(dir.path().join("a/b/f.txt"), b"hello").expect("write");
        let tree = scan(dir.path(), &ScanOptions::default(), Default::default()).expect("scan");
        let file = dir.path().join("a/b/f.txt");
        let id = tree.find(&file).expect("found");
        assert_eq!(tree.path(id), file);
        assert_eq!(tree.node(id).name.as_ref(), "f.txt");
        let chain: Vec<&str> = tree
            .ancestry(id)
            .iter()
            .map(|&n| tree.node(n).name.as_ref())
            .collect();
        assert_eq!(chain.len(), 4, "root, a, b, f.txt: {chain:?}");
        assert_eq!(tree.files_under(ROOT), [id]);
        assert!(tree.find(&dir.path().join("a/nope")).is_none());
        assert!(tree.find(Path::new("/ailleurs")).is_none());
    }

    #[test]
    fn extensions() {
        assert_eq!(extension_of("movie.MKV").as_deref(), Some("mkv"));
        assert_eq!(extension_of(".bashrc"), None);
        assert_eq!(extension_of("README"), None);
        assert_eq!(extension_of(".DS_Store").as_deref(), Some("ds_store"));
        assert_eq!(
            Category::from_extension(Some("heic")),
            Category::Image,
            "HEIC is an image"
        );
    }
}
