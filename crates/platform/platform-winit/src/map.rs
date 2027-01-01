//! Translating winit's events into Telar's, and the input state that translation needs.

use platform_core::{
    Delivery, Event, KeyPairing, KeyPosition, KeyPress, PairedPress, PointerButton, PointerSource,
    ScrollDelta,
};
use winit::event::{ElementState, MouseScrollDelta, Touch, TouchPhase, WindowEvent};
use winit::event::{Modifiers, MouseButton as WinitMouseButton};
use winit::keyboard::{
    Key as WinitKey, KeyCode, KeyLocation, NamedKey as WinitNamedKey, PhysicalKey,
};

/// Translates a winit logical key into the [`platform_core::Key`] it types, on the keypad or off it: the physical key says which of the two was struck.
///
/// Android names Enter, Tab and the space bar by the character each writes, and those are read as the keys they are.
pub fn map_key(key: &WinitKey) -> Option<platform_core::Key> {
    match key {
        WinitKey::Character(c) => Some(match c.as_str().chars().next()? {
            '\n' | '\r' => platform_core::Key::Named(platform_core::NamedKey::Enter),
            '\t' => platform_core::Key::Named(platform_core::NamedKey::Tab),
            ' ' => platform_core::Key::Named(platform_core::NamedKey::Space),
            typed => platform_core::Key::Char(typed),
        }),
        WinitKey::Named(named) => map_named_key(*named).map(platform_core::Key::Named),
        _ => None,
    }
}

// Shared winit->platform_core translation used by every winit backend (desktop + android). Keeping the NamedKey table in one place avoids the two-backend hazard where a new key is added to one match only.
/// Translates a winit named key, returning `None` for one Telar has no spelling for.
pub fn map_named_key(key: WinitNamedKey) -> Option<platform_core::NamedKey> {
    let nk = match key {
        WinitNamedKey::Enter => platform_core::NamedKey::Enter,
        WinitNamedKey::Backspace => platform_core::NamedKey::Backspace,
        WinitNamedKey::Escape => platform_core::NamedKey::Escape,
        WinitNamedKey::Tab => platform_core::NamedKey::Tab,
        WinitNamedKey::Delete => platform_core::NamedKey::Delete,
        WinitNamedKey::Home => platform_core::NamedKey::Home,
        WinitNamedKey::End => platform_core::NamedKey::End,
        WinitNamedKey::PageUp => platform_core::NamedKey::PageUp,
        WinitNamedKey::PageDown => platform_core::NamedKey::PageDown,
        WinitNamedKey::ArrowUp => platform_core::NamedKey::ArrowUp,
        WinitNamedKey::ArrowDown => platform_core::NamedKey::ArrowDown,
        WinitNamedKey::ArrowLeft => platform_core::NamedKey::ArrowLeft,
        WinitNamedKey::ArrowRight => platform_core::NamedKey::ArrowRight,
        WinitNamedKey::F1 => platform_core::NamedKey::F1,
        WinitNamedKey::F2 => platform_core::NamedKey::F2,
        WinitNamedKey::F3 => platform_core::NamedKey::F3,
        WinitNamedKey::F4 => platform_core::NamedKey::F4,
        WinitNamedKey::F5 => platform_core::NamedKey::F5,
        WinitNamedKey::F6 => platform_core::NamedKey::F6,
        WinitNamedKey::F7 => platform_core::NamedKey::F7,
        WinitNamedKey::F8 => platform_core::NamedKey::F8,
        WinitNamedKey::F9 => platform_core::NamedKey::F9,
        WinitNamedKey::F10 => platform_core::NamedKey::F10,
        WinitNamedKey::F11 => platform_core::NamedKey::F11,
        WinitNamedKey::F12 => platform_core::NamedKey::F12,
        WinitNamedKey::F13 => platform_core::NamedKey::F13,
        WinitNamedKey::F14 => platform_core::NamedKey::F14,
        WinitNamedKey::F15 => platform_core::NamedKey::F15,
        WinitNamedKey::F16 => platform_core::NamedKey::F16,
        WinitNamedKey::F17 => platform_core::NamedKey::F17,
        WinitNamedKey::F18 => platform_core::NamedKey::F18,
        WinitNamedKey::F19 => platform_core::NamedKey::F19,
        WinitNamedKey::F20 => platform_core::NamedKey::F20,
        WinitNamedKey::F21 => platform_core::NamedKey::F21,
        WinitNamedKey::F22 => platform_core::NamedKey::F22,
        WinitNamedKey::F23 => platform_core::NamedKey::F23,
        WinitNamedKey::F24 => platform_core::NamedKey::F24,
        WinitNamedKey::Space => platform_core::NamedKey::Space,
        WinitNamedKey::Insert => platform_core::NamedKey::Insert,
        WinitNamedKey::CapsLock => platform_core::NamedKey::CapsLock,
        WinitNamedKey::ContextMenu => platform_core::NamedKey::ContextMenu,
        _ => return None,
    };
    Some(nk)
}

