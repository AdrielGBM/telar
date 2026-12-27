[logic]
use std::cell::RefCell;
use std::rc::Rc;

use crate::display::code_view::language::CodeLanguage;
use crate::display::code_view::listing::{
    self, CodeNote, CodeSpan, LineMark, Lines, TokenKind, Written,
};
use crate::display::code_view::terminal_look;
use crate::shared::copy::CopyTokens;
use crate::shared::{self, Wash};
use crate::strings;
use telar::{
    Announcement, Color, ControlSize, Handler, OpenAt, SizeDimension, TextStyle, Timer, Tone,
    measure_text, run_after, use_inherited_text_style, use_theme_tokens,
};

/// Monospace's share of the text around it: a face whose every glyph is as wide as its widest reads larger than proportional type of the same size.
const MONO_RATIO: f32 = 0.92;
/// Wide enough that nothing measured here wraps.
const UNWRAPPED: f32 = 1.0e6;

/// A code block's own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role named beside it, read when the block paints and lays out.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct CodeViewTokens {
    /// Corner radius. `None` is the theme's `radius_surface`.
    #[token(or = shared::radius_surface)]
    pub radius: Option<f32>,
    /// Space between the block's edge and its lines, at the regular size, scaled with the block's own. `None` is [`metrics::gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub pad: Option<f32>,
    /// A reserved word, a `.rsx` view's `if` and `for` among them. `None` is a purple of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Keyword))]
    pub keyword: Option<Color>,
    /// The name of a type. `None` is an olive of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Type))]
    pub type_name: Option<Color>,
    /// A function's name. `None` is the theme's `ink`.
    #[token(or = || listing::default_token_color(TokenKind::Function))]
    pub function: Option<Color>,
    /// A string literal. `None` is a green of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::String))]
    pub string: Option<Color>,
    /// A numeric literal. `None` is an orange of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Number))]
    pub number: Option<Color>,
    /// A comment. `None` is a gray of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Comment))]
    pub comment: Option<Color>,
    /// Brackets, commas and the like. `None` is the theme's `muted`.
    #[token(or = || listing::default_token_color(TokenKind::Punctuation))]
    pub punctuation: Option<Color>,
    /// An attribute or annotation. `None` is a brown of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Attribute))]
    pub attribute: Option<Color>,
    /// The tag a markup element opens with. `None` is a blue of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Tag))]
    pub tag: Option<Color>,
    /// A read of reactive state. `None` is a teal of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Reactive))]
    pub reactive: Option<Color>,
    /// A style class. `None` is a magenta of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Class))]
    pub class: Option<Color>,
    /// A section's header. `None` is an indigo of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Section))]
    pub section: Option<Color>,
    /// An operator. `None` is a dull violet of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Operator))]
    pub operator: Option<Color>,
    /// The name of a field, or a key. `None` is a slate blue of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Property))]
    pub property: Option<Color>,
    /// A variable or a parameter. `None` is the theme's `ink`.
    #[token(or = || listing::default_token_color(TokenKind::Variable))]
    pub variable: Option<Color>,
    /// A constant. `None` is a brick red of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Constant))]
    pub constant: Option<Color>,
    /// What stands for another character inside a string. `None` is a sea green of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Escape))]
    pub escape: Option<Color>,
    /// What a change added. `None` is a green of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Inserted))]
    pub inserted: Option<Color>,
    /// What a change removed. `None` is a red of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Deleted))]
    pub deleted: Option<Color>,
    /// Emphasized prose. `None` is the theme's `ink`.
    #[token(or = || listing::default_token_color(TokenKind::Emphasis))]
    pub emphasis: Option<Color>,
    /// Strong prose. `None` is the theme's `ink`.
    #[token(or = || listing::default_token_color(TokenKind::Strong))]
    pub strong: Option<Color>,
    /// An address, or the words that lead to one. `None` is a blue of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Link))]
    pub link: Option<Color>,
    /// What the language does not allow. `None` is a red of the mode in force.
    #[token(or = || listing::default_token_color(TokenKind::Invalid))]
    pub invalid: Option<Color>,
    /// Black, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(0))]
    pub terminal_black: Option<Color>,
    /// Red, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(1))]
    pub terminal_red: Option<Color>,
    /// Green, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(2))]
    pub terminal_green: Option<Color>,
    /// Yellow, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(3))]
    pub terminal_yellow: Option<Color>,
    /// Blue, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(4))]
    pub terminal_blue: Option<Color>,
    /// Magenta, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(5))]
    pub terminal_magenta: Option<Color>,
    /// Cyan, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(6))]
    pub terminal_cyan: Option<Color>,
    /// White, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(7))]
    pub terminal_white: Option<Color>,
    /// Bright black, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(8))]
    pub terminal_bright_black: Option<Color>,
    /// Bright red, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(9))]
    pub terminal_bright_red: Option<Color>,
    /// Bright green, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(10))]
    pub terminal_bright_green: Option<Color>,
    /// Bright yellow, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(11))]
    pub terminal_bright_yellow: Option<Color>,
    /// Bright blue, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(12))]
    pub terminal_bright_blue: Option<Color>,
    /// Bright magenta, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(13))]
    pub terminal_bright_magenta: Option<Color>,
    /// Bright cyan, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(14))]
    pub terminal_bright_cyan: Option<Color>,
    /// Bright white, as a terminal's output names it. `None` is one of the mode in force.
    #[token(or = || terminal_look::default_color(15))]
    pub terminal_bright_white: Option<Color>,
}

