[logic]
use telar::{CommandScope, Commands, commands};

#[derive(Clone, Copy, PartialEq, Commands)]
#[commands(name = "counter")]
enum Counter {
    #[command(label = "Count", keys("K"))]
    Count,
    #[command(label = "Start again", keys("Mod+K"))]
    Reset,
}

let presses = signal(0i32);
let table = commands(CommandScope::Surface, move |counter| match counter {
    Counter::Count => presses.update(|count| *count += 1),
    Counter::Reset => presses.set(0),
})
.enabled(move |counter| counter == Counter::Count || presses.get() > 0);

[view]
col commands:table
    text "K pressed anywhere: {$presses}" font_size:14 color:$theme.ink
