[logic]
use std::time::Duration;

use crate::features::reactivity::timing::late_followers::{LateFollowersProps, late_followers};

[previews "Sandbox/Late followers" layout:padded]
A search that asks once the typing rests, and shows everything at once when it is emptied.

[preview "Late followers"]
late_followers

[play]
canvas.type_text(by_role(Role::TextInput), "ap")?;
canvas.expect_text("Banana")?;
canvas.advance(Duration::from_millis(300))?;
canvas.expect_text("Apple, Apricot, Grape")?;
canvas.type_text(by_role(Role::TextInput), "z")?;
canvas.advance(Duration::from_millis(300))?;
canvas.expect_text("Nothing found")?;
