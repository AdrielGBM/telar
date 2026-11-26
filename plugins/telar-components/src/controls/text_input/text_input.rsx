[logic]
use std::rc::Rc;

use crate::ButtonProps;
use crate::forms::field::context::FieldContext;
use crate::forms::field_group::context::FieldGroupContext;
use crate::layout::control_part::control_part::ControlPartContext;
use crate::layout::framed::framed::FramedContext;
use crate::shared;
use crate::strings;
use telar::{
    BoxText, ControlSize, FocusId, Key, Lines, ModifiersState, PasteAnswer, PasteRequest,
    SizeDimension, TabKey, TextWrap, Tone, Variant, use_membership,
};

/// An input's width in ems when the theme names none: room for a sentence-long value.
pub(crate) const WIDTH_EMS: f32 = 21.5;

/// How many lines an input of several lines shows when its call names none.
const ROWS: u32 = 3;

/// A text input's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role named beside it, read when the input paints and lays out, so a theme that moves the role still moves every input it has not given a value of its own.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct TextInputTokens {
    /// Corner radius. `None` is the theme's `radius_control`.
    #[token(or = shared::radius_control)]
    pub radius: Option<f32>,
    /// Space between the frame and the text at the regular size, scaled with the input's own. `None` is [`metrics::control_pad_x`](crate::metrics::control_pad_x).
    #[token(or = shared::control_pad_x, scaled)]
    pub pad_x: Option<f32>,
    /// Width of the frame. `None` is the theme's `border_width`.
    #[token(or = shared::border_width)]
    pub border_width: Option<f32>,
    /// The width an input takes where what holds it leaves the room, at the regular size, scaled with the input's text: narrower where it does not, and as its call places it (`width:100%`). `None` is 21.5 ems of the document's text.
    pub width: Option<f32>,
}

impl TextInputTokens {
    /// The width an input of `size` takes where what holds it leaves the room.
    pub fn width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.width, WIDTH_EMS)
    }
}

