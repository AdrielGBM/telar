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
fn a_preview_chooses_among_the_three_policies() {
    use telar::preview::{ArgValue, ControlKind, PreviewArg};

    let ControlKind::Choice { variants } = PagePolicy::CONTROL else {
        panic!("a policy is chosen from a list");
    };
    let chosen: Vec<PagePolicy> = variants
        .iter()
        .filter_map(|name| PagePolicy::from_arg_value(&ArgValue::Choice(name.to_string())))
        .collect();
    assert_eq!(
        chosen,
        [
            PagePolicy::default(),
            PagePolicy::KeepAlive(KeptPages::All),
            PagePolicy::Transient,
        ]
    );
    for (policy, name) in chosen.iter().zip(variants) {
        assert_eq!(policy.to_arg_value(), ArgValue::Choice(name.to_string()));
    }
}

#[test]
fn a_type_with_no_address_is_a_page_for_each_value() {
    assert!(Numbered(1).is_same_page(&Numbered(1)));
    assert!(!Numbered(1).is_same_page(&Numbered(2)));
}
