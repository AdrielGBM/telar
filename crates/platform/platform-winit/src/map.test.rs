use super::*;
use platform_core::{Key, KeyPress, ModifiersState, NamedKey};
use winit::keyboard::SmolStr;

fn character(s: &str) -> WinitKey {
    WinitKey::Character(SmolStr::new(s))
}

fn on_the_keypad(code: KeyCode, types: WinitKey, alone: WinitKey) -> KeyPress {
    let physical = PhysicalKey::Code(code);
    let report = KeyReport::reading(&types, Some(alone), KeyLocation::Numpad, physical);
    pressed_as(KeysDown::default().report(report, ModifiersState::default())).expect("a press")
}

/// winit calls the key without modifiers what it is with Num Lock off.
#[test]
fn a_key_of_the_keypad_is_what_it_types_struck_on_the_keypad() {
    for (code, types, alone, position) in [
        (
            KeyCode::Numpad7,
            "7",
            WinitKey::Named(WinitNamedKey::Home),
            KeyPosition::Numpad7,
        ),
        (
            KeyCode::NumpadAdd,
            "+",
            character("+"),
            KeyPosition::NumpadAdd,
        ),
        (
            KeyCode::NumpadDecimal,
            ".",
            WinitKey::Named(WinitNamedKey::Delete),
            KeyPosition::NumpadDecimal,
        ),
        (
            KeyCode::NumpadDecimal,
            ",",
            WinitKey::Named(WinitNamedKey::Delete),
            KeyPosition::NumpadDecimal,
        ),
    ] {
        let typed = types.chars().next().map(Key::Char);
        let press = on_the_keypad(code, character(types), alone);
        assert_eq!(Some(&press.key), typed.as_ref());
        assert_eq!(press.unmodified, typed, "Num Lock is no modifier");
        assert_eq!(press.position, Some(position));
    }
    let enter = WinitKey::Named(WinitNamedKey::Enter);
    let press = on_the_keypad(KeyCode::NumpadEnter, enter.clone(), enter);
    assert_eq!(press.key, Key::Named(NamedKey::Enter));
    assert_eq!(press.position, Some(KeyPosition::NumpadEnter));
}

/// With Num Lock off the system says the keypad's 1 is `End`, and that is what it types: anything else would take the arrows away from someone navigating with the keypad.
#[test]
fn a_key_of_the_keypad_without_num_lock_stays_what_the_system_calls_it() {
    for (code, named, key) in [
        (KeyCode::Numpad1, WinitNamedKey::End, NamedKey::End),
        (
            KeyCode::Numpad4,
            WinitNamedKey::ArrowLeft,
            NamedKey::ArrowLeft,
        ),
        (KeyCode::Numpad0, WinitNamedKey::Insert, NamedKey::Insert),
        (
            KeyCode::NumpadDecimal,
            WinitNamedKey::Delete,
            NamedKey::Delete,
        ),
    ] {
        let named = WinitKey::Named(named);
        let press = on_the_keypad(code, named.clone(), named);
        assert_eq!(press.key, Key::Named(key));
    }
}

/// Android's key map names these by the character each writes.
#[test]
fn a_key_named_by_the_character_it_writes_is_the_key_it_is() {
    for (written, key) in [
        ("\n", NamedKey::Enter),
        ("\t", NamedKey::Tab),
        (" ", NamedKey::Space),
    ] {
        assert_eq!(map_key(&character(written)), Some(Key::Named(key)));
    }
}

fn map_alone(event: WindowEvent) -> SurfaceIntent {
    map_window_event(
        event,
        &mut (0.0, 0.0),
        &mut 1.0,
        &mut ModifiersState::default(),
        &mut TouchDrag::default(),
        &mut KeysDown::default(),
    )
}

fn mouse(button: WinitMouseButton, state: ElementState) -> WindowEvent {
    WindowEvent::MouseInput {
        device_id: winit::event::DeviceId::dummy(),
        state,
        button,
    }
}

/// A mouse's back button is a request to go back, not a fourth pointer button a widget could arm.
#[test]
fn the_back_button_asks_to_go_back_once_per_press() {
    assert!(matches!(
        map_alone(mouse(WinitMouseButton::Back, ElementState::Pressed)),
        SurfaceIntent::Back
    ));
    assert!(matches!(
        map_alone(mouse(WinitMouseButton::Back, ElementState::Released)),
        SurfaceIntent::Ignore
    ));
    assert!(matches!(
        map_alone(mouse(WinitMouseButton::Left, ElementState::Pressed)),
        SurfaceIntent::Event(Event::PointerPressed { .. })
    ));
}

/// The menu key is how a keyboard opens a context menu, so it arrives named rather than dropped.
#[test]
fn the_menu_key_maps() {
    assert_eq!(
        map_key(&WinitKey::Named(WinitNamedKey::ContextMenu)),
        Some(Key::Named(NamedKey::ContextMenu))
    );
}

