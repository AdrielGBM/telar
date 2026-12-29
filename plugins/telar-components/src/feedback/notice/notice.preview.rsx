[logic]
use crate::shared::Intent;
use crate::{ActionPlacement, NoticeTokens, metrics, strings};
use telar::preview::{by_role, by_text};
use telar::{Color, ControlSize, Key, NamedKey, Role, ThemeExtensions, ThemeTokens, Tone};

/// The built-in theme, its notices given a shape of the application's own.
#[derive(Clone)]
struct Shaped(NoticeTokens);

impl ThemeTokens for Shaped {
    fn register_extensions(&self, extensions: &mut ThemeExtensions) {
        extensions.insert(self.0.clone());
    }
}

fn action_under() -> Shaped {
    Shaped(NoticeTokens {
        action_placement: Some(ActionPlacement::Under),
        ..NoticeTokens::default()
    })
}

fn no_tile_and_a_larger_title() -> Shaped {
    Shaped(NoticeTokens {
        tile_hidden: Some(true),
        title_scale: Some(1.125),
        ..NoticeTokens::default()
    })
}

/// The purple a team's comments are marked in, a color no tone names.
const COMMENTS: Color = Color::rgb(0.49, 0.23, 0.93);

[previews "Feedback/Notice" layout:centered]
A notice within the page, standing where it is written, drawn as a toaster's notices are: an icon on a tile washed in its tone, the tone's own mark where it is given none, its title over its message, the control in its `action` at the end of the line, moving under what it says once a long title leaves it no room, and a Close that hides it where `open` is bound or `on_close` is set. The accent or a color of the caller's also runs a stripe along its start edge. What a tone means is never its color alone: a status tone draws its mark and a reader hears its word first. One already in the page is a note, read in its place; one that appears in answer to something the person did sets `announced` and is heard as it appears, a status or, for a warning and a danger, an alert.

