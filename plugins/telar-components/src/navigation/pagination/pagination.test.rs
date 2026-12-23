use std::cell::RefCell;
use std::rc::Rc;

use telar::testing::{Scoped, mount, named, press, release, route};
use telar::{
    AccessNode, ComponentList, DrawCommand, Event, Link, Location, NamedKey, Role, RwSignal,
    locale_tag, relayout_if_dirty, set_locale, signal,
};

use crate::{PageTarget, PaginationParts, PaginationProps, pagination};

/// A desktop window: wider than the theme's breakpoint.
const WIDE: (u32, u32) = (800, 200);
/// A phone held upright: narrower than the theme's breakpoint.
const NARROW: (u32, u32) = (360, 640);

const PREVIOUS: &str = "Go to previous page";
const NEXT: &str = "Go to next page";

struct Mounted {
    tree: Scoped<ComponentList>,
}

impl Mounted {
    fn new(size: (u32, u32), props: impl Fn() -> PaginationProps + 'static) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::focus::clear();
        telar::testing::reset_keyboard();
        let tree = mount(
            move || pagination(props()).expect("the pagination builds"),
            size.0,
            size.1,
        );
        let mounted = Self { tree };
        mounted.settle();
        mounted
    }

    /// `pages` pages showing `value`, on a wide window.
    fn of(pages: usize, value: RwSignal<usize>) -> Self {
        Self::new(WIDE, move || {
            PaginationProps::props().pages(pages).value(value).build()
        })
    }

