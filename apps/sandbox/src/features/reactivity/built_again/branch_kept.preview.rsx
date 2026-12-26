[logic]
use crate::features::reactivity::built_again::branch_kept::{BranchKeptProps, branch_kept};
use telar::Role;
use telar::preview::{by_role, by_text};

fn listed(layers: RwSignal<Vec<&'static str>>) -> Vec<&'static str> {
    layers.get()
}

[previews "Sandbox/A branch that stays" layout:padded]
A branch stays while its condition goes on giving the same answer, and is built afresh once taken again.

[preview "A branch that stays"]
branch_kept

[play]
let add = by_role(Role::Button).named("Add a layer");
let lock = by_role(Role::CheckBox).named("Lock the layers");
canvas.click(add.clone())?;
canvas.click(lock.clone())?;
canvas.click(add.clone())?;
canvas.expect(by_text("Layers: 2"))?;
canvas.expect_toggled(lock.clone(), true)?;
canvas.click(by_role(Role::Button).named("Remove them"))?;
canvas.expect_absent(lock.clone())?;
canvas.click(add)?;
canvas.expect_toggled(lock, false)?;

[preview "Read and worked out" signals(layers:vec!["Logo"])]
col gap:8
    button label:"Add a layer" on_press:(|_| layers.update(|layers| layers.push("Frame")))
    match $layers.is_empty()
        _
            let locked = signal(false)
            checkbox selected:locked label:"An arm over a reading"
    match listed(layers).is_empty()
        _
            let locked = signal(false)
            checkbox selected:locked label:"An arm over a function"
    if let Some(layer) = $layers.first().copied()
        let locked = signal(false)
        checkbox selected:locked label:(format!("{} over a reading", $layer))
    if let Some(layer) = listed(layers).first().copied()
        let locked = signal(false)
        checkbox selected:locked label:(format!("{layer} over a function"))
    for layer in listed(layers) key *layer
        let locked = signal(false)
        checkbox selected:locked label:(format!("{} by key over a function", $layer))

[play]
let tick = |name| by_role(Role::CheckBox).named(name);
let kept = [
    "An arm over a reading",
    "Logo over a reading",
    "Logo by key over a function",
];
let afresh = ["An arm over a function", "Logo over a function"];
for name in kept.into_iter().chain(afresh) {
    canvas.click(tick(name))?;
}
canvas.click(by_role(Role::Button).named("Add a layer"))?;
for name in kept {
    canvas.expect_toggled(tick(name), true)?;
}
for name in afresh {
    canvas.expect_toggled(tick(name), false)?;
}
