//! [`color_picker`]: a color chosen on a saturation and brightness area, hue and opacity sliders, fields in hex, RGB or HSL, and a row of swatches.

use std::cell::Cell;
use std::rc::Rc;

use telar::__markup::{MarkupCall, markup};
use telar::{
    Accessible, AlignItems, Binding, Border, BorderRadius, Canvas, Children, Clip, ClippedItem,
    Color, Container, Cursor, Direction, Gradient, Handler, Key, LayoutError, LayoutItem,
    LayoutStyle, ModifiersState, NamedKey, NumericValue, Paint, Point, Props, Reactive, Rect,
    RectStyle, RenderNode, RovingAxis, RovingGroup, RwSignal, ShapeStyle, StyledContainer, Text,
    Tone, Transaction, Transform, Variant, amend_surface, box_item, children, effect,
    focus::{self, FocusId, Role, Step},
    signal, step_factor, untrack, use_direction, use_direction_at,
};

use crate::controls::text_input::text_input::{TextInputProps, text_input};
use crate::layout::control_part::control_part::PartMember;
use crate::layout::framed::framed::concentric;
use crate::shared;
use crate::shared::edit::Edits;
use crate::shared::field_member::FieldMember;
use crate::strings;
use crate::{
    CaptionedProps, LabelPlacement, NumberButtons, NumberInputProps, OptionProps, SelectProps,
    Selection, SliderProps, SliderTokens, ToggleGroupProps, captioned, number_input, option,
    select, slider, toggle_group,
};
use telar::ControlSize;

/// A color picker's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the role named beside it, read when the picker paints.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct ColorPickerTokens {
    /// The width a picker takes where what holds it leaves the room, at the regular size and scaled with the picker's own: narrower where it does not, and as its call places it (`width:100%`). `None` is 21 ems of the document's text, room for a format and four channel fields on one line.
    pub width: Option<f32>,
    /// Corner radius of the saturation and brightness area and of the chip showing the color. `None` is the theme's `radius_control`.
    #[token(or = shared::radius_control)]
    pub radius: Option<f32>,
    /// Width of the ring round each thumb. `None` is the theme's `border_width_strong`.
    #[token(or = shared::border_width_strong)]
    pub ring: Option<f32>,
}

const WIDTH_EMS: f32 = 21.0;

impl ColorPickerTokens {
    /// The width a picker of `size` takes where what holds it leaves the room.
    pub fn width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.width, WIDTH_EMS)
    }
}

const AREA_RATIO: f32 = 0.62;
/// One arrow-key step on any channel, as a share of its range.
const KEY_STEP: f32 = 0.01;
/// How faded a disabled picker is drawn, whole, since its colors are what it shows and cannot be drawn muted as another control is.
const DISABLED_OPACITY: f32 = 0.5;
/// The width of the select choosing how the color is written, in ems of the document'"'"'s text: room for its longest choice and its chevron.
const FORMAT_EMS: f32 = 5.5;
/// The least a channel field takes, in ems of the document's text: room for three digits inside its frame. Where the picker has less for every channel on one line, they wrap, and where it has less for them beside the format, they go under it.
const CHANNEL_EMS: f32 = 3.4;
/// The least the hex field takes, in ems of the document's text: room for a color with its alpha, `#rrggbbaa`. Where the picker has less beside the format, the field goes under it.
const HEX_EMS: f32 = 6.5;
/// How much more of the row's spare room the fields take than the format select beside them.
const FIELDS_SHARE: f32 = 1000.0;

fn gap(size: ControlSize) -> f32 {
    shared::gap_md(size)
}
fn thumb_size(size: ControlSize) -> f32 {
    shared::icon_size(size)
}
/// A channel's track sits inside its thumb by the smallest step on each side.
fn track_height(size: ControlSize) -> f32 {
    thumb_size(size) - shared::gap_xs(size) * 2.0
}
/// The chip spans the channels beside it from the top of the first thumb to the bottom of the last: each channel stands a pointer target tall, its thumb centered in it.
fn chip_size(size: ControlSize, channels: usize) -> f32 {
    thumb_size(size) + channels.saturating_sub(1) as f32 * shared::MIN_TARGET
}
/// Sets the channels a pointer target apart, center to center, each thumb drawn smaller than one and found across one.
fn channel_gap(size: ControlSize) -> f32 {
    (shared::MIN_TARGET - thumb_size(size)).max(0.0)
}
fn checker_cell(size: ControlSize) -> f32 {
    shared::gap_sm(size)
}

fn ring(color: Color) -> Border {
    Border::uniform(color, ColorPickerTokens::current().ring())
}

fn rounded() -> BorderRadius {
    BorderRadius::all(ColorPickerTokens::current().radius())
}

