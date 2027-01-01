//! Terminal input, in Telar's event vocabulary.

use crossterm::event::{
    Event as TermEvent, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers, MouseButton,
    MouseEvent, MouseEventKind,
};
use platform_core::{
    AppAttention, Delivery, Event, Key, KeyPosition, KeyPress, ModifiersState, NamedKey,
    PointerButton, PointerSource, ScrollDelta,
};

/// Where a cell sits in the logical pixel space layout works in — its center, so a click lands unambiguously inside the cell the user aimed at rather than on its boundary.
pub fn cell_to_logical(col: u16, row: u16, cell_width: f32, cell_height: f32) -> (f64, f64) {
    (
        ((col as f32 + 0.5) * cell_width) as f64,
        ((row as f32 + 0.5) * cell_height) as f64,
    )
}

/// Translates crossterm's modifier flags into Telar's.
pub fn map_modifiers(m: KeyModifiers) -> ModifiersState {
    ModifiersState {
        is_shift: m.contains(KeyModifiers::SHIFT),
        is_ctrl: m.contains(KeyModifiers::CONTROL),
        is_alt: m.contains(KeyModifiers::ALT),
        is_meta: m.contains(KeyModifiers::SUPER),
    }
}

/// Translates a crossterm key code, returning `None` for one Telar has no spelling for.
pub fn map_key(code: KeyCode) -> Option<Key> {
    let named = |k| Some(Key::Named(k));
    match code {
        KeyCode::Char(' ') => named(NamedKey::Space),
        KeyCode::Char(c) => Some(Key::Char(c)),
        KeyCode::Enter => named(NamedKey::Enter),
        KeyCode::Backspace => named(NamedKey::Backspace),
        KeyCode::Esc => named(NamedKey::Escape),
        KeyCode::Tab | KeyCode::BackTab => named(NamedKey::Tab),
        KeyCode::Delete => named(NamedKey::Delete),
        KeyCode::Home => named(NamedKey::Home),
        KeyCode::End => named(NamedKey::End),
        KeyCode::PageUp => named(NamedKey::PageUp),
        KeyCode::PageDown => named(NamedKey::PageDown),
        KeyCode::Up => named(NamedKey::ArrowUp),
        KeyCode::Down => named(NamedKey::ArrowDown),
        KeyCode::Left => named(NamedKey::ArrowLeft),
        KeyCode::Right => named(NamedKey::ArrowRight),
        KeyCode::Insert => named(NamedKey::Insert),
        KeyCode::CapsLock => named(NamedKey::CapsLock),
        KeyCode::Menu => named(NamedKey::ContextMenu),
        KeyCode::F(n) => function_key(n),
        _ => None,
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

fn map_button(button: MouseButton) -> PointerButton {
    match button {
        MouseButton::Left => PointerButton::Primary,
        MouseButton::Right => PointerButton::Secondary,
        MouseButton::Middle => PointerButton::Auxiliary,
    }
}

/// What one terminal event means, as zero or more Telar events.
///
/// More than one because a terminal folds things Telar keeps apart: a key event also carries the current modifiers, and a paste is a run of characters. Zero because a terminal reports events — a key nothing maps to, a mouse kind with no equivalent — that are not worth inventing a meaning for.
pub struct Mapper {
    modifiers: ModifiersState,
    cell_width: f32,
    cell_height: f32,
    /// Where the pointer was last seen, so a scroll can carry a position the way every other backend's does.
    pointer: (f64, f64),
    /// Whether the terminal reports key releases. When it does not, a press is synthesized into a matching release immediately, so nothing upstream is left holding a key that will never come up.
    synthesizes_releases: bool,
}

/// The terminal is the application's one window, so it has the keyboard when the terminal does. One without it can still be seen, as far as a terminal can tell.
fn focus(is_focused: bool, out: &mut Vec<Event>) {
    out.push(Event::FocusChanged { is_focused });
    out.push(Event::AppAttentionChanged {
        attention: match is_focused {
            true => AppAttention::Focused,
            false => AppAttention::Visible,
        },
    });
}

impl Mapper {
    pub fn new(cell_width: f32, cell_height: f32, reports_key_releases: bool) -> Self {
        Self {
            modifiers: ModifiersState::default(),
            cell_width,
            cell_height,
            pointer: (0.0, 0.0),
            synthesizes_releases: !reports_key_releases,
        }
    }

    pub fn map(&mut self, event: TermEvent, out: &mut Vec<Event>) {
        match event {
            TermEvent::Key(key) => self.key(key, out),
            TermEvent::Mouse(mouse) => self.mouse(mouse, out),
            TermEvent::Resize(cols, rows) => out.push(Event::WindowResized {
                width: (cols as f32 * self.cell_width).round() as u32,
                height: (rows as f32 * self.cell_height).round() as u32,
            }),
            TermEvent::FocusGained => focus(true, out),
            TermEvent::FocusLost => focus(false, out),
            TermEvent::Paste(text) => out.push(Event::Paste { text }),
        }
    }

    fn key(&mut self, key: KeyEvent, out: &mut Vec<Event>) {
        let modifiers = map_modifiers(key.modifiers);
        if modifiers != self.modifiers {
            self.modifiers = modifiers;
            out.push(Event::ModifiersChanged { modifiers });
        }
        let Some(mapped) = map_key(key.code) else {
            return;
        };
        match key.kind {
            KeyEventKind::Press | KeyEventKind::Repeat => {
                // Only a terminal that speaks the extended protocol says a key was the keypad's.
                let position = key
                    .state
                    .contains(KeyEventState::KEYPAD)
                    .then(|| KeyPosition::of_keypad(&mapped))
                    .flatten();
                out.push(Event::KeyPressed(KeyPress {
                    is_repeat: key.kind == KeyEventKind::Repeat,
                    ..KeyPress::typed(mapped.clone())
                        .with_modifiers(modifiers)
                        .with_position(position)
                }));
                if self.synthesizes_releases {
                    out.push(Event::KeyReleased {
                        key: mapped,
                        modifiers,
                    });
                }
            }
            KeyEventKind::Release => out.push(Event::KeyReleased {
                key: mapped,
                modifiers,
            }),
        }
    }

    fn mouse(&mut self, mouse: MouseEvent, out: &mut Vec<Event>) {
        let (x, y) = cell_to_logical(mouse.column, mouse.row, self.cell_width, self.cell_height);
        self.pointer = (x, y);
        let modifiers = map_modifiers(mouse.modifiers);
        if modifiers != self.modifiers {
            self.modifiers = modifiers;
            out.push(Event::ModifiersChanged { modifiers });
        }
        match mouse.kind {
            MouseEventKind::Moved => out.push(Event::PointerMoved {
                x,
                y,
                source: PointerSource::Mouse,
            }),
            // A drag is a move with a button held; Telar tracks the button itself, so it is just a move.
            MouseEventKind::Drag(_) => out.push(Event::PointerMoved {
                x,
                y,
                source: PointerSource::Mouse,
            }),
            MouseEventKind::Down(button) => {
                // A terminal reports the press at its cell without a preceding move, so a widget that has never seen the pointer would take a click it never highlighted for.
                out.push(Event::PointerMoved {
                    x,
                    y,
                    source: PointerSource::Mouse,
                });
                out.push(Event::PointerPressed {
                    x,
                    y,
                    button: map_button(button),
                    source: PointerSource::Mouse,
                    count: None,
                });
            }
            MouseEventKind::Up(button) => out.push(Event::PointerReleased {
                x,
                y,
                button: map_button(button),
                source: PointerSource::Mouse,
                delivery: Delivery::Direct,
            }),
            MouseEventKind::ScrollUp => out.push(self.scroll(0.0, 1.0)),
            MouseEventKind::ScrollDown => out.push(self.scroll(0.0, -1.0)),
            MouseEventKind::ScrollLeft => out.push(self.scroll(1.0, 0.0)),
            MouseEventKind::ScrollRight => out.push(self.scroll(-1.0, 0.0)),
        }
    }

    fn scroll(&self, x: f32, y: f32) -> Event {
        Event::Scrolled {
            delta: ScrollDelta::Lines { x, y },
            x: self.pointer.0,
            y: self.pointer.1,
            delivery: Delivery::Direct,
        }
    }
}

#[cfg(test)]
#[path = "map.test.rs"]
mod tests;
