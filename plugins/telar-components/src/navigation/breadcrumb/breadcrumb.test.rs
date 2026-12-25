use std::time::Duration;

use telar::__markup::{MarkupCall, markup};
use telar::preview::{Layout, Play, PreviewContext, PreviewEntry, Query, by_role, by_text};
use telar::testing::{Scoped, mount, route};
use telar::{
    BorderKind, Children, ComponentList, DrawCommand, Event, Key, LayoutError, LayoutItem, Link,
    Location, NamedKey, Point, Rect, Role, Transform, relayout_if_dirty,
};

use crate::collections::list::list::{ItemProps, item};
use crate::navigation::breadcrumb::context::left_out;
use crate::overlays::menu::menu::{MenuProps, menu};
use crate::shared::declared_rows::{NoKey, Rows};
use crate::{BreadcrumbItemProps, BreadcrumbProps, breadcrumb, breadcrumb_item};

type Built = Result<Box<dyn LayoutItem>, LayoutError>;

const LONG: &str = "Exported frames for the spring campaign, final review copy";

fn page(segment: &str) -> Location {
    Location::root().segment(segment)
}

/// A crumb called `label` linking to the page named after it.
fn level(label: &'static str) -> Built {
    breadcrumb_item(
        BreadcrumbItemProps::props()
            .label(label)
            .to(page(label))
            .build(),
    )
}

/// A crumb called `label` that neither goes nor runs anything, as the page shown is.
fn words(label: &'static str) -> Built {
    breadcrumb_item(BreadcrumbItemProps::props().label(label).build())
}

/// Crumbs linking to the pages named after them, the last one the page shown.
fn path(labels: &'static [&'static str]) -> Children {
    Children::new(move || {
        let (last, levels) = labels.split_last().expect("a path has a page shown");
        levels
            .iter()
            .map(|label| level(label))
            .chain([words(last)])
            .collect()
    })
}

fn trail(labels: &'static [&'static str]) -> Built {
    breadcrumb(BreadcrumbProps::props().children(path(labels)).build())
}

/// `build` centered on a canvas `width` wide, in `locale`.
fn played_in(
    build: fn(&PreviewContext) -> Built,
    width: f32,
    locale: &'static telar::LocaleTag,
) -> Play {
    crate::test_support::fresh_layout_runtime();
    let entry = PreviewEntry::new(
        "test--breadcrumb--behavior",
        "breadcrumb",
        "behavior",
        build,
    )
    .layout(Layout::Centered)
    .viewport(width, 240.0)
    .locale(locale);
    Play::mount(&entry).unwrap_or_else(|error| panic!("the breadcrumb mounts: {error}"))
}

fn played(build: fn(&PreviewContext) -> Built, width: f32) -> Play {
    played_in(build, width, const { &telar::locale_tag!("en") })
}

fn link(name: &str) -> Query {
    by_role(Role::Link(Link::default())).named(name)
}

fn button(name: &str) -> Query {
    by_role(Role::Button).named(name)
}

fn crumb(name: &str) -> Query {
    by_role(Role::ListItem).named(name)
}

fn row(name: &str) -> Query {
    by_role(Role::MenuItem).named(name)
}

fn hint(words: &str) -> Query {
    by_role(Role::Label).named(words)
}

fn three(_: &PreviewContext) -> Built {
    trail(&["Home", "Components", "Breadcrumb"])
}

fn five(_: &PreviewContext) -> Built {
    trail(&[
        "Home",
        "Projects",
        "Brand refresh",
        "Version history",
        "Frame 1",
    ])
}

#[test]
fn a_reader_hears_a_named_region_holding_a_list_whose_last_crumb_is_the_page_shown() {
    let mut play = played(three, 800.0);
    play.expect(by_role(Role::Navigation).named("Breadcrumb"))
        .unwrap();
    play.expect(by_role(Role::List)).unwrap();
    play.expect(link("Home")).unwrap();
    play.expect(link("Components")).unwrap();
    play.expect_current(crumb("Breadcrumb"), true).unwrap();
    play.expect_absent(link("Breadcrumb")).unwrap();
}

#[test]
fn the_region_is_called_by_its_label() {
    fn labelled(_: &PreviewContext) -> Built {
        breadcrumb(
            BreadcrumbProps::props()
                .label("Folders")
                .children(path(&["Home", "Drafts"]))
                .build(),
        )
    }
    let mut play = played(labelled, 800.0);
    play.expect(by_role(Role::Navigation).named("Folders"))
        .unwrap();
}

