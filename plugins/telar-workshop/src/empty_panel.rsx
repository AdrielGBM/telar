[logic]
use telar_components::{CodeViewProps, EmptyStateProps, code_view, empty_state};
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::empty_state::Example;
use crate::strings;

/// What a panel shows while it has nothing to: what is missing, what the panel is for, and how a preview gives it something, in Rust and in `.rsx`, with what acts on that under them.
///
/// Centered in the panel while it fits, and scrolled from the top once it does not, its title heard as a status as it appears. The examples stand side by side as tall as each other where they fit, and else one under the other as wide as each other.
pub(crate) struct Props {
    /// The string that says what is missing.
    pub title: &'static str,
    /// The string that says what the panel is for.
    #[props(default)]
    pub about: Option<&'static str>,
    #[props(default)]
    pub examples: &'static [Example],
    /// What fills the panel.
    #[props(default)]
    pub children: Children,
}

let (title, about, examples) = (props.title, props.about, props.examples);
let children = props.children;
let offers = !examples.is_empty() || children.is_handed();
let about = move || about.map(strings::text);

[view]
col grow:1 min_width:0 min_height:0 justify:center
    scroll shrink:1 min_height:0
        if offers
            empty_state title:(strings::text(title)) description:(about()) announced
                if !examples.is_empty()
                    row wrap width:100% justify:center gap:(WORKBENCH_GRID * 2.0)
                        for example in examples
                            col grow:1 min_width:0 gap:(WORKBENCH_GRID / 2.0)
                                text "{example.language.caption()}" color:(use_workbench_tokens().text_muted)
                                code_view code:(example.code.to_string()) language:(example.language.code()) line_numbers:false label:(example.language.caption().to_string()) grow:1
                children children
        else
            empty_state title:(strings::text(title)) description:(about()) announced