/// A color picked on a saturation and brightness area, a hue slider and, unless turned off, an opacity slider; typed as hex, RGB or HSL; or chosen from a row of swatches, the [`toggle_item`](crate::toggle_item)s it holds.
///
/// Every change goes through its [`transaction`](ColorPickerProps::transaction), whichever part it is made on, a drag as one. A press on a thumb moves it only as the pointer does, and Escape, another button or the window losing focus before a drag is let go puts back the color, and the hue shown with one that has none.
///
/// The picker is a group of controls named by its `label`. Inside a [`field`](crate::field), the group is described by the field's description and errors and announced invalid while there is an error, each swatch not pressed drawn with its frame in the danger tone; while the field is required, the mark stands after its caption and a reader hears "Required" first in what describes the group, since a group is not filled in itself. Inside a [`field_group`](crate::field_group), it is disabled while the group is.
#[derive(Props)]
#[props(former(
    swatches = "write a `toggle_item` for each, with a `Color` as its `value:`",
    swatch_names = "write each as the `label:` of its `toggle_item`"
))]
pub struct ColorPickerProps {
    /// The bound color. `None` (the default) is uncontrolled, starting at the theme accent. Ignored when [`transaction`](Self::transaction) is given: its signal is the value.
    #[props(some, into, default)]
    pub value: Option<Binding<Color>>,
    /// The transaction every change goes through, joining one a popover already opened on the same value: a drag, an arrow, a color typed or a swatch is one commit each, so an application with a history of its own adds a step to it on each, and one that ends where it began is heard as a revert. `None` makes one over the value.
    #[props(some, default)]
    pub transaction: Option<Transaction<Color>>,
    /// Offers an opacity slider and reads and writes the color's alpha in its fields. On by default; off, the color's alpha is left as it was.
    #[props(default = true)]
    pub alpha: bool,
    /// How large the picker is drawn: its thumbs, tracks, chip, fields, swatches, caption and gaps, and the width it takes where what holds it leaves the room, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// A small caption stacked above the picker, and what a reader calls it. With `label_hidden` it is not drawn and still names the picker.
    #[props(into)]
    pub label: Reactive<String>,
    /// Where the caption stands: above the picker (the default) or beside it, at its start.
    #[props(default)]
    pub label_placement: LabelPlacement,
    /// What qualifies the caption, drawn after it on its line. Not part of the name a reader calls the picker by: heard after what describes it.
    #[props(default)]
    pub label_note: Children,
    /// Leaves the caption undrawn while it stays the name a reader hears. A component that takes a `label` and this flag means the same by it.
    #[props(default)]
    pub label_hidden: bool,
    /// Whether the picker is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, none of its parts takes a pointer, key or assistive change, they are skipped by Tab and announced as disabled, and the picker is drawn faded, since its colors are what it shows and cannot be drawn muted.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Runs with the color whenever one is picked, at every move of a drag, and again with the color before it when a drag is given up. A [`transaction`](Self::transaction) says where a drag begins and ends.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Color)>>,
    /// Amends the paint of the saturation and brightness area — the picker's **principal surface**. See [`telar::amend_surface`] for when a theme token or [`ColorPickerTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// The swatches offered under the fields: [`toggle_item`](crate::toggle_item)s whose value is a `Color`, each holding what it is drawn as, a disc of its color, and named by its label. The one whose color the picker holds is pressed.
    #[props(default)]
    pub children: Children,
}

/// A color in hue (degrees), saturation and value: the picker's own model, which keeps the hue a gray or a black has no way to say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

/// The color's hue in degrees, or `None` for a gray, which has none; then its saturation and value.
pub(crate) fn to_hsv(color: Color) -> (Option<f32>, f32, f32) {
    let (r, g, b) = (color.r, color.g, color.b);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let s = if max > 0.0 { delta / max } else { 0.0 };
    let h = if delta <= f32::EPSILON {
        None
    } else if max == r {
        Some(60.0 * ((g - b) / delta).rem_euclid(6.0))
    } else if max == g {
        Some(60.0 * ((b - r) / delta + 2.0))
    } else {
        Some(60.0 * ((r - g) / delta + 4.0))
    };
    (h, s, max)
}

