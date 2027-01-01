use super::*;
use platform_core::KeyPress;

fn mapper() -> Mapper {
    Mapper::new(8.0, 16.0, true)
}

fn events(mapper: &mut Mapper, event: TermEvent) -> Vec<Event> {
    let mut out = Vec::new();
    mapper.map(event, &mut out);
    out
}

#[test]
fn a_resize_is_reported_in_logical_pixels() {
    let out = events(&mut mapper(), TermEvent::Resize(80, 24));
    assert_eq!(
        out,
        vec![Event::WindowResized {
            width: 640,
            height: 384
        }]
    );
}

#[test]
fn a_click_lands_at_the_center_of_its_cell() {
    let out = events(
        &mut mapper(),
        TermEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 3,
            row: 2,
            modifiers: KeyModifiers::NONE,
        }),
    );
    assert!(
        matches!(out[0], Event::PointerMoved { x, y, .. } if x == 28.0 && y == 40.0),
        "a press first moves the pointer to the cell center: {:?}",
        out[0]
    );
    assert!(
        matches!(out[1], Event::PointerPressed { x, y, .. } if x == 28.0 && y == 40.0),
        "and presses there: {:?}",
        out[1]
    );
}

#[test]
fn a_terminal_without_key_releases_gets_synthetic_ones() {
    let mut m = Mapper::new(8.0, 16.0, false);
    let out = events(
        &mut m,
        TermEvent::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE)),
    );
    assert!(
        matches!(out[0], Event::KeyPressed(_)),
        "the reported press comes through: {:?}",
        out[0]
    );
    assert!(
        matches!(out[1], Event::KeyReleased { .. }),
        "and a release is synthesized for it: {:?}",
        out[1]
    );
}

#[test]
fn a_terminal_with_key_releases_gets_only_what_it_reported() {
    let out = events(
        &mut mapper(),
        TermEvent::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE)),
    );
    assert_eq!(out.len(), 1);
    assert!(
        matches!(out[0], Event::KeyPressed(_)),
        "a terminal that reports releases gets no synthetic one: {out:?}"
    );
}

#[test]
fn a_modifier_change_is_announced_once() {
    let mut m = mapper();
    let first = events(
        &mut m,
        TermEvent::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL)),
    );
    assert!(
        matches!(first[0], Event::ModifiersChanged { .. }),
        "the first modifier change is announced: {:?}",
        first[0]
    );
    let second = events(
        &mut m,
        TermEvent::Key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL)),
    );
    assert!(
        !second
            .iter()
            .any(|e| matches!(e, Event::ModifiersChanged { .. })),
        "unchanged modifiers must not be re-announced"
    );
}

/// Only the extended protocol says a key was the keypad's; without it, it is any key that types the same.
#[test]
fn a_key_of_the_keypad_is_what_it_types_and_where_it_was_if_the_terminal_says() {
    use crossterm::event::KeyEventState;
    let enter = Key::Named(NamedKey::Enter);
    let arrow = Key::Named(NamedKey::ArrowUp);
    for (code, key, position) in [
        (
            KeyCode::Char('7'),
            Key::Char('7'),
            Some(KeyPosition::Numpad7),
        ),
        (
            KeyCode::Char('.'),
            Key::Char('.'),
            Some(KeyPosition::NumpadDecimal),
        ),
        (
            KeyCode::Char(','),
            Key::Char(','),
            Some(KeyPosition::NumpadDecimal),
        ),
        (
            KeyCode::Char('+'),
            Key::Char('+'),
            Some(KeyPosition::NumpadAdd),
        ),
        (KeyCode::Enter, enter, Some(KeyPosition::NumpadEnter)),
        (KeyCode::Up, arrow, None),
    ] {
        for (state, position) in [
            (KeyEventState::KEYPAD, position),
            (KeyEventState::NONE, None),
        ] {
            let event = KeyEvent {
                state,
                ..KeyEvent::new(code, KeyModifiers::NONE)
            };
            let pressed = KeyPress::typed(key.clone()).with_position(position);
            assert_eq!(
                events(&mut mapper(), TermEvent::Key(event))[0],
                Event::KeyPressed(pressed)
            );
        }
    }
}

