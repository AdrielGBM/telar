//! [`SurfaceReport`]: what a guest's surface reports back to the host that draws it, the one part of every entry table both boundaries declare alike.

use super::contract::TypeLayout;
use super::lent::{Handle, LentBytes};
use super::outcome::{CallOutcome, guest_entry};
use geometry_core::Rect;

use crate::{AccessAction, AccessId, AccessNode, ConsumedKeys, Event, ImeTarget};

/// The guest's side of a surface its host draws as a foreign one, each answer in the surface's own coordinates and ids. The host keeps one focus stop for the surface, so exactly one side has a focus owner: focus arrives from the host, moves inside on Tab, leaves on Tab past either end, and is cleared when the stop loses it.
pub trait ReportsSurface: 'static {
    /// A control of a surface nested in this one is named by the key this surface gives the nested one.
    fn access_snapshot(&self) -> Vec<AccessNode>;

    /// Performs `action` on the control `id` names, as a reader asked.
    fn perform_access_action(&mut self, id: AccessId, action: AccessAction);

    /// The field that holds the keyboard and where its caret is, or `None` when no field does.
    fn ime_target(&self) -> Option<ImeTarget>;

    /// Hands focus to the first focusable, or the last when `backwards`, unless one holds it; answers whether one does.
    fn arrive(&mut self, backwards: bool) -> bool;

    /// Answers whether focus stepped past either end, which leaves nothing focused inside for the host to carry on from its stop.
    fn tab(&mut self, key: &Event) -> bool;

    /// Clears focus inside the surface, which the host's stop has lost.
    fn blur(&mut self);

    /// Whether a control inside the surface holds focus.
    fn holds_focus(&self) -> bool;

    /// What the host's shortcut tables and dismiss stack ask before they act on a key its stop holds.
    fn text_entry_focused(&self) -> bool;

    /// The keys and chords the control holding focus inside keeps for itself: the host's dismiss stack leaves them to it, and a host that cannot ask the control in time keeps them from its own host.
    fn consumed_keys(&self) -> ConsumedKeys;

    /// What the shortcut tables inside answer wherever the keyboard is, which the host keeps from its own host as well while its stop holds focus.
    fn command_keys(&self) -> ConsumedKeys;

    /// The boxes the overlays and fixed layers of the surface, and of every surface nested in it, draw over its page, cut to the surface: what the host keeps its own controls clear of.
    fn overlaid_boxes(&self) -> Vec<Rect>;
}

/// Declares [`SurfaceReport`], its `serving` constructor and the layout the stamp hashes from one list, so an entry's signature is hashed as it is declared.
macro_rules! surface_report {
    ($($field:ident: fn($($arg:ty),* $(,)?);)*) => {
        /// The entries through which the host reads a [`ReportsSurface`] a guest keeps behind a `Handle<T>`, part of every [`Entries`](super::Entries) table; each answers through the pointers it is handed, a rich value lent as bytes.
        #[repr(C)]
        pub struct SurfaceReport<T> {
            $(
                /// One entry of the report, called with the handle of the instance it reads and, after it, the pointers it answers through; [`ReportsSurface`] says what each of them asks.
                pub $field: unsafe extern "C" fn(Handle<T>, $($arg),*) -> CallOutcome,
            )*
        }

        impl<T: ReportsSurface> SurfaceReport<T> {
            /// The report that serves `T`, each entry reading the [`ReportsSurface`] behind the handle it is called with.
            pub const fn serving() -> Self {
                Self { $($field: $field::<T>,)* }
            }
        }

        /// The handle's type changes nothing of it.
        pub(super) const SURFACE_REPORT_LAYOUT: TypeLayout = TypeLayout {
            name: "SurfaceReport",
            size: std::mem::size_of::<SurfaceReport<()>>(),
            align: std::mem::align_of::<SurfaceReport<()>>(),
            fields: &[$((
                concat!(stringify!($field), ": fn(Handle, ", $(stringify!($arg), ", ",)* ")"),
                std::mem::offset_of!(SurfaceReport<()>, $field),
            ),)*],
            shape: {
                let hash = wire_core::shape_named("SurfaceReport");
                $(let hash = wire_core::fold_shape(
                    hash,
                    super::field_shape(|report: &SurfaceReport<()>| &raw const report.$field),
                );)*
                hash
            },
        };
    };
}

