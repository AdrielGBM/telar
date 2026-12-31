use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use telar::__markup::{MarkupCall, markup};
use telar::testing::{advance_time, hold, key_with, lay_out, moved, named, press, release, route};
use telar::{
    ComponentList, Container, Key, LayoutItem, LayoutScrollArea, LayoutStyle, ModifiersState,
    NamedKey, Reactive, RectStyle, RwSignal, ScrollViewport, StyledContainer, VirtualRows,
    box_item, focus::Role, signal,
};

use super::*;
use crate::collections::reorder_zones::reorder_zone::{ReorderZoneProps, reorder_zone};
use crate::test_support::fresh_layout_runtime;

const ITEM: f32 = 100.0;
const ROW: f32 = 40.0;

type Drops = Rc<RefCell<Vec<(ZonePlace, DropPlace<ZonePlace>)>>>;
type Detached = Rc<RefCell<Vec<(ZonePlace, (f32, f32))>>>;

struct Board {
    tree: ComponentList,
    items: RwSignal<Vec<Vec<char>>>,
    drops: Drops,
    detached: Detached,
    group: ReorderGroup<ZonePlace>,
    session: DragSession<ZonePlace>,
}

/// How wide what an item holds is drawn, so the item it stands in, padded as a list's row, is `ITEM` wide.
fn held_width() -> f32 {
    ITEM - 2.0 * crate::ListTokens::current().pad_x(telar::ControlSize::Regular)
}

fn pill() -> Result<Box<dyn LayoutItem>, LayoutError> {
    Ok(box_item(StyledContainer::new(
        LayoutStyle::new().width(held_width()).height(ROW),
        |_| RectStyle::default(),
        vec![],
    )?))
}

/// One item per element `source` reads, each built by `build` from its element, written as a `for … key` loop, or as a `virtual` one windowed by `window`.
fn looped<K: RowKey + RowItem>(
    source: impl Fn() -> Vec<K> + 'static,
    window: Option<RowWindow<K>>,
    build: impl Fn(K) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static,
) -> ReorderItems<K> {
    let source = Rc::new(source);
    let build = Rc::new(build);
    markup(move |zone| {
        let source = Rc::clone(&source);
        let build = Rc::clone(&build);
        let row = move |row: &mut ChildrenSink, key: ReadSignal<K>| {
            let build = Rc::clone(&build);
            MarkupCall::call(row, key.peek(), move |key| build(key))
        };
        match window.clone() {
            None => MarkupEach::each(zone, move || source(), |key: &K| key.clone(), row, 0.0),
            Some(window) => {
                MarkupVirtual::windowed(zone, window, move || source(), |key: &K| key.clone(), row)
            }
        }
    })
}

/// The storage-side answer to a drop: an item put between two others moves there, and one dropped onto another is left where it was.
fn recording(
    items: RwSignal<Vec<Vec<char>>>,
    drops: &Drops,
) -> impl Fn(ZonePlace, DropPlace<ZonePlace>) + use<> {
    let drops = drops.clone();
    move |from, place| {
        drops.borrow_mut().push((from, place));
        if let DropPlace::Between(to) = place {
            let mut now = items.peek();
            apply_zone_move(&mut now, from, to);
            items.set(now);
        }
    }
}

/// Two rows stacked in a 400-wide column, `a b c` over `x y`, each pill 100x40, and what `beneath` builds under them sharing their session.
fn board_with(
    detachable: bool,
    threshold: f32,
    shape: impl FnOnce(ReorderGroup<ZonePlace>) -> ReorderGroup<ZonePlace>,
    beneath: impl FnOnce(&DragSession<ZonePlace>) -> Vec<Box<dyn LayoutItem>>,
) -> Board {
    fresh_layout_runtime();
    telar::focus::clear();
    let items = signal(vec![vec!['a', 'b', 'c'], vec!['x', 'y']]);
    let drops: Drops = Rc::default();
    let detached: Detached = Rc::default();
    let session = DragSession::new();

    let mut group = ReorderGroup::new(&session, Some)
        .drag_threshold(threshold)
        .on_drop(recording(items, &drops));
    if detachable {
        let dropped = detached.clone();
        group = group.on_detach(move |from, at| {
            dropped.borrow_mut().push((from, at));
            let mut now = items.peek();
            now[from.zone].remove(from.index);
            items.set(now);
        });
    }
    let group = shape(group);
    let zone = |index: usize| {
        reorder_zone(
            ReorderZoneProps::props()
                .group(group.clone())
                .zone(index)
                .children(looped(move || items.get()[index].clone(), None, |_| pill()))
                .orientation(Axis::Horizontal)
                .build(),
        )
        .unwrap()
    };
    let mut rows = vec![zone(0), zone(1)];
    rows.extend(beneath(&session));
    let column = Container::new(LayoutStyle::new().flex_column().width(400.0), rows).unwrap();
    let node = column.layout_node();
    let tree = ComponentList::new(box_item(column));
    lay_out(node, 400.0, 200.0);
    Board {
        tree,
        items,
        drops,
        detached,
        group,
        session,
    }
}

fn board(detachable: bool, threshold: f32) -> Board {
    board_with(detachable, threshold, |group| group, |_| Vec::new())
}

