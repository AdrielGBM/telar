//! [`text_input`]: a bordered, labeled box around the bare `Input` primitive, of one line or of several.

use std::rc::Rc;

use crate::ButtonProps;
use crate::forms::field::context::FieldContext;
use crate::forms::field_group::context::FieldGroupContext;
use crate::layout::framed::framed::FramedContext;
use crate::shared;
use crate::strings;
use telar::ControlSize;
use telar::{
    Accessible, AlignItems, Border, BorderRadius, Children, Color, Container, Declared, Handler,
    Input, JustifyContent, Lines, TabKey, Key, LayoutError, LayoutItem, LayoutScrollArea, LayoutStyle,
    ModifiersState, NodeId, PasteAnswer, PasteRequest, Props, Reactive, RectStyle, RwSignal,
    ShapeStyle, StyledContainer, SurfaceAmendment, Text, TextStyle, TextWrap, Tone,
    Variant, amend_surface, box_item, children, focus::FocusId, signal, style_follows,
    use_membership,
};

/// An input's width in ems when the theme names none: room for a sentence-long value.
const WIDTH_EMS: f32 = 21.5;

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

/// The input is the whole height of the input, so the press and the audit see the whole input rather than the bare line inside it, and the line is centered in it. Beside what a slot holds it takes the room the slots leave.
fn line_box(size: ControlSize, slotted: bool) -> LayoutStyle {
    let line = LayoutStyle::new().height(shared::control_height(size));
    match slotted {
        true => line.flex_grow(1.0).flex_shrink(1.0).min_width(0.0),
        false => line,
    }
}

/// The framed box every text input is drawn in, of one line or of several, before what it holds is arranged in it: padded from the frame by [`TextInputTokens::pad_x`], and as wide as [`Placed`] says.
fn framed_box(size: ControlSize, placed: Placed) -> LayoutStyle {
    placed
        .sized(Placed::Frame, size, LayoutStyle::column())
        .padding_horizontal(TextInputTokens::current().pad_x(size))
        // The border below is unconditional, and on a surface that draws one in whole cells it needs a cell to draw in — without it an input whose padding quantized away had its frame and its own text on the same row.
        .bordered()
}

/// Which of a field's boxes is the item its call places, and so the one that takes [`TextInputTokens::width`] as its [`shared::preferred_width`]: the frame alone, the caption's column around it, or the column that also holds the count under it; or none of them, inside a [`field`](crate::field) that is placed at that width in their stead. Every box inside the one placed takes the width of the box around it.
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

    /// `style` at the input's preferred width where `part` is the box placed, and as it is where it stands inside that box.
    fn sized(self, part: Self, size: ControlSize, style: LayoutStyle) -> LayoutStyle {
        match self == part {
            true => shared::preferred_width(style, TextInputTokens::current().width(size)),
            false => style,
        }
    }
}

