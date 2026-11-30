[logic]
use std::sync::Arc;

use crate::overlays::command_palette::palette_body::{PaletteBodyProps, palette_body};
use crate::overlays::trigger::trigger::TriggerContext;
use crate::shared;
use crate::shared::scrim::Room;
use crate::strings;
use telar::{Chord, ControlSize, NodeId, OverlayControl, PressAway};

/// How many ems wide the palette is when its tokens name no width: room for a long command's name, its group's heading and its shortcut on one line.
const WIDTH_EMS: f32 = 40.0;
/// How far down the window the palette stands when its tokens say nothing, in the theme's widest spacing step: high enough that the list has the room below it to grow into.
const INSET_IN_GAPS: f32 = 6.0;

/// The command palette's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the palette paints and lays out. Its rows follow [`ListTokens`](crate::ListTokens).
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct CommandPaletteTokens {
    /// Width of the palette at the regular size, scaled with the palette's own. `None` is 40 ems of the document's text. A palette's own `panel_width` prop wins over it.
    pub width: Option<f32>,
    /// Corner radius. `None` is the theme's `radius_dialog`.
    #[token(or = shared::radius_dialog)]
    pub radius: Option<f32>,
    /// How far below the top of the window the palette stands, at the regular size, scaled with the palette's own. `None` is six of [`metrics::gap_xl`](crate::metrics::gap_xl).
    #[token(or = |size| shared::gap_xl(size) * INSET_IN_GAPS, scaled)]
    pub inset_top: Option<f32>,
}

impl CommandPaletteTokens {
    /// The width of a palette of `size` whose call names none.
    pub fn width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.width, WIDTH_EMS)
    }
}

/// One thing a [`command_palette`] can run: what it is called, the group it is listed under, the other words it is found by and the shortcut that runs it without the palette.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Command {
    /// Unique among the palette's commands: what [`CommandPaletteProps::on_run`] tells them apart by.
    pub id: Arc<str>,
    /// What the command is called: the name its row shows and a reader hears, and what typing is matched against first.
    pub label: Arc<str>,
    /// The heading it is listed under, beside the other commands of the group. Typing finds it by the group's name followed by its own too. `None` lists it under no heading.
    pub group: Option<Arc<str>>,
    /// Words the command is found by that its name does not say: `"theme"` for "Toggle dark mode".
    pub keywords: Arc<[Arc<str>]>,
    /// The chord shown beside it and told to a reader as the key that runs it. The palette does not listen for it: whatever runs the command from the keyboard does.
    pub shortcut: Option<Chord>,
    /// Listed, but passed over by the keyboard and never run.
    pub disabled: bool,
}

