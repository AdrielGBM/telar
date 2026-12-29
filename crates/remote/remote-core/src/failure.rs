//! [`Failure`]: what an error says about trying again.

use std::convert::Infallible;
use std::fmt::Debug;
use std::time::Duration;

/// Whether what failed is worth asking again by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retry {
    /// It would answer the same: it does not exist, it is not allowed, it was asked wrong.
    Never,
    /// It may answer later: a busy server, a connection cut short. Tried again after 1 s, then after twice as long each time, up to 30 s.
    Backoff,
    /// It said when to come back, as a `Retry-After` does.
    After(Duration),
}

/// The error of a resource. Every one says whether to try again: there is no default, since only who names the errors knows which of them pass.
///
/// ```
/// use telar_remote_core::{Failure, Retry};
///
/// #[derive(Clone, Debug, PartialEq)]
/// enum ApiError {
///     Unreachable,
///     NotFound,
/// }
///
/// impl Failure for ApiError {
///     fn retry(&self) -> Retry {
///         match self {
///             Self::Unreachable => Retry::Backoff,
///             Self::NotFound => Retry::Never,
///         }
///     }
/// }
/// ```
pub trait Failure: Clone + PartialEq + Debug + 'static {
    /// Whether to ask again by itself after this one, and when.
    fn retry(&self) -> Retry;
}

/// For a resource that cannot fail.
impl Failure for Infallible {
    fn retry(&self) -> Retry {
        match *self {}
    }
}
