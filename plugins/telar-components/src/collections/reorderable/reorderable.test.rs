use std::cell::{Cell, RefCell};
use std::rc::Rc;

use telar::__markup::{MarkupCall, MarkupEach, markup};
use telar::preview::{Play, PreviewContext, PreviewEntry, by_role};
use telar::testing::{lay_out_row, moved, press, release, route};
use telar::{
    Axis, Direction, Key, LayoutError, LayoutItem, LayoutStyle, NamedKey, RectStyle, RwSignal,
    StyledContainer, Text, box_item, focus::Role, signal,
};

use super::*;
use crate::collections::reorder_zones::reorder_zones::{DropPreview, ReorderItems};
use crate::shared::rows::RowKey;
use crate::test_support::fresh_layout_runtime;

const ITEM: f32 = 100.0;
const NAMES: [&str; 4] = ["Inbox", "Drafts", "Sent", "Archive"];

type Strip = (
    Box<dyn LayoutItem>,
    RwSignal<Vec<char>>,
    Rc<RefCell<Vec<(usize, usize)>>>,
);

/// How wide what an item holds is drawn, so the item it stands in, padded as a list's row, is `ITEM` wide.
fn held_width() -> f32 {
    ITEM - 2.0 * crate::ListTokens::current().pad_x(telar::ControlSize::Regular)
}

fn pill() -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(StyledContainer::new(
        LayoutStyle::new().width(held_width()).height(40.0),
        |_| RectStyle::filled(telar::Color::BLACK, 0.0),
        vec![],
    )?))
}

/// One item per element of `items`, each built by `build` from its element.
fn looped<K: RowKey + telar::RowItem>(
    items: RwSignal<Vec<K>>,
    build: impl Fn(K) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> ReorderItems<K> {
    let build = Rc::new(build);
    markup(move |list| {
        let build = Rc::clone(&build);
        MarkupEach::each(
            list,
            move || items.get(),
            |key: &K| key.clone(),
            move |row, key| {
                let build = Rc::clone(&build);
                MarkupCall::call(row, key.peek(), move |key| build(key))
            },
            0.0,
        )
    })
}

/// A strip of four fixed-width pills over a caller-owned `Vec`, plus the moves it was told to make.
fn strip() -> Strip {
    let items = signal(vec!['a', 'b', 'c', 'd']);
    let moves = Rc::new(RefCell::new(Vec::new()));
    let recorded = moves.clone();
    let widget = reorderable(
        ReorderableProps::props()
            .label("Letters")
            .children(looped(items, |_| pill()))
            .on_move(move |from, to| {
                recorded.borrow_mut().push((from, to));
                items.update(|items| {
                    telar::apply_move(items, from, to);
                });
            })
            .orientation(Axis::Horizontal)
            .gap(0.0)
            .drag_threshold(0.0)
            .build(),
    )
    .unwrap();
    (widget, items, moves)
}

/// A row of four named, fixed-width items over storage of the caller's, logging each move as `on_move`.
fn named_strip(
    ctx: &PreviewContext,
    drop_preview: DropPreview,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let items = signal(NAMES.to_vec());
    let actions = ctx.actions();
    reorderable(
        ReorderableProps::props()
            .label("Folders")
            .children(looped(items, |name: &'static str| {
                let label =
                    Text::declaring(move || name.to_string(), LayoutStyle::new(), |text| text)?;
                Ok(box_item(StyledContainer::new(
                    LayoutStyle::new().width(held_width()).height(40.0),
                    |_| RectStyle::default(),
                    vec![box_item(label)],
                )?))
            }))
            .on_move(move |from, to| {
                actions.log("on_move", vec![from.to_string(), to.to_string()]);
                items.update(|items| {
                    telar::apply_move(items, from, to);
                });
            })
            .orientation(Axis::Horizontal)
            .drop_preview(drop_preview)
            .build(),
    )
}

fn gap_strip(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    named_strip(ctx, DropPreview::Gap)
}

