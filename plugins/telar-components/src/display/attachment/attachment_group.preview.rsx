[logic]
use std::io;
use std::sync::Arc;

use crate::previews::sample::sunset;
use crate::strings;
use telar::files::{PickedFile, PickedSource, Reply};
use telar::preview::by_role;
use telar::{Key, NamedKey, Role};

struct Sample;

impl PickedSource for Sample {
    fn read(&self, reply: Reply<io::Result<Vec<u8>>>) {
        reply(Ok(Vec::new()));
    }
}

fn picked(name: &str, size: u64) -> PickedFile {
    PickedFile::new(name, Some(size), Arc::new(Sample))
}

const FILES: [(&str, u64); 5] = [
    ("Brief.pdf", 248_000),
    ("Logo.svg", 14_300),
    ("Brand guidelines.pdf", 8_600_000),
    ("Export settings.json", 2_100),
    ("Fonts.zip", 3_400_000),
];

[previews "Display/Attachment group" layout:centered]
A row of attachments, the files attached to a message being written or to one sent, scrolled along where they run past its end: it comes to rest with an attachment at its start and fades its edges where there is more of it, running from the right right to left. A reader hears a list named by its label, each attachment an item of it; where nothing in it takes the keyboard, the row itself is a Tab stop named by that label, which the arrow keys scroll.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
attachment_group label:"Attachment group" width:360
    for (name, size) in FILES
        attachment file:(picked(&name, size)) on_remove:(|| {}) width:200

[play]
canvas.expect(by_role(Role::List).named("Attachment group"))?;
canvas.expect(by_role(Role::ListItem).named("Brief.pdf"))?;
canvas.tab()?;
let remove =
    canvas.within(|| strings::text_with(strings::REMOVE_FILE, &[("name", "Brief.pdf")]));
canvas.expect_focused(by_role(Role::Button).named(remove))?;
canvas.expect_accessible()?;

[preview "Nothing to press" matrix:themes]
attachment_group label:"Attached to this comment" width:360
    attachment label:"Poster.png" description:"1.2 MB" thumbnail:(sunset()) width:200
    for (name, size) in FILES
        attachment file:(picked(&name, size)) width:200

[play]
let row = by_role(Role::List).named("Attached to this comment");
canvas.expect(row)?;
canvas.tab()?;
let (forward, _) = canvas.line_arrows();
canvas.expect_focused(by_role(Role::ScrollArea).named("Attached to this comment"))?;
canvas.press(Key::Named(forward))?;
canvas.expect_accessible()?;

[preview "Tiles" matrix:themes]
attachment_group label:"Attached" width:360
    attachment label:"Poster.png" description:"1.2 MB" thumbnail:(sunset()) orientation:vertical on_remove:(|| {}) width:180
    for (name, size) in FILES
        attachment file:(picked(&name, size)) orientation:vertical on_remove:(|| {}) width:180

[play]
canvas.expect(by_role(Role::List).named("Attached"))?;
canvas.expect(by_role(Role::ListItem).named("Poster.png"))?;
canvas.expect_accessible()?;
