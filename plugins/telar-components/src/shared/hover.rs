//! [`HoverIntent`]: when the pointer means what it rests on, shared by everything that opens or lights as the pointer reaches it (a tooltip's hint, a hover card, a menu's submenu, a handle's rule), the [`HoverGroup`] of neighbors it belongs to, and the [`HoverTokens`] it is timed by.
//!
//! **What it owns:** the wait before the pointer means a trigger, the grace that keeps what a trigger opened while the pointer crosses into it, the moment it stays after the pointer leaves where a member lingers, switching at once between neighboring triggers, and one open at a time among them. **What it does not own:** what opens, the keyboard, or anything else that shows or hides it; its user reads what the pointer says and tells it what is shown.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use telar::{
    Memo, NodeId, Rect, RwSignal, Timer, effect, focus, kept, memo, on_cleanup, pointer_position,
    run_after, signal, untrack, visible_rect,
};

/// Where the pointer last stood over the rows of a component whose cursor follows it, which tells a pointer that moved from rows that scrolled under a still one.
pub(crate) struct PointerTrail(Cell<Option<(f32, f32)>>);

impl PointerTrail {
    /// A trail that starts where the pointer is, so rows shown under it are not pointed at until it moves.
    pub(crate) fn from_here() -> Self {
        Self(Cell::new(pointer_position()))
    }

    /// Whether the pointer stands elsewhere than when last asked.
    pub(crate) fn moved(&self) -> bool {
        let at = pointer_position();
        self.0.replace(at) != at
    }
}

/// The timing every hover in the catalog shares, which an application's theme supplies through a `#[theme(extension)]` field: a tooltip, a submenu and a resize handle wait, linger and pass on alike, and a plugin's own [`HoverIntent`] with them.
///
/// Every field left `None` takes the time named beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct HoverTokens {
    /// How long the pointer rests on a trigger before what it shows opens: a tooltip's hint, a hover card. Long enough that a pointer passing over a row of controls on its way elsewhere raises none of them. A tooltip's or a hover card's own `open_delay` wins over it. `None` is half a second.
    #[token(or = || Duration::from_millis(500))]
    pub open_delay: Option<Duration>,
    /// How long what a trigger opened stays while the pointer, off the trigger, heads into it: long enough to cross the gap, or the rows between a menu row and its submenu, without it closing under the pointer, short enough that a pointer that stops on the way does not hold it open. A pointer still drawing nearer when it is over is given as long again, however slowly it goes. `None` is 150 ms.
    #[token(or = || Duration::from_millis(150))]
    pub close_delay: Option<Duration>,
    /// How long after the last of a group of neighbors closes the next one opens the moment the pointer reaches it: the pointer moving along a toolbar reads each hint in turn without waiting at each. `None` is 300 ms.
    #[token(or = || Duration::from_millis(300))]
    pub pass_on: Option<Duration>,
    /// How long the pointer rests on a resize handle or a splitter before its rule lights: shorter than [`open_delay`](Self::open_delay), since the rule only says the handle can be dragged and covers nothing, long enough that a pointer passing over it lights nothing. `None` is 300 ms.
    #[token(or = || Duration::from_millis(300))]
    pub light_delay: Option<Duration>,
    /// How long the pointer rests on a menu's branch before its submenu opens, the menu being open already: the row takes the cursor at once, and a pointer moving down past it opens nothing on its way. `None` is 100 ms.
    #[token(or = || Duration::from_millis(100))]
    pub submenu_delay: Option<Duration>,
    /// How long the pointer rests on an item of a navigation menu before its panel opens: shorter than [`open_delay`](Self::open_delay), since the panel is what the pointer went to the item for, long enough that a pointer crossing the bar on its way down the page opens none. A navigation menu's own `open_delay` wins over it. `None` is 200 ms.
    #[token(or = || Duration::from_millis(200))]
    pub panel_delay: Option<Duration>,
    /// How long a panel the pointer opened stays once the pointer has left it and its trigger for anywhere else, as a navigation menu's panel and a hover card do: a pointer that overshoots the panel's edge and comes straight back finds it still open. `None` is 300 ms.
    #[token(or = || Duration::from_millis(300))]
    pub leave_delay: Option<Duration>,
}

