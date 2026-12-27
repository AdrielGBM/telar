[logic]
use std::cell::Cell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use telar::{
    AlignItems, Axis, Binding, Border, BoxText, Children, Clip, ClippedItem, Container,
    ControlSize, Direction, Handler, Insets, JustifyContent, LayoutError, LayoutItem,
    LayoutStyle, Look, NodeId, NumericValue, Reactive, RectStyle, RwSignal, ShapeStyle,
    SizeDimension, StyledContainer, Text, Tone, Transaction, Value, Variant, amend_surface,
    box_item,
    focus::{self, FocusId, Role, Step},
    signal, use_direction_at,
};

use crate::layout::control_part::control_part::PartMember;
use crate::look::ToneLook;
use crate::shared::edit::Edits;
use crate::shared::field_member::FieldMember;
use crate::shared::{self, Wash};
use crate::strings;
use crate::{CaptionedProps, LabelPlacement, captioned};

/// A slider's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every length is at the regular size and scaled with the slider's own, and every field left `None` follows the role named beside it, read when the slider paints.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct SliderTokens {
    /// Length of the track where what holds it leaves the room: shorter where it does not, and as its call places it (`width:100%`); a vertical slider's height. `None` is 16 ems of the document's text, a progress bar's length.
    pub width: Option<f32>,
    /// Thickness of the track. `None` is [`metrics::spacing`](crate::metrics::spacing).
    #[token(or = shared::spacing, scaled)]
    pub track: Option<f32>,
    /// Diameter of a thumb. `None` is [`metrics::icon_size`](crate::metrics::icon_size).
    #[token(or = shared::icon_size, scaled)]
    pub thumb: Option<f32>,
    /// Width of the ring that parts a thumb from the fill under it. `None` is the theme's `border_width_strong`.
    #[token(or = shared::border_width_strong)]
    pub ring: Option<f32>,
}

pub(crate) const WIDTH_EMS: f32 = 16.0;

impl SliderTokens {
    /// The track's length in a slider of `size` where what holds it leaves the room.
    pub fn width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.width, WIDTH_EMS)
    }
}

fn length(size: ControlSize) -> f32 {
    SliderTokens::current().width(size)
}
fn track_thickness(size: ControlSize) -> f32 {
    SliderTokens::current().track(size)
}
pub(crate) fn thumb_size(size: ControlSize) -> f32 {
    SliderTokens::current().thumb(size)
}

mod sealed {
    pub trait Sealed {}
    impl Sealed for f32 {}
    impl<const N: usize> Sealed for [f32; N] {}
}

/// What a [`slider`] holds, which says how many thumbs it is drawn with: an `f32` is one thumb, and `[f32; N]` is N thumbs, two for a range, ordered from the start of the range.
pub trait SliderValue: sealed::Sealed + Copy + PartialEq + 'static {
    /// How many thumbs a value of this type is drawn with.
    const THUMBS: usize;
    /// Where thumb `index` stands.
    fn thumb(&self, index: usize) -> f32;
    /// This value with thumb `index` at `at`.
    fn with_thumb(self, index: usize, at: f32) -> Self;
    /// The value a slider that keeps its own starts at over `min..=max`: its thumbs spread evenly from the start to the end, one thumb at the start.
    fn spread(min: f32, max: f32) -> Self;
}

impl SliderValue for f32 {
    const THUMBS: usize = 1;

    fn thumb(&self, _index: usize) -> f32 {
        *self
    }

    fn with_thumb(self, _index: usize, at: f32) -> Self {
        at
    }

    fn spread(min: f32, _max: f32) -> Self {
        min
    }
}

impl<const N: usize> SliderValue for [f32; N] {
    const THUMBS: usize = N;

    fn thumb(&self, index: usize) -> f32 {
        self[index]
    }

    fn with_thumb(mut self, index: usize, at: f32) -> Self {
        self[index] = at;
        self
    }

    fn spread(min: f32, max: f32) -> Self {
        let gaps = N.saturating_sub(1).max(1) as f32;
        std::array::from_fn(|index| min + (max - min) * index as f32 / gaps)
    }
}

/// A point of a [`slider`]'s range marked on its track, with what it is called written beside the track when it has a label.
#[derive(Clone)]
pub struct SliderMark {
    pub(crate) value: f32,
    label: Option<Reactive<String>>,
}

