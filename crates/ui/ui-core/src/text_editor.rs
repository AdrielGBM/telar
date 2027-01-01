//! [`Editor`]: what a field of one line and an area of several are both made of — the caret and the side of a wrap it stands on, the selection and the presses and drags that make one, the keys, the clipboard, an input method's composition, the rows the text is drawn in, and keeping the caret in view.
//!
//! [`Input`](crate::Input) is an editor of [`Lines::One`] or of [`Lines::Several`]; it does none of this itself.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use geometry_core::{BorderRadius, Rect};
use layout_core::{AvailableSpace, LayoutError, LayoutStyle, NodeId};
use platform_core::{
    AccessAction, AccessId, ConsumedKeys, Event, Ime, ImeTarget, Key, KeyPress, KeyboardConvention,
    ModifiersState, NamedKey, PointerButton, PointerSource, PressCount, TextDeletion,
    TextSelection, TextWay, Value, keyboard_convention,
};
use reactive_core::{Binding, ReadSignal, RwSignal, effect, signal, untrack};
use renderer_core::{
    Autofill, Characters, Color, LetterCase, LineHeight, RectStyle, Semantics, ShapeStyle,
    TextKind, TextStyle, TextWrap,
};
use ui_tree::{EventResult, RenderNode};
use unicode_segmentation::UnicodeSegmentation;

use crate::cap_band::CapBandCache;
use crate::caret::Blink;
use crate::caret_keys::{CaretKey, Reach};
use crate::composition::{self, Composed, Composition, Step};
use crate::context::mark_dirty;
use crate::cursor::CursorId;
use crate::drag::{HeldStroke, HoldStroke, StrokeEvent};
use crate::focus::{self, FocusId};
use crate::input_region::{self, Answering, InputHandle};
use crate::layout_leaf::LayoutLeaf;
use crate::press_count::PressRun;
use crate::surface_context::HomeSurface;
use crate::text_edit::{
    Granularity, ceil_boundary, floor_boundary, line_at, next_boundary, next_word_end,
    prev_boundary, prev_word_start, word_at,
};
use crate::text_place::{CARET_WIDTH, Frame, Hit, Placed, RowCache, masked};
use crate::visual_lines::{Affinity, VisualLines};
use crate::{CommandScope, CommandTable, EditCommand, KeptHandler, commands_from};

/// How much of the field's ink a hint keeps: enough that it still reads at 4.5:1 on a field's surface, which WCAG asks of placeholder text as of any other.
pub(crate) const PLACEHOLDER_OPACITY: f32 = 0.7;

/// How thick an [`Underline`] is drawn, in logical px.
pub(crate) const UNDERLINE_THICKNESS: f32 = 2.0;

/// How wide an [`Underline`] of no characters is drawn: a mark where something was expected and nothing was written.
pub(crate) const POINT_MARK: f32 = 6.0;

/// Inserted by Tab in an area that [indents](TabKey::Indents) (soft tabs).
const TAB_INSERT: &str = "    ";

/// What hears an editor's keys before it does, and answers whether it took one.
type KeyHandler = dyn Fn(&Key, ModifiersState) -> bool;

/// What hears the text about to be pasted, and says what becomes of it.
type PasteHandler = dyn Fn(PasteRequest) -> PasteAnswer;

/// What hears a drag across the field.
type ScrubHandler = dyn Fn(Scrub);

/// What a drag across a scrubbed field says, as it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scrub {
    /// The pointer has travelled `across`, toward the right, and `up` since the press, with `modifiers` held: the first once it has gone past the slop of a click either way.
    Moved {
        /// Distance travelled toward the right, in logical pixels.
        across: f32,
        /// Distance travelled upward, in logical pixels.
        up: f32,
        /// The modifiers held.
        modifiers: ModifiersState,
    },
    /// The press that dragged was let go.
    Ended,
    /// The drag was given up, by Escape, another button, or the window losing focus: what it changed goes back, and nothing more is said until the next press.
    Canceled,
}

/// What an editor's paste hook is asked: the text arriving and where in the field it lands.
///
/// `pasted` is whatever the gesture brought, before the editor admits it. `text` is the field's value as it stands and `selection` the bytes of it the paste replaces: an empty range is the caret, where the paste is inserted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasteRequest {
    /// What the gesture brought, before the editor admits it.
    pub pasted: String,
    /// The field's value as it stands.
    pub text: String,
    /// The byte range of `text` the paste replaces; empty at the caret.
    pub selection: Range<usize>,
}

/// What an editor's paste hook answers for the text being pasted.
///
/// The text is whatever the gesture brought, before the editor admits it: the hook sees a line break even in a field of one line. What [`Insert`](Self::Insert) carries goes through the same admission, so a single-line field flattens it as it flattens a paste with no hook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasteAnswer {
    /// Insert this text in place of the selection, or at the caret when nothing is selected. The whole paste is one change of the bound value.
    Insert(String),
    /// The application took the paste and has updated what it keeps: the editor inserts nothing.
    HandledByApp,
}

/// A line drawn under a run of the editor's text: a misspelled word, the part of a formula an error is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Underline {
    /// The run, in bytes of the text; an empty one marks the place it starts at.
    pub range: Range<usize>,
    /// The underline's color.
    pub color: Color,
}

/// Where an editor's insertion point is, for the code that completes or inserts at it.
///
/// A byte offset into the text. The editor snaps it to a char boundary as it reads it, and reads one past the end of a text that shrank from outside as the end.
#[derive(Clone, Copy)]
pub struct Caret {
    at: RwSignal<usize>,
    anchor: RwSignal<Option<usize>>,
}

impl Caret {
    /// Where it is. Reactive.
    pub fn get(&self) -> usize {
        self.at.get()
    }

    /// Where it is, without subscribing to it.
    pub fn peek(&self) -> usize {
        self.at.peek()
    }

    /// The selected byte range, low end first, or `None` when nothing is selected: what an edit at the caret replaces. Reactive.
    pub fn selection(&self) -> Option<std::ops::Range<usize>> {
        let at = self.at.get();
        let anchor = self.anchor.get()?;
        (anchor != at).then(|| anchor.min(at)..anchor.max(at))
    }

    /// Moves it to `at`, dropping the selection: what a completion inserted at the caret leaves behind.
    pub fn set(&self, at: usize) {
        self.anchor.set(None);
        self.at.set(at);
    }
}

/// What Tab does in an [`Input`](crate::Input) of [`Lines::Several`].
///
/// Tab moving on keeps a keyboard user from being trapped in a field of several lines (WCAG 2.1.2, No Keyboard Trap), and it is what a text box of several lines does by default on the platforms Telar runs on. An area that indents, a code editor's, keeps unmodified Tab and leaves Shift+Tab to step back; Ctrl+Tab and Ctrl+Shift+Tab move on and back from it, as from the platforms' own text views that take Tab, and Escape hands the keyboard back as from any field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabKey {
    /// Tab moves focus to the next control and Shift+Tab to the previous one, as in a field of one line.
    #[default]
    MovesFocus,
    /// Tab inserts four spaces; Shift+Tab moves focus back, and Ctrl+Tab and Ctrl+Shift+Tab move it on and back.
    Indents,
}

/// What Enter does in an [`Input`](crate::Input) of [`Lines::Several`].
///
/// Enter never acts while an input method composes: it is the input method's, confirming what it composed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EnterKey {
    /// Enter breaks the line, as in any text box of several lines.
    #[default]
    BreaksLine,
    /// Enter runs the field's [`on_submit`](crate::Input::on_submit), as a message composer sends, and Shift+Enter or Alt+Enter breaks the line. Where a finger is what a person points with ([`PointerHover::Unavailable`](platform_core::PointerHover::Unavailable)), Enter breaks the line instead, since an on-screen keyboard has no Shift+Enter, and the control beside the field submits it.
    Submits,
}

/// How many lines an [`Input`](crate::Input) holds, which decides what Enter and the vertical arrows do and how the box is sized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lines {
    /// One line that never wraps: Enter submits, and a line longer than the box scrolls sideways under it.
    #[default]
    One,
    /// Several: Enter does what its [`EnterKey`] says, breaking the line by default, the box is as tall as the rows the text is drawn in, and the scroll it sits in follows the caret.
    Several {
        /// Whether a line longer than the box breaks at its width, between words and inside a word too long for a row as a paragraph does ([`TextWrap::Wrap`]), or only where a `\n` breaks it, cut at the box's edge and scrolled sideways under it, as a code editor and a line-number gutter beside it expect ([`TextWrap::NoWrap`]).
        wrap: TextWrap,
        /// What Tab does in it.
        tab_key: TabKey,
        /// What Enter does in it.
        enter_key: EnterKey,
    },
}

impl Lines {
    fn several(self) -> bool {
        matches!(self, Self::Several { .. })
    }
}

/// What an editor is told of its text, read as it changes, and the default of its type until it is told.
struct Told<T>(RefCell<Option<Rc<dyn Fn() -> T>>>);

impl<T> Default for Told<T> {
    fn default() -> Self {
        Self(RefCell::new(None))
    }
}

impl<T: Default> Told<T> {
    fn get(&self) -> T {
        let read = self.0.borrow().clone();
        read.map_or_else(T::default, |read| read())
    }

    fn set(&self, read: Rc<dyn Fn() -> T>) {
        self.0.replace(Some(read));
    }
}

