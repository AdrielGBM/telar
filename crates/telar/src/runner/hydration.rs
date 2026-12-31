//! Starting from a page that was prerendered: the first tree is built from the inputs the page was written from, so it opens the same layout nodes and the document renderer can take the page over element by element. What the browser really reports follows as an ordinary update.
//!
//! The state is the [`STATE_ELEMENT_ID`] script `cargo telar build --prerender` writes (`telar_protocol::PrerenderState`). The browser reads it (`platform_web::served_state`) without the packaging crate or a JSON parser of the app's own; `hydration.test.rs` holds the packager to the format it reads.

use platform_core::{AppAttention, Connection, PointerHover, SystemPreferences};
use telar_protocol::{STATE_ELEMENT_ID, STATE_VERSION};

/// How many rounds of instant motion the first tree is given to reach the frame the page was written from, for an animation that starts another as it ends.
const SETTLE_ROUNDS: usize = 8;

/// Whether the pointer can hover, as a prerendered page is written and the first tree that takes it over is built: the page is served to every browser, and the one that takes it over reports its own from then on.
pub(crate) const PAGE_POINTER_HOVER: PointerHover = PointerHover::Available;

/// Who looks at a prerendered page, as it is written and as the first tree that takes it over is built: whoever it is served to.
pub(crate) const PAGE_ATTENTION: AppAttention = AppAttention::Focused;

/// Whether a prerendered page has a network, likewise: whoever is served it does.
pub(crate) const PAGE_CONNECTION: Connection = Connection::Online;

/// What a prerendered page was built from, as the first tree is built from it.
#[cfg_attr(
    not(all(feature = "web-dom", target_arch = "wasm32")),
    allow(dead_code)
)]
pub(crate) struct Hydration {
    /// The system preferences the page assumed.
    pub(crate) preferences: SystemPreferences,
    /// The surface size the page was laid out at, in CSS pixels.
    pub(crate) surface: (u32, u32),
    locale: Option<i18n_core::LocaleTag>,
    signals: Vec<(String, String)>,
    /// What the platform reports before the tree is built, held back until it has been built from what the page assumed.
    pub(crate) reported: Option<SystemPreferences>,
    /// Whether the pointer can hover as the platform reports it before the tree is built, held back likewise.
    pub(crate) reported_pointer_hover: Option<PointerHover>,
    /// Who is looking at the application as the platform reports it before the tree is built, held back likewise.
    pub(crate) reported_attention: Option<AppAttention>,
    /// Whether there is a network as the platform reports it before the tree is built, held back likewise.
    pub(crate) reported_connection: Option<Connection>,
}

/// Whether the document was served with the state of a prerendered page, which whatever draws the app may still leave aside.
#[cfg(all(feature = "web-dom", target_arch = "wasm32"))]
pub(super) fn is_page_served() -> bool {
    platform_web::served_state(STATE_ELEMENT_ID).is_some()
}

#[cfg_attr(
    not(all(feature = "web-dom", target_arch = "wasm32")),
    allow(dead_code)
)]
impl Hydration {
    /// The inputs of the prerendered page the document was served with, when it carries a state this client reads.
    #[cfg(all(feature = "web-dom", target_arch = "wasm32"))]
    pub(crate) fn served() -> Option<Self> {
        let state = platform_web::served_state(STATE_ELEMENT_ID)?;
        Self::new(
            state.version,
            state.preferences,
            state.surface,
            state.locale,
            state.signals,
        )
    }

    /// The inputs a page's state names, or `None` for one written in another format.
    pub(crate) fn new(
        version: u32,
        preferences: SystemPreferences,
        surface: (u32, u32),
        locale: Option<i18n_core::LocaleTag>,
        signals: Vec<(String, String)>,
    ) -> Option<Self> {
        if version != STATE_VERSION {
            tracing::warn!(
                "the page's {STATE_ELEMENT_ID} is version {version}, and this client reads {STATE_VERSION}, so it is built anew"
            );
            return None;
        }
        Some(Self {
            preferences,
            surface,
            locale,
            signals,
            reported: None,
            reported_pointer_hover: None,
            reported_attention: None,
            reported_connection: None,
        })
    }

    /// Puts the page's locale, keyed signals and remote data in place, ahead of the tree that reads them.
    pub(crate) fn restore(&self) {
        if let Some(locale) = &self.locale {
            i18n_core::set_locale(locale.clone());
        }
        #[cfg(any(
            feature = "dev",
            feature = "prerender",
            all(feature = "web-dom", target_arch = "wasm32")
        ))]
        {
            let (held, signals): (Vec<_>, Vec<_>) = self
                .signals
                .iter()
                .cloned()
                .partition(|(key, _)| key == crate::hot_state::REMOTE_KEY);
            for (_, held) in held {
                remote_core::engine::take_page_up(&held);
            }
            crate::hot_state::restore(signals);
        }
    }
}

/// Runs every animation the first tree started to its end, so the first frame shows what the page was written showing: it was written once the app had settled, so an entrance has already played for the reader.
pub(super) fn settle_motion(
    app: &dyn crate::app_runtime::AppRuntime,
    loop_batch: &mut super::state::LoopBatch,
) {
    let scale = motion_core::scale();
    motion_core::set_scale(0.0);
    for _ in 0..SETTLE_ROUNDS {
        app.fire_timers();
        app.drain_tasks();
        app.motion_tick();
        loop_batch.lift(|| app.relayout());
        if !app.motion_has_active() {
            break;
        }
    }
    motion_core::set_scale(scale);
}

#[cfg(all(test, feature = "prerender", not(target_arch = "wasm32")))]
#[path = "hydration.test.rs"]
mod tests;
