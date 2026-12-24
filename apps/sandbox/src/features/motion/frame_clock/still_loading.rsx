[logic]
let loading = signal(true);
let label = memo(move || {
    if loading.get() {
        "Show the content"
    } else {
        "Load again"
    }
});
let said = memo(move || {
    if loading.get() {
        "Loading the profile"
    } else {
        "Ada Lovelace's profile"
    }
});

[view]
col gap:12
    button label:$label on_press:(move |_| loading.update(|on| *on = !*on))
    row gap:12 align:center role:status a11y_label:$said
        box skeleton:$loading width:48 height:48 radius:24 fill:$theme.primary
        col gap:6
            box skeleton:$loading radius:4 fill:$theme.surface
                text "Ada Lovelace" font_size:15 color:$theme.ink
            box skeleton:$loading radius:4 fill:$theme.surface
                text "Wrote the first program" font_size:12 color:$theme.muted
    text "Thinking…" shimmer:$loading font_size:13 color:$theme.ink
