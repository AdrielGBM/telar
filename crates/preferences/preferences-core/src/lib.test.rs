use std::cell::Cell;
use std::rc::Rc;

use super::*;

fn regional(words: &str) -> RegionalPreferences {
    words.parse().expect("regional preferences")
}

fn dark_spanish() -> SystemPreferences {
    SystemPreferences {
        color_scheme: Some(ColorScheme::Dark),
        reduced_motion: Some(false),
        high_contrast: None,
        locales: vec![
            platform_core::locale_tag!("es-CL"),
            platform_core::locale_tag!("en"),
        ],
        regional: regional("fw-sat-hc-h12"),
        text_scale: TextScale::new(1.5).expect("a scale above zero"),
        today: LocalDate::new(2024, 3, 15),
    }
}

#[test]
fn everything_is_unknown_until_the_platform_speaks() {
    assert_eq!(peek_system_preferences(), SystemPreferences::default());
}

#[test]
fn a_snapshot_round_trips() {
    set_system_preferences(dark_spanish());
    assert_eq!(peek_system_preferences(), dark_spanish());
    assert_eq!(use_system_preferences(), dark_spanish());
    set_system_preferences(SystemPreferences::default());
    assert_eq!(peek_system_preferences(), SystemPreferences::default());
}

fn count_runs(read: impl Fn() + 'static) -> Rc<Cell<u32>> {
    let runs = Rc::new(Cell::new(0));
    let counter = runs.clone();
    reactive_core::effect(move || {
        read();
        counter.set(counter.get() + 1);
    });
    runs
}

#[test]
fn a_reader_of_one_field_ignores_the_others() {
    set_system_preferences(dark_spanish());
    let runs = count_runs(|| {
        use_reduced_motion();
    });
    assert_eq!(runs.get(), 1);

    set_system_preferences(SystemPreferences {
        color_scheme: Some(ColorScheme::Light),
        locales: vec![platform_core::locale_tag!("fr")],
        ..dark_spanish()
    });
    assert_eq!(runs.get(), 1, "neither changed field was read");

    set_system_preferences(SystemPreferences {
        reduced_motion: Some(true),
        ..dark_spanish()
    });
    assert_eq!(runs.get(), 2);
}

#[test]
fn a_reader_of_the_text_scale_follows_it_alone() {
    set_system_preferences(dark_spanish());
    let runs = count_runs(|| {
        use_text_scale();
    });
    set_system_preferences(SystemPreferences {
        color_scheme: Some(ColorScheme::Light),
        ..dark_spanish()
    });
    assert_eq!(runs.get(), 1, "the scheme is not the text scale");

    set_system_preferences(SystemPreferences {
        text_scale: TextScale::new(2.0).expect("a scale above zero"),
        ..dark_spanish()
    });
    assert_eq!(runs.get(), 2);
    assert_eq!(text_scale().get(), 2.0);
}

#[test]
fn a_reader_of_today_follows_the_turn_of_the_day_alone() {
    set_system_preferences(dark_spanish());
    let runs = count_runs(|| {
        use_today();
    });
    set_system_preferences(SystemPreferences {
        reduced_motion: Some(true),
        ..dark_spanish()
    });
    assert_eq!(runs.get(), 1, "reduced motion is not the date");

    let next_day = LocalDate::new(2024, 3, 16);
    set_system_preferences(SystemPreferences {
        today: next_day,
        ..dark_spanish()
    });
    assert_eq!(runs.get(), 2);
    assert_eq!(today(), next_day);
}

#[test]
fn an_identical_snapshot_notifies_nobody() {
    set_system_preferences(dark_spanish());
    let runs = count_runs(|| {
        use_system_preferences();
    });
    set_system_preferences(dark_spanish());
    assert_eq!(runs.get(), 1);
}

#[test]
fn a_whole_snapshot_is_one_notification() {
    set_system_preferences(SystemPreferences::default());
    let runs = count_runs(|| {
        use_system_preferences();
    });
    set_system_preferences(dark_spanish());
    assert_eq!(runs.get(), 2);
    assert_eq!(
        use_preferred_locales(),
        [
            platform_core::locale_tag!("es-CL"),
            platform_core::locale_tag!("en")
        ]
    );
    assert_eq!(use_color_scheme(), Some(ColorScheme::Dark));
    assert_eq!(use_high_contrast(), None);
}

#[test]
fn the_frame_clock_read_answers_without_subscribing() {
    set_system_preferences(SystemPreferences::default());
    let runs = count_runs(|| {
        reduced_motion();
    });
    set_system_preferences(SystemPreferences {
        reduced_motion: Some(true),
        ..SystemPreferences::default()
    });
    assert_eq!(reduced_motion(), Some(true));
    assert_eq!(runs.get(), 1, "a peek must not re-run its caller");
}

fn reduced(system: Option<bool>) -> SystemPreferences {
    SystemPreferences {
        reduced_motion: system,
        ..SystemPreferences::default()
    }
}

#[test]
fn without_an_override_reduced_motion_is_the_systems() {
    set_system_preferences(reduced(Some(true)));
    assert_eq!(peek_reduced_motion_override(), None);
    assert_eq!(use_reduced_motion(), Some(true));
    assert_eq!(reduced_motion(), Some(true));
}

#[test]
fn an_override_wins_over_the_system_until_it_is_cleared() {
    set_system_preferences(reduced(Some(true)));
    set_reduced_motion_override(Some(false));
    assert_eq!(use_reduced_motion(), Some(false));
    assert_eq!(reduced_motion(), Some(false));

    set_system_preferences(reduced(None));
    set_reduced_motion_override(Some(true));
    assert_eq!(
        use_reduced_motion(),
        Some(true),
        "it also answers where the system cannot"
    );

    set_system_preferences(reduced(Some(false)));
    assert_eq!(
        reduced_motion(),
        Some(true),
        "a system change does not undo it"
    );

    set_reduced_motion_override(None);
    assert_eq!(use_reduced_motion(), Some(false));
}

