[logic]
use telar::Role;
use telar::backend::{BuildError, BuildNote, NoteKind, SourceExcerpt, SourceSpot};
use telar::preview::{by_role, by_text};

use crate::strings::{
    self, APP_PANICKED, APP_PANICKED_HINT, BUILD_FAILED, BUILD_FAILED_HINT, NEXT_ERROR,
    RAW_OUTPUT,
};

const REPORT: &str = "error[E0425]: cannot find value `opacity` in this scope\n --> src/layers/layer_row.rsx:14:29\n   |\n14 |     slider label:\"Opacity\" value:opacity\n   |                             ^^^^^^^ not found in this scope\n\nerror[E0308]: mismatched types\n --> src/export.rs:31:20\n   |\n31 |     let scale: f32 = settings.scale;\n   |                ---   ^^^^^^^^^^^^^^ expected `f32`, found `u32`\n";

fn errors() -> Vec<BuildError> {
    vec![
        BuildError {
            message: "cannot find value `opacity` in this scope".into(),
            at: Some(SourceSpot {
                file: "src/layers/layer_row.rsx".into(),
                line: 14,
                columns: Some(29..36),
            }),
            excerpt: Some(SourceExcerpt {
                first_line: 12,
                lines: vec![
                    "row gap:8 align:center".into(),
                    "    text \"{$layer.name}\" grow:1".into(),
                    "    slider label:\"Opacity\" value:opacity".into(),
                    "    switch label:\"Visible\" selected:visible".into(),
                    "".into(),
                ],
            }),
            notes: vec![BuildNote {
                kind: NoteKind::Help,
                message: "a local variable with a similar name exists: `layer.opacity`".into(),
            }],
        },
        BuildError {
            message: "mismatched types".into(),
            at: Some(SourceSpot {
                file: "src/export.rs".into(),
                line: 31,
                columns: Some(22..36),
            }),
            excerpt: Some(SourceExcerpt {
                first_line: 30,
                lines: vec![
                    "fn export(settings: &Settings) -> Result<(), Error> {".into(),
                    "    let scale: f32 = settings.scale;".into(),
                    "    render(scale)".into(),
                ],
            }),
            notes: vec![BuildNote {
                kind: NoteKind::Help,
                message: "you can convert a `u32` to an `f32`: `settings.scale as f32`".into(),
            }],
        },
    ]
}

[previews "Feedback/Failure panel" layout:padded]
What went wrong with an application or a preview while it is being worked on: each error the build gave with where it is and the code around it, one at a time.

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar) (ltr es)])]
failure_panel title:(strings::text(BUILD_FAILED)) detail:(strings::text(BUILD_FAILED_HINT)) errors:(errors()) text:REPORT on_open_source:(|_| {}) on_fold:(|| {}) max_width:640

[play]
canvas.expect(by_text("cannot find value `opacity` in this scope"))?;
let next = canvas.within(|| strings::text(NEXT_ERROR));
canvas.click(by_role(Role::Button).named(next))?;
canvas.expect(by_text("mismatched types"))?;

[preview "As the compiler wrote it"]
failure_panel title:(strings::text(BUILD_FAILED)) errors:(errors()) text:REPORT max_width:640

[play]
let raw = canvas.within(|| strings::text(RAW_OUTPUT));
canvas.click(by_role(Role::Button).named(&raw))?;
canvas.expect_toggled(by_role(Role::Button).named(&raw), true)?;

[preview "With nothing to point at" matrix:((dir locale):[(ltr en) (rtl ar) (ltr es)])]
failure_panel title:(strings::text(APP_PANICKED)) detail:(strings::text(APP_PANICKED_HINT)) text:"panicked at src/layers/stack.rs:88:14:\nindex out of bounds: the len is 3 but the index is 3" max_width:640
