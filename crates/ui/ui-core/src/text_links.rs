//! The links among a paragraph's words, each a place the keyboard stops at where it stands in the sentence.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use geometry_core::Rect;
use layout_core::NodeId;
use platform_core::{
    Delivery, Destination, Event, FollowedBy, Key, KeyPress, LinkOpening, NamedKey, PointerButton,
};
use reactive_core::{RwSignal, signal, untrack};
use renderer_core::{BorderRadius, RectStyle, ShapeStyle, Span, SpanLink, WordLinks, links_among};
use ui_tree::{EventResult, RenderNode};

use crate::focus::{self, AccessAction, AmongWords, FocusId, Role};
use crate::surface_context::HomeSurface;
use crate::text_selection::Paragraph;
use crate::{LinkWatch, PressedBy, use_context};

/// A link among a paragraph's words, as its spans say it now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinkAt {
    /// Its first span's index among the spans.
    pub(crate) run: usize,
    /// How many boxes are set among the words before it.
    pub(crate) boxes_before: usize,
}

/// Every link among `spans`, in reading order, with its place among them.
pub(crate) fn links_of(spans: &[Span]) -> impl Iterator<Item = (LinkAt, SpanLink<'_>)> {
    let (mut counted, mut boxes_before) = (0, 0);
    links_among(spans).map(move |link| {
        let run = link.run;
        let since = &spans[std::mem::replace(&mut counted, run)..run];
        boxes_before += since.iter().filter(|span| span.inline.is_some()).count();
        (LinkAt { run, boxes_before }, link)
    })
}

/// The links of one paragraph, each in the tab order under an id that lasts as long as there is a link in its place, counted among the paragraph's links: words added after a link leave the keyboard on it.
pub(crate) struct TextLinks {
    paragraph: Rc<Paragraph>,
    node: NodeId,
    home: HomeSurface,
    /// What holds the paragraph and hears its links followed.
    watch: Option<LinkWatch>,
    stops: RefCell<Vec<Stop>>,
    /// The ids of `stops`, for the paragraph's view, which draws the ring of the one that holds the keyboard. The text may outlast the scope this belongs to, so its end reads the stops.
    ids: RwSignal<Vec<FocusId>>,
    is_open: Cell<bool>,
}

/// A link in the tab order.
struct Stop {
    id: FocusId,
    at: Rc<Cell<LinkAt>>,
}

impl TextLinks {
    pub(crate) fn of(paragraph: &Rc<Paragraph>, node: NodeId) -> Rc<Self> {
        Rc::new(Self {
            paragraph: Rc::clone(paragraph),
            node,
            home: HomeSurface::here(),
            watch: use_context(),
            stops: RefCell::default(),
            ids: signal(Vec::new()),
            is_open: Cell::new(true),
        })
    }

    /// Brings the stops in line with the links `spans` say.
    pub(crate) fn follow(&self, spans: &[Span]) {
        if !self.is_open.get() {
            return;
        }
        let links: Vec<LinkAt> = links_of(spans).map(|(at, _)| at).collect();
        untrack(|| {
            for (stop, now) in self.stops.borrow().iter().zip(&links) {
                stop.at.set(*now);
            }
            let held = self.stops.borrow().len();
            if held == links.len() {
                return;
            }
            let gone = self.stops.borrow_mut().split_off(links.len().min(held));
            for stop in gone {
                focus::unregister(stop.id);
            }
            for (nth, now) in links.iter().enumerate().skip(held) {
                let stop = self.register(nth, *now);
                self.stops.borrow_mut().push(stop);
            }
            self.ids
                .set(self.stops.borrow().iter().map(|stop| stop.id).collect());
        });
    }

    fn register(&self, nth: usize, now: LinkAt) -> Stop {
        let id = focus::next_id();
        let at = Rc::new(Cell::new(now));
        let words = Rc::new(LinkWords {
            paragraph: Rc::clone(&self.paragraph),
            nth,
            at: Rc::clone(&at),
            watch: self.watch,
        });
        focus::register_among_words(id, self.node, Rc::clone(&words) as Rc<dyn AmongWords>);
        focus::set_activation(id, move |_| words.go());
        Stop { id, at }
    }

    /// Takes every link out of the tab order, once the text is dropped.
    pub(crate) fn close(&self) {
        self.is_open.set(false);
        let stops = self.stops.take();
        self.home.with_entered(|| {
            for stop in stops {
                focus::unregister(stop.id);
            }
        });
    }

    pub(crate) fn watch(&self) -> Option<LinkWatch> {
        self.watch
    }

    /// Follows the link to `destination` the pointer pressed and released `button` on.
    pub(crate) fn released(&self, destination: &Destination, button: PointerButton) {
        follow(self.watch, destination, button);
    }