/// A labeled, bordered input for text, with an optional caption stacked above it, outside the box, and an optional count of what was typed under it. High-level sugar; lives in `telar-components`, not the kernel, so an app can drop it or ship its own.
///
/// Inside a [`field`](crate::field), it is described by the field's description and errors, announced invalid while there is an error and required while the field is, with the required mark after its caption, and its frame is drawn in the danger tone while invalid; the field's texts line up with the box, and its count ends their first line. The field is then the box its call places, at the text input's width. Inside a [`field_group`](crate::field_group), it is disabled while the group is, as its own [`disabled`](Self::disabled) makes it.
///
/// One line by default: the `Input` primitive in a framed box one control tall, where Enter runs [`on_submit`](Self::on_submit) and a value longer than the box scrolls sideways under it, keeping the caret in view. [`multiline`](Self::multiline) makes it several lines in the same frame, around an `Input` primitive of several lines: `rows` lines tall, growing with the rows what is typed takes up to `max_rows` and scrolling past that with the caret kept in view; Enter breaks the line, and a line longer than the box wraps onto the next row as an HTML `<textarea>` does, unless `text_wrap` says otherwise.
#[derive(Props)]
pub struct TextInputProps {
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
    /// Gives the input a way to empty itself, for a query or a filter that is typed again from nothing: while it holds text, a small `button` with the Close mark named "Clear" at the end of the frame, the Tab stop after the line, and Escape in the input; each empties `value`, runs this, and leaves the keyboard in the line. With nothing left to clear, Escape leaves the input as it would without one. `None` (the default) draws no clear button, and Escape does nothing of the input's own.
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

/// The editor an input frames, and what the frame has to know about it.
struct Editor {
    item: Box<dyn LayoutItem>,
    focus: FocusId,
    /// The editor's own node, whose text style the frame's padding is measured from.
    node: NodeId,
    /// The editor's style as the input lays it out, followed from the frame that outlives the leaf.
    layout: Box<dyn Fn() -> LayoutStyle>,
}

/// Builds a `text_input`: a bordered/padded box around `telar::Input`, or around a `telar::Input` of several lines in a scroll when it is [`multiline`](TextInputProps::multiline). The muted placeholder is the editor's own, drawn while the value is empty, so the field stays a live, always-mounted editor — tappable/typable from a cold start, with no swapped-in `Text` that would refuse focus.
pub fn text_input(props: TextInputProps) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let TextInputProps {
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
        on_clear,
        disabled,
        on_key,
        on_paste,
        active_descendant,
        controls,
        style,
        focus_id,
    } = props;
    if let Some(max_rows) = max_rows.filter(|max_rows| *max_rows < rows) {
        return Err(LayoutError::Engine(format!(
            "text_input: it grows to {max_rows} rows, fewer than the {rows} it starts at"
        )));
    }
    let value = value.unwrap_or_else(|| signal(String::new()));
    let field = use_membership::<FieldContext>();
    let group = use_membership::<FieldGroupContext>();
    let may_disable = group.is_some() || !matches!(disabled, Reactive::Const(false));
    let disabled = disabled_by(disabled, group.clone());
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
    let line: RwSignal<Option<FocusId>> = signal(None);
    let line_node_held: RwSignal<Option<NodeId>> = signal(None);
    let edge = || {
        FramedContext::new(
            move || TextInputTokens::current().radius(),
            move |height| match (multiline, line_node_held.get()) {
                (true, Some(node)) => pad_y(size, node),
                _ => ((shared::control_height(size) - height) / 2.0).max(0.0),
            },
        )
    };
    let (leading_edge, trailing_edge) = (edge(), edge());
    let clear = on_clear.map(|on_clear| {
        Handler::from(move || {
            value.set(String::new());
            on_clear.run();
        })
    });
    let (leads, trails) = (leading.is_handed(), trailing.is_handed() || clear.is_some());
    let slotted = leads || trails;
    let leading = leads
        .then(|| leading.build_with_membership(leading_edge.clone()))
        .transpose()?;
    let trailing = trails
        .then(|| {
            let clear = clear.clone();
            Children::new(move || {
                let mut built = match &clear {
                    Some(clear) => vec![cleared_by(value, clear.clone(), line)?],
                    None => Vec::new(),
                };
                built.extend(trailing.build()?);
                Ok(built)
            })
            .build_with_membership(trailing_edge.clone())
        })
        .transpose()?;
    let on_key = match &clear {
        Some(clear) => Some(escape_clears(on_key, value, clear.clone())),
        None => on_key,
    };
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
            let lines = Rows {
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
    line.set(Some(line_focus));
    line_node_held.set(Some(line_node));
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
        field.prefers_width(move || TextInputTokens::current().width(size));
    }
    let standing = move |edge: &FramedContext| {
        edge.standing_height()
            .unwrap_or_else(|| shared::icon_size(size))
    };
    let mut content: Vec<Box<dyn LayoutItem>> = Vec::new();
    if let Some(leading) = leading {
        content.push(slot_square(size, leading)?);
    }
    content.push(item);
    if let Some(trailing) = trailing {
        let square = slot_square(size, trailing)?;
        let edge = trailing_edge.clone();
        telar::place_item(square.layout_node(), move |style| {
            style.margin_inline_start(room_before_trailing(size, standing(&edge)))
        });
        content.push(square);
    }
    let side = move |edge: &FramedContext| edge.inset(standing(edge));

