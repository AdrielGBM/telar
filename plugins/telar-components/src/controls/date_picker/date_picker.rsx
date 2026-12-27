[logic]
use std::rc::Rc;

use crate::controls::date_picker::date_picker_day::{DatePickerDayProps, date_picker_day};
use crate::controls::date_picker::date_picker_period::{
    DatePickerPeriodProps, date_picker_period,
};
use crate::controls::date_picker::days::{
    DatePreset, DateRange, Month, Periods, Picks, Shown, View, iso_key,
};
use crate::forms::field::context::MissingValue;
use crate::shared::field_member::FieldMember;
use crate::shared::row_cells::ActionCellContext;

use crate::{Mark, shared, strings};
use telar::{
    Binding, CalendarAlgorithm, ControlSize, GridStep, ItemCursor, LayoutError, NodeId,
    RovingGroup, use_membership,
};
use telar_i18n::{Calendar, Date, DateStep, Iso};

/// How far past the width a month takes the days of a picker given more room grow, before what is left goes either side of it.
const GROWTH: f32 = 1.5;

/// Why a date picker written in a row's `action` or in a toolbar is refused.
const ONLY_ON_A_PAGE: &str = "a `date_picker` is a whole calendar, a title, the buttons that turn its months and a grid of days, and a calendar does not fit in a row's `action` or in a `toolbar`: write a `date_input` there, or a button that opens a `popover` holding the calendar";

/// A date picker: the days of a month laid out in weeks, walked with the arrows and picked with a press, Enter or Space, a day at a time or a range of them. High-level sugar; lives in `telar-components`, not the kernel, so an app can drop it or ship its own.
///
/// Its days are counted, named and laid out the way the active locale does: in the calendar it prefers, from its first day of the week, in its digits, each as the regional preferences in force say where they set it ([`telar::use_regional_preferences`]), unless [`calendar`](Self::calendar) names another calendar. What it keeps is always a [`Date<Iso>`], whatever calendar it is shown in.
///
/// Its title is a button that lays out the months of the year in place of the days, to turn them to one, and pressed again a span of twelve years; the arrows beside it turn the months, the years or the spans. Several months shown side by side wrap below each other where the width runs out.
///
/// A reader hears each month as a grid named by the month and year, each day by its full date, the day picked as selected, today as the current date, and a day out of reach as unavailable. Tab reaches the day picked, or today, or the first day shown, and so does the keyboard as a [`popover`](crate::popover) holding it opens, or a [`dialog`](crate::dialog) or [`drawer`](crate::drawer) where the call marks it `autofocus`; the arrows step a day along a week and a week down a column, Home and End go to either end of the week, Page Up and Page Down a month back and on, and with Shift a year, turning the months shown as they go. Laid out as months or years, the arrows walk them in rows of three and Page Up and Page Down turn a year or a span.
///
/// Inside a [`field`](crate::field), the group holding its days is described by the field's description and errors, announced invalid while there is an error, its grid of days (or of months and years) drawn inside one frame in the danger tone, and while the field is required a reader hears "Required" first in what describes it, since a group is not filled in itself; its label is a name and not a caption, so no mark is drawn. Inside a [`form`](crate::form), a required picker with no day picked is wrong ("Choose a date."). Inside a [`field_group`](crate::field_group), it is disabled while the group is. Written in the `action` of a list's or a tree's row it is refused as the row builds, since a whole calendar does not fit in a row: a [`date_input`](crate::date_input) fits there.
pub struct Props {
    /// What a reader calls the date picker, as a whole.
    #[props(into)]
    pub label: Reactive<String>,
    /// The day picked, `None` inside the signal while there is none. Leaving it and [`range`](Self::range) out makes the date picker pick days of its own, which the caller cannot read.
    #[props(some, into, default, excludes(range))]
    pub value: Option<Binding<Option<Date<Iso>>>>,
    /// The days picked as a range, from a first press to a second: until the second, the range is the one day pressed first.
    #[props(some, into, default)]
    pub range: Option<Binding<Option<DateRange>>>,
    /// The first day that can be picked; the days before it are drawn out of reach. `None` (the default) is no limit.
    #[props(some, default)]
    pub min: Option<Date<Iso>>,
    /// The last day that can be picked; the days after it are drawn out of reach. `None` (the default) is no limit.
    #[props(some, default)]
    pub max: Option<Date<Iso>>,
    /// Which days cannot be picked, besides those outside [`min`](Self::min) and [`max`](Self::max): days already booked. They are still walked to, announced as unavailable.
    #[props(some, default)]
    pub unavailable: Option<Handler<fn(Date<Iso>) -> bool>>,
    /// How many months are shown side by side, the first holding the day picked or today. At least one.
    #[props(default = 1)]
    pub months: usize,
    /// Shows each week's number of the year at its start.
    #[props(default)]
    pub week_numbers: bool,
    /// The calendar the days are counted in, whatever the person prefers: [`CalendarAlgorithm::Gregory`] for days kept as Gregorian ones everywhere. `None` (the default) follows the regional preferences in force, or else the active locale.
    #[props(some, default)]
    pub calendar: Option<CalendarAlgorithm>,
    /// Choices beside the days that pick a day or a range in one press, "Today" or "Last 7 days", in a group a reader hears as Presets, each a toggle button pressed while what it picks is what the picker holds. Empty (the default) shows none.
    #[props(into, default)]
    pub presets: Reactive<Vec<DatePreset>>,
    /// Runs with the day picked, whenever one is, by a press on it or by a preset that picks one day.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Date<Iso>)>>,
    /// Runs with the range once its last day is picked, or once a preset picks it whole: what a picker of a [`range`](Self::range) is done with.
    #[props(some, default)]
    pub on_range_change: Option<Handler<fn(DateRange)>>,
    /// How large the days, the headings and the buttons are drawn.
    #[props(default)]
    pub size: ControlSize,
    /// Whether the date picker is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, no day can be picked or reached by Tab, and it draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
}

