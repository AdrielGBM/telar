//! [`text_field`]: a bordered, labeled box around the bare `Input` primitive, or around a `TextArea` when it holds several lines.

use std::rc::Rc;

use crate::forms::field::context::FieldContext;
use crate::forms::field_group::context::FieldGroupContext;
use crate::shared;
use crate::strings;
use telar::ControlSize;
use telar::{
    Accessible, AlignItems, Border, BorderRadius, Children, Color, Container, Declared, Handler,
    Input, JustifyContent, Key, LayoutError, LayoutItem, LayoutScrollArea, LayoutStyle,
    ModifiersState, NodeId, PasteAnswer, PasteRequest, Props, Reactive, RectStyle, RwSignal,
    ShapeStyle, StyledContainer, SurfaceAmendment, Text, TextArea, TextStyle, TextWrap,
    amend_surface, box_item, children, focus::FocusId, signal, style_follows, use_membership,
};

/// A field's width in ems when the theme names none: room for a sentence-long value.
const WIDTH_EMS: f32 = 21.5;

/// How many lines a field of several lines shows when its call names none.
const ROWS: u32 = 3;

/// A text field's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role named beside it, read when the field paints and lays out, so a theme that moves the role still moves every field it has not given a value of its own.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct TextFieldTokens {
    /// Corner radius. `None` is the theme's `radius_control`.
    #[token(or = shared::radius_control)]
    pub radius: Option<f32>,
    /// Space between the frame and the text at the regular size, scaled with the field's own. `None` is [`metrics::control_pad_x`](crate::metrics::control_pad_x).
    #[token(or = shared::control_pad_x, scaled)]
    pub pad_x: Option<f32>,
    /// Width of the frame. `None` is the theme's `border_width`.
    #[token(or = shared::border_width)]
    pub border_width: Option<f32>,
    /// The width a field takes where what holds it leaves the room, at the regular size, scaled with the field's text: narrower where it does not, and as its call places it (`width:100%`). `None` is 21.5 ems of the document's text.
    pub width: Option<f32>,
}

impl TextFieldTokens {
    /// The width a field of `size` takes where what holds it leaves the room.
    pub fn width(&self, size: ControlSize) -> f32 {
        shared::width_or_measure(size, self.width, WIDTH_EMS)
    }
}

/// The input is the whole height of the field, so the press and the audit see the whole field rather than the bare line inside it, and the line is centered in it. Beside what a slot holds it takes the room the slots leave.
fn line_box(size: ControlSize, slotted: bool) -> LayoutStyle {
    let line = LayoutStyle::new().height(shared::control_height(size));
    match slotted {
        true => line.flex_grow(1.0).flex_shrink(1.0).min_width(0.0),
        false => line,
    }
}

/// The framed box every catalog field is drawn in — a text field of one line or of several, a search field — before what it holds is arranged in it: padded from the frame by [`TextFieldTokens::pad_x`], and as wide as [`Placed`] says.
fn field_box(size: ControlSize, placed: Placed) -> LayoutStyle {
    placed
        .sized(Placed::Frame, size, LayoutStyle::column())
        .padding_horizontal(TextFieldTokens::current().pad_x(size))
        // The border below is unconditional, and on a surface that draws one in whole cells it needs a cell to draw in — without it a field whose padding quantized away had its frame and its own text on the same row.
        .bordered()
}

/// Which of a field's boxes is the item its call places, and so the one that takes [`TextFieldTokens::width`] as its [`shared::preferred_width`]: the frame alone, the caption's column around it, or the column that also holds the count under it; or none of them, inside a [`field`](crate::field) that is placed at that width in their stead. Every box inside the one placed takes the width of the box around it.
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

    /// `style` at the field's preferred width where `part` is the box placed, and as it is where it stands inside that box.
    fn sized(self, part: Self, size: ControlSize, style: LayoutStyle) -> LayoutStyle {
        match self == part {
            true => shared::preferred_width(style, TextFieldTokens::current().width(size)),
            false => style,
        }
    }
}