/// What the measure, the effects and the view share about how the text is drawn.
pub(crate) struct Shape {
    lines: Lines,
    wrap: TextWrap,
    placeholder: Told<String>,
    mask: Cell<Option<char>>,
    revealed: RefCell<Option<Rc<dyn Fn() -> bool>>>,
    kind: Told<TextKind>,
    characters: Told<Characters>,
    max_chars: Told<Option<usize>>,
    autofill: Told<Autofill>,
    letter_case: Told<LetterCase>,
    undrawn: Cell<bool>,
    overwrites_when_full: Cell<bool>,
    select_on_press: Cell<bool>,
    rows: RowCache,
    cap_band: CapBandCache,
    // What the box was last measured from: its row count, the width that count was taken at, and the style.
    measured: RefCell<Option<(usize, Option<f32>, TextStyle)>>,
    /// How far the text is scrolled sideways under a box it runs past.
    scroll_x: RwSignal<f32>,
    /// The text the editor last wrote itself, so a change it did not make is told apart: one set from outside.
    wrote: RefCell<Option<String>>,
}

impl Shape {
    /// The most characters the text may hold now, `None` where nothing caps it.
    fn most_chars(&self) -> Option<usize> {
        self.max_chars.get()
    }

    /// What of `inserted` the editor keeps where `kept` characters of its text stay around it: what a field of its lines keeps, of the characters it takes, in the case it keeps letters in, and no more than its cap leaves room for.
    fn fitted(&self, kept: usize, inserted: &str) -> String {
        let room = self
            .most_chars()
            .map_or(usize::MAX, |max| max.saturating_sub(kept));
        let characters = self.characters.get();
        let letter_case = self.letter_case.get();
        admitted(self.lines, inserted)
            .chars()
            .flat_map(|c| letter_case.of(c))
            .filter(|c| characters.takes(*c))
            .take(room)
            .collect()
    }

    /// The character drawn in place of each one typed, `None` while the text is drawn as it is: never masked, or revealed for now.
    fn mask(&self) -> Option<char> {
        let revealed = self
            .revealed
            .borrow()
            .as_ref()
            .is_some_and(|revealed| revealed());
        self.mask.get().filter(|_| !revealed)
    }

    /// Notes `text` as the editor's own write, about to be set.
    fn wrote(&self, text: &str) {
        *self.wrote.borrow_mut() = Some(text.to_string());
    }

    fn wrap_width(&self, width: f32) -> Option<f32> {
        (self.lines.several() && self.wrap == TextWrap::Wrap && width > 0.0).then_some(width)
    }

    /// How a box `width` by `height` frames text in `style`, scrolled `scroll_x` sideways.
    fn frame(&self, width: f32, height: f32, style: &TextStyle, scroll_x: f32) -> Frame {
        let line_h = crate::text_metrics::line_box(style);
        // A box of several lines is as tall as its rows and grows from the top as they are typed, so only the single line is placed the way a text leaf is.
        let top = match self.lines {
            Lines::One => self.cap_band.top_in(height, line_h, &pinned(style.clone())),
            Lines::Several { .. } => 0.0,
        };
        Frame {
            wrap: self.wrap_width(width),
            width,
            top,
            scroll_x,
            line_h,
        }
    }

    /// How many rows tall what is drawn is: the text, or the placeholder standing in for it.
    fn shown_rows(&self, text: &str, style: &TextStyle, width: Option<f32>) -> usize {
        if text.is_empty() {
            VisualLines::of(&self.placeholder.get(), style, width).len()
        } else {
            self.rows.lines(text, style, width).len()
        }
    }

    /// Forgets the last measurement, so the next change to the text measures again whatever it holds.
    fn changed(&self, node: NodeId) {
        *self.measured.borrow_mut() = None;
        mark_dirty(node).ok();
    }
}

/// A press being dragged: how it extends, and the run the press itself took, which the drag never gives up.
#[derive(Clone, Copy)]
struct Drag {
    granularity: Granularity,
    origin: (usize, usize),
}

/// A press on a field that a drag across scrubs: where it began, and the drag it became once it went far enough not to be a click.
struct ScrubPress {
    from: (f32, f32),
    stroke: Option<ScrubStroke>,
}

/// A drag that scrubs, which ends once: let go, or given up.
struct ScrubStroke {
    end: Rc<dyn Fn(Scrub)>,
    ended: Rc<Cell<bool>>,
    _held: HeldStroke,
}

impl ScrubStroke {
    /// Holds the stroke the primary button is drawing, telling `hook` how it ends and letting `cursor` go as it does.
    fn begin(hook: Rc<ScrubHandler>, cursor: CursorId) -> Self {
        cursor.drag(crate::cursor::depth(), true);
        let ended = Rc::new(Cell::new(false));
        let end: Rc<dyn Fn(Scrub)> = {
            let ended = Rc::clone(&ended);
            Rc::new(move |how| {
                if !ended.replace(true) {
                    cursor.drag(crate::cursor::depth(), false);
                    hook(how);
                }
            })
        };
        let held = {
            let end = Rc::clone(&end);
            HoldStroke::of(PointerButton::Primary).hold(move |heard| match heard {
                // The field reports the moves itself, in the coordinates it was pressed in.
                StrokeEvent::Moved(_) => {}
                StrokeEvent::Released(_) => end(Scrub::Ended),
                StrokeEvent::Canceled => end(Scrub::Canceled),
            })
        };
        Self {
            end,
            ended,
            _held: held,
        }
    }
}

/// What an editor edits and where its caret stands: shared by the editor, which its keys and presses reach, and the [`EditCommand`]s a menu or a toolbar runs on it. Clones are one text and one caret.
#[derive(Clone)]
pub(crate) struct Edits {
    pub(crate) value: Binding<String>,
    // Reactive so a bare caret move re-renders even when the text is unchanged; always re-snapped to a char boundary in case the signal changed elsewhere.
    pub(crate) caret: RwSignal<usize>,
    pub(crate) affinity: RwSignal<Affinity>,
    // Either side of the caret: a selection extended leftwards has its anchor after it.
    pub(crate) anchor: RwSignal<Option<usize>>,
    // Kept across consecutive Up/Down presses, so passing through a short row does not pull the caret to its end for good.
    goal_x: Rc<Cell<Option<f32>>>,
    pub(crate) shape: Rc<Shape>,
    pub(crate) blink: Blink,
    on_paste: Rc<RefCell<Option<Rc<PasteHandler>>>>,
}

/// The editing core of [`Input`](crate::Input).
pub(crate) struct Editor {
    edits: Edits,
    /// The commands a menu or a toolbar runs on the field while it has the keyboard.
    commands: crate::commands::BindingId,
    home: HomeSurface,
    pub(crate) style: Rc<dyn Fn() -> TextStyle>,
    pub(crate) id: FocusId,
    pub(crate) leaf: LayoutLeaf,
    pub(crate) composition: Composition,
    drawn_caret: Rc<Cell<Option<ImeTarget>>>,
    presses: PressRun,
    drag: Option<Drag>,
    /// Where a press on the field that already holds the keyboard began, until it is let go as a tap or turns out to be a scroll or a drag.
    tap: Option<(f32, f32)>,
    scrub: Option<ScrubPress>,
    pub(crate) on_submit: Option<KeptHandler>,
    pub(crate) on_cancel: Option<KeptHandler>,
    pub(crate) on_key: Option<Box<KeyHandler>>,
    /// The keys [`on_key`](Self::on_key) hears on top of those the field edits with. See [`Input::consumes_keys`](crate::Input::consumes_keys).
    pub(crate) heard: Option<Rc<dyn Fn() -> ConsumedKeys>>,
    pub(crate) tab_key: TabKey,
    pub(crate) underlines: Option<Box<dyn Fn() -> Vec<Underline>>>,
    /// The color the caret and the selection are drawn in, re-read as it changes; while it reads `None` the caret takes the text's own color and the selection the theme's `selection` band.
    pub(crate) accent: Box<dyn Fn() -> Option<Color>>,
    pub(crate) on_scrub: Option<Rc<ScrubHandler>>,
    /// The cursor the field asks for while the pointer is over it: the text cursor, or the one that says it scrubs.
    pub(crate) cursor: crate::cursor::CursorClaim,
    hovered: bool,
    /// What a reader hears the field as: a field of its lines, a spin button, whose double-click takes the whole number, or a combobox typed into.
    pub(crate) role: focus::Role,
    /// Runs after a primary press has put the caret: what opens the list a combobox typed into drops.
    pub(crate) on_press: Option<KeptHandler>,
    _input: InputHandle,
}

impl Edits {
    /// Binds to the field's box `node` the edit commands a field answers, for the controls that run one; their keys the field reads itself.
    fn bind(&self, node: NodeId) -> crate::commands::BindingId {
        let (asked, running) = (self.clone(), self.clone());
        let answered = commands_from(
            CommandScope::Within,
            || EDIT_KEYS.map(|(_, command)| command).to_vec(),
            move |command| {
                running.run(command);
            },
        )
        .enabled(move |command| asked.use_can_run(command));
        crate::commands::bind(
            node,
            CommandTable::from(answered).for_controls_alone().into(),
        )
    }

    /// Whether `command` has something to act on, read reactively.
    fn use_can_run(&self, command: EditCommand) -> bool {
        match command {
            EditCommand::Cut | EditCommand::Copy => {
                self.mask().is_none() && self.value.with(|text| self.selection(text).is_some())
            }
            EditCommand::Paste => services_core::clipboard_reads_on_demand(),
            EditCommand::SelectAll => self.value.with(|text| !text.is_empty()),
            EditCommand::Undo | EditCommand::Redo => false,
        }
    }

