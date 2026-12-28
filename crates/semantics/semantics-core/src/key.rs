//! What a keyboard has: its keys, the modifiers held with them and how a press reached the app.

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

/// How an input reached the app: through a document whose elements saw it first and answer it by themselves, or to the app alone. Stated by whoever turns the platform's input into an event, so the app knows whether acting on it would act on it a second time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Delivery {
    /// Through a document, whose elements act on it as a browser's do: a link's `<a>` follows a click pressed and released on it and Enter while it holds the keyboard, and a box that scrolls moves under the wheel. The document reports what they did as events of their own, so the app does none of it again.
    Document,
    /// To the app alone, which acts on it itself: a window or a canvas the app draws into, a terminal, a headless run, a test or a preview's play.
    Direct,
}
