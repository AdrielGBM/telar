[logic]
use telar::{Clip, Color, use_theme_tokens};
use telar_devtools::use_workbench_tokens;

/// One area of the workshop: a framed surface over the backdrop, a region a reader finds by its `name`.
pub(crate) struct Props {
    #[props(into)]
    pub name: Reactive<String>,
    #[props(into)]
    pub fill: Reactive<Color>,
    pub children: Children,
}

let (name, fill, children) = (props.name, props.fill, props.children);
let clip = || {
    let tokens = use_theme_tokens();
    let line = tokens.border_width();
    Clip::both()
        .rounded(tokens.radius_control() - line)
        .inset(line)
};

[view]
col grow:1 min_width:0 min_height:0 fill:$fill stroke:(use_workbench_tokens().border_subtle) stroke_width:$theme.border_width radius:$theme.radius_control role:section a11y_label:$name
    col grow:1 min_width:0 min_height:0 clip:(clip())
        children children
