//! [`CarouselContext`]: the membership a [`carousel`](crate::carousel) gives the [`carousel_item`](crate::carousel_item)s it holds, and the state both read: how long each item is, where it stands along the track, which items are in view, and the position the carousel rests at.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use telar::{
    Announcement, Axis, Binding, Handler, MemberId, Members, Membership, Memo, NodeId, RwSignal,
    SnapAlign, Timer, batch, effect, layout_signal, memo, run_after, signal, untrack,
    use_reduced_motion, use_surface_width, use_theme_tokens,
};

use crate::strings;

/// Two places along the track closer than this are one, as a scroll that snaps takes them.
const SAME_PLACE: f32 = 0.5;

/// How a carousel lays out its items, fixed as it is built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Arrangement {
    pub(crate) per_view: usize,
    pub(crate) narrow_per_view: Option<usize>,
    pub(crate) step: Option<usize>,
    pub(crate) gap: f32,
    pub(crate) axis: Axis,
    pub(crate) align: SnapAlign,
    pub(crate) contain: bool,
    pub(crate) loops: bool,
    pub(crate) fade: bool,
    pub(crate) free: bool,
    pub(crate) auto_height: bool,
}

/// Where the items of a sliding carousel stand along its track, and where the view rests at each of its positions, all counted from the track's start in the direction it is read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Track {
    /// How long each item is along the track.
    pub(crate) item: f32,
    /// The room before the first item, which lets it come to rest where the alignment puts it when the ends are not kept within the view.
    pub(crate) lead: f32,
    /// The room after the last item.
    pub(crate) trail: f32,
    /// The column each item stands in, in the order the items are drawn.
    pub(crate) columns: Vec<usize>,
    /// Where the view rests at each position, in the order the positions run along the track.
    rests: Vec<f32>,
    gap: f32,
    view: f32,
}

/// What a track is laid out from.
struct Laid {
    count: usize,
    view: f32,
    per_view: usize,
    step: usize,
    gap: f32,
    align: SnapAlign,
    padded: bool,
    shift: usize,
}

impl Track {
    fn lay_out(laid: Laid) -> Self {
        let Laid {
            count,
            view,
            per_view,
            step,
            gap,
            align,
            padded,
            shift,
        } = laid;
        let item = ((view - gap * (per_view - 1) as f32) / per_view as f32).max(0.0);
        let free = (view - item).max(0.0);
        let (lead, trail) = match (padded, align) {
            (false, _) => (0.0, 0.0),
            (true, SnapAlign::Start) => (0.0, free),
            (true, SnapAlign::Center) => (free / 2.0, free / 2.0),
            (true, SnapAlign::End) => (free, 0.0),
        };
        let groups = count.div_ceil(step);
        let size_of = |group: usize| step.min(count - group * step);
        let group_in = |slot: usize| (slot + shift) % groups.max(1);
        let mut first_column = vec![0; groups];
        let mut column = 0;
        for slot in 0..groups {
            first_column[group_in(slot)] = column;
            column += size_of(group_in(slot));
        }
        let columns = (0..count)
            .map(|index| first_column[index / step] + index % step)
            .collect();
        let mut track = Self {
            item,
            lead,
            trail,
            columns,
            rests: Vec::new(),
            gap,
            view,
        };
        let length = lead + trail + count as f32 * item + count.saturating_sub(1) as f32 * gap;
        let travel = (length - view).max(0.0);
        let mut rests: Vec<f32> = (0..groups)
            .map(|slot| {
                let start = track.start_of(first_column[group_in(slot)]);
                let rest = match align {
                    SnapAlign::Start => start,
                    SnapAlign::Center => start + item / 2.0 - view / 2.0,
                    SnapAlign::End => start + item - view,
                };
                rest.clamp(0.0, travel)
            })
            .collect();
        rests.dedup_by(|later, kept| (*later - *kept).abs() < SAME_PLACE);
        track.rests = rests;
        track
    }

    fn start_of(&self, column: usize) -> f32 {
        self.lead + column as f32 * (self.item + self.gap)
    }

    /// How many positions the view rests at.
    pub(crate) fn positions(&self) -> usize {
        self.rests.len()
    }

