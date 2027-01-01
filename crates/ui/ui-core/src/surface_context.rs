//! `Surface` — one RSX surface's complete per-surface world.
//!
//! A surface (a window, or a Wayland layer-surface) owns a set of thread-local worlds: its layout tree, its size and layout grid, its keyboard convention and wheel, overlay registry, dismiss stack, question about unsaved work, overlay names, focus state, the keys its shortcut tables answer, input region, the boxes that join controls and the surfaces they join, force-tick, the clock its loading placeholders move by, title, default font family, the URI schemes its links go to and whether they go out of it at all, the links a person is at, text measurer, window-command queue, the cache of remote data it reads in place of the thread's where it has one, and the writing direction, locale, theme mode, high contrast, attention and connection it overrides the thread's with. Several surfaces share one UI thread and one reactive runtime, so those worlds are swappable: the runner activates a surface with [`Surface::with_entered`] around its build/event/frame, and the reactive flush re-enters the surface that owns each effect through the hook this module installs into reactive-core.
//!
//! Single-window apps never build a `Surface`: the reactive current-surface stays `None`, every effect captures no surface, and entering none is a no-op — so they run against the ambient thread-local worlds exactly as before, at zero added cost.

use std::cell::Cell;
use std::collections::HashMap;
use std::num::NonZeroU64;
use std::rc::{Rc, Weak};

use i18n_core::LocaleContext;
use layout_reactive::{
    DirectionContext, HostsContext, LayoutContext, LayoutGridContext, ParentsContext,
    SurfaceSizeContext,
};
use lifecycle_core::{AppAttentionContext, AppReturnsContext, ConnectionContext};
use platform_core::{KeyboardConventionContext, WindowCommandContext};
use preferences_core::HighContrastContext;
use reactive_core::{
    SurfaceHandle, cancel_timers_for, current_surface, dispose_surface, enter_surface_if_alive,
    in_surface_world, release_tasks, set_surface_enter_hook, with_current_surface,
};
use remote_core::{RemoteCacheContext, share_surface_cache, surface_cache};
use theme_core::ModeContext;
use ui_tree::{OverlayContext, WheelContext};

use crate::anchor_line::PlacesContext;
use crate::annotation::AnnotationsContext;
use crate::commands::CommandBindingsContext;
use crate::conventions::OwnWorkContext;
use crate::cursor::CursorContext;
use crate::dismiss::DismissContext;
use crate::focus::FocusContext;
use crate::inherit::CascadeContext;
use crate::input_region::InputRegionContext;
use crate::joined::JoinedBoxesContext;
use crate::leave::AskedContext;
use crate::link_ahead::AttendedLinksContext;
use crate::loading::LoadingClockContext;
use crate::named_overlay::NamedOverlaysContext;
use crate::pending_keys::PendingKeysContext;
use crate::presence::ExitsContext;
use crate::scroll_viewports::ViewportsContext;
use crate::selection_handles::SelectionHandlesContext;
use crate::surface_font::SurfaceFontContext;
use crate::surface_links::SurfaceLinksContext;
use crate::surface_title::SurfaceTitleContext;
use crate::surface_uri_schemes::SurfaceUriSchemesContext;
use crate::text_metrics::TextMetricsContext;
use crate::text_selection::TextSelectionContext;

