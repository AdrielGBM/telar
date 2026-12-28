use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use telar::backend::DevOverlay;
use telar::testing::{advance_time, hold, key_with, moved, press, release, settle_motion};
use telar::{
    AccessNode, Children, ChordModifiers, ConsumedKeys, Container, DrawCommand, Insets,
    JustifyContent, Key, LayoutError, LayoutItem, LayoutStyle, MemoryStore, NamedKey, NestedCanvas,
    PreferenceStore, Reactive, Rect, Role, RwSignal, Side, Size, SizeDimension, SurfaceCanvas,
    SurfaceFrame, Text, box_item, signal,
};
use telar_components::{DrawerProps, Toast, ToasterProps, Toasts, drawer, toaster};
use web_time::Instant;

use crate::DevTools;
use crate::meter::Clock;
use crate::overlay::Keeping;
use crate::workbench::WORKBENCH_GRID;

const WIDTH: f32 = 1000.0;
const HEIGHT: f32 = 700.0;
const BADGE: &str = "Devtools panel";
/// How far from the two edges of its corner the badge may stand and still be in it.
const NEAR: f32 = WORKBENCH_GRID * 2.0;

thread_local! {
    static NOW: Cell<Option<Instant>> = const { Cell::new(None) };
    static KEPT: RefCell<Arc<dyn PreferenceStore>> = RefCell::new(Arc::new(MemoryStore::default()));
}

fn frozen_now() -> Instant {
    NOW.with(|now| *now.get().get_or_insert_with(Instant::now))
}

/// The store this test's overlays keep the corner in, which no other test reaches.
fn kept() -> Arc<dyn PreferenceStore> {
    KEPT.with(|kept| Arc::clone(&kept.borrow()))
}

/// The overlay over an app in a 1000×700 window, keeping the corner in a store of this test's own.
fn devtools() -> DevTools {
    KEPT.with(|kept| *kept.borrow_mut() = Arc::new(MemoryStore::default()));
    next_run()
}

/// The overlay of the app's next run, which finds what the last run kept.
fn next_run() -> DevTools {
    telar::testing::install_test_face();
    let mut dev = DevTools {
        clock: Clock::reading(frozen_now),
        keeping: Keeping::in_store(kept),
        ..DevTools::default()
    };
    settled(&mut dev);
    dev
}

fn frame(dev: &mut DevTools) -> Vec<DrawCommand> {
    dev.on_frame(&[], WIDTH, HEIGHT, false).into_owned()
}

/// Draws a frame, plays whatever it set moving to its end, and draws the frame it ends on.
fn settled(dev: &mut DevTools) {
    frame(dev);
    settle_motion();
    frame(dev);
}

fn reader(dev: &mut DevTools) -> Vec<AccessNode> {
    telar::inspect::snapshot(&frame(dev))
}

/// The badge as a reader is told it.
fn badge(dev: &mut DevTools) -> AccessNode {
    reader(dev)
        .into_iter()
        .find(|node| node.name == BADGE && node.role == Role::Button)
        .expect("the badge is a button called Devtools panel")
}

