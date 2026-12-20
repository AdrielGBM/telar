[logic]
use crate::forms::form::context::FormContext;
use crate::layout::control_part::control_part::ControlPartContext;
use crate::layout::framed::framed::{FramedContext, corner_in};
use crate::layout::joined::joined::{JoinedContext, JoinedPlace};
use crate::look::ToneLook;
use crate::shared::trigger::TriggerContext;
use crate::shared::{self, GlyphProps, Mark, Picture, PictureProps, glyph, picture};
use crate::strings;
use crate::{TooltipProps, tooltip};
use telar::focus::{FocusId, ReachedBy};
use telar::{
    Binding, ControlSize, Handler, ItemCursor, Key, KeySequence, LinkTarget, Tone, Variant,
    use_membership,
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
}

/// A control that acts when pressed, by pointer, by Enter or Space, or by a reader, named by its `label`.
///
/// Drawn in its tone and variant: a solid one is filled and steps its fill away from its ink under the pointer, a soft or outline one deepens a wash of its color, and a ghost one has no surface until the pointer rests on it. The label never wraps: a button names one action, so the layout around it gives way instead. It has no vertical padding, its line centered in the control height of its size, so it stands level with a field beside it.
///
/// With an `icon` it is drawn as the icon in place of its words, in a square as tall as the button, and a tooltip shows the label, which stays its name. A `shortcut` is shown in that tooltip, or in a tooltip of its own on a button drawn as words, and announced. `selected` or `on_toggle` makes it a toggle button, as they make a `tag` a filter.
///
/// With `to` it goes somewhere when pressed, as a [`link`](crate::link) does, and is drawn as a button all the same: a call to action that leaves this view. A reader hears a link named by the label, and one that leaves the application is named an external link and drawn with an arrow after its label, as a `link` is, a web page gets a link it can open in a new tab, and Ctrl, Cmd or Shift on the press ask for a view beside this one.
///
/// While `loading`, a spinner takes the place of what `leading` holds, a press does nothing, and a reader hears it busy; it keeps its focus, so the person who pressed it is not moved.
///
/// Inside a [`toolbar`](crate::toolbar) it is one of the toolbar's items, reached with its arrows, rather than a Tab stop of its own. Built by a control as a part of it ([`ControlPartContext`](crate::ControlPartContext)), as a text input's clear button is, it is no Tab stop either: a reader finds it by its name and presses it, and the keyboard stays with the control.
///
/// Inside a group that joins controls into one shape, one that makes it a member through a [`JoinedContext`], it is one of the group's members: square on the sides that meet a neighbor, with no frame of its own on the side that meets the one before it.
///
/// In the `trigger` slot of a [`menu`](crate::menu), a [`popover`](crate::popover) or a [`collapsible`](crate::collapsible), one that makes it a member through a [`TriggerContext`], a press opens and shuts what it drops or what the collapsible holds, after its own `on_press`, and a reader hears it expanded while that is open and pointing at it; under a menu or a popover, as a button that opens a menu or a dialog. Under a menu it also opens on the downward arrow and draws the mark that says it drops something, unless it is drawn as an icon. Under a collapsible it is disabled while the collapsible is, in addition to while it is itself.
///
/// Set at the edge of a framed box, one that makes it a member through a [`FramedContext`] as a text input's `leading` and `trailing` do, its corners are concentric with the frame's: rounded to the frame's radius less the space between them, in place of its own.
pub struct Props {
    /// What the button is called: the words drawn on it, or with an `icon` the words its tooltip shows, and always its name to assistive technology.
    #[props(into)]
    pub label: Reactive<String>,
    /// Drawn in place of the label, in a square button: an icon, `set:name` (`icon:"lucide:search"`), which `telar-icons` draws under the `icons` feature and a Unicode glyph read from its name stands in for without it; or one of the catalog's marks (`icon:Mark::Close`), drawn in every build as the theme maps it.
    #[props(some, into, default)]
    pub icon: Option<Picture>,
    /// The key binding that runs the same command, written portably as [`KeySequence`] reads it (`"Mod+S"`), shown in the button's tooltip as the platform writes it and announced with it.
    #[props(some, into, default)]
    pub shortcut: Option<KeySequence>,
    /// What the button's color says: a named tone, or a color of the caller's (`tone:$theme.brand`, `tone:#ff8800`), from which every state and the ink are worked out alike. `ink` is the ink of the text around it, for a button that reads as part of what it sits in, as a toolbar's do.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// How large the button is drawn: its height, padding, gaps and label, as [`ControlSize`] works them out. A small one drawn as an icon is the smallest pointer target, so it fits a tag's `action` without making the tag taller.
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
    /// Makes the button a toggle button bound to this state, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which a press flips: drawn in its variant and tone while on, and in a neutral frame while off; a soft one is framed in its tone while on as well, and a ghost one has no frame, and is held in the theme's wash while on. `None` with an `on_toggle` is a toggle that keeps its own state, starting off.
    #[props(some, into, default)]
    pub selected: Option<Binding<bool>>,
    /// Makes the button a toggle button too, and fires with the new state on every press.
    #[props(some, default)]
    pub on_toggle: Option<Handler<fn(bool)>>,
    /// Whether the button is at work on its last press: a spinner in place of `leading`, no press taken, and a reader told it is busy.
    #[props(into, default)]
    pub loading: Reactive<bool>,
    /// Makes the button a link to where it goes, followed on a press or on Enter once `on_press` has run, and not on Space, which does not follow a link. Cannot be set with `selected`, `on_toggle` or `loading`: a link has no on/off state, and goes where it points rather than waiting on its press.
    #[props(some, into, default, excludes(selected, on_toggle, loading))]
    pub to: Option<LinkTarget>,
    /// Makes the button submit the [`form`](crate::form) around it on a press, once `on_press` has run: the form's `on_submit` runs while nothing in it is wrong. Outside a form it submits nothing. Cannot be set with `selected`, `on_toggle` or `to`: a submit has no on/off state and goes nowhere of its own.
    #[props(default, excludes(selected, on_toggle, to))]
    pub submit: bool,
    /// Whether the button is unavailable. While true it takes no pointer, key or assistive press, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Runs when the button is pressed, unless it is loading.
    #[props(some, default)]
    pub on_press: Option<Handler>,
    /// Amends the paint of the button's box — its **principal surface** — at rest, hovered, pressed and disabled. See [`telar::SurfaceStyle`] for when a theme token or [`ButtonTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
}

