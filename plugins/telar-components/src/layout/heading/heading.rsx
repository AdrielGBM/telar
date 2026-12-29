[logic]
use crate::shared;

/// How large the catalog draws a title of each level, times the text around it, which an application's theme supplies through a `#[theme(extension)]` field: every [`heading`](crate::heading), a [`dialog`](crate::dialog)'s, a [`drawer`](crate::drawer)'s and a [`card`](crate::card)'s title, the legend of a [`field_group`](crate::field_group), and whatever else reads [`metrics::heading_scale`](crate::metrics::heading_scale).
#[derive(Clone, Copy, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct HeadingTokens {
    /// A title of level one, the page's own. `None` is `2`.
    #[token(or = || 2.0)]
    pub one: Option<f32>,
    /// A title of level two. `None` is `1.5`.
    #[token(or = || 1.5)]
    pub two: Option<f32>,
    /// A title of level three. `None` is `1.25`.
    #[token(or = || 1.25)]
    pub three: Option<f32>,
    /// A title of level four. `None` is `1`, as large as the text around it.
    #[token(or = || 1.0)]
    pub four: Option<f32>,
    /// A title of level five. `None` is `0.875`.
    #[token(or = || 0.875)]
    pub five: Option<f32>,
    /// A title of level six. `None` is `0.75`.
    #[token(or = || 0.75)]
    pub six: Option<f32>,
}

/// A title, and the heading of the given level to assistive technology and in a document. It takes the ink and family of the text around it, in the theme's strong weight and at a size set by its level alone ([`HeadingTokens`]), so a class on the call has only that to override. It is text, not a control, so it keeps its size whatever the control size in force.
pub struct Props {
    /// The words of the title, which name it to a reader as well.
    #[props(into, default)]
    pub text: Reactive<String>,
    /// Stretches of [`text`](Self::text) set apart from the rest of the title, by their bytes: a name in code, a word in italic, a link, which is reached and followed on its own.
    #[props(into, default)]
    pub spans: Reactive<Vec<Span>>,
    /// Where the title sits in the page's outline, [`HeadingLevel::One`] the page's own title.
    pub level: HeadingLevel = HeadingLevel::Two,
    /// Moves the title's glyphs as the theme's loading placeholders move, for a title that names work still under way, a file still uploading; held still where motion is reduced. Off by default.
    #[props(into, default)]
    pub shimmer: Reactive<bool>,
}

let level = props.level;

[view]
text "{$props.text}" spans:($props.spans) role:(Role::Heading(level)) font_size:(shared::heading_scale(level))em font_weight:$theme.font_weight_strong shimmer:($props.shimmer)
