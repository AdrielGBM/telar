use std::cell::{Cell, RefCell};
use std::convert::identity;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};

use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::Uri;
use platform_core::{
    Delivery, Event, IntoDestination, Key, Location, ModifiersState, NamedKey, PointerButton,
    PointerSource, PressCount, external, location_history, page_anchor, receive_location_history,
};
use renderer_core::{Element, Link, RectStyle, Role};
use services_core::UriOpener;
use ui_tree::{Component, EventResult, RenderNode};

use super::*;
use crate::OwnedBuild;
use crate::context::{compute_layout, reset_layout_runtime};
use crate::{LayoutItem, StyledContainer, focus};

#[derive(Default)]
struct Opened {
    uris: Mutex<Vec<String>>,
    beside: Mutex<Vec<String>>,
}

impl UriOpener for Opened {
    fn open(&self, uri: &Uri) -> bool {
        self.uris.lock().unwrap().push(uri.to_string());
        true
    }

    fn open_beside(&self, address: &RouteAddress) -> bool {
        self.beside.lock().unwrap().push(address.to_string());
        true
    }
}

fn opened() -> &'static Arc<Opened> {
    static OPENED: OnceLock<Arc<Opened>> = OnceLock::new();
    OPENED.get_or_init(|| {
        let opened = Arc::new(Opened::default());
        services_core::set_uri_opener(opened.clone());
        opened
    })
}

fn link_to(
    destination: Destination,
    finish: impl FnOnce(StyledContainer) -> StyledContainer,
) -> (StyledContainer, OwnedBuild) {
    link_reading(move || destination.clone(), finish)
}

fn link_reading<D: IntoDestination + 'static>(
    read: impl Fn() -> D + 'static,
    finish: impl FnOnce(StyledContainer) -> StyledContainer,
) -> (StyledContainer, OwnedBuild) {
    reset_layout_runtime();
    focus::clear();
    receive_location_history(vec![Location::root()]);
    let (link, built) = OwnedBuild::run(|| {
        finish(
            StyledContainer::new(
                LayoutStyle::new().width(100.0).height(40.0),
                |_| RectStyle::default(),
                vec![],
            )
            .unwrap()
            .to(read),
        )
    });
    compute_layout(
        link.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(40.0),
    )
    .unwrap();
    (link, built)
}

fn tap(link: &mut StyledContainer, delivery: Delivery) {
    for event in [
        Event::PointerPressed {
            x: 10.0,
            y: 10.0,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        },
        Event::PointerReleased {
            x: 10.0,
            y: 10.0,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery,
        },
    ] {
        link.on_event(&event);
    }
}

fn key(named: NamedKey, delivery: Delivery) -> Event {
    Event::KeyPressed {
        key: Key::Named(named),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery,
    }
}

fn projects() -> Location {
    Location::root().segment("projects")
}

fn element_of(link: &StyledContainer, capture: bool) -> Arc<Element> {
    let was = ui_tree::set_element_capture(capture);
    let view = link.view();
    ui_tree::set_element_capture(was);
    match view {
        RenderNode::Element { element, .. } => element,
        _ => panic!("expected the box's element"),
    }
}

fn current_kind(element: &Element) -> Option<platform_core::CurrentKind> {
    element.semantics.current_kind()
}

#[test]
fn a_tap_on_a_route_link_pushes_the_route() {
    let (mut link, _built) = link_to(Destination::Route(projects()), identity);
    tap(&mut link, Delivery::Direct);
    assert_eq!(location_history(), vec![Location::root(), projects()]);
}

#[test]
fn a_press_that_moves_where_the_link_points_goes_where_it_pointed_when_pressed() {
    let page = reactive_core::signal(1usize);
    let page_of = |page: usize| projects().with_param("page", page.to_string());
    let (mut link, _built) = link_reading(
        move || Destination::Route(page_of(page.get() + 1)),
        |link| link.on_press(move |_| page.set(page.get() + 1)),
    );
    tap(&mut link, Delivery::Direct);
    assert_eq!(location_history(), vec![Location::root(), page_of(2)]);
    focus::focus_next();
    link.on_event(&key(NamedKey::Enter, Delivery::Direct));
    assert_eq!(
        location_history(),
        vec![Location::root(), page_of(2), page_of(3)],
        "the second press steps on from where the first left it"
    );
}

#[test]
fn enter_follows_a_link_and_space_does_not() {
    let (mut link, _built) = link_to(Destination::Route(projects()), identity);
    focus::focus_next();
    assert_eq!(
        link.on_event(&key(NamedKey::Space, Delivery::Direct)),
        EventResult::Ignored
    );
    assert_eq!(location_history(), vec![Location::root()]);
    assert_eq!(
        link.on_event(&key(NamedKey::Enter, Delivery::Direct)),
        EventResult::Handled
    );
    assert_eq!(location_history(), vec![Location::root(), projects()]);
}

