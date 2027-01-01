//! What a keyboard has: its keys, the modifiers held with them and how a press reached the app.

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
/// A key with a name rather than a character: the arrows, Enter, Escape and the rest.
pub enum NamedKey {
    /// Enter, on the keypad or off it.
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
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
/// What a key types: either a character the layout produced, or a [`NamedKey`]. A key of the keypad types what any other key that types the same does, a digit while Num Lock is on and an arrow or `Home` while it is off; [`KeyPosition`](crate::KeyPosition) says it was the keypad's.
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

/// How an input reached the app: through a document whose elements saw it first and answer it by themselves, or to the app alone. Stated by whoever turns the platform's input into an event, so the app knows whether acting on it would act on it a second time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Delivery {
    /// Through a document, whose elements act on it as a browser's do: a link's `<a>` follows a click pressed and released on it and Enter while it holds the keyboard, and a box that scrolls moves under the wheel. The document reports what they did as events of their own, so the app does none of it again.
    Document,
    /// To the app alone, which acts on it itself: a window or a canvas the app draws into, a terminal, a headless run, a test or a preview's play.
    Direct,
}
