//! The input and lifecycle events every backend translates its own into.

use std::num::NonZeroU8;

use semantics_core::{ElementId, SurfaceKey};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
/// A key with a name rather than a character: the arrows, Enter, Escape and the rest.
pub enum NamedKey {
    /// The main Enter key, not the keypad's.
    Enter,
    /// Deletes backward.
    Backspace,
    /// The Escape key.
    Escape,
    /// The Tab key.
    Tab,
    /// Deletes forward.
    Delete,
    /// Moves to the start.
    Home,
    /// Moves to the end.
    End,
    /// Moves up one page.
    PageUp,
    /// Moves down one page.
    PageDown,
    /// The up arrow.
    ArrowUp,
    /// The down arrow.
    ArrowDown,
    /// The left arrow.
    ArrowLeft,
    /// The right arrow.
    ArrowRight,
    /// The function key F1.
    F1,
    /// The function key F2.
    F2,
    /// The function key F3.
    F3,
    /// The function key F4.
    F4,
    /// The function key F5.
    F5,
    /// The function key F6.
    F6,
    /// The function key F7.
    F7,
    /// The function key F8.
    F8,
    /// The function key F9.
    F9,
    /// The function key F10.
    F10,
    /// The function key F11.
    F11,
    /// The function key F12.
    F12,
    /// The function key F13.
    F13,
    /// The function key F14.
    F14,
    /// The function key F15.
    F15,
    /// The function key F16.
    F16,
    /// The function key F17.
    F17,
    /// The function key F18.
    F18,
    /// The function key F19.
    F19,
    /// The function key F20.
    F20,
    /// The function key F21.
    F21,
    /// The function key F22.
    F22,
    /// The function key F23.
    F23,
    /// The function key F24.
    F24,
    /// The space bar.
    Space,
    /// The Insert key.
    Insert,
    /// The Caps Lock key.
    CapsLock,
    /// The key that opens the context menu of whatever has the focus, beside the right-hand Ctrl; Shift+F10 is the chord a keyboard without one uses instead.
    ContextMenu,
    /// The numeric keypad, kept apart from the row of digits above the letters because an application that binds it (a modeler's orthographic views, a till, a calculator) means *that* key and not the digit. Only reported while Num Lock is on: with it off the OS says the key is `End`/`ArrowDown`/…, and overriding that would steal the arrows from someone navigating a list with the keypad.
    /// The keypad's 0 key.
    Numpad0,
    /// The keypad's 1 key.
    Numpad1,
    /// The keypad's 2 key.
    Numpad2,
    /// The keypad's 3 key.
    Numpad3,
    /// The keypad's 4 key.
    Numpad4,
    /// The keypad's 5 key.
    Numpad5,
    /// The keypad's 6 key.
    Numpad6,
    /// The keypad's 7 key.
    Numpad7,
    /// The keypad's 8 key.
    Numpad8,
    /// The keypad's 9 key.
    Numpad9,
    /// The keypad's `+` key.
    NumpadAdd,
    /// The keypad's `-` key.
    NumpadSubtract,
    /// The keypad's `*` key.
    NumpadMultiply,
    /// The keypad's `/` key.
    NumpadDivide,
    /// The keypad's decimal separator key.
    NumpadDecimal,
    /// The keypad's Enter key.
    NumpadEnter,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
/// A key press: either a character the layout produced, or a [`NamedKey`].
pub enum Key {
    /// A character, as the keyboard layout produced it under the modifiers held.
    Char(char),
    /// A key with a name rather than a character.
    Named(NamedKey),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
/// Which modifiers were held. `is_meta` is Command on macOS and the Super key elsewhere.
pub struct ModifiersState {
    /// Whether Shift is held.
    pub is_shift: bool,
    /// Whether Control is held.
    pub is_ctrl: bool,
    /// Whether Alt (Option on macOS) is held.
    pub is_alt: bool,
    /// Whether the meta key is held: Command on macOS, Super elsewhere.
    pub is_meta: bool,
}

#[derive(Debug, Clone, PartialEq)]
/// A wheel or trackpad delta, in whole notches or in pixels already traveled.
pub enum ScrollDelta {
    /// Whole notches of a wheel; [`pixels`](Self::pixels) converts them to pixels.
    Lines {
        /// Horizontal lines scrolled.
        x: f32,
        /// Vertical lines scrolled.
        y: f32,
    },
    /// Pixels already traveled, as a trackpad or touch drag reports them.
    Pixels {
        /// Horizontal pixels scrolled.
        x: f32,
        /// Vertical pixels scrolled.
        y: f32,
    },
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

