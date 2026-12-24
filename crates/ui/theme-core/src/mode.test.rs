use std::cell::RefCell;

use super::*;
use preferences_core::{SystemPreferences, set_system_preferences};

fn reset() {
    if let Some(previous) = FOLLOW.take() {
        reactive_core::dispose_owner(previous);
    }
    mode().set(None);
    MODES.with(|m| m.borrow_mut().clear());
    MODE_THEMES.with(|t| t.set(HashMap::new()));
    MODE_SCHEMES.with(|s| s.set(HashMap::new()));
    SCHEME_PAIR.with(|p| *p.borrow_mut() = None);
    PREFERENCE.with(|p| p.set(SchemePreference::System));
    set_system_preferences(SystemPreferences::default());
}

fn scheme(color_scheme: Option<ColorScheme>) {
    set_system_preferences(SystemPreferences {
        color_scheme,
        ..SystemPreferences::default()
    });
}

fn named(id: Option<ModeId>) -> Option<String> {
    id.map(|id| id.name().to_string())
}

fn active() -> Option<String> {
    named(peek_thread_mode())
}

fn day_and_night() -> (ModeId, ModeId) {
    (register_mode("day", || {}), register_mode("night", || {}))
}

#[test]
fn set_mode_runs_apply_and_publishes_the_mode() {
    reset();
    let hits = Rc::new(Cell::new(0));
    let h = hits.clone();
    let dark = register_mode("dark", move || h.set(h.get() + 1));
    set_mode(&dark);
    assert_eq!(hits.get(), 1, "apply closure ran once");
    assert_eq!(peek_thread_mode(), Some(dark));
    assert_eq!(active().as_deref(), Some("dark"));
}

#[test]
fn a_registered_mode_is_found_by_its_name_and_an_unknown_one_is_refused_by_name() {
    reset();
    let dark = register_mode("dark", || {});
    assert_eq!(ModeId::registered("dark"), Ok(dark));
    let error = ModeId::registered("drak").unwrap_err();
    assert_eq!(error, UnknownMode("drak".to_string()));
    assert!(error.to_string().contains("`drak`"), "{error}");
}

#[test]
fn re_registering_a_name_hands_out_the_same_mode() {
    reset();
    let first = register_mode("dusk", || {});
    let again = register_mode_theme("dusk", Plain);
    assert_eq!(first, again);
    assert_eq!(registered_modes(), [first]);
}

#[test]
fn follow_system_scheme_drives_mode_from_the_color_scheme() {
    reset();
    let (day, night) = day_and_night();
    follow_system_scheme(&day, &night);
    assert_eq!(
        active().as_deref(),
        Some("day"),
        "nothing active and nothing known opens on the light mode"
    );
    scheme(Some(ColorScheme::Dark));
    assert_eq!(active().as_deref(), Some("night"));
    scheme(Some(ColorScheme::Light));
    assert_eq!(active().as_deref(), Some("day"));
}

#[test]
fn an_unknown_scheme_leaves_an_active_mode_alone() {
    reset();
    let (day, night) = day_and_night();
    set_mode(&register_mode("pastel", || {}));
    follow_system_scheme(&day, &night);
    assert_eq!(active().as_deref(), Some("pastel"));
    scheme(Some(ColorScheme::Dark));
    assert_eq!(active().as_deref(), Some("night"));
    scheme(None);
    assert_eq!(
        active().as_deref(),
        Some("night"),
        "losing the answer is not the user asking for light"
    );
}

#[test]
fn a_manual_mode_wins_until_the_scheme_changes() {
    reset();
    let (day, night) = day_and_night();
    follow_system_scheme(&day, &night);
    set_mode(&register_mode("pastel", || {}));
    scheme(None);
    assert_eq!(active().as_deref(), Some("pastel"));
    scheme(Some(ColorScheme::Dark));
    assert_eq!(active().as_deref(), Some("night"));
}

#[test]
fn re_calling_follow_system_scheme_replaces_the_previous_follower() {
    reset();
    let old_pair = Rc::new(Cell::new(0));
    let counter = old_pair.clone();
    let day = register_mode("day", || {});
    let night = register_mode("night", move || counter.set(counter.get() + 1));
    follow_system_scheme(&day, &night);
    let one_follower = reactive_core::live_effect_count();
    follow_system_scheme(
        &register_mode("light", || {}),
        &register_mode("dark", || {}),
    );
    assert_eq!(
        reactive_core::live_effect_count(),
        one_follower,
        "a leftover follower would keep setting the old pair's modes"
    );
    scheme(Some(ColorScheme::Dark));
    assert_eq!(active().as_deref(), Some("dark"));
    assert_eq!(old_pair.get(), 0);
}

#[test]
fn use_dark_is_false_for_unpaired_third_mode() {
    reset();
    let (day, night) = day_and_night();
    follow_system_scheme(&day, &night);
    set_mode(&register_mode("pastel", || {}));
    assert!(
        !use_dark(),
        "a third mode outside the pair is neither dark nor light"
    );
}

#[test]
fn use_mode_is_reactive() {
    reset();
    let (a, b) = (register_mode("a", || {}), register_mode("b", || {}));
    let seen = Rc::new(RefCell::new(Vec::<Option<String>>::new()));
    let s = seen.clone();
    reactive_core::effect(move || s.borrow_mut().push(named(use_mode())));
    set_mode(&a);
    set_mode(&b);
    let got = seen.borrow().clone();
    assert_eq!(
        got,
        vec![None, Some("a".into()), Some("b".into())],
        "effect re-ran on each mode switch"
    );
}

