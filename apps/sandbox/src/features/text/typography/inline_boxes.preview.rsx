[logic]
use crate::features::text::typography::inline_boxes::{InlineBoxesProps, inline_boxes};

[previews "Sandbox/Boxes among the words" layout:padded]
A key cap and a button set among a paragraph's words, standing on its lines and pressed where they stand.

[preview "Boxes among the words"]
inline_boxes

[play]
canvas.click(telar::preview::by_role(telar::Role::Button).named("Renew now"))?;
canvas.expect(telar::preview::by_text(
    " to keep it for another year, renewed 1 times so far.",
))?;
