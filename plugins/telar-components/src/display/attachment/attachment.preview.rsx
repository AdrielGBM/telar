[logic]
use std::io;
use std::sync::Arc;

use crate::previews::sample::sunset;
use crate::{AttachmentStatus, Mark, strings};
use telar::files::{PickedFile, PickedSource, Reply};
use telar::preview::by_role;
use telar::{HeadingLevel, Key, Link, Location, NamedKey, Role};

struct Sample;

impl PickedSource for Sample {
    fn read(&self, reply: Reply<io::Result<Vec<u8>>>) {
        reply(Ok(Vec::new()));
    }
}

fn picked(name: &str, size: u64) -> PickedFile {
    PickedFile::new(name, Some(size), Arc::new(Sample))
}

/// A file of each kind the catalog draws a mark of its own for, and one of no kind it knows.
const KINDS: [(&str, u64); 6] = [
    ("Interview.mp3", 4_200_000),
    ("Launch teaser.mp4", 38_000_000),
    ("Brand assets.zip", 12_400_000),
    ("Quarterly report.pdf", 860_000),
    ("Budget.xlsx", 96_000),
    ("Poster.fig", 18_000_000),
];

[previews "Display/Attachment" layout:centered]
A file or a picture attached, to a message being written, in a thread or in a list of uploads: a card laid out as a row, its thumbnail or the mark for its kind at its start, its name with its size under it, and its buttons at its end, or a tile with its picture across its top. Handed a picked file it says what the file says of itself. Its status says where it stands in words as well as looks: a name that shimmers over "Uploading…" or "Processing…", and on a failure the danger tone over why. A bound status is heard as it changes. Pressed as a whole it is one link or button, its remove and retry buttons named for the file.

