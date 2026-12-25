//! The ids the bridge gives the nodes nothing addresses, each kept for as long as what it names is shown.

use std::collections::HashMap;

use accesskit::NodeId;
use platform_core::{AccessOrigin, Utterance};

use crate::OWN;

/// What an id of the bridge's own names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Named {
    /// What was read from an origin, at a saying of its words where it counts them: a new saying is a new node, and every adapter announces a live node as it is added, where a node kept under its id is announced only when its words change.
    Content(AccessOrigin, Option<Utterance>),
    /// A line of the text a field holds, by the field's origin and the line's place.
    Line(AccessOrigin, usize),
}

/// The ids in use, and the next one: none is used again, so a reader never takes what arrives for what left.
#[derive(Debug, Default)]
pub(crate) struct Names {
    held: HashMap<(Named, u32), NodeId>,
    given: u64,
}

impl Names {
    /// The id of each of `named`, the one it had where it was named the last time, letting go of the ids of what is named no longer. One named twice at once, as a surface that reports itself wrongly may, takes an id for each time.
    pub(crate) fn hold(&mut self, named: impl IntoIterator<Item = Named>) -> Vec<NodeId> {
        let mut held = HashMap::with_capacity(self.held.len());
        let mut times = HashMap::new();
        let ids = named
            .into_iter()
            .map(|named| {
                let time = times.entry(named).or_insert(0);
                let key = (named, *time);
                *time += 1;
                let id = self.held.get(&key).copied().unwrap_or_else(|| {
                    self.given += 1;
                    NodeId(OWN | self.given)
                });
                held.insert(key, id);
                id
            })
            .collect();
        self.held = held;
        ids
    }

    pub(crate) fn clear(&mut self) {
        self.held.clear();
    }
}