    /// A wheel as a document reports it: `delta_x` and `delta_y` the way the content moves, in the unit `delta_mode` names (`0` pixels, `1` lines, `2` pages). The unit is the device's choice, a trackpad reporting pixels and a notched wheel lines, so each is kept as what it is; a page is worth about the rows of a screenful of a list, as the browsers that still report pages use them for jumps that size.
    pub fn of_document_wheel(delta_x: f32, delta_y: f32, delta_mode: u32) -> Self {
        const LINES: u32 = 1;
        const PAGES: u32 = 2;
        const PAGE_LINES: f32 = 20.0;
        // A document's axes point the way the content moves; Telar's point the way the gesture does.
        let (x, y) = (-delta_x, -delta_y);
        match delta_mode {
            LINES => ScrollDelta::Lines { x, y },
            PAGES => ScrollDelta::Lines {
                x: x * PAGE_LINES,
                y: y * PAGE_LINES,
            },
            _ => ScrollDelta::Pixels { x, y },
        }
    }
}

/// How an input reached the app: through a document whose elements saw it first and answer it by themselves, or to the app alone. Stated by whoever turns the platform's input into an [`Event`], so the app knows whether acting on it would act on it a second time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Delivery {
    /// Through a document, whose elements act on it as a browser's do: a link's `<a>` follows a click pressed and released on it and Enter while it holds the keyboard, and a box that scrolls moves under the wheel. The document reports what they did ([`Event::BoxActivated`], [`Event::RunActivated`], [`Event::BoxScrolled`]), so the app does none of it again.
    Document,
    /// To the app alone, which acts on it itself: a window or a canvas the app draws into, a terminal, a headless run, a test or a preview's play.
    Direct,
}

/// Text a surface selected by itself, from its first place to its last in reading order, whichever of the two the person started from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentSelection {
    /// Where the selected text starts.
    pub start: TextPlace,
    /// Where it ends.
    pub end: TextPlace,
}

/// One end of a [`DocumentSelection`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextPlace {
    /// The box whose text the end is in, or the first or the last of those selected.
    pub box_id: ElementId,
    /// How many bytes into the text of the box the end is, as the app wrote it, or `None` where the selection takes all of the box and ends beside it.
    pub byte: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
