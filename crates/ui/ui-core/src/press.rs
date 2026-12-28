//! The press gesture: taps, long presses, and the non-primary buttons a box may also answer.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::thread::LocalKey;
use std::time::Duration;

use geometry_core::Rect;
use platform_core::{
    ActivatedBy, Delivery, Destination, Event, FollowedBy, LinkOpening, PointerButton,
    PointerSource, PressCount, TAP_SLOP,
};
use reactive_core::{Memo, RwSignal, Timer, detached, memo, run_after, signal};
use theme_core::use_theme_tokens;
use ui_tree::EventResult;

use crate::pointer::{Pointing, TouchPress};
use crate::press_count::PressRun;
use crate::{KeptHandler, LinkWatch, use_context};

reactive_core::dropless_thread_local! {
    /// Whether the press being dispatched right now has already armed a long press somewhere below. See [`long_press_claimed`].
    static LONG_PRESS_CLAIMED: Cell<bool> = const { Cell::new(false) };
    /// Whether the scroll being dispatched right now was taken as a scroll by a scroll area below. See [`scrolled_within`].
    static SCROLLED: Cell<bool> = const { Cell::new(false) };
    /// The last finger press a long press answered, whose pressed look is over from that moment though the finger is still down. See [`long_pressed`].
    static LONG_PRESSED: RwSignal<Option<TouchPress>> = detached(|| signal(None));
    /// What the stroke under way is to the text a person selects. See [`text_took_stroke`].
    static TEXT_STROKE: RwSignal<TextStroke> = detached(|| signal(TextStroke::Elsewhere));
}

/// What a stroke is to the text a person selects ([`crate::text_selection`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextStroke {
    Elsewhere,
    /// It began on text a block selects, and has selected nothing yet.
    OnText,
    /// It began there and selects, so it is the text's alone.
    Taken,
}

fn set_text_stroke(now: TextStroke) {
    TEXT_STROKE.with(|stroke| {
        if stroke.peek() != now {
            stroke.set(now);
        }
    });
}

/// A stroke begins, on nothing a person selects until a text says it landed on it.
pub(crate) fn stroke_began() {
    set_text_stroke(TextStroke::Elsewhere);
}

/// Said by a text a block selects that the stroke beginning landed on.
pub(crate) fn stroke_landed_on_text() {
    set_text_stroke(TextStroke::OnText);
}

/// Gives the stroke under way to the text it began on, because it selected something there or let go of what was selected there: from then on it drags, presses and shows pressed no box around. A stroke that began anywhere else stays whose it is.
pub(crate) fn text_takes_stroke() {
    if TEXT_STROKE.with(|stroke| stroke.peek()) == TextStroke::OnText {
        set_text_stroke(TextStroke::Taken);
    }
}

/// Reactive: whether the last stroke is the text's it began on. See [`text_takes_stroke`].
pub(crate) fn text_took_stroke() -> bool {
    TEXT_STROKE.with(|stroke| stroke.get()) == TextStroke::Taken
}

/// Runs `dispatch` over the children and reports whether one of them armed a long press on this press: the innermost box that answers a long press takes it, as the innermost drag owns the stroke.
pub(crate) fn long_press_claimed<R>(dispatch: impl FnOnce() -> R) -> (R, bool) {
    raised_within(&LONG_PRESS_CLAIMED, dispatch)
}

/// Said by a text that times a finger held on it to select a word, so no box around it times a long press of its own.
pub(crate) fn claim_long_press() {
    LONG_PRESS_CLAIMED.with(|claimed| claimed.set(true));
}

/// Runs `dispatch` over the children and reports whether a scroll area among them took the stroke under way as a scroll: a stroke that scrolls is no tap and no long press of anything around it either.
pub(crate) fn scrolled_within<R>(dispatch: impl FnOnce() -> R) -> (R, bool) {
    raised_within(&SCROLLED, dispatch)
}

/// Said by a scroll area once the finger has scrolled it past its slop, so every box around it hears the stroke is a scroll.
pub(crate) fn scrolled() {
    SCROLLED.with(|scrolled| scrolled.set(true));
}

