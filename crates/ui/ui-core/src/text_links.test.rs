use std::cell::{Cell, RefCell};
use std::rc::Rc;

use geometry_core::Rect;
use layout_core::{LayoutStyle, NodeId};
use platform_core::{
    AccessAction, Delivery, Event, FollowedBy, Key, LinkOpening, Location, ModifiersState,
    NamedKey, PointerButton, PointerSource, Role, location_history, receive_location_history,
};
use reactive_core::signal;
use renderer_core::{Color, Declared, DrawCommand, ElementId, RectStyle, TextStyle};
use ui_tree::{ComponentList, EventResult};

use crate::context::reset_layout_runtime;
use crate::focus_mode::FocusMode;
use crate::layout_item::{LayoutItem, box_item};
use crate::scroll_area::{LayoutScrollArea, ScrollViewport};
use crate::text_runs::TextRun;
use crate::window_root::WindowRoot;
use crate::{Children, Container, LinkWatch, OwnedBuild, StyledContainer, Text, focus};

struct Page {
    tree: ComponentList,
}

impl Page {
    fn new(root: impl LayoutItem + 'static) -> Self {
        let mut page = Self {
            tree: ComponentList::new(WindowRoot::new(box_item(root))),
        };
        page.send(Event::WindowResized {
            width: 320,
            height: 240,
        });
        page.settle();
        page
    }

    fn send(&mut self, event: Event) -> EventResult {
        crate::observe_keyboard(&event);
        crate::pointer::observe_pointer(&event);
        let tree = &mut self.tree;
        reactive_core::batch(|| {
            FocusMode::Standalone.dispatch(&event, |event| tree.on_event(event))
        })
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            crate::relayout_if_dirty();
        }
    }

    fn key(&mut self, key: NamedKey, delivery: Delivery) -> EventResult {
        self.send(Event::KeyPressed {
            key: Key::Named(key),
            modifiers: ModifiersState::default(),
            unmodified: None,
            delivery,
        })
    }

    fn tab(&mut self) {
        self.key(NamedKey::Tab, Delivery::Direct);
    }

    fn press(&mut self, (x, y): (f32, f32)) {
        self.send(Event::PointerPressed {
            x: x.into(),
            y: y.into(),
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        });
    }

    fn release(&mut self, (x, y): (f32, f32)) {
        self.send(Event::PointerReleased {
            x: x.into(),
            y: y.into(),
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        });
    }

    fn drawn(&self) -> Vec<DrawCommand> {
        self.tree.commands().to_vec()
    }

    /// The name a reader hears of what holds the keyboard.
    fn on(&self) -> Option<String> {
        crate::accessibility::snapshot(&self.drawn())
            .into_iter()
            .find(|node| node.focused)
            .map(|node| node.name)
    }

    /// The outer edge of each ring drawn, one for each line a focused link is broken over.
    fn rings(&self) -> Vec<Rect> {
        let ring = crate::focus_ring::focus_ring();
        let mut rings = Vec::new();
        renderer_core::for_each_with_matrix(&self.drawn(), |command, matrix| {
            let DrawCommand::Rect { rect, style } = command else {
                return;
            };
            let is_band = style.border.as_ref().is_some_and(|border| {
                border.widths == [ring.width; 4] && border.paint == ring.band.into()
            });
            if is_band {
                rings.push(renderer_core::transform_clip_rect(matrix, *rect));
            }
        });
        rings
    }
}

fn style() -> TextStyle {
    TextStyle::new(16.0, Color::BLACK)
}

fn say(words: &'static str) -> TextRun {
    TextRun::new(move || words.to_string())
}

fn link(words: &'static str, to: &'static str) -> TextRun {
    say(words).to(move || Location::root().segment(to))
}

fn paragraph(runs: Vec<TextRun>) -> Text {
    Text::runs(runs, LayoutStyle::new(), |_| style()).unwrap()
}

