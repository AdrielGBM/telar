use std::cell::Cell;
use std::rc::Rc;

use geometry_core::Rect;
use layout_core::{LayoutError, LayoutStyle, NodeId};
use platform_core::{
    Cursor, Delivery, Event, Key, KeyPress, ModifiersState, NamedKey, PointerButton, PointerSource,
};
use reactive_core::{advance_clock, fire_timers, signal};
use renderer_core::{Color, DrawCommand, Paint, RectStyle, Role, Selecting, TextStyle};
use theme_core::use_theme_tokens;
use ui_tree::{Component, EventResult};

use super::Selectable;
use crate::EditCommand;
use crate::container::Container;
use crate::context::reset_layout_runtime;
use crate::layout_item::{LayoutItem, box_item};
use crate::reactive_list::ReactiveList;
use crate::styled_container::StyledContainer;
use crate::text::Text;
use crate::text_runs::TextRun;
use crate::window_root::WindowRoot;
use ui_tree::ComponentList;

pub(super) fn style() -> TextStyle {
    TextStyle::new(16.0, Color::BLACK)
}

pub(super) fn paragraph(content: &'static str) -> (Box<dyn LayoutItem>, NodeId) {
    let text = Text::new(move || content.to_string(), LayoutStyle::new(), style).unwrap();
    let node = text.layout_node();
    (box_item(text), node)
}

/// A paragraph that says `content` as it reads now, laid out in `style`.
pub(super) fn paragraph_saying(
    content: impl Fn() -> String + 'static,
    layout: LayoutStyle,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(Text::new(content, layout, style)?))
}

pub(super) const FINGER: PointerSource = PointerSource::Touch { id: 1 };

pub(super) struct Page {
    tree: ComponentList,
}

impl Page {
    pub(super) fn new(root: impl LayoutItem + 'static) -> Self {
        crate::test_support::install_thread_clipboard();
        let mut page = Self {
            tree: ComponentList::new(WindowRoot::new(box_item(root))),
        };
        page.send(Event::WindowResized {
            width: 320,
            height: 240,
        });
        page
    }

    /// Delivers `event` as the runner does: counted if it is a press, and heard by the keyboard and the pointer first.
    pub(super) fn send(&mut self, mut event: Event) -> EventResult {
        crate::count_press(&mut event);
        crate::observe_keyboard(&event);
        crate::pointer::observe_pointer(&event);
        let tree = &mut self.tree;
        reactive_core::batch(|| tree.on_event(&event))
    }

    /// How many boxes the page draws filled with `fill`.
    pub(super) fn filled_with(&self, fill: Color) -> usize {
        let fill = Some(Paint::Solid(fill));
        self.tree
            .commands()
            .iter()
            .filter(
                |command| matches!(command, DrawCommand::Rect { style, .. } if style.fill == fill),
            )
            .count()
    }

    /// Lays out what changed since the last frame, as the runner does before it draws.
    pub(super) fn settle(&mut self) {
        crate::relayout_if_dirty();
    }

    pub(super) fn press(&mut self, (x, y): (f32, f32), source: PointerSource) {
        self.send(Event::PointerPressed {
            x: x.into(),
            y: y.into(),
            button: PointerButton::Primary,
            source,
            count: None,
        });
    }

    pub(super) fn release(&mut self, (x, y): (f32, f32), source: PointerSource) {
        self.send(Event::PointerReleased {
            x: x.into(),
            y: y.into(),
            button: PointerButton::Primary,
            source,
            delivery: Delivery::Direct,
        });
    }

    pub(super) fn move_to(&mut self, (x, y): (f32, f32)) {
        self.send(Event::PointerMoved {
            x: x.into(),
            y: y.into(),
            source: PointerSource::Mouse,
        });
    }

    pub(super) fn move_finger(&mut self, (x, y): (f32, f32)) {
        self.send(Event::PointerMoved {
            x: x.into(),
            y: y.into(),
            source: FINGER,
        });
    }

    pub(super) fn click(&mut self, at: (f32, f32)) {
        self.press(at, PointerSource::Mouse);
        self.release(at, PointerSource::Mouse);
    }

    /// `count` clicks in a row at `at`, which the window counts as a double or a triple click.
    pub(super) fn clicks(&mut self, at: (f32, f32), count: u32) {
        for _ in 0..count {
            self.click(at);
        }
    }

