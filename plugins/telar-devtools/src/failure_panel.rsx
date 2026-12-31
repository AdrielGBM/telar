[logic]
use telar::backend::{BuildError, BuildNote, NoteKind, SourceSpot};
use telar::{
    Announcement, AtDisposal, CommandScope, CommandTable, Commands, Pace, Reactive, Tone,
    commands, copy_to_clipboard,
};
use telar_components::{
    ButtonProps, CodeNote, CodeViewProps, CopyTokens, LineMark, button, code_view,
};

use crate::strings::{
    self, COPIED, COPY_REPORT, ERROR_POSITION, ERROR_SOURCE, FOLD, HELP, NEXT_ERROR, NOTE,
    PREVIOUS_ERROR, RAW_OUTPUT,
};
use crate::workbench::{WORKBENCH_GRID, use_workbench_tokens, workbench_theme};

/// What went wrong with an application or a preview while it is being worked on: the errors a build gave, one at a time with where each is and the code around it, or the text a failure left when it has nothing to point at.
///
/// It is the workbench speaking, so it is drawn in the workbench theme whatever the application's. Its errors come one at a time, the arrows stepping through them; the report can be copied whole, and read as the compiler wrote it. Escape folds it away when it can be folded.
pub struct Props {
    /// What failed, as its heading: "Build failed".
    #[props(into)]
    pub title: Reactive<String>,
    /// What still runs, or what to do, under the heading.
    #[props(some, into, default)]
    pub detail: Option<Reactive<String>>,
    /// The errors, in the order they were given. With none, the text is all there is to show.
    #[props(into, default)]
    pub errors: Reactive<Vec<BuildError>>,
    /// The whole report as text: what the copy button copies, and what the raw view shows.
    #[props(into, default)]
    pub text: Reactive<String>,
    /// Opens a place in the editor. Without it, a place is said and not offered.
    #[props(some, default)]
    pub on_open_source: Option<Handler<fn(SourceSpot)>>,
    /// Folds the panel away. Without it, as for an application that stopped, it stays.
    #[props(some, default)]
    pub on_fold: Option<Handler<fn()>>,
    /// What else can be done about it, at its foot.
    #[props(default)]
    pub action: Children,
}

/// Space between the panel's edge and what it holds; its scroll keeps it inside, so the bar stands there.
const EDGE: f32 = WORKBENCH_GRID * 2.0;

/// `spot` as a person reads a place: `file:line:column`.
fn place(spot: &SourceSpot) -> String {
    match &spot.columns {
        Some(columns) => format!("{}:{}:{}", spot.file, spot.line, columns.start),
        None => format!("{}:{}", spot.file, spot.line),
    }
}

/// `note` after what it is, set apart in the order it is read in: the compiler writes it in English whatever the panel is in.
fn note_said(note: &BuildNote) -> String {
    const APART: char = '\u{2068}';
    const TOGETHER: char = '\u{2069}';
    let kind = strings::text(match note.kind {
        NoteKind::Help => HELP,
        NoteKind::Note => NOTE,
    });
    format!("{kind}: {APART}{}{TOGETHER}", note.message)
}

/// What the panel answers wherever focus is, while it can be folded.
#[derive(Clone, Copy, PartialEq, Commands)]
#[commands(name = "failure_panel")]
enum PanelCommand {
    #[command(label = strings::text(FOLD), keys("Escape"))]
    Fold,
}

let at = signal(0usize);
let errors = props.errors.clone();
effect({
    let errors = errors.clone();
    move || {
        let count = errors.get().len();
        if at.peek() >= count.max(1) {
            at.set(0);
        }
    }
});
let count = {
    let errors = errors.clone();
    move || errors.get().len()
};
let shown = {
    let errors = errors.clone();
    move || errors.get().get(at.get()).cloned()
};
let raw = signal(false);
let copied = signal(false);
let said = signal(Announcement::default());
let turn_back = Pace::debounce(Reactive::of(|| CopyTokens::current().feedback()))
    .run(AtDisposal::Cancel, move |()| copied.set(false));
