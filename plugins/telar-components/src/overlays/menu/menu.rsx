[logic]
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use crate::EmptyContent;
use crate::overlays::menu::bar::{BarMenu, MenubarContext};
use crate::overlays::menu::menu_panel::{self, Config, Spec};
use crate::shared;
use crate::shared::collection::Mode;
use crate::shared::declared_rows::{NoKey, Rows};
use crate::shared::dropdown;
use crate::shared::hover::{HoverIntent, HoverTokens};
use crate::shared::openings::Openings;
use crate::shared::popup;
use crate::shared::rows::RowKey;
use crate::shared::search::Searching;
use crate::shared::trigger::TriggerContext;
use crate::strings;
use telar::{
    Align, Anchored, CloseRequest, ConsumedKeys, ControlSize, Handler, Key, NamedKey, NodeId,
    OverlayOpen, Side, effect, focus, layout_signal, memo, untrack, use_membership,
};

/// A menu's own tokens — the geometry of its panels, whether a `menu` dropped them or a `context_menu` opened them, and of the rows a `command_menu` holds — which an application's theme supplies through a `#[theme(extension)]` field. The control a `menu` drops from, a [`button`](crate::button) or a [`tag`](crate::tag), is drawn with its own.
///
/// Its colors are the theme's roles, read as the menu is painted, so a menu is drawn like the list a `select` opens, in the light theme and the dark alike: a panel is filled with `surface` and edged with `border`, a row's label takes the ink the menu inherits, a detail, a submenu's mark and a disabled row are `muted`, and the row under the pointer or the keyboard wears `highlight_low`, tinted by the menu's `tone`. One menu's panels are repainted through its `style`. Every field left `None` follows the measure named beside it, read when the menu is laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct MenuTokens {
    /// Corner of a panel. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Height of a row, at the regular size and scaled with each row's own. `None` is [`ListTokens::row_height`](crate::ListTokens::row_height).
    pub row_height: Option<f32>,
    /// Space between a panel's edge and its rows, at the regular size and scaled with the menu's own. `None` is [`metrics::panel_pad`](crate::metrics::panel_pad).
    #[token(or = shared::panel_pad, scaled)]
    pub pad: Option<f32>,
    /// The least width of a panel, at the regular size and scaled with the menu's own: a panel widens to its widest row, as far as the room it has. `None` is 13 ems of the document's text. A `context_menu`'s `panel_width` prop wins over it.
    pub width: Option<f32>,
    /// Space between a `menu`'s panel and its trigger, or a `context_menu`'s and the control it was asked for from the keyboard, at the regular size and scaled with the menu's own. `None` is [`metrics::popup_offset`](crate::metrics::popup_offset).
    pub offset: Option<f32>,
}

impl MenuTokens {
    /// The height of a row of `size` in a panel drawn with these tokens.
    pub fn row_height(&self, size: ControlSize) -> f32 {
        crate::collections::list::list::scaled_row_height(
            self.row_height.or(crate::ListTokens::current().row_height),
            size,
        )
    }

    /// The least width of a panel of a menu of `size`.
    pub fn width(&self, size: ControlSize) -> f32 {
        dropdown::width(size, self.width)
    }

    /// The space between a panel of a menu of `size` and what it opens from.
    pub fn offset(&self, size: ControlSize) -> f32 {
        dropdown::offset(size, self.offset)
    }
}

