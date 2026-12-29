use super::carried::*;
use super::*;

#[test]
fn snapshot_and_restore_roundtrip() {
    let a = hot_signal("t::a", 1i32);
    let b = hot_signal("t::b", String::from("hi"));
    a.set(41);
    b.set("hola".to_string());
    let blob = hot_snapshot_json();

    hot_restore_json(&blob);
    let a2 = hot_signal("t::a", 0i32);
    let b2 = hot_signal("t::b", String::new());
    assert_eq!(a2.peek(), 41);
    assert_eq!(b2.peek(), "hola");
}

#[test]
fn a_borrowed_static_string_is_kept_like_an_owned_one() {
    let page = crate::signal_auto!(@key "t6::page", "overview");
    let picked = crate::signal_auto!(@key "t6::picked", Some("small"));
    page.set("settings");
    picked.set(None);
    let blob = hot_snapshot_json();

    hot_restore_json(&blob);
    let page = crate::signal_auto!(@key "t6::page", "overview");
    let picked = crate::signal_auto!(@key "t6::picked", Some("small"));
    assert_eq!(page.peek(), "settings");
    assert_eq!(picked.peek(), None);
}

#[test]
fn missing_or_corrupt_values_fall_back_to_init() {
    hot_restore_json("{\"t2::x\": \"not-an-int\"}");
    let x = hot_signal("t2::x", 7i32);
    assert_eq!(x.peek(), 7);
    let y = hot_signal("t2::y", 3i32);
    assert_eq!(y.peek(), 3);
}

#[test]
fn theme_mode_survives_snapshot_restore() {
    let midnight = theme_core::register_mode("midnight", || {});
    theme_core::set_mode(&midnight);
    let blob = hot_snapshot_json();

    let modern = theme_core::register_mode("modern", || {});
    theme_core::set_mode(&modern);
    hot_restore_json(&blob);
    assert_eq!(theme_core::peek_thread_mode(), Some(midnight));
}

#[test]
fn a_snapshot_naming_a_mode_the_new_library_dropped_keeps_the_mode_setup_chose() {
    let dusk = theme_core::register_mode("dusk", || {});
    theme_core::set_mode(&dusk);
    restore([(THEME_MODE_KEY.to_string(), "renamed-away".to_string())]);
    assert_eq!(theme_core::peek_thread_mode(), Some(dusk));
}

#[test]
fn auto_macro_falls_back_for_non_serde_types() {
    struct NotSerde(i32);
    let plain = crate::signal_auto!(@key "t3::plain", NotSerde(5));
    plain.update(|v| v.0 += 1);
    assert_eq!(plain.with(|v| v.0), 6);

    let kept = crate::signal_auto!(@key "t3::kept", 9i32);
    assert_eq!(kept.peek(), 9);
    assert!(
        hot_snapshot_json().contains("t3::kept"),
        "a non-serde type still reaches the snapshot: {}",
        hot_snapshot_json()
    );
}

#[test]
fn a_chosen_scheme_survives_snapshot_restore() {
    theme_core::set_scheme_preference(theme_core::SchemePreference::Dark);
    let blob = hot_snapshot_json();
    theme_core::set_scheme_preference(theme_core::SchemePreference::System);
    hot_restore_json(&blob);
    assert_eq!(
        theme_core::peek_scheme_preference(),
        theme_core::SchemePreference::Dark
    );
}

#[test]
fn a_reduced_motion_override_survives_snapshot_restore() {
    preferences_core::set_reduced_motion_override(Some(true));
    let blob = hot_snapshot_json();
    preferences_core::set_reduced_motion_override(None);
    hot_restore_json(&blob);
    assert_eq!(preferences_core::peek_reduced_motion_override(), Some(true));
}

#[test]
fn a_high_contrast_override_survives_snapshot_restore() {
    preferences_core::set_high_contrast_override(Some(false));
    let blob = hot_snapshot_json();
    preferences_core::set_high_contrast_override(None);
    hot_restore_json(&blob);
    assert_eq!(preferences_core::peek_high_contrast_override(), Some(false));
    preferences_core::set_high_contrast_override(None);
}

#[test]
fn the_apps_own_regional_preferences_survive_snapshot_restore() {
    let monday: preferences_core::RegionalPreferences = "fw-mon".parse().unwrap();
    preferences_core::set_regional_preferences_override(monday);
    let blob = hot_snapshot_json();
    preferences_core::set_regional_preferences_override(Default::default());
    hot_restore_json(&blob);
    assert_eq!(
        preferences_core::peek_regional_preferences_override(),
        monday
    );
    preferences_core::set_regional_preferences_override(Default::default());
}

