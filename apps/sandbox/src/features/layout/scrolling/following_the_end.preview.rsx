[logic]
use crate::features::layout::scrolling::following_the_end::{
    FollowingTheEndProps, following_the_end,
};
use telar::Role;
use telar::preview::by_role;

[previews "Sandbox/Following the end" layout:padded]
A log stays at its newest line while it is read there.

[preview "Following the end"]
following_the_end

[play]
for _ in 0..8 {
    canvas.click(by_role(Role::Button).named("Export another"))?;
}
canvas.expect_text("Exported layer 12")?;
canvas.expect_disabled(by_role(Role::Button).named("Latest"), true)?;
