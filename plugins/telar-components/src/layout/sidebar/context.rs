//! [`SidebarContext`]: what a [`sidebar`](crate::sidebar) shares with what it holds and with the control that opens and folds it.

use std::borrow::Cow;
use std::cell::Cell;
use telar::focus::FocusId;

use crate::strings;
use telar::{
    Binding, Children, Chord, Container, DeclaredCommand, KeySequence, LayoutError, LayoutItem,
    LayoutStyle, LinkWatch, Movable, NodeId, Reactive, RovingAxis, RovingGroup, RwSignal, Side,
    effect, enclosing_scroll_viewport, layout_signal, signal, untrack, use_context,
};

/// What a [`sidebar`](crate::sidebar) does where there is room for it beside the page, once it is folded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum SidebarFold {
    /// It slides away off its edge, and the page takes its width.
    #[default]
    Offcanvas,
    /// It narrows to a strip of its items' icons, each naming itself in a tooltip.
    Icon,
    /// It does not fold: it always stands beside the page.
    None,
}

/// How a [`sidebar`](crate::sidebar) and the page beside it stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum SidebarArrangement {
    /// Along the edge, from top to bottom, a hairline between it and the page.
    #[default]
    Flush,
    /// A card of its own, off the edges.
    Floating,
    /// Flush, and the page in a card beside it.
    Inset,
}

/// The items of a sidebar's header, content or footer, which the up and down arrows walk, each a stop in the tab order.
#[derive(Clone, telar::Context)]
pub(crate) struct SidebarWalk(pub(crate) RovingGroup);

/// How a [`sidebar`](crate::sidebar) stands now, for what it holds to read with [`use_context`](telar::use_context), and what opens and folds it from anywhere: made with [`new`](Self::new) and handed to the sidebar as its [`context`](crate::SidebarProps::context), it is what a [`sidebar_trigger`](crate::sidebar_trigger) in a bar over the page takes.
#[derive(Clone, Copy, telar::Context)]
pub struct SidebarContext {
    own_open: RwSignal<bool>,
    bound_open: RwSignal<Option<Binding<bool>>>,
    pub(crate) drawer_open: RwSignal<bool>,
    pub(crate) narrow: RwSignal<bool>,
    pub(crate) fold: RwSignal<SidebarFold>,
    pub(crate) side: RwSignal<Side>,
    pub(crate) shortcut: RwSignal<Option<Chord>>,
    pub(crate) panel: RwSignal<Option<FocusId>>,
    pub(crate) trigger: RwSignal<Option<FocusId>>,
}

