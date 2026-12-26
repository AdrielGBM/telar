//! What each preview costs: the layout nodes, the owners and the allocations of building it, and the allocations of one step of the wheel over it.
//!
//! `cargo test -p catalogue --features tooling --lib what_each_preview_costs -- --ignored --nocapture`, whose table taken before and after a change says what the change costs.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use telar::preview::Play;
use telar::testing::{center, live_node_count, live_owner_count, moved};
use telar::{Delivery, Event, Rect, ScrollDelta};

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: every call goes to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // `try_with`, since a thread going away still allocates once its locals are gone.
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// What `run` answers, and how many allocations it took.
fn counted<R>(run: impl FnOnce() -> R) -> (R, usize) {
    let before = ALLOCATIONS.with(Cell::get);
    let answer = run();
    (answer, ALLOCATIONS.with(Cell::get) - before)
}

fn wheel_step(over: Rect) -> Event {
    let (x, y) = center(over);
    Event::Scrolled {
        x,
        y,
        delta: ScrollDelta::Pixels { x: 0.0, y: -48.0 },
        delivery: Delivery::Direct,
    }
}

#[test]
#[ignore = "prints a table to compare by hand"]
fn what_each_preview_costs() {
    crate::theme::register_modes();
    telar::set_theme(crate::theme::AppTheme::light());
    println!("nodes\towners\tbuilt\tscrolled\tpreview");
    for entry in crate::__telar_app_previews() {
        let owners = live_owner_count();
        let (play, built) = counted(|| Play::mount(&entry));
        let play = play.unwrap_or_else(|error| panic!("`{}` does not mount: {error}", entry.id));
        let nodes = play.within(live_node_count);
        let owners = live_owner_count() - owners;
        let size = Play::DEFAULT_VIEWPORT;
        let view = Rect::new(0.0, 0.0, size.width, size.height);
        let (x, y) = center(view);
        play.canvas().dispatch_own(&moved(x, y));
        let step = wheel_step(view);
        // The first step also pays for what is set up once, such as the bars it shows.
        play.canvas().dispatch_own(&step);
        let (_, scrolled) = counted(|| {
            play.canvas().dispatch_own(&step);
            play.frame()
        });
        println!("{nodes}\t{owners}\t{built}\t{scrolled}\t{}", entry.id);
    }
}