fn alt() -> ModifiersState {
    hold(false, true)
}

impl Board {
    fn event(&mut self, event: telar::Event) {
        route(&mut self.tree, &event);
    }

    fn drag(&mut self, from: (f64, f64), path: &[(f64, f64)]) {
        self.event(press(from.0, from.1));
        for &(x, y) in path {
            self.event(moved(x, y));
        }
        let last = path.last().copied().unwrap_or(from);
        self.event(release(last.0, last.1));
    }

    fn click(&mut self, at: (f64, f64)) {
        self.event(press(at.0, at.1));
        self.event(release(at.0, at.1));
    }

    fn step(&mut self, key: NamedKey) {
        self.event(key_with(Key::Named(key), alt()));
        hold(false, false);
    }

    /// Whether the insertion rule is drawn, once the frame is laid out: a filled bar as thin as a focus ring.
    fn draws_a_line(&self) -> bool {
        telar::relayout_if_dirty();
        let mut found = false;
        telar::backend::for_each_with_matrix(&self.tree.commands(), |command, _| {
            if let telar::DrawCommand::Rect { rect, style, .. } = command
                && rect.width == crate::shared::focus_ring_width()
                && style.fill.is_some()
            {
                found = true;
            }
        });
        found
    }
}

#[test]
fn a_move_across_containers_is_reported_once() {
    let mut board = board(false, 0.0);
    board.drag((10.0, 20.0), &[(60.0, 20.0), (120.0, 60.0), (160.0, 60.0)]);
    assert_eq!(
        *board.drops.borrow(),
        vec![(
            ZonePlace::new(0, 0),
            DropPlace::Between(ZonePlace::new(1, 2))
        )]
    );
    assert_eq!(
        board.items.peek(),
        vec![vec!['b', 'c'], vec!['x', 'y', 'a']]
    );
}

#[test]
fn a_move_within_a_container_keeps_the_single_strip_rule() {
    let mut board = board(false, 0.0);
    board.drag((10.0, 20.0), &[(260.0, 20.0)]);
    assert_eq!(
        *board.drops.borrow(),
        vec![(
            ZonePlace::new(0, 0),
            DropPlace::Between(ZonePlace::new(0, 3))
        )]
    );
    assert_eq!(board.items.peek()[0], vec!['b', 'c', 'a']);
}

#[test]
fn the_insertion_line_follows_the_gap_under_the_pointer() {
    let mut board = board(false, 0.0);
    assert!(!board.draws_a_line(), "no line with nothing in hand");
    board.event(press(10.0, 20.0));
    board.event(moved(160.0, 60.0));
    assert_eq!(
        board.group.target(),
        Some(DropPlace::Between(ZonePlace::new(1, 2)))
    );
    assert!(board.draws_a_line());

    board.event(moved(110.0, 20.0));
    assert_eq!(
        board.group.target(),
        Some(DropPlace::Between(ZonePlace::new(0, 1)))
    );
    board.event(release(110.0, 20.0));
    assert!(
        board.drops.borrow().is_empty(),
        "back over its own slot is not a move"
    );
    assert!(!board.draws_a_line(), "the line goes with the stroke");
}

#[test]
fn dragged_out_of_every_container_an_item_detaches() {
    let mut board = board(true, 0.0);
    board.drag((110.0, 20.0), &[(120.0, 40.0), (130.0, 150.0)]);
    assert!(board.drops.borrow().is_empty());
    assert_eq!(
        *board.detached.borrow(),
        vec![(ZonePlace::new(0, 1), (130.0, 150.0))]
    );
    assert_eq!(board.items.peek()[0], vec!['a', 'c']);
}

#[test]
fn without_a_detach_handler_a_drop_outside_changes_nothing() {
    let mut board = board(false, 0.0);
    board.event(press(110.0, 20.0));
    board.event(moved(130.0, 150.0));
    assert_eq!(board.group.target(), None);
    assert!(!board.draws_a_line());
    board.event(release(130.0, 150.0));
    assert!(board.drops.borrow().is_empty());
    assert_eq!(board.items.peek()[0], vec!['a', 'b', 'c']);
}

/// Items arriving mid-stroke move the live rects, not the ones the stroke is measured against: with an item pushed onto the front of the second row, `260` is past three live centers but only two frozen ones.
#[test]
fn slots_are_measured_against_the_rects_frozen_at_the_press() {
    let mut board = board(false, 0.0);
    board.event(press(10.0, 20.0));
    board.event(moved(40.0, 20.0));
    let mut grown = board.items.peek();
    grown[1].insert(0, 'z');
    board.items.set(grown);
    telar::relayout_if_dirty();
    board.event(moved(260.0, 60.0));
    board.event(release(260.0, 60.0));
    assert_eq!(
        *board.drops.borrow(),
        vec![(
            ZonePlace::new(0, 0),
            DropPlace::Between(ZonePlace::new(1, 2))
        )]
    );
}