pub(crate) fn from_hsv(hsv: Hsv, alpha: f32) -> Color {
    let Hsv { h, s, v } = hsv;
    let c = v * s;
    let sector = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (sector.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    Color::rgba(r + m, g + m, b + m, alpha)
}

/// `#rrggbb`, or `#rrggbbaa` when the alpha is shown and the color is not opaque.
pub(crate) fn hex_of(color: Color, with_alpha: bool) -> String {
    let [r, g, b, a] = color.to_rgba8();
    if with_alpha && a < 255 {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

fn same_rgb(a: Color, b: Color) -> bool {
    a.to_rgba8()[..3] == b.to_rgba8()[..3]
}

#[derive(Clone)]
struct Picker {
    size: ControlSize,
    edits: Edits<Color>,
    value: Binding<Color>,
    hsv: RwSignal<Hsv>,
    /// Whether a part's write changed the color, which a hue moved under a gray does not.
    recolored: Rc<Cell<bool>>,
    disabled: Rc<dyn Fn() -> bool>,
}

impl Picker {
    /// The color's HSV, keeping the hue (and, for black, the saturation) it was shown with where the color itself no longer says one.
    fn hsv_keeping(color: Color, shown: Hsv) -> Hsv {
        let (hue, s, v) = to_hsv(color);
        Hsv {
            h: hue.unwrap_or(shown.h),
            s: if v <= 0.0 { shown.s } else { s },
            v,
        }
    }

    /// `next`, or the color the gesture under way found where the two are drawn alike, so one that comes back to where it began changes nothing.
    fn landing(&self, now: Color, next: Color) -> Color {
        let before = self.edits.transaction().before().unwrap_or(now);
        match before.to_rgba8() == next.to_rgba8() {
            true => before,
            false => next,
        }
    }

    fn set_hsv(&self, hsv: Hsv) {
        self.hsv.set_if_changed(hsv);
        let now = self.value.peek();
        self.edits.set(self.landing(now, from_hsv(hsv, now.a)));
    }

    fn set_color(&self, color: Color) {
        self.hsv
            .set_if_changed(Self::hsv_keeping(color, self.hsv.peek()));
        self.edits.set(color);
    }

    /// One part of the color as an edit of it, `read` out of the color and what it is shown as, and `write` answering both with a new one in it.
    fn part(
        &self,
        read: impl Fn(Color, Hsv) -> f32 + 'static,
        write: impl Fn(Color, Hsv, f32) -> (Color, Hsv) + 'static,
    ) -> Transaction<f32> {
        let (hsv, picker) = (self.hsv, self.clone());
        self.edits.transaction().bind(
            move |color| read(*color, hsv.get()),
            move |color, part| {
                let (next, shown) = write(*color, hsv.peek(), part);
                hsv.set_if_changed(shown);
                let next = picker.landing(*color, next);
                if next != *color {
                    picker.recolored.set(true);
                }
                *color = next;
            },
        )
    }

    /// Reports the color a [part](Self::part) wrote.
    fn tell(&self) {
        if self.recolored.take() {
            self.edits.tell();
        }
    }

    /// Follows a color written from outside, leaving the shown hue alone when it is the same color.
    fn follow(&self, color: Color) {
        let shown = self.hsv.peek();
        if !same_rgb(from_hsv(shown, color.a), color) {
            self.hsv.set(Self::hsv_keeping(color, shown));
        }
    }
}

/// A color picked on a saturation and brightness area, hue and opacity sliders, fields in hex, RGB or HSL, and a row of swatches.
pub fn color_picker(props: ColorPickerProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ColorPickerProps {
        value,
        transaction,
        alpha,
        size,
        label,
        label_placement,
        label_note,
        label_hidden,
        disabled,
        on_change,
        style,
        children,
    } = props;
    let member = FieldMember::find();
    let unavailable: Rc<dyn Fn() -> bool> = Rc::new(member.disabled(disabled));
    let transaction = transaction.unwrap_or_else(|| {
        Transaction::new(value.unwrap_or_else(|| signal(shared::accent()).into()))
    });
    let value = transaction.target();
    member.holds(move || value.get());
    let hsv = signal(Picker::hsv_keeping(
        value.peek(),
        Hsv {
            h: 0.0,
            s: 0.0,
            v: 0.0,
        },
    ));
    let picker = Picker {
        size,
        edits: Edits::new(transaction, on_change),
        value,
        hsv,
        recolored: Rc::default(),
        disabled: Rc::clone(&unavailable),
    };
    transaction.restore_with(move || {
        let found = hsv.peek();
        move |_: &Color| {
            hsv.set_if_changed(found);
        }
    });
    {
        let picker = picker.clone();
        effect(move || picker.follow(value.get()));
    }

    let parts = {
        let picker = picker.clone();
        Children::new(move || {
            let mut rows: Vec<Box<dyn LayoutItem>> = vec![area(&picker, style)?];
            let mut sliders: Vec<Box<dyn LayoutItem>> = vec![hue_slider(&picker)?];
            if alpha {
                sliders.push(alpha_slider(&picker)?);
            }
            let channels = sliders.len();
            let slider_column = Container::new(
                LayoutStyle::column()
                    .grow(1.0)
                    .min_width(0.0)
                    .gap(channel_gap(size))
                    .justify(telar::JustifyContent::CENTER),
                sliders,
            )?;
            rows.push(box_item(Container::new(
                LayoutStyle::row().align(AlignItems::CENTER).gap(gap(size)),
                vec![
                    chip(size, picker.value, chip_size(size, channels))?,
                    box_item(slider_column),
                ],
            )?));
            rows.push(fields(&picker, alpha)?);
            if children.is_handed() {
                rows.push(swatch_row(&picker, children)?);
            }
            Ok(rows)
        })
    };
    let rows = member.parts(&parts).build()?;

    let width = move || ColorPickerTokens::current().width(size);
    let has_caption = !label_hidden;
    let filling = shared::sheet::filling();
    let column = move || {
        let column = LayoutStyle::column().gap(gap(size));
        match has_caption || filling() {
            true => column,
            false => shared::preferred_width(column, width()),
        }
    };
    let named = label;
    let faded = Rc::clone(&unavailable);
    let note = signal(None::<telar::NodeId>);
    let picker_box = StyledContainer::new(column(), |_| RectStyle::default(), rows)?
        .styled_by(column)
        .role(Role::NamedGroup)
        .a11y_label(move || named.get())
        .described(member.group_description())
        .described_by(move || note.get())
        .invalid(member.invalid())
        .opacity(move || match faded() {
            true => DISABLED_OPACITY,
            false => 1.0,
        });
    let picker_box = Cell::new(Some(box_item(picker_box)));
    captioned(
        CaptionedProps::props()
            .size(size)
            .label(match label_hidden {
                true => Reactive::default(),
                false => label,
            })
            .placement(label_placement)
            .note(label_note)
            .track_note_id(note)
            .maybe_required(member.caption_mark())
            .maybe_preferred_width(has_caption.then(|| Reactive::of(width)))
            .children(Children::one(move || {
                Ok(picker_box.take().expect("a color picker is placed once"))
            }))
            .build(),
    )
}

/// One of the area's two axes, each a slider of its own to a reader: saturation runs across it, brightness up it.
#[derive(Clone, Copy, PartialEq)]
enum Axis {
    Saturation,
    Brightness,
}

impl Axis {
    fn of(self, hsv: Hsv) -> f32 {
        match self {
            Self::Saturation => hsv.s,
            Self::Brightness => hsv.v,
        }
    }

    fn set(self, hsv: Hsv, to: f32) -> Hsv {
        let to = to.clamp(0.0, 1.0);
        match self {
            Self::Saturation => Hsv { s: to, ..hsv },
            Self::Brightness => Hsv { v: to, ..hsv },
        }
    }

    /// Its place among the area's sliders, the first being the one Tab lands on.
    fn index(self) -> usize {
        match self {
            Self::Saturation => 0,
            Self::Brightness => 1,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Saturation => strings::SATURATION,
            Self::Brightness => strings::BRIGHTNESS,
        }
    }

    fn orientation(self) -> telar::Axis {
        match self {
            Self::Saturation => telar::Axis::Horizontal,
            Self::Brightness => telar::Axis::Vertical,
        }
    }

    /// The axis an arrow key moves along, and which way.
    fn of_arrow(key: &NamedKey) -> Option<(Self, f32)> {
        match key {
            NamedKey::ArrowRight => Some((Self::Saturation, 1.0)),
            NamedKey::ArrowLeft => Some((Self::Saturation, -1.0)),
            NamedKey::ArrowUp => Some((Self::Brightness, 1.0)),
            NamedKey::ArrowDown => Some((Self::Brightness, -1.0)),
            _ => None,
        }
    }
}

/// Makes `layer` the slider for `axis`: one stop of the area's `group`, valued and stepped along its axis alone.
fn axis_control(
    layer: StyledContainer,
    axis: Axis,
    picker: &Picker,
    group: &RovingGroup,
) -> StyledContainer {
    let (announced, stepped) = (picker.clone(), picker.clone());
    let disabled = Rc::clone(&picker.disabled);
    let held = telar::signal(None);
    let member = group.claim(held, move || axis.index() == 0, || {}, ());
    let layer = layer
        .stop(Role::Slider)
        .disabled(move || disabled())
        .roving(group, member)
        .a11y_label(move || strings::text(axis.name()))
        .oriented(axis.orientation())
        .valued(move || {
            NumericValue::new(
                0.0..=100.0,
                (f64::from(axis.of(announced.hsv.get())) * 100.0).round(),
            )
            .ok()
        })
        .on_step(move |direction| {
            let hsv = stepped.hsv.peek();
            let before = axis.of(hsv);
            let by = match direction {
                Step::Increment => KEY_STEP,
                Step::Decrement => -KEY_STEP,
            };
            let next = axis.set(hsv, before + by);
            stepped.set_hsv(next);
            axis.of(next) != before
        });
    held.set(layer.focus_id());
    layer
}

/// What a key does on the slider for `own`: the arrows move the axis they point along and hand focus to its slider, so a reader hears the value that moved; Home and End take `own` to its ends.
fn area_key(picker: &Picker, own: Axis, sliders: [Option<FocusId>; 2], key: &Key) -> bool {
    let held = telar::modifiers();
    let Key::Named(named) = key else {
        return false;
    };
    let hsv = picker.hsv.peek();
    let (axis, next) = match named {
        NamedKey::Home => (own, own.set(hsv, 0.0)),
        NamedKey::End => (own, own.set(hsv, 1.0)),
        arrow => match Axis::of_arrow(arrow) {
            Some((axis, way)) => {
                let step = KEY_STEP * step_factor(held) * way;
                (axis, axis.set(hsv, axis.of(hsv) + step))
            }
            None => return false,
        },
    };
    picker.set_hsv(next);
    if axis != own
        && let Some(id) = sliders[axis.index()]
    {
        focus::request(id);
    }
    true
}

/// Where a drag on the area took hold: a thumb pressed where it stands moves by what the pointer does rather than jump to be centered under it.
#[derive(Clone, Copy)]
struct Grab {
    pressed: (f32, f32),
    off_center: (f32, f32),
    found: Option<Hsv>,
}

/// The saturation (across) and brightness (up) of the current hue, dragged as one or stepped as two sliders, one per axis, that are one Tab stop between them.
fn area(
    picker: &Picker,
    style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let hsv = picker.hsv;
    let area_node = telar::signal(None::<telar::NodeId>);
    let group = RovingGroup::new(RovingAxis::Both, move || area_node.get());
    let whiten = StyledContainer::new(
        LayoutStyle::new().absolute_fill(),
        |r: Rect| {
            RectStyle::default()
                .with_fill(Paint::Gradient(Gradient::linear(
                    Point::new(r.x, r.y),
                    Point::new(r.x + r.width, r.y),
                    &[(0.0, Color::WHITE), (1.0, Color::WHITE.with_alpha(0.0))],
                )))
                .with_radius(rounded())
        },
        vec![],
    )?;
    // The whitening layer lies over the whole area and exists before it, so its laid rect is what the thumb is placed in and a drag is measured against.
    let area_rect =
        telar::layout_signal(whiten.layout_node()).expect("the layer's node is registered");
    let whiten = axis_control(whiten, Axis::Saturation, picker, &group);
    let darken = StyledContainer::new(
        LayoutStyle::new().absolute_fill(),
        |r: Rect| {
            RectStyle::default()
                .with_fill(Paint::Gradient(Gradient::linear(
                    Point::new(r.x, r.y),
                    Point::new(r.x, r.y + r.height),
                    &[(0.0, Color::BLACK.with_alpha(0.0)), (1.0, Color::BLACK)],
                )))
                .with_radius(rounded())
        },
        vec![],
    )?;
    let darken = axis_control(darken, Axis::Brightness, picker, &group);
    let sliders = [whiten.focus_id(), darken.focus_id()];
    {
        let disabled = Rc::clone(&picker.disabled);
        PartMember::find().entered(telar::signal(sliders[0]), area_node, move || !disabled());
    }
    let whiten = {
        let keys = picker.clone();
        whiten.on_key(move |key: &Key| area_key(&keys, Axis::Saturation, sliders, key))
    };
    let darken = {
        let keys = picker.clone();
        darken.on_key(move |key: &Key| area_key(&keys, Axis::Brightness, sliders, key))
    };
    let size = thumb_size(picker.size);
    let thumb = StyledContainer::new(
        LayoutStyle::new().absolute().width(size).height(size),
        move |r| {
            let shown = from_hsv(hsv.get(), 1.0);
            RectStyle::default()
                .with_fill(shown)
                .with_border(ring(shared::thumb_on(shown)))
                .with_radius(shared::pill(r))
        },
        vec![],
    )?
    .transform(move |r| {
        let Hsv { s, v, .. } = hsv.get();
        let area = area_rect.get();
        Some(Transform::translate(
            area.x + s * area.width - size / 2.0 - r.x,
            area.y + (1.0 - v) * area.height - size / 2.0 - r.y,
        ))
    })
    .a11y_hidden();

    let drag = picker.clone();
    let grabbed: Rc<Cell<Option<Grab>>> = Rc::default();
    let [ended, canceled] = [Rc::clone(&grabbed), Rc::clone(&grabbed)];
    let area = StyledContainer::new(
        LayoutStyle::new()
            .width(telar::SizeDimension::Percent(1.0))
            .aspect(1.0 / AREA_RATIO),
        move |r| {
            let hue = from_hsv(
                Hsv {
                    h: hsv.get().h,
                    s: 1.0,
                    v: 1.0,
                },
                1.0,
            );
            amend_surface(
                RectStyle::default().with_fill(hue).with_radius(rounded()),
                r,
                &style,
            )
        },
        children![whiten, darken, thumb],
    )?
    .color_content()
    .a11y_label(|| strings::text(strings::SATURATION_BRIGHTNESS))
    .cursor(Cursor::Crosshair)
    .on_drag(move |x, y| {
        if (drag.disabled)() {
            return;
        }
        let shown = drag.hsv.peek();
        let area = area_rect.peek();
        let grab = grabbed.get().unwrap_or_else(|| {
            let off = (x - shown.s * area.width, y - (1.0 - shown.v) * area.height);
            let on_thumb = off.0.hypot(off.1) <= size / 2.0;
            Grab {
                pressed: (x, y),
                off_center: if on_thumb { off } else { (0.0, 0.0) },
                found: on_thumb.then_some(shown),
            }
        });
        grabbed.set(Some(grab));
        let (across, down) = (x - grab.off_center.0, y - grab.off_center.1);
        drag.set_hsv(match grab.found {
            Some(found) if grab.pressed == (x, y) => found,
            _ => Hsv {
                h: shown.h,
                s: (across / area.width).clamp(0.0, 1.0),
                v: (1.0 - down / area.height).clamp(0.0, 1.0),
            },
        });
    })
    .on_drag_end(move |_, _| ended.set(None))
    .drag_transaction(picker.edits.transaction())
    .on_drag_cancel(move || canceled.set(None));
    area_node.set(Some(area.layout_node()));
    Ok(box_item(area))
}

/// One channel of the color as a slider: what it holds, up to `max`, the colors its track runs through, and what a reader calls it.
struct Channel {
    value: Transaction<f32>,
    /// The announced range, from zero: degrees for the hue, a percentage for the opacity.
    range: f32,
    /// The colors from its start to its end, each at its share of the range.
    ramp: Rc<dyn Fn() -> Vec<(f32, Color)>>,
    /// The color the track shows under the thumb, which the thumb is drawn in.
    under: Rc<dyn Fn() -> Color>,
    checkered: bool,
    name: &'static str,
}

fn hue_slider(picker: &Picker) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let under = picker.clone();
    channel(
        picker,
        Channel {
            value: picker.part(
                |_, hsv| hsv.h,
                |color, hsv, h| {
                    let hsv = Hsv { h, ..hsv };
                    (from_hsv(hsv, color.a), hsv)
                },
            ),
            range: 360.0,
            ramp: Rc::new(|| {
                (0..=6)
                    .map(|i| {
                        let t = i as f32 / 6.0;
                        let hue = Hsv {
                            h: t * 360.0,
                            s: 1.0,
                            v: 1.0,
                        };
                        (t, from_hsv(hue, 1.0))
                    })
                    .collect()
            }),
            under: Rc::new(move || {
                let h = under.hsv.get().h;
                from_hsv(Hsv { h, s: 1.0, v: 1.0 }, 1.0)
            }),
            checkered: false,
            name: strings::HUE,
        },
    )
}

fn opacity_of(color: Color, _shown: Hsv) -> f32 {
    color.a * 100.0
}

fn with_opacity(color: Color, shown: Hsv, percent: f32) -> (Color, Hsv) {
    (color.with_alpha((percent / 100.0).clamp(0.0, 1.0)), shown)
}

fn alpha_slider(picker: &Picker) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (ramp, under) = (picker.clone(), picker.clone());
    channel(
        picker,
        Channel {
            value: picker.part(opacity_of, with_opacity),
            range: 100.0,
            ramp: Rc::new(move || {
                let opaque = ramp.value.get().with_alpha(1.0);
                vec![(0.0, opaque.with_alpha(0.0)), (1.0, opaque)]
            }),
            under: Rc::new(move || under.value.get().over(shared::surface())),
            checkered: true,
            name: strings::OPACITY,
        },
    )
}

/// `ramp` over a track laid in `r`, each color where the middle of a thumb holding its value stands: from the edge the text starts at, as the slider runs, and half a thumb in from either end.
fn track_paint(r: Rect, ramp: &[(f32, Color)], thumb: f32, direction: Direction) -> Paint {
    let (left, right) = (r.x + thumb / 2.0, r.x + r.width - thumb / 2.0);
    let (start, end) = match direction {
        Direction::Ltr => (left, right),
        Direction::Rtl => (right, left),
    };
    Paint::Gradient(Gradient::linear(
        Point::new(start, r.y),
        Point::new(end, r.y),
        ramp,
    ))
}

/// A [`slider`] over a track painted as `channel` says, in whole steps of its range.
fn channel(picker: &Picker, channel: Channel) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let Channel {
        value,
        range,
        ramp,
        under,
        checkered,
        name,
    } = channel;
    let size = picker.size;
    let height = track_height(size);
    let track = Children::one(move || {
        let mut layers: Vec<Box<dyn LayoutItem>> = Vec::new();
        if checkered {
            layers.push(checker(size, move || shared::pill_radius(height))?);
        }
        let ramp = Rc::clone(&ramp);
        let painted = signal(None::<telar::NodeId>);
        let track = StyledContainer::new(
            LayoutStyle::new().absolute_fill(),
            move |r| {
                let direction = painted.get().map_or_else(use_direction, use_direction_at);
                RectStyle::default()
                    .with_fill(track_paint(
                        r,
                        &ramp(),
                        SliderTokens::current().thumb(size),
                        direction,
                    ))
                    .with_border(Border::uniform(
                        shared::control_border(),
                        shared::border_width(),
                    ))
                    .with_radius(shared::pill(r))
            },
            vec![],
        )?;
        painted.set(Some(track.layout_node()));
        layers.push(box_item(track));
        Ok(box_item(
            Container::new(LayoutStyle::new().height(height), layers)?.color_content(),
        ))
    });
    let (disabled, written) = (Rc::clone(&picker.disabled), picker.clone());
    let item = slider(
        SliderProps::props()
            .transaction(value)
            .max(range)
            .step(1.0)
            .label(Reactive::of(move || strings::text(name)))
            .label_hidden(true)
            .size(size)
            .tone(Reactive::of(move || Tone::Color(under())))
            .disabled(Reactive::of(move || disabled()))
            .on_change(move |_: f32| written.tell())
            .track(track)
            .build(),
    )?;
    telar::place_item(item.layout_node(), |style| {
        style.width(telar::SizeDimension::Percent(1.0))
    })?;
    Ok(item)
}

