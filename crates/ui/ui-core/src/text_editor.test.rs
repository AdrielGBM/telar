use std::cell::RefCell;
use std::convert::identity;

use layout_core::AvailableSpace;
use platform_core::{Delivery, KeyPress, KeyboardConvention, ScrollDelta};
use reactive_core::signal;
use renderer_core::DrawCommand;
use ui_tree::Component;

use super::*;
use crate::Input;
use crate::OwnedBuild;
use crate::context::{compute_layout, new_container, relayout_if_dirty, reset_layout_runtime};
use crate::layout_item::LayoutItem;

fn style() -> TextStyle {
    TextStyle::new(14.0, Color::BLACK)
}

fn line_h() -> f32 {
    crate::text_metrics::line_box(&style())
}

fn advance(text: &str) -> f32 {
    let flat = style().with_text_wrap(TextWrap::NoWrap);
    crate::text_metrics::measure_text(text, None, 1.0e6, &flat).0
}

/// Whether a mark at `x` stands at `measured`, a width rounded up to the 64th of a pixel layout measures in, which a glyph's own position is not.
fn agrees(x: f32, measured: f32) -> bool {
    (x - measured).abs() <= 1.0 / 64.0
}

fn key(k: Key) -> Event {
    Event::KeyPressed(KeyPress::typed(k))
}

fn shift(held: bool) {
    crate::keyboard::observe(&Event::ModifiersChanged {
        modifiers: ModifiersState {
            is_shift: held,
            ..ModifiersState::default()
        },
    });
}

