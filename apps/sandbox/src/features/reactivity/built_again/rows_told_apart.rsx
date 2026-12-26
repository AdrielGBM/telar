[logic]
let layers = signal(vec!["Logo", "Frame", "Button"]);

fn listed(layers: RwSignal<Vec<&'static str>>) -> Vec<&'static str> {
    layers.get()
}

[view]
col gap:12
    button label:"Remove the first" on_press:(|_| layers.update(|layers| { layers.remove(0); }))
    row gap:24
        col gap:4 role:group a11y_label:"By key"
            for layer in $layers key *layer
                let locked = signal(false)
                checkbox selected:locked label:(format!("{} by key", $layer))
        col gap:4 role:group a11y_label:"By place"
            for layer in $layers
                let locked = signal(false)
                checkbox selected:locked label:(format!("{} by place", $layer))
        col gap:4 role:group a11y_label:"All at once"
            for layer in listed(layers)
                let locked = signal(false)
                checkbox selected:locked label:(format!("{layer} all at once"))
