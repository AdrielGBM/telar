use i18n_core::Direction;
use layout_core::NodeId;
use layout_core::{AvailableSpace, LayoutStyle};
use platform_core::{Event, Key, KeyPress, ModifiersState, NamedKey};
use reactive_core::{RwSignal, signal};
use renderer_core::{DrawCommand, RectStyle};

use super::*;
use crate::EventResult;
use crate::container::Container;
use crate::context::{compute_layout, reset_layout_runtime, set_direction};
use crate::focus::{
    Role, clear, current, focus_next, focus_previous, focusable_of, request_from_pointer, tab_order,
};
use crate::layout_item::{LayoutItem, box_item};
use crate::styled_container::StyledContainer;
use ui_tree::ComponentList;

fn control() -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().width(40.0).height(30.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
}

/// A field, a row of three radios choosing into `chosen`, and another field, laid out and mounted.
struct Page {
    tree: ComponentList,
    before: FocusId,
    items: Vec<FocusId>,
    after: FocusId,
}

impl Page {
    fn new(axis: RovingAxis, chosen: RwSignal<Option<usize>>) -> Self {
        Self::with_disabled(axis, chosen, None)
    }

    /// The page, with the radio at `disabled` unavailable.
    fn with_disabled(
        axis: RovingAxis,
        chosen: RwSignal<Option<usize>>,
        disabled: Option<usize>,
    ) -> Self {
        reset_layout_runtime();
        clear();
        let row = signal(None::<NodeId>);
        let group = RovingGroup::new(axis, move || row.get());
        Self::of(&group, row, Some(chosen), disabled)
    }

    /// The page, its row of three items joining `group` drawn in the box `row` names, the item chosen read from and written to `chosen` where there is one, and the one at `disabled` unavailable.
    fn of(
        group: &RovingGroup,
        row: RwSignal<Option<NodeId>>,
        chosen: Option<RwSignal<Option<usize>>>,
        disabled: Option<usize>,
    ) -> Self {
        let items: Vec<StyledContainer> = (0..3)
            .map(|at| {
                let held = signal(None);
                let member = group.claim(
                    held,
                    move || chosen.is_some_and(|chosen| chosen.get() == Some(at)),
                    move || {
                        if let Some(chosen) = chosen {
                            chosen.set(Some(at));
                        }
                    },
                    (),
                );
                let item = control()
                    .stop(Role::Radio)
                    .disabled(move || disabled == Some(at))
                    .roving(group, member);
                held.set(item.focus_id());
                item
            })
            .collect();
        let ids = items.iter().filter_map(StyledContainer::focus_id).collect();
        let before = control().stop(Role::Button);
        let after = control().stop(Role::Button);
        let (before_id, after_id) = (before.focus_id().unwrap(), after.focus_id().unwrap());
        let row_box = Container::new(
            LayoutStyle::row(),
            items.into_iter().map(box_item).collect(),
        )
        .unwrap();
        row.set(Some(row_box.layout_node()));
        let page = Container::new(
            LayoutStyle::new().flex_column(),
            vec![box_item(before), box_item(row_box), box_item(after)],
        )
        .unwrap();
        compute_layout(
            page.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        Self {
            tree: ComponentList::new(page),
            before: before_id,
            items: ids,
            after: after_id,
        }
    }

    fn key(&mut self, key: NamedKey) {
        self.key_with(key, ModifiersState::default());
    }

    fn key_with(&mut self, key: NamedKey, modifiers: ModifiersState) -> EventResult {
        self.tree.on_event(&Event::KeyPressed(
            KeyPress::typed(Key::Named(key)).with_modifiers(modifiers),
        ))
    }

    /// The keys the item `id` keeps from a host, as a document is told them.
    fn kept_by(&self, id: FocusId) -> ConsumedKeys {
        let element = renderer_core::ElementId(crate::focus::node_of(id).unwrap().into());
        self.tree
            .commands()
            .iter()
            .find_map(|command| match command {
                DrawCommand::PushElement { element: drawn } if drawn.id == element => {
                    drawn.semantics.focusable.as_ref().map(|keys| keys.consumes)
                }
                _ => None,
            })
            .expect("the item is a control a document can focus")
    }
}

/// Alt with an arrow goes back or forward through a browser's history, so a group walked by the bare arrows neither walks on it nor keeps it from the host; Shift varies nothing here, and walks as the bare arrow does.
#[test]
fn alt_with_an_arrow_neither_walks_the_group_nor_is_kept_from_the_host() {
    let document = crate::on_a_document();
    let chosen = signal(Some(0));
    let mut page = Page::new(RovingAxis::Horizontal, chosen);
    focus_next();
    focus_next();
    let alt = ModifiersState {
        is_alt: true,
        ..ModifiersState::default()
    };
    let shift = ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    };
    let kept = page.kept_by(page.items[0]);
    for key in [NamedKey::ArrowRight, NamedKey::ArrowLeft, NamedKey::End] {
        assert!(!platform_core::consumes(
            kept,
            &platform_core::KeyPress::typed(Key::Named(key.clone())).with_modifiers(alt),
            platform_core::keyboard_convention()
        ));
        assert_eq!(
            page.key_with(key.clone(), alt),
            EventResult::Ignored,
            "{key:?}"
        );
        assert_eq!((current(), chosen.get()), (Some(page.items[0]), Some(0)));
    }
    assert!(platform_core::consumes(
        kept,
        &platform_core::KeyPress::typed(Key::Named(NamedKey::ArrowRight)).with_modifiers(shift),
        platform_core::keyboard_convention()
    ));
    assert_eq!(
        page.key_with(NamedKey::ArrowRight, shift),
        EventResult::Handled
    );
    assert_eq!((current(), chosen.get()), (Some(page.items[1]), Some(1)));
    drop(document);
    clear();
}

