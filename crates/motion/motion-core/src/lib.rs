//! The rsx motion engine: signal-backed values that chase a target over time, driven by a central frame ticker. An [`Animated<T>`] wraps a reactive signal whose value is interpolated toward `target` by a [`Curve`] (a [`Tween`] or a [`Spring`]); [`tick`] advances every registered animation once per frame. Colors interpolate in Oklch (see [`Lerp`]) as a deliberate perceptual choice.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod animated;
mod curve;
mod easing;
mod frame_clock;
mod keyframes;
mod lerp;
mod ticker;

pub use animated::Animated;
pub use curve::{Curve, Spring, Tween, spring, tween};
pub use easing::{Easing, StepPosition};
pub use frame_clock::{FrameClock, MAX_FRAME_STEP, frame_time_signal, frame_time_signal_while};
pub use keyframes::{Keyframes, KeyframesBuilder, Repeat, Timeline, TimelineBuilder};
pub use lerp::Lerp;
pub use ticker::{
    Continuous, Tickable, follow_reduced_motion, follows_reduced_motion, has_active,
    has_continuous, hold_endless, next_id, plays_instantly, register, reset, scale, set_scale,
    tick,
};