#[test]
fn the_levels_above_are_tab_stops_followed_on_enter_and_the_page_shown_is_none() {
    let mut play = played(three, 800.0);
    play.tab().unwrap();
    play.expect_focused(link("Home")).unwrap();
    play.tab().unwrap();
    play.expect_focused(link("Components")).unwrap();
    play.press(Key::Named(NamedKey::Enter)).unwrap();
    play.expect_followed(page("Components")).unwrap();
    assert!(
        play.tab().is_err(),
        "the page shown is no stop, so Tab leaves the canvas past the last level"
    );
}

#[test]
fn a_crumb_with_only_a_press_is_a_button_that_runs_it() {
    fn pressed(ctx: &PreviewContext) -> Built {
        let actions = ctx.actions();
        breadcrumb(
            BreadcrumbProps::props()
                .children(Children::new(move || {
                    Ok(vec![
                        breadcrumb_item(
                            BreadcrumbItemProps::props()
                                .label("Inbox")
                                .on_press(move |_| actions.log("back", Vec::new()))
                                .build(),
                        )?,
                        words("Message")?,
                    ])
                }))
                .build(),
        )
    }
    let mut play = played(pressed, 800.0);
    play.click(button("Inbox")).unwrap();
    assert_eq!(play.actions().count_of("back"), 1);
}

#[test]
fn a_crumb_that_neither_goes_nor_runs_anything_is_words() {
    fn idle(_: &PreviewContext) -> Built {
        breadcrumb(
            BreadcrumbProps::props()
                .children(Children::new(|| {
                    Ok(vec![level("Home")?, words("Archive")?, words("Report")?])
                }))
                .build(),
        )
    }
    let mut play = played(idle, 800.0);
    play.expect(by_text("Archive")).unwrap();
    play.expect_absent(link("Archive")).unwrap();
    play.expect_absent(button("Archive")).unwrap();
    play.expect_current(crumb("Report"), true).unwrap();
}

#[test]
fn a_separator_is_never_heard() {
    fn slashed(_: &PreviewContext) -> Built {
        breadcrumb(
            BreadcrumbProps::props()
                .separator(crate::test_support::text_body("/"))
                .children(path(&["Assets", "Icons", "arrow-left.svg"]))
                .build(),
        )
    }
    let mut play = played(slashed, 800.0);
    play.expect(link("Icons")).unwrap();
    play.expect_absent(by_text("/")).unwrap();
}

/// How far the keyboard's ring on the crumb holding `words` stands from those words, and from the nearest separator mark on each side of it.
fn ring_clearance(play: &Play, words: &str) -> (f32, [f32; 2]) {
    let mut matrices = vec![Transform::IDENTITY];
    let mut ring = None;
    let mut text = None;
    let mut marks = Vec::new();
    let place = |matrix: &Transform, rect: Rect| {
        let from = matrix.apply(Point::new(rect.x, rect.y));
        Rect::new(from.x, from.y, rect.width, rect.height)
    };
    for command in play.frame().commands.iter() {
        let matrix = *matrices.last().expect("a matrix");
        match command {
            DrawCommand::PushMatrix { transform } => matrices.push(transform.then(matrix)),
            DrawCommand::PopMatrix => {
                matrices.pop();
            }
            DrawCommand::Rect { rect, style }
                if ring.is_none()
                    && style
                        .border
                        .is_some_and(|border| border.kind == BorderKind::FocusRing) =>
            {
                ring = Some(place(&matrix, *rect));
            }
            DrawCommand::Text {
                text: drawn, rect, ..
            } if &**drawn == words => {
                text = Some(place(&matrix, *rect));
            }
            DrawCommand::Path { data, .. } => {
                marks.extend(data.bounds().map(|bounds| place(&matrix, bounds)));
            }
            _ => {}
        }
    }
    let ring = ring.expect("the keyboard's ring is drawn");
    let text = text.expect("the crumb's words are drawn");
    let before = marks
        .iter()
        .filter(|mark| mark.x + mark.width <= ring.x)
        .map(|mark| ring.x - (mark.x + mark.width))
        .fold(f32::INFINITY, f32::min);
    let after = marks
        .iter()
        .filter(|mark| mark.x >= ring.x + ring.width)
        .map(|mark| mark.x - (ring.x + ring.width))
        .fold(f32::INFINITY, f32::min);
    (text.x - ring.x, [before, after])
}

#[test]
fn the_keyboard_s_ring_on_a_crumb_stands_clear_of_the_separators_beside_it() {
    let mut play = played(three, 800.0);
    play.tab().unwrap();
    play.tab().unwrap();
    play.expect_focused(link("Components")).unwrap();
    let (inside, beside) = ring_clearance(&play, "Components");
    for (side, space) in ["before", "after"].into_iter().zip(beside) {
        assert!(
            space.is_finite() && space >= inside,
            "the separator {side} the ring stands {space}px from it, nearer than the crumb's own words at {inside}px"
        );
    }
}

