[logic]
use crate::LabelPlacement;
use telar::Role;
use telar::preview::by_role;

const DIGEST_ERROR: &str = "Turn on the daily digest to stay on the team channel";

[previews "Controls/Switch" layout:centered]
A switch turns a setting on or off, applying at once; use a `checkbox` for a choice confirmed with others. The track and its words are one control: a press on its label or its description flips it too.

[preview "Default" signals(selected:true) matrix:[(mode size) (mode tone) (mode (dir locale):[(ltr en) (rtl ar)])]]
switch label:"Switch" selected:selected tone:accent size:regular label_hidden:false disabled:false on_toggle:(|_| {})

[play]
let switch = by_role(Role::Switch).named("Switch");
canvas.expect_toggled(switch.clone(), true)?;
canvas.click(switch.clone())?;
canvas.expect_toggled(switch.clone(), false)?;
canvas.expect_action("on_toggle", 1)?;
canvas.click_outside(switch)?;

[preview "Disabled" matrix:themes]
switch label:"Notifications" selected:(signal(true)) disabled:true on_toggle:(|_| {})

[play]
let notifications = by_role(Role::Switch).named("Notifications");
canvas.expect_disabled(notifications.clone(), true)?;
canvas.expect_toggled(notifications, true)?;
canvas.expect_action("on_toggle", 0)?;
canvas.expect_accessible()?;

[preview "In a field" args(digest:signal(false)) tags:[stateful] matrix:themes]
field required description:"Sent every morning at nine" error:(if digest.get() { None } else { Some(String::from(DIGEST_ERROR)) })
    switch label:"Daily digest" selected:digest

[play]
let digest = by_role(Role::Switch).named("Daily digest");
canvas.expect_required(digest.clone(), true)?;
canvas.expect_invalid(digest.clone(), true)?;
canvas.click(digest.clone())?;
canvas.expect_invalid(digest.clone(), false)?;
canvas.click_outside(digest)?;

[preview "With a description" matrix:themes]
switch label:"Snap to objects" description:"Edges and centers of nearby layers pull a dragged layer into line" selected:(signal(true)) width:280

[play]
let snapping = by_role(Role::Switch).named("Snap to objects");
canvas.expect_described(
    snapping.clone(),
    "Edges and centers of nearby layers pull a dragged layer into line",
)?;
canvas.click(snapping.clone())?;
canvas.expect_toggled(snapping, false)?;

[preview "Label above" matrix:themes]
switch label:"Snap to objects" label_placement:(LabelPlacement::Above) selected:(signal(true))

[play]
let control = by_role(Role::Switch).named("Snap to objects");
canvas.click(by_role(Role::Label).named("Snap to objects"))?;
canvas.expect_toggled(control.clone(), false)?;
canvas.click(control.clone())?;
canvas.expect_toggled(control, true)?;
