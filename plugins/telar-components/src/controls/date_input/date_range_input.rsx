[logic]
use std::cell::Cell;
use std::rc::Rc;

use crate::controls::date_input::date_parts::{DatePartsProps, date_parts};
use crate::controls::date_input::parts::{Parts, Typed};
use crate::controls::date_picker::days::{DateRange, Shown, today};
use crate::forms::field::context::FieldContext;
use crate::forms::field_group::context::FieldGroupContext;
use crate::{
    DatePickerProps, InputFrameProps, LabelPlacement, Mark, PopoverProps, TextInputTokens,
    date_picker, input_frame, popover, shared, strings,
};
use telar::{NodeId, use_membership};
use telar_i18n::{Calendar, CalendarAlgorithm, Date, DateField, Iso};

/// A field a range of days is typed into, its first and its last a part at a time, that opens a [`date_picker`](crate::date_picker) to pick them instead: a framed box, as a [`text_input`](crate::text_input)'s, holding the two dates as a [`date_input`](crate::date_input) holds one, and a button that opens the picker in a [`popover`](crate::popover) under it, which closes once the range's last day is picked.
///
/// Each date is typed as a `date_input`'s is, and typing the first date full moves on into the last. What it holds is a [`DateRange`], `None` while the parts make no range: while either date is missing, is one the calendar does not have, is out of reach, or the last comes before the first.
///
/// A reader hears it as a group called by its `label`, holding a group for the start date and one for the end date, each part as a spin button named Day, Month or Year with its number. A date the calendar does not have or one out of reach, and a last date before the first, draw the frame in the danger tone and are announced invalid.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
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
    /// The range typed or picked, `None` inside the signal while the parts make none. Leaving it out keeps a range of its own, which the caller cannot read.
    #[props(some, into, default)]
    pub value: Option<RwSignal<Option<DateRange>>>,
    /// The first day that can be picked or typed. `None` (the default) is no limit.
    #[props(some, default)]
    pub min: Option<Date<Iso>>,
    /// The last day that can be picked or typed. `None` (the default) is no limit.
    #[props(some, default)]
    pub max: Option<Date<Iso>>,
    /// Which days cannot be the first or the last of the range, besides those outside [`min`](Self::min) and [`max`](Self::max).
    #[props(some, default)]
    pub unavailable: Option<Rc<dyn Fn(Date<Iso>) -> bool>>,
    /// The calendar the dates are typed and picked in, in place of the one the active locale prefers. `None` (the default) follows the locale.
    #[props(some, default)]
    pub calendar: Option<CalendarAlgorithm>,
    /// How many months the picker shows side by side, wrapping below each other where the width runs out. One by default.
    #[props(default = 1)]
    pub months: usize,
    /// How large the field and its picker are drawn.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the field is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it takes no typing, does not open, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Fires with the range each time the user types or picks one that changes it, `None` where what is typed makes none.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Option<DateRange>)>>,
    /// Amends the paint of the frame, the field's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
}

