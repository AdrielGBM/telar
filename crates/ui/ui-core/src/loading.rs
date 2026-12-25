//! What is still loading, drawn as the theme decides: a box filled as a placeholder ([`StyledContainer::skeleton`](crate::StyledContainer::skeleton)) and a text that shimmers ([`Text::shimmer`](crate::Text::shimmer)), both moving at the theme's [`loading_motion`](theme_core::ThemeTokens::loading_motion) and pace, every one on a surface in step, and held still while the person asked for less motion.

use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::Duration;

use geometry_core::{Color, Point, Rect};
use i18n_core::Direction;
use layout_core::NodeId;
use motion_core::FrameClock;
use reactive_core::{Memo, ReadSignal, memo};
use renderer_core::{Gradient, Paint, RectStyle, TextStyle};
use theme_core::{LoadingMotion, use_theme_tokens};

/// How much of the box's width a shimmer's band takes, from one edge of its fade to the other.
const BAND_SHARE: f32 = 0.5;

/// How much of a text's own ink the middle of the band crossing it, or the height of its pulse, keeps: the glyphs lighten and come back.
const SHIMMER_INK: f32 = 0.4;

reactive_core::surface_local! {
    slot CLOCK: FrameClock = FrameClock::new();
    access with_clock, with_clock_ref;
    context LoadingClockContext;
}

/// The one clock every placeholder on the surface entered now moves by, so those that started loading at different moments pulse and shimmer in step. It runs while any of them reads it.
fn surface_time() -> ReadSignal<Duration> {
    with_clock_ref(FrameClock::read)
}

/// Whether loading may move here: not while the person asked for less motion and the application follows that, as every animation of the ticker does.
fn moves() -> bool {
    !(motion_core::follows_reduced_motion() && preferences_core::use_reduced_motion() == Some(true))
}

/// A box's or a text's reading of its surface's loading clock, taken only while it is drawn loading, the theme moves it and motion is not reduced, so a placeholder held still asks for no frames.
pub(crate) struct Loading {
    active: Rc<dyn Fn() -> bool>,
    time: Memo<Duration>,
}

impl Loading {
    pub(crate) fn new(active: impl Fn() -> bool + 'static) -> Self {
        let active: Rc<dyn Fn() -> bool> = Rc::new(active);
        let time = {
            let active = Rc::clone(&active);
            let clock = surface_time();
            memo(move || {
                let moving = active()
                    && moves()
                    && use_theme_tokens().loading_motion() != LoadingMotion::Still;
                match moving {
                    true => clock.get(),
                    false => clock.peek(),
                }
            })
        };
        Self { active, time }
    }

    pub(crate) fn active(&self) -> Rc<dyn Fn() -> bool> {
        Rc::clone(&self.active)
    }

    pub(crate) fn is_active(&self) -> bool {
        (self.active)()
    }

    /// Where one round of the motion stands, from 0 to 1, or `None` while it is held still.
    fn phase(&self, motion: LoadingMotion, period: Duration) -> Option<f32> {
        if motion == LoadingMotion::Still || !moves() || period.is_zero() {
            return None;
        }
        Some((self.time.get().as_secs_f32() / period.as_secs_f32()).fract())
    }

    /// `style` with its fill the theme's loading paint over `r` while the box is loading, and as it was otherwise.
    pub(crate) fn box_style(&self, style: RectStyle, r: Rect, node: NodeId) -> RectStyle {
        if !self.is_active() {
            return style;
        }
        let tokens = use_theme_tokens();
        let motion = tokens.loading_motion();
        let fill = tokens.loading_fill();
        let highlight = tokens.loading_highlight();
        let paint = match (motion, self.phase(motion, tokens.loading_period())) {
            (LoadingMotion::Pulse, Some(phase)) => Paint::Solid(fill.mix(highlight, swell(phase))),
            (LoadingMotion::Shimmer, Some(phase)) => band(
                r,
                fill,
                highlight,
                phase,
                crate::inherit::use_direction_at(node),
            ),
            _ => Paint::Solid(fill),
        };
        RectStyle {
            fill: Some(paint),
            ..style
        }
    }

    /// `style` while the text shimmers, moving as the theme moves a placeholder: its ink pulsing lighter and back, or a band of it lightened crossing `r`; as it was otherwise, or while the theme or less motion holds it still.
    pub(crate) fn text_style(&self, style: TextStyle, r: Rect, node: NodeId) -> TextStyle {
        if !self.is_active() {
            return style;
        }
        let tokens = use_theme_tokens();
        let motion = tokens.loading_motion();
        let ink = style.color;
        match (motion, self.phase(motion, tokens.loading_period())) {
            (LoadingMotion::Pulse, Some(phase)) => {
                style.with_color(ink.faded(1.0 - (1.0 - SHIMMER_INK) * swell(phase)))
            }
            (LoadingMotion::Shimmer, Some(phase)) => {
                let ink = ink.solid_color();
                style.with_color(band(
                    r,
                    ink,
                    ink.with_alpha(ink.a * SHIMMER_INK),
                    phase,
                    crate::inherit::use_direction_at(node),
                ))
            }
            _ => style,
        }
    }
}

/// How far a pulse has swollen toward its highlight at `phase`: none at the start and end of the round, all of it halfway.
fn swell(phase: f32) -> f32 {
    0.5 - 0.5 * (TAU * phase).cos()
}

/// A band of `highlight` over `base` across `r`, entering from the edge its text starts at and leaving past the other one over a round: before the band enters and after it leaves, all of `r` is `base`.
fn band(r: Rect, base: Color, highlight: Color, phase: f32, direction: Direction) -> Paint {
    let width = (r.width * BAND_SHARE).max(1.0);
    let lead = phase * (r.width + width) - width;
    let start = match direction {
        Direction::Ltr => r.x + lead,
        Direction::Rtl => r.x + r.width - lead - width,
    };
    let (from, to) = match direction {
        Direction::Ltr => (start, start + width),
        Direction::Rtl => (start + width, start),
    };
    let y = r.y + r.height * 0.5;
    Paint::Gradient(Gradient::linear(
        Point::new(from, y),
        Point::new(to, y),
        &[(0.0, base), (0.5, highlight), (1.0, base)],
    ))
}

#[cfg(test)]
#[path = "loading.test.rs"]
mod tests;
