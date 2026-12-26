[logic]
use crate::features::reactivity::built_again::read_once::{ReadOnceProps, read_once};
use telar::Role;
use telar::preview::{by_role, by_text};

fn doubled(count: RwSignal<i32>) -> i32 {
    count.get() * 2
}

[previews "Sandbox/Read once" layout:padded]
A value worked out in `[logic]` stays what it was, and a text that reads the signal follows it.

[preview "Read once"]
read_once

[play]
canvas.click(by_role(Role::Button).named("Count up"))?;
canvas.expect(by_text("Read once: 1"))?;
canvas.expect(by_text("Followed: 2"))?;

[preview "Followed through a function" signals(count:1)]
col gap:8
    let held = memo(move || count.get() * 2)
    button label:"Count up" on_press:(|_| count.update(|n| *n += 1))
    text "A memo: {$held}"
    text "A function: {doubled(count)}"
    text "On purpose: {untrack(|| doubled(count))}"

[play]
canvas.click(by_role(Role::Button).named("Count up"))?;
canvas.expect(by_text("A memo: 4"))?;
canvas.expect(by_text("A function: 4"))?;
canvas.expect(by_text("On purpose: 2"))?;