    pub(super) fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.press(from, PointerSource::Mouse);
        self.move_to(to);
        self.release(to, PointerSource::Mouse);
    }

    pub(super) fn holding<R>(
        &mut self,
        modifiers: ModifiersState,
        act: impl FnOnce(&mut Self) -> R,
    ) -> R {
        self.send(Event::ModifiersChanged { modifiers });
        let answer = act(self);
        self.send(Event::ModifiersChanged {
            modifiers: ModifiersState::default(),
        });
        answer
    }

    pub(super) fn key(&mut self, key: Key, modifiers: ModifiersState) -> EventResult {
        self.holding(modifiers, |page| {
            page.send(Event::KeyPressed(
                KeyPress::typed(key).with_modifiers(modifiers),
            ))
        })
    }

    pub(super) fn chord(&mut self, letter: char) -> EventResult {
        self.key(
            Key::Char(letter),
            platform_core::keyboard_convention().primary(),
        )
    }

    pub(super) fn shifted(&mut self, key: NamedKey) -> EventResult {
        self.key(Key::Named(key), SHIFT)
    }

    pub(super) fn shift_click(&mut self, at: (f32, f32)) {
        self.holding(SHIFT, |page| page.click(at));
    }

    /// The formatted version of what the primary modifier and C put on the clipboard, checked to say the very words `plain` does beside it.
    pub(super) fn formatted(&mut self, plain: &str) -> String {
        crate::test_support::take_copied();
        self.chord('c');
        let content = crate::test_support::take_content().expect("something is selected");
        assert_eq!(content.text, plain);
        let formatted = content.formatted.expect("a copy says what its words are");
        formatted.html().to_owned()
    }

    /// What the primary modifier and C put on the clipboard.
    pub(super) fn copied(&mut self) -> Option<String> {
        crate::test_support::take_copied();
        self.chord('c');
        crate::test_support::take_copied()
    }

    pub(super) fn hold_finger(&mut self, at: (f32, f32)) {
        self.press(at, FINGER);
        advance_clock(use_theme_tokens().motion_long_press());
        fire_timers();
        self.release(at, FINGER);
    }
}

pub(super) const SHIFT: ModifiersState = ModifiersState {
    is_shift: true,
    is_ctrl: false,
    is_alt: false,
    is_meta: false,
};

fn rect(node: NodeId) -> Rect {
    crate::use_absolute_rect(node).expect("the paragraph is laid out")
}

/// Where a press lands before a paragraph's first letter.
pub(super) fn start_of(node: NodeId) -> (f32, f32) {
    let r = rect(node);
    (r.x + 0.5, r.y + r.height / 2.0)
}

/// Where a press lands past a paragraph's last letter.
pub(super) fn end_of(node: NodeId) -> (f32, f32) {
    let r = rect(node);
    (r.x + r.width - 0.5, r.y + r.height / 2.0)
}

/// Where a press lands on a paragraph's first word.
pub(super) fn first_word_of(node: NodeId) -> (f32, f32) {
    let r = rect(node);
    (r.x + 6.0, r.y + r.height / 2.0)
}

pub(super) fn fresh() {
    reset_layout_runtime();
    crate::pointer::reset_pointer();
    crate::focus::clear();
}

pub(super) fn column(children: Vec<Box<dyn LayoutItem>>) -> Container {
    Container::new(LayoutStyle::new().flex_column().width(300.0), children).unwrap()
}

pub(super) fn block(children: Vec<Box<dyn LayoutItem>>) -> Container {
    column(children).selectable(|| true)
}

#[test]
fn a_drag_from_one_paragraph_into_the_next_selects_both_and_copies_them_on_lines_of_their_own() {
    fresh();
    let (first, first_node) = paragraph("First paragraph");
    let (second, second_node) = paragraph("Second one");
    let mut page = Page::new(block(vec![first, second]));

    page.drag(start_of(first_node), end_of(second_node));

    assert_eq!(
        page.copied().as_deref(),
        Some("First paragraph\nSecond one")
    );
}

#[test]
fn text_outside_every_selectable_block_is_not_selected() {
    fresh();
    let (plain, plain_node) = paragraph("Just a label");
    let mut page = Page::new(column(vec![plain]));

    page.drag(start_of(plain_node), end_of(plain_node));

    assert_eq!(
        page.chord('c'),
        EventResult::Ignored,
        "with nothing selected the chord is left for the app's shortcuts"
    );
    assert_eq!(page.copied(), None);
}

#[test]
fn a_double_click_selects_a_word_and_a_third_click_the_whole_paragraph() {
    fresh();
    let (words, node) = paragraph("Selectable words here");
    let mut page = Page::new(block(vec![words]));

    page.clicks(first_word_of(node), 2);
    assert_eq!(page.copied().as_deref(), Some("Selectable"));

    page.click(first_word_of(node));
    assert_eq!(page.copied().as_deref(), Some("Selectable words here"));
}

#[test]
fn a_shift_click_stretches_the_selection_to_where_it_lands() {
    fresh();
    let (first, first_node) = paragraph("Alpha");
    let (second, second_node) = paragraph("Beta");
    let mut page = Page::new(block(vec![first, second]));

    page.click(start_of(first_node));
    page.shift_click(end_of(second_node));

    assert_eq!(page.copied().as_deref(), Some("Alpha\nBeta"));
}

