//! [`ItemCursor`]: a cursor a box walks over the controls it holds while it keeps the keyboard itself, one stop in the tab order however many items it has, as a toolbar's items are walked.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use i18n_core::Direction;
use layout_core::NodeId;
use platform_core::{Axis, ConsumedKeys, Key, NamedKey};
use reactive_core::{RwSignal, effect, signal, untrack};
use renderer_core::RectStyle;
use services_core::{AsMembership, Provided};

use crate::context::peek_direction;
use crate::focus::{self, FocusId};
use crate::inherit::use_direction_at;
use crate::layout_item::LayoutItem;
use crate::members::{MemberId, Members};
use crate::styled_container::StyledContainer;

/// The cursor a box walks over its items while it keeps the keyboard, which a box takes with [`StyledContainer::walks`] and its items join as members ([`Children::build_with_membership`](crate::Children::build_with_membership), `member_of:` in a view).
///
/// The box is the focus stop and the items are what the cursor rests on: each item draws the cursor where it rests and is reached through it ([`StyledContainer::presented`]), so the tab order holds one entry however many items there are. The arrows of the cursor's axis walk the items in the order they are drawn, past those hidden or disabled, wrapping at either end; Home and End jump to the first and the last; all of these pressed alone or with Shift, so with Ctrl, Alt or Meta held they stay the host's and the app's shortcuts'; Enter presses the item under the cursor, and Space one whose role keeps it, so a link is followed on Enter alone.
#[derive(Clone)]
pub struct ItemCursor(Rc<State>);

impl Provided for ItemCursor {
    type Kind = AsMembership;
}

struct State {
    axis: Axis,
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
    keys: Rc<RefCell<Option<ItemKeys>>>,
    /// The box of an item that holds the keyboard itself once entered.
    entered: Option<RwSignal<Option<NodeId>>>,
}

/// The keys an item answers of its own while the cursor rests on it.
#[derive(Clone)]
struct ItemKeys {
    answer: Rc<dyn Fn(&Key) -> bool>,
    keeps: Rc<dyn Fn() -> ConsumedKeys>,
}

impl ItemCursor {
    /// A cursor walked by the arrows along `axis`, with no items yet.
    pub fn new(axis: Axis) -> Self {
        let node = signal(None);
        Self(Rc::new(State {
            axis,
            items: Members::new(move || node.get()),
            cursor: signal(None),
            focused: signal(false),
            focus_id: Cell::new(None),
            node,
        }))
    }

    /// The axis the items run along, whose arrows walk them.
    pub fn axis(&self) -> Axis {
        self.0.axis
    }

    /// Makes the item being built the control whose focus id is written into `focus_id`, available while `enabled` reads true: a reader is pointed at it while the cursor rests on it, the control draws the cursor as its own focus ring while it shows there ([`focus::show_cursor_on`]), and the walking box's keys press it through its own activation, so a link is followed as a tap on it follows it. A control the item builds again writes its new id there. The item leaves when the owner it was claimed under is cleaned up.
    pub fn claim(
        &self,
        enabled: impl Fn() -> bool + 'static,
        focus_id: RwSignal<Option<FocusId>>,
    ) -> MemberId {
        let member = self.0.items.claim(
            focus_id,
            Item {
                enabled: Rc::new(enabled),
                focus_id,
                keys: Rc::default(),
                entered: None,
            },
        );
        self.draw_cursor_on(focus_id, member);
        member
    }

    /// Makes the item being built a control that keeps the keyboard for keys of its own, a field typed into or a select, held in the box `around` names: the cursor rests on it as on any item, and Enter hands it the keyboard, opening what it opens, as a press on it does. While the keyboard is inside, the keys the control leaves that would walk the cursor walk it on from there, and Escape hands the keyboard back to the walking box ([`focus::mark_entered`]). `enabled` and `focus_id` are as [`claim`](Self::claim) says.
    pub fn claim_entered(
        &self,
        enabled: impl Fn() -> bool + 'static,
        focus_id: RwSignal<Option<FocusId>>,
        around: RwSignal<Option<NodeId>>,
    ) -> MemberId {
        let member = self.0.items.claim(
            focus_id,
            Item {
                enabled: Rc::new(enabled),
                focus_id,
                keys: Rc::default(),
                entered: Some(around),
            },
        );
        self.draw_cursor_on(focus_id, member);
        let cursor = self.clone();
        effect(move || {
            let Some(node) = around.get() else { return };
            let leave = cursor.clone();
            focus::keep_entered(node, move || leave.reach(member));
            reactive_core::on_cleanup(move || focus::unmark_entered(node));
            let arrived = cursor.clone();
            effect(move || {
                if focus::holds_focus_within(node) {
                    arrived.0.cursor.set_if_changed(Some(member));
                }
            });
        });
        member
    }

