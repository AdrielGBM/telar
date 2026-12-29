[logic]
use std::cell::Cell;
use std::rc::Rc;

use crate::controls::color_picker::color_chip::{ColorChipProps, color_chip};
use crate::controls::color_picker::color_picker::hex_of;
use crate::shared::Mark;
use crate::shared::edit::Edits;
use crate::shared::field_member::FieldMember;
use crate::{LabelPlacement, TextInputTokens, shared, strings};
use telar::focus::{self, FocusId};
use telar::{
    Align, Characters, CloseCause, CloseRequest, Key, ModifiersState, NamedKey, NodeId,
    OwnerCell, Transaction, TransactionGesture,
};

/// A field a color is typed into as hex, that opens a [`color_picker`](crate::color_picker) to pick one instead: a framed box, as a [`text_input`](crate::text_input)'s, holding a chip of the color, its hex after a `#`, and a button that opens the picker in a [`popover`](crate::popover) under it. For a form, where a whole picker standing open would take the room of every field around it.
///
/// The hex takes hex digits alone, six, or eight with [`alpha`](Self::alpha) for the opacity after the color, and the color changes as soon as they are all typed; Enter, or leaving the field, also takes three or four, a digit a channel, and puts back the color's own hex over anything that is no color. Inside a [`form`](crate::form), Enter submits it too, unless what was typed is no color. Escape puts back the color the typing began at. A reader calls the field by its `label` and hears the hex as its value. The button, or Down in the field, opens the picker, which takes the keyboard; Escape or going back closes it and puts back the color it opened on, any other way of closing it keeps the one picked, and the keyboard comes back to the button.
///
/// Every change goes through its [`transaction`](Self::transaction): a color typed is one, and all that is done while the picker is open another.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
pub struct Props {
    /// The bound color. `None` (the default) is uncontrolled, starting at the theme accent. Ignored when [`transaction`](Self::transaction) is given: its signal is the value.
    #[props(some, into, default)]
    pub value: Option<Binding<Color>>,
    /// The transaction every change goes through, joining one already opened on the same value: one commit for a color typed and one for what is picked while the picker is open, so an application with a history of its own adds a step to it on each, and what changes nothing is heard as a revert. `None` makes one over the value.
    #[props(some, default)]
    pub transaction: Option<Transaction<Color>>,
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
    /// Runs with the color whenever one is typed or picked, at every move of a drag in the picker, and again with the color before it when a change is given up. A [`transaction`](Self::transaction) says where each begins and ends.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Color)>>,
    /// Amends the paint of the frame, the field's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The swatches the picker offers: [`toggle_item`](crate::toggle_item)s whose value is a `Color`, as a [`color_picker`](crate::color_picker)'s children are.
    #[props(default)]
    pub children: Children,
}

/// Takes the gesture `held` holds, leaving none there.
fn taken(held: OwnerCell<Option<TransactionGesture>>) -> Option<TransactionGesture> {
    let mut gesture = None;
    held.update(|held| gesture = held.take());
    gesture
}

