//! The one version both boundaries speak, the layout hash that proves two builds agree on every `repr(C)` type between them, the macro each declares its entry table with, and the loader that refuses a library whose builds do not agree.

use std::fmt;

use super::clock::{Timestamp, WallTimestamp};
use super::frame_context::FrameContext;
use super::hash_bytes;
use super::lent::{Handle, LentBytes};
use super::lifecycle::{Entries, Lifecycle};
use super::outcome::CallOutcome;
use super::services::{REPLY_LAYOUT, Reply};
use super::surface::{SURFACE_REPORT_LAYOUT, SurfaceReport};
use super::threads::{HostThread, ThreadStart};
use super::waker::CWaker;
use std::ffi::c_void;
use wire_core::{Shaped, fold_shape, shape_named};

/// The version of the contract hot reload and embed both load guests through. Bumped whenever a rule of it changes in a way the layout hash cannot see: what an entry means, who frees what, how long a lent slice lives.
pub const CONTRACT_VERSION: u32 = 1;

/// The symbol every guest exports its [`ContractStamp`] as, through [`export_contract_stamp!`](crate::export_contract_stamp).
pub const CONTRACT_SYMBOL: &[u8] = b"telar_guest_contract\0";

/// The size, alignment and field offsets of one `repr(C)` type of the contract, and what its fields carry, as [`type_layout!`](crate::type_layout) reads them.
#[derive(Clone, Copy, Debug)]
pub struct TypeLayout {
    /// The type's name.
    pub name: &'static str,
    /// The type's size in bytes.
    pub size: usize,
    /// The type's alignment in bytes.
    pub align: usize,
    /// Each field's name and byte offset, in declaration order.
    pub fields: &'static [(&'static str, usize)],
    /// Every field's [`ArgShape`] folded in order: what bytes the fields lend spell, which no offset shows.
    pub shape: u64,
}

/// What a value handed across the boundary carries, beyond the bits of its own layout: the shape of the bytes a [`LentBytes`] lends, folded through every pointer, option and entry signature it sits in. A type crossing as itself, whose layout a stamp hashes on its own, is known by its name.
pub trait ArgShape {
    /// A hash of what the type carries across the boundary, which equal builds compute equal.
    const ARG_SHAPE: u64;
}

/// The [`ArgShape`] of the field `field` points at, which only its type decides: `field` is never called.
pub const fn field_shape<S, T: ArgShape>(field: fn(&S) -> *const T) -> u64 {
    let _ = field;
    T::ARG_SHAPE
}

macro_rules! named_arg_shapes {
    ($($ty:ty),+ $(,)?) => {
        $(impl ArgShape for $ty {
            const ARG_SHAPE: u64 = shape_named(stringify!($ty));
        })+
    };
}

named_arg_shapes!(
    (),
    bool,
    u8,
    u16,
    u32,
    u64,
    usize,
    i32,
    i64,
    f32,
    f64,
    c_void,
    CallOutcome,
    Timestamp,
    WallTimestamp,
    CWaker,
    FrameContext,
    ThreadStart,
    HostThread,
    ContractStamp,
);

impl<T> ArgShape for Handle<T> {
    const ARG_SHAPE: u64 = shape_named("Handle");
}

impl<S> ArgShape for SurfaceReport<S> {
    const ARG_SHAPE: u64 = shape_named("SurfaceReport");
}

impl<T: Shaped> ArgShape for LentBytes<T> {
    const ARG_SHAPE: u64 = fold_shape(shape_named("LentBytes"), T::SHAPE);
}

impl<Answer: Shaped> ArgShape for Reply<Answer> {
    const ARG_SHAPE: u64 = fold_shape(shape_named("Reply"), Answer::SHAPE);
}

impl<T: ArgShape> ArgShape for *const T {
    const ARG_SHAPE: u64 = fold_shape(shape_named("*const"), T::ARG_SHAPE);
}

