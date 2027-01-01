use super::*;
use KeyboardConvention::{Mac, Pc};

fn held(text: &str) -> ModifiersState {
    match text {
        "" => ModifiersState::default(),
        text => ModifiersState::parse(text, Pc).expect("modifiers"),
    }
}

fn typed(character: char, modifiers: &str) -> KeyPress {
    KeyPress::typed(Key::Char(character)).with_modifiers(held(modifiers))
}

fn runs(chord: &str, press: &KeyPress, convention: KeyboardConvention) -> bool {
    Chord::parse(chord)
        .expect("a chord")
        .matches(press, convention)
}

fn on_the_keypad(key: Key, modifiers: &str, position: KeyPosition) -> KeyPress {
    KeyPress::typed(key.clone())
        .with_modifiers(held(modifiers))
        .with_unmodified(key)
        .with_position(position)
}

#[test]
fn a_key_of_the_keypad_runs_the_shortcut_of_what_it_types_and_the_one_that_names_it() {
    use KeyPosition::{Digit7, Numpad7, NumpadDecimal, NumpadEnter};
    let seven = Key::Char('7');
    for modifiers in ["", "Ctrl", "Alt", "Ctrl+Shift"] {
        let chord = |key: &str| {
            [modifiers, key]
                .join("+")
                .trim_start_matches('+')
                .to_owned()
        };
        let keypad = on_the_keypad(seven.clone(), modifiers, Numpad7);
        let row = on_the_keypad(seven.clone(), modifiers, Digit7);
        for convention in [Mac, Pc] {
            assert!(runs(&chord("7"), &keypad, convention), "{modifiers}");
            assert!(runs(&chord("Num7"), &keypad, convention), "{modifiers}");
            assert!(runs(&chord("7"), &row, convention), "{modifiers}");
            assert!(!runs(&chord("Num7"), &row, convention), "{modifiers}");
            assert!(!runs(&chord("Num8"), &keypad, convention), "{modifiers}");
        }
        let both = [chord("7"), chord("Num7")].map(|text| (Chord::parse(&text).unwrap(), text));
        assert_eq!(
            keypad.first_match(both, Pc),
            Some(chord("Num7")),
            "the shortcut that names the key is the surer one"
        );
    }
    let enter = on_the_keypad(Key::Named(NamedKey::Enter), "", NumpadEnter);
    assert!(runs("Enter", &enter, Pc) && runs("NumEnter", &enter, Pc));
    let comma = on_the_keypad(Key::Char(','), "Ctrl", NumpadDecimal);
    assert!(runs("Ctrl+NumDecimal", &comma, Pc) && runs("Ctrl+,", &comma, Pc));
}

#[test]
fn a_key_of_the_keypad_with_num_lock_off_is_the_arrow_it_types() {
    let home = on_the_keypad(Key::Named(NamedKey::Home), "", KeyPosition::Numpad7);
    assert!(runs("Home", &home, Pc));
    assert!(!runs("Num7", &home, Pc) && !runs("7", &home, Pc));
    assert_eq!(recorded(&home, Pc).as_deref(), Some("Home"));
}

#[test]
fn a_digit_of_another_script_on_the_keypad_stands_for_its_own() {
    let press = on_the_keypad(Key::Char('٧'), "Ctrl", KeyPosition::Numpad7);
    assert!(runs("Ctrl+7", &press, Pc));
}

/// Shift writes nothing else on the keypad.
#[test]
fn a_mac_hides_no_symbol_on_the_keypad() {
    let press = on_the_keypad(Key::Char('-'), "Meta+Shift", KeyPosition::NumpadSubtract);
    assert!(!runs("Cmd+_", &press, Mac));
    assert!(runs("Cmd+Shift+NumSubtract", &press, Mac));
}

#[test]
fn a_shortcut_recorded_on_the_keypad_names_its_key() {
    for (key, modifiers, position, written) in [
        (Key::Char('7'), "", KeyPosition::Numpad7, "Num7"),
        (Key::Char('+'), "Ctrl", KeyPosition::NumpadAdd, "Mod+NumAdd"),
        (
            Key::Named(NamedKey::Enter),
            "Shift",
            KeyPosition::NumpadEnter,
            "Shift+NumEnter",
        ),
    ] {
        let press = on_the_keypad(key, modifiers, position);
        assert_eq!(recorded(&press, Pc).as_deref(), Some(written));
        assert!(runs(written, &press, Pc));
    }
}

