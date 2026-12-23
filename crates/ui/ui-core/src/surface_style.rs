//! [`SurfaceStyle`]: the per-instance amendment a component accepts for its principal surface, and [`amend_surface`] to apply it.

use std::rc::Rc;

use geometry_core::Rect;
use renderer_core::RectStyle;

/// An amendment to the paint a component worked out for its **principal surface** — the one a caller means when they point at the control: a button's box, a menu's panel, a tooltip's bubble.
///
/// It takes the finished [`RectStyle`] and hands back another, rather than being a `radius` or a `fill` prop, and that is the whole point. A component resolves its surface *per state* — hovered, pressed, bordered, themed — so a prop naming one property would have to be threaded through every one of those branches and would still only cover the property it named. Amending the result composes with the states instead of competing with them: `|s, _| s.with_radius(BorderRadius::all(2.0))` re-rounds the hovered style too, and nothing about the component's own logic has to know it happened.
///
/// It is handed the [`Rect`] the surface is drawn in as well, so what is placed by the box's size, a gradient's ends above all, is placed by the surface's: `|s, r| s.with_fill(Gradient::linear(Point::new(r.x, r.y), Point::new(r.x, r.y + r.height), &stops))`.
///
/// This is the per-instance half of styling. The other two halves already exist and are not this: **theme tokens** for what a whole application should agree on (how round anything is), and **props** for what changes the shape rather than the paint (whether a menu wears a field's border). Reaching for this to say something every menu should say is how a design system comes apart one call site at a time.
///
/// A component crate accepts `@class` the way the catalog does: a prop `#[props(some, default)] pub style: Option<SurfaceAmendment>` (spelled with the `Option` so the setter takes the amendment itself, which is what `@class` hands it), and its finished style for that surface run through [`amend_surface`] in every state, after its own paint, with the rect its style closure is handed.
pub type SurfaceStyle = Option<SurfaceAmendment>;

/// One amendment: what a `style` prop holds when the caller gave one. See [`SurfaceStyle`].
pub type SurfaceAmendment = Rc<dyn Fn(RectStyle, Rect) -> RectStyle>;

/// Applies a caller's amendment, if there is one, to the paint of a surface drawn in `rect`.
pub fn amend_surface(style: RectStyle, rect: Rect, over: &SurfaceStyle) -> RectStyle {
    match over {
        Some(f) => f(style, rect),
        None => style,
    }
}