impl<T: ArgShape> ArgShape for *mut T {
    const ARG_SHAPE: u64 = fold_shape(shape_named("*mut"), T::ARG_SHAPE);
}

impl<T: ArgShape> ArgShape for Option<T> {
    const ARG_SHAPE: u64 = fold_shape(shape_named("Option"), T::ARG_SHAPE);
}

macro_rules! entry_arg_shapes {
    ($($arg:ident),*) => {
        impl<R: ArgShape $(, $arg: ArgShape)*> ArgShape for unsafe extern "C" fn($($arg),*) -> R {
            const ARG_SHAPE: u64 = {
                let hash = fold_shape(shape_named("fn"), R::ARG_SHAPE);
                $(let hash = fold_shape(hash, $arg::ARG_SHAPE);)*
                hash
            };
        }
    };
}

entry_arg_shapes!();
entry_arg_shapes!(A);
entry_arg_shapes!(A, B);
entry_arg_shapes!(A, B, C);
entry_arg_shapes!(A, B, C, D);
entry_arg_shapes!(A, B, C, D, E);
entry_arg_shapes!(A, B, C, D, E, F);

/// The [`TypeLayout`] of a `repr(C)` type and the listed fields, for a boundary's entry table to put in its [`ContractStamp`]: `type_layout!(Table { create, release })`.
#[macro_export]
macro_rules! type_layout {
    ($ty:ty { $($field:ident),* $(,)? }) => {
        $crate::guest::TypeLayout {
            name: stringify!($ty),
            size: ::std::mem::size_of::<$ty>(),
            align: ::std::mem::align_of::<$ty>(),
            fields: &[$((stringify!($field), ::std::mem::offset_of!($ty, $field))),*],
            shape: {
                let hash = $crate::wire_core::shape_named(stringify!($ty));
                $(let hash = $crate::wire_core::fold_shape(
                    hash,
                    $crate::guest::field_shape(|value: &$ty| &raw const value.$field),
                );)*
                hash
            },
        }
    };
}

/// The building blocks every boundary shares, hashed into every stamp. A boundary hashes its own [`Lifecycle`] and [`HostServices`](super::HostServices) with the entry table naming their `upper` services.
pub const BUILDING_BLOCKS: [TypeLayout; 12] = [
    crate::type_layout!(LentBytes<()> { ptr, len }),
    crate::type_layout!(CallOutcome {
        status,
        message,
        location
    }),
    crate::type_layout!(Handle<()> { ptr }),
    crate::type_layout!(CWaker {
        data,
        wake,
        clone,
        release
    }),
    crate::type_layout!(Timestamp { nanos }),
    crate::type_layout!(WallTimestamp { nanos }),
    crate::type_layout!(ContractStamp {
        version,
        kind,
        layout
    }),
    crate::type_layout!(FrameContext {
        redraw_requested,
        waker,
        handles
    }),
    crate::type_layout!(ThreadStart { name, main, data }),
    crate::type_layout!(HostThread { ptr }),
    REPLY_LAYOUT,
    SURFACE_REPORT_LAYOUT,
];

/// Which boundary a library was built to be loaded through. The two share every rule and building block but not their entry tables, so a loader of one kind refuses a library of the other before it reads a table that is not there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuestKind {
    /// An application `cargo telar dev` swaps in on each rebuild.
    HotReload,
    /// A UI an application composites into its own frame.
    Embed,
}

impl GuestKind {
    const fn code(self) -> u32 {
        match self {
            Self::HotReload => 1,
            Self::Embed => 2,
        }
    }

    fn from_code(code: u32) -> Option<Self> {
        [Self::HotReload, Self::Embed]
            .into_iter()
            .find(|kind| kind.code() == code)
    }
}

impl fmt::Display for GuestKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::HotReload => "a hot-reload library",
            Self::Embed => "an embedded guest",
        })
    }
}