#[test]
fn the_system_snapshot_ignores_the_override() {
    set_system_preferences(reduced(Some(true)));
    set_reduced_motion_override(Some(false));
    assert_eq!(use_system_reduced_motion(), Some(true));
    assert_eq!(peek_system_preferences().reduced_motion, Some(true));
    assert_eq!(use_system_preferences().reduced_motion, Some(true));
}

#[test]
fn a_reader_of_reduced_motion_hears_the_override() {
    set_system_preferences(reduced(Some(false)));
    let runs = count_runs(|| {
        use_reduced_motion();
    });
    set_reduced_motion_override(Some(true));
    assert_eq!(runs.get(), 2);
    set_reduced_motion_override(Some(true));
    assert_eq!(runs.get(), 2, "setting the same override notifies nobody");
}

#[test]
fn a_forced_value_is_not_disturbed_by_the_system() {
    set_reduced_motion_override(Some(true));
    let runs = count_runs(|| {
        use_reduced_motion();
    });
    set_system_preferences(reduced(Some(false)));
    assert_eq!(runs.get(), 1);
}

fn contrast(system: Option<bool>) -> SystemPreferences {
    SystemPreferences {
        high_contrast: system,
        ..SystemPreferences::default()
    }
}

#[test]
fn without_an_override_high_contrast_is_the_systems() {
    set_system_preferences(contrast(Some(true)));
    assert_eq!(peek_high_contrast_override(), None);
    assert_eq!(use_high_contrast(), Some(true));
    assert_eq!(high_contrast(), Some(true));
}

#[test]
fn a_high_contrast_override_wins_over_the_system_until_it_is_cleared() {
    set_system_preferences(contrast(Some(true)));
    set_high_contrast_override(Some(false));
    assert_eq!(use_high_contrast(), Some(false));
    assert_eq!(high_contrast(), Some(false));
    assert_eq!(use_system_high_contrast(), Some(true));
    assert_eq!(use_system_preferences().high_contrast, Some(true));

    set_high_contrast_override(None);
    assert_eq!(use_high_contrast(), Some(true));
}

#[test]
fn a_surface_high_contrast_shadows_the_application_and_the_system() {
    set_system_preferences(contrast(Some(false)));
    set_high_contrast_override(None);
    let surface = HighContrastContext::new();
    surface.with_entered(|| {
        set_surface_high_contrast(Some(true));
        assert_eq!(use_high_contrast(), Some(true));
        assert_eq!(high_contrast(), Some(true));
        assert_eq!(use_surface_high_contrast(), Some(true));
        assert_eq!(peek_high_contrast_override(), None);
    });
    assert_eq!(
        use_high_contrast(),
        Some(false),
        "the ambient world keeps the system's"
    );

    set_high_contrast_override(Some(false));
    surface.with_entered(|| {
        assert_eq!(use_high_contrast(), Some(true), "and the application's");
        set_surface_high_contrast(None);
        assert_eq!(
            use_high_contrast(),
            Some(false),
            "cleared, the surface follows the application again"
        );
    });
    set_high_contrast_override(None);
}

#[test]
fn a_reader_of_high_contrast_hears_every_layer() {
    set_system_preferences(contrast(Some(false)));
    set_high_contrast_override(None);
    let runs = count_runs(|| {
        use_high_contrast();
    });
    set_system_preferences(contrast(Some(true)));
    assert_eq!(runs.get(), 2);
    set_high_contrast_override(Some(false));
    assert_eq!(runs.get(), 3);
    set_high_contrast_override(Some(false));
    assert_eq!(runs.get(), 3, "setting the same override notifies nobody");
    set_high_contrast_override(None);
}

#[test]
fn each_regional_preference_is_the_apps_own_else_the_systems_else_left_to_the_locale() {
    set_system_preferences(dark_spanish());
    assert_eq!(use_regional_preferences(), regional("fw-sat-hc-h12"));

    set_regional_preferences_override(regional("fw-mon-nu-latn"));
    assert_eq!(
        use_regional_preferences(),
        regional("fw-mon-hc-h12-nu-latn")
    );
    assert_eq!(
        use_system_regional_preferences(),
        regional("fw-sat-hc-h12"),
        "the system still says what it said"
    );

    set_system_preferences(SystemPreferences {
        regional: regional("fw-fri-hc-h23"),
        ..dark_spanish()
    });
    assert_eq!(
        use_regional_preferences(),
        regional("fw-mon-hc-h23-nu-latn"),
        "the app's own outlasts the system's change"
    );

    set_regional_preferences_override(RegionalPreferences::default());
    assert_eq!(use_regional_preferences(), regional("fw-fri-hc-h23"));
    set_system_preferences(SystemPreferences::default());
    assert_eq!(use_regional_preferences(), RegionalPreferences::default());
}

#[test]
fn a_reader_of_the_regional_preferences_follows_both_layers_and_nothing_else() {
    set_system_preferences(dark_spanish());
    let runs = count_runs(|| {
        use_regional_preferences();
    });
    set_system_preferences(SystemPreferences {
        reduced_motion: Some(true),
        ..dark_spanish()
    });
    assert_eq!(runs.get(), 1, "reduced motion is not regional");
    set_regional_preferences_override(regional("fw-mon"));
    assert_eq!(runs.get(), 2);
    set_system_preferences(SystemPreferences::default());
    assert_eq!(runs.get(), 3);
    set_regional_preferences_override(RegionalPreferences::default());
}