#[test]
fn tab_enters_the_group_once_on_the_chosen_item_and_leaves_it_on_the_next_press() {
    let page = Page::new(RovingAxis::Horizontal, signal(Some(1)));
    focus_next();
    assert_eq!(current(), Some(page.before));
    focus_next();
    assert_eq!(
        current(),
        Some(page.items[1]),
        "Tab lands on the chosen item"
    );
    focus_next();
    assert_eq!(
        current(),
        Some(page.after),
        "and the next Tab leaves the group"
    );
    focus_previous();
    assert_eq!(
        current(),
        Some(page.items[1]),
        "Shift+Tab comes back to the chosen item"
    );
    clear();
}

#[test]
fn with_nothing_chosen_tab_lands_on_the_first_item() {
    let page = Page::new(RovingAxis::Horizontal, signal(None));
    focus_next();
    focus_next();
    assert_eq!(current(), Some(page.items[0]));
    clear();
}

#[test]
fn the_arrows_move_focus_and_choose_the_item_they_reach_wrapping_at_either_end() {
    let chosen = signal(Some(0));
    let mut page = Page::new(RovingAxis::Horizontal, chosen);
    focus_next();
    focus_next();
    page.key(NamedKey::ArrowRight);
    assert_eq!((current(), chosen.get()), (Some(page.items[1]), Some(1)));
    page.key(NamedKey::End);
    assert_eq!((current(), chosen.get()), (Some(page.items[2]), Some(2)));
    page.key(NamedKey::ArrowRight);
    assert_eq!(
        (current(), chosen.get()),
        (Some(page.items[0]), Some(0)),
        "past the last item comes the first"
    );
    page.key(NamedKey::ArrowDown);
    assert_eq!(
        current(),
        Some(page.items[0]),
        "a row is not walked with Down"
    );
    focus_next();
    assert_eq!(
        current(),
        Some(page.after),
        "Tab leaves from the item reached"
    );
    clear();
}

#[test]
fn a_group_on_both_axes_takes_down_as_toward_the_last_item() {
    let chosen = signal(Some(0));
    let mut page = Page::new(RovingAxis::Both, chosen);
    focus_next();
    focus_next();
    page.key(NamedKey::ArrowDown);
    assert_eq!((current(), chosen.get()), (Some(page.items[1]), Some(1)));
    page.key(NamedKey::ArrowUp);
    assert_eq!((current(), chosen.get()), (Some(page.items[0]), Some(0)));
    clear();
}

