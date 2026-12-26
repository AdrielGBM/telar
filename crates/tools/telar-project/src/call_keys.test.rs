use super::*;

#[test]
fn every_key_a_call_keeps_says_what_it_does() {
    for key in [
        A11Y_LABEL,
        LANG,
        A11Y,
        ROLE,
        AUTOFOCUS,
        TRACK_NODE_ID,
        SLOT,
        WITH,
        FORMER_LANG,
    ]
    .into_iter()
    .chain(STATE_STYLE_KEYS.iter().copied())
    .chain(FORMER_PLACEMENT_KEYS.iter().map(|(former, _)| *former))
    {
        assert!(kept_by_the_call(key).is_some(), "`{key}`");
    }
}

/// A placement key's former name is kept by the call only to be refused: it places nothing, and it points to a key that does.
#[test]
fn a_former_placement_key_points_to_one_that_places() {
    for (former, now) in FORMER_PLACEMENT_KEYS {
        assert!(!PLACEMENT_KEYS.contains(former), "`{former}` still places");
        assert!(PLACEMENT_KEYS.contains(now), "`{former}` points to `{now}`");
        assert_eq!(former_placement_key(former), Some(*now));
    }
}

#[test]
fn a_part_style_and_an_ordinary_prop_reach_the_component() {
    for key in ["label", "header_style", "style", "size", "language"] {
        assert!(kept_by_the_call(key).is_none(), "`{key}`");
    }
}

/// A call places the item a component returns with these, so no prop could take one.
#[test]
fn a_call_keeps_the_keys_that_place_the_item() {
    for key in [
        "width",
        "grow",
        "align_self",
        "margin_top",
        "inset_start",
        "shown",
    ] {
        assert!(kept_by_the_call(key).is_some(), "{key}");
    }
    for key in ["pad", "gap", "align", "wrap"] {
        assert!(
            kept_by_the_call(key).is_none(),
            "`{key}` is how the component lays out what it holds, its own"
        );
    }
}