/// What a disabled button shows in place of its tone: the theme's `muted`, as a wash where the variant is filled and as the frame where it is outlined, so it reads as present but out of reach.
fn disabled_fill(variant: Variant) -> Option<Color> {
    match variant {
        Variant::Solid | Variant::Soft => {
            Some(shared::muted().with_alpha(shared::held_wash().a))
        }
        Variant::Outline | Variant::Ghost => None,
    }
}
fn disabled_frame(variant: Variant) -> Option<Color> {
    match variant {
        Variant::Outline => Some(shared::muted()),
        Variant::Solid | Variant::Soft | Variant::Ghost => None,
    }
}

let size = props.size;
let variant = props.variant;
let icon = props.icon.clone();
let square = icon.is_some();
let drawn = matches!(icon, Some(Picture::Drawn(_)));
let toggle = shared::toggle_state(&props.selected, &props.on_toggle);
let held: RwSignal<Option<FocusId>> = signal(None);
let opener = use_membership::<TriggerContext>();
if let Some(opener) = &opener {
    opener.claim(held);
}
let unavailable = {
    let (own, opener) = (props.disabled.clone(), opener.clone());
    move || own.get() || opener.as_ref().is_some_and(TriggerContext::disabled)
};
let item = use_membership::<ItemCursor>().map(|toolbar| {
    let unavailable = unavailable.clone();
    let member = toolbar.claim(move || !unavailable(), held);
    (toolbar, member)
});
let joined = use_membership::<JoinedContext>().map(|group| {
    let toggle = toggle.clone();
    // A toggle that is on fills or frames itself in its tone, so it takes the lines beside it; a ghost one has no frame to take.
    let marked =
        move || variant != Variant::Ghost && toggle.as_ref().is_some_and(|on| on.get());
    group.claim(held, marked)
});
let caret = !square && opener.as_ref().is_some_and(TriggerContext::caret);
let answer = opener
    .clone()
    .map(|opener| move |key: &Key| opener.key(key));
