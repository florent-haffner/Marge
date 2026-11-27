//! Moving scanned files to the trash, after confirmation.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use super::ReliefApp;
use crate::model::{NodeId, ROOT};
use crate::util;
use crate::{fs, safety};

/// Items waiting for the user's confirmation before going to the trash.
pub struct PendingTrash {
    pub nodes: Vec<NodeId>,
    pub bytes: u64,
    pub label: String,
    /// Several items: the user must tick "I checked the list" first.
    pub acknowledged: bool,
}

impl PendingTrash {
    /// A single item is confirmed by its button; several also need the box
    /// ticked, so that nobody trashes a long list by reflex.
    pub fn needs_acknowledgement(&self) -> bool {
        self.nodes.len() > 1
    }

    pub fn can_confirm(&self) -> bool {
        !self.needs_acknowledgement() || self.acknowledged
    }
}

/// Same modification time as at the scan (files only: a folder's time moves
/// whenever something inside changes).
fn unchanged_since_scan(path: &std::path::Path, node: &crate::model::Node) -> bool {
    node.is_dir
        || std::fs::symlink_metadata(path)
            .is_ok_and(|md| crate::scan::unix_secs(md.modified()) == node.mtime)
}

impl ReliefApp {
    pub fn ask_trash(&mut self, nodes: Vec<NodeId>, label: impl Into<String>) {
        let Some(tree) = self.tree.clone() else {
            return;
        };
        let (nodes, refused): (Vec<NodeId>, Vec<NodeId>) = nodes
            .into_iter()
            .filter(|&n| tree.node(n).alive && n != ROOT)
            .partition(|&n| safety::protected(&tree.path(n)).is_none());
        if let Some(&first) = refused.first() {
            let why = safety::protected(&tree.path(first)).unwrap_or("protégé");
            self.toast(
                format!(
                    "{} élément(s) protégé(s) exclu(s) ({why}) : Relief ne touche jamais aux fichiers système ni aux données d'applications.",
                    refused.len()
                ),
                false,
            );
        }
        if nodes.is_empty() {
            return;
        }
        let bytes = nodes.iter().map(|&n| tree.node(n).size).sum();
        self.pending_trash = Some(PendingTrash {
            nodes,
            bytes,
            label: label.into(),
            acknowledged: false,
        });
    }

    pub(super) fn do_trash(&mut self, pending: PendingTrash) {
        let Some(tree) = self.tree.as_mut() else {
            return;
        };
        let by_path: HashMap<PathBuf, NodeId> = pending
            .nodes
            .iter()
            .filter(|&&id| tree.node(id).alive)
            .map(|&id| (tree.path(id), id))
            .collect();
        // A file modified since the scan is left alone: what the user saw
        // (a duplicate, an old file) may no longer be true.
        let (current, changed): (Vec<&PathBuf>, Vec<&PathBuf>) = by_path
            .iter()
            .map(|(p, &id)| (p, unchanged_since_scan(p, tree.node(id))))
            .fold((Vec::new(), Vec::new()), |(mut ok, mut ko), (p, same)| {
                if same {
                    ok.push(p)
                } else {
                    ko.push(p)
                }
                (ok, ko)
            });
        let mut outcome = fs::trash_all(current.into_iter().map(PathBuf::as_path), |p| {
            safety::protected(p).is_none()
        });
        outcome.failed.extend(
            changed
                .into_iter()
                .map(|p| relief::Error::ChangedSinceScan { path: p.clone() }),
        );
        let done: Vec<NodeId> = outcome
            .removed
            .iter()
            .filter_map(|p| by_path.get(p).copied())
            .collect();
        let freed: u64 = done.iter().map(|&id| tree.node(id).size).sum();
        let t = Arc::make_mut(tree);
        for &id in &done {
            t.remove(id);
        }
        if !t.node(self.focus).alive {
            self.focus = ROOT;
        }
        if self.selected.is_some_and(|s| !t.node(s).alive) {
            self.selected = None;
        }
        self.invalidate();
        self.prune_suggestions();
        match outcome.failed.first() {
            None => self.toast(
                format!(
                    "{} élément(s) mis à la corbeille · {} libérés",
                    done.len(),
                    util::size(freed)
                ),
                true,
            ),
            Some(err) => self.toast(
                format!(
                    "{} élément(s) à la corbeille, {} échec(s) — {err}",
                    done.len(),
                    outcome.failed.len()
                ),
                false,
            ),
        }
    }

    pub(super) fn prune_suggestions(&mut self) {
        let Some(tree) = &self.tree else { return };
        for s in &mut self.suggestions {
            s.items.retain(|i| tree.node(i.node).alive);
            s.refresh();
        }
        for set in self.checked.values_mut() {
            set.retain(|&n| tree.node(n).alive);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_items_need_the_box_ticked() {
        let pending = |n: u32, acknowledged| PendingTrash {
            nodes: (1..=n).collect(),
            bytes: 0,
            label: String::new(),
            acknowledged,
        };
        assert!(pending(1, false).can_confirm());
        assert!(!pending(2, false).can_confirm());
        assert!(pending(2, true).can_confirm());
    }
}