[preview "Default" matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
notice tone:info title:"Notice" message:"A new version of “Poster” is ready." size:regular width:420 on_close:(|| {})
    button slot:"action" label:"Open" variant:outline size:small

[play]
let spoken = canvas.within(|| {
    Intent::of(Tone::Info).spoken(Some("Notice"), "A new version of “Poster” is ready.")
});
let close = canvas.within(|| strings::text(strings::CLOSE));
canvas.expect(by_text(spoken))?;
canvas.expect_absent(by_role(Role::Status))?;
canvas.expect_absent(by_role(Role::Alert))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Open"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named(close))?;
canvas.expect_accessible()?;

[preview "Tones" matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:420
    notice message:"“Poster” moved to Archive."
    notice tone:accent message:"Ada joined “Poster”."
    notice tone:info message:"A new version is available."
    notice tone:success title:"File saved" message:"Every change to “Poster” is in the cloud."
    notice tone:warning title:"Missing fonts" message:"“Poster” uses 2 fonts that are not installed."
    notice tone:danger title:"Export failed" message:"The PNG could not be written to “Exports”."

[play]
canvas.expect(by_text("“Poster” moved to Archive."))?;
canvas.expect(by_text("Ada joined “Poster”."))?;
canvas.expect(by_text("Information: A new version is available."))?;
canvas.expect(by_text(
    "Success: File saved. Every change to “Poster” is in the cloud.",
))?;
canvas.expect(by_text(
    "Warning: Missing fonts. “Poster” uses 2 fonts that are not installed.",
))?;
canvas.expect(by_text(
    "Error: Export failed. The PNG could not be written to “Exports”.",
))?;
canvas.expect_absent(by_role(Role::Status))?;
canvas.expect_absent(by_role(Role::Alert))?;
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.expect_accessible()?;

[preview "With an action" matrix:themes]
notice tone:danger title:"Export failed" message:"The PNG could not be written to “Exports”." width:420
    button slot:"action" label:"Retry" variant:outline size:small on_press:(move |_| actions.log("retry", Vec::new()))

[play]
canvas.expect(by_text(
    "Error: Export failed. The PNG could not be written to “Exports”.",
))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Retry"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_action("retry", 1)?;
canvas.expect_accessible()?;

[preview "A long title with an action" matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:420
    notice tone:warning message:"2 fonts are missing."
        button slot:"action" label:"Replace" variant:outline size:small
    notice tone:warning title:"“Poster” uses 2 fonts that are not installed on this computer" message:"Frames that use them export with a fallback."
        button slot:"action" label:"Replace fonts" variant:outline size:small

[play]
canvas.expect(by_text("Warning: 2 fonts are missing."))?;
canvas.expect(by_text(
    "Warning: “Poster” uses 2 fonts that are not installed on this computer. Frames that use them export with a fallback.",
))?;
canvas.expect(by_role(Role::Button).named("Replace fonts"))?;
canvas.expect_accessible()?;

[preview "Closable" signals(open:true) matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:420 align:start
    notice tone:info title:"Shortcuts" message:"Press ? to see every shortcut of the editor." open:open
    if !$open
        button label:"Show the tip again" variant:outline on_press:(move |_| open.set(true))

[play]
canvas.expect(by_text(
    "Information: Shortcuts. Press ? to see every shortcut of the editor.",
))?;
canvas.click(by_role(Role::Button).named("Close"))?;
canvas.expect_absent(by_text(
    "Information: Shortcuts. Press ? to see every shortcut of the editor.",
))?;
canvas.click(by_role(Role::Button).named("Show the tip again"))?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Close"))?;
canvas.press(Key::Named(NamedKey::Enter))?;
canvas.expect_absent(by_role(Role::Button).named("Close"))?;
canvas.click(by_role(Role::Button).named("Show the tip again"))?;
canvas.expect(by_text(
    "Information: Shortcuts. Press ? to see every shortcut of the editor.",
))?;
canvas.expect_accessible()?;

[preview "Appearing in answer to a submit" signals(saved:false, failed:false) matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:420
    row gap:(metrics::gap_sm(ControlSize::Regular))
        button label:"Save" on_press:(move |_| { failed.set(false); saved.set(true); })
        button label:"Export" variant:outline on_press:(move |_| { saved.set(false); failed.set(true); })
    if $saved
        notice announced tone:success title:"File saved" message:"Every change to “Poster” is in the cloud."
    if $failed
        notice announced tone:danger title:"Export failed" message:"The PNG could not be written to “Exports”."
            button slot:"action" label:"Retry" variant:outline size:small

[play]
canvas.expect_absent(by_role(Role::Status))?;
canvas.expect_absent(by_role(Role::Alert))?;
canvas.click(by_role(Role::Button).named("Save"))?;
canvas.expect(
    by_role(Role::Status)
        .named("Success: File saved. Every change to “Poster” is in the cloud."),
)?;
canvas.expect_absent(by_role(Role::Alert))?;
canvas.click(by_role(Role::Button).named("Export"))?;
canvas.expect(
    by_role(Role::Alert)
        .named("Error: Export failed. The PNG could not be written to “Exports”."),
)?;
canvas.expect_absent(by_role(Role::Status))?;
canvas.expect(by_role(Role::Button).named("Retry"))?;
canvas.expect_accessible()?;

[preview "A color of the caller's" matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:420
    notice tone:(Tone::from(COMMENTS)) title:"3 new comments" message:"Ada and Mira left comments on “Logo”." icon:"lucide:star"
    notice tone:(Tone::from(COMMENTS)) message:"Comments are on for this file."
        button slot:"action" label:"Turn off" variant:ghost tone:ink size:small

[play]
canvas.expect(by_text(
    "3 new comments. Ada and Mira left comments on “Logo”.",
))?;
canvas.expect(by_text("Comments are on for this file."))?;
canvas.expect_absent(by_role(Role::Status))?;
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.expect_accessible()?;

[preview "Pressed as a whole" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
col gap:(metrics::gap_md(ControlSize::Regular)) width:420
    notice title:"Mira Okafor" message:"Can you look at the last frame of “Poster”?" icon:"lucide:users" on_press:(move |_| actions.log("open", Vec::new()))
    notice tone:success title:"File saved" message:"Every change to “Poster” is in the cloud." on_close:(|| {}) on_press:(move |_| actions.log("open", Vec::new()))
        button slot:"action" label:"Share" variant:outline size:small on_press:(move |_| actions.log("share", Vec::new()))

[play]
let saved = canvas.within(|| {
    Intent::of(Tone::Success).spoken(
        Some("File saved"),
        "Every change to “Poster” is in the cloud.",
    )
});
canvas.click(by_role(Role::Button).named("Share"))?;
canvas.expect_action("share", 1)?;
canvas.expect_action("open", 0)?;
canvas.click(by_role(Role::Button).named(saved))?;
canvas.expect_action("open", 1)?;
canvas.expect_accessible()?;

[preview "Cut to a few lines" matrix:themes]
col gap:(metrics::gap_md(ControlSize::Regular)) width:420
    notice title:"Notes from the review of the summer fair poster, second round" title_max_lines:1 message:"The headline reads well now. The date is hard to find on a phone, so move it above the map, and the sponsors' logos still sit too close to the edge of the page to be printed without a margin." message_max_lines:2
    notice title:"Notes from the review of the summer fair poster, second round" message:"The headline reads well now. The date is hard to find on a phone, so move it above the map, and the sponsors' logos still sit too close to the edge of the page to be printed without a margin."

[play]
canvas.expect(by_text(
    "Notes from the review of the summer fair poster, second round. The headline reads well now. The date is hard to find on a phone, so move it above the map, and the sponsors' logos still sit too close to the edge of the page to be printed without a margin.",
))?;
canvas.expect_accessible()?;

[preview "Shaped by the theme" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
col gap:(metrics::gap_md(ControlSize::Regular)) width:420
    for theme in [action_under(), no_tile_and_a_larger_title()]
        col theme:theme gap:(metrics::gap_md(ControlSize::Regular))
            notice tone:warning message:"2 fonts are missing."
                button slot:"action" label:"Replace" variant:outline size:small
            notice tone:danger title:"Export failed" message:"The PNG could not be written to “Exports”."
                button slot:"action" label:"Retry" variant:outline size:small

[play]
canvas.expect(by_role(Role::Button).named("Replace").nth(1))?;
canvas.expect(by_role(Role::Button).named("Retry").nth(1))?;
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.expect_accessible()?;
