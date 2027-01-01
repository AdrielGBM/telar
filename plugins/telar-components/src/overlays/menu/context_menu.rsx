[logic]
use crate::overlays::menu::asked_menu::{AskedMenu, AskedMenuProps, asked_menu};
use crate::shared::collection::Mode;
use crate::shared::declared_rows::{NoKey, Rows};
use crate::shared::rows::RowKey;
use crate::strings;
use telar::{
    Align, CommandScope, Commands, ControlSize, Handler, Key, Membership, NamedKey, NodeId,
    OwnerCell, Rect, Side, commands, focus, layout_signal, untrack,
};

/// How a context menu was asked for, which says where it opens and where its cursor starts: with the pointer, a secondary press or a long press by a finger or a pen, where it was pressed and on no row, or from the keyboard, under the box of the control the keyboard is on and on its first row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuPlace {
    /// Asked for with the pointer, a secondary press or a long press: where it was pressed, in the surface's coordinates, where the menu opens.
    At((f32, f32)),
    /// Asked for from the keyboard: the box of the control the keyboard is on, which the menu opens under.
    FromKeyboard(Rect),
}

/// Where a member says a menu asked for from the keyboard opens, and what it is about, `None` to leave it to the menu.
type KeyboardPlace = Handler<fn() -> Option<MenuPlace>>;

/// The membership a [`context_menu`] gives what its `target` slot holds, which finds it with [`use_membership`](telar::use_membership): a widget that knows better than the menu where it was asked for, as a tree knows the row under the pointer or the one its cursor is on, opens it with [`ask`](Self::ask), closes it with [`close`](Self::close) and says where the context-menu key opens it with [`answers_keyboard`](Self::answers_keyboard). Anything else in the target opens it with a secondary press or a long press, where it was pressed, or the context-menu key, under the control the keyboard is on.
#[derive(Clone, Copy, Membership)]
pub struct ContextMenuContext {
    asked: AskedMenu,
    keyboard: OwnerCell<Option<KeyboardPlace>>,
}

impl ContextMenuContext {
    /// Opens the menu as `place` says it was asked for.
    pub fn ask(&self, place: MenuPlace) {
        self.asked.ask(place);
    }

    /// Closes the menu, as Escape or a press away from it does: the keyboard goes back to what held it, and the menu's `on_close` runs. Nothing while it is closed.
    pub fn close(&self) {
        self.asked.close();
    }

    /// Says where the menu opens when the context-menu key asks for it while the keyboard is in the target: `place` moves the widget's cursor onto what the menu is about and answers where, or `None` to leave it under the control the keyboard is on. Said by a widget being built, and withdrawn when it is cleaned up.
    pub fn answers_keyboard(&self, place: impl Fn() -> Option<MenuPlace> + 'static) {
        let keyboard = self.keyboard;
        keyboard.update(|held| *held = Some(Handler::from(place)));
        telar::on_cleanup(move || keyboard.update(|held| *held = None));
    }

    fn keyboard_place(&self) -> Option<MenuPlace> {
        self.keyboard.get()?.run()
    }
}

/// Whether `key` asks for the context menu of whatever the keyboard is on: the context-menu key, or Shift+F10 on a keyboard without one.
pub(crate) fn is_context_menu_key(key: &Key) -> bool {
    match key {
        Key::Named(NamedKey::ContextMenu) => true,
        Key::Named(NamedKey::F10) => telar::modifiers().is_shift,
        _ => false,
    }
}

/// What the keyboard asks of whatever has a menu of its own while it is inside it.
#[derive(Clone, Copy, PartialEq, Commands)]
#[commands(name = "context_menu")]
pub(crate) enum TargetCommand {
    #[command(label = strings::text(strings::CONTEXT_MENU), keys("Shift+F10", "ContextMenu"))]
    Ask,
}

/// Where the control the keyboard is on is drawn, in surface coordinates: what a menu asked for from the keyboard opens under.
pub(crate) fn focused_rect() -> Option<Rect> {
    let node = focus::node_of(focus::current()?)?;
    let laid = layout_signal(node)?;
    Some(telar::anchor_rect(node, &laid))
}

