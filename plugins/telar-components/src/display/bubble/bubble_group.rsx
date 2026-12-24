[logic]
use crate::BubbleTokens;
use telar::{Members, Membership, NodeId};

/// The membership a [`bubble_group`] builds its bubbles with: which of them stand before and after each, in the order they are drawn.
#[derive(Clone, Membership)]
pub(crate) struct BubbleGroupContext(Members<()>);

impl BubbleGroupContext {
    /// Makes the bubble whose box is written into `node` one of the group's, answering, as the group's bubbles come and go, whether another stands before it and whether another stands after it.
    pub(crate) fn join(
        &self,
        node: RwSignal<Option<NodeId>>,
    ) -> impl Fn() -> (bool, bool) + 'static {
        let members = self.0.clone();
        let me = members.claim_box(node, ());
        move || {
            let drawn = members.drawn();
            drawn
                .iter()
                .position(|member| *member == me)
                .map_or((false, false), |at| (at > 0, at + 1 < drawn.len()))
        }
    }
}

/// Consecutive [`bubble`](crate::bubble)s of one sender, set closer together than bubbles apart, each rounding less the corners on its own side where it meets the one before it or the one after it, so the run reads as one turn of what that sender said.
///
/// It adds nothing a reader hears: each bubble is read as it would be alone, in the order they are drawn. Each bubble keeps its own `align`, so the sender's side is the side its bubbles stand at.
pub struct Props {
    /// The bubbles, in the order they were said.
    #[props(default)]
    pub children: Children,
}

let tokens = memo(BubbleTokens::current);
let node: RwSignal<Option<NodeId>> = signal(None);
let bubbles = {
    let (children, context) = (
        props.children.clone(),
        BubbleGroupContext(Members::new(move || node.get())),
    );
    Children::new(move || children.build_with_membership(context.clone()))
};

[view]
col track_node_id:node gap:($tokens.group_gap())
    children bubbles
