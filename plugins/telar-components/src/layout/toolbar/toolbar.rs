//! [`toolbar`]: a row of controls that is one stop in the tab order, with the arrow keys moving between its items.

use std::cell::Cell;
use std::rc::Rc;

use telar::{
    Accessible, AlignItems, Axis, Children, ConsumedKeys, Direction, Key, LayoutError, LayoutItem,
    LayoutStyle, Membership, NamedKey, NodeId, Props, Reactive, RectStyle, RwSignal,
    StyledContainer, box_item, current_direction,
    focus::{self, FocusId, Role},
    signal,
};

use crate::shared;
use crate::shared::members::{MemberId, Members};
use telar::ControlSize;

/// What an item needs from the toolbar it is a member of, and what the toolbar learns from its items.
///
/// The toolbar is the focus stop and the items are what its cursor rests on: the cursor is drawn by the item and moved by the toolbar's keys, so the tab order holds one entry however many items there are. The keys walk the items in the order they are drawn, past those that are hidden or disabled.
#[derive(Clone)]
pub(crate) struct ToolbarContext(Rc<State>);

impl Membership for ToolbarContext {}

struct State {
    items: Members<Item>,
    cursor: RwSignal<Option<MemberId>>,
    focused: RwSignal<bool>,
    focus_id: Cell<Option<FocusId>>,
    node: RwSignal<Option<NodeId>>,
}

#[derive(Clone)]
struct Item {
    enabled: Rc<dyn Fn() -> bool>,
    focus_id: RwSignal<Option<FocusId>>,
}

/// The activation keys that press `item`: Enter presses every item, and Space only one whose role keeps it, so a link is followed on Enter alone.
fn keys_pressing(item: FocusId) -> ConsumedKeys {
    match focus::keeps(item, ConsumedKeys::SPACE) {
        true => ConsumedKeys::ACTIVATION,
        false => ConsumedKeys::ENTER,
    }
}

impl ToolbarContext {
    pub(crate) fn new() -> Self {
        let node = signal(None);
        Self(Rc::new(State {
            items: Members::new(move || node.get()),
            cursor: signal(None),
            focused: signal(false),
            focus_id: Cell::new(None),
            node,
        }))
    }

    /// Makes the item being built the presented control whose focus id is written into `focus_id`, available while `enabled` reads true: a reader is pointed at it while the cursor rests on it, and the toolbar's keys press it through its own activation, so a link is followed as a tap on it follows it. A control the item builds again writes its new id there. The item leaves the toolbar when the owner it was claimed under is cleaned up.
    pub(crate) fn claim(
        &self,
        enabled: impl Fn() -> bool + 'static,
        focus_id: RwSignal<Option<FocusId>>,
    ) -> MemberId {
        self.0.items.claim(
            focus_id,
            Item {
                enabled: Rc::new(enabled),
                focus_id,
            },
        )
    }

    pub(crate) fn shows_cursor_at(&self, item: MemberId) -> bool {
        self.0.focused.get()
            && self.resolved_cursor() == Some(item)
            && self.0.focus_id.get().is_some_and(focus::is_focus_visible)
    }

    /// Puts the cursor on `item` for a press on it, bringing the keyboard to the toolbar without a ring.
    pub(crate) fn select(&self, item: MemberId) {
        self.move_cursor(item, focus::request_from_pointer);
    }

    /// Puts the cursor on `item` and the keyboard on the toolbar, as a reader moving to that item asks.
    pub(crate) fn reach(&self, item: MemberId) {
        self.move_cursor(item, focus::request);
    }

    fn move_cursor(&self, item: MemberId, request: fn(FocusId)) {
        self.0.cursor.set(Some(item));
        if self.0.focused.peek() {
            return;
        }
        if let Some(id) = self.0.focus_id.get() {
            request(id);
        }
    }

    fn enabled(&self, item: MemberId) -> bool {
        self.0.items.get(item).is_some_and(|item| (item.enabled)())
    }

    /// The items the keys can rest on, in the order they are drawn.
    fn reachable(&self) -> Vec<MemberId> {
        self.0
            .items
            .drawn()
            .into_iter()
            .filter(|&item| self.enabled(item))
            .collect()
    }

    fn cursor_item(&self) -> Option<FocusId> {
        let at = self.resolved_cursor()?;
        self.0.items.get(at)?.focus_id.get()
    }

    /// The item the cursor rests on: the one it was put on while the keys can still reach it, otherwise the first they can.
    fn resolved_cursor(&self) -> Option<MemberId> {
        let reachable = self.reachable();
        self.0
            .cursor
            .get()
            .filter(|cursor| reachable.contains(cursor))
            .or_else(|| reachable.first().copied())
    }

    fn move_to(&self, item: Option<MemberId>) -> bool {
        let Some(item) = item else { return false };
        self.0.cursor.set(Some(item));
        true
    }