/// Reactive: whether the press a box was pressed by is one a long press has since answered, so the box is drawn at rest while the finger stays down.
pub(crate) fn long_pressed(pressed_by: Pointing) -> bool {
    let Pointing::Touch(press) = pressed_by else {
        return false;
    };
    LONG_PRESSED.with(|held| held.get()) == Some(press)
}

fn raised_within<R>(
    flag: &'static LocalKey<Cell<bool>>,
    dispatch: impl FnOnce() -> R,
) -> (R, bool) {
    let outer = flag.with(|raised| raised.replace(false));
    let answer = dispatch();
    let raised = flag.with(|raised| raised.replace(outer || raised.get()));
    (answer, raised)
}

/// A press ("tap") gesture that any container can opt into. Mirrors `Button`'s touch/scroll disambiguation without the button's hover/label concerns: the callback fires on release, not press, and is canceled once the pointer travels past `TAP_SLOP` — so a scroll gesture that begins on the widget never triggers it. Hit-testing is the caller's job (it owns its layout rect).
#[derive(Default)]
pub(crate) struct PressGesture {
    // Shared with the focus order, so a control activated without a pointer runs exactly what a tap runs.
    primary: Rc<Primary>,
    on_non_primary_press: Option<KeptHandler<fn(PointerButton)>>,
    on_double_press: Option<KeptHandler>,
    on_long_press: Option<KeptHandler>,
    on_context_menu: Option<KeptHandler<fn(f32, f32)>>,
    // Read as a finger lands rather than as the box is built, so a theme changed since times the next long press.
    long_press_after: Option<Memo<Duration>>,
    run: PressRun,
    armed_count: Option<PressCount>,
    // The press point while a tap is pending; cleared once the pointer travels past `TAP_SLOP`.
    press_origin: Option<(f32, f32)>,
    // Where the pending press landed in the surface's own coordinates, where a context menu it asks for opens.
    press_point: (f32, f32),
    // Which button armed the pending gesture, so a release by a different one completes nothing.
    armed_button: Option<PointerButton>,
    // Whether the pending press landed on the box's laid-out rect rather than only on the target grown past it.
    pressed_on_box: bool,
    // Whether a tap here is passed on to a control that is its own button, so this box is none.
    passes_on: bool,
    long_press: Option<LongPress>,
}

/// A finger held on the box, from the press until it lifts: waiting on the clock, then fired.
struct LongPress {
    press: TouchPress,
    origin: (f32, f32),
    fired: Rc<Cell<bool>>,
    // Dropping it is what cancels a long press still waiting.
    _timer: Timer,
}

impl LongPress {
    fn has_fired(&self) -> bool {
        self.fired.get()
    }
}

/// What a press on a box is and does, handed to its [`on_press`](crate::StyledContainer::on_press): which press of a run it is, and whether it opens the box's link once `on_press` has run, and how. A handler that moves what a link moves in the view it leaves, such as the page a pagination shows, moves it only on a press that opens the link in place of that view, since one opened beside leaves the view as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Press {
    /// How the box's link opens once `on_press` has run: in place of what is shown, or beside it. `None` where the box is no link, or its link points nowhere now.
    pub opens: Option<LinkOpening>,
    /// Which press of a run on the box it is, as a click event counts them: [`PressCount::ONE`] for a press on its own, [`PressCount::TWO`] for the second of a double press, each on the box. A handler whose second press does something in place of what the first did reads it here, where [`on_double_press`](crate::StyledContainer::on_double_press) runs as well as `on_press`. `None` where no pointer pressed the box: a key, a reader, a label passing its own press on, or the app activated it.
    pub count: Option<PressCount>,
    /// What pressed the box: what a gesture that means one thing to a mouse and another to a finger or a reader reads, as a press on a row of several puts it in or takes it out by touch and chooses it alone by mouse.
    pub by: PressedBy,
}