impl SliderMark {
    /// A tick at `value`, which has to lie in the slider's range.
    pub fn at(value: f32) -> Self {
        Self { value, label: None }
    }

    /// This mark, with `label` written beside the track where it stands: under a horizontal slider, after a vertical one.
    pub fn labeled(mut self, label: impl telar::IntoReactive<String>) -> Self {
        self.label = Some(label.into_reactive());
        self
    }

    /// A tick at every `step` of `range`, from its start to its end.
    pub fn steps(range: RangeInclusive<f32>, step: f32) -> Vec<Self> {
        let (start, end) = range.into_inner();
        if step <= 0.0 || start > end {
            return Vec::new();
        }
        let count = ((end - start) / step + 1e-4).floor() as usize;
        (0..=count)
            .map(|index| Self::at(start + index as f32 * step))
            .collect()
    }
}

/// One thumb or several dragged along a track over a range, or stepped with the arrow keys: a value, or several ([`SliderValue`]), picked by position.
///
/// Each thumb is a slider to a reader, called by the label (and by its place among several), with its value in the range, or the words [`format`](SliderProps::format) gives it. A press on the track takes the thumb nearest it there and gives it the keyboard, and one on a thumb moves it only as the pointer does. Escape, another button or the window losing focus before letting go puts back what the stroke moved. The arrows step it, Shift taking ten steps and Alt a tenth of one, finer than a drag lands on, Page Up and Page Down by a tenth of the range, Home and End to as far as it goes. Every change goes through its [`transaction`](SliderProps::transaction), a drag as one. A thumb never passes another. Across, the fill and the thumbs run from the inline start, and the arrows that point along the line follow it; up a vertical slider, they rise.
///
/// In a [`toolbar`](crate::toolbar) each thumb is an item of the toolbar's one stop: Enter or a press hands it the keyboard, its arrows with it, and Escape gives the keyboard back.
///
/// Inside a [`field`](crate::field), every thumb is described by the field's description and errors, announced invalid while there is an error and required while the field is, and the slider is drawn in the danger tone while invalid. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
#[props(former(range = "write its ends as `min:` and `max:`", color = tone, track_color = "draw the track in its `track` slot"))]
pub struct Props<T: SliderValue> {
    /// What the slider holds, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which says how many thumbs it draws: an `f32` is one thumb, `[f32; 2]` a range. Values outside the range are drawn at its ends. `None` (the default) is a slider that keeps its own value, its thumbs starting spread from the start of the range to its end ([`SliderValue::spread`]). Ignored when [`transaction`](Self::transaction) is given: its signal is the value.
    #[props(some, into, default)]
    pub value: Option<Binding<T>>,
    /// The transaction every change goes through, joining one a popover already opened on the same value: a drag, a press on the track or an arrow is one commit each, so an application with a history of its own adds a step to it on each, and one that ends where it began is heard as a revert. `None` makes one over the value.
    #[props(some, default)]
    pub transaction: Option<Transaction<T>>,
    /// The value at the start of the track, `0.0` by default. A slider whose `min` is not below its [`max`](Self::max) is an error when it is built.
    pub min: f32 = 0.0,
    /// The value at the end of the track, `1.0` by default.
    pub max: f32 = 1.0,
    /// The step a value snaps to and an arrow key moves by. `None` (the default) is continuous, the keys moving a twentieth of the range; a step that is not above zero is an error when the slider is built.
    #[props(some, default)]
    pub step: Option<f32>,
    /// Which way the track runs: across (the default), or up, its start at the bottom.
    #[props(default = Axis::Horizontal)]
    pub orientation: Axis,
    /// Points of the range marked on the track, each written beside it when labeled. A mark outside the range is an error when the slider is built.
    #[props(default)]
    pub marks: Vec<SliderMark>,
    /// Writes what the slider holds at the end of the caption's line, or after the track when no caption stands above it, the values of several thumbs joined. Off by default.
    #[props(default)]
    pub readout: bool,
    /// How a value is written where [`readout`](Self::readout) writes it, and the words a reader hears for each thumb's value. `None` (the default) writes the number with up to three decimals, or as many as the step has where that is more, after the language's separator, as a [`number_input`](crate::number_input) does, and leaves a reader the bare number.
    #[props(some, default)]
    pub format: Option<Handler<fn(f32) -> String>>,
    /// A small caption by the track, and what a reader calls each thumb. With `label_hidden` it is not drawn and still names the thumbs.
    #[props(into)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the track (the default) or beside it, at its start. Beside it inside a [`field_group`](crate::field_group), every such caption takes the widest one's width, so the tracks line up.
    #[props(default)]
    pub label_placement: LabelPlacement,
    /// What qualifies the caption, drawn after it on its line: a `tag` saying the field is recommended, or in beta. Not part of the name a reader calls a thumb by: heard after what describes it.
    #[props(default)]
    pub label_note: Children,
    /// Leaves the label undrawn while it stays the name a reader hears, for a slider whose meaning the place around it already shows. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// How large the slider is drawn: its track, thumbs and caption, and the length it takes where what holds it leaves the room, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// What the slider's color says: a named tone, or a color of the caller's (`tone:$theme.brand`). The fill and the thumbs carry it whole and the track a wash of it, as a progress bar's do.
    #[props(into, default)]
    pub tone: Reactive<Tone>,
    /// Whether the slider is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it takes no press, its thumbs are skipped by Tab and announced as disabled, and it draws muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Runs with what the slider holds whenever a thumb moves, and again with what it held before when a drag is given up. A [`transaction`](Self::transaction) says where a drag begins and ends.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(T)>>,
    /// What the track is drawn as, in place of the theme's track and its fill: laid along the lane under the thumbs, as thick as it is drawn, such as the gradient of one channel of a color. Its thumbs are drawn in the slider's `tone`, a color of the caller's (`Tone::Color`) where the track's colors are what the value says.
    #[props(default, excludes(fill_style, style))]
    pub track: Children,
    /// Amends the paint of the fill, the part of the track between the start and the thumb, or between the first thumb and the last.
    #[props(some, default)]
    pub fill_style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// Amends the paint of the track, the slider's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`SliderTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

/// How the slider is drawn while it reads: its tone, disabled or not, and the ink of the place it sits in, which its colors are worked out from.
#[derive(Clone)]
struct Paint {
    solid: ToneLook,
    soft: ToneLook,
    unavailable: Rc<dyn Fn() -> bool>,
    around: RwSignal<BoxText>,
}

impl Paint {
    fn ink(&self) -> telar::Color {
        self.around.get().ink
    }