#[test]
fn escape_mid_drag_puts_the_item_back() {
    let mut board = board(true, 0.0);
    board.event(press(10.0, 20.0));
    board.event(moved(160.0, 60.0));
    board.event(named(NamedKey::Escape));
    assert_eq!(board.group.carried(), None);
    assert_eq!(board.session.carried(), None);
    assert!(!board.draws_a_line());
    board.event(moved(170.0, 150.0));
    board.event(release(170.0, 150.0));
    assert!(board.drops.borrow().is_empty());
    assert!(board.detached.borrow().is_empty());
    assert_eq!(
        board.items.peek(),
        vec![vec!['a', 'b', 'c'], vec!['x', 'y']]
    );
}

/// The second row takes things dropped onto its items; the gaps take them everywhere.
fn into_the_second_row(group: ReorderGroup<ZonePlace>) -> ReorderGroup<ZonePlace> {
    group.accepts(|_, place| match place {
        DropPlace::Inside(slot) => slot.zone == 1,
        DropPlace::Between(_) => true,
    })
}

#[test]
fn an_item_dropped_onto_one_that_accepts_it_is_reported_inside() {
    let mut board = board_with(false, 0.0, into_the_second_row, |_| Vec::new());
    board.event(press(10.0, 20.0));
    board.event(moved(50.0, 60.0));
    assert_eq!(
        board.group.target(),
        Some(DropPlace::Inside(ZonePlace::new(1, 0)))
    );
    assert!(!board.draws_a_line(), "onto an item is shown on the item");
    board.event(moved(15.0, 60.0));
    assert_eq!(
        board.group.target(),
        Some(DropPlace::Between(ZonePlace::new(1, 0))),
        "the outer quarter of an item is still the gap beside it"
    );
    board.event(moved(50.0, 60.0));
    board.event(release(50.0, 60.0));
    assert_eq!(
        *board.drops.borrow(),
        vec![(
            ZonePlace::new(0, 0),
            DropPlace::Inside(ZonePlace::new(1, 0))
        )]
    );
    assert_eq!(
        board.items.peek(),
        vec![vec!['a', 'b', 'c'], vec!['x', 'y']],
        "a drop onto an item is the caller's to carry out"
    );
}

#[test]
fn over_an_item_that_refuses_it_the_drop_lands_in_the_gap_beside_it() {
    let mut board = board_with(false, 0.0, into_the_second_row, |_| Vec::new());
    board.drag((10.0, 20.0), &[(60.0, 20.0), (240.0, 20.0)]);
    assert_eq!(
        *board.drops.borrow(),
        vec![(
            ZonePlace::new(0, 0),
            DropPlace::Between(ZonePlace::new(0, 2))
        )],
        "the first row takes nothing onto its items, so the middle of `c` is the gap before it"
    );
}

#[test]
fn an_item_is_never_dropped_onto_itself() {
    let mut board = board_with(
        false,
        0.0,
        |group| group.accepts(|_, _| true),
        |_| Vec::new(),
    );
    board.event(press(10.0, 20.0));
    board.event(moved(50.0, 20.0));
    assert_ne!(
        board.group.target(),
        Some(DropPlace::Inside(ZonePlace::new(0, 0)))
    );
    board.event(release(50.0, 20.0));
    assert!(board.drops.borrow().is_empty());
}

type Taken = Rc<RefCell<Vec<(ZonePlace, DropPlace<usize>)>>>;
type Held = Rc<RefCell<Vec<usize>>>;

/// A 100x40 box under the rows, built apart from the group, that takes any payload onto itself, recording what it took and which of its items the pointer was held over.
fn bin(
    taken: &Taken,
    held: &Held,
) -> impl FnOnce(&DragSession<ZonePlace>) -> Vec<Box<dyn LayoutItem>> + use<> {
    let (taken, held) = (taken.clone(), held.clone());
    move |session| {
        let bin = StyledContainer::new(
            LayoutStyle::new().width(ITEM).height(ROW),
            |_| RectStyle::default(),
            vec![],
        )
        .unwrap();
        let node = bin.layout_node();
        let rect = layout_signal(node).unwrap();
        session.area(
            DropArea::new(
                node,
                Axis::Vertical,
                |_, place| place == DropPlace::Inside(0),
                move |payload, place| taken.borrow_mut().push((payload, place)),
            )
            .layout(move || {
                let at = rect.peek();
                AreaLayout {
                    bounds: at,
                    items: vec![at],
                }
            })
            .on_hold(move |_, index| held.borrow_mut().push(index)),
        );
        vec![box_item(bin)]
    }
}

#[test]
fn an_item_lands_on_an_area_another_widget_registered_in_the_same_session() {
    let (taken, held) = (Taken::default(), Held::default());
    let mut board = board_with(false, 0.0, |group| group, bin(&taken, &held));
    board.drag((110.0, 20.0), &[(120.0, 40.0), (50.0, 100.0)]);
    assert_eq!(
        *taken.borrow(),
        vec![(ZonePlace::new(0, 1), DropPlace::Inside(0))]
    );
    assert!(
        board.drops.borrow().is_empty(),
        "the group hears only of what lands in it"
    );
}

