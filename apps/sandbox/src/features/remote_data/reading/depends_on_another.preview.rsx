[logic]
use crate::features::remote_data::reading::depends_on_another::{
    DependsOnAnotherProps, depends_on_another,
};
use crate::features::remote_data::server::{self, ANSWERS_AFTER};

[previews "Sandbox/Depends on another" layout:padded fixture:server::restart]
What cannot be asked for until something else has answered.

[preview "Depends on another"]
depends_on_another

[play]
canvas.expect_text("Finding out where Ana lives")?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("Asking for the holidays there")?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("18 September")?;

canvas.click(by_role(Role::Button).named("Bruno"))?;
canvas.expect_text("Finding out where Bruno lives")?;
canvas.click(by_role(Role::Button).named("Ana"))?;
canvas.expect_text("18 September")?;
