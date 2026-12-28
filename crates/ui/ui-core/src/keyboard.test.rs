use super::*;
use platform_core::{KeyPress, KeyboardConvention, NamedKey, set_keyboard_convention};

fn up() -> Key {
    Key::Named(NamedKey::ArrowUp)
}

fn shift() -> ModifiersState {
    ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    }
}

fn fresh() {
    reset();
}

#[test]
fn a_key_stays_held_until_it_is_released() {
    fresh();
    assert!(!key_held(&up()), "nothing is held before any event");
    observe(&Event::KeyPressed(KeyPress::typed(up())));
    assert!(key_held(&up()), "a press holds the key down");
    end_frame();
    assert!(key_held(&up()), "holding outlives the frame it began in");
    observe(&Event::KeyReleased {
        key: up(),
        modifiers: ModifiersState::default(),
    });
    assert!(!key_held(&up()), "and the release lets it go");
}

#[test]
fn a_press_answers_for_one_frame_only() {
    fresh();
    observe(&Event::KeyPressed(KeyPress::typed(up())));
    assert!(key_pressed(&up()), "the frame of the press answers yes");
    end_frame();
    assert!(!key_pressed(&up()), "and the next frame no longer does");
}

/// The OS repeats a held key as further presses. Counting them would fire a once-per-press action forty times a second for a user who simply never let go.
#[test]
fn a_repeated_key_is_not_a_new_press() {
    fresh();
    observe(&Event::KeyPressed(KeyPress::typed(up())));
    end_frame();
    observe(&Event::KeyPressed(KeyPress::typed(up()).repeated()));
    assert!(key_held(&up()), "an auto-repeat leaves the key held");
    assert!(!key_pressed(&up()), "the key never came back up");
}

/// The case the whole module exists for: `Shift` alone maps to no `Key`, so without its own event the state would still read whatever the last typed character carried.
#[test]
fn a_bare_modifier_is_visible_without_any_key_event() {
    fresh();
    assert!(!modifiers().is_shift, "shift is not down to begin with");
    observe(&Event::ModifiersChanged { modifiers: shift() });
    assert!(
        modifiers().is_shift,
        "a modifier-only event still updates the state"
    );
}

/// Losing focus mid-chord is exactly where a reconstructed state goes wrong: the releases never come.
#[test]
fn losing_focus_forgets_what_was_held() {
    fresh();
    observe(&Event::KeyPressed(
        KeyPress::typed(up()).with_modifiers(shift()),
    ));
    assert!(
        key_held(&up()) && modifiers().is_shift,
        "the key and the modifier are both live before focus goes"
    );
    observe(&Event::FocusChanged { is_focused: false });
    assert!(!key_held(&up()), "losing focus releases the key");
    assert!(!modifiers().is_shift, "and clears the modifier with it");
}

/// `AltGr` let go before the key it modified: the layout reads that key's release as its plain level, `º`, and only the physical key pairs it with the `\` its press produced — which is what a backend's [`platform_core::KeyPairing`] is for.
#[test]
fn a_key_typed_through_altgr_comes_up_when_its_physical_key_does() {
    fresh();
    let backslash_key = 41_u32;
    let altgr = ModifiersState {
        is_alt: true,
        ..ModifiersState::default()
    };
    let mut pairing = platform_core::KeyPairing::default();
    observe(&Event::ModifiersChanged { modifiers: altgr });
    observe(&Event::KeyPressed(
        KeyPress::typed(
            pairing
                .press(backslash_key, KeyPress::typed(Key::Char('\\')))
                .press
                .key,
        )
        .with_modifiers(altgr),
    ));
    assert!(key_held(&Key::Char('\\')));

    observe(&Event::ModifiersChanged {
        modifiers: ModifiersState::default(),
    });
    let released = pairing
        .release(&backslash_key, Some(Key::Char('º')))
        .expect("the press was seen");
    observe(&Event::KeyReleased {
        key: released,
        modifiers: ModifiersState::default(),
    });
    assert!(!key_held(&Key::Char('\\')), "the backslash came up");
    assert!(!key_held(&Key::Char('º')), "and nothing else went down");
}

fn press(key: char, unmodified: Option<char>, modifiers: ModifiersState) {
    observe(&Event::KeyPressed(
        KeyPress::typed(Key::Char(key))
            .with_modifiers(modifiers)
            .with_unmodified(unmodified.map(Key::Char)),
    ));
}

fn runs(chord: &str, key: char, unmodified: Option<char>, modifiers: ModifiersState) -> bool {
    press(key, unmodified, modifiers);
    chord_pressed(&Chord::parse(chord).expect("a chord"))
}

fn held(text: &str) -> ModifiersState {
    ModifiersState::parse(text, KeyboardConvention::Pc).expect("modifiers")
}

#[test]
fn a_chord_is_pressed_with_the_primary_modifier_of_the_convention_in_force() {
    fresh();
    set_keyboard_convention(KeyboardConvention::Pc);
    assert!(runs("Mod+Z", 'z', None, held("Ctrl")));
    assert!(!runs("Mod+Z", 'z', None, held("Cmd")));
    set_keyboard_convention(KeyboardConvention::Mac);
    assert!(runs("Mod+Z", 'z', None, held("Cmd")));
    assert!(!runs("Mod+Z", 'z', None, held("Ctrl")));
}

#[test]
fn a_chord_is_matched_on_everything_the_press_being_dispatched_says() {
    fresh();
    assert!(runs("Alt+T", '†', Some('t'), held("Alt")));
    assert!(!runs("Alt+T", 'œ', Some('q'), held("Alt")));
    assert!(runs("?", '?', Some('/'), shift()));
}

#[test]
fn no_chord_is_pressed_once_the_press_is_over() {
    fresh();
    let t = Chord::parse("T").expect("a chord");
    press('t', None, ModifiersState::default());
    assert!(chord_pressed(&t));
    observe(&Event::KeyReleased {
        key: Key::Char('t'),
        modifiers: ModifiersState::default(),
    });
    assert!(!chord_pressed(&t), "the event heard now is a release");
    press('t', None, ModifiersState::default());
    end_frame();
    assert!(!chord_pressed(&t), "and nothing is, between frames");
}

/// A Mac sends no release for a key let go under Command: the next press of it lets go of what it was, so nothing stays held.
#[test]
fn a_key_whose_release_never_came_is_let_go_by_its_next_press() {
    fresh();
    let mut pairing = platform_core::KeyPairing::default();
    let mut press = |key| {
        let paired = pairing.press("KeyS", KeyPress::typed(Key::Char(key)));
        if let Some(key) = paired.lost {
            observe(&Event::KeyReleased {
                key,
                modifiers: ModifiersState::default(),
            });
        }
        observe(&Event::KeyPressed(paired.press));
    };
    press('s');
    press('S');
    assert!(!key_held(&Key::Char('s')));
    assert!(key_held(&Key::Char('S')));
}
