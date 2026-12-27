[logic]
use crate::shared::{IconContent, Mark, MarkProps, mark};
use crate::strings;
use telar::{ControlSize, Handler};

/// A window's minimize, maximize and close buttons, in that order, as one group a reader hears as the window's, for a title bar an application draws itself.
///
/// Each is a ghost [`button`](crate::button) in the ink of the bar it sits in, drawn as its mark with its name in a tooltip. Maximize follows the window: while it is maximized it draws two offset squares and is named Restore, and pressing it restores the window. Minimize and maximize ask the platform through [`telar::window`]; on a surface without a top-level window they do nothing, so a backend that cannot honor them turns them off. The group holds every stroke started on it, so a bar that [moves the window](telar::StyledContainer::moves_window) never takes a press on a button for a move.
#[props(former(minimize = minimize_button, maximize = maximize_button, glyph = "the theme decides it", hover = "the theme decides it", hover_glyph = "the theme decides it", close_hover = "the theme decides it", close_hover_glyph = "the theme decides it", min_size = "write `size:`", style = "the theme decides it"))]
pub struct Props {
    /// Draw the button that minimizes the window. On by default; a surface with no top-level window to minimize, such as a layer-shell panel, turns it off rather than drawing a control that does nothing.
    pub minimize_button: bool = true,
    /// Draw the button that maximizes the window, which is drawn and named as restoring it while the window is maximized. On by default.
    pub maximize_button: bool = true,
    /// How large the buttons are drawn, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// What the close button does. The default closes the window, and with it a single-window app.
    #[props(default = Handler::from(telar::window::close))]
    pub on_close: Handler,
}

let size = props.size;
let maximized = || telar::window::use_maximized();
let maximize_mark = IconContent::drawn(Children::one(move || {
    mark(
        MarkProps::props()
            .name(Reactive::of(move || match maximized() {
                true => Mark::Restore,
                false => Mark::Maximize,
            }))
            .size(size)
            .build(),
    )
}));
let maximize_name = move || {
    strings::text(match maximized() {
        true => strings::RESTORE,
        false => strings::MAXIMIZE,
    })
};

[view]
row align:center role:group a11y_label:(strings::text(strings::WINDOW)) holds_stroke
    if props.minimize_button
        button variant:ghost tone:ink size:size icon:Mark::Minimize label:(strings::text(strings::MINIMIZE)) on_press:(|_| telar::window::minimize())
    if props.maximize_button
        button variant:ghost tone:ink size:size icon:maximize_mark.clone() label:(maximize_name()) on_press:(|_| telar::window::toggle_maximize())
    button variant:ghost tone:ink size:size icon:Mark::Close label:(strings::text(strings::CLOSE)) on_press:({ let close = props.on_close.clone(); move |_| close.run() })
