use telar::Location;

use super::*;

/// A page with no address, told apart by its number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Numbered(pub(crate) u8);

impl PageIdentity for Numbered {}

/// A route whose parameter holds no `Eq`.
#[derive(Clone, Debug, PartialEq)]
struct Chart {
    symbol: &'static str,
    zoom: f32,
}

impl Route for Chart {
    fn to_location(&self) -> Location {
        Location::root()
            .segment(self.symbol)
            .with_param("zoom", self.zoom.to_string())
    }

    fn from_location(_: &Location) -> Option<Self> {
        None
    }
}

#[test]
fn routes_are_one_page_while_only_their_parameters_differ() {
    let copper = |zoom| Chart {
        symbol: "copper",
        zoom,
    };
    let zinc = Chart {
        symbol: "zinc",
        zoom: 1.0,
    };
    assert!(copper(1.0).is_same_page(&copper(2.0)));
    assert!(!copper(1.0).is_same_page(&zinc));
}

#[test]
fn a_type_with_no_address_is_a_page_for_each_value() {
    assert!(Numbered(1).is_same_page(&Numbered(1)));
    assert!(!Numbered(1).is_same_page(&Numbered(2)));
}
