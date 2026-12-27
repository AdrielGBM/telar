//! Boxes set among a paragraph's words: where they stand among the words, what a reader hears, where Tab reaches them, and that they keep their own behaviour.

use std::cell::Cell;
use std::rc::Rc;

use layout_core::{LayoutStyle, NodeId};
use platform_core::{Delivery, Event, PointerButton, PointerSource};
use renderer_core::{Color, RectStyle, Role, TextStyle};
use ui_tree::ComponentList;

use super::*;
use crate::container::Container;
use crate::context::reset_layout_runtime;
use crate::inline_item::InlineItem;
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::StyledContainer;
use crate::window_root::WindowRoot;

fn style() -> TextStyle {
    TextStyle::new(16.0, Color::BLACK)
}

fn words(said: &'static str) -> Text {
    Text::new(move || said.to_string(), LayoutStyle::new(), style).unwrap()
}

/// A button saying `label` that counts its presses in `pressed`.
fn button(label: &'static str, pressed: Rc<Cell<u32>>) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::row().pad(2.0),
        |_| RectStyle::default(),
        vec![box_item(words(label))],
    )
    .unwrap()
    .stop(Role::Button)
    .on_press(move |_| pressed.set(pressed.get() + 1))
}

/// `before`, `held`, then `after`, as one paragraph.
fn sentence(before: &'static str, held: impl LayoutItem + 'static, after: &'static str) -> Text {
    Text::runs(
        vec![
            TextRun::new(move || before.to_string()),
            TextRun::holding(held),
            TextRun::new(move || after.to_string()),
        ],
        LayoutStyle::new(),
        |_| style(),
    )
    .unwrap()
}

fn fresh() {
    reset_layout_runtime();
    crate::pointer::reset_pointer();
    crate::focus::clear();
}

struct Page {
    tree: ComponentList,
}

impl Page {
    fn new(width: u32, root: impl LayoutItem + 'static) -> Self {
        let column =
            Container::new(LayoutStyle::new().flex_column(), vec![box_item(root)]).unwrap();
        let mut page = Self {
            tree: ComponentList::new(WindowRoot::new(box_item(column))),
        };
        page.send(Event::WindowResized { width, height: 240 });
        page
    }

    fn send(&mut self, mut event: Event) {
        crate::count_press(&mut event);
        crate::pointer::observe_pointer(&event);
        let tree = &mut self.tree;
        reactive_core::batch(|| tree.on_event(&event));
    }

    fn tap(&mut self, node: NodeId) {
        let r = crate::use_absolute_rect(node).expect("the box is laid out");
        let (x, y) = ((r.x + r.width / 2.0) as f64, (r.y + r.height / 2.0) as f64);
        self.send(Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        });
        self.send(Event::PointerReleased {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        });
    }

    /// What a reader meets, in order, as role and name.
    fn read(&self) -> Vec<(Role, String)> {
        crate::accessibility::snapshot(&self.tree.commands())
            .into_iter()
            .filter(|node| !node.name.is_empty())
            .map(|node| (node.role, node.name))
            .collect()
    }
}

#[test]
fn a_reader_hears_a_box_among_the_words_where_it_stands_in_the_sentence() {
    fresh();
    let held = button("Search", Rc::default());
    let page = Page::new(400, sentence("Press ", held, " to find it"));
    assert_eq!(
        page.read(),
        vec![
            (Role::Label, "Press".to_string()),
            (Role::Button, "Search".to_string()),
            (Role::Label, "to find it".to_string()),
        ]
    );
}

#[test]
fn a_reader_hears_a_box_where_it_stands_even_when_it_moved_to_the_next_line() {
    fresh();
    let held = button("Search everything", Rc::default());
    let page = Page::new(120, sentence("Press the ", held, " now"));
    let read: Vec<String> = page.read().into_iter().map(|(_, name)| name).collect();
    assert_eq!(read, ["Press the", "Search everything", "now"]);
}

