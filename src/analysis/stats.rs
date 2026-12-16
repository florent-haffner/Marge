//! Aggregated statistics for a subtree (the "focused" location in the UI).

use crate::i18n::tr;
use std::collections::HashMap;

use crate::analysis::model::{Category, NodeId, Tree};

pub const DAY: i64 = 86_400;
pub const YEAR: i64 = 365 * DAY;

#[derive(Debug, Clone, Default)]
pub struct Bucket {
    pub label: &'static str,
    pub size: u64,
    pub count: u64,
}

#[derive(Debug, Clone)]
pub struct Stats {
    pub focus: NodeId,
    pub total_size: u64,
    pub files: u64,
    pub dirs: u64,
    pub by_category: Vec<(Category, u64, u64)>,
    pub by_extension: Vec<(String, u64, u64)>,
    pub by_age: Vec<Bucket>,
    pub by_size: Vec<Bucket>,
    pub largest_dirs: Vec<NodeId>,
    /// Size-weighted median age of files, in days.
    pub median_age_days: i64,
    /// Share of bytes not modified for more than a year.
    pub stale_ratio: f32,
    pub oldest: Option<NodeId>,
    pub newest: Option<NodeId>,
}

const AGE_BUCKETS: [(&str, i64); 6] = [
    ("< 1 mois", 30 * DAY),
    ("1–6 mois", 182 * DAY),
    ("6–12 mois", YEAR),
    ("1–2 ans", 2 * YEAR),
    ("2–5 ans", 5 * YEAR),
    ("> 5 ans", i64::MAX),
];

const SIZE_BUCKETS: [(&str, u64); 7] = [
    ("< 100 Ko", 100 << 10),
    ("100 Ko–1 Mo", 1 << 20),
    ("1–10 Mo", 10 << 20),
    ("10–100 Mo", 100 << 20),
    ("100 Mo–1 Go", 1 << 30),
    ("1–10 Go", 10 << 30),
    ("> 10 Go", u64::MAX),
];