/// Everything a backend reports: input, window lifecycle, and the ambient changes an app reacts to.
pub enum Event {
    /// The surface's size changed.
    WindowResized {
        /// The new width, in logical pixels.
        width: u32,
        /// The new height, in logical pixels.
        height: u32,
    },
    /// The user asked to close the window, as with its close button; the window stays open until the handler lets it close.
    WindowCloseRequested,
    /// The window gained or lost keyboard focus.
    FocusChanged {
        /// Whether the window now has focus.
        is_focused: bool,
    },
    /// The pointer entered the window.
    CursorEntered,
    /// The pointer left the window.
    CursorLeft,
    /// The ratio of physical to logical pixels changed, as when the window moves to another monitor.
    ScaleFactorChanged {
        /// The new number of physical pixels per logical pixel.
        scale_factor: f64,
    },
    /// A key going down. `key` is what the layout made of it under the modifiers held, so Option+T on macOS is `†`; `unmodified` is what it makes of the same physical key with none applied, `t` there, which is what a shortcut matches on. `None` where the backend cannot tell, and `key` is then all there is.
    KeyPressed {
        /// What the layout made of the press under the modifiers held.
        key: Key,
        /// The modifiers held when the key went down.
        modifiers: ModifiersState,
        /// What the same physical key makes with no modifier applied, or `None` where the backend cannot tell.
        unmodified: Option<Key>,
        /// Whether the element holding the keyboard saw the key first and acts on it by itself.
        delivery: Delivery,
    },
    /// A key coming up. `key` is the one its press reported, not what the layout would make of the physical key under the modifiers held now: a backend with a physical key to go on pairs the two through [`KeyPairing`](crate::KeyPairing).
    KeyReleased {
        /// The key the matching press reported.
        key: Key,
        /// The modifiers held when the key came up.
        modifiers: ModifiersState,
    },
    /// An input method composing into the field that holds the keyboard. Only a window told about a field through [`Window::set_ime_target`](crate::Window::set_ime_target) reports these.
    Ime(crate::Ime),
    /// The platform moved the caret or the selection of the field that holds the keyboard by itself: a screen reader, or a selection handle, moved it in the element a document types into. The field takes it as it takes a reader's [`AccessAction::SetSelection`](crate::AccessAction::SetSelection).
    SelectionMoved {
        /// The new selection.
        selection: crate::TextSelection,
    },
    /// Text pasted into the field that holds the keyboard, from whichever gesture asked for it: a menu, a middle click, a terminal's bracketed paste, or the shortcut where the target reports the gesture itself rather than the keys. Delivered whole, so the field can hand it to the application before anything is inserted.
    Paste {
        /// The pasted text.
        text: String,
    },
    /// The surface selected text by itself, as a document does under the pointer and from its own menu, and this is what it holds now, or nothing.
    ///
    /// A fact, like [`BoxScrolled`](Self::BoxScrolled): the surface draws the selection and moves it, and the app keeps what it ends in and knows what a copy of it takes.
    DocumentSelected {
        /// What is selected, or `None` once nothing is.
        selection: Option<DocumentSelection>,
    },
    /// The surface was asked to copy, from whichever gesture asked for it: the shortcut or a menu of a document. What is selected goes on the clipboard, as it does for the shortcut where the app reads the keys itself.
    Copy,
    /// A deletion in the field that holds the keyboard that the platform reports as the edit rather than as the keys that asked for it: a word deleted from a soft keyboard, a row deleted from a menu, a cut. The field deletes exactly as much as it would for the keys that ask for the same.
    Delete {
        /// How much the deletion takes.
        deletion: crate::TextDeletion,
    },
    /// The held modifier keys changed, and this is the authoritative reading.
    ///
    /// It has to be its own event because the key events cannot carry the news: a bare `Shift` press maps to no [`Key`] at all, so a chord that never types a character would be invisible. The platform also re-sends this when the window regains focus, which is what makes it safe to trust — a state reconstructed from presses and releases goes wrong exactly when the user alt-tabs mid-chord.
    ModifiersChanged {
        /// The modifiers held now.
        modifiers: ModifiersState,
    },
    /// The pointer moved over the surface.
    PointerMoved {
        /// Horizontal position, in logical pixels from the surface's left edge.
        x: f64,
        /// Vertical position, in logical pixels from the surface's top edge.
        y: f64,
        /// What moved the pointer.
        source: PointerSource,
    },
    // Pointer events carry no modifiers on purpose: a handler telling a click from a Shift-click reads the authoritative state instead. Widening these three signatures would make every widget pay for a question two of them ask.
    /// A pointer button going down. `count` is how many presses in a row it is, as the platform counted them, or `None` where the platform does not count them: the runner counts those before any box hears the press, so a box is told the count on every target.
    PointerPressed {
        /// Horizontal position, in logical pixels from the surface's left edge.
        x: f64,
        /// Vertical position, in logical pixels from the surface's top edge.
        y: f64,
        /// The button that went down.
        button: PointerButton,
        /// What pressed it.
        source: PointerSource,
        /// The presses in a row this one makes, or `None` where the platform does not count.
        count: Option<PressCount>,
    },
    /// A pointer button coming up.
    PointerReleased {
        /// Horizontal position, in logical pixels from the surface's left edge.
        x: f64,
        /// Vertical position, in logical pixels from the surface's top edge.
        y: f64,
        /// The button that came up.
        button: PointerButton,
        /// What released it.
        source: PointerSource,
        /// Whether the element under the pointer saw the release first and acts on it by itself.
        delivery: Delivery,
    },
    /// A wheel turn or a scroll gesture, at the pointer position it happened over.
    ///
    /// The position is not in the OS event — neither winit's `MouseWheel` nor a touch drag carries one — so the platform layer fills it from the cursor it is already tracking. It belongs here rather than in each widget because every consumer needs it and every consumer would otherwise reconstruct it from the last move it happened to see: that is one guess per widget, all of them wrong for a wheel that arrives before the pointer has moved at all, and none of them able to say *zoom toward this point*.
    Scrolled {
        /// How far the wheel or gesture moved.
        delta: ScrollDelta,
        /// Horizontal position, in logical pixels from the surface's left edge.
        x: f64,
        /// Vertical position, in logical pixels from the surface's top edge.
        y: f64,
        /// Whether the element under the pointer saw the wheel first and scrolls by itself.
        delivery: Delivery,
    },
    /// A box the *surface* scrolled, and where it stands now.
    ///
    /// The counterpart of [`Scrolled`](Self::Scrolled) rather than a variant of it, because it reports the opposite direction of causation. A wheel turn is an instruction: something asks to scroll and a widget decides what that means. This is a fact: it has already happened, the content is already drawn at the new offset, and the widget's own value is what needs correcting.
    ///
    /// It exists for a target that owns scrolling — a document, where the browser scrolls on the compositor and gives back find-in-page, `scrollIntoView`, anchors and the keyboard that a transform never could. The widget still holds the offset, because hit-testing, anchored overlays and `visible_rect` all read it; it just does not decide it.
    ///
    /// `box_id` is the box's element id in the surface the event reaches.
    BoxScrolled {
        /// The scrolled box.
        box_id: ElementId,
        /// The box's horizontal scroll offset, in logical pixels.
        x: f32,
        /// The box's vertical scroll offset, in logical pixels.
        y: f32,
    },
    /// Fingers left the touchpad, ending a scroll that was theirs to drive.
    ///
    /// A wheel has no such moment — a notch is over as soon as it is reported — so this arrives only from a continuous gesture, and is what tells a scroll it may carry on under its own momentum. Whether one follows is the surface's to say: a platform that runs its own inertia sends more [`Event::Scrolled`] after this one, and those take the offset back over.
    ScrollEnded {
        /// Horizontal position, in logical pixels from the surface's left edge.
        x: f64,
        /// Vertical position, in logical pixels from the surface's top edge.
        y: f64,
    },
    /// The surface moved the keyboard to a box on its own — a document walking its Tab order — and this is the box it landed on.
    ///
    /// A fact, like [`BoxScrolled`](Self::BoxScrolled): focus has already moved, and the app's own idea of it is what needs correcting. `box_id` names the box the same way.
    BoxFocused {
        /// The box that now holds the keyboard.
        box_id: ElementId,
    },
    /// The surface moved the keyboard out of every box on its own — a document tabbing past the app, to content beside it, or to something inside the app that is no box, such as a link inside a paragraph — so no box holds it now.
    ///
    /// Not a window losing focus ([`FocusChanged`](Self::FocusChanged)): there the box keeps the keyboard and gets it back on return. Here the person took it somewhere else.
    FocusLeftBoxes,
    /// The surface activated a box by itself, and this is the box, what activated it, and who goes where it points if it is a link: a document whose `<a>` was clicked, pressed with Enter or activated by a reader, or any other control of it a reader pressed, which reaches a document as no pointer and no key.
    ///
    /// A fact, like [`BoxFocused`](Self::BoxFocused): the activation is the box's, so the app runs what the box does when it is pressed and then, for a link the surface did not already follow, follows its destination as the box's surface follows links.
    BoxActivated {
        /// The box activated.
        box_id: ElementId,
        /// Who goes where the box points, for one that is a link.
        followed_by: crate::FollowedBy,
        /// What activated it.
        by: ActivatedBy,
    },
    /// The surface activated a link inside a text by itself — a document whose `<a>` for a run of a paragraph was clicked — and this is the text's box, which of its spans (see `Span::link`) it was, and who goes where it points.
    ///
    /// The run's counterpart of [`BoxActivated`](Self::BoxActivated): the app follows that span's destination, unless the surface already went there.
    RunActivated {
        /// The text's box.
        box_id: ElementId,
        /// The index of the span that was activated.
        run: u32,
        /// Who goes where the span's link points.
        followed_by: crate::FollowedBy,
    },
    /// The surface moved focus to a link inside a text by itself — a document walking its own Tab order onto the `<a>` for a run of a paragraph — and this is the text's box, and which of its spans it was.
    ///
    /// The run's counterpart of [`BoxFocused`](Self::BoxFocused).
    RunFocused {
        /// The text's box.
        box_id: ElementId,
        /// The index of the span that took focus.
        run: u32,
    },
    /// A box event about a box inside a surface nested in this one, which the frame it is drawn in passes on into it.
    ///
    /// Each surface numbers its boxes from its own counter, so a box id alone would name a box of this surface as readily as one of the frame's: the event carries the surface the frame drew, as the `PushSurface` marker around the box named it, and `event` is the box event in that surface's own terms. A surface nested deeper is reached the same way, by the frames along the way.
    InSurface {
        /// The nested surface the box is in.
        surface: SurfaceKey,
        /// The event in that surface's own terms.
        event: Box<Event>,
    },
    /// A screen reader asked a control to do something, as [`EventHandler::on_accessibility_action`](crate::EventHandler::on_accessibility_action) does: `id` names the control as a snapshot of the surface the event reaches does.
    ///
    /// A reader names a control of a nested surface by the id the window's snapshot gave it, which says which surface it is in; the request travels there inside [`InSurface`](Self::InSurface), as this, with the id that surface knows it by.
    AccessAction {
        /// The control the request is for.
        id: crate::AccessId,
        /// What the reader asked it to do.
        action: crate::AccessAction,
    },
    /// The part of the surface the system keeps for itself changed: status and navigation bars, a notch, rounded corners, a browser's own chrome over a page drawn to its edges. Logical units, measured in from each edge. Sent before the first frame where the platform knows, and again whenever it moves.
    SafeAreaChanged {
        /// The reserved margins, in logical pixels from each edge.
        insets: geometry_core::Insets,
    },
    /// The user's system preferences, whole: sent once before a surface's first resume, so its first layout already follows them, and again whenever any field changes.
    ///
    /// A snapshot rather than a delta, so a consumer never has to remember what came before to know where it stands.
    SystemPreferencesChanged {
        /// The preferences as they stand now.
        preferences: crate::SystemPreferences,
    },
    /// Whether the surface's primary pointer can hover: sent once before the surface's first resume, so its first layout already follows it, and again whenever it changes, as a mouse is plugged into a tablet.
    PointerHoverChanged {
        /// Whether it can hover now.
        hover: PointerHover,
    },
    /// Whether anybody is looking at the application, sent to every surface before its first resume and again as it changes. The application's as a whole and not this surface's: one whose windows trade focus is told nothing, where [`FocusChanged`](Self::FocusChanged) tells each of them.
    AppAttentionChanged {
        /// Who is looking now.
        attention: AppAttention,
    },
    /// Whether there is a network, sent to every surface before its first resume and again as it changes.
    ConnectionChanged {
        /// What the system says of the network now.
        connection: Connection,
    },
    /// The platform moved the app's history by itself — back or forward in a browser, a link opened into the running app, an address edited by hand — and this is the whole of it now, root-first.
    ///
    /// A fact, like [`BoxScrolled`](Self::BoxScrolled): the address has already changed, and the app's pages are what need to follow. The runner consumes it; the tree never sees it.
    LocationChanged {
        /// Every page of the app's history, root-first.
        history: Vec<crate::Location>,
    },
    /// A drag, from this app or another, hovers the surface. The surface takes a drop here only if handling this pushed [`WindowCommand::AcceptDrop`](crate::WindowCommand::AcceptDrop); otherwise it refuses.
    DragOver {
        /// Horizontal position, in logical pixels from the surface's left edge.
        x: f64,
        /// Vertical position, in logical pixels from the surface's top edge.
        y: f64,
        /// What the drag carries and which actions it allows.
        offer: crate::DragOffer,
    },
    /// A drag that hovered the surface left it without dropping.
    DragLeft,
    /// A drag was released over the surface, which had taken it through [`DragOver`](Self::DragOver).
    Dropped {
        /// Horizontal position, in logical pixels from the surface's left edge.
        x: f64,
        /// Vertical position, in logical pixels from the surface's top edge.
        y: f64,
        /// What was dropped.
        data: crate::DroppedData,
    },
    /// The drag this surface started is over.
    DragEnded {
        /// How the drag ended.
        outcome: crate::DragOutcome,
    },
}

