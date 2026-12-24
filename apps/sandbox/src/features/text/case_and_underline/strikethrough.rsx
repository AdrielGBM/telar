[logic]
let done = signal(false);

[view]
col gap:10 font_size:16 color:$theme.ink
    text "Struck through" strikethrough
    text "Underlined and struck" underline strikethrough decoration_color:$theme.primary
    text font_size:14
        span "Was 40" strikethrough color:$theme.muted
        span " now 32"
    row gap:8 align:center
        button label:"Toggle done" variant:outline on_press:(|_| done.set(!done.get()))
        text "Water the plants" strikethrough:$done