/// Source shown as it is written, in a monospace face, with the runs its caller marked in their token colors: the source of a preview, a docs snippet, a tool's output, the excerpt a build error points into. It reads left to right whatever the surface's direction, header and actions included, as code does.
///
/// Its [`language`](Self::language) colors the code's tokens, read again only from where the code changed and, for a long one, some lines a frame, plain until then, and [`spans`](Self::spans) carries whatever a lexer or a hand-written table said about the text over that, [`notes`](Self::notes) what a compiler or a checker said about stretches of it, and [`line_marks`](Self::line_marks) which lines a change added, removed or calls out. Long lines scroll sideways unless [`wrap`](Self::wrap) wraps them. The block grows to fit every line and scrolls the rest when a caller places a `max_height:` on it; scrolled, it is a stop of its own that the keyboard scrolls. Only the rows on screen are built, so thousands of lines cost what a screenful does, and a reader hears the rows as the items of a list, each saying where it stands among them all.
///
/// Its code is a block a person [selects](telar::Selectable::selectable), or part of the one around it. A line is copied as it is written, tabs included; its number, its sign and what a checker said of it are not, so all of it selected is what the copy button copies.
///
/// Its actions, whatever [`action`](Self::action) holds and the copy button after it, stand at the end of a header with its [`title`](Self::title); with neither given they stand in the block's top corner, beside the lines rather than over them, and are drawn only while the pointer is over the block, a finger pressed in it or the keyboard is inside it, or always where the pointer cannot hover; Tab and a reader reach them at all times.
#[props(former(highlighted = "write `line_marks:`, each line with its `LineMark`", token_style = restyle_token, color = tone))]
pub struct Props {
    /// The code, as written.
    #[props(into, default)]
    pub code: Reactive<String>,
    /// How large the block is drawn: its padding, its lines and their numbers, and its buttons, as [`ControlSize`] works them out.
    #[props(default)]
    pub size: ControlSize,
    /// The language `code` is written in, whose tokens are colored under [`spans`](Self::spans): one the block reads by itself, or one handed in as a [`CodeLanguage::Grammar`], an application's own or [`Grammar::terminal`](crate::Grammar::terminal) for what a program wrote to a terminal. A `.rsx` handle named bare, with no `$`, is left plain, since telling it from any other name takes a transpiler: a source baked with where they are, by [`rsx_source!`](telar::highlight::rsx_source), colors them through [`CodeSpan::handles`].
    #[props(default)]
    pub language: CodeLanguage,
    /// Runs of `code` by byte range, which color their text over what [`language`](Self::language) says of it. A run that does not start and end on a character boundary of `code` is left plain.
    #[props(into, default)]
    pub spans: Reactive<Vec<CodeSpan>>,
    /// What is said about stretches of lines: each drawn with a wavy underline in its tone and its message on a row under its line.
    #[props(into, default)]
    pub notes: Reactive<Vec<CodeNote>>,
    /// Lines set apart, by their number as the block numbers them: called out in a tone, or added or removed by a change.
    #[props(into, default)]
    pub line_marks: Reactive<Vec<(u32, LineMark)>>,
    /// The number of the first line, for an excerpt numbered as its file is.
    pub first_line: u32 = 1,
    /// Shows the line numbers. A reader does not hear them.
    pub line_numbers: bool = true,
    /// Opens at the last line and stays at the end as the code grows, until the reader scrolls away from it, for output held to a height: what a `scroll follow_end` around the block would do, with its header and its buttons left in place.
    pub follow_end: bool = false,
    /// Wraps a long line at the block's width instead of scrolling it sideways, keeping one number for it: for a tool's output and error messages.
    #[props(into, default)]
    pub wrap: Reactive<bool>,
    /// Shows the button that copies the code.
    pub copyable: bool = true,
    /// Fired with what the copy button put on the clipboard: the lines as they are written, tabs included, without the end of the last.
    #[props(some, default)]
    pub on_copy: Option<Handler<fn(String)>>,
    /// What a reader calls the block, beyond its text: "Copy as CSS", "Build output".
    #[props(into)]
    pub label: Reactive<String>,
    /// Restyles each kind of token over the theme's own choice, for a palette of the caller's.
    #[props(some, default)]
    pub restyle_token: Option<Handler<fn(TokenKind) -> Declared>>,
    /// What the block as a whole says: `neutral`, the default, in the theme's quiet surface; `danger` for a failed command's output, its frame and its ground in that tone.
    #[props(into)]
    pub tone: Reactive<Tone> = Reactive::default_to(|| Tone::Neutral),
    /// Amends the paint of the block's frame, its **principal surface**. See [`telar::amend_surface`] for when a theme token or [`CodeViewTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What the block is, at the start of its header, on one line cut short where it does not fit: a file's name, "Terminal". `None` (the default) draws no title.
    #[props(some, into, default)]
    pub title: Option<Reactive<String>>,
    /// Controls the caller acts on the block with, before the copy button: a "Wrap lines" toggle, an "Open in the editor" button.
    #[props(default)]
    pub action: Children,
    /// What stands under the code: a button that shows the rest of it.
    #[props(default)]
    pub footer: Children,
}

