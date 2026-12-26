[logic]
use crate::shared;

/// A title, and the heading of the given level to assistive technology and in a document. It takes the ink and family of the text around it, in the theme's strong weight and at a size set by its level alone, so a class on the call has only that to override. It is text, not a control, so it keeps its size whatever the control size in force.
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
