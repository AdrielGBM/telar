# Testing and driving an application

An application is tested the way it is used: something finds a control by what a screen reader would call it, does
what a person would do to it, and says what it expects to see. That something is a `telar::testing::Visitor`, and it
is the same one a preview's [play](previews.md#play) is handed. What it needs is not in the application's own build:

```sh
cargo add telar --dev --features testing,headless
```

`testing` is the visitor, and `headless` is what draws a picture with no window. As a dev-dependency neither is in
what you ship.

## Which test to write

- **One component, in one state**: a [preview](previews.md) with a `[play]`. It is a page of the workshop, a snapshot
  and a test at once, so start there.
- **Something that only exists once the parts are together**: a visitor over the whole application. A page reached
  from another, what a window's width changes, a language chosen in one place and read in another.
- **What draws nothing**: a plain `#[test]`. A rule that needs no interface to be stated needs none to be checked.

## A test over the whole application

Take a form that saves a note in the background:

```rsx
[logic]
let name = signal(String::new());
let status = signal(String::from("Nothing saved yet"));
let save = move || {
    let note = name.get();
    status.set(String::from("Saving"));
    spawn_task(move || format!("Saved {note}"), move |done| status.set(done));
};

[view]
col gap:12 pad:24
    text_input label:"Name" value:name
    button label:"Save" on_press:(move |_| save())
    text "{$status}"
```

`telar::app!` declares `application()` beside `run()`: the same setup, window and root, not yet opened. A visitor
opens it on a window no one sees.

```rust
use telar::Role;
use telar::testing::{PlayResult, Visitor, by_role};

#[test]
fn a_note_is_saved() -> PlayResult {
    let mut visitor = Visitor::of(crate::application())?;
    visitor.type_text(by_role(Role::TextInput).named("Name"), "Milk")?;
    visitor.click(by_role(Role::Button).named("Save"))?;
    visitor.expect_text("Saving")?;
    visitor.finish_tasks()?;
    visitor.expect_text("Saved Milk")
}
```

Four things decide how such a test is written:

- **A control is found by its role and its name.** One that cannot be found has no name for a reader to say either,
  so the fix is in the interface. An error lists what the window reads.
- **Background work waits for you.** What `spawn_task`, `spawn_stream` and `spawn_future` start is held until
  `finish_tasks`, so the state while it runs is there to check, on every machine. Work that answers later, from a
  thread of its own, is not waited for. A test answers for the server
  ([Remote data](remote-data.md#in-a-test-and-in-a-preview)), and what each visitor's application holds of it is its own.
- **Time stands still until you let it pass.** `advance` moves the clock and runs each timer that comes due at its own
  moment; a test never sleeps. A `drag`, a `fling`, a `hover_toward` and a `long_press` take the time a hand would, and
  no other step takes any. Animations are at their end after every step. The application opens on the same date each time, so what it says
  of today is the same on every day.
- **A control is reached as a hand would reach it.** A step made with the mouse or a finger scrolls its target into
  view first, and fails, saying which, where no scroll brings it there or where something drawn over it takes the
  press. No test scrolls before it clicks; `scroll` is there for one about the scrolling.

## The application a person runs

The visitor does not mount your root its own way: the application is started by the runner a window's is, on a
platform with no window, and each click, touch and key arrives as a window system would send it. The one script
therefore serves as a test and as a run of the real application. For a run outside `cargo test`, put the script in
`examples/`, where dev-dependencies are available:

```rust
use telar::Role;
use telar::testing::{HeadlessPlatform, PlayResult, Visitor, by_role};

fn main() -> PlayResult {
    let phone = HeadlessPlatform::new(393, 800);
    let mut visitor = Visitor::on(phone, my_app::application())?;
    visitor.picture()?.save("target/pictures/opened.png")?;
    visitor.type_text(by_role(Role::TextInput).named("Name"), "Milk")?;
    visitor.click(by_role(Role::Button).named("Save"))?;
    visitor.finish_tasks()?;
    visitor.picture()?.save("target/pictures/saved.png")
}
```

`Visitor::on` is `Visitor::of` with the platform said: the window's size, the address it opens at
([location.md](location.md)), the system's preferences ([system-preferences.md](system-preferences.md)). To cross a
breakpoint in the middle of a script, `resize` the window. To lose the network or send the person to another program,
`set_connection` and `set_app_attention` ([what each target says](targets.md#what-each-target-says-of-the-app)).

The run is real, and so is what it reaches: an application that calls a server calls it here. Point it at one of your
own before you drive it. `request_close` asks for its window to close, which the application may answer with
[a question](navigation.md#leaving). When the window closes the run is over, and every step after that fails.

## Pictures

`picture` answers what is on screen, drawn on the processor, so it needs no display and no GPU. The first frame is
already laid out when `of` and `on` return, so a picture taken at once is of the application and not of an empty
window. Text is drawn in the faces the application declares; one that declares none is drawn in the machine's, and
its pictures differ from one machine to the next ([fonts.md](fonts.md)).

A picture is for a person to look at. To have the machine compare one with the last, use a preview's
[snapshot](previews.md#snapshots).

## Tests in one process share what is stored

`cargo test` runs the tests of a crate in one process, and today every application started in a process shares one
store of preferences. Nothing is written to disk, but a language or a setting one test stores is what the next one
opens with, in whichever order they ran. Until each has its own, a test says what it depends on instead of taking the
default: one that reads text opens at an address naming its language, which decides over what was stored.

```rust
use telar::testing::{HeadlessPlatform, PlayError, Visitor};
use telar::{Location, locale_tag};

fn visitor_in_english() -> Result<Visitor, PlayError> {
    let address = Location::root().with_locale(locale_tag!("en"));
    let platform = HeadlessPlatform::new(1200, 900).with_location([address]);
    Visitor::on(platform, crate::application())
}
```

That holds for an application that keeps its language in its address with `follow_location_locale`. A test of what is
stored belongs in a test binary of its own.

## In CI

Neither command needs a display or a GPU, so any runner will do:

```sh
cargo telar test --a11y error   # every preview: its play, its accessibility, its snapshots
cargo test                      # the visitors, and everything else
```

Run `cargo telar test` first, or `cargo telar transpile` where there are no previews: `cargo test` compiles the
artifacts the CLI makes from `.rsx` and does not make them itself. Keep the pictures a run saves as an artifact of the
job when it fails; they are the quickest way to see why.