    fn step(&self, direction: isize) -> bool {
        let reachable = self.reachable();
        let from = self
            .resolved_cursor()
            .and_then(|cursor| reachable.iter().position(|&item| item == cursor));
        let Some(from) = from else { return false };
        let target = (from as isize + direction).rem_euclid(reachable.len() as isize) as usize;
        target != from && self.move_to(Some(reachable[target]))
    }

    fn pressing_keys(&self) -> ConsumedKeys {
        self.cursor_item()
            .map_or(ConsumedKeys::ENTER, keys_pressing)
    }

    fn press(&self, key: ConsumedKeys) -> bool {
        let Some(id) = self.cursor_item() else {
            return false;
        };
        keys_pressing(id).contains(key) && focus::perform(id, focus::AccessAction::Activate)
    }

    fn on_key(&self, key: &Key, orientation: Axis) -> bool {
        let (back, forward) = match (orientation, current_direction()) {
            (Axis::Vertical, _) => (NamedKey::ArrowUp, NamedKey::ArrowDown),
            (Axis::Horizontal, Direction::Rtl) => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
            (Axis::Horizontal, _) => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
        };
        let Key::Named(named) = key else { return false };
        match named {
            named if *named == forward => self.step(1),
            named if *named == back => self.step(-1),
            NamedKey::Home => self.move_to(self.reachable().first().copied()),
            NamedKey::End => self.move_to(self.reachable().last().copied()),
            NamedKey::Enter => self.press(ConsumedKeys::ENTER),
            NamedKey::Space => self.press(ConsumedKeys::SPACE),
            _ => false,
        }
    }
}

/// A group of buttons laid out along one axis.
#[derive(Props)]
pub struct ToolbarProps {
    /// What the toolbar is for, for a screen reader: "Formatting", "Canvas".
    #[props(into, default)]
    pub label: Reactive<String>,
    /// The way the items run: side by side from the inline start, the left and right arrows moving between them (`horizontal`, the default), or one under the other, the up and down arrows moving between them (`vertical`).
    #[props(default = Axis::Horizontal)]
    pub orientation: Axis,
    /// The items, laid out along the toolbar.
    #[props(default)]
    pub children: Children,
}

/// One tab stop for all its items: Tab enters and leaves, the arrows walk the items, Home and End jump to the first and last, Enter and Space press the current one, and Enter alone follows one that is a link.
///
/// Every [`button`](crate::button) inside it is one of its items, whether drawn as words or as an icon, and one with a `to` is announced as a link; a button in a menu or a popover opened from one of them is not. The arrows walk the items in the order they are drawn, one an `if` adds in the middle included, and skip one that is disabled or hidden.
pub fn toolbar(props: ToolbarProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ToolbarProps {
        label,
        orientation,
        children,
    } = props;
    let context = ToolbarContext::new();
    let items = children.build_with_membership(context.clone())?;
    let layout = move || {
        LayoutStyle::new()
            .flex_axis(orientation)
            .gap(shared::gap_xs(ControlSize::Regular))
            .align_items(AlignItems::CENTER)
    };
    let bar = context
        .stop(Role::Toolbar, orientation, layout, items)?
        .a11y_label(move || label.get());
    Ok(box_item(bar))
}

impl ToolbarContext {
    /// The one focus stop of `role` holding `items`, built as members of this context, laid out as `layout` says: the arrows of `orientation`, Home and End walk them, and Enter and Space press the one the cursor rests on.
    pub(crate) fn stop(
        &self,
        role: Role,
        orientation: Axis,
        layout: impl Fn() -> LayoutStyle + 'static,
        items: Vec<Box<dyn LayoutItem>>,
    ) -> Result<StyledContainer, LayoutError> {
        let context = self;
        let keys = match orientation {
            Axis::Vertical => ConsumedKeys::VERTICAL_ARROWS,
            Axis::Horizontal => ConsumedKeys::HORIZONTAL_ARROWS,
        }
        .with(ConsumedKeys::EDGES);

        let keys_context = context.clone();
        let on_key_context = context.clone();
        let on_focus_context = context.clone();
        let cursor_context = context.clone();
        let bar = StyledContainer::new(layout(), |_| RectStyle::default(), items)?
            .styled_by(layout)
            .control(role)
            .oriented(orientation)
            .focus_style(|_| RectStyle::default())
            .consumes_keys(move || keys.with(keys_context.pressing_keys()))
            .active_descendant(move || cursor_context.cursor_item())
            .on_focused_key(move |key| on_key_context.on_key(key, orientation))
            .on_focus(move |focused| {
                if focused {
                    on_focus_context.0.focus_id.set(focus::current());
                }
                on_focus_context.0.focused.set(focused);
            });
        // Known from the start, so a press before the stop was ever focused asks for focus as a press, which shows no ring.
        context.0.focus_id.set(bar.focus_id());
        context.0.node.set(Some(bar.layout_node()));
        Ok(bar)
    }
}

#[cfg(test)]
#[path = "toolbar.test.rs"]
mod tests;
