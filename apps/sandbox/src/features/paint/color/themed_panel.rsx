[logic]
// What a call site nests inside the panel is built where `children` stands, so it reads the panel's theme and its `Context` exactly as a child written inline would.
#[derive(Clone, Copy)]
pub struct Context {
    pub mode: &'static str,
}

/// A panel drawn in a theme of its own.
pub struct Props {
    pub mode: &'static str = "midnight",
    #[props(default)]
    pub children: Children,
}

let mode = props.mode;
let palette = follow_theme(move || crate::core::theme::SandboxTheme::by_mode(mode));
let ctx = Context { mode };

[view]
col theme:(palette) fill:$theme.surface pad:14 radius:10
    col gap:6
        children props.children in:ctx
