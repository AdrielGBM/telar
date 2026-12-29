[logic]
use std::time::Duration;

use telar::remote::Connection;

use crate::features::remote_data::reading::refreshed::{RefreshedProps, refreshed};
use crate::features::remote_data::server::{self, ANSWERS_AFTER};

[previews "Sandbox/Refreshed" layout:padded fixture:server::restart]
What a server says, asked for again, kept while a refresh fails and waited for with no network.

[preview "Refreshed"]
refreshed

[play]
canvas.expect(by_role(Role::ProgressBar).named("Loading"))?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("The server was asked 1 times")?;
canvas.expect_text("Up to date")?;

canvas.click(by_role(Role::Switch).named("The server is down"))?;
canvas.click(by_role(Role::Button).named("Refresh"))?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("Trying again")?;
canvas.advance(Duration::from_secs(1))?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("It could not be refreshed")?;
canvas.expect_text("The server was asked 1 times")?;

canvas.click(by_role(Role::Switch).named("The server is down"))?;
canvas.set_connection(Connection::Offline)?;
canvas.click(by_role(Role::Button).named("Refresh"))?;
canvas.expect_text("Waiting for a network")?;
canvas.set_connection(Connection::Online)?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("The server was asked 2 times")?;