/// What a guest exports for its host to check before reading anything else of it: the [`CONTRACT_VERSION`] it was built for at offset 0, readable whatever version that is, then the [`GuestKind`] it was built as, then a hash of the layout of every `repr(C)` type between them, of the shape of everything their [`LentBytes`] lend, of [`WIRE_VERSION`](wire_core::WIRE_VERSION) and of the settings both builds must share.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContractStamp {
    /// The [`CONTRACT_VERSION`] the guest was built for.
    pub version: u32,
    /// The [`GuestKind`] code the guest was built as.
    pub kind: u32,
    /// The hash of the contract's layout, shapes and shared settings.
    pub layout: u64,
}

impl ContractStamp {
    /// The stamp of a `kind` of boundary whose own entry tables are `tables`, on top of the [`BUILDING_BLOCKS`] every boundary shares.
    pub const fn of(kind: GuestKind, tables: &[TypeLayout]) -> Self {
        let mut hash = 0xcbf2_9ce4_8422_2325;
        hash = hash_bytes(hash, &wire_core::WIRE_VERSION.to_le_bytes());
        hash = hash_layouts(hash, &BUILDING_BLOCKS);
        hash = hash_layouts(hash, tables);
        Self {
            version: CONTRACT_VERSION,
            kind: kind.code(),
            layout: hash,
        }
    }

    /// The stamp with `setting`, on or off, hashed in: a build choice no layout shows that both builds still have to share for the guest to behave the way its host draws it.
    pub const fn with_setting(self, setting: &str, on: bool) -> Self {
        let hash = hash_bytes(self.layout, setting.as_bytes());
        Self {
            layout: hash_bytes(hash, &[on as u8]),
            ..self
        }
    }

    /// Refuses the stamp at `stamp` unless it is `self`, reading its version before anything after it.
    ///
    /// # Safety
    ///
    /// `stamp` must point at a stamp a guest exported, built against this or any other contract version: at least its leading `u32` has to be readable, and the rest is read only when the version matches.
    pub unsafe fn accept(self, stamp: *const ContractStamp) -> Result<(), ContractMismatch> {
        let version = unsafe { stamp.cast::<u32>().read() };
        if version != self.version {
            return Err(ContractMismatch::Version {
                host: self.version,
                guest: version,
            });
        }
        let ContractStamp { kind, layout, .. } = unsafe { stamp.read() };
        if kind != self.kind {
            return Err(ContractMismatch::Kind {
                host: self.kind,
                guest: kind,
            });
        }
        if layout != self.layout {
            return Err(ContractMismatch::Layout {
                host: self.layout,
                guest: layout,
            });
        }
        Ok(())
    }
}

const fn hash_layouts(mut hash: u64, layouts: &[TypeLayout]) -> u64 {
    let mut index = 0;
    while index < layouts.len() {
        let layout = layouts[index];
        hash = hash_bytes(hash, layout.name.as_bytes());
        hash = hash_bytes(hash, &(layout.size as u64).to_le_bytes());
        hash = hash_bytes(hash, &(layout.align as u64).to_le_bytes());
        let mut field = 0;
        while field < layout.fields.len() {
            let (name, offset) = layout.fields[field];
            hash = hash_bytes(hash, name.as_bytes());
            hash = hash_bytes(hash, &(offset as u64).to_le_bytes());
            field += 1;
        }
        hash = hash_bytes(hash, &layout.shape.to_le_bytes());
        index += 1;
    }
    hash
}

/// Exports `stamp` as the guest's [`CONTRACT_SYMBOL`].
#[macro_export]
macro_rules! export_contract_stamp {
    ($stamp:expr) => {
        #[unsafe(export_name = "telar_guest_contract")]
        pub static TELAR_GUEST_CONTRACT: $crate::guest::ContractStamp = $stamp;
    };
}

