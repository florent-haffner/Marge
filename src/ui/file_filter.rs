//! Filters of the file table: which files below the focus are listed, and in
//! what order. Kept apart from the view because the app state holds one and
//! the overview builds them from its clicks.

use crate::model::{Category, Node, NodeId, Tree};
use crate::stats::DAY;

/// Default filter: only big files nobody has used for a year. Listing every
/// file of a home folder (hundreds of thousands) invites a disastrous "trash
/// them all"; the user widens the filter on purpose.
pub const CAREFUL_MIN_MB: u32 = 1024;
pub const CAREFUL_IDLE_DAYS: u32 = 365;

/// Sort column of the file table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Size,
    Name,
    Modified,
    Accessed,
}

/// Filters of the file table (also set by clicks in the overview). The
/// default is the careful one ([`CAREFUL_MIN_MB`], [`CAREFUL_IDLE_DAYS`]);
/// [`FileFilter::all`] lists everything.
#[derive(Debug, Clone, PartialEq)]
pub struct FileFilter {
    pub text: String,
    pub category: Option<Category>,
    pub min_mb: u32,
    pub older_than_days: u32,
    pub sort: SortKey,
    pub desc: bool,
}

impl Default for FileFilter {
    fn default() -> Self {
        Self {
            min_mb: CAREFUL_MIN_MB,
            older_than_days: CAREFUL_IDLE_DAYS,
            ..Self::all()
        }
    }
}

impl FileFilter {
    /// No restriction: every file, biggest first.
    pub fn all() -> Self {
        Self {
            text: String::new(),
            category: None,
            min_mb: 0,
            older_than_days: 0,
            sort: SortKey::Size,
            desc: true,
        }
    }

    /// Does this file pass the filters (`now` in unix seconds)?
    pub fn matches(&self, n: &Node, now: i64) -> bool {
        let needle = self.text.to_lowercase();
        (needle.is_empty() || n.name.to_lowercase().contains(&needle))
            && self.category.is_none_or(|c| c == n.category)
            && n.size >= u64::from(self.min_mb) << 20
            && (self.older_than_days == 0
                || now - n.last_used() > i64::from(self.older_than_days) * DAY)
    }

    /// Files below `focus` that pass the filters, sorted.
    pub fn apply(&self, tree: &Tree, focus: NodeId, now: i64) -> Vec<NodeId> {
        let mut v: Vec<NodeId> = tree
            .files_under(focus)
            .into_iter()
            .filter(|&id| self.matches(tree.node(id), now))
            .collect();
        match self.sort {
            SortKey::Size => v.sort_unstable_by_key(|&id| tree.node(id).size),
            SortKey::Name => v.sort_unstable_by_key(|&id| tree.node(id).name.to_lowercase()),
            SortKey::Modified => v.sort_unstable_by_key(|&id| tree.node(id).mtime),
            SortKey::Accessed => v.sort_unstable_by_key(|&id| tree.node(id).atime),
        }
        if self.desc {
            v.reverse();
        }
        v
    }

    /// Click on a column header: same column flips the order, a new column
    /// starts descending (ascending for names).
    pub fn sort_by(&mut self, key: SortKey) {
        if self.sort == key {
            self.desc = !self.desc;
        } else {
            self.sort = key;
            self.desc = key != SortKey::Name;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ROOT;

    fn file(name: &str, size: u64, mtime: i64, category: Category) -> Node {
        Node {
            name: name.into(),
            parent: Some(ROOT),
            children: Vec::new(),
            size,
            files: 1,
            dirs: 0,
            mtime,
            atime: mtime,
            is_dir: false,
            category,
            alive: true,
        }
    }

    fn sample() -> Tree {
        let mut root = file("/r", 0, 0, Category::Other);
        root.is_dir = true;
        root.parent = None;
        root.children = vec![1, 2, 3];
        Tree {
            nodes: vec![
                root,
                file("film.mkv", 3 << 30, 0, Category::Video),
                file("Note.txt", 10, 1000 * DAY, Category::Document),
                file("photo.jpg", 5 << 20, 900 * DAY, Category::Image),
            ],
            root_path: "/r".into(),
            errors: 0,
        }
    }

    #[test]
    fn filters_by_name_category_size_and_age() {
        let tree = sample();
        let now = 1000 * DAY;
        let names = |f: &FileFilter| -> Vec<String> {
            f.apply(&tree, ROOT, now)
                .iter()
                .map(|&id| tree.node(id).name.to_string())
                .collect()
        };
        assert_eq!(
            names(&FileFilter::all()),
            ["film.mkv", "photo.jpg", "Note.txt"]
        );
        let by_text = FileFilter {
            text: "NOTE".into(),
            ..FileFilter::all()
        };
        assert_eq!(names(&by_text), ["Note.txt"]);
        let by_cat = FileFilter {
            category: Some(Category::Image),
            ..FileFilter::all()
        };
        assert_eq!(names(&by_cat), ["photo.jpg"]);
        let big = FileFilter {
            min_mb: 1000,
            ..FileFilter::all()
        };
        assert_eq!(names(&big), ["film.mkv"]);
        let idle = FileFilter {
            older_than_days: 30,
            ..FileFilter::all()
        };
        assert_eq!(names(&idle), ["film.mkv", "photo.jpg"]);
    }

    #[test]
    fn default_lists_only_big_idle_files() {
        let tree = sample();
        // film.mkv: 3 GB, unused for 1000 days; photo.jpg: 5 MB; Note.txt: fresh.
        let ids = FileFilter::default().apply(&tree, ROOT, 1000 * DAY);
        assert_eq!(ids, [1]);
    }

    #[test]
    fn header_clicks_toggle_or_switch_sort() {
        let mut f = FileFilter::all();
        f.sort_by(SortKey::Size);
        assert!(!f.desc, "same column flips the order");
        f.sort_by(SortKey::Name);
        assert_eq!((f.sort, f.desc), (SortKey::Name, false));
        f.sort_by(SortKey::Modified);
        assert_eq!((f.sort, f.desc), (SortKey::Modified, true));
    }
}