    fn settle(&self) {
        for _ in 0..3 {
            relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn send(&mut self, events: &[Event]) {
        for event in events {
            route(&mut self.tree, event);
            self.settle();
        }
    }

    fn nodes(&self) -> Vec<AccessNode> {
        relayout_if_dirty();
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn named(&self, name: &str) -> AccessNode {
        self.nodes()
            .into_iter()
            .find(|node| node.name == name)
            .unwrap_or_else(|| panic!("`{name}` is read"))
    }

    fn press_on(&mut self, name: &str) {
        let rect = self.named(name).rect;
        let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        self.send(&[press(x, y), release(x, y)]);
    }

    fn key(&mut self, key: NamedKey) {
        self.send(&[named(key)]);
    }

    fn focused(&self) -> Option<String> {
        self.nodes()
            .into_iter()
            .find(|node| node.focused)
            .map(|node| node.name)
    }

    fn current(&self) -> Vec<String> {
        self.nodes()
            .into_iter()
            .filter(|node| node.current.is_some())
            .map(|node| node.name)
            .collect()
    }

    fn enabled(&self, name: &str) -> bool {
        self.named(name).enabled
    }

    /// The names of the controls a reader meets, in reading order.
    fn controls(&self) -> Vec<String> {
        self.nodes()
            .into_iter()
            .filter(|node| matches!(node.role, Role::Button | Role::Link(_)))
            .map(|node| node.name)
            .collect()
    }

    /// The numbers a reader meets, the pages named "Page n", in reading order.
    fn numbers(&self) -> Vec<usize> {
        self.controls()
            .iter()
            .filter_map(|name| name.strip_prefix("Page ")?.parse().ok())
            .collect()
    }

    fn drawn(&self) -> Vec<String> {
        self.tree
            .commands()
            .iter()
            .filter_map(|command| match command {
                DrawCommand::Text { text, .. } => Some(text.to_string()),
                _ => None,
            })
            .collect()
    }

    fn gaps_drawn(&self) -> usize {
        self.drawn().iter().filter(|text| *text == "…").count()
    }
}

#[test]
fn the_first_and_last_pages_stay_with_the_pages_around_the_one_shown() {
    let value = signal(1usize);
    let mounted = Mounted::of(10, value);
    assert_eq!(mounted.numbers(), [1, 2, 3, 4, 5, 10]);
    assert_eq!(mounted.gaps_drawn(), 1);
    value.set(5);
    mounted.settle();
    assert_eq!(mounted.numbers(), [1, 4, 5, 6, 10]);
    assert_eq!(mounted.gaps_drawn(), 2);
    value.set(10);
    mounted.settle();
    assert_eq!(mounted.numbers(), [1, 6, 7, 8, 9, 10]);
    assert_eq!(mounted.gaps_drawn(), 1);
}

/// The row keeps its width as the page shown moves, so Previous and Next stay under the pointer: a number takes the place a gap would leave for a single page.
#[test]
fn every_page_shows_where_they_fit_and_a_gap_never_stands_for_one_page() {
    let mounted = Mounted::of(7, signal(4usize));
    assert_eq!(mounted.numbers(), [1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(mounted.gaps_drawn(), 0);

    drop(mounted);
    let value = signal(4usize);
    let mounted = Mounted::of(8, value);
    assert_eq!(mounted.numbers(), [1, 2, 3, 4, 5, 8]);
    for page in 1..=8 {
        value.set(page);
        mounted.settle();
        assert_eq!(
            mounted.numbers().len() + mounted.gaps_drawn(),
            7,
            "the same places with page {page} shown"
        );
    }
}

#[test]
fn more_pages_around_the_one_shown_are_numbered_when_asked() {
    let mounted = Mounted::new(WIDE, || {
        PaginationProps::props()
            .pages(20usize)
            .value(signal(10usize))
            .around(2)
            .build()
    });
    assert_eq!(mounted.numbers(), [1, 8, 9, 10, 11, 12, 20]);
}

#[test]
fn a_reader_hears_a_region_of_navigation_holding_named_controls_and_no_ellipsis() {
    let mounted = Mounted::of(10, signal(5usize));
    let region = mounted.named("Pagination");
    assert_eq!(region.role, Role::Navigation);
    assert!(
        mounted.nodes().iter().any(|node| node.role == Role::List),
        "the controls are a list"
    );
    let controls = mounted.controls();
    assert_eq!(controls.first().map(String::as_str), Some(PREVIOUS));
    assert_eq!(controls.last().map(String::as_str), Some(NEXT));
    assert_eq!(mounted.current(), ["Page 5"]);
    assert!(mounted.drawn().contains(&"…".to_string()));
    assert!(
        mounted.nodes().iter().all(|node| node.name != "…"),
        "the ellipsis is not heard"
    );
    let drawn = mounted.drawn();
    assert!(drawn.contains(&"Previous".to_string()) && drawn.contains(&"Next".to_string()));
}

#[test]
fn previous_and_next_are_unavailable_at_the_ends() {
    let value = signal(1usize);
    let mounted = Mounted::of(3, value);
    assert!(!mounted.enabled(PREVIOUS));
    assert!(mounted.enabled(NEXT));
    value.set(3);
    mounted.settle();
    assert!(mounted.enabled(PREVIOUS));
    assert!(!mounted.enabled(NEXT));
}

#[test]
fn a_press_moves_the_page_and_tells_of_the_persons_changes_alone() {
    let value = signal(2usize);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let mut mounted = Mounted::new(WIDE, {
        let heard = heard.clone();
        move || {
            let heard = heard.clone();
            PaginationProps::props()
                .pages(10usize)
                .value(value)
                .on_change(move |page| heard.borrow_mut().push(page))
                .build()
        }
    });
    mounted.press_on("Page 4");
    mounted.press_on(NEXT);
    mounted.press_on("Page 5");
    mounted.press_on(PREVIOUS);
    assert_eq!(value.get(), 4);
    assert_eq!(
        *heard.borrow(),
        [4, 5, 4],
        "the page shown already is no change"
    );
    value.set(9);
    mounted.settle();
    assert_eq!(mounted.current(), ["Page 9"]);
    assert_eq!(
        heard.borrow().len(),
        3,
        "the app's write is not the person's"
    );
}

#[test]
fn a_page_past_the_last_is_shown_as_the_last() {
    let mounted = Mounted::of(4, signal(9usize));
    assert_eq!(mounted.current(), ["Page 4"]);
    assert!(!mounted.enabled(NEXT));
}

#[test]
fn left_unbound_it_starts_on_the_first_page_and_keeps_its_own() {
    let mut mounted = Mounted::new(WIDE, || PaginationProps::props().pages(5usize).build());
    assert_eq!(mounted.current(), ["Page 1"]);
    mounted.press_on(NEXT);
    assert_eq!(mounted.current(), ["Page 2"]);
}

#[test]
fn the_keyboard_moves_to_the_page_shown_as_next_turns_unavailable_under_it() {
    let mut mounted = Mounted::of(10, signal(9usize));
    mounted.press_on(NEXT);
    assert_eq!(mounted.current(), ["Page 10"]);
    assert_eq!(
        mounted.focused().as_deref(),
        Some("Page 10"),
        "after a press"
    );

    drop(mounted);
    let mut mounted = Mounted::of(10, signal(2usize));
    mounted.key(NamedKey::Tab);
    assert_eq!(mounted.focused().as_deref(), Some(PREVIOUS));
    mounted.key(NamedKey::Enter);
    assert_eq!(mounted.current(), ["Page 1"]);
    assert_eq!(mounted.focused().as_deref(), Some("Page 1"), "after Enter");
    mounted.key(NamedKey::Tab);
    assert_eq!(
        mounted.focused().as_deref(),
        Some("Page 2"),
        "and Tab goes on from there"
    );
}

#[test]
fn with_no_numbers_the_keyboard_moves_to_the_other_arrow() {
    let mut mounted = Mounted::new(WIDE, || {
        PaginationProps::props()
            .pages(2usize)
            .value(signal(1usize))
            .parts(PaginationParts::Arrows)
            .build()
    });
    assert!(mounted.numbers().is_empty());
    mounted.press_on(NEXT);
    assert_eq!(mounted.focused().as_deref(), Some(PREVIOUS));
}

#[test]
fn a_pressed_page_keeps_the_keyboard_as_the_numbers_around_it_change() {
    let mut mounted = Mounted::of(10, signal(1usize));
    mounted.press_on("Page 5");
    assert_eq!(mounted.numbers(), [1, 4, 5, 6, 10]);
    assert_eq!(mounted.focused().as_deref(), Some("Page 5"));
    mounted.key(NamedKey::Tab);
    assert_eq!(mounted.focused().as_deref(), Some("Page 6"));
}

#[test]
fn with_no_total_next_goes_on_while_there_is_more() {
    let value = signal(1usize);
    let more = signal(true);
    let mut mounted = Mounted::new(WIDE, move || {
        PaginationProps::props()
            .value(value)
            .has_more(telar::Reactive::of(move || more.get()))
            .build()
    });
    assert!(mounted.numbers().is_empty());
    assert!(!mounted.enabled(PREVIOUS));
    mounted.press_on(NEXT);
    assert_eq!(value.get(), 2);
    more.set(false);
    mounted.settle();
    assert!(!mounted.enabled(NEXT));
    assert!(mounted.enabled(PREVIOUS));
}

#[test]
fn numbers_alone_are_refused_without_a_total() {
    crate::test_support::fresh_layout_runtime();
    let built = telar::testing::scoped(|| {
        pagination(
            PaginationProps::props()
                .parts(PaginationParts::Numbers)
                .build(),
        )
        .is_err()
    });
    assert!(*built, "nothing to number");
}

#[test]
fn with_to_every_control_is_a_link_to_its_page() {
    let page_of = |page: usize| {
        Location::root()
            .segment("results")
            .with_param("page", page.to_string())
    };
    let to: PageTarget = Rc::new(move |page| page_of(page).into());
    let mounted = Mounted::new(WIDE, move || {
        PaginationProps::props()
            .pages(5usize)
            .value(signal(3usize))
            .to(to.clone())
            .build()
    });
    let link_to = |page: usize| Role::Link(Link::to(page_of(page).into()));
    assert_eq!(mounted.named("Page 4").role, link_to(4));
    assert_eq!(mounted.named(PREVIOUS).role, link_to(2));
    assert_eq!(mounted.named(NEXT).role, link_to(4));
}

#[test]
fn on_a_narrow_window_previous_and_next_draw_their_arrows_alone() {
    let mounted = Mounted::new(NARROW, || {
        PaginationProps::props()
            .pages(10usize)
            .value(signal(5usize))
            .build()
    });
    let drawn = mounted.drawn();
    assert!(!drawn.contains(&"Previous".to_string()) && !drawn.contains(&"Next".to_string()));
    assert!(
        mounted.enabled(PREVIOUS) && mounted.enabled(NEXT),
        "they keep their names"
    );
}

#[test]
fn the_names_follow_the_locale_and_the_props_win() {
    set_locale(locale_tag!("es"));
    let mounted = Mounted::of(3, signal(2usize));
    assert_eq!(mounted.named("Paginación").role, Role::Navigation);
    assert!(
        mounted.enabled("Ir a la página anterior") && mounted.enabled("Ir a la página siguiente")
    );
    assert_eq!(mounted.current(), ["Página 2"]);
    set_locale(locale_tag!("ar"));
    drop(mounted);
    let mounted = Mounted::of(3, signal(2usize));
    assert_eq!(mounted.named("ترقيم الصفحات").role, Role::Navigation);
    assert_eq!(mounted.current(), ["الصفحة 2"]);
    drop(mounted);
    let mounted = Mounted::new(WIDE, || {
        PaginationProps::props()
            .pages(3usize)
            .label("Search results")
            .previous_label("Newer results")
            .next_label("Older results")
            .build()
    });
    assert_eq!(mounted.named("Search results").role, Role::Navigation);
    assert!(mounted.enabled("Older results"));
    assert!(!mounted.enabled("Newer results"));
    let drawn = mounted.drawn();
    assert!(
        drawn.contains(&"Newer results".to_string())
            && drawn.contains(&"Older results".to_string()),
        "a label given is drawn as well as heard: {drawn:?}"
    );
    assert!(!drawn.contains(&"Next".to_string()));
    set_locale(locale_tag!("en"));
}

#[test]
fn a_page_opened_beside_leaves_the_page_shown_and_one_opened_in_place_moves_it() {
    let page_of = |page: usize| {
        Location::root()
            .segment("results")
            .with_param("page", page.to_string())
    };
    let to: PageTarget = Rc::new(move |page| page_of(page).into());
    let value = signal(3usize);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let mut mounted = Mounted::new(WIDE, {
        let heard = heard.clone();
        move || {
            let heard = heard.clone();
            PaginationProps::props()
                .pages(5usize)
                .value(value)
                .to(to.clone())
                .on_change(move |page| heard.borrow_mut().push(page))
                .build()
        }
    });
    let ctrl = telar::ModifiersState {
        is_ctrl: true,
        ..Default::default()
    };
    mounted.send(&[Event::ModifiersChanged { modifiers: ctrl }]);
    mounted.press_on("Page 4");
    mounted.press_on(NEXT);
    assert_eq!(
        mounted.current(),
        ["Page 3"],
        "the view left behind stays on its page"
    );
    assert!(heard.borrow().is_empty());
    mounted.send(&[Event::ModifiersChanged {
        modifiers: Default::default(),
    }]);
    mounted.press_on("Page 4");
    assert_eq!(mounted.current(), ["Page 4"]);
    assert_eq!(*heard.borrow(), [4]);
}
