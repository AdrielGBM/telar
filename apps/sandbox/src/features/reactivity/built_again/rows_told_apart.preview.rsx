[logic]
use crate::features::reactivity::built_again::rows_told_apart::{
    RowsToldApartProps, rows_told_apart,
};
use telar::Role;
use telar::preview::by_role;

[previews "Sandbox/Rows told apart" layout:padded]
A row stays with its key, with its place, or is built again with all the others.

[preview "Rows told apart"]
rows_told_apart

[play]
let tick = |name| by_role(Role::CheckBox).named(name);
for name in ["Frame by key", "Frame by place", "Frame all at once"] {
    canvas.click(tick(name))?;
}
canvas.click(by_role(Role::Button).named("Remove the first"))?;
canvas.expect_toggled(tick("Frame by key"), true)?;
canvas.expect_toggled(tick("Button by key"), false)?;
canvas.expect_toggled(tick("Frame by place"), false)?;
canvas.expect_toggled(tick("Button by place"), true)?;
canvas.expect_toggled(tick("Frame all at once"), false)?;
canvas.expect_toggled(tick("Button all at once"), false)?;