    /// The items wholly in view while the view rests at the position along the track `slot`, in the order they are drawn.
    fn in_view(&self, slot: usize) -> Vec<usize> {
        let Some(&rest) = self.rests.get(slot) else {
            return Vec::new();
        };
        self.columns
            .iter()
            .enumerate()
            .filter(|&(_, &column)| {
                let start = self.start_of(column);
                start >= rest - SAME_PLACE && start + self.item <= rest + self.view + SAME_PLACE
            })
            .map(|(index, _)| index)
            .collect()
    }
}

/// The membership a [`carousel`](crate::carousel) gives the [`carousel_item`](crate::carousel_item)s it holds, which each finds as it builds and joins.
#[derive(Clone, Membership)]
pub(crate) struct CarouselContext {
    pub(crate) carousel: Rc<Carousel>,
}

/// What a carousel does once it has moved.
pub(crate) struct Handlers {
    pub(crate) on_change: Option<Handler<fn(usize)>>,
    pub(crate) autoplay: Option<Duration>,
}

/// The state of one [`carousel`](crate::carousel): the items joined to it, the track they stand on, the position it rests at and whether it plays on its own.
pub(crate) struct Carousel {
    pub(crate) arrangement: Arrangement,
    members: Members<RwSignal<Option<NodeId>>>,
    /// The box the items are drawn in.
    pub(crate) content: RwSignal<Option<NodeId>>,
    /// How long the view is along the track.
    pub(crate) view: RwSignal<f32>,
    /// The position along the track the view rests at, which the scroll it slides in reads and writes.
    pub(crate) slot: RwSignal<usize>,
    /// How many groups of items the track starts after the first, for a carousel that loops: the groups before it stand after the last.
    shift: RwSignal<usize>,
    /// A slot the track is about to report as it takes a new turn, which says nothing new of the position.
    turning: Cell<Option<usize>>,
    position: RwSignal<usize>,
    value: Binding<usize>,
    track: Memo<Track>,
    /// Whether it plays on its own, when it is given a delay to.
    pub(crate) playing: RwSignal<bool>,
    /// Whether someone is at it: the pointer over it, the keyboard in it, a finger on it.
    pub(crate) engaged: RwSignal<bool>,
    /// Whether the move under way is its own, which it does not announce.
    by_itself: Cell<bool>,
    said: RwSignal<Announcement>,
    timer: RefCell<Option<Timer>>,
    handlers: Handlers,
}

impl Carousel {
    /// A carousel laid out as `arrangement` says, resting at the position `value` holds, answering its caller through `handlers`.
    pub(crate) fn new(
        arrangement: Arrangement,
        value: Binding<usize>,
        handlers: Handlers,
    ) -> Rc<Self> {
        let content: RwSignal<Option<NodeId>> = signal(None);
        let members = Members::new(move || content.get());
        let view = signal(0.0);
        let shift = signal(0);
        let start = value.peek();
        let track = {
            let members = members.clone();
            memo(move || {
                let count = members.drawn().len();
                let (per_view, step) = (per_view(&arrangement), step(&arrangement));
                let turns = turns(&arrangement, count);
                Track::lay_out(Laid {
                    count,
                    view: view.get(),
                    per_view,
                    step,
                    gap: arrangement.gap,
                    align: arrangement.align,
                    padded: !arrangement.contain || turns,
                    shift: if turns { shift.get() } else { 0 },
                })
            })
        };
        let carousel = Rc::new(Self {
            arrangement,
            members,
            content,
            view,
            slot: signal(start),
            shift,
            turning: Cell::new(None),
            position: signal(start),
            value,
            track,
            playing: signal(handlers.autoplay.is_some()),
            engaged: signal(false),
            by_itself: Cell::new(false),
            said: signal(Announcement::default()),
            timer: RefCell::new(None),
            handlers,
        });
        carousel.follow();
        carousel
    }

    fn follow(self: &Rc<Self>) {
        let this = Rc::clone(self);
        effect(move || {
            let groups = this.groups();
            let turns = this.turns();
            untrack(|| this.arrange(groups, turns));
        });
        let this = Rc::clone(self);
        effect(move || {
            let slot = this.slot.get();
            untrack(|| this.landed(slot));
        });
        let this = Rc::clone(self);
        let started = Cell::new(false);
        effect(move || {
            let position = this.position.get();
            untrack(|| {
                let by_itself = this.by_itself.replace(false);
                if this.value.peek() != position {
                    this.value.set(position);
                    if let Some(on_change) = &this.handlers.on_change {
                        on_change.run(position);
                    }
                }
                if started.replace(true) && !by_itself {
                    this.announce();
                }
            });
        });
        let this = Rc::clone(self);
        effect(move || {
            let asked = this.value.get();
            untrack(|| {
                if asked != this.position.peek() {
                    this.show(asked);
                }
            });
        });
        let playing = self.playing;
        effect(move || {
            if use_reduced_motion() == Some(true) {
                untrack(|| playing.set(false));
            }
        });
        if let Some(delay) = self.handlers.autoplay {
            let this = Rc::clone(self);
            effect(move || {
                let plays = this.playing.get() && !this.engaged.get() && this.count() > 1;
                this.position.get();
                let weak = Rc::downgrade(&this);
                untrack(|| {
                    *this.timer.borrow_mut() =
                        plays.then(|| run_after(delay, move || advance(&weak)));
                });
            });
        }
    }