/// A guest built against another contract than its host's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractMismatch {
    /// The two were built for different [`CONTRACT_VERSION`]s.
    Version {
        /// The host's version.
        host: u32,
        /// The guest's version.
        guest: u32,
    },
    /// The guest was built as another kind of guest than the host loads.
    Kind {
        /// The host's [`GuestKind`] code.
        host: u32,
        /// The guest's [`GuestKind`] code.
        guest: u32,
    },
    /// The layout hashes differ: the two builds disagree on a type, a lent shape, the wire version or a shared setting.
    Layout {
        /// The host's layout hash.
        host: u64,
        /// The guest's layout hash.
        guest: u64,
    },
}

struct KindOf(u32);

impl fmt::Display for KindOf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match GuestKind::from_code(self.0) {
            Some(kind) => kind.fmt(f),
            None => write!(f, "a kind of guest this telar does not know ({})", self.0),
        }
    }
}

impl fmt::Display for ContractMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Version { host, guest } => write!(
                f,
                "the guest was built for guest contract {guest} and this host speaks {host}: rebuild it against this telar"
            ),
            Self::Kind { host, guest } => {
                write!(f, "this is {}, not {}", KindOf(*guest), KindOf(*host))
            }
            Self::Layout { host, guest } => write!(
                f,
                "the guest lays out what crosses the boundary differently from this host, or was built with other features (host {host:016x}, guest {guest:016x}): rebuild both from the same telar with matching features"
            ),
        }
    }
}

impl std::error::Error for ContractMismatch {}

