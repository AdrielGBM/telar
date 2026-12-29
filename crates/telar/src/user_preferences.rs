//! What a person chose, kept between runs in the store of the target the app runs on, and the choices Telar keeps for itself.

use std::cell::Cell;
use std::sync::Once;

use telar_protocol::RendererChoice;
use theme_core::SchemePreference;

/// The key the color scheme a person chose is kept under.
pub const SCHEME_KEY: &str = "telar.scheme";

/// The key the locale a person last read the app in is kept under, by an app whose address carries it (see [`follow_location_locale`](crate::follow_location_locale)).
pub const LOCALE_KEY: &str = "telar.locale";

/// The key the app's reduced-motion override is kept under (see [`set_reduced_motion_override`](crate::set_reduced_motion_override)): `true` or `false`, and absent while the app follows the system.
pub const REDUCED_MOTION_KEY: &str = "telar.reduced_motion";

/// The key the app's own regional preferences are kept under (see [`set_regional_preferences_override`](crate::set_regional_preferences_override)), as [`RegionalPreferences`](crate::RegionalPreferences) writes them: `fw-mon-hc-h23`, and absent while the app sets none.
pub const REGIONAL_KEY: &str = "telar.regional";

/// The key the renderer backend a person switched to is kept under, as `RendererChoice::as_str` writes it.
pub const BACKEND_KEY: &str = "telar.backend";

/// The key a command-line or terminal app's history is kept under when it last moved: one entry per line, root-first, each as `LocationFormat::root` writes it, which never leaves a raw line break in one.
pub const HISTORY_KEY: &str = "telar.history";

reactive_core::dropless_thread_local! {
    static FOLLOWING: Cell<bool> = const { Cell::new(false) };
    static KEPT_KEYS: Cell<Option<KeptKeys>> = const { Cell::new(None) };
    static HELD_BACK: Cell<bool> = const { Cell::new(false) };
}

/// The keys of its commands an application said it keeps.
#[derive(Clone, Copy)]
struct KeptKeys {
    under: &'static str,
    is_followed: bool,
}

/// Installs the target's preference store for `app_name`, once per process: a store opened again for a later surface would hold only what its file held when read, and write that back over whatever another thread kept since.
pub(crate) fn install_store(app_name: &str) {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        #[cfg(all(feature = "web-dom", target_arch = "wasm32"))]
        services_core::set_preference_store(std::sync::Arc::new(platform_web::WebStorage::new(
            app_name,
        )));
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = services_core::app_paths::config() {
            services_core::set_preference_store(std::sync::Arc::new(
                services_core::FileStore::open(dir.join("preferences")),
            ));
        }
        #[cfg(not(all(feature = "web-dom", target_arch = "wasm32")))]
        let _ = app_name;
    });
}

pub(crate) fn stored_backend() -> Option<RendererChoice> {
    services_core::stored_preference(BACKEND_KEY).and_then(|word| RendererChoice::parse(&word).ok())
}

pub(crate) fn store_backend(backend: RendererChoice) {
    services_core::store_preference(BACKEND_KEY, Some(backend.as_str()));
}

/// The locale kept under [`LOCALE_KEY`], or `None` where none is kept. One the store holds that is no locale is reported and read as none.
pub(crate) fn stored_locale() -> Option<i18n_core::LocaleTag> {
    let stored = services_core::stored_preference(LOCALE_KEY)?;
    i18n_core::LocaleTag::parse(&stored)
        .inspect_err(|error| {
            tracing::warn!("the locale kept under `{LOCALE_KEY}` is not read: {error}")
        })
        .ok()
}

pub(crate) fn stored_history() -> Vec<String> {
    services_core::stored_preference(HISTORY_KEY)
        .map(|text| text.lines().map(str::to_owned).collect())
        .unwrap_or_default()
}

pub(crate) fn store_history(history: &[String]) {
    let text = history.join("\n");
    services_core::store_preference(HISTORY_KEY, (!history.is_empty()).then_some(text.as_str()));
}

/// Leaves what an application keeps where it is until [`follow_stored_choices`], so the tree that takes a prerendered page over is built from what the page was.
pub(crate) fn hold_back() {
    HELD_BACK.set(true);
    crate::stored::hold_back();
}

/// Restores every choice Telar keeps in the installed store and everything the application [keeps](crate::Stored) there, [the keys of its commands](keep_rebound_keys) included, then keeps each as it changes, once per thread: the choices live in the thread's reactive runtime, and a second follower there would write every change again.
pub(crate) fn follow_stored_choices() {
    if FOLLOWING.replace(true) {
        return;
    }
    follow_stored_scheme();
    follow_stored_reduced_motion();
    follow_stored_regional_preferences();
    HELD_BACK.set(false);
    take_kept_keys();
    crate::stored::take_kept();
}