/// The key left of the `1`, which some layouts write a `\` on with `AltGr`.
fn backquote(state: ElementState, key: Key) -> KeyReport {
    KeyReport {
        physical: PhysicalKey::Code(KeyCode::Backquote),
        state,
        is_alt_graph: false,
        key: Some(key),
        unmodified: None,
        is_repeat: false,
    }
}

fn pressed_as(intent: SurfaceIntent) -> Option<KeyPress> {
    match intent {
        SurfaceIntent::Event(Event::KeyPressed(press)) => Some(press),
        _ => None,
    }
}

fn released_as(intent: SurfaceIntent) -> Option<Key> {
    match intent {
        SurfaceIntent::Event(Event::KeyReleased { key, .. }) => Some(key),
        _ => None,
    }
}

/// `AltGr` let go before the key it modified: the layout reads the release as the key's plain level, and the release still names the `\` that went down.
#[test]
fn a_release_names_the_key_its_physical_press_produced() {
    let mut keys = KeysDown::default();
    let modifiers = ModifiersState::default();
    assert!(matches!(
        keys.report(backquote(ElementState::Pressed, Key::Char('\\')), modifiers),
        SurfaceIntent::Event(Event::KeyPressed(KeyPress {
            key: Key::Char('\\'),
            ..
        }))
    ));
    let released = keys.report(backquote(ElementState::Released, Key::Char('º')), modifiers);
    assert_eq!(released_as(released), Some(Key::Char('\\')));
}

/// A window that loses the keyboard never hears the releases, so what it remembers as down is forgotten with it.
#[test]
fn losing_focus_forgets_what_was_down() {
    let mut keys = KeysDown::default();
    let modifiers = ModifiersState::default();
    keys.report(backquote(ElementState::Pressed, Key::Char('\\')), modifiers);
    map_window_event(
        WindowEvent::Focused(false),
        &mut (0.0, 0.0),
        &mut 1.0,
        &mut ModifiersState::default(),
        &mut TouchDrag::default(),
        &mut keys,
    );
    let released = keys.report(backquote(ElementState::Released, Key::Char('º')), modifiers);
    assert_eq!(released_as(released), Some(Key::Char('º')));
}

/// What a hidden window drew may never have been shown, so coming back into sight is worth a frame, and going out of it none.
#[test]
fn a_window_back_in_sight_is_owed_a_frame() {
    let occluded = |is_occluded| map_alone(WindowEvent::Occluded(is_occluded));
    assert!(matches!(occluded(false), SurfaceIntent::Uncovered));
    assert!(matches!(occluded(true), SurfaceIntent::Ignore));
}

/// Option+T types `†` on macOS, so the logical key says nothing about which key was held; the key without modifiers is what a shortcut can match.
#[test]
fn a_press_carries_the_key_the_layout_makes_without_modifiers() {
    let mut keys = KeysDown::default();
    let option = ModifiersState {
        is_alt: true,
        ..Default::default()
    };
    let report = KeyReport {
        physical: PhysicalKey::Code(KeyCode::KeyT),
        unmodified: Some(Key::Char('t')),
        ..backquote(ElementState::Pressed, Key::Char('†'))
    };
    let pressed = keys.report(report, option);
    assert!(matches!(
        pressed,
        SurfaceIntent::Event(Event::KeyPressed(KeyPress {
            key: Key::Char('†'),
            unmodified: Some(Key::Char('t')),
            ..
        }))
    ));
}

fn composing(ime: winit::event::Ime) -> Event {
    match map_alone(WindowEvent::Ime(ime)) {
        SurfaceIntent::Event(event) => event,
        _ => panic!("an input method's event is delivered"),
    }
}

#[test]
fn an_input_method_s_events_reach_the_field_in_telar_s_terms() {
    use platform_core::Ime;
    assert_eq!(
        composing(winit::event::Ime::Enabled),
        Event::Ime(Ime::Enabled)
    );
    assert_eq!(
        composing(winit::event::Ime::Preedit("かな".into(), Some((3, 3)))),
        Event::Ime(Ime::Preedit {
            text: "かな".into(),
            cursor: Some(3..3)
        })
    );
    assert_eq!(
        composing(winit::event::Ime::Commit("仮名".into())),
        Event::Ime(Ime::Commit("仮名".into()))
    );
    assert_eq!(
        composing(winit::event::Ime::Disabled),
        Event::Ime(Ime::Disabled)
    );
}

/// winit passes on whatever the input method said; a cursor past the composition or inside a character is held to it, so a field never slices its text off a boundary.
#[test]
fn a_composition_cursor_off_its_text_is_held_to_it() {
    assert_eq!(
        composing(winit::event::Ime::Preedit("か".into(), Some((2, 9)))),
        Event::Ime(platform_core::Ime::Preedit {
            text: "か".into(),
            cursor: Some(0..3)
        })
    );
    assert_eq!(
        composing(winit::event::Ime::Preedit(String::new(), None)),
        Event::Ime(platform_core::Ime::Preedit {
            text: String::new(),
            cursor: None
        })
    );
}

