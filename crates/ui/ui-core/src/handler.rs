//! [`Handler`]: a callback shared by every place that may run it, and [`KeptHandler`], what whoever may outlive its owner holds of it.

use std::rc::Rc;

use reactive_core::{KEEP_GIVES, Kept, OwnerId, owner_in_force, with_owner};

/// A callback, named by the function type it is called as: `Handler` (`Handler<fn()>`) takes no argument, `Handler<fn(bool)>` one, `Handler<fn(f32, f32)>` two, and `Handler<fn(usize) -> String>` answers.
///
/// What every callback in the framework is: a box's [`on_press`](crate::StyledContainer::on_press), a component's `on_toggle` or `on_change` prop, an overlay's dismiss. A `Copy` handle, as a signal is, so any number of closures take it, and a view rebuilt from the same props hands the same callback again.
///
/// Any closure called as `S` converts into one: `|| …` into a `Handler`, `|on| …` into a `Handler<fn(bool)>`. An argument is owned, never borrowed: `Handler<fn(&str)>` has no [`HandlerSignature`], so a callback about a borrowed value takes it owned, a `String` for a `&str`.
///
/// It runs under the owner it was written in, whoever runs it: what it creates and the work it starts belong there, and it reads the context provided there. So a menu row's handler that starts a task is not cut short by the menu closing first, while one written inside a dialog's content goes with the content. One that disposes that owner has its state until it returns.
///
/// It goes with that owner too: running it afterwards panics, naming where it was made and where it was run. What may outlive the owner, a queue or a registry, takes what [`keep`](Self::keep) gives while the owner is alive.
///
/// A component's callback prop holds one: its setter takes the closure itself, whose argument types are read from `S`, and its `maybe_` setter a handler held already, as an `Option`.
pub struct Handler<S: HandlerSignature = fn()> {
    /// `None` for one written detached, which belongs to nobody and always runs under its caller's.
    owner: Option<OwnerId>,
    run: Kept<S::Callback>,
}

/// A [`Handler`]'s callback itself, held for as long as this is: what a box, a registry or a queue stores, since it may still be asked to run it once the owner it was written in is gone. It then runs under its caller's owner, and under its own until then.
///
/// Made from a handler, with [`Handler::keep`], or from a closure, which takes no handle to keep.
pub struct KeptHandler<S: HandlerSignature = fn()> {
    owner: Option<OwnerId>,
    run: Rc<S::Callback>,
}

/// The function types a [`Handler`] is named by: `fn()`, and `fn(A)` to `fn(A, B, C)` for owned arguments, each with or without an answer.
pub trait HandlerSignature: sealed::Sealed + 'static {
    /// The closure a handler of this signature holds.
    type Callback: ?Sized + 'static;
}

mod sealed {
    pub trait Sealed {}
}

macro_rules! signatures {
    ($(($($arg:ident: $ty:ident),*)),* $(,)?) => {
        $(
            impl<$($ty,)* R> sealed::Sealed for fn($($ty),*) -> R {}

            impl<$($ty: 'static,)* R: 'static> HandlerSignature for fn($($ty),*) -> R {
                type Callback = dyn Fn($($ty),*) -> R;
            }

            impl<$($ty: 'static,)* R: 'static, F: Fn($($ty),*) -> R + 'static> From<F>
                for Handler<fn($($ty),*) -> R>
            {
                #[cfg_attr(debug_assertions, track_caller)]
                fn from(run: F) -> Self {
                    Self {
                        owner: owner_in_force(),
                        run: Kept::new(run, |held| {
                            held.downcast::<F>().expect("handler type mismatch")
                        }),
                    }
                }
            }

            impl<$($ty: 'static,)* R: 'static, F: Fn($($ty),*) -> R + 'static> From<F>
                for KeptHandler<fn($($ty),*) -> R>
            {
                fn from(run: F) -> Self {
                    Self {
                        owner: owner_in_force(),
                        run: Rc::new(run),
                    }
                }
            }

            impl<$($ty: 'static,)* R: 'static> Handler<fn($($ty),*) -> R> {
                /// Runs the callback.
                #[track_caller]
                pub fn run(&self, $($arg: $ty),*) -> R {
                    let run = self.open("run");
                    with_owner(self.owner, move || run($($arg),*))
                }
            }

            impl<$($ty: 'static,)* R: 'static> KeptHandler<fn($($ty),*) -> R> {
                /// Runs the callback.
                pub fn run(&self, $($arg: $ty),*) -> R {
                    with_owner(self.owner, || (self.run)($($arg),*))
                }
            }

            impl<$($ty: 'static,)* R: 'static, F: Fn($($ty),*) -> R + 'static>
                IntoHandler<fn($($ty),*) -> R> for F
            {
                #[cfg_attr(debug_assertions, track_caller)]
                fn into_handler(self) -> Option<Handler<fn($($ty),*) -> R>> {
                    Some(Handler::from(self))
                }
            }
        )*
    };
}

signatures!((), (a: A), (a: A, b: B), (a: A, b: B, c: C));

impl<S: HandlerSignature> Handler<S> {
    /// The callback itself, for whoever may outlive the owner this handle goes with: taken while that owner is alive.
    #[track_caller]
    pub fn keep(self) -> KeptHandler<S> {
        KeptHandler {
            owner: self.owner,
            run: self.open("kept"),
        }
    }

    #[track_caller]
    fn open(self, used: &str) -> Rc<S::Callback> {
        let signature = std::any::type_name::<S>();
        self.run.open(
            format_args!("handler of type {signature}"),
            used,
            KEEP_GIVES,
        )
    }
}

impl<S: HandlerSignature> From<Handler<S>> for KeptHandler<S> {
    #[track_caller]
    fn from(handler: Handler<S>) -> Self {
        handler.keep()
    }
}

// Hand-written, because `#[derive]` would bound these on `S`, which names how the callback is called and never what the handle stores.
impl<S: HandlerSignature> Clone for Handler<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S: HandlerSignature> Copy for Handler<S> {}

impl<S: HandlerSignature> Clone for KeptHandler<S> {
    fn clone(&self) -> Self {
        Self {
            owner: self.owner,
            run: Rc::clone(&self.run),
        }
    }
}

/// What markup may forward to a box's event, `on_press:` or `on_hover:`, or to a component's callback prop: a closure, a [`Handler`], or an `Option<Handler>` a caller may have left unset — all handed to the event's or the prop's `maybe_` form, such as [`maybe_on_press`](crate::StyledContainer::maybe_on_press).
///
/// Decided by the value's type, so a view forwards a binding without saying which of the three it holds.
pub trait IntoHandler<S: HandlerSignature> {
    /// The handler this value holds, `None` for a caller that gave none.
    fn into_handler(self) -> Option<Handler<S>>;
}

impl<S: HandlerSignature> IntoHandler<S> for Handler<S> {
    fn into_handler(self) -> Option<Handler<S>> {
        Some(self)
    }
}

impl<S: HandlerSignature> IntoHandler<S> for Option<Handler<S>> {
    fn into_handler(self) -> Option<Handler<S>> {
        self
    }
}

#[cfg(test)]
#[path = "handler.test.rs"]
mod tests;