/// Translates what an input method did, its cursor held inside the composition whatever winit reported.
pub fn map_ime(ime: winit::event::Ime) -> platform_core::Ime {
    match ime {
        winit::event::Ime::Enabled => platform_core::Ime::Enabled,
        winit::event::Ime::Preedit(text, cursor) => platform_core::Ime::preedit(text, cursor),
        winit::event::Ime::Commit(text) => platform_core::Ime::Commit(text),
        winit::event::Ime::Disabled => platform_core::Ime::Disabled,
    }
}

/// Translates a winit mouse button, returning `None` for one Telar has no spelling for.
pub fn map_mouse_button(button: WinitMouseButton) -> Option<platform_core::PointerButton> {
    match button {
        WinitMouseButton::Left => Some(platform_core::PointerButton::Primary),
        WinitMouseButton::Right => Some(platform_core::PointerButton::Secondary),
        WinitMouseButton::Middle => Some(platform_core::PointerButton::Auxiliary),
        _ => None,
    }
}

/// Translates winit's modifier state into Telar's.
pub fn map_modifiers(mods: &Modifiers) -> platform_core::ModifiersState {
    platform_core::ModifiersState {
        is_shift: mods.state().shift_key(),
        is_ctrl: mods.state().control_key(),
        is_alt: mods.state().alt_key(),
        is_meta: mods.state().super_key(),
    }
}

#[cfg(test)]
#[path = "map.test.rs"]
mod tests;

// What a mapped winit `WindowEvent` means at the platform level, decoupled from how it is applied. Keeping the mapping here and the application at the call site lets the single- and multi-window runners share one translation.
/// Lines one detent of a mouse wheel is worth.
///
/// Every winit backend reports a notch as one line, and one line is a fifth of what a browser moves for the same flick of the finger — which is what turning a wheel here felt like against any other window on the screen. The number is the browsers' hundred pixels over the runtime's twenty-pixel line.
const LINES_PER_NOTCH: f32 = 5.0;

/// What a mapped window event means at the platform level, apart from how it is applied.
pub enum SurfaceIntent {
    /// Deliver this platform event to the handler.
    Event(Event),
    /// Deliver this platform event, then request a redraw (winit `Resized`).
    Resized(Event),
    /// Render now (winit `RedrawRequested`).
    Redraw,
    /// The window is in sight again. Make the next frame owed to the compositor and request a redraw: a system can refuse a hidden window's frames, and nothing in the UI changed that would ask for one.
    Uncovered,
    /// The window system asks the window to close: its own close button, a shortcut of the system's. Delivered through `EventHandler::on_close_requested`, whose answer decides whether it does.
    Close,
    /// Deliver these two events, in order: a finger that moved, which is the scroll it amounts to and then the move itself, since the list under it scrolls while a slider under it tracks the movement; or a key let go where nothing said so, and then going down again.
    Both(Event, Event),
    /// The OS reported a changed appearance. The backend owns the whole `SystemPreferences` snapshot, so it re-reads and delivers that rather than a lone color scheme.
    RereadPreferences,
    /// The user asked to go back: Android's back button or gesture, a mouse's back button, a keyboard's `BrowserBack`. Delivered through `EventHandler::on_back`, whose answer decides whether the platform does anything of its own.
    Back,
    /// State-only (e.g. `ModifiersChanged`) or an unmapped event — nothing to deliver.
    Ignore,
}

