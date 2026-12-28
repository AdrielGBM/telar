use super::*;

const BACKSLASH_KEY: u32 = 41;

fn typed(character: char) -> KeyPress {
    KeyPress::typed(Key::Char(character))
}

/// The case that leaves a key held for ever: `AltGr` let go before the key it modified, so the layout reads the release as the key's plain level.
#[test]
fn a_release_names_what_its_press_produced_whatever_the_layout_reads_now() {
    let mut pairing = KeyPairing::default();
    let paired = pairing.press(BACKSLASH_KEY, typed('\\'));
    assert_eq!(paired.lost, None);
    assert_eq!(paired.press, typed('\\'));
    assert_eq!(
        pairing.release(&BACKSLASH_KEY, Some(Key::Char('º'))),
        Some(Key::Char('\\'))
    );
}

/// A layout can read the release as no key at all — a dead key once the modifier is gone — and the press still needs its release.
#[test]
fn a_release_the_layout_cannot_name_still_names_its_press() {
    let mut pairing = KeyPairing::default();
    pairing.press(BACKSLASH_KEY, typed('\\'));
    assert_eq!(pairing.release(&BACKSLASH_KEY, None), Some(Key::Char('\\')));
}

#[test]
fn a_repeat_reports_the_key_its_hold_began_as() {
    let mut pairing = KeyPairing::default();
    pairing.press(BACKSLASH_KEY, typed('\\'));
    let repeated = pairing.press(BACKSLASH_KEY, typed('º').repeated());
    assert_eq!(repeated.lost, None);
    assert_eq!(repeated.press, typed('\\').repeated());
    assert_eq!(
        pairing.release(&BACKSLASH_KEY, Some(Key::Char('º'))),
        Some(Key::Char('\\'))
    );
}

/// A Mac sends no release for a key let go under Command, so the next press of it finds it still down.
#[test]
fn a_press_after_a_release_that_never_came_is_a_press_of_its_own() {
    let mut pairing = KeyPairing::default();
    pairing.press("KeyS", typed('s'));
    let again = pairing.press("KeyS", typed('S'));
    assert_eq!(again.lost, Some(Key::Char('s')));
    assert_eq!(again.press, typed('S'));
    assert_eq!(pairing.release(&"KeyS", None), Some(Key::Char('S')));
}

#[test]
fn every_key_down_is_let_go_at_once_and_only_once() {
    let mut pairing = KeyPairing::default();
    pairing.press("KeyA", typed('a'));
    pairing.press("KeyS", typed('s'));
    pairing.release(&"KeyA", None);
    assert_eq!(pairing.release_all(), [Key::Char('s')]);
    assert_eq!(pairing.release_all(), []);
    assert_eq!(pairing.release(&"KeyS", None), None);
}

#[test]
fn a_release_whose_press_was_never_seen_keeps_the_layouts_reading() {
    let mut pairing = KeyPairing::default();
    assert_eq!(
        pairing.release(&7, Some(Key::Char('a'))),
        Some(Key::Char('a'))
    );
    assert_eq!(pairing.release(&7, None), None);
}

#[test]
fn a_cleared_pairing_has_nothing_down() {
    let mut pairing = KeyPairing::default();
    pairing.press(BACKSLASH_KEY, typed('\\'));
    pairing.clear();
    assert_eq!(
        pairing.release(&BACKSLASH_KEY, Some(Key::Char('º'))),
        Some(Key::Char('º'))
    );
}
