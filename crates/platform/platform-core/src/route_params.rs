//! [`RouteParams`]: a struct as the parameters of an address, and [`HoldsParams`], the route that has one.

use crate::RouteValue;

/// How a page is shown, as the parameters of its address: a struct with `#[derive(RouteParams)]`, each of its fields one parameter named as the field, or as `#[param("q")]` says.
///
/// A field is a [`RouteValue`], an `Option` of one, or a `Vec` of one, whose key is written once for each element. What its [`Default`] holds is left out of the address, and what an address writes that cannot be read is its default. An empty text is `None` in an `Option` and no element in a `Vec`, which is how an address says "nothing" where the default is something.
///
/// Parameters are written in the order of the fields. One the struct does not name is dropped.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the parameters of a route",
    label = "not `RouteParams`",
    note = "add `#[derive(Clone, Debug, Default, PartialEq, RouteParams)]` to the struct"
)]
pub trait RouteParams: Clone + Default + PartialEq + 'static {
    /// The parameters that differ from the default, as keys and texts.
    fn to_params(&self) -> Vec<(String, String)>;

    /// The value `params` writes, each field it does not write, or that cannot be read, at its default.
    fn from_params(params: &[(String, String)]) -> Self;
}

/// A route that has, on some of its pages, parameters of type `P`: what lets a page read and change its own without naming the route type they stand in.
///
/// `#[derive(Route)]` writes it for each type under `#[params]`, and for those a nested route has that its `#[nest]` lists. A route written by hand implements it for each of its own.
#[diagnostic::on_unimplemented(
    message = "no page of `{Self}` has parameters of type `{P}`",
    note = "mark the field that holds them with `#[params]`, or list them on the route nested here: `#[nest(\"/settings\", params({P}))]`"
)]
pub trait HoldsParams<P> {
    /// The parameters of this route, or `None` where it has none of this type.
    fn params(&self) -> Option<&P>;

    /// [`params`](Self::params), to change in place.
    fn params_mut(&mut self) -> Option<&mut P>;
}

/// What a field of a [`RouteParams`] struct holds: a [`RouteValue`], an `Option` of one or a `Vec` of one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be a parameter of an address",
    label = "not a `RouteValue`, an `Option` of one or a `Vec` of one"
)]
pub trait RouteField: Sized {
    /// The texts written under the field's key, at least one.
    fn to_texts(&self) -> Vec<String>;

    /// The value `texts` writes, or `None` where they write none. There is at least one.
    fn from_texts(texts: &[&str]) -> Option<Self>;
}

impl<T: RouteValue> RouteField for T {
    fn to_texts(&self) -> Vec<String> {
        vec![self.to_text()]
    }

    fn from_texts(texts: &[&str]) -> Option<Self> {
        texts.first().and_then(|text| T::from_text(text))
    }
}

impl<T: RouteValue> RouteField for Option<T> {
    fn to_texts(&self) -> Vec<String> {
        vec![self.as_ref().map(T::to_text).unwrap_or_default()]
    }

    fn from_texts(texts: &[&str]) -> Option<Self> {
        match *texts.first()? {
            "" => Some(None),
            text => T::from_text(text).map(Some),
        }
    }
}

impl<T: RouteValue> RouteField for Vec<T> {
    fn to_texts(&self) -> Vec<String> {
        match self.is_empty() {
            true => vec![String::new()],
            false => self.iter().map(T::to_text).collect(),
        }
    }

    fn from_texts(texts: &[&str]) -> Option<Self> {
        let written: Vec<&str> = texts.iter().copied().filter(|t| !t.is_empty()).collect();
        let read: Vec<T> = written.iter().filter_map(|t| T::from_text(t)).collect();
        (written.is_empty() || !read.is_empty()).then_some(read)
    }
}

#[cfg(test)]
#[path = "route_params.test.rs"]
mod tests;