/// A menu of rows about what its `target` holds, opened where it was asked for: where it was pressed for a secondary press or a long press by a finger or a pen on the target, or under the control the keyboard is on for the context-menu key or Shift+F10 while the keyboard is inside it, the cursor then starting on its first row. A widget in the target that knows better where it was asked for opens it through a [`ContextMenuContext`].
///
/// Not [`menu`](crate::menu), which drops from a button. Committing a row closes the menu, tells `on_activate` the row's key where it has one, and runs the row's own `on_press`; Escape or a press away closes it too, and the keyboard goes back to what held it before. Its rows are its children — `item`, `separator`, `group`, `submenu` — exactly as a `menu`'s are. They are declared again each time it opens and follow what they read, so they may read what the target says was asked about.
#[props(former(at = "write what it is about in `slot:\"target\"`, which it opens beside", around = "write what it is about in `slot:\"target\"`, which it opens beside", on_select = on_activate, tokens = "set `MenuTokens` in the theme"))]
pub struct Props<K: RowKey = NoKey> {
    /// Fired with the key of a row committed, at any depth, that its `key:`, or the `key` of the loop it is written in, names: after the menu has closed and before the row's own `on_press`. A row given no key runs its `on_press` alone. The key is a `K`, which the closure handed here says, so in Rust it is set before the rows, as a `.rsx` call hands its rows last; with none, the rows are keyed by [`NoKey`](crate::NoKey), which has no value, so none takes a `key:`.
    #[props(some, default, retypes)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// Run as the menu opens, however it was asked for, before its rows are built: for a caller that marks what it is about.
    #[props(some, default)]
    pub on_open: Option<Handler>,
    /// Run when the menu closes, however it closes: for a caller that set what it was asked about to clear it.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// The least width of each panel in logical px; a panel widens to its widest row. `None` (the default) is [`MenuTokens::width`].
    #[props(some, default)]
    pub panel_width: Option<f32>,
    /// Which side of what it opens from it opens on, [`Side::Below`] by default; [`Side::Start`] and [`Side::End`] follow the way the surface reads. It opens on the other side where that one has no room.
    #[props(default = Side::Below)]
    pub side: Side,
    /// Which part of that side's edge it lines up with: its start, by default, its middle or its end, following the way the surface reads.
    #[props(default = Align::Start)]
    pub align: Align,
    /// How large its panel is drawn: its padding, width and offset, as [`ControlSize`] works them out. The rows are sized where they are written.
    #[props(default)]
    pub size: ControlSize,
    /// The box every panel is kept inside, as well as inside the window, by the node id the signal holds: a pane, for a menu that belongs to one. It is followed as it moves and is resized while the menu is open. `None` (the default) is the window alone.
    #[props(some, into, default)]
    pub within: Option<Reactive<Option<NodeId>>>,
    /// Amends the paint of every panel — this component's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`MenuTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What the menu is about: the area a secondary press, a long press or the context-menu key asks for it on.
    pub target: Children,
    /// The rows, as a [`menu`](crate::menu)'s are, keyed by the `K` its `on_activate` takes where a row's `key:` names it.
    #[props(default)]
    pub children: Rows<K>,
}

// Refused where the menu is written, as a list refuses its rows, rather than as it first opens.
untrack(|| props.children.flatten(Mode::Activating))?;
let area: RwSignal<Option<NodeId>> = signal(None);
let asked = AskedMenu::new(props.on_open, props.on_close);
let context = ContextMenuContext {
    asked,
    keyboard: OwnerCell::new(None),
};
let asks_at = move |x: f32, y: f32| asked.ask(MenuPlace::At((x, y)));
let asks_from_keyboard = commands(
    CommandScope::Within,
    move |TargetCommand::Ask: TargetCommand| {
        let place = context
            .keyboard_place()
            .or_else(|| focused_rect().map(MenuPlace::FromKeyboard));
        if let Some(place) = place {
            asked.ask(place);
        }
    },
);

[view]
col
    col track_node_id:area grow:1 min_width:0 min_height:0 on_context_menu:asks_at commands:asks_from_keyboard
        children props.target member_of:context
    asked_menu asked:asked owner:area on_activate:props.on_activate panel_width:props.panel_width side:props.side align:props.align
            size:props.size within:props.within style:props.style children:(props.children.clone())
