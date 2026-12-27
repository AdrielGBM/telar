[logic]
use crate::chrome::window_frame::window_edges::window_edges;
use crate::layout::resizable::resize_handle::{ResizeCorner, ResizeEdge, SizeEdit};
use crate::shared;
use telar::{Binding, ControlSize, Direction, Handler, Rect, RectStyle, Size, peek_direction};

/// The smallest a frame will ask to become. A window dragged to nothing is a window the user cannot get hold of again, its own handles gone with it.
pub const MIN_FRAME_SIZE: (f32, f32) = (180.0, 120.0);

/// A titled, closable window frame round what it holds, for a surface drawn without the window system's decorations: a title strip over the body, with the window's controls at the strip's end. A window is resized by the window system from the frame's edges and corners; a surface the application sizes itself, from handles on the body's inline-end and bottom edges and the corner they meet at.
///
/// The card is the theme's `surface`, square as a window system draws a window, and the strip its `surface_alt`; `style` and `bar_style` amend them, a floating panel rounding its card. The title and the controls are drawn in the ink of the strip.
#[props(former(close = on_close, body = children, resize = surface_size))]
pub struct Props {
    /// What the title strip says.
    #[props(into)]
    pub title: Reactive<String>,
    /// Drawn before the title: an application icon, a back arrow, a status dot. Nothing by default.
    #[props(default)]
    pub leading: Children,
    /// What the frame holds, under the title strip.
    #[props(default)]
    pub children: Children,
    /// How large the chrome is drawn: the strip's padding and title, the window controls, the inset round the body, as [`ControlSize`] works them out. The body and `leading` are sized where they are written.
    #[props(default)]
    pub size: ControlSize,
    /// Draw the button that minimizes the window. Off by default: a layer-shell panel has no top-level window to minimize, and a backend whose platform can honor it turns it on.
    pub minimize_button: bool = false,
    /// Draw the button that maximizes or restores the window, and let a double-click on a strip that moves the window do the same. Off by default, as `minimize_button` is.
    pub maximize_button: bool = false,
    /// Make the frame the window's own: a drag from the strip's empty space moves the window, a double-click there maximizes or restores it where `maximize_button` is on, and the window system resizes it from handles along the frame's edges and corners. Off by default, for a frame drawn inside a surface that is not a window of its own.
    pub moves_window: bool = false,
    /// What the close button does. The default closes the window, and with it a single-window app.
    #[props(default = Handler::from(telar::window::close))]
    pub on_close: Handler,
    /// The size the surface should take, in logical pixels, for a surface the window system does not resize, such as a layer-shell panel: handing it lays [`resize_handle`](crate::resize_handle)s on the inline-end and bottom edges of the body, sharing the corner they meet at, whose drags write into it the card's size when the drag took hold grown by how far the pointer traveled, never below [`MIN_FRAME_SIZE`], and whose Escape puts it back. A backend that can renegotiate a surface's size follows it; without it no handle is laid, rather than one laid and inert. Cannot be set with `moves_window`, whose window the window system resizes.
    #[props(some, into, default, excludes(moves_window))]
    pub surface_size: Option<Binding<Size>>,
    /// The inset round the body, in logical pixels. `None` (the default) is [`metrics::gap_lg`](crate::metrics::gap_lg) at the frame's size; an application window whose content owns the whole area under the strip passes 0.
    #[props(some, default)]
    pub body_pad: Option<f32>,
    /// Amends the paint of the card, the frame's **principal surface**: its fill, its corners, its frame. See [`telar::amend_surface`].
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// Amends the paint of the title strip.
    #[props(some, default)]
    pub bar_style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

let size = props.size;
let body_pad = props.body_pad.unwrap_or_else(|| shared::gap_lg(size));
let maximizes = (props.moves_window && props.maximize_button)
    .then(|| Handler::from(telar::window::toggle_maximize));
let card_rect = signal(Rect::default());
let card_size = move || {
    let card = card_rect.get();
    Size::new(card.width, card.height)
};
let grip = props
    .surface_size
    .clone()
    .map(|surface| SizeEdit::new(surface, |surface: &mut Size, size| *surface = size));
let least = Size::new(MIN_FRAME_SIZE.0, MIN_FRAME_SIZE.1);
let corner = ResizeCorner::new();
let card = props.style.clone();
// What the card is rounded by is what its own paint says, so the handles follow a floating panel's corners.
let rounded = move || {
    let painted = card.as_ref().map_or_else(RectStyle::default, |amend| {
        amend.run(RectStyle::default(), card_rect.get())
    });
    match peek_direction() {
        Direction::Ltr => painted.radius.bottom_right,
        Direction::Rtl => painted.radius.bottom_left,
    }
};
let edges = Children::one(window_edges);

[view]
col width:100% height:100% fill:(shared::surface()) surface:props.style track_rect:card_rect
    row align:center justify:between width:100% pad_start:(shared::gap_lg(size)) pad_end:(shared::gap_md(size)) pad_y:(shared::gap_md(size))
            fill:(shared::surface_alt()) surface:props.bar_style moves_window:(props.moves_window) on_double_press:maximizes
        row align:center gap:(shared::gap_md(size)) font_size:(size.text_scale())em
            children props.leading
            text "{$props.title}"
        window_controls minimize_button:props.minimize_button maximize_button:props.maximize_button size:size on_close:props.on_close
    // A flex item does not shrink below its content unless told to, and a body sized to fill the window would push the card past the bottom of the surface.
    row grow:1 min_height:0 width:100%
        col grow:1 min_width:0 min_height:0
            col grow:1 min_height:0 width:100% align:center justify:center pad:body_pad
                children props.children
            if let Some(edits) = grip.clone()
                resize_handle edge:(ResizeEdge::Bottom) content_size:(Reactive::of(card_size)) edits:edits min:(least) corner:corner radius:(Reactive::of(rounded.clone()))
        if let Some(edits) = grip.clone()
            resize_handle edge:(ResizeEdge::End) content_size:(Reactive::of(card_size)) edits:edits min:(least) corner:corner radius:(Reactive::of(rounded.clone()))
    if props.moves_window
        children edges
