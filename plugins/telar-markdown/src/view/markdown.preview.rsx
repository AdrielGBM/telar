[logic]
use crate::strings;
use telar::preview::{by_role, by_text};
use telar::{ControlSize, HeadingLevel, Link, Role};
use telar_components::{ButtonProps, button, metrics};

const NOTE: &str = "The export takes **two steps**: group the layers, then run `atlas export`. See [the guide](https://example.com/guide) for the formats.\n";

const ELEMENTS: &str = "# Release 2.4\n\nAn *earlier* draft said **Friday**, then ~~Monday~~ `2.4.0-rc1`, and [the notes](https://example.com/notes) say why.[^why]\n\n## What changed\n\n1. Layers export at any scale\n2. The palette keeps its order\n   - by name\n   - by hue\n3. Two fixes\n\n### Before it ships\n\n- [x] Freeze the strings\n- [ ] Sign the builds\n\n> Ship it when it is boring.\n>\n> > And not before.\n\n> [!NOTE]\n> The old format still opens.\n\n> [!WARNING]\n> Files saved now do not open in 2.3.\n\n---\n\n![A poster of the release](https://example.com/poster.png)\n\nRaw <b>HTML</b> is words.\n\n[^why]: The signing keys arrived late.\n";

const REPLY: &str = "## Resizing the frame\n\nThe width is multiplied **twice**, so it drifts. Three things to change:\n\n1. Read `by` once\n2. Round at the end\n3. Keep the ratio\n\n```rust\nfn resize(frame: &mut Frame, by: f32) {\n    frame.width = (frame.width * by).round();\n    frame.height = (frame.height * by).round();\n}\n```\n\n| Size | Before | After |\n| :--- | ---: | ---: |\n| Small | 319.98 | 320 |\n| Large | 1279.9 | 1280 |\n\n> [!TIP]\n> The tests in *frame.rs* cover both.\n\nMore in [the guide](https://example.com/guide).\n";

const CODE: &str = "A command, in no language a block colors:\n\n```sh\natlas export poster.atlas --format png\n```\n\nSome Rust:\n\n```rust\n/// Half of `size`, rounded up.\nfn half(size: u32) -> u32 {\n    size.div_ceil(2)\n}\n```\n\nThe same line, changed:\n\n```diff\n@@ -2,3 +2,3 @@\n fn half(size: u32) -> u32 {\n-    size / 2\n+    size.div_ceil(2)\n }\n```\n\nAnd set in by four spaces:\n\n    one\n    two\n";

const TABLE: &str = "| Plan | Seats | What it adds |\n| :--- | ---: | :--- |\n| Free | 1 | Three projects, and *every* format |\n| Team | 10 | Shared palettes, `atlas.toml` in the repository, and a history of thirty days for each file |\n| Studio | 200 | Sign-in through [your own provider](https://example.com/sso) |\n\nMore columns than there is room for scroll sideways:\n\n| Monday the first | Tuesday the second | Wednesday the third | Thursday the fourth | Friday the fifth |\n| --- | --- | --- | --- | --- |\n| Layers | Palettes | Export | Signing | Release |\n";

const ARABIC: &str = "## خطة الإصدار\n\nينتهي **التجميد** يوم الأحد، ثم نشغّل `atlas export` ونراجع [الدليل](https://example.com/guide).\n\n1. تجميد النصوص\n2. توقيع الحزم\n\n> [!NOTE]\n> ما زالت الصيغة القديمة تُفتح.\n\nThis paragraph is in English, and keeps to the left.\n\n- قائمة\n  - وما فيها\n\n```rust\nlet ready = true;\n```\n\n| الخطة | المقاعد |\n| --- | ---: |\n| فريق | 10 |\n";

const STRANGER: &str = "Pay at [atlas.example](https://atlas.example.invalid/pay) or at [atlas.example/pay](https://atlas.example/pay).\n\nA link of a scheme nobody opens is words: [run this](javascript:alert(1)).\n\n<img src=\"https://example.com/seen.gif\">\n";

/// Twelve sections of a title, a paragraph and a list, longer than any window.
fn long_document() -> String {
    (1..=12)
        .map(|part| {
            format!(
                "## Part {part}\n\nWhat part {part} is about, in a paragraph long enough to run onto a second line in a column of ordinary width.\n\n- One point of part {part}\n- Another, with `code` in it\n\n"
            )
        })
        .collect()
}