fn line_strip(ctx: &PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {
    named_strip(ctx, DropPreview::Line)
}

fn played(build: fn(&PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError>) -> Play {
    fresh_layout_runtime();
    telar::focus::clear();
    let entry = PreviewEntry::new(
        "test--reorderable--behavior",
        "reorderable",
        "behavior",
        build,
    )
    .locale(const { &telar::locale_tag!("en") });
    Play::mount(&entry).unwrap_or_else(|error| panic!("the strip mounts: {error}"))
}

fn item(name: &str) -> telar::preview::Query {
    by_role(Role::ListItem).named(name)
}

/// The items' names in the order they are drawn along the row, which mid-stroke is not the order they are stored in.
fn drawn_order(play: &Play) -> Vec<String> {
    let mut items = play.find_all(&by_role(Role::ListItem));
    items.sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x));
    items.into_iter().map(|node| node.name).collect()
}

fn moves(play: &Play) -> Vec<Vec<String>> {
    play.actions()
        .calls()
        .into_iter()
        .filter(|call| call.name == "on_move")
        .map(|call| call.args)
        .collect()
}

/// Whether the insertion rule is drawn: a filled bar as thin as a focus ring.
fn draws_an_insertion_line(play: &Play) -> bool {
    play.frame().commands.iter().any(|command| {
        matches!(command, telar::DrawCommand::Rect { rect, style, .. }
            if rect.width == crate::shared::focus_ring_width() && style.fill.is_some())
    })
}

/// In a row, the arrows that step an item follow the way the row is read: right to left, Alt+← moves it later.
#[test]
fn right_to_left_the_horizontal_arrows_are_mirrored() {
    telar::set_direction(Direction::Rtl);
    let mut play = played(gap_strip);
    play.click(item("Inbox")).unwrap();
    play.press_with(Key::Named(NamedKey::ArrowLeft), "Alt")
        .unwrap();
    play.press_with(Key::Named(NamedKey::ArrowRight), "Alt")
        .unwrap();
    telar::set_direction(Direction::Ltr);
    assert_eq!(moves(&play), [["0", "2"], ["1", "0"]], "later, then back");
}

/// A row is stepped along itself, so the vertical arrows leave it alone.
#[test]
fn a_row_is_not_stepped_with_the_vertical_arrows() {
    let mut play = played(gap_strip);
    play.click(item("Inbox")).unwrap();
    play.press_with(Key::Named(NamedKey::ArrowDown), "Alt")
        .unwrap();
    play.press_with(Key::Named(NamedKey::ArrowRight), "Alt")
        .unwrap();
    assert_eq!(moves(&play), [["0", "2"]]);
}

/// The keyboard leaves an item the pointer is carrying alone: a step mid-stroke would move it under the pointer's own drop.
#[test]
fn the_keyboard_does_not_move_an_item_the_pointer_carries() {
    let mut play = played(gap_strip);
    play.click(item("Inbox")).unwrap();
    carry(&mut play, "Inbox", 0.5 * ITEM);
    play.press_with(Key::Named(NamedKey::ArrowRight), "Alt")
        .unwrap();
    play.press_with(Key::Named(NamedKey::End), "Alt").unwrap();
    assert!(moves(&play).is_empty(), "{:?}", moves(&play));
}

/// An item is built once and kept under its key while it moves, so whatever it holds of its own goes with it.
#[test]
fn an_item_is_built_once_and_kept_while_it_moves() {
    fresh_layout_runtime();
    let items = signal(vec!['a', 'b', 'c', 'd']);
    let built = Rc::new(Cell::new(0));
    let counted = Rc::clone(&built);
    let widget = reorderable(
        ReorderableProps::props()
            .label("Letters")
            .children(looped(items, move |_| {
                counted.set(counted.get() + 1);
                pill()
            }))
            .orientation(Axis::Horizontal)
            .build(),
    )
    .unwrap();
    let node = widget.layout_node();
    let _tree = telar::ComponentList::new(widget);
    lay_out_row(node, 400.0, 40.0);

    items.update(|items| {
        telar::apply_move(items, 0, 3);
    });
    telar::relayout_if_dirty();
    items.update(|items| items.push('e'));
    telar::relayout_if_dirty();

    assert_eq!(built.get(), 5, "only the new item was built");
}