/// A labeled, bordered input for text, with an optional caption stacked above it, outside the box, and an optional count of what was typed under it. High-level sugar; lives in `telar-components`, not the kernel, so an app can drop it or ship its own.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid; the field's texts line up with the box, and its count ends their first line. The field is then the box its call places, at the text input's width. Inside a [`field_group`](crate::field_group), it is disabled while the group is, as its own [`disabled`](Self::disabled) makes it.
///
/// One line by default: the `Input` primitive in a framed box one control tall, where Enter runs [`on_submit`](Self::on_submit) and a value longer than the box scrolls sideways under it, keeping the caret in view. [`multiline`](Self::multiline) makes it several lines in the same frame, around an `Input` primitive of several lines: `rows` lines tall, growing with the rows what is typed takes up to `max_rows` and scrolling past that with the caret kept in view; Enter breaks the line, and a line longer than the box wraps onto the next row as an HTML `<textarea>` does, unless `text_wrap` says otherwise.
pub struct Props {
    /// `None` (the default) makes the field uncontrolled: it owns an internal `signal(String::new())`. `Some` binds it to a caller-owned signal (a controlled field), like `button`'s reactive props.
    #[props(some, into, default)]
    pub value: Option<RwSignal<String>>,
    /// Muted text shown in the box while `value` is empty, and what a reader calls the input when it has no `label`.
    #[props(into, default)]
    pub placeholder: Reactive<String>,
    /// A small caption stacked above the box, and what a reader calls the input; omitted entirely (no extra row) when empty.
    #[props(into, default)]
    pub label: Reactive<String>,
    /// How large the input is drawn: its height, padding, text, caption and counter, and the width it takes where what holds it leaves the room, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// Several lines rather than one: Enter breaks the line instead of submitting, and the box is `rows` lines tall. Off by default.
    #[props(default)]
    pub multiline: bool,
    /// How many lines tall a [`multiline`](Self::multiline) input is with nothing in it. Three by default.
    #[props(default = ROWS)]
    pub rows: u32,
    /// How many lines tall a [`multiline`](Self::multiline) input grows to as lines are typed before it scrolls. `None` (the default) keeps it at `rows`; fewer than `rows` is an error when the input is built.
    #[props(some, default)]
    pub max_rows: Option<u32>,
    /// Whether a line longer than a [`multiline`](Self::multiline) input wraps onto the next row ([`TextWrap::Wrap`], the default) or stays whole and scrolls sideways. An input of one line never wraps.
    #[props(default)]
    pub text_wrap: TextWrap,
    /// Shows how many characters were typed, at the end of the line under the box: beside the description and errors of a [`field`](crate::field) around it. Off by default.
    #[props(default)]
    pub counter: bool,
    /// The count the counter measures against, shown beside it and drawn in the theme's error color once it is passed. `None` (the default) names no limit. Typing past it is not refused: the counter says so, and the form decides.
    #[props(some, default)]
    pub max_length: Option<usize>,
    /// What sits in the frame before the line typed into, in the input's ink: a glyph, an `icon`, a `spinner`. It stands as far from the frame's side as from its top and bottom, centered in a square at least an icon wide.
    #[props(default)]
    pub leading: Children,
    /// What sits in the frame after the line typed into, in the input's ink: a glyph, an `icon`, or a control such as a `button`, which stands far enough from the line to be found across [`MIN_TARGET`](telar::MIN_TARGET). Placed as [`leading`](Self::leading) is, at the other end. A control in either slot is built as a member of the frame ([`FramedContext`](crate::FramedContext)), so a `button` there rounds its corners concentric with the frame's.
    #[props(default)]
    pub trailing: Children,
    /// The entered text's color. `None` (the default) leaves the input in whatever the region around it is written in. A closure (re-read every frame) so a theme token or `$signal` color re-colors live, like `button`'s `fill`/`outline`.
    #[props(some, into, default)]
    pub color: Option<Reactive<Color>>,
    /// Runs when Enter is pressed while an input of one line is focused. A [`multiline`](Self::multiline) input breaks the line instead.
    #[props(some, default)]
    pub on_submit: Option<Handler>,
    /// Gives the input a way to empty itself, for a query or a filter that is typed again from nothing: while it holds text, a small `button` with the Close mark named "Clear" at the end of the frame, and Escape in the input; each empties `value`, runs this, and leaves the keyboard in the line. The button is no Tab stop, since Escape does what it does from the keyboard; a reader finds it by its name and presses it. With nothing left to clear, Escape leaves the input as it would without one. `None` (the default) draws no clear button, and Escape does nothing of the input's own.
    #[props(some, default)]
    pub on_clear: Option<Handler>,
    /// Whether the input is unavailable. While true, or while a [`field_group`](crate::field_group) it is in is disabled, it takes no typing, pointer or assistive press, is skipped by Tab, is announced as disabled, and draws muted: its frame, its text and what its slots hold.
    #[props(into, default)]
    pub disabled: Reactive<bool>,
    /// Hears every key pressed while the field holds the keyboard, before the field acts on it; answering `true` takes the key from the field. What a field that walks a list of suggestions under it needs: the arrows and Enter are keys a focused field keeps for itself.
    #[props(some, default)]
    pub on_key: Option<InputKeyHandler>,
    /// Hears the paste about to happen, with the pasted text, the input's current text and the byte range the paste replaces, however it was asked for (the shortcut or, where the target reports it, a menu or a middle click; see `docs/keyboard.md`), and answers [`PasteAnswer::Insert`] with the text to put in place of the selection or [`PasteAnswer::HandledByApp`] when the application took the paste itself and nothing is inserted. `None` (the default) inserts what was pasted. A paste it transforms is one change of `value`.
    #[props(some, default)]
    pub on_paste: Option<InputPasteHandler>,
    /// The suggestion a field like that has its cursor on, so a reader announces it while the keyboard stays in the field. `None` (the default) points at nothing.
    #[props(some, default)]
    pub active_descendant: Option<Rc<dyn Fn() -> Option<FocusId>>>,
    /// The list of suggestions such an input opens, so a reader is told where they are and the row [`active_descendant`](Self::active_descendant) names is looked for in it. `None` (the default) names none.
    #[props(some, default)]
    pub controls: Option<Rc<dyn Fn() -> Option<FocusId>>>,
    /// Amends the paint of the framed box — the input's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`TextInputTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// Receives the id the editor typed into holds in the tab order, once the input exists, and is emptied when the input goes. For the caller that has to take the keyboard to the input later, as `focus_id:$sig` does on an `input`.
    #[props(some, into, default)]
    pub focus_id: Option<RwSignal<Option<FocusId>>>,
}

/// What [`TextInputProps::on_key`] is called with: the key and the modifiers held with it.
pub type InputKeyHandler = Rc<dyn Fn(&Key, ModifiersState) -> bool>;

/// What [`TextInputProps::on_paste`] is called with: the pasted text, the input's current text and the range of it the paste replaces.
pub type InputPasteHandler = Rc<dyn for<'a> Fn(PasteRequest<'a>) -> PasteAnswer>;