    /// Does `command`, answering `Ignored` where the field leaves it to whatever is around it: a copy with nothing selected, an undo.
    fn run(&self, command: EditCommand) -> EventResult {
        self.blink.wake();
        self.goal_x.set(None);
        let text = self.value.get();
        match command {
            EditCommand::SelectAll => {
                self.select(0, text.len(), Affinity::Downstream);
                EventResult::Handled
            }
            EditCommand::Cut | EditCommand::Copy if self.mask().is_some() => EventResult::Handled,
            EditCommand::Cut | EditCommand::Copy => {
                let Some(selected) = self.selected_text(&text) else {
                    return EventResult::Ignored;
                };
                services_core::copy_to_clipboard(selected);
                match command {
                    EditCommand::Cut => self.replace_selected(""),
                    _ => EventResult::Handled,
                }
            }
            EditCommand::Paste => match services_core::clipboard_text() {
                Some(pasted) => self.paste(&pasted),
                None => EventResult::Ignored,
            },
            EditCommand::Undo | EditCommand::Redo => EventResult::Ignored,
        }
    }

    pub(crate) fn mask(&self) -> Option<char> {
        self.shape.mask()
    }

    /// The current caret byte offset, clamped to the text and snapped to a char boundary.
    pub(crate) fn caret_at(&self, text: &str) -> usize {
        floor_boundary(text, self.caret.get())
    }

    /// The selected byte range, low end first, or `None` when nothing is selected. An anchor sitting on the caret is not a selection — it is where one would start from.
    pub(crate) fn selection(&self, text: &str) -> Option<(usize, usize)> {
        let caret = self.caret_at(text);
        let anchor = floor_boundary(text, self.anchor.get()?);
        (anchor != caret).then(|| (anchor.min(caret), anchor.max(caret)))
    }

    fn selected_text(&self, text: &str) -> Option<String> {
        self.selection(text)
            .map(|(from, to)| text[from..to].to_string())
    }

    /// Removes the selection from `text` and reports where the caret lands, or `None` when there was none. Every edit runs through this first: typing over a selection replaces it, which is the behavior that makes a selection worth having.
    fn take_selection(&self, text: &mut String) -> Option<usize> {
        let (from, to) = self.selection(text)?;
        text.replace_range(from..to, "");
        Some(ceil_boundary(text, from))
    }

    /// Selects from `anchor` to `caret`, the caret on the row `affinity` says.
    fn select(&self, anchor: usize, caret: usize, affinity: Affinity) {
        self.anchor.set((anchor != caret).then_some(anchor));
        self.caret.set(caret);
        self.affinity.set(affinity);
    }

    /// Puts what of `with` the field takes into `text` at `caret`, in place of the selection, and says where the caret lands; a field that overwrites when full takes as much of `with` as its cap leaves room for after the caret, typing over the characters that follow once nothing else makes room. `None`, the text untouched, when it puts nothing: the field takes nothing of a `with` that is not empty, or `with` is empty with no selection to take away.
    fn put(&self, text: &mut String, caret: usize, with: &str) -> Option<usize> {
        let (from, to) = self.selection(text).unwrap_or((caret, caret));
        let kept = text.chars().count() - text[from..to].chars().count();
        let room_from = match self.shape.overwrites_when_full.get() {
            true => text[..from].chars().count(),
            false => kept,
        };
        let fitted = self.shape.fitted(room_from, with);
        if fitted.is_empty() && (from == to || !with.is_empty()) {
            return None;
        }
        let put = fitted.chars().count();
        let overrun = self
            .shape
            .most_chars()
            .map_or(0, |max| (kept + put).saturating_sub(max).min(put));
        let to = text[to..]
            .char_indices()
            .nth(overrun)
            .map_or(text.len(), |(at, _)| to + at);
        text.replace_range(from..to, &fitted);
        Some(ceil_boundary(text, from + fitted.len()))
    }

    /// Pastes `pasted` as the gesture that brought it asks, through the paste hook when there is one. The text goes in as one change of the value, so whatever follows the value sees a single edit.
    pub(crate) fn paste(&self, pasted: &str) -> EventResult {
        self.blink.wake();
        self.goal_x.set(None);
        let current = self.value.get();
        let selection = match self.selection(&current) {
            Some((from, to)) => from..to,
            None => {
                let caret = self.caret_at(&current);
                caret..caret
            }
        };
        let inserted = match self.on_paste.borrow().clone() {
            Some(hook) => match hook(PasteRequest {
                pasted: pasted.to_owned(),
                text: current,
                selection,
            }) {
                PasteAnswer::Insert(text) => text,
                PasteAnswer::HandledByApp => return EventResult::Handled,
            },
            None => pasted.to_string(),
        };
        self.replace_selected(&inserted)
    }

    /// Puts `with` in place of the selection, or at the caret, as one change of the value, and the caret after it.
    fn replace_selected(&self, with: &str) -> EventResult {
        let mut text = self.value.get();
        let caret = self.caret_at(&text);
        let Some(caret) = self.put(&mut text, caret, with) else {
            return EventResult::Ignored;
        };
        self.shape.wrote(&text);
        self.value.set(text);
        self.caret.set(caret);
        self.affinity.set(Affinity::Downstream);
        self.anchor.set(None);
        EventResult::Handled
    }
}

/// An editor is what it edits, and the box it is edited in besides.
impl std::ops::Deref for Editor {
    type Target = Edits;

    fn deref(&self) -> &Edits {
        &self.edits
    }
}

impl Editor {
    /// An editor of `lines` bound to `value`, in the style `style` builds once it is handed the cell its node will be in: a measured leaf's style is read before its node exists.
    pub(crate) fn build(
        value: Binding<String>,
        layout_style: LayoutStyle,
        lines: Lines,
        style: impl FnOnce(Rc<Cell<Option<NodeId>>>) -> Rc<dyn Fn() -> TextStyle>,
    ) -> Result<Self, LayoutError> {
        let node_cell = Rc::new(Cell::new(None));
        let declared = style(Rc::clone(&node_cell));
        let shape = Rc::new(Shape {
            lines,
            wrap: match lines {
                Lines::One => TextWrap::NoWrap,
                Lines::Several { wrap, .. } => wrap,
            },
            placeholder: Told::default(),
            mask: Cell::new(None),
            revealed: RefCell::new(None),
            kind: Told::default(),
            characters: Told::default(),
            max_chars: Told::default(),
            autofill: Told::default(),
            letter_case: Told::default(),
            undrawn: Cell::new(false),
            overwrites_when_full: Cell::new(false),
            select_on_press: Cell::new(false),
            rows: RowCache::default(),
            cap_band: CapBandCache::default(),
            measured: RefCell::new(None),
            scroll_x: signal(0.0),
            wrote: RefCell::new(None),
        });
        // A case that changed a letter's length would put the caret and the selection, which index the value, between the wrong letters.
        let style: Rc<dyn Fn() -> TextStyle> = {
            let shape = Rc::clone(&shape);
            let node = Rc::clone(&node_cell);
            Rc::new(move || {
                declared()
                    .with_text_case(renderer_core::TextCase::AsWritten)
                    .with_text_wrap(shape.wrap)
                    .with_direction(crate::inherit::paragraph_direction(node.get()))
            })
        };
        let caret = signal(reactive_core::untrack(|| value.with(String::len)));
        let affinity = signal(Affinity::Downstream);
        let composition = Composition::new();
        let leaf = match lines {
            // No width of its own: a line longer than the box scrolls under it rather than widening the layout.
            Lines::One => {
                let style = Rc::clone(&style);
                LayoutLeaf::measured(layout_style, move |_| {
                    (0.0, crate::text_metrics::single_line_box(style().font_size))
                })?
            }
            // Width is left to the parent: a line that does not wrap scrolls under the box rather than widening the layout, and one that wraps does so at whatever width the parent gives.
            Lines::Several { .. } => {
                let (style, shape) = (Rc::clone(&style), Rc::clone(&shape));
                LayoutLeaf::measured(
                    layout_style.align_self_stretch_unless_set(),
                    move |input: layout_core::MeasureInput| {
                        let style = style();
                        let width = match input.width {
                            AvailableSpace::Definite(width) => shape.wrap_width(width),
                            _ => None,
                        };
                        let shown = drawn_rows(&shape, &value, caret, composition, &style, width);
                        (0.0, shown as f32 * crate::text_metrics::line_box(&style))
                    },
                )?
            }
        };
        let LayoutLeaf { node, rect } = leaf;
        node_cell.set(Some(node));
        let id = focus::next_id();
        let role = match lines {
            Lines::One => focus::Role::TextInput,
            Lines::Several { .. } => focus::Role::MultilineTextInput,
        };
        // As the kind that takes keys as text, so an app-level shortcut table stands aside while the caret is here.
        focus::register_with_role(id, focus::FocusKind::TextEntry, node, role.clone());
        let anchor = signal(None);
        answer_readers(id, &shape, value, Caret { at: caret, anchor }, affinity);
        answer_line_starts(id, &shape, &style, LayoutLeaf { node, rect }, value);
        caret_ends_what_is_set(&shape, value, Caret { at: caret, anchor });
        match lines.several() {
            true => remeasure(&shape, &style, node, rect, value, caret, composition),
            false => remeasure_line(&style, node),
        }
        {
            let (style, shape) = (Rc::clone(&style), Rc::clone(&shape));
            effect(move || {
                follow(
                    &shape,
                    &style(),
                    FollowState {
                        id,
                        node,
                        area: rect.get(),
                        value: &value,
                        at: caret.get(),
                        affinity: affinity.get(),
                        composition,
                    },
                )
            });
        }
        let blink = Blink::new();
        let watching = blink.clone();
        let drawn_caret: Rc<Cell<Option<ImeTarget>>> = Rc::default();
        focus::provide_ime_target(id, {
            let drawn_caret = Rc::clone(&drawn_caret);
            move || crate::ime_target::placed(node, drawn_caret.get()?)
        });
        let mut input = InputHandle::new();
        input.answer(node, rect, Answering::Operated);
        let settled = value;
        effect(move || {
            let focused = focus::is_focused(id);
            watching.follow(focused);
            if !focused {
                composition.settle(&settled, caret);
            }
        });
        let edits = Edits {
            value,
            caret,
            affinity,
            anchor,
            goal_x: Rc::default(),
            shape,
            blink,
            on_paste: Rc::default(),
        };
        let editor = Self {
            commands: edits.bind(node),
            edits,
            home: HomeSurface::here(),
            style,
            id,
            leaf: LayoutLeaf { node, rect },
            composition,
            drawn_caret,
            presses: PressRun::default(),
            drag: None,
            tap: None,
            scrub: None,
            on_submit: None,
            on_cancel: None,
            on_key: None,
            heard: None,
            tab_key: match lines {
                Lines::One => TabKey::MovesFocus,
                Lines::Several { tab_key, .. } => tab_key,
            },
            underlines: None,
            accent: Box::new(|| None),
            on_scrub: None,
            cursor: crate::cursor::CursorClaim::new(platform_core::Cursor::Text),
            hovered: false,
            role,
            on_press: None,
            _input: input,
        };
        editor.declare_kept();
        Ok(editor)
    }

