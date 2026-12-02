//! The input and lifecycle events every backend translates its own into.

use std::num::NonZeroU8;

use semantics_core::{ElementId, SurfaceKey};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
/// A key with a name rather than a character: the arrows, the modifiers, Enter, Escape and the rest.
pub enum NamedKey {
    Enter,
    Backspace,
    Escape,
    Tab,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    F13,
    F14,
    F15,
    F16,
    F17,
    F18,
    F19,
    F20,
    F21,
    F22,
    F23,
    F24,
    Space,
    Insert,
    CapsLock,
    /// The key that opens the context menu of whatever has the focus, beside the right-hand Ctrl; Shift+F10 is the chord a keyboard without one uses instead.
    ContextMenu,
    /// The numeric keypad, kept apart from the row of digits above the letters because an application that binds it (a modeler's orthographic views, a till, a calculator) means *that* key and not the digit. Only reported while Num Lock is on: with it off the OS says the key is `End`/`ArrowDown`/…, and overriding that would steal the arrows from someone navigating a list with the keypad.
    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    NumpadAdd,
    NumpadSubtract,
    NumpadMultiply,
    NumpadDivide,
    NumpadDecimal,
    NumpadEnter,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
/// A key press: either a character the layout produced, or a [`NamedKey`].
pub enum Key {
    Char(char),
    Named(NamedKey),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
/// Which modifiers were held. `is_meta` is Command on macOS and the Super key elsewhere.
pub struct ModifiersState {
    pub is_shift: bool,
    pub is_ctrl: bool,
    pub is_alt: bool,
    pub is_meta: bool,
}

#[derive(Debug, Clone, PartialEq)]
/// A wheel or trackpad delta, in whole notches or in pixels already traveled.
pub enum ScrollDelta {
    Lines { x: f32, y: f32 },
    Pixels { x: f32, y: f32 },
}

impl ScrollDelta {
    /// This delta in pixels, whichever unit the platform reported it in.
    ///
    /// The conversion was written out at three call sites, each with the same bare `20.0` and a comment promising the copies agreed — which is a promise no comment can keep. A line is what a mouse wheel notch is worth, and it is one number for the whole runtime rather than a per-widget choice.
    pub fn pixels(&self) -> (f32, f32) {
        const PIXELS_PER_LINE: f32 = 20.0;
        match self {
            ScrollDelta::Lines { x, y } => (x * PIXELS_PER_LINE, y * PIXELS_PER_LINE),
            ScrollDelta::Pixels { x, y } => (*x, *y),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
/// Everything a backend reports: input, window lifecycle, and the ambient changes an app reacts to.
pub enum Event {
    WindowResized {
        width: u32,
        height: u32,
    },
    WindowCloseRequested,
    FocusChanged {
        is_focused: bool,
    },
    CursorEntered,
    CursorLeft,
    ScaleFactorChanged {
        scale_factor: f64,
    },
    /// A key going down. `key` is what the layout made of it under the modifiers held, so Option+T on macOS is `†`; `unmodified` is what it makes of the same physical key with none applied, `t` there, which is what a shortcut matches on. `None` where the backend cannot tell, and `key` is then all there is.
    KeyPressed {
        key: Key,
        modifiers: ModifiersState,
        unmodified: Option<Key>,
    },
    /// A key coming up. `key` is the one its press reported, not what the layout would make of the physical key under the modifiers held now: a backend with a physical key to go on pairs the two through [`KeyPairing`](crate::KeyPairing).
    KeyReleased {
        key: Key,
        modifiers: ModifiersState,
    },
    /// An input method composing into the field that holds the keyboard. Only a window told about a field through [`Window::set_text_input`](crate::Window::set_text_input) reports these.
    Ime(crate::Ime),
    /// The platform moved the caret or the selection of the field that holds the keyboard by itself: a screen reader, or a selection handle, moved it in the element a document types into. The field takes it as it takes a reader's [`AccessAction::SetSelection`](crate::AccessAction::SetSelection).
    SelectionMoved {
        selection: crate::TextSelection,
    },
    /// Text pasted into the field that holds the keyboard, from whichever gesture asked for it: a menu, a middle click, a terminal's bracketed paste, or the shortcut where the target reports the gesture itself rather than the keys. Delivered whole, so the field can hand it to the application before anything is inserted.
    Paste {
        text: String,
    },
    /// The held modifier keys changed, and this is the authoritative reading.
    ///
    /// It has to be its own event because the key events cannot carry the news: a bare `Shift` press maps to no [`Key`] at all, so a chord that never types a character would be invisible. The platform also re-sends this when the window regains focus, which is what makes it safe to trust — a state reconstructed from presses and releases goes wrong exactly when the user alt-tabs mid-chord.
    ModifiersChanged {
        modifiers: ModifiersState,
    },
    PointerMoved {
        x: f64,
        y: f64,
        source: PointerSource,
    },
    // Pointer events carry no modifiers on purpose: a handler telling a click from a Shift-click reads the authoritative state instead. Widening these three signatures would make every widget pay for a question two of them ask.
    /// A pointer button going down. `count` is how many presses in a row it is, as the platform counted them, or `None` where the platform does not count them: the runner counts those before any box hears the press, so a box is told the count on every target.
    PointerPressed {
        x: f64,
        y: f64,
        button: PointerButton,
        source: PointerSource,
        count: Option<PressCount>,
    },
    PointerReleased {
        x: f64,
        y: f64,
        button: PointerButton,
        source: PointerSource,
    },
    /// A wheel turn or a scroll gesture, at the pointer position it happened over.
    ///
    /// The position is not in the OS event — neither winit's `MouseWheel` nor a touch drag carries one — so the platform layer fills it from the cursor it is already tracking. It belongs here rather than in each widget because every consumer needs it and every consumer would otherwise reconstruct it from the last move it happened to see: that is one guess per widget, all of them wrong for a wheel that arrives before the pointer has moved at all, and none of them able to say *zoom toward this point*.
    Scrolled {
        delta: ScrollDelta,
        x: f64,
        y: f64,
    },
    /// A box the *surface* scrolled, and where it stands now.
    ///
    /// The counterpart of [`Scrolled`](Self::Scrolled) rather than a variant of it, because it reports the opposite direction of causation. A wheel turn is an instruction: something asks to scroll and a widget decides what that means. This is a fact: it has already happened, the content is already drawn at the new offset, and the widget's own value is what needs correcting.
    ///
    /// It exists for a target that owns scrolling — a document, where the browser scrolls on the compositor and gives back find-in-page, `scrollIntoView`, anchors and the keyboard that a transform never could. The widget still holds the offset, because hit-testing, anchored overlays and `visible_rect` all read it; it just does not decide it.
    ///
    /// `box_id` is the box's element id in the surface the event reaches.
    BoxScrolled {
        box_id: ElementId,
        x: f32,
        y: f32,
    },
    /// Fingers left the touchpad, ending a scroll that was theirs to drive.
    ///
    /// A wheel has no such moment — a notch is over as soon as it is reported — so this arrives only from a continuous gesture, and is what tells a scroll it may carry on under its own momentum. Whether one follows is the surface's to say: a platform that runs its own inertia sends more [`Event::Scrolled`] after this one, and those take the offset back over.
    ScrollEnded {
        x: f64,
        y: f64,
    },
    /// The surface moved the keyboard to a box on its own — a document walking its Tab order — and this is the box it landed on.
    ///
    /// A fact, like [`BoxScrolled`](Self::BoxScrolled): focus has already moved, and the app's own idea of it is what needs correcting. `box_id` names the box the same way.
    BoxFocused {
        box_id: ElementId,
    },
    /// The surface moved the keyboard out of every box on its own — a document tabbing past the app, to content beside it, or to something inside the app that is no box, such as a link inside a paragraph — so no box holds it now.
    ///
    /// Not a window losing focus ([`FocusChanged`](Self::FocusChanged)): there the box keeps the keyboard and gets it back on return. Here the person took it somewhere else.
    FocusLeftBoxes,
    /// The surface activated a link by itself — a document whose `<a>` was clicked, pressed with Enter or activated by a reader — and this is the box it belongs to, and who goes where it points.
    ///
    /// A fact, like [`BoxFocused`](Self::BoxFocused): the activation is the box's, so the app runs what the box does when it is pressed and then, unless the surface already went there, follows its destination as the box's surface follows links.
    BoxActivated {
        box_id: ElementId,
        followed_by: crate::FollowedBy,
    },
    /// The surface activated a link inside a text by itself — a document whose `<a>` for a run of a paragraph was clicked — and this is the text's box, which of its spans (see `Span::link`) it was, and who goes where it points.
    ///
    /// The run's counterpart of [`BoxActivated`](Self::BoxActivated): the app follows that span's destination, unless the surface already went there.
    RunActivated {
        box_id: ElementId,
        run: u32,
        followed_by: crate::FollowedBy,
    },
    /// A box event about a box inside a surface nested in this one, which the frame it is drawn in passes on into it.
    ///
    /// Each surface numbers its boxes from its own counter, so a box id alone would name a box of this surface as readily as one of the frame's: the event carries the surface the frame drew, as the `PushSurface` marker around the box named it, and `event` is the box event in that surface's own terms. A surface nested deeper is reached the same way, by the frames along the way.
    InSurface {
        surface: SurfaceKey,
        event: Box<Event>,
    },
    /// A screen reader asked a control to do something, as [`EventHandler::on_accessibility_action`](crate::EventHandler::on_accessibility_action) does: `id` names the control as a snapshot of the surface the event reaches does.
    ///
    /// A reader names a control of a nested surface by the id the window's snapshot gave it, which says which surface it is in; the request travels there inside [`InSurface`](Self::InSurface), as this, with the id that surface knows it by.
    AccessAction {
        id: crate::AccessId,
        action: crate::AccessAction,
    },
    /// The part of the surface the system keeps for itself changed: status and navigation bars, a notch, rounded corners, a browser's own chrome over a page drawn to its edges. Logical units, measured in from each edge. Sent before the first frame where the platform knows, and again whenever it moves.
    SafeAreaChanged {
        insets: geometry_core::Insets,
    },
    /// The user's system preferences, whole: sent once before a surface's first resume, so its first layout already follows them, and again whenever any field changes.
    ///
    /// A snapshot rather than a delta, so a consumer never has to remember what came before to know where it stands.
    SystemPreferencesChanged {
        preferences: crate::SystemPreferences,
    },
    /// The platform moved the app's history by itself — back or forward in a browser, a link opened into the running app, an address edited by hand — and this is the whole of it now, root-first.
    ///
    /// A fact, like [`BoxScrolled`](Self::BoxScrolled): the address has already changed, and the app's pages are what need to follow. The runner consumes it; the tree never sees it.
    LocationChanged {
        history: Vec<crate::Location>,
    },
    /// A drag, from this app or another, hovers the surface. The surface takes a drop here only if handling this pushed [`WindowCommand::AcceptDrop`](crate::WindowCommand::AcceptDrop); otherwise it refuses.
    DragOver {
        x: f64,
        y: f64,
        offer: crate::DragOffer,
    },
    DragLeft,
    Dropped {
        x: f64,
        y: f64,
        data: crate::DroppedData,
    },
    /// The drag this surface started is over.
    DragEnded {
        outcome: crate::DragOutcome,
    },
}

/// How far a pointer may travel from where it went down, in logical pixels, and still be a tap rather than a drag or a scroll. One number for every layer that tells the two apart.
pub const TAP_SLOP: f32 = 10.0;

/// How many presses in a row a press is: 1 for a single press, 2 for the second of a double press, 3 for a triple, and on for as long as presses of one button keep landing close together, in place and in time. It never wraps, and stops counting at 255.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PressCount(NonZeroU8);

impl PressCount {
    /// A single press, the first of a run.
    pub const ONE: Self = Self(NonZeroU8::MIN);
    /// The second press of a run: a double press.
    pub const TWO: Self = Self(NonZeroU8::MIN.saturating_add(1));
    /// The third press of a run: a triple press.
    pub const THREE: Self = Self(NonZeroU8::MIN.saturating_add(2));

    /// The count `count` is, or `None` for 0, which counts no press.
    pub const fn new(count: u8) -> Option<Self> {
        match NonZeroU8::new(count) {
            Some(count) => Some(Self(count)),
            None => None,
        }
    }

    /// The count as a number, from 1.
    pub const fn get(self) -> u8 {
        self.0.get()
    }

    /// The count of the press after this one in the same run.
    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }

    /// Whether this press completes a double press: the second of a run, the fourth, and every other one after, so a run acts once for each pair of presses it holds.
    pub const fn completes_double(self) -> bool {
        self.get().is_multiple_of(2)
    }
}

#[derive(Debug, Clone, PartialEq)]
/// What produced a pointer event: a mouse, a finger, or a pen.
pub enum PointerSource {
    Mouse,
    Touch { id: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Which pointer button. Only the primary one arms a press or takes focus by default.
pub enum PointerButton {
    Primary,
    Secondary,
    Auxiliary,
}
