use super::*;
use crate::{HeadingLevel, Link};

#[test]
fn a_set_survives_being_written_down_and_read_back() {
    for keys in [
        ConsumedKeys::EMPTY,
        ConsumedKeys::TAB,
        ConsumedKeys::SCROLLING,
        Role::MultilineTextInput.consumed_keys() | ConsumedKeys::TAB,
        ConsumedKeys::ACTIVATION | ConsumedKeys::ARROW_DOWN,
    ] {
        assert_eq!(ConsumedKeys::from_names(&keys.to_names()), keys);
    }
}

#[test]
fn a_name_the_reader_does_not_know_leaves_the_rest_standing() {
    assert_eq!(
        ConsumedKeys::from_names("space  someday-key enter"),
        ConsumedKeys::ACTIVATION
    );
    assert_eq!(ConsumedKeys::from_names(""), ConsumedKeys::EMPTY);
}

#[test]
fn an_empty_set_is_written_as_nothing() {
    assert_eq!(ConsumedKeys::EMPTY.to_names(), "");
}

#[test]
fn no_role_keeps_tab() {
    let keeping_tab: Vec<Role> = ALL_ROLES
        .into_iter()
        .filter(|role| role.consumed_keys().contains(ConsumedKeys::TAB))
        .collect();
    assert_eq!(keeping_tab, Vec::<Role>::new());
}

#[test]
fn a_pressable_control_keeps_the_keys_that_press_it_and_leaves_scrolling_alone() {
    for role in [Role::Button, Role::CheckBox, Role::Switch] {
        let keys = role.consumed_keys();
        assert_eq!(keys, ConsumedKeys::ACTIVATION, "{role:?}");
        assert!(!keys.intersects(ConsumedKeys::ARROWS | ConsumedKeys::PAGING));
    }
}

#[test]
fn a_menu_row_with_a_tick_or_a_choice_keeps_what_a_plain_one_keeps() {
    for row in [Role::MenuItemCheckBox, Role::MenuItemRadio] {
        assert_eq!(
            row.consumed_keys(),
            Role::MenuItem.consumed_keys(),
            "{row:?}"
        );
    }
}

#[test]
fn a_list_box_and_its_options_keep_what_a_menu_keeps() {
    assert_eq!(Role::ListBox.consumed_keys(), Role::Menu.consumed_keys());
    assert_eq!(Role::Option.consumed_keys(), Role::MenuItem.consumed_keys());
    assert!(
        !Role::ListBox
            .consumed_keys()
            .intersects(ConsumedKeys::HORIZONTAL_ARROWS | ConsumedKeys::TAB)
    );
}

#[test]
fn a_link_leaves_its_keys_to_the_host_that_follows_it() {
    assert_eq!(
        Role::Link(Link::default()).consumed_keys(),
        ConsumedKeys::EMPTY
    );
}

#[test]
fn a_slider_keeps_the_arrows_and_not_space() {
    let keys = Role::Slider.consumed_keys();
    assert!(keys.contains(ConsumedKeys::ARROWS | ConsumedKeys::PAGING | ConsumedKeys::EDGES));
    assert!(!keys.intersects(ConsumedKeys::SPACE | ConsumedKeys::TAB));
}

#[test]
fn only_the_roles_whose_controls_answer_alt_keep_a_chord_of_it() {
    let every =
        ConsumedKeys::SCROLLING | ConsumedKeys::TAB | ConsumedKeys::ENTER | ConsumedKeys::BACKSPACE;
    let with_alt = every.chord(ChordModifiers::ALT);
    let keeping_alt: Vec<Role> = ALL_ROLES
        .into_iter()
        .filter(|role| role.consumed_keys().intersects(with_alt))
        .collect();
    assert_eq!(
        keeping_alt,
        vec![
            Role::Slider,
            Role::ComboBox,
            Role::EditableComboBox,
            Role::Splitter
        ]
    );
    assert_eq!(
        Role::ComboBox
            .consumed_keys()
            .without(Role::Option.consumed_keys()),
        ConsumedKeys::VERTICAL_ARROWS.chord(ChordModifiers::ALT)
    );
}