    /// The muted hint shown while the value is empty, wrapped as the text would be, measured again as it changes where the box is as tall as its rows.
    pub(crate) fn set_placeholder(&self, placeholder: Rc<dyn Fn() -> String>) {
        self.shape.placeholder.set(Rc::clone(&placeholder));
        if !self.shape.lines.several() {
            return;
        }
        let (shape, node) = (Rc::clone(&self.shape), self.leaf.node);
        effect(move || {
            placeholder();
            shape.changed(node);
        });
    }

    /// Draws `bullet` in place of every character. Rendering only: the value, the caret and every edit still work on the real text.
    pub(crate) fn set_mask(&self, bullet: char) {
        self.shape.mask.set(Some(bullet));
    }

    /// Draws the text as it is, unmasked, while `revealed` answers true, measuring and drawing it again each time the answer changes.
    pub(crate) fn set_revealed(&self, revealed: impl Fn() -> bool + 'static) {
        let revealed: Rc<dyn Fn() -> bool> = Rc::new(revealed);
        *self.shape.revealed.borrow_mut() = Some(Rc::clone(&revealed));
        let (shape, node) = (Rc::clone(&self.shape), self.leaf.node);
        effect(move || {
            revealed();
            shape.changed(node);
        });
    }

    pub(crate) fn set_kind(&self, kind: Rc<dyn Fn() -> TextKind>) {
        self.shape.kind.set(kind);
    }

    /// The insertion point, to read and to move from outside.
    pub(crate) fn caret_handle(&self) -> Caret {
        Caret {
            at: self.caret,
            anchor: self.anchor,
        }
    }

    /// What is drawn for `text`: the text itself, or one mask character per grapheme cluster of it.
    pub(crate) fn shown(&self, text: &str) -> String {
        shown_text(text, self.mask())
    }

    /// What the editor shows of `text` while it holds the keyboard, selected up to `caret`: the text, or its mask with the selection counted in mask characters, so a secret never leaves the editor.
    fn editing(&self, text: &str, caret: usize, caret_rect: Rect) -> renderer_core::Editing {
        let anchor = self
            .anchor
            .get()
            .map_or(caret, |anchor| floor_boundary(text, anchor));
        let shown = match self.mask() {
            Some(bullet) => {
                let shown = |at: usize| masked(&text[..at], bullet).len();
                renderer_core::Editing::new(
                    masked(text, bullet),
                    shown(anchor),
                    shown(caret),
                    caret_rect,
                    true,
                )
            }
            None => renderer_core::Editing::new(text, anchor, caret, caret_rect, false),
        };
        shown
            .taking(self.shape.characters.get())
            .offering(self.shape.autofill.get())
            .casing(self.shape.letter_case.get())
            .holding(self.shape.kind.get())
    }

