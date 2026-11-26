[logic]
use crate::shared;
use telar::{BoxText, ControlSize, SizeDimension};

/// A small caption stacked above a control, outside its frame, as a [`text_input`](crate::text_input) and a [`number_input`](crate::number_input) draw theirs: muted and at a caption's share of the text, with the required mark after it while [`required`](Self::required) says so. An empty `label` draws no caption and leaves the control as it is, with no box around it.
///
/// The caption is drawn and not heard: the control says its own name, which is the caption's text, and that it is required.
pub struct Props {
    /// How large the caption is drawn, at a caption's share of the text of a control this size.
    #[props(default)]
    pub size: ControlSize,
    /// The caption. Empty (the default) draws none.
    #[props(into, default)]
    pub label: Reactive<String>,
    /// Whether the control must be filled in, which the mark after the caption says while it reads true. `None` (the default) leaves no room for a mark: what a control outside a [`field`](crate::field) does, since only a field says it is required.
    #[props(some, into, default)]
    pub required: Option<Reactive<bool>>,
    /// The width the caption and the control take together where what holds them leaves the room, never wider than what holds them, when they are the box their call places. `None` (the default) takes the width of the box around it.
    #[props(some, into, default)]
    pub preferred_width: Option<Reactive<f32>>,
    /// The control the caption names.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let has_caption = shared::is_captioned(&props.label);
let required = props.required.clone();
let marked = required.is_some();
let mark = {
    let required = required.clone();
    move || match required.as_ref().is_some_and(Reactive::get) {
        true => shared::REQUIRED_MARK,
        false => "",
    }
};
let marking = {
    let required = required.clone();
    move || required.as_ref().is_some_and(Reactive::get)
};
let caption_text = signal(BoxText::initial());
let caption_line = move || {
    telar::single_line_box(caption_text.get().em * size.text_scale() * shared::CAPTION_RATIO)
};
let preferred = props.preferred_width.clone();
let bounded = preferred.is_some();
let width = move || match &preferred {
    Some(width) => SizeDimension::Px(width.get()),
    None => SizeDimension::Auto,
};

[view]
if has_caption
    col gap:(shared::spacing(size) * 0.75) track_text:caption_text
            width:(width()) max_width:(if bounded { SizeDimension::Percent(1.0) } else { SizeDimension::Auto })
            min_width:(if bounded { SizeDimension::Px(0.0) } else { SizeDimension::Auto })
        view heading
        children props.children
else
    children props.children

[view "heading"]
if marked
    row gap:(shared::gap_xs(size))
        view caption
        text "{mark()}" font_size:(size.text_scale() * shared::CAPTION_RATIO)em color:(shared::error_ink())
                height:(caption_line()) shown:(marking()) a11y:hidden
else
    view caption

[view "caption"]
text "{$props.label}" font_size:(size.text_scale() * shared::CAPTION_RATIO)em color:(shared::muted()) height:(caption_line())