/// A labeled, bordered field for text, with an optional caption stacked above it, outside the box, and an optional count of what was typed under it. High-level sugar; lives in `telar-components`, not the kernel, so an app can drop it or ship its own.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid; the field's texts line up with the box, and its count ends their first line. The field is then the box its call places, at the text field's width. Inside a [`field_group`](crate::field_group), it is disabled while the group is: it takes no pointer, key or assistive press, is skipped by Tab, is announced as disabled, and draws muted.
///
/// One line by default: the `Input` primitive in a framed box one control tall, where Enter runs [`on_submit`](Self::on_submit) and a value longer than the box scrolls sideways under it, keeping the caret in view. [`multiline`](Self::multiline) makes it several lines in the same frame, around the `TextArea` primitive: `rows` lines tall, growing with the rows what is typed takes up to `max_rows` and scrolling past that with the caret kept in view; Enter breaks the line, and a line longer than the box wraps onto the next row as an HTML `<textarea>` does, unless `text_wrap` says otherwise.
#[derive(Props)]
pub struct TextFieldProps {
    /// `None` (the default) makes the field uncontrolled: it owns an internal `signal(String::new())`. `Some` binds it to a caller-owned signal (a controlled field), like `button`'s reactive props.
    #[props(some, into, default)]
    pub value: Option<RwSignal<String>>,
    /// Muted text shown in the box while `value` is empty, and what a reader calls the field when it has no `label`.
    #[props(into, default)]
    pub placeholder: Reactive<String>,
    /// A small caption stacked above the box, and what a reader calls the field; omitted entirely (no extra row) when empty.
    #[props(into, default)]
    pub label: Reactive<String>,
    /// How large the field is drawn: its height, padding, text, caption and counter, and the width it takes where what holds it leaves the room, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// Several lines rather than one: Enter breaks the line instead of submitting, and the box is `rows` lines tall. Off by default.
    #[props(default)]
    pub multiline: bool,
    /// How many lines tall a [`multiline`](Self::multiline) field is with nothing in it. Three by default.
    #[props(default = ROWS)]
    pub rows: u32,
    /// How many lines tall a [`multiline`](Self::multiline) field grows to as lines are typed before it scrolls. `None` (the default) keeps it at `rows`; fewer than `rows` is an error when the field is built.
    #[props(some, default)]
    pub max_rows: Option<u32>,
    /// Whether a line longer than a [`multiline`](Self::multiline) field wraps onto the next row ([`TextWrap::Wrap`], the default) or stays whole and scrolls sideways. A field of one line never wraps.
    #[props(default)]
    pub text_wrap: TextWrap,
    /// Shows how many characters were typed, at the end of the line under the box: beside the description and errors of a [`field`](crate::field) around it. Off by default.
    #[props(default)]
    pub counter: bool,
    /// The count the counter measures against, shown beside it and drawn in the theme's error color once it is passed. `None` (the default) names no limit. Typing past it is not refused: the counter says so, and the form decides.
    #[props(some, default)]
    pub max_length: Option<usize>,
    /// What sits in the frame before the line typed into, in the field's ink: a glyph, an `icon`, a `spinner`. It stands as far from the frame's side as from its top and bottom, centered in a square at least an icon wide.
    #[props(default)]
    pub leading: Children,
    /// What sits in the frame after the line typed into, in the field's ink: a glyph, an `icon`, or a control such as a `button`, which stands far enough from the line to be found across [`MIN_TARGET`](telar::MIN_TARGET). Placed as [`leading`](Self::leading) is, at the other end.
    #[props(default)]
    pub trailing: Children,
    /// The entered text's color. `None` (the default) leaves the field in whatever the region around it is written in. A closure (re-read every frame) so a theme token or `$signal` color re-colors live, like `button`'s `fill`/`outline`.
    #[props(some, into, default)]
    pub color: Option<Reactive<Color>>,
    /// Runs when Enter is pressed while a field of one line is focused. A [`multiline`](Self::multiline) field breaks the line instead.
    #[props(some, default)]
    pub on_submit: Option<Handler>,
    /// Hears every key pressed while the field holds the keyboard, before the field acts on it; answering `true` takes the key from the field. What a field that walks a list of suggestions under it needs: the arrows and Enter are keys a focused field keeps for itself.
    #[props(some, default)]
    pub on_key: Option<FieldKeyHandler>,
    /// Hears the paste about to happen, with the pasted text, the field's current text and the byte range the paste replaces, however it was asked for (the shortcut or, where the target reports it, a menu or a middle click; see `docs/keyboard.md`), and answers [`PasteAnswer::Insert`] with the text to put in place of the selection or [`PasteAnswer::HandledByApp`] when the application took the paste itself and nothing is inserted. `None` (the default) inserts what was pasted. A paste it transforms is one change of `value`.
    #[props(some, default)]
    pub on_paste: Option<FieldPasteHandler>,
    /// The suggestion a field like that has its cursor on, so a reader announces it while the keyboard stays in the field. `None` (the default) points at nothing.
    #[props(some, default)]
    pub active_descendant: Option<Rc<dyn Fn() -> Option<FocusId>>>,
    /// The list of suggestions such a field opens, so a reader is told where they are and the row [`active_descendant`](Self::active_descendant) names is looked for in it. `None` (the default) names none.
    #[props(some, default)]
    pub controls: Option<Rc<dyn Fn() -> Option<FocusId>>>,
    /// Amends the paint of the framed box — the field's **principal surface**. See [`telar::SurfaceStyle`] for when a theme token or [`TextFieldTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// Receives the id the editor typed into holds in the tab order, once the field exists, and is emptied when the field goes. For the caller that has to take the keyboard to the field later, as `focus_id:$sig` does on an `input`.
    #[props(some, into, default)]
    pub focus_id: Option<RwSignal<Option<FocusId>>>,
}