    fn draw_cursor_on(&self, control: RwSignal<Option<FocusId>>, member: MemberId) {
        let cursor = self.clone();
        focus::show_cursor_on(control, move || cursor.shows_cursor_at(member));
    }

    /// Lets `item` answer the keys `keeps` reads while the cursor rests on it, through `answer`, after the cursor's own keys: a button that opens a menu opens it on the downward arrow along a bar walked across, as it does where it holds focus of its own. `answer` says whether it took the key.
    pub fn hears(
        &self,
        item: MemberId,
        answer: impl Fn(&Key) -> bool + 'static,
        keeps: impl Fn() -> ConsumedKeys + 'static,
    ) {
        if let Some(claimed) = self.0.items.get(item) {
            claimed.keys.replace(Some(ItemKeys {
                answer: Rc::new(answer),
                keeps: Rc::new(keeps),
            }));
        }
    }

    /// The item whose control holds the focus id `control`, while it is one of the cursor's.
    pub fn item_of(&self, control: FocusId) -> Option<MemberId> {
        self.0.items.holding(control)
    }

    /// Whether `item` draws the cursor now: it rests there, the walking box holds the keyboard, and the keyboard brought it.
    fn shows_cursor_at(&self, item: MemberId) -> bool {
        self.0.focused.get()
            && self.resolved_cursor() == Some(item)
            && self.0.focus_id.get().is_some_and(focus::is_focus_visible)
    }

    /// Whether the cursor shows on a control at or inside `node`: it rests on that control, the walking box holds the keyboard, and the keyboard brought it. Reactive: what a hint around an item shows for, as it shows for a control holding focus.
    pub fn shows_cursor_within(&self, node: NodeId) -> bool {
        self.0.focused.get()
            && self.0.focus_id.get().is_some_and(focus::is_focus_visible)
            && self
                .cursor_item()
                .is_some_and(|item| focus::controls_within(node).contains(&item))
    }

    /// Puts the cursor on `item` for a press on it, bringing the keyboard to the walking box without a ring.
    pub fn select(&self, item: MemberId) {
        self.move_cursor(item, focus::request_from_pointer);
    }

    /// Puts the cursor on `item` and the keyboard on the walking box, as a reader moving to that item asks.
    pub fn reach(&self, item: MemberId) {
        self.move_cursor(item, focus::request);
    }

    fn move_cursor(&self, item: MemberId, request: fn(FocusId)) {
        // An item hands the keyboard back as it goes, and the bar may have gone with it.
        if !self.0.cursor.is_alive() {
            return;
        }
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
            .map_or(ConsumedKeys::ENTER, focus::keys_pressing)
    }

    fn press(&self, key: ConsumedKeys) -> bool {
        let entered = self
            .resolved_cursor()
            .and_then(|at| self.0.items.get(at)?.entered)
            .and_then(|around| around.peek());
        let Some(control) = self
            .cursor_item()
            .filter(|&id| focus::keys_pressing(id).contains(key))
        else {
            return false;
        };
        let handed = entered.is_some_and(focus::enter);
        focus::press_with_key(control, key) || handed
    }

    /// Walks on from the item the keyboard has entered, for a key the control holding it left: `false` where the keyboard is in none, the control keeps the key or shows what it opens, or the key walks nothing.
    fn on_key_left(&self, key: &Key) -> bool {
        let Some(control) = untrack(focus::current) else {
            return false;
        };
        let entered = self.0.items.drawn().into_iter().find(|&item| {
            self.0
                .items
                .get(item)
                .and_then(|item| item.entered?.peek())
                .is_some_and(focus::holds_within)
        });
        let Some(item) = entered else { return false };
        let walks = match key {
            Key::Named(named) => named_keys(self.0.axis).contains(named),
            Key::Char(_) => false,
        };
        if !walks
            || untrack(|| focus::expanded_state(control)) == Some(true)
            || !crate::keyboard::modifiers().is_plain()
        {
            return false;
        }
        self.reach(item);
        self.walk_key(key)
    }

