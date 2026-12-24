//! [`Handler`]: a callback shared by every place that may run it.

use std::rc::Rc;

use reactive_core::{OwnerId, with_owner};

use crate::children::handler_owner;

/// A callback, named by the function type it is called as: `Handler` (`Handler<fn()>`) takes no argument, `Handler<fn(bool)>` one, `Handler<fn(f32, f32)>` two.
///
/// What every callback in the framework is: a box's [`on_press`](crate::StyledContainer::on_press), a component's `on_toggle` or `on_change` prop, an overlay's dismiss. Cheap to clone, so a component can keep its prop and still hand it to the box that answers the event, and a view rebuilt from the same props hands the same callback again.
///
/// Any closure called as `S` converts into one: `|| …` into a `Handler`, `|on| …` into a `Handler<fn(bool)>`. An argument is owned, never borrowed: `Handler<fn(&str)>` has no [`HandlerSignature`], so a callback about a borrowed value takes it owned, a `String` for a `&str`.
///
/// It runs under the owner it was written in, whoever runs it: what it creates and the work it starts belong there, and it reads the context provided there. So a menu row's handler that starts a task is not cut short by the menu closing first, while one written inside a dialog's content goes with the content. Once that owner is gone it runs under its caller's.
///
/// A component's callback prop holds one: its setter takes the closure itself, whose argument types are read from `S`, and its `maybe_` setter a handler held already, as an `Option`.
pub struct Handler<S: HandlerSignature = fn()> {
    /// `None` for one written detached, which belongs to nobody and always runs under its caller's.
    owner: Option<OwnerId>,
    run: Rc<S::Callback>,
}

/// The function types a [`Handler`] is named by: `fn()`, and `fn(A)` to `fn(A, B, C)` for owned arguments.
pub trait HandlerSignature: sealed::Sealed {
    /// The closure a handler of this signature holds.
    type Callback: ?Sized;
}

mod sealed {
    pub trait Sealed {}
}

macro_rules! signatures {
    ($(($($arg:ident: $ty:ident),*)),* $(,)?) => {
        $(
            impl<$($ty),*> sealed::Sealed for fn($($ty),*) {}

            impl<$($ty),*> HandlerSignature for fn($($ty),*) {
                type Callback = dyn Fn($($ty),*);
            }

            impl<$($ty,)* F: Fn($($ty),*) + 'static> From<F> for Handler<fn($($ty),*)> {
                fn from(run: F) -> Self {
                    Self {
                        owner: handler_owner(),
                        run: Rc::new(run),
                    }
                }
            }

            impl<$($ty),*> Handler<fn($($ty),*)> {
                /// Runs the callback.
                pub fn run(&self, $($arg: $ty),*) {
                    with_owner(self.owner, || (self.run)($($arg),*))
                }
            }

            impl<$($ty,)* F: Fn($($ty),*) + 'static> IntoHandler<fn($($ty),*)> for F {
                fn into_handler(self) -> Option<Handler<fn($($ty),*)>> {
                    Some(Handler::from(self))
                }
            }
        )*
    };
}

signatures!((), (a: A), (a: A, b: B), (a: A, b: B, c: C));

impl<S: HandlerSignature> Clone for Handler<S> {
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
