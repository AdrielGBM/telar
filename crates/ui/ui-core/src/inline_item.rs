//! How a box set among a paragraph's words stands in its line.

use std::rc::Rc;

use layout_core::NodeId;
use rustc_hash::FxHashMap;

use crate::layout_item::LayoutItem;

reactive_core::surface_local! {
    /// Per surface: node ids are minted per surface, so one map would have windows keep each other's boxes on a line.
    slot KEPT: Kept = Kept::default();
    access with_kept, with_kept_ref;
    context InlineItemContext;
}

type Reads = Rc<dyn Fn() -> bool>;

/// The boxes that say whether a line may be broken before them, each with which saying it is, so the cleanup of one leaves a later one of the same node alone.
#[derive(Default)]
struct Kept {
    by_node: FxHashMap<NodeId, (u64, Reads)>,
    made: u64,
}

/// Forgets every box, for a tree being replaced wholesale.
pub(crate) fn reset() {
    with_kept(|kept| kept.by_node.clear());
}

/// Says how a box set among the words of a [`Text::runs`](crate::Text::runs) stands in its line. Every widget with a layout node takes it, and one that is not among words is laid out as before.
pub trait InlineItem: LayoutItem + Sized {
    /// Keeps the box, while `kept` reads true, on the line of what it touches before it: the number of a footnote, a citation, the mark after a link. Where the box does not fit, the word before it moves to the next line with it. A space between the two still parts them, and nothing of this is in the words a reader hears or a copy takes.
    fn kept_with_word(self, kept: impl Fn() -> bool + 'static) -> Self {
        let node = self.layout_node();
        let reads: Reads = Rc::new(kept);
        let generation = with_kept(|kept| {
            kept.made += 1;
            kept.by_node.insert(node, (kept.made, reads));
            kept.made
        });
        reactive_core::on_cleanup(move || {
            with_kept(|kept| {
                if kept
                    .by_node
                    .get(&node)
                    .is_some_and(|(g, _)| *g == generation)
                {
                    kept.by_node.remove(&node);
                }
            });
        });
        self
    }
}

impl<T: LayoutItem> InlineItem for T {}

/// Whether the box `node` stays on the line of what it touches before it, subscribing the caller to what decides it.
pub(crate) fn stays_beside_words(node: NodeId) -> bool {
    let reads = with_kept_ref(|kept| kept.by_node.get(&node).map(|(_, reads)| Rc::clone(reads)));
    reads.is_some_and(|reads| reads())
}
