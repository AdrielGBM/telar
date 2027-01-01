[logic]
use std::rc::Rc;

use crate::EmptyContent;
use crate::overlays::command_menu::command_card::{CommandCardProps, command_card};
use crate::overlays::menu::menu::MenuTokens;
use crate::overlays::menu::menu_panel::{Config, Spec, Stands, TabKey};
use crate::shared;
use crate::shared::collection::Mode;
use crate::shared::declared_rows::{NoKey, Rows};
use crate::shared::openings::Openings;
use crate::shared::rows::RowKey;
use crate::shared::search::{FoundOrder, Searching};
use crate::shared::trigger::TriggerContext;
use crate::strings;
use telar::{CloseRequest, ControlSize, LayoutItem, NodeId, OverlayOpen, untrack};

/// How many ems wide the command menu is when its tokens name no width: room for a long command's name, its group's heading and its shortcut on one line.
const WIDTH_EMS: f32 = 40.0;
/// How far down the window the command menu stands when its tokens say nothing, in the theme's widest spacing step: high enough that its list has the room below it to grow into.
const INSET_IN_GAPS: f32 = 6.0;
/// How many rows tall its list grows before it scrolls.
const VISIBLE_ROWS: f32 = 8.0;

/// The command menu's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the command menu paints and lays out. Its rows are a menu's, drawn with [`MenuTokens`].
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct CommandMenuTokens {
    /// Width of the card at the regular size, scaled with the command menu's own. `None` is 40 ems of the document's text. A command menu's own `panel_width` prop wins over it.
    pub width: Option<f32>,
    /// Corner radius of the card. `None` is the theme's `radius_dialog`.
    #[token(or = shared::radius_dialog)]
    pub radius: Option<f32>,
    /// How far below the top of the window the card stands, past the bar the system keeps there, at the regular size, scaled with the command menu's own. `None` is six of [`metrics::gap_xl`](crate::metrics::gap_xl).
    #[token(or = |size| shared::gap_xl(size) * INSET_IN_GAPS, scaled)]
    pub inset_top: Option<f32>,
}

impl CommandMenuTokens {
    /// The width of a command menu of `size` whose call names none.
    pub fn width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.width, WIDTH_EMS)
    }
}

