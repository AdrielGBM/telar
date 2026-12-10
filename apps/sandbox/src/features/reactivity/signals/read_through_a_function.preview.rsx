[logic]
use crate::features::reactivity::signals::read_through_a_function::{
    ReadThroughAFunctionProps, read_through_a_function,
};

[previews "Sandbox/Reads through a function" layout:padded]
A list and a count that follow the layers they read, with no `$` in the view to say they change.

[preview "Reads through a function"]
read_through_a_function

[play]
canvas.expect(telar::preview::by_text("One layer"))?;
canvas.click(telar::preview::by_role(telar::Role::Button).named("Add layer"))?;
canvas.expect(telar::preview::by_text("Frame 1"))?;
canvas.expect(telar::preview::by_text("2 layers"))?;
canvas.expect_absent(telar::preview::by_text("One layer"))?;
