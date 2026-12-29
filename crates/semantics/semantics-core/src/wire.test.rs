use std::collections::HashSet;
use std::fmt::Debug;
use std::num::NonZeroU32;
use std::sync::Arc;

use wire_core::{Wire, decode, encode};

use super::*;
use crate::Axis;

fn round_trip<T: Wire + PartialEq + Debug>(value: T) {
    assert_eq!(decode::<T>(&encode(&value)), Ok(value));
}

#[test]
fn a_reading_whose_range_runs_backwards_does_not_decode() {
    let (now, min, max) = (3.0f64, 5.0f64, 1.0f64);
    let mut bytes = encode(&now);
    bytes.extend(encode(&min));
    bytes.extend(encode(&max));
    assert_eq!(
        decode::<NumericValue>(&bytes),
        Err(WireError::Invalid("numeric reading"))
    );
}

#[test]
fn a_chord_holding_a_modifier_there_is_none_of_does_not_decode() {
    let mut bytes = encode(&MemberBits(0));
    bytes.extend(encode(&vec![(15u8, MemberBits(1))]));
    assert_eq!(
        decode::<ConsumedKeys>(&bytes),
        Err(WireError::Invalid("a chord's modifiers"))
    );
}

#[test]
fn a_locale_tag_crosses_in_canonical_form_and_text_that_is_no_tag_is_refused() {
    assert_eq!(
        decode::<LocaleTag>(&encode(&"pt_br".to_string())),
        Ok(crate::locale_tag!("pt-BR"))
    );
    assert_eq!(
        decode::<LocaleTag>(&encode(&"not a tag".to_string())),
        Err(WireError::Invalid("a locale tag"))
    );
}

fn link_round_trip(link: Option<Destination>) -> Option<Destination> {
    let mut w = Writer::new();
    put_link(&mut w, link.as_ref());
    let mut r = Reader::new(w.as_slice());
    let read = take_link(&mut r).unwrap();
    assert!(r.is_empty());
    read
}

#[test]
fn every_role_tag_reads_back_as_a_role_of_its_own() {
    let mut roles = HashSet::new();
    for tag in 0..=61u8 {
        let bytes = match tag {
            10 => vec![tag, 2],
            17 => vec![tag, 0],
            _ => vec![tag],
        };
        let role = decode::<Role>(&bytes).unwrap();
        round_trip(role.clone());
        roles.insert(role);
    }
    assert_eq!(roles.len(), 62);
    assert_eq!(
        decode::<Role>(&[62]),
        Err(WireError::Tag {
            of: "Role",
            tag: 62
        })
    );
}

#[test]
fn every_reading_value_round_trips() {
    round_trip(Axis::Horizontal);
    round_trip(Axis::Vertical);
    round_trip(SortDirection::Ascending);
    round_trip(SortDirection::Descending);
    round_trip(HasPopup::Menu);
    round_trip(HasPopup::ListBox);
    round_trip(HasPopup::Dialog);
    round_trip(CurrentKind::Page);
    round_trip(CurrentKind::Location);
    round_trip(CurrentKind::Item);
    round_trip(Toggled::Off);
    round_trip(Toggled::On);
    round_trip(Toggled::Mixed);
    round_trip(Value::Text(Arc::from("ada@example.com")));
    round_trip(Value::Number {
        reading: NumericValue::new(1.0..=3.0, 2.0).expect("a reading within its range"),
        text: Some(Arc::from("Medium")),
    });
    round_trip(NumericValue::new(-1.0..=1.0, 0.25).expect("a reading within its range"));
    round_trip(SetPosition {
        level: NonZeroU32::new(2).unwrap(),
        position: NonZeroU32::new(3).unwrap(),
        size: NonZeroU32::new(40).unwrap(),
    });
    round_trip(LayerMark::Modal(Modal {
        layer: ElementId(7),
        opened_from: Some(ElementId(9)),
    }));
    round_trip(LayerMark::Modeless);
    round_trip(Focusable {
        tab_stop: true,
        consumes: ConsumedKeys::TAB.with(ConsumedKeys::ENTER),
    });
    round_trip(Focusable {
        tab_stop: false,
        consumes: ConsumedKeys::ENTER
            | ConsumedKeys::EDGES.chord(crate::ChordModifiers::ALT)
            | ConsumedKeys::HOME.chord(crate::ChordModifiers::CTRL | crate::ChordModifiers::SHIFT),
    });
    round_trip(
        ConsumedKeys::character('/')
            | ConsumedKeys::character('~').chord(crate::ChordModifiers::META)
            | ConsumedKeys::function_key(12)
                .chord(crate::ChordModifiers::ALT | crate::ChordModifiers::SHIFT),
    );
}

#[test]
fn a_location_round_trips_with_everything_it_can_name() {
    round_trip(Location::root());
    round_trip(
        Location::from_segments(["docs", "ñandú"])
            .with_locale(crate::locale_tag!("es-CL"))
            .with_fragment("intro")
            .with_param("tag", "a")
            .with_param("tag", "b"),
    );
}

