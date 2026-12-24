[logic]
use std::time::Duration;

const STEPS: u32 = 3;

let status = signal(String::from("Not started"));
let running = signal(None::<Task>);

let start = Handler::from(move |_: Press| {
    let steps = async move {
        let mut total = 0;
        for step in 1..=STEPS {
            status.set(format!("Step {step} of {STEPS}: waiting"));
            wait(Duration::from_millis(600)).await;
            status.set(format!("Step {step} of {STEPS}: adding"));
            total += run_on_worker(move |_| (1..=step * 100).sum::<u32>()).await;
        }
        total
    };
    running.set(Some(spawn_future(steps, move |total| {
        status.set(format!("The total is {total}"));
        running.set(None);
    })));
});
let stop = Handler::from(move |_: Press| {
    if let Some(task) = running.peek() {
        task.cancel();
        running.set(None);
        status.set(String::from("Stopped"));
    }
});

[view]
col gap:12
    if $running.is_some()
        button label:"Stop" variant:outline on_press:(stop)
    else
        button label:"Start" on_press:(start)
    text "{$status}" font_size:13 color:$theme.muted
