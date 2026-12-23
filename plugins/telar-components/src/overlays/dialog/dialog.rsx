[logic]
use crate::overlays::dialog::dialog_card::{DialogCardProps, dialog_card};
use crate::shared::trigger::TriggerContext;
use crate::shared::openings::Openings;
use crate::shared::{self, Picture};
use crate::shared::scrim::{Clear, Room};
use telar::{BorderRadius, ControlSize, NodeId, OverlayControl, PressAway, Role, Tone};

/// A dialog's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the dialog paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct DialogTokens {
    /// Corner radius. `None` is the theme's `radius_dialog`.
    #[token(or = shared::radius_dialog)]
    pub radius: Option<f32>,
    /// Space between the dialog's edge and its content, and between the dialog and the edges of the window the system leaves to the app, past its bars and notch, at the regular size, scaled with the dialog's own. `None` is [`metrics::gap_xl`](crate::metrics::gap_xl).
    #[token(or = shared::gap_xl, scaled)]
    pub pad: Option<f32>,
    /// The narrowest the dialog is drawn, at the regular size, scaled with the dialog's own. `None` is 24 ems of the document's text.
    pub min_width: Option<f32>,
    /// The widest the dialog is drawn, at the regular size, scaled with the dialog's own. `None` is 32 ems of the document's text.
    pub max_width: Option<f32>,
}

impl DialogTokens {
    /// The narrowest a dialog of `size` is drawn.
    pub fn min_width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.min_width, 24.0)
    }

    /// The widest a dialog of `size` is drawn.
    pub fn max_width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.max_width, 32.0)
    }
}

/// What a dialog is to the person it opens for: a dialog they can set aside, or one that asks for an answer before work goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum DialogKind {
    /// A dialog that can be set aside: it draws a Close, and a press on the scrim closes it as Escape and Back do.
    #[default]
    Standard,
    /// A dialog that asks for an answer: it draws no Close and a press on the scrim leaves it up, so it is answered from its `footer`, or turned down with Escape or Back, which close it and run `on_close` as a cancel would. A reader hears it as an alert dialog.
    Alert,
}

impl DialogKind {
    pub(crate) fn role(self) -> Role {
        match self {
            Self::Standard => Role::Dialog,
            Self::Alert => Role::AlertDialog,
        }
    }

    fn press_away(self, own: PressAway) -> PressAway {
        match self {
            Self::Standard => own,
            Self::Alert => PressAway::Holds,
        }
    }

    pub(crate) fn shows_close(self) -> bool {
        self == Self::Standard
    }
}

/// Where the keyboard lands as a [`dialog`](crate::dialog) or a [`drawer`](crate::drawer) opens, unless a control it holds is marked `autofocus`, which it lands on instead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum InitialFocus {
    /// The first control of its body, else of its footer, else the panel itself. Opened by a finger, a first control that is a text field gives way to the panel, so the on-screen keyboard does not rise unasked.
    #[default]
    FirstControl,
    /// The panel itself, which shows no ring and which Tab leaves for the first control inside it: for one whose first control is no place to begin, or that holds something to read before acting.
    Panel,
}