/// Where a finger was last seen, so the next report can be told as the distance it covered.
///
/// A touch screen reports positions; a scroll is made of deltas. Nothing in winit turns one into the other, so a backend wanting a finger to scroll has to remember the last point itself — and while only one of them did, dragging a list moved nothing anywhere else.
#[derive(Default)]
pub struct TouchDrag {
    last: Option<(f64, f64, u64)>,
}

impl TouchDrag {
    // How far this finger has come since it was last seen. `None` for one arriving mid-gesture, and for a second finger landing while the first is still down: the distance between two fingers is not a scroll.
    fn advance(&mut self, x: f64, y: f64, id: u64) -> Option<(f32, f32)> {
        let moved = self
            .last
            .and_then(|(lx, ly, lid)| (lid == id).then_some(((x - lx) as f32, (y - ly) as f32)));
        self.last = Some((x, y, id));
        moved
    }

    fn end(&mut self) {
        self.last = None;
    }
}

// Pure winit `WindowEvent` → [`SurfaceIntent`] translation, updating this surface's cursor/scale/modifiers. No handler and no window side effects, so it can run on the winit thread while the handler lives elsewhere.
/// Translates one winit window event, updating the input state it depends on.
pub fn map_window_event(
    event: WindowEvent,
    cursor_position: &mut (f64, f64),
    scale_factor: &mut f64,
    modifiers: &mut platform_core::ModifiersState,
    touch: &mut TouchDrag,
    keys: &mut KeysDown,
) -> SurfaceIntent {
    match event {
        WindowEvent::CloseRequested => SurfaceIntent::Close,
        WindowEvent::Resized(size) => SurfaceIntent::Resized(Event::WindowResized {
            width: platform_core::logical_extent(size.width, *scale_factor),
            height: platform_core::logical_extent(size.height, *scale_factor),
        }),
        WindowEvent::RedrawRequested => SurfaceIntent::Redraw,
        WindowEvent::CursorMoved { position, .. } => {
            let lx = position.x / *scale_factor;
            let ly = position.y / *scale_factor;
            *cursor_position = (lx, ly);
            SurfaceIntent::Event(Event::PointerMoved {
                x: lx,
                y: ly,
                source: PointerSource::Mouse,
            })
        }
        WindowEvent::MouseInput {
            state,
            button: WinitMouseButton::Back,
            ..
        } => back_on_press(state),
        WindowEvent::MouseInput { state, button, .. } => {
            let Some(btn) = crate::map_mouse_button(button) else {
                return SurfaceIntent::Ignore;
            };
            let (x, y) = *cursor_position;
            SurfaceIntent::Event(match state {
                ElementState::Pressed => Event::PointerPressed {
                    x,
                    y,
                    button: btn,
                    source: PointerSource::Mouse,
                    count: None,
                },
                ElementState::Released => Event::PointerReleased {
                    x,
                    y,
                    button: btn,
                    source: PointerSource::Mouse,
                    delivery: Delivery::Direct,
                },
            })
        }
        WindowEvent::Touch(Touch {
            phase,
            location,
            id,
            ..
        }) => {
            let x = location.x / *scale_factor;
            let y = location.y / *scale_factor;
            let source = PointerSource::Touch { id };
            match phase {
                TouchPhase::Started => {
                    touch.advance(x, y, id);
                    SurfaceIntent::Event(Event::PointerPressed {
                        x,
                        y,
                        button: PointerButton::Primary,
                        source,
                        count: None,
                    })
                }
                TouchPhase::Moved => {
                    let moved = Event::PointerMoved { x, y, source };
                    match touch.advance(x, y, id) {
                        Some((dx, dy)) => SurfaceIntent::Both(
                            Event::Scrolled {
                                delta: ScrollDelta::Pixels { x: dx, y: dy },
                                x,
                                y,
                                delivery: Delivery::Direct,
                            },
                            moved,
                        ),
                        None => SurfaceIntent::Event(moved),
                    }
                }
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    touch.end();
                    SurfaceIntent::Event(Event::PointerReleased {
                        x,
                        y,
                        button: PointerButton::Primary,
                        source,
                        delivery: Delivery::Direct,
                    })
                }
            }
        }
        WindowEvent::Focused(is_focused) => {
            if !is_focused {
                keys.clear();
            }
            SurfaceIntent::Event(Event::FocusChanged { is_focused })
        }
        WindowEvent::Occluded(false) => SurfaceIntent::Uncovered,
        WindowEvent::CursorEntered { .. } => SurfaceIntent::Event(Event::CursorEntered),
        WindowEvent::CursorLeft { .. } => SurfaceIntent::Event(Event::CursorLeft),
        WindowEvent::ScaleFactorChanged {
            scale_factor: new_scale,
            ..
        } => {
            *scale_factor = new_scale;
            SurfaceIntent::Event(Event::ScaleFactorChanged {
                scale_factor: new_scale,
            })
        }
        WindowEvent::MouseWheel { delta, phase, .. } => {
            let (x, y) = *cursor_position;
            // Fingers lifting: the gesture is over and what it was doing is now the scroll's to carry on.
            if phase == TouchPhase::Ended {
                return SurfaceIntent::Event(Event::ScrollEnded { x, y });
            }
            let scroll_delta = match delta {
                MouseScrollDelta::LineDelta(x, y) => ScrollDelta::Lines {
                    x: x * LINES_PER_NOTCH,
                    y: y * LINES_PER_NOTCH,
                },
                MouseScrollDelta::PixelDelta(pos) => ScrollDelta::Pixels {
                    x: (pos.x / *scale_factor) as f32,
                    y: (pos.y / *scale_factor) as f32,
                },
            };
            SurfaceIntent::Event(Event::Scrolled {
                delta: scroll_delta,
                x,
                y,
                delivery: Delivery::Direct,
            })
        }
        WindowEvent::ModifiersChanged(mods) => {
            *modifiers = crate::map_modifiers(&mods);
            SurfaceIntent::Event(Event::ModifiersChanged {
                modifiers: *modifiers,
            })
        }
        WindowEvent::KeyboardInput { event, .. }
            if event.logical_key == WinitKey::Named(WinitNamedKey::BrowserBack) =>
        {
            back_on_press(event.state)
        }
        WindowEvent::KeyboardInput { event, .. } => {
            let read = KeyReport::reading(
                &event.logical_key,
                key_without_modifiers(&event),
                event.location,
                event.physical_key,
            );
            let report = KeyReport {
                state: event.state,
                is_repeat: event.repeat,
                ..read
            };
            keys.report(report, *modifiers)
        }
        WindowEvent::Ime(ime) => SurfaceIntent::Event(Event::Ime(map_ime(ime))),
        WindowEvent::ThemeChanged(_) => SurfaceIntent::RereadPreferences,
        _ => SurfaceIntent::Ignore,
    }
}

