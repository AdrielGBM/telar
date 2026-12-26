[logic]
use crate::display::code_view::language::CodeLanguage;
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