#[test]
fn the_crumbs_that_do_not_fit_are_left_out_behind_a_button_listing_them() {
    let mut play = played(five, 360.0);
    play.expect(link("Home")).unwrap();
    play.expect(link("Version history")).unwrap();
    play.expect_current(crumb("Frame 1"), true).unwrap();
    play.expect_absent(link("Projects")).unwrap();
    play.expect_absent(link("Brand refresh")).unwrap();
    play.click(button("Show path")).unwrap();
    play.expect(row("Projects")).unwrap();
    play.expect(row("Brand refresh")).unwrap();
    play.click(row("Brand refresh")).unwrap();
    play.expect_followed(page("Brand refresh")).unwrap();
    play.expect_focused(button("Show path")).unwrap();
}

#[test]
fn every_crumb_is_drawn_where_they_all_fit() {
    let mut play = played(five, 800.0);
    for name in ["Home", "Projects", "Brand refresh", "Version history"] {
        play.expect(link(name)).unwrap();
    }
    play.expect_absent(button("Show path")).unwrap();
}

#[test]
fn past_its_most_items_it_keeps_the_first_and_the_last_ones() {
    fn capped(_: &PreviewContext) -> Built {
        breadcrumb(
            BreadcrumbProps::props()
                .max_items(3)
                .children(path(&["Home", "Projects", "Pages", "Landing", "Frame 1"]))
                .build(),
        )
    }
    let mut play = played(capped, 800.0);
    play.expect(link("Home")).unwrap();
    play.expect(link("Landing")).unwrap();
    play.expect_current(crumb("Frame 1"), true).unwrap();
    play.expect_absent(link("Projects")).unwrap();
    play.expect_absent(link("Pages")).unwrap();
    play.click(button("Show path")).unwrap();
    play.expect(row("Projects")).unwrap();
    play.expect(row("Pages")).unwrap();
}

#[test]
fn a_crumb_left_out_that_does_nothing_is_a_disabled_row() {
    fn idle_middle(_: &PreviewContext) -> Built {
        breadcrumb(
            BreadcrumbProps::props()
                .max_items(2)
                .children(Children::new(|| {
                    Ok(vec![level("Home")?, words("Archive")?, words("Report")?])
                }))
                .build(),
        )
    }
    let mut play = played(idle_middle, 800.0);
    play.click(button("Show path")).unwrap();
    play.expect_disabled(row("Archive"), true).unwrap();
}

#[test]
fn the_page_shown_cut_short_shows_its_words_whole_as_the_pointer_rests_on_it() {
    fn long(_: &PreviewContext) -> Built {
        trail(&["Assets", LONG])
    }
    let mut play = played(long, 420.0);
    play.expect_current(crumb(LONG), true).unwrap();
    play.expect_absent(hint(LONG)).unwrap();
    play.hover(crumb(LONG)).unwrap();
    play.advance(Duration::from_secs(1)).unwrap();
    play.expect(hint(LONG)).unwrap();
}

#[test]
fn the_page_shown_drawn_whole_shows_no_hint() {
    let mut play = played(three, 800.0);
    play.hover(crumb("Breadcrumb")).unwrap();
    play.advance(Duration::from_secs(1)).unwrap();
    play.expect_absent(hint("Breadcrumb")).unwrap();
}

/// Rows named by their labels, reporting nothing.
fn rows(labels: &'static [&'static str]) -> Rows<NoKey> {
    markup(move |rows| {
        for label in labels {
            MarkupCall::call(rows, ItemProps::props().label(*label).build(), item)?;
        }
        Ok(())
    })
}

/// A path whose middle crumb, "Brand refresh", stands in the trigger of a menu of the other projects, built with `to` on that crumb where `goes`.
fn with_a_menu(goes: bool) -> Children {
    Children::new(move || {
        let switcher = menu(
            MenuProps::props()
                .trigger(Children::one(move || {
                    let props = BreadcrumbItemProps::props().label("Brand refresh");
                    breadcrumb_item(match goes {
                        true => props.to(page("brand-refresh")).build(),
                        false => props.build(),
                    })
                }))
                .children(rows(&["Onboarding", "Pricing"]))
                .build(),
        )?;
        Ok(vec![level("Projects")?, switcher, words("Frame 1")?])
    })
}