/// Declares a boundary's entry table and its [`Entries`] impl: a `repr(C)` struct of `extern "C"` entries after its [`Lifecycle`], the entry that builds an instance with a type of its own, the [`SurfaceReport`] of the instances whose surfaces it reads (`report`, a [`ReportsSurface`](super::ReportsSurface) type), and a `serving` constructor that takes that entry and fills every other from the function of the same name in the `guest` module, the lifecycle's `install_services` included, which installs a [`HostServices`](super::HostServices) whose `upper` table is the one `services` names.
///
/// The table's layout hashes every entry with its signature as written and the shape of what each lends, so an entry that changes what it takes, or a type it lends that changes what it spells, changes the stamp as surely as one that moves, and the stamp hashes each setting, on or off, as [`ContractStamp::with_setting`] does.
///
/// ```ignore
/// entry_table! {
///     /// Every entry of an embedded guest.
///     pub struct EmbedEntries {
///         kind: Embed,
///         symbol: "telar_embed_entries",
///         guest: guest,
///         settings: [],
///         services: services_core::guest::UpperTable,
///         create: fn(LentBytes<Vec<String>>, *mut Handle<GuestInstance>) as CreateInstance;
///         report: GuestInstance;
///         release: fn(Handle<GuestInstance>);
///     }
/// }
/// ```
#[macro_export]
macro_rules! entry_table {
    (
        $(#[$meta:meta])*
        pub struct $table:ident {
            kind: $kind:ident,
            symbol: $symbol:literal,
            guest: $guest:ident,
            settings: [$($setting:literal => $on:expr),* $(,)?],
            services: $upper:ty,
            $create:ident: fn($($create_arg:ty),* $(,)?) as $create_ty:ident;
            report: $surface:ty;
            $($field:ident: fn($($arg:ty),* $(,)?);)*
        }
    ) => {
        #[doc = concat!("The entry of [`", stringify!($table), "`] that builds an instance, the one entry each guest writes itself.")]
        pub type $create_ty = unsafe extern "C" fn($($create_arg),*) -> $crate::guest::CallOutcome;

        $(#[$meta])*
        #[repr(C)]
        #[derive(Clone, Copy)]
        pub struct $table {
            /// The lifecycle entries the host calls to start, serve and stop the library.
            pub lifecycle: $crate::guest::Lifecycle<$upper>,
            /// The entry that builds an instance.
            pub $create: $create_ty,
            /// What a mounted instance tells the host about the surface it fills.
            pub report: $crate::guest::SurfaceReport<$surface>,
            $(
                #[doc = concat!("The entry that calls `", stringify!($field), "` on an instance of the guest.")]
                pub $field: unsafe extern "C" fn($($arg),*) -> $crate::guest::CallOutcome,
            )*
        }

        impl $table {
            #[doc = concat!("The table a library serves, with `", stringify!($create), "` building its instances.")]
            pub const fn serving($create: $create_ty) -> Self {
                Self {
                    lifecycle: $crate::guest::Lifecycle::serving($guest::install_services),
                    $create,
                    report: $crate::guest::SurfaceReport::serving(),
                    $($field: $guest::$field,)*
                }
            }
        }

        unsafe impl $crate::guest::Entries for $table {
            type Surface = $surface;
            type Upper = $upper;
            const SYMBOL: &'static [u8] = concat!($symbol, "\0").as_bytes();
            const LAYOUT: $crate::guest::TypeLayout = $crate::guest::TypeLayout {
                name: stringify!($table),
                size: ::std::mem::size_of::<$table>(),
                align: ::std::mem::align_of::<$table>(),
                fields: &[
                    ("lifecycle: Lifecycle", ::std::mem::offset_of!($table, lifecycle)),
                    (
                        concat!(stringify!($create), ": fn(", $(stringify!($create_arg), ", ",)* ")"),
                        ::std::mem::offset_of!($table, $create),
                    ),
                    ("report: SurfaceReport", ::std::mem::offset_of!($table, report)),
                    $((
                        concat!(stringify!($field), ": fn(", $(stringify!($arg), ", ",)* ")"),
                        ::std::mem::offset_of!($table, $field),
                    ),)*
                ],
                shape: {
                    let hash = $crate::wire_core::shape_named(stringify!($table));
                    let hash = $crate::wire_core::fold_shape(hash, $crate::guest::field_shape(|table: &$table| &raw const table.lifecycle));
                    let hash = $crate::wire_core::fold_shape(hash, $crate::guest::field_shape(|table: &$table| &raw const table.$create));
                    let hash = $crate::wire_core::fold_shape(hash, $crate::guest::field_shape(|table: &$table| &raw const table.report));
                    $(let hash = $crate::wire_core::fold_shape(hash, $crate::guest::field_shape(|table: &$table| &raw const table.$field));)*
                    hash
                },
            };
            const CONTRACT: $crate::guest::ContractStamp = $crate::guest::ContractStamp::of(
                $crate::guest::GuestKind::$kind,
                &[
                    <Self as $crate::guest::Entries>::LAYOUT,
                    $crate::guest::Lifecycle::<$upper>::LAYOUT,
                    $crate::guest::HostServices::<$upper>::LAYOUT,
                    <$upper as $crate::guest::UpperServices>::LAYOUT,
                ],
            )
            $(.with_setting($setting, $on))*;

            fn lifecycle(&self) -> &$crate::guest::Lifecycle<$upper> {
                &self.lifecycle
            }

            fn report(&self) -> &$crate::guest::SurfaceReport<$surface> {
                &self.report
            }
        }
    };
}

/// What each boundary's tests assert of its table, `E`: its lifecycle first, then the entry that builds an instance and the surface report, one entry per field after them and nothing else, each hashed with its signature, and a library of the other kind refused as that kind.
#[doc(hidden)]
pub fn check_entry_table<E: Entries>() {
    let layout = E::LAYOUT;
    assert_eq!(
        layout.fields.first(),
        Some(&("lifecycle: Lifecycle", 0)),
        "the lifecycle comes first"
    );
    let entry = std::mem::size_of::<unsafe extern "C" fn() -> CallOutcome>();
    assert_eq!(
        layout.fields[2],
        (
            "report: SurfaceReport",
            std::mem::size_of::<Lifecycle<E::Upper>>() + entry
        ),
        "the surface report follows the entry that builds an instance"
    );
    assert_eq!(
        std::mem::size_of::<Lifecycle<E::Upper>>()
            + std::mem::size_of::<SurfaceReport<()>>()
            + (layout.fields.len() - 2) * entry,
        layout.size,
        "one field per entry, and nothing else in the table"
    );
    for (field, _) in layout.fields[1..2].iter().chain(&layout.fields[3..]) {
        assert!(
            field.contains(": fn("),
            "{field} is hashed with what it takes"
        );
    }
    let kind = GuestKind::from_code(E::CONTRACT.kind).expect("a kind this telar knows");
    let other = [GuestKind::HotReload, GuestKind::Embed]
        .into_iter()
        .find(|other| *other != kind)
        .expect("two kinds");
    let foreign = ContractStamp {
        kind: other.code(),
        ..E::CONTRACT
    };
    let refused = unsafe { E::CONTRACT.accept(&foreign) }.expect_err("the other kind is refused");
    assert_eq!(refused.to_string(), format!("this is {other}, not {kind}"));
    assert_eq!(unsafe { E::CONTRACT.accept(&E::CONTRACT) }, Ok(()));
}

/// Why a library could not be loaded as a guest.
#[cfg(all(feature = "dylib", not(target_arch = "wasm32")))]
#[derive(Debug, thiserror::Error)]
pub enum OpenGuestError {
    #[error("could not load the library: {}", with_cause(.0.as_ref()))]
    /// The library could not be opened.
    Open(Box<dyn std::error::Error>),
    #[error(
        "the library exports no guest contract, so it is no telar guest or was built against a telar older than this host: {}",
        with_cause(.0)
    )]
    /// The library exports no [`CONTRACT_SYMBOL`].
    Unstamped(libloading::Error),
    #[error(transparent)]
    /// The library's contract is not the host's.
    Mismatch(#[from] ContractMismatch),
    #[error(
        "the library is stamped as a guest but exports no entry table: {}",
        with_cause(.0)
    )]
    /// The library is stamped as a guest but exports no table for the entries asked for.
    NoEntries(libloading::Error),
}