#[test]
fn tab_reaches_a_control_among_the_words_between_the_controls_around_the_paragraph() {
    fresh();
    let before = button("Before", Rc::default());
    let held = button("Inside", Rc::default());
    let after = button("After", Rc::default());
    let (before_node, held_node, after_node) = (
        before.layout_node(),
        held.layout_node(),
        after.layout_node(),
    );
    let paragraph = sentence("Press ", held, " now");
    let column = Container::new(
        LayoutStyle::new().flex_column(),
        vec![box_item(before), box_item(paragraph), box_item(after)],
    )
    .unwrap();
    let _page = Page::new(400, column);
    let order: Vec<Option<NodeId>> = crate::focus::tab_order()
        .into_iter()
        .map(|stop| stop.node)
        .collect();
    assert_eq!(
        order,
        [Some(before_node), Some(held_node), Some(after_node)]
    );
}

#[test]
fn a_box_that_does_not_fit_beside_the_words_moves_to_the_next_line_whole() {
    fresh();
    let held = button("Search everything", Rc::default());
    let held_node = held.layout_node();
    let paragraph = sentence("Press the ", held, " now");
    let text_node = paragraph.layout_node();
    let _page = Page::new(120, paragraph);
    let text = crate::use_absolute_rect(text_node).unwrap();
    let held = crate::use_absolute_rect(held_node).unwrap();
    assert!(held.y > text.y, "the box starts a line below the first one");
    assert!(
        held.x - text.x < 1.0,
        "and it opens that line, unbroken, rather than hanging off the first"
    );
}

#[test]
fn a_box_that_stays_beside_its_word_takes_it_to_the_next_line() {
    let laid_out = |is_kept: bool, space: &'static str, width: u32| {
        fresh();
        let ((page, text_node, held_node), _built) = crate::OwnedBuild::run(|| {
            let held = button("Search it", Rc::default()).kept_with_word(move || is_kept);
            let held_node = held.layout_node();
            let runs = vec![
                TextRun::new(|| "One two".to_string()),
                TextRun::new(move || space.to_string()),
                TextRun::holding(held),
            ];
            let paragraph = Text::runs(runs, LayoutStyle::new(), |_| style()).unwrap();
            let text_node = paragraph.layout_node();
            (Page::new(width, paragraph), text_node, held_node)
        });
        let text = crate::use_absolute_rect(text_node).unwrap();
        let held = crate::use_absolute_rect(held_node).unwrap();
        assert_eq!(
            page.read().len(),
            2,
            "the words and the box are heard as before"
        );
        (held, text)
    };
    // One pixel short of what a single line takes, whatever face the machine writes it in.
    let lines = |is_kept: bool, space: &'static str| {
        let (held, text) = laid_out(is_kept, space, 2000);
        let one_line = (held.x + held.width - text.x).floor() as u32;
        let (held, text) = laid_out(is_kept, space, one_line - 1);
        assert!(held.y > text.y, "the box is on the second line");
        held.x - text.x
    };
    let alone = lines(false, "");
    assert!(alone < 1.0, "it opens the line by itself");
    assert!(
        lines(true, "") > 20.0,
        "it follows the word that came with it"
    );
    assert_eq!(lines(true, " "), alone, "a space still parts them");
}

#[test]
fn a_control_among_the_words_is_pressed_as_anywhere_else() {
    fresh();
    let pressed = Rc::new(Cell::new(0));
    let held = button("Search", Rc::clone(&pressed));
    let held_node = held.layout_node();
    let mut page = Page::new(400, sentence("Press ", held, " to find it"));
    page.tap(held_node);
    assert_eq!(pressed.get(), 1);
}