#[test]
fn an_area_hears_once_that_the_pointer_was_held_over_an_item() {
    let (taken, held) = (Taken::default(), Held::default());
    let mut board = board_with(false, 0.0, |group| group, bin(&taken, &held));
    board.event(press(110.0, 20.0));
    board.event(moved(50.0, 100.0));
    advance_time(Duration::from_millis(300));
    assert!(held.borrow().is_empty(), "not before the delay");
    board.event(moved(55.0, 100.0));
    advance_time(Duration::from_millis(500));
    assert_eq!(
        *held.borrow(),
        vec![0],
        "moving over the same item keeps the wait"
    );
    advance_time(Duration::from_secs(2));
    assert_eq!(*held.borrow(), vec![0], "once per stay");

    board.event(moved(50.0, 20.0));
    board.event(moved(50.0, 100.0));
    board.event(named(NamedKey::Escape));
    advance_time(Duration::from_secs(2));
    assert_eq!(*held.borrow(), vec![0], "a canceled stroke holds nothing");
}

#[test]
fn alt_and_the_arrows_along_a_row_step_the_focused_item_through_the_gaps() {
    let mut board = board(false, 4.0);
    board.click((110.0, 20.0));

    board.step(NamedKey::ArrowRight);
    assert_eq!(
        board.items.peek(),
        vec![vec!['a', 'c', 'b'], vec!['x', 'y']],
        "past `c`, skipping the gap it already fills"
    );
    board.step(NamedKey::ArrowRight);
    assert_eq!(
        board.items.peek(),
        vec![vec!['a', 'c'], vec!['b', 'x', 'y']],
        "into the next container, focus having gone with it"
    );
    board.step(NamedKey::ArrowLeft);
    assert_eq!(
        board.items.peek(),
        vec![vec!['a', 'c', 'b'], vec!['x', 'y']]
    );
    assert!(
        board
            .drops
            .borrow()
            .iter()
            .all(|(_, place)| matches!(place, DropPlace::Between(_))),
        "a step is reported as a drop between two items"
    );
}

#[test]
fn enter_space_and_the_bare_arrows_are_left_to_the_caller() {
    let mut board = board(false, 4.0);
    board.click((110.0, 20.0));
    for key in [
        NamedKey::Enter,
        NamedKey::Space,
        NamedKey::ArrowDown,
        NamedKey::ArrowRight,
    ] {
        board.event(named(key));
    }
    assert!(board.drops.borrow().is_empty());
    assert_eq!(board.group.carried(), None, "nothing was picked up");
    assert_eq!(
        board.items.peek(),
        vec![vec!['a', 'b', 'c'], vec!['x', 'y']]
    );
}

#[test]
fn the_keyboard_stops_at_the_first_gap_instead_of_detaching() {
    let mut board = board(true, 4.0);
    board.click((10.0, 20.0));
    board.step(NamedKey::ArrowUp);
    assert!(board.drops.borrow().is_empty());
    assert!(board.detached.borrow().is_empty());
    assert_eq!(board.items.peek()[0], vec!['a', 'b', 'c']);
}

#[test]
fn apply_zone_move_moves_between_and_within_containers() {
    let mut zones = vec![vec![1, 2, 3], vec![4]];
    assert!(apply_zone_move(
        &mut zones,
        ZonePlace::new(0, 0),
        ZonePlace::new(1, 1)
    ));
    assert_eq!(zones, vec![vec![2, 3], vec![4, 1]]);
    assert!(apply_zone_move(
        &mut zones,
        ZonePlace::new(0, 0),
        ZonePlace::new(0, 2)
    ));
    assert_eq!(zones, vec![vec![3, 2], vec![4, 1]]);
    assert!(!apply_zone_move(
        &mut zones,
        ZonePlace::new(1, 0),
        ZonePlace::new(1, 1)
    ));
}

const LONG: usize = 12;

type LongList = (
    ComponentList,
    RwSignal<Vec<Vec<char>>>,
    Drops,
    ScrollViewport,
);

/// A column of twelve 40px pills in a scroll area 200px tall, at the top of a 400x300 surface.
fn long_list() -> LongList {
    fresh_layout_runtime();
    telar::focus::clear();
    let items = signal(vec![('a'..='l').collect::<Vec<char>>()]);
    let drops: Drops = Rc::default();
    let session = DragSession::new();
    let group = ReorderGroup::new(&session, Some)
        .drag_threshold(0.0)
        .on_drop(recording(items, &drops));
    let mut viewport = None;
    let scroll =
        LayoutScrollArea::new_with(LayoutStyle::new().width(ITEM).height(200.0), |handed| {
            viewport = Some(handed);
            reorder_zone(
                ReorderZoneProps::props()
                    .group(group.clone())
                    .children(looped(move || items.get()[0].clone(), None, |_| pill()))
                    .build(),
            )
        })
        .unwrap();
    let column = Container::new(
        LayoutStyle::new().flex_column().width(400.0),
        vec![box_item(scroll)],
    )
    .unwrap();
    let node = column.layout_node();
    let tree = ComponentList::new(box_item(column));
    lay_out(node, 400.0, 300.0);
    (tree, items, drops, viewport.expect("the content was built"))
}

