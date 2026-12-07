use super::*;

fn arrows() -> KeyNav {
    KeyNav {
        letter_keys: false,
        horizontal: false,
        grid: false,
        right_to_left: false,
    }
}

fn letter_keys() -> KeyNav {
    KeyNav {
        letter_keys: true,
        horizontal: false,
        grid: false,
        right_to_left: false,
    }
}

const PLAIN: ModifiersState = ModifiersState {
    is_shift: false,
    is_ctrl: false,
    is_alt: false,
    is_meta: false,
};

fn named(key: NamedKey) -> Key {
    Key::Named(key)
}

#[test]
fn a_walking_key_held_with_ctrl_alt_or_meta_is_no_move_and_with_shift_still_is() {
    let row = arrows().horizontal();
    let held = |shift, ctrl, alt, meta| ModifiersState {
        is_shift: shift,
        is_ctrl: ctrl,
        is_alt: alt,
        is_meta: meta,
    };
    for key in [NamedKey::ArrowLeft, NamedKey::ArrowRight, NamedKey::Home] {
        for chord in [
            held(false, true, false, false),
            held(false, false, true, false),
            held(false, false, false, true),
            held(true, false, true, false),
        ] {
            assert_eq!(row.interpret(&named(key.clone()), chord), None, "{key:?}");
        }
    }
    assert_eq!(
        row.interpret(
            &named(NamedKey::ArrowRight),
            held(true, false, false, false)
        ),
        Some(KeyNavMove::Next)
    );
}

fn character(c: char) -> Key {
    Key::Char(c)
}

#[test]
fn the_arrows_always_navigate_and_the_letters_only_do_when_letter_keys_are_on() {
    assert_eq!(
        arrows().interpret(&named(NamedKey::ArrowDown), PLAIN),
        Some(KeyNavMove::Next)
    );
    assert_eq!(
        arrows().interpret(&named(NamedKey::ArrowUp), PLAIN),
        Some(KeyNavMove::Previous)
    );
    assert_eq!(
        arrows().interpret(&named(NamedKey::Enter), PLAIN),
        Some(KeyNavMove::Activate)
    );
    assert_eq!(
        arrows().interpret(&named(NamedKey::Escape), PLAIN),
        Some(KeyNavMove::Cancel)
    );

    assert_eq!(arrows().interpret(&character('j'), PLAIN), None);
    assert_eq!(arrows().interpret(&character('k'), PLAIN), None);
    assert_eq!(arrows().interpret(&character('G'), PLAIN), None);

    assert_eq!(
        letter_keys().interpret(&character('j'), PLAIN),
        Some(KeyNavMove::Next)
    );
    assert_eq!(
        letter_keys().interpret(&character('k'), PLAIN),
        Some(KeyNavMove::Previous)
    );
    assert_eq!(
        letter_keys().interpret(&character('g'), PLAIN),
        Some(KeyNavMove::First)
    );
    assert_eq!(
        letter_keys().interpret(&character('G'), PLAIN),
        Some(KeyNavMove::Last)
    );
    assert_eq!(
        letter_keys().interpret(&character('\u{e}'), PLAIN),
        Some(KeyNavMove::Next),
        "Ctrl-N"
    );
    assert_eq!(
        letter_keys().interpret(&character('\u{10}'), PLAIN),
        Some(KeyNavMove::Previous),
        "Ctrl-P"
    );
    assert_eq!(
        letter_keys().interpret(&character('q'), PLAIN),
        None,
        "an unbound letter is still typing"
    );
}

#[test]
fn a_horizontal_list_reads_the_other_pair_of_arrows() {
    let row = arrows().horizontal();
    assert_eq!(
        row.interpret(&named(NamedKey::ArrowRight), PLAIN),
        Some(KeyNavMove::Next)
    );
    assert_eq!(
        row.interpret(&named(NamedKey::ArrowLeft), PLAIN),
        Some(KeyNavMove::Previous)
    );
    assert_eq!(
        row.interpret(&named(NamedKey::ArrowDown), PLAIN),
        None,
        "down is not along a row, so it stays available to whatever else wants it"
    );
}

#[test]
fn a_right_to_left_row_moves_forward_on_the_left_arrow() {
    let row = arrows().horizontal().reading(Direction::Rtl);
    assert_eq!(
        row.interpret(&named(NamedKey::ArrowLeft), PLAIN),
        Some(KeyNavMove::Next)
    );
    assert_eq!(
        row.interpret(&named(NamedKey::ArrowRight), PLAIN),
        Some(KeyNavMove::Previous)
    );
    assert_eq!(
        row.interpret(&named(NamedKey::Home), PLAIN),
        Some(KeyNavMove::First),
        "Home and End name the ends, not a side"
    );
    let ltr = arrows().horizontal().reading(Direction::Ltr);
    assert_eq!(
        ltr.interpret(&named(NamedKey::ArrowRight), PLAIN),
        Some(KeyNavMove::Next)
    );
}

#[test]
fn a_right_to_left_grid_flips_the_tiles_but_not_the_rows() {
    let grid = arrows().grid().reading(Direction::Rtl);
    assert_eq!(
        grid.interpret(&named(NamedKey::ArrowLeft), PLAIN),
        Some(KeyNavMove::Next)
    );
    assert_eq!(
        grid.interpret(&named(NamedKey::ArrowDown), PLAIN),
        Some(KeyNavMove::NextRow)
    );
}