let size = props.size;
let alpha = props.alpha;
let transaction = props.transaction.unwrap_or_else(|| {
    Transaction::new(
        props
            .value
            .unwrap_or_else(|| signal(shared::accent()).into()),
    )
});
let value = transaction.target();
let edits = Edits::new(transaction, props.on_change);
let typing = OwnerCell::new(None::<TransactionGesture>);
let picking = OwnerCell::new(None::<TransactionGesture>);
let keep = move |held| {
    if let Some(gesture) = taken(held) {
        gesture.commit();
    }
};
on_cleanup(move || keep(typing));
let open = signal(false);
let note: RwSignal<Option<NodeId>> = signal(None);
let member = FieldMember::find();
member.holds(move || value.get());
let unavailable = member.disabled(props.disabled);
let invalid = member.invalid();
let described = member.description();
let required = member.required();
let digits = move |color: Color| hex_of(color, alpha).trim_start_matches('#').to_string();
let draft = signal(digits(value.peek()));
let held = signal(None::<FocusId>);
effect(move || {
    let shown = digits(value.get());
    if !draft.peek_with(|typed| typed.eq_ignore_ascii_case(&shown)) {
        draft.set(shown);
    }
});
let take = move |typed: String| {
    let Some(color) = Color::from_hex(&typed) else {
        return;
    };
    let color = match alpha {
        true => color,
        false => color.with_alpha(value.peek().a),
    };
    if digits(color).eq_ignore_ascii_case(&digits(value.peek())) {
        return;
    }
    if typing.with(Option::is_none) {
        let gesture = transaction.gesture().ok();
        typing.update(|held| *held = gesture);
    }
    edits.set(color);
};
effect(move || {
    let typed = draft.get();
    if typed.len() == 6 || (alpha && typed.len() == 8) {
        untrack(|| take(typed));
    }
});
let settle = Handler::from(move || {
    take(draft.peek());
    keep(typing);
    draft.set(digits(value.peek()));
});
let enter = {
    let submit = member.form_submit();
    Handler::from(move || {
        let reads = Color::from_hex(&draft.peek()).is_some();
        settle.run();
        if let Some(submit) = submit.filter(|_| reads) {
            submit.run();
        }
    })
};
let left = Cell::new(false);
effect(move || {
    let typing = held.get().is_some_and(focus::is_focused);
    if left.replace(typing) && !typing {
        untrack(|| settle.run());
    }
});
let cancel = Handler::from(move || {
    drop(taken(typing));
    draft.set(digits(value.peek()));
});
let keys = move |key: &Key, modifiers: ModifiersState| {
    let opens = matches!(key, Key::Named(NamedKey::ArrowDown))
        && (modifiers.is_plain() || modifiers == shared::ALT);
    if opens {
        open.set(true);
    }
    opens
};
let begin_picking = move || {
    settle.run();
    let gesture = transaction.gesture().ok();
    picking.update(|held| *held = gesture);
};
let given_up = move |asked: CloseRequest| {
    if matches!(asked.cause(), CloseCause::Escape | CloseCause::Back) {
        drop(taken(picking));
    }
};
member.prefers_width(move || TextInputTokens::current().width(size));
let has_caption = !props.label_hidden;
let preferred = || Reactive::of(move || TextInputTokens::current().width(size));
let caption_width = (!member.in_field() && has_caption).then(preferred);
let frame_width = (!member.in_field() && !has_caption).then(preferred);
let caption_mark = member.caption_mark();
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label,
};
let frame: RwSignal<Option<NodeId>> = signal(None);
let leading = FieldMember::slot(&props.leading);
let trailing = FieldMember::slot(&props.trailing);

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note) track_note_id:note required:caption_mark preferred_width:caption_width focus:held
    col track_node_id:frame
        input_frame size:size focus:held disabled:(unavailable()) invalid:(invalid())
                preferred_width:frame_width style:props.style
            row slot:"leading" align:center gap:(shared::gap_sm(size))
                children leading
                color_chip value:value size:size side:(shared::icon_size(size))
            row align:center grow:1 min_width:0 font_size:(size.text_scale())em
                text "#" color:(shared::muted()) a11y:hidden
                input value:draft a11y_label:(props.label.get()) track_focus_id:held
                        characters:(Characters::Hex) max_chars:(if alpha { 8 } else { 6 }) select_on_focus
                        grow:1 min_width:0 height:(shared::control_height(size))
                        on_submit:(Some(enter)) on_cancel:(Some(cancel)) on_key:(Some(keys))
                        accent:(shared::toned(props.tone.as_ref()))
                        described:(described()) described_by:(note.get()) invalid:(invalid()) required:(required())
            children trailing slot:"trailing"
            popover slot:"trailing" open:open label:props.label size:size align:(Align::Center) anchor:frame
                    on_open:begin_picking on_closing:given_up on_close:(|| keep(picking))
                button slot:"trigger" icon:Mark::ChevronDown label:(strings::text(strings::CHOOSE_COLOR)) variant:ghost tone:ink size:size
                        disabled:(unavailable())
                color_picker label:props.label label_hidden transaction:transaction alpha:alpha size:size
                        on_change:(|_| edits.tell()) children:props.children