if use_membership::<ActionCellContext>().is_some() || use_membership::<ItemCursor>().is_some() {
    return Err(LayoutError::Engine(ONLY_ON_A_PAGE.to_string()));
}
let size = props.size;
let algorithm = props.calendar;
let calendar = move || Calendar::current(algorithm);
let member = FieldMember::find();
let disabled: Rc<dyn Fn() -> bool> = Rc::new(member.disabled(props.disabled.clone()));
let invalid = member.invalid();
let described = member.group_description();
let value = props.value.unwrap_or_else(|| signal(None).into());
let range = props.range;
{
    let (held_range, held) = (range.clone(), value.clone());
    member.holds(move || (held_range.as_ref().map(Binding::get), held.get()));
    let (range, value) = (range.clone(), value.clone());
    member.missing_when(MissingValue::Date, move || match &range {
        Some(range) => range.with(Option::is_none),
        None => value.with(Option::is_none),
    });
}
let picked = {
    let (range, value) = (range.clone(), value.clone());
    move || match &range {
        Some(range) => range.get().map(|range| range.start()),
        None => value.get(),
    }
};
let today = crate::controls::date_picker::days::today;
let months = props.months.max(1);
let start = untrack(|| picked().or_else(today).unwrap_or_else(Shown::fallback_day));
let shown = signal(untrack(|| Shown::from(&calendar(), start)));
let active = signal(start);
let anchor = signal(None::<Date<Iso>>);
let (min, max) = (props.min, props.max);
let blocked = props.unavailable.clone();
let out_of_reach: Handler<fn(Date<Iso>) -> bool> = {
    let blocked = blocked.clone();
    Handler::from(move |date: Date<Iso>| {
        min.is_some_and(|min| date < min)
            || max.is_some_and(|max| date > max)
            || blocked.as_ref().is_some_and(|blocked| blocked.run(date))
    })
};
let within = move |date: Date<Iso>| match (min, max) {
    (Some(min), _) if date < min => min,
    (_, Some(max)) if date > max => max,
    _ => date,
};
let view = signal(View::Days);
let cursor = signal(start);
let grids = signal(None::<NodeId>);
let roving = RovingGroup::grid(
    move |at: &Date<Iso>, step| {
        let calendar = calendar();
        let column = calendar.column(*at) as i32;
        let step = match step {
            GridStep::Forward => DateStep::Days(1),
            GridStep::Backward => DateStep::Days(-1),
            GridStep::Down => DateStep::Days(7),
            GridStep::Up => DateStep::Days(-7),
            GridStep::RowStart => DateStep::Days(-column),
            GridStep::RowEnd => DateStep::Days(6 - column),
            GridStep::PageForward => DateStep::Months(1),
            GridStep::PageBackward => DateStep::Months(-1),
            GridStep::FarForward => DateStep::Years(1),
            GridStep::FarBackward => DateStep::Years(-1),
        };
        let to = within(calendar.step(*at, step)?);
        if to == *at {
            return None;
        }
        let mut revealed = shown.peek();
        revealed.reveal(&calendar, to, months);
        if revealed != shown.peek() {
            shown.set(revealed);
        }
        Some(to)
    },
    move || grids.get(),
);
let period_out_of_reach = move |periods: Periods, period: Date<Iso>| {
    let calendar = calendar();
    min.is_some_and(|min| period < periods.start(&calendar, min))
        || max.is_some_and(|max| period > periods.start(&calendar, max))
};
let period_grid = signal(None::<NodeId>);
let period_roving = RovingGroup::grid(
    move |at: &Date<Iso>, step| {
        let View::Periods(periods) = view.peek() else {
            return None;
        };
        let calendar = calendar();
        let to = periods.start(
            &calendar,
            calendar.step(*at, periods.step(&calendar, *at, step))?,
        );
        if to == *at || period_out_of_reach(periods, to) {
            return None;
        }
        cursor.set(to);
        Some(to)
    },
    move || period_grid.get(),
);
let pick: Handler<fn(Date<Iso>)> = {
    let (out_of_reach, disabled, on_change, on_range_change, range, value) = (
        out_of_reach,
        Rc::clone(&disabled),
        props.on_change.clone(),
        props.on_range_change.clone(),
        range.clone(),
        value.clone(),
    );
    Handler::from(move |date: Date<Iso>| {
        if disabled() || out_of_reach.run(date) {
            return;
        }
        active.set(date);
        match &range {
            Some(range) => match anchor.peek() {
                Some(first) => {
                    let picked = DateRange::new(first, date);
                    range.set(Some(picked));
                    anchor.set(None);
                    if let Some(on_range_change) = &on_range_change {
                        on_range_change.run(picked);
                    }
                }
                None => {
                    range.set(Some(DateRange::new(date, date)));
                    anchor.set(Some(date));
                }
            },
            None => value.set(Some(date)),
        }
        if let Some(on_change) = &on_change {
            on_change.run(date);
        }
    })
};
let presets = props.presets.clone();
let chosen_by = {
    let (range, value) = (range.clone(), value.clone());
    move |picks: Picks| -> Binding<bool> {
        match &range {
            Some(range) => range.clone().is(Some(picks.as_range())),
            None => value.clone().is(Some(picks.as_range().start())),
        }
    }
};
let within_reach = move |picks: Picks| {
    let picked = picks.as_range();
    !out_of_reach.run(picked.start()) && !out_of_reach.run(picked.end())
};
let apply: Handler<fn(Picks)> = {
    let (within_reach, disabled, on_change, on_range_change, range, value) = (
        within_reach.clone(),
        Rc::clone(&disabled),
        props.on_change.clone(),
        props.on_range_change.clone(),
        range.clone(),
        value.clone(),
    );
    Handler::from(move |picks: Picks| {
        if disabled() || !within_reach(picks) {
            return;
        }
        let picked = picks.as_range();
        active.set(picked.start());
        shown.set(Shown::from(&calendar(), picked.start()));
        view.set(View::Days);
        match &range {
            Some(range) => {
                range.set(Some(picked));
                anchor.set(None);
            }
            None => value.set(Some(picked.start())),
        }
        if let (Picks::Day(day), Some(on_change)) = (picks, &on_change) {
            on_change.run(day);
        }
        if let (Some(_), Some(on_range_change)) = (&range, &on_range_change) {
            on_range_change.run(picked);
        }
    })
};
let pick_period: Handler<fn(Date<Iso>)> = {
    let (disabled, roving, period_roving) =
        (Rc::clone(&disabled), roving.clone(), period_roving.clone());
    Handler::from(move |period: Date<Iso>| {
        let View::Periods(periods) = view.peek() else {
            return;
        };
        if disabled() || period_out_of_reach(periods, period) {
            return;
        }
        let calendar = calendar();
        match periods {
            Periods::Years => {
                if let Some(month) =
                    calendar.in_year(shown.peek().first(), calendar.year(period))
                {
                    let month = Periods::Months.start(&calendar, month);
                    cursor.set(month);
                    view.set(View::Periods(Periods::Months));
                    period_roving.reach(month);
                }
            }
            Periods::Months => {
                let day = calendar
                    .in_year(active.peek(), calendar.year(period))
                    .and_then(|day| calendar.in_month(day, calendar.month_of_year(period)));
                if let Some(day) = day.map(within) {
                    active.set(day);
                    shown.set(Shown::from(&calendar, day));
                    view.set(View::Days);
                    roving.reach(day);
                }
            }
        }
    })
};
let turn = move |by: i32| {
    let calendar = calendar();
    match view.peek() {
        View::Days => {
            shown.update(|shown| shown.turn(&calendar, DateStep::Months(by)));
            if let Some(moved) = calendar.step(active.peek(), DateStep::Months(by)) {
                active.set(moved);
            }
        }
        View::Periods(periods) => {
            if let Some(moved) = calendar.step(cursor.peek(), periods.turn(by)) {
                cursor.set(periods.start(&calendar, moved));
            }
        }
    }
};
let open = move || {
    let calendar = calendar();
    match view.peek() {
        View::Days => cursor.set(Periods::Months.start(&calendar, shown.peek().first())),
        View::Periods(Periods::Months) => {
            cursor.set(Periods::Years.start(&calendar, cursor.peek()))
        }
        View::Periods(Periods::Years) => {}
    }
    view.set(view.peek().next());
};
let title = move || {
    let calendar = calendar();
    match view.get() {
        View::Days => {
            let shown = shown.get().months(&calendar, months);
            match (shown.first(), shown.last()) {
                (Some(first), Some(last)) if first != last => format!(
                    "{} \u{2013} {}",
                    calendar.month_title(first.first()),
                    calendar.month_title(last.first())
                ),
                _ => calendar.month_title(shown.first().map_or(start, Month::first)),
            }
        }
        View::Periods(periods) => periods.title(&calendar, cursor.get()),
    }
};
let previous = move || {
    strings::text(match view.get() {
        View::Days => strings::PREVIOUS_MONTH,
        View::Periods(Periods::Months) => strings::PREVIOUS_YEAR,
        View::Periods(Periods::Years) => strings::PREVIOUS_YEARS,
    })
};
let next = move || {
    strings::text(match view.get() {
        View::Days => strings::NEXT_MONTH,
        View::Periods(Periods::Months) => strings::NEXT_YEAR,
        View::Periods(Periods::Years) => strings::NEXT_YEARS,
    })
};
let shown_months = memo(move || shown.get().months(&calendar(), months));
let rows = memo(move || match view.get() {
    View::Periods(periods) => periods.rows(&calendar(), cursor.get()),
    View::Days => Vec::new(),
});
let shown_day = move || shown.get().first();
let week_numbers = props.week_numbers;
let columns: u16 = if week_numbers { 8 } else { 7 };
let grid_width = shared::control_height(size) * f32::from(columns)
    + shared::gap_xs(size) * f32::from(columns - 1);
