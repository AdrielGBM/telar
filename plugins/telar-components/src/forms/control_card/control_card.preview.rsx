[logic]
use telar::Role;
use telar::preview::by_role;

[previews "Forms/Control card" layout:centered]
A card that is the frame of the radio, checkbox or switch it holds, for a choice that needs more than its name: the control's label is its title and the card's description stands under it. A press anywhere on the card is a press on the control, and the card draws its focus ring and, while it is chosen, its frame in the control's tone.

[preview "Default" signals(description:Some(String::from("Control card"))) matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
control_card description:description width:320
    checkbox label:"Checkbox" selected:(signal(true))

[play]
let checkbox = by_role(Role::CheckBox).named("Checkbox");
canvas.expect_described(checkbox.clone(), "Control card")?;
canvas.click(checkbox.clone())?;
canvas.expect_toggled(checkbox.clone(), false)?;
canvas.let_go();

[preview "A switch" matrix:themes]
control_card description:"Dims the canvas behind the artboards" icon:"lucide:moon" width:360
    switch label:"Dark canvas" selected:(signal(false))

[play]
let share = by_role(Role::Switch).named("Dark canvas");
canvas.click(share.clone())?;
canvas.expect_toggled(share.clone(), true)?;
canvas.let_go();

[preview "Disabled" matrix:themes]
control_card description:"Only the file's owner can change it" width:320
    checkbox label:"Allow comments" selected:(signal(true)) disabled:true

[play]
let comments = by_role(Role::CheckBox).named("Allow comments");
canvas.expect_disabled(comments.clone(), true)?;
canvas.expect_toggled(comments, true)?;
canvas.expect_accessible()?;