/// The keys down on a window, from one event to the next: which key each went down as, so its release names that one, and whether `AltGr` is among them, which winit leaves out of its modifiers.
#[derive(Debug, Default)]
pub struct KeysDown {
    pairing: KeyPairing<PhysicalKey>,
    alt_graph: Option<PhysicalKey>,
}

/// What winit says of a key going down or coming up, with its keys read as Telar's.
struct KeyReport {
    physical: PhysicalKey,
    state: ElementState,
    /// Whether the key is `AltGr` itself.
    is_alt_graph: bool,
    key: Option<platform_core::Key>,
    unmodified: Option<platform_core::Key>,
    is_repeat: bool,
}

impl KeyReport {
    /// The key at `physical` going down, which winit says types `logical`, and `alone` with no modifier held.
    ///
    /// On the keypad it types the same whatever is held: winit takes Num Lock for a modifier there, so it calls the 7 `Home`.
    fn reading(
        logical: &WinitKey,
        alone: Option<WinitKey>,
        location: KeyLocation,
        physical: PhysicalKey,
    ) -> Self {
        let key = map_key(logical);
        Self {
            physical,
            state: ElementState::Pressed,
            is_alt_graph: *logical == WinitKey::Named(WinitNamedKey::AltGraph),
            unmodified: match location {
                KeyLocation::Numpad => key.clone(),
                _ => alone.and_then(|alone| map_key(&alone)),
            },
            key,
            is_repeat: false,
        }
    }
}