#[test]
fn a_press_away_from_the_block_lets_the_selection_go() {
    fresh();
    let (words, node) = paragraph("Some words");
    let root = Container::new(
        LayoutStyle::new().flex_column().width(300.0).height(200.0),
        vec![box_item(block(vec![words]))],
    )
    .unwrap();
    let mut page = Page::new(root);

    page.drag(start_of(node), end_of(node));
    assert_eq!(page.copied().as_deref(), Some("Some words"));

    page.click((150.0, 180.0));
    assert_eq!(page.copied(), None);
}

/// Every answer `use_text_selected` has given a reader standing outside the page, the first as it is made.
fn heard_selected() -> Rc<std::cell::RefCell<Vec<bool>>> {
    let heard = Rc::new(std::cell::RefCell::new(Vec::new()));
    let hears = Rc::clone(&heard);
    reactive_core::effect(move || hears.borrow_mut().push(crate::use_text_selected()));
    heard
}

#[test]
fn a_reader_is_told_once_when_something_is_selected_and_once_when_it_is_let_go() {
    fresh();
    let (first, first_node) = paragraph("First paragraph");
    let (second, second_node) = paragraph("Second one");
    let root = Container::new(
        LayoutStyle::new().flex_column().width(300.0).height(200.0),
        vec![box_item(block(vec![first, second]))],
    )
    .unwrap();
    let mut page = Page::new(root);
    let heard = heard_selected();

    page.click(start_of(first_node));
    assert_eq!(*heard.borrow(), [false], "a click selects nothing");

    page.press(start_of(first_node), PointerSource::Mouse);
    page.move_to(end_of(first_node));
    page.move_to(end_of(second_node));
    page.release(end_of(second_node), PointerSource::Mouse);
    assert_eq!(*heard.borrow(), [false, true]);

    page.click((150.0, 180.0));
    assert_eq!(*heard.borrow(), [false, true, false]);
}

#[test]
fn a_reader_is_told_when_the_text_that_was_selected_leaves() {
    fresh();
    let is_shown = signal(true);
    let node = Rc::new(Cell::new(None));
    let built = Rc::clone(&node);
    let list = ReactiveList::new(
        LayoutStyle::new().flex_column(),
        move || if is_shown.get() { vec![0] } else { Vec::new() },
        |row: &i32| *row,
        move |_| {
            let (words, at) = paragraph("Some words");
            built.set(Some(at));
            Ok(words)
        },
    )
    .unwrap();
    let mut page = Page::new(block(vec![box_item(list)]));
    let node = node.get().expect("the row is built");
    let heard = heard_selected();
    page.drag(start_of(node), end_of(node));

    is_shown.set(false);
    page.settle();

    assert_eq!(*heard.borrow(), [false, true, false]);
}

#[test]
fn a_reader_outside_the_page_goes_on_being_told_after_the_page_is_replaced() {
    fresh();
    let (words, node) = paragraph("Some words");
    let mut page = Page::new(block(vec![words]));
    let heard = heard_selected();
    page.drag(start_of(node), end_of(node));
    drop(page);

    super::reset();
    assert_eq!(*heard.borrow(), [false, true, false]);

    let (words, node) = paragraph("Other words");
    let mut page = Page::new(block(vec![words]));
    page.drag(start_of(node), end_of(node));
    assert_eq!(*heard.borrow(), [false, true, false, true]);
}

#[test]
fn the_primary_modifier_and_a_takes_the_whole_block_with_every_run_of_its_paragraphs() {
    fresh();
    let (title, title_node) = paragraph("Title");
    let runs = Text::runs(
        vec![
            TextRun::new(|| "Plain then ".to_string()),
            TextRun::new(|| "struck".to_string())
                .declaring(|| renderer_core::Declared::default().with_strikethrough(true)),
        ],
        LayoutStyle::new(),
        |style| style,
    )
    .unwrap();
    let mut page = Page::new(block(vec![title, box_item(runs)]));

    page.click(start_of(title_node));
    assert_eq!(page.chord('a'), EventResult::Handled);

    assert_eq!(page.copied().as_deref(), Some("Title\nPlain then struck"));
}

#[test]
fn shift_and_the_arrows_stretch_the_selection_into_the_next_paragraph_and_back() {
    fresh();
    let (first, first_node) = paragraph("One");
    let (second, _) = paragraph("Two");
    let mut page = Page::new(block(vec![first, second]));

    page.click(start_of(first_node));
    page.shifted(NamedKey::End);
    assert_eq!(page.copied().as_deref(), Some("One"));

    page.shifted(NamedKey::ArrowRight);
    page.shifted(NamedKey::ArrowRight);
    assert_eq!(page.copied().as_deref(), Some("One\nT"));

    page.shifted(NamedKey::ArrowLeft);
    assert_eq!(page.copied().as_deref(), Some("One\n"));
}

#[test]
fn shift_and_down_stretches_the_selection_a_row_into_the_paragraph_below() {
    fresh();
    let (first, first_node) = paragraph("Upper");
    let (second, _) = paragraph("Lower");
    let mut page = Page::new(block(vec![first, second]));

    page.click(start_of(first_node));
    page.shifted(NamedKey::ArrowDown);

    assert_eq!(page.copied().as_deref(), Some("Upper\n"));
}