/// A right-to-left row lays its first item out on the right, so Right walks back toward it.
#[test]
fn right_in_a_right_to_left_surface_moves_to_the_item_laid_out_on_its_right() {
    let chosen = signal(Some(1));
    let mut page = Page::new(RovingAxis::Horizontal, chosen);
    set_direction(Direction::Rtl);
    focus_next();
    focus_next();
    page.key(NamedKey::ArrowRight);
    let reached = (current(), chosen.get());
    page.key(NamedKey::ArrowLeft);
    let back = (current(), chosen.get());
    set_direction(Direction::Ltr);
    assert_eq!(reached, (Some(page.items[0]), Some(0)));
    assert_eq!(back, (Some(page.items[1]), Some(1)));
    clear();
}

/// A press gives focus to the item pressed, chosen or not, and that item is where Tab leaves from.
#[test]
fn an_item_given_focus_is_the_group_s_stop() {
    let page = Page::new(RovingAxis::Horizontal, signal(Some(0)));
    request_from_pointer(page.items[2]);
    assert_eq!(current(), Some(page.items[2]));
    focus_next();
    assert_eq!(current(), Some(page.after));
    focus_previous();
    assert_eq!(
        current(),
        Some(page.items[0]),
        "once focus is outside, the chosen item is the stop again"
    );
    clear();
}

/// What a host walking its own tab order is told: one item of the group is a stop.
#[test]
fn only_the_stop_is_a_tab_stop_to_a_host() {
    let page = Page::new(RovingAxis::Horizontal, signal(Some(2)));
    let stops: Vec<bool> = page
        .items
        .iter()
        .map(|&id| focusable_of(id, Role::Radio, None).tab_stop)
        .collect();
    assert_eq!(stops, [false, false, true]);
    clear();
}

/// A group goes over its items to say which is its stop, so an item asked about at each of the others' turns would make a month of days cost its square.
#[test]
fn each_item_is_asked_whether_it_is_chosen_once_however_many_ask_for_the_stop() {
    const ITEMS: usize = 12;
    reset_layout_runtime();
    clear();
    let document = crate::on_a_document();
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let row = signal(None::<NodeId>);
    let group = RovingGroup::new(RovingAxis::Horizontal, move || row.get());
    let items: Vec<StyledContainer> = (0..ITEMS)
        .map(|_| {
            let held = signal(None);
            let asked = asked.clone();
            let chosen = move || {
                asked.set(asked.get() + 1);
                false
            };
            let member = group.claim(held, chosen, || {}, ());
            let item = control().stop(Role::Radio).roving(&group, member);
            held.set(item.focus_id());
            item
        })
        .collect();
    let ids: Vec<FocusId> = items.iter().filter_map(StyledContainer::focus_id).collect();
    let page = Container::new(
        LayoutStyle::row(),
        items.into_iter().map(box_item).collect(),
    )
    .unwrap();
    row.set(Some(page.layout_node()));
    let tree = ComponentList::new(page);

    asked.set(0);
    let stops: Vec<FocusId> = tab_order().into_iter().map(|stop| stop.id).collect();
    assert_eq!(stops, ids[..1]);
    assert!(asked.get() <= ITEMS, "Tab asked {} times", asked.get());

    crate::focus::request(ids[5]);
    tree.commands();
    asked.set(0);
    crate::focus::release(ids[5]);
    tree.commands();
    assert!(
        asked.get() <= ITEMS,
        "a host was told by {} asks",
        asked.get()
    );
    drop(document);
    clear();
}

/// A member whose control is built again, as a tooltip may build what it wraps, is walked to that control once it writes its focus id where the member reads it.
#[test]
fn a_member_built_again_is_its_new_control() {
    reset_layout_runtime();
    clear();
    let row = signal(None::<NodeId>);
    let group = RovingGroup::new(RovingAxis::Horizontal, move || row.get());
    let (held, other) = (signal(None), signal(None));
    let member = group.claim(held, || true, || {}, ());
    let first = control().stop(Role::Radio).roving(&group, member);
    held.set(first.focus_id());
    let again = control().stop(Role::Radio).roving(&group, member);
    held.set(again.focus_id());
    drop(first);
    let next = group.claim(other, || false, || {}, ());
    let second = control().stop(Role::Radio).roving(&group, next);
    other.set(second.focus_id());
    let ids = [again.focus_id(), second.focus_id()];
    let page = Container::new(LayoutStyle::row(), vec![box_item(again), box_item(second)]).unwrap();
    row.set(Some(page.layout_node()));
    focus_next();
    assert_eq!(current(), ids[0]);
    clear();
}