/// What [`TextFieldProps::on_key`] is called with: the key and the modifiers held with it.
pub type FieldKeyHandler = Rc<dyn Fn(&Key, ModifiersState) -> bool>;

/// What [`TextFieldProps::on_paste`] is called with: the pasted text, the field's current text and the range of it the paste replaces.
pub type FieldPasteHandler = Rc<dyn for<'a> Fn(PasteRequest<'a>) -> PasteAnswer>;

/// The editor a field frames, and what the frame has to know about it.
struct Editor {
    item: Box<dyn LayoutItem>,
    focus: FocusId,
    /// The editor's own node, whose text style the frame's padding is measured from.
    node: NodeId,
    /// The editor's style as the field lays it out, followed from the frame that outlives the leaf.
    layout: Box<dyn Fn() -> LayoutStyle>,
}

/// Builds a `text_field`: a bordered/padded box around `telar::Input`, or around `telar::TextArea` in a scroll when it is [`multiline`](TextFieldProps::multiline). The muted placeholder is the editor's own, drawn while the value is empty, so the field stays a live, always-mounted editor — tappable/typable from a cold start, with no swapped-in `Text` that would refuse focus.
pub fn text_field(props: TextFieldProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let TextFieldProps {
        value,
        placeholder,
        label,
        size,
        multiline,
        rows,
        max_rows,
        text_wrap,
        counter,
        max_length,
        leading,
        trailing,
        color,
        on_submit,
        on_key,
        on_paste,
        active_descendant,
        controls,
        style,
        focus_id,
    } = props;
    if let Some(max_rows) = max_rows.filter(|max_rows| *max_rows < rows) {
        return Err(LayoutError::Engine(format!(
            "text_field: it grows to {max_rows} rows, fewer than the {rows} it starts at"
        )));
    }
    let value = value.unwrap_or_else(|| signal(String::new()));
    let field = use_membership::<FieldContext>();
    let group = use_membership::<FieldGroupContext>();
    let disabled = disabled_by(group.clone());
    let text = {
        let disabled = disabled.clone();
        move |t: TextStyle| {
            let t = shared::control_text(size, t, 1.0);
            match (disabled(), &color) {
                (true, _) => t.with_color(shared::muted()),
                (false, Some(color)) => t.with_color(color.get()),
                (false, None) => t,
            }
        }
    };
    let name = {
        let (label, placeholder) = (label.clone(), placeholder.clone());
        move || match label.get() {
            caption if caption.is_empty() => placeholder.get(),
            caption => caption,
        }
    };
    let (leads, trails) = (leading.is_handed(), trailing.is_handed());
    let slotted = leads || trails;
    let leading = leads.then(|| leading.build()).transpose()?;
    let trailing = trails.then(|| trailing.build()).transpose()?;
    let hooks = Hooks { on_key, on_paste };
    let editor = match multiline {
        false => single_line(
            value,
            &placeholder,
            name,
            text,
            on_submit,
            hooks,
            Box::new(move || line_box(size, slotted)),
        )?,
        true => {
            let lines = Lines {
                rows: rows.max(1),
                max_rows: max_rows.unwrap_or(rows).max(rows.max(1)),
                wrap: text_wrap,
            };
            several_lines(size, value, &placeholder, name, text, hooks, lines)?
        }
    };
    let Editor {
        item,
        focus: line_focus,
        node: line_node,
        layout,
    } = editor;
    if let Some(read) = active_descendant {
        telar::focus::set_active_descendant(line_focus, move || read());
    }
    if let Some(read) = controls {
        telar::focus::set_controls(line_focus, move || read());
    }
    if let Some(published) = focus_id {
        published.set(Some(line_focus));
        telar::on_cleanup(move || published.set(None));
    }
    if let Some(field) = &field {
        follows_field(line_focus, field);
        field.prefers_width(move || TextFieldTokens::current().width(size));
    }
    let mut content: Vec<Box<dyn LayoutItem>> = Vec::new();
    if let Some(leading) = leading {
        content.push(slot_square(size, leading)?);
    }
    content.push(item);
    if let Some(trailing) = trailing {
        let square = slot_square(size, trailing)?;
        telar::place_item(square.layout_node(), move |style| {
            style.margin_inline_start(room_before_trailing(size))
        });
        content.push(square);
    }

    let placed = Placed::of(field.is_some(), shared::is_captioned(&label), counter);
    let arranged = move || {
        let framed = match multiline {
            true => field_box(size, placed).padding_vertical(pad_y(size, line_node)),
            false => field_box(size, placed),
        };
        match (slotted, multiline) {
            (false, _) => framed,
            (true, multiline) => slot_insets(size, framed, leads, trails)
                .flex_row()
                .align_items(match multiline {
                    true => AlignItems::START,
                    false => AlignItems::CENTER,
                })
                .gap(shared::gap_sm(size)),
        }
    };
    let paint = {
        let (field, disabled) = (field.clone(), disabled.clone());
        move |_r| {
            let edge = match (
                disabled(),
                field.as_ref().is_some_and(FieldContext::invalid),
            ) {
                (true, _) => Some(shared::muted()),
                (false, true) => Some(shared::error_ink()),
                (false, false) => None,
            };
            let framed = match edge {
                Some(ink) => frame().with_border(Border::uniform(
                    ink,
                    TextFieldTokens::current().border_width(),
                )),
                None => frame(),
            };
            amend_surface(framed, &style)
        }
    };
    let box_ = StyledContainer::new(arranged(), paint, content)?
        .frames_focus_of(line_focus)
        .styled_by(arranged);
    let box_ = match group {
        Some(_) => box_
            .disabled(disabled.clone())
            .declaring(move || match disabled() {
                true => Declared::default().with_color(shared::muted()),
                false => Declared::default(),
            }),
        None => box_,
    };
    style_follows(line_node, layout);

    let caption_width = (placed == Placed::Captioned)
        .then(|| Reactive::of(move || TextFieldTokens::current().width(size)));
    let mark = match &field {
        Some(field) if shared::is_captioned(&label) => Some(required_mark(size, field.clone())?),
        _ => None,
    };
    let captioned = shared::captioned(size, box_item(box_), label, caption_width, mark)?;
    let shown = match (counter, &field) {
        (false, _) => captioned,
        (true, Some(field)) => {
            field.ends_line_with(Children::one(move || counted(size, value, max_length)));
            captioned
        }
        (true, None) => counted_under(size, captioned, counted(size, value, max_length)?)?,
    };
    Ok(shown)
}