#[test]
fn a_press_says_which_key_it_was_what_it_types_alone_and_whether_it_repeats() {
    let mut keys = KeysDown::default();
    let report = KeyReport {
        physical: PhysicalKey::Code(KeyCode::KeyK),
        unmodified: Some(Key::Char('л')),
        is_repeat: true,
        ..backquote(ElementState::Pressed, Key::Char('Л'))
    };
    let press = pressed_as(keys.report(report, ModifiersState::default())).expect("a press");
    assert_eq!(press.key, Key::Char('Л'));
    assert_eq!(press.unmodified, Some(Key::Char('л')));
    assert_eq!(press.position, Some(KeyPosition::KeyK));
    assert!(press.is_repeat && !press.is_alt_graph);
}

fn alt_graph(state: ElementState) -> KeyReport {
    KeyReport {
        physical: PhysicalKey::Code(KeyCode::AltRight),
        state,
        is_alt_graph: state == ElementState::Pressed,
        key: None,
        unmodified: None,
        is_repeat: false,
    }
}

/// The release is not always read as `AltGr`, so the key it is held with is known by where it is.
#[test]
fn a_key_is_typed_with_alt_graph_from_its_press_to_its_release() {
    let mut keys = KeysDown::default();
    let modifiers = ModifiersState::default();
    let types = |keys: &mut KeysDown| {
        let press = keys.report(backquote(ElementState::Pressed, Key::Char('\\')), modifiers);
        keys.report(
            backquote(ElementState::Released, Key::Char('\\')),
            modifiers,
        );
        pressed_as(press).expect("a press").is_alt_graph
    };
    assert!(!types(&mut keys));
    assert!(matches!(
        keys.report(alt_graph(ElementState::Pressed), modifiers),
        SurfaceIntent::Ignore
    ));
    assert!(types(&mut keys));
    keys.report(alt_graph(ElementState::Released), modifiers);
    assert!(!types(&mut keys));

    keys.report(alt_graph(ElementState::Pressed), modifiers);
    keys.clear();
    assert!(
        !types(&mut keys),
        "a window that lost the keyboard holds nothing"
    );
}

#[test]
fn every_writing_key_has_its_position() {
    let codes = [
        KeyCode::Backquote,
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
        KeyCode::Digit0,
        KeyCode::Minus,
        KeyCode::Equal,
        KeyCode::KeyQ,
        KeyCode::KeyW,
        KeyCode::KeyE,
        KeyCode::KeyR,
        KeyCode::KeyT,
        KeyCode::KeyY,
        KeyCode::KeyU,
        KeyCode::KeyI,
        KeyCode::KeyO,
        KeyCode::KeyP,
        KeyCode::BracketLeft,
        KeyCode::BracketRight,
        KeyCode::Backslash,
        KeyCode::KeyA,
        KeyCode::KeyS,
        KeyCode::KeyD,
        KeyCode::KeyF,
        KeyCode::KeyG,
        KeyCode::KeyH,
        KeyCode::KeyJ,
        KeyCode::KeyK,
        KeyCode::KeyL,
        KeyCode::Semicolon,
        KeyCode::Quote,
        KeyCode::KeyZ,
        KeyCode::KeyX,
        KeyCode::KeyC,
        KeyCode::KeyV,
        KeyCode::KeyB,
        KeyCode::KeyN,
        KeyCode::KeyM,
        KeyCode::Comma,
        KeyCode::Period,
        KeyCode::Slash,
        KeyCode::Numpad0,
        KeyCode::Numpad1,
        KeyCode::Numpad2,
        KeyCode::Numpad3,
        KeyCode::Numpad4,
        KeyCode::Numpad5,
        KeyCode::Numpad6,
        KeyCode::Numpad7,
        KeyCode::Numpad8,
        KeyCode::Numpad9,
        KeyCode::NumpadAdd,
        KeyCode::NumpadSubtract,
        KeyCode::NumpadMultiply,
        KeyCode::NumpadDivide,
        KeyCode::NumpadDecimal,
        KeyCode::NumpadEnter,
    ];
    let positions: Vec<_> = codes
        .into_iter()
        .filter_map(|code| position_of(PhysicalKey::Code(code)))
        .collect();
    assert_eq!(positions, KeyPosition::ALL);
    for code in codes {
        assert_eq!(
            position_of(PhysicalKey::Code(code)),
            KeyPosition::of_dom_code(&format!("{code:?}"))
        );
    }
    assert_eq!(position_of(PhysicalKey::Code(KeyCode::Enter)), None);
}

#[test]
fn a_key_down_twice_was_let_go_in_between() {
    let mut keys = KeysDown::default();
    let modifiers = ModifiersState::default();
    keys.report(backquote(ElementState::Pressed, Key::Char('s')), modifiers);
    let again = keys.report(backquote(ElementState::Pressed, Key::Char('S')), modifiers);
    let SurfaceIntent::Both(Event::KeyReleased { key: lost, .. }, Event::KeyPressed(press)) = again
    else {
        panic!("a release and a press");
    };
    assert_eq!(lost, Key::Char('s'));
    assert_eq!(press.key, Key::Char('S'));
}
