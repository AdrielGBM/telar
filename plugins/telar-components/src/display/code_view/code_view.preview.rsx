[logic]
use crate::display::code_view::language::{CodeLanguage, Grammar};
use crate::display::code_view::listing::{CodeNote, CodeSpan, LineMark, TokenKind};
use crate::strings;
use telar::preview::{by_role, by_text};
use telar::{Role, Tone};

const EXPORT: &str = "/// Writes the selected layers to a file.\nfn export(layers: &[Layer], format: Format) -> Result<(), Error> {\n    let canvas = render(layers, 2.0);\n    canvas.save(format)\n}\n";

const RESIZE_DIFF: &str = "fn resize(frame: &mut Frame, by: f32) {\n    frame.width *= by;\n    frame.width = (frame.width * by).round();\n    frame.height = (frame.height * by).round();\n}\n";

const BROKEN: &str =
    "fn rotate(layer: &mut Layer, turns: f32) {\n    layer.angle += turns * 360\n}\n";

const COUNTER: &str = "[logic]\n/// How many layers are picked.\npub struct Props {\n    pub limit: u32,\n}\n\nlet picked = signal(0);\n\n[style]\n@badge: pad:4 radius:6\n\n[view]\n// The count, and a button that adds one.\nrow @badge gap:8 align:center\n    text \"{$picked} of {$props.limit}\" font_size:14\n    if $picked < props.limit\n        button label:\"Pick\" on_press:(move |_| picked.set(picked.get() + 1))\n\n[preview \"Default\"]\ncounter limit:3\n";

const FAILED_EXPORT: &str = "$ atlas export poster.atlas --format png\nError: the layer \"Background\" uses the font \"Ledger Mono\", which is not installed, so the PNG could not be written to \"Exports\". Install the font or replace it, then export again.\n";

const BUILD_LOG: &str = "\u{1b}[2m$ atlas build --release\u{1b}[0m\n\u{1b}[1;32m   Compiling\u{1b}[0m atlas-core v2.4.0\n\u{1b}[1;33mwarning\u{1b}[0m\u{1b}[1m: unused variable: `scale`\u{1b}[0m\n \u{1b}[1;34m-->\u{1b}[0m src/frame.rs:41:9\n\u{1b}[1;36m    Building\u{1b}[0m [====>      ] 41/120\r\u{1b}[K\u{1b}[1;36m    Building\u{1b}[0m [==========>] 119/120\r\u{1b}[K\u{1b}[1;32m    Finished\u{1b}[0m in 12.40s\n\u{1b}[7m PASS \u{1b}[0m \u{1b}[32m128 passed\u{1b}[0m, \u{1b}[90m3 skipped\u{1b}[0m, \u{1b}[38;5;208m1 slow\u{1b}[0m\nReport: \u{1b}]8;;https://example.com/report\u{1b}\\report.html\u{1b}]8;;\u{1b}\\\n";

const BUILD_FAILURE: &str = "\u{1b}[1;31merror[E0308]\u{1b}[0m\u{1b}[1m: mismatched types\u{1b}[0m\n  \u{1b}[1;34m--> \u{1b}[0msrc/frame.rs:42:21\n   \u{1b}[1;34m|\u{1b}[0m\n\u{1b}[1;34m42 |\u{1b}[0m     frame.width *= turns;\n   \u{1b}[1;34m|\u{1b}[0m                    \u{1b}[1;31m^^^^^ expected `f32`, found `i32`\u{1b}[0m\n\n\u{1b}[41;97m FAIL \u{1b}[0m could not compile `atlas-core`\n";

