//! How the catalog's surfaces come and go: each a [`Transition`] timed and sized by the theme's motion tokens, so a theme retimes every component at once and no component keeps a duration of its own.

use std::rc::Rc;
use std::time::Duration;

use telar::motion::{Easing, Tween, tween};
use telar::{Side, ThemeTokens, Transition, untrack, use_theme_tokens};

/// The tokens as they are when the box is built: a transition is fixed for the box's life, so reading them subscribes nothing.
fn tokens() -> Rc<dyn ThemeTokens> {
    untrack(use_theme_tokens)
}

fn eased(duration: Duration) -> Tween {
    tween(duration, Easing::EaseOut)
}

/// A panel set beside what opened it, a menu, a list or a tip, which travels a little out of it as it fades in and back into it as it fades out.
pub(crate) fn emerging() -> Transition {
    let tokens = tokens();
    Transition::emerge(tokens.motion_shift(), eased(tokens.motion_short()))
}

/// A card in the middle of the window, which grows a little as it fades in and shrinks back as it fades out.
pub(crate) fn zooming() -> Transition {
    let tokens = tokens();
    Transition::zoom(tokens.motion_zoom(), eased(tokens.motion_medium()))
}

/// A panel pinned to `side` of the window, a drawer or a sheet a popover opens on, which crosses in from it and back out over it.
pub(crate) fn crossing(side: Side) -> Transition {
    Transition::cross(side, eased(tokens().motion_long()))
}

/// A note stacked at `side` of the window, which crosses in from it and fades out where it stands.
pub(crate) fn posted(side: Side) -> Transition {
    Transition::cross(side, eased(tokens().motion_medium())).leaves_fading()
}

/// A body under a header, which opens its height and shuts it again.
pub(crate) fn collapsing() -> Transition {
    Transition::collapse(unfolding())
}

/// The pace a body opens and shuts at, which the rows a windowed list gains or loses together, a tree's branch opened or shut, keep too.
pub(crate) fn unfolding() -> Tween {
    eased(tokens().motion_medium())
}

/// A mark or a panel moving to stand by what the pointer or the keys reached: a navigation menu's indicator, its panel's frame and what slides into it.
pub(crate) fn following() -> Tween {
    eased(tokens().motion_medium())
}

/// A panel moved by a swipe or a key, which settles at the place it rests: a drawer at a snap point.
pub(crate) fn settling() -> Tween {
    eased(tokens().motion_long())
}