/// Which of a field's boxes is the item its call places, and so the one that takes [`TextInputTokens::width`] as its preferred width: the frame alone, the caption's column around it, or the column that also holds the count under it; or none of them, inside a [`field`](crate::field) that is placed at that width in their stead. Every box inside the one placed takes the width of the box around it.
#[derive(Clone, Copy, PartialEq)]
enum Placed {
    Frame,
    Captioned,
    Counted,
    Wrapped,
}

impl Placed {
    fn of(wrapped: bool, captioned: bool, counted: bool) -> Self {
        match (wrapped, captioned, counted) {
            (true, _, _) => Self::Wrapped,
            (false, _, true) => Self::Counted,
            (false, true, false) => Self::Captioned,
            (false, false, false) => Self::Frame,
        }
    }
}

/// How much further than the row's gap what the trailing slot holds, `height` tall and perhaps a control the pointer operates, stands from the line typed into: the line keeps every point of its own rect, so without it a control smaller than [`MIN_TARGET`](telar::MIN_TARGET) would be found across less than that on that side.
fn room_before_trailing(size: ControlSize, height: f32) -> f32 {
    ((telar::MIN_TARGET - height) / 2.0 - shared::gap_sm(size)).max(0.0)
}

/// The space above and below the lines of an input of several, each `line` tall, so one a single line tall is as tall as an input of one line beside it.
fn pad_y(size: ControlSize, line: f32) -> f32 {
    ((shared::control_height(size) - line) / 2.0).max(0.0)
}

/// What the trailing slot holds: the clear button while there is text to clear, then the caller's own.
fn trailing_with_clear(
    trailing: Children,
    clear: Option<Handler>,
    value: RwSignal<String>,
    line: RwSignal<Option<FocusId>>,
) -> Children {
    Children::new(move || {
        let mut built = match &clear {
            Some(clear) => vec![cleared_by(value, clear.clone(), line)?],
            None => Vec::new(),
        };
        built.extend(trailing.build()?);
        Ok(built)
    })
}

/// The clear button, shown while `value` holds text: a small ghost `button` with the Close mark, named "Clear", which runs `clear` and hands the keyboard back to the line typed into, as Escape in the input does. A part of the input ([`ControlPartContext`]) rather than a Tab stop, since Escape does from the keyboard what it does.
fn cleared_by(
    value: RwSignal<String>,
    clear: Handler,
    line: RwSignal<Option<FocusId>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    shared::shown_while(
        move || value.with(|text| !text.is_empty()),
        LayoutStyle::row(),
        move || {
            let clear = clear.clone();
            let mut built = Children::one(move || {
                let clear = clear.clone();
                crate::button(
                    ButtonProps::props()
                        .label(Reactive::of(|| strings::text(strings::CLEAR)))
                        .icon(shared::Mark::Close)
                        .size(ControlSize::Small)
                        .variant(Variant::Ghost)
                        .tone(Tone::Ink)
                        .on_press(move || {
                            clear.run();
                            if let Some(id) = line.peek() {
                                telar::focus::pass_to(id);
                            }
                        })
                        .build(),
                )
            })
            .build_with_membership(ControlPartContext)?;
            Ok(built.remove(0))
        },
    )
}

/// `on_key` with Escape emptying `value` through `clear` while it holds text, once `on_key` has heard it and left it.
fn escape_clears(
    on_key: Option<InputKeyHandler>,
    value: RwSignal<String>,
    clear: Handler,
) -> InputKeyHandler {
    Rc::new(move |key: &Key, modifiers: ModifiersState| {
        if on_key.as_ref().is_some_and(|hook| hook(key, modifiers)) {
            return true;
        }
        let escape = matches!(key, Key::Named(telar::NamedKey::Escape));
        if escape && value.with(|text| !text.is_empty()) {
            clear.run();
            return true;
        }
        false
    })
}

/// How many characters `value` holds, against `max` where there is one, drawn in [`shared::error_ink`] once it is past `max`.
fn counted(
    size: ControlSize,
    value: RwSignal<String>,
    max: Option<usize>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let count = move || value.with(|text| text.chars().count());
    let over = move || max.is_some_and(|max| count() > max);
    let shown = move || match max {
        None => count().to_string(),
        Some(max) => format!("{} / {max}", count()),
    };
    let said = move || {
        let n = count().to_string();
        match max {
            None => strings::text_with(strings::CHARACTERS, &[("count", &n)]),
            Some(max) => strings::text_with(
                strings::CHARACTERS_OF,
                &[("count", &n), ("max", &max.to_string())],
            ),
        }
    };
    let text = Text::declaring(shown, LayoutStyle::new().flex_shrink(0.0), move |t| {
        let text = shared::quiet(size, t, shared::CAPTION_RATIO);
        if over() {
            text.with_color(shared::error_ink())
        } else {
            text
        }
    })?
    .a11y_label(said);
    Ok(box_item(text))
}