#[test]
fn escape_mid_drag_puts_the_item_back() {
    fresh_layout_runtime();
    let (widget, items, moves) = strip();
    let node = widget.layout_node();
    let mut tree = telar::ComponentList::new(widget);
    lay_out_row(node, 400.0, 40.0);

    route(&mut tree, &press(10.0, 20.0));
    route(&mut tree, &moved(260.0, 20.0));
    route(&mut tree, &telar::testing::named(NamedKey::Escape));
    route(&mut tree, &release(260.0, 20.0));

    assert!(moves.borrow().is_empty(), "{:?}", moves.borrow());
    assert_eq!(items.peek(), vec!['a', 'b', 'c', 'd']);
}

/// Presses on `name` and carries it `dx` along the strip without letting go, answering where the pointer is left.
fn carry(play: &mut Play, name: &str, dx: f32) -> (f64, f64) {
    let at = play.find(&item(name)).unwrap().rect;
    let (x, y) = (
        f64::from(at.x + at.width / 2.0),
        f64::from(at.y + at.height / 2.0),
    );
    let canvas = Rc::clone(play.canvas());
    canvas.dispatch_own(&moved(x, y));
    canvas.dispatch_own(&press(x, y));
    canvas.dispatch_own(&moved(x + f64::from(dx) / 2.0, y));
    canvas.dispatch_own(&moved(x + f64::from(dx), y));
    play.settle().unwrap();
    (x + f64::from(dx), y)
}

#[test]
fn with_a_gap_the_list_shows_the_order_the_drop_would_leave() {
    let mut play = played(gap_strip);
    carry(&mut play, "Inbox", 2.5 * ITEM);

    assert_eq!(drawn_order(&play), ["Drafts", "Sent", "Inbox", "Archive"]);
    assert!(moves(&play).is_empty(), "nothing is moved until the drop");
    assert!(!draws_an_insertion_line(&play));
}

#[test]
fn with_a_line_nothing_moves_until_the_drop() {
    let mut play = played(line_strip);
    assert!(
        !draws_an_insertion_line(&play),
        "no line with nothing in hand"
    );
    let (x, y) = carry(&mut play, "Inbox", 2.5 * ITEM);
    assert!(moves(&play).is_empty(), "nothing is moved until the drop");
    assert!(draws_an_insertion_line(&play));

    play.canvas().dispatch_own(&release(x, y));
    play.settle().unwrap();
    assert_eq!(moves(&play), [["0", "3"]]);
    assert!(
        !draws_an_insertion_line(&play),
        "the line goes with the stroke"
    );
}

/// Dragging the first pill past the center of the third must land it there, and must report the slot in the frame of reference `apply_move` reads — which is what makes the two halves agree.
#[test]
fn a_pill_dragged_past_two_centers_lands_after_them() {
    fresh_layout_runtime();
    let (widget, items, moves) = strip();
    let node = widget.layout_node();
    let mut tree = telar::ComponentList::new(widget);
    lay_out_row(node, 400.0, 40.0);

    route(&mut tree, &press(10.0, 20.0));
    route(&mut tree, &moved(260.0, 20.0));
    route(&mut tree, &release(260.0, 20.0));

    assert_eq!(*moves.borrow(), vec![(0, 3)]);
    assert_eq!(items.peek(), vec!['b', 'c', 'a', 'd']);
}

/// Where each pill is actually drawn, which for one being carried is not where it was laid out.
fn drawn_at(tree: &telar::ComponentList) -> Vec<f32> {
    let mut found = Vec::new();
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Rect { rect, .. } = command
            && rect.width == held_width()
        {
            found.push(matrix.a * rect.x + matrix.c * rect.y + matrix.e);
        }
    });
    found
}