fn center(rect: Rect) -> (f32, f32) {
    (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

/// What the overlay's status last told a reader.
fn said(dev: &mut DevTools) -> String {
    reader(dev)
        .into_iter()
        .find(|node| node.role == Role::Status && !node.name.is_empty())
        .map(|node| node.name)
        .unwrap_or_default()
}

/// Whether the badge stands in the corner of the window at the top or the bottom, and the left or the right, as `top` and `left` say.
fn stands_in(dev: &mut DevTools, top: bool, left: bool) -> bool {
    let rect = badge(dev).rect;
    let across = match left {
        true => rect.x,
        false => WIDTH - (rect.x + rect.width),
    };
    let down = match top {
        true => rect.y,
        false => HEIGHT - (rect.y + rect.height),
    };
    (0.0..=NEAR).contains(&across) && (0.0..=NEAR).contains(&down)
}

/// Presses at `from`, moves to `to` in eight even steps `each` apart, and lets go there.
fn drag(dev: &mut DevTools, from: (f32, f32), to: (f32, f32), each: Duration) {
    dev.on_event(&moved(from.0, from.1));
    dev.on_event(&press(from.0, from.1));
    const STEPS: u32 = 8;
    for step in 1..=STEPS {
        advance_time(each);
        let share = step as f32 / STEPS as f32;
        let at = (
            from.0 + (to.0 - from.0) * share,
            from.1 + (to.1 - from.1) * share,
        );
        dev.on_event(&moved(at.0, at.1));
        frame(dev);
    }
    dev.on_event(&release(to.0, to.1));
    settled(dev);
}

const SLOW: Duration = Duration::from_millis(80);
const QUICK: Duration = Duration::from_millis(4);

/// Presses Alt with `key`, the keyboard registry fed first as the runner feeds it, and lets go of Alt.
fn alt(dev: &mut DevTools, key: NamedKey) {
    let event = key_with(Key::Named(key), hold(false, true));
    telar::backend::observe_keyboard(&event);
    dev.on_event(&event);
    hold(false, false);
}

/// Presses the badge, which gives it the keyboard.
fn focus_badge(dev: &mut DevTools) {
    let (x, y) = center(badge(dev).rect);
    dev.on_event(&moved(x, y));
    dev.on_event(&press(x, y));
    dev.on_event(&release(x, y));
    settled(dev);
}

#[test]
fn the_badge_dragged_toward_a_corner_settles_in_it_and_says_so() {
    let mut dev = devtools();
    assert!(
        stands_in(&mut dev, false, false),
        "it starts at the bottom right"
    );
    for (top, left, name) in [
        (true, true, "Top left corner"),
        (true, false, "Top right corner"),
        (false, true, "Bottom left corner"),
        (false, false, "Bottom right corner"),
    ] {
        let from = center(badge(&mut dev).rect);
        let to = (
            if left { WIDTH * 0.3 } else { WIDTH * 0.7 },
            if top { HEIGHT * 0.3 } else { HEIGHT * 0.7 },
        );
        drag(&mut dev, from, to, SLOW);
        assert!(stands_in(&mut dev, top, left), "it settles in the {name}");
        assert_eq!(
            badge(&mut dev).description.as_deref(),
            Some(format!("{name}. Alt with an arrow moves it.").as_str())
        );
    }
    assert!(
        !texts(&mut dev).iter().any(|text| text == "Telar devtools"),
        "a drag never opens the panel"
    );
}

#[test]
fn a_drag_of_the_badge_given_up_leaves_it_in_its_corner() {
    let mut dev = devtools();
    let from = center(badge(&mut dev).rect);
    let away = (WIDTH * 0.3, HEIGHT * 0.3);
    dev.on_event(&moved(from.0, from.1));
    dev.on_event(&press(from.0, from.1));
    dev.on_event(&moved(from.0 - 20.0, from.1 - 20.0));
    dev.on_event(&moved(away.0, away.1));
    frame(&mut dev);
    dev.on_event(&key_with(Key::Named(NamedKey::Escape), hold(false, false)));
    dev.on_event(&release(away.0, away.1));
    settled(&mut dev);
    assert!(stands_in(&mut dev, false, false));
}

#[test]
fn a_badge_thrown_toward_a_corner_carries_on_to_it_and_one_let_go_slowly_settles_at_the_nearest() {
    let mut dev = devtools();
    let from = center(badge(&mut dev).rect);
    let short = (from.0 - 160.0, from.1 - 160.0);
    assert!(
        short.0 > WIDTH / 2.0 && short.1 > HEIGHT / 2.0,
        "the stroke ends nearer the corner it started in"
    );

    drag(&mut dev, from, short, SLOW);
    assert!(
        stands_in(&mut dev, false, false),
        "let go slowly, it goes back"
    );

    drag(&mut dev, from, short, QUICK);
    assert!(stands_in(&mut dev, true, true), "thrown, it carries on");
}

fn texts(dev: &mut DevTools) -> Vec<String> {
    let mut found = Vec::new();
    for command in frame(dev) {
        if let DrawCommand::Text { text, .. } = command {
            found.push(text.to_string());
        }
    }
    found
}

#[test]
fn a_tap_on_the_badge_still_opens_the_panel() {
    let mut dev = devtools();
    let (x, y) = center(badge(&mut dev).rect);
    dev.on_event(&moved(x, y));
    dev.on_event(&press(x, y));
    dev.on_event(&moved(x + 2.0, y + 1.0));
    dev.on_event(&release(x + 2.0, y + 1.0));
    settled(&mut dev);
    assert!(texts(&mut dev).iter().any(|text| text == "Telar devtools"));
    assert!(stands_in(&mut dev, false, false), "a tap moves nothing");
}

#[test]
fn alt_and_an_arrow_step_the_focused_badge_between_corners_and_tell_a_reader_where_it_stands() {
    let mut dev = devtools();
    focus_badge(&mut dev);
    assert!(badge(&mut dev).focused);

    alt(&mut dev, NamedKey::ArrowUp);
    settled(&mut dev);
    assert!(stands_in(&mut dev, true, false));
    assert_eq!(said(&mut dev), "Top right corner");

    alt(&mut dev, NamedKey::ArrowUp);
    settled(&mut dev);
    assert!(stands_in(&mut dev, true, false), "nowhere further up");
    assert_eq!(
        said(&mut dev),
        "Top right corner",
        "it says where it still stands"
    );

    alt(&mut dev, NamedKey::ArrowLeft);
    settled(&mut dev);
    assert!(stands_in(&mut dev, true, true));
    assert_eq!(said(&mut dev), "Top left corner");
    let badge = badge(&mut dev);
    assert!(badge.focused, "the badge keeps the keyboard as it moves");
    assert_eq!(
        badge.description.as_deref(),
        Some("Top left corner. Alt with an arrow moves it.")
    );

    alt(&mut dev, NamedKey::ArrowDown);
    settled(&mut dev);
    assert!(stands_in(&mut dev, false, true));
    assert_eq!(said(&mut dev), "Bottom left corner");
}

/// On a window whose system keeps bars and a notch on its edges, the badge stands in every corner inside what they leave, and goes back to the window's own corner once they are gone.
#[test]
fn the_badge_stands_clear_of_the_bars_in_every_corner_and_follows_them() {
    let kept = Insets::new(40.0, 24.0, 34.0, 16.0);
    let safe = Rect::new(
        kept.left,
        kept.top,
        WIDTH - kept.left - kept.right,
        HEIGHT - kept.top - kept.bottom,
    );
    let mut dev = devtools();
    dev.set_safe_area(kept);
    settled(&mut dev);
    focus_badge(&mut dev);
    for step in [
        NamedKey::ArrowUp,
        NamedKey::ArrowLeft,
        NamedKey::ArrowDown,
        NamedKey::ArrowRight,
    ] {
        alt(&mut dev, step.clone());
        settled(&mut dev);
        let rect = badge(&mut dev).rect;
        assert!(
            rect.x >= safe.x
                && rect.y >= safe.y
                && rect.x + rect.width <= safe.x + safe.width
                && rect.y + rect.height <= safe.y + safe.height,
            "{step:?}: {rect:?} in {safe:?}"
        );
    }

    dev.set_safe_area(Insets::default());
    settled(&mut dev);
    assert!(
        stands_in(&mut dev, false, false),
        "{:?}",
        badge(&mut dev).rect
    );
}

#[test]
fn in_a_corner_at_the_top_the_panel_opens_below_the_badge() {
    let mut dev = devtools();
    focus_badge(&mut dev);
    alt(&mut dev, NamedKey::ArrowUp);
    settled(&mut dev);
    let nodes = reader(&mut dev);
    let badge = nodes.iter().find(|node| node.name == BADGE).unwrap().rect;
    let panel = nodes
        .iter()
        .find(|node| node.name == "Telar devtools")
        .expect("the panel is open")
        .rect;
    assert!(
        panel.y >= badge.y + badge.height,
        "{panel:?} below {badge:?}"
    );
}

#[test]
fn the_corner_chosen_is_where_the_badge_stands_in_the_next_run() {
    let mut dev = devtools();
    let from = center(badge(&mut dev).rect);
    drag(&mut dev, from, (WIDTH * 0.2, HEIGHT * 0.2), SLOW);
    assert!(stands_in(&mut dev, true, true));
    drop(dev);

    let mut next = next_run();
    assert!(stands_in(&mut next, true, true));
}

/// An app in the window, drawn on a canvas of its own as the window's surface draws it.
struct App {
    canvas: SurfaceCanvas,
}

impl App {
    fn new(build: impl FnOnce() -> Result<Box<dyn LayoutItem>, LayoutError>) -> Self {
        let canvas = SurfaceCanvas::new(Size::ZERO, build).unwrap();
        canvas.resize(Size::new(WIDTH, HEIGHT));
        Self { canvas }
    }

    /// Plays whatever the app set moving to its end, and tells `dev` what the app now draws over its page, as the runner does each frame.
    fn show(&self, dev: &mut DevTools) {
        self.canvas.relayout_if_dirty();
        settle_motion();
        self.canvas.relayout_if_dirty();
        let boxes = self.canvas.overlaid_boxes();
        dev.on_overlaid_boxes(&boxes);
        settled(dev);
    }

    /// Where the app draws `text`.
    fn text(&self, text: &str) -> Rect {
        self.canvas.relayout_if_dirty();
        let mut found = None;
        telar::backend::for_each_with_matrix(&self.canvas.frame_commands(), |command, matrix| {
            if let DrawCommand::Text {
                text: drawn, rect, ..
            } = command
                && **drawn == *text
            {
                found = Some(telar::backend::transform_clip_rect(matrix, *rect));
            }
        });
        found.unwrap_or_else(|| panic!("the app draws {text:?}"))
    }
}

fn row(label: &'static str, value: &'static str) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let text = |words: &'static str| {
        Text::declaring(move || words.to_string(), LayoutStyle::new(), |text| text).map(box_item)
    };
    Ok(box_item(Container::new(
        LayoutStyle::row()
            .width(SizeDimension::Percent(1.0))
            .justify(JustifyContent::SPACE_BETWEEN),
        vec![text(label)?, text(value)?],
    )?))
}

