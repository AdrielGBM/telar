//! The guest's side of the embedding boundary: what each of the [`EmbedEntries`](crate::EmbedEntries) runs inside the library, every body under [`guest_entry`], every output written through a pointer the host passed in and every rich value read from or lent as bytes.

use platform_core::guest::{
    CWaker, CallOutcome, FrameContext, Handle, HostServices, LentBytes, ReportsSurface, Timestamp,
    WallTimestamp, guest_entry, host_epoch,
};
use platform_core::{
    AccessAction, AccessNode, AppAttention, Connection, ConsumedKeys, Event, ImeTarget,
    PointerHover, SurfaceConventions, SystemPreferences, UriSchemes,
};
use renderer_core::Color;
use renderer_core::wire::{DrawList, Pixels};
use services_core::guest::{LentFrames, UpperTable};

use crate::{EmbedInstance, EmbeddedApp, WindowCommands};

/// Exports a guest cdylib's [`EmbedEntries`](crate::EmbedEntries), whose `create` builds an instance of the app `$factory` returns, and the [`EMBED_CONTRACT`](crate::EMBED_CONTRACT) its host checks before reading them. `$factory` is any `FnOnce(&[String]) -> Box<dyn EmbeddedApp>`, invoked once per instance with the launch args.
///
/// ```ignore
/// telar_embed::embed!(|args: &[String]| -> Box<dyn telar_embed::EmbeddedApp> { Box::new(MyApp::new(args)) });
/// ```
///
/// One table rather than one symbol per entry, so adding an entry is a field of the table, and a stale `.so` is refused by its stamp rather than by a missing-symbol error naming whichever entry happened to be added last.
#[macro_export]
macro_rules! embed {
    ($factory:expr) => {
        #[doc(hidden)]
        unsafe extern "C" fn __telar_embed_create(
            args: $crate::LentBytes<::std::vec::Vec<::std::string::String>>,
            conventions: $crate::LentBytes<$crate::SurfaceConventions>,
            uri_schemes: $crate::LentBytes<$crate::UriSchemes>,
            instance: *mut $crate::Handle<$crate::guest::GuestInstance>,
        ) -> $crate::CallOutcome {
            let make = $factory;
            unsafe { $crate::guest::create(args, conventions, uri_schemes, instance, make) }
        }

        #[doc(hidden)]
        #[unsafe(export_name = "telar_embed_entries")]
        pub static TELAR_EMBED_ENTRIES: $crate::EmbedEntries =
            $crate::EmbedEntries::serving(__telar_embed_create);

        $crate::export_contract_stamp!($crate::EMBED_CONTRACT);
    };
}

/// One instance a library built, behind the handle its host holds, with the frames it lends.
pub struct GuestInstance {
    instance: EmbedInstance,
    frames: LentFrames,
}

/// Builds one instance of the app `make` returns for the launch arguments the host lent, on a surface put on the conventions and URI schemes of the host's it is drawn inside, and hands the host a handle on it.
///
/// # Safety
///
/// `args`, `conventions` and `uri_schemes` must be lent for the call, `instance` writable, and the handle written there released only through this library's `release`.
pub unsafe fn create(
    args: LentBytes<Vec<String>>,
    conventions: LentBytes<SurfaceConventions>,
    uri_schemes: LentBytes<UriSchemes>,
    instance: *mut Handle<GuestInstance>,
    make: impl FnOnce(&[String]) -> Box<dyn EmbeddedApp>,
) -> CallOutcome {
    guest_entry(|| {
        let args: Vec<String> = unsafe { args.read() };
        let conventions: SurfaceConventions = unsafe { conventions.read() };
        let uri_schemes: UriSchemes = unsafe { uri_schemes.read() };
        let built = GuestInstance {
            instance: EmbedInstance::new(make(&args), conventions, uri_schemes),
            frames: LentFrames::new(),
        };
        unsafe { instance.write(Handle::new(built)) };
    })
}

/// Fills this copy's stores from the host's table, and has its shaper defer to the host's font database. The table is the host's, kept until it has unloaded this copy.
pub(crate) unsafe extern "C" fn install_services(
    services: HostServices<UpperTable>,
) -> CallOutcome {
    guest_entry(move || {
        if let Some(fonts) = unsafe { services_core::guest::install_host_services(services) } {
            renderer_text::fonts::defer_to(fonts);
        }
    })
}

/// Drops the instance on the side whose code its destructor is.
pub(crate) unsafe extern "C" fn release(instance: Handle<GuestInstance>) -> CallOutcome {
    guest_entry(|| unsafe { instance.release() })
}

pub(crate) unsafe extern "C" fn relayout(
    instance: Handle<GuestInstance>,
    width: f32,
    height: f32,
) -> CallOutcome {
    guest_entry(|| unsafe { instance.get() }.instance.relayout(width, height))
}