/// Every primitive the editor draws, in its own coordinates.
fn commands(view: &RenderNode) -> Vec<DrawCommand> {
    fn walk(node: &RenderNode, out: &mut Vec<DrawCommand>) {
        match node {
            RenderNode::Primitive(command) => out.push(command.clone()),
            RenderNode::Group { children }
            | RenderNode::Element { children, .. }
            | RenderNode::Transform { children, .. }
            | RenderNode::Clip { children, .. }
            | RenderNode::Layer { children, .. } => {
                for child in children.iter() {
                    walk(child, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(view, &mut out);
    out
}

fn drawn_text(view: &RenderNode) -> (Rect, TextStyle) {
    commands(view)
        .into_iter()
        .find_map(|command| match command {
            DrawCommand::Text { rect, style, .. } => Some((rect, (*style).clone())),
            _ => None,
        })
        .expect("the editor draws its text")
}

fn rects(view: &RenderNode, height: f32) -> Vec<Rect> {
    commands(view)
        .into_iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { rect, .. } if (rect.height - height).abs() < 0.01 => Some(rect),
            _ => None,
        })
        .collect()
}

fn caret_of(editor: &Editor) -> Rect {
    commands(&editor.view())
        .into_iter()
        .find_map(|command| match command {
            DrawCommand::Rect { rect, .. } if rect.width == CARET_WIDTH => Some(rect),
            _ => None,
        })
        .expect("a focused editor draws its caret")
}

fn clip_of(view: &RenderNode) -> Option<Rect> {
    match view {
        RenderNode::Clip { rect, .. } => Some(*rect),
        RenderNode::Group { children }
        | RenderNode::Element { children, .. }
        | RenderNode::Transform { children, .. }
        | RenderNode::Layer { children, .. } => children.iter().find_map(clip_of),
        _ => None,
    }
}

/// `item` laid out in a column `width` wide, at the top-left of the surface.
fn laid_out(item: &dyn LayoutItem, width: f32) {
    let root = new_container(
        LayoutStyle::new().flex_column().width(width).height(400.0),
        &[item.layout_node()],
    )
    .unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(width),
        AvailableSpace::Definite(400.0),
    )
    .unwrap();
}

pub(super) fn field(
    initial: &str,
    width: f32,
    finish: impl FnOnce(Input) -> Input,
) -> (Input, RwSignal<String>, OwnedBuild) {
    reset_layout_runtime();
    focus::clear();
    let value = signal(initial.to_string());
    let (input, built) = OwnedBuild::run(|| {
        let input = Input::new(
            value,
            Lines::One,
            LayoutStyle::new().width(width).height(24.0),
            style,
        )
        .unwrap();
        laid_out(&input, width);
        finish(input)
    });
    focus::request(input.editor.id);
    reactive_core::batch(|| {});
    (input, value, built)
}

fn area(initial: &str, width: f32) -> (Input, RwSignal<String>, OwnedBuild) {
    reset_layout_runtime();
    focus::clear();
    let value = signal(initial.to_string());
    let (area, built) = OwnedBuild::run(|| {
        let area = Input::new(
            value,
            Lines::Several {
                wrap: TextWrap::NoWrap,
                tab_key: TabKey::MovesFocus,
                enter_key: EnterKey::BreaksLine,
            },
            LayoutStyle::new(),
            style,
        )
        .unwrap();
        laid_out(&area, width);
        area
    });
    focus::request(area.editor.id);
    reactive_core::batch(|| {});
    (area, value, built)
}

/// Hands `event` over as a runner does, to what goes ahead of the tree and then to the editor.
fn deliver(editor: &mut Editor, event: &Event) {
    if crate::dispatch_overlays(event) != EventResult::Handled {
        editor.on_event(event);
    }
}

fn press_at(editor: &mut Editor, x: f32, y: f32) {
    press_counted(editor, x, y, PressCount::ONE);
}

/// A press the window counted as press `count` of a run.
fn press_counted(editor: &mut Editor, x: f32, y: f32, count: PressCount) {
    let at = editor.leaf.rect.get();
    deliver(
        editor,
        &Event::PointerPressed {
            x: (at.x + x) as f64,
            y: (at.y + y) as f64,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: Some(count),
        },
    );
}

fn move_to(editor: &mut Editor, x: f32, y: f32) {
    let at = editor.leaf.rect.get();
    deliver(
        editor,
        &Event::PointerMoved {
            x: (at.x + x) as f64,
            y: (at.y + y) as f64,
            source: PointerSource::Mouse,
        },
    );
}

fn release(editor: &mut Editor) {
    deliver(
        editor,
        &Event::PointerReleased {
            x: 0.0,
            y: 0.0,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        },
    );
}

fn click(editor: &mut Editor, x: f32, y: f32) {
    press_at(editor, x, y);
    release(editor);
}

/// `count` presses in a row at one place, each released, as the window counts them.
fn clicks(editor: &mut Editor, x: f32, y: f32, count: u8) {
    for n in 1..=count {
        press_counted(editor, x, y, PressCount::new(n).unwrap());
        release(editor);
    }
}

/// The x a press lands in the middle of the character at byte `at`, on a field's one line.
fn middle_of(text: &str, at: usize) -> f32 {
    let next = crate::text_edit::next_boundary(text, at);
    (advance(&text[..at]) + advance(&text[..next])) / 2.0
}

fn selected(editor: &Editor) -> Option<String> {
    let text = editor.value.get();
    editor
        .selection(&text)
        .map(|(from, to)| text[from..to].to_string())
}

const LONG: &str = "una línea mucho más larga que el campo donde se escribe";

/// **A field is one line, whatever it holds.** A value longer than the box is drawn on one line that does not wrap, cut at the box's edges, and scrolled under it so the caret at its end is in the box.
#[test]
fn a_long_value_stays_on_one_line_and_scrolls_to_keep_the_caret_in_the_box() {
    let (input, _, _built) = field(LONG, 120.0, identity);
    let view = input.view();
    let (text, drawn) = drawn_text(&view);
    assert_eq!(drawn.text_wrap, TextWrap::NoWrap, "a field never wraps");
    assert_eq!(
        clip_of(&view),
        Some(Rect::new(0.0, 0.0, 120.0, 24.0)),
        "and is cut to its box"
    );
    let caret = caret_of(&input.editor);
    assert!(
        caret.x >= 0.0 && caret.x + caret.width <= 120.0 + 0.01,
        "the caret at the end is in the box: {caret:?}"
    );
    let scrolled = input.editor.shape.scroll_x.get();
    assert!(scrolled > 0.0, "the text scrolled under the box");
    assert!(
        (text.x + scrolled).abs() < 0.01,
        "the text is drawn where it scrolled to: {text:?} for {scrolled}"
    );
    assert!(
        agrees(caret.x + scrolled, advance(LONG)),
        "{caret:?} for {scrolled}"
    );
}

#[test]
fn home_scrolls_back_to_the_start_and_typing_at_the_end_scrolls_on() {
    let (mut input, _, _built) = field(LONG, 120.0, identity);
    input.on_event(&key(Key::Named(NamedKey::Home)));
    reactive_core::batch(|| {});
    assert_eq!(input.editor.shape.scroll_x.get(), 0.0);
    assert_eq!(caret_of(&input.editor).x, 0.0);
    input.on_event(&key(Key::Named(NamedKey::End)));
    reactive_core::batch(|| {});
    let at_end = input.editor.shape.scroll_x.get();
    input.on_event(&key(Key::Char('!')));
    reactive_core::batch(|| {});
    assert!(
        input.editor.shape.scroll_x.get() > at_end,
        "the letter typed past the edge pulls the text along"
    );
    let caret = caret_of(&input.editor);
    assert!(caret.x + caret.width <= 120.0 + 0.01, "{caret:?}");
}

/// A field nobody is typing into shows how its value begins.
#[test]
fn a_field_that_loses_the_keyboard_shows_the_start_of_its_value() {
    let (input, _, _built) = field(LONG, 120.0, identity);
    assert!(input.editor.shape.scroll_x.get() > 0.0);
    focus::clear();
    reactive_core::batch(|| {});
    assert_eq!(input.editor.shape.scroll_x.get(), 0.0);
    assert_eq!(drawn_text(&input.view()).0.x, 0.0);
}

/// What an input method composes past the edge is in view too, and what it marks is drawn where the letters are.
#[test]
fn a_composition_past_the_edge_scrolls_into_view() {
    let (mut input, _, _built) = field("abc", 120.0, identity);
    let preedit = "にほんごのぶんしょうをにゅうりょくする";
    input.on_event(&Event::Ime(Ime::preedit(
        preedit,
        Some((preedit.len(), preedit.len())),
    )));
    reactive_core::batch(|| {});
    let scrolled = input.editor.shape.scroll_x.get();
    assert!(scrolled > 0.0);
    let caret = caret_of(&input.editor);
    assert!(caret.x + caret.width <= 120.0 + 0.01, "{caret:?}");
    let underline = rects(&input.view(), 1.0);
    assert_eq!(underline.len(), 1);
    assert!(
        (underline[0].x - (advance("abc") - scrolled)).abs() < 0.01,
        "{underline:?}"
    );
}

/// A horizontal wheel or swipe over a field whose value runs past it scrolls the value, and stops at its ends.
#[test]
fn a_sideways_wheel_scrolls_a_long_value_and_stops_at_its_ends() {
    let (mut input, _, _built) = field(LONG, 120.0, identity);
    let at = input.editor.leaf.rect.get();
    let wheel = |dx: f32| Event::Scrolled {
        delta: ScrollDelta::Pixels { x: dx, y: 0.0 },
        x: (at.x + 10.0) as f64,
        y: (at.y + 10.0) as f64,
        delivery: Delivery::Direct,
    };
    let start = input.editor.shape.scroll_x.get();
    assert_eq!(input.on_event(&wheel(30.0)), EventResult::Handled);
    assert!((input.editor.shape.scroll_x.get() - (start - 30.0)).abs() < 0.01);
    input.on_event(&wheel(1.0e4));
    assert_eq!(input.editor.shape.scroll_x.get(), 0.0);
    assert_eq!(
        input.on_event(&wheel(10.0)),
        EventResult::Ignored,
        "at the start the wheel is handed on"
    );
    let vertical = Event::Scrolled {
        delta: ScrollDelta::Pixels { x: 0.0, y: -40.0 },
        x: (at.x + 10.0) as f64,
        y: (at.y + 10.0) as f64,
        delivery: Delivery::Direct,
    };
    assert_eq!(
        input.on_event(&vertical),
        EventResult::Ignored,
        "a page scrolling past it is not the field's"
    );
}

/// **A press puts the caret where it lands.** Before or after the letter under it, whichever side is nearer.
#[test]
fn a_press_puts_the_caret_beside_the_letter_under_it() {
    let text = "mañana";
    let (mut input, _, _built) = field(text, 200.0, identity);
    focus::clear();
    let y = input.editor.leaf.rect.get().height / 2.0;
    let n = text.find('ñ').unwrap();
    click(&mut input.editor, advance(&text[..n]) + 1.0, y);
    assert!(focus::is_focused(input.editor.id), "and takes the keyboard");
    assert_eq!(input.editor.caret.get(), n);
    let after = n + 'ñ'.len_utf8();
    click(&mut input.editor, advance(&text[..after]) - 1.0, y);
    assert_eq!(input.editor.caret.get(), after);
    click(&mut input.editor, 190.0, y);
    assert_eq!(
        input.editor.caret.get(),
        text.len(),
        "past the end is the end"
    );
}

/// **A drag selects what it runs across**, from where it was pressed, in either direction.
#[test]
fn a_drag_selects_from_the_press_to_the_pointer_either_way() {
    let text = "uno dos tres";
    let (mut input, _, _built) = field(text, 200.0, identity);
    let y = 12.0;
    press_at(&mut input.editor, advance("uno "), y);
    move_to(&mut input.editor, advance("uno dos t"), y);
    assert_eq!(selected(&input.editor).as_deref(), Some("dos t"));
    move_to(&mut input.editor, advance("u"), y);
    assert_eq!(selected(&input.editor).as_deref(), Some("no "));
    release(&mut input.editor);
    move_to(&mut input.editor, advance("uno dos tres"), y);
    assert_eq!(
        selected(&input.editor).as_deref(),
        Some("no "),
        "a move after the release is no drag"
    );
}

/// A drag past the end of a field scrolls the value under it to follow, the way the caret does.
#[test]
fn a_drag_past_the_edge_selects_to_the_end_and_scrolls_to_it() {
    let (mut input, _, _built) = field(LONG, 120.0, identity);
    input.on_event(&key(Key::Named(NamedKey::Home)));
    reactive_core::batch(|| {});
    press_at(&mut input.editor, 2.0, 12.0);
    move_to(&mut input.editor, 1000.0, 12.0);
    reactive_core::batch(|| {});
    let selection = selected(&input.editor).expect("a selection");
    assert!(
        LONG.ends_with(&selection) && selection.len() > LONG.len() / 2,
        "{selection:?}"
    );
    assert!(input.editor.shape.scroll_x.get() > 0.0);
}

/// **A double-click takes a word, a triple-click the line.** A drag after a double-click goes on by whole words.
#[test]
fn a_double_click_takes_a_word_and_a_triple_click_the_whole_line() {
    let text = "dijo «mañana», y se fue";
    let (mut input, _, built) = field(text, 300.0, identity);
    let n = text.find('ñ').unwrap();
    let x = middle_of(text, n);
    clicks(&mut input.editor, x, 12.0, 2);
    assert_eq!(selected(&input.editor).as_deref(), Some("mañana"));
    press_counted(&mut input.editor, x, 12.0, PressCount::THREE);
    release(&mut input.editor);
    assert_eq!(
        selected(&input.editor).as_deref(),
        Some(text),
        "a field's line is all of it"
    );
    drop(built);

    let (mut input, _, _built) = field(text, 300.0, identity);
    click(&mut input.editor, x, 12.0);
    press_counted(&mut input.editor, x, 12.0, PressCount::TWO);
    let fue = text.find("fue").unwrap();
    move_to(&mut input.editor, middle_of(text, fue + 1), 12.0);
    assert_eq!(
        selected(&input.editor).as_deref(),
        Some("mañana», y se fue"),
        "by whole words"
    );
    let dijo = text.find("ijo").unwrap();
    move_to(&mut input.editor, middle_of(text, dijo), 12.0);
    assert_eq!(
        selected(&input.editor).as_deref(),
        Some("dijo «mañana"),
        "keeping the word pressed on"
    );
}

/// **Shift with a press extends the selection** from where it started, rather than starting a new one.
#[test]
fn shift_with_a_press_extends_the_selection() {
    let text = "uno dos tres";
    let (mut input, _, _built) = field(text, 200.0, identity);
    click(&mut input.editor, advance("uno "), 12.0);
    shift(true);
    click(&mut input.editor, advance("uno dos t"), 12.0);
    assert_eq!(selected(&input.editor).as_deref(), Some("dos t"));
    click(&mut input.editor, advance("u"), 12.0);
    shift(false);
    assert_eq!(
        selected(&input.editor).as_deref(),
        Some("no "),
        "from the same start, either way"
    );
}

/// A finger on the field puts the caret down and drags the page, not a selection.
#[test]
fn a_touch_puts_the_caret_down_without_dragging_a_selection() {
    let text = "uno dos tres";
    let (mut input, _, _built) = field(text, 200.0, identity);
    let at = input.editor.leaf.rect.get();
    input.on_event(&Event::PointerPressed {
        x: (at.x + advance("uno ")) as f64,
        y: (at.y + 12.0) as f64,
        button: PointerButton::Primary,
        source: PointerSource::Touch { id: 1 },
        count: None,
    });
    move_to(&mut input.editor, advance("uno dos"), 12.0);
    assert_eq!(input.editor.caret.get(), 4);
    assert_eq!(selected(&input.editor), None);
}

/// The same gestures in an editor of several lines: a press lands on the row it is on, a drag runs across rows, and a triple-click takes the line between its breaks.
#[test]
fn presses_and_drags_select_across_the_rows_of_a_text_area() {
    let text = "uno dos\ntres cuatro\ncinco";
    let (mut area, _, _built) = area(text, 300.0);
    let row = |n: usize| (n as f32 + 0.5) * line_h();
    click(&mut area.editor, advance("tr"), row(1));
    assert_eq!(area.editor.caret.get(), text.find("tres").unwrap() + 2);
    press_at(&mut area.editor, advance("uno "), row(0));
    move_to(&mut area.editor, advance("ci"), row(2));
    assert_eq!(
        selected(&area.editor).as_deref(),
        Some("dos\ntres cuatro\nci")
    );
    release(&mut area.editor);
    let x = middle_of("tres cuatro", 6);
    clicks(&mut area.editor, x, row(1), 2);
    assert_eq!(selected(&area.editor).as_deref(), Some("cuatro"));
    press_counted(&mut area.editor, x, row(1), PressCount::THREE);
    release(&mut area.editor);
    assert_eq!(
        selected(&area.editor).as_deref(),
        Some("tres cuatro"),
        "a triple-click takes the line"
    );
    let bands: Vec<Rect> = rects(&area.view(), line_h())
        .into_iter()
        .filter(|band| band.width != CARET_WIDTH)
        .collect();
    assert_eq!(bands.len(), 1, "and paints it on its row: {bands:?}");
}

/// **A composition is marked where its letters are, after letters of more than one byte and across rows.** The caret and the line under it are placed by what is drawn before them on their own row: accented letters before the composition, a row of kana above it, and the space it follows.
#[test]
fn a_composition_after_accented_rows_is_marked_under_its_letters_on_its_own_row() {
    let text = "Mañana será\nにほんご\nnaïve ";
    let (mut area, value, _built) = area(text, 300.0);
    let preedit = "かな";
    area.on_event(&Event::Ime(Ime::preedit(
        preedit,
        Some((preedit.len(), preedit.len())),
    )));
    assert_eq!(value.get(), text, "a composition is not typed yet");
    let view = area.view();
    let underline = rects(&view, 1.0);
    assert_eq!(underline.len(), 1, "{underline:?}");
    let (x0, x1) = (advance("naïve "), advance(&format!("naïve {preedit}")));
    assert!(agrees(underline[0].x, x0), "{underline:?} for {x0}");
    assert!(
        agrees(underline[0].x + underline[0].width, x1),
        "{underline:?} for {x1}"
    );
    assert_eq!(
        underline[0].y + underline[0].height,
        3.0 * line_h(),
        "on the foot of the third row"
    );
    let caret = caret_of(&area.editor);
    assert!(agrees(caret.x, x1), "{caret:?}");
    assert_eq!(caret.y, 2.0 * line_h());
    let reported = crate::peek_ime_target().expect("the area holds the keyboard");
    let at = area.editor.leaf.rect.get();
    assert_eq!(
        reported.caret,
        Rect::new(at.x + caret.x, at.y + caret.y, caret.width, caret.height)
    );
}

/// A composition that is converting part of itself, after accented letters and across a wrap, marks that part on each row it falls on.
#[test]
fn the_part_being_converted_is_marked_on_every_row_it_falls_on() {
    let (mut area, _, _built) = area("áéíóú ", 300.0);
    let preedit = "にほんごのぶんしょう";
    let from = "にほん".len();
    area.on_event(&Event::Ime(Ime::preedit(
        preedit,
        Some((from, preedit.len())),
    )));
    let heavy = rects(&area.view(), 2.0);
    assert_eq!(heavy.len(), 1, "{heavy:?}");
    let x = advance(&format!("áéíóú {}", &preedit[..from]));
    assert!(agrees(heavy[0].x, x), "{heavy:?} for {x}");
}

/// In a field: kana composed after accented letters and a space are marked from the end of the space.
#[test]
fn a_field_marks_a_composition_from_the_end_of_the_space_before_it() {
    let text = "Árbol ñandú ";
    let (mut input, _, _built) = field(text, 300.0, identity);
    let preedit = "にほん";
    input.on_event(&Event::Ime(Ime::preedit(
        preedit,
        Some((preedit.len(), preedit.len())),
    )));
    let underline = rects(&input.view(), 1.0);
    assert!(agrees(underline[0].x, advance(text)), "{underline:?}");
    assert!(
        advance(text) > advance(text.trim_end()),
        "the space takes its room"
    );
    let caret = caret_of(&input.editor);
    assert!(agrees(caret.x, advance(&format!("{text}{preedit}"))));
}

/// **The text is drawn on the rows the marks are placed on.** Its line height is said outright, so a renderer that would grow a row for a character from another face cannot move the rows under the caret.
#[test]
fn the_text_is_drawn_at_the_line_height_its_marks_are_placed_at() {
    let (area, _, built) = area("uno\nにほん\ntres", 300.0);
    let (_, drawn) = drawn_text(&area.view());
    let factor = drawn.line_height.factor().expect("said outright");
    assert!((factor * drawn.font_size - line_h()).abs() < 0.001);
    drop(built);
    let (input, _, _built) = field("にほん", 200.0, identity);
    let (_, drawn) = drawn_text(&input.view());
    assert!(
        (drawn.line_height.factor().expect("said outright") * drawn.font_size - line_h()).abs()
            < 0.001
    );
}

/// A text area that does not wrap scrolls a long line under its box to the caret, as a field does.
#[test]
fn a_text_area_that_does_not_wrap_scrolls_a_long_line_to_the_caret() {
    let text = format!("short\n{LONG}\nshort");
    let (mut area, _, _built) = area(&text, 120.0);
    area.editor.caret.set(text.find(LONG).unwrap() + LONG.len());
    reactive_core::batch(|| {});
    let scrolled = area.editor.shape.scroll_x.get();
    assert!(scrolled > 0.0);
    let caret = caret_of(&area.editor);
    assert!(
        caret.x >= 0.0 && caret.x + caret.width <= 120.0 + 0.01,
        "{caret:?}"
    );
    assert_eq!(caret.y, line_h());
    area.on_event(&key(Key::Named(NamedKey::ArrowDown)));
    area.on_event(&key(Key::Named(NamedKey::End)));
    reactive_core::batch(|| {});
    let caret = caret_of(&area.editor);
    assert!(
        caret.x >= 0.0 && caret.x + caret.width <= 120.0 + 0.01,
        "a shorter row brings its end into view: {caret:?}"
    );
    area.on_event(&key(Key::Named(NamedKey::Home)));
    reactive_core::batch(|| {});
    assert_eq!(area.editor.shape.scroll_x.get(), 0.0, "and its start");
}

/// **The view follows the caret down.** Rows typed past the bottom of the scroll an area sits in scroll the view with them.
#[test]
fn rows_typed_past_the_bottom_of_the_view_scroll_it_with_them() {
    reset_layout_runtime();
    focus::clear();
    let value = signal("one".to_string());
    let made: Rc<RefCell<Option<(FocusId, crate::ScrollViewport)>>> = Rc::default();
    let sink = Rc::clone(&made);
    let height = line_h() * 3.0;
    let mut scroll = crate::LayoutScrollArea::new_with(
        LayoutStyle::new().width(300.0).height(height),
        move |viewport| {
            let area = Input::new(
                value,
                Lines::Several {
                    wrap: TextWrap::NoWrap,
                    tab_key: TabKey::MovesFocus,
                    enter_key: EnterKey::BreaksLine,
                },
                LayoutStyle::new(),
                style,
            )?;
            *sink.borrow_mut() = Some((area.focus_id(), viewport));
            Ok(Box::new(area) as Box<dyn LayoutItem>)
        },
    )
    .unwrap();
    compute_layout(
        scroll.layout_node(),
        AvailableSpace::Definite(300.0),
        AvailableSpace::Definite(height),
    )
    .unwrap();
    let (id, viewport) = made.borrow().clone().expect("the builder ran");
    focus::request(id);
    for rows in 2..=8 {
        scroll.on_event(&key(Key::Named(NamedKey::Enter)));
        relayout_if_dirty();
        reactive_core::batch(|| {});
        let expected = (rows as f32 * line_h() - height).max(0.0);
        assert!(
            (viewport.peek_offset().1 - expected).abs() < 0.5,
            "{rows} rows: the view is at {:?}, not {expected}",
            viewport.peek_offset()
        );
    }
    focus::clear();
}

const CLUSTERS: [&str; 3] = [
    "\u{1f1ea}\u{1f1f8}",
    "\u{1f469}\u{200d}\u{1f4bb}",
    "e\u{301}",
];

fn named(editor: &mut Editor, k: NamedKey) {
    editor.on_event(&key(Key::Named(k)));
}

/// **A flag, an emoji joined from several and a letter with its accent are one character to whoever types them**, so one press of Backspace or Delete takes the whole of one, never the half that leaves a different symbol or a stray mark behind.
#[test]
fn backspace_and_delete_take_a_whole_cluster() {
    for cluster in CLUSTERS {
        let text = format!("a{cluster}b");
        let (mut input, value, built) = field(&text, 200.0, identity);
        input.editor.caret.set(1 + cluster.len());
        named(&mut input.editor, NamedKey::Backspace);
        assert_eq!(value.get(), "ab", "Backspace after {cluster:?}");
        assert_eq!(input.editor.caret.get(), 1);
        drop(built);

        let (mut input, value, _built) = field(&text, 200.0, identity);
        input.editor.caret.set(1);
        named(&mut input.editor, NamedKey::Delete);
        assert_eq!(value.get(), "ab", "Delete before {cluster:?}");
        assert_eq!(input.editor.caret.get(), 1);
    }
}

#[test]
fn the_arrows_step_over_a_whole_cluster() {
    for cluster in CLUSTERS {
        let text = format!("a{cluster}b");
        let (mut input, _, _built) = field(&text, 200.0, identity);
        input.editor.caret.set(1);
        named(&mut input.editor, NamedKey::ArrowRight);
        assert_eq!(input.editor.caret.get(), 1 + cluster.len(), "{cluster:?}");
        named(&mut input.editor, NamedKey::ArrowLeft);
        assert_eq!(input.editor.caret.get(), 1, "{cluster:?}");
    }
}

/// **A caret in Hebrew read right to left stands where the letters are drawn**: the line reads from the right, so a press at its right end puts the caret before the first letter written, and the caret after the last letter is drawn at the left.
#[test]
fn a_press_on_hebrew_text_lands_where_the_letters_are_drawn() {
    let text = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";
    crate::context::set_direction(i18n_core::Direction::Rtl);
    let (mut input, value, _built) = field(text, 200.0, identity);
    let at_end = caret_of(&input.editor).x;
    click(&mut input.editor, 199.0, 12.0);
    assert_eq!(input.editor.caret.get(), 0);
    assert!(
        caret_of(&input.editor).x > at_end,
        "the start of a right-to-left line is drawn right of its end"
    );
    input.editor.caret.set(text.len());
    named(&mut input.editor, NamedKey::Backspace);
    assert_eq!(
        value.get(),
        "\u{5e9}\u{5dc}\u{5d5}",
        "Backspace takes the last letter written"
    );
    crate::context::set_direction(i18n_core::Direction::Ltr);
}

/// A selection that runs from Latin into Hebrew covers letters on both sides of one it leaves out, so it is painted as two bands.
#[test]
fn a_selection_into_hebrew_is_painted_where_its_letters_are() {
    let text = "ab \u{5d0}\u{5d1} cd";
    let (mut input, _, _built) = field(text, 200.0, identity);
    input.editor.caret.set(1);
    shift(true);
    for _ in 0..3 {
        input.editor.on_event(&Event::KeyPressed(
            KeyPress::typed(Key::Named(NamedKey::ArrowRight)).with_modifiers(ModifiersState {
                is_shift: true,
                ..ModifiersState::default()
            }),
        ));
    }
    shift(false);
    assert_eq!(selected(&input.editor).as_deref(), Some("b \u{5d0}"));
    let mut bands: Vec<Rect> = rects(&input.view(), line_h())
        .into_iter()
        .filter(|band| band.width != CARET_WIDTH)
        .collect();
    bands.sort_by(|a, b| a.x.total_cmp(&b.x));
    assert_eq!(bands.len(), 2, "{bands:?}");
    assert!(bands[0].x + bands[0].width <= bands[1].x, "{bands:?}");
}

/// A spin button: what a reader hears it as, the steps a reader asks for, and a double-click that takes the whole number, sign and all.
#[test]
fn a_spin_button_is_one_number_a_reader_steps() {
    let (input, value, _built) = field("-12.5", 300.0, identity);
    let steps = Rc::new(RefCell::new(Vec::new()));
    let heard = Rc::clone(&steps);
    let mut input = input.spin_button(
        || platform_core::NumericValue::new(-100.0..=100.0, -12.5).ok(),
        move |step| {
            heard.borrow_mut().push(step);
            true
        },
        |_| false,
    );
    let id = input.editor.id;
    assert_eq!(
        focus::tab_order()
            .into_iter()
            .map(|stop| stop.role)
            .collect::<Vec<_>>(),
        [focus::Role::SpinButton]
    );
    assert!(focus::perform(id, focus::AccessAction::Increment));
    assert_eq!(*steps.borrow(), [focus::Step::Increment]);

    let x = middle_of(&value.get(), 2);
    clicks(&mut input.editor, x, 12.0, 2);
    assert_eq!(selected(&input.editor).as_deref(), Some("-12.5"));
}

/// A combobox typed into: what a reader hears it as and what it opens, and the press and the activation that open its list once the field holds the keyboard.
#[test]
fn a_combobox_typed_into_opens_its_list_on_a_press_and_an_activation() {
    let (input, _, _built) = field("Atlas", 300.0, identity);
    let open = signal(false);
    let opened = Rc::new(RefCell::new(0));
    let count = Rc::clone(&opened);
    let mut input = input.combo_box(move || open.get(), move || *count.borrow_mut() += 1);
    let id = input.editor.id;
    assert_eq!(
        focus::tab_order()
            .into_iter()
            .map(|stop| stop.role)
            .collect::<Vec<_>>(),
        [focus::Role::EditableComboBox]
    );
    assert_eq!(
        input.editor.semantics().role,
        renderer_core::Role::EditableComboBox
    );
    assert_eq!(focus::has_popup_state(id), Some(focus::HasPopup::ListBox));
    assert_eq!(focus::expanded_state(id), Some(false));
    open.set(true);
    assert_eq!(focus::expanded_state(id), Some(true));

    clicks(&mut input.editor, 4.0, 12.0, 1);
    assert_eq!(*opened.borrow(), 1);
    assert!(focus::is_focused(id));
    focus::clear();
    assert!(focus::perform(id, focus::AccessAction::Activate));
    assert_eq!(*opened.borrow(), 2);
    assert!(
        focus::is_focused(id),
        "an activation takes the keyboard first"
    );
}

/// What a scrubbed field reports: where the pointer is since the press, across and up, and the release.
fn scrubbing(initial: &str) -> (Input, Rc<RefCell<Vec<crate::Scrub>>>, OwnedBuild) {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&heard);
    let (input, _, built) = field(initial, 300.0, move |input| {
        input.on_scrub(move |scrub| log.borrow_mut().push(scrub))
    });
    focus::clear();
    (input, heard, built)
}

/// A drag on a field that does not hold the keyboard scrubs, either way, once past a click's slop, and reports how far it went from the press rather than from the last move.
#[test]
fn a_drag_on_a_field_without_the_keyboard_scrubs_it() {
    let (mut input, heard, _built) = scrubbing("42");
    press_at(&mut input.editor, 4.0, 12.0);
    move_to(&mut input.editor, 4.0 + platform_core::TAP_SLOP / 2.0, 12.0);
    assert!(heard.borrow().is_empty(), "within a click's slop");
    move_to(&mut input.editor, 40.0, 2.0);
    move_to(&mut input.editor, 60.0, -8.0);
    release(&mut input.editor);
    let moves: Vec<(f32, f32)> = heard
        .borrow()
        .iter()
        .filter_map(|scrub| match scrub {
            crate::Scrub::Moved { across, up, .. } => Some((*across, *up)),
            crate::Scrub::Ended | crate::Scrub::Canceled => None,
        })
        .collect();
    assert_eq!(moves, [(36.0, 10.0), (56.0, 20.0)]);
    assert_eq!(heard.borrow().last(), Some(&crate::Scrub::Ended));
    assert!(
        !focus::is_focused(input.editor.id),
        "a scrub leaves the keyboard where it was"
    );
    assert_eq!(selected(&input.editor), None);
}

/// Whatever gives a drag up says so once, and the rest of the gesture is ignored until the button is let go: it neither scrubs, nor ends, nor counts as a click.
#[test]
fn a_scrub_given_up_is_canceled_and_the_rest_of_the_gesture_ignored() {
    for given_up_by in [
        key(Key::Named(NamedKey::Escape)),
        Event::PointerPressed {
            x: 40.0,
            y: 12.0,
            button: PointerButton::Secondary,
            source: PointerSource::Mouse,
            count: None,
        },
        Event::FocusChanged { is_focused: false },
    ] {
        let (mut input, heard, _built) = scrubbing("42");
        press_at(&mut input.editor, 4.0, 12.0);
        move_to(&mut input.editor, 40.0, 12.0);
        heard.borrow_mut().clear();

        deliver(&mut input.editor, &given_up_by);
        assert_eq!(*heard.borrow(), [crate::Scrub::Canceled], "{given_up_by:?}");

        move_to(&mut input.editor, 80.0, 12.0);
        release(&mut input.editor);
        assert_eq!(*heard.borrow(), [crate::Scrub::Canceled], "{given_up_by:?}");
        assert!(!focus::is_focused(input.editor.id), "{given_up_by:?}");

        press_at(&mut input.editor, 4.0, 12.0);
        move_to(&mut input.editor, 40.0, 12.0);
        release(&mut input.editor);
        assert_eq!(heard.borrow().last(), Some(&crate::Scrub::Ended));
    }
}

/// A release that never arrived does not leave the drag open: the next press cancels it before it begins its own.
#[test]
fn a_press_with_the_last_scrub_never_let_go_cancels_it() {
    let (mut input, heard, _built) = scrubbing("42");
    press_at(&mut input.editor, 4.0, 12.0);
    move_to(&mut input.editor, 40.0, 12.0);
    press_at(&mut input.editor, 4.0, 12.0);
    assert_eq!(heard.borrow().last(), Some(&crate::Scrub::Canceled));
}

/// The window losing focus ends a selection drag too: the release of what was held may never come, and a pointer that comes back with nothing held selects nothing.
#[test]
fn a_selection_drag_ends_as_the_window_loses_focus() {
    let (mut input, _value, _built) = field("hello world", 300.0, identity);
    press_at(&mut input.editor, 0.0, 12.0);
    move_to(&mut input.editor, advance("hello"), 12.0);
    let held = selected(&input.editor);
    deliver(
        &mut input.editor,
        &Event::FocusChanged { is_focused: false },
    );
    move_to(&mut input.editor, 300.0, 12.0);
    assert_eq!(held.as_deref(), Some("hello"));
    assert_eq!(selected(&input.editor), held);
}

/// The mouse's drag across a field is the field's, a selection or a scrub, and never also a drag of the box the field sits in; a finger selects nothing in a field, so its drag is that box's.
#[test]
fn a_mouse_drag_across_a_field_leaves_the_box_around_it_where_it_is() {
    for (scrubs, source, dragged) in [
        (false, PointerSource::Mouse, false),
        (true, PointerSource::Mouse, false),
        (false, PointerSource::Touch { id: 0 }, true),
    ] {
        reset_layout_runtime();
        focus::clear();
        let moves = Rc::new(Cell::new(0));
        let told = Rc::clone(&moves);
        let (mut card, _built) = OwnedBuild::run(|| {
            let field = Input::new(
                signal("42".to_string()),
                Lines::One,
                LayoutStyle::new().width(300.0).height(24.0),
                style,
            )
            .unwrap();
            let field = match scrubs {
                true => field.on_scrub(|_| {}),
                false => field,
            };
            let card = crate::StyledContainer::new(
                LayoutStyle::new().width(300.0).height(24.0),
                |_| renderer_core::RectStyle::default(),
                vec![crate::layout_item::box_item(field)],
            )
            .unwrap()
            .on_drag(move |_, _| told.set(told.get() + 1))
            .drag_threshold(crate::DRAG_THRESHOLD);
            compute_layout(
                card.layout_node(),
                AvailableSpace::Definite(300.0),
                AvailableSpace::Definite(24.0),
            )
            .unwrap();
            card
        });
        card.on_event(&Event::PointerPressed {
            x: 4.0,
            y: 12.0,
            button: PointerButton::Primary,
            source: source.clone(),
            count: Some(PressCount::ONE),
        });
        for x in [40.0, 80.0] {
            card.on_event(&Event::PointerMoved {
                x,
                y: 12.0,
                source: source.clone(),
            });
        }
        assert_eq!(moves.get() > 0, dragged, "scrubs {scrubs}, {source:?}");
        card.on_event(&Event::PointerReleased {
            x: 80.0,
            y: 12.0,
            button: PointerButton::Primary,
            source,
            delivery: Delivery::Direct,
        });
    }
}

/// A press that never moves is a click: it focuses the field with its whole text selected, for typing over.
#[test]
fn a_click_on_a_scrubbed_field_focuses_it_with_its_text_selected() {
    let (mut input, heard, _built) = scrubbing("1280");
    click(&mut input.editor, 4.0, 12.0);
    assert!(heard.borrow().is_empty());
    assert!(focus::is_focused(input.editor.id));
    assert_eq!(selected(&input.editor).as_deref(), Some("1280"));
}

/// Once the field holds the keyboard, the pointer selects as in any field.
#[test]
fn a_drag_on_a_focused_scrubbed_field_selects() {
    let (mut input, heard, _built) = scrubbing("1280");
    focus::request(input.editor.id);
    press_at(&mut input.editor, 2.0, 12.0);
    move_to(&mut input.editor, 200.0, 12.0);
    release(&mut input.editor);
    assert!(heard.borrow().is_empty());
    assert_eq!(selected(&input.editor).as_deref(), Some("1280"));
}

/// A text set from outside the field, a button stepping its number or an app filling it, puts the caret at its end with nothing selected; what the field types itself keeps the caret where the edit left it.
#[test]
fn a_text_set_from_outside_puts_the_caret_at_its_end() {
    let (mut input, value, _built) = field("hello", 300.0, identity);
    click(&mut input.editor, middle_of("hello", 2), 12.0);
    input.on_event(&key(Key::Char('X')));
    assert_eq!(value.get(), "helXlo");
    assert_eq!(
        input.editor.caret.get(),
        4,
        "typing keeps the caret by the edit"
    );
    value.set("1280 px".to_string());
    reactive_core::batch(|| {});
    assert_eq!(input.editor.caret.get(), 7);
    assert_eq!(selected(&input.editor), None);
}

const CONVENTIONS: [KeyboardConvention; 2] = [KeyboardConvention::Mac, KeyboardConvention::Pc];

/// What moves and deletes by word under `convention`, with Shift held or not: Option on a Mac, Ctrl elsewhere.
fn by_word(convention: KeyboardConvention, shift: bool) -> ModifiersState {
    ModifiersState {
        is_shift: shift,
        is_ctrl: convention == KeyboardConvention::Pc,
        is_alt: convention == KeyboardConvention::Mac,
        is_meta: false,
    }
}

fn holding(editor: &mut Editor, k: NamedKey, modifiers: ModifiersState) -> EventResult {
    editor.on_event(&Event::KeyPressed(
        KeyPress::typed(Key::Named(k)).with_modifiers(modifiers),
    ))
}

/// A field holding `text` with the caret at byte `at`, on a surface put on `convention`.
fn field_under(
    convention: KeyboardConvention,
    text: &str,
    at: usize,
) -> (Input, RwSignal<String>, OwnedBuild) {
    let (input, value, built) = field(text, 400.0, identity);
    platform_core::set_keyboard_convention(convention);
    input.editor.caret.set(at);
    (input, value, built)
}

/// **A move by word lands after the next word and before the previous one**, past the spaces and punctuation between, with Option on a Mac and Ctrl elsewhere.
#[test]
fn the_word_modifier_of_each_convention_moves_the_caret_a_word_at_a_time() {
    const TEXT: &str = "¿Qué  tal?—dijo el niño.";
    for convention in CONVENTIONS {
        let (mut input, value, _built) = field_under(convention, TEXT, 0);
        let mut stops = Vec::new();
        for _ in 0..3 {
            holding(
                &mut input.editor,
                NamedKey::ArrowRight,
                by_word(convention, false),
            );
            stops.push(&TEXT[..input.editor.caret.get()]);
        }
        assert_eq!(
            stops,
            ["¿Qué", "¿Qué  tal", "¿Qué  tal?—dijo"],
            "{convention:?}"
        );
        holding(
            &mut input.editor,
            NamedKey::ArrowLeft,
            by_word(convention, false),
        );
        assert_eq!(
            &TEXT[input.editor.caret.get()..],
            "dijo el niño.",
            "{convention:?}"
        );
        holding(
            &mut input.editor,
            NamedKey::ArrowLeft,
            by_word(convention, false),
        );
        assert_eq!(
            &TEXT[input.editor.caret.get()..],
            "tal?—dijo el niño.",
            "{convention:?}"
        );
        assert_eq!(value.get(), TEXT);
    }
}

/// Shift with the word modifier selects a word at a time, and the word modifier alone moves on from the end of the selection the way it points.
#[test]
fn shift_with_the_word_modifier_selects_by_word() {
    const TEXT: &str = "uno dos tres cuatro";
    for convention in CONVENTIONS {
        let (mut input, _, _built) = field_under(convention, TEXT, 3);
        for _ in 0..2 {
            holding(
                &mut input.editor,
                NamedKey::ArrowRight,
                by_word(convention, true),
            );
        }
        assert_eq!(
            selected(&input.editor).as_deref(),
            Some(" dos tres"),
            "{convention:?}"
        );
        holding(
            &mut input.editor,
            NamedKey::ArrowRight,
            by_word(convention, false),
        );
        assert_eq!(selected(&input.editor), None);
        assert_eq!(input.editor.caret.get(), TEXT.len(), "{convention:?}");
        for _ in 0..2 {
            holding(
                &mut input.editor,
                NamedKey::ArrowLeft,
                by_word(convention, true),
            );
        }
        assert_eq!(
            selected(&input.editor).as_deref(),
            Some("tres cuatro"),
            "{convention:?}"
        );
        holding(
            &mut input.editor,
            NamedKey::ArrowLeft,
            by_word(convention, false),
        );
        assert_eq!(
            &TEXT[input.editor.caret.get()..],
            "dos tres cuatro",
            "{convention:?}"
        );
    }
}

/// The word modifier with Backspace deletes back to the start of the word before, and with Delete on to the end of the word after, taking the spaces and punctuation between along.
#[test]
fn the_word_modifier_with_backspace_and_delete_deletes_a_word() {
    const TEXT: &str = "uno, dos  tres";
    let tres = TEXT.find("tres").unwrap();
    for convention in CONVENTIONS {
        let (mut input, value, built) = field_under(convention, TEXT, tres);
        holding(
            &mut input.editor,
            NamedKey::Backspace,
            by_word(convention, false),
        );
        assert_eq!(value.get(), "uno, tres", "{convention:?}");
        assert_eq!(input.editor.caret.get(), "uno, ".len());
        drop(built);

        let (mut input, value, built) = field_under(convention, TEXT, "uno".len());
        holding(
            &mut input.editor,
            NamedKey::Delete,
            by_word(convention, false),
        );
        assert_eq!(value.get(), "uno  tres", "{convention:?}");
        assert_eq!(input.editor.caret.get(), "uno".len());
        drop(built);

        let (mut input, value, _built) = field_under(convention, "señor niño", "señor niño".len());
        holding(
            &mut input.editor,
            NamedKey::Backspace,
            by_word(convention, false),
        );
        assert_eq!(value.get(), "señor ", "{convention:?}");
        assert_eq!(input.editor.caret.get(), "señor ".len());
    }
}

/// A deletion by word with a selection deletes the selection and nothing more, as Backspace does.
#[test]
fn a_deletion_by_word_takes_only_the_selection_when_there_is_one() {
    for convention in CONVENTIONS {
        let (mut input, value, _built) = field_under(convention, "uno dos tres", 5);
        input.editor.anchor.set(Some(6));
        holding(
            &mut input.editor,
            NamedKey::Backspace,
            by_word(convention, false),
        );
        assert_eq!(value.get(), "uno ds tres", "{convention:?}");
        assert_eq!(input.editor.caret.get(), 5);
    }
}

/// A move or a deletion by word goes over the end of a line and the blank lines after it to the word on the other side.
#[test]
fn a_move_and_a_deletion_by_word_cross_line_ends() {
    const TEXT: &str = "uno\n\n  dos";
    for convention in CONVENTIONS {
        let (mut input, value, _built) = area(TEXT, 300.0);
        platform_core::set_keyboard_convention(convention);
        input.editor.caret.set(3);
        holding(
            &mut input.editor,
            NamedKey::ArrowRight,
            by_word(convention, false),
        );
        assert_eq!(input.editor.caret.get(), TEXT.len(), "{convention:?}");
        holding(
            &mut input.editor,
            NamedKey::ArrowLeft,
            by_word(convention, false),
        );
        assert_eq!(&TEXT[input.editor.caret.get()..], "dos", "{convention:?}");
        holding(
            &mut input.editor,
            NamedKey::Backspace,
            by_word(convention, false),
        );
        assert_eq!(value.get(), "dos", "{convention:?}");
        assert_eq!(input.editor.caret.get(), 0);
    }
}

/// A secret field does not tell its words apart: a move or a deletion by word goes to the end of the text that way.
#[test]
fn in_a_secret_field_a_word_reaches_the_end_of_the_text() {
    for convention in CONVENTIONS {
        let (mut input, value, _built) = field_under(convention, "abre sésamo ya", "abre sé".len());
        input.editor.set_mask('•');
        holding(
            &mut input.editor,
            NamedKey::ArrowRight,
            by_word(convention, false),
        );
        assert_eq!(
            input.editor.caret.get(),
            value.get().len(),
            "{convention:?}"
        );
        input.editor.caret.set("abre sé".len());
        holding(
            &mut input.editor,
            NamedKey::ArrowLeft,
            by_word(convention, false),
        );
        assert_eq!(input.editor.caret.get(), 0, "{convention:?}");
        input.editor.caret.set("abre sé".len());
        holding(
            &mut input.editor,
            NamedKey::Backspace,
            by_word(convention, false),
        );
        assert_eq!(value.get(), "samo ya", "{convention:?}");
    }
}

/// Command with Backspace on a Mac deletes back to the start of the row, and is no deletion on the PC convention, where the meta key is the system's.
#[test]
fn command_with_backspace_on_a_mac_deletes_to_the_start_of_the_row() {
    let command = ModifiersState {
        is_meta: true,
        ..ModifiersState::default()
    };
    let (mut input, value, built) = field_under(KeyboardConvention::Mac, "hola mundo", 7);
    holding(&mut input.editor, NamedKey::Backspace, command);
    assert_eq!(value.get(), "ndo");
    assert_eq!(input.editor.caret.get(), 0);
    drop(built);

    let (mut input, value, _built) = field_under(KeyboardConvention::Pc, "hola mundo", 7);
    let result = holding(&mut input.editor, NamedKey::Backspace, command);
    assert_eq!(result, EventResult::Ignored);
    assert_eq!(value.get(), "hola mundo");
}

/// Alt with a caret key or a deletion key is no word move on the PC convention: the field leaves it, unmoved and unedited, to the host (back and forward through a browser's history) and to the app's shortcuts. Ctrl with one on a Mac is left alike.
#[test]
fn the_other_convention_s_word_modifier_is_left_to_the_host() {
    let alt = ModifiersState {
        is_alt: true,
        ..ModifiersState::default()
    };
    let ctrl = ModifiersState {
        is_ctrl: true,
        ..ModifiersState::default()
    };
    for (convention, held) in [
        (KeyboardConvention::Pc, alt),
        (KeyboardConvention::Mac, ctrl),
    ] {
        for k in [
            NamedKey::ArrowLeft,
            NamedKey::ArrowRight,
            NamedKey::Backspace,
            NamedKey::Delete,
        ] {
            for shift in [false, true] {
                let held = ModifiersState {
                    is_shift: shift,
                    ..held
                };
                let (mut input, value, _built) = field_under(convention, "uno dos", 5);
                let pressed = Key::Named(k.clone());
                assert!(
                    !focus::text_entry_takes_key(&pressed, held),
                    "{convention:?} {k:?} {held:?}"
                );
                let result = holding(&mut input.editor, k.clone(), held);
                assert_eq!(
                    result,
                    EventResult::Ignored,
                    "{convention:?} {k:?} {held:?}"
                );
                assert_eq!(value.get(), "uno dos");
                assert_eq!(input.editor.caret.get(), 5, "{convention:?} {k:?} {held:?}");
            }
        }
    }
}

/// The shortcut guard counts a move or a deletion by word as the field's, so an app's shortcut on the same chord does not run as well.
#[test]
fn the_shortcut_guard_takes_the_word_chords_of_the_convention() {
    for convention in CONVENTIONS {
        let (_input, _, _built) = field_under(convention, "uno dos", 3);
        for k in [
            NamedKey::ArrowLeft,
            NamedKey::ArrowRight,
            NamedKey::Backspace,
            NamedKey::Delete,
        ] {
            let pressed = Key::Named(k);
            assert!(
                focus::text_entry_takes_key(&pressed, by_word(convention, false)),
                "{convention:?} {pressed:?}"
            );
        }
    }
}

/// A press the field keeps and does nothing with is a command that never runs, and one it answers and does not keep is answered twice.
///
/// Two keys are the field's and change nothing in it: Tab, which moves the keyboard on from a field it does not indent, and an arrow up or down in a field of one line, which is a caret key wherever the caret can go.
#[test]
fn a_field_takes_a_press_exactly_when_it_does_something_with_it() {
    let several = |tab_key, enter_key| Lines::Several {
        wrap: TextWrap::Wrap,
        tab_key,
        enter_key,
    };
    let kinds = [
        Lines::One,
        several(TabKey::MovesFocus, EnterKey::BreaksLine),
        several(TabKey::Indents, EnterKey::Submits),
    ];
    for (convention, lines) in CONVENTIONS
        .into_iter()
        .flat_map(|convention| kinds.map(|lines| (convention, lines)))
    {
        reset_layout_runtime();
        let value = signal(String::new());
        let (mut input, _built) = OwnedBuild::run(|| {
            let style_of = LayoutStyle::new().width(400.0);
            Input::new(value, lines, style_of, style)
                .unwrap()
                .on_submit(|| ())
        });
        platform_core::set_keyboard_convention(convention);
        let id = input.editor.id;
        for (key, held) in platform_core::member_keys()
            .flat_map(|key| ModifiersState::every().map(move |held| (key.clone(), held)))
        {
            value.set("uno dos".to_owned());
            input.editor.anchor.set(Some(3));
            input.editor.caret.set(5);
            focus::request(id);
            let press = KeyPress::typed(key.clone()).with_modifiers(held);
            let taken = focus::text_entry_takes_key(&key, held);
            let kept = platform_core::consumes(focus::consumed_keys(id), &press, convention);
            let answered = input.editor.edit(&press) == EventResult::Handled;
            let said = format!("{key:?} with {held:?} in {lines:?} under {convention:?}");
            let is_plain = held.is_plain();
            match key {
                Key::Named(NamedKey::Tab) => assert_eq!(taken, is_plain, "{said}"),
                Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown)
                    if lines == Lines::One && is_plain =>
                {
                    assert_eq!((taken, kept, answered), (true, true, false), "{said}")
                }
                Key::Char('a' | 'c' | 'v' | 'x') if kept && !taken => assert!(answered, "{said}"),
                _ => assert_eq!((taken, kept), (answered, answered), "{said}"),
            }
        }
        focus::clear();
    }
    platform_core::set_keyboard_convention(KeyboardConvention::native());
}