let copy = {
    let text = props.text.clone();
    move |_: Press| {
        copy_to_clipboard(text.get());
        copied.set(true);
        said.update(|said| said.say(strings::text(COPIED)));
        turn_back.call(());
    }
};
let foldable = props.on_fold.is_some();
let folds: Option<CommandTable> = props.on_fold.clone().map(|fold| {
    commands(
        CommandScope::Surface,
        move |PanelCommand::Fold: PanelCommand| fold.run(),
    )
    .into()
});
let open = props.on_open_source.clone();

[view]
col shrink:1 min_height:0
    col theme:(workbench_theme()) role:dialog a11y_label:$props.title commands:folds shrink:1 min_height:0 input_opaque
            gap:WORKBENCH_GRID pad_y:EDGE fill:(use_workbench_tokens().panel_background)
            stroke:(use_workbench_tokens().border_subtle) stroke_width:$theme.border_width radius:$theme.radius_surface
        row align:center gap:WORKBENCH_GRID pad_x:EDGE
            col grow:1 min_width:0 gap:(WORKBENCH_GRID / 4.0)
                text "{$props.title}" font_weight:semibold color:$theme.error
                if let Some(hint) = props.detail.clone()
                    text "{$hint}" color:$theme.muted
            if count() > 1 && !$raw
                row align:center shrink:0 gap:(WORKBENCH_GRID / 2.0)
                    button label:(strings::text(PREVIOUS_ERROR)) icon:"lucide:chevron-left" variant:ghost tone:ink size:small
                            disabled:($at == 0) on_press:(move |_| at.set(at.peek().saturating_sub(1)))
                    text "{strings::text_args(ERROR_POSITION, &[(\"at\", &($at + 1).to_string()), (\"count\", &count().to_string())])}" color:$theme.muted text_wrap:nowrap
                    button label:(strings::text(NEXT_ERROR)) icon:"lucide:chevron-right" variant:ghost tone:ink size:small
                            disabled:($at + 1 >= count()) on_press:(move |_| at.set((at.peek() + 1).min(count().saturating_sub(1))))
            if count() > 0
                button label:(strings::text(RAW_OUTPUT)) variant:ghost tone:ink size:small selected:raw
            button label:(strings::text(if $copied { COPIED } else { COPY_REPORT })) icon:"lucide:copy" variant:ghost tone:ink size:small on_press:(copy.clone())
            if foldable
                button label:(strings::text(FOLD)) icon:"lucide:minus" variant:ghost tone:ink size:small
                        on_press:(move |_| if let Some(fold) = &props.on_fold { fold.run() })
        scroll shrink:1 min_height:0 pad_x:EDGE
            col gap:WORKBENCH_GRID
                if $raw || count() == 0
                    code_view label:(strings::text(RAW_OUTPUT)) code:$props.text wrap line_numbers:false copyable:false
                else if let Some(error) = shown()
                    text "{error.message}" font_weight:semibold
                    if let Some(spot) = error.at.clone()
                        if let Some(open) = open.clone()
                            row
                                button label:(place(&spot)) variant:ghost tone:accent size:small on_press:(move |_| open.run(spot.clone()))
                        else
                            text "{place(&spot)}" color:$theme.muted
                    if let Some(excerpt) = error.excerpt.clone()
                        code_view label:(strings::text(ERROR_SOURCE)) code:(excerpt.lines.join("\n")) first_line:excerpt.first_line copyable:false wrap
                                notes:(error.at.iter().filter_map(|spot| spot.columns.clone().map(|columns| CodeNote::new(spot.line, columns))).collect::<Vec<_>>())
                                line_marks:(error.at.iter().map(|spot| (spot.line, LineMark::Highlight(Tone::Danger))).collect::<Vec<_>>())
                    for note in error.notes.clone()
                        text "{note_said(&note)}" color:$theme.muted
        if props.action.is_handed()
            row gap:WORKBENCH_GRID pad_x:EDGE
                children props.action
    // Beside the panel and not in it, since the panel claims the pointer and a box inside it that does not would leave a hole in what it claims.
    box role:status absolute:fill input_transparent announces:(said.get())