/// Every color a terminal names, as the ink of a word and as the ground of another, beside the styles it gives one.
fn terminal_colors() -> String {
    let names = [
        "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    ];
    let line = |(index, name): (usize, &&str)| {
        let (ink, ground) = (30 + index, 40 + index);
        format!(
            "\u{1b}[{ink}m{name:<8}\u{1b}[0m \u{1b}[{}m{name:<8}\u{1b}[0m \u{1b}[{ground}m {name:<8}\u{1b}[0m \u{1b}[{}m {name:<8}\u{1b}[0m\n",
            ink + 60,
            ground + 60
        )
    };
    let colors: String = names.iter().enumerate().map(line).collect();
    format!(
        "{colors}\u{1b}[1mbold\u{1b}[0m \u{1b}[2mfaint\u{1b}[0m \u{1b}[3mitalic\u{1b}[0m \u{1b}[4munderline\u{1b}[0m \u{1b}[9mstruck\u{1b}[0m \u{1b}[7minverse\u{1b}[0m \u{1b}[38;2;255;120;0mfull\u{1b}[0m\n"
    )
}

/// Each first occurrence of a needle in `source`, marked as its kind of token.
fn spans_of(source: &str, marked: &[(&str, TokenKind)]) -> Vec<CodeSpan> {
    marked
        .iter()
        .filter_map(|(needle, kind)| {
            let start = source.find(needle)?;
            Some(CodeSpan::new(start..start + needle.len(), *kind))
        })
        .collect()
}

fn export_spans() -> Vec<CodeSpan> {
    spans_of(
        EXPORT,
        &[
            (
                "/// Writes the selected layers to a file.",
                TokenKind::Comment,
            ),
            ("fn", TokenKind::Keyword),
            ("export", TokenKind::Function),
            ("Layer", TokenKind::Type),
            ("Format", TokenKind::Type),
            ("Result", TokenKind::Type),
            ("Error", TokenKind::Type),
            ("let", TokenKind::Keyword),
            ("render", TokenKind::Function),
            ("2.0", TokenKind::Number),
        ],
    )
}

fn tall_log() -> String {
    (1..=40)
        .map(|frame| format!("frame {frame:02}  rendered in {} ms\n", 12 + frame % 7))
        .collect()
}

[previews "Display/Code view" layout:padded]
Source shown as it is written: token colors its language or its caller worked out, line numbers, lines a change added or removed, and what a checker said about a stretch of a line, under it.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
code_view label:"Code view" code:EXPORT spans:(export_spans()) size:regular on_copy:(|_| {}) line_marks:(vec![(3, LineMark::Highlight(Tone::Accent))])

[play]
let copy = by_role(Role::Button).named(canvas.within(|| strings::text(strings::COPY)));
canvas.expect(by_role(Role::Section).named("Code view"))?;
canvas.expect(copy.clone())?;
canvas.click(copy)?;
canvas.expect_action("on_copy", 1)?;

[preview "A .rsx file" matrix:themes]
code_view label:"Counter component" code:COUNTER language:(CodeLanguage::Rsx) title:"counter.rsx"

[play]
canvas.expect(by_text("counter.rsx"))?;

[preview "With a header" args(wrapped:signal(false)) matrix:themes]
code_view label:"Export output" code:FAILED_EXPORT wrap:wrapped title:"Terminal"
    button slot:"action" label:"Wrap lines" variant:ghost tone:ink size:small selected:wrapped

[play]
canvas.expect(by_text("Terminal"))?;
canvas.click(by_role(Role::Button).named("Wrap lines"))?;
canvas.expect_toggled(by_role(Role::Button).named("Wrap lines"), true)?;

[preview "A change" matrix:themes]
code_view label:"Change to frame.rs" code:RESIZE_DIFF line_marks:(vec![(2, LineMark::Removed), (3, LineMark::Added), (4, LineMark::Added)]) title:"frame.rs"

[play]
canvas.expect(by_text("Added"))?;

[preview "What a checker said" matrix:themes]
code_view label:"Rotate function" code:BROKEN first_line:12 notes:(vec![CodeNote::new(13, 32..32).message("expected `;`"), CodeNote::new(13, 19..31).tone(Tone::Warning).message("an integer turned into an angle in degrees")])

[play]
canvas.expect(by_text("expected `;`"))?;

[preview "Failed output" matrix:themes]
code_view label:"Export output" code:FAILED_EXPORT tone:danger wrap line_numbers:false

[preview "Capped, with the rest a press away" args(expanded:signal(false))]
code_view label:"Render log" code:(tall_log()) max_height:(if expanded.get() { 360.0 } else { 160.0 }) title:"render.log"
    button slot:"footer" label:(if expanded.get() { "Show less" } else { "Show more" }) variant:ghost tone:ink size:small on_press:(move |_| expanded.set(!expanded.get()))

[play]
canvas.click(by_role(Role::Button).named("Show more"))?;
canvas.expect(by_role(Role::Button).named("Show less"))?;

[preview "A build log" matrix:themes]
code_view label:"Build log" code:BUILD_LOG language:(CodeLanguage::Grammar(Grammar::terminal())) title:"Terminal" line_numbers:false on_copy:(|_| {})

[play]
canvas.expect(by_text("report.html"))?;
canvas.click(by_role(Role::Button).named(canvas.within(|| strings::text(strings::COPY))))?;
canvas.expect_action("on_copy", 1)?;

[preview "A failed build" matrix:themes]
code_view label:"Build output" code:BUILD_FAILURE language:(CodeLanguage::Grammar(Grammar::terminal())) tone:danger line_numbers:false

[preview "A terminal's colors" matrix:themes]
code_view label:"Terminal colors" code:(terminal_colors()) language:(CodeLanguage::Grammar(Grammar::terminal())) line_numbers:false copyable:false

[preview "Part of an output selected"]
code_view label:"Build log" code:BUILD_LOG language:(CodeLanguage::Grammar(Grammar::terminal())) line_numbers:false copyable:false

[play]
canvas.long_press(by_text("warning: unused variable: `scale`"))?;
canvas.expect(by_role(Role::Button).named("Copy"))?;

[preview "An output among right-to-left words" matrix:((dir locale):[(rtl ar)])]
col gap:12
    text "فشل البناء، وهذا ما كتبه المترجم:"
    code_view label:"مخرجات البناء" code:BUILD_FAILURE language:(CodeLanguage::Grammar(Grammar::terminal())) line_numbers:false