impl Event {
    /// Where on the surface it happened, in logical pixels from the top left corner, for one that has a place: what the pointer does, the wheel it turns, and a drag hovering or dropped. Whatever is drawn on top of a point is offered the event first. `None` for one that belongs to the surface, to the keyboard or to a box it names.
    pub fn point(&self) -> Option<(f64, f64)> {
        match self {
            Self::PointerMoved { x, y, .. }
            | Self::PointerPressed { x, y, .. }
            | Self::PointerReleased { x, y, .. }
            | Self::Scrolled { x, y, .. }
            | Self::ScrollEnded { x, y }
            | Self::DragOver { x, y, .. }
            | Self::Dropped { x, y, .. } => Some((*x, *y)),
            Self::WindowResized { .. }
            | Self::WindowCloseRequested
            | Self::FocusChanged { .. }
            | Self::CursorEntered
            | Self::CursorLeft
            | Self::ScaleFactorChanged { .. }
            | Self::KeyPressed { .. }
            | Self::KeyReleased { .. }
            | Self::Ime(_)
            | Self::SelectionMoved { .. }
            | Self::Paste { .. }
            | Self::DocumentSelected { .. }
            | Self::Copy
            | Self::Delete { .. }
            | Self::ModifiersChanged { .. }
            | Self::BoxScrolled { .. }
            | Self::BoxFocused { .. }
            | Self::FocusLeftBoxes
            | Self::BoxActivated { .. }
            | Self::RunActivated { .. }
            | Self::RunFocused { .. }
            | Self::InSurface { .. }
            | Self::AccessAction { .. }
            | Self::SafeAreaChanged { .. }
            | Self::SystemPreferencesChanged { .. }
            | Self::PointerHoverChanged { .. }
            | Self::AppAttentionChanged { .. }
            | Self::ConnectionChanged { .. }
            | Self::LocationChanged { .. }
            | Self::DragLeft
            | Self::DragEnded { .. } => None,
        }
    }

