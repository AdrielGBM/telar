//! Keeps what was written in silence from being announced the moment the silence ends.

use std::collections::HashMap;

use accesskit::{Live, Node, NodeId, Role, TreeUpdate};

use crate::ROOT;

/// What each node said while its changes were kept quiet, so ending the silence says nothing: most platforms announce a node whose region starts to announce, whole and though its words are the ones it had, where a browser announces only what changes from then on.
#[derive(Debug, Default)]
pub(crate) struct Quiet(HashMap<NodeId, String>);

impl Quiet {
    /// Leaves quiet each node of `update` that says what it said when it was last quiet, until its words change.
    pub(crate) fn outlast(&mut self, update: &mut TreeUpdate) {
        let is_silent = |(_, node): &(NodeId, Node)| node.live() == Some(Live::Off);
        if self.0.is_empty() && !update.nodes.iter().any(is_silent) {
            return;
        }
        let was = std::mem::take(&mut self.0);
        let places: HashMap<NodeId, usize> = update
            .nodes
            .iter()
            .enumerate()
            .map(|(place, (id, _))| (*id, place))
            .collect();
        let mut waiting = vec![(ROOT, Live::Off, Live::Off)];
        while let Some((id, around, published_around)) = waiting.pop() {
            let Some(&place) = places.get(&id) else {
                continue;
            };
            let node = &mut update.nodes[place].1;
            let own = node.live();
            let live = own.unwrap_or(around);
            let said = words(node).filter(|_| own == Some(Live::Off) || live != Live::Off);
            let outlasts = said.is_some_and(|said| was.get(&id).is_some_and(|was| was == said));
            let published = if outlasts { Live::Off } else { live };
            if let Some(said) = said.filter(|_| own == Some(Live::Off) || outlasts) {
                self.0.insert(id, said.to_owned());
            }
            if published != own.unwrap_or(published_around) {
                node.set_live(published);
            }
            waiting.extend(
                node.children()
                    .iter()
                    .map(|&child| (child, live, published)),
            );
        }
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

/// What an adapter announces `node` by.
fn words(node: &Node) -> Option<&str> {
    match node.role() {
        Role::Label => node.value(),
        _ => node.label(),
    }
}
