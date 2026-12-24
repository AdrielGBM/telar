# Background work

A component starts work on another thread and writes its signals with what comes back. The work crosses threads and
its callback does not, so the callback may capture signals and set them directly:

```rsx
[logic]
fn count_words(text: String) -> usize {
    text.split_whitespace().count()
}

let draft = signal(String::from("One two three"));
let words = signal(None::<usize>);
let counting = signal(None::<Task>);

let count = Handler::from(move |_: Press| {
    if let Some(before) = counting.peek() {
        before.cancel();
    }
    let text = draft.peek();
    counting.set(Some(spawn_task(
        || count_words(text),
        move |count| {
            words.set(Some(count));
            counting.set(None);
        },
    )));
});

[view]
col gap:12
    button label:"Count words" on_press:(count)
    if $counting.is_some()
        spinner label:"Counting"
    if let Some(count) = $words
        text "{$count} words"
```

The callback runs on the UI thread, during a later frame. Every result that arrived since the last one is delivered
in one batch, so a frame's worth of them updates the view once.

Pressed again before the answer is back, the button starts the count again. Both would otherwise answer, in whichever
order they end, and the first to do so would say the other is done: work that replaces what is under way cancels it.

## The three functions

| Function | The work | The callback runs |
| --- | --- | --- |
| `spawn_task(work, on_done)` | returns its one value | once, with it |
| `spawn_answer(work, on_done)` | is handed an `Answer`, and sends the value whenever it is ready | once, with it |
| `spawn_stream(work, on_item, on_end)` | is handed an `Emitter`, and emits any number of values | `on_item` for each, in order, then `on_end` once the work is done |

`spawn_answer` is for an API that replies through a callback of its own, on whatever thread it likes. The task is
done when the answer is sent, not when the work returns:

```rust
use telar::{RwSignal, Task, spawn_answer};

fn fetch(url: String, reply: impl FnOnce(Vec<u8>) + Send + 'static) {
    std::thread::spawn(move || reply(url.into_bytes()));
}

fn load(url: String, page: RwSignal<Vec<u8>>) -> Task {
    spawn_answer(
        move |answer| fetch(url, move |bytes| answer.send(bytes)),
        move |bytes| page.set(bytes),
    )
}
```

All three return a `Task`, a `Copy` handle that a signal can hold and any closure can capture. Keep it to `cancel()`
the task, which drops its callback, or to ask whether it `is_pending()`. Letting go of it ends nothing:

```rsx
[logic]
use std::time::Duration;

fn scan(out: Emitter<String>) {
    for name in ["reports", "photos", "music"] {
        if out.is_canceled() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
        out.emit(name.to_string());
    }
}

let found = signal(Vec::<String>::new());
let scanning = signal(None::<Task>);

let start = Handler::from(move |_: Press| {
    found.set(Vec::new());
    scanning.set(Some(spawn_stream(
        scan,
        move |name| found.update(|names| names.push(name)),
        move || scanning.set(None),
    )));
});
let stop = Handler::from(move |_: Press| {
    if let Some(task) = scanning.peek() {
        task.cancel();
        scanning.set(None);
    }
});

[view]
col gap:12
    if $scanning.is_some()
        button label:"Stop" on_press:(stop)
    else
        button label:"Scan" on_press:(start)
    for name in $found key name.clone()
        text "{$name}"
```

**In a browser there is one thread.** The work runs on it, in a later turn of the event loop, and nothing is drawn
until it returns. Keep it short there, and use `spawn_answer` for what the browser itself does in the background.

## Who owns the work

Work belongs to the component that starts it, and ends with it: once the component is gone its callback never runs, so
it never writes a signal that went with the component. Nothing has to be canceled by hand when a page is left.

What decides it is **where the handler is written**, not where it is pressed. Some of a component's markup is built and
dropped on its own, and a handler written there goes with it:

