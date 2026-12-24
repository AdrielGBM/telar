[logic]
use std::io;
use std::sync::Arc;

use crate::{Mark, strings};
use telar::Role;
use telar::files::{FileFilter, PickedFile, PickedSource, Reply};
use telar::preview::by_role;

const REQUIRED_DESCRIPTION: &str = "A PDF of the signed contract";

struct Sample;

impl PickedSource for Sample {
    fn read(&self, reply: Reply<io::Result<Vec<u8>>>) {
        reply(Ok(Vec::new()));
    }
}

fn picked(name: &str, size: u64) -> PickedFile {
    PickedFile::new(name, Some(size), Arc::new(Sample))
}

fn gallery() -> Vec<PickedFile> {
    vec![
        picked("harbor-at-dawn.jpg", 2_480_000),
        picked("lighthouse.png", 812_000),
        picked("map-sketch.svg", 14_300),
    ]
}

[previews "Controls/File input" layout:padded]
A field files are picked into through the platform's file picker, naming what was picked in its frame and, for several, listing each with its size and a button that removes it.

[preview "Default" tags:[stateful] matrix:[(mode size) (mode (dir locale):[(ltr en) (rtl ar)])]]
file_input label:"File input" filters:(vec![FileFilter::new("PDF", &["pdf"])]) size:regular tone:ink disabled:false width:300

[play]
let [nothing, choose, clear] = [
    strings::NO_FILE_CHOSEN,
    strings::CHOOSE_FILE,
    strings::CLEAR,
]
.map(|key| canvas.within(|| strings::text(key)));
let choose = by_role(Role::Button).named(choose);
canvas.click(by_role(Role::Label).named("File input"))?;
canvas.expect_focused(choose.clone())?;
canvas.click_outside(choose.clone())?;
canvas.expect_text(&nothing)?;
canvas.expect(choose)?;
canvas.expect_absent(by_role(Role::Button).named(clear))?;

[preview "One file" values(contract:signal(vec![picked("signed-contract.pdf", 184_000)])) tags:[stateful] matrix:themes]
file_input label:"Contract" value:contract width:300

[play]
canvas.expect_text("signed-contract.pdf")?;
canvas.click(by_role(Role::Button).named("Clear"))?;
canvas.expect_text("No file chosen")?;

[preview "Several files" values(photos:signal(gallery())) tags:[stateful] matrix:themes]
file_input label:"Photos" value:photos multiple width:340

[play]
canvas.expect_text("3 files")?;
canvas.expect_text("2.5 MB")?;
canvas.expect_text("15 KB")?;
canvas.click(by_role(Role::Button).named("Remove lighthouse.png"))?;
canvas.expect_text("2 files")?;
canvas.expect_no_text("lighthouse.png")?;

[preview "In a field" tags:[stateful] matrix:themes]
field description:REQUIRED_DESCRIPTION required
    file_input label:"Contract"

[play]
canvas.expect_described(
    by_role(Role::NamedGroup).named("Contract"),
    format!("Required. {REQUIRED_DESCRIPTION}").as_str(),
)?;
canvas.expect_text("No file chosen")?;

[preview "Leading and trailing" values(cover:signal(vec![picked("cover.png", 96_000)]), opened:signal(false)) tags:[stateful] matrix:themes]
file_input label:"Cover" value:cover tone:accent width:340
    glyph slot:"leading" shape:Mark::Search
    button slot:"trailing" label:(String::from(if opened.get() { "Opened" } else { "Preview" })) variant:ghost size:small on_press:(move |_| opened.set(true))

[play]
canvas.expect_text("cover.png")?;
canvas.click(by_role(Role::Button).named("Preview"))?;
canvas.expect(by_role(Role::Button).named("Opened"))?;
canvas.expect(by_role(Role::Button).named("Choose file"))?;

[preview "Disabled" matrix:themes]
file_input label:"Photos" value:(signal(gallery())) multiple disabled:true width:340

[play]
canvas.expect_disabled(by_role(Role::Button).named("Choose files"), true)?;
canvas.expect_disabled(by_role(Role::Button).named("Remove lighthouse.png"), true)?;