    /// `text` in the rows the editor draws it in, at the width and scroll it was last laid out at.
    pub(crate) fn placed<'a>(&self, text: &'a str, style: &TextStyle) -> Placed<'a> {
        let area = self.leaf.rect.get();
        let frame = self.shape.frame(
            laid_width(self.leaf.node, area),
            area.height,
            style,
            self.shape.scroll_x.get(),
        );
        Placed::new(&self.shape.rows, text, style, self.mask(), frame)
    }

    pub(crate) fn set_on_paste(&self, hook: Rc<PasteHandler>) {
        self.on_paste.replace(Some(hook));
    }

    pub(crate) fn set_characters(&self, characters: Rc<dyn Fn() -> Characters>) {
        self.shape.characters.set(characters);
    }

    pub(crate) fn set_max_chars(&self, max: Rc<dyn Fn() -> Option<usize>>) {
        self.shape.max_chars.set(max);
    }

    pub(crate) fn set_overwrites_when_full(&self) {
        self.shape.overwrites_when_full.set(true);
    }

    pub(crate) fn set_select_on_press(&self) {
        self.shape.select_on_press.set(true);
    }

    pub(crate) fn set_undrawn(&self) {
        self.shape.undrawn.set(true);
    }

    pub(crate) fn set_letter_case(&self, letter_case: Rc<dyn Fn() -> LetterCase>) {
        self.shape.letter_case.set(letter_case);
    }

    pub(crate) fn set_autofill(&self, autofill: Rc<dyn Fn() -> Autofill>) {
        self.shape.autofill.set(autofill);
    }

    /// Whether Enter pressed with `mods` in a field of several lines runs `on_submit` rather than breaking the line.
    fn submits_on_enter(&self, mods: &ModifiersState) -> bool {
        let submits = matches!(
            self.shape.lines,
            Lines::Several {
                enter_key: EnterKey::Submits,
                ..
            }
        );
        submits
            && !mods.is_shift
            && !mods.is_alt
            && crate::pointer::peek_pointer_hover() == platform_core::PointerHover::Available
    }

    /// Tells the focus order which keys the field keeps, as [`consumed_keys`] reads them under the keyboard convention in force when they are asked about.
    pub(crate) fn declare_kept(&self) {
        let (tab_key, heard) = (self.tab_key, self.heard.clone());
        focus::declare_keys(
            self.id,
            Rc::new(move |role: &focus::Role| {
                let heard = heard.as_ref().map_or(ConsumedKeys::EMPTY, |keys| keys());
                Some(consumed_keys(role, tab_key, keyboard_convention()) | heard)
            }),
        );
    }

    /// Applies a key while focused, editing the bound signal and/or moving the caret. Returns whether the key was consumed.
    ///
    /// A caret key or a deletion key does what [`CaretKey::of`] reads it as under the keyboard convention in force, moving by cluster, word, row or to the ends of a row or of the text; a press [`focus::text_entry_takes_key`] leaves out, but for the clipboard and select-all chords, is not taken, and stays the host's and the app's shortcuts'.
    pub(crate) fn edit(&mut self, press: &KeyPress) -> EventResult {
        let KeyPress {
            key,
            modifiers: mods,
            ..
        } = press;
        // Before the key is even read: a caret that blinked out under the hand is missing at the one moment somebody is looking for it.
        self.blink.wake();
        let goal_x = self.goal_x.take();
        let multi = self.shape.lines.several();
        let mut text = self.value.get();
        let mut caret = self.caret_at(&text);
        let mut affinity = Affinity::Downstream;
        let mut edited = false;
        // Resolved after the match so each arm can still read the selection it is replacing.
        let anchor = mods.is_shift.then(|| {
            self.anchor
                .get()
                .map_or(caret, |a| floor_boundary(&text, a))
        });
        let convention = keyboard_convention();
        let replace = |text: &mut String, caret: usize, with: &str| {
            self.put(text, caret, with).unwrap_or(caret)
        };
        let letter = crate::keyboard::letter_with_primary(press, &EDIT_KEYS.map(|(key, _)| key));
        if let Some((_, command)) = EDIT_KEYS.into_iter().find(|(key, _)| Some(*key) == letter) {
            return self.run(command);
        }
        if !focus::edits_text(key, *mods, convention) {
            return EventResult::Ignored;
        }
        match key {
            Key::Char(c) => {
                caret = replace(&mut text, caret, c.encode_utf8(&mut [0; 4]));
                edited = true;
            }
            Key::Named(NamedKey::Space) => {
                caret = replace(&mut text, caret, " ");
                edited = true;
            }
            Key::Named(NamedKey::Enter) if multi && !self.submits_on_enter(mods) => {
                caret = replace(&mut text, caret, "\n");
                edited = true;
            }
            Key::Named(NamedKey::Enter) => {
                if let Some(submit) = &self.on_submit {
                    submit.run();
                }
                return EventResult::Handled;
            }
            Key::Named(NamedKey::Tab) if self.tab_key == TabKey::Indents && !mods.is_shift => {
                caret = replace(&mut text, caret, TAB_INSERT);
                edited = true;
            }
            Key::Named(NamedKey::Escape) => {
                // Before the keyboard goes back, so a caller watching focus reads what follows as the consequence.
                if let Some(cancel) = &self.on_cancel {
                    cancel.run();
                }
                focus::hand_back(self.id);
                return EventResult::Handled;
            }
            Key::Named(_) => match CaretKey::of(key, mods, convention) {
                Some(CaretKey::Delete(deletion)) => return self.delete(deletion),
                Some(CaretKey::Move(Reach::Row, _)) if !multi => return EventResult::Ignored,
                Some(CaretKey::Move(reach, way)) => {
                    (caret, affinity) =
                        self.moved(&text, caret, reach, way, anchor.is_some(), goal_x);
                }
                None => return EventResult::Ignored,
            },
        }
        if edited {
            self.shape.wrote(&text);
            self.value.set(text);
        }
        self.caret.set(caret);
        self.affinity.set(affinity);
        // An anchor that caught up with the caret is no selection, and keeping it would make the next unshifted arrow collapse to a range of nothing. An edit drops it outright: kept, the anchor sat where the caret was before the letter went in, so the next keystroke replaced what had just been typed.
        self.anchor
            .set(anchor.filter(|anchor| *anchor != caret && !edited));
        EventResult::Handled
    }

    /// Deletes as `deletion` asks: exactly the selection when there is one, and otherwise as much from the caret as it says. A deletion key and a deletion the platform reports as the edit both come here, so they delete alike.
    pub(crate) fn delete(&mut self, deletion: TextDeletion) -> EventResult {
        self.blink.wake();
        self.goal_x.set(None);
        let mut text = self.value.get();
        let caret = match self.take_selection(&mut text) {
            Some(at) => at,
            None => {
                let gone = self.deleted(&text, self.caret_at(&text), deletion);
                if gone.is_empty() {
                    return EventResult::Ignored;
                }
                text.replace_range(gone.clone(), "");
                ceil_boundary(&text, gone.start)
            }
        };
        self.shape.wrote(&text);
        self.value.set(text);
        self.caret.set(caret);
        self.affinity.set(Affinity::Downstream);
        self.anchor.set(None);
        EventResult::Handled
    }

    fn row_start(&self, text: &str, caret: usize) -> usize {
        let placed = self.placed(text, &(self.style)());
        placed
            .lines
            .row(placed.row_of(caret, self.affinity.get()))
            .start
    }

    /// The end of the caret's row, and the affinity that keeps the caret on it rather than at the start of the row it wraps into.
    fn row_end(&self, text: &str, caret: usize) -> (usize, Affinity) {
        let placed = self.placed(text, &(self.style)());
        let row = placed.row_of(caret, self.affinity.get());
        (placed.lines.row(row).end, end_affinity(&placed, row))
    }

    /// The caret one row up (`-1`) or down (`1`) at the x the run of vertical moves began at, or the start or end of the text past the first or last row.
    fn step_row(
        &mut self,
        text: &str,
        caret: usize,
        goal_x: Option<f32>,
        by: isize,
    ) -> (usize, Affinity) {
        let placed = self.placed(text, &(self.style)());
        let affinity = self.affinity.get();
        let row = placed.row_of(caret, affinity);
        let x = goal_x.unwrap_or_else(|| placed.x_at(row, caret));
        self.goal_x.set(Some(x));
        match row.checked_add_signed(by) {
            Some(next) if next < placed.lines.len() => {
                let hit = placed.hit_row(next, x);
                (hit.at, hit.affinity)
            }
            Some(_) => (text.len(), Affinity::Downstream),
            None => (0, Affinity::Downstream),
        }
    }

    /// Where a caret key that moves by `reach` takes a caret at `caret` `way`, and the side of a wrap it stands on. Unless `extending`, a move by cluster or by word collapses a selection from its edge that way: Left with three characters selected puts the caret before them, not inside them.
    fn moved(
        &mut self,
        text: &str,
        caret: usize,
        reach: Reach,
        way: TextWay,
        extending: bool,
        goal_x: Option<f32>,
    ) -> (usize, Affinity) {
        let edge = match self.selection(text) {
            Some((start, end)) if !extending => Some(match way {
                TextWay::Back => start,
                TextWay::On => end,
            }),
            _ => None,
        };
        let downstream = Affinity::Downstream;
        match (reach, way, edge) {
            (Reach::Cluster, _, Some(edge)) => (edge, downstream),
            (Reach::Cluster, TextWay::Back, None) => (prev_boundary(text, caret), downstream),
            (Reach::Cluster, TextWay::On, None) => (next_boundary(text, caret), downstream),
            (Reach::Word, way, edge) => {
                (self.word_edge(text, edge.unwrap_or(caret), way), downstream)
            }
            (Reach::RowEdge, TextWay::Back, _) => (self.row_start(text, caret), downstream),
            (Reach::RowEdge, TextWay::On, _) => self.row_end(text, caret),
            (Reach::Row, TextWay::Back, _) => self.step_row(text, caret, goal_x, -1),
            (Reach::Row, TextWay::On, _) => self.step_row(text, caret, goal_x, 1),
            (Reach::TextEdge, TextWay::Back, _) => (0, downstream),
            (Reach::TextEdge, TextWay::On, _) => (text.len(), downstream),
        }
    }

    /// Where a move by word `way` from `at` lands: the start of the word before or the end of the word after, or the end of the text that way in a masked field, whose words are not to be told apart.
    fn word_edge(&self, text: &str, at: usize, way: TextWay) -> usize {
        match (self.mask(), way) {
            (Some(_), TextWay::Back) => 0,
            (Some(_), TextWay::On) => text.len(),
            (None, TextWay::Back) => prev_word_start(text, at),
            (None, TextWay::On) => next_word_end(text, at),
        }
    }

    /// The bytes `deletion` takes from a caret at `caret` with nothing selected: empty where there is nothing to take that way.
    fn deleted(&self, text: &str, caret: usize, deletion: TextDeletion) -> Range<usize> {
        let far = match deletion {
            TextDeletion::Selection => caret,
            TextDeletion::Cluster(TextWay::Back) => prev_boundary(text, caret),
            TextDeletion::Cluster(TextWay::On) => next_boundary(text, caret),
            TextDeletion::Word(way) => self.word_edge(text, caret, way),
            TextDeletion::RowStart => match self.row_start(text, caret) {
                start if start < caret => start,
                _ => prev_boundary(text, caret),
            },
        };
        far.min(caret)..far.max(caret)
    }

    /// Follows the input method composing into the editor: the composition is drawn until it is committed, and a selection gives way to it as soon as it starts.
    fn compose(&mut self, ime: &Ime) -> EventResult {
        match self.composition.apply(ime) {
            Step::Ignored => return EventResult::Ignored,
            Step::Began => {
                let mut text = self.value.get();
                if let Some(at) = self.take_selection(&mut text) {
                    self.shape.wrote(&text);
                    self.value.set(text);
                    self.caret.set(at);
                }
                self.anchor.set(None);
            }
            Step::Changed | Step::Ended => {}
            Step::Committed(committed) => self.insert(&committed),
        }
        self.goal_x.set(None);
        self.affinity.set(Affinity::Downstream);
        self.blink.wake();
        EventResult::Handled
    }

    /// Types `inserted` at the caret, in place of the selection, as much of it as [`fitted`](Self::fitted) keeps.
    fn insert(&self, inserted: &str) {
        if !inserted.is_empty() {
            self.replace_selected(inserted);
        }
    }

    /// The run a press selects at `hit`, by `granularity`.
    fn run_at(&self, text: &str, hit: Hit, granularity: Granularity) -> (usize, usize) {
        let range = match granularity {
            Granularity::Cluster => hit.at..hit.at,
            Granularity::Word if self.role == focus::Role::SpinButton => 0..text.len(),
            Granularity::Word => word_at(text, hit.under),
            Granularity::Line => match self.shape.lines {
                Lines::One => 0..text.len(),
                Lines::Several { .. } => line_at(text, hit.under),
            },
        };
        (range.start, range.end)
    }

    /// A primary press at `(x, y)` inside the box: positions the caret, takes a word on the second press of a run and a line on the third, as `count` the window counted it says, extends the selection with Shift held, and starts a drag that goes on extending it; on a field that selects on press, takes all it holds instead.
    fn press(&mut self, x: f32, y: f32, source: &PointerSource, count: Option<PressCount>) {
        self.tap = (focus::is_focused(self.id)).then_some((x, y));
        focus::take_as_pressed(self.id);
        self.goal_x.set(None);
        self.blink.wake();
        if self.shape.select_on_press.get() {
            self.presses.take(count);
            let end = self.value.with(String::len);
            self.select(0, end, Affinity::Downstream);
            self.drag = None;
            if let Some(on_press) = &self.on_press {
                on_press.run();
            }
            return;
        }
        let granularity = Granularity::of_presses(self.presses.take(count));
        // Read the text out before setting the caret: a `set` inside a `with` closure would re-borrow the runtime.
        let text = self.value.get();
        let style = (self.style)();
        let area = self.leaf.rect.get();
        let placed = self.placed(&text, &style);
        let hit = placed.hit(x - area.x, y - area.y);
        let extending =
            granularity == Granularity::Cluster && crate::keyboard::modifiers().is_shift;
        let origin = match extending {
            true => {
                let from = self
                    .anchor
                    .get()
                    .map_or_else(|| self.caret_at(&text), |a| floor_boundary(&text, a));
                (from, from)
            }
            false => self.run_at(&text, hit, granularity),
        };
        let (anchor, caret, affinity) = match extending {
            true => (origin.0, hit.at, hit.affinity),
            false if granularity == Granularity::Cluster => (hit.at, hit.at, hit.affinity),
            false => (origin.0, origin.1, run_end_affinity(&placed, origin.1)),
        };
        self.select(anchor, caret, affinity);
        // A finger drags the page it is on, not a selection.
        self.drag = matches!(source, PointerSource::Mouse).then(|| {
            crate::drag::claim();
            Drag {
                granularity,
                origin,
            }
        });
        if let Some(on_press) = &self.on_press {
            on_press.run();
        }
    }

    /// The pointer moved to `(x, y)` with `press` held on a field a drag scrubs: once it has gone past the slop of a click, every move is handed to the scrub as the travel since the press.
    fn scrub_to(&self, press: &mut ScrubPress, x: f32, y: f32) {
        let Some(hook) = &self.on_scrub else {
            return;
        };
        let (across, up) = (x - press.from.0, press.from.1 - y);
        if press.stroke.is_none() && across.abs().max(up.abs()) < platform_core::TAP_SLOP {
            return;
        }
        let stroke = press
            .stroke
            .get_or_insert_with(|| ScrubStroke::begin(Rc::clone(hook), self.cursor.id()));
        if !stroke.ended.get() {
            hook(Scrub::Moved {
                across,
                up,
                modifiers: crate::keyboard::modifiers(),
            });
        }
    }

    /// Whether a press from `source` now is the start of a scrub rather than of an edit: a mouse on a field that scrubs and does not hold the keyboard, since once it does the pointer means the caret again.
    fn scrubs_from(&self, source: &PointerSource) -> bool {
        self.on_scrub.is_some()
            && matches!(source, PointerSource::Mouse)
            && !focus::is_focused(self.id)
    }

    /// A press on a field a drag scrubs let go where it was made: a click, which focuses the field holding its whole value selected.
    fn scrub_clicked(&mut self) {
        focus::request_from_pointer(self.id);
        let end = self.value.with(String::len);
        self.select(0, end, Affinity::Downstream);
    }

    /// The pointer moved to `(x, y)` with no press held: the cursor the field asks for follows whether it is over the field.
    fn hover_at(&mut self, x: f32, y: f32, source: &PointerSource) {
        let inside = self.leaf.rect.get().contains(x, y);
        if matches!(source, PointerSource::Mouse) && inside != self.hovered {
            self.hovered = inside;
            self.cursor.hover(crate::cursor::depth(), inside);
        }
    }

    /// The pointer moved to `(x, y)` with a press held: the selection runs from what the press took to where the pointer is, by the press's granularity.
    fn drag_to(&mut self, drag: Drag, x: f32, y: f32) {
        let text = self.value.get();
        let style = (self.style)();
        let area = self.leaf.rect.get();
        let placed = self.placed(&text, &style);
        let hit = placed.hit(x - area.x, y - area.y);
        let (low, high) = self.run_at(&text, hit, drag.granularity);
        let (start, end) = drag.origin;
        let (anchor, caret) = match low < start {
            true => (end, low),
            false => (start, high.max(end)),
        };
        let affinity = match drag.granularity {
            Granularity::Cluster => hit.affinity,
            _ => run_end_affinity(&placed, caret),
        };
        self.select(anchor, caret, affinity);
    }

    /// A horizontal wheel or swipe over a box whose text runs past it scrolls the text sideways. One that goes more down than across is the scroll around the box's to take.
    fn scroll_by(&self, delta: &platform_core::ScrollDelta) -> EventResult {
        let (dx, dy) = delta.pixels();
        if dx == 0.0 || dx.abs() < dy.abs() {
            return EventResult::Ignored;
        }
        let text = self.value.get();
        let style = (self.style)();
        let max = self.placed(&text, &style).max_scroll_x();
        let scroll = self.shape.scroll_x.peek();
        let next = (scroll - dx).clamp(0.0, max);
        if next == scroll {
            return EventResult::Ignored;
        }
        self.shape.scroll_x.set(next);
        EventResult::Handled
    }

    pub(crate) fn on_event(&mut self, event: &Event) -> EventResult {
        let rect = self.leaf.rect.get();
        match event {
            Event::PointerPressed {
                x,
                y,
                button: PointerButton::Primary,
                source,
                count,
            } => {
                let (x, y) = (*x as f32, *y as f32);
                if !input_region::target_for(self.leaf.node, rect, event).contains(x, y) {
                    return EventResult::Ignored;
                }
                if let Some(unreleased) = self.scrub.take().and_then(|press| press.stroke) {
                    (unreleased.end)(Scrub::Canceled);
                }
                if self.scrubs_from(source) {
                    crate::drag::claim();
                    self.scrub = Some(ScrubPress {
                        from: (x, y),
                        stroke: None,
                    });
                    return EventResult::Handled;
                }
                self.press(x, y, source, *count);
                EventResult::Handled
            }
            Event::PointerMoved { x, y, source } => {
                let (x, y) = (*x as f32, *y as f32);
                self.tap = self
                    .tap
                    .filter(|from| (x - from.0).hypot(y - from.1) <= platform_core::TAP_SLOP);
                if let Some(mut press) = self.scrub.take() {
                    self.scrub_to(&mut press, x, y);
                    self.scrub = Some(press);
                    return EventResult::Handled;
                }
                match self.drag {
                    Some(drag) => {
                        self.drag_to(drag, x, y);
                        EventResult::Handled
                    }
                    None => {
                        self.hover_at(x, y, source);
                        EventResult::Ignored
                    }
                }
            }
            Event::PointerReleased {
                button: PointerButton::Primary,
                ..
            } => {
                self.drag = None;
                if self.tap.take().is_some() {
                    focus::request_from_pointer(self.id);
                }
                if self
                    .scrub
                    .take()
                    .is_some_and(|press| press.stroke.is_none())
                {
                    self.scrub_clicked();
                }
                EventResult::Ignored
            }
            // What the scroll around the field says once the press on it has become a scroll.
            Event::CursorLeft => {
                self.tap = None;
                EventResult::Ignored
            }
            // The release of what was held may never come.
            Event::FocusChanged { is_focused: false } => {
                self.drag = None;
                self.tap = None;
                self.scrub = None;
                EventResult::Ignored
            }
            Event::Scrolled { delta, x, y, .. } if rect.contains(*x as f32, *y as f32) => {
                self.scroll_by(delta)
            }
            Event::Ime(ime) if focus::is_key_target(self.id) => self.compose(ime),
            Event::Paste { text }
                if focus::is_key_target(self.id) && !self.composition.is_active() =>
            {
                self.paste(text)
            }
            Event::Delete { deletion }
                if focus::is_key_target(self.id) && !self.composition.is_active() =>
            {
                self.delete(*deletion)
            }
            Event::SelectionMoved { selection } if focus::is_key_target(self.id) => {
                match focus::perform(self.id, AccessAction::SetSelection(*selection)) {
                    true => EventResult::Handled,
                    false => EventResult::Ignored,
                }
            }
            // The input method owns the keys while it composes, whichever reach the editor anyway.
            Event::KeyPressed(_)
                if focus::is_key_target(self.id) && self.composition.is_active() =>
            {
                EventResult::Handled
            }
            Event::KeyPressed(press) if focus::is_key_target(self.id) => {
                if !focus::offers(self.id, press) {
                    return EventResult::Ignored;
                }
                if self
                    .on_key
                    .as_ref()
                    .is_some_and(|f| f(&press.key, press.modifiers))
                {
                    return EventResult::Handled;
                }
                self.edit(press)
            }
            _ => EventResult::Ignored,
        }
    }

    /// Whether the keyboard is in the editor, and what a reader is told it is: the keys of its role, with the chords of its caret keys and deletion keys it answers under the keyboard convention in force, and Tab where it indents.
    pub(crate) fn semantics(&self) -> Semantics {
        let mut semantics = Semantics::of(self.role.clone());
        focus::describe(self.id, &mut semantics);
        semantics
    }

    pub(crate) fn view(&self) -> RenderNode {
        let area = self.leaf.rect.get();
        let text = self.value.get();
        let style = (self.style)();
        let paint = style.color;
        let focused = focus::is_focused(self.id);
        let accent = (self.accent)();
        let marks = accent.map_or(paint, renderer_core::Paint::Solid);
        let caret = self.caret_at(&text);
        let composed = focused
            .then(|| self.composition.get())
            .flatten()
            .map(|preedit| composition::compose(&text, caret, &preedit));
        let drawn = composed.as_ref().map_or(text.as_str(), |c| c.text.as_str());
        let placed = self.placed(drawn, &style);
        let line_h = placed.frame.line_h;
        let pinned = pinned(style.clone());
        let height = match self.shape.lines {
            Lines::One => line_h,
            Lines::Several { .. } => area.height.max(line_h),
        };
        let placeholder = self.shape.placeholder.get();
        // The editor itself stays live: the caret and hit-test still work, so it is typable from empty.
        let text_node = if drawn.is_empty() && !placeholder.is_empty() {
            let faded = pinned.clone().with_color(paint.faded(PLACEHOLDER_OPACITY));
            // A field of a kind written left to right whatever the language keeps its value at its left, while its hint is words, which read where their own language puts them, as a document's `dir="auto"` field shows its placeholder.
            let faded = match self.shape.kind.get().direction() {
                Some(_) => faded.with_direction_of(&placeholder),
                None => faded,
            };
            let width = placed.frame.wrap.unwrap_or(area.width);
            let rect = Rect::new(0.0, placed.frame.top, width, height);
            RenderNode::text(placeholder, rect, faded)
        } else {
            let rect = Rect::new(
                -placed.frame.scroll_x,
                placed.frame.top,
                placed.text_width(),
                height,
            );
            RenderNode::text(self.shown(drawn), rect, pinned)
        };
        let shifted = |at: usize| composed.as_ref().map_or(at, |c| c.shift(at));
        let spans = self
            .underlines
            .as_ref()
            .map_or_else(Vec::new, |spans| spans());
        let underlines: Vec<RenderNode> = spans
            .into_iter()
            .flat_map(|underline| {
                let from = floor_boundary(&text, underline.range.start);
                let to = floor_boundary(&text, underline.range.end.max(from));
                let fill = RectStyle::default().with_fill(underline.color);
                underline_marks(&placed, shifted(from)..shifted(to))
                    .into_iter()
                    .map(move |rect| RenderNode::rect(rect, fill))
            })
            .collect();
        let painted = !self.shape.undrawn.get();
        if !focused {
            self.drawn_caret.set(None);
            let layers = std::iter::once(text_node)
                .chain(underlines)
                .filter(|_| painted);
            return self.leaf.described_at_layout_position(
                self.role.clone(),
                || self.semantics(),
                clipped(area, layers),
            );
        }
        let highlight = match composed {
            Some(_) => None,
            None => self.selection(&text),
        }
        .map(|(from, to)| {
            let band = accent.map_or_else(
                || theme_core::use_theme_tokens().selection(),
                |accent| accent.with_alpha(accent.a * 0.25),
            );
            let fill = RectStyle::default().with_fill(band);
            let bands = placed
                .bands(from..to, true)
                .into_iter()
                .map(|(row, x0, x1)| {
                    let band = Rect::new(x0, placed.row_top(row), (x1 - x0).max(1.0), line_h);
                    RenderNode::rect(band, fill)
                });
            RenderNode::group(bands)
        });
        let composing = composed
            .as_ref()
            .map(|c| composing_marks(&placed, c, paint));
        let (caret_at, affinity) = match &composed {
            Some(c) => (c.anchor, Affinity::Downstream),
            None => (caret, self.affinity.get()),
        };
        let caret_rect = placed.caret_rect(caret_at, affinity);
        self.drawn_caret.set(Some(ImeTarget {
            field: AccessId::own(self.id),
            caret: caret_rect,
            secret: self.mask().is_some(),
            kind: self.shape.kind.get(),
            multiline: self.shape.lines.several(),
            asks: focus::keyboard_asks(),
        }));
        // Read here and nowhere else, so the caret is the only thing on the surface redrawing on the blink's account. An input method that asked for no caret, or is converting a part, gets none.
        let caret_node =
            (painted && composed.as_ref().is_none_or(|c| c.caret.is_some())).then(|| {
                let lit = marks.faded(self.blink.opacity());
                RenderNode::rect(caret_rect, RectStyle::default().with_fill(lit))
            });
        let layers = highlight
            .into_iter()
            .chain(std::iter::once(text_node))
            .chain(underlines)
            .chain(composing)
            .chain(caret_node)
            .filter(|_| painted);
        self.leaf.at_layout_position_editing(
            self.role.clone(),
            || self.semantics(),
            || self.editing(&text, caret, caret_rect),
            clipped(area, layers),
        )
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        self.home.with_entered(|| {
            focus::unregister(self.id);
            crate::commands::release(self.commands);
        });
    }
}

