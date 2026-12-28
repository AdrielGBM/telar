use std::cell::Cell;
use std::rc::Rc;

use layout_core::LayoutStyle;
use platform_core::{ChordModifiers, ConsumedKeys, Key, KeyboardConvention, ModifiersState};
use renderer_core::RectStyle;

use super::*;
use crate::context::{reset_layout_runtime, set_display};
use crate::focus::{self, FocusKind, Keyboard};
use crate::{LayoutItem, StyledContainer};

fn alt(keys: ConsumedKeys) -> ConsumedKeys {
    keys.chord(ChordModifiers::ALT)
}

fn table(keys: impl Fn() -> ConsumedKeys + 'static) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(50.0).height(20.0),
        |_r| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_any_key(|_key: &Key| false)
    .shortcut_keys(keys)
}

fn fresh() {
    reset_layout_runtime();
    focus::clear();
}

#[test]
fn a_table_s_keys_count_while_its_box_lives_and_follow_its_state() {
    fresh();
    let open = Rc::new(Cell::new(false));
    let shown = open.clone();
    let back = alt(ConsumedKeys::ARROW_LEFT);
    let menu = table(move || match shown.get() {
        true => ConsumedKeys::EMPTY,
        false => back,
    });
    let search = table(|| ConsumedKeys::character('k').chord(ChordModifiers::CTRL));
    assert_eq!(
        shortcut_keys(),
        back | ConsumedKeys::character('k').chord(ChordModifiers::CTRL)
    );
    open.set(true);
    assert_eq!(
        shortcut_keys(),
        ConsumedKeys::character('k').chord(ChordModifiers::CTRL),
        "what a table stands aside for is no longer kept"
    );
    drop(search);
    assert_eq!(
        shortcut_keys(),
        ConsumedKeys::EMPTY,
        "a table gone answers nothing"
    );
    drop(menu);
}

#[test]
fn a_table_out_of_layout_flow_answers_nothing() {
    fresh();
    let hidden = table(|| alt(ConsumedKeys::ARROW_RIGHT));
    set_display(hidden.layout_node(), false);
    assert_eq!(shortcut_keys(), ConsumedKeys::EMPTY);
    set_display(hidden.layout_node(), true);
    assert_eq!(shortcut_keys(), alt(ConsumedKeys::ARROW_RIGHT));
}

#[test]
fn a_focused_field_keeps_what_it_types_from_every_table_but_not_their_commands() {
    fresh();
    let save = ConsumedKeys::character('s').chord(ChordModifiers::META);
    let walk = alt(ConsumedKeys::ARROW_LEFT);
    let find = ConsumedKeys::character('/');
    let view = alt(ConsumedKeys::character('1'));
    let _table = table(move || save | walk | find | view);
    let field = focus::next_id();
    focus::register_as(field, FocusKind::TextEntry);
    focus::request(field);
    for (convention, left) in [
        (KeyboardConvention::Pc, save | walk),
        (KeyboardConvention::Mac, save),
    ] {
        platform_core::set_keyboard_convention(convention);
        assert_eq!(
            shortcut_keys(),
            left,
            "under {convention:?} a slash is typed, Alt with a digit composes a character and a command is no edit; an Alt arrow is one only on a Mac, where it moves by a word"
        );
    }
    focus::unregister(field);
    assert_eq!(shortcut_keys(), save | walk | find | view);
}

#[test]
fn what_a_field_takes_is_exactly_what_it_edits() {
    for (convention, key) in [KeyboardConvention::Mac, KeyboardConvention::Pc]
        .into_iter()
        .flat_map(|convention| platform_core::member_keys().map(move |key| (convention, key)))
    {
        for held in 0..16u8 {
            let modifiers = ModifiersState {
                is_shift: held & 1 != 0,
                is_ctrl: held & 2 != 0,
                is_alt: held & 4 != 0,
                is_meta: held & 8 != 0,
            };
            assert_eq!(
                platform_core::consumes(
                    focus::text_edits(convention),
                    &platform_core::KeyPress::typed(key.clone()).with_modifiers(modifiers),
                    convention
                ),
                focus::edits_text(&key, modifiers, convention),
                "{key:?} with {modifiers:?} under {convention:?}"
            );
        }
    }
}

struct Inside(ConsumedKeys);

impl Keyboard for Inside {
    fn text_entry_focused(&self) -> Option<bool> {
        Some(false)
    }

    fn kept_keys(&self) -> Option<ConsumedKeys> {
        Some(ConsumedKeys::EMPTY)
    }

    fn shortcut_keys(&self) -> Option<ConsumedKeys> {
        Some(self.0)
    }
}

#[test]
fn a_surface_behind_a_focused_stop_adds_what_its_tables_answer() {
    fresh();
    let _outer = table(|| alt(ConsumedKeys::ARROW_LEFT));
    let stop = focus::next_id();
    focus::register_as(stop, FocusKind::Widget);
    let inner = ConsumedKeys::function_key(10).chord(ChordModifiers::SHIFT);
    focus::delegate_keyboard(stop, Rc::new(Inside(inner)));
    assert_eq!(shortcut_keys(), alt(ConsumedKeys::ARROW_LEFT));
    focus::request(stop);
    assert_eq!(shortcut_keys(), alt(ConsumedKeys::ARROW_LEFT) | inner);
    let elsewhere = focus::next_id();
    focus::register_as(elsewhere, FocusKind::Widget);
    focus::request(elsewhere);
    assert_eq!(
        shortcut_keys(),
        alt(ConsumedKeys::ARROW_LEFT),
        "the surface's tables hear keys only while its stop holds the keyboard"
    );
}

#[test]
fn a_named_key_held_with_alt_is_no_edit_but_space_is() {
    let edits = focus::text_edits(KeyboardConvention::Pc);
    assert!(!edits.intersects(alt(ConsumedKeys::ARROWS | ConsumedKeys::EDGES)));
    assert!(edits.contains(alt(ConsumedKeys::SPACE)));
    assert!(edits.contains(ConsumedKeys::ARROWS | ConsumedKeys::character('a')));
    assert!(!edits.intersects(ConsumedKeys::PAGING | ConsumedKeys::function_key(5)));
}
