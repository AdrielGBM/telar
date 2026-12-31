[logic]
use crate::features::remote_data::server::{self, ANSWERS_AFTER};
use crate::features::remote_data::writing::there_the_next_time::{
    ThereTheNextTimeProps, there_the_next_time,
};

[previews "Sandbox/There the next time" layout:padded fixture:server::restart]
A list and a write that wait for the next run of the application where this one ends first.

[preview "There the next time"]
there_the_next_time

[play]
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("Rice")?;
canvas.click(by_role(Role::Switch).named("No network"))?;
canvas.click(by_role(Role::Button).named("Add flour"))?;
canvas.finish_tasks()?;
canvas.expect_text("Flour, on its way")?;

canvas.click(by_role(Role::Switch).named("No network"))?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("Flour")?;
canvas.expect_no_text("on its way")?;
