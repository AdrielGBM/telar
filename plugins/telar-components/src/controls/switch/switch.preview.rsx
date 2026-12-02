[logic]
use telar::Role;
use telar::preview::by_role;

const DIGEST_ERROR: &str = "Turn on the daily digest to stay on the team channel";

[previews "Controls/Switch" layout:centered]
A switch turns a setting on or off, applying at once; use a `checkbox` for a choice confirmed with others. The track and its words are one control: a press on its label or its description flips it too.

[preview "Default" args(selected:true) matrix:[(mode size) (mode tone)]]
switch label:"Notifications" selected:selected tone:accent size:regular label_hidden:false disabled:false on_toggle:(|_| {})

[play]
let notifications = by_role(Role::Switch).named("Notifications");
canvas.expect_toggled(notifications.clone(), true)?;
canvas.click(notifications.clone())?;
canvas.expect_toggled(notifications.clone(), false)?;
canvas.expect_action("on_toggle", 1)?;
canvas.click_outside(notifications)?;

[preview "Disabled" matrix:themes]
switch label:"Notifications" selected:(signal(true)) disabled:true on_toggle:(|_| {})

[play]
let notifications = by_role(Role::Switch).named("Notifications");
canvas.expect_disabled(notifications.clone(), true)?;
canvas.expect_toggled(notifications, true)?;
canvas.expect_action("on_toggle", 0)?;
canvas.expect_accessible()?;

[preview "In a field" values(digest:signal(false)) tags:[stateful] matrix:themes]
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