/// Restores the scheme a person chose, then keeps it as they change it.
pub(crate) fn follow_stored_scheme() {
    if let Some(preference) =
        services_core::stored_preference(SCHEME_KEY).and_then(|word| SchemePreference::parse(&word))
    {
        theme_core::set_scheme_preference(preference);
    }
    let _scope = reactive_core::detached(reactive_core::owner_scope);
    reactive_core::effect(|| {
        let preference = theme_core::use_scheme_preference();
        services_core::store_preference(SCHEME_KEY, Some(preference.as_str()));
    });
}

/// Restores the reduced-motion override a person chose, then keeps it as they change it.
pub(crate) fn follow_stored_reduced_motion() {
    if let Some(reduced) =
        services_core::stored_preference(REDUCED_MOTION_KEY).and_then(|word| word.parse().ok())
    {
        preferences_core::set_reduced_motion_override(Some(reduced));
    }
    let _scope = reactive_core::detached(reactive_core::owner_scope);
    reactive_core::effect(|| {
        let word =
            preferences_core::use_reduced_motion_override().map(|reduced| reduced.to_string());
        services_core::store_preference(REDUCED_MOTION_KEY, word.as_deref());
    });
}

/// Restores the regional preferences the app set for itself, then keeps them as they change. Ones the store holds that cannot be read are reported and read as none.
pub(crate) fn follow_stored_regional_preferences() {
    let stored = services_core::stored_preference(REGIONAL_KEY).and_then(|words| {
        words
            .parse()
            .inspect_err(|error| {
                tracing::warn!("the preferences kept under `{REGIONAL_KEY}` are not read: {error}")
            })
            .ok()
    });
    if let Some(regional) = stored {
        preferences_core::set_regional_preferences_override(regional);
    }
    let _scope = reactive_core::detached(reactive_core::owner_scope);
    reactive_core::effect(|| {
        let words = preferences_core::use_regional_preferences_override().to_string();
        services_core::store_preference(
            REGIONAL_KEY,
            (!words.is_empty()).then_some(words.as_str()),
        );
    });
}

/// Restores the keys a person gave the application's commands ([`rebind_command`](crate::rebind_command)) from what is kept under `key`, and keeps them there as they change, and so whether shortcuts of characters alone run ([`set_character_shortcuts`](crate::set_character_shortcuts)) under `key` followed by `.characters`. Neither is kept while it is as the application declares it.
///
/// An application that lets its keys be changed calls it in its setup block or as it builds, with a key of its own such as `editor.keys`. The keys are one map for the whole of it, so only the first call counts.
pub fn keep_rebound_keys(key: &'static str) {
    if KEPT_KEYS.get().is_some() {
        return;
    }
    KEPT_KEYS.set(Some(KeptKeys {
        under: key,
        is_followed: false,
    }));
    if !HELD_BACK.get() {
        take_kept_keys();
    }
}

/// Takes what the store in force holds for the keys the application said it keeps, again where it said so before that store was installed.
fn take_kept_keys() {
    let Some(kept) = KEPT_KEYS.get() else {
        return;
    };
    restore_rebound_keys(kept.under);
    if !kept.is_followed {
        KEPT_KEYS.set(Some(KeptKeys {
            is_followed: true,
            ..kept
        }));
        follow_rebound_keys(kept.under);
    }
}

fn characters_key(key: &str) -> String {
    format!("{key}.characters")
}

fn restore_rebound_keys(key: &str) {
    if let Some(kept) = services_core::stored_preference(key) {
        ui_core::set_rebound_keys(ui_core::ReboundKeys::parse(&kept));
    }
    if let Some(on) =
        services_core::stored_preference(&characters_key(key)).and_then(|word| word.parse().ok())
    {
        ui_core::set_character_shortcuts(on);
    }
}

fn follow_rebound_keys(key: &'static str) {
    let characters = characters_key(key);
    let _scope = reactive_core::detached(reactive_core::owner_scope);
    reactive_core::effect(move || {
        let keys = ui_core::use_rebound_keys();
        let text = (!keys.is_empty()).then(|| keys.to_string());
        services_core::store_preference(key, text.as_deref());
    });
    reactive_core::effect(move || {
        let word = (!ui_core::use_character_shortcuts()).then_some("false");
        services_core::store_preference(&characters, word);
    });
}

#[cfg(test)]
#[path = "user_preferences.test.rs"]
mod tests;