/// As much of [`REPLY`] as its first `letters`.
fn arrived(letters: usize) -> String {
    REPLY.chars().take(letters).collect()
}

fn whole() -> usize {
    REPLY.chars().count()
}

[previews "Display/Markdown" layout:padded]
A Markdown text drawn with the catalog's pieces: a chat's reply, a note, a page of help. It takes the ink, the face and the size of the text around it, each of its blocks stays while it is there, and it can be read while it is still being written. Raw HTML is shown as it is written and no picture is fetched.

[preview "Default" matrix:themes]
col width:420
    markdown source:NOTE

[play]
canvas.expect_text("two steps")?;
canvas.expect_accessible()?;

[preview "Every element" matrix:themes viewport:560x1200]
col width:520
    markdown source:ELEMENTS

[play]
canvas.expect(by_role(Role::Heading(HeadingLevel::Two)).named("Release 2.4"))?;
canvas.expect(by_role(Role::Heading(HeadingLevel::Four)).named("Before it ships"))?;
canvas.expect(
    by_role(Role::NamedGroup).named(canvas.within(|| strings::text(strings::WARNING))),
)?;
canvas.expect_accessible()?;

[preview "A task to tick" signals(source:String::from("- [x] Freeze the strings\n- [ ] Sign the builds\n"))]
markdown source:$source on_task:(move |task| source.update(|source| source.replace_range(task.source, if task.checked { "[ ]" } else { "[x]" })))

[play]
let sign = by_role(Role::CheckBox).named("Sign the builds");
canvas.expect_toggled(sign.clone(), false)?;
canvas.click(sign.clone())?;
canvas.expect_toggled(sign, true)?;

[preview "A long document" viewport:560x600]
scroll width:520 height:560 a11y_label:"A long document"
    markdown source:(long_document())

[play]
canvas.expect(by_role(Role::Heading(HeadingLevel::Three)).named("Part 1"))?;
canvas.expect_accessible()?;

[preview "A streamed reply" signals(letters:120usize) viewport:560x480]
col width:520 height:440 gap:(metrics::gap_lg(ControlSize::Regular))
    row gap:(metrics::gap_md(ControlSize::Regular))
        button label:"Write on" on_press:(move |_| letters.set((letters.peek() + 12).min(whole())))
        button label:"Write it all" variant:soft on_press:(move |_| letters.set(whole()))
        button label:"Start again" variant:soft on_press:(move |_| letters.set(0))
    scroll grow:1 shrink:1 basis:0 min_height:0 follow_end
        markdown source:(arrived($letters)) streaming:($letters < whole())

[play]
let write = by_role(Role::Button).named("Write on");
for _ in 0..60 {
    canvas.click(write.clone())?;
    canvas.expect_no_text("```")?;
    canvas.expect_no_text("**")?;
}
canvas.expect(by_role(Role::Table))?;
canvas
    .expect(by_role(Role::NamedGroup).named(canvas.within(|| strings::text(strings::TIP))))?;
canvas.expect_accessible()?;

[preview "Written by a stranger"]
col width:520
    markdown source:STRANGER

[play]
canvas.expect(by_role(Role::Link(Link::default())).named("atlas.example/pay"))?;
canvas.expect_absent(by_role(Role::Link(Link::default())).named("run this"))?;
canvas.expect_accessible()?;

[preview "Code" matrix:themes viewport:560x900]
col width:520
    markdown source:CODE

[play]
canvas.expect(by_text("sh"))?;
canvas.expect(by_text("diff"))?;
canvas.expect_accessible()?;

[preview "Tables" matrix:themes viewport:560x520]
col width:520
    markdown source:TABLE

[play]
canvas.expect(by_role(Role::ColumnHeader).named("What it adds"))?;
canvas.expect(by_role(Role::ColumnHeader).named("Friday the fifth"))?;
canvas.expect_accessible()?;

[preview "Right to left" matrix:((dir locale):[(rtl ar)]) viewport:560x900]
col width:520
    markdown source:ARABIC

[play]
canvas.expect(by_role(Role::Heading(HeadingLevel::Three)).named("خطة الإصدار"))?;
canvas.expect_accessible()?;