/// The squares a translucent color is shown over, so how much shows through can be seen: inside the hairline of what is drawn over it, cut to the corner `outer` leaves there, so none of it shows past the hairline's antialiased edge.
fn checker(
    size: ControlSize,
    outer: impl Fn() -> f32 + 'static,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let inset = shared::border_width();
    let inside = LayoutStyle::new()
        .absolute()
        .inset_top(inset)
        .inset_bottom(inset)
        .inset_start(inset)
        .inset_end(inset);
    let canvas = Canvas::new(inside, move |rect| {
        let light = shared::surface();
        let dark = shared::border().over(light);
        let cell = checker_cell(size);
        let columns = (rect.width / cell).ceil() as usize;
        let rows = (rect.height / cell).ceil() as usize;
        let mut cells = vec![RenderNode::rect(
            rect,
            RectStyle::default().with_fill(light),
        )];
        for row in 0..rows {
            for column in (row % 2..columns).step_by(2) {
                let x = column as f32 * cell;
                let y = row as f32 * cell;
                cells.push(RenderNode::rect(
                    Rect::new(x, y, cell.min(rect.width - x), cell.min(rect.height - y)),
                    RectStyle::default().with_fill(dark),
                ));
            }
        }
        RenderNode::group(cells)
    })?
    .a11y_hidden();
    let cut = ClippedItem::following(box_item(canvas), move || {
        Clip::both()
            .rounded(BorderRadius::all(concentric(outer(), inset)))
            .paint_only()
    });
    Ok(box_item(cut))
}

