[logic]
use std::rc::Rc;

use crate::shared;
use crate::chrome::window_frame::window_edges::window_edges;
use crate::shared::resize::Latch;
use crate::shared::Mark;
use telar::{ControlSize, Cursor, Direction, Handler, Rect, Size, current_direction};

/// The smallest a frame will ask to become. A window dragged to nothing is a window the user cannot get hold of again, its own grip gone with it.
pub const MIN_FRAME_SIZE: (f32, f32) = (180.0, 120.0);

/// A titled, closable window frame round what it holds, for a surface drawn without the window system's decorations: a title strip over the body, with the window's controls at the strip's end. A window is resized by the window system from the frame's edges and corners; a surface the application sizes itself, from a grip in the bottom corner at the end of the line.
///
/// The card is the theme's `surface`, square as a window system draws a window, and the strip its `surface_alt`; `style` and `bar_style` amend them, a floating panel rounding its card. The title and the controls are drawn in the ink of the strip.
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
    /// How large the chrome is drawn: the strip's padding and title, the window controls, the inset round the body and the grip, as [`ControlSize`] works them out. The body and `leading` are sized where they are written.
    #[props(default)]
    pub size: ControlSize,
    /// Draw the button that minimizes the window. Off by default: a layer-shell panel has no top-level window to minimize, and a backend whose platform can honor it turns it on.
    pub minimize: bool = false,
    /// Draw the button that maximizes or restores the window, and let a double-click on a strip that moves the window do the same. Off by default, as `minimize` is.
    pub maximize: bool = false,
    /// Make the frame the window's own: a drag from the strip's empty space moves the window, a double-click there maximizes or restores it where `maximize` is on, and the window system resizes it from handles along the frame's edges and corners. Off by default, for a frame drawn inside a surface that is not a window of its own.
    pub moves_window: bool = false,
    /// What the close button does. The default closes the window, and with it a single-window app.
    #[props(default = Handler::from(telar::window::close))]
    pub on_close: Handler,
    /// Draws a grip in the bottom corner at the end of the line, for a surface the window system does not resize, such as a layer-shell panel, and is handed the size the surface should take, in logical pixels, on every move of it: the card's size when the drag took hold grown by how far the pointer traveled, never below [`MIN_FRAME_SIZE`]. A backend that can renegotiate a surface's size hands it; without it no grip is drawn, rather than one drawn and inert. Cannot be set with `moves_window`, whose window the window system resizes.
    #[props(some, default, excludes(moves_window))]
    pub on_resize: Option<Handler<fn(f32, f32)>>,
    /// The inset round the body, in logical pixels. `None` (the default) is [`metrics::gap_lg`](crate::metrics::gap_lg) at the frame's size; an application window whose content owns the whole area under the strip passes 0.
    #[props(some, default)]
    pub body_pad: Option<f32>,
    /// Amends the paint of the card, the frame's **principal surface**: its fill, its corners, its frame. See [`telar::SurfaceStyle`].
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// Amends the paint of the title strip.
    #[props(some, default)]
    pub bar_style: Option<SurfaceAmendment>,
}

let size = props.size;
let body_pad = props.body_pad.unwrap_or_else(|| shared::gap_lg(size));
let maximizes = (props.moves_window && props.maximize)
    .then(|| Handler::from(telar::window::toggle_maximize));
let card_rect = signal(Rect::default());
let grip_rect = signal(Rect::default());
let latch = Rc::new(Latch::default());
// Measured against the card's size when the drag took hold, since the card resizes under the gesture and the corner would otherwise drift from the pointer.
let grip_drag = props.on_resize.clone().map(|resize| {
    let latch = latch.clone();
    Handler::from(move |x: f32, y: f32| {
        let (grab, pointer) = latch.hold(grip_rect.get(), (x, y), || {
            let card = card_rect.get();
            Size::new(card.width, card.height)
        });
        let (dx, dy) = grab.travel(pointer);
        let grown = match current_direction() {
            Direction::Rtl => -dx,
            _ => dx,
        };
        resize.run(
            (grab.from.width + grown).max(MIN_FRAME_SIZE.0),
            (grab.from.height + dy).max(MIN_FRAME_SIZE.1),
        );
    })
});
let release = move |_: f32, _: f32| {
    latch.release();
};
let grip_cursor = || match current_direction() {
    Direction::Rtl => Cursor::NeswResize,
    _ => Cursor::NwseResize,
};
let edges = Children::one(window_edges);

[view]
col width:100% height:100% fill:(shared::surface()) surface:props.style track_rect:card_rect
    row align:center justify:between width:100% pad_start:(shared::gap_lg(size)) pad_end:(shared::gap_md(size)) pad_y:(shared::gap_md(size))
            fill:(shared::surface_alt()) surface:props.bar_style moves_window:(props.moves_window) on_double_press:maximizes
        row align:center gap:(shared::gap_md(size)) font_size:(size.text_scale())em
            children props.leading
            text "{$props.title}"
        window_controls minimize:props.minimize maximize:props.maximize size:size on_close:props.on_close
    // A flex item does not shrink below its content unless told to, and a body sized to fill the window would push the grip off the bottom of the surface.
    col grow:1 min_height:0 width:100% align:center justify:center pad:body_pad
        children props.children
    if let Some(drag) = grip_drag.clone()
        row width:100% shrink:0 justify:end pad_x:(shared::gap_sm(size)) pad_bottom:(shared::gap_sm(size))
            box color:(shared::muted()) cursor:(grip_cursor()) track_rect:grip_rect on_drag:drag on_drag_end:release.clone()
                glyph shape:Mark::Grip size:size
    if props.moves_window
        children edges