/// The letters an editor answers with the primary modifier alone held, each with the command it runs.
const EDIT_KEYS: [(char, EditCommand); 4] = [
    ('a', EditCommand::SelectAll),
    ('c', EditCommand::Copy),
    ('x', EditCommand::Cut),
    ('v', EditCommand::Paste),
];

/// The keys a field of `role` keeps under `convention`: every key and chord it takes as text or as a caret move, those of its role, and the clipboard and select-all chords it answers, with Tab only where `tab_key` says it indents.
fn consumed_keys(
    role: &focus::Role,
    tab_key: TabKey,
    convention: KeyboardConvention,
) -> ConsumedKeys {
    let tab = Key::Named(NamedKey::Tab);
    let every_tab = ModifiersState::every()
        .map(|mods| platform_core::press_keys(&tab, mods))
        .fold(ConsumedKeys::EMPTY, ConsumedKeys::with);
    let clipboard = EDIT_KEYS
        .map(|(key, _)| ConsumedKeys::character(key))
        .into_iter()
        .fold(ConsumedKeys::EMPTY, ConsumedKeys::with)
        .chord(convention.primary_chord());
    let indent = match tab_key {
        TabKey::MovesFocus => ConsumedKeys::EMPTY,
        TabKey::Indents => ConsumedKeys::TAB,
    };
    focus::text_edits(convention).without(every_tab) | role.consumed_keys() | clipboard | indent
}