/// The keypad types into a field as the row of digits does, and a shortcut on one of its keys waits while somebody types.
#[test]
fn the_keypad_types_into_a_field() {
    use platform_core::KeyPosition;
    let (mut input, value, _built) = field_under(KeyboardConvention::Pc, "", 0);
    let sent = Rc::new(std::cell::Cell::new(0));
    let counted = Rc::clone(&sent);
    input = input.on_submit(move || counted.set(counted.get() + 1));
    let mut strike = |key: Key, position: KeyPosition| {
        assert!(focus::text_entry_takes_key(&key, ModifiersState::default()));
        let press = KeyPress::typed(key).with_position(position);
        assert_eq!(
            input.on_event(&Event::KeyPressed(press)),
            EventResult::Handled
        );
    };
    strike(Key::Char('7'), KeyPosition::Numpad7);
    strike(Key::Char(','), KeyPosition::NumpadDecimal);
    strike(Key::Char('.'), KeyPosition::NumpadDecimal);
    strike(Key::Char('+'), KeyPosition::NumpadAdd);
    strike(Key::Named(NamedKey::Enter), KeyPosition::NumpadEnter);
    assert_eq!((value.get().as_str(), sent.get()), ("7,.+", 1));
}

/// A command on Enter with the primary modifier sends a message from the field it is written in, so no field takes that press.
#[test]
fn enter_with_the_primary_modifier_leaves_the_field_as_it_is() {
    for convention in CONVENTIONS {
        let (mut input, value, _built) = field_under(convention, "uno", 3);
        let primary = ModifiersState {
            is_ctrl: convention == KeyboardConvention::Pc,
            is_meta: convention == KeyboardConvention::Mac,
            ..ModifiersState::default()
        };
        let result = holding(&mut input.editor, NamedKey::Enter, primary);
        assert_eq!(result, EventResult::Ignored, "{convention:?}");
        assert_eq!(value.get(), "uno");
    }
}