macro_rules! surface_worlds {
    ($( $(#[$field_meta:meta])* $field:ident: $ty:ty, )*) => {
        /// The complete per-surface world plus its reactive [`SurfaceHandle`]. Build one per window/layer-surface with [`Surface::new`]; activate it with [`Surface::with_entered`].
        pub struct Surface {
            handle: SurfaceHandle,
            $( $(#[$field_meta])* $field: $ty, )*
        }

        impl Surface {
            fn fresh_worlds(handle: SurfaceHandle) -> Self {
                Self {
                    handle,
                    $( $field: <$ty>::new_owned(), )*
                }
            }

            // Non-generic, so the chain of entries is compiled once rather than once per closure handed to `with_entered`.
            fn enter_worlds(&self, run: &mut dyn FnMut()) {
                $( let run: &mut dyn FnMut() = &mut || self.$field.with_entered(&mut *run); )*
                run()
            }

            fn enter_ambient_worlds(run: &mut dyn FnMut()) {
                $( let run: &mut dyn FnMut() = &mut || <$ty>::with_ambient_entered(&mut *run); )*
                run()
            }
        }
    };
}

surface_worlds! {
    layout: LayoutContext,
    /// Which node hangs from which, swapped with `layout` and never apart from it. Each surface's layout tree mints its node ids from its own counter, so the same `NodeId` names a different node in every surface — one shared map would have them overwrite each other's links, and a climb would leave the surface it started in. It is a separate world only because a measure closure runs inside the layout runtime's borrow and reaching back into it would re-enter.
    parents: ParentsContext,
    hosts: HostsContext,
    size: SurfaceSizeContext,
    grid: LayoutGridContext,
    keyboard: KeyboardConventionContext,
    wheel: WheelContext,
    own_work: OwnWorkContext,
    overlay: OverlayContext,
    dismiss: DismissContext,
    asked_to_leave: AskedContext,
    named_overlays: NamedOverlaysContext,
    focus: FocusContext,
    command_bindings: CommandBindingsContext,
    pending_keys: PendingKeysContext,
    input_region: InputRegionContext,
    joined: JoinedBoxesContext,
    exits: ExitsContext,
    cascade: CascadeContext,
    cursor: CursorContext,
    annotations: AnnotationsContext,
    viewports: ViewportsContext,
    loading_clock: LoadingClockContext,
    places: PlacesContext,
    title: SurfaceTitleContext,
    uri_schemes: SurfaceUriSchemesContext,
    links: SurfaceLinksContext,
    attended_links: AttendedLinksContext,
    font: SurfaceFontContext,
    text_metrics: TextMetricsContext,
    text_selection: TextSelectionContext,
    selection_handles: SelectionHandlesContext,
    window_commands: WindowCommandContext,
    remote_cache: RemoteCacheContext,
    direction: DirectionContext,
    locale: LocaleContext,
    mode: ModeContext,
    high_contrast: HighContrastContext,
    attention: AppAttentionContext,
    returns: AppReturnsContext,
    connection: ConnectionContext,
}

impl Surface {
    /// Allocates a fresh, inactive surface world with a unique handle and registers it so the reactive flush can re-enter it for its effects. One made while another is active is nested in that one, follows its clock and reads its cache of remote data. The returned `Rc` is the sole owner; the registry keeps only a `Weak`, so dropping the `Rc` tears the surface down (and unregisters it).
    pub fn new() -> Rc<Self> {
        install_enter_hook();
        let handle = next_handle();
        // Built in the surface's own world rather than detached, so what the worlds hold is freed when the surface drops instead of never.
        let world = with_current_surface(Some(handle), || {
            in_surface_world(|| Self::fresh_worlds(handle))
        });
        let surface = Rc::new(world);
        SURFACES.with(|s| s.borrow_mut().insert(handle, Rc::downgrade(&surface)));
        if let Some(outer) = current_surface() {
            reactive_core::nest_surface_clock(handle, outer);
            if let Some(cache) = surface_cache() {
                surface.with_entered(|| share_surface_cache(cache));
            }
        }
        surface
    }

    /// This surface's reactive handle. Effects registered while it is active capture it and re-run under it.
    pub fn handle(&self) -> SurfaceHandle {
        self.handle
    }

    /// The surface `handle` names on this thread, while it is alive.
    pub fn find(handle: SurfaceHandle) -> Option<Rc<Surface>> {
        SURFACES.with(|s| s.borrow().get(&handle).and_then(Weak::upgrade))
    }

    /// Runs `f` with this surface's world active, and restores the previously-active world once `f` returns or unwinds. The swapped worlds are independent thread-locals, so restore order among them is irrelevant; entries nest.
    pub fn with_entered<R>(&self, f: impl FnOnce() -> R) -> R {
        let mut f = Some(f);
        let mut out = None;
        self.enter(&mut || out = f.take().map(|f| f()));
        out.expect("entering a surface runs the closure it was handed")
    }

    fn enter(&self, run: &mut dyn FnMut()) {
        with_current_surface(Some(self.handle), || self.enter_worlds(run));
    }

    /// Runs `run` with the ambient world active — the one that exists before any [`Surface`] is built.
    ///
    /// A single-window app never builds a surface, so its whole tree is owned by no surface and its effects have to re-enter *this*. Without it they run against whichever surface happened to be entered when the signal fired, which is a live case as soon as one app has both — a window tree that never built a surface and a [`TextureUi`] that did.
    ///
    /// [`TextureUi`]: https://docs.rs/telar/latest/telar/struct.TextureUi.html
    fn enter_ambient(run: &mut dyn FnMut()) {
        with_current_surface(None, || Self::enter_ambient_worlds(run));
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // Entered while disposing: an owner's teardown reaches into the surface-local worlds about to be dropped, and a withdrawal against whichever surface happened to be active would land on another's layout tree.
        self.with_entered(|| {
            dispose_surface(self.handle);
            // Work already asked for runs to its end whatever becomes of who asked, held or not.
            release_tasks(self.handle);
            // After disposal, so a wait a cleanup started while the surface came down is canceled with the rest.
            cancel_timers_for(self.handle);
        });
        SURFACES.with(|s| {
            s.borrow_mut().remove(&self.handle);
        });
    }
}

/// The surface something was registered on, for withdrawing it there whichever surface is active when it goes.
///
/// A per-surface registry is reached through the active world, and a widget is dropped wherever its last handle lets go: a tree torn down on another surface's turn would otherwise withdraw its focus stops, input regions and overlays from that surface's world, and leave its own behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HomeSurface(Option<SurfaceHandle>);

impl HomeSurface {
    pub(crate) fn here() -> Self {
        Self(current_surface())
    }

    /// Runs `f` with the surface entered, or returns `None` without running it once the surface is torn down. See [`enter_surface_if_alive`].
    pub(crate) fn with_entered<R>(self, f: impl FnOnce() -> R) -> Option<R> {
        enter_surface_if_alive(self.0, f)
    }

    pub(crate) fn handle(self) -> Option<SurfaceHandle> {
        self.0
    }
}

reactive_core::dropless_thread_local! {
    // Weak, not Rc: an Rc would keep every surface alive forever and its unregistering `Drop` would never run.
    static SURFACES: released HashMap<SurfaceHandle, Weak<Surface>> = HashMap::new();
    static NEXT_HANDLE: Cell<NonZeroU64> = const { Cell::new(NonZeroU64::MIN) };
    static HOOK_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn next_handle() -> SurfaceHandle {
    NEXT_HANDLE.with(|c| {
        let id = c.get();
        c.set(
            id.checked_add(1)
                .expect("a thread mints fewer surfaces than a u64 counts"),
        );
        SurfaceHandle::from_raw(id)
    })
}

/// Installs (once per thread) the reactive-core enter-hook: given the handle an effect captured, look up its surface and run the effect with its full world active, holding the surface alive until the effect returns. Runs the effect where it is when the surface is gone (e.g. torn down while a stale effect was still scheduled).
fn install_enter_hook() {
    HOOK_INSTALLED.with(|installed| {
        if installed.replace(true) {
            return;
        }
        set_surface_enter_hook(|handle, run| {
            let Some(handle) = handle else {
                return Surface::enter_ambient(run);
            };
            match Surface::find(handle) {
                Some(surface) => surface.enter(run),
                // Torn down while a stale effect was still scheduled: there is no world to enter, and guessing one would run it against a stranger's.
                None => run(),
            }
        });
    });
}

#[cfg(test)]
#[path = "surface_context.test.rs"]
mod tests;
