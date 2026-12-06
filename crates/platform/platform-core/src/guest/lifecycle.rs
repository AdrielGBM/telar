//! The entries every table starts with, called the same way whatever the guest is: [`Lifecycle`], and the [`Entries`] trait a host drives any table through.

use std::sync::{Mutex, PoisonError};

use reactive_local::thread_exit;

use super::clock::{Epoch, Timestamp};
use super::contract::{ContractStamp, TypeLayout};
use super::lent::release_answers;
use super::outcome::{CallOutcome, guest_entry, release_report};
use super::services::{HostServices, UpperServices};
use super::surface::SurfaceReport;

/// The entries a host calls on every guest, in this order: `loaded` and `adopt_epoch`, for a library it will unmap, then `install_services`, before anything else; once every instance is released, `unloading`, unless the guest panicked, and `quiesce`, always, right before the library is unmapped. Entries a process serves itself share its epoch and are never unmapped.
#[repr(C)]
pub struct Lifecycle<Upper> {
    /// Called first on a library the host will unmap, so the runtime in it leaves its threads' cleanup to the host.
    pub loaded: unsafe extern "C" fn() -> CallOutcome,
    /// Hands the guest the host's current [`Timestamp`], which it adopts as its [`host_epoch`] so both sides count time from one moment.
    pub adopt_epoch: unsafe extern "C" fn(now: Timestamp) -> CallOutcome,
    /// Hands the guest the host's [`HostServices`] for it to install its backends over.
    pub install_services: unsafe extern "C" fn(services: HostServices<Upper>) -> CallOutcome,
    /// Called once every instance is released, unless the guest panicked, to free what the guest holds before its library is unmapped.
    pub unloading: unsafe extern "C" fn() -> CallOutcome,
    /// Called last, whether or not the guest panicked: joins the threads still running its code and frees what its entries lent.
    pub quiesce: unsafe extern "C" fn() -> CallOutcome,
}

impl<Upper> Clone for Lifecycle<Upper> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Upper> Copy for Lifecycle<Upper> {}

impl<Upper: UpperServices> Lifecycle<Upper> {
    /// The lifecycle a guest serves, with `install_services` filling its stores from the host's table: the one entry each boundary writes itself, since what a guest installs beyond those stores, its shaper's font database, is in a crate this one does not link.
    pub const fn serving(
        install_services: unsafe extern "C" fn(services: HostServices<Upper>) -> CallOutcome,
    ) -> Self {
        Self {
            loaded,
            adopt_epoch,
            install_services,
            unloading,
            quiesce,
        }
    }

    /// The layout [`ContractStamp`] hashes for [`Lifecycle`], each entry with its signature and the shape of the services it installs.
    pub const LAYOUT: TypeLayout = TypeLayout {
        name: "Lifecycle",
        size: std::mem::size_of::<Self>(),
        align: std::mem::align_of::<Self>(),
        fields: &[
            ("loaded: fn()", std::mem::offset_of!(Self, loaded)),
            (
                "adopt_epoch: fn(Timestamp)",
                std::mem::offset_of!(Self, adopt_epoch),
            ),
            (
                "install_services: fn(HostServices)",
                std::mem::offset_of!(Self, install_services),
            ),
            ("unloading: fn()", std::mem::offset_of!(Self, unloading)),
            ("quiesce: fn()", std::mem::offset_of!(Self, quiesce)),
        ],
        shape: {
            let hash = wire_core::shape_named("Lifecycle");
            let hash =
                wire_core::fold_shape(hash, super::field_shape(|it: &Self| &raw const it.loaded));
            let hash = wire_core::fold_shape(
                hash,
                super::field_shape(|it: &Self| &raw const it.adopt_epoch),
            );
            let hash = wire_core::fold_shape(
                hash,
                super::field_shape(|it: &Self| &raw const it.install_services),
            );
            let hash = wire_core::fold_shape(
                hash,
                super::field_shape(|it: &Self| &raw const it.unloading),
            );
            wire_core::fold_shape(hash, super::field_shape(|it: &Self| &raw const it.quiesce))
        },
    };
}

impl<Upper: UpperServices> super::contract::ArgShape for Lifecycle<Upper> {
    const ARG_SHAPE: u64 = Self::LAYOUT.shape;
}

/// A boundary's table of entries, which starts with its [`Lifecycle`] and carries the [`SurfaceReport`] of the instances it builds, as [`entry_table!`](crate::entry_table) declares one: what `open_guest` copies out of a library, and what a host drives any guest through.
///
/// # Safety
///
/// `Self` is a `repr(C)` table of `extern "C"` entries that follow the contract, laid out as [`LAYOUT`](Self::LAYOUT) says, and a library that exports it as [`SYMBOL`](Self::SYMBOL) exports [`CONTRACT`](Self::CONTRACT) beside it.
pub unsafe trait Entries: Copy + 'static {
    /// The instance on the guest's side whose surface [`report`](Self::report) reads, behind the handles its host holds.
    type Surface;
    /// The `upper` table of the [`HostServices`] its [`Lifecycle`] installs.
    type Upper: UpperServices;
    /// The symbol the table is exported as, ending in a nul.
    const SYMBOL: &'static [u8];
    /// The table's layout, as [`ContractStamp`] hashes it.
    const LAYOUT: TypeLayout;
    /// The stamp a library exports beside the table, and its host refuses it without.
    const CONTRACT: ContractStamp;

    /// The table's [`Lifecycle`].
    fn lifecycle(&self) -> &Lifecycle<Self::Upper>;

    /// The surface report of the instances the table builds.
    fn report(&self) -> &SurfaceReport<Self::Surface>;
}

static HOST_EPOCH: Mutex<Option<Epoch>> = Mutex::new(None);

/// The host's epoch as this copy adopted it, which every [`Timestamp`] either side sends counts from.
///
/// A copy no host has handed one, such as a host serving entries of its own, takes the moment it first asks, and both sides read that one: its timestamps still lie exactly as far apart as the instants they stamp, where reading each as the moment it arrives would collapse every duration between them.
pub fn host_epoch() -> Epoch {
    *HOST_EPOCH
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(|| Epoch::adopt(Timestamp::default()))
}

extern "C" fn loaded() -> CallOutcome {
    guest_entry(thread_exit::leave_to_host)
}

extern "C" fn adopt_epoch(now: Timestamp) -> CallOutcome {
    guest_entry(|| {
        *HOST_EPOCH.lock().unwrap_or_else(PoisonError::into_inner) = Some(Epoch::adopt(now));
    })
}

extern "C" fn unloading() -> CallOutcome {
    guest_entry(thread_exit::release_guest)
}

/// Joins every thread still running this copy's code, then frees what the entries lent this thread, a panic's report included: the last call a host makes, whether or not the guest panicked, so nothing else would.
extern "C" fn quiesce() -> CallOutcome {
    guest_entry(|| {
        thread_exit::quiesce();
        release_answers();
        release_report();
    })
}

#[cfg(test)]
#[path = "lifecycle.test.rs"]
mod tests;
