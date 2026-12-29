[logic]
use crate::features::remote_data::server::ANSWERS_AFTER;
use crate::features::remote_data::writing::waits_for_a_network::{
    WaitsForANetworkProps, waits_for_a_network,
};

[previews "Sandbox/Waits for a network" layout:padded]
Writes held back while there is no network, and sent one after another as it returns.

[preview "Waits for a network"]
waits_for_a_network

[play]
canvas.click(by_role(Role::Switch).named("No network"))?;
canvas.click(by_role(Role::Button).named("Write a line"))?;
canvas.click(by_role(Role::Button).named("Write another"))?;
canvas.finish_tasks()?;
canvas.expect_text("It will be saved once there is a network")?;
canvas.expect_text("A line")?;

canvas.click(by_role(Role::Switch).named("No network"))?;
canvas.expect_text("Saving")?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_no_text("A line")?;
canvas.expect_text("Another")?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("Everything is saved")?;