/// An input box's paint before the caller's amendment.
pub(crate) fn frame() -> RectStyle {
    let tokens = TextInputTokens::current();
    RectStyle::default()
        .with_fill(shared::surface_alt())
        .with_border(Border::uniform(
            shared::control_border(),
            tokens.border_width(),
        ))
        .with_radius(BorderRadius::all(tokens.radius()))
}

if let Some(max_rows) = props.max_rows.filter(|max_rows| *max_rows < props.rows) {
    return Err(LayoutError::Engine(format!(
        "text_input: it grows to {max_rows} rows, fewer than the {} it starts at",
        props.rows
    )));
}
let size = props.size;
let multiline = props.multiline;
let rows = props.rows.max(1);
let max_rows = props.max_rows.unwrap_or(props.rows).max(rows);
let lines = match multiline {
    false => Lines::One,
    true => Lines::Several {
        wrap: props.text_wrap,
        tab_key: TabKey::MovesFocus,
    },
};
let value = props.value.unwrap_or_else(|| signal(String::new()));
let field = use_membership::<FieldContext>();
let group = use_membership::<FieldGroupContext>();
let disabled = {
    let (own, group) = (props.disabled.clone(), group.clone());
    move || own.get() || group.as_ref().is_some_and(FieldGroupContext::disabled)
};
let name = {
    let (label, placeholder) = (props.label.clone(), props.placeholder.clone());
    move || match label.get() {
        caption if caption.is_empty() => placeholder.get(),
        caption => caption,
    }
};
let line: RwSignal<Option<FocusId>> = props.focus_id.unwrap_or_else(|| signal(None));
let lines_text = signal(BoxText::initial());
let edge = || {
    FramedContext::new(
        move || TextInputTokens::current().radius(),
        move |height| match multiline {
            true => pad_y(size, lines_text.get().line),
            false => ((shared::control_height(size) - height) / 2.0).max(0.0),
        },
    )
};
let (leading_edge, trailing_edge) = (edge(), edge());
let clear = props.on_clear.clone().map(|on_clear| {
    Handler::from(move || {
        value.set(String::new());
        on_clear.run();
    })
});
let leads = props.leading.is_handed();
let trails = props.trailing.is_handed() || clear.is_some();
let slotted = leads || trails;
let trailing = trailing_with_clear(props.trailing.clone(), clear.clone(), value, line);
let keys = match &clear {
    Some(clear) => Some(escape_clears(props.on_key.clone(), value, clear.clone())),
    None => props.on_key.clone(),
};
let standing = move |edge: &FramedContext| {
    edge.standing_height()
        .unwrap_or_else(|| shared::icon_size(size))
};
let side = move |edge: &FramedContext| edge.inset(standing(edge));
let captioned = shared::is_captioned(&props.label);
let placed = Placed::of(field.is_some(), captioned, props.counter);
let marked = field.is_some() && captioned;
let caption_text = signal(BoxText::initial());
let caption_line = move || {
    telar::single_line_box(caption_text.get().em * size.text_scale() * shared::CAPTION_RATIO)
};
if let Some(field) = &field {
    field.prefers_width(move || TextInputTokens::current().width(size));
}
let count = Children::one(move || counted(size, value, props.max_length));
let counted_under = props.counter && field.is_none();
if let (true, Some(field)) = (props.counter, &field) {
    field.ends_line_with(count.clone());
}
let edge_ink = {
    let (field, disabled) = (field.clone(), disabled.clone());
    move || match (
        disabled(),
        field.as_ref().is_some_and(FieldContext::invalid),
    ) {
        (true, _) => shared::muted(),
        (false, true) => shared::error_ink(),
        (false, false) => shared::control_border(),
    }
};
let required = {
    let field = field.clone();
    move || field.as_ref().is_some_and(FieldContext::required)
};
let mark = {
    let required = required.clone();
    move || match required() {
        true => shared::REQUIRED_MARK,
        false => "",
    }
};
let invalid = {
    let field = field.clone();
    move || field.as_ref().is_some_and(FieldContext::invalid)
};
let described = {
    let field = field.clone();
    move || field.as_ref().and_then(FieldContext::description)
};
let entered = {
    let (disabled, color) = (disabled.clone(), props.color.clone());
    move || match disabled() {
        true => None,
        false => color.as_ref().map(Reactive::get),
    }
};
let preferred = move |placed: bool| match placed {
    true => SizeDimension::Px(TextInputTokens::current().width(size)),
    false => SizeDimension::Auto,
};
let bounded = move |placed: bool| match placed {
    true => SizeDimension::Percent(1.0),
    false => SizeDimension::Auto,
};
let floor = move |placed: bool| match placed {
    true => SizeDimension::Px(0.0),
    false => SizeDimension::Auto,
};
let tokens = memo(TextInputTokens::current);