/// What pressed a box, as [`Press::by`] says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PressedBy {
    /// A mouse or another device that moves a cursor. An assistive technology that moves one to the control and presses with it says this as well.
    Mouse,
    /// A finger or a pen on the screen. An assistive technology that touches the screen in the person's place says this as well.
    Touch,
    /// A key: Enter or Space on the control, or for an owner holding the keyboard on its behalf ([`focus::press_with_key`](crate::focus::press_with_key)).
    Key,
    /// An assistive technology activating the control. In a document it is what no pointer and no key was behind, so a script that clicks the control says this as well.
    Reader,
    /// The app, through [`focus::perform`](crate::focus::perform).
    App,
}

impl PressedBy {
    /// What `by`, told by the surface that activated the box, comes to: of a pointer it tells no more than its press, so which one it is is the one pointing now.
    pub(crate) fn told(by: ActivatedBy) -> Self {
        match (by, crate::pointer::pointing_now()) {
            (ActivatedBy::Pointer(_), Pointing::Mouse) => Self::Mouse,
            (ActivatedBy::Pointer(_), Pointing::Touch(_)) => Self::Touch,
            (ActivatedBy::Key, _) => Self::Key,
            (ActivatedBy::Reader, _) => Self::Reader,
        }
    }

    fn pointer(source: &PointerSource) -> Self {
        match source {
            PointerSource::Mouse => Self::Mouse,
            PointerSource::Touch { .. } => Self::Touch,
        }
    }
}

/// What a primary press fires: the box's own handler, then where its link goes.
#[derive(Default)]
struct Primary {
    on_press: RefCell<Option<KeptHandler<fn(Press)>>>,
    // Where a link goes on an activation, followed after `on_press` has run, opening it as the activation asked: a box that is a link and also does something keeps both.
    follow: RefCell<Option<Rc<dyn Fn() -> Option<Destination>>>>,
    // What holds the link and hears it followed, read where the box is made a link.
    watch: Cell<Option<LinkWatch>>,
}

impl Primary {
    /// The one way a box is activated, by any means: `on_press`, then the link, unless `followed_by` says the surface already went there. `count` and `by` are what [`Press`] tells the handler. Reports whether there was anything to fire, so a key that activated nothing is left for whoever else wants it.
    fn fire(&self, followed_by: FollowedBy, count: Option<PressCount>, by: PressedBy) -> bool {
        // Cloned out so no borrow is held while a handler runs and, say, gives the box a new handler.
        let on_press = self.on_press.borrow().clone();
        let follow = self.follow.borrow().clone();
        // Read before `on_press` runs, so a handler that moves what the link points at (the page a Next steps from) still goes where the link pointed when pressed, as a document's element follows the address it showed.
        let destination = follow.as_ref().and_then(|read| read());
        let opens = destination.as_ref().map(|_| followed_by.opening());
        if let Some(on_press) = &on_press {
            on_press.run(Press { opens, count, by });
        }
        if let Some(destination) = destination {
            crate::link::follow_watched(self.watch.get(), &destination, followed_by);
        }
        on_press.is_some() || follow.is_some()
    }

    fn is_set(&self) -> bool {
        self.on_press.borrow().is_some() || self.follow.borrow().is_some()
    }

    fn is_link(&self) -> bool {
        self.follow.borrow().is_some()
    }
}

impl PressGesture {
    pub(crate) fn set(&mut self, on_press: KeptHandler<fn(Press)>) {
        *self.primary.on_press.borrow_mut() = Some(on_press);
    }

    /// A tap that runs `on_press` to pass it on to a control elsewhere, as a label passes one to the control it names: it fires as any tap does, and the box is no button for it, since the control is one already.
    pub(crate) fn pass_on(&mut self, on_press: KeptHandler<fn(Press)>) {
        self.set(on_press);
        self.passes_on = true;
    }

    /// Makes the box a link to where `follow` reads, opening it as the activation asked.
    pub(crate) fn set_follow(&mut self, follow: Rc<dyn Fn() -> Option<Destination>>) {
        *self.primary.follow.borrow_mut() = Some(follow);
        self.primary.watch.set(use_context());
    }