#[test]
fn a_letter_of_another_script_stands_for_the_latin_one_of_its_position() {
    let web = typed('л', "Ctrl").with_position(KeyPosition::KeyK);
    let desktop = typed('л', "Alt")
        .with_unmodified(Key::Char('л'))
        .with_position(KeyPosition::KeyK);
    assert!(runs("Ctrl+K", &web, Pc));
    assert!(runs("Alt+K", &desktop, Pc));
    assert!(runs("Ctrl+Л", &web, Pc), "and for itself");
    let alone = typed('л', "").with_position(KeyPosition::KeyK);
    assert!(runs("K", &alone, Pc), "with nothing held too");
    assert!(
        !runs("Ctrl+K", &typed('л', "Ctrl"), Pc),
        "with no position nothing says which"
    );
}

#[test]
fn a_digit_is_pressed_on_a_row_that_types_it_with_shift_with_shift_or_without() {
    let plain = typed('&', "Alt")
        .with_unmodified(Key::Char('&'))
        .with_position(KeyPosition::Digit1);
    let shifted = typed('1', "Alt+Shift")
        .with_unmodified(Key::Char('&'))
        .with_position(KeyPosition::Digit1);
    assert_eq!(
        (runs("Alt+1", &plain, Pc), runs("Alt+1", &shifted, Pc)),
        (true, true)
    );
}

#[test]
fn a_chord_naming_shift_with_a_digit_is_pressed_where_shift_types_a_symbol() {
    let desktop = typed('!', "Ctrl+Shift").with_unmodified(Key::Char('1'));
    let web = typed('!', "Ctrl+Shift").with_position(KeyPosition::Digit1);
    for press in [desktop, web] {
        assert!(runs("Ctrl+Shift+1", &press, Pc));
        assert!(runs("Ctrl+!", &press, Pc));
        assert!(!runs("Ctrl+1", &press, Pc), "Shift was held and typed no 1");
    }
}

#[test]
fn alt_with_a_symbol_shift_types_runs_the_symbol_and_not_the_key_under_it() {
    let press = typed('?', "Alt+Shift").with_unmodified(Key::Char('/'));
    assert!(runs("Alt+?", &press, Pc));
    assert!(runs("Alt+Shift+/", &press, Pc));
    assert!(!runs("Alt+/", &press, Pc));
}

#[test]
fn a_mac_tells_a_symbol_typed_with_shift_from_the_key_under_it() {
    let bare = typed('/', "Cmd+Shift");
    let desktop = bare
        .clone()
        .with_unmodified(Key::Char('/'))
        .with_position(KeyPosition::Slash);
    let web = bare.clone().with_position(KeyPosition::Slash);
    let composed = typed('¿', "Alt+Shift").with_position(KeyPosition::Slash);
    for press in [bare, desktop, web] {
        assert_eq!(
            (runs("Mod+?", &press, Mac), runs("Mod+/", &press, Mac)),
            (true, false)
        );
    }
    assert_eq!(
        (runs("Alt+?", &composed, Mac), runs("Alt+/", &composed, Mac)),
        (true, false)
    );
}

/// A German Mac prints `-` where a US one prints `/`, so what Shift writes there is not the US `_`.
#[test]
fn a_mac_guesses_no_symbol_on_a_key_that_prints_another_than_in_the_us() {
    let press = typed('-', "Cmd+Shift")
        .with_unmodified(Key::Char('-'))
        .with_position(KeyPosition::Slash);
    assert!(!runs("Mod+_", &press, Mac));
    assert!(!runs("Mod+?", &press, Mac));
    assert!(runs("Mod+Shift+-", &press, Mac));
}

#[test]
fn a_character_option_composed_runs_the_key_it_came_from() {
    let known = typed('†', "Alt").with_unmodified(Key::Char('t'));
    let unknown = typed('≠', "Alt").with_position(KeyPosition::Equal);
    assert!(runs("Alt+T", &known, Mac));
    assert!(runs("Alt+=", &unknown, Mac));
}