/// A focused field declares the chords it answers under the convention in force, so a document keeps them from the browser, whose own editing of the field's text entry would apply them a second time, and hands back the rest.
#[test]
fn a_field_declares_the_word_chords_of_the_convention_in_force() {
    let declared = |input: &Input| {
        input
            .editor
            .semantics()
            .focusable
            .map(|focusable| focusable.consumes)
            .expect("a field is focusable")
    };
    let mac_words =
        ConsumedKeys::from_names("alt+left alt+right alt+shift+left alt+shift+right alt+backspace");
    let pc_words = ConsumedKeys::from_names(
        "ctrl+left ctrl+right ctrl+shift+left ctrl+shift+right ctrl+backspace",
    );

    let (input, _, built) = field_under(KeyboardConvention::Mac, "uno", 0);
    assert!(declared(&input).contains(mac_words));
    assert!(declared(&input).contains(ConsumedKeys::from_names(
        "meta+left meta+right meta+backspace"
    )));
    assert!(!declared(&input).intersects(pc_words));
    drop(built);

    let (input, _, _built) = field_under(KeyboardConvention::Pc, "uno", 0);
    assert!(declared(&input).contains(pc_words));
    assert!(!declared(&input).intersects(mac_words));
    assert!(
        !declared(&input).intersects(ConsumedKeys::from_names("alt+left alt+right alt+backspace")),
        "Alt with the side arrows stays the browser's back and forward"
    );
}

