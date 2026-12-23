[logic]
use std::cell::Cell;
use std::rc::Rc;

use crate::EmptyContent;
use crate::overlays::menu::menu_panel::{self, Config, Spec};
use crate::shared;
use crate::shared::collection::Mode;
use crate::shared::declared_rows::{NoKey, Rows};
use crate::shared::dropdown;
use crate::shared::openings::Openings;
use crate::shared::popup;
use crate::shared::rows::RowKey;
use crate::shared::search::Searching;
use crate::shared::trigger::TriggerContext;
use crate::strings;
use telar::{
    AnchorAlign, Anchored, ConsumedKeys, ControlSize, Handler, Key, NamedKey, NodeId,
    OverlayControl, Rect, Side, effect, memo, track_layout, untrack,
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
        crate::layout::list::list::scaled_row_height(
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

/// A menu of rows dropped under the control in its `trigger` slot, any control that joins it ([`TriggerMember`](crate::TriggerMember)): a [`button`](crate::button), a [`tag`](crate::tag) or the rows of a [`list`](crate::list), which a press opens and shuts it with, as Enter and Space do, and the downward arrow on a control that holds focus of its own, landing on the first row. The control draws the mark that says it drops something, unless it is drawn as an icon, and a reader hears it as one that opens a menu.
///
/// Committing a row, with a press, Enter or Space, closes the menu, tells `on_activate` the row's key where it has one, and runs the row's own `on_press`; Escape or a press away closes it too, and the keyboard goes back to the button. Its `control` opens and closes it from elsewhere as well, as a bar of menus moves from one to the next. Unlike `select`, a menu holds no bound selection: its rows are one-shot actions, or toggles that carry their own state. Its rows are declared rather than built: each panel builds its rows as it opens, and only those on screen.
pub struct Props<K: RowKey = NoKey> {
    /// Whether it is open: an [`OverlayName`](telar::OverlayName) anything on the same surface opens with [`open_overlay`](telar::open_overlay), each surface keeping its own, or a signal the caller holds, which a press on the trigger writes as well. `None` (the default) keeps its own, which only the trigger and the menu itself change.
    #[props(some, into, default)]
    pub control: Option<OverlayControl>,
    /// Fired with the key of a row committed, at any depth, that its `key:`, or the `key` of the loop it is written in, names: after the menu has closed and before the row's own `on_press`. A row given no key runs its `on_press` alone. The key is a `K`, which the closure handed here says, so in Rust it is set before the rows, as a `.rsx` call hands its rows last; with none, the rows are keyed by [`NoKey`](crate::NoKey), which has no value, so none takes a `key:`.
    #[props(some, default, retypes)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// Run as the menu opens, however it was opened, before its rows are built.
    #[props(some, default)]
    pub on_open: Option<Handler>,
    /// Run when the menu closes, however it closes: a row committed, Escape, a press away or on its trigger, or its `control` set false.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// Which side of what it opens from it opens on, [`Side::Below`] by default; [`Side::Start`] and [`Side::End`] follow the way the surface reads. It opens on the other side where that one has no room.
    #[props(default = Side::Below)]
    pub side: Side,
    /// Which part of that side's edge it lines up with: its start, by default, its middle or its end, following the way the surface reads.
    #[props(default = AnchorAlign::Start)]
    pub align: AnchorAlign,
    /// How large the panel is drawn: its padding, width and offset, as [`ControlSize`] works them out. The trigger and the rows are sized where they are written.
    #[props(default)]
    pub size: ControlSize,
    /// A color the washes of its rows are tinted with: a named tone, or a color of the caller's (`tone:$theme.brand`). `ink` (the default) leaves them the theme's own washes.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::Const(Tone::Ink),
    /// Amends the paint of every panel, its submenus' included — this component's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`MenuTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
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
let open = props
    .control
    .map_or_else(|| signal(false), OverlayControl::state);
let size = props.size;
let (side, align) = (props.side, props.align);
let tone = props.tone.clone();
// Opening with the down arrow lands on the first row, as a native menu button does; opening with a press highlights nothing.
let seed: Rc<Cell<bool>> = Rc::default();
let opener = {
    let seed = Rc::clone(&seed);
    TriggerContext::menu(
        open,
        move |key: &Key| match key {
            Key::Named(NamedKey::ArrowDown)
                if !open.peek() && telar::modifiers().is_plain() =>
            {
                seed.set(true);
                open.set(true);
                true
            }
            _ => false,
        },
        || ConsumedKeys::ARROW_DOWN | ConsumedKeys::ACTIVATION,
    )
};
let open_list = opener.controls();
let anchor: RwSignal<Option<NodeId>> = signal(None);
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
        let laid = track_layout(trigger).expect("a trigger is a laid-out node");
        let config = Rc::new(Config {
            width: None,
            within: Rect::new(0.0, 0.0, f32::MAX, f32::MAX),
            style: style.clone(),
            tone: tone.clone(),
            close: close.clone(),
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
                            least,
                            trigger,
                            &laid,
                        )),
                        dismiss: config.close.clone(),
                    },
                    seed: seed.take(),
                    search,
                },
                config,
            )?;
            open_list.set(Some(built.list));
            Ok(built)
        };
        menu_panel::content(build)
    })
};
effect(move || {
    if !open.get() {
        if open_list.peek().is_some() {
            open_list.set(None);
        }
    }
});

[view]
col
    col node_id:anchor
        children props.trigger member_of:opener
    if $open
        overlay on_dismiss:(close.clone()) owned_by:anchor
            children panel
