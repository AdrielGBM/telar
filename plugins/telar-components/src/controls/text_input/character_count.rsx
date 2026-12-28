[logic]
use crate::{shared, strings};
use telar::{Binding, ControlSize};

/// How many characters a text holds, against the most it may where there is one, drawn as refused once it is past that.
pub(crate) struct Props {
    /// How large the control it counts for is drawn.
    #[props(default)]
    pub size: ControlSize,
    /// The text.
    #[props(into)]
    pub value: Binding<String>,
    /// The most characters it may hold.
    #[props(default)]
    pub max: Option<usize>,
}

let max = props.max;
let count = memo(move || props.value.with(|text| text.chars().count()));
let shown = move || match max {
    None => count.get().to_string(),
    Some(max) => format!("{} / {max}", count.get()),
};
let said = move || {
    let n = count.get().to_string();
    match max {
        None => strings::text_with(strings::CHARACTERS, &[("count", &n)]),
        Some(max) => strings::text_with(
            strings::CHARACTERS_OF,
            &[("count", &n), ("max", &max.to_string())],
        ),
    }
};
let over = move || max.is_some_and(|max| count.get() > max);

[view]
row shrink:0 font_size:(props.size.text_scale() * shared::CAPTION_RATIO)em
        color:(if over() { shared::error_ink() } else { $text.ink.with_alpha($text.ink.a * shared::QUIET_ALPHA) })
    text "{shown()}" a11y_label:(said())