#[test]
fn text_typed_with_alt_graph_runs_no_chord_of_the_key_under_it() {
    let at = KeyPress::typed(Key::Char('@'))
        .with_modifiers(held("Ctrl+Alt"))
        .with_unmodified(Key::Char('q'))
        .with_position(KeyPosition::KeyQ)
        .through_alt_graph();
    assert!(!runs("Ctrl+Alt+Q", &at, Pc));
    assert!(!runs("Q", &at, Pc));
    assert!(runs("@", &at, Pc), "it types the symbol a chord may name");
}

#[test]
fn a_key_alt_graph_changes_nothing_of_runs_nothing() {
    let k = typed('k', "")
        .with_unmodified(Key::Char('k'))
        .through_alt_graph();
    assert!(!runs("K", &k, Pc));
    let escape = KeyPress::typed(Key::Named(crate::NamedKey::Escape)).through_alt_graph();
    assert!(
        runs("Escape", &escape, Pc),
        "a named key types nothing to change"
    );
}

#[test]
fn a_ctrl_held_with_alt_graph_is_somebody_s() {
    let press = typed('@', "Ctrl").through_alt_graph();
    assert!(runs("Ctrl+@", &press, Pc));
}

#[test]
fn an_accented_letter_stands_for_the_punctuation_of_its_position_only_in_a_command() {
    let at = |modifiers| typed('ö', modifiers).with_position(KeyPosition::Semicolon);
    assert!(runs("Ctrl+;", &at("Ctrl"), Pc));
    assert!(!runs(";", &at(""), Pc));
}

#[test]
fn a_latin_letter_is_only_ever_itself() {
    for modifiers in ["", "Ctrl", "Alt", "Cmd"] {
        let a = typed('a', modifiers)
            .with_unmodified(Key::Char('a'))
            .with_position(KeyPosition::KeyQ);
        let chord = |key: char| match modifiers {
            "" => key.to_string(),
            held => format!("{held}+{key}"),
        };
        assert!(runs(&chord('A'), &a, Pc));
        assert!(!runs(&chord('Q'), &a, Pc), "a French keyboard's A is no Q");
    }
}

#[test]
fn a_chord_the_key_prints_wins_over_one_it_stands_for_whatever_their_order() {
    let press = typed('/', "Ctrl+Shift")
        .with_unmodified(Key::Char('7'))
        .with_position(KeyPosition::Digit7);
    let chord = |text| Chord::parse(text).expect("a chord");
    let bindings = [
        (chord("Ctrl+Shift+7"), "stands"),
        (chord("Ctrl+/"), "prints"),
    ];
    assert_eq!(press.first_match(bindings.clone(), Pc), Some("prints"));
    assert_eq!(
        press.first_match(bindings.into_iter().take(1), Pc),
        Some("stands")
    );
    assert_eq!(press.first_match([(chord("Ctrl+7"), ())], Pc), None);
}

/// A keyboard layout as far as its writing keys go: what each types alone and with Shift, and what some type with `AltGr`.
struct Layout {
    name: &'static str,
    /// The rows of the [positions](KeyPosition::ALL) that are not the keypad's, in their order.
    alone: &'static str,
    shifted: &'static str,
    alt_graph: &'static [(KeyPosition, char)],
}

const US: Layout = Layout {
    name: "US",
    alone: "`1234567890-=qwertyuiop[]\\asdfghjkl;'zxcvbnm,./",
    shifted: "~!@#$%^&*()_+QWERTYUIOP{}|ASDFGHJKL:\"ZXCVBNM<>?",
    alt_graph: &[],
};

