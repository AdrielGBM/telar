[logic]
let count = signal(1);
let first = count.get();

[view]
col gap:8
    button label:"Count up" on_press:(|_| count.update(|n| *n += 1))
    text "Read once: {first}"
    text "Followed: {$count}"