/// A menu of rows dropped under the control in its `trigger` slot, any control that joins it ([`TriggerMember`](crate::TriggerMember)): a [`button`](crate::button), a [`tag`](crate::tag) or the rows of a [`list`](crate::list), which a press opens and shuts it with, as Enter and Space do, and the downward arrow on a control that holds focus of its own, landing on the first row. The control draws the mark that says it drops something, unless it is drawn as an icon, and a reader hears it as one that opens a menu, and the menu called what it is.
///
/// Committing a row, with a press, Enter or Space, closes the menu, tells `on_activate` the row's key where it has one, and runs the row's own `on_press`; Escape or a press away closes it too, and the keyboard goes back to the button, while Tab closes it and moves on from the button, back with Shift. Its `open` opens and closes it from elsewhere as well, as a bar of menus moves from one to the next. Unlike `select`, a menu holds no bound selection: its rows are one-shot actions, or toggles that carry their own state. Its rows are declared rather than built: each panel builds its rows as it opens, and only those on screen.
///
/// In a [`menubar`](crate::menubar) it is one of the bar's menus: its trigger is one of the bar's items, heard as a menu item and drawn held while the menu shows, Left and Right go on to the menu beside it where no submenu opens or shuts, the pointer reaching its trigger while another menu of the bar shows opens it at once, and it stands beside the page rather than over it, the page still heard and reached by the pointer, a press elsewhere or the keyboard leaving it for anywhere but the bar shutting it.
#[props(former(label = "write a `button slot:\"trigger\"`, with its `label:`", on_select = on_activate, color = tone, bordered = "write `variant:outline tone:ink` on the button in `slot:\"trigger\"`", caret = "the button in `slot:\"trigger\"` draws it", fit = "the button in `slot:\"trigger\"` is as wide as what it holds", tokens = "set `MenuTokens` in the theme"))]
pub struct Props<K: RowKey = NoKey> {
    /// Whether it is open: an [`OverlayName`](telar::OverlayName) anything on the same surface opens with [`open_overlay`](telar::open_overlay), each surface keeping its own, or a signal the caller holds, which a press on the trigger writes as well. `None` (the default) keeps its own, which only the trigger and the menu itself change.
    #[props(some, into, default)]
    pub open: Option<OverlayOpen>,
    /// Fired with the key of a row committed, at any depth, that its `key:`, or the `key` of the loop it is written in, names: after the menu has closed and before the row's own `on_press`. A row given no key runs its `on_press` alone. The key is a `K`, which the closure handed here says, so in Rust it is set before the rows, as a `.rsx` call hands its rows last; with none, the rows are keyed by [`NoKey`](crate::NoKey), which has no value, so none takes a `key:`.
    #[props(some, default, retypes)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// Run as the menu opens, however it was opened, before its rows are built.
    #[props(some, default)]
    pub on_open: Option<Handler>,
    /// Run when the menu closes, however it closes: a row committed, Escape, a press away or on its trigger, or its `open` set false.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// Which side of what it opens from it opens on, [`Side::Below`] by default; [`Side::Start`] and [`Side::End`] follow the way the surface reads. It opens on the other side where that one has no room.
    #[props(default = Side::Below)]
    pub side: Side,
    /// Which part of that side's edge it lines up with: its start, by default, its middle or its end, following the way the surface reads.
    #[props(default = Align::Start)]
    pub align: Align,
    /// How large the panel is drawn: its padding, width and offset, as [`ControlSize`] works them out. The trigger and the rows are sized where they are written.
    #[props(default)]
    pub size: ControlSize,
    /// A color the washes of its rows are tinted with: a named tone, or a color of the caller's (`tone:$theme.brand`). `ink` (the default) leaves them the theme's own washes.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::default_to(|| Tone::Ink),
    /// Amends the paint of every panel, its submenus' included — this component's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`MenuTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// Puts a search field over the rows of its first panel, which takes the keyboard as the menu opens and finds rows by typing: while it holds something, the panel shows every row at any depth that fuzzily matches by its label, the matched characters drawn in its `tone` or the theme's accent, by one of its `keywords`, or by the label of a `group` it is in, each row found inside a `submenu` led by the labels of the submenus it is in, and the heading of each group holding one; a `submenu` is found by its own label and opens as it does unsearched. Rows keep the order they are written in, and a `separator` stands only between rows that show. The cursor goes to the first row shown as the query changes, the arrows, Home and End walk only the rows shown, Enter runs the row under the cursor or opens its submenu, and Escape closes the menu. While nothing matches, there is no list, only what `empty` shows under the field. What was typed is gone the next time it opens. Off by default: the rows are walked with their keys and found by type-ahead.
    #[props(default)]
    pub search: bool,
    /// The search field's hint. `None` (the default) uses the localized `telar_components.search_list` message, "Search…".
    #[props(some, into, default)]
    pub search_placeholder: Option<Reactive<String>>,
    /// What shows in place of the rows while the search finds none of them: the one [`empty_state`](crate::empty_state) written here, whose title a reader hears as a status as it appears. Nothing written (the default) shows one titled by the localized `telar_components.no_results` message. It goes with [`search`](Self::search), and is refused without it.
    #[props(default)]
    pub empty: EmptyContent,
    /// What the menu drops from: a control that joins it ([`TriggerMember`](crate::TriggerMember)), a [`button`](crate::button) or a [`tag`](crate::tag) among them, which the menu makes the one that opens it.
    pub trigger: Children,
    /// The rows: [`item`](crate::item), [`separator`](crate::separator), [`group`](crate::group) and [`submenu`](crate::submenu), keyed by the `K` its `on_activate` takes where a row's `key:` names it.
    #[props(default)]
    pub children: Rows<K>,
}

