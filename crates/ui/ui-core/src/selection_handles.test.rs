use std::time::Duration;

use geometry_core::Size;
use layout_core::LayoutStyle;
use platform_core::{
    AccessAction, AccessNode, Delivery, Event, Key, ModifiersState, NamedKey, PointerSource,
};
use reactive_core::{advance_clock, fire_timers};
use renderer_core::{Color, DrawCommand, Paint, RectStyle, Role, TextStyle};

use super::*;
use crate::scroll_area::LayoutScrollArea;
use crate::test_support::{install_thread_clipboard, take_copied};
use crate::{Container, Selectable, SurfaceCanvas};

const FINGER: PointerSource = PointerSource::Touch { id: 1 };

fn paragraph(content: &'static str) -> Box<dyn LayoutItem> {
    let style = || TextStyle::new(16.0, Color::BLACK);
    let layout = LayoutStyle::new().min_height(20.0);
    box_item(Text::new(move || content.to_string(), layout, style).unwrap())
}

fn column(children: Vec<Box<dyn LayoutItem>>) -> Container {
    let layout = LayoutStyle::new().flex_column().width(300.0).pad(40.0);
    Container::new(layout, children).unwrap()
}

fn block(children: Vec<Box<dyn LayoutItem>>) -> Box<dyn LayoutItem> {
    box_item(column(children).selectable(|| true))
}

/// A window of 400 by 400 a finger works, driven past its overlays as a runner drives one.
struct Phone {
    canvas: SurfaceCanvas,
}

impl Phone {
    fn new(build: impl FnOnce() -> Box<dyn LayoutItem>) -> Self {
        install_thread_clipboard();
        take_copied();
        let size = Size::new(400.0, 400.0);
        let canvas = SurfaceCanvas::new(size, || Ok(build())).unwrap();
        canvas.resize(size);
        Self { canvas }
    }

    fn send(&self, event: Event) {
        crate::observe_keyboard(&event);
        crate::pointer::observe_pointer(&event);
        self.canvas.dispatch_own(&event);
        self.settle();
    }

    fn settle(&self) {
        self.canvas.relayout_if_dirty();
        self.canvas.relayout_if_dirty();
    }

    fn wait(&self, by: Duration) {
        advance_clock(by);
        fire_timers();
        self.settle();
    }

    fn press_by(&self, (x, y): (f32, f32), source: PointerSource) {
        self.send(Event::PointerPressed {
            x: x.into(),
            y: y.into(),
            button: PointerButton::Primary,
            source,
            count: None,
        });
    }

    fn move_by(&self, (x, y): (f32, f32), source: PointerSource) {
        self.send(Event::PointerMoved {
            x: x.into(),
            y: y.into(),
            source,
        });
    }

    fn lift_by(&self, (x, y): (f32, f32), source: PointerSource) {
        self.send(Event::PointerReleased {
            x: x.into(),
            y: y.into(),
            button: PointerButton::Primary,
            source,
            delivery: Delivery::Direct,
        });
    }

    fn tap(&self, at: (f32, f32)) {
        self.press_by(at, FINGER);
        self.lift_by(at, FINGER);
    }

    /// Holds a finger on the first word of what a reader calls `name`.
    fn hold_on(&self, name: &str) {
        let r = self.shown(name);
        self.hold_at((r.x + 6.0, r.y + 10.0));
    }

    fn hold_at(&self, at: (f32, f32)) {
        self.press_by(at, FINGER);
        self.wait(use_theme_tokens().motion_long_press());
        self.lift_by(at, FINGER);
    }

    fn named(&self, name: &str) -> Option<AccessNode> {
        let nodes = self.canvas.access_snapshot();
        nodes.into_iter().find(|node| node.name == name)
    }

    /// Where a reader is told the words `name` are.
    fn shown(&self, name: &str) -> Rect {
        let named = self.named(name).map(|node| node.rect);
        named.unwrap_or_else(|| {
            let nodes = self.canvas.access_snapshot();
            panic!(
                "no {name:?} among {:?}",
                nodes.iter().map(|n| &n.name).collect::<Vec<_>>()
            )
        })
    }

    fn button(&self, name: &str) -> Option<AccessNode> {
        self.named(name).filter(|node| node.role == Role::Button)
    }

    fn tap_button(&self, name: &str) {
        let button = self.button(name).expect("the bar shows it");
        self.tap(center(button.rect));
    }

    /// The bands drawn behind what is selected, top to bottom, where the window shows them.
    fn bands(&self) -> Vec<Rect> {
        let selection = Paint::Solid(use_theme_tokens().selection());
        let commands = self.canvas.frame_commands();
        let mut placed = vec![Transform::IDENTITY];
        let mut bands = Vec::new();
        for command in commands.iter() {
            let at = *placed.last().unwrap();
            match command {
                DrawCommand::PushMatrix { transform } => placed.push(transform.then(at)),
                DrawCommand::PopMatrix => {
                    placed.pop();
                }
                DrawCommand::Rect { rect, style } if style.fill == Some(selection) => {
                    bands.push(Rect::new(
                        rect.x + at.e,
                        rect.y + at.f,
                        rect.width,
                        rect.height,
                    ));
                }
                _ => {}
            }
        }
        bands
    }