/// A [`menu`](crate::menu) searched by typing, standing in a dialog near the top of the window over a scrim that dims the page: a search field, and under it the rows that match what was typed, for finding a command by part of its name and running it. Its rows are its children, exactly as a menu's are — `item`, `separator`, `group` and `submenu` — each with its shortcut, its icon, its tick or its tone, and an `item`'s `keywords` find it by words its label does not say.
///
/// It is built each time it opens and taken out as it closes, so what was typed is gone the next time it opens, which shows every row. It takes the keyboard into its field as it opens, and the keyboard stays there while the rows are walked: the cursor starts on the first row, the arrows move it down and up the rows shown, wrapping at the ends and passing over disabled rows, Home and End take it to either end, and typing narrows the rows to every one that matches at any depth, a row found inside a submenu led by the labels of the submenus it is in and a group showing its heading only while it holds a match, and puts the cursor back on the first of them. The best match comes first, so Enter runs it: rows stand in their group by how well what was typed matches each, its label before one of its `keywords` and that before the label of its group, and the groups by the best row each holds, the rows in no group together as one more, while those that match alike keep the order they are written in. Enter, or a press on a row, runs the row as a menu runs it: the command menu closes, `on_activate` fires with the row's key where it has one, then the row's own `on_press` runs, so what the row does happens with the command menu gone. Escape, Back or a press on the scrim closes it without running anything. Every way it closes runs `on_close` and gives the keyboard back to where it was. While nothing matches there is no list, only what `empty` shows under the field.
///
/// It opens from the control in its `trigger` slot, when it has one, any control that joins it ([`TriggerMember`](crate::TriggerMember)), which it makes the control that opens it and gives the keyboard back to as it closes, or from its `open` alone, as an application's shortcut opens it.
///
/// A reader hears it as a dialog named by its `label`, with no title shown, the field as pointing at the row the cursor is on in the menu it controls, each row as a menu's, and the control in its trigger as one that opens a dialog, expanded while it is open.
#[props(former(control = open, commands = "write an `item` for each", query = "the menu keeps what is typed", empty_label = "write an `empty_state slot:\"empty\"`", on_run = on_activate, color = tone))]
pub struct Props<K: RowKey = NoKey> {
    /// Whether it is open: an [`OverlayName`](telar::OverlayName) anything on the same surface opens with [`open_overlay`](telar::open_overlay), each surface keeping its own, or a signal the caller holds, which a press on the trigger writes as well. `None` (the default) keeps its own, which only the trigger and the command menu itself change.
    #[props(some, into, default)]
    pub open: Option<OverlayOpen>,
    /// Its name to a reader, which nothing on it shows: "Commands", "Go to file".
    #[props(into)]
    pub label: Reactive<String>,
    /// The search field's hint. `None` (the default) uses the localized `telar_components.search_commands` message.
    #[props(some, into, default)]
    pub placeholder: Option<Reactive<String>>,
    /// What shows in place of the rows while the search finds none of them: the one [`empty_state`](crate::empty_state) written here, whose title a reader hears as a status as it appears. Nothing written (the default) shows one titled by the localized `telar_components.no_results` message.
    #[props(default)]
    pub empty: EmptyContent,
    /// Fired with the key of a row run, at any depth, that its `key:`, or the `key` of the loop it is written in, names: after the command menu has closed and before the row's own `on_press`. A row given no key runs its `on_press` alone. The key is a `K`, which the closure handed here says, so in Rust it is set before the rows, as a `.rsx` call hands its rows last; with none, the rows are keyed by [`NoKey`](crate::NoKey), which has no value, so none takes a `key:`.
    #[props(some, default, retypes)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// Run as the command menu opens, however it was opened, before what it holds is built.
    #[props(some, default)]
    pub on_open: Option<Handler>,
    /// Run when the command menu closes, however it closes: a row run, Escape, Back, a press on the scrim, or its `open` set false.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// The card's width in logical px, never wider than the window leaves it. `None` (the default) is [`CommandMenuTokens::width`].
    #[props(some, default)]
    pub panel_width: Option<f32>,
    /// How large the card is drawn: its search field, padding and, unless it names one, its width, as [`ControlSize`] works them out. The rows are sized where they are written.
    #[props(default)]
    pub size: ControlSize,
    /// A color the washes of its rows and the characters a search matched are tinted with: a named tone, or a color of the caller's (`tone:$theme.brand`). `ink` (the default) leaves the theme's washes and draws the matches in the theme's accent.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::default_to(|| Tone::Ink),
    /// Amends the paint of the card — its **principal surface**. See [`telar::amend_surface`] for when a theme token or [`CommandMenuTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What opens it: a control that joins it ([`TriggerMember`](crate::TriggerMember)), a [`button`](crate::button) or a [`tag`](crate::tag) among them, which the command menu makes the control that opens it. Nothing by default, for a command menu its `open` opens.
    #[props(default)]
    pub trigger: Children,
    /// The rows: [`item`](crate::item), [`separator`](crate::separator), [`group`](crate::group) and [`submenu`](crate::submenu), keyed by the `K` its `on_activate` takes where a row's `key:` names it.
    #[props(default)]
    pub children: Rows<K>,
}

// Refused where the menu is written, as a list refuses its rows, rather than as it first opens.
untrack(|| props.children.flatten(Mode::Activating))?;
let open = props.open.map_or_else(|| signal(false), OverlayOpen::state);
let anchor: RwSignal<Option<NodeId>> = signal(None);
let stood: RwSignal<Option<NodeId>> = signal(None);
let size = props.size;
let openings = Openings::new(move || open.get(), props.on_open, props.on_close);
let dismiss = Handler::from(move || {
    open.set(false);
    openings.end();
});
let on_dismiss = Handler::from(move |_: CloseRequest| dismiss.run());
let opener = TriggerContext::dialog(open, on_dismiss);
let searching = Searching::new(
    props.placeholder,
    props.empty.clone(),
    strings::SEARCH_COMMANDS,
    FoundOrder::BestFirst,
)?;
let config = Rc::new(Config {
    opened_from: stood,
    width: None,
    within: None,
    style: None,
    tone: props.tone,
    close: dismiss,
    across: None,
    tab: TabKey::Stays,
    stands: Stands::OnCard {
        max_height: VISIBLE_ROWS * MenuTokens::current().row_height(size),
    },
});
let spec = {
    let (rows, on_activate) = (props.children.clone(), props.on_activate);
    move || Spec {
        rows: rows.clone(),
        size,
        on_activate: on_activate,
        seed: false,
        search: Some(searching.clone()),
        list: signal(None),
        body: signal(None),
    }
};

[view]
col track_node_id:stood
    if props.trigger.is_handed()
        col track_node_id:anchor
            children props.trigger member_of:opener
    if openings.opened()
        overlay on_dismiss:(on_dismiss) owned_by:anchor
            command_card spec:(spec()) config:(Rc::clone(&config)) label:props.label panel_width:props.panel_width style:props.style