const LAYOUTS: [Layout; 7] = [
    US,
    Layout {
        name: "AZERTY",
        alone: "²&é\"'(-è_çà)=azertyuiop^$*qsdfghjklmùwxcvbn,;:!",
        shifted: "~1234567890°+AZERTYUIOP¨£µQSDFGHJKLM%WXCVBN?./§",
        alt_graph: &[
            (KeyPosition::Digit2, '~'),
            (KeyPosition::Digit3, '#'),
            (KeyPosition::Digit0, '@'),
            (KeyPosition::KeyE, '€'),
        ],
    },
    Layout {
        name: "QWERTZ",
        alone: "^1234567890ß´qwertzuiopü+#asdfghjklöäyxcvbnm,.-",
        shifted: "°!\"§$%&/()=?`QWERTZUIOPÜ*'ASDFGHJKLÖÄYXCVBNM;:_",
        alt_graph: &[
            (KeyPosition::KeyQ, '@'),
            (KeyPosition::KeyE, '€'),
            (KeyPosition::Digit7, '{'),
            (KeyPosition::Digit8, '['),
            (KeyPosition::Minus, '\\'),
        ],
    },
    Layout {
        name: "Dvorak",
        alone: "`1234567890[]',.pyfgcrl/=\\aoeuidhtns-;qjkxbmwvz",
        shifted: "~!@#$%^&*(){}\"<>PYFGCRL?+|AOEUIDHTNS_:QJKXBMWVZ",
        alt_graph: &[],
    },
    Layout {
        name: "Russian",
        alone: "ё1234567890-=йцукенгшщзхъ\\фывапролджэячсмитьбю.",
        shifted: "Ё!\"№;%:?*()_+ЙЦУКЕНГШЩЗХЪ/ФЫВАПРОЛДЖЭЯЧСМИТЬБЮ,",
        alt_graph: &[(KeyPosition::Digit8, '₽')],
    },
    Layout {
        name: "Hebrew",
        alone: ";1234567890-=/'קראטוןםפ][\\שדגכעיחלךף,זסבהנמצתץ.",
        shifted: "~!@#$%^&*)(_+QWERTYUIOP}{|ASDFGHJKL:\"ZXCVBNM><?",
        alt_graph: &[(KeyPosition::Digit4, '₪')],
    },
    Layout {
        name: "Greek",
        alone: "`1234567890-=;ςερτυθιοπ[]\\ασδφγηξκλ΄'ζχψωβνμ,./",
        shifted: "~!@#$%^&*()_+:΅ΕΡΤΥΘΙΟΠ{}|ΑΣΔΦΓΗΞΚΛ¨\"ΖΧΨΩΒΝΜ<>?",
        alt_graph: &[(KeyPosition::KeyE, '€')],
    },
];

/// How much of a press a platform tells.
#[derive(Clone, Copy, Debug)]
enum Told {
    /// The key without modifiers and the position, as a desktop does.
    Everything,
    /// The position alone, as a browser does.
    Position,
}

impl Layout {
    fn presses(&self, modifiers: ModifiersState, told: Told) -> Vec<KeyPress> {
        let written = match modifiers.is_shift {
            true => self.shifted,
            false => self.alone,
        };
        let positions: Vec<&KeyPosition> = KeyPosition::ALL
            .iter()
            .filter(|position| !position.is_keypad())
            .collect();
        assert_eq!(written.chars().count(), positions.len(), "{}", self.name);
        positions
            .into_iter()
            .zip(written.chars())
            .zip(self.alone.chars())
            .map(|((&position, typed), alone)| {
                let press = KeyPress::typed(Key::Char(typed))
                    .with_modifiers(modifiers)
                    .with_position(position);
                match told {
                    Told::Everything => press.with_unmodified(Key::Char(alone)),
                    Told::Position => press,
                }
            })
            .collect()
    }

    fn typed_with_alt_graph(&self, told: Told) -> Vec<KeyPress> {
        let plain = self.presses(ModifiersState::default(), told);
        self.alt_graph
            .iter()
            .flat_map(|&(position, character)| {
                plain
                    .iter()
                    .filter(move |press| press.position == Some(position))
                    .map(move |press| {
                        KeyPress {
                            key: Key::Char(character),
                            ..press.clone()
                        }
                        .with_modifiers(held("Ctrl+Alt"))
                        .through_alt_graph()
                    })
            })
            .collect()
    }
}

/// The chords on a writing key of an application with many of them, single characters, digits, letters and symbols with and without Shift.
const CHORDS: [&str; 23] = [
    "/",
    "?",
    "Mod+K",
    "Mod+/",
    "Mod+Shift+K",
    "Alt+1",
    "Alt+2",
    "Alt+3",
    "Alt+0",
    "Alt+S",
    "Alt+A",
    "Alt+D",
    "Alt+F",
    "Alt+T",
    "Alt+L",
    "Alt+R",
    "Alt+=",
    "Alt+-",
    "Alt+G",
    "Alt+Shift+G",
    "Alt+M",
    "Alt+O",
    "Alt+Shift+R",
];