#[test]
fn a_text_field_keeps_its_caret_keys() {
    let keys = Role::TextInput.consumed_keys();
    assert!(keys.contains(ConsumedKeys::ARROWS | ConsumedKeys::EDGES | ConsumedKeys::SPACE));
    assert!(keys.contains(ConsumedKeys::BACKSPACE));
}

#[test]
fn a_scroller_keeps_what_scrolls() {
    assert_eq!(Role::ScrollArea.consumed_keys(), ConsumedKeys::SCROLLING);
}

#[test]
fn what_is_only_read_keeps_nothing() {
    for role in ALL_ROLES.into_iter().filter(|role| {
        !role.is_control()
            && !matches!(
                role,
                Role::ScrollArea | Role::Tree | Role::Toolbar | Role::Menu | Role::ListBox
            )
    }) {
        assert!(role.consumed_keys().is_empty(), "{role:?}");
    }
}

#[test]
fn every_control_but_a_link_keeps_something() {
    for role in ALL_ROLES
        .into_iter()
        .filter(|role| role.is_control() && role.link().is_none())
    {
        assert!(!role.consumed_keys().is_empty(), "{role:?}");
    }
}

const ALL_ROLES: [Role; 49] = [
    Role::Group,
    Role::Banner,
    Role::Navigation,
    Role::Main,
    Role::Complementary,
    Role::ContentInfo,
    Role::Article,
    Role::Section,
    Role::Form,
    Role::Search,
    Role::FieldGroup,
    Role::Heading(HeadingLevel::One),
    Role::List,
    Role::ListItem,
    Role::ScrollArea,
    Role::Drawing,
    Role::Dialog,
    Role::AlertDialog,
    Role::Button,
    Role::Link(Link {
        destination: None,
        current: false,
    }),
    Role::CheckBox,
    Role::RadioGroup,
    Role::Radio,
    Role::Switch,
    Role::TabList,
    Role::Tab,
    Role::TabPanel,
    Role::Menu,
    Role::MenuItem,
    Role::MenuItemCheckBox,
    Role::MenuItemRadio,
    Role::ListBox,
    Role::Option,
    Role::Slider,
    Role::SpinButton,
    Role::TextInput,
    Role::MultilineTextInput,
    Role::ComboBox,
    Role::EditableComboBox,
    Role::Disclosure,
    Role::ProgressBar,
    Role::Tree,
    Role::TreeItem,
    Role::Toolbar,
    Role::Splitter,
    Role::Status,
    Role::Log,
    Role::Separator,
    Role::Label,
];

#[test]
fn a_group_name_reads_as_every_key_in_it() {
    assert_eq!(
        ConsumedKeys::from_names("arrows enter"),
        ConsumedKeys::ARROWS | ConsumedKeys::ENTER
    );
    assert_eq!(
        ConsumedKeys::named("scrolling"),
        Some(ConsumedKeys::SCROLLING)
    );
    assert_eq!(ConsumedKeys::named("none"), Some(ConsumedKeys::EMPTY));
    assert_eq!(ConsumedKeys::named("sideways"), None);
}

#[test]
fn the_workbench_roles_keep_the_keys_that_walk_them() {
    assert_eq!(Role::Toolbar.consumed_keys(), ConsumedKeys::ARROWS);
    assert_eq!(
        Role::Splitter.consumed_keys(),
        ConsumedKeys::ARROWS
            | ConsumedKeys::EDGES
            | ConsumedKeys::ENTER
            | ConsumedKeys::ARROWS.chord(ChordModifiers::ALT)
            | ConsumedKeys::ARROWS.chord(ChordModifiers::ALT | ChordModifiers::SHIFT)
    );
    for role in [Role::Tree, Role::TreeItem] {
        let keys = role.consumed_keys();
        assert!(
            keys.contains(ConsumedKeys::ARROWS | ConsumedKeys::EDGES | ConsumedKeys::ENTER),
            "{role:?}"
        );
        assert!(!keys.contains(ConsumedKeys::TAB), "{role:?}");
    }
    for role in [Role::Status, Role::Log] {
        assert!(role.consumed_keys().is_empty(), "{role:?}");
    }
}

