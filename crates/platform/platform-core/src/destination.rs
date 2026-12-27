//! The app's side of a [`Destination`]: what can name one, and the address a target writes for it.

pub use semantics_core::{
    DEFAULT_URI_SCHEMES, DENIED_URI_SCHEMES, Destination, RouteAddress, Uri, UriError, UriSchemes,
};

use crate::history::in_location_locale;
use crate::{
    LocaleTag, Location, ModifiersState, PointerButton, Route, location_format, location_history,
};

/// How a link was asked to go where it points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkOpening {
    /// In place of what is shown: a plain press or Enter, or `follow_link`.
    InPlace,
    /// In a view beside this one: a press with Ctrl, Cmd or Shift held or by the middle button, or `follow_link_beside`.
    Beside,
}

impl LinkOpening {
    /// How a press by `button` with `modifiers` held asks a link to open, as a web page reads it: beside with Ctrl, Cmd or Shift or by the middle button, in place otherwise. Enter is a press by the primary button.
    pub fn pressed(modifiers: ModifiersState, button: PointerButton) -> Self {
        let beside = modifiers.is_ctrl
            || modifiers.is_meta
            || modifiers.is_shift
            || button == PointerButton::Auxiliary;
        if beside { Self::Beside } else { Self::InPlace }
    }
}

/// Who goes where an activated link points, as a surface that activated it by itself reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FollowedBy {
    /// The app, opening it as the activation asked: the surface kept the activation from going anywhere.
    App(LinkOpening),
    /// The surface, which already went there: a browser opening the link beside the page.
    Surface,
}

impl FollowedBy {
    /// How the link opens: as the activation asked, or beside where the surface opened it by itself.
    pub fn opening(self) -> LinkOpening {
        match self {
            Self::App(opening) => opening,
            Self::Surface => LinkOpening::Beside,
        }
    }
}

/// A value a link can be pointed at: a [`Destination`] itself, a [`Location`], or any typed [`Route`] — or,
/// flattened, an `Option` of one of those or the `Result` of [`external`], so `to:external(expr)` and `to:(maybe_route)` both work when the
/// expression has nowhere to go right now.
pub trait IntoDestination {
    /// Converts `self`, or returns `None` when there is nowhere to go.
    fn into_destination(self) -> Option<Destination>;
}

impl IntoDestination for Destination {
    fn into_destination(self) -> Option<Destination> {
        Some(self)
    }
}

impl IntoDestination for Location {
    fn into_destination(self) -> Option<Destination> {
        Some(Destination::Route(self))
    }
}

impl<R: Route> IntoDestination for R {
    fn into_destination(self) -> Option<Destination> {
        Some(Destination::Route(self.to_location()))
    }
}

impl<D: IntoDestination> IntoDestination for Option<D> {
    fn into_destination(self) -> Option<Destination> {
        self.and_then(IntoDestination::into_destination)
    }
}

impl<D: IntoDestination> IntoDestination for Result<D, UriError> {
    fn into_destination(self) -> Option<Destination> {
        match self {
            Ok(destination) => destination.into_destination(),
            Err(error) => {
                tracing::warn!("a link to an external URI is refused: {error:?}");
                None
            }
        }
    }
}

/// A link to the anchor `name` on the page being shown.
pub fn page_anchor(name: &str) -> Destination {
    Destination::page_anchor(name)
}

/// A link to the place being shown, in `locale`: a language switch that keeps the page and the anchor. Written as that place's address in `locale`, so a page's `<a href>` opens it there before any code runs. Only an app whose address carries its locale can go there; elsewhere it is the place being shown, and following it goes nowhere.
pub fn in_locale(locale: LocaleTag) -> Destination {
    Destination::Locale(locale)
}

fn shown_in(locale: &LocaleTag) -> Location {
    let shown = location_history().pop().unwrap_or_default();
    if crate::location_locales().contains(locale) {
        shown.with_locale(locale.clone())
    } else {
        shown
    }
}

/// A link to `uri`, outside the app, refused unless it is a [`Uri`]; see [`Destination::external`]. The link goes there only on a surface whose [`UriSchemes`] allow its scheme.
///
/// A literal in `.rsx` that no app may open is already a transpiler error, so a refusal here is mostly a runtime string; turning the `Result` into a [`Destination`] with [`IntoDestination`] logs it, since a link that goes nowhere tells its caller nothing.
pub fn external(uri: &str) -> Result<Destination, UriError> {
    Destination::external(uri)
}

/// `destination` as the text a target writes where an address goes — an `href`, an accessibility URL: a route in the app's [`location_format()`] and in the locale its address carries, an anchor as the current location with that fragment, a locale as the current location in it, an external URI as itself.
pub fn address_of(destination: &Destination) -> String {
    match place_of(destination) {
        Place::Inside(location) => location_format().format(&location),
        Place::Outside(uri) => uri.to_string(),
    }
}

/// `destination` as an address that reaches it from outside the app, for a link that leaves with the words it is on: an external URI as itself, and a place in the app where its [`location_format()`] says the [origin](crate::LocationFormat::with_origin) it is served at. `None` where it says none, as for an app no address reaches.
pub fn absolute_address_of(destination: &Destination) -> Option<Uri> {
    match place_of(destination) {
        Place::Inside(location) => location_format().absolute(&location),
        Place::Outside(uri) => Some(uri.clone()),
    }
}

enum Place<'a> {
    Inside(Location),
    Outside(&'a Uri),
}

fn place_of(destination: &Destination) -> Place<'_> {
    Place::Inside(match destination {
        Destination::Route(location) => in_location_locale(location.clone()),
        Destination::PageAnchor(name) => {
            in_location_locale(location_history().pop().unwrap_or_default())
                .with_fragment(name.to_string())
        }
        Destination::Locale(locale) => shown_in(locale),
        Destination::External(uri) => return Place::Outside(uri),
    })
}

#[cfg(test)]
#[path = "destination.test.rs"]
mod tests;
