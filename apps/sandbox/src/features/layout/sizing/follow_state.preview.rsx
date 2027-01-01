[logic]
use crate::features::layout::sizing::follow_state::{FollowStateProps, follow_state};
use telar::Role;
use telar::preview::by_role;

[previews "Sandbox/Sizes that follow state" layout:padded]
Pictures and drawings whose width reads a signal: each one is laid out again as the signal changes, as a box is.

[preview "Sizes that follow state" snapshot:both]
follow_state

[play]
const DRAWN: [&str; 6] = ["Badge", "Dot", "Hook", "Disc", "Tile", "Panel"];
let widths = |canvas: &telar::preview::Play| -> Result<Vec<f32>, PlayError> {
    DRAWN
        .iter()
        .map(|name| {
            Ok(canvas
                .find(&by_role(Role::Drawing).named(*name))?
                .rect
                .width)
        })
        .collect()
};
let corner = |canvas: &telar::preview::Play| {
    canvas
        .frame()
        .commands
        .iter()
        .find_map(|command| match command {
            telar::DrawCommand::PushClip { radius, .. } if radius.top_left > 0.0 => {
                Some(radius.top_left)
            }
            _ => None,
        })
};
let small = (widths(canvas)?, corner(canvas));
canvas.click(by_role(Role::Button).named("Change the size"))?;
let large = (widths(canvas)?, corner(canvas));
let grid = canvas.frame().grid;
let laid_out = |side: f32| (vec![grid.snap_size_x(side); DRAWN.len()], Some(side / 4.0));
if small != laid_out(36.0) || large != laid_out(72.0) {
    return Err(PlayError::new(format!(
        "every drawing is as wide as the signal it reads, in whole steps of {grid:?}: {small:?} then {large:?}"
    )));
}
