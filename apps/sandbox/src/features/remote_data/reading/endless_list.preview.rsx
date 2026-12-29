[logic]
use crate::features::remote_data::reading::endless_list::{EndlessListProps, endless_list};
use crate::features::remote_data::server::{self, ANSWERS_AFTER};

[previews "Sandbox/Endless list" layout:padded fixture:server::restart]
A list whose next page is called for as its end comes near.

[preview "Endless list"]
endless_list

[play]
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("Entry 1")?;
canvas.expect_text("12 rows held")?;

canvas.scroll(by_text("Entry 3"), 0.0, 160.0)?;
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("24 rows held")?;
canvas.expect_text("Entry 8")?;
