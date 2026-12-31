use super::*;

#[test]
fn a_chosen_scheme_is_brought_back_and_kept_as_it_changes() {
    services_core::store_preference(SCHEME_KEY, Some("dark"));
    follow_stored_scheme();
    assert_eq!(theme_core::peek_scheme_preference(), SchemePreference::Dark);
    theme_core::set_scheme_preference(SchemePreference::Light);
    assert_eq!(
        services_core::stored_preference(SCHEME_KEY).as_deref(),
        Some("light")
    );
}

// One test, because the store is process-wide and parallel tests on the same key would race.
#[test]
fn a_reduced_motion_override_is_brought_back_and_kept_as_it_changes() {
    services_core::store_preference(REDUCED_MOTION_KEY, Some("sometimes"));
    follow_stored_reduced_motion();
    assert_eq!(
        preferences_core::peek_reduced_motion_override(),
        None,
        "an unreadable word leaves the system in charge"
    );
    assert_eq!(services_core::stored_preference(REDUCED_MOTION_KEY), None);

    services_core::store_preference(REDUCED_MOTION_KEY, Some("true"));
    follow_stored_reduced_motion();
    assert_eq!(preferences_core::peek_reduced_motion_override(), Some(true));
    preferences_core::set_reduced_motion_override(Some(false));
    assert_eq!(
        services_core::stored_preference(REDUCED_MOTION_KEY).as_deref(),
        Some("false")
    );
    preferences_core::set_reduced_motion_override(None);
    assert_eq!(services_core::stored_preference(REDUCED_MOTION_KEY), None);
}

#[test]
fn the_apps_own_regional_preferences_are_brought_back_and_kept_as_they_change() {
    let kept = || services_core::stored_preference(REGIONAL_KEY);
    services_core::store_preference(REGIONAL_KEY, Some("fw-someday"));
    follow_stored_regional_preferences();
    assert_eq!(
        preferences_core::peek_regional_preferences_override(),
        Default::default(),
        "unreadable words leave the system and the locale in charge"
    );
    assert_eq!(kept(), None);

    services_core::store_preference(REGIONAL_KEY, Some("fw-mon"));
    follow_stored_regional_preferences();
    let regional = preferences_core::peek_regional_preferences_override();
    assert_eq!(regional.first_day, Some(preferences_core::FirstDay::Mon));
    preferences_core::set_regional_preferences_override(preferences_core::RegionalPreferences {
        hour_cycle: Some(preferences_core::HourCycle::Clock24),
        ..regional
    });
    assert_eq!(kept().as_deref(), Some("fw-mon-hc-c24"));
    preferences_core::set_regional_preferences_override(Default::default());
    assert_eq!(kept(), None);
}

/// The tree that takes a prerendered page over is built from the keys the page was written with, and the store keeps the person's in the meantime.
#[test]
fn keys_held_back_are_left_in_the_store_until_the_stored_choices_are_brought_back() {
    const KEY: &str = "test.held.keys";
    const KEPT: &str = "edit.save\tMod+Alt+S\n";
    services_core::store_preference(KEY, Some(KEPT));
    hold_back();
    keep_rebound_keys(KEY);
    assert!(ui_core::peek_rebound_keys().is_empty());
    assert_eq!(services_core::stored_preference(KEY).as_deref(), Some(KEPT));

    follow_stored_choices();
    assert_eq!(ui_core::peek_rebound_keys().to_string(), KEPT);
    ui_core::set_rebound_keys(Default::default());
    assert_eq!(services_core::stored_preference(KEY), None);
}

#[test]
fn the_keys_a_person_gave_commands_are_brought_back_and_kept_as_they_change() {
    const KEY: &str = "test.keys";
    const CHARACTERS: &str = "test.keys.characters";
    let kept = || services_core::stored_preference(KEY);
    services_core::store_preference(KEY, Some("edit.save\tMod+K S\nplugin.run\tAlt+R\n"));
    services_core::store_preference(CHARACTERS, Some("false"));
    keep_rebound_keys(KEY);
    let undo: ui_core::AnyCommand = ui_core::EditCommand::Undo.into();
    assert_eq!(
        ui_core::peek_rebound_keys()
            .get("edit.save")
            .map(<[_]>::len),
        Some(1)
    );
    assert!(!ui_core::peek_character_shortcuts());

    ui_core::rebind_command(&undo, Vec::new());
    let text = kept().expect("something is kept");
    assert!(
        text.contains(&*undo.name()) && text.contains("plugin.run"),
        "{text}"
    );
    ui_core::set_rebound_keys(Default::default());
    ui_core::set_character_shortcuts(true);
    assert_eq!(
        (kept(), services_core::stored_preference(CHARACTERS)),
        (None, None)
    );
}