/// A sheet pinned to the bottom of the window whose last row says the order's total at its end, open while `open` says so.
fn sheet(open: RwSignal<bool>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    drawer(
        DrawerProps::props()
            .open(open)
            .title(Reactive::constant("Order".to_string()))
            .side(Side::Below)
            .children(Children::one(|| {
                Ok(box_item(Container::new(
                    LayoutStyle::column().width(SizeDimension::Percent(1.0)),
                    vec![row("Items", "3")?, row("Total", "42 items")?],
                )?))
            }))
            .build(),
    )
}

#[test]
fn a_sheet_pinned_to_the_badges_edge_lifts_it_clear_of_the_last_row_and_it_returns_when_the_sheet_closes()
 {
    let mut dev = devtools();
    let mut open = None;
    let app = App::new(|| {
        let shown = signal(false);
        open = Some(shown);
        sheet(shown)
    });
    let open = open.unwrap();
    let at_rest = badge(&mut dev).rect;

    app.canvas.with_entered(|| open.set(true));
    app.canvas.relayout_if_dirty();
    settle_motion();
    let value = app.text("42 items");
    assert!(
        at_rest.overlaps(value),
        "where it rests, the badge would cover the total: {at_rest:?} over {value:?}"
    );

    app.show(&mut dev);
    let lifted = badge(&mut dev).rect;
    assert!(!lifted.overlaps(value), "{lifted:?} clear of {value:?}");
    assert!(!lifted.overlaps(app.text("Total")));
    assert!(
        WIDTH - (lifted.x + lifted.width) <= NEAR,
        "it stays on its side of the window"
    );

    app.canvas.with_entered(|| open.set(false));
    app.show(&mut dev);
    assert!(
        stands_in(&mut dev, false, false),
        "back once the sheet is gone"
    );
}

