[logic]
use crate::features::reactivity::lists::edited_in_place::{
    EditedInPlaceProps, edited_in_place,
};
use telar::Role;
use telar::preview::by_role;

[previews "Sandbox/Edited in place" layout:padded]
One edit of a value under the same key, shown by the row that was already there in every kind of loop.

[preview "Edited in place" viewport:560x480]
edited_in_place

[play]
let button = |name| by_role(Role::Button).named(name);
let ticked = |name, at| by_role(Role::CheckBox).named(name).nth(at);
canvas.click(ticked("before", 0))?;
canvas.click(ticked("before", 1))?;
canvas.click(by_role(Role::Option).named("before"))?;
canvas.click(button("Rename"))?;
canvas.expect_toggled(ticked("after", 0), true)?;
canvas.expect(telar::preview::by_text("edited"))?;
canvas.expect_toggled(ticked("after", 1), true)?;
canvas.expect_toggled(by_role(Role::Option).named("after"), true)?;
canvas.expect(by_role(Role::ListItem).named("after"))?;
canvas.expect(by_role(Role::Cell).named("after"))?;
canvas.expect_absent(telar::preview::by_text("before"))?;
canvas.click(button("In a menu"))?;
canvas.expect(by_role(Role::MenuItem).named("after"))?;
canvas.expect_absent(by_role(Role::MenuItem).named("before"))?;
canvas.press(telar::Key::Named(telar::NamedKey::Escape))?;
canvas.click(button("Name it back"))?;
canvas.expect_toggled(ticked("before", 0), true)?;
canvas.expect_absent(telar::preview::by_text("edited"))?;