let size = props.size;
let algorithm = props.calendar;
let calendar = move || Calendar::current(algorithm);
let value = props.value.unwrap_or_else(|| signal(None));
let (min, max) = (props.min, props.max);
let open = signal(false);
let note: RwSignal<Option<NodeId>> = signal(None);
let field = use_membership::<FieldContext>();
let group_of = use_membership::<FieldGroupContext>();
let unavailable = {
    let (own, group_of) = (props.disabled.clone(), group_of.clone());
    move || own.get() || group_of.as_ref().is_some_and(FieldGroupContext::disabled)
};
let out_of_reach: Rc<dyn Fn(Date<Iso>) -> bool> = {
    let blocked = props.unavailable.clone();
    Rc::new(move |date: Date<Iso>| {
        min.is_some_and(|min| date < min)
            || max.is_some_and(|max| date > max)
            || blocked.as_ref().is_some_and(|blocked| blocked(date))
    })
};
let (first, last) = (Parts::new(), Parts::new());
let reachable = {
    let out_of_reach = Rc::clone(&out_of_reach);
    move |first: Typed, last: Typed| match (first, last) {
        (Typed::Date(first), Typed::Date(last))
            if first <= last && !out_of_reach(first) && !out_of_reach(last) =>
        {
            Some(DateRange::new(first, last))
        }
        _ => None,
    }
};
effect({
    let (first, last, reachable) = (first.clone(), last.clone(), reachable.clone());
    move || {
        let range = value.get();
        let calendar = calendar();
        let shown = untrack(|| reachable(first.typed(&calendar), last.typed(&calendar)));
        if shown != range {
            untrack(|| {
                first.write(&calendar, range.map(|range| range.start()));
                last.write(&calendar, range.map(|range| range.end()));
            });
        }
    }
});
effect({
    let (first, last, reachable, on_change) = (
        first.clone(),
        last.clone(),
        reachable.clone(),
        props.on_change.clone(),
    );
    move || {
        let calendar = untrack(calendar);
        let typed = reachable(first.typed(&calendar), last.typed(&calendar));
        if typed != value.peek() {
            value.set(typed);
            if let Some(on_change) = &on_change {
                on_change.run(typed);
            }
        }
    }
});
let fails = {
    let out_of_reach = Rc::clone(&out_of_reach);
    move |typed: Typed| match typed {
        Typed::NoSuchDate => true,
        Typed::Date(date) => out_of_reach(date),
        Typed::Nothing | Typed::Partly => false,
    }
};
let first_invalid = {
    let (first, fails) = (first.clone(), fails.clone());
    move || fails(first.typed(&calendar()))
};
let last_invalid = {
    let (first, last, fails) = (first.clone(), last.clone(), fails.clone());
    move || {
        let calendar = calendar();
        let backwards = matches!(
            (first.typed(&calendar), last.typed(&calendar)),
            (Typed::Date(first), Typed::Date(last)) if last < first
        );
        fails(last.typed(&calendar)) || backwards
    }
};
let field_invalid = {
    let field = field.clone();
    move || field.as_ref().is_some_and(FieldContext::invalid)
};
let invalid = {
    let (field_invalid, first_invalid, last_invalid) = (
        field_invalid.clone(),
        first_invalid.clone(),
        last_invalid.clone(),
    );
    move || field_invalid() || first_invalid() || last_invalid()
};
let described = {
    let field = field.clone();
    move || field.as_ref().and_then(FieldContext::description)
};
let required = {
    let field = field.clone();
    move || field.as_ref().is_some_and(FieldContext::required)
};
let around: Rc<dyn Fn() -> Date<Iso>> = Rc::new(move || {
    value
        .peek()
        .map(|range| range.start())
        .or_else(today)
        .or(min)
        .unwrap_or_else(Shown::fallback_day)
});
let dates = [first.clone(), last.clone()];
let ringed = signal(None::<telar::focus::FocusId>);
effect({
    let dates = dates.clone();
    move || ringed.set(Parts::framed(&calendar(), &dates))
});
let walk: Rc<dyn Fn(&Parts, DateField, isize) -> bool> = {
    let dates = dates.clone();
    Rc::new(move |from: &Parts, field, by| Parts::walk(&calendar(), &dates, from, field, by))
};
if let Some(field) = &field {
    field.prefers_width(move || TextInputTokens::current().width(size));
}
let has_caption = !props.label_hidden && shared::is_captioned(&props.label);
let preferred = || Reactive::of(move || TextInputTokens::current().width(size));
let caption_width = (field.is_none() && has_caption).then(preferred);
let frame_width = (field.is_none() && !has_caption).then(preferred);
let caption_mark = field.is_some().then(|| Reactive::of(required.clone()));
let caption = match props.label_hidden {
    true => Reactive::default(),
    false => props.label.clone(),
};
let picked_first = Rc::new(Cell::new(false));
effect({
    let picked_first = Rc::clone(&picked_first);
    move || {
        if open.get() {
            picked_first.set(false);
        }
    }
});
let pick = {
    let on_change = props.on_change.clone();
    move |_: Date<Iso>| {
        if let Some(on_change) = &on_change {
            on_change.run(value.peek());
        }
        if picked_first.replace(!picked_first.get()) {
            open.set(false);
        }
    }
};
let months = props.months;
let (first_invalid, last_invalid) = (first_invalid.clone(), last_invalid.clone());

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note.clone()) note_id:note required:caption_mark preferred_width:caption_width
    popover control:open label:(props.label.clone()) size:size
        input_frame slot:"trigger" size:size focus:ringed disabled:(unavailable()) invalid:(invalid())
                preferred_width:frame_width style:props.style
            row role:namedgroup a11y_label:(props.label.get()) align:center grow:1 min_width:0 gap:(shared::gap_xs(size))
                    font_size:(size.text_scale())em
                date_parts label:(strings::text(strings::START_DATE)) parts:(first.clone()) algorithm:algorithm around:(Rc::clone(&around))
                        walk:(Rc::clone(&walk)) invalid:(field_invalid() || first_invalid()) described:(described()) size:size
                text "–" color:(shared::muted()) a11y:hidden
                date_parts label:(strings::text(strings::END_DATE)) parts:(last.clone()) algorithm:algorithm around:(Rc::clone(&around))
                        walk:(Rc::clone(&walk)) invalid:(field_invalid() || last_invalid()) described:(described()) size:size
            button slot:"trailing" icon:Mark::Calendar label:(strings::text(strings::CHOOSE_DATE)) variant:ghost tone:ink size:size
                    disabled:(unavailable())
        date_picker label:(props.label.clone()) range:value min:min max:max calendar:algorithm months:months size:size autofocus
                unavailable:(props.unavailable.clone()) on_select:(move |date: Date<Iso>| pick(date))
