[logic]
use std::rc::Rc;

use crate::controls::date_input::date_parts::{DatePartsProps, date_parts};
use crate::controls::date_input::parts::{Parts, Typed};
use crate::controls::date_picker::days::{Shown, today};
use crate::forms::field::context::FieldContext;
use crate::forms::field_group::context::FieldGroupContext;
use crate::{
    DatePickerProps, InputFrameProps, LabelPlacement, Mark, PopoverProps, TextInputTokens,
    date_picker, input_frame, popover, shared, strings,
};
use telar::{NodeId, use_membership};
use telar_i18n::{Calendar, CalendarAlgorithm, Date, DateField, Iso};

/// A field a date is typed into, a part at a time, that opens a [`date_picker`](crate::date_picker) to pick one instead: a framed box, as a [`text_input`](crate::text_input)'s, holding its day, month and year in the order and with the marks the active locale writes a date in numbers, and a button that opens the picker in a [`popover`](crate::popover) under it. For a form, where a whole picker standing open would take the room of every field around it.
///
/// Each part takes digits in any script and shows them in the locale's, moves on to the next once typed full or once no digit more could fit, and steps with Up and Down from the day picked, today or `min` where it holds nothing. Left and Right walk the parts, Backspace in an empty part goes back to the one before, and the mark between two parts typed after one moves on. What it holds is a [`Date<Iso>`], `None` while the parts make no date, whatever calendar the date is typed in.
///
/// A reader hears it as a group called by its `label`, each part as a spin button named Day, Month or Year with its number, the month also by its name. A date the calendar does not have, or one outside [`min`](Self::min) and [`max`](Self::max) or among the [`unavailable`](Self::unavailable) days, draws the frame in the danger tone and is announced invalid, and leaves the value `None`.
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
    /// The date typed or picked, `None` inside the signal while the parts make none. Leaving it out keeps a date of its own, which the caller cannot read.
    #[props(some, into, default)]
    pub value: Option<RwSignal<Option<Date<Iso>>>>,
    /// The first day that can be picked or typed. `None` (the default) is no limit.
    #[props(some, default)]
    pub min: Option<Date<Iso>>,
    /// The last day that can be picked or typed. `None` (the default) is no limit.
    #[props(some, default)]
    pub max: Option<Date<Iso>>,
    /// Which days cannot be picked or typed, besides those outside [`min`](Self::min) and [`max`](Self::max).
    #[props(some, default)]
    pub unavailable: Option<Rc<dyn Fn(Date<Iso>) -> bool>>,
    /// The calendar the date is typed and picked in, in place of the one the active locale prefers. `None` (the default) follows the locale.
    #[props(some, default)]
    pub calendar: Option<CalendarAlgorithm>,
    /// How large the field and its picker are drawn.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the field is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it takes no typing, does not open, is skipped by Tab, is announced as disabled, and draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Fires with the date each time the user types or picks one that changes it, `None` where what is typed makes no date.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Option<Date<Iso>>)>>,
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
let parts = Parts::new();
let reachable = {
    let out_of_reach = Rc::clone(&out_of_reach);
    move |typed: Typed| match typed {
        Typed::Date(date) if !out_of_reach(date) => Some(date),
        _ => None,
    }
};
effect({
    let (parts, reachable) = (parts.clone(), reachable.clone());
    move || {
        let date = value.get();
        let calendar = calendar();
        if untrack(|| reachable(parts.typed(&calendar))) != date {
            untrack(|| parts.write(&calendar, date));
        }
    }
});
effect({
    let (parts, reachable, on_change) =
        (parts.clone(), reachable.clone(), props.on_change.clone());
    move || {
        let typed = reachable(parts.typed(&untrack(calendar)));
        if typed != value.peek() {
            value.set(typed);
            if let Some(on_change) = &on_change {
                on_change.run(typed);
            }
        }
    }
});
let own_invalid = {
    let (parts, out_of_reach) = (parts.clone(), Rc::clone(&out_of_reach));
    move || match parts.typed(&calendar()) {
        Typed::NoSuchDate => true,
        Typed::Date(date) => out_of_reach(date),
        Typed::Nothing | Typed::Partly => false,
    }
};
let invalid = {
    let field = field.clone();
    move || field.as_ref().is_some_and(FieldContext::invalid) || own_invalid()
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
        .or_else(today)
        .or(min)
        .unwrap_or_else(Shown::fallback_day)
});
let ringed = signal(None::<telar::focus::FocusId>);
effect({
    let dates = [parts.clone()];
    move || ringed.set(Parts::framed(&calendar(), &dates))
});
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
let walk: Rc<dyn Fn(&Parts, DateField, isize) -> bool> = {
    let dates = [parts.clone()];
    Rc::new(move |from: &Parts, field, by| Parts::walk(&calendar(), &dates, from, field, by))
};
let pick = {
    let on_change = props.on_change.clone();
    move |date: Date<Iso>| {
        open.set(false);
        if let Some(on_change) = &on_change {
            on_change.run(Some(date));
        }
    }
};

[view]
captioned size:size label:caption placement:(props.label_placement) note:(props.label_note.clone()) note_id:note required:caption_mark preferred_width:caption_width
    popover control:open label:(props.label.clone()) size:size
        input_frame slot:"trigger" size:size focus:ringed disabled:(unavailable()) invalid:(invalid())
                preferred_width:frame_width style:props.style
            row align:center grow:1 min_width:0 font_size:(size.text_scale())em
                date_parts label:(props.label.get()) parts:(parts.clone()) algorithm:algorithm around:(Rc::clone(&around))
                        walk:(Rc::clone(&walk)) invalid:(invalid()) described:(described()) size:size
            button slot:"trailing" icon:Mark::Calendar label:(strings::text(strings::CHOOSE_DATE)) variant:ghost tone:ink size:size
                    disabled:(unavailable())
        date_picker label:(props.label.clone()) value:value min:min max:max calendar:algorithm size:size autofocus
                unavailable:(props.unavailable.clone()) on_select:(move |date: Date<Iso>| pick(date))