/// Tells a reader where each row the editor `id` draws its text in begins after the first, so it moves through the text line by line as it is drawn, a row the width wrapped included.
fn answer_line_starts(
    id: FocusId,
    shape: &Rc<Shape>,
    style: &Rc<dyn Fn() -> TextStyle>,
    leaf: LayoutLeaf,
    value: Binding<String>,
) {
    let (shape, style) = (Rc::clone(shape), Rc::clone(style));
    focus::set_line_starts(id, move || {
        let style = style();
        let area = leaf.rect.get();
        let frame = shape.frame(laid_width(leaf.node, area), area.height, &style, 0.0);
        let mask = shape.mask();
        // Copied out rather than read in place: laying the text out asks for the writing direction, which may not be read while the value is borrowed.
        let text = value.get();
        let lines = Placed::new(&shape.rows, &text, &style, mask, frame).lines;
        (1..lines.len())
            .map(|row| shown_characters(&text[..lines.row(row).start], mask))
            .collect()
    });
}

/// Puts the caret at the end of a text set from outside the editor, with nothing selected, as a field whose text is replaced does; what the editor wrote itself keeps the caret where the edit left it.
fn caret_ends_what_is_set(shape: &Rc<Shape>, value: Binding<String>, caret: Caret) {
    let shape = Rc::clone(shape);
    effect(move || {
        let len = value.with(String::len);
        let own = shape.wrote.borrow_mut().take();
        if own.is_none_or(|own| own.len() != len || value.with(|text| *text != own)) {
            caret.at.set(len);
            caret.anchor.set(None);
        }
    });
}

/// Tells a reader what the editor `id` shows, as its value, and takes from one a whole text to hold and a place to put the caret or the selection, each counted in what it shows: a secret field is read, and selected in, as its mask.
fn answer_readers(
    id: FocusId,
    shape: &Rc<Shape>,
    value: Binding<String>,
    caret: Caret,
    affinity: RwSignal<Affinity>,
) {
    let mask = {
        let shape = Rc::clone(shape);
        move || shape.mask()
    };
    focus::set_value(id, {
        let mask = mask.clone();
        move || {
            Some(Value::Text(
                value.with(|text| shown_text(text, mask())).into(),
            ))
        }
    });
    focus::set_text_selection(id, {
        let mask = mask.clone();
        move || {
            value.with(|text| {
                let at = floor_boundary(text, caret.at.get());
                let anchor = caret
                    .anchor
                    .get()
                    .map_or(at, |anchor| floor_boundary(text, anchor));
                let shown = |at: usize| shown_characters(&text[..at], mask());
                TextSelection {
                    anchor: shown(anchor),
                    focus: shown(at),
                }
            })
        }
    });
    let wrote = Rc::clone(shape);
    let assigned_to = value;
    focus::set_assignment(id, move |assigned| {
        let Value::Text(text) = assigned else {
            return false;
        };
        let text = wrote.fitted(0, text);
        caret.set(text.len());
        wrote.wrote(&text);
        assigned_to.set(text);
        true
    });
    focus::set_selecting(id, move |selection| {
        let (anchor, at) = value.with(|text| {
            let byte = |at: usize| byte_of_shown(text, mask(), at);
            (byte(selection.anchor), byte(selection.focus))
        });
        caret.anchor.set((anchor != at).then_some(anchor));
        caret.at.set(at);
        affinity.set(Affinity::Downstream);
        true
    });
}

/// What of `inserted` an editor of `lines` keeps: the first line of it in one of a single line, every line in one of several, with the line breaks a platform writes made `\n` and no other control character.
fn admitted(lines: Lines, inserted: &str) -> String {
    match lines {
        Lines::One => inserted
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .filter(|c| !c.is_control())
            .collect(),
        Lines::Several { .. } => inserted
            .replace("\r\n", "\n")
            .chars()
            .map(|c| if c == '\r' { '\n' } else { c })
            .filter(|c| matches!(c, '\n' | '\t') || !c.is_control())
            .collect(),
    }
}

