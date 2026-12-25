//! [`App`]: what an application answers for.

use platform_core::{AppContext, SystemPreferences, WindowConfig};
use renderer_core::Color;
use ui_core::LayoutItem;

/// What an application answers for: the tree it builds, the window it wants, and what it does each frame.
///
/// Four methods, one of them required. What the *runner* needs on top of this — mounting the tree, ticking motion, draining tasks, dispatching overlays — is [`AppRuntime`](crate::backend::AppRuntime), because the answers differ for a tree behind a dylib and an application has no business restating them.
pub trait App: 'static {
    /// The content of this application's window. The runner lays it out against the window on every target, as a layout root: an auto width or height fills the window on that axis and a percent size is a fraction of it, so a box sized `Percent(1.0)` is the whole window.
    fn root(&self) -> Box<dyn LayoutItem>;

    /// What the surface is cleared to before the tree is drawn. `None` keeps the theme's own.
    fn clear_color(&self) -> Option<Color> {
        None
    }

    /// Replaces the window the caller configured, outright — including any `[telar.dev.window]` override, and all but the application's id, which stays the caller's where this names none. `None` keeps what the caller passed.
    fn window_config(&self) -> Option<WindowConfig> {
        None
    }

    /// Called once per frame before rendering. Use `ctx` to request a redraw, or to take a [`RedrawWaker`](crate::RedrawWaker) for a background thread.
    fn on_frame(&mut self, _ctx: &mut AppContext) {}

    /// The user's system preferences changed; [`use_system_preferences`](crate::use_system_preferences) already answers the new ones when this runs, and this runtime's theme and motion already follow them. Override it to carry the snapshot somewhere this runtime does not reach.
    ///
    /// Which in practice means across a process or an FFI boundary: a host that draws other applications' trees out of dylibs has one runtime per loaded library, and only the host's own is updated for it — a `telar-embed` host hands each guest the snapshot with `LoadedEmbed::set_system_preferences`. `Event::SystemPreferencesChanged` is consumed by the runner and never reaches the tree, so this is the only place an application hears about it.
    fn on_system_preferences(&self, _preferences: &SystemPreferences) {}
}

/// Lets a caller hold applications of different types as one — [`crate::backend::run_multi_with_platform`] driving a surface per monitor, each with its own root.
impl<A: App + ?Sized> App for Box<A> {
    fn root(&self) -> Box<dyn LayoutItem> {
        (**self).root()
    }
    fn clear_color(&self) -> Option<Color> {
        (**self).clear_color()
    }
    fn window_config(&self) -> Option<WindowConfig> {
        (**self).window_config()
    }
    fn on_frame(&mut self, ctx: &mut AppContext) {
        (**self).on_frame(ctx)
    }
    fn on_system_preferences(&self, preferences: &SystemPreferences) {
        (**self).on_system_preferences(preferences)
    }
}