#[test]
fn every_kind_of_link_round_trips() {
    for link in [
        None,
        Some(Destination::Route(Location::from_segments(["a", "b"]))),
        Some(Destination::page_anchor("settings")),
        Some(Destination::Locale(crate::locale_tag!("de"))),
        Some(Destination::external("https://example.com/a?b=c").unwrap()),
    ] {
        assert_eq!(link_round_trip(link.clone()), link);
    }
}

fn external_link_bytes(address: &str) -> Vec<u8> {
    let mut w = Writer::new();
    w.u8(1);
    w.u8(EXTERNAL);
    w.str(address);
    w.into_vec()
}

#[test]
fn a_link_to_an_app_scheme_reads_back_alike_on_any_thread() {
    let bytes = external_link_bytes("telar-wire-app:x");
    let read_elsewhere = std::thread::spawn({
        let bytes = bytes.clone();
        move || take_link(&mut Reader::new(&bytes))
    })
    .join()
    .unwrap();
    let expected = Ok(Some(Destination::external("telar-wire-app:x").unwrap()));
    assert_eq!(read_elsewhere, expected);
    assert_eq!(take_link(&mut Reader::new(&bytes)), expected);
}

#[test]
fn a_link_that_is_no_uri_or_names_a_denied_scheme_is_malformed() {
    for address in ["no scheme here", "javascript:alert(1)"] {
        let bytes = external_link_bytes(address);
        assert_eq!(
            take_link(&mut Reader::new(&bytes)),
            Err(WireError::Invalid("a URI")),
            "{address}"
        );
    }
}

#[test]
fn the_schemes_an_app_allows_cross_and_a_denied_one_is_refused() {
    round_trip(UriSchemes::default());
    round_trip(
        UriSchemes::default()
            .allowing("myapp")
            .unwrap()
            .allowing("vscode")
            .unwrap(),
    );
    assert_eq!(
        decode::<UriSchemes>(&encode(&vec!["javascript".to_string()])),
        Err(WireError::Invalid("a URI scheme an app may allow"))
    );
}

fn every_field_set() -> Semantics {
    Semantics {
        role_description: Some(Arc::from("slide")),
        role: Role::Heading(HeadingLevel::Three),
        label: Some(Arc::from("Title")),
        description: Some(Arc::from("The page's own title")),
        focused: true,
        toggled: Some(Toggled::Mixed),
        disabled: true,
        invalid: true,
        required: true,
        readonly: true,
        busy: true,
        pointer: crate::PointerReach::Closed,
        focusable: Some(Focusable {
            tab_stop: false,
            consumes: ConsumedKeys::SPACE,
        }),
        lang: Some(crate::locale_tag!("en")),
        direction: Some(crate::Direction::Rtl),
        hidden: true,
        page_anchor: Some(Arc::from("here")),
        value: Some(Value::Number {
            reading: NumericValue::new(0.0..=2.0, 1.0).expect("a reading within its range"),
            text: Some(Arc::from("Half")),
        }),
        orientation: Some(Axis::Vertical),
        expanded: Some(true),
        checked: Some(Toggled::Off),
        position: Some(SetPosition {
            level: NonZeroU32::MIN,
            position: NonZeroU32::new(2).unwrap(),
            size: NonZeroU32::new(3).unwrap(),
        }),
        active_descendant: Some(ElementId(4)),
        controls: Some(ElementId(5)),
        described_by: Some(ElementId(6)),
        has_popup: Some(HasPopup::ListBox),
        keyboard_shortcut: Some(Arc::from("Control+S")),
        sort: Some(SortDirection::Descending),
        multiselectable: true,
        current: true,
        layer: Some(LayerMark::Modal(Modal {
            layer: ElementId(1),
            opened_from: None,
        })),
        utterance: Some(Utterance::from_count(3)),
        silent: true,
    }
}

#[test]
fn semantics_round_trip_with_every_field_set_and_with_none() {
    round_trip(every_field_set());
    round_trip(Semantics::default());
}

#[test]
fn a_link_round_trips_with_where_it_goes_and_whether_it_is_current() {
    for current in [false, true] {
        round_trip(Semantics {
            role: Role::Link(Link::to(Destination::page_anchor("top"))),
            current,
            ..every_field_set()
        });
    }
}

