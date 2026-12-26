[logic]
use crate::features::reactivity::built_again::branch_hidden::{
    BranchHiddenProps, branch_hidden,
};
use telar::Role;
use telar::preview::{by_role, by_text};

[previews "Sandbox/Hidden rather than taken out" layout:padded]
A box hidden with `shown:` keeps what it holds.

[preview "Hidden rather than taken out"]
branch_hidden

[play]
let open = by_role(Role::Switch).named("Show the inspector");
let lock = by_role(Role::CheckBox).named("Lock the layer");
canvas.click(lock.clone())?;
canvas.click(open.clone())?;
canvas.expect_absent(lock.clone())?;
canvas.click(open)?;
canvas.expect_toggled(lock, true)?;

[preview "Built when first shown" signals(open:false built:0)]
col gap:8
    switch selected:open label:"Show the inspector"
    text "Built: {$built}"
    lazy when:$open
        col
            let _ = built.update(|times| *times += 1)
            let locked = signal(false)
            checkbox selected:locked label:"Lock the layer"

[play]
let open = by_role(Role::Switch).named("Show the inspector");
let lock = by_role(Role::CheckBox).named("Lock the layer");
canvas.expect(by_text("Built: 0"))?;
canvas.click(open.clone())?;
canvas.click(lock.clone())?;
canvas.click(open.clone())?;
canvas.expect_absent(lock.clone())?;
canvas.click(open)?;
canvas.expect_toggled(lock, true)?;
canvas.expect(by_text("Built: 1"))?;