#[test]
fn held_near_the_bottom_edge_the_list_scrolls_and_the_drop_lands_past_what_was_in_view() {
    let (mut tree, items, drops, viewport) = long_list();
    route(&mut tree, &press(50.0, 20.0));
    route(&mut tree, &moved(50.0, 100.0));
    route(&mut tree, &moved(50.0, 195.0));
    for _ in 0..20 {
        advance_time(Duration::from_millis(50));
    }
    assert!(
        viewport.peek_offset().1 > 0.0,
        "the list scrolled under the pointer"
    );
    route(&mut tree, &release(50.0, 195.0));
    assert_eq!(
        *drops.borrow(),
        vec![(
            ZonePlace::new(0, 0),
            DropPlace::Between(ZonePlace::new(0, LONG))
        )]
    );
    assert_eq!(items.peek()[0].last(), Some(&'a'));
}

#[test]
fn away_from_the_edges_the_list_stays_where_it_is() {
    let (mut tree, _items, drops, viewport) = long_list();
    route(&mut tree, &press(50.0, 20.0));
    route(&mut tree, &moved(50.0, 100.0));
    for _ in 0..20 {
        advance_time(Duration::from_millis(50));
    }
    assert_eq!(viewport.peek_offset(), (0.0, 0.0));
    route(&mut tree, &release(50.0, 100.0));
    assert_eq!(
        *drops.borrow(),
        vec![(
            ZonePlace::new(0, 0),
            DropPlace::Between(ZonePlace::new(0, 3))
        )]
    );
}

#[test]
fn escape_after_scrolling_still_puts_the_item_back() {
    let (mut tree, items, drops, viewport) = long_list();
    route(&mut tree, &press(50.0, 20.0));
    route(&mut tree, &moved(50.0, 195.0));
    advance_time(Duration::from_millis(50));
    advance_time(Duration::from_millis(50));
    route(&mut tree, &named(NamedKey::Escape));
    let stopped = viewport.peek_offset();
    advance_time(Duration::from_millis(500));
    assert_eq!(
        viewport.peek_offset(),
        stopped,
        "the scroll stops with the stroke"
    );
    route(&mut tree, &release(50.0, 195.0));
    assert!(drops.borrow().is_empty());
    assert_eq!(items.peek()[0].first(), Some(&'a'));
}