#[test]
fn in_a_sentence_read_right_to_left_each_box_keeps_its_place_and_is_heard_there() {
    fresh();
    let first = button("A", Rc::default());
    let second = button("B", Rc::default());
    let (first_node, second_node) = (first.layout_node(), second.layout_node());
    let paragraph = Text::runs(
        vec![
            TextRun::new(|| "אחת ".to_string()),
            TextRun::holding(first),
            TextRun::new(|| " שתיים ".to_string()),
            TextRun::holding(second),
            TextRun::new(|| " שלוש".to_string()),
        ],
        LayoutStyle::new(),
        |_| style(),
    )
    .unwrap();
    let page = Page::new(400, paragraph);
    let first = crate::use_absolute_rect(first_node).unwrap();
    let second = crate::use_absolute_rect(second_node).unwrap();
    assert!(
        second.x < first.x,
        "read right to left, the second box stands left of the first"
    );
    let read: Vec<String> = page.read().into_iter().map(|(_, name)| name).collect();
    assert_eq!(read, ["אחת", "A", "שתיים", "B", "שלוש"]);
}

#[derive(Clone, PartialEq)]
struct Source {
    id: u32,
    label: &'static str,
}

fn source(id: u32, label: &'static str) -> Source {
    Source { id, label }
}

/// What a test knows of the boxes a paragraph built for its sources: the node of each by its id, how many were built and how many are gone.
#[derive(Clone, Default)]
struct Built {
    nodes: Rc<std::cell::RefCell<std::collections::HashMap<u32, NodeId>>>,
    count: Rc<Cell<u32>>,
    gone: Rc<Cell<u32>>,
}

impl Built {
    fn node(&self, id: u32) -> NodeId {
        self.nodes.borrow()[&id]
    }
}

/// "See ", a button and a space for each source, then "end.".
fn citing(sources: reactive_core::RwSignal<Vec<Source>>) -> (Text, Built) {
    let built = Built::default();
    let known = built.clone();
    let paragraph = Text::runs(
        vec![
            TextRun::new(|| "See ".to_string()),
            TextRun::each(
                move || sources.get(),
                |source: &Source| source.id,
                move |source| {
                    let label = Text::new(
                        move || source.get().label.to_string(),
                        LayoutStyle::new(),
                        style,
                    )?;
                    let button = StyledContainer::new(
                        LayoutStyle::row().pad(2.0),
                        |_| RectStyle::default(),
                        vec![box_item(label)],
                    )?
                    .stop(Role::Button)
                    .on_press(|_| {});
                    known
                        .nodes
                        .borrow_mut()
                        .insert(source.peek().id, button.layout_node());
                    known.count.set(known.count.get() + 1);
                    let gone = Rc::clone(&known.gone);
                    reactive_core::on_cleanup(move || gone.set(gone.get() + 1));
                    Ok(vec![
                        TextRun::holding(button),
                        TextRun::new(|| " ".to_string()),
                    ])
                },
            ),
            TextRun::new(|| "end.".to_string()),
        ],
        LayoutStyle::new(),
        |_| style(),
    )
    .unwrap();
    (paragraph, built)
}

fn names(page: &Page) -> Vec<String> {
    page.read().into_iter().map(|(_, name)| name).collect()
}

fn tab_stops() -> Vec<Option<NodeId>> {
    crate::focus::tab_order()
        .into_iter()
        .map(|stop| stop.node)
        .collect()
}

#[test]
fn a_box_arrives_among_the_words_and_the_ones_before_it_keep_the_focus_they_hold() {
    fresh();
    let sources = reactive_core::signal(vec![source(1, "One")]);
    let (paragraph, built) = citing(sources);
    let mut page = Page::new(400, paragraph);
    let first = built.node(1);
    page.tap(first);
    let focused = crate::focus::current().expect("a press focuses the button");

    sources.set(vec![source(1, "One"), source(2, "Two")]);

    assert_eq!(names(&page), ["See", "One", "Two", "end."]);
    assert_eq!(crate::focus::current(), Some(focused));
    assert_eq!(crate::focus::node_of(focused), Some(first));
    assert_eq!((built.count.get(), built.gone.get()), (2, 0));
}