/// Whether a field is disabled now: while the [`field_group`](crate::field_group) it is in is.
fn disabled_by(group: Option<FieldGroupContext>) -> impl Fn() -> bool + Clone + 'static {
    move || group.as_ref().is_some_and(FieldGroupContext::disabled)
}

/// Has the editor `focus` read as the `field` around it says: described by its description and errors, invalid while it has any error, and required while it is.
fn follows_field(focus: FocusId, field: &FieldContext) {
    let (described, invalid, required) = (field.clone(), field.clone(), field.clone());
    telar::focus::set_description(focus, telar::focus::DescriptionPart::Own, move || {
        described.description()
    });
    telar::focus::set_invalid(focus, move || invalid.invalid());
    telar::focus::set_required(focus, move || required.required());
}

/// The mark after the caption, drawn while the `field` around it is required and skipped by a reader, who hears that the field is required from the editor itself. It takes no room while the field is not required.
fn required_mark(
    size: ControlSize,
    field: FieldContext,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let said = field.clone();
    let mark = Text::declaring(
        move || match said.required() {
            true => shared::REQUIRED_MARK.to_string(),
            false => String::new(),
        },
        LayoutStyle::new(),
        move |t| {
            shared::control_text(size, t, shared::CAPTION_RATIO).with_color(shared::error_ink())
        },
    )?
    .a11y_hidden();
    shared::displayed_while(mark.layout_node(), move || field.required());
    Ok(box_item(mark))
}