let day_disabled = Rc::clone(&disabled);
let unavailable = move || day_disabled();

let widest_month = grid_width * GROWTH;

[view]
row gap:(shared::gap_lg(size)) align:start justify:center wrap
    if !presets.get().is_empty()
        col role:namedgroup a11y_label:(strings::text(strings::PRESETS)) gap:(shared::gap_xs(size))
            for preset in $presets key preset.label().to_string()
                let picks = preset.peek().picks()
                let chosen = chosen_by(picks)
                button label:($preset.label().to_string()) variant:ghost tone:ink size:size
                        selected:chosen
                        disabled:(unavailable() || !within_reach(picks))
                        on_press:(move |_| apply.run(picks))
    col role:namedgroup a11y_label:$props.label described:(described()) invalid:(invalid()) gap:(shared::gap_sm(size)) grow:1 min_width:grid_width
            font_size:(size.text_scale())em color:(if unavailable() { shared::muted() } else { $text.ink })
        row align:center gap:(shared::gap_xs(size))
            button icon:Mark::ChevronBack label:(previous()) variant:ghost tone:ink size:size
                    disabled:(unavailable()) on_press:(move |_| turn(-1))
            button label:(title()) variant:ghost tone:ink size:size grow:1
                    disabled:(unavailable()) on_press:(move |_| open())
            button icon:Mark::ChevronForward label:(next()) variant:ghost tone:ink size:size
                    disabled:(unavailable()) on_press:(move |_| turn(1))
        col pad:(shared::gap_sm(size)) radius:(shared::radius_control() + shared::gap_sm(size))
                stroke:(invalid().then(shared::error_ink)) stroke_width:(shared::border_width())
            match $view as now key *now
                View::Days
                    row gap:(shared::gap_lg(size)) align:start justify:center wrap track_node_id:grids autofocus:fallback
                        for month in $shown_months key month.key()
                            let month = month.peek()
                            col gap:(shared::gap_xs(size)) grow:1 min_width:grid_width max_width:widest_month
                                if months > 1
                                    text "{calendar().month_title(month.first())}" text_align:center font_weight:600 a11y:hidden
                                grid cols:(columns) role:grid a11y_label:(calendar().month_title(month.first())) gap:(shared::gap_xs(size))
                                    box role:row contents
                                        if week_numbers
                                            text "{strings::text(strings::WEEK)}" text_align:center color:(shared::muted()) font_size:0.75em a11y:hidden
                                        for weekday in calendar().weekdays().to_vec()
                                            box role:columnheader a11y_label:(weekday.long().to_string()) min_width:(shared::control_height(size)) justify:center
                                                text "{weekday.narrow()}" text_align:center color:(shared::muted())
                                    for week in month.weeks(&calendar())
                                        box role:row contents
                                            if week_numbers
                                                text "{calendar().number(i64::from(calendar().week_of_year(week[0].0)))}" height:(shared::control_height(size))
                                                        text_align:center color:(shared::muted()) font_size:0.75em a11y:hidden
                                            for (date, in_month) in week
                                                date_picker_day date:date in_month:in_month roving:(roving.clone()) active:active picked:value range:range
                                                        algorithm:algorithm pick:(pick) out_of_reach:(out_of_reach) disabled:(unavailable()) size:size
                                    for _ in 0..month.spare_weeks(&calendar()) * usize::from(columns)
                                        box height:(shared::control_height(size))
                View::Periods(periods)
                    let periods = periods.peek()
                    grid cols:3 role:grid a11y_label:(title()) gap:(shared::gap_xs(size)) min_width:grid_width track_node_id:period_grid autofocus:fallback
                        for line in $rows key iso_key(line[0])
                            box role:row contents
                                for period in $line key iso_key(*period)
                                    date_picker_period period:(period.peek()) periods:periods roving:(period_roving.clone()) cursor:cursor showing:(shown_day())
                                            algorithm:algorithm pick:(pick_period) out_of_reach:(move |period| period_out_of_reach(periods, period))
                                            disabled:(unavailable()) size:size