#[test]
fn a_chosen_scheme_holds_whatever_the_system_does_until_the_app_changes_it() {
    reset();
    let (day, night) = day_and_night();
    follow_system_scheme(&day, &night);
    set_scheme_preference(SchemePreference::Dark);
    assert_eq!(active().as_deref(), Some("night"));
    assert!(use_dark());
    scheme(Some(ColorScheme::Light));
    scheme(Some(ColorScheme::Dark));
    scheme(Some(ColorScheme::Light));
    assert_eq!(
        active().as_deref(),
        Some("night"),
        "the system changing is not the person changing their mind"
    );
    set_scheme_preference(SchemePreference::System);
    assert_eq!(active().as_deref(), Some("day"));
    assert!(!use_dark());
}

#[test]
fn the_resolved_scheme_follows_the_preference_and_takes_an_unknown_system_as_light() {
    reset();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    reactive_core::effect(move || s.borrow_mut().push(use_resolved_scheme()));
    scheme(Some(ColorScheme::Dark));
    set_scheme_preference(SchemePreference::Light);
    set_scheme_preference(SchemePreference::System);
    scheme(None);
    assert_eq!(
        *seen.borrow(),
        [
            ColorScheme::Light,
            ColorScheme::Dark,
            ColorScheme::Light,
            ColorScheme::Dark,
            ColorScheme::Light
        ]
    );
    assert_eq!(
        SchemePreference::parse(SchemePreference::Dark.as_str()),
        Some(SchemePreference::Dark)
    );
}

#[test]
fn the_resolved_scheme_handle_follows_the_preference_and_the_system() {
    reset();
    let handle = ResolvedScheme;
    assert_eq!(handle.get(), ColorScheme::Light);
    scheme(Some(ColorScheme::Dark));
    assert_eq!(handle.get(), ColorScheme::Dark);
    set_scheme_preference(SchemePreference::Light);
    assert_eq!(handle.get(), ColorScheme::Light);
}

#[test]
fn registered_modes_keep_their_registration_order_through_re_registration() {
    reset();
    register_mode("modern", || {});
    let pastel = register_mode_theme("pastel", Plain);
    register_mode("midnight", || {});
    register_mode("modern", || {});
    let names: Vec<String> = registered_modes()
        .iter()
        .map(|id| id.name().to_string())
        .collect();
    assert_eq!(names, ["modern", "pastel", "midnight"]);

    assert!(mode_theme_now(&pastel).is_some());
    register_mode("pastel", || {});
    assert!(
        mode_theme_now(&pastel).is_none(),
        "registered anew without a theme, it lends none"
    );
}

#[derive(Clone)]
struct Plain;
impl ThemeTokens for Plain {}

#[test]
fn a_mode_outside_the_pair_is_dark_once_it_declares_so() {
    reset();
    let (day, night) = day_and_night();
    follow_system_scheme(&day, &night);
    let dusk = register_mode_theme("dusk", Plain);
    let contrast = register_mode("contrast", || {});

    set_mode(&dusk);
    assert!(!use_dark(), "undeclared and unpaired counts as light");
    set_mode_scheme(&dusk, ColorScheme::Dark);
    assert!(use_dark());
    set_mode(&contrast);
    assert!(!use_dark());
    set_mode_scheme(&contrast, ColorScheme::Dark);
    assert!(use_dark());
    set_mode(&day);
    assert!(!use_dark());
}

#[test]
fn a_declared_scheme_beats_the_pair_and_survives_re_registration() {
    reset();
    let (day, night) = day_and_night();
    follow_system_scheme(&day, &night);
    set_mode_scheme(&night, ColorScheme::Light);
    set_mode(&night);
    assert!(!use_dark());
    set_mode_scheme(&night, ColorScheme::Dark);
    register_mode("night", || {});
    assert!(use_dark());
}

#[test]
fn declaring_a_scheme_re_runs_what_reads_the_active_mode() {
    reset();
    let dusk = register_mode("dusk", || {});
    set_mode(&dusk);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    reactive_core::effect(move || log.borrow_mut().push(use_dark()));
    set_mode_scheme(&dusk, ColorScheme::Dark);
    assert_eq!(*seen.borrow(), [false, true]);
}

#[test]
fn the_mode_for_a_scheme_is_the_first_registered_one_declaring_it() {
    reset();
    assert_eq!(scheme_mode(ColorScheme::Light), None);
    register_mode_theme("contrast", Plain);
    let paper = register_mode_theme("paper", Plain);
    let ink = register_mode_theme("ink", Plain);
    let coal = register_mode_theme("coal", Plain);
    set_mode_scheme(&coal, ColorScheme::Dark);
    set_mode_scheme(&ink, ColorScheme::Dark);
    set_mode_scheme(&paper, ColorScheme::Light);
    assert_eq!(scheme_mode(ColorScheme::Light), Some(paper));
    assert_eq!(
        scheme_mode(ColorScheme::Dark),
        Some(ink),
        "registration order decides, not declaration order"
    );
}

#[test]
fn the_follow_system_scheme_pair_stands_for_its_schemes() {
    reset();
    let paper = register_mode("paper", || {});
    let (day, night) = day_and_night();
    set_mode_scheme(&paper, ColorScheme::Light);
    follow_system_scheme(&day, &night);
    assert_eq!(scheme_mode(ColorScheme::Light), Some(day));
    assert_eq!(scheme_mode(ColorScheme::Dark), Some(night));
}

#[test]
fn declaring_a_scheme_re_runs_what_reads_the_mode_for_it() {
    reset();
    let dusk = register_mode("dusk", || {});
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    reactive_core::effect(move || log.borrow_mut().push(named(scheme_mode(ColorScheme::Dark))));
    set_mode_scheme(&dusk, ColorScheme::Dark);
    assert_eq!(*seen.borrow(), [None, Some("dusk".to_string())]);
}
