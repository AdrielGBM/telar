[logic]
use std::cell::Cell;
use std::rc::Rc;

use crate::controls::time_input::time_input_part::{TimeInputPartProps, time_input_part};
use crate::controls::time_input::time_input_period::{TimeInputPeriodProps, time_input_period};
use crate::controls::time_input::time_parts::{TimeParts, TypedTime};
use crate::forms::field::context::MissingValue;
use crate::shared::field_member::FieldMember;
use crate::{InputFrameProps, LabelPlacement, TextInputTokens, input_frame, shared, strings};
use telar::{HourCycle, NodeId};
use telar_i18n::{Clock, Time, TimeField, TimePiece};

/// A field a time of day is typed into, a part at a time: a framed box, as a [`text_input`](crate::text_input)'s, holding its hour, its minute, its second with [`seconds`](Self::seconds), and on a clock counting twelve hours the half of the day, in the order and with the marks the active locale writes a time in. The clock counts the hours of the regional preferences in force ([`telar::use_regional_preferences`]), or else the locale's, or those [`hour_cycle`](Self::hour_cycle) names.
///
/// Each numeric part takes digits in any script and shows them in the locale's, moves on to the next once typed full or once no digit more could fit, and steps round its range with Up and Down, from [`min`](Self::min)'s where it holds nothing, or else from the start of its range up and its end down. The half of the day is set by typing the first letter of its name, or "a" or "p", and turned with Up and Down. Left and Right walk the parts, Backspace in an empty part goes back to the one before, and the mark between two parts typed after one moves on. What it holds is a [`Time`] from midnight, `None` while the parts make none, whatever clock it is typed on.
///
/// A reader hears it as a group called by its `label`, each numeric part as a spin button named Hour, Minute or Second with its number, and the half of the day as one named AM/PM with its name. A time the clock does not write, and one outside [`min`](Self::min) and [`max`](Self::max), draw the frame in the danger tone, are announced invalid and leave the value `None`.
///
/// Inside a [`field`](crate::field), each of its parts is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid. Inside a [`form`](crate::form), a time begun and not finished, some of its parts left empty, is wrong ("Enter the whole time."), and a required field whose parts make no time otherwise is wrong, as an empty text input is. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
pub struct Props {
    /// A small caption stacked above the frame, and what a reader calls the field.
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
    /// The time typed, `None` inside the signal while the parts make none. Leaving it out keeps a time of its own, which the caller cannot read.
    #[props(some, into, default)]
    pub value: Option<Binding<Option<Time>>>,
    /// Whether the time is typed to the second, with a part for its seconds. Without it, the time holds none.
    #[props(default)]
    pub seconds: bool,
    /// The earliest time that can be typed, and the one an empty part steps from. `None` (the default) is no limit.
    #[props(some, default)]
    pub min: Option<Time>,
    /// The latest time that can be typed. `None` (the default) is no limit.
    #[props(some, default)]
    pub max: Option<Time>,
    /// The hours the clock counts, whatever the person prefers: [`HourCycle::Clock24`] for a timetable read the same everywhere. `None` (the default) follows the regional preferences in force, or else the active locale.
    #[props(some, default)]
    pub hour_cycle: Option<HourCycle>,
    /// What sits in the frame before the parts, in the input's ink: a mark, an `icon`, a `spinner`. It stands as far from the frame's side as from its top and bottom, centered in a square at least an icon wide.
    #[props(default)]
    pub leading: Children,
    /// What sits in the frame after the parts, in the input's ink: a mark, an `icon`, or a control such as a `button`, which stands far enough from the parts to be found across [`MIN_TARGET`](telar::MIN_TARGET). Placed as [`leading`](Self::leading) is, at the other end. A control in either slot is built as a member of the frame ([`FramedContext`](crate::FramedContext)), so a `button` there rounds its corners concentric with the frame's.
    #[props(default)]
    pub trailing: Children,
    /// What the field's color says: a named tone, or a color of the caller's (`tone:$theme.brand`), which the caret and the selection of the part typed into are drawn in. The digits keep the ink of the region around them. Without one the caret takes the text's own color and the selection the theme's `selection` band, as static text's does.
    #[props(some, into, default)]
    pub tone: Option<Reactive<Tone>>,
    /// How large the field is drawn.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the field is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it takes no typing, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Fires with the time each time the user types one that changes it, `None` where what is typed makes no time.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Option<Time>)>>,
    /// Amends the paint of the frame, the field's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let cycle = props.hour_cycle;
let seconds = props.seconds;
let clock = move || Clock::current(cycle);
let value = props.value.unwrap_or_else(|| signal(None).into());
let (min, max) = (props.min, props.max);
let note: RwSignal<Option<NodeId>> = signal(None);
let member = FieldMember::find();
let unavailable = member.disabled(props.disabled.clone());
let parts = TimeParts::new(seconds);
{
    let begun = {
        let parts = parts.clone();
        move || parts.typed(&clock()).unfinished()
    };
    {
        let (value, parts) = (value.clone(), parts.clone());
        member.holds(move || (value.get(), parts.typed(&clock())));
    }
    let (empty, unfinished) = (value.clone(), begun.clone());
    member.missing_when(MissingValue::Text, move || {
        empty.with(Option::is_none) && !unfinished()
    });
    member.unfinished_when(move || begun().then(|| strings::text(strings::ENTER_WHOLE_TIME)));
}
let out_of_reach =
    move |time: Time| min.is_some_and(|min| time < min) || max.is_some_and(|max| time > max);
let made = move |typed: TypedTime| match typed {
    TypedTime::Time(time) if !out_of_reach(time) => Some(time),
    _ => None,
};
let changed = {
    let (on_change, value) = (props.on_change.clone(), value.clone());
    let reported = Cell::new(value.peek());
    move || {
        let now = value.peek();
        if reported.replace(now) != now {
            if let Some(on_change) = &on_change {
                on_change.run(now);
            }
        }
    }
};
effect({
    let (parts, value) = (parts.clone(), value.clone());
    move || {
        let kept = value.get();
        let clock = clock();
        if untrack(|| made(parts.typed(&clock))) != kept {
            untrack(|| parts.write(&clock, kept));
        }
    }
});
effect({
    let parts = parts.clone();
    move || {
        let now = made(parts.typed(&untrack(clock)));
        if now != value.peek() {
            value.set(now);
            changed();
        }
    }
});
let field_invalid = member.invalid();
let invalid = {
    let (field_invalid, parts) = (field_invalid.clone(), parts.clone());
    move || {
        field_invalid()
            || match parts.typed(&clock()) {
                TypedTime::NoSuchTime => true,
                TypedTime::Time(time) => out_of_reach(time),
                TypedTime::Nothing | TypedTime::Partly => false,
            }
    }
};
let described = member.description();
let required = member.required();
let ringed = signal(None::<telar::focus::FocusId>);
effect({
    let parts = parts.clone();
    move || ringed.set(parts.framed(&clock()))
});
let walk: Handler<fn(TimeField, isize) -> bool> = {
    let parts = parts.clone();
    Handler::from(move |from: TimeField, by| parts.walk(&clock(), from, by))
};
let shape = move || {
    let clock = clock();
    (clock.reads(), clock.layout(seconds).to_vec())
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
let leading = FieldMember::slot(&props.leading);
let trailing = FieldMember::slot(&props.trailing);

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note.clone()) track_note_id:note required:caption_mark preferred_width:caption_width
    input_frame size:size focus:ringed disabled:(unavailable()) invalid:(invalid())
            preferred_width:frame_width style:props.style leading:(leading.clone()) trailing:(trailing.clone())
        row role:namedgroup a11y_label:(props.label.get()) align:center grow:1 min_width:0 font_size:(size.text_scale())em
            match shape() as shown key shown.clone()
                (reads, pieces)
                    row dir:(reads) align:center
                        for piece in pieces.clone()
                            match piece
                                TimePiece::Field(TimeField::Period)
                                    time_input_period parts:(parts.clone()) cycle:cycle from:min reads:reads walk:(walk)
                                            invalid:(invalid()) described:(described()) size:size
                                            described_by:(note.get()) required:(required()) tone:(props.tone.clone())
                                TimePiece::Field(part)
                                    time_input_part field:part parts:(parts.clone()) cycle:cycle from:min reads:reads walk:(walk)
                                            invalid:(invalid()) described:(described()) size:size
                                            described_by:(note.get()) required:(required()) tone:(props.tone.clone())
                                TimePiece::Between(between)
                                    text "{between}" color:(shared::muted()) a11y:hidden
