[logic]
use crate::document::Picture;
use crate::handed::{Citation, CodeBlock};
use crate::strings;
use std::sync::Arc;
use telar::preview::{by_role, by_text};
use telar::{ControlSize, HeadingLevel, ImageData, ImageSource, Link, LinkTarget, Role};
use telar_components::{
    ButtonProps, HoverCardProps, HoverTokens, LinkProps, button, hover_card, link, metrics,
};

const NOTE: &str = "The export takes **two steps**: group the layers, then run `atlas export`. See [the guide](https://example.com/guide) for the formats.\n";

const ELEMENTS: &str = "# Release 2.4\n\nAn *earlier* draft said **Friday**, then ~~Monday~~ `2.4.0-rc1`, and [the notes](https://example.com/notes) say why.[^why]\n\n## What changed\n\n1. Layers export at any scale\n2. The palette keeps its order\n   - by name\n   - by hue\n3. Two fixes\n\n### Before it ships\n\n- [x] Freeze the strings\n- [ ] Sign the builds\n\n> Ship it when it is boring.\n>\n> > And not before.\n\n> [!NOTE]\n> The old format still opens.\n\n> [!WARNING]\n> Files saved now do not open in 2.3.\n\n---\n\n![A poster of the release](https://example.com/poster.png)\n\nRaw <b>HTML</b> is words.\n\n[^why]: The signing keys arrived late.\n";

const REPLY: &str = "## Resizing the frame\n\nThe width is multiplied **twice**, so it drifts. Three things to change:\n\n1. Read `by` once\n2. Round at the end\n3. Keep the ratio\n\n```rust\nfn resize(frame: &mut Frame, by: f32) {\n    frame.width = (frame.width * by).round();\n    frame.height = (frame.height * by).round();\n}\n```\n\n| Size | Before | After |\n| :--- | ---: | ---: |\n| Small | 319.98 | 320 |\n| Large | 1279.9 | 1280 |\n\n> [!TIP]\n> The tests in *frame.rs* cover both.\n\nMore in [the guide](https://example.com/guide).\n";

const CODE: &str = "A command, in no language a block colors:\n\n```sh\natlas export poster.atlas --format png\n```\n\nSome Rust:\n\n```rust\n/// Half of `size`, rounded up.\nfn half(size: u32) -> u32 {\n    size.div_ceil(2)\n}\n```\n\nThe same line, changed:\n\n```diff\n@@ -2,3 +2,3 @@\n fn half(size: u32) -> u32 {\n-    size / 2\n+    size.div_ceil(2)\n }\n```\n\nAnd set in by four spaces:\n\n    one\n    two\n";

const TABLE: &str = "| Plan | Seats | What it adds |\n| :--- | ---: | :--- |\n| Free | 1 | Three projects, and *every* format |\n| Team | 10 | Shared palettes, `atlas.toml` in the repository, and a history of thirty days for each file |\n| Studio | 200 | Sign-in through [your own provider](https://example.com/sso) |\n\nMore columns than there is room for scroll sideways:\n\n| Monday the first | Tuesday the second | Wednesday the third | Thursday the fourth | Friday the fifth |\n| --- | --- | --- | --- | --- |\n| Layers | Palettes | Export | Signing | Release |\n";

const ARABIC: &str = "## خطة الإصدار\n\nينتهي **التجميد** يوم الأحد، ثم نشغّل `atlas export` ونراجع [الدليل](https://example.com/guide).\n\n1. تجميد النصوص\n2. توقيع الحزم\n\n> [!NOTE]\n> ما زالت الصيغة القديمة تُفتح.\n\nThis paragraph is in English, and keeps to the left.\n\n- قائمة\n  - وما فيها\n\n```rust\nlet ready = true;\n```\n\n| الخطة | المقاعد |\n| --- | ---: |\n| فريق | 10 |\n";

const STRANGER: &str = "Pay at [atlas.example](https://atlas.example.invalid/pay) or at [atlas.example/pay](https://atlas.example/pay).\n\nA link of a scheme nobody opens is words: [run this](javascript:alert(1)).\n\n<img src=\"https://example.com/seen.gif\">\n";

const SOURCES: &str = "The bridge opened in 1931 [the archive](https://archive.example/bridge), a year after the road did [a survey of the valley](https://survey.example/roads), and both were widened once [the archive](https://archive.example/bridge).[^late]\n\n[^late]: Work stopped for a winter.\n";

const CHART: &str = "Exports by format:\n\n```chart\nPNG 60\nSVG 30\nPDF 10\n```\n\n```rust\nlet scale = 2;\n```\n";

const PICTURES: &str = "![A sunset over the bay](https://img.example/sunset.png)\n\nThe one on its way keeps a place, with its words in it:\n\n![The bay at noon, from the tower](https://img.example/later.png)\n\nOne that cannot be had is a link: ![the bay at night](https://img.example/gone.png). Among words, ![a sun](https://img.example/sun.png) stands on the line, as does ![one on its way](https://img.example/later.png).\n\n[![The bay, in full](https://img.example/sunset.png)](https://photos.example/bay)\n";