#[test]
fn following_the_system_adds_nothing_to_the_snapshot() {
    preferences_core::set_reduced_motion_override(None);
    assert!(!hot_snapshot_json().contains(REDUCED_MOTION_OVERRIDE_KEY));
    preferences_core::set_high_contrast_override(None);
    assert!(!hot_snapshot_json().contains(HIGH_CONTRAST_OVERRIDE_KEY));
    preferences_core::set_regional_preferences_override(Default::default());
    assert!(!hot_snapshot_json().contains(REGIONAL_OVERRIDE_KEY));
}

/// The transpiler swaps `signal(` for this macro and keeps the author's arguments as written, so a formatter's trailing comma has to be as welcome here as in the call it replaced.
#[test]
fn a_trailing_comma_is_accepted_like_the_call_it_replaces() {
    let s = crate::signal_auto!(@key "t4::trailing", 1i32 + 1,);
    assert_eq!(s.peek(), 2);
}

#[test]
fn an_unkeyed_signal_takes_an_expression_starting_with_any_name() {
    let key = 4i32;
    let unkeyed = crate::signal_auto!(key + 1);
    assert_eq!(unkeyed.peek(), 5);
    let typed = crate::signal_auto!(type RwSignal<Option<u8>>, None);
    assert_eq!(typed.peek(), None);
}

/// `None` alone is an `Option<_>`, and the probe settles on serde before the annotation can say what fills it; written in, the type picks the plain signal a non-serde value needs.
#[test]
fn a_named_signal_type_decides_serde_before_the_value_is_probed() {
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum NotSerde {
        A,
    }
    let open: RwSignal<Option<NotSerde>> =
        crate::signal_auto!(@key "t5::open", type RwSignal<Option<NotSerde>>, None);
    open.set(Some(NotSerde::A));
    assert_eq!(open.peek(), Some(NotSerde::A));

    let nested = crate::signal_auto!(
        @key "t5::nested",
        type reactive_core::RwSignal<Vec<(u8, Option<String>)>>,
        Vec::new(),
    );
    assert!(nested.peek().is_empty());
    assert!(hot_snapshot_json().contains("t5::nested"));

    let inferred: RwSignal<u8> = crate::signal_auto!(@key "t5::inferred", type RwSignal<_>, 3);
    assert_eq!(inferred.peek(), 3);
}

/// A plugin's tokens are not carried in the snapshot: they belong to the theme the restored mode re-installs, so they come back with it from the incoming library's own `setup`.
#[test]
fn a_theme_extension_follows_the_restored_mode() {
    #[derive(Clone, Default)]
    struct ChipTokens(f32);

    #[derive(Clone)]
    struct Chipped(f32);
    impl theme_core::ThemeTokens for Chipped {
        fn register_extensions(&self, extensions: &mut theme_core::ThemeExtensions) {
            extensions.insert(ChipTokens(self.0));
        }
    }

    fn setup() -> theme_core::ModeId {
        let midnight =
            theme_core::register_mode("midnight", || theme_core::set_theme(Chipped(12.0)));
        let modern = theme_core::register_mode("modern", || theme_core::set_theme(Chipped(4.0)));
        theme_core::set_mode(&modern);
        midnight
    }

    let midnight = setup();
    theme_core::set_mode(&midnight);
    let blob = hot_snapshot_json();

    setup();
    assert_eq!(theme_core::use_theme_extension::<ChipTokens>().0, 4.0);
    hot_restore_json(&blob);
    assert_eq!(theme_core::use_theme_extension::<ChipTokens>().0, 12.0);
}

#[derive(Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
struct Rooms;

impl remote_core::Fetch for Rooms {
    type Data = Vec<String>;
    type Error = std::convert::Infallible;

    async fn fetch(self) -> Result<Vec<String>, std::convert::Infallible> {
        std::future::pending().await
    }

    fn policy() -> remote_core::Policy<Self> {
        remote_core::Policy::new().keep(remote_core::Keep::named("rooms", 1))
    }
}

#[test]
fn remote_data_that_is_kept_crosses_a_reload_and_is_put_in_no_page() {
    let rooms = || vec![String::from("Kitchen")];
    let blob = std::thread::spawn(move || {
        remote_core::remote_cache().set(Rooms, rooms());
        assert!(!snapshot().contains_key(REMOTE_KEY));
        hot_snapshot_json()
    })
    .join()
    .expect("the outgoing library's thread ends");

    hot_restore_json(&blob);
    let held = remote_core::remote_cache().peek(&Rooms);
    assert_eq!(held.as_deref(), Some(&rooms()));
}

#[cfg(any(feature = "dev", feature = "prerender"))]
mod owned {
    use super::*;