/// What an editor shows of `text`: the text itself, or one `mask` character per grapheme cluster of it.
fn shown_text(text: &str, mask: Option<char>) -> String {
    match mask {
        Some(bullet) => masked(text, bullet),
        None => text.to_string(),
    }
}

/// How many characters an editor shows for `text`: one per grapheme cluster of a masked text.
fn shown_characters(text: &str, mask: Option<char>) -> usize {
    match mask {
        Some(_) => text.graphemes(true).count(),
        None => text.chars().count(),
    }
}

/// The byte of `text` at which the character `at` of what an editor shows of it begins: one shown character is one grapheme cluster of a masked text. The end of the text for a place past it.
fn byte_of_shown(text: &str, mask: Option<char>, at: usize) -> usize {
    let start = match mask {
        Some(_) => text.grapheme_indices(true).nth(at).map(|(byte, _)| byte),
        None => text.char_indices().nth(at).map(|(byte, _)| byte),
    };
    floor_boundary(text, start.unwrap_or(text.len()))
}

/// `layers` cut to the box: a line longer than it scrolls under its edge rather than drawing past it.
fn clipped(area: Rect, layers: impl IntoIterator<Item = RenderNode>) -> RenderNode {
    RenderNode::clip(
        Rect::new(0.0, 0.0, area.width, area.height),
        BorderRadius::zero(),
        layers,
    )
}

/// `style` with its line height said outright, as the rows the caret, the selection and the underlines are placed on: a line box left to the face grows wherever a character falls back to another face — a kana in a Latin font — and every row after it drifts from the rows the editor placed its marks on.
fn pinned(mut style: TextStyle) -> TextStyle {
    if style.font_size > 0.0 {
        style.line_height =
            LineHeight::Times(crate::text_metrics::line_box(&style) / style.font_size);
    }
    style
}

/// The affinity a caret at the end of `row` keeps to stay on it rather than at the start of the row it wraps into.
fn end_affinity(placed: &Placed<'_>, row: usize) -> Affinity {
    match placed.lines.wraps_after(row) {
        true => Affinity::Upstream,
        false => Affinity::Downstream,
    }
}

/// The affinity a caret at the end of a run a press selected keeps, so it stands after the run's last letter rather than at the start of the next row.
fn run_end_affinity(placed: &Placed<'_>, at: usize) -> Affinity {
    let row = placed.row_of(at, Affinity::Upstream);
    match placed.lines.row(row).end == at {
        true => end_affinity(placed, row),
        false => Affinity::Downstream,
    }
}

/// The rects of the line under `run`: one stretch per row it covers, along the bottom of the line, or a short mark where an empty one starts.
fn underline_marks(placed: &Placed<'_>, run: Range<usize>) -> Vec<Rect> {
    let line_h = placed.frame.line_h;
    let mark = |row: usize, x: f32, width: f32| {
        Rect::new(
            x,
            placed.row_top(row) + line_h - UNDERLINE_THICKNESS,
            width,
            UNDERLINE_THICKNESS,
        )
    };
    if run.is_empty() {
        let row = placed.row_of(run.start, Affinity::Downstream);
        return vec![mark(row, placed.x_at(row, run.start), POINT_MARK)];
    }
    placed
        .bands(run, false)
        .into_iter()
        .map(|(row, x0, x1)| mark(row, x0, (x1 - x0).max(1.0)))
        .collect()
}

/// The lines under a composition, one stretch per row it is drawn across.
fn composing_marks(
    placed: &Placed<'_>,
    composed: &Composed,
    color: renderer_core::Paint,
) -> RenderNode {
    let mut marks = Vec::new();
    for (row, x0, x1) in placed.bands(composed.span.clone(), false) {
        let range = placed.lines.row(row);
        let converting = composed.converting.as_ref().and_then(|part| {
            let (from, to) = (part.start.max(range.start), part.end.min(range.end));
            (from <= to).then(|| (placed.x_at(row, from), placed.x_at(row, to)))
        });
        let bottom = placed.row_top(row) + placed.frame.line_h;
        marks.extend(composition::underlines(x0, x1, converting, bottom, color));
    }
    RenderNode::group(marks)
}

/// The width the box's rows wrap at, subscribing the caller: as wide as layout made it before rounding took any off, since that is the width it was measured at and a row measured to fit must not break again when drawn.
pub(crate) fn laid_width(node: NodeId, rect: Rect) -> f32 {
    if rect.width <= 0.0 {
        return rect.width;
    }
    layout_reactive::use_unrounded_width(node)
        .map_or(rect.width, |unrounded| rect.width.max(unrounded))
}

/// How many rows tall the box draws its text, with the composition in progress drawn into it: one that runs onto a new row grows the box as typing would.
fn drawn_rows(
    shape: &Shape,
    value: &Binding<String>,
    caret: RwSignal<usize>,
    composition: Composition,
    style: &TextStyle,
    width: Option<f32>,
) -> usize {
    match composition.get() {
        Some(preedit) => {
            let at = caret.get();
            let composed = value.with(|text| composition::compose(text, at, &preedit));
            shape.shown_rows(&composed.text, style, width)
        }
        None => value.with(|text| shape.shown_rows(text, style, width)),
    }
}

/// Dirties the leaf only when the rows or the style move its height, so a new row, a programmatic load and a restyle reach the layout while a keystroke within a row costs none. The width is read without subscribing: a new width is a layout already measuring again.
fn remeasure(
    shape: &Rc<Shape>,
    style: &Rc<dyn Fn() -> TextStyle>,
    node: NodeId,
    rect: ReadSignal<Rect>,
    value: Binding<String>,
    caret: RwSignal<usize>,
    composition: Composition,
) {
    let (shape, style) = (Rc::clone(shape), Rc::clone(style));
    effect(move || {
        let style = style();
        let width = shape.wrap_width(untrack(|| laid_width(node, rect.get())));
        let shown = drawn_rows(&shape, &value, caret, composition, &style, width);
        let unchanged = shape
            .measured
            .borrow()
            .as_ref()
            .is_some_and(|(count, at, measured)| {
                *count == shown && *at == width && measured.same_extent(&style)
            });
        if unchanged {
            return;
        }
        *shape.measured.borrow_mut() = Some((shown, width, style));
        mark_dirty(node).ok();
    });
}

/// Asks the layout to measure an editor of one line again whenever the size of the text it draws changes.
fn remeasure_line(style: &Rc<dyn Fn() -> TextStyle>, node: NodeId) {
    let style = Rc::clone(style);
    let measured = Cell::new(None);
    effect(move || {
        let _ = crate::text_metrics::use_text_metrics_generation();
        let height = crate::text_metrics::single_line_box(style().font_size);
        if measured.replace(Some(height)) != Some(height) {
            mark_dirty(node).ok();
        }
    });
}

/// What the effect that keeps the caret in view reads.
struct FollowState<'a> {
    id: FocusId,
    node: NodeId,
    area: Rect,
    value: &'a Binding<String>,
    at: usize,
    affinity: Affinity,
    composition: Composition,
}

/// Keeps the caret in view: sideways by scrolling the text under a box it runs past, and in an editor of several lines by bringing its row into view of the scroll the box sits in, which a reveal of the whole box could not do once the box is taller than the view.
///
/// Back at the start once the keyboard leaves, so a field nobody is typing into shows how its value begins.
fn follow(shape: &Shape, style: &TextStyle, state: FollowState<'_>) {
    let FollowState {
        id,
        node,
        area,
        value,
        at,
        affinity,
        composition,
    } = state;
    if !focus::is_focused(id) {
        if shape.scroll_x.peek() != 0.0 {
            shape.scroll_x.set(0.0);
        }
        return;
    }
    let preedit = composition.get();
    let width = laid_width(node, area);
    // Copied out rather than read in place: measuring asks for the writing direction, which may not be read while the value is borrowed.
    let text = value.get();
    let at = floor_boundary(&text, at);
    let composed = preedit.as_ref().map(|p| composition::compose(&text, at, p));
    let (drawn, at, affinity) = match &composed {
        Some(c) => (c.text.as_str(), c.anchor, Affinity::Downstream),
        None => (text.as_str(), at, affinity),
    };
    let frame = shape.frame(width, area.height, style, 0.0);
    let placed = Placed::new(&shape.rows, drawn, style, shape.mask(), frame);
    let (caret, max) = (placed.caret_rect(at, affinity), placed.max_scroll_x());
    let scroll = shape.scroll_x.peek();
    let kept = keep_in_view(scroll, caret.x, width, max);
    if kept != scroll {
        shape.scroll_x.set(kept);
    }
    if !shape.lines.several() {
        return;
    }
    let Some(viewport) = crate::scroll_viewports::enclosing_scroll_viewport(node) else {
        return;
    };
    viewport.reveal_rect(
        Rect::new(
            area.x + caret.x - kept,
            area.y + caret.y,
            caret.width,
            caret.height,
        ),
        0.0,
    );
}

/// The scroll that shows a caret at `x` in a box `width` wide, moving `scroll` as little as it takes and never past `max`.
fn keep_in_view(scroll: f32, x: f32, width: f32, max: f32) -> f32 {
    let mut kept = scroll.min(max);
    if x < kept {
        kept = x;
    } else if x + CARET_WIDTH > kept + width {
        kept = x + CARET_WIDTH - width;
    }
    kept.clamp(0.0, max.max(0.0))
}

#[cfg(test)]
#[path = "text_editor.test.rs"]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "text_editor.model.test.rs"]
mod model_tests;