#[test]
fn a_vertical_list_ignores_the_writing_direction() {
    let list = arrows().reading(Direction::Rtl);
    assert_eq!(
        list.interpret(&named(NamedKey::ArrowDown), PLAIN),
        Some(KeyNavMove::Next)
    );
    assert_eq!(list.interpret(&named(NamedKey::ArrowLeft), PLAIN), None);
}

#[test]
fn the_selection_wraps_at_both_ends_and_survives_a_list_that_shrank() {
    assert_eq!(key_nav_apply(0, 3, KeyNavMove::Next), 1);
    assert_eq!(
        key_nav_apply(2, 3, KeyNavMove::Next),
        0,
        "wraps past the end"
    );
    assert_eq!(
        key_nav_apply(0, 3, KeyNavMove::Previous),
        2,
        "and back past the start"
    );
    assert_eq!(key_nav_apply(1, 3, KeyNavMove::First), 0);
    assert_eq!(key_nav_apply(1, 3, KeyNavMove::Last), 2);
    assert_eq!(
        key_nav_apply(1, 3, KeyNavMove::Activate),
        1,
        "activating moves nothing"
    );

    assert_eq!(
        key_nav_apply(0, 0, KeyNavMove::Next),
        0,
        "an empty list has nowhere to go"
    );
    // Clamped rather than wrapping off a stale index: a launcher's results shrink on every keystroke.
    assert_eq!(key_nav_apply(9, 3, KeyNavMove::Next), 0);
    assert_eq!(key_nav_apply(9, 3, KeyNavMove::Previous), 1);

    // A list is a one-column grid, so a row move is a step and neither caller needs to know which it is.
    assert_eq!(key_nav_apply(0, 3, KeyNavMove::NextRow), 1);
    assert_eq!(key_nav_apply(2, 3, KeyNavMove::PreviousRow), 1);
    assert_eq!(key_nav_apply(2, 3, KeyNavMove::NextRow), 0, "still wraps");
}

#[test]
fn a_grid_uses_both_pairs_of_arrows() {
    let grid = arrows().grid();
    assert_eq!(
        grid.interpret(&named(NamedKey::ArrowRight), PLAIN),
        Some(KeyNavMove::Next)
    );
    assert_eq!(
        grid.interpret(&named(NamedKey::ArrowLeft), PLAIN),
        Some(KeyNavMove::Previous)
    );
    assert_eq!(
        grid.interpret(&named(NamedKey::ArrowDown), PLAIN),
        Some(KeyNavMove::NextRow)
    );
    assert_eq!(
        grid.interpret(&named(NamedKey::ArrowUp), PLAIN),
        Some(KeyNavMove::PreviousRow)
    );
    assert_eq!(
        grid.interpret(&named(NamedKey::Enter), PLAIN),
        Some(KeyNavMove::Activate)
    );

    assert_eq!(grid.interpret(&character('j'), PLAIN), None);
    assert_eq!(grid.interpret(&character('h'), PLAIN), None);

    let keys = letter_keys().grid();
    assert_eq!(
        keys.interpret(&character('j'), PLAIN),
        Some(KeyNavMove::NextRow)
    );
    assert_eq!(
        keys.interpret(&character('k'), PLAIN),
        Some(KeyNavMove::PreviousRow)
    );
    assert_eq!(
        keys.interpret(&character('l'), PLAIN),
        Some(KeyNavMove::Next)
    );
    assert_eq!(
        keys.interpret(&character('h'), PLAIN),
        Some(KeyNavMove::Previous)
    );
}

/// Nine tiles in three columns, plus the awkward case a wallpaper folder always ends in: a partial last row.
#[test]
fn a_row_move_crosses_a_whole_row_and_a_partial_one_is_still_a_row() {
    assert_eq!(key_nav_apply_grid(0, 9, 3, KeyNavMove::NextRow), 3);
    assert_eq!(key_nav_apply_grid(4, 9, 3, KeyNavMove::PreviousRow), 1);
    assert_eq!(
        key_nav_apply_grid(1, 9, 3, KeyNavMove::Next),
        2,
        "along the row, not down it"
    );
    assert_eq!(
        key_nav_apply_grid(7, 9, 3, KeyNavMove::NextRow),
        1,
        "wraps to the same column"
    );
    assert_eq!(
        key_nav_apply_grid(1, 9, 3, KeyNavMove::PreviousRow),
        7,
        "and back to the bottom of it"
    );

    // 0 1 2 / 3 4: down from 2 has no tile of its own below, but there is a row, and landing on 4 beats not moving.
    assert_eq!(key_nav_apply_grid(2, 5, 3, KeyNavMove::NextRow), 4);
    assert_eq!(key_nav_apply_grid(1, 5, 3, KeyNavMove::NextRow), 4);
    assert_eq!(key_nav_apply_grid(0, 5, 3, KeyNavMove::NextRow), 3);
    assert_eq!(key_nav_apply_grid(2, 5, 3, KeyNavMove::PreviousRow), 2);
    assert_eq!(key_nav_apply_grid(1, 5, 3, KeyNavMove::PreviousRow), 4);
    assert_eq!(
        key_nav_apply_grid(4, 5, 3, KeyNavMove::NextRow),
        1,
        "the last row wraps to the first"
    );

    assert_eq!(key_nav_apply_grid(1, 3, 3, KeyNavMove::NextRow), 1);
    assert_eq!(key_nav_apply_grid(1, 3, 3, KeyNavMove::PreviousRow), 1);
    assert_eq!(key_nav_apply_grid(0, 0, 4, KeyNavMove::NextRow), 0);
    assert_eq!(
        key_nav_apply_grid(9, 5, 3, KeyNavMove::NextRow),
        1,
        "a stale index is clamped first"
    );
}