impl KeysDown {
    fn clear(&mut self) {
        *self = Self::default();
    }

    fn report(
        &mut self,
        report: KeyReport,
        modifiers: platform_core::ModifiersState,
    ) -> SurfaceIntent {
        match report.state {
            ElementState::Pressed if report.is_alt_graph => self.alt_graph = Some(report.physical),
            ElementState::Released if self.alt_graph == Some(report.physical) => {
                self.alt_graph = None;
            }
            _ => {}
        }
        match report.state {
            ElementState::Pressed => {
                let Some(key) = report.key else {
                    return SurfaceIntent::Ignore;
                };
                let press = KeyPress {
                    is_repeat: report.is_repeat,
                    is_alt_graph: self.alt_graph.is_some(),
                    ..KeyPress::typed(key)
                        .with_modifiers(modifiers)
                        .with_unmodified(report.unmodified)
                        .with_position(position_of(report.physical))
                };
                let PairedPress { lost, press } = self.pairing.press(report.physical, press);
                let pressed = Event::KeyPressed(press);
                match lost {
                    Some(key) => {
                        SurfaceIntent::Both(Event::KeyReleased { key, modifiers }, pressed)
                    }
                    None => SurfaceIntent::Event(pressed),
                }
            }
            ElementState::Released => match self.pairing.release(&report.physical, report.key) {
                Some(key) => SurfaceIntent::Event(Event::KeyReleased { key, modifiers }),
                None => SurfaceIntent::Ignore,
            },
        }
    }
}