#[test]
fn the_text_of_a_control_inside_a_block_stays_the_control_s() {
    fresh();
    let (intro, intro_node) = paragraph("Read this");
    let (label, label_node) = paragraph("Press me");
    let pressed = Rc::new(Cell::new(0));
    let button = StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_| RectStyle::default(),
        vec![label],
    )
    .unwrap()
    .stop(crate::focus::Role::Button)
    .on_press({
        let pressed = Rc::clone(&pressed);
        move |_| pressed.set(pressed.get() + 1)
    });
    let (outro, outro_node) = paragraph("And this");
    let mut page = Page::new(block(vec![intro, box_item(button), outro]));

    page.drag(start_of(intro_node), end_of(outro_node));
    assert_eq!(page.copied().as_deref(), Some("Read this\nAnd this"));

    page.click(first_word_of(label_node));
    assert_eq!(pressed.get(), 1, "a press on the control is the control's");
    assert_eq!(page.copied(), None, "and selects none of its text");
}

#[test]
fn a_press_on_a_selectable_card_is_still_the_card_s_tap() {
    fresh();
    let (words, node) = paragraph("Card text");
    let taps = Rc::new(Cell::new(0));
    let card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(300.0),
        |_| RectStyle::default(),
        vec![words],
    )
    .unwrap()
    .on_press({
        let taps = Rc::clone(&taps);
        move |_| taps.set(taps.get() + 1)
    })
    .selectable(|| true);
    let mut page = Page::new(card);

    page.click(first_word_of(node));

    assert_eq!(taps.get(), 1);
}

#[test]
fn a_finger_held_on_a_word_selects_it_and_lifting_it_taps_nothing_around() {
    fresh();
    let (words, node) = paragraph("Hold here please");
    let taps = Rc::new(Cell::new(0));
    let card = StyledContainer::new(
        LayoutStyle::new().flex_column().width(300.0),
        |_| RectStyle::default(),
        vec![words],
    )
    .unwrap()
    .on_press({
        let taps = Rc::clone(&taps);
        move |_| taps.set(taps.get() + 1)
    })
    .selectable(|| true);
    let mut page = Page::new(card);

    page.hold_finger(first_word_of(node));
    assert_eq!(page.copied().as_deref(), Some("Hold"));
    assert_eq!(taps.get(), 0, "the lift completes no tap of the card");
}

#[test]
fn a_finger_held_on_text_in_a_box_that_answers_it_opens_that_and_selects_nothing() {
    fresh();
    let (words, node) = paragraph("Menu owner");
    let held = Rc::new(Cell::new(0));
    let owner = StyledContainer::new(
        LayoutStyle::new().flex_column().width(300.0),
        |_| RectStyle::default(),
        vec![words],
    )
    .unwrap()
    .on_long_press({
        let held = Rc::clone(&held);
        move || held.set(held.get() + 1)
    });
    let mut page = Page::new(block(vec![box_item(owner)]));

    page.hold_finger(first_word_of(node));

    assert_eq!(held.get(), 1);
    assert_eq!(page.copied(), None);
}

fn selection_bands(page: &Page) -> usize {
    page.filled_with(use_theme_tokens().selection())
}

#[test]
fn what_is_selected_is_drawn_over_the_theme_s_selection_band_and_nothing_else_is() {
    fresh();
    let (first, first_node) = paragraph("Banded");
    let (second, _) = paragraph("Not banded");
    let mut page = Page::new(block(vec![first, second]));
    assert_eq!(selection_bands(&page), 0);

    page.drag(start_of(first_node), end_of(first_node));

    assert_eq!(
        selection_bands(&page),
        1,
        "one band, behind the one line selected"
    );
}

#[test]
fn the_mouse_shows_the_text_cursor_over_text_a_block_selects() {
    fresh();
    let (words, node) = paragraph("Pointable");
    let (plain, plain_node) = paragraph("Not this");
    let mut page = Page::new(column(vec![box_item(block(vec![words])), plain]));

    page.move_to(first_word_of(node));
    assert_eq!(crate::requested_cursor(), Cursor::Text);

    page.move_to(first_word_of(plain_node));
    assert_eq!(crate::requested_cursor(), Cursor::Default);
}

#[test]
fn a_paragraph_whose_text_changes_keeps_its_selection_inside_what_it_says_now() {
    fresh();
    let content = signal("A longer sentence".to_string());
    let text = Text::new(move || content.get(), LayoutStyle::new(), style).unwrap();
    let node = text.layout_node();
    let mut page = Page::new(block(vec![box_item(text)]));

    page.drag(start_of(node), end_of(node));
    content.set("Short".to_string());

    assert_eq!(page.copied().as_deref(), Some("Short"));
}