    let placed = Placed::of(field.is_some(), shared::is_captioned(&label), counter);
    let arranged = move || {
        let framed = match multiline {
            true => framed_box(size, placed).padding_vertical(pad_y(size, line_node)),
            false => framed_box(size, placed),
        };
        match (slotted, multiline) {
            (false, _) => framed,
            (true, multiline) => slot_insets(
                framed,
                leads.then(|| side(&leading_edge)),
                trails.then(|| side(&trailing_edge)),
            )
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
                    TextInputTokens::current().border_width(),
                )),
                None => frame(),
            };
            amend_surface(framed, &style)
        }
    };
    let box_ = StyledContainer::new(arranged(), paint, content)?
        .frames_focus_of(move || Some(line_focus))
        .styled_by(arranged);
    let box_ = match may_disable {
        true => box_
            .disabled(disabled.clone())
            .declaring(move || match disabled() {
                true => Declared::default().with_color(shared::muted()),
                false => Declared::default(),
            }),
        false => box_,
    };
    style_follows(line_node, layout);

    let caption_width = (placed == Placed::Captioned)
        .then(|| Reactive::of(move || TextInputTokens::current().width(size)));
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

/// Whether an input is disabled now: while `own` says so, or while the [`field_group`](crate::field_group) it is in is.
fn disabled_by(
    own: Reactive<bool>,
    group: Option<FieldGroupContext>,
) -> impl Fn() -> bool + Clone + 'static {
    move || own.get() || group.as_ref().is_some_and(FieldGroupContext::disabled)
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
            TextInputTokens::current().width(size),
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

/// How much further than the row's gap what the trailing slot holds, `height` tall and perhaps a control the pointer operates, stands from the line typed into: the line keeps every point of its own rect, so without it a control smaller than [`MIN_TARGET`](telar::MIN_TARGET) would be found across less than that on that side.
fn room_before_trailing(size: ControlSize, height: f32) -> f32 {
    ((telar::MIN_TARGET - height) / 2.0 - shared::gap_sm(size)).max(0.0)
}

/// What each slot holds stands as far from the frame's side as from its top and bottom: `leading` and `trailing` are those insets, for the slots there are.
fn slot_insets(framed: LayoutStyle, leading: Option<f32>, trailing: Option<f32>) -> LayoutStyle {
    let framed = match leading {
        Some(inset) => framed.padding_start(inset),
        None => framed,
    };
    match trailing {
        Some(inset) => framed.padding_end(inset),
        None => framed,
    }
}

/// The clear button, shown while `value` holds text: a small ghost `button` with the Close mark, named "Clear", which runs `clear` and hands the keyboard back to the line typed into, as Escape in the input does.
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

/// What an input's caller hears of the editor inside it.
struct Hooks {
    on_key: Option<InputKeyHandler>,
    on_paste: Option<InputPasteHandler>,
}

/// The input of one line: an `Input` laid out as `layout` says, the whole height of the box.
fn single_line(
    value: RwSignal<String>,
    placeholder: &Reactive<String>,
    name: impl Fn() -> String + 'static,
    text: impl Fn(TextStyle) -> TextStyle + 'static,
    on_submit: Option<Handler>,
    hooks: Hooks,
    layout: Box<dyn Fn() -> LayoutStyle>,
) -> Result<Editor, LayoutError> {
    let mut input = Input::declaring(value, Lines::One, LayoutStyle::new(), text)?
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

/// How an input of several lines is sized and broken.
struct Rows {
    rows: u32,
    max_rows: u32,
    wrap: TextWrap,
}

/// The input of several lines: an `Input` of several lines filling a scroll `rows` lines tall that grows to `max_rows`, so a press anywhere in the view lands in it.
fn several_lines(
    size: ControlSize,
    value: RwSignal<String>,
    placeholder: &Reactive<String>,
    name: impl Fn() -> String + 'static,
    text: impl Fn(TextStyle) -> TextStyle + 'static,
    hooks: Hooks,
    Rows {
        rows,
        max_rows,
        wrap,
    }: Rows,
) -> Result<Editor, LayoutError> {
    let lines = Lines::Several {
        wrap,
        tab_key: TabKey::MovesFocus,
    };
    let mut area = Input::declaring(value, lines, LayoutStyle::new(), text)?
        .placeholder(placeholder.get())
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

/// The space above and below the lines of an input of several, so one a single line tall is as tall as an input of one line beside it.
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

#[cfg(test)]
#[path = "text_input.test.rs"]
mod tests;

#[cfg(test)]
#[path = "text_input.field.test.rs"]
mod field_tests;

#[cfg(test)]
#[path = "text_input.clear.test.rs"]
mod clear_tests;