fn pressed(k: NamedKey, modifiers: ModifiersState) -> Event {
    Event::KeyPressed(KeyPress::typed(Key::Named(k)).with_modifiers(modifiers))
}

/// What `event` leaves of "uno dos tres" with the caret after "uno do" and, when `anchor` is given, the selection running from it: the text, the caret, and whether the field took the event.
fn deleting(event: &Event, anchor: Option<usize>) -> (String, usize, bool) {
    let (mut input, value, _built) = field("uno dos tres", 300.0, identity);
    input.editor.caret.set(6);
    input.editor.anchor.set(anchor);
    let took = input.editor.on_event(event) == EventResult::Handled;
    (value.get(), input.editor.caret.get(), took)
}

/// **A deletion asked for as such deletes as much as the keys that ask for the same, under either convention, and with a selection exactly the selection.** A browser reports a word deleted from a soft keyboard or a menu, or a cut, as the edit rather than as keys; the field takes it through the one path its own deletion keys take.
#[test]
fn a_deletion_request_deletes_as_much_as_its_keys_and_with_a_selection_exactly_the_selection() {
    use KeyboardConvention::{Mac, Pc};
    let held = |ctrl: bool, alt: bool, meta: bool| ModifiersState {
        is_ctrl: ctrl,
        is_alt: alt,
        is_meta: meta,
        ..ModifiersState::default()
    };
    let plain = ModifiersState::default();
    let word = |convention| match convention {
        Mac => held(false, true, false),
        Pc => held(true, false, false),
    };
    for convention in [Mac, Pc] {
        platform_core::set_keyboard_convention(convention);
        let row_start = match convention {
            Mac => Some(pressed(NamedKey::Backspace, held(false, false, true))),
            Pc => None,
        };
        for (deletion, left, keys) in [
            (
                TextDeletion::Cluster(TextWay::Back),
                ("uno ds tres", 5),
                Some(pressed(NamedKey::Backspace, plain)),
            ),
            (
                TextDeletion::Cluster(TextWay::On),
                ("uno do tres", 6),
                Some(pressed(NamedKey::Delete, plain)),
            ),
            (
                TextDeletion::Word(TextWay::Back),
                ("uno s tres", 4),
                Some(pressed(NamedKey::Backspace, word(convention))),
            ),
            (
                TextDeletion::Word(TextWay::On),
                ("uno do tres", 6),
                Some(pressed(NamedKey::Delete, word(convention))),
            ),
            (TextDeletion::RowStart, ("s tres", 0), row_start),
        ] {
            let asked = Event::Delete { deletion };
            let (text, caret, took) = deleting(&asked, None);
            assert!(took, "{convention:?}: {deletion:?}");
            assert_eq!((text.as_str(), caret), left, "{convention:?}: {deletion:?}");
            if let Some(keys) = &keys {
                assert_eq!(
                    deleting(keys, None),
                    deleting(&asked, None),
                    "{convention:?}: {deletion:?} deletes as its keys do"
                );
                assert_eq!(
                    deleting(keys, Some(9)),
                    deleting(&asked, Some(9)),
                    "{convention:?}: {deletion:?} with a selection deletes as its keys do"
                );
            }
            assert_eq!(
                deleting(&asked, Some(9)),
                ("uno dores".to_string(), 6, true),
                "{convention:?}: {deletion:?} with a selection takes exactly the selection"
            );
        }
        let cut = Event::Delete {
            deletion: TextDeletion::Selection,
        };
        assert_eq!(
            deleting(&cut, Some(9)),
            ("uno dores".to_string(), 6, true),
            "{convention:?}: a cut takes the selection"
        );
        assert_eq!(
            deleting(&cut, None),
            ("uno dos tres".to_string(), 6, false),
            "{convention:?}: a cut with nothing selected deletes nothing"
        );
    }
    platform_core::set_keyboard_convention(KeyboardConvention::native());
}