#[test]
fn a_disabled_item_is_passed_over_by_the_arrows_and_by_tab() {
    let chosen = signal(Some(1));
    let mut page = Page::with_disabled(RovingAxis::Horizontal, chosen, Some(1));
    focus_next();
    focus_next();
    assert_eq!(
        current(),
        Some(page.items[0]),
        "a disabled chosen item leaves Tab to the first in reach"
    );
    page.key(NamedKey::ArrowRight);
    assert_eq!((current(), chosen.get()), (Some(page.items[2]), Some(2)));
    page.key(NamedKey::ArrowLeft);
    assert_eq!((current(), chosen.get()), (Some(page.items[0]), Some(0)));
    clear();
}

#[test]
fn items_that_each_stay_a_stop_are_walked_by_tab_and_by_the_arrows_alike() {
    reset_layout_runtime();
    clear();
    let row = signal(None::<NodeId>);
    let group = RovingGroup::each_a_stop(RovingAxis::Horizontal, move || row.get());
    let mut page = Page::of(&group, row, None, Some(1));
    focus_next();
    focus_next();
    assert_eq!(current(), Some(page.items[0]));
    focus_next();
    assert_eq!(
        current(),
        Some(page.items[2]),
        "Tab goes on to the next item in reach"
    );
    page.key(NamedKey::ArrowRight);
    assert_eq!(
        current(),
        Some(page.items[0]),
        "past the last item comes the first"
    );
    page.key(NamedKey::End);
    assert_eq!(current(), Some(page.items[2]));
    focus_next();
    assert_eq!(current(), Some(page.after));
    clear();
}

/// A grid of the values `0..6` drawn as two rows of three, stepped a value along a row and three down a column, past which `step` answers nothing; and the item the keys reach chosen into `chosen`.
struct Grid {
    tree: ComponentList,
    group: RovingGroup<usize>,
    chosen: RwSignal<usize>,
    items: Vec<FocusId>,
}

impl Grid {
    fn new() -> Self {
        reset_layout_runtime();
        clear();
        let chosen = signal(0);
        let rows = signal(None::<NodeId>);
        let group = RovingGroup::grid(
            |at: &usize, step| match step {
                GridStep::Forward => Some(at + 1),
                GridStep::Backward => at.checked_sub(1),
                GridStep::Down => Some(at + 3),
                GridStep::Up => at.checked_sub(3),
                GridStep::RowStart => Some(at - at % 3),
                GridStep::RowEnd => Some(at - at % 3 + 2),
                GridStep::PageForward => Some(at + 6),
                GridStep::PageBackward | GridStep::FarForward | GridStep::FarBackward => None,
            },
            move || rows.get(),
        );
        let items: Vec<StyledContainer> = (0..6).map(|at| Self::item(&group, chosen, at)).collect();
        let ids = items.iter().filter_map(StyledContainer::focus_id).collect();
        let grid = Container::new(
            LayoutStyle::row().wrap().width(120.0),
            items.into_iter().map(box_item).collect(),
        )
        .unwrap();
        rows.set(Some(grid.layout_node()));
        compute_layout(
            grid.layout_node(),
            AvailableSpace::Definite(400.0),
            AvailableSpace::Definite(400.0),
        )
        .unwrap();
        Self {
            tree: ComponentList::new(grid),
            group,
            chosen,
            items: ids,
        }
    }

    /// The item holding `at`, joining `group` and choosing into `chosen`.
    fn item(group: &RovingGroup<usize>, chosen: RwSignal<usize>, at: usize) -> StyledContainer {
        let held = signal(None);
        let member = group.claim(held, move || chosen.get() == at, move || chosen.set(at), at);
        let item = control().stop(Role::GridCell).roving(group, member);
        held.set(item.focus_id());
        item
    }

