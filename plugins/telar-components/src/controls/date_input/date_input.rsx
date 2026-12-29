[logic]
use crate::controls::date_input::date_parts::{DatePartsProps, date_parts};
use crate::controls::date_input::parts::{Held, Parts, Refused, Typed};
use crate::controls::date_picker::days::{DatePreset, DateRange, Shown, today};
use crate::forms::field::context::MissingValue;
use crate::shared::field_member::FieldMember;
use crate::shared::limits::LimitWords;
use crate::{
    DatePickerProps, InputFrameProps, LabelPlacement, Mark, PopoverProps, TextInputTokens,
    date_picker, input_frame, popover, shared, strings,
};
use std::cell::Cell;
use telar::{Align, CalendarAlgorithm, NodeId, OwnerCell};
use telar_i18n::{Calendar, Date, DateField, Iso};

/// A field a date is typed into, a part at a time, that opens a [`date_picker`](crate::date_picker) to pick one instead: a framed box, as a [`text_input`](crate::text_input)'s, holding its day, month and year in the order and with the marks the active locale writes a date in numbers, and a button that opens the picker in a [`popover`](crate::popover) under it. For a form, where a whole picker standing open would take the room of every field around it. With [`range`](Self::range) it holds a range of days instead, typed as its first and its last date, the first moving on into the last once typed full, and its picker closes once the range's last day is picked.
///
/// Each part takes digits in any script and shows them in the locale's, moves on to the next once typed full or once no digit more could fit, and steps with Up and Down from the day picked, today or `min` where it holds nothing. Left and Right walk the parts, Backspace in an empty part goes back to the one before, and the mark between two parts typed after one moves on. What it holds is a [`Date<Iso>`] or a [`DateRange`], `None` while the parts make none, whatever calendar the dates are typed in.
///
/// A reader hears it as a group called by its `label`, a range's dates as a group each, named Start date and End date, and each part as a spin button named Day, Month or Year with its number, the month also by its name. A date the calendar does not have, one outside [`min`](Self::min) and [`max`](Self::max) or among the [`unavailable`](Self::unavailable) days, and a range's last date before its first, leave the value `None`, and draw the frame in the danger tone and are announced invalid.
///
/// Inside a [`field`](crate::field), each of its parts is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid. It tells the field why a date typed whole is refused ("That date does not exist.", "Enter a date on or after March 4, 2024.", "That day is not available.", "The end date comes before the start date."), and is then invalid as the field shows it. Inside a [`form`](crate::form), a date begun and not finished, some of its parts left empty, is wrong ("Enter the whole date.", or "Enter both dates in full." for a range), and a required field whose parts are all empty is wrong ("Choose a date."). Enter in a part submits the form. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
pub struct Props {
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
    /// The date typed or picked, `None` inside the signal while the parts make none. Leaving it and [`range`](Self::range) out keeps a date of its own, which the caller cannot read.
    #[props(some, into, default, excludes(range))]
    pub value: Option<Binding<Option<Date<Iso>>>>,
    /// The range typed or picked, from its first day to its last, `None` inside the signal while the parts make none.
    #[props(some, into, default)]
    pub range: Option<Binding<Option<DateRange>>>,
    /// The first day that can be picked or typed. `None` (the default) is no limit.
    #[props(some, default)]
    pub min: Option<Date<Iso>>,
    /// The last day that can be picked or typed. `None` (the default) is no limit.
    #[props(some, default)]
    pub max: Option<Date<Iso>>,
    /// Which days cannot be picked or typed, besides those outside [`min`](Self::min) and [`max`](Self::max): with a [`range`](Self::range), its first and last.
    #[props(some, default)]
    pub unavailable: Option<Handler<fn(Date<Iso>) -> bool>>,
    /// The calendar the dates are typed and picked in, whatever the person prefers. `None` (the default) follows the regional preferences in force ([`telar::use_regional_preferences`]), or else the active locale.
    #[props(some, default)]
    pub calendar: Option<CalendarAlgorithm>,
    /// Choices the picker offers beside its days, picking a day or a range in one press, as a [`date_picker`](crate::date_picker)'s `presets` do. Empty (the default) shows none.
    #[props(into, default)]
    pub presets: Reactive<Vec<DatePreset>>,
    /// How many months the picker shows side by side, wrapping below each other where the width runs out, as a range across them is picked. One by default.
    #[props(default = 1)]
    pub months: usize,
    /// What sits in the frame before the parts, in the input's ink: a mark, an `icon`, a `spinner`. It stands as far from the frame's side as from its top and bottom, centered in a square at least an icon wide.
    #[props(default)]
    pub leading: Children,
    /// What sits in the frame after the parts, before the button that opens the picker, in the input's ink: a mark, an `icon`, or a control such as a `button`, built as a member of the frame ([`FramedContext`](crate::FramedContext)), so a `button` there rounds its corners concentric with the frame's.
    #[props(default)]
    pub trailing: Children,
    /// What the field's color says: a named tone, or a color of the caller's (`tone:$theme.brand`), which the caret and the selection of the part typed into are drawn in. The digits keep the ink of the region around them. Without one the caret takes the text's own color and the selection the theme's `selection` band, as static text's does.
    #[props(some, into, default)]
    pub tone: Option<Reactive<Tone>>,
    /// How large the field and its picker are drawn.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the field is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it takes no typing, does not open, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Fires with the date each time the user types or picks one that changes it, `None` where what is typed makes no date.
    #[props(some, default, excludes(on_range_change))]
    pub on_change: Option<Handler<fn(Option<Date<Iso>>)>>,
    /// Fires with the range each time the user types or picks a day that changes it, `None` where what is typed makes none: what a field holding a [`range`](Self::range) says in place of [`on_change`](Self::on_change).
    #[props(some, default)]
    pub on_range_change: Option<Handler<fn(Option<DateRange>)>>,
    /// Amends the paint of the frame, the field's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let algorithm = props.calendar;
let calendar = move || Calendar::current(algorithm);
let held = match props.range {
    Some(range) => Held::Range(range),
    None => Held::Date(props.value.unwrap_or_else(|| signal(None).into())),
};
let (min, max) = (props.min, props.max);
let open = signal(false);
let note: RwSignal<Option<NodeId>> = signal(None);
let member = FieldMember::find();
let unavailable = member.disabled(props.disabled);
let refuses: Handler<fn(Date<Iso>) -> Option<Refused>> = {
    let blocked = props.unavailable;
    Handler::from(move |date: Date<Iso>| {
        let outside = min.is_some_and(|min| date < min) || max.is_some_and(|max| date > max);
        if outside {
            return Some(Refused::OutsideLimits);
        }
        blocked
            .as_ref()
            .is_some_and(|blocked| blocked.run(date))
            .then_some(Refused::Unavailable)
    })
};
let dates = OwnerCell::new(
    (0..held.count())
        .map(|_| Parts::new())
        .collect::<Vec<Parts>>(),
);
let typed = move |calendar: &Calendar| {
    dates
        .get()
        .iter()
        .map(|date| date.typed(calendar))
        .collect::<Vec<Typed>>()
};
{
    {
        let held = held.clone();
        member.holds(move || (held.dates(), typed(&calendar())));
    }
    let unfinished = move || Held::unfinished(&typed(&calendar()));
    let message = match held.count() {
        1 => strings::ENTER_WHOLE_DATE,
        _ => strings::ENTER_WHOLE_RANGE,
    };
    member.missing_when(MissingValue::Date, move || {
        typed(&calendar())
            .iter()
            .all(|date| *date == Typed::Nothing)
    });
    member.unfinished_when(move || unfinished().then(|| strings::text(message)));
}
let refused_at =
    move |at: usize| Held::refused(&typed(&calendar()), at, &|date| refuses.run(date));
let first_refused = {
    let count = held.count();
    move || (0..count).find_map(refused_at)
};
member.rejects(move || {
    Some(match first_refused()? {
        Refused::NoSuchDate => strings::text(strings::NO_SUCH_DATE),
        Refused::Unavailable => strings::text(strings::DATE_UNAVAILABLE),
        Refused::BeforeStart => strings::text(strings::END_BEFORE_START),
        Refused::OutsideLimits => {
            let calendar = calendar();
            LimitWords::DATE.text(
                min.map(|min| calendar.date_name(min)),
                max.map(|max| calendar.date_name(max)),
            )?
        }
    })
});
let changed: Handler = {
    let (on_change, on_range_change, held) =
        (props.on_change, props.on_range_change, held.clone());
    let reported = Cell::new(held.peek());
    Handler::from(move || {
        let now = held.peek();
        if reported.replace(now.clone()) == now {
            return;
        }
        match &held {
            Held::Date(date) => {
                if let Some(on_change) = &on_change {
                    on_change.run(date.peek());
                }
            }
            Held::Range(range) => {
                if let Some(on_range_change) = &on_range_change {
                    on_range_change.run(range.peek());
                }
            }
        }
    })
};
effect({
    let held = held.clone();
    move || {
        let kept = held.dates();
        let calendar = calendar();
        if untrack(|| Held::made(&typed(&calendar), &|date| refuses.run(date))) != kept {
            untrack(|| {
                for (at, date) in dates.get().iter().enumerate() {
                    date.write(
                        &calendar,
                        kept.as_ref().and_then(|kept| kept.get(at).copied()),
                    );
                }
            });
        }
    }
});
effect({
    let held = held.clone();
    move || {
        let made = Held::made(&typed(&untrack(calendar)), &|date| refuses.run(date));
        if made != held.peek() {
            held.set(made);
            changed.run();
        }
    }
});
let field_invalid = member.invalid();
let alone = !member.in_field();
let invalid = move || field_invalid() || (alone && first_refused().is_some());
let invalid_at = move |at: usize| field_invalid() || (alone && refused_at(at).is_some());
let submit = member.form_submit();
let described = member.description();
let required = member.required();
let around = {
    let held = held.clone();
    Reactive::of(move || {
        held.peek()
            .and_then(|dates| dates.first().copied())
            .or_else(today)
            .or(min)
            .unwrap_or_else(Shown::fallback_day)
    })
};
let ringed = signal(None::<telar::focus::FocusId>);
effect(move || ringed.set(Parts::framed(&calendar(), &dates.get())));
let walk: Handler<fn(Parts, DateField, isize) -> bool> =
    Handler::from(move |from: Parts, field, by| {
        Parts::walk(&calendar(), &dates.get(), from, field, by)
    });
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
let one_date = matches!(held, Held::Date(_));
let picked_day = move |_: Date<Iso>| {
    changed.run();
    if one_date {
        open.set(false);
    }
};
let picked_range = move |_: DateRange| {
    changed.run();
    open.set(false);
};
let date_label = {
    let label = props.label;
    move |at: usize| match (one_date, at) {
        (true, _) => label.get(),
        (false, 0) => strings::text(strings::START_DATE),
        (false, _) => strings::text(strings::END_DATE),
    }
};
let typed_dates: Vec<(usize, Parts)> = dates.get().into_iter().enumerate().collect();
let months = props.months;
let presets = props.presets;
let (value, range) = match held {
    Held::Date(date) => (Some(date), None),
    Held::Range(range) => (None, Some(range)),
};
let frame: RwSignal<Option<NodeId>> = signal(None);
let leading = FieldMember::slot(&props.leading);
let trailing = FieldMember::slot(&props.trailing);

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note) track_note_id:note required:caption_mark preferred_width:caption_width
    col track_node_id:frame
        input_frame size:size focus:ringed disabled:(unavailable()) invalid:(invalid())
                preferred_width:frame_width style:props.style leading:leading
            if range.is_some()
                row role:namedgroup a11y_label:(props.label.get()) align:center grow:1 min_width:0
                        gap:(shared::gap_xs(size)) font_size:(size.text_scale())em
                    for (at, date) in typed_dates.clone()
                        if at > 0
                            text "–" color:(shared::muted()) a11y:hidden
                        date_parts label:(date_label(at)) parts:date algorithm:algorithm around:around
                                walk:(walk) on_submit:submit invalid:(invalid_at(at)) described:(described()) size:size
                                described_by:(note.get()) required:(required()) tone:props.tone
            else
                row align:center grow:1 min_width:0 font_size:(size.text_scale())em
                    for (at, date) in typed_dates.clone()
                        date_parts label:(date_label(at)) parts:date algorithm:algorithm around:around
                                walk:(walk) on_submit:submit invalid:(invalid_at(at)) described:(described()) size:size
                                described_by:(note.get()) required:(required()) tone:props.tone
            children trailing slot:"trailing"
            popover slot:"trailing" open:open label:props.label size:size align:(Align::Center) anchor:frame
                button slot:"trigger" icon:Mark::Calendar label:(strings::text(strings::CHOOSE_DATE)) variant:ghost tone:ink size:size
                        disabled:(unavailable())
                if let Some(range) = range
                    date_picker label:props.label range:range min:min max:max calendar:algorithm months:months size:size
                            unavailable:props.unavailable presets:(presets.get())
                            on_change:(move |date: Date<Iso>| picked_day(date)) on_range_change:(move |range: DateRange| picked_range(range))
                else if let Some(value) = value
                    date_picker label:props.label value:value min:min max:max calendar:algorithm months:months size:size
                            unavailable:props.unavailable presets:(presets.get())
                            on_change:(move |date: Date<Iso>| picked_day(date))
