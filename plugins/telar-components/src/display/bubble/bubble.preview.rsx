[logic]
use crate::metrics;
use crate::{BubbleAlign, HoverTokens, ReactionsSide, strings};
use telar::preview::{by_role, by_text};
use telar::{ControlSize, Key, Link, Location, NamedKey, Role, Side, external};

[previews "Display/Bubble" layout:centered]
Words, or short content, framed as said by someone: a message in a conversation, a quoted reply, a suggested answer. It is as wide as what it holds, up to a share of the width it is placed in, at the start of that width or at its end. Its look is a variant and a tone, as a button's is; a tone's meaning is never its color alone, so a danger bubble says what went wrong in its words. Pressed as a whole it is a link or a button named by its words. Its reactions straddle its top or bottom edge, heard once as one picture when they are not buttons.

[preview "Default" matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
bubble size:regular max_width:280 reactions_label:"heart"
    text "Bubble"
    tag slot:"reactions" label:"♥ 2" size:small variant:solid tone:neutral

[play]
canvas.expect(by_text("Bubble"))?;
canvas
    .expect(by_role(Role::Drawing).named(
        canvas.within(|| strings::text_with(strings::REACTIONS, &[("names", "heart")])),
    ))?;
canvas.expect_absent(by_text("♥ 2"))?;
canvas.expect_accessible()?;

[preview "Variants and tones" matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:360
    bubble
        text "Solid accent"
    bubble variant:soft tone:neutral
        text "Soft neutral"
    bubble variant:outline tone:neutral
        text "Outline neutral"
    bubble variant:ghost tone:neutral
        text "Ghost neutral"
    bubble variant:soft tone:success
        text "Soft success: “Poster” is exported."
    bubble variant:soft tone:danger
        text "Soft danger: “Logo.svg” could not be uploaded."

[play]
canvas.expect(by_text("Ghost neutral"))?;
canvas.expect(by_text("Soft danger: “Logo.svg” could not be uploaded."))?;
canvas.expect_accessible()?;

[preview "Alignment" matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:360
    bubble variant:soft tone:neutral
        text "Can you export the logo as an SVG?"
    bubble align:BubbleAlign::End
        text "Sure, give me a minute to group the layers first."

[play]
canvas.expect(by_text("Can you export the logo as an SVG?"))?;
canvas.expect(by_text("Sure, give me a minute to group the layers first."))?;
canvas.expect_accessible()?;

[preview "A group" matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:360
    bubble_group
        bubble variant:soft tone:neutral
            text "The logo is on the “Brand” page."
        bubble variant:soft tone:neutral
            text "Frame 1, top left."
    bubble_group
        bubble align:BubbleAlign::End
            text "Found it."
        bubble align:BubbleAlign::End
            text "Exporting it now."
        bubble align:BubbleAlign::End
            text "Sent to the print team."

[play]
canvas.expect(by_text("Frame 1, top left."))?;
canvas.expect(by_text("Sent to the print team."))?;
canvas.expect_absent(by_role(Role::Group))?;
canvas.expect_accessible()?;

[preview "A link and a button" matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:360
    bubble variant:soft tone:neutral to:(Location::root().segment("poster"))
        text "Open “Poster” in the editor"
    bubble variant:outline tone:neutral to:(external("https://example.com/colors"))
        text "The print team's palette"
    bubble align:BubbleAlign::End on_press:(move |_| actions.log("suggestion", Vec::new()))
        text "Group selection"

[play]
let poster = by_role(Role::Link(Link::default())).named("Open “Poster” in the editor");
let palette =
    by_role(Role::Link(Link::default())).named("The print team's palette (external link)");
let suggestion = by_role(Role::Button).named("Group selection");
canvas.tab()?;
canvas.expect_focused(poster.clone())?;
canvas.tab()?;
canvas.expect_focused(palette)?;
canvas.tab()?;
canvas.expect_focused(suggestion.clone())?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("suggestion", 1)?;
canvas.click(suggestion)?;
canvas.expect_action("suggestion", 2)?;
canvas.click(poster)?;
canvas.expect_followed(Location::root().segment("poster"))?;
canvas.expect_accessible()?;

[preview "Reactions above and below" matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:360
    bubble variant:soft tone:neutral reactions_side:ReactionsSide::Above reactions_label:"plus one"
        text "The new palette is in “Brand colors”."
        tag slot:"reactions" label:"+1" size:small variant:solid tone:neutral
    bubble align:BubbleAlign::End reactions_label:"heart, plus one" reactions_more:8
        text "Love it, applying it to “Poster” now."
        tag slot:"reactions" label:"♥ +1 10" size:small variant:solid tone:neutral
    bubble variant:soft tone:neutral
        text "Thanks!"

[play]
canvas.expect(by_role(Role::Drawing).named("Reactions: plus one"))?;
canvas.expect(by_role(Role::Drawing).named("Reactions: heart, plus one and 8 more"))?;
canvas.expect_absent(by_text("♥ +1 10"))?;
canvas.expect_accessible()?;

[preview "Reactions as buttons" signals(hearted:true agreed:false) tags:[stateful] matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:360
    bubble variant:soft tone:neutral
        text "Moved the logo to Frame 2."
        row slot:"reactions" gap:(metrics::gap_xs(ControlSize::Small))
            button label:(if $hearted { "♥ 3" } else { "♥ 2" }) size:small variant:soft selected:hearted
            button label:(if $agreed { "+1 2" } else { "+1 1" }) size:small variant:soft selected:agreed

[play]
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("♥ 3"))?;
canvas.expect_toggled(by_role(Role::Button).named("♥ 3"), true)?;
canvas.tab()?;
canvas.press(Key::Named(NamedKey::Space))?;
canvas.expect_toggled(by_role(Role::Button).named("+1 2"), true)?;
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.expect_accessible()?;

[preview "Show more" signals(open:false) tags:[stateful] matrix:themes]
bubble variant:soft tone:neutral width:360
    text "Exported “Poster” to PNG, SVG and PDF. The PNG is at 2x, the SVG keeps its text as text."
    collapsible open:open
        button slot:"trigger" label:(if $open { "Show less" } else { "Show more" }) size:small variant:ghost tone:ink align_self:start
        text "The PDF embeds both fonts, and the bleed is 3 mm on every side, as the print team asked."

[play]
let more = by_role(Role::Button).named("Show more");
canvas.expect_absent(by_text(
    "The PDF embeds both fonts, and the bleed is 3 mm on every side, as the print team asked.",
))?;
canvas.click(more)?;
canvas.expect(by_text(
    "The PDF embeds both fonts, and the bleed is 3 mm on every side, as the print team asked.",
))?;
canvas.expect_expanded(by_role(Role::Button).named("Show less"), true)?;
canvas.expect_accessible()?;

[preview "When it was read" matrix:themes]
col width:360
    bubble align:BubbleAlign::End
        tooltip text:"Read at 10:42"
            text "Sent to the print team."

[play]
let open_delay = canvas
    .canvas()
    .with_entered(HoverTokens::current)
    .open_delay();
canvas.hover(by_text("Sent to the print team."))?;
canvas.advance(open_delay)?;
canvas.expect_text("Read at 10:42")?;

[preview "A failure's full error" args(open:signal(false)) tags:[stateful] matrix:themes]
popover control:open label:"Not sent" side:Side::Below
    bubble slot:"trigger" align:BubbleAlign::End variant:soft tone:danger
        text "Not sent: “Logo.svg” is over 20 MB. Press for details."
    text "The upload stopped at 20 MB, the most a message can carry. Export the logo at a smaller size, or share it from the file's link."

[play]
let failed =
    by_role(Role::Button).named("Not sent: “Logo.svg” is over 20 MB. Press for details.");
canvas.expect_expanded(failed.clone(), false)?;
canvas.click(failed.clone())?;
canvas.expect_expanded(failed.clone(), true)?;
canvas.expect(by_role(Role::Dialog).named("Not sent"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_expanded(failed.clone(), false)?;
canvas.expect_focused(failed)?;
canvas.expect_accessible()?;
