[logic]
use std::time::Duration;

use crate::HoverTokens;
use crate::previews::sample::portrait;
use telar::preview::{by_role, by_text};
use telar::{AnchorAlign, HeadingLevel, Key, Link, Location, NamedKey, Role, Side};

fn page(name: &'static str) -> Location {
    Location::root().segment(name)
}

fn link_named(name: &'static str) -> telar::preview::Query {
    by_role(Role::Link(Link::default())).named(name)
}

fn open_delay(canvas: &telar::preview::Play) -> Duration {
    canvas.within(HoverTokens::current).open_delay()
}

fn leave_delay(canvas: &telar::preview::Play) -> Duration {
    canvas.within(HoverTokens::current).leave_delay()
}

[previews "Overlays/Hover card" layout:centered]
A card of rich content about its trigger, a person behind a link or an avatar, shown beside it once the pointer has rested on it, or the keyboard, and held by a long press on touch. The trigger's press still does its own thing. The pointer crossing into the card keeps it, and moving on to another card's trigger hands over at once. What it holds is extra, which a reader or a keyboard that never waits never meets: everything in it must be reachable another way. Use a `tooltip` for words alone and a `popover` for controls opened by a press.

[preview "Default" viewport:720x320 matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
hover_card label:"Hover card" side:Side::Below align:AnchorAlign::Center size:regular
    link slot:"trigger" label:"Hover card" to:(page("hover-card"))
    text "What the link leads to, at a glance."

[play]
let card = by_role(Role::Dialog).named("Hover card");
let words = by_text("What the link leads to, at a glance.");
canvas.hover(link_named("Hover card"))?;
canvas.expect_absent(card.clone())?;
canvas.advance(open_delay(canvas))?;
canvas.expect_inside(words.clone(), card.clone())?;
canvas.hover(words)?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect(card.clone())?;
canvas.click(link_named("Hover card"))?;
canvas.expect_followed(page("hover-card"))?;
canvas.expect(card)?;
canvas.expect_accessible()?;

[preview "On each side" viewport:720x400 matrix:themes]
row gap:24
    hover_card label:"Above" side:Side::Above
        link slot:"trigger" label:"Above" to:(page("above"))
        text "Opens above its link."
    hover_card label:"Below" side:Side::Below
        link slot:"trigger" label:"Below" to:(page("below"))
        text "Opens below its link."
    hover_card label:"Start" side:Side::Start
        link slot:"trigger" label:"Start" to:(page("start"))
        text "Opens before its link."
    hover_card label:"End" side:Side::End
        link slot:"trigger" label:"End" to:(page("end"))
        text "Opens after its link."

[play]
canvas.hover(link_named("Above"))?;
canvas.advance(open_delay(canvas))?;
canvas.expect(by_role(Role::Dialog).named("Above"))?;
canvas.hover(link_named("Below"))?;
canvas.expect(by_role(Role::Dialog).named("Below"))?;
canvas.expect_absent(by_role(Role::Dialog).named("Above"))?;
canvas.hover(link_named("Start"))?;
canvas.expect(by_role(Role::Dialog).named("Start"))?;
canvas.hover(link_named("End"))?;
canvas.expect(by_role(Role::Dialog).named("End"))?;
canvas.expect_absent(by_role(Role::Dialog).named("Start"))?;

[preview "The delays" viewport:720x320 matrix:themes]
hover_card label:"Version 12" open_delay:(Duration::from_millis(1200))
    link slot:"trigger" label:"Version 12" to:(page("version-12"))
    text "Saved by Mira Okafor, 2 hours ago."
    text "Logo resized, and 3 layers renamed." color:$theme.muted

[play]
let card = by_role(Role::Dialog).named("Version 12");
let theme_wait = open_delay(canvas);
canvas.hover(link_named("Version 12"))?;
canvas.advance(theme_wait)?;
canvas.expect_absent(card.clone())?;
canvas.advance(Duration::from_millis(1200).saturating_sub(theme_wait))?;
canvas.expect(card.clone())?;
canvas.let_go();
canvas.advance(leave_delay(canvas) / 2)?;
canvas.expect(card.clone())?;
canvas.advance(leave_delay(canvas))?;
canvas.expect_absent(card.clone())?;
canvas.hover(link_named("Version 12"))?;
canvas.advance(Duration::from_millis(1200))?;
canvas.expect(card)?;

[preview "A profile behind a link" viewport:720x400 matrix:themes]
row gap:8 align:center
    row gap:4 align:center
        text "Last edited by"
        hover_card label:"Mira Okafor"
            link slot:"trigger" label:"Mira Okafor" to:(page("mira"))
            row gap:12 align:center
                avatar label:"Mira Okafor" src:(portrait(0)) size:large
                col gap:2
                    heading text:"Mira Okafor" level:HeadingLevel::Four
                    text "Product designer, Lisbon" color:$theme.muted
            text "Leads the brand refresh. Edited Logo and Frame 1 this week."
            link label:"See her edits" to:(page("mira-edits"))
    button label:"Restore" variant:outline size:small

[play]
let card = by_role(Role::Dialog).named("Mira Okafor");
canvas.hover(link_named("Mira Okafor"))?;
canvas.advance(open_delay(canvas))?;
canvas.expect_inside(by_role(Role::Drawing).named("Mira Okafor"), card.clone())?;
canvas.expect_inside(
    by_role(Role::Heading(HeadingLevel::Four)).named("Mira Okafor"),
    card.clone(),
)?;
canvas.hover(link_named("See her edits"))?;
canvas.click(link_named("See her edits"))?;
canvas.expect_followed(page("mira-edits"))?;
canvas.expect(card.clone())?;
canvas.hover(by_role(Role::Button).named("Restore"))?;
canvas.advance(leave_delay(canvas))?;
canvas.expect_absent(card.clone())?;
canvas.let_go();
canvas.tab()?;
canvas.expect_focused(link_named("Mira Okafor"))?;
canvas.expect_absent(card.clone())?;
canvas.advance(open_delay(canvas))?;
canvas.expect(card.clone())?;
canvas.tab()?;
canvas.expect_focused(link_named("See her edits"))?;
canvas.expect(card.clone())?;
canvas.expect_accessible()?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(card.clone())?;
canvas.expect_focused(link_named("Mira Okafor"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Restore"))?;
canvas.hover(link_named("Mira Okafor"))?;
canvas.advance(open_delay(canvas))?;
canvas.expect(card)?;

[preview "A long press" viewport:720x320 matrix:themes]
hover_card label:"Mira Okafor"
    link slot:"trigger" label:"Mira Okafor" to:(page("mira"))
    row gap:12 align:center
        avatar label:"Mira Okafor" src:(portrait(0))
        text "Product designer, Lisbon"

[play]
let card = by_role(Role::Dialog).named("Mira Okafor");
canvas.long_press(link_named("Mira Okafor"))?;
canvas.expect(card.clone())?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect(card.clone())?;
canvas.click_outside(card.clone())?;
canvas.expect_absent(card.clone())?;
canvas.long_press(link_named("Mira Okafor"))?;
canvas.expect(card)?;

[preview "On a narrow window" viewport:360x640]
hover_card label:"Mira Okafor"
    link slot:"trigger" label:"Mira Okafor" to:(page("mira"))
    row gap:12 align:center
        avatar label:"Mira Okafor" src:(portrait(0)) size:large
        col gap:2
            heading text:"Mira Okafor" level:HeadingLevel::Four
            text "Product designer, Lisbon" color:$theme.muted
    text "Leads the brand refresh. Edited Logo and Frame 1 this week."

[play]
let card = by_role(Role::Dialog).named("Mira Okafor");
canvas.hover(link_named("Mira Okafor"))?;
canvas.advance(Duration::from_secs(1))?;
canvas.expect_absent(card.clone())?;
canvas.long_press(link_named("Mira Okafor"))?;
canvas.expect(card.clone())?;
canvas.click_outside(card.clone())?;
canvas.expect_absent(card.clone())?;
canvas.long_press(link_named("Mira Okafor"))?;
canvas.expect(card)?;
canvas.expect_accessible()?;

[preview "Right to left" viewport:720x320 dir:rtl]
hover_card label:"Logo" side:Side::End align:AnchorAlign::Start
    link slot:"trigger" label:"Logo" to:(page("logo"))
    text "A component used in 4 files."
    text "Last changed by Mira Okafor." color:$theme.muted

[play]
canvas.hover(link_named("Logo"))?;
canvas.advance(open_delay(canvas))?;
canvas.expect(by_role(Role::Dialog).named("Logo"))?;
canvas.expect_accessible()?;
