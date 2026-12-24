[logic]
use std::time::Duration;

use crate::features::platform::background_work::several_steps::{
    SeveralStepsProps, several_steps,
};

[previews "Sandbox/Several steps" layout:padded]
Work that waits, computes, and says how far it is between one step and the next.

[preview "Several steps"]
several_steps

[play]
canvas.click(by_role(Role::Button).named("Start"))?;
canvas.finish_tasks()?;
canvas.expect_text("Step 1 of 3: waiting")?;
canvas.advance(Duration::from_millis(600))?;
canvas.finish_tasks()?;
canvas.expect_text("Step 2 of 3: waiting")?;
canvas.click(by_role(Role::Button).named("Stop"))?;
canvas.advance(Duration::from_millis(600))?;
canvas.finish_tasks()?;
canvas.expect_text("Stopped")?;
canvas.click(by_role(Role::Button).named("Start"))?;
for _ in 0..3 {
    canvas.finish_tasks()?;
    canvas.advance(Duration::from_millis(600))?;
}
canvas.finish_tasks()?;
canvas.expect_text("The total is 70300")?;
