//! What a hot reload or a prerendered page hands from one program to the next: every keyed signal, and the choices about the application itself, which belong to other crates.

use std::collections::HashMap;

use super::PENDING;
#[cfg(any(feature = "dev", feature = "prerender"))]
use super::REGISTRY;

// Unlike a hot signal, which is consumed passively when its component remounts, this lives in another crate's thread-local and is set during `setup` — which the incoming dylib re-runs before restore — so it must be captured and actively pushed back. Keys are `@telar/`-namespaced to avoid colliding with a user's `[logic]` signal key.
pub(super) const THEME_MODE_KEY: &str = "@telar/theme.mode";
pub(super) const SCHEME_PREFERENCE_KEY: &str = "@telar/theme.scheme";
pub(super) const REDUCED_MOTION_OVERRIDE_KEY: &str = "@telar/motion.reduced";
pub(super) const HIGH_CONTRAST_OVERRIDE_KEY: &str = "@telar/contrast.high";
pub(super) const REGIONAL_OVERRIDE_KEY: &str = "@telar/i18n.regional";
pub(super) const LOCALE_KEY: &str = "@telar/i18n.locale";
/// What the thread's cache of remote data holds that is kept, in a form of its own.
#[cfg(any(feature = "dev", feature = "prerender"))]
pub(super) const REMOTE_KEY: &str = "@telar/remote";

#[cfg(all(feature = "dev", feature = "panels"))]
const PANELS_KEY: &str = "@telar/panels";

/// `snapshot` as JSON, with what the developer panels hold and the remote data that is [kept](remote_core::Keep). Runs inside the outgoing dylib through its `snapshot` entry, while the old tree (and thus its signals) is still alive.
#[cfg(any(feature = "dev", feature = "prerender"))]
pub fn hot_snapshot_json() -> String {
    let mut map = snapshot();
    if let Some(held) = remote_core::engine::write_down() {
        map.insert(REMOTE_KEY.to_string(), held);
    }
    #[cfg(all(feature = "dev", feature = "panels"))]
    if let Some(carried) = crate::panels::registry::carried()
        && let Some(carried) = super::encode(PANELS_KEY, &carried)
    {
        map.insert(PANELS_KEY.to_string(), carried);
    }
    serde_json::to_string(&map).unwrap_or_default()
}

/// Every registered hot signal and every choice about the application itself, by key.
#[cfg(any(feature = "dev", feature = "prerender"))]
pub(crate) fn snapshot() -> HashMap<String, String> {
    let mut map: HashMap<String, String> = REGISTRY.with(|r| {
        let registry = r.borrow();
        let mut map: HashMap<String, String> = registry
            .kept
            .iter()
            .map(|(key, (_, value))| (key.clone(), value.clone()))
            .collect();
        map.extend(
            registry
                .live
                .iter()
                .filter_map(|(key, (_, read))| read().map(|value| (key.clone(), value))),
        );
        map
    });
    if let Some(mode) = theme_core::peek_thread_mode() {
        map.insert(THEME_MODE_KEY.to_string(), mode.name().to_string());
    }
    map.insert(
        SCHEME_PREFERENCE_KEY.to_string(),
        theme_core::peek_scheme_preference().as_str().to_string(),
    );
    // Carried only while set: absent means the outgoing library followed the system, which an incoming one already does.
    if let Some(reduced) = preferences_core::peek_reduced_motion_override() {
        map.insert(REDUCED_MOTION_OVERRIDE_KEY.to_string(), reduced.to_string());
    }
    if let Some(high) = preferences_core::peek_high_contrast_override() {
        map.insert(HIGH_CONTRAST_OVERRIDE_KEY.to_string(), high.to_string());
    }
    let regional = preferences_core::peek_regional_preferences_override();
    if regional != preferences_core::RegionalPreferences::default() {
        map.insert(REGIONAL_OVERRIDE_KEY.to_string(), regional.to_string());
    }
    if let Some(locale) = i18n_core::peek_locale() {
        map.insert(LOCALE_KEY.to_string(), locale.to_string());
    }
    map
}

/// Loads a snapshot produced by the previous dylib. Runs inside the incoming dylib through its `restore` entry, before the new tree mounts.
#[cfg(any(feature = "dev", feature = "prerender"))]
pub fn hot_restore_json(blob: &str) {
    if let Ok(mut map) = serde_json::from_str::<HashMap<String, String>>(blob) {
        if let Some(held) = map.remove(REMOTE_KEY) {
            remote_core::engine::take_up(&held);
        }
        restore(map);
    }
}

/// Loads snapshotted values by key, before the tree that reads them mounts: the previous dylib's, or the ones a prerendered page was written with.
pub(crate) fn restore(map: impl IntoIterator<Item = (String, String)>) {
    let mut map: HashMap<String, String> = map.into_iter().collect();
    // Overrides the default mode this dylib's `setup` just selected, so the user's last selection survives the swap. Removed from the map so it never lingers in `PENDING`.
    if let Some(preference) = map
        .remove(SCHEME_PREFERENCE_KEY)
        .and_then(|word| theme_core::SchemePreference::parse(&word))
    {
        theme_core::set_scheme_preference(preference);
    }
    if let Some(reduced) = map
        .remove(REDUCED_MOTION_OVERRIDE_KEY)
        .and_then(|word| word.parse().ok())
    {
        preferences_core::set_reduced_motion_override(Some(reduced));
    }
    if let Some(high) = map
        .remove(HIGH_CONTRAST_OVERRIDE_KEY)
        .and_then(|word| word.parse().ok())
    {
        preferences_core::set_high_contrast_override(Some(high));
    }
    if let Some(regional) = map
        .remove(REGIONAL_OVERRIDE_KEY)
        .and_then(|words| words.parse().ok())
    {
        preferences_core::set_regional_preferences_override(regional);
    }
    if let Some(locale) = map
        .remove(LOCALE_KEY)
        .and_then(|tag| i18n_core::LocaleTag::parse(&tag).ok())
    {
        i18n_core::set_locale(locale);
    }
    #[cfg(all(feature = "dev", feature = "panels"))]
    if let Some(carried) = map
        .remove(PANELS_KEY)
        .and_then(|bytes| serde_json::from_str::<Vec<u8>>(&bytes).ok())
    {
        crate::panels::registry::go_on_from(&carried);
    }
    if let Some(name) = map.remove(THEME_MODE_KEY) {
        match theme_core::ModeId::registered(&name) {
            Ok(mode) => theme_core::set_mode(&mode),
            Err(error) => tracing::warn!("{error}, so the mode setup chose stays"),
        }
    }
    let map: Vec<_> = map
        .into_iter()
        .filter_map(|(key, value)| {
            Some(match key.strip_prefix(crate::stored::CARRIED_UNDER) {
                Some(kept) => (key.clone(), crate::stored::take_carried(kept, value)?),
                None => (key, value),
            })
        })
        .collect();
    PENDING.with(|p| p.borrow_mut().extend(map));
}
