[logic]
use crate::features::reactivity::built_again::arm_by_key::{ArmByKeyProps, arm_by_key};
use telar::Role;
use telar::preview::by_role;

[previews "Sandbox/An arm by key" layout:padded]
An arm with a `key` follows what it holds and is built again as the key changes.

[preview "An arm by key"]
arm_by_key

[play]
let button = |name| by_role(Role::Button).named(name);
let lock = |name| by_role(Role::CheckBox).named(name);
canvas.click(lock("Lock Logo"))?;
canvas.click(button("Rename"))?;
canvas.expect_toggled(lock("Lock Mark"), true)?;
canvas.click(button("Next layer"))?;
canvas.expect_toggled(lock("Lock Frame"), false)?;
