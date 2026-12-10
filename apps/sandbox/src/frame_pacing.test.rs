//! Does a click alone keep frames coming? A navigation starts a `NavTransition::Fade`, and the loop must keep scheduling frames for as long as it is unsettled — without the user moving the mouse to generate events. Driven through the same `EventHandler` seam winit uses, so a regression here is a regression on the desktop.
//!
//! Asserted as a contract, not as a frame count: the invariant is "the loop asks to be woken exactly while something is animating". The window's time passes a frame at a time, as a headless run lets it, so what a frame costs on the machine running it changes nothing.

use std::time::Duration;

use platform_core::{Delivery, Event, EventHandler, PointerButton, PointerSource, Window};
use platform_headless::HeadlessWindow;
#[path = "nav.test.rs"]
mod nav;

use telar::{AppPathsProvider, LocalApp, NoPaths, build_surface_handler};

/// One loop iteration that delivers an event, returning the pace the handler asks to be woken at.
fn feed(
    handler: &mut Box<dyn EventHandler<HeadlessWindow>>,
    window: &HeadlessWindow,
    event: Event,
) -> Option<Duration> {
    handler.new_events();
    handler.on_event(event, window.now(), window);
    wait(handler, window)
}

/// The time a frame lets pass, the 60fps budget the handler paces frames by.
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);

/// Longer than any frame the loop asks for while something animates: a wait this long is a timer's, such as a scroll bar fading at rest.
const SLOWER_THAN_A_FRAME: Duration = Duration::from_millis(100);

/// One loop iteration that renders, returning the pace the handler asks to be woken at. `None` means "nothing to do, sleep until real input" — which while an animation runs is the symptom of a stalled transition.
fn frame(
    handler: &mut Box<dyn EventHandler<HeadlessWindow>>,
    window: &HeadlessWindow,
) -> Option<Duration> {
    handler.new_events();
    window.clock().advance(FRAME);
    handler.on_redraw(window);
    wait(handler, window)
}

/// How long from the window's time the handler asks to be woken, closing the loop iteration.
fn wait(
    handler: &mut Box<dyn EventHandler<HeadlessWindow>>,
    window: &HeadlessWindow,
) -> Option<Duration> {
    handler
        .about_to_wait()
        .map(|deadline| deadline.saturating_duration_since(window.now()))
}

fn press(x: f64, y: f64) -> Event {
    Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    }
}

fn release(x: f64, y: f64) -> Event {
    Event::PointerReleased {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    }
}

#[test]
fn a_nav_click_keeps_the_loop_scheduling_frames_until_the_fade_settles() {
    let (w, h) = (1200u32, 900u32);
    // The `app!` setup closure normally does this before the tree mounts.
    telar::set_theme(sandbox::core::theme::SandboxTheme::modern());
    let window = HeadlessWindow::new(w, h);
    let mut handler: Box<dyn EventHandler<HeadlessWindow>> = build_surface_handler(
        LocalApp(sandbox::core::app::SandboxRoot),
        std::sync::Arc::new(NoPaths) as std::sync::Arc<dyn AppPathsProvider>,
        "telar-sandbox-pacing-test",
        telar::AppConfig::default(),
        telar::SurfaceConventions::default(),
    );

    handler.new_events();
    assert!(handler.on_resume(&window), "headless renderer init failed");
    handler.about_to_wait();
    feed(
        &mut handler,
        &window,
        Event::WindowResized {
            width: w,
            height: h,
        },
    );
    frame(&mut handler, &window);
    frame(&mut handler, &window);

    // The press only arms the row; it is chosen on release, which is where the navigation (and its fade) starts.
    let (x, y) = {
        // A tree laid out outside the handler has no surface of its own, so it is told the window's size as the handler's surface was.
        telar::set_surface_size(telar::Size::new(w as f32, h as f32));
        let mut tree = telar::ComponentList::new(telar::WindowRoot::new(telar::App::root(
            &sandbox::core::app::SandboxRoot,
        )));
        tree.on_event(&Event::WindowResized {
            width: w,
            height: h,
        });
        nav::section_center(&tree, "Boxes and borders")
    };
    feed(&mut handler, &window, press(x, y));
    let after_release = feed(&mut handler, &window, release(x, y));
    assert!(
        telar::motion::has_active(),
        "the click did not start the page transition"
    );
    assert!(
        after_release.is_some(),
        "a click that started a transition left the loop with nothing to wake up for: the fade would only \
         advance when some unrelated event arrived"
    );

    // Drive frames with NO further input, as the runner's own timer wake does. While the fade is unsettled the handler must keep asking for the next frame; once it settles it must stop, so the loop sleeps until input or a timer.
    for i in 0..60 {
        let pace = frame(&mut handler, &window);
        if telar::motion::has_active() {
            assert!(
                pace.is_some(),
                "frame {i}: the fade is still running but the loop was told it could sleep"
            );
        } else {
            assert!(
                pace.is_none_or(|wait| wait > SLOWER_THAN_A_FRAME),
                "frame {i}: nothing is animating, yet the loop keeps scheduling frames ({pace:?})"
            );
            return;
        }
    }
    panic!("the transition never settled — the loop would keep spinning");
}