pub(crate) unsafe extern "C" fn relayout_dirty(instance: Handle<GuestInstance>) -> CallOutcome {
    guest_entry(|| unsafe { instance.get() }.instance.relayout_dirty())
}

pub(crate) unsafe extern "C" fn paint(
    instance: Handle<GuestInstance>,
    frame: *mut LentBytes<DrawList>,
) -> CallOutcome {
    guest_entry(|| {
        let guest = unsafe { instance.get() };
        let painted = guest.frames.paint(&guest.instance.paint());
        unsafe { frame.write(painted) };
    })
}

pub(crate) unsafe extern "C" fn pixels(
    instance: Handle<GuestInstance>,
    image: u64,
    pixels: *mut LentBytes<Pixels>,
    found: *mut bool,
) -> CallOutcome {
    guest_entry(|| unsafe { instance.get().frames.lend_pixels(image, pixels, found) })
}

pub(crate) unsafe extern "C" fn reset_frames(instance: Handle<GuestInstance>) -> CallOutcome {
    guest_entry(|| unsafe { instance.get() }.frames.reset())
}

pub(crate) unsafe extern "C" fn generation(
    instance: Handle<GuestInstance>,
    generation: *mut u64,
) -> CallOutcome {
    guest_entry(|| {
        let current = unsafe { instance.get() }.instance.generation();
        unsafe { generation.write(current) };
    })
}

pub(crate) unsafe extern "C" fn on_event(
    instance: Handle<GuestInstance>,
    event: LentBytes<Event>,
    at: Timestamp,
    handled: *mut bool,
) -> CallOutcome {
    guest_entry(|| {
        let event: Event = unsafe { event.read() };
        let taken = reactive_core::during_event(host_epoch().instant(at), || {
            unsafe { instance.get() }.instance.on_event(&event)
        });
        unsafe { handled.write(taken) };
    })
}

pub(crate) unsafe extern "C" fn dispatch_overlays(
    instance: Handle<GuestInstance>,
    event: LentBytes<Event>,
    at: Timestamp,
    handled: *mut bool,
) -> CallOutcome {
    guest_entry(|| {
        let event: Event = unsafe { event.read() };
        let taken = reactive_core::during_event(host_epoch().instant(at), || {
            unsafe { instance.get() }.instance.dispatch_overlays(&event)
        });
        unsafe { handled.write(taken) };
    })
}

pub(crate) unsafe extern "C" fn end_frame(instance: Handle<GuestInstance>) -> CallOutcome {
    guest_entry(|| unsafe { instance.get() }.instance.end_frame())
}

/// Moves this copy's clock, which every instance's timers, animations and gestures read, to `at` and its wall clock to `wall`, the host's times; see [`reactive_core::advance_clock_to`].
pub(crate) extern "C" fn advance_clock(at: Timestamp, wall: WallTimestamp) -> CallOutcome {
    guest_entry(|| reactive_core::advance_clock_to(host_epoch().instant(at), wall.time()))
}

pub(crate) unsafe extern "C" fn motion_tick(instance: Handle<GuestInstance>) -> CallOutcome {
    guest_entry(|| unsafe { instance.get() }.instance.motion_tick())
}

pub(crate) unsafe extern "C" fn motion_has_active(
    instance: Handle<GuestInstance>,
    active: *mut bool,
) -> CallOutcome {
    guest_entry(|| {
        let animating = unsafe { instance.get() }.instance.motion_has_active();
        unsafe { active.write(animating) };
    })
}

/// The deadline on this side's clock, as a timestamp on the host's: the same deadline answers with the same timestamp, which is all the host compares.
pub(crate) unsafe extern "C" fn next_timer_due(
    instance: Handle<GuestInstance>,
    due: *mut Timestamp,
    found: *mut bool,
) -> CallOutcome {
    guest_entry(|| {
        let next = unsafe { instance.get() }.instance.next_timer_due();
        let stamp = next.map(|next| host_epoch().stamp(next));
        unsafe {
            found.write(stamp.is_some());
            due.write(stamp.unwrap_or_default());
        }
    })
}

pub(crate) unsafe extern "C" fn drain_window_commands(
    instance: Handle<GuestInstance>,
    commands: *mut LentBytes<WindowCommands>,
) -> CallOutcome {
    guest_entry(|| {
        let drained = unsafe { instance.get() }.instance.drain_window_commands();
        unsafe { commands.write(LentBytes::answer(&drained)) };
    })
}

pub(crate) unsafe extern "C" fn set_system_preferences(
    instance: Handle<GuestInstance>,
    preferences: LentBytes<SystemPreferences>,
) -> CallOutcome {
    guest_entry(|| {
        let preferences: SystemPreferences = unsafe { preferences.read() };
        unsafe { instance.get() }
            .instance
            .set_system_preferences(&preferences);
    })
}