/// The color as it stands, alpha and all, over the checker, `side` wide and tall: beside a picker's sliders, or in a color input's frame.
pub(crate) fn chip(
    control_size: ControlSize,
    value: Binding<Color>,
    side: f32,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let face = StyledContainer::new(
        LayoutStyle::new().absolute_fill(),
        move |_r| {
            RectStyle::default()
                .with_fill(value.get())
                .with_border(Border::uniform(
                    shared::control_border(),
                    shared::border_width(),
                ))
                .with_radius(rounded())
        },
        vec![],
    )?;
    let chip = Container::new(
        LayoutStyle::new().width(side).height(side).shrink(0.0),
        vec![
            checker(control_size, || ColorPickerTokens::current().radius())?,
            box_item(face),
        ],
    )?
    .color_content()
    .a11y_hidden();
    Ok(box_item(chip))
}

/// The color as hex: rewritten whenever the color moves, and applied on Enter or as the field is left when it was changed and parses. Escape, or text that does not parse, puts back the color's own.
fn hex_field(picker: &Picker, alpha: bool) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = picker.size;
    let value = picker.value;
    let disabled = Rc::clone(&picker.disabled);
    let text = signal(hex_of(value.peek(), alpha));
    effect(move || {
        let shown = hex_of(value.get(), alpha);
        text.set_if_changed(shown);
    });
    let apply = {
        let picker = picker.clone();
        Handler::from(move || {
            let typed = text.peek();
            let now = picker.value.peek();
            if !typed.trim().eq_ignore_ascii_case(&hex_of(now, alpha))
                && let Some(parsed) = Color::from_hex(typed.trim())
            {
                picker.set_color(match alpha {
                    true => parsed,
                    false => parsed.with_alpha(now.a),
                });
            }
            text.set_if_changed(hex_of(picker.value.peek(), alpha));
        })
    };
    let held = signal(None::<FocusId>);
    let had = Cell::new(false);
    effect(move || {
        let has = held.get().is_some_and(focus::is_focused);
        if had.replace(has) && !has {
            untrack(|| apply.run());
        }
    });
    let on_key = move |key: Key, _: ModifiersState| {
        if key == Key::Named(NamedKey::Escape) {
            text.set(hex_of(value.peek(), alpha));
        }
        false
    };
    let field = text_input(
        TextInputProps::props()
            .value(text)
            .label(Reactive::of(|| strings::text(strings::HEX)))
            .label_hidden(true)
            .placeholder(Reactive::of(|| strings::text(strings::HEX)))
            .size(picker.size)
            .maybe_on_submit(Some(apply))
            .on_key(on_key)
            .track_focus_id(held)
            .disabled(Reactive::of(move || disabled()))
            .build(),
    )?;
    // A part stands outside any field, so it would take the width a lone field prefers: the picker shares its own width among its parts instead.
    telar::place_item(field.layout_node(), move |style| {
        style
            .width(telar::SizeDimension::Auto)
            .grow(1.0)
            .min_width(shared::measure(size, HEX_EMS))
    })?;
    Ok(field)
}