[view]
if counted_under
    col gap:(shared::gap_xs(size))
            width:(preferred(placed == Placed::Counted)) max_width:(bounded(placed == Placed::Counted)) min_width:(floor(placed == Placed::Counted))
        view captioned
        row justify:end align:start gap:(shared::gap_md(size))
            children count
else
    view captioned

[view "captioned"]
if captioned
    col gap:(shared::spacing(size) * 0.75) track_text:caption_text
            width:(preferred(placed == Placed::Captioned)) max_width:(bounded(placed == Placed::Captioned)) min_width:(floor(placed == Placed::Captioned))
        view heading
        view frame
else
    view frame

[view "heading"]
if marked
    row gap:(shared::gap_xs(size))
        view caption
        text "{mark()}" font_size:(size.text_scale() * shared::CAPTION_RATIO)em color:(shared::error_ink())
                height:(caption_line()) shown:(required()) a11y:hidden
else
    view caption

[view "caption"]
text "{$props.label}" font_size:(size.text_scale() * shared::CAPTION_RATIO)em color:(shared::muted()) height:(caption_line())

[view "frame"]
row axis:(if slotted { Axis::Horizontal } else { Axis::Vertical })
        align:(match (slotted, multiline) { (false, _) => AlignItems::STRETCH, (true, true) => AlignItems::START, (true, false) => AlignItems::CENTER })
        gap:(shared::gap_sm(size)) pad_x:($tokens.pad_x(size))
        pad_start:(if leads { side(&leading_edge) } else { $tokens.pad_x(size) })
        pad_end:(if trails { side(&trailing_edge) } else { $tokens.pad_x(size) })
        pad_y:(if multiline { pad_y(size, $lines_text.line) } else { 0.0 })
        width:(preferred(placed == Placed::Frame)) max_width:(bounded(placed == Placed::Frame)) min_width:(floor(placed == Placed::Frame))
        fill:(shared::surface_alt()) stroke:(edge_ink()) stroke_width:($tokens.border_width()) radius:($tokens.radius())
        surface:props.style frames_focus_of:($line)
        disabled:(disabled()) color:(if disabled() { shared::muted() } else { $text.ink })
    if leads
        row min_width:(shared::icon_size(size)) min_height:(shared::icon_size(size)) shrink:0 align:center justify:center
            children props.leading member_of:leading_edge
    if multiline
        scroll min_height:(rows as f32 * $lines_text.line) max_height:(max_rows as f32 * $lines_text.line)
            input value:value lines:lines placeholder:(props.placeholder.get()) a11y_label:(name())
                    font_size:(size.text_scale())em color:(entered()) min_height:(rows as f32 * $lines_text.line)
                    focus_id:line track_text:lines_text
                    on_key:(keys.clone().map(|hook| move |key: &Key, modifiers: ModifiersState| hook(key, modifiers)))
                    on_paste:(props.on_paste.clone().map(|hook| move |request: PasteRequest<'_>| hook(request)))
                    described:(described()) invalid:(invalid()) required:(required())
                    active_descendant:(props.active_descendant.as_ref().and_then(|read| read()))
                    controls:(props.controls.as_ref().and_then(|read| read()))
    else
        input value:value lines:lines placeholder:(props.placeholder.get()) a11y_label:(name())
                font_size:(size.text_scale())em color:(entered()) focus_id:line
                height:(shared::control_height(size)) grow:(if slotted { 1.0 } else { 0.0 }) min_width:(floor(slotted))
                on_submit:props.on_submit
                on_key:(keys.clone().map(|hook| move |key: &Key, modifiers: ModifiersState| hook(key, modifiers)))
                on_paste:(props.on_paste.clone().map(|hook| move |request: PasteRequest<'_>| hook(request)))
                described:(described()) invalid:(invalid()) required:(required())
                active_descendant:(props.active_descendant.as_ref().and_then(|read| read()))
                controls:(props.controls.as_ref().and_then(|read| read()))
    if trails
        row min_width:(shared::icon_size(size)) min_height:(shared::icon_size(size)) shrink:0 align:center justify:center
                margin_start:(room_before_trailing(size, standing(&trailing_edge)))
            children trailing member_of:trailing_edge