    /// Where a finger takes the handle under the last letter selected, and where that letter ends.
    fn end_handle(&self) -> ((f32, f32), (f32, f32)) {
        let last = *self.bands().last().expect("something is selected");
        let (x, foot) = (last.x + last.width, last.y + last.height);
        ((x + 8.0, foot + 8.0), (x, foot - last.height / 2.0))
    }

    fn start_handle(&self) -> ((f32, f32), (f32, f32)) {
        let first = self.bands()[0];
        let foot = first.y + first.height;
        (
            (first.x - 8.0, foot + 8.0),
            (first.x, foot - first.height / 2.0),
        )
    }

    /// Drags the handle `taken` describes until the edge it moves is at `to`.
    fn drag_handle(&self, taken: ((f32, f32), (f32, f32)), to: (f32, f32)) {
        let released = self.carry_handle(taken, to);
        self.lift_by(released, FINGER);
    }

    fn carry_handle(&self, (at, edge): ((f32, f32), (f32, f32)), to: (f32, f32)) -> (f32, f32) {
        let to = (at.0 + to.0 - edge.0, at.1 + to.1 - edge.1);
        self.press_by(at, FINGER);
        self.move_by(to, FINGER);
        to
    }

    /// The surface point past the last letter of what a reader calls `name`.
    fn past(&self, name: &str) -> (f32, f32) {
        let r = self.shown(name);
        (r.x + r.width - 1.0, r.y + 10.0)
    }

    fn before(&self, name: &str) -> (f32, f32) {
        let r = self.shown(name);
        (r.x, r.y + 10.0)
    }
}

fn center(r: Rect) -> (f32, f32) {
    (r.x + r.width / 2.0, r.y + r.height / 2.0)
}

fn two_paragraphs() -> Phone {
    Phone::new(|| {
        block(vec![
            paragraph("First words here"),
            paragraph("Second line"),
        ])
    })
}

#[test]
fn a_word_held_is_stretched_by_its_end_handle_into_the_next_paragraph_and_copied_from_the_bar() {
    let phone = two_paragraphs();
    phone.hold_on("First words here");

    phone.drag_handle(phone.end_handle(), phone.past("Second line"));
    phone.tap_button("Copy");

    assert_eq!(
        take_copied().as_deref(),
        Some("First words here\nSecond line")
    );
    assert!(phone.button("Copy").is_none(), "what is copied is let go");
    assert!(phone.bands().is_empty());
}

#[test]
fn a_handle_dragged_past_the_other_goes_on_from_there_as_the_other_one() {
    let phone = two_paragraphs();
    phone.hold_on("Second line");

    phone.drag_handle(phone.end_handle(), phone.before("First words here"));
    phone.tap_button("Copy");
    assert_eq!(take_copied().as_deref(), Some("First words here\n"));

    phone.hold_on("Second line");
    phone.drag_handle(phone.end_handle(), phone.before("First words here"));
    phone.drag_handle(phone.start_handle(), phone.past("Second line"));
    phone.tap_button("Copy");
    assert_eq!(take_copied().as_deref(), Some("Second line"));
}

#[test]
fn the_end_handle_of_right_to_left_text_hangs_at_its_left_and_stretches_it_that_way() {
    const WORDS: &str = "اختر هذه الكلمات";
    let phone = Phone::new(|| block(vec![paragraph(WORDS)]));
    let words = phone.shown(WORDS);
    phone.hold_at((words.x + words.width - 6.0, words.y + 10.0));

    let last = *phone.bands().last().expect("a word is selected");
    let taken = (
        (last.x - 8.0, last.y + last.height + 8.0),
        (last.x, last.y + last.height / 2.0),
    );
    phone.drag_handle(taken, (words.x, words.y + 10.0));
    phone.tap_button("Copy");

    assert_eq!(take_copied().as_deref(), Some(WORDS));
}

#[test]
fn a_handle_dragged_onto_the_other_leaves_a_letter_selected() {
    let phone = two_paragraphs();
    phone.hold_on("Second line");

    phone.drag_handle(phone.end_handle(), phone.before("Second line"));
    phone.tap_button("Copy");

    assert_eq!(take_copied().as_deref(), Some("Second"));
}

const LINES: usize = 40;

/// A view of ten lines over a block of forty, each `Line n`.
fn scrolled_lines() -> Phone {
    Phone::new(|| {
        let lines = (0..LINES).map(|at| {
            let name: &'static str = Box::leak(format!("Line {at}").into_boxed_str());
            paragraph(name)
        });
        let layout = LayoutStyle::new().width(400.0).height(200.0);
        box_item(LayoutScrollArea::new(layout, block(lines.collect())).unwrap())
    })
}

const FIRST_LINE: (f32, f32) = (46.0, 50.0);