type Wait = Box<dyn Fn(&HoverTokens) -> Duration>;

/// The triggers of one kind on a surface, which are each other's neighbors wherever they stand: kept on the surface, so two windows never share one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverNeighbors {
    /// Every tooltip's trigger, and every other hint that should pass on to and from them.
    Hints,
    /// Every hover card's trigger, and every other card of rich content that should pass on to and from them. Apart from the hints, so a hint read on the way never shows a card at once.
    Cards,
}

/// When a member opens without waiting out the open delay.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Warmth {
    /// While another member shows, or one closed less than [`HoverTokens::pass_on`] ago.
    AfterShown,
    /// Always: the members are the rows of something already open, every one a neighbor of what opened it.
    Always,
    /// Never: a trigger with no neighbors waits every time.
    Never,
}

/// Triggers that are each other's neighbors: at most one of them shows by the pointer, the next opens at once while one shows or has just closed, and none takes over while the pointer heads into what the one shown opened.
///
/// Every [`HoverIntent`] belongs to one, which says when its members wait: [`on_surface`](Self::on_surface) and [`neighbors`](Self::neighbors) for triggers along a surface, [`inside_open`](Self::inside_open) for the rows of something open, [`alone`](Self::alone) for a trigger with no neighbors.
pub struct HoverGroup {
    warmth: Warmth,
    shown: Cell<usize>,
    latest: RefCell<Weak<HoverIntent>>,
    passing_on: Cell<bool>,
    cooling: Cell<Option<Timer>>,
    crossing: RefCell<Weak<HoverIntent>>,
    waiting: RefCell<Vec<Weak<HoverIntent>>>,
}

impl HoverGroup {
    fn new(warmth: Warmth) -> Rc<Self> {
        Rc::new(Self {
            warmth,
            shown: Cell::new(0),
            latest: RefCell::default(),
            passing_on: Cell::new(false),
            cooling: Cell::new(None),
            crossing: RefCell::default(),
            waiting: RefCell::default(),
        })
    }

    /// The group every trigger of `kind` on the surface shares, the catalog's and a plugin's alike.
    pub fn on_surface(kind: HoverNeighbors) -> Rc<Self> {
        let key = match kind {
            HoverNeighbors::Hints => "telar_components.hover.hints",
            HoverNeighbors::Cards => "telar_components.hover.cards",
        };
        kept(key, Self::neighbors)
    }

    /// A new group of neighbors, for a kind of trigger of a plugin's own: each waits its wait while none of them shows, and opens at once while one does or for [`HoverTokens::pass_on`] after. A plugin keeps it on the surface itself, through [`telar::kept`] under a key of its own, so every trigger of the kind on a surface finds the same group.
    pub fn neighbors() -> Rc<Self> {
        Self::new(Warmth::AfterShown)
    }

    /// A group for the rows of a panel already open, such as a menu's: each means the pointer the moment it reaches it, whatever its wait, unless the pointer is on its way into what another opened.
    pub fn inside_open() -> Rc<Self> {
        Self::new(Warmth::Always)
    }

    /// A group of one trigger, which waits its wait every time the pointer reaches it: a resize handle, whose rule lighting as the pointer passes on its way elsewhere would only flash.
    pub fn alone() -> Rc<Self> {
        Self::new(Warmth::Never)
    }

    fn warm(&self) -> bool {
        match self.warmth {
            Warmth::Always => true,
            Warmth::Never => false,
            Warmth::AfterShown => self.shown.get() > 0 || self.passing_on.get(),
        }
    }

    /// Whether a member other than `member` holds the pointer on its way into what it opened. The member shown last is asked first whether the pointer has left it, since one move tells each trigger in turn and `member` may hear its arrival before that member hears its leaving.
    fn held_from(&self, member: &Rc<HoverIntent>) -> bool {
        let latest = self.latest.borrow().upgrade();
        if let Some(latest) = latest.filter(|latest| !Rc::ptr_eq(latest, member)) {
            latest.recheck();
        }
        let crossing = self.crossing.borrow().upgrade();
        let held = crossing.is_some_and(|crossing| !Rc::ptr_eq(&crossing, member));
        let mut waiting = self.waiting.borrow_mut();
        let member = Rc::downgrade(member);
        if held && !waiting.iter().any(|waiting| waiting.ptr_eq(&member)) {
            waiting.push(member);
        }
        held
    }