#[test]
fn a_sheet_open_in_a_canvas_the_window_shows_moves_the_badge_as_one_of_the_windows_would() {
    let mut dev = devtools();
    let mut open = None;
    let preview = Rc::new(
        NestedCanvas::new(Size::ZERO, || {
            let shown = signal(false);
            open = Some(shown);
            sheet(shown)
        })
        .unwrap(),
    );
    let open = open.unwrap();
    let shown = Rc::clone(&preview);
    let app = App::new(move || {
        let filled = LayoutStyle::new()
            .width(SizeDimension::Percent(1.0))
            .height(SizeDimension::Percent(1.0));
        Ok(box_item(SurfaceFrame::filling(shown, filled)?))
    });

    let at_rest = badge(&mut dev).rect;
    preview.with_entered(|| open.set(true));
    app.show(&mut dev);
    let value = app.text("42 items");
    assert!(
        at_rest.overlaps(value),
        "where it rests, the badge would cover the total"
    );
    assert!(!badge(&mut dev).rect.overlaps(value));

    preview.with_entered(|| open.set(false));
    app.show(&mut dev);
    assert!(
        stands_in(&mut dev, false, false),
        "back once the sheet is gone"
    );
}

#[test]
fn a_toast_in_the_badges_corner_sends_it_to_the_other_corner_on_that_edge() {
    let mut dev = devtools();
    let mut posted = None;
    let app = App::new(|| {
        let queue = Toasts::new();
        posted = Some(queue);
        toaster(ToasterProps::props().toasts(queue).build())
    });
    let queue = posted.unwrap();

    app.canvas
        .with_entered(|| queue.push(Toast::new("Saved").until_dismissed()));
    app.show(&mut dev);
    let saved = app.text("Saved");
    assert!(stands_in(&mut dev, false, true));
    assert!(!badge(&mut dev).rect.overlaps(saved));
    assert_eq!(
        badge(&mut dev).description.as_deref(),
        Some("Bottom left corner. Alt with an arrow moves it.")
    );

    app.canvas.with_entered(|| queue.clear());
    app.show(&mut dev);
    assert!(
        stands_in(&mut dev, false, false),
        "back once the toast is gone"
    );
}

