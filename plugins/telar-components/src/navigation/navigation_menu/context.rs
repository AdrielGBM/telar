//! What a [`navigation_menu`](crate::navigation_menu) shares with the items of its bar ([`NavigationMenuContext`]) and with what its panel holds ([`NavigationPanelContext`]).

use std::rc::Rc;
use std::time::Duration;

use telar::focus::FocusId;
use telar::{
    Axis, Binding, Children, ControlSize, MemberId, Membership, Memo, NodeId, Reactive, Rect,
    RovingGroup, RwSignal, untrack,
};

use crate::shared::hover::{HoverGroup, HoverIntent};

/// One item of a navigation menu's bar, as the menu reads it back.
#[derive(Clone)]
pub(crate) struct Entry {
    /// Where the item is laid out, which the indicator stands under while its panel shows.
    pub(crate) rect: RwSignal<Rect>,
    /// The panel the item opens, `None` for a link.
    pub(crate) panel: Option<Rc<Panel>>,
}

/// What an item that opens a panel keeps of it.
pub(crate) struct Panel {
    /// The item's label, which names the panel to a reader.
    pub(crate) label: Reactive<String>,
    /// Whether the panel shows now: the pointer means the item, or the item holds it open.
    pub(crate) shown: Memo<bool>,
    /// Whether the item holds the panel open, by a press, the keyboard or the caller's binding, whatever the pointer does.
    pub(crate) held: Binding<bool>,
    /// Whether the person put the panel away while the pointer was near, which the pointer opens again only once it has left, or comes onto the item anew.
    pub(crate) dismissed: RwSignal<bool>,
    /// Whether a navigation menu inside the panel shows a panel of its own, which keeps this one open while the pointer is over that one.
    pub(crate) nested: RwSignal<bool>,
    /// When the pointer means the item.
    pub(crate) pointer: Rc<HoverIntent>,
    /// The item's own focus id, which the keyboard goes back to as the panel is put away from inside.
    pub(crate) control: RwSignal<Option<FocusId>>,
    /// The item's own box, which the panel's controls follow in the tab order.
    pub(crate) node: RwSignal<Option<NodeId>>,
    /// The signal the panel writes its focus id into as it is drawn, which the item points a reader at.
    pub(crate) controls: RwSignal<Option<FocusId>>,
    /// What the panel holds.
    pub(crate) content: Children,
}

impl Panel {
    /// Shuts the panel as the person puts it away: by the item, Escape, a press elsewhere or a link followed. The pointer resting on the item opens it again only once it has left, or comes back onto the item from elsewhere.
    pub(crate) fn put_away(&self) {
        if self.held.peek() {
            self.held.set(false);
        }
        self.dismissed.set(true);
        self.pointer.over_panel(false);
    }
}

/// What a navigation menu keeps of its bar.
pub(crate) struct Bar {
    /// The way the items run.
    pub(crate) orientation: Axis,
    /// How large the items are drawn.
    pub(crate) size: ControlSize,
    /// How long the pointer rests on an item before its panel opens, `None` for the theme's [`HoverTokens::panel_delay`](crate::HoverTokens::panel_delay).
    pub(crate) open_delay: Option<Duration>,
    /// The items' hovers, neighbours of each other: one shows at a time, and the next opens at once while one shows.
    pub(crate) hover: Rc<HoverGroup>,
    /// The items, walked with the arrows of the bar's orientation, each a stop in the tab order.
    pub(crate) items: RovingGroup<Entry>,
    /// The panel's frame, once drawn: what an item's pointer heads into.
    pub(crate) frame: RwSignal<Option<NodeId>>,
    /// The item whose panel the keyboard goes into as soon as it is drawn.
    pub(crate) reach: RwSignal<Option<MemberId>>,
    /// The panel of another navigation menu this one stands in, if any.
    pub(crate) outer: Option<NavigationPanelContext>,
}

/// The membership a [`navigation_menu`](crate::navigation_menu) gives the items of its bar.
#[derive(Clone, Membership)]
pub(crate) struct NavigationMenuContext(pub(crate) Rc<Bar>);

impl NavigationMenuContext {
    /// The item whose panel shows, read reactively: the first drawn, while the menu hands the bar from one to the next.
    pub(crate) fn open(&self) -> Option<(MemberId, Rc<Panel>)> {
        self.0.items.drawn().into_iter().find_map(|item| {
            let panel = untrack(|| self.0.items.get(item))?.panel?;
            panel.shown.get().then_some((item, panel))
        })
    }

    /// Where `item` stands among the items drawn, read reactively.
    pub(crate) fn place(&self, item: MemberId) -> Option<usize> {
        self.0.items.drawn().iter().position(|drawn| *drawn == item)
    }

    /// Lets go of every panel but `item`'s an item holds open: what an item's panel showing does, so one shows at a time.
    pub(crate) fn opening(&self, item: MemberId) {
        for other in self
            .0
            .items
            .drawn()
            .into_iter()
            .filter(|other| *other != item)
        {
            if let Some(panel) = self.0.items.get(other).and_then(|entry| entry.panel)
                && panel.held.peek()
            {
                panel.held.set(false);
            }
        }
    }

    /// Puts away the panel showing, if any, and every panel the menu stands in: a link of the bar followed.
    pub(crate) fn chosen(&self) {
        if let Some((_, panel)) = untrack(|| self.open()) {
            panel.put_away();
        }
        if let Some(outer) = &self.0.outer {
            outer.chosen();
        }
    }
}

/// What is built in a navigation menu's panel finds in force: a link followed there puts the panel away, and a navigation menu there keeps it open while its own panel shows.
#[derive(Clone, telar::Context)]
pub(crate) struct NavigationPanelContext {
    pub(crate) menu: NavigationMenuContext,
    pub(crate) panel: Rc<Panel>,
}

impl NavigationPanelContext {
    /// A link in the panel was followed: the panel goes, and every panel it stands in.
    pub(crate) fn chosen(&self) {
        self.panel.put_away();
        if let Some(outer) = &self.menu.0.outer {
            outer.chosen();
        }
    }

    /// A navigation menu inside the panel shows a panel of its own, or no longer does.
    pub(crate) fn holds(&self, shown: bool) {
        let nested = self.panel.nested;
        // Also called as the inner menu is torn down, which may be after the outer panel took its signal with it.
        if nested.is_alive() && nested.peek() != shown {
            nested.set(shown);
        }
    }
}

/// Puts away the navigation menu's panel a link built here stands in, if any, as the link is followed.
pub(crate) fn link_followed() -> impl Fn() + Clone + 'static {
    let panel = telar::use_context::<NavigationPanelContext>();
    move || {
        if let Some(panel) = &panel {
            panel.chosen();
        }
    }
}