    fn cross(&self, member: &Rc<HoverIntent>) {
        self.crossing.replace(Rc::downgrade(member));
    }

    /// `member` no longer holds the pointer on its way: each member that waited on it considers opening again.
    fn uncross(&self, member: &HoverIntent) {
        let crossing = self.crossing.borrow().upgrade();
        if !crossing.is_some_and(|crossing| std::ptr::eq(Rc::as_ptr(&crossing), member)) {
            return;
        }
        self.crossing.replace(Weak::new());
        let waiting = std::mem::take(&mut *self.waiting.borrow_mut());
        for waiting in waiting.iter().filter_map(Weak::upgrade) {
            waiting.consider();
        }
    }

    /// One more member shows, `member`, and the one shown before it goes: the pointer moving along a row of triggers crosses what it leaves behind, which would otherwise linger over the next.
    fn opened(&self, member: &Rc<HoverIntent>) {
        let before = self.latest.replace(Rc::downgrade(member)).upgrade();
        if let Some(before) = before.filter(|before| !Rc::ptr_eq(before, member)) {
            before.put_away();
        }
        self.shown.set(self.shown.get() + 1);
        self.cooling.take();
        self.passing_on.set(true);
    }

    fn closed(self: &Rc<Self>, pass_on: Duration) {
        self.shown.set(self.shown.get().saturating_sub(1));
        if self.shown.get() > 0 {
            return;
        }
        let group = Rc::downgrade(self);
        self.cooling.set(Some(run_after(pass_on, move || {
            if let Some(group) = group.upgrade() {
                group.passing_on.set(false);
            }
        })));
    }
}

/// Whether the pointer at a trigger means it: near it (over the trigger or what it opened, or on its way from one to the other, drawing nearer every [`HoverTokens::close_delay`]) and rested there for its wait, or at once beside a neighbor that shows.
///
/// What was opened from inside what the trigger opened, a menu from a button in a card, keeps the pointer near as well, wherever the pointer goes, until it is put away.
///
/// Its user hands the trigger's hover to [`over_trigger`](Self::over_trigger) and its moves to [`moved`](Self::moved), the panel's hover to [`over_panel`](Self::over_panel) where the panel is drawn apart from the trigger, and says what is shown through [`shown_when`](Self::shown_when), once. A plugin's own hover panel is timed as the catalog's are when built through one, as `tooltip` does:
///
/// ```ignore
/// let trigger: RwSignal<Option<NodeId>> = signal(None);
/// let panel: RwSignal<Option<NodeId>> = signal(None);
/// let pointer = HoverIntent::new(
///     HoverGroup::on_surface(HoverNeighbors::Hints),
///     HoverTokens::open_delay,
///     move || trigger.peek(),
///     move || panel.peek(),
/// );
/// let shown = pointer.shown_when(move |means| means || keyboard_on());
/// ```
pub struct HoverIntent {
    group: Rc<HoverGroup>,
    tokens: Memo<HoverTokens>,
    wait: Wait,
    trigger: Box<dyn Fn() -> Option<NodeId>>,
    panel: Box<dyn Fn() -> Option<NodeId>>,
    over_trigger: Cell<bool>,
    over_panel: Cell<bool>,
    /// Whether something opened from inside what the trigger opened shows.
    opened_from: Cell<bool>,
    left_from: Cell<Option<(f32, f32)>>,
    aside: Cell<bool>,
    near: RwSignal<bool>,
    rested: RwSignal<bool>,
    resting: Cell<Option<Timer>>,
    grace: Cell<Option<Timer>>,
    linger: RefCell<Option<Wait>>,
    lingering: Cell<Option<Timer>>,
    shown: Cell<bool>,
    gone: Cell<bool>,
}