#[test]
fn a_document_is_told_which_box_is_a_block_and_selects_its_text_itself() {
    fresh();
    let document = crate::on_a_document();
    let (paragraph_item, node) = paragraph("The document's own");
    let block = block(vec![paragraph_item]);
    let marked = match block.view() {
        ui_tree::RenderNode::Element { element, .. } => element.selecting,
        _ => panic!("expected the block's element"),
    };
    let plain = match column(vec![]).view() {
        ui_tree::RenderNode::Element { element, .. } => element.selecting,
        _ => panic!("expected the box's element"),
    };
    let mut page = Page::new(block);

    page.drag(start_of(node), end_of(node));
    let copied = page.copied();
    drop(document);

    assert_eq!(marked, Selecting::Text);
    assert_eq!(plain, Selecting::Inherited);
    assert_eq!(
        copied, None,
        "the kernel holds no selection of its own there"
    );
}

/// "Press ", a box holding `held`, then " to search", as one paragraph.
fn holding(held: Box<dyn LayoutItem>) -> (Box<dyn LayoutItem>, NodeId) {
    let text = Text::runs(
        vec![
            TextRun::new(|| "Press ".to_string()),
            TextRun::holding(held),
            TextRun::new(|| " to search".to_string()),
        ],
        LayoutStyle::new(),
        |_| style(),
    )
    .unwrap();
    let node = text.layout_node();
    (box_item(text), node)
}

fn key_cap() -> Box<dyn LayoutItem> {
    let (cap, _) = paragraph("Ctrl K");
    box_item(Container::new(LayoutStyle::row(), vec![cap]).unwrap())
}

fn search_button() -> Box<dyn LayoutItem> {
    let (label, _) = paragraph("Search");
    box_item(
        StyledContainer::new(LayoutStyle::row(), |_| RectStyle::default(), vec![label])
            .unwrap()
            .stop(renderer_core::Role::Button)
            .on_press(|_| {}),
    )
}

#[test]
fn a_copy_takes_the_words_a_box_among_the_words_shows_in_its_place() {
    fresh();
    let (text, node) = holding(key_cap());
    let mut page = Page::new(block(vec![text]));

    page.click(start_of(node));
    assert_eq!(page.chord('a'), EventResult::Handled);

    assert_eq!(page.copied().as_deref(), Some("Press Ctrl K to search"));
}

#[test]
fn a_copy_passes_over_a_control_among_the_words() {
    fresh();
    let (text, node) = holding(search_button());
    let mut page = Page::new(block(vec![text]));

    page.click(start_of(node));
    assert_eq!(page.chord('a'), EventResult::Handled);

    assert_eq!(page.copied().as_deref(), Some("Press  to search"));
}

#[test]
fn the_words_inside_a_box_among_the_words_are_no_paragraph_of_their_own() {
    fresh();
    let (title, title_node) = paragraph("Title");
    let (text, _) = holding(key_cap());
    let mut page = Page::new(block(vec![title, text]));

    page.click(start_of(title_node));
    assert_eq!(page.chord('a'), EventResult::Handled);

    assert_eq!(
        page.copied().as_deref(),
        Some("Title\nPress Ctrl K to search")
    );
}

/// A selectable column holding one paragraph for each string `said` lists, kept by the string it says, with the node each was built on.
struct Thread {
    said: reactive_core::RwSignal<Vec<&'static str>>,
    nodes: Rc<std::cell::RefCell<Vec<(&'static str, NodeId)>>>,
}

impl Thread {
    fn new(said: Vec<&'static str>) -> (Self, Page) {
        let said = signal(said);
        let nodes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let built = Rc::clone(&nodes);
        let list = ReactiveList::new(
            LayoutStyle::new().flex_column().width(300.0),
            move || said.get(),
            |said: &&'static str| *said,
            move |said| {
                let (item, node) = paragraph(said.peek());
                built.borrow_mut().push((said.peek(), node));
                Ok(item)
            },
        )
        .unwrap();
        let page = Page::new(block(vec![box_item(list)]));
        (Self { said, nodes }, page)
    }

    fn says(&self, page: &mut Page, said: Vec<&'static str>) {
        self.said.set(said);
        page.settle();
    }

