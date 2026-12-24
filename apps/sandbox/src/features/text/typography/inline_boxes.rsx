[logic]
let renewals = signal(0u32);

[view]
col gap:12 width:320 font_size:14 color:$theme.ink selectable
    text
        span "Press "
        box pad_x:4 radius:3 stroke:$theme.border fill:$theme.surface
            text "Ctrl K" font_family:monospace font_size:12
        span " to search the docs, from any page."
    text
        span "Your plan renews on 3 March; "
        button label:"Renew now" variant:outline on_press:(move |_| renewals.update(|n| *n += 1))
        span " to keep it for another year, renewed {$renewals} times so far."
