[logic]
use telar::Role;
use telar::preview::by_role;

[previews "Layout/Card" layout:centered]
A card sets apart what belongs together, inside the theme's border, with no fill and no shadow. It is no control: what it holds is read as it would be without it. For a card that is the frame of a radio, a checkbox or a switch, use a `control_card`.

[preview "Default" matrix:(mode size)]
card size:regular width:320
    heading text:"Card" level:3
    text "Version history keeps every save for 30 days."
    button label:"Open history"

[play]
canvas.expect_accessible()?;
canvas.click(by_role(Role::Button).named("Open history"))?;
