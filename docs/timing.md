# Timing

Typing, dragging and resizing call the same handler many times, and only a few of those calls should do the work. A
**pace** says which, and a **delayed signal** follows a value only once it has held. Both wait on the UI thread's clock,
so nothing is drawn meanwhile, and a test or a play moves the time instead of waiting.

## Which one

Ask what may be lost:

| What happens many times | What must not be lost | Use |
| --- | --- | --- |
| A draft is edited | the last text, even if the page closes | `Pace::debounce(…)` with `AtDisposal::Run` |
| A thumb is dragged and each value is sent | the last value, and some on the way | `Pace::throttle(…)` |
| "Copied" has to turn back after the last press | nothing: it only shows | `Pace::debounce(…)` with `AtDisposal::Cancel` |
| A button is pressed twice by accident | the first press | `Pace::debounce(…).edge(PaceEdge::Leading)` |
| A search follows what is typed | the last text | `delayed(…)` |
| A spinner should show only for slow work | nothing | `delayed(false, …)` |

What follows the pointer or a scroll on screen needs none of them: the frame already joins every move into one.

## Once the calls stop

`debounce` waits until `wait` passes with no call, and runs with the last value:

```rsx
[logic]
use std::time::Duration;

let title = signal(String::from("Notes"));
let saved = signal(title.peek());
let save = Pace::debounce(Duration::from_millis(500))
    .at_most(Duration::from_secs(5))
    .run(AtDisposal::Run, move |text: String| saved.set(text));

[view]
col gap:12
    text_input label:"Title" value:title on_change:(|text: String| save.call(text))
    button label:"Save now" disabled:(!save.is_pending()) on_press:(|_| save.flush())
    if save.is_pending()
        text "Saving…"
    else
        text "Saved: {$saved}"
```

- `at_most` runs what is waiting that long after it began to wait, though the calls go on.
- `is_pending()` says whether a value is waiting, and a view that reads it follows it.
- `flush()` runs what is waiting now. `cancel()` forgets it.
- The wait may be a signal, for one that a setting changes. It is read at each call.

## At a steady rate

`throttle` runs the first call at once and then the latest once every `every` while the calls go on. The last one
always runs:

```rsx
[logic]
use std::time::Duration;

let volume = signal(30.0_f32);
let sent = signal(Vec::<i64>::new());
let send = Pace::throttle(Duration::from_millis(500))
    .run(AtDisposal::Cancel, move |level: i64| sent.update(|sent| sent.push(level)));
effect(move || send.call(volume.get().round() as i64));

[view]
col gap:12
    slider label:"Volume" value:volume min:0 max:100 step:1
    text "Sent {$sent.len()} times"
```

`edge` changes which calls run:

| | `Trailing` | `Leading` | `Both` |
| --- | --- | --- | --- |
| `debounce` | the last value, once `wait` passes with no call (the default) | the first at once; the rest of the burst is dropped | the first at once; the last too, when there was more than one |
| `throttle` | the latest, at the end of each window the first call opens | the first of each window; the others are dropped | the first at once, then the latest once per window (the default) |

## A value that has held

`delayed(initial, wait, read)` is a signal that takes the value of `read` once that value has held for its wait. `wait`
is asked of the value being taken, so a search can follow the typing late and still empty at once:

```rsx
[logic]
use std::time::Duration;

let query = signal(String::new());
let asked = delayed(
    query.peek(),
    |text| if text.is_empty() { Duration::ZERO } else { Duration::from_millis(300) },
    move || query.get(),
);

[view]
col gap:12
    text_input label:"Search" value:query
    text "Searching for {$asked}"
```

The same function shows only what lasts, starting at `false` though the work may have begun:

```rsx
[logic]
use std::time::Duration;

let sending = signal(false);
let is_slow = delayed(
    false,
    |on| if *on { Duration::from_millis(500) } else { Duration::ZERO },
    move || sending.get(),
);

[view]
col gap:12
    switch label:"Sending" selected:sending
    if $is_slow
        spinner label:"Still sending"
```

Going back to the value already shown cancels the wait.

## What is left when the component goes

A pace ends with the component that made it, and `run` asks what becomes of the value still waiting:

- **`AtDisposal::Run`** runs it then, while the component's signals can still be read: a write that must land. A hot
  reload counts, and so does what the setup of the application made.
- **`AtDisposal::Cancel`** forgets it: a state that only the screen shows.

A call after that runs nothing. Work the closure itself starts then, such as a `spawn_task`, belongs to whatever is
still there, as [Background work](background-work.md) says.

A browser closes a page, and a phone ends a program, without disposing anything, so what is left to `AtDisposal::Run`
runs as well when the application **may not run again**: its page is hidden or closed, its phone puts it in the
background, its last window closes, or its process is [asked to end](targets.md#when-the-process-is-asked-to-end). If
it does run again, the pace goes on with nothing waiting. The write has to be done inside the closure: nothing waits
for work the closure starts. A [`Stored`](user-preferences.md) signal is written this way by itself. `on_leaving`
runs a closure of your own then:

```rust
use std::path::PathBuf;

use telar::{RwSignal, on_leaving};

fn keep_draft(draft: RwSignal<String>, file: PathBuf) {
    on_leaving(move || {
        let _ = std::fs::write(&file, draft.get());
    });
}
```

A component that goes earlier is not asked, as nothing leaves then but the component: `on_cleanup` is for that. Nor is an
application the system kills outright, or one that crashes: what is lost then is what was still waiting, which `at_most`
bounds.

A pace made inside `detached(…)` belongs to nobody and never ends. One that has to outlive its component, even the window
it was made in, and still end some day is made under an owner of its own, opened with `detached(owner_scope)`, and ends
as `dispose_owner` disposes that.

## In a test

The clock stands still until something moves it. In a preview's play, `advance` moves it and runs what came due:

```rust
canvas.type_text(title(), "!")?;
canvas.expect_text("Saving…")?;
canvas.advance(Duration::from_millis(500))?;
canvas.expect_text("Saved: Notes!")?;
```

## One wait

A wait that no call starts again is a `run_after`, whose `Timer` can also be paused; see
[Doing something later](background-work.md#doing-something-later).
