[logic]
let found = signal(true);

[view]
col gap:10 font_size:14 color:$theme.ink
    text "A search for "
        span "render" fill:($found.then(|| $theme.primary.with_alpha(0.3)))
        span " finds the renderer, the "
        span "render" fill:($found.then(|| $theme.primary.with_alpha(0.3)))
        span " thread and every frame it draws."
    row
        button label:"Highlight" variant:outline selected:found