#[test]
fn a_paste_arrives_whole() {
    let out = events(&mut mapper(), TermEvent::Paste("hi there\nagain".into()));
    assert_eq!(
        out,
        [Event::Paste {
            text: "hi there\nagain".into()
        }],
        "one event with the text, not a key per character"
    );
}

#[test]
fn the_space_key_arrives_as_named_space() {
    let out = events(
        &mut mapper(),
        TermEvent::Key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE)),
    );
    assert!(
        matches!(
            out[0],
            Event::KeyPressed(KeyPress {
                key: Key::Named(NamedKey::Space),
                ..
            })
        ),
        "a button or checkbox activates on NamedKey::Space, so the key must arrive as it: {out:?}"
    );
}

#[test]
fn a_scroll_carries_the_last_pointer_position() {
    let mut m = mapper();
    events(
        &mut m,
        TermEvent::Mouse(MouseEvent {
            kind: MouseEventKind::Moved,
            column: 5,
            row: 1,
            modifiers: KeyModifiers::NONE,
        }),
    );
    let out = events(
        &mut m,
        TermEvent::Mouse(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 5,
            row: 1,
            modifiers: KeyModifiers::NONE,
        }),
    );
    assert!(
        matches!(out[0], Event::Scrolled { x, .. } if x == 44.0),
        "a scroll reuses the last pointer position: {:?}",
        out[0]
    );
}

#[test]
fn every_function_key_maps() {
    for n in 1..=24u8 {
        assert!(map_key(KeyCode::F(n)).is_some(), "F{n} did not map");
    }
    assert!(map_key(KeyCode::F(25)).is_none(), "there is no F25 to map");
}

/// The menu key is how a keyboard opens a context menu, so it arrives named rather than dropped.
#[test]
fn the_menu_key_maps() {
    assert_eq!(
        map_key(KeyCode::Menu),
        Some(Key::Named(NamedKey::ContextMenu))
    );
}

#[test]
fn a_terminal_that_loses_the_keyboard_can_still_be_seen() {
    let mut mapper = mapper();
    assert_eq!(
        events(&mut mapper, TermEvent::FocusLost),
        [
            Event::FocusChanged { is_focused: false },
            Event::AppAttentionChanged {
                attention: AppAttention::Visible
            }
        ]
    );
    assert_eq!(
        events(&mut mapper, TermEvent::FocusGained),
        [
            Event::FocusChanged { is_focused: true },
            Event::AppAttentionChanged {
                attention: AppAttention::Focused
            }
        ]
    );
}

#[test]
fn a_key_the_terminal_repeats_says_so_and_the_first_press_does_not() {
    let mut mapper = Mapper::new(8.0, 16.0, true);
    let mut out = Vec::new();
    for kind in [KeyEventKind::Press, KeyEventKind::Repeat] {
        let key = KeyEvent::new_with_kind(KeyCode::Char('a'), KeyModifiers::NONE, kind);
        mapper.map(TermEvent::Key(key), &mut out);
    }
    let a = KeyPress::typed(Key::Char('a'));
    assert_eq!(
        out,
        [
            Event::KeyPressed(a.clone()),
            Event::KeyPressed(a.repeated())
        ]
    );
}

/// A terminal sends Shift+Tab as a key of its own, a back tab, which reaches the app as what was pressed.
#[test]
fn a_back_tab_is_tab_with_shift_held() {
    let back_tab = KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT);
    let out = events(&mut mapper(), TermEvent::Key(back_tab));
    let shift = ModifiersState {
        is_shift: true,
        ..Default::default()
    };
    let press = KeyPress::typed(Key::Named(NamedKey::Tab)).with_modifiers(shift);
    assert_eq!(
        out,
        [
            Event::ModifiersChanged { modifiers: shift },
            Event::KeyPressed(press)
        ]
    );
}
