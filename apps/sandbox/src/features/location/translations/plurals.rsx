[logic]
let count = signal(1u32);

[view]
row gap:12 align:center
    button label:"Fewer" variant:outline on_press:(|_| count.update(|n| *n = n.saturating_sub(1)))
    text "{t!(\"items\", count = $count)}" font_size:15 color:$theme.ink
    button label:"More" variant:outline on_press:(|_| $count += 1)