    fn track(&self) -> telar::Color {
        match (self.unavailable)() {
            true => Wash::Held.tint(shared::muted()),
            false => self.soft.fill(self.ink()),
        }
    }

    fn fill(&self) -> telar::Color {
        match (self.unavailable)() {
            true => shared::muted(),
            false => self.solid.fill(self.ink()),
        }
    }

    fn on_fill(&self) -> telar::Color {
        match (self.unavailable)() {
            true => shared::surface(),
            false => self.solid.ink(self.ink()),
        }
    }
}

/// Where a share of the track stands, from its start: across from the inline start, or up from the bottom.
fn along(style: LayoutStyle, orientation: Axis, share: f32) -> LayoutStyle {
    match orientation {
        Axis::Horizontal => style.inset_start(SizeDimension::Percent(share)),
        Axis::Vertical => style.inset_bottom(SizeDimension::Percent(share)),
    }
}

/// The box the thumbs travel in: the lane, less a thumb at its end, so a thumb at either end of the range stands inside the lane.
fn travel(orientation: Axis, size: ControlSize) -> LayoutStyle {
    let travel = LayoutStyle::new().absolute();
    match orientation {
        Axis::Horizontal => travel
            .inset_top(0.0)
            .inset_bottom(0.0)
            .inset_start(0.0)
            .inset_end(thumb_size(size)),
        Axis::Vertical => travel
            .inset_start(0.0)
            .inset_end(0.0)
            .inset_bottom(0.0)
            .inset_top(thumb_size(size)),
    }
}

/// A box a thumb wide standing at `share` of the travel, across the whole lane: a thumb, or a mark's tick centered in it.
fn spot(orientation: Axis, size: ControlSize, share: f32) -> LayoutStyle {
    let spot = LayoutStyle::row()
        .absolute()
        .width(thumb_size(size))
        .height(thumb_size(size))
        .align(AlignItems::CENTER)
        .justify(JustifyContent::CENTER);
    let spot = match orientation {
        Axis::Horizontal => spot.inset_top(0.0),
        Axis::Vertical => spot.inset_start(0.0),
    };
    along(spot, orientation, share)
}

/// How far the lane's grab area reaches past its long sides, so a slider drawn thinner than the smallest target is still taken hold of across one.
fn grab_outset(orientation: Axis, size: ControlSize) -> Insets {
    let reach = ((shared::MIN_TARGET - thumb_size(size)) / 2.0).max(0.0);
    match orientation {
        Axis::Horizontal => Insets::new(reach, 0.0, reach, 0.0),
        Axis::Vertical => Insets::new(0.0, reach, 0.0, reach),
    }
}

fn caption_line(text: BoxText, size: ControlSize) -> f32 {
    telar::single_line_box(text.em * size.text_scale() * shared::CAPTION_RATIO)
}

fn caption_text(size: ControlSize, ink: bool) -> impl Fn(telar::TextStyle) -> telar::TextStyle {
    move |text| {
        let text = shared::control_text(size, text, shared::CAPTION_RATIO);
        match ink {
            true => text,
            false => text.with_color(shared::muted()),
        }
    }
}

/// The labels of `marks`, each beside the track where it stands: a line under a horizontal track, a column after a vertical one as wide as its widest label.
fn mark_labels(
    marks: &[(f32, Reactive<String>)],
    orientation: Axis,
    size: ControlSize,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let mut placed: Vec<Box<dyn LayoutItem>> = Vec::with_capacity(marks.len());
    for (share, label) in marks {
        let (share, label) = (*share, label.clone());
        let text = Text::declaring(
            move || label.get(),
            LayoutStyle::new().shrink(0.0),
            caption_text(size, false),
        )?;
        let at = move || {
            let at = LayoutStyle::row().absolute().align(AlignItems::CENTER);
            let at = match orientation {
                Axis::Horizontal => at
                    .inset_top(0.0)
                    .inset_bottom(0.0)
                    .width(thumb_size(size))
                    .justify(JustifyContent::CENTER),
                Axis::Vertical => at.inset_start(0.0).height(thumb_size(size)),
            };
            along(at, orientation, share)
        };
        placed.push(box_item(
            Container::new(at(), vec![box_item(text)])?.styled_by(at),
        ));
    }
    let travel_box = move || travel(orientation, size);
    let travel_items = box_item(Container::new(travel_box(), placed)?.styled_by(travel_box));
    let around = signal(BoxText::initial());
    let item: Box<dyn LayoutItem> = match orientation {
        Axis::Horizontal => {
            let line = move || LayoutStyle::new().height(caption_line(around.get(), size));
            box_item(
                StyledContainer::new(line(), |_r| RectStyle::default(), vec![travel_items])?
                    .track_text(around)
                    .styled_by(line),
            )
        }
        Axis::Vertical => {
            let mut sizers: Vec<Box<dyn LayoutItem>> = Vec::with_capacity(marks.len());
            for (_, label) in marks {
                let label = label.clone();
                sizers.push(box_item(Text::declaring(
                    move || label.get(),
                    LayoutStyle::new(),
                    caption_text(size, false),
                )?));
            }
            // The labels stand where their values put them, out of the flow, so a column of them that is never drawn is what makes this one as wide as the widest.
            let sizer = ClippedItem::new(
                box_item(Container::new(LayoutStyle::column().height(0.0), sizers)?),
                Clip::both(),
            );
            box_item(Container::new(
                LayoutStyle::new(),
                vec![box_item(sizer), travel_items],
            )?)
        }
    };
    Ok(telar::Accessible::a11y_hidden(item))
}

/// The thumb a drag holds, by its place among them.
#[derive(Clone, Copy)]
struct Grab {
    index: usize,
    on_thumb: Option<OnThumb>,
    /// Whether the stroke has moved the thumb it holds, so it is that one until it is let go.
    moved: bool,
}

/// A thumb pressed where it stands, which moves by what the pointer does rather than jump to be centered under it.
#[derive(Clone, Copy)]
struct OnThumb {
    found: f32,
    pressed: f32,
    off_center: f32,
}

/// The thumb a press at `at` takes hold of: the nearest one, and of several standing together, the one that can move toward it.
pub(crate) fn nearest<T: SliderValue>(value: &T, at: f32) -> usize {
    let mut best = 0;
    for index in 1..T::THUMBS {
        let distance = (value.thumb(index) - at).abs();
        let best_distance = (value.thumb(best) - at).abs();
        if distance < best_distance || (distance == best_distance && at > value.thumb(index)) {
            best = index;
        }
    }
    best
}

/// Of the thumbs standing where `index` stands, the one that can move toward `at`: the last of them toward the end of the range, the first toward its start.
fn parting<T: SliderValue>(value: &T, index: usize, at: f32) -> usize {
    let stands = value.thumb(index);
    let mut together = (0..T::THUMBS).filter(|&other| value.thumb(other) == stands);
    match at > stands {
        true => together.next_back(),
        false => together.next(),
    }
    .unwrap_or(index)
}

let step = props.step;
let orientation = props.orientation;
let marks = props.marks;
let readout = props.readout;
let format = props.format;
let label = props.label;
let label_placement = props.label_placement;
let label_note = props.label_note;
let label_hidden = props.label_hidden;
let size = props.size;
let tone = props.tone;
let disabled = props.disabled;
let on_change = props.on_change;
let fill_style = props.fill_style;
let style = props.style;
let drawn_track = FieldMember::slot(&props.track);
let (min, max) = shared::ordered("slider", props.min, props.max)?;
if min == max {
    return Err(LayoutError::Engine(format!(
        "slider: its range holds the one value {min}, which leaves nothing to slide over"
    )));
}
let transaction = props.transaction.unwrap_or_else(|| {
    Transaction::new(
        props
            .value
            .unwrap_or_else(|| signal(T::spread(min, max)).into()),
    )
});
let value: Binding<T> = transaction.target();
if T::THUMBS == 0 {
    return Err(LayoutError::Engine(
        "slider: a value of no thumbs leaves nothing to slide".into(),
    ));
}
if let Some(outside) = marks.iter().find(|mark| !(min..=max).contains(&mark.value)) {
    return Err(LayoutError::Engine(format!(
        "slider: a mark at {} lies outside its range {min} to {max}",
        outside.value
    )));
}
let step = step
    .map(|step| shared::positive_step("slider", step))
    .transpose()?;

let member = FieldMember::find();
{
    let value = value.clone();
    member.holds(move || value.get());
}
let unavailable: Rc<dyn Fn() -> bool> = Rc::new(member.disabled(disabled));
let invalid: Rc<dyn Fn() -> bool> = Rc::new(member.invalid());
let shown_tone = {
    let invalid = Rc::clone(&invalid);
    Reactive::of(move || match invalid() {
        true => Tone::Danger,
        false => tone.get(),
    })
};
let around = signal(BoxText::initial());
let paint = Paint {
    solid: ToneLook::shown(shown_tone.clone(), Variant::Solid),
    soft: ToneLook::shown(shown_tone, Variant::Soft),
    unavailable: Rc::clone(&unavailable),
    around,
};

let share = move |at: f32| ((at - min) / (max - min)).clamp(0.0, 1.0);
let snap = move |at: f32| match step {
    Some(step) => {
        // Rounding can walk a boundary value just past min or max.
        let steps = ((at - min) / step).round();
        (min + steps * step).clamp(min, max)
    }
    None => at.clamp(min, max),
};
// One step per press, or a twentieth of the range when the caller named none: the granularity a continuous value has to invent for a keyboard.
let stride = step.unwrap_or((max - min) / 20.0);
let page = match step {
    Some(step) => (((max - min) / 10.0 / step).round().max(1.0)) * step,
    None => (max - min) / 10.0,
};
let edits = Edits::new(transaction, on_change);
// `fineness` is how much of a step the change is worked out in: the whole one, or the tenth Alt asks an arrow for, whose decimals a value moved by it lands on.
let commit: Handler<fn(usize, f32, f32) -> bool> =
    Handler::from(move |index: usize, at: f32, fineness: f32| {
        let now = value.peek();
        let low = match index {
            0 => min,
            _ => now.thumb(index - 1),
        };
        let high = match index + 1 == T::THUMBS {
            true => max,
            false => now.thumb(index + 1),
        };
        let at = at.clamp(low, high);
        let at = step.map_or(at, |step| shared::landed(at, min, step * fineness));
        edits.set(now.with_thumb(index, at))
    });
let said = {
    let format = format.clone();
    move |at: f32| {
        let reading = NumericValue::new(
            f64::from(min)..=f64::from(max),
            f64::from(at.clamp(min, max)),
        )
        .ok()?;
        Some(Value::Number {
            reading,
            text: format.as_ref().map(|format| format.run(at).into()),
        })
    }
};

let has_caption = !label_hidden;
let note: RwSignal<Option<NodeId>> = signal(None);
let described = member.description();
let required = member.required();

let part = PartMember::find();
let mut thumbs: Vec<StyledContainer> = Vec::with_capacity(T::THUMBS);
for index in 0..T::THUMBS {
    let at = {
        let value = value.clone();
        move || share(value.get().thumb(index))
    };
    let placed = {
        let at = at.clone();
        move || spot(orientation, size, at())
    };
    let painted = paint.clone();
    let shift = {
        let (commit, value) = (commit, value.clone());
        move |distance: f32, factor: f32| {
            let at = value.peek().thumb(index) + distance * factor;
            commit.run(index, at, factor.min(1.0))
        }
    };
    let name = {
        let label = label.clone();
        move || match T::THUMBS {
            1 => label.get(),
            count => strings::text_with(
                strings::THUMB_OF,
                &[
                    ("label", &label.get()),
                    ("position", &(index + 1).to_string()),
                    ("count", &count.to_string()),
                ],
            ),
        }
    };
    let thumb = StyledContainer::new(
        placed(),
        move |r| {
            let fill = painted.fill();
            RectStyle::default()
                .with_fill(fill)
                .with_border(Border::uniform(
                    shared::thumb_on(fill),
                    SliderTokens::current().ring(),
                ))
                .with_radius(shared::pill(r))
        },
        vec![],
    )?
    .styled_by(placed)
    .stop(Role::Slider)
    .oriented(orientation);
    let thumb_node = thumb.layout_node();
    let thumb = telar::Accessible::a11y_label(thumb, name)
        .valued({
            let (value, said) = (value.clone(), said.clone());
            move || said(value.get().thumb(index))
        })
        .on_step({
            let shift = shift.clone();
            move |step| match step {
                Step::Increment => shift(stride, 1.0),
                Step::Decrement => shift(-stride, 1.0),
            }
        })
        .on_assign(move |assigned| {
            assigned
                .reading()
                .is_some_and(|reading| commit.run(index, snap(reading.now() as f32), 1.0))
        })
        .on_key(move |key: &telar::Key| {
            use telar::NamedKey::*;
            let rising = match (orientation, use_direction_at(thumb_node)) {
                (Axis::Horizontal, Direction::Rtl) => -1.0,
                _ => 1.0,
            };
            let factor = telar::step_factor(telar::modifiers());
            match key {
                telar::Key::Named(ArrowUp) => shift(stride, factor),
                telar::Key::Named(ArrowDown) => shift(-stride, factor),
                telar::Key::Named(ArrowRight) => shift(rising * stride, factor),
                telar::Key::Named(ArrowLeft) => shift(-rising * stride, factor),
                telar::Key::Named(PageUp) => shift(page, 1.0),
                telar::Key::Named(PageDown) => shift(-page, 1.0),
                telar::Key::Named(Home) => commit.run(index, min, 1.0),
                telar::Key::Named(End) => commit.run(index, max, 1.0),
                _ => return false,
            };
            true
        })
        .disabled({
            let unavailable = Rc::clone(&unavailable);
            move || unavailable()
        })
        .described_by(move || note.get())
        .described(described.clone())
        .invalid({
            let invalid = Rc::clone(&invalid);
            move || invalid()
        })
        .required(required.clone());
    let unavailable = Rc::clone(&unavailable);
    part.entered(
        signal(thumb.focus_id()),
        signal(Some(thumb_node)),
        move || !unavailable(),
    );
    thumbs.push(thumb);
}
let thumb_ids: Rc<[Option<FocusId>]> = thumbs.iter().map(StyledContainer::focus_id).collect();

let filled = {
    let value = value.clone();
    move || {
        let now = value.get();
        let last = share(now.thumb(T::THUMBS - 1));
        match T::THUMBS {
            1 => (0.0, last),
            _ => (share(now.thumb(0)), last),
        }
    }
};
let fill_box = {
    let filled = filled.clone();
    move || {
        let (start, end) = filled();
        let fill = LayoutStyle::new().absolute();
        let fill = match orientation {
            Axis::Horizontal => fill
                .inset_top(0.0)
                .inset_bottom(0.0)
                .width(SizeDimension::Percent(end - start)),
            Axis::Vertical => fill
                .inset_start(0.0)
                .inset_end(0.0)
                .height(SizeDimension::Percent(end - start)),
        };
        along(fill, orientation, start)
    }
};
let track_box = move || {
    let track = LayoutStyle::new().grow(1.0);
    match orientation {
        Axis::Horizontal => track.height(track_thickness(size)),
        Axis::Vertical => track.width(track_thickness(size)),
    }
};
let track: Box<dyn LayoutItem> = match drawn_track.is_handed() {
    true => box_item(Container::new(
        LayoutStyle::column().grow(1.0),
        drawn_track.build()?,
    )?),
    false => {
        let fill = {
            let paint = paint.clone();
            StyledContainer::new(
                fill_box(),
                move |r| {
                    let rest = RectStyle::default()
                        .with_fill(paint.fill())
                        .with_radius(shared::pill(r));
                    amend_surface(rest, r, &fill_style)
                },
                vec![],
            )?
            .styled_by(fill_box)
        };
        let paint = paint.clone();
        box_item(
            StyledContainer::new(
                track_box(),
                move |r| {
                    let rest = RectStyle::default()
                        .with_fill(paint.track())
                        .with_radius(shared::pill(r));
                    amend_surface(rest, r, &style)
                },
                vec![box_item(fill)],
            )?
            .styled_by(track_box),
        )
    }
};

let mut travelling: Vec<Box<dyn LayoutItem>> = Vec::with_capacity(marks.len() + T::THUMBS);
for mark in &marks {
    let at = share(mark.value);
    let placed = move || spot(orientation, size, at);
    let painted = paint.clone();
    let reached = filled.clone();
    let tick = move || {
        let side = track_thickness(size) / 2.0;
        LayoutStyle::new().width(side).height(side)
    };
    let dot = StyledContainer::new(
        tick(),
        move |r| {
            let (start, end) = reached();
            let ink = match (start..=end).contains(&at) {
                true => painted.on_fill(),
                false => shared::muted(),
            };
            RectStyle::default()
                .with_fill(ink)
                .with_radius(shared::pill(r))
        },
        vec![],
    )?
    .styled_by(tick);
    travelling.push(box_item(
        Container::new(placed(), vec![box_item(dot)])?.styled_by(placed),
    ));
}
travelling.extend(thumbs.into_iter().map(box_item));
let travel_box = move || travel(orientation, size);
let thumbs_box = Container::new(travel_box(), travelling)?.styled_by(travel_box);

let lane_box = move || {
    let lane = match orientation {
        Axis::Horizontal => LayoutStyle::row().height(thumb_size(size)),
        Axis::Vertical => LayoutStyle::column()
            .width(thumb_size(size))
            .height(length(size)),
    };
    lane.align(AlignItems::CENTER)
};
let lane = StyledContainer::new(
    lane_box(),
    |_r| RectStyle::default(),
    vec![track, box_item(thumbs_box)],
)?;
let lane_node = lane.layout_node();
let lane_rect = telar::layout_signal(lane_node).expect("the lane is registered");
let grabbed: Rc<Cell<Option<Grab>>> = Rc::default();
let lane = lane
    .track_text(around)
    .styled_by(lane_box)
    .hit_outset(Reactive::of(move || grab_outset(orientation, size)))
    .disabled({
        let unavailable = Rc::clone(&unavailable);
        move || unavailable()
    })
    .on_drag({
        let grabbed = Rc::clone(&grabbed);
        move |x, y| {
            let rect = lane_rect.peek();
            let thumb = thumb_size(size);
            let (extent, along) = match (orientation, use_direction_at(lane_node)) {
                (Axis::Horizontal, Direction::Rtl) => (rect.width, rect.width - x),
                (Axis::Horizontal, _) => (rect.width, x),
                (Axis::Vertical, _) => (rect.height, rect.height - y),
            };
            let room = (extent - thumb).max(1.0);
            let at = |along: f32| {
                let t = ((along - thumb / 2.0) / room).clamp(0.0, 1.0);
                snap(min + t * (max - min))
            };
            let mut grab = grabbed.get().unwrap_or_else(|| {
                let now = value.peek();
                let index = nearest(&now, at(along));
                if let Some(id) = thumb_ids[index] {
                    focus::request(id);
                }
                let found = now.thumb(index);
                let off_center = along - (share(found) * room + thumb / 2.0);
                Grab {
                    index,
                    on_thumb: (off_center.abs() <= thumb / 2.0).then_some(OnThumb {
                        found,
                        pressed: along,
                        off_center,
                    }),
                    moved: false,
                }
            });
            match grab.on_thumb {
                Some(held) if held.pressed == along => {
                    edits.set(value.peek().with_thumb(grab.index, held.found));
                }
                held => {
                    let to = at(along - held.map_or(0.0, |held| held.off_center));
                    let now = value.peek();
                    if !grab.moved && to != now.thumb(grab.index) {
                        grab.index = parting(&now, grab.index, to);
                        grab.moved = true;
                        if let Some(id) = thumb_ids[grab.index] {
                            focus::request(id);
                        }
                    }
                    commit.run(grab.index, to, 1.0);
                }
            }
            grabbed.set(Some(grab));
        }
    })
    .on_drag_end({
        let grabbed = Rc::clone(&grabbed);
        move |_x, _y| grabbed.set(None)
    })
    .drag_transaction(transaction)
    .on_drag_cancel(move || grabbed.set(None));

let labeled: Vec<(f32, Reactive<String>)> = marks
    .iter()
    .filter_map(|mark| Some((share(mark.value), mark.label.clone()?)))
    .collect();
let horizontal = orientation == Axis::Horizontal;
let preferred = || Reactive::of(move || length(size));
if horizontal {
    member.prefers_width(move || length(size));
}
let caption_width = (horizontal && !member.in_field() && has_caption).then(preferred);
let own_width = horizontal && !member.in_field() && !has_caption;
let filling = shared::sheet::filling();
let control_box = move || {
    let control = match orientation {
        Axis::Horizontal => LayoutStyle::column().gap(shared::gap_xs(size)),
        Axis::Vertical => LayoutStyle::row().gap(shared::gap_sm(size)),
    };
    match own_width && !filling() {
        true => shared::preferred_width(control, length(size)),
        false => control,
    }
};
let mut parts: Vec<Box<dyn LayoutItem>> = vec![box_item(lane)];
if !labeled.is_empty() {
    parts.push(mark_labels(&labeled, orientation, size)?);
}
let control = box_item(Container::new(control_box(), parts)?.styled_by(control_box));

let written = readout.then(|| {
    let value = value.clone();
    let format: Handler<fn(f32) -> String> = format.unwrap_or_else(|| {
        Handler::from(move |at| shared::plain_number(at, step.unwrap_or(1.0)))
    });
    Children::one(move || {
        let (format, value) = (format, value.clone());
        let text = Text::declaring(
            move || {
                let now = value.get();
                (0..T::THUMBS)
                    .map(|index| format.run(now.thumb(index)))
                    .collect::<Vec<_>>()
                    .join(" – ")
            },
            LayoutStyle::new(),
            caption_text(size, true),
        )?;
        Ok(telar::Accessible::a11y_hidden(box_item(text)))
    })
});
let caption_mark = member.caption_mark();
let held = Cell::new(Some(control));
let control = Children::one(move || Ok(held.take().expect("a slider's track is placed once")));
let caption = match has_caption {
    true => label,
    false => Reactive::default(),
};
let line = Reactive::of(move || thumb_size(size));
let written = written.unwrap_or_default();

[view]
captioned size:size label:caption placement:label_placement note:label_note track_note_id:note line:line required:caption_mark preferred_width:caption_width value:written
    children control