    /// For one that says what hovers the surface and where, the pointer or a drag, the event that says it is gone: what content hears in its place once something drawn over it has the hover. `None` for every other event, which content that is covered does not hear at all.
    pub fn leaving(&self) -> Option<Self> {
        match self {
            Self::PointerMoved { .. } => Some(Self::CursorLeft),
            Self::DragOver { .. } => Some(Self::DragLeft),
            _ => None,
        }
    }
}

/// What activated a box a surface activated by itself, as [`Event::BoxActivated`] says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActivatedBy {
    /// A pointer, by this press of a run on the box as the surface counted them.
    Pointer(PressCount),
    /// A key.
    Key,
    /// Neither of them: an assistive technology.
    Reader,
}

/// How far a pointer may travel from where it went down, in logical pixels, and still be a tap rather than a drag or a scroll: the touch slop Android documents for its views, 8 dp. One number for every layer that tells the two apart, a press, a scroll moving what was pressed and the document capturing the pointer alike, so no stroke is a scroll to one and a tap to another.
pub const TAP_SLOP: f32 = 8.0;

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

    /// The count a platform reports as the number `reported`, which stops at 255 as a run does, or `None` for one that counts no press, as a browser reports a click made by a key.
    pub fn from_reported(reported: i32) -> Option<Self> {
        u8::try_from(reported.clamp(0, u8::MAX.into()))
            .ok()
            .and_then(Self::new)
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
/// What produced a pointer event: a mouse or a finger.
pub enum PointerSource {
    /// A mouse or other cursor device.
    Mouse,
    /// A finger; `id` tells simultaneous touches apart.
    Touch {
        /// Identifies this finger among the ones down at once.
        id: u64,
    },
}

/// Whether the pointer a person mostly points with can rest over something without pressing it, which decides whether anything can be left for hover to reveal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerHover {
    /// A mouse, a trackpad or a pen held above the screen: what is under it hears it before it presses.
    Available,
    /// A finger on a touch screen, or no pointer at all: nothing hears the pointer until it presses, so what hover would reveal has to be shown.
    Unavailable,
}