/// A bucket name from the tables above, in the interface language. Written
/// out so that the translation test sees every name.
pub fn bucket_label(fr: &'static str) -> &'static str {
    match fr {
        "< 1 mois" => tr("< 1 mois"),
        "1–6 mois" => tr("1–6 mois"),
        "6–12 mois" => tr("6–12 mois"),
        "1–2 ans" => tr("1–2 ans"),
        "2–5 ans" => tr("2–5 ans"),
        "> 5 ans" => tr("> 5 ans"),
        "< 100 Ko" => tr("< 100 Ko"),
        "100 Ko–1 Mo" => tr("100 Ko–1 Mo"),
        "1–10 Mo" => tr("1–10 Mo"),
        "10–100 Mo" => tr("10–100 Mo"),
        "100 Mo–1 Go" => tr("100 Mo–1 Go"),
        "1–10 Go" => tr("1–10 Go"),
        "> 10 Go" => tr("> 10 Go"),
        other => other,
    }
}

impl Stats {
    pub fn compute(tree: &Tree, focus: NodeId, now: i64) -> Stats {
        let mut cat: HashMap<Category, (u64, u64)> = HashMap::new();
        let mut ext: HashMap<String, (u64, u64)> = HashMap::new();
        let mut by_age = empty_buckets(&AGE_BUCKETS);
        let mut by_size = empty_buckets(&SIZE_BUCKETS);
        let mut ages: Vec<(i64, u64)> = Vec::new();
        let mut dirs: Vec<(NodeId, u64)> = Vec::new();
        let mut oldest: Option<(NodeId, i64)> = None;
        let mut newest: Option<(NodeId, i64)> = None;
        let mut stale = 0u64;

        tree.walk(focus, |id, n| {
            if n.is_dir {
                if id != focus {
                    dirs.push((id, n.size));
                }
                return;
            }
            let e = cat.entry(n.category).or_default();
            e.0 += n.size;
            e.1 += 1;
            let key = n.extension().unwrap_or_else(|| tr("(sans)").into());
            let e = ext.entry(key).or_default();
            e.0 += n.size;
            e.1 += 1;

            let age = (now - n.mtime).max(0);
            let bi = AGE_BUCKETS
                .iter()
                .position(|(_, lim)| age < *lim)
                .unwrap_or(5);
            by_age[bi].size += n.size;
            by_age[bi].count += 1;
            if age > YEAR {
                stale += n.size;
            }
            let si = SIZE_BUCKETS
                .iter()
                .position(|(_, lim)| n.size < *lim)
                .unwrap_or(SIZE_BUCKETS.len() - 1);
            by_size[si].size += n.size;
            by_size[si].count += 1;

            ages.push((age, n.size));
            if n.mtime > 0 && oldest.is_none_or(|(_, t)| n.mtime < t) {
                oldest = Some((id, n.mtime));
            }
            if newest.is_none_or(|(_, t)| n.mtime > t) {
                newest = Some((id, n.mtime));
            }
        });

        let focus_node = tree.node(focus);
        let mut by_category: Vec<_> = cat.into_iter().map(|(c, (s, n))| (c, s, n)).collect();
        by_category.sort_by_key(|c| std::cmp::Reverse(c.1));
        let mut by_extension: Vec<_> = ext.into_iter().map(|(e, (s, n))| (e, s, n)).collect();
        by_extension.sort_by_key(|e| std::cmp::Reverse(e.1));
        by_extension.truncate(12);

        let largest_dirs = largest_dirs(tree, dirs);
        let total: u64 = ages.iter().map(|a| a.1).sum();
        let median_age = median_age(ages, total);

        Stats {
            focus,
            total_size: focus_node.size,
            files: focus_node.files,
            dirs: focus_node.dirs,
            by_category,
            by_extension,
            by_age,
            by_size,
            largest_dirs,
            median_age_days: median_age / DAY,
            stale_ratio: if total > 0 {
                stale as f32 / total as f32
            } else {
                0.0
            },
            oldest: oldest.map(|o| o.0),
            newest: newest.map(|o| o.0),
        }
    }
}

/// One empty bucket per label of `limits`.
fn empty_buckets<T>(limits: &[(&'static str, T)]) -> Vec<Bucket> {
    limits
        .iter()
        .map(|(l, _)| Bucket {
            label: l,
            ..Default::default()
        })
        .collect()
}

/// Largest directories that are not ancestors of one another would be ideal,
/// but the direct "heaviest leaves" view is more actionable: keep the biggest
/// directories with fewer than 5 subdirectories.
fn largest_dirs(tree: &Tree, mut dirs: Vec<(NodeId, u64)>) -> Vec<NodeId> {
    dirs.sort_unstable_by_key(|d| std::cmp::Reverse(d.1));
    dirs.iter()
        .filter(|(id, _)| tree.node(*id).dirs < 5)
        .take(12)
        .map(|d| d.0)
        .collect()
}

/// Age (seconds) under which half of the `total` bytes sit, from
/// `(age, size)` pairs.
fn median_age(mut ages: Vec<(i64, u64)>, total: u64) -> i64 {
    ages.sort_unstable_by_key(|a| a.0);
    let mut acc = 0u64;
    for (age, size) in &ages {
        acc += size;
        if acc * 2 >= total {
            return *age;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::model::ROOT;
    use crate::analysis::scan::{ScanOptions, scan};
    use std::fs;
    use std::time::{Duration, SystemTime};

    #[test]
    fn figures_add_up() {
        let dir = crate::system::fs::test_dir();
        let r = dir.path();
        fs::create_dir_all(r.join("photos")).unwrap();
        let files = [
            ("photos/a.jpg", 300_000usize, 10u64),
            ("photos/b.jpg", 100_000, 800),
            ("notes.txt", 4_000, 2_000),
            ("film.mp4", 2_000_000, 30),
        ];
        for (name, size, days) in files {
            let p = r.join(name);
            fs::write(&p, vec![1u8; size]).unwrap();
            let t = SystemTime::now() - Duration::from_secs(days * 86_400);
            fs::File::options()
                .write(true)
                .open(&p)
                .and_then(|f| f.set_times(fs::FileTimes::new().set_modified(t)))
                .unwrap();
        }
        let tree = scan(r, &ScanOptions::default(), Default::default()).unwrap();
        let s = Stats::compute(&tree, ROOT, crate::system::now());
        assert_eq!(s.files, 4);
        let sum = |v: &[Bucket]| {
            v.iter()
                .map(|b| (b.size, b.count))
                .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
        };
        assert_eq!(sum(&s.by_age), (s.total_size, 4));
        assert_eq!(sum(&s.by_size), (s.total_size, 4));
        let by_cat: u64 = s.by_category.iter().map(|c| c.1).sum();
        assert_eq!(by_cat, s.total_size);
        assert_eq!(s.by_category[0].0, Category::Video, "heaviest first");
        // b.jpg and notes.txt are over a year old.
        let stale = (tree.node(tree.find(&r.join("photos/b.jpg")).unwrap()).size
            + tree.node(tree.find(&r.join("notes.txt")).unwrap()).size) as f32;
        assert!((s.stale_ratio - stale / s.total_size as f32).abs() < 1e-4);
        assert_eq!(s.oldest, tree.find(&r.join("notes.txt")));
        assert_eq!(s.newest, tree.find(&r.join("photos/a.jpg")));
        // The video holds most bytes: the weighted median age is its own.
        assert_eq!(s.median_age_days, 30);
        // Focusing a folder only counts what it holds.
        let photos = Stats::compute(
            &tree,
            tree.find(&r.join("photos")).unwrap(),
            crate::system::now(),
        );
        assert_eq!(photos.files, 2);
        assert_eq!(photos.by_category.len(), 1);
    }
}