/// A dialog centered over a scrim that dims the page, in the part of the window its bars and notch leave in view, for what has to be answered before going on. It holds its `title` beside a Close, a `description` under them when it has one, its `icon` on a tile before both when it has one, then its `children`, which scroll when the window is too short for them, and last its `footer`, the actions that answer it, which stay in view while the body scrolls.
///
/// It is built each time it opens, growing a little as it fades in over its scrim, and shrinks back as it fades out as it closes, already out of reach of the pointer, Tab and a reader, and is taken out once it has faded, so what it holds starts over on every open unless it is opened again while still fading; what has to last from one opening to the next is held by the caller. Close, Escape, Back or a press on the scrim closes it and runs `on_close`, while a press on the dialog stays there; `close` can leave the Close out and `press_away` keep a press on the scrim from closing it. Once it has finished opening it runs `on_opened`. Its `kind` can make it an [alert](DialogKind::Alert), which asks for an answer: it has no Close, and a press on the scrim leaves it up. It takes the keyboard as it opens where its `initial_focus` says: onto the first control of its body, else of its footer, else onto the dialog itself, which shows no ring and which Tab leaves for the first control inside it, or onto the dialog at once; a control inside marked `autofocus` takes it over either. It keeps Tab inside it, and as it closes gives the keyboard back to where it was.
///
/// It opens from the control in its `trigger` slot, when it has one, any control that joins it ([`TriggerMember`](crate::TriggerMember)), which it makes the control that opens it and gives the keyboard back to as it closes, or from its `control` alone.
///
/// A reader hears it as a dialog, or an alert dialog, named by its `title` and described by its `description`, the Close as a button named by `close_label`, and the control in its trigger as one that opens a dialog, expanded while it is open.
pub struct Props {
    /// Whether it is open: an [`OverlayName`](telar::OverlayName) anything on the same surface opens with [`open_overlay`](telar::open_overlay), each surface keeping its own, or a signal the caller holds, which a press on the trigger writes as well. `None` (the default) keeps its own, which only the trigger and the dialog itself change.
    #[props(some, into, default)]
    pub control: Option<OverlayControl>,
    /// The dialog's heading, shown beside its Close, and its name to a reader.
    #[props(into)]
    pub title: Reactive<String>,
    /// Where the title sits in the page's outline, [`HeadingLevel::One`] the page's own title.
    pub heading_level: HeadingLevel = HeadingLevel::Two,
    /// What the dialog is for, in a sentence: drawn quiet under its title, and what a reader hears the dialog described by. `None` (the default) draws and says nothing.
    #[props(into, default)]
    pub description: Reactive<Option<String>>,
    /// How large the dialog is drawn: its padding, widths, gaps and Close, as [`ControlSize`] works them out. Its title is a heading, whose size is the text's, and its body is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Run as the dialog opens, however it was opened, before what it holds is built.
    #[props(some, default)]
    pub on_open: Option<Handler>,
    /// Run each time the dialog has finished opening: once it has grown and faded in, or as it is built where motion plays instantly. A dialog closed before it got there has not opened.
    #[props(some, default)]
    pub on_opened: Option<Handler>,
    /// Run when the dialog closes, however it closes: its Close, Escape, Back, a press on the scrim, or its `control` set false.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// Draw a Close beside the title. On by default; turned off, Escape, Back and a press on the scrim still close it, for a dialog closed from its own `footer`. An [alert](DialogKind::Alert) never draws one.
    pub close_button: bool = true,
    /// What a press on the scrim does: [`PressAway::Dismisses`], the default, closes the dialog and runs `on_close`; [`PressAway::Holds`] leaves it up, for what a stray press must not throw away, closed from its `footer`, its Close, Escape or Back. An [alert](DialogKind::Alert) always holds.
    pub press_away: PressAway = PressAway::Dismisses,
    /// Where the keyboard lands as the dialog opens: its first control, the default, or the dialog itself. A control inside marked `autofocus` takes it over either, as a deletion's Cancel does.
    #[props(default)]
    pub initial_focus: InitialFocus,
    /// The name of the Close, drawn as a mark and named by these words to a reader and in its tooltip. `None` (the default) uses the localized `telar_components.close` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub close_label: Option<Reactive<String>>,
    /// Amends the paint of the dialog's card — its **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`DialogTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// What the dialog is: a [`Standard`](DialogKind::Standard) dialog, the default, which draws a Close and which a press on the scrim closes, or an [`Alert`](DialogKind::Alert), which asks for an answer, draws no Close and stays up when the scrim is pressed.
    #[props(default)]
    pub kind: DialogKind,
    /// What the dialog is about at a glance, drawn at an icon's size on a tile washed in its `tone` ([`TileTokens`](crate::TileTokens)), before its title and description; the tile and the icon follow the dialog's `size`. Not heard: the title names the dialog. `None` (the default) draws no tile.
    #[props(some, into, default)]
    pub icon: Option<Picture>,
    /// What the icon's color says: `ink`, the default, draws it in the ink of the dialog's text on a wash of that ink; a named tone or a color of the caller's marks what the dialog is about, as `danger` does a deletion.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::Const(Tone::Ink),
    /// What opens the dialog: a control that joins it ([`TriggerMember`](crate::TriggerMember)), a [`button`](crate::button) or a [`tag`](crate::tag) among them, which the dialog makes the control that opens it. Nothing by default, for a dialog its `control` opens.
    #[props(default)]
    pub trigger: Children,
    /// The dialog's body, under its title.
    #[props(default)]
    pub children: Children,
    /// The actions that answer the dialog, a row of [`button`](crate::button)s set at its end, under the body and out of its scroll. Nothing by default.
    #[props(default)]
    pub footer: Children,
}

let open = props.control.map_or_else(|| signal(false), OverlayControl::state);
let opener = TriggerContext::dialog(open);
let anchor: RwSignal<Option<NodeId>> = signal(None);
let size = props.size;
let heading_level = props.heading_level;
let kind = props.kind;
let tokens = memo(DialogTokens::current);
let openings = Openings::new(
    move || open.get(),
    props.on_open.clone(),
    props.on_close.clone(),
);
let dismiss = {
    let openings = openings.clone();
    Handler::from(move || {
        open.set(false);
        openings.end();
    })
};
let room = Room::new();
let backdrop = room.backdrop();
let fits = move || room.inside(tokens.get().pad(size));
let pad = memo(move || Clear::kept(backdrop.get()).plus(tokens.get().pad(size)));

[view]
col
    if props.trigger.is_handed()
        col node_id:anchor
            children props.trigger member_of:opener
    if openings.opened()
        overlay on_dismiss:(dismiss.clone()) press_away:(kind.press_away(props.press_away)) owned_by:anchor
            col grow:1 min_height:0 align:center justify:center node_id:backdrop
                    pad_top:($pad.top) pad_bottom:($pad.bottom) pad_start:($pad.start) pad_end:($pad.end)
                col absolute:fill fill:(shared::overlay()) input_transparent presence:fade
                dialog_card title:props.title heading_level:heading_level description:props.description kind:kind size:size
                        close:props.close initial_focus:props.initial_focus on_arrived:props.on_opened
                        pad:($tokens.pad(size)) corners:(BorderRadius::all($tokens.radius()))
                        on_close:dismiss close_label:props.close_label style:props.style
                        icon:props.icon tone:props.tone children:props.children footer:props.footer
                        min_width:($tokens.min_width(size).min(fits().width))
                        max_width:($tokens.max_width(size).min(fits().width)) max_height:(fits().height)
                        presence:(shared::motion::zooming())