pub(crate) unsafe extern "C" fn set_pointer_hover(
    instance: Handle<GuestInstance>,
    hover: LentBytes<PointerHover>,
) -> CallOutcome {
    guest_entry(|| {
        let hover: PointerHover = unsafe { hover.read() };
        unsafe { instance.get() }.instance.set_pointer_hover(hover);
    })
}

pub(crate) unsafe extern "C" fn set_app_attention(
    attention: LentBytes<AppAttention>,
    returns: u64,
) -> CallOutcome {
    guest_entry(|| lifecycle_core::mirror_app_attention(unsafe { attention.read() }, returns))
}

pub(crate) unsafe extern "C" fn set_connection(connection: LentBytes<Connection>) -> CallOutcome {
    guest_entry(|| lifecycle_core::set_connection(unsafe { connection.read() }))
}

pub(crate) extern "C" fn leaving() -> CallOutcome {
    guest_entry(lifecycle_core::tell_leaving)
}

pub(crate) unsafe extern "C" fn activate(instance: Handle<GuestInstance>) -> CallOutcome {
    guest_entry(|| unsafe { instance.get() }.instance.activate())
}

pub(crate) unsafe extern "C" fn clear_color(
    instance: Handle<GuestInstance>,
    color: *mut LentBytes<Option<Color>>,
) -> CallOutcome {
    guest_entry(|| {
        let clear: Option<Color> = unsafe { instance.get() }.instance.clear_color();
        unsafe { color.write(LentBytes::answer(&clear)) };
    })
}

pub(crate) unsafe extern "C" fn title(
    instance: Handle<GuestInstance>,
    title: *mut LentBytes<String>,
) -> CallOutcome {
    guest_entry(|| {
        let titled = unsafe { instance.get() }.instance.title();
        unsafe { title.write(LentBytes::answer(&titled)) };
    })
}

pub(crate) unsafe extern "C" fn icon(
    instance: Handle<GuestInstance>,
    icon: *mut LentBytes<Option<Vec<u8>>>,
) -> CallOutcome {
    guest_entry(|| {
        let bytes = unsafe { instance.get() }.instance.icon();
        unsafe { icon.write(LentBytes::answer(&bytes)) };
    })
}

pub(crate) unsafe extern "C" fn id(
    instance: Handle<GuestInstance>,
    id: *mut LentBytes<String>,
) -> CallOutcome {
    guest_entry(|| {
        let named = unsafe { instance.get() }.instance.id();
        unsafe { id.write(LentBytes::answer(&named)) };
    })
}

pub(crate) unsafe extern "C" fn on_frame(
    instance: Handle<GuestInstance>,
    ctx: *mut FrameContext,
) -> CallOutcome {
    guest_entry(|| {
        let guest = unsafe { instance.get() };
        unsafe { FrameContext::enter(ctx, |ctx| guest.instance.on_frame(ctx)) };
    })
}

/// Keeps the reference `waker` is, which this library drops, and with it hands back to the host, when it is replaced or the library unloads: the guest links its own reactive-core, so a task it spawns finishes in a runtime the host's loop cannot see.
pub(crate) extern "C" fn install_task_waker(waker: CWaker) -> CallOutcome {
    guest_entry(move || reactive_core::set_task_waker(move || waker.wake()))
}

/// What the instance tells its host about the surface it draws, read in the guest's own world.
impl ReportsSurface for GuestInstance {
    fn access_snapshot(&self) -> Vec<AccessNode> {
        self.instance.canvas.access_snapshot()
    }

    fn perform_access_action(&mut self, id: platform_core::AccessId, action: AccessAction) {
        self.instance.canvas.perform_access_action(id, action);
    }

    fn ime_target(&self) -> Option<ImeTarget> {
        self.instance.canvas.ime_target()
    }

    fn arrive(&mut self, backwards: bool) -> bool {
        self.instance.canvas.arrive(backwards)
    }

    fn tab(&mut self, key: &Event) -> bool {
        self.instance.observe(key);
        self.instance.canvas.tab(key)
    }

    fn blur(&mut self) {
        self.instance.canvas.blur();
    }

    fn holds_focus(&self) -> bool {
        self.instance.canvas.holds_focus()
    }

    fn text_entry_focused(&self) -> bool {
        self.instance.canvas.text_entry_focused()
    }

    fn consumed_keys(&self) -> ConsumedKeys {
        self.instance.canvas.consumed_keys()
    }

    fn command_keys(&self) -> ConsumedKeys {
        self.instance.canvas.command_keys()
    }

    fn overlaid_boxes(&self) -> Vec<geometry_core::Rect> {
        self.instance.canvas.overlaid_boxes()
    }
}