/// How the color is written in the fields under the picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ColorFormat {
    Hex,
    Rgb,
    Hsl,
}

/// The color in hue (degrees), saturation and lightness, the two last as `0..=1`, from the picker's own HSV so a gray keeps the hue it was shown with.
fn hsl_of(hsv: Hsv) -> (f32, f32, f32) {
    let l = hsv.v * (1.0 - hsv.s / 2.0);
    let room = l.min(1.0 - l);
    let s = if room <= 0.0 { 0.0 } else { (hsv.v - l) / room };
    (hsv.h, s, l)
}

fn hsv_of(h: f32, s: f32, l: f32) -> Hsv {
    let v = l + s * l.min(1.0 - l);
    let s = if v <= 0.0 { 0.0 } else { 2.0 * (1.0 - l / v) };
    Hsv { h, s, v }
}

/// One channel of the color as a number field, named `name` for a reader and marked `short` under its frame, over the [part](Picker::part) of the color `read` and `write` make.
struct ChannelField {
    name: &'static str,
    short: &'static str,
    max: f32,
    read: Box<dyn Fn(Color, Hsv) -> f32>,
    write: Box<dyn Fn(Color, Hsv, f32) -> (Color, Hsv)>,
}

fn channel_field(
    picker: &Picker,
    channel: ChannelField,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ChannelField {
        name,
        short,
        max,
        read,
        write,
    } = channel;
    let size = picker.size;
    let part = picker.part(move |color, shown| read(color, shown).round(), write);
    let (disabled, written) = (Rc::clone(&picker.disabled), picker.clone());
    let field = number_input(
        NumberInputProps::props()
            .transaction(part)
            .label(Reactive::of(move || strings::text(name)))
            .label_hidden(true)
            .min(0.0)
            .max(max)
            .step(1.0)
            .buttons(NumberButtons::None)
            .size(size)
            .disabled(Reactive::of(move || disabled()))
            .on_change(move |_: f32| written.tell())
            .build(),
    )?;
    telar::place_item(field.layout_node(), |style| {
        style.width(telar::SizeDimension::Percent(1.0))
    })?;
    // The channel's letter stands under its field rather than inside it, where four fields in the picker's width leave no room beside a number.
    let mark = Text::declaring(
        move || short.to_string(),
        LayoutStyle::new(),
        move |text| {
            shared::quiet(size, text, shared::CAPTION_RATIO)
                .with_text_align(telar::TextAlign::Center)
        },
    )?
    .a11y_hidden();
    let column = Container::new(
        LayoutStyle::column()
            .grow(1.0)
            .basis(shared::measure(size, CHANNEL_EMS))
            .min_width(shared::measure(size, CHANNEL_EMS))
            .align(AlignItems::CENTER)
            .gap(shared::gap_xs(size)),
        vec![field, box_item(mark)],
    )?;
    Ok(box_item(column))
}