let kept = {
    let opener = opener.clone();
    move || opener.as_ref().and_then(TriggerContext::consumes)
};
let framed = use_membership::<FramedContext>();
if let Some(frame) = &framed {
    frame.stands(move || shared::control_height(size));
}
let surface = JoinedPlace::surface(joined.as_ref(), props.style.clone());
let reach = item
    .clone()
    .map(|(toolbar, member)| ReachedBy::from(move || toolbar.reach(member)))
    .or_else(|| use_membership::<ControlPartContext>().map(|_| ReachedBy::Control));
let at_cursor = {
    let item = item.clone();
    move || {
        item.as_ref()
            .is_some_and(|(toolbar, member)| toolbar.shows_cursor_at(*member))
    }
};
let form = props.submit.then(use_membership::<FormContext>).flatten();
let press = {
    let (loading, on_press, on_toggle, toggle, opener, form) = (
        props.loading.clone(),
        props.on_press.clone(),
        props.on_toggle.clone(),
        toggle.clone(),
        opener.clone(),
        form,
    );
    move || {
        if let Some((toolbar, member)) = &item {
            toolbar.select(*member);
        }
        if loading.get() {
            return;
        }
        if let Some(selected) = &toggle {
            shared::flip(selected, on_toggle.as_ref());
        }
        if let Some(opener) = &opener {
            opener.press();
        }
        if let Some(on_press) = &on_press {
            on_press.run();
        }
        if let Some(form) = &form {
            form.submit();
        }
    }
};
let hint = square.then(|| props.label.clone());
let chord = props
    .shortcut
    .as_ref()
    .and_then(KeySequence::chord)
    .cloned();
let look = ToneLook {
    tone: props.tone.clone(),
    variant,
    selected: toggle.clone(),
    interactive: true,
};
let leaves = {
    let to = props.to.clone();
    move || to.as_ref().is_some_and(LinkTarget::leaves)
};
let tokens = memo(ButtonTokens::current);
let corner = {
    let framed = framed.clone();
    move || {
        corner_in(
            framed.as_ref(),
            tokens.get().radius(),
            shared::control_height(size),
        )
    }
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
tooltip text:hint shortcut:props.shortcut names_trigger size:size
    row align:center justify:center gap:(shared::gap_sm(size)) min_height:(shared::control_height(size))
            pad_x:($face.pad_x) pad_y:($face.pad_y) min_width:($face.min_width)
            text_wrap:nowrap font_size:($face.font_scale)em
            look:look radius:(corner()) stroke_width:($tokens.border_width())
            color:(if unavailable() { shared::muted() } else { look.ink($text.ink) })
            disabled_style(fill:(disabled_fill(variant)) stroke:(disabled_frame(variant)))
            role:button disabled:(unavailable()) busy:$props.loading toggled:toggle surface:surface
            reached_by:reach keyboard_cursor:((at_cursor() && !unavailable()).then(shared::focus_ring))
            keyboard_shortcut:(chord.clone()) focus_id:held a11y_label:(shared::link_name($props.label, leaves()))
            to:props.to on_key:answer consumes_keys:(kept()) on_press:press
        if $props.loading
            spinner label:(strings::text(strings::LOADING)) label_hidden size:size a11y:hidden
        else
            children props.leading
        if let Some(icon) = icon.clone()
            picture icon:icon size:size
        else
            text "{$props.label}"
        children props.trailing
        if leaves() && !square
            glyph shape:Mark::External
        if caret
            glyph shape:Mark::ChevronDown