- **with the part it is written in**, for a dialog's content, a branch of an `if`, a `for` row of a view, which a
  `virtual` loop also drops as it scrolls away, and a control inside a row of a `list`, such as a button in its
  `action` slot;
- **with the component**, for what a row says of itself to its `list`, `menu` or `select`. Those rows are only declared,
  so the `on_press` of a menu's `item` belongs to the component whose markup it is in, and work it starts arrives though
  the menu has closed.

### A dialog that closes

This "Export" is written inside the dialog's content. Pressing it closes the dialog, and once that has faded out its
content goes, and the work with it. An export that takes longer than the fade never reaches `exported`:

```rsx
[logic]
fn export() -> String {
    String::from("report.pdf")
}

let open = signal(false);
let exported = signal(String::new());

[view]
col gap:12
    dialog open:open title:"Export the report"
        button slot:"trigger" label:"Export…"
        button slot:"footer" label:"Export" on_press:(move |_| {
            spawn_task(export, move |file| exported.set(file));
            open.set(false);
        })
    text "Exported: {$exported}"
```

The content is there until the fade ends, so work that returns before then is still delivered. Where a closed dialog
must change nothing, keep the `Task` and `cancel()` it as the dialog closes.

Written in `[logic]`, the handler belongs to the component, wherever it is pressed, and the file arrives after the
dialog has closed:

```rsx
[logic]
fn export() -> String {
    String::from("report.pdf")
}

let open = signal(false);
let exported = signal(String::new());

let start = Handler::from(move |_: Press| {
    spawn_task(export, move |file| exported.set(file));
    open.set(false);
});

[view]
col gap:12
    dialog open:open title:"Export the report"
        button slot:"trigger" label:"Export…"
        button slot:"footer" label:"Export" on_press:(start.clone())
    text "Exported: {$exported}"
```

### A row that is removed