/// **The one being dragged goes with the pointer.** The gap says where it will land; nothing said what was going into it, so the strip opened a hole beside a pill that had not moved — which reads as two of the same pill rather than as one being carried.
#[test]
fn the_pill_being_dragged_travels_with_the_pointer() {
    fresh_layout_runtime();
    let (widget, _items, _moves) = strip();
    let node = widget.layout_node();
    let mut tree = telar::ComponentList::new(widget);
    lay_out_row(node, 400.0, 40.0);
    let resting = drawn_at(&tree);

    route(&mut tree, &press(10.0, 20.0));
    route(&mut tree, &moved(60.0, 20.0));
    route(&mut tree, &moved(160.0, 20.0));

    let carried = drawn_at(&tree);
    assert_eq!(
        carried[0] - resting[0],
        150.0,
        "the pill did not follow the pointer: {resting:?} → {carried:?}"
    );

    route(&mut tree, &release(160.0, 20.0));
    let landed = drawn_at(&tree);
    assert!(
        landed.iter().all(|x| resting.contains(x)),
        "a pill was left outside its slot: {landed:?}"
    );
}

/// **One hole, not two.** The pill travels with the pointer, so the slot it came out of has to close behind it: leaving it open showed a hole where it was *and* the gap where it is going, with nothing in either — which reads as the strip having lost one.
#[test]
fn the_slot_the_pill_came_out_of_closes_behind_it() {
    fresh_layout_runtime();
    let (widget, _items, _moves) = strip();
    let node = widget.layout_node();
    let mut tree = telar::ComponentList::new(widget);
    lay_out_row(node, 400.0, 40.0);
    let resting = drawn_at(&tree);

    route(&mut tree, &press(10.0, 20.0));
    route(&mut tree, &moved(260.0, 20.0));
    telar::relayout_if_dirty();

    let carried = drawn_at(&tree);
    assert_eq!(
        carried[2] - resting[2],
        -ITEM,
        "the slot it came out of did not close: {resting:?} → {carried:?}"
    );
}

/// **A strip mid-drag is the width it was.** The slot the carried item came out of closes by exactly what the gap it is heading for opens, so the strip never grows a second hole — which is what the last item dragged past the end did: it was both the one being carried and the one the trailing gap belongs to, and the two rules overwrote each other instead of adding up.
#[test]
fn the_strip_is_the_width_it_was_wherever_the_drop_is_heading() {
    fresh_layout_runtime();
    let (widget, _items, _moves) = strip();
    let node = widget.layout_node();
    let strip_rect = telar::layout_signal(node).unwrap();
    let mut tree = telar::ComponentList::new(widget);
    lay_out_row(node, 400.0, 40.0);
    let resting = strip_rect.get().width;

    route(&mut tree, &press(350.0, 20.0));
    for at in [360.0, 390.0, 4000.0, 360.0] {
        route(&mut tree, &moved(at, 20.0));
        telar::relayout_if_dirty();
        assert_eq!(
            strip_rect.get().width,
            resting,
            "the strip grew an extra hole with the pointer at {at}"
        );
    }
}

/// **Leftwards too.** The gap opens in front of the one in hand and moves it along with everything else after it, so a translate measured from where it is laid out carried the gap as well as the pointer: dragging left, the pill jumped a whole slot to the right the instant the gap appeared.
#[test]
fn a_pill_dragged_leftwards_follows_the_pointer_and_not_the_gap() {
    fresh_layout_runtime();
    let (widget, _items, _moves) = strip();
    let node = widget.layout_node();
    let mut tree = telar::ComponentList::new(widget);
    lay_out_row(node, 400.0, 40.0);
    let resting = drawn_at(&tree);

    route(&mut tree, &press(250.0, 20.0));
    route(&mut tree, &moved(40.0, 20.0));
    telar::relayout_if_dirty();

    let carried = drawn_at(&tree);
    assert_eq!(
        carried[2] - resting[2],
        -210.0,
        "the pill did not follow the pointer leftwards: {resting:?} → {carried:?}"
    );
}