#[test]
fn a_text_area_widened_by_less_than_a_pixel_draws_its_rows_at_its_new_width() {
    reset_layout_runtime();
    focus::clear();
    let (area, _built) = OwnedBuild::run(|| {
        Rc::new(
            Input::new(
                signal("Several words in a text area".to_string()),
                Lines::Several {
                    wrap: TextWrap::Wrap,
                    tab_key: TabKey::MovesFocus,
                    enter_key: EnterKey::BreaksLine,
                },
                LayoutStyle::new(),
                style,
            )
            .unwrap(),
        )
    });
    let holder = |width: f32| LayoutStyle::new().flex_column().width(width);
    let root = new_container(holder(120.0), &[area.layout_node()]).unwrap();
    compute_layout(
        root,
        AvailableSpace::Definite(400.0),
        AvailableSpace::MaxContent,
    )
    .unwrap();
    let drawn = Rc::new(Cell::new(0.0f32));
    reactive_core::effect({
        let (area, drawn) = (Rc::clone(&area), Rc::clone(&drawn));
        move || drawn.set(drawn_text(&area.view()).0.width)
    });
    for width in [120.1f32, 120.3, 120.45] {
        crate::context::set_layout_style(root, holder(width));
        relayout_if_dirty();
        assert_eq!(drawn.get(), width);
    }
}

#[test]
fn a_letter_typed_before_a_mark_it_joins_leaves_the_caret_after_both() {
    let (mut input, value, _built) = field("\u{301}", 200.0, identity);
    named(&mut input.editor, NamedKey::Home);
    for letter in ['e', 'x'] {
        deliver(&mut input.editor, &key(Key::Char(letter)));
    }
    assert_eq!(value.get(), "e\u{301}x");
}