    fn key(&mut self, key: NamedKey) -> EventResult {
        self.key_with(key, ModifiersState::default())
    }

    fn key_with(&mut self, key: NamedKey, modifiers: ModifiersState) -> EventResult {
        self.tree.on_event(&Event::KeyPressed(
            KeyPress::typed(Key::Named(key)).with_modifiers(modifiers),
        ))
    }

    fn at(&self) -> (Option<FocusId>, usize) {
        (current(), self.chosen.get())
    }
}

/// Left and Right step along a row, Up and Down along a column, Home and End to either end of the row, each choosing what it reaches.
#[test]
fn a_grid_s_arrows_step_along_rows_and_columns() {
    let mut grid = Grid::new();
    focus_next();
    assert_eq!(grid.at(), (Some(grid.items[0]), 0));
    grid.key(NamedKey::ArrowRight);
    assert_eq!(grid.at(), (Some(grid.items[1]), 1));
    grid.key(NamedKey::ArrowDown);
    assert_eq!(grid.at(), (Some(grid.items[4]), 4));
    grid.key(NamedKey::End);
    assert_eq!(grid.at(), (Some(grid.items[5]), 5));
    grid.key(NamedKey::Home);
    assert_eq!(grid.at(), (Some(grid.items[3]), 3));
    grid.key(NamedKey::ArrowUp);
    assert_eq!(grid.at(), (Some(grid.items[0]), 0));
    clear();
}

/// In a right-to-left surface the row runs from the right, so Left steps forward.
#[test]
fn left_steps_forward_in_a_right_to_left_grid() {
    let mut grid = Grid::new();
    set_direction(Direction::Rtl);
    focus_next();
    grid.key(NamedKey::ArrowLeft);
    let reached = grid.at();
    set_direction(Direction::Ltr);
    assert_eq!(reached, (Some(grid.items[1]), 1));
    clear();
}

/// A step with nothing to reach keeps the key, leaving focus where it was.
#[test]
fn a_step_past_the_grid_s_edge_keeps_the_key_and_focus() {
    let mut grid = Grid::new();
    focus_next();
    assert_eq!(grid.key(NamedKey::ArrowUp), EventResult::Handled);
    assert_eq!(grid.at(), (Some(grid.items[0]), 0));
    clear();
}

/// A step to what no drawn item holds, as a calendar turning to the next month, reaches the item holding it as that item is built.
#[test]
fn a_step_to_an_item_not_drawn_yet_reaches_it_once_built() {
    let mut grid = Grid::new();
    focus_next();
    grid.key(NamedKey::PageDown);
    assert_eq!(grid.at(), (Some(grid.items[0]), 0), "nothing holds 6 yet");
    let later = Grid::item(&grid.group, grid.chosen, 6);
    assert_eq!(grid.at(), (later.focus_id(), 6));
    clear();
}

/// Shift with Page Down is the longer step, and a grid keeps the paging keys from a host.
#[test]
fn a_grid_keeps_the_paging_keys_and_steps_further_with_shift() {
    let mut grid = Grid::new();
    focus_next();
    let shift = ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    };
    assert_eq!(
        grid.key_with(NamedKey::PageDown, shift),
        EventResult::Handled,
        "kept, though this grid answers nothing for it"
    );
    assert_eq!(grid.at(), (Some(grid.items[0]), 0));
    assert!(focus::consumes(grid.items[0], ConsumedKeys::PAGING));
    clear();
}

/// A grid asked to reach what no drawn item holds reaches the item holding it once that item is built, as a calendar does a day of a month picked from a list.
#[test]
fn a_grid_asked_to_reach_an_item_not_drawn_yet_reaches_it_once_built() {
    let grid = Grid::new();
    grid.group.reach(4);
    assert_eq!(
        grid.at(),
        (Some(grid.items[4]), 4),
        "a drawn item is reached at once"
    );
    grid.group.reach(9);
    let later = Grid::item(&grid.group, grid.chosen, 9);
    assert_eq!(grid.at(), (later.focus_id(), 9));
    clear();
}
