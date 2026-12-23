[logic]
use crate::shared;
use telar::preview::by_role;
use telar::{ControlSize, Link, Location, Role, external};

[previews "Navigation/Link" layout:centered]
A link goes somewhere: a page of the application, a place on this one, or an address outside it. Use a `button` for what acts here instead.

[preview "Default" matrix:[(mode tone) (mode (dir locale):[(ltr en) (rtl ar)])]]
link label:"Link" to:(Location::root().segment("guide")) current:false tone:accent

[play]
let link = by_role(Role::Link(Link::default())).named("Link");
canvas.click(link.clone())?;
canvas.expect_followed(Location::root().segment("guide"))?;
canvas.click_outside(link)?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Link(Link::default())).named("Link"))?;

[preview "Leaving the application" matrix:themes]
link label:"Copy as CSS reference" to:(external("https://example.com/css"))

[play]
let link = by_role(Role::Link(Link::default())).named("Copy as CSS reference (external link)");
canvas.click(link.clone())?;
canvas.expect_followed(external("https://example.com/css"))?;
canvas.click_outside(link)?;

[preview "In a navigation" matrix:themes]
row gap:(shared::gap_lg(ControlSize::Regular)) role:navigation a11y_label:"Editor"
    link label:"Design" to:(Location::root().segment("design")) current
    link label:"Prototype" to:(Location::root().segment("prototype"))
    link label:"Assets" to:(Location::root().segment("assets"))
        text "12" slot:"trailing" color:$theme.muted

[preview "In the text around it" matrix:themes]
col gap:(shared::gap_md(ControlSize::Regular))
    row align:center gap:(shared::gap_xs(ControlSize::Regular)) font_size:12 color:$theme.muted
        text "File saved."
        link label:"Open version history" to:(Location::root().segment("history")) tone:ink
    row align:center gap:(shared::gap_sm(ControlSize::Regular)) font_size:20
        text "Export failed."
        link label:"Try again" to:(Location::root().segment("export")) tone:danger
        link label:"Help center" icon:"lucide:info" to:(external("https://example.com/help")) tone:ink

[preview "As an icon" matrix:themes]
row align:center gap:(shared::gap_md(ControlSize::Regular))
    link label:"Open the layers panel" icon:"lucide:layers" to:(Location::root().segment("layers"))
    link label:"Help center" icon:"lucide:info" to:(external("https://example.com/help")) tone:ink

[play]
let layers = by_role(Role::Link(Link::default())).named("Open the layers panel");
let help = by_role(Role::Link(Link::default())).named("Help center (external link)");
canvas.expect_no_text("Open the layers panel")?;
canvas.hover(layers.clone())?;
canvas.advance(std::time::Duration::from_secs(1))?;
canvas.expect_text("Open the layers panel")?;
canvas.click(layers)?;
canvas.expect_followed(Location::root().segment("layers"))?;
canvas.click(help.clone())?;
canvas.expect_followed(external("https://example.com/help"))?;
canvas.click_outside(help)?;
canvas.expect_accessible()?;