impl SidebarContext {
    /// The context of one sidebar, open beside the page until something folds it.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn new() -> Self {
        Self {
            own_open: signal(true),
            bound_open: signal(None),
            drawer_open: signal(false),
            narrow: signal(false),
            fold: signal(SidebarFold::default()),
            side: signal(Side::Start),
            shortcut: signal(None),
            panel: signal(None),
            trigger: signal(None),
        }
    }

    /// The context of the sidebar being built around the caller, if any.
    pub fn find() -> Option<Self> {
        use_context::<Self>()
    }

    /// Whether the sidebar shows whole now: open beside the page, or in its drawer. Read reactively.
    pub fn is_open(&self) -> bool {
        match self.in_drawer() {
            true => self.drawer_open.get(),
            false => self.stands_open(),
        }
    }

    /// Whether the surface is too narrow for the sidebar to stand beside the page, so it opens in a drawer over it. Read reactively.
    pub fn in_drawer(&self) -> bool {
        self.narrow.get()
    }

    /// Whether the sidebar is folded to its strip of icons now, where only an icon has room. Read reactively.
    pub fn shows_icons(&self) -> bool {
        !self.in_drawer() && self.fold.get() == SidebarFold::Icon && !self.stands_open()
    }

    /// Whether there is anything to open or fold now: always, but for a sidebar that does not fold while it stands beside the page. Read reactively.
    pub fn folds(&self) -> bool {
        self.in_drawer() || self.fold.get() != SidebarFold::None
    }

    /// Opens the sidebar, beside the page or in its drawer, or folds it.
    pub fn set_open(&self, open: bool) {
        match self.narrow.peek() {
            true => self.drawer_open.set_if_changed(open),
            false if self.fold.peek() == SidebarFold::None => false,
            false => self.standing().set_if_changed(open),
        };
    }

    /// Opens the sidebar while it is folded and folds it while it is open.
    pub fn toggle(&self) {
        let open = match self.narrow.peek() {
            true => self.drawer_open.peek(),
            false => self.standing().peek(),
        };
        self.set_open(!open);
    }

    /// Whether it is open where there is room for it beside the page, whatever the surface is now. Read reactively.
    pub(crate) fn stands_open(&self) -> bool {
        self.fold.get() == SidebarFold::None
            || match self.bound_open.get() {
                Some(bound) => bound.get(),
                None => self.own_open.get(),
            }
    }

    /// What holds whether it is open beside the page: the caller's binding, or its own.
    pub(crate) fn standing(&self) -> Binding<bool> {
        self.bound_open
            .peek()
            .unwrap_or_else(|| self.own_open.into())
    }

    pub(crate) fn bind(&self, open: Binding<bool>) {
        self.bound_open.set(Some(open));
    }

    /// `content` built once, where it finds this context and a link followed in it puts the drawer away, to stand in the panel or in the drawer.
    pub(crate) fn hold(
        self,
        content: Children,
        style: LayoutStyle,
    ) -> Result<Movable, LayoutError> {
        let watch = LinkWatch::new(move |opening| {
            if opening == telar::LinkOpening::InPlace {
                self.drawer_open.set_if_changed(false);
            }
        });
        let node = signal(None);
        let walk = SidebarWalk(RovingGroup::each_a_stop(RovingAxis::Vertical, move || {
            node.get()
        }));
        let content = Children::new(move || content.build_with(self));
        let content = Children::new(move || content.build_with(watch));
        Movable::new(move || {
            let held = Container::new(style, content.build_with(walk)?)?;
            node.set(Some(held.layout_node()));
            Ok(telar::box_item(held))
        })
    }
}

/// Brings `row` into view in the scroll it sits in each time `current` turns true, once it is laid out; content scrolled away from it since is left there.
pub(crate) fn reveal_as_current(current: Reactive<bool>, row: RwSignal<Option<NodeId>>) {
    let (was_current, arriving) = (Cell::new(false), Cell::new(false));
    effect(move || {
        let now = current.get();
        if was_current.replace(now) != now {
            arriving.set(now);
        }
        let Some(row) = row.get().filter(|_| arriving.get()) else {
            return;
        };
        if layout_signal(row).is_none_or(|laid| laid.get().height <= 0.0) {
            return;
        }
        let Some(view) = enclosing_scroll_viewport(row) else {
            return;
        };
        if view.rect().get().height > 0.0 {
            arriving.set(false);
            untrack(|| view.reveal(row, 0.0));
        }
    });
}

impl Default for SidebarContext {
    fn default() -> Self {
        Self::new()
    }
}

/// Opens or folds the sidebar, on the keys its `shortcut` names.
#[derive(Clone)]
pub(crate) struct ToggleSidebar(SidebarContext);

impl PartialEq for ToggleSidebar {
    fn eq(&self, other: &Self) -> bool {
        self.0.own_open == other.0.own_open
    }
}

impl ToggleSidebar {
    pub(crate) fn of(sidebar: SidebarContext) -> Self {
        Self(sidebar)
    }
}

impl DeclaredCommand for ToggleSidebar {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed(match self.0.side.get() {
            Side::End => "sidebar.toggle_end",
            _ => "sidebar.toggle",
        })
    }

    fn label(&self) -> String {
        strings::text(strings::TOGGLE_SIDEBAR)
    }

    fn keys(&self) -> Vec<KeySequence> {
        self.0
            .shortcut
            .get()
            .into_iter()
            .map(KeySequence::from)
            .collect()
    }
}
