[logic]
use crate::features::reactivity::conditions::matching_state::{
    MatchingStateProps, matching_state,
};
use telar::Role;
use telar::preview::{by_role, by_text};

[previews "Sandbox/Matching state" layout:padded]
An arm that stays while its pattern and its guard go on matching, following what it holds, and an `if let` that stays through both.

[preview "Matching state"]
matching_state

[play]
let button = |name| by_role(Role::Button).named(name);
let ticked = |name| by_role(Role::CheckBox).named(name);
canvas.expect(by_text("empty"))?;
canvas.click(button("Fill"))?;
canvas.expect(by_text("tile 7"))?;
canvas.click(ticked("Pinned"))?;
canvas.click(ticked("Counted 7"))?;
canvas.click(button("Count up"))?;
canvas.expect(by_text("tile 8"))?;
canvas.expect_toggled(ticked("Pinned"), true)?;
canvas.expect_toggled(ticked("Counted 8"), true)?;
canvas.click(button("Count up"))?;
canvas.click(button("Count up"))?;
canvas.expect(by_text("full at 10"))?;
canvas.expect_absent(ticked("Pinned"))?;
canvas.expect_toggled(ticked("Counted 10"), true)?;
canvas.click(button("Fill"))?;
canvas.expect_toggled(ticked("Pinned"), false)?;
canvas.expect_toggled(ticked("Counted 7"), true)?;
canvas.click(button("Clear"))?;
canvas.expect(by_text("empty"))?;
canvas.expect_absent(ticked("Counted 7"))?;