impl Command {
    /// A command named `label`, told apart by `id`, under no group, with no keywords and no shortcut, and enabled.
    pub fn new(id: impl Into<Arc<str>>, label: impl Into<Arc<str>>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            group: None,
            keywords: Arc::new([]),
            shortcut: None,
            disabled: false,
        }
    }

    /// The command, listed under the heading `group`.
    pub fn in_group(mut self, group: impl Into<Arc<str>>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// The command, found by `keywords` as well as by its name, in place of any keywords it had.
    pub fn with_keywords<K: Into<Arc<str>>>(
        mut self,
        keywords: impl IntoIterator<Item = K>,
    ) -> Self {
        self.keywords = keywords.into_iter().map(Into::into).collect();
        self
    }

    /// The command, with `chord` shown beside it as the key that runs it.
    pub fn with_shortcut(mut self, chord: Chord) -> Self {
        self.shortcut = Some(chord);
        self
    }

    /// The command, listed but never run while `disabled` holds.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A dialog standing near the top of the window over a scrim that dims the page, for finding a command by typing part of its name and running it: a search field, and under it the `commands` that match what was typed, best first and listed under their groups, each with the shortcut that runs it without the palette.
///
/// It is built each time it opens and taken out as it closes, and what was typed is cleared as it closes, so it opens on the whole list. It takes the keyboard into its field as it opens, and the keyboard stays there while the list is walked: the arrows move the cursor down and up the list, wrapping at its ends and passing over disabled commands, and typing puts it back on the best match. Enter, or a press on a command, closes the palette and then runs the command through `on_run`. Escape, Back or a press on the scrim closes it without running anything. Every way it closes runs `on_close` and gives the keyboard back to where it was. Tab moves from the field to the list, which the same keys walk.
///
/// It opens from the [`button`](crate::button) in its `trigger` slot, when it has one, which it makes the control that opens it and gives the keyboard back to as it closes, or from its `control` alone, as an application's shortcut opens it.
///
/// A reader hears it as a dialog named by its `label`, with no title shown, the field as pointing at the row the cursor is on, that row as the selected option of a list of commands, named with its shortcut, and the button in its trigger as one that opens a dialog, expanded while it is open.
pub struct Props {
    /// Whether it is open: an [`OverlayName`](telar::OverlayName) anything on the same surface opens with [`open_overlay`](telar::open_overlay), each surface keeping its own, or a signal the caller holds, which a press on the trigger writes as well. `None` (the default) keeps its own, which only the trigger and the palette itself change.
    #[props(some, into, default)]
    pub control: Option<OverlayControl>,
    /// What it can run, listed under their groups in the order given until something is typed.
    #[props(into, default)]
    pub commands: Reactive<Vec<Command>>,
    /// The search text, for a caller that reads what was typed or types for the person. `None` (the default) keeps its own. It is cleared each time the palette closes, so it opens on the whole list unless something sets it first.
    #[props(some, into, default)]
    pub query: Option<RwSignal<String>>,
    /// The field's hint. `None` (the default) uses the localized `telar_components.search_commands` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub placeholder: Option<Reactive<String>>,
    /// The palette's name to a reader, which nothing on it shows. `None` (the default) uses the localized `telar_components.command_palette` message.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// What shows when nothing matches. `None` (the default) uses the localized `telar_components.no_results` message.
    #[props(some, into, default)]
    pub empty_label: Option<Reactive<String>>,
    /// Fired with the command Enter or a press ran, after the palette has closed.
    #[props(some, default)]
    pub on_run: Option<Handler<fn(Command)>>,
    /// Runs after the palette closes on its own, whether a command ran or not: from Enter or a press on a command, Escape, Back or a press on the scrim.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// The palette's width in logical px, never wider than the window leaves it. `None` (the default) is [`CommandPaletteTokens::width`].
    #[props(some, default)]
    pub panel_width: Option<f32>,
    /// How large the palette is drawn: its search field, rows, headings, key caps, padding and, unless it names one, its width, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// The color the matched characters are drawn in and the cursor's wash is tinted with. `None` (the default) draws the matches in the theme accent and leaves the theme's wash as it is.
    #[props(some, into, default)]
    pub color: Option<Reactive<Color>>,
    /// Amends the paint of the palette's card — its **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`CommandPaletteTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// What opens the palette: a [`button`](crate::button), which the palette makes the control that opens it. Nothing by default, for a palette its `control` opens.
    #[props(default)]
    pub trigger: Children,
}

let open = props.control.map_or_else(|| signal(false), OverlayControl::state);
let opener = TriggerContext::dialog(open);
let anchor: RwSignal<Option<NodeId>> = signal(None);
let size = props.size;
let panel_width = props.panel_width;
let query = props.query.unwrap_or_else(|| signal(String::new()));
let tokens = memo(CommandPaletteTokens::current);
let dismiss = {
    let on_close = props.on_close.clone();
    Handler::from(move || {
        open.set(false);
        if let Some(on_close) = &on_close {
            on_close.run();
        }
    })
};
let name = {
    let label = props.label.clone();
    move || label.as_ref().map_or_else(|| strings::text(strings::COMMAND_PALETTE), |label| label.get())
};
let pad = shared::gap_md(size);
let room = Room::new();
let backdrop = room.backdrop();
let width = move || panel_width.unwrap_or_else(|| tokens.get().width(size)).min(room.inside(pad).width);

[view]
col
    if props.trigger.is_handed()
        col node_id:anchor
            children props.trigger member_of:opener
    if $open
        overlay on_dismiss:(dismiss.clone()) press_away:(PressAway::Dismisses) owned_by:anchor
            col grow:1 min_height:0 align:center justify:start pad_top:($tokens.inset_top(size))
                    pad_bottom:(pad) pad_x:(pad) fill:(shared::overlay()) node_id:backdrop
                col width:(width()) min_height:0 pad:(pad) fill:(shared::surface()) stroke:(shared::border())
                        stroke_width:(shared::border_width()) radius:($tokens.radius()) surface:(props.style.clone())
                        role:dialog a11y_label:(name()) input_opaque
                    palette_body commands:props.commands query:query placeholder:props.placeholder
                            empty_label:props.empty_label on_close:dismiss on_run:props.on_run size:size
                            color:props.color