#[test]
fn a_crumb_in_a_menu_trigger_opens_the_menu() {
    fn switching(_: &PreviewContext) -> Built {
        breadcrumb(
            BreadcrumbProps::props()
                .children(with_a_menu(false))
                .build(),
        )
    }
    let mut play = played(switching, 800.0);
    play.expect_expanded(button("Brand refresh"), false)
        .unwrap();
    play.click(button("Brand refresh")).unwrap();
    play.expect_expanded(button("Brand refresh"), true).unwrap();
    play.expect(row("Onboarding")).unwrap();
    play.expect(row("Pricing")).unwrap();
}

/// Whether building `build` in a fresh runtime is refused.
fn refused(build: impl FnOnce() -> Built) -> bool {
    crate::test_support::fresh_layout_runtime();
    *telar::testing::scoped(|| build().is_err())
}

#[test]
fn a_crumb_in_a_menu_trigger_that_goes_somewhere_is_refused() {
    assert!(
        refused(|| breadcrumb(BreadcrumbProps::props().children(with_a_menu(true)).build())),
        "a crumb opening a menu goes nowhere"
    );
}

#[test]
fn a_crumb_outside_a_breadcrumb_is_refused() {
    assert!(refused(|| words("Home")), "a crumb stands in a breadcrumb");
}

#[test]
fn fewer_than_two_most_items_is_refused() {
    assert!(
        refused(|| {
            breadcrumb(
                BreadcrumbProps::props()
                    .max_items(1)
                    .children(path(&["Home", "Drafts"]))
                    .build(),
            )
        }),
        "the first crumb and the page shown always stay"
    );
}

#[test]
fn the_region_and_the_button_for_the_crumbs_left_out_are_named_in_the_locale() {
    fn capped(_: &PreviewContext) -> Built {
        breadcrumb(
            BreadcrumbProps::props()
                .max_items(2)
                .children(path(&["Inicio", "Proyectos", "Marco 1"]))
                .build(),
        )
    }
    let mut play = played_in(capped, 800.0, const { &telar::locale_tag!("es") });
    play.expect(by_role(Role::Navigation).named("Ruta de navegación"))
        .unwrap();
    play.expect(button("Mostrar ruta")).unwrap();
}

struct Window {
    tree: Scoped<ComponentList>,
}

impl Window {
    fn new(width: u32, build: fn() -> Built) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        let tree = mount(move || build().expect("the breadcrumb builds"), width, 200);
        let window = Self { tree };
        window.settle();
        window
    }

    fn settle(&self) {
        for _ in 0..6 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn resize(&mut self, width: u32) {
        telar::backend::set_surface_size(telar::Size::new(width as f32, 200.0));
        route(&mut self.tree, &Event::WindowResized { width, height: 200 });
        self.settle();
    }

    /// The names of the links and buttons a reader meets, in order.
    fn controls(&self) -> Vec<String> {
        relayout_if_dirty();
        telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .filter(|node| node.role == Role::Button || node.role.link().is_some())
            .map(|node| node.name)
            .collect()
    }
}

#[test]
fn the_crumbs_left_out_come_back_as_the_room_does() {
    let mut window = Window::new(360, || {
        trail(&[
            "Home",
            "Projects",
            "Brand refresh",
            "Version history",
            "Frame 1",
        ])
    });
    assert_eq!(window.controls(), ["Home", "Show path", "Version history"]);
    window.resize(800);
    assert_eq!(
        window.controls(),
        ["Home", "Projects", "Brand refresh", "Version history"]
    );
    window.resize(360);
    assert_eq!(window.controls(), ["Home", "Show path", "Version history"]);
}

#[test]
fn nothing_is_left_out_while_every_crumb_fits_and_there_are_no_more_than_the_most() {
    assert_eq!(left_out(&[50.0, 60.0, 70.0], 30.0, 180.0, None), None);
    assert_eq!(left_out(&[50.0, 60.0, 70.0], 30.0, 180.0, Some(3)), None);
    assert_eq!(left_out(&[50.0, 400.0], 30.0, 100.0, None), None);
}

#[test]
fn the_first_and_as_many_of_the_last_crumbs_as_fit_stay() {
    let widths = [50.0, 60.0, 70.0, 80.0, 90.0];
    assert_eq!(left_out(&widths, 30.0, 250.0, None), Some(1..3));
    assert_eq!(left_out(&widths, 30.0, 170.0, None), Some(1..4));
    assert_eq!(left_out(&widths, 30.0, 100.0, None), Some(1..4));
}

#[test]
fn past_the_most_items_the_first_and_the_last_ones_stay_though_more_would_fit() {
    let widths = [50.0, 60.0, 70.0, 80.0, 90.0];
    assert_eq!(left_out(&widths, 30.0, 1000.0, Some(3)), Some(1..3));
    assert_eq!(left_out(&widths, 30.0, 1000.0, Some(2)), Some(1..4));
}
