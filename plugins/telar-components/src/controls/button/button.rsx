[logic]
use crate::forms::form::context::FormContext;
use crate::layout::control_part::control_part::PartMember;
use crate::layout::framed::framed::{FramedContext, corner_in};
use crate::look::ToneLook;
use crate::overlays::tooltip::tooltip::side_beside_items;
use crate::shared::field_member::FieldMember;
use crate::shared::trigger::TriggerMember;
use crate::shared::{
    self, IconContent, IconContentProps, Mark, MarkBeside, MarkProps, icon_content, mark,
};
use crate::strings;
use crate::{TooltipProps, tooltip};
use telar::focus::{self, FocusId, ReachedBy, Role};
use telar::{
    AnyCommand, Axis, Binding, ControlSize, Handler, LinkTarget, Tone, Variant, use_membership,
};

/// A button's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role named beside it, read when the button paints, so a theme that moves the role still moves every button it has not given a value of its own.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct ButtonTokens {
    /// Corner radius. `None` is the theme's `radius_control`.
    #[token(or = shared::radius_control)]
    pub radius: Option<f32>,
    /// Space between the edge and the label at the regular size, scaled with the button's own. `None` is [`metrics::control_pad_x`](crate::metrics::control_pad_x).
    #[token(or = shared::control_pad_x, scaled)]
    pub pad_x: Option<f32>,
    /// Width of the outline variant's frame. `None` is the theme's `border_width_strong`.
    #[token(or = shared::border_width_strong)]
    pub border_width: Option<f32>,
    /// Weight of the label. `None` is the weight of the text around the button.
    pub label_weight: Option<u16>,
}

