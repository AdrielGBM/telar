//! Keeps what was written in silence from being announced the moment the silence ends.

use std::collections::HashMap;

use accesskit::{Live, NodeId};
use platform_core::AccessNode;

use crate::live_of;

/// What each node said while its changes were kept quiet, so ending the silence says nothing: most platforms announce a node whose region starts to announce, whole and though its words are the ones it had, where a browser announces only what changes from then on.
#[derive(Debug, Default)]
pub(crate) struct Quiet(HashMap<NodeId, String>);

impl Quiet {
    /// The live setting to publish on each of `nodes`, which go by `ids`, where it needs one: its own, or off for one saying what it said when it was last quiet, until its words change.
    pub(crate) fn settings(&mut self, nodes: &[AccessNode], ids: &[NodeId]) -> Vec<Option<Live>> {
        let was = std::mem::take(&mut self.0);
        let mut told = Vec::with_capacity(nodes.len());
        let mut published = Vec::with_capacity(nodes.len());
        nodes
            .iter()
            .zip(ids)
            .enumerate()
            .map(|(index, (node, id))| {
                let around = node.parent.filter(|&parent| parent < index);
                let own = live_of(node);
                let live = own.unwrap_or(around.map_or(Live::Off, |at| told[at]));
                let outlasts = live != Live::Off && was.get(id) == Some(&node.name);
                if node.silent || outlasts {
                    self.0.insert(*id, node.name.clone());
                }
                let shown = if outlasts { Live::Off } else { live };
                let inherited = around.map_or(Live::Off, |at| published[at]);
                told.push(live);
                published.push(shown);
                (own.is_some() || shown != inherited).then_some(shown)
            })
            .collect()
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}
