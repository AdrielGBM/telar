use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use geometry_core::Rect;
use layout_core::{LayoutStyle, NodeId};
use platform_core::{
    Cursor, Delivery, Event, Key, ModifiersState, NamedKey, PointerButton, PointerSource,
};
use reactive_core::{advance_clock, fire_timers, signal};
use renderer_core::{Color, DrawCommand, Paint, RectStyle, TextStyle};
use theme_core::use_theme_tokens;
use ui_tree::{Component, EventResult};

use super::Selectable;
use crate::container::Container;
use crate::context::reset_layout_runtime;
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::StyledContainer;
use crate::text::{Text, TextRun};
use crate::window_root::WindowRoot;
use ui_tree::ComponentList;

thread_local! {
    static COPIED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// A clipboard each test thread reads its own copy from, so tests running side by side never see each other's.
struct ThreadClipboard;

impl services_core::Clipboard for ThreadClipboard {
    fn text(&self) -> Option<String> {
        COPIED.with(|copied| copied.borrow().clone())
    }
    fn set_text(&self, text: &str) {
        COPIED.with(|copied| *copied.borrow_mut() = Some(text.to_string()));
    }
}

fn style() -> TextStyle {
    TextStyle::new(16.0, Color::BLACK)
}

fn paragraph(content: &'static str) -> (Box<dyn LayoutItem>, NodeId) {
    let text = Text::new(move || content.to_string(), LayoutStyle::new(), style).unwrap();
    let node = text.layout_node();
    (box_item(text), node)
}

const FINGER: PointerSource = PointerSource::Touch { id: 1 };

struct Page {
    tree: ComponentList,
}

impl Page {
    fn new(root: impl LayoutItem + 'static) -> Self {
        services_core::set_clipboard(Arc::new(ThreadClipboard));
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
    fn send(&mut self, mut event: Event) -> EventResult {
        crate::count_press(&mut event);
        crate::observe_keyboard(&event);
        crate::pointer::observe_pointer(&event);
        let tree = &mut self.tree;
        reactive_core::batch(|| tree.on_event(&event))
    }

    fn press(&mut self, (x, y): (f32, f32), source: PointerSource) {
        self.send(Event::PointerPressed {
            x: x.into(),
            y: y.into(),
            button: PointerButton::Primary,
            source,
            count: None,
        });
    }

    fn release(&mut self, (x, y): (f32, f32), source: PointerSource) {
        self.send(Event::PointerReleased {
            x: x.into(),
            y: y.into(),
            button: PointerButton::Primary,
            source,
            delivery: Delivery::Direct,
        });
    }

    fn move_to(&mut self, (x, y): (f32, f32)) {
        self.send(Event::PointerMoved {
            x: x.into(),
            y: y.into(),
            source: PointerSource::Mouse,
        });
    }

    fn click(&mut self, at: (f32, f32)) {
        self.press(at, PointerSource::Mouse);
        self.release(at, PointerSource::Mouse);
    }

    /// `count` clicks in a row at `at`, which the window counts as a double or a triple click.
    fn clicks(&mut self, at: (f32, f32), count: u32) {
        for _ in 0..count {
            self.click(at);
        }
    }

    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.press(from, PointerSource::Mouse);
        self.move_to(to);
        self.release(to, PointerSource::Mouse);
    }

    fn holding<R>(&mut self, modifiers: ModifiersState, act: impl FnOnce(&mut Self) -> R) -> R {
        self.send(Event::ModifiersChanged { modifiers });
        let answer = act(self);
        self.send(Event::ModifiersChanged {
            modifiers: ModifiersState::default(),
        });
        answer
    }

    fn key(&mut self, key: Key, modifiers: ModifiersState) -> EventResult {
        self.holding(modifiers, |page| {
            page.send(Event::KeyPressed {
                key,
                modifiers,
                unmodified: None,
                delivery: Delivery::Direct,
            })
        })
    }

    fn chord(&mut self, letter: char) -> EventResult {
        self.key(
            Key::Char(letter),
            platform_core::keyboard_convention().primary(),
        )
    }

    fn shifted(&mut self, key: NamedKey) -> EventResult {
        self.key(Key::Named(key), SHIFT)
    }

    fn shift_click(&mut self, at: (f32, f32)) {
        self.holding(SHIFT, |page| page.click(at));
    }

    /// What the primary modifier and C put on the clipboard.
    fn copied(&mut self) -> Option<String> {
        COPIED.with(|copied| copied.borrow_mut().take());
        self.chord('c');
        COPIED.with(|copied| copied.borrow_mut().take())
    }

    fn hold_finger(&mut self, at: (f32, f32)) {
        self.press(at, FINGER);
        advance_clock(use_theme_tokens().motion_long_press());
        fire_timers();
        self.release(at, FINGER);
    }
}

const SHIFT: ModifiersState = ModifiersState {
    is_shift: true,
    is_ctrl: false,
    is_alt: false,
    is_meta: false,
};

fn rect(node: NodeId) -> Rect {
    crate::absolute_rect(node).expect("the paragraph is laid out")
}

/// Where a press lands before a paragraph's first letter.
fn start_of(node: NodeId) -> (f32, f32) {
    let r = rect(node);
    (r.x + 0.5, r.y + r.height / 2.0)
}

/// Where a press lands past a paragraph's last letter.
fn end_of(node: NodeId) -> (f32, f32) {
    let r = rect(node);
    (r.x + r.width - 0.5, r.y + r.height / 2.0)
}

/// Where a press lands on a paragraph's first word.
fn first_word_of(node: NodeId) -> (f32, f32) {
    let r = rect(node);
    (r.x + 6.0, r.y + r.height / 2.0)
}

fn fresh() {
    reset_layout_runtime();
    crate::pointer::reset_pointer();
    crate::focus::clear();
}

fn column(children: Vec<Box<dyn LayoutItem>>) -> Container {
    Container::new(LayoutStyle::new().flex_column().width(300.0), children).unwrap()
}

fn block(children: Vec<Box<dyn LayoutItem>>) -> Container {
    column(children).selectable()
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
    .selectable();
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
    .selectable();
    let mut page = Page::new(card);

    page.hold_finger(first_word_of(node));
    assert_eq!(page.copied().as_deref(), Some("Hold"));
    assert_eq!(taps.get(), 0, "the lift completes no tap of the card");

    page.press(first_word_of(node), FINGER);
    page.release(first_word_of(node), FINGER);
    assert_eq!(taps.get(), 1, "a quick tap is still the card's");
    assert_eq!(page.copied(), None, "and lets the selection go");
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
    let selection = Paint::Solid(use_theme_tokens().selection());
    page.tree
        .commands()
        .iter()
        .filter(|command| {
            matches!(command, DrawCommand::Rect { style, .. } if style.fill == Some(selection))
        })
        .count()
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
    let was = ui_tree::set_element_capture(true);
    let (paragraph_item, node) = paragraph("The document's own");
    let block = block(vec![paragraph_item]);
    let marked = match block.view() {
        ui_tree::RenderNode::Element { element, .. } => element.selectable,
        _ => panic!("expected the block's element"),
    };
    let plain = match column(vec![]).view() {
        ui_tree::RenderNode::Element { element, .. } => element.selectable,
        _ => panic!("expected the box's element"),
    };
    let mut page = Page::new(block);

    page.drag(start_of(node), end_of(node));
    let copied = page.copied();
    ui_tree::set_element_capture(was);

    assert!(marked, "the block's element is marked");
    assert!(!plain, "a box marked nothing is not");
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
