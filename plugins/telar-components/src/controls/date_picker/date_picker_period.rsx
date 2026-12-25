[logic]
use std::rc::Rc;

use crate::controls::date_picker::days::Periods;
use crate::shared;
use telar::{ControlSize, RovingGroup, Tone, focus::FocusId};
use telar_i18n::{Calendar, CalendarAlgorithm, Date, Iso};

/// One month or year a [`date_picker`](crate::date_picker) lays out to turn its days to: a cell a reader hears by its name, picked with a press, Enter or Space, walked to with the date picker's keys.
pub(crate) struct Props {
    /// The first day of the month or year the cell stands for.
    pub period: Date<Iso>,
    /// Whether the cell is a month or a year.
    pub periods: Periods,
    /// The months or years laid out, which the keys walk.
    pub roving: RovingGroup<Date<Iso>>,
    /// The period the keys stand on, where Tab lands.
    pub cursor: RwSignal<Date<Iso>>,
    /// A day of the month the date picker shows, whose period is drawn as the one shown.
    pub showing: Reactive<Date<Iso>>,
    /// The calendar the period is named in, `None` for the locale's.
    pub algorithm: Option<CalendarAlgorithm>,
    /// Picks the period.
    #[props(some, default)]
    pub pick: Option<Handler<fn(Date<Iso>)>>,
    /// Whether no day of a period can be picked.
    #[props(some, default)]
    pub out_of_reach: Option<Handler<fn(Date<Iso>) -> bool>>,
    /// Whether the whole date picker is unavailable.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// How large the cell is drawn.
    #[props(default)]
    pub size: ControlSize,
}

let period = props.period;
let periods = props.periods;
let size = props.size;
let algorithm = props.algorithm;
let calendar = move || Calendar::current(algorithm);
let cursor = props.cursor;
let held = signal(None::<FocusId>);
let member = props.roving.claim(
    held,
    move || cursor.get() == period,
    move || cursor.set(period),
    period,
);
let roving = Some((props.roving.clone(), member));
let showing = props.showing.clone();
let current = move || periods.holds(&calendar(), period, showing.get());
let unavailable = {
    let (out_of_reach, disabled) = (props.out_of_reach, props.disabled.clone());
    move || disabled.get() || out_of_reach.is_some_and(|rule| rule.run(period))
};
let press = {
    let pick = props.pick;
    move || {
        if let Some(pick) = pick {
            pick.run(period);
        }
    }
};
let accent = move || Tone::default().color(telar::use_theme_tokens().ink());
let ink = {
    let (unavailable, current) = (unavailable.clone(), current.clone());
    move || match (current(), unavailable()) {
        (true, _) => shared::ink_on(accent()),
        (false, true) => shared::muted(),
        (false, false) => shared::ink(),
    }
};

[view]
box role:gridcell a11y_label:(periods.name(&calendar(), period)) toggled:(current()) disabled:(unavailable())
        roving:(roving.clone()) track_focus_id:held on_press:(move |_| press())
        height:(shared::control_height(size)) align:center justify:center
        radius:(shared::radius_control()) fill:(current().then(accent))
        hover_style:(shared::hover_wash())
    text "{periods.name(&calendar(), period)}" color:(ink()) text_align:center a11y:hidden