/// **And it stands still where the pointer does.** The bounds were read off the live rects, which the gap moves — so at the edge, where the clamp is what decides the point, the strip fed its own gap back into the slot it was computing and swapped the pill with its neighbor for ever.
#[test]
fn a_pill_held_against_the_edge_stays_where_it_is_put() {
    fresh_layout_runtime();
    let (widget, _items, moves) = strip();
    let node = widget.layout_node();
    let mut tree = telar::ComponentList::new(widget);
    lay_out_row(node, 400.0, 40.0);

    route(&mut tree, &press(10.0, 20.0));
    route(&mut tree, &moved(4000.0, 20.0));
    telar::relayout_if_dirty();
    let against = drawn_at(&tree);

    for _ in 0..4 {
        route(&mut tree, &moved(4000.0, 20.0));
        telar::relayout_if_dirty();
        assert_eq!(
            drawn_at(&tree),
            against,
            "the strip moves on its own with the pointer still at the edge"
        );
    }

    route(&mut tree, &release(4000.0, 20.0));
    assert_eq!(*moves.borrow(), vec![(0, 4)], "one drag, one move");
}

/// A strip is reordered along itself: what the other axis says about the pointer says nothing about where the item lands, and carrying it only lets the one in hand leave the line the strip lives on.
#[test]
fn a_pill_does_not_leave_the_line_the_strip_is_on() {
    fresh_layout_runtime();
    let (widget, _items, _moves) = strip();
    let node = widget.layout_node();
    let mut tree = telar::ComponentList::new(widget);
    lay_out_row(node, 400.0, 40.0);

    route(&mut tree, &press(10.0, 20.0));
    route(&mut tree, &moved(160.0, 400.0));

    let mut down = Vec::new();
    telar::backend::for_each_with_matrix(&tree.commands(), |command, matrix| {
        if let telar::DrawCommand::Rect { rect, .. } = command
            && rect.width == held_width()
        {
            down.push(matrix.b * rect.x + matrix.d * rect.y + matrix.f);
        }
    });
    assert!(
        down.iter().all(|y| y.abs() < 1.0),
        "a pill left the line: {down:?}"
    );
}

/// And no further than the strip. A pointer dragged out of the window goes on reporting, and an item that followed it there is one nobody can see to drop.
#[test]
fn a_pill_is_not_carried_past_the_strip() {
    fresh_layout_runtime();
    let (widget, _items, _moves) = strip();
    let node = widget.layout_node();
    let mut tree = telar::ComponentList::new(widget);
    lay_out_row(node, 400.0, 40.0);
    let resting = drawn_at(&tree);

    route(&mut tree, &press(10.0, 20.0));
    route(&mut tree, &moved(4000.0, 20.0));

    let carried = drawn_at(&tree);
    let traveled = carried[0] - resting[0];
    assert!(traveled <= 400.0, "the pill left the strip: {traveled}");
}

/// A press that never left the pill is a click on it, not a reorder — the case that makes a strip of buttons still usable as buttons.
#[test]
fn a_press_that_does_not_travel_moves_nothing() {
    fresh_layout_runtime();
    let (mut widget, items, moves) = strip();
    lay_out_row(widget.layout_node(), 400.0, 40.0);

    widget.on_event(&press(10.0, 20.0));
    widget.on_event(&release(12.0, 20.0));

    assert!(moves.borrow().is_empty(), "{:?}", moves.borrow());
    assert_eq!(items.peek(), vec!['a', 'b', 'c', 'd']);
}

/// Dropping an item back over its own slot is not a move. Reporting one would rewrite the caller's list (and every signal reading it) for a gesture that changed nothing.
#[test]
fn dropping_a_pill_where_it_started_reports_nothing() {
    fresh_layout_runtime();
    let (mut widget, _items, moves) = strip();
    lay_out_row(widget.layout_node(), 400.0, 40.0);

    widget.on_event(&press(10.0, 20.0));
    widget.on_event(&moved(40.0, 20.0));
    widget.on_event(&release(40.0, 20.0));

    assert!(moves.borrow().is_empty(), "{:?}", moves.borrow());
}