surface_report! {
    access_snapshot: fn(*mut LentBytes<Vec<AccessNode>>);
    access_action: fn(u64, LentBytes<AccessAction>);
    ime_target: fn(*mut LentBytes<Option<ImeTarget>>);
    arrive: fn(bool, *mut bool);
    tab: fn(LentBytes<Event>, *mut bool);
    blur: fn();
    holds_focus: fn(*mut bool);
    text_entry_focused: fn(*mut bool);
    consumed_keys: fn(*mut LentBytes<ConsumedKeys>);
    command_keys: fn(*mut LentBytes<ConsumedKeys>);
    overlaid_boxes: fn(*mut LentBytes<Vec<Rect>>);
}

impl<T> Clone for SurfaceReport<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for SurfaceReport<T> {}

unsafe extern "C" fn access_snapshot<T: ReportsSurface>(
    surface: Handle<T>,
    nodes: *mut LentBytes<Vec<AccessNode>>,
) -> CallOutcome {
    guest_entry(|| {
        let read = unsafe { surface.get() }.access_snapshot();
        unsafe { nodes.write(LentBytes::answer(&read)) };
    })
}

unsafe extern "C" fn access_action<T: ReportsSurface>(
    surface: Handle<T>,
    id: u64,
    action: LentBytes<AccessAction>,
) -> CallOutcome {
    guest_entry(|| {
        let action: AccessAction = unsafe { action.read() };
        unsafe { surface.get() }.perform_access_action(AccessId::from_bits(id), action);
    })
}

unsafe extern "C" fn ime_target<T: ReportsSurface>(
    surface: Handle<T>,
    input: *mut LentBytes<Option<ImeTarget>>,
) -> CallOutcome {
    guest_entry(|| {
        let caret = unsafe { surface.get() }.ime_target();
        unsafe { input.write(LentBytes::answer(&caret)) };
    })
}

unsafe extern "C" fn arrive<T: ReportsSurface>(
    surface: Handle<T>,
    backwards: bool,
    took: *mut bool,
) -> CallOutcome {
    guest_entry(|| {
        let taken = unsafe { surface.get() }.arrive(backwards);
        unsafe { took.write(taken) };
    })
}

unsafe extern "C" fn tab<T: ReportsSurface>(
    surface: Handle<T>,
    key: LentBytes<Event>,
    departed: *mut bool,
) -> CallOutcome {
    guest_entry(|| {
        let key: Event = unsafe { key.read() };
        let left = unsafe { surface.get() }.tab(&key);
        unsafe { departed.write(left) };
    })
}

unsafe extern "C" fn blur<T: ReportsSurface>(surface: Handle<T>) -> CallOutcome {
    guest_entry(|| unsafe { surface.get() }.blur())
}

unsafe extern "C" fn holds_focus<T: ReportsSurface>(
    surface: Handle<T>,
    holds: *mut bool,
) -> CallOutcome {
    guest_entry(|| {
        let held = unsafe { surface.get() }.holds_focus();
        unsafe { holds.write(held) };
    })
}

unsafe extern "C" fn text_entry_focused<T: ReportsSurface>(
    surface: Handle<T>,
    focused: *mut bool,
) -> CallOutcome {
    guest_entry(|| {
        let typing = unsafe { surface.get() }.text_entry_focused();
        unsafe { focused.write(typing) };
    })
}

unsafe extern "C" fn consumed_keys<T: ReportsSurface>(
    surface: Handle<T>,
    keys: *mut LentBytes<ConsumedKeys>,
) -> CallOutcome {
    guest_entry(|| {
        let kept = unsafe { surface.get() }.consumed_keys();
        unsafe { keys.write(LentBytes::answer(&kept)) };
    })
}

unsafe extern "C" fn command_keys<T: ReportsSurface>(
    surface: Handle<T>,
    keys: *mut LentBytes<ConsumedKeys>,
) -> CallOutcome {
    guest_entry(|| {
        let answered = unsafe { surface.get() }.command_keys();
        unsafe { keys.write(LentBytes::answer(&answered)) };
    })
}

unsafe extern "C" fn overlaid_boxes<T: ReportsSurface>(
    surface: Handle<T>,
    boxes: *mut LentBytes<Vec<Rect>>,
) -> CallOutcome {
    guest_entry(|| {
        let drawn = unsafe { surface.get() }.overlaid_boxes();
        unsafe { boxes.write(LentBytes::answer(&drawn)) };
    })
}

#[cfg(test)]
#[path = "surface.test.rs"]
mod tests;
