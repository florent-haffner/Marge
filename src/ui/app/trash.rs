//! Moving scanned files to the trash, after confirmation.

use std::sync::Arc;

use super::StrataApp;
use crate::model::{NodeId, ROOT};
use crate::safety;
use crate::util;

/// Items waiting for the user's confirmation before going to the trash.
pub struct PendingTrash {
    pub nodes: Vec<NodeId>,
    pub bytes: u64,
    pub label: String,
}

impl StrataApp {
    // -- trash -------------------------------------------------------------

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
                    "{} élément(s) protégé(s) exclu(s) ({why}) : Strata ne touche jamais aux fichiers système ni aux données d'applications.",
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
        });
    }

    pub(super) fn do_trash(&mut self, pending: PendingTrash) {
        let Some(tree) = self.tree.as_mut() else {
            return;
        };
        let mut done = Vec::new();
        let mut failed = 0;
        let mut last_err = String::new();
        for &id in &pending.nodes {
            let path = tree.path(id);
            if !tree.node(id).alive || safety::protected(&path).is_some() {
                continue;
            }
            match trash::delete(path) {
                Ok(()) => done.push(id),
                Err(e) => {
                    failed += 1;
                    last_err = e.to_string();
                }
            }
        }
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
        if failed == 0 {
            self.toast(
                format!(
                    "{} élément(s) mis à la corbeille · {} libérés",
                    done.len(),
                    util::size(freed)
                ),
                true,
            );
        } else {
            self.toast(
                format!(
                    "{} élément(s) à la corbeille, {failed} échec(s) : {last_err}. Les volumes réseau n'ont souvent pas de corbeille.",
                    done.len()
                ),
                false,
            );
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