fn button(words: &'static str) -> StyledContainer {
    let label = Text::new(move || words.to_string(), LayoutStyle::new(), style).unwrap();
    StyledContainer::new(
        LayoutStyle::new().height(24.0),
        |_| RectStyle::default(),
        vec![box_item(label)],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(|_| {})
}

fn column(children: Vec<Box<dyn LayoutItem>>) -> Container {
    Container::new(LayoutStyle::new().flex_column().width(300.0), children).unwrap()
}

fn fresh() {
    reset_layout_runtime();
    crate::pointer::reset_pointer();
    focus::clear();
    receive_location_history(vec![Location::root()]);
}

fn two_links() -> Text {
    paragraph(vec![
        say("Read the "),
        link("guide", "guide"),
        say(" or the "),
        link("notes", "notes"),
        say("."),
    ])
}

fn gone_to(name: &'static str) -> Vec<Location> {
    vec![Location::root(), Location::root().segment(name)]
}

#[test]
fn tab_stops_at_each_link_of_a_paragraph_where_it_stands_between_the_controls_around() {
    fresh();
    let mut page = Page::new(column(vec![
        box_item(button("Before")),
        box_item(two_links()),
        box_item(button("After")),
    ]));

    let mut walked = Vec::new();
    for _ in 0..4 {
        page.tab();
        walked.extend(page.on());
    }

    assert_eq!(walked, ["Before", "guide", "notes", "After"]);
}

#[test]
fn a_control_among_the_words_is_reached_between_the_links_around_it() {
    fresh();
    let mut page = Page::new(paragraph(vec![
        link("first", "first"),
        say(" "),
        TextRun::holding(button("Boxed")),
        say(" "),
        link("second", "second"),
        say(" "),
        TextRun::holding(button("Last")),
    ]));

    let mut walked = Vec::new();
    for _ in 0..4 {
        page.tab();
        walked.extend(page.on());
    }

    assert_eq!(walked, ["first", "Boxed", "second", "Last"]);
}

fn bold(run: TextRun) -> TextRun {
    run.declaring(|| Declared::default().with_font_weight(700))
}

#[test]
fn a_link_whose_words_are_styled_apart_is_one_stop_read_whole() {
    fresh();
    let mut page = Page::new(paragraph(vec![
        say("Read "),
        link("the ", "guide"),
        bold(link("whole", "guide")),
        link(" guide", "guide"),
        link("notes", "notes"),
    ]));

    let mut walked = Vec::new();
    for _ in 0..2 {
        page.tab();
        walked.extend(page.on());
    }

    assert_eq!(walked, ["the whole guide", "notes"]);
    let links = crate::accessibility::snapshot(&page.drawn())
        .into_iter()
        .filter(|node| node.role.link().is_some())
        .count();
    assert_eq!(links, 2);
}

#[test]
fn a_press_on_some_words_of_a_link_released_on_others_of_it_follows_it() {
    fresh();
    let mut page = Page::new(paragraph(vec![
        link("i", "guide"),
        bold(link("i", "guide")),
        say(" and more"),
    ]));
    page.tab();
    let words = page.rings()[0];
    let y = words.y + words.height / 2.0;

    page.press((words.x + words.width * 0.4, y));
    page.release((words.x + words.width * 0.6, y));

    assert_eq!(location_history(), gone_to("guide"));
}

#[test]
fn enter_follows_the_link_the_keyboard_is_on() {
    fresh();
    let mut page = Page::new(two_links());
    page.tab();
    page.tab();

    assert_eq!(
        page.key(NamedKey::Enter, Delivery::Direct),
        EventResult::Handled
    );

    assert_eq!(location_history(), gone_to("notes"));
}

#[test]
fn enter_a_document_s_own_link_answered_is_not_followed_a_second_time() {
    fresh();
    let mut page = Page::new(two_links());
    page.tab();

    assert_eq!(
        page.key(NamedKey::Enter, Delivery::Document),
        EventResult::Handled
    );

    assert_eq!(location_history(), vec![Location::root()]);
}

#[test]
fn a_reader_follows_a_link_among_the_words_and_is_left_on_it() {
    fresh();
    let page = Page::new(two_links());
    let notes = crate::accessibility::snapshot(&page.drawn())
        .into_iter()
        .find(|node| node.name == "notes")
        .and_then(|node| node.id)
        .expect("the link can be asked to act");

    crate::accessibility::perform_action(notes, AccessAction::Activate, |_| {});

    assert_eq!(location_history(), gone_to("notes"));
    assert_eq!(page.on().as_deref(), Some("notes"));
}

#[test]
fn a_link_broken_over_two_lines_is_ringed_on_both() {
    fresh();
    let long = Text::runs(
        vec![
            say("See the "),
            link("installation instructions for every platform", "install"),
        ],
        LayoutStyle::new().width(200.0),
        |_| style(),
    )
    .unwrap();
    let mut page = Page::new(column(vec![box_item(long)]));
    assert_eq!(page.rings(), []);

    page.tab();

    let rings = page.rings();
    assert!(rings.len() >= 2, "{rings:?}");
    assert!(
        rings.windows(2).all(|pair| pair[1].y > pair[0].y),
        "{rings:?}"
    );
}

#[test]
fn the_keyboard_stays_on_a_link_while_words_and_links_are_added_after_it() {
    fresh();
    let more = signal(Vec::<u32>::new());
    let mut page = Page::new(paragraph(vec![
        link("first", "first"),
        TextRun::each(
            move || more.get(),
            |id| *id,
            |id| {
                Ok(vec![
                    TextRun::new(move || format!(" and {} ", id.get())),
                    link("another", "another"),
                ])
            },
        ),
    ]));
    page.tab();

    more.set(vec![1, 2]);
    page.settle();

    assert_eq!(page.on().as_deref(), Some("first"));
    page.tab();
    page.tab();
    page.key(NamedKey::Enter, Delivery::Direct);
    assert_eq!(location_history(), gone_to("another"));
}

#[test]
fn a_link_that_goes_while_it_holds_the_keyboard_lets_it_go() {
    fresh();
    let links = signal(true);
    let mut page = Page::new(paragraph(vec![
        say("The "),
        say("guide").to(move || links.get().then(|| Location::root().segment("guide"))),
    ]));
    page.tab();
    assert_eq!(page.on().as_deref(), Some("guide"));

    links.set(false);
    page.settle();

    assert_eq!(focus::current(), None);
    assert_eq!(focus::tab_order(), []);
}

#[test]
fn a_pressed_link_takes_the_keyboard_with_no_ring_and_a_press_on_the_words_beside_it_lets_it_go() {
    fresh();
    let mut page = Page::new(paragraph(vec![
        link("guide", "guide"),
        say(" to all of the rest"),
    ]));

    page.tab();
    let words = page.rings()[0];
    let (x, y) = (words.x + words.width / 2.0, words.y + words.height / 2.0);

    page.press((x, y));
    assert_eq!(page.on().as_deref(), Some("guide"));
    assert_eq!(page.rings(), []);

    page.press((x + words.width, y));
    assert_eq!(page.on(), None);
}

#[test]
fn a_link_reached_below_the_fold_of_a_long_paragraph_is_brought_into_view() {
    fresh();
    let mut handed = None::<ScrollViewport>;
    let scroll =
        LayoutScrollArea::new_with(LayoutStyle::new().width(300.0).height(100.0), |viewport| {
            handed = Some(viewport);
            Ok(box_item(paragraph(vec![
                TextRun::new(|| "word ".repeat(200)),
                link("the end", "end"),
            ])))
        })
        .unwrap();
    let viewport = handed.unwrap();
    let mut page = Page::new(scroll);

    page.tab();
    page.settle();

    let rings = page.rings();
    assert!(viewport.peek_offset().1 > 0.0);
    assert!(
        !rings.is_empty() && rings.iter().all(|ring| ring.y >= 0.0 && ring.y < 100.0),
        "{rings:?}"
    );
}

#[test]
fn a_document_is_told_which_link_of_the_words_holds_the_keyboard_and_tells_it_back() {
    fresh();
    let was = ui_tree::set_element_capture(true);
    let words = two_links();
    let node: NodeId = words.layout_node();
    let page = Page::new(words);
    let focused_in_a_document = || {
        let links = page.drawn().into_iter().find_map(|command| match command {
            DrawCommand::PushElement { element } if element.id == ElementId(node.into()) => {
                element.links
            }
            _ => None,
        });
        links.expect("the words link").focused
    };
    assert_eq!(focused_in_a_document(), None);

    assert!(focus::follow_run(ElementId(node.into()), 1));

    assert_eq!(page.on().as_deref(), Some("notes"));
    assert_eq!(focused_in_a_document(), Some(1));
    assert!(
        !focus::follow_run(ElementId(node.into()), 1),
        "the echo of the move changes nothing"
    );
    ui_tree::set_element_capture(was);
}

/// The scope a text was built in is freed before the text where its tree is dropped last, as a surface that closes does.
#[test]
fn a_text_dropped_after_the_scope_it_was_built_in_takes_its_links_out_of_the_tab_order() {
    fresh();
    let scope = reactive_core::owner_scope();
    let page = Page::new(two_links());
    let owner = scope.id();
    drop(scope);

    reactive_core::dispose_owner(owner);
    drop(page);
    focus::focus_next();

    assert_eq!(focus::current(), None);
}

#[test]
fn a_paragraph_with_links_is_still_words_to_a_selection() {
    fresh();
    let words = two_links();
    let node = words.layout_node();
    let _page = Page::new(words);

    assert!(!focus::control_nodes().contains(&node));
}

#[test]
fn a_link_among_the_words_tells_what_holds_it_however_it_is_followed() {
    fresh();
    let heard: Rc<RefCell<Vec<LinkOpening>>> = Rc::default();
    let text_node = Rc::new(Cell::new(None));
    let (built, _owner) = {
        let (heard, text_node) = (Rc::clone(&heard), Rc::clone(&text_node));
        OwnedBuild::run(move || {
            let content = Children::one(move || {
                let text = two_links();
                text_node.set(Some(text.layout_node()));
                Ok(box_item(text))
            });
            content.build_with(LinkWatch::new(move |opening| {
                heard.borrow_mut().push(opening);
            }))
        })
    };
    let mut page = Page::new(column(built.unwrap()));
    page.tab();
    let words = page.rings()[0];
    let middle = (words.x + words.width / 2.0, words.y + words.height / 2.0);

    page.press(middle);
    page.release(middle);
    page.key(NamedKey::Enter, Delivery::Direct);
    let text = ElementId(text_node.get().unwrap().into());
    let followed_by_document = [FollowedBy::App(LinkOpening::InPlace), FollowedBy::Surface];
    for followed_by in followed_by_document {
        assert!(crate::activate_run(text, 1, followed_by));
    }

    let in_place = LinkOpening::InPlace;
    assert_eq!(
        *heard.borrow(),
        [in_place, in_place, in_place, LinkOpening::Beside]
    );
}
