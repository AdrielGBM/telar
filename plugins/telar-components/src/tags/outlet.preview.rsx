[logic]
use telar::preview::by_role;
use telar::{LayoutError, Movable, Role};

fn lock() -> Result<Movable, LayoutError> {
    Movable::new(|| checkbox(CheckboxProps::props().label("Lock the layer").build()))
}

[previews "Built-in tags/outlet" layout:centered]

[preview "Default" signals(beside:true) matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
let panel = lock()?
col gap:12 width:320
    switch selected:beside label:"Beside the canvas"
    if $beside
        row
            outlet panel
    else
        col
            outlet panel

[play]
let lock = by_role(Role::CheckBox).named("Lock the layer");
canvas.click(lock.clone())?;
canvas.click(by_role(Role::Switch).named("Beside the canvas"))?;
canvas.expect_toggled(lock, true)?;