#[test]
fn the_bytes_of_every_semantic_value_are_pinned_to_the_wire_version() {
    let roles = [
        Role::Group,
        Role::Banner,
        Role::Navigation,
        Role::Main,
        Role::Complementary,
        Role::ContentInfo,
        Role::Article,
        Role::Section,
        Role::Form,
        Role::Search,
        Role::Heading(HeadingLevel::One),
        Role::List,
        Role::ListItem,
        Role::ScrollArea,
        Role::Drawing,
        Role::Dialog,
        Role::Button,
        Role::Link(Link::to(Destination::page_anchor("settings"))),
        Role::CheckBox,
        Role::Radio,
        Role::Switch,
        Role::TabList,
        Role::Tab,
        Role::TabPanel,
        Role::Menu,
        Role::MenuItem,
        Role::MenuItemCheckBox,
        Role::MenuItemRadio,
        Role::ListBox,
        Role::Option,
        Role::Slider,
        Role::SpinButton,
        Role::TextInput,
        Role::MultilineTextInput,
        Role::ComboBox,
        Role::Disclosure,
        Role::ProgressBar,
        Role::Tree,
        Role::Grid,
        Role::Row,
        Role::GridCell,
        Role::ColumnHeader,
        Role::TreeItem,
        Role::Toolbar,
        Role::Splitter,
        Role::Status,
        Role::Log,
        Role::Label,
        Role::KeyboardInput,
        Role::Alert,
        Role::RadioGroup,
        Role::NamedGroup,
        Role::Separator,
    ];
    let mut bytes: Vec<u8> = roles.iter().flat_map(encode).collect();
    bytes.extend(encode(&Role::Heading(HeadingLevel::Six)));
    for value in [Axis::Horizontal, Axis::Vertical] {
        bytes.extend(encode(&value));
    }
    for value in [SortDirection::Ascending, SortDirection::Descending] {
        bytes.extend(encode(&value));
    }
    for value in [HasPopup::Menu, HasPopup::ListBox, HasPopup::Dialog] {
        bytes.extend(encode(&value));
    }
    for value in [CurrentKind::Page, CurrentKind::Location, CurrentKind::Item] {
        bytes.extend(encode(&value));
    }
    for value in [Toggled::Off, Toggled::On, Toggled::Mixed] {
        bytes.extend(encode(&value));
    }
    bytes.extend(encode(&Value::Text(Arc::from("ada@example.com"))));
    bytes.extend(encode(
        &NumericValue::new(-1.0..=1.0, 0.25).expect("a reading within its range"),
    ));
    bytes.extend(encode(&SetPosition {
        level: NonZeroU32::new(2).unwrap(),
        position: NonZeroU32::new(3).unwrap(),
        size: NonZeroU32::new(40).unwrap(),
    }));
    for mark in [
        LayerMark::Modal(Modal {
            layer: ElementId(7),
            opened_from: Some(ElementId(9)),
        }),
        LayerMark::Modeless,
    ] {
        bytes.extend(encode(&mark));
    }
    for keys in [
        ConsumedKeys::TAB,
        ConsumedKeys::SPACE,
        ConsumedKeys::ENTER,
        ConsumedKeys::BACKSPACE,
        ConsumedKeys::ARROW_UP,
        ConsumedKeys::ARROW_DOWN,
        ConsumedKeys::ARROW_LEFT,
        ConsumedKeys::ARROW_RIGHT,
        ConsumedKeys::PAGE_UP,
        ConsumedKeys::PAGE_DOWN,
        ConsumedKeys::HOME,
        ConsumedKeys::END,
        ConsumedKeys::HOME.chord(crate::ChordModifiers::ALT),
        ConsumedKeys::END.chord(crate::ChordModifiers::META | crate::ChordModifiers::SHIFT),
        ConsumedKeys::function_key(12),
        ConsumedKeys::character('~').chord(crate::ChordModifiers::CTRL),
        ConsumedKeys::character('k')
            | ConsumedKeys::character('1').chord(crate::ChordModifiers::ALT),
    ] {
        bytes.extend(encode(&keys));
    }
    bytes.extend(encode(&Focusable {
        tab_stop: true,
        consumes: ConsumedKeys::TAB.with(ConsumedKeys::ENTER),
    }));
    bytes.extend(encode(
        &Location::from_segments(["docs", "ñandú"])
            .with_locale(crate::locale_tag!("es-CL"))
            .with_fragment("intro")
            .with_param("tag", "a")
            .with_param("tag", "b"),
    ));
    bytes.extend(encode(&Location::root()));
    bytes.extend(encode(&every_field_set()));
    bytes.extend(encode(&Semantics::default()));
    wire_core::assert_golden!("src/wire_golden/semantics.hex", &bytes);
}

#[test]
fn the_bytes_of_every_kind_of_link_are_pinned_to_the_wire_version() {
    let mut w = Writer::new();
    for link in [
        None,
        Some(Destination::Route(Location::from_segments(["a", "b"]))),
        Some(Destination::page_anchor("settings")),
        Some(Destination::Locale(crate::locale_tag!("de"))),
        Some(Destination::external("https://example.com/a?b=c").unwrap()),
    ] {
        put_link(&mut w, link.as_ref());
    }
    wire_core::assert_golden!("src/wire_golden/links.hex", w.as_slice());
}

#[test]
fn the_bytes_of_an_app_s_schemes_are_pinned_to_the_wire_version() {
    let schemes = UriSchemes::default()
        .allowing("vscode")
        .unwrap()
        .allowing("myapp")
        .unwrap();
    wire_core::assert_golden!("src/wire_golden/uri_schemes.hex", &encode(&schemes));
}
