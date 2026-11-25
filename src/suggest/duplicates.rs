//! Duplicate files: same size, then same hash of three 64 KiB samples.

use std::collections::HashMap;
use std::fs::File;
use std::hash::{DefaultHasher, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;

use super::{Action, Item, Kind, Suggestion};
use crate::model::{NodeId, Tree};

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
        .collect();

    let mut items = Vec::new();
    for mut group in groups {
        // Keep the oldest copy (most likely the original), propose the rest.
        group.sort_by_key(|&id| (tree.node(id).mtime, tree.display_path(id).len()));
        let keep = tree.display_path(group[0]);
        for &id in &group[1..] {
            items.push(Item {
                node: id,
                note: format!("copie de {keep}"),
                savings: tree.node(id).size,
                command: None,
            });
        }
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.savings));

    Some(Suggestion::new(
        Kind::Duplicates,
        "Fichiers en double",
        "Fichiers de plus de 1 Mo ayant la même taille et la même empreinte (début, milieu, fin). \
         La copie la plus ancienne est conservée ; les autres sont proposées."
            .into(),
        Action::Trash,
        items,
    ))
}
