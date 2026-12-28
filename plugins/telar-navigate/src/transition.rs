//! How a page arrives and leaves: the transition a host plays between two routes.

use std::cell::Cell;
use std::time::Duration;

use telar::motion::{Animated, Easing, tween};
use telar::{OwnerId, RenderNode, batch, with_owner};

const TRANSITION_MS: u64 = 220;

/// How a [`nav_host`](crate::nav_host) animates the incoming page when navigation changes the page on screen, and how a [`tab_host`](crate::tab_host) animates the incoming tab when one is selected.
///
/// The animation is one-sided — it moves only the incoming page over the host background — so it never needs two pages laid out at once (which a flex container would stack, not overlap). The outgoing page is hidden immediately; the incoming one animates from an offset/transparent start to its resting identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, telar::PreviewArg)]
pub enum NavTransition {
    /// Instant swap (no animation). The default.
    #[default]
    None,
    /// The incoming page fades in (opacity 0 → 1).
    Fade,
    /// The incoming page slides in horizontally — from the right on a forward push, from the left on a back pop — to its resting position.
    SlideHorizontal,
}

impl NavTransition {
    /// Wraps the incoming page's render tree at `progress`. `forward` picks which side a slide enters from, and `width` is the host's laid-out width — the distance that slide travels.
    fn wrap(self, child: RenderNode, progress: f32, forward: bool, width: f32) -> RenderNode {
        let p = progress.clamp(0.0, 1.0);
        match self {
            NavTransition::None => child,
            NavTransition::Fade => RenderNode::layer(p, [child]),
            NavTransition::SlideHorizontal => {
                let dir = if forward { 1.0 } else { -1.0 };
                let dx = dir * width * (1.0 - p);
                RenderNode::translate(dx, 0.0, [child])
            }
        }
    }
}

/// The entrance a host plays on what it shows: one animation for the host's life, started over by each arrival, so nothing an arrival makes belongs to whoever navigated.
pub(crate) struct Entrance {
    transition: NavTransition,
    /// `0 → 1`, or `None` when the transition is instant.
    progress: Option<Animated<f32>>,
    /// Whether the last arrival went forward, which side a slide enters from.
    forward: Cell<bool>,
}

impl Entrance {
    /// `transition` resting where it ends, its animation belonging to `owner`, the host's own.
    pub(crate) fn new(transition: NavTransition, owner: Option<OwnerId>) -> Self {
        let progress = (transition != NavTransition::None).then(|| {
            let curve = tween(Duration::from_millis(TRANSITION_MS), Easing::EaseOut);
            with_owner(owner, || Animated::new(1.0, curve))
        });
        Self {
            transition,
            progress,
            forward: Cell::new(true),
        }
    }

    pub(crate) fn play(&self, forward: bool) {
        self.forward.set(forward);
        if let Some(progress) = &self.progress {
            batch(|| {
                progress.jump(0.0);
                progress.retarget(1.0);
            });
        }
    }

    /// `child` as it arrives over `width`, subscribing the caller to each step, or as it is once the entrance has ended.
    pub(crate) fn wrap(&self, child: RenderNode, width: impl FnOnce() -> f32) -> RenderNode {
        match &self.progress {
            Some(progress) if !progress.is_settled() => {
                let forward = self.forward.get();
                self.transition
                    .wrap(child, progress.get(), forward, width())
            }
            _ => child,
        }
    }
}
