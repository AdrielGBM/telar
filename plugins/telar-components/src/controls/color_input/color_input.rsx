[logic]
use std::cell::Cell;
use std::rc::Rc;

use crate::controls::color_picker::color_picker::{chip, hex_of};
use crate::shared::Mark;
use crate::shared::field_member::FieldMember;
use crate::{LabelPlacement, TextInputTokens, shared, strings};
use telar::focus::{self, FocusId};
use telar::{Align, Characters, Key, ModifiersState, NamedKey, NodeId};

/// A field a color is typed into as hex, that opens a [`color_picker`](crate::color_picker) to pick one instead: a framed box, as a [`text_input`](crate::text_input)'s, holding a chip of the color, its hex after a `#`, and a button that opens the picker in a [`popover`](crate::popover) under it. For a form, where a whole picker standing open would take the room of every field around it.
///
/// The hex takes hex digits alone, six, or eight with [`alpha`](Self::alpha) for the opacity after the color, and the color changes as soon as they are all typed; Enter, or leaving the field, also takes three or four, a digit a channel, and puts back the color's own hex over anything that is no color, as Escape does. A reader calls the field by its `label` and hears the hex as its value. The button, or Down in the field, opens the picker, which takes the keyboard; Escape or a press away closes it, and the keyboard comes back to the button.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
pub struct Props {
    /// The bound color. `None` (the default) is uncontrolled, starting at the theme accent.
    #[props(some, into, default)]
    pub value: Option<Binding<Color>>,
    /// Offers the picker's opacity slider, and shows the color's alpha in its hex while it is not opaque. On by default.
    #[props(default = true)]
    pub alpha: bool,
    /// A small caption stacked above the frame, and what a reader calls the field and the picker it opens.
    #[props(into)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the frame (the default) or beside it, at its start. Beside it inside a [`field_group`](crate::field_group), every such caption takes the widest one's width, so the frames line up.
    #[props(default)]
    pub label_placement: LabelPlacement,
    /// What qualifies the caption, drawn after it on its line. Not part of the name a reader calls the field by: heard after what describes it.
    #[props(default)]
    pub label_note: Children,
    /// Leaves the caption undrawn while it stays the name a reader hears. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// What sits in the frame before the chip of the color, in the input's ink: a mark, an `icon`, a `spinner`. It stands as far from the frame's side as from its top and bottom, centered in a square at least an icon wide.
    #[props(default)]
    pub leading: Children,
    /// What sits in the frame after the hex, before the button that opens the picker, in the input's ink: a mark, an `icon`, or a control such as a `button`, built as a member of the frame ([`FramedContext`](crate::FramedContext)), so a `button` there rounds its corners concentric with the frame's.
    #[props(default)]
    pub trailing: Children,
    /// What the field's color says: a named tone, or a color of the caller's (`tone:$theme.brand`), which its caret and the selection in its hex are drawn in. The hex keeps the ink of the region around it. Without one the caret takes the text's own color and the selection the theme's `selection` band, as static text's does.
    #[props(some, into, default)]
    pub tone: Option<Reactive<Tone>>,
    /// How large the field and its picker are drawn: the frame's height, padding, text and chip, the caption, and the picker, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the field is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it does not open, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Fires with the color every change makes, typed or picked.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Color)>>,
    /// Amends the paint of the frame, the field's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// The swatches the picker offers: [`toggle_item`](crate::toggle_item)s whose value is a `Color`, as a [`color_picker`](crate::color_picker)'s children are.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let alpha = props.alpha;
let value = props
    .value
    .unwrap_or_else(|| signal(shared::accent()).into());
let open = signal(false);
let note: RwSignal<Option<NodeId>> = signal(None);
let member = FieldMember::find();
{
    let value = value.clone();
    member.holds(move || value.get());
}
let unavailable = member.disabled(props.disabled.clone());
let invalid = member.invalid();
let described = member.description();
let required = member.required();
let digits = move |color: Color| hex_of(color, alpha).trim_start_matches('#').to_string();
let draft = signal(digits(value.peek()));
let held = signal(None::<FocusId>);
effect({
    let value = value.clone();
    move || {
        let shown = digits(value.get());
        if !untrack(|| draft.with(|typed| typed.eq_ignore_ascii_case(&shown))) {
            draft.set(shown);
        }
    }
});
let take: Rc<dyn Fn(&str) -> bool> = {
    let (on_change, value) = (props.on_change.clone(), value.clone());
    Rc::new(move |typed: &str| {
        let Some(color) = Color::from_hex(typed) else {
            return false;
        };
        let color = if alpha {
            color
        } else {
            color.with_alpha(value.peek().a)
        };
        if !digits(color).eq_ignore_ascii_case(&digits(value.peek())) {
            value.set(color);
            if let Some(on_change) = &on_change {
                on_change.run(color);
            }
        }
        true
    })
};
effect({
    let take = Rc::clone(&take);
    move || {
        let typed = draft.get();
        if typed.len() == 6 || (alpha && typed.len() == 8) {
            untrack(|| take(&typed));
        }
    }
});
let settle: Rc<dyn Fn()> = {
    let (take, value) = (Rc::clone(&take), value.clone());
    Rc::new(move || {
        take(&draft.peek());
        draft.set(digits(value.peek()));
    })
};
let left = Cell::new(false);
effect({
    let settle = Rc::clone(&settle);
    move || {
        let typing = held.get().is_some_and(focus::is_focused);
        if left.replace(typing) && !typing {
            untrack(|| settle());
        }
    }
});
let submit = {
    let settle = Rc::clone(&settle);
    Handler::from(move || settle())
};
let cancel = {
    let value = value.clone();
    Handler::from(move || draft.set(digits(value.peek())))
};
let keys = move |key: &Key, modifiers: ModifiersState| {
    let opens = matches!(key, Key::Named(NamedKey::ArrowDown))
        && (modifiers.is_plain() || modifiers == shared::ALT);
    if opens {
        open.set(true);
    }
    opens
};
let swatch = {
    let value = value.clone();
    Children::one(move || chip(size, value.clone(), shared::icon_size(size)))
};
member.prefers_width(move || TextInputTokens::current().width(size));
let has_caption = !props.label_hidden;
let preferred = || Reactive::of(move || TextInputTokens::current().width(size));
let caption_width = (!member.in_field() && has_caption).then(preferred);
let frame_width = (!member.in_field() && !has_caption).then(preferred);
let caption_mark = member.caption_mark();
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label.clone(),
};
let frame: RwSignal<Option<NodeId>> = signal(None);
let leading = FieldMember::slot(&props.leading);
let trailing = FieldMember::slot(&props.trailing);

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note.clone()) track_note_id:note required:caption_mark preferred_width:caption_width focus:held
    col track_node_id:frame
        input_frame size:size focus:held disabled:(unavailable()) invalid:(invalid())
                preferred_width:frame_width style:props.style
            row slot:"leading" align:center gap:(shared::gap_sm(size))
                children leading
                children swatch
            row align:center grow:1 min_width:0 font_size:(size.text_scale())em
                text "#" color:(shared::muted()) a11y:hidden
                input value:draft a11y_label:(props.label.get()) track_focus_id:held
                        characters:(Characters::Hex) max_chars:(if alpha { 8 } else { 6 }) select_on_focus
                        grow:1 min_width:0 height:(shared::control_height(size))
                        on_submit:(Some(submit.clone())) on_cancel:(Some(cancel.clone())) on_key:(Some(keys))
                        accent:(shared::toned(props.tone.as_ref()))
                        described:(described()) described_by:(note.get()) invalid:(invalid()) required:(required())
            children trailing slot:"trailing"
            popover slot:"trailing" open:open label:(props.label.clone()) size:size align:(Align::Center) anchor:frame
                button slot:"trigger" icon:Mark::ChevronDown label:(strings::text(strings::CHOOSE_COLOR)) variant:ghost tone:ink size:size
                        disabled:(unavailable())
                color_picker label:(props.label.clone()) label_hidden value:value alpha:alpha size:size
                        on_change:(props.on_change.clone()) children:(props.children.clone())