[preview "Default" matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
attachment label:"Attachment" description:"2.4 MB" size:regular on_remove:(|| {}) width:300

[play]
canvas.expect(by_role(Role::NamedGroup).named("Attachment"))?;
canvas.expect_absent(by_role(Role::Heading(HeadingLevel::Three)))?;
canvas.expect_text("2.4 MB")?;
canvas.tab()?;
let remove =
    canvas.within(|| strings::text_with(strings::REMOVE_FILE, &[("name", "Attachment")]));
canvas.expect_focused(by_role(Role::Button).named(remove))?;
canvas.expect_accessible()?;

[preview "An icon" matrix:themes]
col gap:12 width:300
    attachment label:"Brand guidelines" description:"Shared from the team's library" icon:"lucide:folder"
    attachment label:"Poster.fig" description:"18 MB" icon:Mark::File tone:accent

[play]
canvas.expect(by_role(Role::NamedGroup).named("Brand guidelines"))?;
canvas.expect(by_role(Role::NamedGroup).named("Poster.fig"))?;
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.expect_accessible()?;

[preview "Kinds of file" matrix:themes]
col gap:12 width:320
    for (name, size) in KINDS
        attachment file:(picked(&name, size))

[play]
for (name, _) in KINDS {
    canvas.expect(by_role(Role::NamedGroup).named(name))?;
}
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.expect_accessible()?;

[preview "A picture" matrix:themes]
attachment label:"Summer fair poster.png" description:"1.2 MB" thumbnail:(sunset()) on_remove:(|| {}) width:300

[play]
canvas.expect(by_role(Role::NamedGroup).named("Summer fair poster.png"))?;
canvas.expect_absent(by_role(Role::Drawing))?;
canvas.expect(by_role(Role::Button).named("Remove Summer fair poster.png"))?;
canvas.expect_accessible()?;

[preview "Vertical" matrix:themes]
row gap:12 align:start
    attachment label:"Poster.png" description:"1.2 MB" thumbnail:(sunset()) orientation:vertical on_remove:(|| {}) width:180
    attachment file:(picked("Brief.pdf", 248_000)) orientation:vertical on_remove:(|| {}) width:180

[play]
canvas.expect(by_role(Role::NamedGroup).named("Poster.png"))?;
canvas.expect(by_role(Role::NamedGroup).named("Brief.pdf"))?;
canvas.expect_text("248 KB")?;
canvas.expect_accessible()?;

[preview "Statuses" matrix:themes]
col gap:12 width:320
    attachment file:(picked("Logo.svg", 14_300)) status:AttachmentStatus::Idle on_remove:(|| {})
    attachment file:(picked("Poster.png", 1_240_000)) status:AttachmentStatus::Uploading on_remove:(|| {})
    attachment file:(picked("Brand guidelines.pdf", 8_600_000)) status:AttachmentStatus::Processing on_remove:(|| {})
    attachment file:(picked("Cover.tiff", 64_000_000)) status:AttachmentStatus::Failed error:"Files over 50 MB cannot be sent" on_retry:(|| {}) on_remove:(|| {})
    attachment file:(picked("Export settings.json", 2_100)) status:AttachmentStatus::Done on_remove:(|| {})

[play]
canvas.expect_text("15 KB")?;
canvas.expect_text("Uploading…")?;
canvas.expect_text("Processing…")?;
canvas.expect_text("Files over 50 MB cannot be sent")?;
canvas.expect(by_role(Role::Button).named("Retry Cover.tiff"))?;
canvas.expect_absent(by_role(Role::Button).named("Retry Poster.png"))?;
canvas.expect_text("3 KB")?;
canvas.expect_accessible()?;

[preview "Progress" args(status:signal(AttachmentStatus::Uploading)) tags:[stateful] matrix:themes]
col gap:12 width:320
    attachment file:(picked("Poster.png", 1_240_000)) status:status progress:0.4 on_remove:(|| {})
            on_retry:(move || status.set(AttachmentStatus::Uploading))
    row gap:8
        button label:"Finish" variant:outline size:small on_press:(move |_| status.set(AttachmentStatus::Done))
        button label:"Fail" variant:outline size:small on_press:(move |_| status.set(AttachmentStatus::Failed))

[play]
let bar = by_role(Role::ProgressBar).named("Uploading Poster.png");
canvas.expect(bar.clone())?;
canvas.expect(by_role(Role::Status))?;
canvas.click(by_role(Role::Button).named("Fail"))?;
canvas.expect_absent(bar.clone())?;
canvas.expect_text("Upload failed")?;
canvas.click(by_role(Role::Button).named("Finish"))?;
canvas.expect_text("1.2 MB")?;
canvas.click(by_role(Role::Button).named("Fail"))?;
canvas.click(by_role(Role::Button).named("Retry Poster.png"))?;
canvas.expect(bar)?;
canvas.expect_accessible()?;

[preview "Sizes" matrix:themes]
col gap:12 width:320
    attachment file:(picked("Logo.svg", 14_300)) size:small on_remove:(|| {})
    attachment file:(picked("Logo.svg", 14_300)) size:regular on_remove:(|| {})
    attachment file:(picked("Logo.svg", 14_300)) size:large on_remove:(|| {})

[play]
for index in 0..3 {
    canvas.expect(by_role(Role::Button).named("Remove Logo.svg").nth(index))?;
}
canvas.expect_accessible()?;

[preview "As a link" matrix:themes]
attachment file:(picked("Brief.pdf", 248_000)) to:(Location::root().segment("brief")) on_remove:(|| {}) width:300

[play]
let brief = by_role(Role::Link(Link::default())).named("Brief.pdf");
canvas.expect_described(brief.clone(), "248 KB")?;
canvas.click(brief.clone())?;
canvas.expect_followed(Location::root().segment("brief"))?;
canvas.click_outside(brief.clone())?;
canvas.tab()?;
canvas.expect_focused(brief)?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Remove Brief.pdf"))?;
canvas.expect_accessible()?;

[preview "Opening a dialog" args(open:signal(false)) tags:[stateful] matrix:themes]
dialog open:open title:"Summer fair poster.png" description:"1.2 MB, attached by Mira Okafor."
    attachment slot:"trigger" label:"Summer fair poster.png" description:"1.2 MB" thumbnail:(sunset()) on_remove:(|| {}) width:300
    image src:(sunset()) alt:"A sunset over the sea" fit:cover width:100% height:200
    button slot:"footer" label:"Done" on_press:(move |_| open.set(false))

[play]
let poster = by_role(Role::Button).named("Summer fair poster.png");
canvas.expect_expanded(poster.clone(), false)?;
canvas.click(poster.clone())?;
canvas.expect(by_role(Role::Dialog).named("Summer fair poster.png"))?;
canvas.press(Key::Named(NamedKey::Escape))?;
canvas.expect_absent(by_role(Role::Dialog).named("Summer fair poster.png"))?;
canvas.expect_focused(poster)?;
canvas.tab()?;
canvas.expect_focused(by_role(Role::Button).named("Remove Summer fair poster.png"))?;
canvas.expect_accessible()?;

[preview "From a picked file" args(files:signal(vec![picked("Brief.pdf", 248_000), picked("Poster.png", 1_240_000)])) tags:[stateful] matrix:themes]
col gap:12 width:320
    for (at, file) in files.get().into_iter().enumerate().collect::<Vec<_>>() key (*at, file.name().to_string())
        let (at, file) = (at.peek(), file.peek())
        attachment file:file on_remove:(move || files.update(|files| { files.remove(at); }))

[play]
canvas.expect(by_role(Role::NamedGroup).named("Brief.pdf"))?;
canvas.expect_text("1.2 MB")?;
canvas.click(by_role(Role::Button).named("Remove Brief.pdf"))?;
canvas.expect_absent(by_role(Role::NamedGroup).named("Brief.pdf"))?;
canvas.expect(by_role(Role::NamedGroup).named("Poster.png"))?;
canvas.expect_accessible()?;

[preview "Inside a file input" args(photos:signal(vec![picked("Harbor at dawn.jpg", 2_480_000), picked("Map sketch.svg", 14_300)])) tags:[stateful] matrix:themes]
file_input label:"Photos" value:photos multiple width:340

[play]
canvas.expect(by_role(Role::ListItem).named("Harbor at dawn.jpg"))?;
canvas.expect_text("2.5 MB")?;
canvas.click(by_role(Role::Button).named("Remove Map sketch.svg"))?;
canvas.expect_absent(by_role(Role::ListItem).named("Map sketch.svg"))?;
canvas.expect_accessible()?;
