[logic]
use std::rc::Rc;

use crate::controls::date_input::date_input_part::{DateInputPartProps, date_input_part};
use crate::controls::date_input::parts::Parts;
use crate::shared;
use telar::ControlSize;
use telar_i18n::{Calendar, CalendarAlgorithm, Date, DateField, DatePiece, Iso};

/// One date typed a part at a time in a [`date_input`](crate::date_input) or a [`date_range_input`](crate::date_range_input): a group a reader hears by its name, holding the date's parts in the order, the direction and with the marks the locale writes a date in numbers, rebuilt as the locale changes.
pub(crate) struct Props {
    /// What a reader calls the date.
    #[props(into)]
    pub label: Reactive<String>,
    /// What the date's parts hold.
    pub parts: Parts,
    /// The calendar the date is counted in, `None` for the locale's.
    pub algorithm: Option<CalendarAlgorithm>,
    /// The day an empty part steps from.
    pub around: Rc<dyn Fn() -> Date<Iso>>,
    /// Hands the keyboard to the part `by` places on from a part of this date, across every date the field holds.
    pub walk: Rc<dyn Fn(&Parts, DateField, isize) -> bool>,
    /// Whether the date typed fails its checks.
    #[props(into, default)]
    pub invalid: Reactive<bool>,
    /// What describes the date, as its field's description.
    #[props(into, default)]
    pub described: Reactive<Option<String>>,
    /// How large the parts are drawn.
    #[props(default)]
    pub size: ControlSize,
}

let parts = props.parts.clone();
let algorithm = props.algorithm;
let size = props.size;
let calendar = move || Calendar::current(algorithm);
let shape = move || {
    (
        calendar().numeric_reads(),
        calendar().numeric_layout().to_vec(),
    )
};
let walk: Rc<dyn Fn(DateField, isize) -> bool> = {
    let (walk, parts) = (Rc::clone(&props.walk), parts.clone());
    Rc::new(move |field, by| walk(&parts, field, by))
};
let around = Rc::clone(&props.around);
let (invalid, described) = (props.invalid.clone(), props.described.clone());

[view]
row role:namedgroup a11y_label:(props.label.get()) align:center
    match shape() as shown key shown.clone()
        (reads, pieces)
            row dir:(reads) align:center
                for piece in pieces.clone()
                    match piece
                        DatePiece::Field(part)
                            date_input_part field:part parts:(parts.clone()) algorithm:algorithm around:(Rc::clone(&around))
                                    reads:reads walk:(Rc::clone(&walk)) invalid:(invalid.get()) described:(described.get()) size:size
                        DatePiece::Between(between)
                            text "{between}" color:(shared::muted()) a11y:hidden