    #[test]
    fn rows_are_freed_with_their_owner() {
        let baseline = reactive_core::live_signal_count();
        let rows: Vec<_> = (0..5)
            .map(|i| {
                let scope = reactive_core::owner_scope();
                let id = scope.id();
                let sig = hot_signal("own::row", i);
                (scope, id, sig)
            })
            .collect();
        assert_eq!(reactive_core::live_signal_count(), baseline + 5);
        for (scope, id, sig) in rows {
            drop(scope);
            reactive_core::dispose_owner(id);
            assert!(!sig.is_alive());
        }
        assert_eq!(reactive_core::live_signal_count(), baseline);
    }

    #[test]
    fn a_disposed_value_survives_a_reload() {
        let scope = reactive_core::owner_scope();
        let id = scope.id();
        let sig = hot_signal("own::kept", 1i32);
        sig.set(42);
        drop(scope);
        reactive_core::dispose_owner(id);
        assert!(!sig.is_alive());

        let blob = hot_snapshot_json();
        hot_restore_json(&blob);
        assert_eq!(hot_signal("own::kept", 0i32).peek(), 42);
    }

    #[test]
    fn the_last_mounted_instance_wins_when_an_older_one_is_freed_later() {
        let older = reactive_core::owner_scope();
        let older_id = older.id();
        let a = hot_signal("own::shared", 0i32);
        drop(older);
        let newer = reactive_core::owner_scope();
        let newer_id = newer.id();
        let b = hot_signal("own::shared", 0i32);
        drop(newer);
        a.set(1);
        b.set(2);
        reactive_core::dispose_owner(newer_id);
        reactive_core::dispose_owner(older_id);

        hot_restore_json(&hot_snapshot_json());
        assert_eq!(hot_signal("own::shared", 0i32).peek(), 2);
    }
}

#[derive(Clone, Default)]
struct WarningLog(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl WarningLog {
    // Process-wide on purpose: a scoped subscriber leaves a callsite another thread registers first cached as never interested.
    fn installed() -> &'static Self {
        static LOG: std::sync::OnceLock<WarningLog> = std::sync::OnceLock::new();
        LOG.get_or_init(|| {
            let log = WarningLog::default();
            tracing::subscriber::set_global_default(log.clone())
                .expect("no other test in this binary installs a subscriber");
            log
        })
    }

    fn about(&self, key: &str) -> Vec<String> {
        let needle = format!("`{key}`");
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|message| message.contains(&needle))
            .cloned()
            .collect()
    }
}

impl tracing::Subscriber for WarningLog {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        struct Message(String);
        impl tracing::field::Visit for Message {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
        }
        let mut message = Message(String::new());
        event.record(&mut message);
        if *event.metadata().level() == tracing::Level::WARN {
            self.0.lock().unwrap().push(message.0);
        }
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}

#[test]
fn an_unserializable_value_warns_once_and_leaves_the_other_keys() {
    let warnings = WarningLog::installed();
    let blob = {
        let ok = hot_signal("t4::ok", 5i32);
        ok.set(6);
        hot_signal(
            "t4::grid",
            HashMap::from([((1i32, 2i32), String::from("v"))]),
        );
        hot_snapshot_json();
        hot_snapshot_json()
    };
    let map: HashMap<String, String> = serde_json::from_str(&blob).unwrap();
    assert_eq!(map.get("t4::ok").map(String::as_str), Some("6"));
    assert!(!map.contains_key("t4::grid"));
    let messages = warnings.about("t4::grid");
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("key must be a string"), "{messages:?}");
    assert!(messages[0].contains("key must be a string"), "{messages:?}");
}

#[test]
fn an_undeserializable_value_warns_once_and_leaves_the_other_keys() {
    let warnings = WarningLog::installed();
    let (bad, bad_again, good) = {
        hot_restore_json("{\"t5::bad\": \"null\", \"t5::good\": \"8\"}");
        let bad = hot_signal("t5::bad", 1.5f64);
        let good = hot_signal("t5::good", 0i32);
        hot_restore_json("{\"t5::bad\": \"null\"}");
        let bad_again = hot_signal("t5::bad", 2.5f64);
        (bad, bad_again, good)
    };
    assert_eq!(bad.peek(), 1.5);
    assert_eq!(bad_again.peek(), 2.5);
    assert_eq!(good.peek(), 8);
    let messages = warnings.about("t5::bad");
    assert_eq!(messages.len(), 1, "{messages:?}");
}

#[test]
fn the_locale_survives_snapshot_restore() {
    i18n_core::set_locale(crate::locale_tag!("es"));
    let blob = hot_snapshot_json();
    i18n_core::set_locale(crate::locale_tag!("en"));
    hot_restore_json(&blob);
    assert_eq!(i18n_core::peek_locale(), Some(crate::locale_tag!("es")));
}
