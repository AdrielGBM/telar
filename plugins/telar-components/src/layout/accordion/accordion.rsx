[logic]
use std::rc::Rc;

use telar::focus::FocusId;
use telar::{Binding, ControlSize, MemberId, Membership, NodeId, RovingAxis, RovingGroup};

/// What an [`accordion_item`](crate::accordion_item) learns from the [`accordion`] it is built in: how its header is drawn and heard, where it stands among the others, and which others close as it opens.
pub(crate) struct Group {
    pub(crate) size: ControlSize,
    pub(crate) heading_level: HeadingLevel,
    multiple: bool,
    items: RovingGroup<Binding<bool>>,
}

/// The membership an [`accordion`] gives its items.
#[derive(Clone, Membership)]
pub(crate) struct AccordionContext(pub(crate) Rc<Group>);

impl AccordionContext {
    /// Counts in the item whose header writes its focus id into `header` and whose body is open while `open` reads true, answering the group its header is walked in and the member it is there.
    pub(crate) fn join(
        &self,
        header: RwSignal<Option<FocusId>>,
        open: Binding<bool>,
    ) -> (RovingGroup<Binding<bool>>, MemberId) {
        let member = self.0.items.claim(header, || false, || {}, open);
        (self.0.items.clone(), member)
    }

    /// Whether `item` is the first drawn, which no rule stands above.
    pub(crate) fn leads(&self, item: MemberId) -> bool {
        self.0.items.drawn().first() == Some(&item)
    }

    /// Shuts every open item but `item`, unless several may be open: what a press opening `item` does first.
    pub(crate) fn opening(&self, item: MemberId) {
        if self.0.multiple {
            return;
        }
        for other in self
            .0
            .items
            .drawn()
            .into_iter()
            .filter(|other| *other != item)
        {
            if let Some(shut) = self.0.items.get(other).filter(Binding::peek) {
                shut.set(false);
            }
        }
    }
}

/// A stack of [`accordion_item`](crate::accordion_item)s, each a title that opens and closes what it holds beneath it, with a rule between one and the next: questions and their answers, the sections of a long form, settings grouped under headings.
///
/// One item is open at a time unless the accordion is `multiple`: opening one by its header closes the one open. Every header is a stop in the tab order, and Up and Down also move focus from header to header, wrapping at either end, with Home and End going to the first and the last, passing over a disabled one.
#[props(former(
    title = "write an `accordion_item title:…` in it",
    open = "write `open:` on the `accordion_item`",
    color = "amend its paint with `style:`"
))]
pub struct Props {
    /// Whether several items may be open at once. Off by default: opening one closes the others.
    #[props(default)]
    pub multiple: bool,
    /// Where the items' titles sit in the page's outline, [`HeadingLevel::One`] the page's own title.
    pub heading_level: HeadingLevel = HeadingLevel::Three,
    /// How large the items' headers are drawn: their text, padding and chevrons, as [`ControlSize`] works them out. What each holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the stack round its items, its **principal surface**: a frame round them, say.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The items: [`accordion_item`](crate::accordion_item)s.
    #[props(default)]
    pub children: Children,
}

let node = signal(None::<NodeId>);
let context = AccordionContext(Rc::new(Group {
    size: props.size,
    heading_level: props.heading_level,
    multiple: props.multiple,
    items: RovingGroup::each_a_stop(RovingAxis::Vertical, move || node.get()),
}));

[view]
col track_node_id:node surface:props.style
    children props.children member_of:context
