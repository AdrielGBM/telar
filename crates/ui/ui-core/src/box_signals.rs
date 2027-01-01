use layout_core::NodeId;
use reactive_core::{OwnerGuard, OwnerId, RwSignal, owner_scope, signal};
use rustc_hash::FxHashMap;

/// How many boxes are kept before the ones freed since are looked for.
const SWEEP_FLOOR: usize = 64;

/// A signal for each box asked about, made the first time anyone asks and gone with what built the box.
pub(crate) struct BoxSignals<T: 'static> {
    made: FxHashMap<NodeId, Made<T>>,
    sweep_at: usize,
}

/// A signal made for a box, with the owner it lives in.
pub(crate) struct Made<T: 'static> {
    owner: OwnerId,
    pub(crate) signal: RwSignal<T>,
}

impl<T> Default for BoxSignals<T> {
    fn default() -> Self {
        Self {
            made: FxHashMap::default(),
            sweep_at: SWEEP_FLOOR,
        }
    }
}

impl<T> BoxSignals<T> {
    pub(crate) fn get(&self, node: NodeId) -> Option<RwSignal<T>> {
        let signal = self.made.get(&node)?.signal;
        signal.is_alive().then_some(signal)
    }

    /// Keeps `made` for `node`. Answers the owners of freed boxes' signals, for the caller to hand to [`dispose`] once it has let go of these: they are looked for once there are twice as many boxes as the last time left, so asking about one costs the same however many have come and gone.
    #[must_use]
    pub(crate) fn keep(&mut self, node: NodeId, made: Made<T>) -> Vec<OwnerId> {
        let freed = match self.made.len() < self.sweep_at {
            true => Vec::new(),
            false => self.take_freed(),
        };
        self.made.insert(node, made);
        freed
    }

    fn take_freed(&mut self) -> Vec<OwnerId> {
        let freed = self
            .made
            .extract_if(|node, _| layout_reactive::layout_signal(*node).is_none())
            .map(|(_, made)| made.owner)
            .collect();
        self.sweep_at = (self.made.len() * 2).max(SWEEP_FLOOR);
        freed
    }

    /// Empties these, answering the owners for [`dispose`].
    #[must_use]
    pub(crate) fn take_all(&mut self) -> Vec<OwnerId> {
        std::mem::take(self)
            .made
            .into_values()
            .map(|made| made.owner)
            .collect()
    }
}

/// A signal for `node` that starts at `value`, under what built the box, or apart from everything when that is gone: whoever asks first may be a view re-run and disposed long before the box is freed.
pub(crate) fn made_for<T: 'static>(node: NodeId, value: T) -> Made<T> {
    let made_in = |scope: OwnerGuard| Made {
        owner: scope.id(),
        signal: signal(value),
    };
    let builder = layout_reactive::node_builder(node);
    match builder.filter(|&builder| reactive_core::owner_is_alive(builder)) {
        Some(builder) => reactive_core::with_owner(Some(builder), || made_in(owner_scope())),
        None => made_in(reactive_core::root_scope()),
    }
}

pub(crate) fn dispose(owners: Vec<OwnerId>) {
    for owner in owners {
        reactive_core::dispose_owner(owner);
    }
}