    /// Puts the track's turn and its slot back where the position wants them, once how many groups there are changes.
    fn arrange(&self, groups: usize, turns: bool) {
        let position = self.position.peek();
        batch(|| match turns {
            false => {
                self.shift.set_if_changed(0);
                self.slot.set_if_changed(position);
            }
            true => {
                let middle = self.middle(groups);
                self.shift
                    .set_if_changed((position + groups - middle) % groups);
                self.turning.set(Some(middle));
                if !self.slot.set_if_changed(middle) {
                    self.turning.set(None);
                }
            }
        });
    }

    /// Takes the slot the scroll rests at, or is on its way to, as where the carousel is now, and turns a track that loops so that position stands in its middle again.
    fn landed(&self, slot: usize) {
        if self.arrangement.fade || self.turning.take() == Some(slot) {
            return;
        }
        let groups = self.groups();
        let turns = self.turns();
        let position = match turns {
            true => (slot + self.shift.peek()) % groups,
            false => slot,
        };
        batch(|| {
            self.position.set_if_changed(position);
            if turns {
                let middle = self.middle(groups);
                let shift = (position + groups - middle) % groups;
                if self.shift.set_if_changed(shift) {
                    self.turning.set(Some(middle));
                }
            }
        });
    }

    /// The slot along the track the groups wrap around: the one with as many groups to either side of what it shows as there are.
    fn middle(&self, groups: usize) -> usize {
        let shown = per_view(&self.arrangement).div_ceil(step(&self.arrangement));
        match self.arrangement.align {
            SnapAlign::Start => (groups - shown) / 2,
            SnapAlign::Center => (groups - 1) / 2,
            SnapAlign::End => groups - 1 - (groups - shown) / 2,
        }
    }

    /// How many groups of items a move steps between, read reactively.
    fn groups(&self) -> usize {
        self.items().div_ceil(step(&self.arrangement))
    }

    /// Whether the track turns as it moves, so the first group stands after the last: a carousel that loops with enough groups to stand on either side of the ones in view. Read reactively.
    fn turns(&self) -> bool {
        turns(&self.arrangement, self.items())
    }

    /// Brings the position `target` into view, the shorter way round on a track that turns.
    pub(crate) fn show(&self, target: usize) {
        let count = untrack(|| self.count());
        if count == 0 {
            return;
        }
        let target = target.min(count - 1);
        if self.arrangement.fade {
            self.position.set_if_changed(target);
            return;
        }
        if !untrack(|| self.turns()) {
            self.slot.set_if_changed(target);
            return;
        }
        let groups = untrack(|| self.groups()) as isize;
        let current = self.position.peek() as isize;
        let mut along = (target as isize - current).rem_euclid(groups);
        if along > groups / 2 {
            along -= groups;
        }
        let from = (current - self.shift.peek() as isize).rem_euclid(groups);
        self.slot
            .set_if_changed((from + along).clamp(0, groups - 1) as usize);
    }

    /// Moves `by` positions toward the end, or toward the start when negative: round past either end when it loops, and no further than either end otherwise.
    pub(crate) fn walk(&self, by: isize) {
        let count = untrack(|| self.count()) as isize;
        if count == 0 {
            return;
        }
        let position = self.position.peek() as isize;
        let target = match self.arrangement.loops {
            true => (position + by).rem_euclid(count),
            false => (position + by).clamp(0, count - 1),
        };
        if target != position {
            self.show(target as usize);
        }
    }

    /// How many items the carousel holds, read reactively.
    pub(crate) fn items(&self) -> usize {
        self.members.drawn().len()
    }

    /// How many positions it rests at, one dot each, read reactively.
    pub(crate) fn count(&self) -> usize {
        match self.arrangement.fade {
            true => self.items(),
            false => self.track.get().positions(),
        }
    }

