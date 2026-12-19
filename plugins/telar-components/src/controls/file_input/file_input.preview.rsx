[logic]
use std::io;
use std::sync::Arc;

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

[preview "Default" tags:[stateful] matrix:[(mode size)]]
file_input label:"Contract" filters:(vec![FileFilter::new("PDF", &["pdf"])]) size:regular width:300

[play]
canvas.expect_text("No file chosen")?;
canvas.expect(by_role(Role::Button).named("Choose file"))?;
canvas.expect_absent(by_role(Role::Button).named("Clear"))?;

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
canvas.expect(by_role(Role::NamedGroup).named("Contract"))?;
canvas.expect_text("No file chosen")?;

[preview "Disabled" matrix:themes]
file_input label:"Photos" value:(signal(gallery())) multiple disabled:true width:340

[play]
canvas.expect_disabled(by_role(Role::Button).named("Choose files"), true)?;
canvas.expect_disabled(by_role(Role::Button).named("Remove lighthouse.png"), true)?;
