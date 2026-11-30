[logic]
use crate::shared::{self, Picture, PictureProps, picture};
use crate::look::ToneLook;
use crate::shared::scrim::Room;
use crate::strings;
use crate::overlays::trigger::trigger::TriggerContext;
use telar::{
    ControlSize, NodeId, OverlayControl, PressAway, Role, Tone, Variant,
};

/// A dialog's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role or measure named beside it, read when the dialog paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct DialogTokens {
    /// Corner radius. `None` is the theme's `radius_dialog`.
    #[token(or = shared::radius_dialog)]
    pub radius: Option<f32>,
    /// Space between the dialog's edge and its content, and between the dialog and the window's edge, at the regular size, scaled with the dialog's own. `None` is [`metrics::gap_xl`](crate::metrics::gap_xl).
    #[token(or = shared::gap_xl, scaled)]
    pub pad: Option<f32>,
    /// The narrowest the dialog is drawn, at the regular size, scaled with the dialog's own. `None` is 24 ems of the document's text.
    pub min_width: Option<f32>,
    /// The widest the dialog is drawn, at the regular size, scaled with the dialog's own. `None` is 32 ems of the document's text.
    pub max_width: Option<f32>,
    /// The side of the badge the dialog's `icon` is drawn on, at the regular size, scaled with the dialog's own. `None` is [`metrics::control_height`](crate::metrics::control_height).
    #[token(or = shared::control_height, scaled)]
    pub badge: Option<f32>,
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
    fn role(self) -> Role {
        match self {
            Self::Standard => Role::Dialog,
            Self::Alert => Role::AlertDialog,
        }
    }

    fn press_away(self) -> PressAway {
        match self {
            Self::Standard => PressAway::Dismisses,
            Self::Alert => PressAway::Holds,
        }
    }

    fn shows_close(self) -> bool {
        self == Self::Standard
    }
}

