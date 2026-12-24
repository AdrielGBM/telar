//! Where a scroll's view stays while its content changes: at the end it follows, at the place the reader is reading, and where it was told to open.
//!
//! Worked out once each layout pass has published, from Telar's own layout, and asked of the scroll the way any other scroll is, so every target keeps the same place: a document is asked for the offset as it is for a dragged bar, and the browser's own anchoring is turned off for Telar's boxes.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use geometry_core::Rect;
use layout_core::NodeId;
use reactive_core::{RwSignal, signal};

use crate::context::layout_signal;
use crate::scroll_area::{ScrollViewport, Travel};

/// Where a scroll's view opens: once, the first time its content is laid out. A scroll reopened at a place [kept](crate::LayoutScrollArea::new_kept) across a rebuild opens where the reader left it instead.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum OpenAt {
    /// Where the content starts: the top, and the side the text starts from.
    #[default]
    Start,
    /// At the end of the content down the view, where a log or a conversation has its latest line.
    End,
    /// With the place `page_anchor:` names at the top of the view, below the arrival margin, as a link to it leaves it: the last turn of a conversation. At the end when what runs from it to the end fits in the view, and at the start when no place in the scroll has that name.
    PageAnchor(Arc<str>),
}

impl From<&str> for OpenAt {
    fn from(name: &str) -> Self {
        Self::PageAnchor(name.into())
    }
}

impl From<String> for OpenAt {
    fn from(name: String) -> Self {
        Self::PageAnchor(name.into())
    }
}

impl From<Arc<str>> for OpenAt {
    fn from(name: Arc<str>) -> Self {
        Self::PageAnchor(name)
    }
}

/// How far short of the end a view still counts as at it: the pixel of slack the rest of the scroll ignores, which a document rounding its offset also leaves.
const AT_END_SLACK: f32 = 1.0;

/// Whether `y` is at the end of `down`, as far as following it goes.
pub(crate) fn at_end(down: Travel, y: f32) -> bool {
    down.along(y) >= down.length() - AT_END_SLACK
}

/// The box whose top edge the view keeps where it is, and where that edge stood in the content.
#[derive(Clone, Copy)]
struct Anchor {
    node: NodeId,
    top: f32,
}

/// The layout and the offset the anchor was chosen against: while both stand, nothing moved the content or the view since.
#[derive(Clone, Copy, PartialEq)]
struct Seen {
    generation: u64,
    passes: u64,
    offset_y: f32,
}

/// What one scroll keeps about where its view stays.
pub(crate) struct ScrollPlace {
    content: Cell<Option<NodeId>>,
    /// Whether the scroll opens at all: not when its offset was kept from a tree built before.
    fresh: bool,
    opened: Cell<bool>,
    asked: RefCell<Option<OpenAt>>,
    follows: Cell<bool>,
    following: RwSignal<bool>,
    held: Cell<bool>,
    anchor: Cell<Option<Anchor>>,
    seen: Cell<Option<Seen>>,
}

impl ScrollPlace {
    pub(crate) fn new(fresh: bool) -> Self {
        Self {
            content: Cell::new(None),
            fresh,
            opened: Cell::new(false),
            asked: RefCell::new(None),
            follows: Cell::new(false),
            following: signal(false),
            held: Cell::new(false),
            anchor: Cell::new(None),
            seen: Cell::new(None),
        }
    }

    pub(crate) fn hold_content(&self, content: NodeId) {
        self.content.set(Some(content));
    }

    /// Opens the view at `at`, unless it reopens at a kept place.
    pub(crate) fn open_at(&self, at: OpenAt) {
        if self.fresh && !self.opened.get() {
            *self.asked.borrow_mut() = Some(at);
        }
    }

    /// Whether the view has been laid out and opened, which is when an offset asked for can be reached.
    pub(crate) fn opened(&self) -> bool {
        self.opened.get()
    }

    /// The view is asked to go to the end before it is laid out: it opens there, kept place or not.
    pub(crate) fn open_at_end(&self) {
        *self.asked.borrow_mut() = Some(OpenAt::End);
    }

    pub(crate) fn declare_follows(&self) {
        self.follows.set(true);
    }

    pub(crate) fn follows(&self) -> bool {
        self.follows.get()
    }

    pub(crate) fn following(&self) -> RwSignal<bool> {
        self.following
    }

    /// Follows the end again from where the view is now, or lets it go.
    pub(crate) fn settle_following(&self, down: Travel, y: f32) {
        if self.follows.get() {
            self.following.set_if_changed(at_end(down, y));
        }
    }

    /// A hand is on the view, a finger, a pen, a button pressed in it or on its bar: content that arrives meanwhile does not move what the reader is holding, selecting or about to press.
    pub(crate) fn hold(&self, held: bool) {
        self.held.set(held);
    }