/// `field` with `count` at the end of the line under it, in the column a call places at the field's width: where a field draws its count with no [`field`](crate::field) around it to draw it.
fn counted_under(
    size: ControlSize,
    field: Box<dyn LayoutItem>,
    count: Box<dyn LayoutItem>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let row = move || {
        LayoutStyle::row()
            .justify_content(JustifyContent::END)
            .align_items(AlignItems::START)
            .gap(shared::gap_md(size))
    };
    let under = Container::new(row(), vec![count])?.styled_by(row);
    let column = move || {
        shared::preferred_width(
            LayoutStyle::column().gap(shared::gap_xs(size)),
            TextFieldTokens::current().width(size),
        )
    };
    let column = Container::new(column(), children![field, under])?.styled_by(column);
    Ok(box_item(column))
}

/// What a slot built, centered in a square at least an icon wide, so the inset [`slot_insets`] gives is the one the eye sees however narrow a mark in it is.
fn slot_square(
    size: ControlSize,
    items: Vec<Box<dyn LayoutItem>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let square = move || {
        LayoutStyle::row()
            .min_width(shared::icon_size(size))
            .min_height(shared::icon_size(size))
            .flex_shrink(0.0)
            .align_items(AlignItems::CENTER)
            .justify_content(JustifyContent::CENTER)
    };
    let square = StyledContainer::new(square(), |_| RectStyle::default(), items)?.styled_by(square);
    Ok(box_item(square))
}

/// How much further than the row's gap what the trailing slot holds, which may be a control the pointer operates, stands from the line typed into: the line keeps every point of its own rect, so without it the control would be found across less than [`MIN_TARGET`](telar::MIN_TARGET) on that side.
fn room_before_trailing(size: ControlSize) -> f32 {
    ((telar::MIN_TARGET - shared::icon_size(size)) / 2.0 - shared::gap_sm(size)).max(0.0)
}

/// What a slot holds stands as far from the frame's side as from its top and bottom, as an icon centered in a square at that end would.
fn slot_insets(size: ControlSize, framed: LayoutStyle, leads: bool, trails: bool) -> LayoutStyle {
    let inset = ((shared::control_height(size) - shared::icon_size(size)) / 2.0).max(0.0);
    let framed = if leads {
        framed.padding_start(inset)
    } else {
        framed
    };
    if trails {
        framed.padding_end(inset)
    } else {
        framed
    }
}