    /// Gives the keyboard to the link named by span `run`, which the pointer pressed.
    pub(crate) fn pressed(&self, run: usize) {
        let pressed = self
            .stops
            .borrow()
            .iter()
            .find(|stop| stop.at.get().run == run)
            .map(|stop| stop.id);
        if let Some(id) = pressed {
            focus::request_from_pointer(id);
        }
    }

    /// What a key does while one of the links holds the keyboard: Enter follows it and Tab moves on, as on a link that is a box. A document's own `<a>` answers the Enter that reached it first, and reports it back.
    pub(crate) fn key(&self, event: &Event) -> EventResult {
        let Event::KeyPressed(KeyPress {
            key: Key::Named(key @ (NamedKey::Enter | NamedKey::Tab)),
            modifiers,
            delivery,
            ..
        }) = event
        else {
            return EventResult::Ignored;
        };
        let ids: Vec<FocusId> = self.stops.borrow().iter().map(|stop| stop.id).collect();
        let Some(id) = ids.into_iter().find(|&id| focus::is_key_target(id)) else {
            return EventResult::Ignored;
        };
        match key {
            NamedKey::Tab if modifiers.is_shift => focus::focus_previous(),
            NamedKey::Tab => focus::focus_next(),
            _ if *delivery == Delivery::Document => {}
            _ if focus::perform_by(id, AccessAction::Activate, PressedBy::Key) => {}
            _ => return EventResult::Ignored,
        }
        EventResult::Handled
    }

    /// What a document is told of the links among `spans`: which holds the keyboard, and the keys the app keeps from them. `None` where there is none.
    pub(crate) fn in_a_document(&self, spans: &[Span]) -> Option<WordLinks> {
        let ids = self.ids.get();
        let first = *ids.first()?;
        let nth = ids.iter().position(|&id| focus::is_focused(id));
        Some(WordLinks {
            focused: nth
                .and_then(|nth| links_among(spans).nth(nth))
                .map(|link| link.run as u32),
            consumes: focus::focusable_of(first, link_role(), None).consumes,
        })
    }

    /// The ring of the link the keyboard is on, around each line its words are broken over, in the coordinates of the paragraph's box: what is drawn under the words, and what over them.
    pub(crate) fn ring(&self) -> Option<(RenderNode, RenderNode)> {
        let ids = self.ids.get();
        let nth = ids.iter().position(|&id| focus::is_focus_visible(id))?;
        let ring = crate::focus_ring::focus_ring();
        let own = self.paragraph.set_in();
        let lines: Vec<Rect> = self
            .paragraph
            .link_rects(nth)
            .into_iter()
            .map(|line| Rect::new(line.x - own.x, line.y - own.y, line.width, line.height))
            .collect();
        if let Some(tint) = ring.cell_tint() {
            let tint = RectStyle::default().with_fill(tint);
            let tinted = lines.into_iter().map(|line| RenderNode::rect(line, tint));
            return Some((RenderNode::group(tinted), RenderNode::group([])));
        }
        let reach = ring.reach(0.0);
        let around = lines.into_iter().flat_map(|line| {
            let outside = Rect::new(
                line.x - reach,
                line.y - reach,
                line.width + 2.0 * reach,
                line.height + 2.0 * reach,
            );
            ring.nodes(outside, BorderRadius::all(reach), 0.0)
        });
        Some((RenderNode::group([]), RenderNode::group(around)))
    }
}

fn follow(watch: Option<LinkWatch>, destination: &Destination, button: PointerButton) -> bool {
    let opening = LinkOpening::pressed(crate::modifiers(), button);
    crate::link::follow_watched(watch, destination, FollowedBy::App(opening))
}

fn link_role() -> Role {
    Role::Link(renderer_core::Link::default())
}

/// The words of one link, as the tab order asks for them.
struct LinkWords {
    paragraph: Rc<Paragraph>,
    nth: usize,
    at: Rc<Cell<LinkAt>>,
    watch: Option<LinkWatch>,
}

impl LinkWords {
    fn go(&self) -> bool {
        let destination = untrack(|| self.paragraph.spans())
            .and_then(|spans| Some(links_among(&spans).nth(self.nth)?.destination.clone()));
        destination
            .is_some_and(|destination| follow(self.watch, &destination, PointerButton::Primary))
    }
}

impl AmongWords for LinkWords {
    fn nth(&self) -> usize {
        self.nth
    }

    fn boxes_before(&self) -> usize {
        self.at.get().boxes_before
    }

    fn run(&self) -> u32 {
        self.at.get().run as u32
    }

    fn rects(&self) -> Vec<Rect> {
        untrack(|| self.paragraph.link_rects(self.nth))
    }
}

/// The bytes the words of the link `nth` among `spans` take.
pub(crate) fn words_of_link(spans: &[Span], nth: usize) -> Option<Range<usize>> {
    links_among(spans).nth(nth).map(|link| link.words)
}

#[cfg(test)]
#[path = "text_links.test.rs"]
mod tests;
