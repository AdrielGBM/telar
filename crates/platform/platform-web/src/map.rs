//! Browser input, in Telar's event vocabulary.

use platform_core::{
    ChordModifiers, ConsumedKeys, Event, Key, ModifiersState, NamedKey, PointerButton,
    PointerSource, ScrollDelta,
};

/// Builds a [`ModifiersState`] from the four flags a DOM event carries.
pub fn modifiers_of(shift: bool, ctrl: bool, alt: bool, meta: bool) -> ModifiersState {
    ModifiersState {
        is_shift: shift,
        is_ctrl: ctrl,
        is_alt: alt,
        is_meta: meta,
    }
}

/// The modifiers held during a mouse event.
pub fn mouse_modifiers(event: &web_sys::MouseEvent) -> ModifiersState {
    modifiers_of(
        event.shift_key(),
        event.ctrl_key(),
        event.alt_key(),
        event.meta_key(),
    )
}

/// The modifiers held during a keyboard event.
pub fn key_modifiers(event: &web_sys::KeyboardEvent) -> ModifiersState {
    modifiers_of(
        event.shift_key(),
        event.ctrl_key(),
        event.alt_key(),
        event.meta_key(),
    )
}

/// Translates a DOM button index, returning `None` for one Telar has no spelling for.
pub fn button_of(button: i16) -> Option<PointerButton> {
    match button {
        0 => Some(PointerButton::Primary),
        1 => Some(PointerButton::Auxiliary),
        2 => Some(PointerButton::Secondary),
        _ => None,
    }
}

/// A pointer that is not a mouse is a touch, whatever the browser calls it: a pen and a finger both want the behavior a touch gets — no hover, and a gesture that begins where it lands.
pub fn source_of(event: &web_sys::PointerEvent) -> PointerSource {
    match event.pointer_type().as_str() {
        "mouse" => PointerSource::Mouse,
        _ => PointerSource::Touch {
            id: event.pointer_id() as u64,
        },
    }
}

/// `WheelEvent.deltaMode`, whose values the web-sys binding does not name. Pixels (`0`) is the rest.
const DELTA_LINE: u32 = 1;
const DELTA_PAGE: u32 = 2;

/// How far a wheel event scrolls. The browser reports three units and the choice is the *device's*, not the page's — a trackpad reports pixels and a notched wheel reports lines — so both are passed through as what they are rather than flattened into one.
pub fn scroll_delta(event: &web_sys::WheelEvent) -> ScrollDelta {
    // The browser's axes point the way the content moves; Telar's point the way the *gesture* does.
    let (x, y) = (-event.delta_x() as f32, -event.delta_y() as f32);
    match event.delta_mode() {
        DELTA_LINE => ScrollDelta::Lines { x, y },
        DELTA_PAGE => ScrollDelta::Lines {
            x: x * PAGE_LINES,
            y: y * PAGE_LINES,
        },
        _ => ScrollDelta::Pixels { x, y },
    }
}

/// How many lines a page-mode wheel notch is worth. The browsers that still report pages use it for PageUp/PageDown-sized jumps, and a screenful of a list is about this many rows.
const PAGE_LINES: f32 = 20.0;

/// A `KeyboardEvent.key` value, as a Telar key.
///
/// `key` rather than `code`, because it is the character the user meant: it already accounts for the layout and the modifiers, so a French keyboard's `;` arrives as `;` and not as `Comma`.
pub fn key_of(key: &str) -> Option<Key> {
    let named = |k| Some(Key::Named(k));
    match key {
        "Enter" => named(NamedKey::Enter),
        "Backspace" => named(NamedKey::Backspace),
        "Escape" => named(NamedKey::Escape),
        "Tab" => named(NamedKey::Tab),
        "Delete" => named(NamedKey::Delete),
        "Home" => named(NamedKey::Home),
        "End" => named(NamedKey::End),
        "PageUp" => named(NamedKey::PageUp),
        "PageDown" => named(NamedKey::PageDown),
        "ArrowUp" => named(NamedKey::ArrowUp),
        "ArrowDown" => named(NamedKey::ArrowDown),
        "ArrowLeft" => named(NamedKey::ArrowLeft),
        "ArrowRight" => named(NamedKey::ArrowRight),
        "Insert" => named(NamedKey::Insert),
        "CapsLock" => named(NamedKey::CapsLock),
        "ContextMenu" => named(NamedKey::ContextMenu),
        " " => named(NamedKey::Space),
        _ => {
            if let Some(n) = key.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
                return function_key(n);
            }
            // Everything else that is exactly one character is that character. A longer `key` is a name this does not map — "AltGraph", "MediaPlayPause" — and inventing a `Char` for it would type it.
            let mut chars = key.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Some(Key::Char(c)),
                _ => None,
            }
        }
    }
}

fn function_key(n: u8) -> Option<Key> {
    const KEYS: [NamedKey; 24] = [
        NamedKey::F1,
        NamedKey::F2,
        NamedKey::F3,
        NamedKey::F4,
        NamedKey::F5,
        NamedKey::F6,
        NamedKey::F7,
        NamedKey::F8,
        NamedKey::F9,
        NamedKey::F10,
        NamedKey::F11,
        NamedKey::F12,
        NamedKey::F13,
        NamedKey::F14,
        NamedKey::F15,
        NamedKey::F16,
        NamedKey::F17,
        NamedKey::F18,
        NamedKey::F19,
        NamedKey::F20,
        NamedKey::F21,
        NamedKey::F22,
        NamedKey::F23,
        NamedKey::F24,
    ];
    KEYS.get(n.checked_sub(1)? as usize)
        .cloned()
        .map(Key::Named)
}

/// The keys whose browser default would fight a surface that owns the keyboard for them — see `WebPlatformConfig::owns_keyboard`.
///
/// Tab moves focus out of the surface, the arrows and space scroll the page, and Backspace navigates back in some browsers — all while the app is using them. Only suppressed while the surface has focus, which is what keeps the rest of the page usable, and read as any box's declaration is, so a key held with Ctrl or Meta stays the browser's command. The same keys with Alt held, and with Alt and Shift, are kept too: the surface cannot tell the browser which box holds focus in time, and a control in it may answer them (a slider stepping finer, an item moved through its list) where the browser would leave the page. A document surface asks the focused box instead.
pub const OWNED_KEYBOARD_KEEPS: ConsumedKeys = OWNED_KEYS
    .with(OWNED_KEYS.chord(ChordModifiers::ALT))
    .with(OWNED_KEYS.chord(ChordModifiers::ALT.with(ChordModifiers::SHIFT)));

const OWNED_KEYS: ConsumedKeys = ConsumedKeys::SCROLLING
    .with(ConsumedKeys::TAB)
    .with(ConsumedKeys::BACKSPACE);

/// The events one `pointerdown` is worth. The browser reports the press at a position without a preceding move for a touch, so a widget that has never seen the pointer would take a press it never highlighted for.
pub fn pointer_pressed(x: f64, y: f64, button: PointerButton, source: PointerSource) -> [Event; 2] {
    [
        Event::PointerMoved {
            x,
            y,
            source: source.clone(),
        },
        Event::PointerPressed {
            x,
            y,
            button,
            source,
            count: None,
        },
    ]
}
