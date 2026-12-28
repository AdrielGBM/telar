//! Browser input, in Telar's event vocabulary.

use platform_core::{
    ChordModifiers, ConsumedKeys, Event, ModifiersState, PointerButton, PointerSource, ScrollDelta,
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

/// How far a wheel event scrolls, in the unit the device reported it in.
pub fn scroll_delta(event: &web_sys::WheelEvent) -> ScrollDelta {
    ScrollDelta::of_document_wheel(
        event.delta_x() as f32,
        event.delta_y() as f32,
        event.delta_mode(),
    )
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