    /// What activating the control without a pointer fires — from the keyboard, from assistive technology or from its owner — reporting whether there was anything to fire. It runs the handlers in place when it is called, so it can be taken before they are set.
    pub(crate) fn activation(&self) -> impl Fn(PressedBy) -> bool + 'static {
        let primary = Rc::clone(&self.primary);
        move |by| {
            let opening = LinkOpening::pressed(crate::modifiers(), PointerButton::Primary);
            primary.fire(FollowedBy::App(opening), None, by)
        }
    }

    /// Whether the box's own element already answered an input `delivery` says reached it through a document: a link's `<a>` follows a tap pressed and released on it and Enter while it holds the keyboard, and the document reports the activation back ([`PressGesture::reported`]), so firing it here too would run it twice.
    pub(crate) fn element_answered(&self, delivery: Delivery) -> bool {
        delivery == Delivery::Document && self.primary.is_link()
    }

    /// What an activation a surface made by itself and reported back fires ([`Event::BoxActivated`](platform_core::Event::BoxActivated)): what any other activation does, by what the surface says activated it.
    pub(crate) fn reported(&self) -> impl Fn(FollowedBy, ActivatedBy) + 'static {
        let primary = Rc::clone(&self.primary);
        move |followed_by, by| {
            let count = match by {
                ActivatedBy::Pointer(count) => Some(count),
                ActivatedBy::Key | ActivatedBy::Reader => None,
            };
            primary.fire(followed_by, count, PressedBy::told(by));
        }
    }

    /// Whether a primary press or the keyboard does something here: what makes a box a button, where an alt or a long press alone only adds a gesture to it.
    pub(crate) fn activates(&self) -> bool {
        self.primary.is_set() && !self.passes_on
    }

    pub(crate) fn set_long_press(&mut self, on_long_press: KeptHandler) {
        self.on_long_press = Some(on_long_press);
        self.time_long_presses();
    }

    pub(crate) fn set_context_menu(&mut self, on_context_menu: KeptHandler<fn(f32, f32)>) {
        self.on_context_menu = Some(on_context_menu);
        self.time_long_presses();
    }

    // Made where the box is built, so the theme it reads is the one in force there.
    fn time_long_presses(&mut self) {
        self.long_press_after
            .get_or_insert_with(|| memo(|| use_theme_tokens().motion_long_press()));
    }

    pub(crate) fn set_alt_press(&mut self, on_non_primary_press: KeptHandler<fn(PointerButton)>) {
        self.on_non_primary_press = Some(on_non_primary_press);
    }

    pub(crate) fn set_double_press(&mut self, on_double_press: KeptHandler) {
        self.on_double_press = Some(on_double_press);
    }

    pub(crate) fn is_set(&self) -> bool {
        self.primary.is_set()
            || self.on_non_primary_press.is_some()
            || self.on_double_press.is_some()
            || self.answers_long_press()
    }

    /// Whether a finger held on the box is the app's to answer, as a long press or as a request for its context menu.
    pub(crate) fn answers_long_press(&self) -> bool {
        self.on_long_press.is_some() || self.on_context_menu.is_some()
    }

    /// Whether `button` has a tap to complete. A container asks before consuming a non-primary press, so one keeps falling through to the widgets behind unless something asked for it; and without this a box that set only `on_non_primary_press` would arm on a primary press — and swallow it — having asked for nothing of the sort. A link takes the middle button, which follows it beside, and a box that answers a context menu the secondary one. A long press takes nothing here: it watches a finger's press without taking it from the box around ([`hold`](Self::hold)).
    pub(crate) fn accepts(&self, button: &PointerButton) -> bool {
        match button {
            PointerButton::Primary => self.primary.is_set() || self.on_double_press.is_some(),
            PointerButton::Auxiliary => {
                self.on_non_primary_press.is_some() || self.primary.is_link()
            }
            PointerButton::Secondary => {
                self.on_non_primary_press.is_some() || self.on_context_menu.is_some()
            }
        }
    }

    /// Past the slop the gesture is a scroll/drag, not a tap: drop the pending press so the release won't fire. This is what stops a scroll begun on the widget from clicking it.
    pub(crate) fn track_move(&mut self, event: &Event) {
        let Event::PointerMoved { x, y, .. } = event else {
            return;
        };
        if text_took_stroke() {
            self.cancel();
        }
        let (x, y) = (*x as f32, *y as f32);
        let past_slop = |(ox, oy): (f32, f32)| (x - ox).hypot(y - oy) > TAP_SLOP;
        if self.press_origin.is_some_and(past_slop) {
            self.cancel();
        }
        if self
            .long_press
            .as_ref()
            .is_some_and(|held| !held.has_fired() && past_slop(held.origin))
        {
            self.long_press = None;
        }
    }

    /// Starts timing a long press if a finger or a pen lands inside `hit` on a box that answers one: held for the theme's [`motion_long_press`](theme_core::ThemeTokens::motion_long_press) on the clock without traveling past `TAP_SLOP`, it runs `on_long_press` and asks for the context menu where it landed. Nothing else is taken: the tap stays with whichever box takes it, and a mouse held still is a press like any other. Claims the press for the long press, so no box around this one starts timing its own.
    pub(crate) fn hold(&mut self, event: &Event, hit: Rect) {
        self.long_press = None;
        let Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Touch { .. },
            ..
        } = event
        else {
            return;
        };
        let (Some(after), Pointing::Touch(press)) =
            (self.long_press_after, crate::pointer::pointing_now())
        else {
            return;
        };
        let origin = (*x as f32, *y as f32);
        if !hit.contains(origin.0, origin.1) {
            return;
        }
        let point = crate::pointer::pointer_position().unwrap_or(origin);
        let fired = Rc::new(Cell::new(false));
        let timer = run_after(after.get(), {
            let fired = Rc::clone(&fired);
            let on_long_press = self.on_long_press.clone();
            let on_context_menu = self.on_context_menu.clone();
            move || {
                fired.set(true);
                LONG_PRESSED.with(|held| held.set(Some(press)));
                if let Some(on_long_press) = &on_long_press {
                    on_long_press.run();
                }
                if let Some(on_context_menu) = &on_context_menu {
                    on_context_menu.run(point.0, point.1);
                }
            }
        });
        self.long_press = Some(LongPress {
            press,
            origin,
            fired,
            _timer: timer,
        });
        LONG_PRESS_CLAIMED.with(|claimed| claimed.set(true));
    }

    /// Whether `event` lifts the finger whose long press on this box has fired, which then completes no tap: not here, and not on anything the box holds or sits in. Any release ends a long press still waiting.
    pub(crate) fn ends_long_press(&mut self, event: &Event) -> bool {
        if !matches!(event, Event::PointerReleased { .. }) {
            return false;
        }
        let Some(held) = self.long_press.take() else {
            return false;
        };
        let ends =
            held.has_fired() && crate::pointer::pointing_now() == Pointing::Touch(held.press);
        if ends {
            self.cancel();
        }
        ends
    }

    /// Arm a candidate tap if a press this gesture accepts lands inside `hit`, the area the pointer finds the box in, which holds `rect`, its laid-out one. Returns `Handled` when armed so the press is consumed (it does not fall through to widgets behind). A press the text it landed on [took](text_took_stroke) arms nothing.
    pub(crate) fn arm(&mut self, event: &Event, rect: Rect, hit: Rect) -> EventResult {
        if let Event::PointerPressed {
            x,
            y,
            button,
            count,
            ..
        } = event
            && self.accepts(button)
            && !text_took_stroke()
            && hit.contains(*x as f32, *y as f32)
        {
            let origin = (*x as f32, *y as f32);
            self.armed_count = Some(self.run.take(*count));
            self.press_origin = Some(origin);
            self.press_point = crate::pointer::pointer_position().unwrap_or(origin);
            self.armed_button = Some(*button);
            self.pressed_on_box = rect.contains(*x as f32, *y as f32);
            return EventResult::Handled;
        }
        EventResult::Ignored
    }

    /// Completes the tap `arm` just armed as the mouse button goes down, for a control that says it is pressed then and for a context menu asked for, which a release then does not complete again. The rest of the press goes to what that opened ([`pass_press_on`](ui_tree::pass_press_on)).
    pub(crate) fn complete_at_once(
        &mut self,
        event: &Event,
        on_down: bool,
        drags: bool,
        shown_at: impl FnOnce() -> Option<Rect>,
    ) {
        let Event::PointerPressed {
            button,
            source: source @ PointerSource::Mouse,
            ..
        } = event
        else {
            return;
        };
        match button {
            PointerButton::Primary if on_down && !self.primary.is_link() => {
                let count = self.armed_count;
                let shown_at = shown_at();
                self.cancel();
                let opening = LinkOpening::pressed(crate::modifiers(), PointerButton::Primary);
                self.primary
                    .fire(FollowedBy::App(opening), count, PressedBy::pointer(source));
                if let Some(shown_at) = shown_at {
                    ui_tree::pass_press_on(shown_at);
                }
            }
            PointerButton::Secondary if !drags && self.on_non_primary_press.is_none() => {
                if let Some(on_context_menu) = self.on_context_menu.clone() {
                    self.cancel();
                    let (x, y) = self.press_point;
                    on_context_menu.run(x, y);
                    let around = 2.0 * TAP_SLOP;
                    ui_tree::pass_press_on(Rect::new(x - TAP_SLOP, y - TAP_SLOP, around, around));
                }
            }
            _ => {}
        }
    }

    /// Complete the tap: a release by the same button that armed it, still inside `hit` (a drag past the slop already cleared the origin) and not over something drawn in front of it ([`crate::pointer::pointer_occluded`]: a sibling on top, or the part of it a viewport has scrolled out of view, where the box already showed the press canceled), and of a stroke no text inside [took](text_took_stroke), fires the matching callback: a secondary one runs `on_non_primary_press` and asks for the context menu where it was pressed.
    ///
    /// A link is activated by the primary button and by the middle one, which opens it beside. A tap on a link pressed and released on `rect` that a document delivered ([`Delivery::Document`]) is its element's, which the document reports back, so nothing of it fires here; one that began or ended in the target grown past it, which the element never sees, and every tap delivered to the app alone are activated here.
    pub(crate) fn release(&mut self, event: &Event, rect: Rect, hit: Rect) -> EventResult {
        if let Event::PointerReleased {
            x,
            y,
            button,
            delivery,
            source,
        } = event
        {
            if self.armed_button.as_ref() != Some(button) {
                return EventResult::Ignored;
            }
            if text_took_stroke() {
                self.cancel();
                return EventResult::Ignored;
            }
            let armed = self.press_origin.take().is_some();
            let armed_button = self.armed_button.take();
            let armed_count = self.armed_count.take();
            let (x, y) = (*x as f32, *y as f32);
            if armed && hit.contains(x, y) && !crate::pointer::pointer_occluded() {
                let on_element = self.pressed_on_box && rect.contains(x, y);
                let element_answers = on_element && self.element_answered(*delivery);
                let activates = match armed_button {
                    Some(PointerButton::Primary) => true,
                    Some(other) => {
                        if let Some(cb) = &self.on_non_primary_press {
                            cb.run(other);
                        }
                        if other == PointerButton::Secondary
                            && let Some(on_context_menu) = &self.on_context_menu
                        {
                            on_context_menu.run(self.press_point.0, self.press_point.1);
                        }
                        other == PointerButton::Auxiliary && self.primary.is_link()
                    }
                    None => false,
                };
                if let Some(button) = armed_button.filter(|_| activates && !element_answers) {
                    let opening = LinkOpening::pressed(crate::modifiers(), button);
                    self.primary.fire(
                        FollowedBy::App(opening),
                        armed_count,
                        PressedBy::pointer(source),
                    );
                }
                if let (Some(on_double_press), Some(count)) = (&self.on_double_press, armed_count)
                    && armed_button == Some(PointerButton::Primary)
                    && count.completes_double()
                {
                    on_double_press.run();
                }
                return EventResult::Handled;
            }
        }
        EventResult::Ignored
    }

    /// Drop any pending tap and any long press still waiting (a child consumed the press, the cursor left, or the stroke became a drag or a scroll). A long press that already fired is kept, so the release that lifts its finger still completes nothing ([`ends_long_press`](Self::ends_long_press)).
    pub(crate) fn cancel(&mut self) {
        self.press_origin = None;
        self.armed_button = None;
        self.armed_count = None;
        self.long_press = self.long_press.take().filter(LongPress::has_fired);
    }
}
