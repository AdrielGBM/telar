[logic]
use std::cell::Cell;
use std::rc::Rc;

use crate::shared::members::{MemberId, Members};
use telar::focus::FocusId;
use telar::{ControlSize, Membership, NodeId, RovingAxis, RovingGroup};

/// What an [`accordion_item`](crate::accordion_item) learns from the [`accordion`] it is built in: how its header is drawn and heard, where it stands among the others, and which others close as it opens.
pub(crate) struct Group {
    pub(crate) size: ControlSize,
    pub(crate) heading_level: u8,
    multiple: bool,
    items: Members<RwSignal<bool>>,
    roving: RovingGroup,
    joined: Cell<usize>,
}

/// The membership an [`accordion`] gives its items.
#[derive(Clone)]
pub(crate) struct AccordionContext(pub(crate) Rc<Group>);

impl Membership for AccordionContext {}

impl AccordionContext {
    /// Counts in the item whose header writes its focus id into `header` and whose body is open while `open` reads true, answering who it is among the items and its place among the headers the arrows walk.
    pub(crate) fn join(&self, header: RwSignal<Option<FocusId>>, open: RwSignal<bool>) -> (MemberId, (RovingGroup, usize)) {
        let at = self.0.joined.get();
        self.0.joined.set(at + 1);
        (self.0.items.claim(header, open), (self.0.roving.clone(), at))
    }

    /// Whether `item` is the first drawn, which no rule stands above.
    pub(crate) fn leads(&self, item: MemberId) -> bool {
        self.0.items.drawn().first() == Some(&item)
    }

    /// Opens `item` if it is shut, closing every other unless several may be open, and shuts it if it is open.
    pub(crate) fn toggle(&self, item: MemberId, open: RwSignal<bool>) {
        let opening = !open.peek();
        if opening && !self.0.multiple {
            for other in self.0.items.drawn().into_iter().filter(|other| *other != item) {
                if let Some(shut) = self.0.items.get(other) {
                    shut.set(false);
                }
            }
        }
        open.set(opening);
    }
}

/// A stack of [`accordion_item`](crate::accordion_item)s, each a title that opens and closes what it holds beneath it, with a rule between one and the next: questions and their answers, the sections of a long form, settings grouped under headings.
///
/// One item is open at a time unless the accordion is `multiple`: opening one by its header closes the one open. Every header is a stop in the tab order, and Up and Down also move focus from header to header, wrapping at either end, with Home and End going to the first and the last, passing over a disabled one.
pub struct Props {
    /// Whether several items may be open at once. Off by default: opening one closes the others.
    #[props(default)]
    pub multiple: bool,
    /// Where the items' titles sit in the page's outline: 1 for the page's own title, down to 6; a number outside is the nearest of the two.
    #[props(control = range(1, 6))]
    pub heading_level: u8 = 3,
    /// How large the items' headers are drawn: their text, padding and chevrons, as [`ControlSize`] works them out. What each holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the stack round its items, its **principal surface**: a frame round them, say.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// The items: [`accordion_item`](crate::accordion_item)s.
    #[props(default)]
    pub children: Children,
}

let node = signal(None::<NodeId>);
let context = AccordionContext(Rc::new(Group {
    size: props.size,
    heading_level: props.heading_level,
    multiple: props.multiple,
    items: Members::new(move || node.get()),
    roving: RovingGroup::each_a_stop(RovingAxis::Vertical),
    joined: Cell::new(0),
}));

[view]
col node_id:node surface:props.style
    children props.children member_of:context