    /// The position it rests at, read reactively.
    pub(crate) fn position(&self) -> usize {
        self.position.get()
    }

    /// Whether a move toward the start is left, read reactively.
    pub(crate) fn has_previous(&self) -> bool {
        (self.arrangement.loops && self.count() > 1) || self.position() > 0
    }

    /// Whether a move toward the end is left, read reactively.
    pub(crate) fn has_next(&self) -> bool {
        (self.arrangement.loops && self.count() > 1) || self.position() + 1 < self.count()
    }

    /// What it last said to a reader, read reactively.
    pub(crate) fn said(&self) -> Announcement {
        self.said.get()
    }

    /// The track as laid out now, read reactively.
    pub(crate) fn track(&self) -> Track {
        self.track.get()
    }

    /// The items in view at the position it rests at, read reactively.
    pub(crate) fn in_view(&self) -> Vec<usize> {
        let position = self.position();
        if self.arrangement.fade {
            return vec![position];
        }
        let track = self.track();
        let slot = match self.turns() {
            true => (position + self.groups() - self.shift.get() % self.groups()) % self.groups(),
            false => position,
        };
        track.in_view(slot)
    }

    /// How many items each move steps, read reactively.
    pub(crate) fn step(&self) -> usize {
        step(&self.arrangement)
    }

    /// Makes the item being built one of the carousel's, standing on the box whose node is written into `node`.
    pub(crate) fn join(&self, node: RwSignal<Option<NodeId>>) -> MemberId {
        self.members.claim_box(node, node)
    }

    /// How tall the tallest item in view is, `None` before any is laid out, read reactively.
    pub(crate) fn shown_height(&self) -> Option<f32> {
        let drawn = self.members.drawn();
        self.in_view()
            .into_iter()
            .filter_map(|index| self.members.get(*drawn.get(index)?)?.get())
            .filter_map(|node| Some(layout_signal(node)?.get().height))
            .reduce(f32::max)
    }

    /// Where `member` stands among the items, `None` while it is not drawn among them, read reactively.
    pub(crate) fn index_of(&self, member: MemberId) -> Option<usize> {
        self.members
            .drawn()
            .iter()
            .position(|drawn| *drawn == member)
    }

    fn announce(&self) {
        let shown = self.in_view();
        let (Some(first), Some(last)) = (shown.first(), shown.last()) else {
            return;
        };
        let count = self.items().to_string();
        let words = match first == last {
            true => strings::text_with(
                strings::SLIDE_OF,
                &[("position", &(first + 1).to_string()), ("count", &count)],
            ),
            false => strings::text_with(
                strings::SLIDES_OF,
                &[
                    ("first", &(first + 1).to_string()),
                    ("last", &(last + 1).to_string()),
                    ("count", &count),
                ],
            ),
        };
        self.said.update(|said| said.say(words));
    }
}

/// Moves the carousel `weak` holds on by itself, back to the first after the last, saying nothing of it to a reader.
fn advance(weak: &Weak<Carousel>) {
    let Some(carousel) = weak.upgrade() else {
        return;
    };
    let count = carousel.count();
    let position = carousel.position.peek();
    let target = if position + 1 < count {
        position + 1
    } else {
        0
    };
    if target != position {
        carousel.by_itself.set(true);
        carousel.show(target);
    }
}

/// How many items show at once, read reactively: the narrow surface's count below the theme's `breakpoint_narrow`, and one when it fades.
fn per_view(arrangement: &Arrangement) -> usize {
    if arrangement.fade {
        return 1;
    }
    let narrow = arrangement
        .narrow_per_view
        .filter(|_| use_surface_width() < use_theme_tokens().breakpoint_narrow());
    narrow.unwrap_or(arrangement.per_view).max(1)
}

/// How many items a move steps, read reactively: as many as show at once unless it says otherwise, and never more.
fn step(arrangement: &Arrangement) -> usize {
    let shown = per_view(arrangement);
    arrangement.step.unwrap_or(shown).clamp(1, shown)
}

/// Whether a carousel laid out as `arrangement` says turns its track with `count` items, read reactively.
fn turns(arrangement: &Arrangement, count: usize) -> bool {
    let step = step(arrangement);
    let shown = per_view(arrangement).div_ceil(step);
    arrangement.loops && !arrangement.fade && count.div_ceil(step) >= shown + 2
}
