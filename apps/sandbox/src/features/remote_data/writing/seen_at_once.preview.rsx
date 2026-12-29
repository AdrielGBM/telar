[logic]
use crate::features::remote_data::server::{self, ANSWERS_AFTER};
use crate::features::remote_data::writing::seen_at_once::{SeenAtOnceProps, seen_at_once};

[previews "Sandbox/Seen at once" layout:padded fixture:server::restart]
Two writes shown before the server answers, the first of which it refuses.

[preview "Seen at once"]
seen_at_once

[play]
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("Milk")?;

canvas.click(by_role(Role::Switch).named("The server refuses bread"))?;
canvas.click(by_role(Role::Button).named("Add bread"))?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER / 2)?;
canvas.click(by_role(Role::Button).named("Add eggs"))?;
canvas.finish_tasks()?;
canvas.expect_text("Bread")?;
canvas.expect_text("Eggs")?;
canvas.expect_text("2 on their way")?;

canvas.advance(ANSWERS_AFTER / 2)?;
canvas.finish_tasks()?;
canvas.expect_no_text("Bread")?;
canvas.expect_text("Eggs")?;
canvas.expect_text("1 on their way")?;

canvas.advance(ANSWERS_AFTER / 2)?;
canvas.finish_tasks()?;
canvas.expect_text("Eggs")?;
canvas.expect_text("0 on their way")?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("Eggs")?;
