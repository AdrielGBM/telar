use telar::motion::{Animated, plays_instantly};
use telar::{
    GestureVelocity, NodeId, OwnerCell, RwSignal, drag_start, layout_signal, pointer_position,
    untrack, use_theme_tokens,
};

use crate::shared;

/// What the stroke in progress is to the notice.
enum Grip {
    Idle,
    /// The stroke went up or down rather than across.
    Passed,
    Held(Stroke),
}

struct Stroke {
    /// How far across the notice stood as the stroke took hold of it, less how far the pointer had traveled by then.
    from: f32,
    last: f32,
    velocity: GestureVelocity,
}

/// How a notice is swiped away, to either side: it follows the stroke across the surface, fading with the way it has gone, and goes on over that side or comes back as it is let go.
#[derive(Clone, Copy)]
pub(crate) struct ToastSwipe {
    card: RwSignal<Option<NodeId>>,
    off: Animated<f32>,
    grip: OwnerCell<Grip>,
}

impl ToastSwipe {
    pub(crate) fn new(card: RwSignal<Option<NodeId>>) -> Self {
        Self {
            card,
            off: Animated::new(0.0, shared::motion::settling()),
            grip: OwnerCell::new(Grip::Idle),
        }
    }

    fn width(&self) -> f32 {
        self.card
            .get()
            .and_then(layout_signal)
            .map_or(0.0, |laid| laid.get().width)
    }

    /// How far across from its place the notice is drawn, read reactively.
    pub(crate) fn shift(&self) -> f32 {
        self.off.get()
    }

    /// How opaque the notice is drawn so far from its place, read reactively.
    pub(crate) fn opacity(&self) -> f32 {
        match self.width() {
            width if width > 0.0 => (1.0 - self.off.get().abs() / width).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    /// Follows the pointer of the drag in progress, read on the surface since the notice moves under it.
    pub(crate) fn drag(&self) {
        let (Some(start), Some(now)) = (drag_start(), pointer_position()) else {
            return;
        };
        let across = now.0 - start.at_surface.0;
        let down = now.1 - start.at_surface.1;
        let stood = untrack(|| self.off.get());
        let mut to = None;
        self.grip.update(|grip| {
            if matches!(*grip, Grip::Idle) {
                *grip = match across.abs() > down.abs() {
                    true => Grip::Held(Stroke {
                        from: stood - across,
                        last: across,
                        velocity: GestureVelocity::default(),
                    }),
                    false => Grip::Passed,
                };
            }
            if let Grip::Held(stroke) = grip {
                stroke.velocity.record(across - stroke.last);
                stroke.last = across;
                to = Some(stroke.from + across);
            }
        });
        if let Some(to) = to {
            self.off.jump(to);
        }
    }

    /// Answers whether letting go of the stroke swiped the notice away, which goes on over that side; otherwise it comes back to its place.
    pub(crate) fn let_go(&self) -> bool {
        let Grip::Held(mut stroke) = self.dropped() else {
            return false;
        };
        let speed = stroke.velocity.take();
        untrack(|| {
            let (off, width) = (untrack(|| self.off.get()), self.width());
            let theme = use_theme_tokens();
            let side = match speed.abs() >= theme.motion_swipe_speed() {
                true if speed * off > 0.0 => Some(off.signum()),
                true => None,
                false => (off.abs() > theme.motion_swipe_share() * width).then(|| off.signum()),
            };
            self.settle(side.map_or(0.0, |side| side * width));
            side.is_some()
        })
    }

    /// The stroke in progress, over now.
    fn dropped(&self) -> Grip {
        let mut held = Grip::Idle;
        self.grip.update(|grip| std::mem::swap(grip, &mut held));
        held
    }

    /// Gives up the stroke that held the notice, which comes back to its place.
    pub(crate) fn give_up(&self) {
        if let Grip::Held(_) = self.dropped() {
            self.settle(0.0);
        }
    }

    fn settle(&self, to: f32) {
        match plays_instantly() {
            true => self.off.jump(to),
            false => self.off.retarget(to),
        }
    }
}