/// Whether somebody is using the application, can see it, or neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppAttention {
    /// Somebody is using it: one of its windows has the keyboard, or its page or its screen is the one in front. Coming back to this is when what is on screen is worth asking for again.
    Focused,
    /// Nobody is using it and it can still be seen, as a dashboard on a second monitor is: what it shows has to stay true.
    Visible,
    /// Nobody can see it: its page is in another tab, its windows are minimized or covered, its phone shows something else. Nothing it draws reaches anybody.
    Hidden,
}

/// Whether there is a network, as far as the system can say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Connection {
    /// There is one, which does not say that what is asked over it answers.
    Online,
    /// There is none, so nothing asked over it can answer.
    Offline,
    /// The system does not say, or says there is something short of the internet. Taken as [`Online`](Self::Online) is: what is asked is tried, and its failure is the answer.
    Unknown,
}

impl Connection {
    /// Whether something asked over the network may answer, which only [`Offline`](Self::Offline) rules out.
    pub fn may_answer(self) -> bool {
        self != Self::Offline
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Which pointer button. Only the primary one arms a press or takes focus by default.
pub enum PointerButton {
    /// The left button of a right-handed mouse, or a finger.
    Primary,
    /// The right button of a right-handed mouse.
    Secondary,
    /// The middle button.
    Auxiliary,
}

#[cfg(test)]
#[path = "event.test.rs"]
mod tests;
