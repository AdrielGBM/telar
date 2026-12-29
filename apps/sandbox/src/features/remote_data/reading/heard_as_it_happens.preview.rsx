[logic]
use crate::features::remote_data::reading::heard_as_it_happens::{
    HeardAsItHappensProps, heard_as_it_happens,
};
use crate::features::remote_data::server::{self, ANSWERS_AFTER, ARRIVES_EVERY};

[previews "Sandbox/Heard as it happens" layout:padded fixture:server::restart]
A list the server adds to by itself.

[preview "Heard as it happens"]
heard_as_it_happens

[play]
canvas.finish_tasks()?;
canvas.advance(ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("From Antofagasta")?;
canvas.expect_no_text("From Buenos Aires")?;
canvas.expect_text("Listening")?;
canvas.advance(ARRIVES_EVERY - ANSWERS_AFTER)?;
canvas.finish_tasks()?;
canvas.expect_text("From Buenos Aires")?;
canvas.advance(ARRIVES_EVERY)?;
canvas.finish_tasks()?;
canvas.expect_text("From Cusco")?;