/// A control that acts when pressed, by pointer, by Enter or Space, or by a reader, named by its `label`.
///
/// Drawn in its tone and variant: a solid one is filled and steps its fill away from its ink under the pointer, a soft or outline one deepens a wash of its color, and a ghost one has no surface until the pointer rests on it. The label never wraps: a button names one action, so the layout around it gives way instead. It has no vertical padding, its line centered in the control height of its size, so it stands level with a field beside it.
///
/// With an `icon` it is drawn as the icon in place of its words, in a square as tall as the button, and a tooltip shows the label, which stays its name. With a `command` it runs what an application binds elsewhere, and shows the keys that run it in that tooltip, or in a tooltip of its own on a button drawn as words. `selected` or `on_toggle` makes it a toggle button, as they make a `tag` a filter.
///
/// With `to` it goes somewhere when pressed, as a [`link`](crate::link) does, and is drawn as a button all the same: a call to action that leaves this view. A reader hears a link named by the label, and one that leaves the application is named an external link and drawn with an arrow after its label, as a `link` is, a web page gets a link it can open in a new tab, and Ctrl, Cmd or Shift on the press ask for a view beside this one.
///
/// While `loading`, a spinner takes the place of what `leading` holds, a press does nothing, and a reader hears it busy; it keeps its focus, so the person who pressed it is not moved.
///
/// Inside a [`toolbar`](crate::toolbar) it is one of the toolbar's items, reached with its arrows, rather than a Tab stop of its own, and in one running down its tooltip stands beside it rather than below. One in a menu's trigger there opens the menu on the downward arrow while the toolbar's cursor rests on it, as it does holding focus of its own. Built by a control as a part of it ([`ControlPartContext`](crate::ControlPartContext)), as a text input's clear button is, it is no Tab stop either: a reader finds it by its name and presses it, and the keyboard stays with the control. In the `action` of a list's or a tree's row it is a cell of the grid the rows make, reached with its arrows ([`PartMember`](crate::PartMember)).
///
/// In the `trigger` slot of a component, a [`menu`](crate::menu), a [`popover`](crate::popover), a [`dialog`](crate::dialog) or a [`collapsible`](crate::collapsible) among them, it joins it as every control there does ([`TriggerMember`]): a press opens and shuts what the component shows, before its own `on_press` runs, and a reader hears it expanded while that is open and pointing at it; under an overlay, as a button that opens a menu or a dialog. Under a menu it also opens on the downward arrow and draws the mark that says it drops something, unless it is drawn as an icon. In the trigger of a [`menubar`](crate::menubar)'s menu it is one of the bar's items: heard as a menu item that opens a menu, drawing no mark, and held in the theme's wash while its menu shows when it is a ghost. Under a collapsible it draws the [`disclosure_chevron`](crate::disclosure_chevron) after what it holds, down while what it shows is shut and up while it is open, unless it is drawn as an icon, and it is disabled while the collapsible is, in addition to while it is itself. Its `open_mark` replaces either mark, or leaves it out. What its `leading` and `trailing` hold is no part of the trigger ([`TriggerMember::slot`]): a control there opens nothing.
///
/// Set at the edge of a framed box, one that makes it a member through a [`FramedContext`] as a text input's `leading` and `trailing` do, its corners are concentric with the frame's: rounded to the frame's radius less the space between them, in place of its own.
#[props(former(color = tone, pressed = selected, shortcut = "write `command:`, a command some box binds: it gives the keys, and the label where none is written"))]
pub struct Props {
    /// What the button is called: the words drawn on it, or with an `icon` the words its tooltip shows, and always its name to assistive technology. A button with a `command` that writes none is called what the command is.
    #[props(into)]
    pub label: Reactive<String>,
    /// Drawn in place of the label, in a square button: an icon, `set:name` (`icon:"lucide:search"`), drawn as the `icon` tag of `telar-icons` draws it; or one of the catalog's marks (`icon:Mark::Close`), drawn as the theme maps it.
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    /// The command a press runs, after the button's own `on_press`, which some box binds with `commands:` (`command:Edit::Save`): it gives the button its label where none is written, shows the keys that run it in the button's tooltip as the platform writes them and announces them, and disables the button while it cannot run or nothing the button reaches binds it. It acts on what held the keyboard before the button, which takes it back after a press by a pointer: Copy acts on the field being typed into. A `selected` beside it says whether what the command turns on is on, and is the command's to change. Cannot be set with `on_toggle`, `to` or `submit`: what a press does is the command's to say.
    #[props(some, into, default, fills(label), excludes(on_toggle, to, submit))]
    pub command: Option<AnyCommand>,
    /// What the button's color says: a named tone, or a color of the caller's (`tone:$theme.brand`, `tone:#ff8800`), from which every state and the ink are worked out alike. `ink` is the ink of the text around it, for a button that reads as part of what it sits in, as a toolbar's do.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// How large the button is drawn: its height, padding, gaps and label, and the marks after the label (the caret, the disclosure chevron, the arrow of a link that leaves the application), as [`ControlSize`] works them out. A small one drawn as an icon is the smallest pointer target, so it fits a tag's `action` without making the tag taller.
    #[props(default)]
    pub size: ControlSize,
    /// How the button carries its color.
    #[props(default)]
    pub variant: Variant,
    /// What sits before the label, in the label's ink: an `icon`. A spinner stands in its place while the button is loading.
    #[props(default)]
    pub leading: Children,
    /// What sits after the label, in the label's ink: an `icon`, a `kbd`.
    #[props(default)]
    pub trailing: Children,
    /// What stands in place of the mark saying it opens something, in a component's `trigger` slot, built from whether that is open now: an `icon` that is one while it is and another while it is not (`slot:"open_mark" with:open`), set where the mark stands and hidden from readers as it is. Drawn as an `icon`, the button has no room for a mark, its own or this. Not handed (the default), the mark is the catalog's; [`Template::empty`](telar::Template::empty) leaves it out.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// Makes the button a toggle button bound to this state, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which a press flips: drawn in its variant and tone while on, and in a neutral frame while off; a soft one is framed in its tone while on as well, and a ghost one has no frame, and is held in the theme's wash while on. `None` with an `on_toggle` is a toggle that keeps its own state, starting off.
    #[props(some, into, default)]
    pub selected: Option<Binding<bool>>,
    /// Makes the button a toggle button too, and fires with the new state on every press.
    #[props(some, default)]
    pub on_toggle: Option<Handler<fn(bool)>>,
    /// Whether the button is at work on its last press: a spinner in place of `leading`, no press taken, and a reader told it is busy.
    #[props(into, default)]
    pub loading: Reactive<bool>,
    /// Makes the button a link to where it goes, followed on a press or on Enter once `on_press` has run, and not on Space, which does not follow a link; in the panel of a [`navigation_menu`](crate::navigation_menu), following it puts the panel away. Cannot be set with `selected`, `on_toggle` or `loading`: a link has no on/off state, and goes where it points rather than waiting on its press.
    #[props(some, into, default, excludes(selected, on_toggle, loading))]
    pub to: Option<LinkTarget>,
    /// Makes the button submit the [`form`](crate::form) around it on a press, once `on_press` has run: the form's `on_submit` runs while nothing in it is wrong. Outside a form it submits nothing. Cannot be set with `selected`, `on_toggle` or `to`: a submit has no on/off state and goes nowhere of its own.
    #[props(default, excludes(selected, on_toggle, to))]
    pub submit: bool,
    /// Whether the button is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled unless it goes somewhere (`to`), it takes no pointer, key or assistive press, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Runs when the button is pressed, unless it is loading, handed the [`Press`]: whether a `to` then opens in place or beside.
    #[props(some, default)]
    pub on_press: Option<Handler<fn(Press)>>,
    /// Amends the paint of the button's box — its **principal surface** — at rest, hovered, pressed and disabled. See [`telar::amend_surface`] for when a theme token or [`ButtonTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let variant = props.variant;
let icon = props.icon.clone();
let square = icon.is_some();
let drawn = matches!(icon, Some(IconContent::Drawn(_)));
let toggle = shared::toggle_state(&props.selected, &props.on_toggle);
let held: RwSignal<Option<FocusId>> = signal(None);
let opener = TriggerMember::find();
let leading = TriggerMember::slot(&props.leading);
let trailing = TriggerMember::slot(&props.trailing);
opener.claim(held);
let command = props.command.clone();
let own = {
    let (own, stuck) = (props.disabled, shared::cannot_run(command.as_ref(), held));
    Reactive::of(move || own.get() || stuck.get())
};
let own = match props.to.is_some() {
    true => own,
    false => Reactive::of(FieldMember::find().disabled(own)),
};
let unavailable = opener.disabled(own);
let part = PartMember::find();
let reach = part.reached_by(held, move || !unavailable());
let hint_side = side_beside_items(part.axis().unwrap_or(Axis::Horizontal));
let open_mark = match square {
    true => Children::default(),
    false => opener.mark(props.open_mark, size, MarkBeside::Control),
};
let answer = opener.on_key();
let kept = opener.consumes();
if let Some(answer) = answer {
    part.hears(answer, move || kept().unwrap_or_default());
}
let role = opener.role(Role::Button);
let framed = use_membership::<FramedContext>();
if let Some(frame) = &framed {
    frame.stands(move || shared::control_height(size));
}
let form = props.submit.then(use_membership::<FormContext>).flatten();
let press = {
    let (loading, on_press, on_toggle) = (props.loading, props.on_press, props.on_toggle);
    let command = command.clone();
    let flips = toggle.filter(|_| command.is_none());
    move |pressed: Press| {
        part.pressed();
        if loading.get() {
            return;
        }
        if let Some(selected) = &flips {
            shared::flip(selected, on_toggle.as_ref());
        }
        opener.press();
        if let Some(on_press) = &on_press {
            on_press.run(pressed);
        }
        if let Some(form) = &form {
            form.submit();
        }
        if let Some(command) = &command {
            telar::run_command(command, held.peek().and_then(focus::node_of), pressed.by);
        }
    }
};
let hint = square.then(|| props.label);
let keys = command.as_ref().and_then(AnyCommand::shown_keys);
let look = ToneLook {
    tone: props.tone,
    variant,
    selected: toggle,
    held: Reactive::of(move || opener.held()),
    interactive: true,
};
let leaves = {
    let to = props.to.clone();
    move || to.as_ref().is_some_and(LinkTarget::leaves)
};
let tokens = memo(ButtonTokens::current);
let corner = move || {
    corner_in(
        framed.as_ref(),
        tokens.get().radius(),
        shared::control_height(size),
    )
};
// Drawn content fills the square as the caller sized it, so its own size sets how far it stands from the edge.
let face = memo(
    move || match shared::face(size, square, tokens.get().pad_x(size)) {
        face if drawn => shared::Face {
            pad_x: 0.0,
            pad_y: 0.0,
            ..face
        },
        face => face,
    },
);

[view]
tooltip text:hint shortcut:keys names_trigger size:size side:hint_side
    row align:center justify:center gap:(shared::gap_sm(size)) min_height:(shared::control_height(size))
            pad_x:($face.pad_x) pad_y:($face.pad_y) min_width:($face.min_width)
            text_wrap:nowrap font_size:($face.font_scale)em
            look:look radius:(corner()) stroke_width:($tokens.border_width())
            color:(if unavailable() { shared::muted() } else { look.ink($text.ink) })
            disabled_style(fill:(look.disabled_fill()) stroke:(look.disabled_frame()))
            role:(role.clone()) disabled:(unavailable()) busy:$props.loading toggled:toggle surface:props.style
            reached_by:reach
            command:(command.clone()) track_focus_id:held a11y_label:(shared::link_name($props.label, leaves()))
            to:props.to on_key:answer consumes_keys:(kept()) on_press:press
        if $props.loading
            spinner label:(strings::text(strings::LOADING)) label_hidden size:size a11y:hidden
        else
            children leading
        if let Some(icon) = icon.clone()
            icon_content icon:icon size:size
        else
            text "{$props.label}" font_weight:($tokens.label_weight)
        children trailing
        if leaves() && !square
            mark name:Mark::External size:size
        children open_mark