#[test]
fn an_external_link_is_handed_to_the_system() {
    let opened = opened();
    let (mut link, _built) = link_to(external("https://example.com/tapped").unwrap(), identity);
    tap(&mut link, Delivery::Direct);
    assert!(
        opened
            .uris
            .lock()
            .unwrap()
            .contains(&"https://example.com/tapped".to_string())
    );
    assert_eq!(location_history(), vec![Location::root()]);
}

#[test]
fn an_invalid_runtime_external_renders_a_disabled_link_that_goes_nowhere() {
    let opened = opened();
    receive_location_history(vec![Location::root()]);
    let (mut link, _built) = link_reading(|| external("not-a-uri"), identity);
    focus::focus_next();
    tap(&mut link, Delivery::Direct);
    assert_eq!(
        link.on_event(&key(NamedKey::Enter, Delivery::Direct)),
        EventResult::Ignored
    );
    assert!(
        !opened
            .uris
            .lock()
            .unwrap()
            .iter()
            .any(|uri| uri.contains("not-a-uri"))
    );
    assert_eq!(location_history(), vec![Location::root()]);

    let element = element_of(&link, true);
    assert_eq!(element.semantics.role, Role::Link(Link::default()));
    assert!(element.semantics.disabled);
}

#[test]
fn a_script_uri_built_at_runtime_is_never_handed_to_the_system() {
    let opened = opened();
    let (mut link, _built) =
        link_reading(|| external("javascript:alert(document.cookie)"), identity);
    focus::focus_next();
    tap(&mut link, Delivery::Direct);
    assert_eq!(
        link.on_event(&key(NamedKey::Enter, Delivery::Direct)),
        EventResult::Ignored
    );
    assert!(
        !opened
            .uris
            .lock()
            .unwrap()
            .iter()
            .any(|uri| uri.starts_with("javascript:"))
    );
    assert_eq!(
        element_of(&link, true).semantics.role,
        Role::Link(Link::default())
    );
}

/// Two apps' surfaces on one thread: a scheme one allows is a live link there and goes nowhere on the other.
#[test]
fn a_link_goes_to_a_scheme_only_on_a_surface_whose_app_allows_it() {
    let opened = opened();
    let address = "telar-link-app://settings";
    let allowing = crate::Surface::new();
    let refusing = crate::Surface::new();
    allowing.with_entered(|| {
        crate::set_surface_uri_schemes(
            platform_core::UriSchemes::default()
                .allowing("telar-link-app")
                .unwrap(),
        )
    });
    refusing.with_entered(|| {
        crate::set_surface_uri_schemes(
            platform_core::UriSchemes::default()
                .allowing("telar-other-app")
                .unwrap(),
        )
    });
    let destination = external(address).unwrap();
    refusing.with_entered(|| {
        let (mut link, _built) = link_to(destination.clone(), identity);
        tap(&mut link, Delivery::Direct);
        assert_eq!(
            element_of(&link, true).semantics.role,
            Role::Link(Link::default())
        );
        assert!(!follow_link(&destination));
    });
    assert!(!opened.uris.lock().unwrap().iter().any(|uri| uri == address));
    allowing.with_entered(|| {
        let (mut link, _built) = link_to(destination.clone(), identity);
        assert_eq!(
            element_of(&link, true).semantics.role,
            Role::Link(Link::to(destination.clone()))
        );
        tap(&mut link, Delivery::Direct);
    });
    assert!(opened.uris.lock().unwrap().iter().any(|uri| uri == address));
}

#[test]
fn a_modified_press_opens_a_route_beside_where_the_target_can() {
    let opened = opened();
    let destination = Destination::Route(Location::root().segment("beside"));
    let ctrl = ModifiersState {
        is_ctrl: true,
        ..ModifiersState::default()
    };
    receive_location_history(vec![Location::root()]);
    assert!(follow_pressed(
        &destination,
        ctrl,
        platform_core::PointerButton::Primary
    ));
    assert!(
        opened
            .beside
            .lock()
            .unwrap()
            .contains(&"/beside".to_string())
    );
    assert_eq!(location_history(), vec![Location::root()]);
}

#[test]
fn an_anchor_is_revealed_only_while_something_answers_to_it() {
    let revealed = Rc::new(Cell::new(0));
    assert!(!reveal_page_anchor("contact"), "no box answers to it yet");
    let sink = revealed.clone();
    let registration = register_page_anchor("contact", move || {
        sink.set(sink.get() + 1);
        true
    });
    let (mut link, _built) = link_to(page_anchor("contact"), identity);
    tap(&mut link, Delivery::Direct);
    assert_eq!(revealed.get(), 1);
    drop(registration);
    assert!(!follow_link(&page_anchor("contact")));
    assert_eq!(revealed.get(), 1);
}

