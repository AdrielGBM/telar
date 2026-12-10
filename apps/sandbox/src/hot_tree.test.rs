//! The split-runtime regression test: with the app loaded as a real dylib (host and app linking separate reactive/layout/motion copies), does a click alone keep re-composing frames?
//!
//! This is the condition no in-process test can reproduce, and the one that made an entrance transition sit at opacity 0 — a black page — until the user moved the mouse. It needs a dylib built the way `cargo telar dev` builds one, so it is `#[ignore]`d by default. To run it:
//!
//! ```text
//! cargo build -p sandbox --features telar/hot-reload --lib
//! cargo test -p sandbox --features dev --test hot_tree -- --ignored
//! ```

#![cfg(feature = "dev")]

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use platform_core::{Delivery, Event, EventHandler, PointerButton, PointerSource, Window};
use platform_headless::HeadlessWindow;
// `AppRuntime` and not `App`: `mount` is a runtime concern, and what this drives is a tree that lives in a dylib.
#[path = "nav.test.rs"]
mod nav;

use telar::{AppPathsProvider, AppRuntime, NoPaths, build_surface_handler};

/// The time a frame lets pass, the 60fps budget the handler paces frames by.
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);

fn load(path: &std::path::Path) -> telar::hot::HotApp {
    // SAFETY: the library is this package built as the module docs describe, from this checkout.
    unsafe { telar::hot::load_hot_app(path) }.unwrap_or_else(|why| {
        panic!("{why}\nA dylib built without `telar/hot-reload` exports no guest contract: rebuild it as the module docs describe.")
    })
}

fn dylib_path() -> PathBuf {
    let name = if cfg!(target_os = "windows") {
        "sandbox.dll"
    } else if cfg!(target_os = "macos") {
        "libsandbox.dylib"
    } else {
        "libsandbox.so"
    };
    // CARGO_MANIFEST_DIR is apps/sandbox; the workspace target dir is two levels up.
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug")
        .join(name)
}

/// The reload ownership order: the tree the dylib allocated has to be released *into that dylib* while it is still mapped, which is why the runner nulls its tree before it replaces the app. Getting it backwards frees dylib memory through the `tree_release` entry of an unmapped library — a segfault, not a test failure, so this is a crash guard.
#[test]
#[ignore = "needs a hot-reload dylib built first; see the module docs"]
fn the_dylib_tree_composes_and_is_released_before_its_library() {
    let path = dylib_path();
    assert!(path.exists(), "no dylib at {}", path.display());
    let mut app = load(&path);
    let mut tree = app.mount();
    tree.on_event(&Event::WindowResized {
        width: 1200,
        height: 900,
    });
    assert!(
        !tree.frame().is_empty(),
        "the dylib's tree composed no draw commands"
    );
    assert!(
        tree.generation() > 0,
        "the dylib tree has to compose at least one frame: {}",
        tree.generation()
    );
    // The runner's order, and the reason `HotTreeHandle` exists at all.
    drop(tree);
    drop(app);
}

#[test]
#[ignore = "needs a hot-reload dylib built first; see the module docs"]
fn a_click_keeps_recomposing_frames_with_the_app_in_a_dylib() {
    let path = dylib_path();
    assert!(
        path.exists(),
        "no dylib at {}: build it as the module docs describe",
        path.display()
    );
    let app = load(&path);
    let (w, h) = (1200u32, 900u32);
    let window = HeadlessWindow::new(w, h);
    let mut handler: Box<dyn EventHandler<HeadlessWindow>> = build_surface_handler(
        app,
        std::sync::Arc::new(NoPaths) as std::sync::Arc<dyn AppPathsProvider>,
        "telar-sandbox-hot-tree-test",
        telar::AppConfig::default(),
        telar::SurfaceConventions::default(),
    );
    handler.new_events();
    assert!(handler.on_resume(&window), "headless renderer init failed");
    handler.about_to_wait();
    handler.new_events();
    handler.on_event(
        Event::WindowResized {
            width: w,
            height: h,
        },
        window.now(),
        &window,
    );
    handler.about_to_wait();
    handler.new_events();
    handler.on_redraw(&window);
    handler.about_to_wait();

    let (x, y) = {
        // The theme and the surface's size the dylib was given live in its own runtime copy, so the host's copy laying out this tree needs its own.
        telar::set_theme(sandbox::core::theme::SandboxTheme::modern());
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
    for event in [
        Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        },
        Event::PointerReleased {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        },
    ] {
        handler.new_events();
        handler.on_event(event, window.now(), &window);
        handler.about_to_wait();
    }

    // Frames with no input at all: the transition must keep producing *different* pixels. Frozen pixels are the bug — the host re-sending the commands composed for the animation's first value.
    let mut distinct = 0;
    let mut previous: Option<Vec<u8>> = None;
    for _ in 0..12 {
        handler.new_events();
        window.clock().advance(FRAME);
        handler.on_redraw(&window);
        let paced = handler.about_to_wait();
        if let Some(pixels) = handler.last_frame_rgba() {
            if previous.as_ref() != Some(&pixels) {
                distinct += 1;
            }
            previous = Some(pixels);
        }
        if paced.is_none() {
            break;
        }
    }
    assert!(
        distinct >= 2,
        "only {distinct} distinct frame(s) after the click with no further input: the app's tree is not \
         re-composing on its own"
    );
}

/// The host draws UI of its own — the devtools overlay — with its own reactive and motion copies, which nothing inside the dylib reaches: the hot-reloaded app's runtime has to drive the host's motion, tasks and timers as well as the dylib's.
#[test]
#[ignore = "needs a hot-reload dylib built first; see the module docs"]
fn the_host_runtime_is_driven_alongside_the_dylibs() {
    let path = dylib_path();
    assert!(path.exists(), "no dylib at {}", path.display());
    let app = load(&path);

    let fired = Rc::new(Cell::new(false));
    let firing = Rc::clone(&fired);
    let _timer = telar::run_after(Duration::ZERO, move || firing.set(true));
    assert_eq!(app.next_timer_due(), Some(telar::clock_now()));
    app.fire_timers();
    assert!(fired.get(), "the host's timer fired");

    let delivered = Rc::new(Cell::new(None));
    let delivering = Rc::clone(&delivered);
    let _task = telar::spawn_task(|| 7, move |value| delivering.set(Some(value)));
    for _ in 0..500 {
        app.drain_tasks();
        if delivered.get().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(delivered.get(), Some(7), "the host's task delivered");

    let fade = telar::motion::Animated::new(
        0.0f32,
        telar::motion::tween(Duration::from_millis(100), telar::motion::Easing::Linear),
    );
    fade.retarget(1.0);
    assert!(app.motion_has_active(), "the host's animation is in flight");
    app.motion_tick();
    app.advance_clock_to(telar::clock_now() + Duration::from_millis(50));
    app.motion_tick();
    assert!(fade.get() > 0.0, "the host's animation was ticked");
}
