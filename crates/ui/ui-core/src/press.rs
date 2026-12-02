//! The press gesture: taps, long presses, and the non-primary buttons a box may also answer.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use geometry_core::Rect;
use platform_core::{Event, FollowedBy, Opening, PointerButton, PressCount, TAP_SLOP};
use ui_tree::EventResult;

use crate::Handler;
use crate::press_count::PressRun;

/// How long a press must be held (without moving past `TAP_SLOP`) to count as a long press rather than a tap.
const LONG_PRESS_THRESHOLD: Duration = Duration::from_millis(500);

/// A press ("tap") gesture that any container can opt into. Mirrors `Button`'s touch/scroll disambiguation without the button's hover/label concerns: the callback fires on release, not press, and is canceled once the pointer travels past `TAP_SLOP` — so a scroll gesture that begins on the widget never triggers it. Hit-testing is the caller's job (it owns its layout rect).
#[derive(Default)]
pub(crate) struct PressGesture {
    // Shared with the focus order, so a control activated without a pointer runs exactly what a tap runs.
    primary: Rc<Primary>,
    on_long_press: Option<Handler>,
    on_alt_press: Option<Handler<fn(PointerButton)>>,
    on_double_press: Option<Handler>,
    run: PressRun,
    armed_count: Option<PressCount>,
    // The press point while a tap is pending; cleared once the pointer travels past `TAP_SLOP`.
    press_origin: Option<(f32, f32)>,
    // Cleared alongside `press_origin`, so a press that turned into a drag never fires as a long press.
    press_started_at: Option<Instant>,
    // Which button armed the pending gesture, so a release by a different one completes nothing.
    armed_button: Option<PointerButton>,
    // Whether the pending press landed on the box's laid-out rect rather than only on the target grown past it.
    pressed_on_box: bool,
    // Whether a tap here is passed on to a control that is its own button, so this box is none.
    passes_on: bool,
}

/// What a primary press fires: the box's own handler, then where its link goes.
#[derive(Default)]
struct Primary {
    on_press: RefCell<Option<Handler>>,
    // Where a link goes on an activation, after `on_press` has run, opening it as the activation asked: a box that is a link and also does something keeps both.
    follow: RefCell<Option<Handler<fn(Opening)>>>,
}

impl Primary {
    /// The one way a box is activated, by any means: `on_press`, then the link, unless `followed_by` says the surface already went there. Reports whether there was anything to fire, so a key that activated nothing is left for whoever else wants it.
    fn fire(&self, followed_by: FollowedBy) -> bool {
        // Cloned out so no borrow is held while a handler runs and, say, gives the box a new handler.
        let on_press = self.on_press.borrow().clone();
        let follow = self.follow.borrow().clone();
        if let Some(on_press) = &on_press {
            on_press.run();
        }
        if let (FollowedBy::App(opening), Some(follow)) = (followed_by, &follow) {
            follow.run(opening);
        }
        on_press.is_some() || follow.is_some()
    }

    fn is_set(&self) -> bool {
        self.on_press.borrow().is_some() || self.follow.borrow().is_some()
    }

    fn is_link(&self) -> bool {
        self.follow.borrow().is_some()
    }

    /// Whether an activation that reached the box's own element is the element's: a link's `<a>` on a surface whose elements answer their links, which reports the activation back ([`PressGesture::reported`]) rather than have it run twice.
    fn element_answers(&self) -> bool {
        self.is_link() && crate::link::surface_follows_links()
    }
}

/// Where the keyboard and assistive technology activate a control from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActivatedFrom {
    /// Its own element, which holds focus: on a surface whose elements answer their links, a link's element is activated by the surface itself.
    OwnElement,
    /// The owner that presents it, which keeps focus and activates it on its behalf.
    Owner,
}

impl PressGesture {
    pub(crate) fn set(&mut self, on_press: Handler) {
        *self.primary.on_press.borrow_mut() = Some(on_press);
    }