/// What a field's caller hears of the editor inside it.
struct Hooks {
    on_key: Option<FieldKeyHandler>,
    on_paste: Option<FieldPasteHandler>,
}

/// The field of one line: an `Input` laid out as `layout` says, the whole height of the box.
fn single_line(
    value: RwSignal<String>,
    placeholder: &Reactive<String>,
    name: impl Fn() -> String + 'static,
    text: impl Fn(TextStyle) -> TextStyle + 'static,
    on_submit: Option<Handler>,
    hooks: Hooks,
    layout: Box<dyn Fn() -> LayoutStyle>,
) -> Result<Editor, LayoutError> {
    let mut input = Input::declaring(value, LayoutStyle::new(), text)?
        .placeholder(placeholder.get())
        .a11y_label(name);
    if let Some(submit) = on_submit {
        input = input.on_submit(submit);
    }
    if let Some(hook) = hooks.on_key {
        input = input.on_key(move |key, modifiers| hook(key, modifiers));
    }
    if let Some(hook) = hooks.on_paste {
        input = input.on_paste(move |request| hook(request));
    }
    let (focus, node) = (input.focus_id(), input.layout_node());
    Ok(Editor {
        item: box_item(input),
        focus,
        node,
        layout,
    })
}

/// How a field of several lines is sized and broken.
struct Lines {
    rows: u32,
    max_rows: u32,
    wrap: TextWrap,
}

/// The field of several lines: a `TextArea` filling a scroll `rows` lines tall that grows to `max_rows`, so a press anywhere in the view lands in it.
fn several_lines(
    size: ControlSize,
    value: RwSignal<String>,
    placeholder: &Reactive<String>,
    name: impl Fn() -> String + 'static,
    text: impl Fn(TextStyle) -> TextStyle + 'static,
    hooks: Hooks,
    Lines {
        rows,
        max_rows,
        wrap,
    }: Lines,
) -> Result<Editor, LayoutError> {
    let mut area = TextArea::declaring(value, LayoutStyle::new(), text)?
        .placeholder(placeholder.get())
        .text_wrap(wrap)
        .a11y_label(name);
    if let Some(hook) = hooks.on_key {
        area = area.on_key(move |key, modifiers| hook(key, modifiers));
    }
    if let Some(hook) = hooks.on_paste {
        area = area.on_paste(move |request| hook(request));
    }
    let (focus, node) = (area.focus_id(), area.layout_node());
    let line = move || line_height(size, node);
    let view = move || {
        LayoutStyle::new()
            .min_height(rows as f32 * line())
            .max_height(max_rows as f32 * line())
    };
    let scroll = LayoutScrollArea::new(view(), box_item(area))?;
    style_follows(scroll.layout_node(), view);
    let layout = Box::new(move || LayoutStyle::new().min_height(rows as f32 * line()));
    Ok(Editor {
        item: box_item(scroll),
        focus,
        node,
        layout,
    })
}

/// The height of one line the editor draws, in the text style in force where it is.
fn line_height(size: ControlSize, node: NodeId) -> f32 {
    telar::line_box(&shared::control_text(
        size,
        telar::inherited_text_style(node),
        1.0,
    ))
}

/// The space above and below the lines of a field of several, so one a single line tall is as tall as a field of one line beside it.
fn pad_y(size: ControlSize, node: NodeId) -> f32 {
    ((shared::control_height(size) - line_height(size, node)) / 2.0).max(0.0)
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

/// A field box's paint before the caller's amendment.
pub(crate) fn frame() -> RectStyle {
    let tokens = TextFieldTokens::current();
    RectStyle::default()
        .with_fill(shared::surface_alt())
        .with_border(Border::uniform(
            shared::control_border(),
            tokens.border_width(),
        ))
        .with_radius(BorderRadius::all(tokens.radius()))
}

#[cfg(test)]
#[path = "text_field.test.rs"]
mod tests;

#[cfg(test)]
#[path = "text_field.field.test.rs"]
mod field_tests;
