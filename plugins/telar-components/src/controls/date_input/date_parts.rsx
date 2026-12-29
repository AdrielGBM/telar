[logic]
use std::rc::Rc;

use crate::controls::date_input::date_input_part::{DateInputPartProps, date_input_part};
use crate::controls::date_input::parts::Parts;
use crate::shared;
use telar::{CalendarAlgorithm, ControlSize, NodeId};
use telar_i18n::{Calendar, Date, DateField, DatePiece, Iso};

/// One date typed a part at a time in a [`date_input`](crate::date_input), or one of the two of its range: a group a reader hears by its name, holding the date's parts in the order, the direction and with the marks the locale writes a date in numbers, rebuilt as the locale changes.
pub(crate) struct Props {
    /// What a reader calls the date.
    #[props(into)]
    pub label: Reactive<String>,
    /// What the date's parts hold.
    pub parts: Parts,
    /// The calendar the date is counted in, `None` for the locale's.
    pub algorithm: Option<CalendarAlgorithm>,
    /// The day an empty part steps from.
    #[props(into)]
    pub around: Reactive<Date<Iso>>,
    /// Hands the keyboard to the part `by` places on from a part of this date, across every date the field holds.
    #[props(some, default)]
    pub walk: Option<Handler<fn(Parts, DateField, isize) -> bool>>,
    /// Runs on Enter in a part: submits the form around the field, where there is one.
    #[props(some, default)]
    pub on_submit: Option<Handler>,
    /// Whether the date typed fails its checks.
    #[props(into, default)]
    pub invalid: Reactive<bool>,
    /// What describes the date, as its field's description.
    #[props(into, default)]
    pub described: Reactive<Option<String>>,
    /// The box holding what qualifies the field's caption, heard after what else describes each part.
    #[props(into, default)]
    pub described_by: Reactive<Option<NodeId>>,
    /// Whether the field must be filled in, which each part is announced as.
    #[props(into, default)]
    pub required: Reactive<bool>,
    /// What the field's color says, which the caret and the selection of each part are, if it has one.
    #[props(default)]
    pub tone: Option<Reactive<Tone>>,
    /// How large the parts are drawn.
    #[props(default)]
    pub size: ControlSize,
}

let parts = props.parts;
let algorithm = props.algorithm;
let size = props.size;
let calendar = move || Calendar::current(algorithm);
let shape = move || {
    (
        calendar().numeric_reads(),
        calendar().numeric_layout().to_vec(),
    )
};
let walk: Handler<fn(DateField, isize) -> bool> = {
    let walk = props.walk;
    Handler::from(move |field, by| walk.is_some_and(|walk| walk.run(parts, field, by)))
};
let around = props.around;
let (invalid, described) = (props.invalid, props.described);
let (described_by, required, tone) = (props.described_by, props.required, props.tone);

[view]
row role:namedgroup a11y_label:(props.label.get()) align:center
    match shape() as shown key shown.clone()
        (reads, pieces)
            row dir:(reads) align:center
                for piece in pieces.clone()
                    match piece
                        DatePiece::Field(part)
                            date_input_part field:part parts:parts algorithm:algorithm around:around
                                    reads:reads walk:(walk) on_submit:props.on_submit invalid:(invalid.get()) described:(described.get()) size:size
                                    described_by:(described_by.get()) required:(required.get()) tone:tone
                        DatePiece::Between(between)
                            text "{between}" color:(shared::muted()) a11y:hidden