#[test]
fn every_chord_can_be_pressed_on_every_layout() {
    for layout in LAYOUTS {
        for told in [Told::Everything, Told::Position] {
            for text in CHORDS {
                let chord = Chord::parse(text).expect("a chord");
                let wanted = chord.modifiers(Pc);
                let with_shift = ModifiersState {
                    is_shift: true,
                    ..wanted
                };
                let pressed = [wanted, with_shift]
                    .into_iter()
                    .flat_map(|modifiers| layout.presses(modifiers, told))
                    .any(|press| chord.matches(&press, Pc));
                assert!(pressed, "{text} on {} told {told:?}", layout.name);
            }
        }
    }
}

/// The letter keys of a layout that prints Latin letters keep them, wherever they sit.
#[test]
fn a_letter_chord_runs_on_one_key_of_every_layout() {
    let command = held("Ctrl");
    for layout in LAYOUTS {
        for letter in 'a'..='z' {
            let chord = Chord::new(Key::Char(letter)).with_ctrl();
            let keys: Vec<Key> = layout
                .presses(command, Told::Everything)
                .into_iter()
                .filter(|press| chord.matches(press, Pc))
                .map(|press| press.key)
                .collect();
            let prints_it = layout.alone.contains(letter);
            assert!(keys.len() <= 1, "{letter} on {}: {keys:?}", layout.name);
            if prints_it {
                assert_eq!(keys, [Key::Char(letter)], "{}", layout.name);
            }
        }
    }
}

#[test]
fn typing_on_any_layout_runs_no_chord_but_the_character_typed() {
    for layout in LAYOUTS {
        for told in [Told::Everything, Told::Position] {
            let typed = [ModifiersState::default(), held("Shift")]
                .into_iter()
                .flat_map(|modifiers| layout.presses(modifiers, told))
                .chain(layout.typed_with_alt_graph(told));
            for press in typed {
                for text in CHORDS {
                    let chord = Chord::parse(text).expect("a chord");
                    assert!(
                        !chord.matches(&press, Pc) || *chord.key() == press.key,
                        "{text} ran on {press:?} of {}",
                        layout.name
                    );
                }
            }
        }
    }
}

fn recorded(press: &KeyPress, convention: KeyboardConvention) -> Option<String> {
    press.chord(convention).map(|chord| chord.to_string())
}

#[test]
fn what_is_recorded_of_a_press_runs_on_it_and_reads_back_on_every_layout() {
    for layout in LAYOUTS {
        for told in [Told::Everything, Told::Position] {
            for (modifiers, convention) in
                ModifiersState::every().flat_map(|modifiers| [(modifiers, Pc), (modifiers, Mac)])
            {
                for press in layout.presses(modifiers, told) {
                    let chord = press.chord(convention).expect("a writing key");
                    assert!(
                        chord.matches(&press, convention),
                        "{chord} of {press:?} on {}",
                        layout.name
                    );
                    assert_eq!(chord.to_string().parse(), Ok(chord));
                }
            }
            for press in layout.typed_with_alt_graph(told) {
                assert_eq!(recorded(&press, Pc), None, "{press:?}");
            }
        }
    }
}

#[test]
fn a_press_is_recorded_as_it_would_be_written_for_every_platform() {
    let command = |character, convention: KeyboardConvention| {
        KeyPress::typed(Key::Char(character)).with_modifiers(convention.primary())
    };
    for convention in [Mac, Pc] {
        assert_eq!(
            recorded(&command('s', convention), convention).as_deref(),
            Some("Mod+S")
        );
        let another_script = command('л', convention).with_position(KeyPosition::KeyK);
        assert_eq!(
            recorded(&another_script, convention).as_deref(),
            Some("Mod+K")
        );
    }
    assert_eq!(
        recorded(&typed('s', "Ctrl"), Mac).as_deref(),
        Some("Ctrl+S")
    );
    let digit = typed('!', "Ctrl+Shift").with_unmodified(Key::Char('1'));
    assert_eq!(recorded(&digit, Pc).as_deref(), Some("Mod+Shift+1"));
    assert_eq!(recorded(&typed('?', "Shift"), Pc).as_deref(), Some("?"));
    assert_eq!(
        recorded(&KeyPress::typed(Key::Named(NamedKey::CapsLock)), Pc),
        None
    );
}
