//! What one side lends the other without giving it away: bytes, and the instances a guest keeps behind opaque handles.

use std::cell::RefCell;
use std::ffi::c_void;
use std::fmt;
use std::marker::PhantomData;
use std::mem::ManuallyDrop;

use wire_core::{Shaped, Wire, WireError, Writer, shape_named};

/// Bytes one side lends the other for as long as the contract's rule for them holds: what the host passes into an entry, for that call; what a guest hands back, until the host next calls into that library. The side reading them copies what it keeps and never frees them.
///
/// `T` is what the bytes spell, named in each entry that lends them, so a host and a guest that would read them as different things differ in the stamp before either reads a byte, and the side reading them can only read them as that.
#[repr(C)]
pub struct LentBytes<T> {
    pub(super) ptr: *const u8,
    pub(super) len: usize,
    _spells: PhantomData<fn() -> T>,
}

/// Text lent as its bare UTF-8 bytes, with no length of its own: a panic's report, a thread's name.
pub enum Utf8 {}

impl Shaped for Utf8 {
    const SHAPE: u64 = shape_named("utf-8");
}

reactive_local::dropless_thread_local! {
    /// The buffer every answer of an entry run on this thread is spelled into, replaced by the next one: freed by `quiesce`, the last call a host makes.
    pub(super) static ANSWER: ManuallyDrop<RefCell<Writer>> = const { ManuallyDrop::new(RefCell::new(Writer::new())) };
}

impl<T> LentBytes<T> {
    /// No bytes: what an entry lends when it has nothing to say.
    pub const EMPTY: Self = Self {
        ptr: std::ptr::null(),
        len: 0,
        _spells: PhantomData,
    };

    /// Lends `bytes`, which have to spell a `T`.
    pub fn lend(bytes: &[u8]) -> Self {
        Self {
            ptr: bytes.as_ptr(),
            len: bytes.len(),
            _spells: PhantomData,
        }
    }

    /// How many bytes are lent.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether no bytes are lent.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// # Safety
    ///
    /// They must have been lent with [`lend`](Self::lend) or [`answer`](Self::answer), by this side or the other, and the rule they were lent under must still hold: for what the host lent, the call they were passed into has not returned; for what a guest lent, the host has not called into that library since, but to read the pixels of the frame they are.
    pub unsafe fn as_slice<'a>(self) -> &'a [u8] {
        if self.len == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
        }
    }
}

impl<T: Wire> LentBytes<T> {
    /// Spells `value` in place of what the last answer on this thread lent, and lends it until the host next calls into this library: what a guest's entry hands back in bytes, once per call.
    pub fn answer(value: &T) -> Self {
        ANSWER.with(|answer| {
            let mut out = answer.borrow_mut();
            out.clear();
            value.put(&mut out);
            Self::lend(out.as_slice())
        })
    }

    /// The value the bytes spell, read into this side's own allocations.
    ///
    /// # Safety
    ///
    /// As [`as_slice`](Self::as_slice).
    pub unsafe fn decode(self) -> Result<T, WireError> {
        wire_core::decode(unsafe { self.as_slice() })
    }

    /// What the host lent an entry, as the value it spells: a host that spells what its guest cannot read breaks the contract both stamped, so it panics, which the entry reports as its own panic rather than read as something else.
    ///
    /// # Safety
    ///
    /// As [`as_slice`](Self::as_slice).
    pub unsafe fn read(self) -> T {
        unsafe { self.decode() }.unwrap_or_else(|error| {
            panic!(
                "the host lent bytes this guest cannot read as {}: {error}",
                std::any::type_name::<T>()
            )
        })
    }
}

impl<T> Default for LentBytes<T> {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl<T> Clone for LentBytes<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for LentBytes<T> {}

impl<T> fmt::Debug for LentBytes<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LentBytes")
            .field("ptr", &self.ptr)
            .field("len", &self.len)
            .finish()
    }
}

/// Frees this thread's answer buffer, which a borrow its spelling panicked out of no longer holds.
pub(super) fn release_answers() {
    ANSWER.with(|answer| {
        if let Ok(mut out) = answer.try_borrow_mut() {
            *out = Writer::new();
        }
    });
}

/// An instance a guest made and keeps, as the host holds it: a pointer it only ever hands back, to the entries of the library that made it, and to that library's release entry exactly once.
///
/// `T` names the instance on the guest's side; the host's copy of that type may be laid out differently, which is harmless because the host never reads through a handle.
#[repr(transparent)]
pub struct Handle<T> {
    pub(super) ptr: *mut c_void,
    _instance: PhantomData<*mut T>,
}

impl<T> Handle<T> {
    /// The handle to no instance, which is never passed to [`get`](Self::get) or [`release`](Self::release).
    pub const NULL: Self = Self {
        ptr: std::ptr::null_mut(),
        _instance: PhantomData,
    };

    /// Moves `instance` behind a handle, in this side's allocator.
    pub fn new(instance: T) -> Self {
        Self {
            ptr: Box::into_raw(Box::new(instance)).cast(),
            _instance: PhantomData,
        }
    }

    /// Whether this is [`NULL`](Self::NULL).
    pub fn is_null(self) -> bool {
        self.ptr.is_null()
    }

    /// The instance, for the guest's entry that was handed the handle.
    ///
    /// # Safety
    ///
    /// The handle must have come from [`new`](Self::new) in this same image, with this same `T`, and not been [`release`](Self::release)d; and nothing else may reach the instance while the reference lives.
    pub unsafe fn get<'a>(self) -> &'a mut T {
        unsafe { &mut *self.ptr.cast::<T>() }
    }

    /// Drops the instance, in the allocator that made it.
    ///
    /// # Safety
    ///
    /// As [`get`](Self::get), and the handle is never used again.
    pub unsafe fn release(self) {
        drop(unsafe { Box::from_raw(self.ptr.cast::<T>()) });
    }
}

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Handle<T> {}

impl<T> PartialEq for Handle<T> {
    fn eq(&self, other: &Self) -> bool {
        self.ptr == other.ptr
    }
}

impl<T> Eq for Handle<T> {}

impl<T> fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Handle").field(&self.ptr).finish()
    }
}

#[cfg(test)]
#[path = "lent.test.rs"]
mod tests;
