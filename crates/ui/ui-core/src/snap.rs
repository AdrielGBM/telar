//! Where something let go of comes to rest among the places it can rest at: a scroll at its snap points, a panel swiped toward its edge at its own.

use theme_core::use_theme_tokens;

use crate::Axis;

pub use renderer_core::SnapAlign;

/// Two places closer than this are one: nothing comes to rest at a place that moves nothing, and a throw goes on to a place further than this.
pub(crate) const SAME_PLACE: f32 = 0.5;

/// How a scroll comes to rest: along which axis, at which part of each item it holds, whether always or only near one, and how far a fling carries it. See [`LayoutScrollArea::snap`](crate::LayoutScrollArea::snap).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Snap {
    /// The axis the scroll comes to rest along.
    pub axis: Axis,
    /// Which part of each item comes to rest at the same part of the view.
    pub align: SnapAlign,
    /// Whether it always comes to rest at a point, or only when it stops near one.
    pub rest: SnapRest,
    /// Whether a fling carries it to the next point, or as far as its speed takes it.
    pub fling: SnapFling,
}

impl Snap {
    /// Coming to rest along `axis` with each item's `align` part at that part of the view, always at a point, a fling carrying it to the next one.
    pub fn new(axis: Axis, align: SnapAlign) -> Self {
        Self {
            axis,
            align,
            rest: SnapRest::Always,
            fling: SnapFling::One,
        }
    }

    /// Coming to rest at a point only when it would stop near one, and where it stops otherwise. See [`SnapRest::Near`].
    pub fn near(self) -> Self {
        Self {
            rest: SnapRest::Near,
            ..self
        }
    }

    /// A fling carrying it past as many points as its speed takes it. See [`SnapFling::Several`].
    pub fn several(self) -> Self {
        Self {
            fling: SnapFling::Several,
            ..self
        }
    }
}

/// Whether a scroll that snaps always comes to rest at a point.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SnapRest {
    /// Every gesture, key and change of layout leaves it at a point: a carousel, a picker, the screens of an introduction.
    #[default]
    Always,
    /// It comes to rest at a point only when it would stop within a third of the view of one, and where it stops otherwise: a feed whose items line up when they are near to.
    Near,
}

/// How far a fling carries a scroll that snaps.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SnapFling {
    /// To the next point the way it was going, however fast: one screen of an introduction at a time.
    #[default]
    One,
    /// As far as its speed takes it, at least to the next point, to the point nearest where it would have stopped: a long gallery.
    Several,
}

/// Where something let go of comes to rest among its places. See [`snap_landing`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Landing {
    /// Let go of fast enough to carry on: at the next place the way it was going, or `None` where there is none further that way.
    Thrown(Option<usize>),
    /// Let go of slower: at the place nearest where it was let go of.
    Dropped(usize),
}

/// Which of `places`, distances along one way in ascending order, something let go of at `at` while moving `velocity` px a second along that way comes to rest at; `None` where there are no places.
///
/// A release as fast as the theme's [`motion_swipe_speed`](theme_core::ThemeTokens::motion_swipe_speed) is a throw, carrying it on to the next place the way it was going however short the move, and a slower one drops it at the nearest. The one choice a scroll at its snap points and a panel swiped toward its edge make alike.
pub fn snap_landing(places: &[f32], at: f32, velocity: f32) -> Option<Landing> {
    if places.is_empty() {
        return None;
    }
    let fast = use_theme_tokens().motion_swipe_speed();
    if velocity >= fast {
        return Some(Landing::Thrown(
            places.iter().position(|&place| place > at + SAME_PLACE),
        ));
    }
    if velocity <= -fast {
        return Some(Landing::Thrown(
            places.iter().rposition(|&place| place < at - SAME_PLACE),
        ));
    }
    nearest(places, at).map(Landing::Dropped)
}

/// The index of the place in `places` nearest `at`, the first of two as near.
pub(crate) fn nearest(places: &[f32], at: f32) -> Option<usize> {
    places
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - at).abs().total_cmp(&(b.1 - at).abs()))
        .map(|(index, _)| index)
}

#[cfg(test)]
#[path = "snap.test.rs"]
mod tests;