#[cfg(all(feature = "dylib", not(target_arch = "wasm32")))]
fn with_cause(error: &dyn std::error::Error) -> String {
    match error.source() {
        Some(cause) => format!("{error}: {cause}"),
        None => error.to_string(),
    }
}

/// Loads a private copy of the library at `path` and copies out its `E` table, refusing the library unless its [`ContractStamp`] is `E`'s before anything else of it is read or called: the one way a library is loaded as a guest.
///
/// Each load opens a copy of its own, since dlopen hands an earlier load of the same file back, statics and all. A matching stamp proves the two builds agree on the contract, not that the library is well behaved: it is still foreign code in this process.
///
/// # Safety
///
/// Loading runs the library's initializers, and everything it exports is trusted once the stamp matches, so `path` must name a guest built from a telar this host trusts. Whatever comes out of the library — its entries, handles, lent bytes, wakers it made — must be released or dropped before the library is, and the library unmapped only through [`Guest::unload`](super::Guest::unload).
#[cfg(all(feature = "dylib", not(target_arch = "wasm32")))]
pub unsafe fn open_guest<E: Entries>(
    path: &std::path::Path,
) -> Result<(E, libloading::Library), OpenGuestError> {
    let library = unsafe { super::open_unique(path) }.map_err(OpenGuestError::Open)?;
    let stamp = unsafe { library.get::<*const ContractStamp>(CONTRACT_SYMBOL) }
        .map_err(OpenGuestError::Unstamped)?;
    unsafe { E::CONTRACT.accept(*stamp) }?;
    let entries = unsafe {
        **library
            .get::<*const E>(E::SYMBOL)
            .map_err(OpenGuestError::NoEntries)?
    };
    Ok((entries, library))
}

#[cfg(test)]
#[path = "contract.test.rs"]
mod tests;