#[test]
fn a_link_says_where_it_goes_and_keeps_no_keys() {
    let (link, _built) = link_to(Destination::Route(projects()), identity);
    let element = element_of(&link, true);
    assert_eq!(
        element.semantics.role,
        Role::Link(Link::to(Destination::Route(projects())))
    );
    assert_eq!(
        element.semantics.focusable.map(|f| f.consumes),
        Some(platform_core::ConsumedKeys::EMPTY)
    );
    let terminal = element_of(&link, false);
    assert_eq!(
        terminal.semantics.role,
        Role::Link(Link::to(Destination::Route(projects()))),
        "a surface that reads no document still sees where a link goes"
    );
}

#[test]
fn a_document_follows_its_own_links_and_reports_them_back() {
    let (mut link, _built) = link_to(Destination::Route(projects()), identity);
    let was = ui_tree::set_element_capture(true);
    tap(&mut link, Delivery::Document);
    assert_eq!(location_history(), vec![Location::root()]);
    assert!(activate_box(
        renderer_core::ElementId(link.layout_node().into()),
        platform_core::FollowedBy::App(platform_core::LinkOpening::InPlace),
        ActivatedBy::Key,
    ));
    ui_tree::set_element_capture(was);
    assert_eq!(location_history(), vec![Location::root(), projects()]);
    drop(link);
}

#[test]
fn a_box_that_is_gone_has_no_link_to_activate() {
    let (link, _built) = link_to(Destination::Route(projects()), identity);
    let id = renderer_core::ElementId(link.layout_node().into());
    drop(link);
    assert!(!activate_box(
        id,
        platform_core::FollowedBy::App(platform_core::LinkOpening::InPlace),
        ActivatedBy::Key,
    ));
}

struct Shown(Cell<usize>);

impl platform_core::LocaleFollower for Shown {
    fn choose(&self) -> i18n_core::LocaleTag {
        i18n_core::locale_tag!("es")
    }