A handler in a `for` row belongs to the row. That is what you want of work about the row itself, such as loading its
preview, and not of work the page is waiting for: here the row is removed at once, and the page is told what became of
it only because the work is started for the page (see [below](#outliving-what-started-it)).

```rsx
[logic]
#[derive(Clone, PartialEq)]
struct Message {
    id: u32,
    subject: String,
}

fn archive(message: Message) -> String {
    message.subject
}

let page = telar::current_owner();
let archived = signal(Vec::<String>::new());
let inbox = signal(vec![
    Message { id: 1, subject: String::from("Lunch") },
    Message { id: 2, subject: String::from("Invoice") },
]);

[view]
col gap:12
    for message in $inbox key message.id
        row gap:8
            text "{$message.subject}"
            button label:"Archive" on_press:(move |_| {
                let archiving = message.peek();
                telar::with_owner(page, || {
                    spawn_task(
                        || archive(archiving),
                        move |subject| archived.update(|done| done.push(subject)),
                    )
                });
                inbox.update(|left| left.retain(|other| other.id != message.peek().id));
            })
    text "Archived: {$archived.join(\", \")}"
```

## Outliving what started it

There are two ways, and each says whose the work is:

- **`with_owner(page, || spawn_task(…))`** gives it to another component, with `page` that component's
  `current_owner()`, taken in its `[logic]`. The work ends with that one instead.
- **`detached(|| spawn_task(…))`** gives it to nobody: it outlives every component and the window. Its callback may
  write only what lives as long, a signal the application itself keeps, never one of the component that started it: a
  signal that is gone panics when it is written.

Detached work is still a task like any other: `cancel()` ends it, a panic in the work abandons it, a hot reload ends
it, and what has not arrived when the application exits never does.

Work started by the action of a toast (`with_action`) belongs to the toaster showing it, and `push_task` to the queue of
toasts, so both arrive though the page that posted the toast is gone. Have them write what outlives the page, as for
detached work.

## The work itself goes on

Ending a task drops its callback and nothing else. A thread cannot be interrupted, so the work of `spawn_task` runs
to its end whatever happened to the component: a save whose page was left is still saved, and only the news of it is
lost. Only the application exiting cuts it short, since its threads end with it: a save that cannot be lost has to be
done before the application is let go. A stream can stop early, by returning once `Emitter::is_canceled` says nobody is
listening, as `scan` does above.

## When something fails

- **The work fails** by returning it: have it return a `Result`, and show the error from the callback.
- **The work panics**, or drops its `Answer` unsent, and the task is abandoned: its callback never runs. A stream's
  `on_end` does run, since a stream says only that it stopped.
- **The callback panics**, and the panic goes where one out of an effect of the same component would: the nearest
  `ErrorBoundary` around the component shows its fallback. Every other result of that frame is still delivered. With no
  boundary, the panic is raised once they have been.

**In a browser no boundary answers.** A panic there ends the whole module, whether it is in the work or in a callback, so
return a `Result` from work that can fail.

## Naming a task

A running task says which line started it, which is what a tool looking at `running_tasks()` shows. Where one line
starts several, or the code starts work for somebody else, name it:

```rust
use telar::{RwSignal, spawn_task};

fn refresh(feeds: Vec<(&'static str, RwSignal<usize>)>) {
    for (name, unread) in feeds {
        spawn_task(move || name.len(), move |count| unread.set(count)).named(name);
    }
}
```

`observe_tasks` is told of each task as it starts and ends, and how it ended: delivered, canceled, its owner gone,
never answered, or a panic.

## Doing something later

`run_after(delay, callback)` runs `callback` on the UI thread once `delay` has passed, with no thread involved. Its
handle works the other way round from a `Task`: **the wait lasts as long as the `Timer` is kept**, and dropping it
cancels the callback. Keep it in a signal of the component, so it goes with the component, and so a new wait
replaces the one before:

```rsx
[logic]
use std::time::Duration;

let copied = signal(false);
let reset = signal(None::<Timer>);

let copy = Handler::from(move |_: Press| {
    copied.set(true);
    reset.set(Some(run_after(Duration::from_secs(2), move || copied.set(false))));
});

[view]
button label:(if $copied { "Copied" } else { "Copy" }) on_press:(copy)
```

A handler that only starts such a wait again at each call is a debounce, which keeps the value too and can run it as the
component goes: see [Timing](timing.md).

`Timer::pause` holds the wait and `resume` picks it up with what was left, as a notice does while the pointer rests
on it. The callback runs under the component that set the wait, so work it starts belongs there too, and a panic out
of it goes to the same boundary.

## In a preview's play

A play holds the work its canvas starts until `finish_tasks` runs it, here and in the order it was started, so it
sees the state the work leaves while it runs and then the one it leaves once done, the same on every target. A wait
fires where the play says: `advance` moves the canvas's clock and runs what came due, and so does `long_press`, by the
time it holds the finger down. A drag moves the clock with the hand too, and what that brings due runs at the next of
those two:

```rsx
[logic]
use std::time::Duration;

let status = signal(String::from("Draft"));
let clear = signal(None::<Timer>);

let save = Handler::from(move |_: Press| {
    clear.set(None);
    status.set(String::from("Saving"));
    spawn_task(
        || (),
        move |()| {
            status.set(String::from("Saved"));
            clear.set(Some(run_after(Duration::from_secs(3), move || status.set(String::from("Up to date")))));
        },
    );
});

[view]
row gap:12
    button label:"Save" disabled:($status == "Saving") on_press:(save)
    text "{$status}"

[preview "Saving"]
save_status

[play]
canvas.click(by_role(Role::Button).named("Save"))?;
canvas.expect_text("Saving")?;
canvas.finish_tasks()?;
canvas.expect_text("Saved")?;
canvas.advance(Duration::from_secs(3))?;
canvas.expect_text("Up to date")?;
```

See [Play](previews.md#play) for everything else a play can do.