// Refused where the menu is written, as a list refuses its rows, rather than as it first opens.
untrack(|| props.children.flatten(Mode::Activating))?;
let open = props.open.map_or_else(|| signal(false), OverlayOpen::state);
let size = props.size;
let (side, align) = (props.side, props.align);
let tone = props.tone.clone();
// Opening with the down arrow lands on the first row, as a native menu button does; opening with a press highlights nothing.
let seed: Rc<Cell<bool>> = Rc::default();
let bar = use_membership::<MenubarContext>();
let opener = {
    let seed = Rc::clone(&seed);
    let keys = move |key: &Key| match key {
        Key::Named(NamedKey::ArrowDown) if !open.peek() && telar::modifiers().is_plain() => {
            seed.set(true);
            open.set(true);
            true
        }
        _ => false,
    };
    let consumes = || ConsumedKeys::ARROW_DOWN | ConsumedKeys::ACTIVATION;
    match bar.is_some() {
        true => TriggerContext::bar_menu(open, keys, consumes),
        false => TriggerContext::menu(open, keys, consumes),
    }
};
let open_list = opener.controls();
let anchor: RwSignal<Option<NodeId>> = signal(None);
let body: RwSignal<Option<NodeId>> = signal(None);
let panels: RwSignal<Option<NodeId>> = signal(None);
let in_bar = bar.map(|bar| {
    let me = bar.join(Rc::new(BarMenu {
        open,
        seed: Rc::clone(&seed),
        trigger: opener.claimed(),
    }));
    let pointer = HoverIntent::new(
        bar.hover(),
        |_: &HoverTokens| Duration::ZERO,
        move || anchor.peek(),
        move || body.peek(),
    );
    let meant = pointer.shown_when(|means| means);
    // Only the pointer coming to mean the trigger opens it, never another menu shutting while it rests there, which would bring this one straight back.
    effect({
        let bar = bar.clone();
        move || {
            let means = meant.get();
            untrack(|| {
                if means && !open.peek() && bar.other_open(me) {
                    bar.open(me, false);
                }
            });
        }
    });
    effect({
        let bar = bar.clone();
        move || {
            if open.get() {
                untrack(|| bar.opened(me));
            }
        }
    });
    (bar, me, pointer)
});
let hovered = {
    let pointer = in_bar.as_ref().map(|(_, _, pointer)| pointer.clone());
    move |over: bool| {
        if let Some(pointer) = &pointer {
            pointer.over_trigger(over);
        }
    }
};
let moved = {
    let pointer = in_bar.as_ref().map(|(_, _, pointer)| pointer.clone());
    move |_x: f32, _y: f32| {
        if let Some(pointer) = &pointer {
            pointer.moved();
        }
    }
};
let trigger = match &in_bar {
    Some((bar, _, _)) => {
        let (cursor, trigger) = (
            bar.cursor(),
            props.trigger.without_membership::<MenubarContext>(),
        );
        Children::new(move || trigger.build_with_membership(cursor.clone()))
    }
    None => props.trigger.clone(),
};
let across = in_bar.as_ref().map(|(bar, me, _)| {
    let (bar, me) = (bar.clone(), *me);
    Handler::<fn(bool) -> bool>::from(move |forward| bar.across(me, forward))
});
let search = Searching::when(
    props.search,
    "menu",
    props.search_placeholder.clone(),
    props.empty.clone(),
)?;
let openings = Openings::new(
    move || open.get(),
    props.on_open.clone(),
    props.on_close.clone(),
);
let close = {
    let openings = openings.clone();
    Handler::from(move || {
        open.set(false);
        openings.end();
    })
};
let on_dismiss = {
    let close = close.clone();
    Handler::from(move |_: CloseRequest| close.run())
};
// A bar's menu leaves Tab free to walk out of it, so it shuts as the keyboard leaves it for anywhere but the bar; focus resting nowhere, as it does for a moment while a submenu shuts, is not leaving.
if let Some((bar, _, _)) = &in_bar {
    let (bar, close) = (bar.clone(), close.clone());
    let held = Cell::new(false);
    effect(move || {
        let Some(panels) = panels.get() else {
            held.set(false);
            return;
        };
        let inside = focus::holds_focus_within(panels) || focus::current().is_none();
        if !held.replace(inside) || inside || bar.holds_keyboard() || !open.peek() {
            return;
        }
        untrack(|| close.run());
    });
}
let spread = match in_bar.is_some() {
    true => menu_panel::Spread::Panels,
    false => menu_panel::Spread::Surface,
};
let panel = {
    let (rows, on_activate, style, close) = (
        props.children.clone(),
        props.on_activate.clone(),
        props.style.clone(),
        close.clone(),
    );
    Children::one(move || {
        openings.begin();
        let trigger = anchor
            .peek()
            .expect("a menu opens once its trigger is built");
        let laid = layout_signal(trigger).expect("a trigger is a laid-out node");
        let config = Rc::new(Config {
            width: None,
            within: None,
            style: style.clone(),
            tone: tone.clone(),
            close: close.clone(),
            across: across.clone(),
            tab: menu_panel::TabKey::MovesOn,
        });
        let least = MenuTokens::current().width(size);
        let offset = memo(move || MenuTokens::current().offset(size));
        let (rows, on_activate, seed, search) = (
            rows.clone(),
            on_activate.clone(),
            Rc::clone(&seed),
            search.clone(),
        );
        let build = move || {
            let built = menu_panel::panel(
                Spec {
                    rows,
                    size,
                    on_activate,
                    place: popup::Place::Opened {
                        anchored: Rc::new(move || {
                            Anchored::new(trigger, side).align(align).gap(offset.get())
                        }),
                        width: popup::Width::AtLeast(dropdown::panel_width(
                            least, trigger, &laid,
                        )),
                        dismiss: config.close.clone(),
                    },
                    seed: seed.take(),
                    search,
                },
                config,
            )?;
            open_list.set(Some(built.list));
            body.set(Some(built.body));
            Ok(built)
        };
        let content = menu_panel::content(build, spread)?;
        panels.set(Some(content.layout_node()));
        Ok(content)
    })
};
effect(move || {
    if !open.get() {
        if open_list.peek().is_some() {
            open_list.set(None);
        }
        if body.peek().is_some() {
            body.set(None);
        }
        if panels.peek().is_some() {
            panels.set(None);
        }
    }
});

[view]
col
    col track_node_id:anchor on_hover:hovered on_pointer_move:moved
        children trigger member_of:opener
    if $open
        if in_bar.is_some()
            overlay disclosed on_dismiss:(on_dismiss.clone()) owned_by:anchor
                children panel
        else
            overlay on_dismiss:(on_dismiss.clone()) press_away:dismisses_on_press owned_by:anchor
                children panel
