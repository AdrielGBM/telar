[logic]
let count = signal(0i32);
let doubled = memo(move || count.get() * 2);
let remaining = memo(move || (10 - count.get()).max(0));

[view]
col gap:8
    text "count · {$count}" font_size:22 color:$theme.ink
    text "doubled · {$doubled}" font_size:14 color:$theme.muted
    text "{$remaining} left before 10" font_size:14 color:$theme.primary
    row gap:10
        button label:"Decrease" variant:outline on_press:(|_| count.update(|n| *n = (*n - 1).max(0)))
        button label:"Increase" on_press:(|_| count.update(|n| *n = (*n + 1).min(10)))
        button label:"Reset" variant:ghost on_press:(|_| count.set(0))
