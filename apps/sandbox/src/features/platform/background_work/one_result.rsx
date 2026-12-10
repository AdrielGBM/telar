[logic]
use std::time::Duration;

// The sleep stands in for a query, a file read or a network round trip: plain `Send` work, with no signals.
fn slow_sum(n: u64) -> u64 {
    std::thread::sleep(Duration::from_millis(900));
    (1..=n).sum()
}

// A completion callback must own its signals, and `on_press` may run again, so it cannot hand its own captures away.
fn on_computed(total: RwSignal<String>, busy: RwSignal<bool>) -> impl FnOnce(u64) {
    move |sum| {
        total.set(sum.to_string());
        busy.set(false);
    }
}

let busy = signal(false);
let total = signal(String::from("—"));
let beat = motion::Animated::<f32>::new(1.0, motion::spring(170.0, 12.0));

[view]
col gap:12
    row gap:12 align:center
        text "sum(1..2M) · {$total}" font_size:16 color:$theme.ink
        if $busy
            spinner a11y_label:"Computing"
    row gap:10
        button label:"Compute" on_press:(|| { busy.set(true); total.set(String::from("…")); spawn_task(|| slow_sum(2_000_000), on_computed(total.clone(), busy.clone())); })
        button label:"Bounce" variant:outline on_press:(|| { beat.retarget(if beat.get() > 1.0 { 1.0 } else { 1.4 }) })
    row gap:16 align:center
        box fill:$theme.primary radius:12 width:48 height:48 scale:$beat
        text "Press Compute, then Bounce: the spring keeps settling while the worker blocks." font_size:12 color:$theme.muted