#[test]
fn a_chord_is_not_its_key() {
    let alt_home = ConsumedKeys::HOME.chord(ChordModifiers::ALT);
    assert!(!alt_home.intersects(ConsumedKeys::HOME));
    assert!(!ConsumedKeys::HOME.intersects(alt_home));
    assert!(!alt_home.intersects(ConsumedKeys::HOME.chord(ChordModifiers::CTRL)));
    assert!(!alt_home.is_empty());
    assert!((ConsumedKeys::EDGES | alt_home).contains(alt_home));
    assert_eq!(
        (ConsumedKeys::HOME | alt_home).without(alt_home),
        ConsumedKeys::HOME
    );
}

#[test]
fn a_chord_of_a_chord_holds_both_modifiers() {
    assert_eq!(
        ConsumedKeys::HOME
            .chord(ChordModifiers::ALT)
            .chord(ChordModifiers::CTRL),
        ConsumedKeys::HOME.chord(ChordModifiers::CTRL | ChordModifiers::ALT)
    );
}

#[test]
fn a_chord_is_written_after_the_modifiers_it_holds() {
    let keys = ConsumedKeys::HOME
        | ConsumedKeys::EDGES.chord(ChordModifiers::ALT)
        | ConsumedKeys::END.chord(ChordModifiers::SHIFT | ChordModifiers::CTRL);
    assert_eq!(keys.to_names(), "home ctrl+shift+end alt+home alt+end");
}

#[test]
fn a_set_with_chords_survives_being_written_down_and_read_back() {
    for keys in [
        ConsumedKeys::VERTICAL_ARROWS.chord(ChordModifiers::ALT)
            | ConsumedKeys::EDGES.chord(ChordModifiers::ALT),
        ConsumedKeys::ENTER | ConsumedKeys::HORIZONTAL_ARROWS.chord(ChordModifiers::ALT),
        ConsumedKeys::TAB.chord(
            ChordModifiers::SHIFT
                | ChordModifiers::CTRL
                | ChordModifiers::ALT
                | ChordModifiers::META,
        ),
    ] {
        assert_eq!(ConsumedKeys::from_names(&keys.to_names()), keys);
    }
}

#[test]
fn a_chord_name_reads_as_its_keys_with_the_modifiers_held() {
    assert_eq!(
        ConsumedKeys::named("alt+home"),
        Some(ConsumedKeys::HOME.chord(ChordModifiers::ALT))
    );
    assert_eq!(
        ConsumedKeys::named("ctrl+alt+vertical-arrows"),
        Some(ConsumedKeys::VERTICAL_ARROWS.chord(ChordModifiers::CTRL | ChordModifiers::ALT))
    );
    for unknown in ["hyper+home", "alt+", "+home", "alt++home", "alt+sideways"] {
        assert_eq!(ConsumedKeys::named(unknown), None, "{unknown}");
    }
}

#[test]
fn a_letter_is_one_key_in_either_case() {
    assert_eq!(ConsumedKeys::character('K'), ConsumedKeys::character('k'));
    assert_ne!(ConsumedKeys::character('k'), ConsumedKeys::character('j'));
    assert!(!ConsumedKeys::character('k').intersects(ConsumedKeys::SCROLLING | ConsumedKeys::TAB));
}

#[test]
fn a_character_no_host_gives_a_command_to_is_no_key() {
    for typed in [' ', 'é', '\n', '€'] {
        assert!(ConsumedKeys::character(typed).is_empty(), "{typed:?}");
    }
    for number in [0, 13] {
        assert!(ConsumedKeys::function_key(number).is_empty(), "f{number}");
    }
}

#[test]
fn every_printable_character_and_function_key_is_a_key_of_its_own() {
    let characters = ('!'..='~').filter(|c| !c.is_ascii_uppercase());
    let keys: Vec<ConsumedKeys> = characters
        .map(ConsumedKeys::character)
        .chain((1..=12).map(ConsumedKeys::function_key))
        .chain([ConsumedKeys::SCROLLING
            | ConsumedKeys::TAB
            | ConsumedKeys::BACKSPACE
            | ConsumedKeys::ENTER])
        .collect();
    for (at, key) in keys.iter().enumerate() {
        assert!(!key.is_empty());
        for other in &keys[at + 1..] {
            assert!(
                !key.intersects(*other),
                "{} and {}",
                key.to_names(),
                other.to_names()
            );
        }
    }
}

