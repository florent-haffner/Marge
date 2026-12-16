//! Duplicate files, proposed for deletion only when identical byte for byte.
//!
//! Three cheap passes, each on what the previous one kept: same size, same
//! hash of three 64 KiB samples (start, middle, end), then same SHA-256 of
//! the whole content. The samples alone would take two VM images or video
//! projects of the same size that differ elsewhere for duplicates.

use crate::i18n::{tr, trf};
use std::collections::HashMap;
use std::fs::File;
use std::hash::{DefaultHasher, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;

use super::{Action, Item, Kind, Suggestion};
use crate::analysis::model::{NodeId, Tree};

/// Hash the size and three 64 KiB samples (start, middle, end).
fn sample_hash(path: &Path, size: u64) -> Option<u64> {
    const CHUNK: u64 = 64 * 1024;
    let mut f = File::open(path).ok()?;
    let mut h = DefaultHasher::new();
    h.write_u64(size);
    let mut buf = vec![0u8; CHUNK as usize];
    let offsets = if size <= 3 * CHUNK {
        vec![0]
    } else {
        vec![0, size / 2 - CHUNK / 2, size - CHUNK]
    };
    for off in offsets {
        f.seek(SeekFrom::Start(off)).ok()?;
        let mut read = 0;
        loop {
            let n = f.read(&mut buf[read..]).ok()?;
            if n == 0 {
                break;
            }
            read += n;
            if read == buf.len() {
                break;
            }
        }
        h.write(&buf[..read]);
    }
    Some(h.finish())
}

/// Size and modification time, to notice a file that changes while read.
fn stamp(path: &Path) -> Option<(u64, std::time::SystemTime)> {
    let md = std::fs::metadata(path).ok()?;
    Some((md.len(), md.modified().ok()?))
}

/// SHA-256 of the whole file; `None` if unreadable, cancelled, or modified
/// while being read.
fn full_hash(path: &Path, cancel: &AtomicBool) -> Option<[u8; 32]> {
    use sha2::{Digest, Sha256};
    let before = stamp(path)?;
    let mut f = File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    (stamp(path)? == before).then(|| h.finalize().into())
}

/// Splits a group of candidates by their full content; keeps the groups of
/// at least two identical files.
fn confirm(tree: &Tree, group: &[NodeId], cancel: &AtomicBool) -> Vec<Vec<NodeId>> {
    let mut by_content: HashMap<[u8; 32], Vec<NodeId>> = HashMap::new();
    for &id in group {
        if let Some(h) = full_hash(&tree.path(id), cancel) {
            by_content.entry(h).or_default().push(id);
        }
    }
    by_content.into_values().filter(|g| g.len() > 1).collect()
}

pub(super) fn duplicates(tree: &Tree, files: &[NodeId], cancel: &AtomicBool) -> Option<Suggestion> {
    const MIN: u64 = 1 << 20;
    let mut by_size: HashMap<u64, Vec<NodeId>> = HashMap::new();
    for &id in files {
        let n = tree.node(id);
        if n.size >= MIN {
            by_size.entry(n.size).or_default().push(id);
        }
    }
    let candidates: Vec<Vec<NodeId>> = by_size.into_values().filter(|v| v.len() > 1).collect();

    let groups: Vec<Vec<NodeId>> = candidates
        .par_iter()
        .flat_map_iter(|ids| {
            let mut by_hash: HashMap<u64, Vec<NodeId>> = HashMap::new();
            if !cancel.load(Ordering::Relaxed) {
                for &id in ids {
                    if let Some(h) = sample_hash(&tree.path(id), tree.node(id).size) {
                        by_hash.entry(h).or_default().push(id);
                    }
                }
            }
            by_hash.into_values().filter(|g| g.len() > 1)
        })
        // Only identical content is ever proposed.
        .flat_map_iter(|g| confirm(tree, &g, cancel))
        .collect();

    let mut items = Vec::new();
    for mut group in groups {
        // Keep the oldest copy (most likely the original), propose the rest.
        group.sort_by_key(|&id| (tree.node(id).mtime, tree.display_path(id).len()));
        let keep = tree.display_path(group[0]);
        for &id in &group[1..] {
            items.push(Item {
                node: id,
                note: trf("copie de {}", &[&keep]),
                savings: tree.node(id).size,
                command: None,
            });
        }
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));

    Some(Suggestion::new(
        Kind::Duplicates,
        tr("Fichiers en double"),
        tr("Fichiers de plus de 1 Mo au contenu identique, vérifié octet par octet (empreinte SHA-256 \
         complète). La copie la plus ancienne est conservée ; les autres sont proposées.")
            .into(),
        Action::Trash,
        items,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::scan::{ScanOptions, scan};
    use std::fs;
    use std::sync::Arc;
    use std::time::{Duration, SystemTime};

    fn written(path: &Path, data: &[u8], days_old: u64) {
        fs::write(path, data).expect("write");
        let t = SystemTime::now() - Duration::from_secs(days_old * 86_400);
        fs::File::options()
            .write(true)
            .open(path)
            .and_then(|f| f.set_times(fs::FileTimes::new().set_modified(t)))
            .expect("set time");
    }

    fn names(tree: &Tree, s: &Suggestion) -> Vec<String> {
        let mut v: Vec<String> = s
            .items
            .iter()
            .map(|i| tree.node(i.node).name.to_string())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn only_identical_files_are_duplicates_and_the_oldest_is_kept() {
        let dir = crate::system::fs::test_dir();
        let r = dir.path();
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        written(&r.join("original.bin"), &data, 300);
        written(&r.join("copie1.bin"), &data, 10);
        written(&r.join("copie2.bin"), &data, 20);
        // Same size, one byte different at the start, middle or end.
        for (name, at) in [
            ("debut.bin", 10),
            ("milieu.bin", data.len() / 2),
            ("fin.bin", data.len() - 10),
        ] {
            let mut other = data.clone();
            other[at] ^= 0xFF;
            written(&r.join(name), &other, 400);
        }
        let tree = scan(r, &ScanOptions::default(), Arc::default()).expect("scan");
        let files = tree.files_under(crate::analysis::model::ROOT);
        let s = duplicates(&tree, &files, &AtomicBool::new(false)).expect("suggestion");
        assert_eq!(
            names(&tree, &s),
            ["copie1.bin", "copie2.bin"],
            "never a unique file"
        );
        assert!(
            s.items.iter().all(|i| i.note.ends_with("original.bin")),
            "oldest kept"
        );
        assert!(s.items.iter().all(|i| i.savings == 3_000_000));
    }

    /// Same size and same three samples, but different elsewhere: the case
    /// of two VM images or video projects. Never proposed.
    #[test]
    fn same_samples_but_different_content_are_not_duplicates() {
        let dir = crate::system::fs::test_dir();
        let r = dir.path();
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        written(&r.join("vm-a.img"), &data, 30);
        // Outside the start, middle and end samples.
        let mut other = data.clone();
        other[300_000] ^= 0xFF;
        written(&r.join("vm-b.img"), &other, 20);
        // A third, truly identical to the first: only that pair remains.
        written(&r.join("vm-a-copie.img"), &data, 10);

        let tree = scan(r, &ScanOptions::default(), Arc::default()).expect("scan");
        let files = tree.files_under(crate::analysis::model::ROOT);
        let s = duplicates(&tree, &files, &AtomicBool::new(false)).expect("suggestion");
        assert_eq!(names(&tree, &s), ["vm-a-copie.img"]);
        assert!(s.items[0].note.ends_with("vm-a.img"));
    }

    #[test]
    fn cancelling_proposes_nothing() {
        let dir = crate::system::fs::test_dir();
        let data = vec![5u8; 2 << 20];
        written(&dir.path().join("a"), &data, 1);
        written(&dir.path().join("b"), &data, 2);
        let tree = scan(dir.path(), &ScanOptions::default(), Arc::default()).expect("scan");
        let files = tree.files_under(crate::analysis::model::ROOT);
        let s = duplicates(&tree, &files, &AtomicBool::new(true)).expect("suggestion");
        assert!(s.items.is_empty());
    }
}
