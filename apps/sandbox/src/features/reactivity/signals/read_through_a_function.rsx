[logic]
fn listed(layers: RwSignal<Vec<String>>) -> Vec<String> {
    layers.get()
}

let layers = signal(vec![String::from("Logo")]);

[view]
col gap:8
    box role:button a11y_label:"Add layer" on_press:(move |_| layers.update(|layers| layers.push(String::from("Frame 1")))) pad:8 radius:6 fill:$theme.surface
        text "Add layer"
    for layer in listed(layers)
        text "{layer}"
    match listed(layers).len()
        1
            text "One layer"
        count
            text "{count} layers"