fn drawn_texts(tree: &ComponentList) -> Vec<String> {
    tree.commands()
        .iter()
        .filter_map(|command| match command {
            telar::DrawCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_label_of_the_item_in_hand_is_drawn_only_while_it_is_carried() {
    let mut board = board_with(
        false,
        0.0,
        |group| group.label(|slot| format!("item {}:{}", slot.zone, slot.index)),
        |_| Vec::new(),
    );
    assert!(drawn_texts(&board.tree).is_empty());
    board.event(press(110.0, 20.0));
    board.event(moved(160.0, 60.0));
    telar::relayout_if_dirty();
    assert_eq!(drawn_texts(&board.tree), ["item 0:1"]);
    assert_eq!(board.session.label().as_deref(), Some("item 0:1"));
    board.event(release(160.0, 60.0));
    telar::relayout_if_dirty();
    assert!(drawn_texts(&board.tree).is_empty());
}

#[test]
fn a_zone_gives_back_every_signal_of_the_items_that_go() {
    let board = virtual_board();
    let held: [_; 3] = crate::test_support::held_each_round(|| {
        board.items.set((10_000..10_040).collect());
        board.settle();
        board.items.set((0..MANY as u32).collect());
        board.settle();
    });
    assert_eq!(held[0], held[2], "{held:?}");
}

const MANY: usize = 3000;
const VIEW: f32 = 400.0;
const ABOVE: f32 = 100.0;

type KeyedDrops = Rc<RefCell<Vec<(u32, DropPlace<ZonePlace>)>>>;

struct VirtualBoard {
    tree: ComponentList,
    items: RwSignal<Vec<u32>>,
    built: Rc<std::cell::Cell<usize>>,
    drops: KeyedDrops,
    viewport: ScrollViewport,
}

/// Whether the item keyed `key` heads the items after it: every tenth, which a drop lands before, after or onto, and which is never picked up itself.
fn heads(key: u32) -> bool {
    key.is_multiple_of(10)
}

/// A block `ABOVE` px tall over a virtual zone of `MANY` 40px items keyed by their first place, in a scroll `VIEW` px tall.
fn virtual_board() -> VirtualBoard {
    virtual_board_of(VirtualRows::measured, |_| ROW)
}

/// A [`virtual_board`] whose rows stand as `rows` says and hold what is as tall as `height` says.
fn virtual_board_of(rows: Rows, height: fn(u32) -> f32) -> VirtualBoard {
    fresh_layout_runtime();
    telar::focus::clear();
    telar::backend::set_surface_size(telar::Size::new(400.0, VIEW + 100.0));
    let items = signal((0..MANY as u32).collect::<Vec<u32>>());
    let drops: KeyedDrops = Rc::default();
    let built = Rc::new(std::cell::Cell::new(0));
    let session = DragSession::new();
    let recorded = drops.clone();
    let group = ReorderGroup::new(&session, move |slot: ZonePlace| {
        items
            .with(|items| items.get(slot.index).copied())
            .filter(|key| !heads(*key))
    })
    .drag_threshold(0.0)
    .on_drop(move |key, place| {
        recorded.borrow_mut().push((key, place));
        if let DropPlace::Between(to) = place {
            let mut now = items.peek();
            if let Some(from) = now.iter().position(|at| *at == key) {
                telar::apply_move(&mut now, from, to.index);
                items.set(now);
            }
        }
    });
    let (tree, viewport) = mount_virtual(
        &group,
        Reactive::of(move || items.get()),
        &built,
        rows,
        height,
    );
    let board = VirtualBoard {
        tree,
        items,
        built,
        drops,
        viewport,
    };
    board.settle();
    board
}

/// How the rows of a zone stand in the scroll a viewport is of, given how tall one is: [`VirtualRows::fixed`] or [`VirtualRows::measured`].
type Rows = fn(ScrollViewport, f32) -> VirtualRows<u32>;

/// A block `ABOVE` px tall over a virtual zone of `group` holding `items`, each a pill as tall as `height` says, in a scroll `VIEW` px tall; `built` counts the items built.
fn mount_virtual(
    group: &ReorderGroup<u32>,
    items: Reactive<Vec<u32>>,
    built: &Rc<std::cell::Cell<usize>>,
    rows: Rows,
    height: fn(u32) -> f32,
) -> (ComponentList, ScrollViewport) {
    let mut handed = None;
    let counted = built.clone();
    let scroll =
        LayoutScrollArea::new_with(LayoutStyle::new().width(ITEM).height(VIEW), |viewport| {
            handed = Some(viewport.clone());
            let block = StyledContainer::new(
                LayoutStyle::new().width(ITEM).height(ABOVE).shrink(0.0),
                |_| RectStyle::default(),
                vec![],
            )?;
            let window = RowWindow {
                rows: rows(viewport, ROW),
                overscan: 200.0,
            };
            let counted = counted.clone();
            let zone = reorder_zone(
                ReorderZoneProps::props()
                    .group(group.clone())
                    .children(looped(
                        move || items.get(),
                        Some(window),
                        move |key| {
                            counted.set(counted.get() + 1);
                            Ok(box_item(StyledContainer::new(
                                LayoutStyle::new().width(held_width()).height(height(key)),
                                |_| RectStyle::default(),
                                vec![],
                            )?))
                        },
                    ))
                    .build(),
            )?;
            Ok(box_item(Container::new(
                LayoutStyle::new().flex_column(),
                vec![box_item(block), zone],
            )?))
        })
        .unwrap();
    let column = Container::new(
        LayoutStyle::new().flex_column().width(400.0),
        vec![box_item(scroll)],
    )
    .unwrap();
    let node = column.layout_node();
    let tree = ComponentList::new(box_item(column));
    lay_out(node, 400.0, VIEW + 100.0);
    (tree, handed.expect("the content was built"))
}

impl VirtualBoard {
    fn settle(&self) {
        for _ in 0..8 {
            telar::relayout_if_dirty();
            let _ = self.tree.commands();
        }
    }

    fn event(&mut self, event: telar::Event) {
        route(&mut self.tree, &event);
        self.settle();
    }

    fn step(&mut self, key: NamedKey) {
        self.event(key_with(Key::Named(key), alt()));
        hold(false, false);
    }

    /// Where the item at `index` is drawn on the surface, while it is built.
    fn drawn(&self, index: usize) -> Option<telar::Rect> {
        self.items_read()
            .into_iter()
            .find(|node| node.position.map(|at| at.position.get() as usize) == Some(index + 1))
            .map(|node| node.rect)
    }

    fn items_read(&self) -> Vec<telar::AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .filter(|node| node.role == Role::ListItem)
            .collect()
    }
}

#[test]
fn a_virtual_zone_of_thousands_of_items_builds_only_those_its_scroll_shows() {
    let board = virtual_board();
    let read = board.items_read();
    let screenful = ((VIEW + 2.0 * 200.0) / ROW) as usize + 2;
    assert!(
        !read.is_empty() && read.len() <= screenful,
        "{} of {MANY} items are read",
        read.len()
    );
    assert!(
        board.built.get() <= screenful,
        "{} of {MANY} items were built",
        board.built.get()
    );
    let size = read[0]
        .position
        .expect("a built item says where it stands")
        .size;
    assert_eq!(
        size.unwrap().get() as usize,
        MANY,
        "each item counts all of them"
    );
}

#[test]
fn an_item_carried_past_the_items_built_at_the_press_lands_where_it_is_let_go() {
    carry_past_the_items_built(virtual_board(), true);
}

#[test]
fn an_item_the_keyboard_left_is_carried_on_though_it_is_no_longer_built() {
    carry_past_the_items_built(virtual_board(), false);
}

#[test]
fn an_item_of_a_zone_whose_rows_are_all_one_height_is_carried_past_the_items_built() {
    carry_past_the_items_built(virtual_board_of(VirtualRows::fixed, |_| ROW), true);
}

#[test]
fn an_item_stands_the_one_height_its_loop_gives_every_row_whatever_it_holds() {
    let board = virtual_board_of(VirtualRows::fixed, |key| ROW + key as f32);
    let first = board.drawn(0).expect("the first item is built");
    for at in 0..5 {
        let item = board.drawn(at).expect("the first items are built");
        assert_eq!(item.height, ROW, "item {at}");
        assert_eq!(item.y, first.y + at as f32 * ROW, "item {at}");
    }
}

/// Picks the second item of `board` up, holds it at the foot of the view until the zone has scrolled far past it, and lets it go there: with the keyboard still on it, which `keeps_focus` says, it stays built.
fn carry_past_the_items_built(mut board: VirtualBoard, keeps_focus: bool) {
    let start = board.drawn(1).expect("the second item is built");
    let (x, y) = telar::testing::center(start);
    board.event(press(x, y));
    board.event(moved(x, y + 100.0));
    if !keeps_focus {
        telar::focus::clear();
    }
    board.event(moved(x, f64::from(VIEW) - 5.0));
    for _ in 0..40 {
        advance_time(Duration::from_millis(50));
        board.settle();
    }
    assert!(
        board.viewport.peek_offset().1 > 1000.0,
        "the zone scrolled far past the item picked up"
    );
    assert_eq!(
        board.drawn(1).is_some(),
        keeps_focus,
        "whether the item picked up is still built"
    );
    assert!(
        board.drawn(5).is_none(),
        "one further down than its neighbors is not"
    );
    board.event(release(x, f64::from(VIEW) - 5.0));
    let drops = board.drops.borrow().clone();
    assert_eq!(drops.len(), 1, "{drops:?}");
    let (key, place) = drops[0];
    assert_eq!(key, 1);
    let DropPlace::Between(to) = place else {
        panic!("dropped between two items: {place:?}");
    };
    assert!(
        to.index > 30,
        "it lands past the items built at the press: {to:?}"
    );
    assert_eq!(board.items.peek()[to.index - 1], 1);
}

#[test]
fn alt_down_steps_an_item_past_the_bottom_of_the_view_and_the_view_follows_it() {
    let mut board = virtual_board();
    let start = board.drawn(1).expect("the second item is built");
    let (x, y) = telar::testing::center(start);
    board.event(press(x, y));
    board.event(release(x, y));
    for _ in 0..30 {
        board.step(NamedKey::ArrowDown);
    }
    let at = board
        .items
        .peek()
        .iter()
        .position(|key| *key == 1)
        .expect("the item is still there");
    assert!(at > 20, "it stepped down past the view: now at {at}");
    assert!(board.viewport.peek_offset().1 > 0.0, "the view followed it");
    let focused = board
        .items_read()
        .into_iter()
        .find(|node| node.focused)
        .expect("the item kept the keyboard");
    assert_eq!(
        focused.position.map(|place| place.position.get() as usize),
        Some(at + 1)
    );
    assert!(
        focused.rect.y >= 0.0 && focused.rect.y + focused.rect.height <= VIEW + 0.5,
        "it is in view: {:?}",
        focused.rect
    );
}

#[test]
fn an_item_with_no_payload_stays_where_it_is() {
    let mut board = virtual_board();
    let heading = board.drawn(10).expect("the second heading is built");
    let (x, y) = telar::testing::center(heading);
    board.event(press(x, y));
    board.event(moved(x, y + 120.0));
    board.event(release(x, y + 120.0));
    board.step(NamedKey::ArrowDown);
    assert!(board.drops.borrow().is_empty());
    assert_eq!(board.items.peek()[10], 10);
}

/// The items the heading at `at` stands over: itself and every item up to the next heading.
fn block_of(items: &[u32], at: usize) -> std::ops::Range<usize> {
    let end = items[at + 1..]
        .iter()
        .position(|key| heads(*key))
        .map_or(items.len(), |next| at + 1 + next);
    at..end
}

/// A board whose headings are carried too, each moving with the items under it: a heading goes only where another starts or the list ends.
fn sectioned_board() -> VirtualBoard {
    fresh_layout_runtime();
    telar::focus::clear();
    telar::backend::set_surface_size(telar::Size::new(400.0, VIEW + 100.0));
    let items = signal((0..MANY as u32).collect::<Vec<u32>>());
    let drops: KeyedDrops = Rc::default();
    let recorded = drops.clone();
    let group = ReorderGroup::new(&DragSession::new(), move |slot: ZonePlace| {
        items.with(|items| items.get(slot.index).copied())
    })
    .accepts(move |key, place| match place {
        DropPlace::Between(to) if heads(*key) => items.with(|items| {
            let starts = items.get(to.index).is_none_or(|next| heads(*next));
            let own = items
                .iter()
                .position(|at| at == key)
                .map(|from| block_of(items, from));
            starts && own.is_some_and(|own| !(own.start..=own.end).contains(&to.index))
        }),
        DropPlace::Between(_) => true,
        DropPlace::Inside(_) => false,
    })
    .on_drop(move |key, place| {
        recorded.borrow_mut().push((key, place));
        let DropPlace::Between(to) = place else {
            return;
        };
        let mut now = items.peek();
        let Some(from) = now.iter().position(|at| *at == key) else {
            return;
        };
        let block = match heads(key) {
            true => block_of(&now, from),
            false => from..from + 1,
        };
        let carried: Vec<u32> = now.drain(block.clone()).collect();
        let at = match to.index > block.start {
            true => to.index - block.len(),
            false => to.index,
        };
        now.splice(at..at, carried);
        items.set(now);
    });
    let built = Rc::default();
    let (tree, viewport) = mount_virtual(
        &group,
        Reactive::of(move || items.get()),
        &built,
        VirtualRows::measured,
        |_| ROW,
    );
    let board = VirtualBoard {
        tree,
        items,
        built,
        drops,
        viewport,
    };
    board.settle();
    board
}

#[test]
fn alt_down_on_a_heading_whose_items_move_with_it_keeps_the_heading_focused() {
    let mut board = sectioned_board();
    let heading = board.drawn(0).expect("the first heading is built");
    let (x, y) = telar::testing::center(heading);
    board.event(press(x, y));
    board.event(release(x, y));

    board.step(NamedKey::ArrowDown);

    let at = board
        .items
        .peek()
        .iter()
        .position(|key| *key == 0)
        .expect("the heading is still there");
    assert_eq!(
        at, 10,
        "the heading and its nine items moved past the next section"
    );
    let focused = board
        .items_read()
        .into_iter()
        .find(|node| node.focused)
        .expect("an item kept the keyboard");
    assert_eq!(
        focused.position.map(|place| place.position.get() as usize),
        Some(at + 1),
        "the heading keeps the keyboard where the move left it, not the item one gap before the drop"
    );
}

#[test]
fn unfolding_every_section_lays_out_every_item_it_builds_in_one_pass() {
    fresh_layout_runtime();
    telar::focus::clear();
    telar::backend::set_surface_size(telar::Size::new(400.0, VIEW + 100.0));
    let folded = signal(true);
    let items = telar::memo(move || {
        (0..MANY as u32)
            .filter(|key| !folded.get() || heads(*key))
            .collect::<Vec<u32>>()
    });
    let group = ReorderGroup::new(&DragSession::new(), move |slot: ZonePlace| {
        items.with(|items| items.get(slot.index).copied())
    });
    let built = Rc::default();
    let (tree, _) = mount_virtual(
        &group,
        Reactive::of(move || items.get()),
        &built,
        VirtualRows::measured,
        |key| match heads(key) {
            true => 60.0,
            false => 23.0,
        },
    );
    telar::relayout_if_dirty();

    folded.set(false);
    telar::relayout_if_dirty();

    let read = |tree: &ComponentList| -> Vec<telar::AccessNode> {
        telar::inspect::snapshot(&tree.commands())
            .into_iter()
            .filter(|node| node.role == Role::ListItem)
            .collect()
    };
    let once = read(&tree);
    assert!(
        once.iter()
            .all(|node| node.rect.width >= 1.0 && node.rect.height >= 1.0),
        "every item built is laid out: {:?}",
        once.iter().map(|node| node.rect).collect::<Vec<_>>()
    );
    let audit = telar::inspect::audit(&tree.commands(), None);
    let hidden: Vec<_> = audit
        .violations
        .iter()
        .filter(|violation| violation.rule == telar::AccessRule::HiddenFocusable)
        .collect();
    assert!(hidden.is_empty(), "{hidden:?}");
    telar::relayout_if_dirty();
    assert_eq!(
        read(&tree).len(),
        once.len(),
        "a second pass finds nothing more to build"
    );
}

/// The keys each item of a lone zone running along `orientation` declares, the group shaped by `shape`.
fn items_declare(
    orientation: Axis,
    shape: impl FnOnce(ReorderGroup<ZonePlace>) -> ReorderGroup<ZonePlace>,
) -> Vec<ConsumedKeys> {
    crate::test_support::declared_keys(Role::ListItem, || {
        fresh_layout_runtime();
        telar::focus::clear();
        let session = DragSession::new();
        let group = shape(ReorderGroup::new(&session, Some));
        telar::testing::scoped(|| {
            let zone = reorder_zone(
                ReorderZoneProps::props()
                    .group(group)
                    .zone(0)
                    .children(looped(|| vec!['a', 'b'], None, |_| pill()))
                    .orientation(orientation)
                    .build(),
            )
            .unwrap();
            let node = zone.layout_node();
            let tree = ComponentList::new(box_item(zone));
            lay_out(node, 400.0, 200.0);
            tree
        })
    })
}

#[test]
fn an_item_keeps_from_the_host_only_the_chords_that_step_it_along_its_axis() {
    let alt = |keys: ConsumedKeys| keys.chord(ChordModifiers::ALT);
    let row = alt(ConsumedKeys::ARROW_LEFT | ConsumedKeys::ARROW_RIGHT | ConsumedKeys::EDGES);
    let column = alt(ConsumedKeys::ARROW_UP | ConsumedKeys::ARROW_DOWN | ConsumedKeys::EDGES);
    assert_eq!(
        items_declare(Axis::Horizontal, |group| group),
        vec![row, row]
    );
    assert_eq!(
        items_declare(Axis::Vertical, |group| group),
        vec![column, column]
    );
}

#[test]
fn an_item_the_caller_activates_keeps_enter_too() {
    let keys = items_declare(Axis::Vertical, |group| group.on_activate(|_| ()));
    let column = (ConsumedKeys::VERTICAL_ARROWS | ConsumedKeys::EDGES).chord(ChordModifiers::ALT);
    assert_eq!(keys, vec![column | ConsumedKeys::ENTER; 2]);
}