    /// What the item under the cursor answers of its own, where it said ([`hears`](Self::hears)).
    fn cursor_keys(&self) -> Option<ItemKeys> {
        let at = self.resolved_cursor()?;
        self.0.items.get(at)?.keys.borrow().clone()
    }

    fn kept_keys(&self) -> ConsumedKeys {
        let own = self
            .cursor_keys()
            .map_or(ConsumedKeys::EMPTY, |keys| (keys.keeps)());
        own.with(self.pressing_keys())
    }

    fn on_key(&self, key: &Key) -> bool {
        self.walk_key(key) || self.cursor_keys().is_some_and(|keys| (keys.answer)(key))
    }

    fn walk_key(&self, key: &Key) -> bool {
        let direction = self
            .0
            .node
            .peek()
            .map_or_else(peek_direction, use_direction_at);
        let (back, forward) = match (self.0.axis, direction) {
            (Axis::Vertical, _) => (NamedKey::ArrowUp, NamedKey::ArrowDown),
            (Axis::Horizontal, Direction::Rtl) => (NamedKey::ArrowRight, NamedKey::ArrowLeft),
            (Axis::Horizontal, _) => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
        };
        let Key::Named(named) = key else { return false };
        let plain = crate::keyboard::modifiers().is_plain();
        match named {
            NamedKey::Enter => self.press(ConsumedKeys::ENTER),
            NamedKey::Space => self.press(ConsumedKeys::SPACE),
            _ if !plain => false,
            named if *named == forward => self.step(1),
            named if *named == back => self.step(-1),
            NamedKey::Home => self.move_to(self.reachable().first().copied()),
            NamedKey::End => self.move_to(self.reachable().last().copied()),
            _ => false,
        }
    }
}

/// The keys that walk a cursor along `axis`, whichever way each goes.
fn named_keys(axis: Axis) -> [NamedKey; 4] {
    match axis {
        Axis::Vertical => [
            NamedKey::ArrowUp,
            NamedKey::ArrowDown,
            NamedKey::Home,
            NamedKey::End,
        ],
        Axis::Horizontal => [
            NamedKey::ArrowLeft,
            NamedKey::ArrowRight,
            NamedKey::Home,
            NamedKey::End,
        ],
    }
}

impl StyledContainer {
    /// Makes this control, which keeps the keyboard, walk `cursor` over the items it holds: the arrows of the cursor's axis, Home, End, Enter and Space go to the cursor, the keys an item [hears](ItemCursor::hears) go to the item under it after those, a reader is pointed at the item it rests on, and the box draws no ring of its own, its items drawing the cursor. A key left by an item [holding the keyboard](ItemCursor::claim_entered) walks the cursor on from it. Written before or after the box is made a control alike.
    pub fn walks(self, cursor: ItemCursor) -> Self {
        let keys = match cursor.0.axis {
            Axis::Vertical => ConsumedKeys::VERTICAL_ARROWS,
            Axis::Horizontal => ConsumedKeys::HORIZONTAL_ARROWS,
        }
        .with(ConsumedKeys::EDGES);
        cursor.0.node.set(Some(self.layout_node()));
        let left_cursor = cursor.clone();
        let (keys_cursor, key_cursor, focus_cursor, read_cursor, known_cursor) = (
            cursor.clone(),
            cursor.clone(),
            cursor.clone(),
            cursor.clone(),
            cursor.clone(),
        );
        self.oriented(cursor.0.axis)
            .focus_style(|_| RectStyle::default())
            .consumes_keys(move || keys.with(keys_cursor.kept_keys()))
            .active_descendant(move || read_cursor.cursor_item())
            .on_key(move |key| key_cursor.on_key(key))
            .on_key_left(move |key| left_cursor.on_key_left(key))
            .on_focus(move |focused| {
                if focused {
                    focus_cursor.0.focus_id.set(focus::current());
                }
                focus_cursor.0.focused.set(focused);
            })
            // Known from the start, so a press before the box was ever focused asks for focus as a press, which shows no ring.
            .once_registered(move |id| known_cursor.0.focus_id.set(Some(id)))
    }
}