const ARABIC_PICTURES: &str = "![غروب الشمس فوق الخليج](https://img.example/sunset.png)\n\nتحتفظ الصورة القادمة بمكانها:\n\n![الخليج ظهرًا من البرج](https://img.example/later.png)\n\nوما لا يمكن جلبه رابط: ![الخليج ليلًا](https://img.example/gone.png). وبين الكلمات ![شمس](https://img.example/sun.png) تقف على السطر، وكذلك ![صورة قادمة](https://img.example/later.png).\n";

/// A sun going down over water, `width` by `height`, worked out rather than fetched.
fn sunset(width: u32, height: u32) -> ImageSource {
    let middle = (width as f32 * 0.6, height as f32 * 0.55);
    let pixels = (0..width * height).flat_map(|at| {
        let (x, y) = ((at % width) as f32, (at / width) as f32);
        let down = y / height as f32;
        let from_sun = (x - middle.0).hypot(y - middle.1);
        if from_sun < height as f32 * 0.2 {
            [255, 214, 102, 255]
        } else if down < 0.7 {
            [
                (60.0 + 220.0 * down) as u8,
                (70.0 + 80.0 * down) as u8,
                140,
                255,
            ]
        } else {
            [34, 62, 96, 255]
        }
    });
    let picture = ImageData::new(pixels.collect(), width, height);
    ImageSource::Ready(Arc::new(picture.expect("every pixel is written")))
}

/// Where the picture of an address stands: here, on its way, or not to be had.
fn standing(picture: Picture) -> ImageSource {
    match &*picture.address {
        "https://img.example/sunset.png" => sunset(300, 120),
        "https://img.example/sun.png" => sunset(36, 24),
        "https://img.example/later.png" => ImageSource::Loading,
        _ => ImageSource::Failed,
    }
}

/// The place a citation goes to, as an application names it.
fn site_of(cited: &Citation) -> String {
    cited.site.as_deref().unwrap_or(&cited.words).to_owned()
}

/// The name and the share of each line of a chart.
fn bars(block: &CodeBlock) -> Vec<(String, f32)> {
    let lines = block.code.lines().filter_map(|line| line.split_once(' '));
    lines
        .filter_map(|(name, share)| Some((name.to_owned(), share.parse().ok()?)))
        .collect()
}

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
A Markdown text drawn with the catalog's pieces: a chat's reply, a note, a page of help. It takes the ink, the face and the size of the text around it, each of its blocks stays while it is there, and it can be read while it is still being written. Raw HTML is shown as it is written, and no picture is fetched unless the application says where it is.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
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

[preview "Pictures" matrix:themes viewport:560x720]
col width:420
    markdown source:PICTURES image_source:standing

[play]
canvas.expect(by_role(Role::Drawing).named("A sunset over the bay"))?;
canvas.expect(by_role(Role::Drawing).named("The bay at noon, from the tower"))?;
canvas.expect(by_role(Role::Link(Link::default())).named("the bay at night"))?;
canvas.expect(by_role(Role::Link(Link::default())).named("The bay, in full"))?;
canvas.expect_accessible()?;

[preview "Pictures right to left" matrix:((dir locale):[(rtl ar)]) viewport:560x480]
col width:420
    markdown source:ARABIC_PICTURES image_source:standing

[play]
canvas.expect(by_role(Role::Drawing).named("غروب الشمس فوق الخليج"))?;
canvas.expect_accessible()?;

[preview "Citations" matrix:themes viewport:720x240]
col width:420
    markdown source:SOURCES
        hover_card slot:"citation" with:cited label:(site_of(&$cited))
            link slot:"trigger" label:(site_of(&$cited)) to:(LinkTarget::of(move || cited.with(|cited| cited.destination.clone())))
            text "{site_of(&$cited)}"

[play]
let first = by_role(Role::Link(Link::default())).named("survey.example (external link)");
canvas.expect(first.clone())?;
canvas.hover(first)?;
canvas.advance(canvas.within(HoverTokens::current).open_delay())?;
canvas.expect(by_role(Role::Dialog).named("survey.example"))?;
canvas.expect_accessible()?;

[preview "A chart in place of its code" matrix:themes viewport:560x420]
col width:420
    markdown source:CHART is_own_code_block:(|info| &*info == "chart")
        col slot:"code_block" with:block gap:(metrics::gap_sm(ControlSize::Regular))
            for bar in bars(&$block) key bar.0.clone()
                row align:center gap:(metrics::gap_md(ControlSize::Regular))
                    text "{$bar.0}" width:48 shrink:0
                    box height:8 radius:full width:($bar.1 * 4.0) fill:$theme.primary
        button slot:"code_action" with:block label:"Run" variant:ghost size:small on_press:(move |_| actions.log("run", vec![block.peek().code.to_string()]))

[play]
canvas.expect_text("SVG")?;
canvas.expect_no_text("SVG 30")?;
canvas.expect(by_role(Role::Button).named("Run"))?;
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