    /// A tap that runs `on_press` to pass it on to a control elsewhere, as a label passes one to the control it names: it fires as any tap does, and the box is no button for it, since the control is one already.
    pub(crate) fn pass_on(&mut self, on_press: Handler) {
        self.set(on_press);
        self.passes_on = true;
    }

    /// Makes the box a link `follow` goes along, opening it as the activation asked.
    pub(crate) fn set_follow(&mut self, follow: Handler<fn(Opening)>) {
        *self.primary.follow.borrow_mut() = Some(follow);
    }

    /// What activating the control without a pointer fires — from the keyboard or from assistive technology, reaching it `from` its own element or its owner — reporting whether there was anything to fire. A link's own element on a surface that answers it is activated by the surface, which reports it back, so nothing fires here. It runs the handlers in place when it is called, so it can be taken before they are set.
    pub(crate) fn activation(&self, from: ActivatedFrom) -> impl Fn() -> bool + 'static {
        let primary = Rc::clone(&self.primary);
        move || {
            if from == ActivatedFrom::OwnElement && primary.element_answers() {
                return true;
            }
            primary.fire(FollowedBy::App(Opening::pressed(
                crate::modifiers(),
                PointerButton::Primary,
            )))
        }
    }

    /// What an activation a surface made by itself and reported back fires ([`Event::BoxActivated`](platform_core::Event::BoxActivated)): what any other activation does.
    pub(crate) fn reported(&self) -> impl Fn(FollowedBy) + 'static {
        let primary = Rc::clone(&self.primary);
        move |followed_by| {
            primary.fire(followed_by);
        }
    }

    /// Whether a primary press or the keyboard does something here: what makes a box a button, where an alt or a long press alone only adds a gesture to it.
    pub(crate) fn activates(&self) -> bool {
        self.primary.is_set() && !self.passes_on
    }

    pub(crate) fn set_long_press(&mut self, on_long_press: Handler) {
        self.on_long_press = Some(on_long_press);
    }

    pub(crate) fn set_alt_press(&mut self, on_alt_press: Handler<fn(PointerButton)>) {
        self.on_alt_press = Some(on_alt_press);
    }

    pub(crate) fn set_double_press(&mut self, on_double_press: Handler) {
        self.on_double_press = Some(on_double_press);
    }

    pub(crate) fn is_set(&self) -> bool {
        self.primary.is_set()
            || self.on_long_press.is_some()
            || self.on_alt_press.is_some()
            || self.on_double_press.is_some()
    }

    /// Whether `button` has a callback to complete. A container asks before consuming a non-primary press, so one keeps falling through to the widgets behind unless something asked for it; and without this a box that set only `on_alt_press` would arm on a primary press — and swallow it — having asked for nothing of the sort. A link takes the middle button, which follows it beside.
    pub(crate) fn accepts(&self, button: &PointerButton) -> bool {
        match button {
            PointerButton::Primary => {
                self.primary.is_set()
                    || self.on_long_press.is_some()
                    || self.on_double_press.is_some()
            }
            PointerButton::Auxiliary => self.on_alt_press.is_some() || self.primary.is_link(),
            PointerButton::Secondary => self.on_alt_press.is_some(),
        }
    }

    /// Past the slop the gesture is a scroll/drag, not a tap: drop the pending press so the release won't fire. This is what stops a scroll begun on the widget from clicking it.
    pub(crate) fn track_move(&mut self, event: &Event) {
        if let (Some((ox, oy)), Event::PointerMoved { x, y, .. }) = (self.press_origin, event) {
            let (dx, dy) = (*x as f32 - ox, *y as f32 - oy);
            if dx * dx + dy * dy > TAP_SLOP * TAP_SLOP {
                self.cancel();
                return;
            }
            self.check_long_press();
        }
    }

    /// Arm a candidate tap if a press this gesture accepts lands inside `hit`, the area the pointer finds the box in, which holds `rect`, its laid-out one. Returns `Handled` when armed so the press is consumed (it does not fall through to widgets behind).
    pub(crate) fn arm(&mut self, event: &Event, rect: Rect, hit: Rect) -> EventResult {
        if let Event::PointerPressed {
            x,
            y,
            button,
            count,
            ..
        } = event
            && self.accepts(button)
            && hit.contains(*x as f32, *y as f32)
        {
            self.armed_count = (*button == PointerButton::Primary).then(|| self.run.take(*count));
            self.press_origin = Some((*x as f32, *y as f32));
            self.press_started_at = Some(Instant::now());
            self.armed_button = Some(*button);
            self.pressed_on_box = rect.contains(*x as f32, *y as f32);
            return EventResult::Handled;
        }
        EventResult::Ignored
    }

    /// Complete the tap: a release by the same button that armed it, still inside `hit` (a drag past the slop already cleared the origin) and not over something drawn in front of it ([`crate::pointer::pointer_occluded`]: a sibling on top, or the part of it a viewport has scrolled out of view, where the box already showed the press canceled), fires the matching callback — unless the hold already crossed the long-press threshold, in which case the release fires nothing (the long press consumed the gesture).
    ///
    /// A link is activated by the primary button and by the middle one, which opens it beside. On a surface whose elements answer their links ([`crate::link::surface_follows_links`]), a tap on a link pressed and released on `rect` is its element's, which the surface reports back, so nothing of it fires here; one that began or ended in the target grown past it, which the element never sees, is activated here.
    pub(crate) fn release(&mut self, event: &Event, rect: Rect, hit: Rect) -> EventResult {
        if let Event::PointerReleased { x, y, button, .. } = event {
            if self.armed_button.as_ref() != Some(button) {
                return EventResult::Ignored;
            }
            if self.check_long_press() {
                return EventResult::Handled;
            }
            let armed = self.press_origin.take().is_some();
            self.press_started_at = None;
            let armed_button = self.armed_button.take();
            let armed_count = self.armed_count.take();
            let (x, y) = (*x as f32, *y as f32);
            if armed && hit.contains(x, y) && !crate::pointer::pointer_occluded() {
                let on_element = self.pressed_on_box && rect.contains(x, y);
                let element_answers = on_element && self.primary.element_answers();
                let activates = match armed_button {
                    Some(PointerButton::Primary) => true,
                    Some(other) => {
                        if let Some(cb) = &self.on_alt_press {
                            cb.run(other);
                        }
                        other == PointerButton::Auxiliary && self.primary.is_link()
                    }
                    None => false,
                };
                if let Some(button) = armed_button.filter(|_| activates && !element_answers) {
                    self.primary.fire(FollowedBy::App(Opening::pressed(
                        crate::modifiers(),
                        button,
                    )));
                }
                if let (Some(on_double_press), Some(count)) = (&self.on_double_press, armed_count)
                    && count.completes_double()
                {
                    on_double_press.run();
                }
                return EventResult::Handled;
            }
        }
        EventResult::Ignored
    }

    /// Drop any pending tap (a child consumed the press, or the cursor left).
    pub(crate) fn cancel(&mut self) {
        self.press_origin = None;
        self.press_started_at = None;
        self.armed_button = None;
        self.armed_count = None;
    }

    // No timer is threaded into gestures, so this is polled on the next pointer event after arming and fires a little late. Disarms the pending tap on fire, so the release that follows produces no `on_press`.
    fn check_long_press(&mut self) -> bool {
        if self.armed_button != Some(PointerButton::Primary) {
            return false;
        }
        if let Some(started) = self.press_started_at
            && started.elapsed() >= LONG_PRESS_THRESHOLD
        {
            self.cancel();
            if let Some(on_long_press) = &self.on_long_press {
                on_long_press.run();
            }
            return true;
        }
        false
    }
}