#[test]
fn a_handle_held_at_the_edge_of_a_scroll_scrolls_it_and_takes_what_comes_into_view() {
    let phone = scrolled_lines();
    phone.hold_at(FIRST_LINE);

    let held_at = phone.carry_handle(phone.end_handle(), (200.0, 199.0));
    for _ in 0..200 {
        phone.wait(Duration::from_millis(16));
    }
    phone.lift_by(held_at, FINGER);
    phone.tap_button("Copy");

    let copied = take_copied().expect("the bar copied");
    assert_eq!(copied.lines().count(), LINES, "{copied}");
}

#[test]
fn a_mouse_held_past_the_edge_of_a_scroll_goes_on_selecting_as_it_scrolls() {
    let phone = scrolled_lines();
    phone.press_by((40.0, 50.0), PointerSource::Mouse);
    phone.move_by((200.0, 230.0), PointerSource::Mouse);
    for _ in 0..300 {
        phone.wait(Duration::from_millis(16));
    }
    phone.lift_by((200.0, 230.0), PointerSource::Mouse);

    phone.canvas.with_entered(crate::text_selection::copy);

    let copied = take_copied().expect("something is selected");
    assert_eq!(copied.lines().count(), LINES, "{copied}");
}

#[test]
fn escape_puts_the_handles_and_the_bar_away_with_the_selection() {
    let phone = two_paragraphs();
    phone.hold_on("Second line");
    assert!(phone.button("Copy").is_some());

    phone.send(Event::KeyPressed {
        key: Key::Named(NamedKey::Escape),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    });

    assert!(phone.button("Copy").is_none());
    assert!(phone.bands().is_empty());
}

#[test]
fn a_tap_elsewhere_puts_them_away_and_a_finger_that_scrolls_does_not() {
    let phone = two_paragraphs();
    phone.hold_on("First words here");

    phone.press_by((350.0, 300.0), FINGER);
    phone.move_by((350.0, 200.0), FINGER);
    phone.lift_by((350.0, 200.0), FINGER);
    assert!(phone.button("Copy").is_some());
    assert_eq!(phone.bands().len(), 1);

    phone.tap((350.0, 300.0));
    assert!(phone.button("Copy").is_none());
    assert!(phone.bands().is_empty());
}

#[test]
fn escape_while_a_handle_is_dragged_puts_the_selection_back_and_keeps_it() {
    let phone = two_paragraphs();
    phone.hold_on("First words here");
    phone.carry_handle(phone.end_handle(), phone.past("Second line"));
    assert_eq!(phone.bands().len(), 2);
    assert!(
        phone.button("Copy").is_none(),
        "the bar is out of the way of the handle"
    );

    phone.send(Event::KeyPressed {
        key: Key::Named(NamedKey::Escape),
        modifiers: ModifiersState::default(),
        unmodified: None,
        delivery: Delivery::Direct,
    });
    phone.tap_button("Copy");

    assert_eq!(take_copied().as_deref(), Some("First"));
}

#[test]
fn select_all_takes_the_whole_block_and_leaves_the_keyboard_where_it_was() {
    let phone = Phone::new(|| {
        let layout = LayoutStyle::new().width(80.0).height(30.0);
        let field = StyledContainer::new(layout, |_| RectStyle::default(), vec![])
            .unwrap()
            .stop(crate::focus::Role::Button);
        let id = field.focus_id().unwrap();
        crate::focus::request(id);
        let words = block(vec![
            paragraph("First words here"),
            paragraph("Second line"),
        ]);
        box_item(
            Container::new(
                LayoutStyle::new().flex_column(),
                vec![box_item(field), words],
            )
            .unwrap(),
        )
    });
    let focused = || phone.canvas.with_entered(crate::focus::current);
    phone.hold_on("Second line");
    let before = focused();

    phone.tap_button("Select all");
    assert_eq!(focused(), before, "the bar takes no keyboard");

    phone.tap_button("Copy");
    assert_eq!(
        take_copied().as_deref(),
        Some("First words here\nSecond line")
    );
}

#[test]
fn a_reader_finds_the_bar_and_copies_with_it() {
    let phone = two_paragraphs();
    phone.hold_on("Second line");
    let copy = phone.button("Copy").expect("a reader is told of it");
    assert!(phone.button("Select all").is_some());

    phone
        .canvas
        .perform_access_action(copy.id.unwrap(), AccessAction::Activate);
    phone.settle();

    assert_eq!(take_copied().as_deref(), Some("Second"));
}

#[test]
fn a_reader_kept_inside_a_dialog_still_finds_the_bar_over_the_text_of_the_dialog() {
    let phone = Phone::new(|| {
        let dialog = Overlay::new(LayoutStyle::new().flex_column(), || {
            Ok(vec![block(vec![paragraph("Asked in a dialog")])])
        });
        box_item(dialog.unwrap())
    });

    phone.hold_on("Asked in a dialog");

    assert!(phone.button("Copy").is_some());
}

#[test]
fn text_selected_with_the_mouse_shows_no_handles() {
    let phone = two_paragraphs();
    let (from, to) = (phone.before("Second line"), phone.past("Second line"));
    phone.press_by(from, PointerSource::Mouse);
    phone.move_by(to, PointerSource::Mouse);
    phone.lift_by(to, PointerSource::Mouse);

    assert_eq!(phone.bands().len(), 1);
    assert!(phone.button("Copy").is_none());
}