#[test]
fn under_reduced_motion_the_badge_moves_in_the_frame_it_is_moved() {
    telar::set_reduced_motion_override(Some(true));
    let mut dev = devtools();
    focus_badge(&mut dev);

    alt(&mut dev, NamedKey::ArrowUp);
    frame(&mut dev);
    let stepped = stands_in(&mut dev, true, false);

    dev.on_overlaid_boxes(&[Rect::new(WIDTH - 300.0, 0.0, 300.0, 120.0)]);
    frame(&mut dev);
    let stepped_aside = stands_in(&mut dev, true, true);

    let from = center(badge(&mut dev).rect);
    dev.on_event(&moved(from.0, from.1));
    dev.on_event(&press(from.0, from.1));
    for step in 1..=8 {
        advance_time(SLOW);
        dev.on_event(&moved(from.0, from.1 + 50.0 * step as f32));
    }
    dev.on_event(&release(from.0, from.1 + 400.0));
    frame(&mut dev);
    let dropped = stands_in(&mut dev, false, true);
    telar::set_reduced_motion_override(None);

    assert!(stepped, "a step lands at once");
    assert!(stepped_aside, "stepping aside lands at once");
    assert!(dropped, "a drop lands at once");
}

#[test]
fn the_steps_of_the_focused_badge_are_kept_from_the_host_and_only_while_it_has_the_keyboard() {
    let steps = ConsumedKeys::ARROWS.chord(ChordModifiers::ALT);
    let mut dev = devtools();
    assert!(
        !dev.shortcut_keys().intersects(steps),
        "Alt with an arrow is the host's while the badge has no focus"
    );

    focus_badge(&mut dev);
    assert!(dev.shortcut_keys().contains(steps));

    dev.on_event(&press(WIDTH / 2.0, HEIGHT / 2.0));
    dev.on_event(&release(WIDTH / 2.0, HEIGHT / 2.0));
    assert!(
        !dev.shortcut_keys().intersects(steps),
        "a press on the app hands the keys back"
    );
}
