//! Ambient values a widget can read without being handed them, scoped to the owner that provided them, and the [`Provided`] kind that says which of the three ways a value is found: as a service, a context or a membership.
//!
//! Backed by [the owner tree](reactive_core), a scope lives as long as the node that opened it rather than closing when a call returns, so an `on_press` handler that runs long after the build can still read what its subtree was given.

use std::any::Any;

use crate::registry::ServiceError;

/// A value provided to what an owner builds, and the one way it is found there: as a [`Service`] through [`provide`] and [`use_service`], or as a context or a membership through the functions a widget kernel offers for each.
///
/// Implemented with telar's `#[derive(Service)]`, `#[derive(Context)]` or `#[derive(Membership)]`, which write this impl. A type implements it once, with one [`Kind`](Self::Kind), so no type is two of them: a value handed or read by a way its kind is not found by does not compile.
pub trait Provided: Any {
    /// [`AsService`], [`AsContext`] or [`AsMembership`].
    type Kind: ProvidedKind;
}

/// The [`Kind`](Provided::Kind) of a [`Service`].
pub enum AsService {}

/// The [`Kind`](Provided::Kind) of an ordinary context, which a parent provides to the children it builds and each child reads.
pub enum AsContext {}

/// The [`Kind`](Provided::Kind) of a membership, which says which group a box belongs to.
pub enum AsMembership {}

/// [`AsService`], [`AsContext`] or [`AsMembership`], and nothing else.
pub trait ProvidedKind: sealed::Kind {}

impl ProvidedKind for AsService {}
impl ProvidedKind for AsContext {}
impl ProvidedKind for AsMembership {}

mod sealed {
    pub trait Kind {}
    impl Kind for super::AsService {}
    impl Kind for super::AsContext {}
    impl Kind for super::AsMembership {}
}

/// A value an owner provides with [`provide`] to everything built under it, which reads it with [`use_service`] or [`with_service`].
///
/// Derived with `#[derive(Service)]`, or written as the [`Provided`] impl that derive writes:
///
/// ```
/// use telar_services_core::{AsService, Provided, Scope, provide, use_service};
///
/// #[derive(Clone)]
/// struct Desk(u8);
/// impl Provided for Desk {
///     type Kind = AsService;
/// }
///
/// Scope::with(|| {
///     provide(Desk(7)).unwrap();
///     assert!(use_service::<Desk>().is_some());
/// });
/// ```
///
/// A context or a membership is no service, so providing or reading one as a service does not compile:
///
/// ```compile_fail,E0271
/// use telar_services_core::{AsContext, Provided, use_service};
///
/// #[derive(Clone)]
/// struct Locale(&'static str);
/// impl Provided for Locale {
///     type Kind = AsContext;
/// }
///
/// let _ = use_service::<Locale>();
/// ```
///
/// ```compile_fail,E0271
/// use telar_services_core::{AsMembership, Provided, provide};
///
/// #[derive(Clone)]
/// struct Toolbar;
/// impl Provided for Toolbar {
///     type Kind = AsMembership;
/// }
///
/// let _ = provide(Toolbar);
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a service",
    note = "derive `Service` for it to provide it with `provide` and read it with `use_service`; a context is read with `use_context` and a membership with `use_membership`"
)]
pub trait Service: Provided<Kind = AsService> {}

impl<T: Provided<Kind = AsService>> Service for T {}

/// Makes `service` readable by everything built under the current owner.
///
/// Returns `Err(AlreadyRegistered)` when this owner has already provided that type — a component saying the same thing twice about its own subtree, which is a mistake rather than an intent. Shadowing from a *nested* scope is fine and always was: the walk finds the nearest one.
pub fn provide<T: Service>(service: T) -> Result<(), ServiceError> {
    if reactive_core::context_provided_here::<Held<T>>() {
        return Err(ServiceError::AlreadyRegistered);
    }
    reactive_core::provide_context(Held(service));
    Ok(())
}

/// A newtype so "this owner provided a `T`" is a different question from "a `T` is visible here", which is what tells an owner repeating itself apart from one shadowing its parent, and so a service is found only through this module.
struct Held<T>(T);

/// The nearest `T` at or above the current owner, cloned.
pub fn use_service<T: Service + Clone>() -> Option<T> {
    reactive_core::with_context::<Held<T>, _>(|held| held.0.clone())
}

/// The nearest `T` at or above the current owner, read in place — for a service too large to clone, or one that is not `Clone` at all.
pub fn with_service<T: Service, R>(f: impl FnOnce(&T) -> R) -> Option<R> {
    reactive_core::with_context::<Held<T>, _>(|held| f(&held.0))
}

/// Opens a nested scope for the duration of `f`.
///
/// For code that wants a scope around a call and nothing more. The scope it opens outlives `f`, and is disposed with the owner rather than at the closing brace.
pub struct Scope(());

impl Scope {
    /// Runs `f` inside a nested scope and returns its result.
    pub fn with<R>(f: impl FnOnce() -> R) -> R {
        let _scope = reactive_core::owner_scope();
        f()
    }
}

#[cfg(test)]
#[path = "scope.test.rs"]
mod tests;