    fn node(&self, said: &str) -> NodeId {
        let nodes = self.nodes.borrow();
        let (_, node) = nodes.iter().rev().find(|(held, _)| *held == said).unwrap();
        *node
    }
}

#[test]
fn a_selection_stays_when_a_paragraph_it_does_not_reach_is_replaced() {
    fresh();
    let (thread, mut page) = Thread::new(vec!["First words", "Still arriving"]);

    page.drag(
        start_of(thread.node("First words")),
        end_of(thread.node("First words")),
    );
    thread.says(&mut page, vec!["First words", "Arrived whole", "And more"]);

    assert_eq!(page.copied().as_deref(), Some("First words"));
    assert_eq!(selection_bands(&page), 1);
}

#[test]
fn a_selection_ending_in_a_paragraph_that_leaves_ends_where_the_one_before_it_does() {
    fresh();
    let (thread, mut page) = Thread::new(vec!["Above", "Between", "a | b"]);

    page.drag(start_of(thread.node("Above")), end_of(thread.node("a | b")));
    thread.says(&mut page, vec!["Above", "Between", "a", "b"]);

    assert_eq!(page.copied().as_deref(), Some("Above\nBetween"));
}

#[test]
fn a_selection_starting_in_a_paragraph_that_leaves_starts_where_the_one_after_it_does() {
    fresh();
    let (thread, mut page) = Thread::new(vec!["Gone", "Kept", "Last"]);

    page.drag(start_of(thread.node("Gone")), end_of(thread.node("Last")));
    thread.says(&mut page, vec!["Kept", "Last"]);

    assert_eq!(page.copied().as_deref(), Some("Kept\nLast"));
}

#[test]
fn a_selection_goes_with_the_only_paragraph_it_was_in_and_with_the_last_of_its_block() {
    fresh();
    let (thread, mut page) = Thread::new(vec!["One", "Two"]);

    page.drag(start_of(thread.node("Two")), end_of(thread.node("Two")));
    thread.says(&mut page, vec!["One"]);
    assert_eq!(page.copied(), None);

    page.shifted(NamedKey::Home);
    assert_eq!(
        page.copied().as_deref(),
        Some("One"),
        "the caret stood at the end of the paragraph before"
    );

    thread.says(&mut page, vec![]);
    assert_eq!(page.copied(), None);
    assert_eq!(
        page.shifted(NamedKey::Home),
        EventResult::Ignored,
        "with no text left in the block there is no selection to stretch"
    );
}

#[test]
fn a_paragraph_arriving_inside_a_selection_is_part_of_it() {
    fresh();
    let (thread, mut page) = Thread::new(vec!["Top", "Bottom"]);

    page.drag(start_of(thread.node("Top")), end_of(thread.node("Bottom")));
    thread.says(&mut page, vec!["Top", "Middle", "Bottom"]);

    assert_eq!(page.copied().as_deref(), Some("Top\nMiddle\nBottom"));
    assert_eq!(selection_bands(&page), 3);
}

#[test]
fn shift_and_the_arrows_reach_a_paragraph_that_arrived_after_the_press() {
    fresh();
    let (thread, mut page) = Thread::new(vec!["Upper"]);

    page.click(start_of(thread.node("Upper")));
    thread.says(&mut page, vec!["Upper", "Lower"]);
    page.shifted(NamedKey::ArrowDown);

    assert_eq!(page.copied().as_deref(), Some("Upper\n"));
}

#[test]
fn a_drag_begun_before_a_paragraph_arrived_goes_on_into_it() {
    fresh();
    let (thread, mut page) = Thread::new(vec!["Pressed here"]);

    page.press(start_of(thread.node("Pressed here")), PointerSource::Mouse);
    thread.says(&mut page, vec!["Pressed here", "Came later"]);
    page.move_to(end_of(thread.node("Came later")));

    assert_eq!(page.copied().as_deref(), Some("Pressed here\nCame later"));
}

#[test]
fn a_paragraph_that_grows_inside_a_selection_is_selected_whole_and_one_the_selection_ends_in_keeps_its_end()
 {
    fresh();
    let middle = signal("grows".to_string());
    let last = signal("ends".to_string());
    let (top, top_node) = paragraph("Top");
    let growing = |said: reactive_core::RwSignal<String>| {
        Text::new(move || said.get(), LayoutStyle::new(), style).unwrap()
    };
    let (middle_text, last_text) = (growing(middle), growing(last));
    let last_node = last_text.layout_node();
    let mut page = Page::new(block(vec![top, box_item(middle_text), box_item(last_text)]));

    page.drag(start_of(top_node), end_of(last_node));
    middle.set("grows on".to_string());
    last.set("ends no more".to_string());
    page.settle();

    assert_eq!(page.copied().as_deref(), Some("Top\ngrows on\nends"));
}

#[test]
fn a_paragraph_that_changed_places_is_copied_where_it_stands_now() {
    fresh();
    let (thread, mut page) = Thread::new(vec!["a", "b", "c"]);

    page.drag(start_of(thread.node("a")), end_of(thread.node("c")));
    thread.says(&mut page, vec!["a", "c", "b"]);

    assert_eq!(page.copied().as_deref(), Some("a\nc"));
    assert_eq!(selection_bands(&page), 2);
}

pub(super) fn cells(role: Role, words: [&'static str; 3]) -> Container {
    let cells = words.map(|words| {
        let cell = Container::new(LayoutStyle::new().width(90.0), vec![paragraph(words).0]);
        box_item(cell.unwrap().role(role.clone()))
    });
    Container::new(LayoutStyle::row(), cells.into())
        .unwrap()
        .role(Role::Row)
}

#[test]
fn a_table_is_copied_as_lines_with_a_tab_between_the_cells_of_each() {
    fresh();
    let (before, before_node) = paragraph("Prices");
    let mut page = Page::new(block(vec![
        before,
        box_item(cells(Role::ColumnHeader, ["Fruit", "Kilo", "Box"])),
        box_item(cells(Role::Cell, ["Pear", "2", "18"])),
        box_item(cells(Role::Cell, ["", "3", ""])),
        paragraph("Each day").0,
    ]));

    page.click(start_of(before_node));
    page.chord('a');

    assert_eq!(
        page.copied().as_deref(),
        Some("Prices\nFruit\tKilo\tBox\nPear\t2\t18\n\t3\t\nEach day")
    );
}

#[test]
fn a_cell_with_nothing_to_select_keeps_its_column_and_the_paragraphs_of_one_share_it() {
    fresh();
    let cell = |children| {
        let cell = Container::new(LayoutStyle::new().flex_column().width(90.0), children).unwrap();
        box_item(cell.role(Role::Cell))
    };
    let (first, first_node) = paragraph("Pear");
    let row = Container::new(
        LayoutStyle::row(),
        vec![
            cell(vec![first]),
            cell(vec![]),
            cell(vec![paragraph("Two").0, paragraph("boxes").0]),
        ],
    )
    .unwrap()
    .role(Role::Row);
    let mut page = Page::new(block(vec![box_item(row)]));

    page.click(start_of(first_node));
    page.chord('a');

    assert_eq!(page.copied().as_deref(), Some("Pear\t\tTwo boxes"));
}

/// A line of code beside its number, which is left out of the block around it.
fn numbered(number: &'static str, code: &'static str) -> (Box<dyn LayoutItem>, [NodeId; 2]) {
    let (number, number_node) = paragraph(number);
    let (code, code_node) = paragraph(code);
    let gutter = Container::new(LayoutStyle::new().width(40.0), vec![number])
        .unwrap()
        .selectable(|| false);
    let line = Container::new(LayoutStyle::row(), vec![box_item(gutter), code]).unwrap();
    (box_item(line), [number_node, code_node])
}

#[test]
fn text_left_out_of_a_block_is_neither_selected_nor_copied() {
    fresh();
    let (first, [first_number, first_code]) = numbered("1", "let a;");
    let (second, [_, second_code]) = numbered("2", "let b;");
    let mut page = Page::new(block(vec![first, second]));

    page.drag(start_of(first_code), end_of(second_code));
    assert_eq!(page.copied().as_deref(), Some("let a;\nlet b;"));
    assert_eq!(selection_bands(&page), 2, "a band behind each line of code");

    page.chord('a');
    assert_eq!(page.copied().as_deref(), Some("let a;\nlet b;"));

    page.clicks(first_word_of(first_number), 2);
    assert_eq!(page.copied(), None);
    page.move_to(first_word_of(first_number));
    assert_eq!(crate::requested_cursor(), Cursor::Default);
}

#[test]
fn a_block_inside_text_left_out_is_selected_with_the_one_around() {
    fresh();
    let (kept, _) = paragraph("Kept");
    let left_out = column(vec![
        paragraph("Left out").0,
        box_item(column(vec![kept]).selectable(|| true)),
    ])
    .selectable(|| false);
    let (first, first_node) = paragraph("First");
    let mut page = Page::new(block(vec![first, box_item(left_out)]));

    page.click(start_of(first_node));
    page.chord('a');

    assert_eq!(page.copied().as_deref(), Some("First\nKept"));
}

#[test]
fn text_left_out_while_it_is_selected_leaves_the_selection() {
    fresh();
    let (first, first_node) = paragraph("First");
    let (second, second_node) = paragraph("Second");
    let selects = signal(true);
    let second = column(vec![second]).selectable(move || selects.get());
    let mut page = Page::new(block(vec![first, box_item(second)]));
    page.drag(start_of(first_node), end_of(second_node));
    assert_eq!(page.copied().as_deref(), Some("First\nSecond"));

    selects.set(false);
    page.settle();

    assert_eq!(page.copied().as_deref(), Some("First"));
    assert_eq!(selection_bands(&page), 1);
}

fn picture(words: &'static str) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(80.0).height(40.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .copies(move || words)
}

#[test]
fn a_box_among_a_paragraph_s_words_copies_the_words_it_says_in_place_of_those_it_shows() {
    fresh();
    let mention = StyledContainer::new(
        LayoutStyle::new(),
        |_| RectStyle::default(),
        vec![paragraph("@ada").0],
    )
    .unwrap()
    .copies(|| "Ada Lovelace");
    let words = Text::runs(
        vec![
            TextRun::new(|| "Ask ".to_string()),
            TextRun::holding(mention),
            TextRun::new(|| " or ".to_string()),
            TextRun::holding(picture("a map")),
        ],
        LayoutStyle::new(),
        |style| style,
    )
    .unwrap();
    let node = words.layout_node();
    let mut page = Page::new(block(vec![box_item(words)]));

    page.drag(start_of(node), end_of(node));

    assert_eq!(page.copied().as_deref(), Some("Ask Ada Lovelace or a map"));
}

#[test]
fn a_box_copies_what_it_shows_while_what_it_would_copy_reads_none() {
    fresh();
    let words = signal(None);
    let (shown, node) = paragraph("@ada");
    let card = StyledContainer::new(LayoutStyle::new(), |_| RectStyle::default(), vec![shown])
        .unwrap()
        .copies(move || words.get());
    let mut page = Page::new(block(vec![box_item(card)]));

    page.drag(start_of(node), end_of(node));
    assert_eq!(page.copied().as_deref(), Some("@ada"));

    words.set(Some("Ada Lovelace"));
    page.drag(start_of(node), end_of(node));
    assert_eq!(page.copied().as_deref(), Some("Ada Lovelace"));
}

#[test]
fn a_picture_between_paragraphs_copies_its_words_on_a_line_of_their_own() {
    fresh();
    let (first, first_node) = paragraph("Before");
    let (last, last_node) = paragraph("After");
    let mut page = Page::new(block(vec![first, box_item(picture("A map of Oslo")), last]));

    page.drag(start_of(first_node), end_of(last_node));

    assert_eq!(
        page.copied().as_deref(),
        Some("Before\nA map of Oslo\nAfter")
    );
}

#[test]
fn a_press_on_the_words_of_a_box_that_copies_its_own_takes_it_whole() {
    fresh();
    let (first, first_node) = paragraph("By");
    let (shown, shown_node) = paragraph("ada lovelace");
    let card = column(vec![shown]).copies(|| "ada@example.org");
    let mut page = Page::new(block(vec![first, box_item(card)]));

    page.click(first_word_of(shown_node));
    assert_eq!(page.copied().as_deref(), Some("ada@example.org"));
    assert_eq!(selection_bands(&page), 1, "the band is behind all it shows");

    page.shift_click(start_of(first_node));
    assert_eq!(page.copied().as_deref(), Some("By\n"));

    page.shifted(NamedKey::End);
    page.shifted(NamedKey::ArrowRight);
    assert_eq!(page.copied(), None, "stretched back to where it started");
    page.shifted(NamedKey::ArrowRight);
    assert_eq!(page.copied().as_deref(), Some("ada@example.org"));
}

#[test]
fn a_control_that_says_what_it_copies_is_copied_and_one_that_does_not_is_passed_over() {
    fresh();
    let control = |label: &'static str| {
        StyledContainer::new(
            LayoutStyle::new(),
            |_| RectStyle::default(),
            vec![paragraph(label).0],
        )
        .unwrap()
        .stop(crate::focus::Role::Button)
    };
    let (first, first_node) = paragraph("Start");
    let mut page = Page::new(block(vec![
        first,
        box_item(control("Close")),
        box_item(control("@ada").copies(|| "Ada")),
    ]));

    page.click(start_of(first_node));
    page.chord('a');

    assert_eq!(page.copied().as_deref(), Some("Start\nAda"));
}

#[test]
fn a_document_is_told_what_is_left_out_of_a_block_and_what_is_taken_whole() {
    fresh();
    let told = |node: NodeId| super::selecting_of(node);
    let left_out = column(vec![]).selectable(|| false);
    let whole = picture("A map");
    let outside = picture("Outside every block");
    let nodes = [left_out.layout_node(), whole.layout_node()];
    let outside_node = outside.layout_node();
    let _page = Page::new(column(vec![
        box_item(block(vec![box_item(left_out), box_item(whole)])),
        box_item(outside),
    ]));

    assert_eq!(nodes.map(told), [Selecting::Nothing, Selecting::Whole]);
    assert_eq!(told(outside_node), Selecting::Inherited);
}

/// A button beside the page copies what is selected and selects all of it, as the keys do, and neither press lets the selection go.
#[test]
fn a_button_that_copies_acts_on_the_text_selected_outside_a_field() {
    fresh();
    let does = |command: EditCommand| {
        let button = StyledContainer::new(
            LayoutStyle::new().width(40.0).height(20.0),
            |_| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .stop(Role::Button)
        .command(command);
        let node = button.layout_node();
        (box_item(button), node)
    };
    let (copy, on_copy) = does(EditCommand::Copy);
    let (all, on_all) = does(EditCommand::SelectAll);
    let (first, first_node) = paragraph("First paragraph");
    let (second, _) = paragraph("Second one");
    let mut page = Page::new(column(vec![
        copy,
        all,
        box_item(block(vec![first, second])),
    ]));
    crate::test_support::take_copied();
    page.click(start_of(on_copy));
    assert_eq!(crate::test_support::take_copied(), None);

    page.clicks(first_word_of(first_node), 2);
    page.click(start_of(on_copy));
    assert_eq!(crate::test_support::take_copied().as_deref(), Some("First"));
    page.click(start_of(on_all));
    page.click(start_of(on_copy));
    assert_eq!(
        crate::test_support::take_copied().as_deref(),
        Some("First paragraph\nSecond one")
    );
}