    fn adopt(&self, _locale: &i18n_core::LocaleTag) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn a_locale_link_switches_the_place_shown_and_goes_nowhere_without_one() {
    receive_location_history(vec![Location::from_segments(["doc"]).with_fragment("team")]);
    assert!(
        !follow_link(&platform_core::in_locale(i18n_core::locale_tag!("en"))),
        "an address that carries no locale has nowhere to switch"
    );
    let shown = Rc::new(Shown(Cell::new(0)));
    platform_core::bind_location_locale(
        vec![i18n_core::locale_tag!("es"), i18n_core::locale_tag!("en")],
        shown.clone(),
    );
    assert!(follow_link(&platform_core::in_locale(
        i18n_core::locale_tag!("en")
    )));
    assert_eq!(
        location_history(),
        [Location::from_segments(["doc"])
            .with_locale(i18n_core::locale_tag!("en"))
            .with_fragment("team")]
    );
    assert_eq!(
        shown.0.get(),
        2,
        "told of the opening locale, then of the switch"
    );
}

#[test]
fn a_link_is_current_while_what_it_reads_says_so() {
    let here = reactive_core::signal(false);
    let (link, _built) = link_to(page_anchor("web"), |link| link.current(move || here.get()));
    assert_eq!(current_kind(&element_of(&link, true)), None);
    here.set(true);
    assert_eq!(
        current_kind(&element_of(&link, true)),
        Some(platform_core::CurrentKind::Location)
    );
    assert_eq!(
        current_kind(&element_of(&link, false)),
        Some(platform_core::CurrentKind::Location),
        "a surface that reads no document still hears which link is current"
    );
}

#[test]
fn a_link_with_nowhere_to_go_is_the_current_one_of_nothing() {
    let (link, _built) = link_reading(|| external("not-a-uri"), |link| link.current(|| true));
    let element = element_of(&link, true);
    assert_eq!(element.semantics.role, Role::Link(Link::default()));
    assert!(element.semantics.current, "it was told");
    assert_eq!(current_kind(&element), None);
}

#[test]
fn a_link_dropped_on_another_surfaces_turn_leaves_that_surfaces_namesake_alone() {
    let home = crate::Surface::new();
    let away = crate::Surface::new();
    let (leaving, _built_at_home) =
        home.with_entered(|| link_to(Destination::Route(projects()), identity));
    away.with_entered(|| {
        let (staying, _built) = link_to(Destination::Route(projects()), identity);
        let id = renderer_core::ElementId(staying.layout_node().into());
        assert_eq!(
            id,
            renderer_core::ElementId(leaving.layout_node().into()),
            "the two surfaces must really collide on ids, or this proves nothing"
        );

        drop(leaving);

        assert!(
            activate_box(
                id,
                platform_core::FollowedBy::App(platform_core::LinkOpening::InPlace),
                ActivatedBy::Key,
            ),
            "the box here still links where it did"
        );
        drop(staying);
        home.with_entered(|| {
            assert!(
                !activate_box(
                    id,
                    platform_core::FollowedBy::App(platform_core::LinkOpening::InPlace),
                    ActivatedBy::Key,
                ),
                "and the one that left took its link along"
            );
        })
    })
}

#[test]
fn a_link_outliving_a_layout_reset_leaves_the_new_trees_link_alone() {
    let (stale, built) = link_to(Destination::Route(projects()), identity);
    let stale_id = renderer_core::ElementId(stale.layout_node().into());
    drop(built);
    let (fresh, _built) = link_to(Destination::Route(projects()), identity);
    assert_eq!(
        stale_id,
        renderer_core::ElementId(fresh.layout_node().into()),
        "the reset must recycle the id, or this proves nothing"
    );

    drop(stale);

    assert!(
        activate_box(
            stale_id,
            platform_core::FollowedBy::App(platform_core::LinkOpening::InPlace),
            ActivatedBy::Key,
        ),
        "the new box still links where it did"
    );
    drop(fresh);
    assert!(!activate_box(
        stale_id,
        platform_core::FollowedBy::App(platform_core::LinkOpening::InPlace),
        ActivatedBy::Key,
    ));
}

#[test]
fn runs_outliving_a_layout_reset_leave_the_new_trees_runs_alone() {
    reset_layout_runtime();
    let node = NodeId::from(7_u64);
    let stale = register_runs(node, Rc::new(|_| None), None);
    reset_layout_runtime();
    let fresh = register_runs(
        node,
        Rc::new(|_| Some(Destination::Route(Location::root().segment("projects")))),
        None,
    );
    receive_location_history(vec![Location::root()]);

    unregister_runs(HomeSurface::here(), node, stale);

    assert!(
        activate_run(
            renderer_core::ElementId(7),
            0,
            platform_core::FollowedBy::App(platform_core::LinkOpening::InPlace)
        ),
        "the new text's runs are still there"
    );
    unregister_runs(HomeSurface::here(), node, fresh);
    assert!(!activate_run(
        renderer_core::ElementId(7),
        0,
        platform_core::FollowedBy::App(platform_core::LinkOpening::InPlace)
    ));
}

type Caught = Rc<std::cell::RefCell<Vec<crate::FollowedLink>>>;

fn catching_env() -> (crate::SurfaceEnv, Caught) {
    let caught: Caught = Rc::default();
    let sink = caught.clone();
    let env = crate::SurfaceEnv {
        links: crate::LinkFollowing::Caught(crate::LinkCatcher::new(move |link| {
            sink.borrow_mut().push(link.clone());
        })),
        ..crate::SurfaceEnv::default()
    };
    (env, caught)
}

fn canvas_linking_to(env: &crate::SurfaceEnv, destination: Destination) -> crate::SurfaceCanvas {
    reset_layout_runtime();
    receive_location_history(vec![Location::root()]);
    let canvas = crate::SurfaceCanvas::new_in(geometry_core::Size::new(100.0, 40.0), env, || {
        let link = StyledContainer::new(
            LayoutStyle::new().width(100.0).height(40.0),
            |_| RectStyle::default(),
            vec![],
        )?
        .to(move || destination.clone());
        Ok(Box::new(link) as Box<dyn LayoutItem>)
    })
    .unwrap();
    canvas.lay_out(geometry_core::Size::new(100.0, 40.0));
    canvas
}

fn tap_canvas(canvas: &crate::SurfaceCanvas) {
    for event in [
        Event::PointerPressed {
            x: 10.0,
            y: 10.0,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        },
        Event::PointerReleased {
            x: 10.0,
            y: 10.0,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        },
    ] {
        canvas.dispatch(&event);
    }
}

fn in_place(destination: Destination) -> crate::FollowedLink {
    crate::FollowedLink {
        destination,
        opening: platform_core::LinkOpening::InPlace,
    }
}

#[test]
fn a_canvas_that_catches_its_links_hands_each_tapped_one_to_its_catcher_and_goes_nowhere() {
    let opened = opened();
    let locale = platform_core::in_locale(i18n_core::locale_tag!("en"));
    let shown = Rc::new(Shown(Cell::new(0)));
    platform_core::bind_location_locale(
        vec![i18n_core::locale_tag!("es"), i18n_core::locale_tag!("en")],
        shown,
    );
    for destination in [
        Destination::Route(projects()),
        external("https://example.com/caught").unwrap(),
        locale,
    ] {
        let (env, caught) = catching_env();
        let canvas = canvas_linking_to(&env, destination.clone());
        let history = location_history();
        tap_canvas(&canvas);
        assert_eq!(*caught.borrow(), [in_place(destination.clone())]);
        assert_eq!(
            location_history(),
            history,
            "{destination:?} left the canvas"
        );
    }
    assert!(
        !opened
            .uris
            .lock()
            .unwrap()
            .iter()
            .any(|uri| uri == "https://example.com/caught")
    );
}

#[test]
fn a_modified_press_on_a_canvas_that_catches_its_links_is_caught_as_asked_beside() {
    let opened = opened();
    let ctrl = ModifiersState {
        is_ctrl: true,
        ..ModifiersState::default()
    };
    let route = Destination::Route(Location::root().segment("caught-beside"));
    let (env, caught) = catching_env();
    let canvas = canvas_linking_to(&env, route.clone());
    assert!(canvas.with_entered(|| follow_pressed(
        &route,
        ctrl,
        platform_core::PointerButton::Primary
    )));
    assert!(canvas.with_entered(|| follow_link_beside(
        &external("https://example.com/caught-beside").unwrap()
    )));
    assert_eq!(
        *caught.borrow(),
        [
            crate::FollowedLink {
                destination: route,
                opening: platform_core::LinkOpening::Beside,
            },
            crate::FollowedLink {
                destination: external("https://example.com/caught-beside").unwrap(),
                opening: platform_core::LinkOpening::Beside,
            },
        ]
    );
    assert!(
        !opened
            .beside
            .lock()
            .unwrap()
            .contains(&"/caught-beside".to_string())
    );
    assert!(
        !opened
            .uris
            .lock()
            .unwrap()
            .iter()
            .any(|uri| uri.ends_with("caught-beside"))
    );
    assert_eq!(location_history(), vec![Location::root()]);
}

#[test]
fn a_canvas_that_catches_its_links_reveals_only_an_anchor_of_its_own_and_adds_no_history() {
    let (env, caught) = catching_env();
    let canvas = canvas_linking_to(&env, page_anchor("canvas-intro"));
    let revealed_here = Rc::new(Cell::new(0));
    let revealed_outside = Rc::new(Cell::new(0));
    let sink = revealed_here.clone();
    let _here = canvas.with_entered(|| {
        register_page_anchor("canvas-intro", move || {
            sink.set(sink.get() + 1);
            true
        })
    });
    let sink = revealed_outside.clone();
    let outside = register_page_anchor("page-intro", move || {
        sink.set(sink.get() + 1);
        true
    });

    tap_canvas(&canvas);
    assert!(canvas.with_entered(|| follow_link(&page_anchor("page-intro"))));
    outside.moved();

    assert_eq!(revealed_here.get(), 1);
    assert_eq!(
        revealed_outside.get(),
        0,
        "the page outside the canvas stays where it is"
    );
    assert_eq!(
        *caught.borrow(),
        [
            in_place(page_anchor("canvas-intro")),
            in_place(page_anchor("page-intro"))
        ]
    );
    assert_eq!(location_history(), vec![Location::root()]);
}

#[test]
fn a_canvas_that_catches_its_links_still_goes_nowhere_its_schemes_refuse() {
    let (env, caught) = catching_env();
    let refused = external("telar-refused-app://settings").unwrap();
    let canvas = canvas_linking_to(&env, refused.clone());
    tap_canvas(&canvas);
    assert!(!canvas.with_entered(|| follow_link(&refused)));
    assert!(caught.borrow().is_empty());
}

#[test]
fn a_canvas_that_names_no_catcher_follows_its_links_out() {
    let canvas = canvas_linking_to(
        &crate::SurfaceEnv::default(),
        Destination::Route(projects()),
    );
    tap_canvas(&canvas);
    assert_eq!(location_history(), vec![Location::root(), projects()]);
}

#[test]
fn an_anchor_followed_on_a_canvas_that_catches_its_links_keeps_up_with_its_place_until_the_reader_moves()
 {
    let (env, _caught) = catching_env();
    let canvas = canvas_linking_to(&env, page_anchor("canvas-section"));
    let revealed = Rc::new(Cell::new(0));
    let sink = revealed.clone();
    let registration = canvas.with_entered(|| {
        register_page_anchor("canvas-section", move || {
            sink.set(sink.get() + 1);
            true
        })
    });

    tap_canvas(&canvas);
    registration.moved();
    assert_eq!(revealed.get(), 2, "revealed again as its place moved");

    reader_moved();
    registration.moved();
    assert_eq!(revealed.get(), 2);
}

#[test]
fn a_canvas_marks_its_frame_with_where_its_links_go() {
    let (catching, _) = catching_env();
    let caught = canvas_linking_to(&catching, Destination::Route(projects()));
    let out = canvas_linking_to(
        &crate::SurfaceEnv::default(),
        Destination::Route(projects()),
    );
    let links = |canvas: &crate::SurfaceCanvas| match canvas.marker() {
        renderer_core::DrawCommand::PushSurface { links, .. } => links,
        other => panic!("not a surface marker: {other:?}"),
    };
    assert_eq!(links(&caught), renderer_core::SurfaceLinks::Caught);
    assert_eq!(links(&out), renderer_core::SurfaceLinks::Out);
}

#[test]
fn a_link_a_document_activated_on_a_canvas_that_catches_its_links_is_caught_as_it_was_asked() {
    let (env, caught) = catching_env();
    let route = Destination::Route(Location::root().segment("reported"));
    let canvas = canvas_linking_to(&env, route.clone());
    let link = canvas
        .with_entered(|| {
            LINKS.with(|links| {
                links
                    .borrow()
                    .keys()
                    .find(|(surface, _)| *surface == current_surface())
                    .map(|(_, node)| *node)
            })
        })
        .expect("the canvas registered its link");
    let box_id = renderer_core::ElementId(link.into());
    for opening in [
        platform_core::LinkOpening::Beside,
        platform_core::LinkOpening::InPlace,
    ] {
        assert_eq!(
            canvas.dispatch_box_event(&Event::BoxActivated {
                box_id,
                followed_by: platform_core::FollowedBy::App(opening),
                by: ActivatedBy::Pointer(PressCount::ONE),
            }),
            EventResult::Handled
        );
    }
    assert_eq!(
        *caught.borrow(),
        [
            crate::FollowedLink {
                destination: route.clone(),
                opening: platform_core::LinkOpening::Beside,
            },
            in_place(route),
        ]
    );
    assert_eq!(location_history(), vec![Location::root()]);
}

/// A canvas holding, at its top, a link 100 wide and `height` tall that also does something, presented by an owner when `presented`, and how often it did.
struct PressedLink {
    canvas: crate::SurfaceCanvas,
    pressed: Rc<RefCell<Vec<crate::Press>>>,
    node: Rc<Cell<Option<NodeId>>>,
    focus: Rc<Cell<Option<focus::FocusId>>>,
}

impl PressedLink {
    fn new(height: f32, presented: bool) -> Self {
        reset_layout_runtime();
        receive_location_history(vec![Location::root()]);
        let pressed: Rc<RefCell<Vec<crate::Press>>> = Rc::default();
        let node = Rc::new(Cell::new(None));
        let focus = Rc::new(Cell::new(None));
        let (heard, built, focused) = (pressed.clone(), node.clone(), focus.clone());
        let size = geometry_core::Size::new(100.0, 60.0);
        let canvas = crate::SurfaceCanvas::new(size, move || {
            let mut link = StyledContainer::new(
                LayoutStyle::new().width(100.0).height(height),
                |_| RectStyle::default(),
                vec![],
            )?
            .on_press(move |press| heard.borrow_mut().push(press));
            if presented {
                link = link.presented(Role::Button, || {});
            }
            let link = link.to(|| Destination::Route(projects()));
            built.set(Some(link.layout_node()));
            focused.set(link.focus_id());
            let column = StyledContainer::new(
                LayoutStyle::new().width(100.0).height(60.0),
                |_| RectStyle::default(),
                vec![Box::new(link) as Box<dyn LayoutItem>],
            )?;
            Ok(Box::new(column) as Box<dyn LayoutItem>)
        })
        .unwrap();
        canvas.lay_out(size);
        Self {
            canvas,
            pressed,
            node,
            focus,
        }
    }