#[test]
fn boxes_that_change_places_keep_what_they_are_and_are_met_in_their_new_order() {
    fresh();
    let sources = reactive_core::signal(vec![source(1, "One"), source(2, "Two")]);
    let (paragraph, built) = citing(sources);
    let page = Page::new(400, paragraph);
    let (one, two) = (built.node(1), built.node(2));

    sources.set(vec![source(2, "Two"), source(1, "One")]);
    crate::relayout_if_dirty();

    assert_eq!(names(&page), ["See", "Two", "One", "end."]);
    assert_eq!(tab_stops(), [Some(two), Some(one)]);
    assert_eq!(built.count.get(), 2, "neither was built again");
    let (one, two) = (
        crate::use_absolute_rect(one).unwrap(),
        crate::use_absolute_rect(two).unwrap(),
    );
    assert!(two.x + two.width <= one.x, "each stands in its new place");
}

#[test]
fn a_box_follows_what_its_item_now_says_without_being_built_again() {
    fresh();
    let sources = reactive_core::signal(vec![source(1, "One")]);
    let (paragraph, built) = citing(sources);
    let page = Page::new(400, paragraph);

    sources.set(vec![source(1, "First")]);

    assert_eq!(names(&page), ["See", "First", "end."]);
    assert_eq!(built.count.get(), 1);
}

#[test]
fn a_box_whose_item_is_gone_leaves_the_sentence_and_the_tab_order_and_lets_go_of_what_it_held() {
    fresh();
    let sources = reactive_core::signal(vec![source(1, "One"), source(2, "Two")]);
    let (paragraph, built) = citing(sources);
    let page = Page::new(400, paragraph);

    sources.set(vec![source(2, "Two")]);

    assert_eq!(names(&page), ["See", "Two", "end."]);
    assert_eq!(tab_stops(), [Some(built.node(2))]);
    assert_eq!(built.gone.get(), 1);
}

#[test]
fn a_paragraph_makes_room_for_the_runs_that_arrive_and_gives_it_back() {
    fresh();
    let words = reactive_core::signal(vec!["one"]);
    let paragraph = Text::runs(
        vec![TextRun::each_positional(
            move || words.get(),
            |word| {
                Ok(vec![TextRun::new(move || {
                    format!("{} and some more words ", word.get())
                })])
            },
        )],
        LayoutStyle::new(),
        |_| style(),
    )
    .unwrap();
    let node = paragraph.layout_node();
    let _page = Page::new(200, paragraph);
    let height = || crate::use_absolute_rect(node).unwrap().height;
    let short = height();

    words.set(vec!["one", "two", "three", "four"]);
    crate::relayout_if_dirty();
    assert!(height() > short * 2.0);

    words.set(vec!["one"]);
    crate::relayout_if_dirty();
    assert_eq!(height(), short);
}

#[test]
fn a_list_inside_a_list_of_runs_keeps_the_boxes_of_both_in_reading_order() {
    fresh();
    let groups = reactive_core::signal(vec![(1, vec!["a", "b"]), (2, vec!["c"])]);
    let paragraph = Text::runs(
        vec![TextRun::each(
            move || groups.get(),
            |group: &(u32, Vec<&'static str>)| group.0,
            |group| {
                Ok(vec![
                    TextRun::new(move || format!("{}: ", group.get().0)),
                    TextRun::each(
                        move || group.get().1,
                        |label: &&'static str| *label,
                        |label| Ok(vec![TextRun::holding(button(label.peek(), Rc::default()))]),
                    ),
                    TextRun::new(|| ". ".to_string()),
                ])
            },
        )],
        LayoutStyle::new(),
        |_| style(),
    )
    .unwrap();
    let page = Page::new(400, paragraph);
    assert_eq!(names(&page), ["1:", "a", "b", ". 2:", "c", "."]);

    groups.set(vec![(2, vec!["c", "d"]), (1, vec!["b"])]);
    assert_eq!(names(&page), ["2:", "c", "d", ". 1:", "b", "."]);
}