impl HoverIntent {
    /// A member of `group`, whose trigger is the node `trigger` reads and what it opens the node `panel` reads, once drawn (`None` for a trigger that opens nothing apart from itself, as a handle's rule); the pointer means it after resting there for what `wait` reads of the theme's [`HoverTokens`] (`HoverTokens::open_delay` for a hint, `HoverTokens::light_delay` for a handle), where its group makes it wait at all.
    pub fn new(
        group: Rc<HoverGroup>,
        wait: impl Fn(&HoverTokens) -> Duration + 'static,
        trigger: impl Fn() -> Option<NodeId> + 'static,
        panel: impl Fn() -> Option<NodeId> + 'static,
    ) -> Rc<Self> {
        let intent = Rc::new(Self {
            group,
            tokens: memo(HoverTokens::current),
            wait: Box::new(wait),
            trigger: Box::new(trigger),
            panel: Box::new(panel),
            over_trigger: Cell::new(false),
            over_panel: Cell::new(false),
            opened_from: Cell::new(false),
            left_from: Cell::new(None),
            aside: Cell::new(false),
            near: signal(false),
            rested: signal(false),
            resting: Cell::new(None),
            grace: Cell::new(None),
            linger: RefCell::new(None),
            lingering: Cell::new(None),
            shown: Cell::new(false),
            gone: Cell::new(false),
        });
        let held = intent.clone();
        on_cleanup(move || held.forget());
        intent
    }

    /// Whether the pointer is near the trigger, read reactively: over it or what it opened, or on its way between them.
    pub fn near(&self) -> bool {
        self.near.get()
    }

    /// What is shown, worked out by `show` from whether the pointer means the trigger, read reactively, and told to the group: whatever else shows it (the keyboard) makes it the one shown among its neighbors too.
    pub fn shown_when(self: &Rc<Self>, show: impl Fn(bool) -> bool + 'static) -> Memo<bool> {
        let intent = self.clone();
        let showing = memo(move || show(intent.near.get() && intent.rested.get()));
        let intent = self.clone();
        effect(move || {
            let now = showing.get();
            untrack(|| intent.report(now));
        });
        let intent = self.clone();
        effect(move || {
            let panel = showing
                .get()
                .then(|| untrack(|| (intent.panel)()))
                .flatten();
            let opened = focus::opened_within(panel);
            if intent.opened_from.replace(opened) != opened {
                untrack(|| intent.settle());
            }
        });
        showing
    }

    /// `shown`, held back until it has held for what `wait` reads of the theme's [`HoverTokens`] on end, read reactively: what a trigger meant at once opens only after it, as a menu's branch, which takes the cursor the moment the pointer means it and opens its submenu [`HoverTokens::submenu_delay`] later, so a pointer moving down past it opens nothing on its way.
    pub fn held_for(
        self: &Rc<Self>,
        shown: Memo<bool>,
        wait: impl Fn(&HoverTokens) -> Duration + 'static,
    ) -> Memo<bool> {
        let held = signal(false);
        let waiting: Rc<Cell<Option<Timer>>> = Rc::default();
        let intent = self.clone();
        effect(move || {
            let now = shown.get();
            untrack(|| {
                waiting.take();
                if !now {
                    if held.peek() {
                        held.set(false);
                    }
                    return;
                }
                if held.peek() || intent.gone.get() {
                    return;
                }
                waiting.set(Some(run_after(wait(&intent.tokens()), move || {
                    held.set(true);
                })));
            });
        });
        memo(move || held.get())
    }

    /// Keeps the pointer near for what `wait` reads of the theme's [`HoverTokens`] once it has left the trigger and what it opened for anywhere else, rather than letting go at once, as a navigation menu's panel waits [`HoverTokens::leave_delay`]: a pointer that comes back meanwhile finds it as it was, and a neighbor shown meanwhile puts it away at once.
    pub fn lingers(&self, wait: impl Fn(&HoverTokens) -> Duration + 'static) {
        self.linger.replace(Some(Box::new(wait)));
    }

    /// The pointer came onto the trigger or left it.
    pub fn over_trigger(self: &Rc<Self>, over: bool) {
        self.over_trigger.set(over);
        self.settle();
    }