fn rgb_fields(alpha: bool) -> Vec<ChannelField> {
    let channel =
        |name, short, pick: fn(Color) -> f32, put: fn(Color, f32) -> Color| ChannelField {
            name,
            short,
            max: 255.0,
            read: Box::new(move |color, _| pick(color) * 255.0),
            write: Box::new(move |color, shown, to| {
                let next = put(color, (to / 255.0).clamp(0.0, 1.0));
                (next, Picker::hsv_keeping(next, shown))
            }),
        };
    let mut fields = vec![
        channel(strings::RED, "R", |c| c.r, |c, r| Color { r, ..c }),
        channel(strings::GREEN, "G", |c| c.g, |c, g| Color { g, ..c }),
        channel(strings::BLUE, "B", |c| c.b, |c, b| Color { b, ..c }),
    ];
    fields.extend(alpha.then(alpha_field));
    fields
}

fn hsl_fields(alpha: bool) -> Vec<ChannelField> {
    let channel = |name, short, max: f32, part: usize| ChannelField {
        name,
        short,
        max,
        read: Box::new(move |_, hsv| {
            let (h, s, l) = hsl_of(hsv);
            [h, s * 100.0, l * 100.0][part]
        }),
        write: Box::new(move |color, shown, to| {
            let (h, s, l) = hsl_of(shown);
            let mut parts = [h, s, l];
            parts[part] = match part {
                0 => to.clamp(0.0, max),
                _ => (to / 100.0).clamp(0.0, 1.0),
            };
            let hsv = hsv_of(parts[0], parts[1], parts[2]);
            (from_hsv(hsv, color.a), hsv)
        }),
    };
    let mut fields = vec![
        channel(strings::HUE, "H", 360.0, 0),
        channel(strings::SATURATION, "S", 100.0, 1),
        channel(strings::LIGHTNESS, "L", 100.0, 2),
    ];
    fields.extend(alpha.then(alpha_field));
    fields
}

