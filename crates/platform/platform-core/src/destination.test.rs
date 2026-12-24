use super::*;
use crate::receive_location_history;

#[derive(Clone)]
enum Page {
    Project(String),
}

impl Route for Page {
    fn to_location(&self) -> Location {
        match self {
            Page::Project(slug) => Location::root().segment("projects").segment(slug.clone()),
        }
    }

    fn from_location(_: &Location) -> Option<Self> {
        None
    }
}

#[test]
fn a_typed_route_a_location_and_a_destination_all_name_one() {
    let expected = Destination::Route(Location::root().segment("projects").segment("telar"));
    assert_eq!(
        Page::Project("telar".into()).into_destination(),
        Some(expected.clone())
    );
    assert_eq!(
        Location::root()
            .segment("projects")
            .segment("telar")
            .into_destination(),
        Some(expected)
    );
    assert_eq!(
        page_anchor("contact").into_destination(),
        Some(Destination::page_anchor("contact"))
    );
}

#[test]
fn each_destination_is_written_as_the_address_a_target_carries() {
    receive_location_history(vec![Location::root().segment("about")]);
    assert_eq!(
        address_of(&Page::Project("telar".into()).into_destination().unwrap()),
        "/projects/telar"
    );
    assert_eq!(address_of(&page_anchor("contact")), "/about#contact");
    assert_eq!(
        address_of(&external("mailto:someone@example.com").unwrap()),
        "mailto:someone@example.com"
    );
}

#[test]
fn external_refuses_what_is_no_uri_without_a_panic() {
    assert_eq!(external("no-scheme"), Err(UriError::NotAbsolute));
    assert_eq!(
        external("javascript:alert(1)"),
        Err(UriError::DeniedScheme("javascript".into()))
    );
}

#[test]
fn an_option_of_a_destination_flattens() {
    assert_eq!(
        Some(page_anchor("contact")).into_destination(),
        Some(page_anchor("contact"))
    );
    assert_eq!(None::<Destination>.into_destination(), None);
    assert_eq!(external("no-scheme").into_destination(), None);
    assert_eq!(
        external("https://example.com").into_destination(),
        external("https://example.com").ok()
    );
}

#[derive(Clone, Default)]
struct Captured(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Captured {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

#[test]
fn a_refused_external_uri_is_logged_without_raw_control_characters() {
    test_process::OwnProcess::new(
        module_path!(),
        "a_refused_external_uri_is_logged_without_raw_control_characters",
    )
    .run(|| {
        let captured = Captured::default();
        tracing::subscriber::set_global_default(
            tracing_subscriber::fmt()
                .with_writer(captured.clone())
                .with_ansi(false)
                .finish(),
        )
        .expect("the process has no other subscriber");
        let destination = external("https://example.com/\u{1b}[31m").into_destination();
        assert_eq!(destination, None);
        let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        assert!(log.contains("refused"), "{log}");
        assert!(!log.contains('\u{1b}'), "{log:?}");
    });
}

#[test]
fn a_press_opens_beside_with_ctrl_cmd_or_shift_held_or_by_the_middle_button() {
    let held = |is_ctrl, is_meta, is_shift, is_alt| ModifiersState {
        is_ctrl,
        is_meta,
        is_shift,
        is_alt,
    };
    let plain = ModifiersState::default();
    assert_eq!(
        LinkOpening::pressed(plain, PointerButton::Primary),
        LinkOpening::InPlace
    );
    for modifiers in [
        held(true, false, false, false),
        held(false, true, false, false),
        held(false, false, true, false),
    ] {
        assert_eq!(
            LinkOpening::pressed(modifiers, PointerButton::Primary),
            LinkOpening::Beside
        );
    }
    assert_eq!(
        LinkOpening::pressed(plain, PointerButton::Auxiliary),
        LinkOpening::Beside
    );
    assert_eq!(
        LinkOpening::pressed(held(false, false, false, true), PointerButton::Primary),
        LinkOpening::InPlace,
        "Alt asks for nothing beside"
    );
}
