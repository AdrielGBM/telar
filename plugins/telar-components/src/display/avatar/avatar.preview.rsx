[logic]
use crate::previews::sample::portrait;
use crate::{AvatarTokens, metrics, strings};
use telar::preview::{by_role, by_text};
use telar::{ControlSize, ImageSource, Key, NamedKey, Role};

[style]
@squared
    radius: $theme.radius_item

[previews "Display/Avatar" layout:centered]
A picture of a person or a thing, with their initials in its place where there is no picture, named for a reader once by its `label`. An `indicator` on its corner says something of them that a reader hears too, and set in a `trigger` it is the control that opens a menu or a panel.

[preview "Default" matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
avatar label:"Avatar" size:regular indicator:"Online" indicator_tone:success

[play]
let named = canvas.within(|| {
    strings::text_with(
        strings::WITH_INDICATOR,
        &[("name", "Avatar"), ("indicator", "Online")],
    )
});
canvas.expect(by_role(Role::Drawing).named(named))?;
canvas.expect_text("A")?;
canvas.expect_absent(by_text("A"))?;

[preview "A picture" matrix:themes]
avatar label:"Mira Okafor" src:(portrait(0))

[play]
canvas.expect(by_role(Role::Drawing).named("Mira Okafor"))?;
canvas.expect_no_text("MO")?;

[preview "Without a picture" matrix:themes]
row gap:(metrics::gap_md(ControlSize::Regular))
    avatar label:"Tomás Rivera" src:(ImageSource::Failed)
    avatar label:"Leila Haddad"
    avatar label:"Dr. Ada Lovelace" initials:"AL"
    avatar label:"Brand assets" icon:"lucide:folder"

[play]
canvas.expect(by_role(Role::Drawing).named("Tomás Rivera"))?;
canvas.expect_text("TR")?;
canvas.expect_text("LH")?;
canvas.expect(by_role(Role::Drawing).named("Dr. Ada Lovelace"))?;
canvas.expect_text("AL")?;
canvas.expect(by_role(Role::Drawing).named("Brand assets"))?;
canvas.expect_no_text("BA")?;
canvas.expect_absent(by_text("TR"))?;

[preview "Still loading" matrix:themes]
avatar label:"Jun Park" src:(ImageSource::Loading)

[play]
canvas.expect(by_role(Role::Drawing).named("Jun Park"))?;
canvas.expect_no_text("JP")?;
canvas.advance(AvatarTokens::default().stand_in_delay())?;
canvas.expect_text("JP")?;

[preview "Indicators" matrix:themes]
row gap:(metrics::gap_lg(ControlSize::Regular))
    avatar label:"Mira Okafor" src:(portrait(0)) indicator:"Online" indicator_tone:success
    avatar label:"Tomás Rivera" indicator:"Away" indicator_tone:warning
    avatar label:"Leila Haddad" src:(portrait(2)) indicator:"Do not disturb" indicator_tone:danger
    avatar label:"Jun Park" indicator:"Offline" indicator_tone:neutral

[play]
canvas.expect(by_role(Role::Drawing).named("Mira Okafor, Online"))?;
canvas.expect(by_role(Role::Drawing).named("Tomás Rivera, Away"))?;
canvas.expect(by_role(Role::Drawing).named("Jun Park, Offline"))?;

[preview "Indicators with an icon" matrix:themes]
row gap:(metrics::gap_lg(ControlSize::Large))
    avatar label:"Mira Okafor" src:(portrait(0)) size:large indicator:"Away" indicator_tone:warning indicator_icon:"lucide:moon"
    avatar label:"Tomás Rivera" size:large indicator:"Approved the changes" indicator_tone:success indicator_icon:"lucide:check"

[play]
canvas.expect(by_role(Role::Drawing).named("Mira Okafor, Away"))?;
canvas.expect(by_role(Role::Drawing).named("Tomás Rivera, Approved the changes"))?;

[preview "Squared off" matrix:themes]
avatar @squared label:"Design system" icon:"lucide:layers" indicator:"3 editing" indicator_tone:info

[play]
canvas.expect(by_role(Role::Drawing).named("Design system, 3 editing"))?;

[preview "Opening a menu" matrix:themes]
menu
    avatar slot:"trigger" label:"Mira Okafor" src:(portrait(1))
    item label:"Profile"
    item label:"Preferences"
    separator
    item label:"Sign out"

[play]
let mira = by_role(Role::Button).named("Mira Okafor");
canvas.expect_expanded(mira.clone(), false)?;
canvas.click(mira.clone())?;
canvas.expect_expanded(mira.clone(), true)?;
canvas.expect(by_role(Role::MenuItem).named("Profile"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(mira.clone(), false)?;
canvas.expect_focused(mira.clone())?;
canvas.press(Key::Named(NamedKey::ArrowDown))?;
canvas.expect_expanded(mira.clone(), true)?;
canvas.expect_cursor(by_role(Role::MenuItem).named("Profile"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_expanded(mira, true)?;
canvas.expect_accessible()?;