    fn press(&self, at: (f64, f64), button: PointerButton, delivery: Delivery) {
        self.press_counted(at, button, delivery, None);
    }

    fn press_counted(
        &self,
        (x, y): (f64, f64),
        button: PointerButton,
        delivery: Delivery,
        count: Option<PressCount>,
    ) {
        for event in [
            Event::PointerPressed {
                x,
                y,
                button,
                source: PointerSource::Mouse,
                count,
            },
            Event::PointerReleased {
                x,
                y,
                button,
                source: PointerSource::Mouse,
                delivery,
            },
        ] {
            self.canvas.dispatch(&event);
        }
    }

    fn reported(&self, followed_by: platform_core::FollowedBy, by: ActivatedBy) -> EventResult {
        let box_id = renderer_core::ElementId(self.node.get().expect("built").into());
        self.canvas.dispatch_box_event(&Event::BoxActivated {
            box_id,
            followed_by,
            by,
        })
    }

    fn performed(&self) -> bool {
        let id = self.focus.get().expect("a control");
        self.canvas
            .with_entered(|| focus::perform(id, focus::AccessAction::Activate))
    }

    /// How often the link did what it does, and how often it was followed.
    fn activations(&self) -> (usize, usize) {
        (self.pressed.borrow().len(), location_history().len() - 1)
    }
}

const IN_PLACE: platform_core::FollowedBy =
    platform_core::FollowedBy::App(platform_core::LinkOpening::InPlace);

fn in_document<R>(run: impl FnOnce() -> R) -> R {
    let was = ui_tree::set_element_capture(true);
    let ran = run();
    ui_tree::set_element_capture(was);
    ran
}

#[test]
fn a_tap_on_a_link_that_does_something_does_it_once_and_follows_once() {
    let link = PressedLink::new(40.0, false);
    link.press((10.0, 10.0), PointerButton::Primary, Delivery::Direct);
    assert_eq!(link.activations(), (1, 1));
}

#[test]
fn enter_on_a_link_that_does_something_does_it_once_and_follows_once() {
    let link = PressedLink::new(40.0, false);
    link.canvas.with_entered(focus::focus_next);
    link.canvas
        .dispatch(&key(NamedKey::Enter, Delivery::Direct));
    assert_eq!(link.activations(), (1, 1));
}

#[test]
fn a_reader_activating_a_link_that_does_something_does_it_once_and_follows_once() {
    let link = PressedLink::new(40.0, false);
    assert!(link.performed());
    assert_eq!(link.activations(), (1, 1));
}

#[test]
fn a_middle_press_on_a_link_that_does_something_does_it_once_and_opens_it_beside() {
    let opened = opened();
    let link = PressedLink::new(40.0, false);
    link.press((10.0, 10.0), PointerButton::Auxiliary, Delivery::Direct);
    assert_eq!(link.activations(), (1, 0));
    assert!(
        opened
            .beside
            .lock()
            .unwrap()
            .contains(&"/projects".to_string())
    );
    link.press((10.0, 10.0), PointerButton::Secondary, Delivery::Direct);
    assert_eq!(
        link.activations(),
        (1, 0),
        "the secondary button activates nothing"
    );
}

#[test]
fn a_link_s_on_press_is_told_whether_the_link_then_opens_in_place_or_beside() {
    opened();
    let link = PressedLink::new(40.0, false);
    link.press((10.0, 10.0), PointerButton::Primary, Delivery::Direct);
    link.press((10.0, 10.0), PointerButton::Auxiliary, Delivery::Direct);
    in_document(|| {
        link.reported(
            platform_core::FollowedBy::Surface,
            ActivatedBy::Pointer(PressCount::ONE),
        )
    });
    let opens: Vec<_> = link
        .pressed
        .borrow()
        .iter()
        .map(|press| press.opens)
        .collect();
    assert_eq!(
        opens,
        [
            Some(platform_core::LinkOpening::InPlace),
            Some(platform_core::LinkOpening::Beside),
            Some(platform_core::LinkOpening::Beside),
        ]
    );
}

/// The count is the run's on the box, by either button that follows the link, and a document's own count where its element was pressed; Enter and a reader make no press of a run.
#[test]
fn a_link_s_on_press_is_told_which_press_of_a_run_it_is() {
    opened();
    let link = PressedLink::new(40.0, false);
    let at = (10.0, 10.0);
    for (button, count) in [
        (PointerButton::Primary, PressCount::ONE),
        (PointerButton::Primary, PressCount::TWO),
        (PointerButton::Auxiliary, PressCount::ONE),
        (PointerButton::Auxiliary, PressCount::TWO),
    ] {
        link.press_counted(at, button, Delivery::Direct, Some(count));
    }
    link.performed();
    in_document(|| {
        link.press_counted(
            at,
            PointerButton::Primary,
            Delivery::Document,
            Some(PressCount::ONE),
        );
        link.reported(IN_PLACE, ActivatedBy::Pointer(PressCount::ONE));
        link.reported(IN_PLACE, ActivatedBy::Pointer(PressCount::TWO));
        link.reported(IN_PLACE, ActivatedBy::Key);
    });
    let counts: Vec<_> = link
        .pressed
        .borrow()
        .iter()
        .map(|press| press.count)
        .collect();
    let (one, two) = (Some(PressCount::ONE), Some(PressCount::TWO));
    assert_eq!(counts, [one, two, one, two, None, one, two, None]);
}

#[test]
fn a_press_on_a_box_that_is_no_link_is_told_it_opens_nothing() {
    reset_layout_runtime();
    focus::clear();
    let opens: Rc<RefCell<Vec<Option<platform_core::LinkOpening>>>> = Rc::default();
    let heard = opens.clone();
    let (mut pressed, _built) = OwnedBuild::run(|| {
        StyledContainer::new(
            LayoutStyle::new().width(100.0).height(40.0),
            |_| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .on_press(move |press| heard.borrow_mut().push(press.opens))
    });
    compute_layout(
        pressed.layout_node(),
        AvailableSpace::Definite(100.0),
        AvailableSpace::Definite(40.0),
    )
    .unwrap();
    tap(&mut pressed, Delivery::Direct);
    assert_eq!(*opens.borrow(), [None]);
}

#[test]
fn a_document_s_tap_on_a_link_s_element_does_it_once_and_follows_once_when_reported() {
    let link = PressedLink::new(40.0, false);
    in_document(|| {
        link.press((10.0, 10.0), PointerButton::Primary, Delivery::Document);
        assert_eq!(
            link.activations(),
            (0, 0),
            "the tap reached the element, which reports it"
        );
        link.press((10.0, 10.0), PointerButton::Auxiliary, Delivery::Document);
        assert_eq!(link.activations(), (0, 0));
        assert_eq!(
            link.reported(IN_PLACE, ActivatedBy::Pointer(PressCount::ONE)),
            EventResult::Handled
        );
    });
    assert_eq!(link.activations(), (1, 1));
}

#[test]
fn a_document_s_enter_on_a_link_s_element_does_it_once_and_follows_once_when_reported() {
    let link = PressedLink::new(40.0, false);
    link.canvas.with_entered(focus::focus_next);
    in_document(|| {
        assert_eq!(
            link.canvas
                .dispatch(&key(NamedKey::Enter, Delivery::Document)),
            EventResult::Handled
        );
        assert_eq!(link.activations(), (0, 0));
        assert_eq!(
            link.reported(IN_PLACE, ActivatedBy::Key),
            EventResult::Handled
        );
    });
    assert_eq!(link.activations(), (1, 1));
}

#[test]
fn a_tap_delivered_to_the_app_alone_on_a_document_s_link_does_it_once_and_follows_once() {
    let link = PressedLink::new(40.0, false);
    in_document(|| link.press((10.0, 10.0), PointerButton::Primary, Delivery::Direct));
    assert_eq!(link.activations(), (1, 1));
}

#[test]
fn enter_delivered_to_the_app_alone_on_a_document_s_link_does_it_once_and_follows_once() {
    let link = PressedLink::new(40.0, false);
    link.canvas.with_entered(focus::focus_next);
    in_document(|| {
        link.canvas
            .dispatch(&key(NamedKey::Enter, Delivery::Direct))
    });
    assert_eq!(link.activations(), (1, 1));
}

#[test]
fn a_link_activated_through_focus_in_a_document_does_it_once_and_follows_once() {
    let link = PressedLink::new(40.0, false);
    in_document(|| assert!(link.performed()));
    assert_eq!(link.activations(), (1, 1));
}

#[test]
fn a_link_the_browser_followed_itself_still_does_what_it_does_and_goes_nowhere_more() {
    let link = PressedLink::new(40.0, false);
    in_document(|| {
        link.reported(
            platform_core::FollowedBy::Surface,
            ActivatedBy::Pointer(PressCount::ONE),
        )
    });
    assert_eq!(link.activations(), (1, 0));
}

#[test]
fn a_document_s_tap_in_the_target_grown_past_a_link_does_it_once_and_follows_once() {
    let link = PressedLink::new(10.0, false);
    in_document(|| link.press((10.0, 14.0), PointerButton::Primary, Delivery::Document));
    assert_eq!(link.activations(), (1, 1));
}

#[test]
fn a_link_an_owner_presents_in_a_document_does_it_once_and_follows_once_when_activated_for_it() {
    let link = PressedLink::new(40.0, true);
    in_document(|| assert!(link.performed()));
    assert_eq!(link.activations(), (1, 1));
}

#[test]
fn a_control_a_document_says_a_reader_pressed_is_pressed_by_it_link_or_not() {
    let link = PressedLink::new(40.0, false);
    in_document(|| {
        for by in [
            ActivatedBy::Pointer(PressCount::ONE),
            ActivatedBy::Key,
            ActivatedBy::Reader,
        ] {
            link.reported(IN_PLACE, by);
        }
    });
    let by: Vec<_> = link.pressed.borrow().iter().map(|press| press.by).collect();
    use crate::PressedBy::{Key, Mouse, Reader};
    assert_eq!(by, [Mouse, Key, Reader]);

    reset_layout_runtime();
    let pressed: Rc<RefCell<Vec<crate::Press>>> = Rc::default();
    let heard = pressed.clone();
    let button = StyledContainer::new(
        LayoutStyle::new().width(100.0).height(40.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .on_press(move |press| heard.borrow_mut().push(press))
    .stop(Role::Button);
    let box_id = renderer_core::ElementId(button.layout_node().into());
    assert!(activate_box(box_id, IN_PLACE, ActivatedBy::Reader));
    assert_eq!(
        *pressed.borrow(),
        [crate::Press {
            opens: None,
            count: None,
            by: Reader,
        }]
    );
    assert_eq!(focus::current(), button.focus_id(), "as a tap leaves it");

    let button = button.disabled(|| true);
    assert!(!activate_box(box_id, IN_PLACE, ActivatedBy::Reader));
    assert_eq!(pressed.borrow().len(), 1);
    drop(button);
}
