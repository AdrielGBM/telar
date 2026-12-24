//! The pages of the Motion area.

use crate::core::contents::{Page, concepts};

pub const TRANSITIONS: Page = Page {
    intro: "transition(…) on an animatable property makes a change of its value ease over time instead of snapping to it, over a duration and an easing or along a spring.",
    concepts: concepts![
        motion/transitions/color_change(ColorChangeProps) "A color that eases" =>
            "transition(fill 250ms ease_out) eases the fill to each new value; transition(fill spring(170, 16)) runs it along a spring of that stiffness and damping instead of a fixed duration.";
        motion/transitions/fading(FadingProps) "Opacity" =>
            "The same works on opacity: the box fades whenever the signal it reads changes. Fill, stroke, color, opacity, the transforms and font variations animate.";
        motion/transitions/steps(StepsProps) "Steps" =>
            "steps(6, jump_end) moves in six flat plateaus instead of along a curve, as a mechanical counter does; jump_start, jump_none and jump_both place the jumps elsewhere.";
    ],
};

pub const SPRINGS: Page = Page {
    intro: "Beyond transitions, the motion kernel drives values from Rust: springs that keep their velocity when retargeted, keyframes that loop or play once, and timelines sampled by any progress.",
    concepts: concepts![
        motion/springs/spring_retarget(SpringRetargetProps) "A spring, retargeted" =>
            "Animated::new(1.0, spring(170.0, 12.0)) is a signal-backed value: retarget sends it toward a new value from wherever it is, keeping its velocity, and scale:$scale reads it.";
        motion/springs/staggered_keyframes(StaggeredKeyframesProps) "Staggered keyframes" =>
            "Six Keyframes loops, each held a little longer before it starts and played back and forth with Repeat::PingPong, drawn in a canvas.";
        motion/springs/one_shot(OneShotProps) "Playing once" =>
            "Keyframes started with Repeat::Once play to their end and stop; restart plays the same handle again from the start.";
        motion/springs/sampled_timeline(SampledTimelineProps) "A timeline sampled by progress" =>
            "Timeline::builder(a).then(b, …).build() is a curve of values; sample(p) reads it at any progress from 0 to 1, here a slider's rather than a clock's.";
    ],
};

pub const FRAME_CLOCK: Page = Page {
    intro: "A reactive elapsed time for motion that is a function of time rather than a move toward a target. It advances only while something reads it, so a screen that stops reading asks for no frames, and it freezes under reduced motion.",
    concepts: concepts![
        motion/frame_clock/idle_sway(IdleSwayProps) "A sway that runs only while it is read" =>
            "frame_time_signal_while(f) reads the clock only while f() is true and otherwise holds its last reading, so Stop keeps the sway where it is and Start continues from there. One frame adds at most 100 ms, so a stall does not jump it.";
        motion/frame_clock/still_loading(StillLoadingProps) "What is still loading" =>
            "loading:$busy draws a box as a placeholder of the size its content gives it, in the theme's loading_fill and moving as its loading_motion says, a pulse by default; what it holds is neither drawn, pressed nor read until busy is false. shimmer:$busy sends a band across a text instead. Both rest while less motion is asked for. The region they stand in says once that it is loading, as a role:status.";
    ],
};

pub const SCROLL_TIMELINES: Page = Page {
    intro: "How far a box has traveled through the view of the scroll it sits in, as a progress from 0 to 1 that a timeline samples. Worked out from telar's own layout and the scroll's offset, so every target plays it the same.",
    concepts: concepts![
        motion/scroll_timelines/scene(SceneProps) "A scene on a track" =>
            "track_view_progress:p view_range:contain writes how far the tall column has passed through the view; the sticky stage samples a timeline with it as the track goes by.";
        motion/scroll_timelines/entry(EntryProps) "Fading in on arrival" =>
            "view_range:entry runs from the moment the box's top enters the view until it is all in, so opacity:$p fades it in as it arrives; cover and exit are the other ranges.";
    ],
};

pub const REDUCED_MOTION: Page = Page {
    intro: "Less motion is the system's to say until the person says otherwise in the app. An override wins over the system while it is set, holds through every change the system reports, and is kept between runs; clearing it hands the choice back.",
    concepts: concepts![
        motion/reduced_motion/motion_in_effect(MotionInEffectProps) "What the app runs with" =>
            "use_system_reduced_motion reads what the system reported, use_reduced_motion_override the app's own choice, and use_reduced_motion the value in effect. set_reduced_motion_override(Some(true)) asks for less motion, None follows the system again; the choice is kept in the target's preference store.";
        motion/reduced_motion/animations_follow(AnimationsFollowProps) "Every animation follows it" =>
            "With less motion in effect the bar jumps straight to its end and the spinner rests, while scroll momentum keeps moving. An app that tones its motion down itself calls motion::follow_reduced_motion(false).";
    ],
};