    /// The pointer came onto what the trigger opened or left it. Left while it still stands over it, it left the surface, or something covered it: it is heading nowhere.
    pub fn over_panel(self: &Rc<Self>, over: bool) {
        self.over_panel.set(over);
        if !over && self.on_panel() {
            self.left_from.set(None);
        }
        self.settle();
    }

    fn on_panel(&self) -> bool {
        match (pointer_position(), (self.panel)().and_then(visible_rect)) {
            (Some((x, y)), Some(panel)) => panel.contains(x, y),
            _ => false,
        }
    }

    /// The pointer moved over the trigger: where it last stood there is where it left from, which says where it is heading once it has.
    pub fn moved(&self) {
        if let Some(at) = pointer_position() {
            self.left_from.set(Some(at));
        }
    }

    /// The trigger was pressed: put away, or no longer about to show, until the pointer has left.
    pub fn pressed(self: &Rc<Self>) {
        self.put_away();
    }

    fn tokens(&self) -> HoverTokens {
        untrack(|| self.tokens.get())
    }

    fn settle(self: &Rc<Self>) {
        self.settle_over(self.over_trigger.get() || self.over_opened());
    }

    /// Whether the pointer is over what the trigger opened, or something opened from inside that shows, which stands for it.
    fn over_opened(&self) -> bool {
        self.over_panel.get() || self.opened_from.get()
    }

    /// [`settle`](Self::settle) for a pointer that may have left the trigger without the trigger having heard it yet: over the trigger only while it is also inside the trigger's rect.
    fn recheck(self: &Rc<Self>) {
        let on_trigger = self.over_trigger.get()
            && match (pointer_position(), (self.trigger)().and_then(visible_rect)) {
                (Some((x, y)), Some(rect)) => rect.contains(x, y),
                _ => true,
            };
        self.settle_over(on_trigger || self.over_opened());
    }

    fn settle_over(self: &Rc<Self>, over: bool) {
        if self.gone.get() {
            return;
        }
        if !over {
            self.aside.set(false);
        }
        if over {
            self.grace.take();
            self.lingering.take();
            self.group.uncross(self);
            self.set_near(!self.aside.get());
        } else if !self.near.peek() || !self.heading() {
            self.grace.take();
            self.group.uncross(self);
            self.linger_or_leave();
        } else if !self.in_grace() {
            self.give_grace();
            self.group.cross(self);
        }
    }

    /// Keeps the pointer near for [`HoverTokens::close_delay`], and as long again each time it is over while the pointer is still heading into what the trigger opened and has drawn nearer to it.
    fn give_grace(self: &Rc<Self>) {
        let away = self.away_from_panel();
        let intent = Rc::downgrade(self);
        let grace = run_after(self.tokens().close_delay(), move || {
            let Some(intent) = intent.upgrade() else {
                return;
            };
            intent.grace.take();
            if intent.heading() && intent.away_from_panel() < away {
                intent.give_grace();
                return;
            }
            intent.linger_or_leave();
            intent.group.uncross(&intent);
        });
        self.grace.set(Some(grace));
    }

    /// How far the pointer is from what the trigger opened, infinitely while either is nowhere.
    fn away_from_panel(&self) -> f32 {
        match (pointer_position(), (self.panel)().and_then(visible_rect)) {
            (Some((x, y)), Some(panel)) => {
                let past = |at: f32, start: f32, extent: f32| {
                    (start - at).max(at - (start + extent)).max(0.0)
                };
                past(x, panel.x, panel.width).hypot(past(y, panel.y, panel.height))
            }
            _ => f32::INFINITY,
        }
    }

    /// The pointer has left for somewhere other than what the trigger opened: near no longer, at once or once the member's [`lingers`](Self::lingers) wait is over.
    fn linger_or_leave(self: &Rc<Self>) {
        let wait = match self.near.peek() {
            true => self
                .linger
                .borrow()
                .as_ref()
                .map(|wait| wait(&self.tokens())),
            false => None,
        };
        let Some(wait) = wait else {
            self.lingering.take();
            self.set_near(false);
            return;
        };
        let running = self.lingering.take();
        if running.is_some() {
            self.lingering.set(running);
            return;
        }
        let intent = Rc::downgrade(self);
        self.lingering.set(Some(run_after(wait, move || {
            if let Some(intent) = intent.upgrade() {
                intent.lingering.take();
                intent.set_near(false);
            }
        })));
    }