fn alpha_field() -> ChannelField {
    ChannelField {
        name: strings::OPACITY,
        short: "A",
        max: 100.0,
        read: Box::new(opacity_of),
        write: Box::new(with_opacity),
    }
}

/// The color written out under the picker, in the format a select before the fields chooses: hex in one field, or RGB or HSL a field per channel, the opacity after them while the picker shows it.
fn fields(picker: &Picker, alpha: bool) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = picker.size;
    let format = signal(Some(ColorFormat::Hex));
    let disabled = Rc::clone(&picker.disabled);
    let chooser = select(
        SelectProps::props()
            .value(format)
            .label(Reactive::of(|| strings::text(strings::COLOR_FORMAT)))
            .label_hidden(true)
            .placeholder(Reactive::of(|| strings::text(strings::COLOR_FORMAT)))
            .size(size)
            .disabled(Reactive::of(move || disabled()))
            .children(markup(|rows| {
                let hex = OptionProps::props()
                    .value(ColorFormat::Hex)
                    .label(Reactive::of(|| strings::text(strings::HEX)))
                    .build();
                MarkupCall::call(rows, hex, option)?;
                let rgb = OptionProps::props().value(ColorFormat::Rgb).label("RGB");
                MarkupCall::call(rows, rgb.build(), option)?;
                let hsl = OptionProps::props().value(ColorFormat::Hsl).label("HSL");
                MarkupCall::call(rows, hsl.build(), option)
            }))
            .build(),
    )?;
    telar::place_item(chooser.layout_node(), move |style| {
        style
            .width(telar::SizeDimension::Auto)
            .basis(shared::measure(size, FORMAT_EMS))
            .grow(1.0)
            .shrink(0.0)
    })?;
    let written = {
        let picker = picker.clone();
        telar::Region::when(
            // Beside the fields the select takes a share of the room too small to see; alone on its line, wrapped above them, it takes the line.
            LayoutStyle::row().grow(FIELDS_SHARE).min_width(0.0),
            move || format.get(),
            move |format| {
                let channels = match format {
                    ColorFormat::Hex => return hex_field(&picker, alpha),
                    ColorFormat::Rgb => rgb_fields(alpha),
                    ColorFormat::Hsl => hsl_fields(alpha),
                };
                let built = channels
                    .into_iter()
                    .map(|field| channel_field(&picker, field))
                    .collect::<Result<Vec<_>, _>>()?;
                let row = Container::new(
                    LayoutStyle::row()
                        .grow(1.0)
                        .min_width(0.0)
                        .wrap()
                        .gap(shared::gap_xs(size)),
                    built,
                )?;
                Ok(box_item(row))
            },
        )?
    };
    let row = Container::new(
        LayoutStyle::row()
            .align(AlignItems::START)
            .wrap()
            .gap(shared::gap_sm(size)),
        vec![chooser, box_item(written)],
    )?;
    Ok(box_item(row))
}

/// The swatches the caller hands the picker, a group of their own: the one whose color the picker holds is pressed, and pressing one takes its color, pressing it again keeping it.
fn swatch_row(picker: &Picker, items: Children) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let size = picker.size;
    // Which swatch is pressed is read from the color alone, so pressing one again, which releases it, keeps it pressed, and choosing one goes through the transaction as every other change does.
    let held = picker.value.bind(|color| Some(*color), |_, _| {});
    let choose = {
        let picker = picker.clone();
        move |color: Color, pressed: bool| {
            if pressed {
                picker.set_color(color);
            }
        }
    };
    let disabled = Rc::clone(&picker.disabled);
    toggle_group(
        ToggleGroupProps::props()
            .value(Selection::One(held))
            .label(Reactive::of(|| strings::text(strings::SWATCHES)))
            .label_hidden(true)
            .variant(Variant::Ghost)
            .gap(shared::gap_xs(picker.size))
            .distribute(true)
            .item_style(move |style, _| {
                style.with_radius(BorderRadius::all(shared::pill_radius(
                    shared::control_height(size),
                )))
            })
            .size(picker.size)
            .disabled(Reactive::of(move || disabled()))
            .on_toggle(choose)
            .children(items)
            .build(),
    )
}

#[cfg(test)]
#[path = "color_picker.test.rs"]
mod tests;