/// The block's code style: the text around it, set in the theme's monospace family at its size.
fn code_style(size: ControlSize, inherited: TextStyle) -> TextStyle {
    shared::control_text(size, inherited, MONO_RATIO)
        .with_font_family(use_theme_tokens().font_family_mono())
}

/// How tall a line is drawn in the block's code style over the document's text: where a row not yet built stands until it is measured.
fn line_estimate(size: ControlSize) -> f32 {
    measure_text(
        "0",
        None,
        UNWRAPPED,
        &code_style(size, telar::Inherited::initial().text),
    )
    .1
}

/// How wide `text` is drawn in the block's code style, where `node` sits.
fn drawn_width(text: &str, size: ControlSize, node: Option<telar::NodeId>) -> f32 {
    let Some(node) = node else {
        return 0.0;
    };
    measure_text(
        text,
        None,
        UNWRAPPED,
        &code_style(size, use_inherited_text_style(node)),
    )
    .0
}

/// The block's ground: the theme's quiet surface, washed in its tone unless that is `neutral`.
fn ground(tone: Tone) -> Color {
    let surface = shared::surface_alt();
    match tone {
        Tone::Neutral => surface,
        tone => Wash::Held
            .tint(tone.color(use_theme_tokens().ink()))
            .over(surface),
    }
}

