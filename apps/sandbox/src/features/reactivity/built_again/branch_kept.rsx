[logic]
let layers = signal(0);

[view]
col gap:8
    row gap:8
        button label:"Add a layer" on_press:(|_| layers.update(|n| *n += 1))
        button label:"Remove them" variant:outline on_press:(|_| layers.set(0))
    if $layers > 0
        let locked = signal(false)
        checkbox selected:locked label:"Lock the layers"
        text "Layers: {$layers}"