/// The position of a physical key, or `None` for one that has none or that winit cannot name.
fn position_of(physical: PhysicalKey) -> Option<KeyPosition> {
    let PhysicalKey::Code(code) = physical else {
        return None;
    };
    Some(match code {
        KeyCode::Backquote => KeyPosition::Backquote,
        KeyCode::Digit1 => KeyPosition::Digit1,
        KeyCode::Digit2 => KeyPosition::Digit2,
        KeyCode::Digit3 => KeyPosition::Digit3,
        KeyCode::Digit4 => KeyPosition::Digit4,
        KeyCode::Digit5 => KeyPosition::Digit5,
        KeyCode::Digit6 => KeyPosition::Digit6,
        KeyCode::Digit7 => KeyPosition::Digit7,
        KeyCode::Digit8 => KeyPosition::Digit8,
        KeyCode::Digit9 => KeyPosition::Digit9,
        KeyCode::Digit0 => KeyPosition::Digit0,
        KeyCode::Minus => KeyPosition::Minus,
        KeyCode::Equal => KeyPosition::Equal,
        KeyCode::KeyQ => KeyPosition::KeyQ,
        KeyCode::KeyW => KeyPosition::KeyW,
        KeyCode::KeyE => KeyPosition::KeyE,
        KeyCode::KeyR => KeyPosition::KeyR,
        KeyCode::KeyT => KeyPosition::KeyT,
        KeyCode::KeyY => KeyPosition::KeyY,
        KeyCode::KeyU => KeyPosition::KeyU,
        KeyCode::KeyI => KeyPosition::KeyI,
        KeyCode::KeyO => KeyPosition::KeyO,
        KeyCode::KeyP => KeyPosition::KeyP,
        KeyCode::BracketLeft => KeyPosition::BracketLeft,
        KeyCode::BracketRight => KeyPosition::BracketRight,
        KeyCode::Backslash => KeyPosition::Backslash,
        KeyCode::KeyA => KeyPosition::KeyA,
        KeyCode::KeyS => KeyPosition::KeyS,
        KeyCode::KeyD => KeyPosition::KeyD,
        KeyCode::KeyF => KeyPosition::KeyF,
        KeyCode::KeyG => KeyPosition::KeyG,
        KeyCode::KeyH => KeyPosition::KeyH,
        KeyCode::KeyJ => KeyPosition::KeyJ,
        KeyCode::KeyK => KeyPosition::KeyK,
        KeyCode::KeyL => KeyPosition::KeyL,
        KeyCode::Semicolon => KeyPosition::Semicolon,
        KeyCode::Quote => KeyPosition::Quote,
        KeyCode::KeyZ => KeyPosition::KeyZ,
        KeyCode::KeyX => KeyPosition::KeyX,
        KeyCode::KeyC => KeyPosition::KeyC,
        KeyCode::KeyV => KeyPosition::KeyV,
        KeyCode::KeyB => KeyPosition::KeyB,
        KeyCode::KeyN => KeyPosition::KeyN,
        KeyCode::KeyM => KeyPosition::KeyM,
        KeyCode::Comma => KeyPosition::Comma,
        KeyCode::Period => KeyPosition::Period,
        KeyCode::Slash => KeyPosition::Slash,
        KeyCode::Numpad0 => KeyPosition::Numpad0,
        KeyCode::Numpad1 => KeyPosition::Numpad1,
        KeyCode::Numpad2 => KeyPosition::Numpad2,
        KeyCode::Numpad3 => KeyPosition::Numpad3,
        KeyCode::Numpad4 => KeyPosition::Numpad4,
        KeyCode::Numpad5 => KeyPosition::Numpad5,
        KeyCode::Numpad6 => KeyPosition::Numpad6,
        KeyCode::Numpad7 => KeyPosition::Numpad7,
        KeyCode::Numpad8 => KeyPosition::Numpad8,
        KeyCode::Numpad9 => KeyPosition::Numpad9,
        KeyCode::NumpadAdd => KeyPosition::NumpadAdd,
        KeyCode::NumpadSubtract => KeyPosition::NumpadSubtract,
        KeyCode::NumpadMultiply => KeyPosition::NumpadMultiply,
        KeyCode::NumpadDivide => KeyPosition::NumpadDivide,
        KeyCode::NumpadDecimal => KeyPosition::NumpadDecimal,
        KeyCode::NumpadEnter => KeyPosition::NumpadEnter,
        _ => return None,
    })
}

/// The key `event` makes with no modifier applied, where winit can say.
#[cfg(any(
    target_os = "windows",
    target_os = "macos",
    all(unix, not(target_vendor = "apple"), not(target_os = "android"))
))]
fn key_without_modifiers(event: &winit::event::KeyEvent) -> Option<WinitKey> {
    use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
    Some(event.key_without_modifiers())
}

#[cfg(not(any(
    target_os = "windows",
    target_os = "macos",
    all(unix, not(target_vendor = "apple"), not(target_os = "android"))
)))]
fn key_without_modifiers(_event: &winit::event::KeyEvent) -> Option<WinitKey> {
    None
}

// On the press, so it answers as soon as the button goes down; the release carries nothing.
fn back_on_press(state: ElementState) -> SurfaceIntent {
    match state {
        ElementState::Pressed => SurfaceIntent::Back,
        ElementState::Released => SurfaceIntent::Ignore,
    }
}

#[cfg(test)]
#[path = "map.touch.test.rs"]
mod touch_tests;
