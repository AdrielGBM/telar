[logic]
#[derive(Clone, PartialEq)]
struct Layer {
    id: u32,
    name: &'static str,
}

let layer = signal(Layer {
    id: 1,
    name: "Logo",
});

[view]
col gap:8
    row gap:8
        button label:"Rename" on_press:(|_| layer.update(|layer| layer.name = "Mark"))
        button label:"Next layer" variant:outline on_press:(|_| layer.set(Layer { id: 2, name: "Frame" }))
    match $layer as layer key layer.id
        shown
            let locked = signal(false)
            checkbox selected:locked label:(format!("Lock {}", $shown.name))
