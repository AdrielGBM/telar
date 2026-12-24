[logic]
let shown = signal(true);
let reading = move || shown.get().then(|| String::from("よ"));

[view]
col gap:10
    text font_size:20 color:$theme.ink
        span "本" ruby:"ほん" color:$theme.primary font_weight:700
        span "を"
        span "読む" ruby:(reading())
        span "。"
    button label:"Show or hide the reading of 読む" variant:ghost on_press:(move |_| shown.set(!shown.get()))
    text font_size:16 color:$theme.ink
        span "A pronunciation guide: "
        span "colonel" ruby:"kur-nl" to:external("https://en.wiktionary.org/wiki/colonel")
