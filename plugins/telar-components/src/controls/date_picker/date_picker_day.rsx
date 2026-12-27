[logic]
use std::rc::Rc;

use crate::controls::date_picker::days::{DateRange, today};
use crate::shared;
use telar::{
    Binding, CalendarAlgorithm, ControlSize, Role, RovingGroup, Tone, focus::FocusId, memo,
};
use telar_i18n::{Calendar, Date, Iso};

/// One day of a [`date_picker`](crate::date_picker)'s month: a cell a reader hears by its full date, picked with a press, Enter or Space, walked to with the date picker's keys. A day of the weeks laid out around the month that falls in another month draws nothing.
pub(crate) struct Props {
    /// The day the cell stands for.
    pub date: Date<Iso>,
    /// Whether the day falls in the month the cell is laid out in.
    pub in_month: bool,
    /// The date picker's days, which the keys walk.
    pub roving: RovingGroup<Date<Iso>>,
    /// The day the keys stand on, where Tab lands.
    pub active: RwSignal<Date<Iso>>,
    /// The day picked, in a date picker picking one.
    pub picked: Binding<Option<Date<Iso>>>,
    /// The days picked, in a date picker picking a range.
    pub range: Option<Binding<Option<DateRange>>>,
    /// The calendar the day is named in, `None` for the locale's.
    pub algorithm: Option<CalendarAlgorithm>,
    /// Picks the day.
    #[props(some, default)]
    pub pick: Option<Handler<fn(Date<Iso>)>>,
    /// Whether a day cannot be picked.
    #[props(some, default)]
    pub out_of_reach: Option<Handler<fn(Date<Iso>) -> bool>>,
    /// Whether the whole date picker is unavailable.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// How large the cell is drawn.
    #[props(default)]
    pub size: ControlSize,
}

let date = props.date;
let size = props.size;
let algorithm = props.algorithm;
let calendar = move || Calendar::current(algorithm);
let (active, picked, range) = (props.active, props.picked, props.range);
let held = signal(None::<FocusId>);
let member = props.in_month.then(|| {
    props.roving.claim(
        held,
        move || active.get() == date,
        move || active.set(date),
        date,
    )
});
let roving = member.map(|member| (props.roving.clone(), member));
let chosen = {
    let range = range.clone();
    memo(move || match &range {
        Some(range) => range
            .get()
            .is_some_and(|range| range.start() == date || range.end() == date),
        None => picked.get() == Some(date),
    })
};
let between = move || {
    range.as_ref().is_some_and(|range| {
        range.get().is_some_and(|range| {
            range.contains(date) && range.start() != date && range.end() != date
        })
    })
};
let is_today = move || today() == Some(date);
let unavailable = {
    let (out_of_reach, disabled) = (props.out_of_reach, props.disabled.clone());
    move || disabled.get() || out_of_reach.is_some_and(|rule| rule.run(date))
};
let press = {
    let pick = props.pick;
    move || {
        if let Some(pick) = pick {
            pick.run(date);
        }
    }
};
let accent = move || Tone::default().color(telar::use_theme_tokens().ink());
let fill = move || match (chosen.get(), between()) {
    (true, _) => Some(accent()),
    (false, true) => Some(shared::hover_wash()),
    (false, false) => None,
};
let ink = {
    let unavailable = unavailable.clone();
    move || match (chosen.get(), unavailable()) {
        (true, _) => shared::ink_on(accent()),
        (false, true) => shared::muted(),
        (false, false) => shared::ink(),
    }
};
let edge = move || is_today().then(accent);
let in_month = props.in_month;

[view]
if in_month
    box role:gridcell a11y_label:(calendar().full_date(date)) toggled:(chosen.get()) disabled:(unavailable())
            roving:(roving.clone()) track_focus_id:held on_press:(move |_| press())
            min_width:(shared::control_height(size)) height:(shared::control_height(size)) align:center justify:center
            radius:(shared::radius_control()) fill:(fill()) stroke:(edge()) stroke_width:1
            hover_style:(shared::hover_wash())
        text "{calendar().number(i64::from(calendar().day_of_month(date)))}" color:(ink()) text_align:center
                font_weight:(if is_today() { 600 } else { 400 }) a11y:hidden
else
    box role:(Role::Cell) min_width:(shared::control_height(size)) height:(shared::control_height(size))