    fn in_grace(&self) -> bool {
        let grace = self.grace.take();
        let running = grace.is_some();
        self.grace.set(grace);
        running
    }

    /// Whether the pointer, off the trigger, is heading into what it opened: inside the shape spanned by the point it left the trigger from and the panel, the panel included, since the panel hears the pointer arrive after the trigger may have heard it leave. One that left the surface is still where it last moved, inside what it left, so it is heading nowhere.
    fn heading(&self) -> bool {
        let (Some(at), Some(from), Some(panel)) = (
            pointer_position(),
            self.left_from.get(),
            (self.panel)().and_then(visible_rect),
        ) else {
            return false;
        };
        let on_trigger = (self.trigger)()
            .and_then(visible_rect)
            .is_some_and(|trigger| trigger.contains(at.0, at.1));
        !on_trigger && within_reach(from, panel, at)
    }

    fn set_near(self: &Rc<Self>, near: bool) {
        if self.near.peek() != near {
            self.near.set(near);
        }
        self.consider();
    }

    /// Opens, waits out the open delay, or waits on a neighbor the pointer is heading into, as the pointer now is.
    fn consider(self: &Rc<Self>) {
        if self.gone.get() {
            return;
        }
        if !self.near.peek() {
            self.resting.take();
            if self.rested.peek() {
                self.rested.set(false);
            }
            return;
        }
        let resting = self.resting.take();
        let waits = resting.is_some();
        self.resting.set(resting);
        if self.rested.peek() || waits || self.group.held_from(self) {
            return;
        }
        if self.group.warm() {
            self.rested.set(true);
            return;
        }
        let delay = (self.wait)(&self.tokens());
        let rested = self.rested;
        self.resting
            .set(Some(run_after(delay, move || rested.set(true))));
    }

    /// Puts this member away for another shown among its neighbors, and while the pointer is still over it, as over two triggers one inside the other, keeps it away until the pointer has left.
    fn put_away(self: &Rc<Self>) {
        self.aside
            .set(self.over_trigger.get() || self.over_panel.get());
        self.grace.take();
        self.lingering.take();
        self.group.uncross(self);
        if !self.gone.get() {
            self.set_near(false);
        }
    }

    fn report(self: &Rc<Self>, now: bool) {
        if self.gone.get() || self.shown.replace(now) == now {
            return;
        }
        if now {
            self.group.opened(self);
        } else {
            self.over_panel.set(false);
            self.group.closed(self.tokens().pass_on());
        }
    }

    fn forget(&self) {
        self.gone.set(true);
        self.resting.take();
        self.grace.take();
        self.lingering.take();
        self.group.uncross(self);
        if self.shown.replace(false) {
            self.group.closed(self.tokens().pass_on());
        }
    }
}

/// Whether `at` lies in the smallest convex shape holding the point `from` and the rect `to`: the panel itself, or the fan of triangles from `from` to each of its edges, through which a pointer leaving `from` passes on a straight path into it.
fn within_reach(from: (f32, f32), to: Rect, at: (f32, f32)) -> bool {
    if to.contains(at.0, at.1) {
        return true;
    }
    let corners = [
        (to.x, to.y),
        (to.x + to.width, to.y),
        (to.x + to.width, to.y + to.height),
        (to.x, to.y + to.height),
    ];
    (0..corners.len()).any(|i| in_triangle(at, from, corners[i], corners[(i + 1) % corners.len()]))
}

fn in_triangle(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let side = |(x1, y1): (f32, f32), (x2, y2): (f32, f32)| {
        (x2 - x1) * (p.1 - y1) - (y2 - y1) * (p.0 - x1)
    };
    let (ab, bc, ca) = (side(a, b), side(b, c), side(c, a));
    let below = ab < 0.0 || bc < 0.0 || ca < 0.0;
    let above = ab > 0.0 || bc > 0.0 || ca > 0.0;
    !(below && above)
}