/// The block's frame: the theme's border, or its tone.
fn frame(tone: Tone) -> Color {
    match tone {
        Tone::Neutral => shared::border(),
        tone => tone.color(use_theme_tokens().ink()),
    }
}

let size = props.size;
let first_line = props.first_line.max(1);
let lines = {
    let (code, spans, notes, line_marks) = (
        props.code.clone(),
        props.spans.clone(),
        props.notes.clone(),
        props.line_marks.clone(),
    );
    Lines::following(first_line, &props.language, move || Written {
        code: code.get(),
        spans: spans.get(),
        notes: notes.get(),
        line_marks: line_marks.get(),
    })
};
let count = lines.count();
let styler: Handler<fn(TokenKind) -> Declared> = props
    .restyle_token
    .clone()
    .unwrap_or_else(|| Handler::from(listing::theme_token_style));
let signed = lines.signed();
let block: RwSignal<Option<telar::NodeId>> = signal(None);
let last_number = lines.last_number();
let gutter = memo(move || drawn_width(&last_number.get().to_string(), size, block.get()));
let sign_width = memo(move || drawn_width("\u{2212}", size, block.get()));
// Only the rows on screen are built, so the widest line is measured here to keep the sideways scroll as wide as the code wherever the view is; in a monospace face the line of the most characters is the widest.
let widest_row = lines.widest();
let widest = memo(move || drawn_width(&widest_row.get().text, size, block.get()));
let headed = props.title.is_some() || props.action.is_handed();

let copied = signal(false);
let said = signal(Announcement::default());
let reset: Rc<RefCell<Option<Timer>>> = Rc::default();
let copy_tokens = memo(CopyTokens::current);
let copy = {
    let (lines, on_copy) = (lines.clone(), props.on_copy.clone());
    move |_: Press| {
        let text = lines.written();
        telar::set_clipboard_text(&text);
        if let Some(on_copy) = &on_copy {
            on_copy.run(text);
        }
        copied.set(true);
        said.update(|said| said.say(strings::text(strings::COPIED)));
        let feedback = untrack(|| copy_tokens.get()).feedback();
        *reset.borrow_mut() = Some(run_after(feedback, move || copied.set(false)));
    }
};
let copy_label = move || {
    strings::text(if copied.get() {
        strings::COPIED
    } else {
        strings::COPY
    })
};
let look = memo(CodeViewTokens::current);
let floating_room = signal(telar::Rect::default());
let revealed = signal(false);

