[logic]
use crate::features::remote_data::reading::page_by_page::{PageByPageProps, page_by_page};
use crate::features::remote_data::server::{self, ANSWERS_AFTER};

[previews "Sandbox/Page by page" layout:padded fixture:server::restart]
A list that comes a page at a time, the next one asked for ahead.

[preview "Page by page"]
page_by_page

[play]
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("Antofagasta")?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.click(by_role(Role::Button).named("Next"))?;
canvas.expect_text("Durango")?;
canvas.click(by_role(Role::Button).named("Previous"))?;
canvas.expect_text("Antofagasta")?;