    /// Picks the box whose top the view keeps where it is: the first one, in the order the content holds them, whose top edge is in the view, looking inside a box that runs across the top edge before going on past it; failing that, the outermost box across the top edge. Hidden, sticky and empty boxes are passed over. Against the offset as it is now, and the layout as it was last published.
    fn choose_anchor(&self, viewport: &ScrollViewport, view: Rect) {
        let Some(content) = self.content.get() else {
            return;
        };
        let mut across = None;
        let found = first_starting_in(content, view, &mut across).or(across);
        let anchor = found.and_then(|node| {
            let rect = layout_signal(node)?.peek();
            Some(Anchor { node, top: rect.y })
        });
        self.anchor.set(anchor);
        self.seen.set(Some(Seen {
            generation: layout_reactive::layout_generation(),
            passes: layout_reactive::layout_passes(),
            offset_y: viewport.peek_offset().1,
        }));
    }

    /// Where the view goes to keep its anchor where it was, once the content moved under it and nothing moved the view: `None` while the anchor stands still, is gone or hidden, or the view is at the start, where a page is read from the top whatever arrives above.
    fn kept_offset(&self, down: Travel, y: f32) -> Option<f32> {
        let anchor = self.anchor.get()?;
        if layout_reactive::peek_hidden(anchor.node) || down.along(y) <= 0.0 {
            return None;
        }
        let moved = layout_signal(anchor.node)?.peek().y - anchor.top;
        (moved.abs() > f32::EPSILON).then(|| down.clamp(y + moved))
    }
}

/// The first box under `node` whose top edge `view` shows, in the order the content holds them, looking inside each one that runs across the view's top edge; the outermost of those is left in `across`.
fn first_starting_in(node: NodeId, view: Rect, across: &mut Option<NodeId>) -> Option<NodeId> {
    for child in layout_reactive::children(node) {
        if layout_reactive::peek_display_none(child) || layout_reactive::is_sticky(child) {
            continue;
        }
        let Some(rect) = layout_signal(child).map(|rect| rect.peek()) else {
            continue;
        };
        let shows = rect.width > 0.0
            && rect.height > 0.0
            && rect.x < view.x + view.width
            && rect.x + rect.width > view.x
            && rect.y < view.y + view.height
            && rect.y + rect.height > view.y;
        if !shows {
            continue;
        }
        if rect.y >= view.y {
            return Some(child);
        }
        across.get_or_insert(child);
        if let Some(found) = first_starting_in(child, view, &mut None) {
            return Some(found);
        }
    }
    None
}

/// What a scroll does once a layout pass has published: opens where it was told, the first time; follows the end while it is at it; and otherwise keeps the box at the top of the view where it was when content above it grew, shrank, arrived or left, as long as nothing moved the view meanwhile, since a scroll the reader or the app made is where the view was meant to go.
pub(crate) fn after_layout(viewport: &ScrollViewport) {
    let place = viewport.place();
    let Some((_, down)) = viewport.placed_travels() else {
        return;
    };
    let rect = viewport.rect().peek();
    if !place.opened.replace(true) {
        let asked = place.asked.borrow_mut().take();
        if let Some(asked) = asked {
            open(viewport, asked);
        }
        let (x, y) = viewport.peek_offset();
        place.settle_following(down, y);
        place.choose_anchor(viewport, Rect::new(x, y, rect.width, rect.height));
        return;
    }
    let asked = place.asked.borrow_mut().take();
    if let Some(asked) = asked {
        open(viewport, asked);
    }
    let (x, y) = viewport.peek_offset();
    if place.follows.get() && place.following.peek() {
        if !place.held.get() && !at_end(down, y) {
            viewport.command(x, down.end());
        }
        place.anchor.set(None);
        place.seen.set(None);
        return;
    }
    let now = Seen {
        generation: layout_reactive::layout_generation(),
        passes: layout_reactive::layout_passes(),
        offset_y: y,
    };
    match place.seen.get() {
        Some(seen) if seen == now => return,
        Some(seen)
            if Seen {
                passes: now.passes,
                ..seen
            } == now
                && !viewport.snaps() =>
        {
            if let Some(to) = place.kept_offset(down, y) {
                viewport.command(x, to);
            }
        }
        _ => {}
    }
    let (x, y) = viewport.peek_offset();
    place.choose_anchor(viewport, Rect::new(x, y, rect.width, rect.height));
}

fn open(viewport: &ScrollViewport, at: OpenAt) {
    match at {
        OpenAt::Start => {}
        OpenAt::End => viewport.scroll_to_end(),
        OpenAt::PageAnchor(name) => {
            if let Some(item) = crate::anchor_line::place_in(viewport, &name) {
                viewport.reveal_at_start(item);
            }
        }
    }
}