/// A dialog centered over a scrim that dims the page, for what has to be answered before going on. It holds its `title` beside a Close, a `description` under them when it has one, its `icon` on a badge before both when it has one, then its `children`, which scroll when the window is too short for them, and last its `footer`, the actions that answer it, which stay in view while the body scrolls.
///
/// It is built each time it opens and taken out as it closes, so what it holds starts over on every open; what has to last from one opening to the next is held by the caller. Close, Escape, Back or a press on the scrim closes it and runs `on_close`, while a press on the dialog stays there. Its `kind` can make it an [alert](DialogKind::Alert), which asks for an answer: it has no Close, and a press on the scrim leaves it up. It takes the keyboard as it opens: onto the first control of its body, else of its footer, else onto the dialog itself, which shows no ring and which Tab leaves for the first control inside it. It keeps Tab inside it, and as it closes gives the keyboard back to where it was.
///
/// It opens from the [`button`](crate::button) in its `trigger` slot, when it has one, which it makes the control that opens it and gives the keyboard back to as it closes, or from its `control` alone.
///
/// A reader hears it as a dialog, or an alert dialog, named by its `title` and described by its `description`, the Close as a button named by `close_label`, and the button in its trigger as one that opens a dialog, expanded while it is open.
pub struct Props {
    /// Whether it is open: an [`OverlayName`](telar::OverlayName) anything on the same surface opens with [`open_overlay`](telar::open_overlay), each surface keeping its own, or a signal the caller holds, which a press on the trigger writes as well. `None` (the default) keeps its own, which only the trigger and the dialog itself change.
    #[props(some, into, default)]
    pub control: Option<OverlayControl>,
    /// The dialog's heading, shown beside its Close, and its name to a reader.
    #[props(into, default)]
    pub title: Reactive<String>,
    /// What the dialog is for, in a sentence: drawn quiet under its title, and what a reader hears the dialog described by. `None` (the default) draws and says nothing.
    #[props(some, into, default)]
    pub description: Option<Reactive<String>>,
    /// How large the dialog is drawn: its padding, widths, gaps and Close, as [`ControlSize`] works them out. Its title is a heading, whose size is the text's, and its body is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Runs after the dialog closes on its own: from its Close, Escape, Back or a press on the scrim.
    #[props(some, default)]
    pub on_close: Option<Handler>,
    /// The name of the Close, drawn as a mark and named by these words to a reader and in its tooltip. `None` (the default) uses the localized `telar_components.close` message, which an application can override in its catalog.
    #[props(some, into, default)]
    pub close_label: Option<Reactive<String>>,
    /// The dialog's surface color. `None` (the default) is the theme's `surface`.
    #[props(some, into, default)]
    pub color: Option<Reactive<Color>>,
    /// Amends the paint of the dialog's card — its **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`DialogTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// What the dialog is: a [`Standard`](DialogKind::Standard) dialog, the default, which draws a Close and which a press on the scrim closes, or an [`Alert`](DialogKind::Alert), which asks for an answer, draws no Close and stays up when the scrim is pressed.
    #[props(default)]
    pub kind: DialogKind,
    /// What the dialog is about at a glance, drawn at an icon's size on a badge washed in its `tone`, before its title and description; the badge and the icon follow the dialog's `size`. Not heard: the title names the dialog. `None` (the default) draws no badge.
    #[props(some, into, default)]
    pub icon: Option<Picture>,
    /// What the icon's color says: `ink`, the default, draws it in the ink of the dialog's text on a wash of that ink; a named tone or a color of the caller's marks what the dialog is about, as `danger` does a deletion.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::Const(Tone::Ink),
    /// What opens the dialog: a [`button`](crate::button), which the dialog makes the control that opens it. Nothing by default, for a dialog its `control` opens.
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
let kind = props.kind;
let tokens = memo(DialogTokens::current);
let badge = ToneLook::shown(props.tone.clone(), Variant::Soft);
let dismiss = {
    let on_close = props.on_close.clone();
    Handler::from(move || {
        open.set(false);
        if let Some(on_close) = &on_close {
            on_close.run();
        }
    })
};
let close_label = {
    let label = props.close_label.clone();
    move || label.as_ref().map_or_else(|| strings::text(strings::CLOSE), |label| label.get())
};
let described = {
    let description = props.description.clone();
    move || description.as_ref().map(|description| description.get())
};
let room = Room::new();
let backdrop = room.backdrop();
let fits = move || room.inside(tokens.get().pad(size));

[view]
col
    if props.trigger.is_handed()
        col node_id:anchor
            children props.trigger member_of:opener
    if $open
        overlay on_dismiss:(dismiss.clone()) press_away:(kind.press_away()) owned_by:anchor
            col grow:1 min_height:0 align:center justify:center pad:($tokens.pad(size))
                    fill:(shared::overlay()) node_id:backdrop
                col gap:(shared::gap_lg(size)) pad:($tokens.pad(size))
                        min_width:($tokens.min_width(size).min(fits().width))
                        max_width:($tokens.max_width(size).min(fits().width)) max_height:(fits().height)
                        fill:(shared::resolve(&props.color, shared::surface)) stroke:(shared::border())
                        stroke_width:(shared::border_width()) radius:($tokens.radius())
                        surface:(props.style.clone()) role:(kind.role()) takes_focus a11y_label:$props.title described:(described()) input_opaque
                    col gap:(shared::gap_sm(size))
                        row align:start gap:(shared::gap_lg(size))
                            if let Some(icon) = props.icon.clone()
                                col shrink:0 width:($tokens.badge(size)) height:($tokens.badge(size))
                                        radius:(shared::radius_control()) align:center justify:center
                                        fill:(badge.fill($text.ink)) color:(badge.ink($text.ink)) a11y:hidden
                                    picture icon:icon size:size
                            col grow:1 shrink:1 min_width:0 gap:(shared::gap_sm(size))
                                row align:center justify:between gap:(shared::gap_lg(size))
                                    heading text:$props.title
                                    if kind.shows_close()
                                        button icon:Mark::Close label:(close_label()) variant:ghost tone:ink size:size
                                                on_press:(dismiss.clone())
                                if let Some(description) = props.description.clone()
                                    text "{$description}" color:(shared::muted()) a11y:hidden
                    if props.children.is_handed()
                        scroll shrink:1 a11y_label:$props.title
                            col gap:(shared::gap_lg(size)) focus_start
                                children props.children
                    if props.footer.is_handed()
                        row justify:end wrap gap:(shared::gap_md(size)) focus_start
                            children props.footer
