//! What a [`menubar`](crate::menubar) shares with the menus of its bar ([`MenubarContext`]).

use std::rc::Rc;

use telar::focus::{self, FocusId};
use telar::{
    Axis, ItemCursor, MemberId, Members, Membership, NodeId, OwnerCell, RwSignal, untrack,
};

use crate::shared::hover::HoverGroup;

/// One menu of a bar, as the bar reads it back.
pub(crate) struct BarMenu {
    /// Whether the menu shows.
    pub(crate) open: RwSignal<bool>,
    /// Whether the menu opens with the cursor on its first row, as one opened from the keyboard does: taken as it opens.
    pub(crate) seed: OwnerCell<bool>,
    /// The control in the menu's trigger once it is built, which is the bar's item.
    pub(crate) trigger: RwSignal<Option<FocusId>>,
}

struct Bar {
    node: Rc<dyn Fn() -> Option<NodeId>>,
    cursor: ItemCursor,
    menus: Members<Rc<BarMenu>>,
    hover: Rc<HoverGroup>,
}

/// The membership a [`menubar`](crate::menubar) gives the menus it holds: each one's trigger is an item of the bar's cursor, one shows at a time, and the pointer and the arrows move from one to the next.
#[derive(Clone, Membership)]
pub(crate) struct MenubarContext(Rc<Bar>);

impl MenubarContext {
    /// A bar walked along `axis`, whose menus are those drawn inside the box `node` reads.
    pub(crate) fn new(axis: Axis, node: impl Fn() -> Option<NodeId> + 'static) -> Self {
        let node: Rc<dyn Fn() -> Option<NodeId>> = Rc::new(node);
        let group = node.clone();
        Self(Rc::new(Bar {
            node,
            cursor: ItemCursor::new(axis),
            menus: Members::new(move || group()),
            hover: HoverGroup::inside_open(),
        }))
    }

    /// The cursor the bar walks over its menus' triggers.
    pub(crate) fn cursor(&self) -> ItemCursor {
        self.0.cursor
    }

    /// The triggers' hovers, the neighbors of something already open: the pointer means each the moment it reaches it, unless it is on its way into the menu another opened.
    pub(crate) fn hover(&self) -> Rc<HoverGroup> {
        self.0.hover.clone()
    }

    /// Whether the keyboard is on the bar itself, its cursor on one of its items, read reactively.
    pub(crate) fn holds_keyboard(&self) -> bool {
        (self.0.node)().is_some_and(focus::holds_focus_within)
    }

    /// Makes `menu` one of the bar's, given up when the owner it joined under is cleaned up.
    pub(crate) fn join(&self, menu: Rc<BarMenu>) -> MemberId {
        self.0.menus.claim(menu.trigger, menu)
    }

    /// Whether a menu of the bar other than `menu` shows now, read without subscribing.
    pub(crate) fn other_open(&self, menu: MemberId) -> bool {
        untrack(|| {
            self.0
                .menus
                .drawn()
                .into_iter()
                .filter(|other| *other != menu)
                .filter_map(|other| self.0.menus.get(other))
                .any(|other| other.open.peek())
        })
    }

    /// `menu` opened, however it was opened: every other menu of the bar shuts.
    pub(crate) fn opened(&self, menu: MemberId) {
        let drawn = untrack(|| self.0.menus.drawn());
        for other in drawn.into_iter().filter(|other| *other != menu) {
            if let Some(other) = self.0.menus.get(other)
                && other.open.peek()
            {
                other.open.set(false);
            }
        }
    }

    /// Opens `menu` in place of the one showing, the bar's cursor moving onto its trigger first, so the keyboard goes back there as it shuts: from the keyboard with the cursor on its first row, from the pointer with no row marked.
    pub(crate) fn open(&self, menu: MemberId, from_keyboard: bool) {
        let Some(entry) = self.0.menus.get(menu) else {
            return;
        };
        if let Some(item) = entry
            .trigger
            .peek()
            .and_then(|id| self.0.cursor.item_of(id))
        {
            match from_keyboard {
                true => self.0.cursor.reach(item),
                false => self.0.cursor.select(item),
            }
        }
        entry.seed.update(|seed| *seed = from_keyboard);
        entry.open.set(true);
    }

    /// Opens the menu beside `menu` from the keyboard, the next one along the bar when `forward`, the one before otherwise, wrapping at either end and passing over a disabled one: answers whether there was one.
    pub(crate) fn across(&self, menu: MemberId, forward: bool) -> bool {
        let drawn = untrack(|| self.0.menus.drawn());
        let Some(at) = drawn.iter().position(|drawn| *drawn == menu) else {
            return false;
        };
        let count = drawn.len();
        let next = (1..count)
            .map(|step| match forward {
                true => drawn[(at + step) % count],
                false => drawn[(at + count - step) % count],
            })
            .find(|other| self.enabled(*other));
        match next {
            Some(next) => {
                self.open(next, true);
                true
            }
            None => false,
        }
    }

    /// Brings the keyboard to the bar, the cursor on its first menu that is not disabled, shutting the menu that shows: what F10 does. Answers whether the bar has such a menu.
    pub(crate) fn enter(&self) -> bool {
        let drawn = untrack(|| self.0.menus.drawn());
        for menu in drawn.iter().filter_map(|menu| self.0.menus.get(*menu)) {
            if menu.open.peek() {
                menu.open.set(false);
            }
        }
        let first = drawn
            .into_iter()
            .find(|menu| self.enabled(*menu))
            .and_then(|menu| self.0.menus.get(menu)?.trigger.peek())
            .and_then(|id| self.0.cursor.item_of(id));
        match first {
            Some(item) => {
                self.0.cursor.reach(item);
                true
            }
            None => false,
        }
    }

    fn enabled(&self, menu: MemberId) -> bool {
        self.0
            .menus
            .get(menu)
            .and_then(|menu| menu.trigger.peek())
            .is_some_and(|id| !untrack(|| focus::is_disabled(id)))
    }
}
