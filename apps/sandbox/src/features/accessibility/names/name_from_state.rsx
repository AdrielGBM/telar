[logic]
let mood = signal(String::from("calm"));

[view]
row gap:12 align:center
    box fill:$theme.surface_alt radius:8 pad:12 a11y_label:(format!("Mood: {}", $mood)) on_press:(|_| mood.set(if mood.get() == "calm" { "busy".into() } else { "calm".into() }))
        icon name:"lucide:smile" icon_size:20 color:$theme.ink
    text "Press to change the name a reader hears: {$mood}" font_size:12 color:$theme.muted