#[test]
fn characters_and_function_keys_are_named_as_one_token_each() {
    let keys = ConsumedKeys::character('k')
        | ConsumedKeys::character('1')
        | ConsumedKeys::character('/')
        | ConsumedKeys::character('+')
        | ConsumedKeys::character(',')
        | ConsumedKeys::function_key(5);
    assert_eq!(keys.to_names(), "f5 plus comma slash digit1 k");
    let chords = ConsumedKeys::character('1').chord(ChordModifiers::ALT)
        | ConsumedKeys::character('k').chord(ChordModifiers::CTRL)
        | ConsumedKeys::function_key(10).chord(ChordModifiers::SHIFT);
    assert_eq!(chords.to_names(), "shift+f10 ctrl+k alt+digit1");
}

#[test]
fn every_key_survives_being_written_down_and_read_back_alone_and_as_a_chord() {
    let every = ('!'..='~')
        .map(ConsumedKeys::character)
        .chain((1..=12).map(ConsumedKeys::function_key))
        .fold(
            ConsumedKeys::SCROLLING
                | ConsumedKeys::TAB
                | ConsumedKeys::BACKSPACE
                | ConsumedKeys::ENTER,
            ConsumedKeys::with,
        );
    for keys in [
        every,
        every.chord(ChordModifiers::ALT),
        every.chord(ChordModifiers::CTRL | ChordModifiers::SHIFT),
        every | every.chord(ChordModifiers::META | ChordModifiers::ALT),
    ] {
        assert_eq!(ConsumedKeys::from_names(&keys.to_names()), keys);
    }
}

#[test]
fn a_character_s_name_reads_back_as_the_character() {
    assert_eq!(ConsumedKeys::character_named("k"), Some('k'));
    assert_eq!(ConsumedKeys::character_named("digit0"), Some('0'));
    assert_eq!(ConsumedKeys::character_named("question"), Some('?'));
    for unknown in ["K", "0", "digit", "digitk", "dk", "kk", "home", "f5"] {
        assert_eq!(ConsumedKeys::character_named(unknown), None, "{unknown}");
    }
    assert_eq!(
        ConsumedKeys::named("ctrl+shift+k"),
        Some(ConsumedKeys::character('k').chord(ChordModifiers::CTRL | ChordModifiers::SHIFT))
    );
    assert_eq!(
        ConsumedKeys::named("f12"),
        Some(ConsumedKeys::function_key(12))
    );
    for unknown in ["f0", "f13", "f05", "alt+f"] {
        assert_ne!(
            ConsumedKeys::named(unknown),
            Some(ConsumedKeys::function_key(5)),
            "{unknown}"
        );
    }
    assert_eq!(ConsumedKeys::named("f13"), None);
}

#[test]
fn the_characters_are_every_printable_character_a_set_can_hold() {
    let every = ('!'..='~')
        .map(ConsumedKeys::character)
        .fold(ConsumedKeys::EMPTY, ConsumedKeys::with);
    assert_eq!(ConsumedKeys::CHARACTERS, every);
    assert!(
        !ConsumedKeys::CHARACTERS.intersects(ConsumedKeys::SPACE | ConsumedKeys::function_key(1))
    );
    assert_eq!(
        ConsumedKeys::named("characters"),
        Some(ConsumedKeys::CHARACTERS)
    );
}

#[test]
fn escape_and_delete_are_keys_of_their_own() {
    assert_eq!(
        ConsumedKeys::from_names("escape delete"),
        ConsumedKeys::ESCAPE | ConsumedKeys::DELETE
    );
    assert_eq!(
        (ConsumedKeys::ESCAPE | ConsumedKeys::DELETE.chord(ChordModifiers::CTRL)).to_names(),
        "escape ctrl+delete"
    );
    assert!(!ConsumedKeys::ESCAPE.intersects(ConsumedKeys::DELETE | ConsumedKeys::function_key(1)));
}