[view]
// A section, whose name labels the code it holds; a group's name would be read in place of the code.
col role:section a11y_label:$props.label track_node_id:block track_revealed:revealed
        fill:(ground($props.tone)) stroke:(frame($props.tone)) stroke_width:(shared::border_width())
        radius:($look.radius()) surface:(props.style.clone()) clip:true dir:ltr
    if headed
        row align:center gap:(shared::gap_md(size)) pad_x:($look.pad(size)) pad_y:(shared::gap_sm(size))
            row grow:1 min_width:0 align:center gap:(shared::gap_sm(size)) color:(shared::muted())
                if let Some(title) = props.title.clone()
                    text "{$title}" max_lines:1 ellipsis selectable:false
            row align:center gap:(shared::gap_xs(size))
                children props.action
                if props.copyable
                    button variant:ghost tone:ink icon:"lucide:copy" label:(copy_label()) size:size on_press:(copy.clone())
        box height:(shared::border_width()) fill:(frame($props.tone)) a11y:hidden
    scroll shrink:1 min_height:0 a11y_label:$props.label selectable follow_end:(props.follow_end)
            open_at:(if props.follow_end { OpenAt::End } else { OpenAt::Start })
        col role:list min_width:100% max_width:(if $props.wrap { SizeDimension::Percent(1.0) } else { SizeDimension::Auto })
                pad_y:($look.pad(size)) font_family:$theme.font_family_mono font_size:(size.text_scale() * MONO_RATIO)em
            for index in (0..$count) key *index virtual estimated_height:(line_estimate(size)) copies:(lines.line(*index))
                let row = lines.row(index.peek())
                row role:listitem positioned:(listing::place(index.peek(), $count)) gap:(shared::gap_lg(size)) pad_start:($look.pad(size)) align:start
                        pad_end:($look.pad(size) + if headed { 0.0 } else { $floating_room.width + shared::gap_sm(size) })
                        fill:(row.get().line.map_or(Color::TRANSPARENT, listing::line_wash))
                    // The width is the widest number's, measured once the block knows its text, so every row's numbers line up.
                    if props.line_numbers
                        col width:$gutter shrink:0
                            text "{row.get().number.map(|number| number.to_string()).unwrap_or_default()}"
                                    text_align:end text_wrap:nowrap a11y:hidden selectable:false
                                    color:(shared::readable_on(shared::muted(), listing::row_ground(row.get().line, ground($props.tone))))
                    if $signed
                        col width:$sign_width shrink:0
                            text "{row.get().line.and_then(LineMark::sign).filter(|_| row.get().number.is_some()).unwrap_or_default()}"
                                    text_wrap:nowrap selectable:false
                                    color:(listing::tone_ink(row.get().line.map_or(Tone::Neutral, LineMark::tone), listing::row_ground(row.get().line, ground($props.tone))))
                                    a11y_label:(match row.get().line.filter(|_| row.get().number.is_some()) {
                                        Some(LineMark::Added) => strings::text(strings::ADDED),
                                        Some(LineMark::Removed) => strings::text(strings::REMOVED),
                                        _ => String::new(),
                                    })
                    if $props.wrap
                        text "{row.get().text}" spans:(listing::row_spans(&row.get(), styler, listing::row_ground(row.get().line, ground($props.tone)))) grow:1 shrink:1 min_width:0
                                text_wrap:wrap selectable:(row.get().message.is_none())
                                color:(row.get().message.map_or(use_theme_tokens().ink(), |tone| listing::tone_ink(tone, listing::row_ground(row.get().line, ground($props.tone)))))
                    else
                        text "{row.get().text}" spans:(listing::row_spans(&row.get(), styler, listing::row_ground(row.get().line, ground($props.tone)))) grow:1 shrink:0 min_width:$widest
                                text_wrap:nowrap selectable:(row.get().message.is_none())
                                color:(row.get().message.map_or(use_theme_tokens().ink(), |tone| listing::tone_ink(tone, listing::row_ground(row.get().line, ground($props.tone)))))
    if !headed && (props.copyable || props.action.is_handed())
        row absolute inset_top:(shared::gap_sm(size)) inset_end:(shared::gap_sm(size)) align:center gap:(shared::gap_xs(size))
                track_rect:floating_room opacity:(if $revealed { 1.0 } else { 0.0 }) reachable_when_faded
            children props.action
            if props.copyable
                button variant:ghost tone:ink icon:"lucide:copy" label:(copy_label()) size:size on_press:(copy.clone())
    if props.footer.is_handed()
        box height:(shared::border_width()) fill:(frame($props.tone)) a11y:hidden
        row align:center gap:(shared::gap_md(size)) pad_x:($look.pad(size)) pad_y:(shared::gap_sm(size))
            children props.footer
    // Always present and never seen, so a reader already follows it when the copy lands, which the copy button shows by its own label.
    box role:status absolute announces:(said.get())
